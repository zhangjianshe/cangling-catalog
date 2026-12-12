#!/usr/bin/env bash
set -euo pipefail

TEST_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${TEST_DIR}/.." && pwd)"

if [[ -f "${TEST_DIR}/.env" ]]; then
  set -a
  # shellcheck disable=SC1091
  source "${TEST_DIR}/.env"
  set +a
fi

PG_PORT="${TEST_PG_PORT:-15432}"
PG_USER="${POSTGRES_USER:-cangling}"
PG_PASS="${POSTGRES_PASSWORD:-cangling_test_pwd}"
PG_DB="${POSTGRES_DB:-cangling_catalog_test}"
TILE_PORT="${TEST_TILE_PORT:-17601}"
TILE_TOKEN="${CANGLING_TILE_AUTH_TOKEN:-catalog-test-tile-token}"
CATALOG_PORT="${TEST_CATALOG_PORT:-17605}"
CATALOG_TOKEN="${CATALOG_AUTH_TOKEN:-catalog-test-write-token}"
DATA_DIR="${TEST_DIR}/runtime-data"

echo "==> 1. 启动 Docker Compose 依赖服务 (PostGIS 17 + cangling-tile + cangling-broker)..."
docker compose -f "${TEST_DIR}/docker-compose.yml" up -d --wait

echo "==> 2. 编译 catalog-server..."
cargo build --manifest-path "${ROOT_DIR}/Cargo.toml" -p catalog-server

mkdir -p "${DATA_DIR}"
SERVER_PID=""
cleanup() {
  if [[ -n "${SERVER_PID}" ]] && kill -0 "${SERVER_PID}" >/dev/null 2>&1; then
    kill "${SERVER_PID}" >/dev/null 2>&1 || true
    wait "${SERVER_PID}" 2>/dev/null || true
  fi
}
trap cleanup EXIT

echo "==> 3. 启动 cangling-catalog 服务并执行 PostGIS 自动迁移..."
DATABASE_URL="postgres://${PG_USER}:${PG_PASS}@127.0.0.1:${PG_PORT}/${PG_DB}" \
CATALOG_LISTEN_ADDR="127.0.0.1:${CATALOG_PORT}" \
CATALOG_PUBLIC_BASE_URL="http://127.0.0.1:${CATALOG_PORT}" \
CATALOG_DATA_DIR="${DATA_DIR}" \
CATALOG_AUTH_TOKEN="${CATALOG_TOKEN}" \
CANGLING_TILE_URL="http://127.0.0.1:${TILE_PORT}" \
CANGLING_TILE_AUTH_TOKEN="${TILE_TOKEN}" \
CANGLING_TILE_DATABASE="catalog_test" \
"${ROOT_DIR}/target/debug/cangling-catalog" &
SERVER_PID=$!

BASE_URL="http://127.0.0.1:${CATALOG_PORT}"
for _ in {1..30}; do
  if curl -fsS "${BASE_URL}/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.5
done

echo "==> 4. 校验 /health、星座字典与 STAC API..."
HEALTH_JSON="$(curl -fsS "${BASE_URL}/health")"
echo "Health: ${HEALTH_JSON}"
python3 -c '
import json, sys
h = json.loads(sys.argv[1])
assert h["status"] == "ok", h
assert h["database_connected"] is True, "PostGIS 未连接"
assert h["remote_tile_cache"] is True, "cangling-tile 缓存未启用"
' "${HEALTH_JSON}"

SATS_JSON="$(curl -fsS "${BASE_URL}/api/v1/satellites")"
python3 -c '
import json, sys
sats = json.loads(sys.argv[1])
assert len(sats) >= 15, f"卫星字典初始化数量异常: {len(sats)}"
print(f"已验证初始化卫星字典数量: {len(sats)}")
' "${SATS_JSON}"

echo "==> 5. 写入测试影像元数据（含郑州区域光学景 & 跨太平洋 ±180° 反子午线 SAR 景）..."
INGEST_OPT="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/items" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d '{
    "stac_id": "JL1GF02A_ZHENGZHOU_20260901_001",
    "satellite_id": "JL1GF02A",
    "constellation": "JILIN-1",
    "sensor_type": "OPTICAL",
    "acquisition_time": "2026-09-01T03:15:20Z",
    "gsd": 0.75,
    "cloud_cover": 4.5,
    "off_nadir": 8.2,
    "product_level": "L2A",
    "footprint_geojson": {
      "type": "Polygon",
      "coordinates": [[[113.50, 34.65], [113.85, 34.65], [113.85, 34.90], [113.50, 34.90], [113.50, 34.65]]]
    },
    "properties": {"cangling:pan_gsd": 0.75},
    "availability_status": "REMOTE_CATALOG"
  }')"
echo "光学景入库回执: ${INGEST_OPT}"

INGEST_SAR="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/items" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d '{
    "stac_id": "CAPELLA10_ANTIMERIDIAN_20260902_001",
    "satellite_id": "CAPELLA-10",
    "constellation": "CAPELLA",
    "sensor_type": "SAR",
    "acquisition_time": "2026-09-02T14:20:00Z",
    "gsd": 0.50,
    "cloud_cover": null,
    "off_nadir": null,
    "product_level": "GEC",
    "footprint_geojson": {
      "type": "Polygon",
      "coordinates": [[[179.70, 15.00], [-179.70, 15.00], [-179.70, 15.40], [179.70, 15.40], [179.70, 15.00]]]
    },
    "properties": {"sar:frequency_band": "X", "sar:polarizations": ["HH"]},
    "availability_status": "REMOTE_CATALOG"
  }')"
echo "跨反子午线 SAR 景入库回执: ${INGEST_SAR}"

echo "==> 6. 校验 PostGIS 椭球交集覆盖率检索、MVT 矢量瓦片与 POST /mcp 调用..."
MCP_RESP="$(curl -fsS -X POST "${BASE_URL}/mcp" \
  -H "Content-Type: application/json" \
  -H "MCP-Protocol-Version: 2025-06-18" \
  -d '{
    "jsonrpc": "2.0",
    "id": 10,
    "method": "tools/call",
    "params": {
      "name": "search_catalog_items",
      "arguments": {
        "bounds": [113.60, 34.70, 113.75, 34.85],
        "startDatetime": "2026-01-01T00:00:00Z",
        "endDatetime": "2026-12-31T23:59:59Z",
        "sensorType": "OPTICAL",
        "maxGsd": 1.0,
        "maxCloudCover": 15.0
      }
    }
  }')"
python3 -c '
import json, sys
r = json.loads(sys.argv[1])
sc = r["result"]["structuredContent"]
assert sc["returnedCount"] >= 1, sc
first = sc["items"][0]
assert first["aoiCoveragePct"] == 100.0, first
stac_id = first["stacId"]
cov = first["aoiCoveragePct"]
print(f"MCP 时空检索命中: {stac_id}, AOI 椭球覆盖率: {cov}%")
' "${MCP_RESP}"

MVT_BYTES="$(curl -fsS "${BASE_URL}/tiles/footprints/6/52/25.pbf" | wc -c)"
echo "MVT 景框矢量瓦片输出字节数: ${MVT_BYTES} bytes"

echo "==> 7. 生成真实 UTM 49N (EPSG:32649) 多波段 GeoTIFF 并测试分片断点上传 -> 转 COG -> 快视图 -> 动态瓦片缓存 -> 模型 Patch 全闭环..."
TMP_TIF="$(mktemp --suffix=.tif)"
python3 - "${TMP_TIF}" <<'PY'
import sys, time, warnings
warnings.filterwarnings("ignore")
from osgeo import gdal, osr

out_path = sys.argv[1]
drv = gdal.GetDriverByName("GTiff")
ds = drv.Create(out_path, 256, 256, 3, gdal.GDT_Byte)
ds.SetGeoTransform([750000.0, 10.0, 0.0, 3850000.0, 0.0, -10.0])
srs = osr.SpatialReference()
srs.ImportFromEPSG(32649)
ds.SetProjection(srs.ExportToWkt())

seed = int(time.time() * 1000) % 200
for b in (1, 2, 3):
    band = ds.GetRasterBand(b)
    data = bytes(((i + b * 37 + seed) % 251) + 2 for i in range(256 * 256))
    band.WriteRaster(0, 0, 256, 256, data)
ds.FlushCache()
ds = None
PY

FILE_SIZE="$(stat -c%s "${TMP_TIF}")"
FILE_SHA256="$(sha256sum "${TMP_TIF}" | awk '{print $1}')"
HALF_SIZE=$(( FILE_SIZE / 2 ))
REM_SIZE=$(( FILE_SIZE - HALF_SIZE ))

SESSION_JSON="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/sessions" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"file_name\":\"zhengzhou_utm49n.tif\",\"expected_bytes\":${FILE_SIZE},\"expected_sha256\":\"${FILE_SHA256}\"}")"

read -r JOB_ID UPLOAD_LEASE < <(python3 -c '
import json, sys
s = json.loads(sys.argv[1])
print(s["job_id"], s["upload_lease"])
' "${SESSION_JSON}")

# 分两片模拟 Keeper 断点续传
dd if="${TMP_TIF}" bs=1 count="${HALF_SIZE}" status=none | \
  curl -fsS -X PATCH "${BASE_URL}/api/v1/ingest/sessions/${JOB_ID}" \
    -H "X-Upload-Lease: ${UPLOAD_LEASE}" \
    -H "X-Upload-Offset: 0" \
    -H "Content-Type: application/octet-stream" \
    --data-binary @- >/dev/null

dd if="${TMP_TIF}" bs=1 skip="${HALF_SIZE}" count="${REM_SIZE}" status=none | \
  curl -fsS -X PATCH "${BASE_URL}/api/v1/ingest/sessions/${JOB_ID}" \
    -H "X-Upload-Lease: ${UPLOAD_LEASE}" \
    -H "X-Upload-Offset: ${HALF_SIZE}" \
    -H "Content-Type: application/octet-stream" \
    --data-binary @- >/dev/null

rm -f "${TMP_TIF}"

COMPLETE_JSON="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/sessions/${JOB_ID}/complete" \
  -H "X-Upload-Lease: ${UPLOAD_LEASE}" \
  -H "Content-Type: application/json" \
  -d '{"satellite_id":"S2A","constellation":"SENTINEL-2","acquisition_time":"2026-09-15T03:00:00Z","cloud_cover":1.2}')"
echo "真实栅格入库转 COG 回执: ${COMPLETE_JSON}"

read -r ARCHIVE_ITEM_ID TILE_X TILE_Y PATCH_BBOX < <(python3 -c '
import json, math, sys
c = json.loads(sys.argv[1])
assert c["status"] == "COMPLETED", c
assert abs(c["gsdMeters"] - 10.0) < 0.3, f"实测 GSD 偏差过大: {c}"
bbox = c["bbox"]
lon = 0.5 * (bbox[0] + bbox[2])
lat = 0.5 * (bbox[1] + bbox[3])
z = 13
n = 2 ** z
tx = int((lon + 180.0) / 360.0 * n)
lat_rad = math.radians(lat)
ty = int((1.0 - math.asinh(math.tan(lat_rad)) / math.pi) / 2.0 * n)
pbbox = f"{bbox[0]:.6f},{bbox[1]:.6f},{bbox[2]:.6f},{bbox[3]:.6f}"
print(c["itemId"], tx, ty, pbbox)
' "${COMPLETE_JSON}")

# 校验同 SHA-256 秒传查重命中
DEDUP_JSON="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/sessions" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"file_name\":\"dup.tif\",\"expected_bytes\":${FILE_SIZE},\"expected_sha256\":\"${FILE_SHA256}\"}")"
python3 -c '
import json, sys
d = json.loads(sys.argv[1])
assert d.get("deduplicated") is True and d.get("item_id") == sys.argv[2], d
item_id = d["item_id"]
print(f"同哈希秒传查重验证通过: item_id={item_id}")
' "${DEDUP_JSON}" "${ARCHIVE_ITEM_ID}"

# 校验快视图 WebP 输出
TMP_OUT="$(mktemp)"
curl -fsS -o "${TMP_OUT}" "${BASE_URL}/api/v1/items/${ARCHIVE_ITEM_ID}/quicklook.webp"
python3 -c '
import sys
b = open(sys.argv[1], "rb").read()
assert len(b) > 32 and b[:4] == b"RIFF" and b[8:12] == b"WEBP", b[:16]
print(f"快视图 WebP 实测输出校验通过 ({len(b)} bytes)")
' "${TMP_OUT}"

# 校验自有动态栅格瓦片渲染 + 异步回写至 cangling-tile 容器缓存
curl -fsS -o "${TMP_OUT}" "${BASE_URL}/tiles/raster/${ARCHIVE_ITEM_ID}/13/${TILE_X}/${TILE_Y}.webp"
python3 -c '
import sys
b = open(sys.argv[1], "rb").read()
assert len(b) > 32 and b[:4] == b"RIFF" and b[8:12] == b"WEBP", b[:16]
' "${TMP_OUT}"

sleep 0.5
curl -fsS -o "${TMP_OUT}" "http://127.0.0.1:${TILE_PORT}/tiles/catalog_test/${ARCHIVE_ITEM_ID}_default/13/${TILE_X}/${TILE_Y}.webp"
python3 -c '
import sys
b = open(sys.argv[1], "rb").read()
assert len(b) > 32 and b[:4] == b"RIFF" and b[8:12] == b"WEBP", b[:16]
print(f"自有动态栅格瓦片渲染及 cangling-tile 持久化缓存命中验证通过 (z=13, x={sys.argv[2]}, y={sys.argv[3]}, {len(b)} bytes)")
' "${TMP_OUT}" "${TILE_X}" "${TILE_Y}"

# 校验面向 cangling-daemon 的 RasterSource 与在线模型训练 Patch 裁切
RS_JSON="$(curl -fsS "${BASE_URL}/api/v1/model/items/${ARCHIVE_ITEM_ID}/raster-source")"
python3 -c '
import json, sys
rs = json.loads(sys.argv[1])
assert (rs["width"], rs["height"], rs["bands"]) == (256, 256, 3), rs
w, h, b, crs = rs["width"], rs["height"], rs["bands"], rs["crs"]
print(f"Daemon RasterSource 校验通过: {w}x{h}x{b} ({crs})")
' "${RS_JSON}"

curl -fsS -o "${TMP_OUT}" "${BASE_URL}/api/v1/model/items/${ARCHIVE_ITEM_ID}/patch?bbox=${PATCH_BBOX}&width=128&height=128&format=png"
python3 -c '
import sys
b = open(sys.argv[1], "rb").read()
assert len(b) > 64 and b[:8] == b"\x89PNG\r\n\x1a\n", b[:16]
print(f"AI 模型在线 ROI/Patch 切片采样验证通过 (128x128 PNG, {len(b)} bytes)")
' "${TMP_OUT}"
rm -f "${TMP_OUT}"

echo "==> 端到端冒烟测试全部通过！"
