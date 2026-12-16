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
CATALOG_ADMIN_PWD="${CATALOG_ADMIN_PASSWORD:-CanglingCatalog2026!}"
S3_API_PORT="${TEST_S3_API_PORT:-9000}"
S3_AK="${S3_ACCESS_KEY:-cangling_s3_test}"
S3_SK="${S3_SECRET_KEY:-cangling_s3_test_pwd}"
DATA_DIR="${TEST_DIR}/runtime-data"

echo "==> 1. 启动 Docker Compose 依赖服务 (PostGIS 17 + cangling-tile + cangling-broker + RustFS S3)..."
mkdir -p "${TEST_DIR}/s3-disks/disk"{1,2,3,4} "${TEST_DIR}/s3-disks/logs"
docker compose -f "${TEST_DIR}/docker-compose.yml" up -d --wait

echo "==> 2. 编译 catalog-server..."
cargo build --manifest-path "${ROOT_DIR}/Cargo.toml" -p catalog-server

mkdir -p "${DATA_DIR}"
SERVER_PID=""
S3_SERVER_PID=""
MOCK_STAC_PID=""
SCAN_SHARE_DIR="$(mktemp -d)"
S3_SCAN_DIR="$(mktemp -d)"
KEEPER_PROJ_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "${SCAN_SHARE_DIR}" "${S3_SCAN_DIR}" "${KEEPER_PROJ_DIR}" 2>/dev/null || true
  if [[ -n "${MOCK_STAC_PID}" ]] && kill -0 "${MOCK_STAC_PID}" >/dev/null 2>&1; then
    kill "${MOCK_STAC_PID}" >/dev/null 2>&1 || true
    wait "${MOCK_STAC_PID}" 2>/dev/null || true
  fi
  if [[ -n "${S3_SERVER_PID}" ]] && kill -0 "${S3_SERVER_PID}" >/dev/null 2>&1; then
    kill "${S3_SERVER_PID}" >/dev/null 2>&1 || true
    wait "${S3_SERVER_PID}" 2>/dev/null || true
  fi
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
CATALOG_ADMIN_PASSWORD="${CATALOG_ADMIN_PWD}" \
CATALOG_SCAN_ALLOWED_ROOTS="${SCAN_SHARE_DIR}" \
CANGLING_TILE_URL="http://127.0.0.1:${TILE_PORT}" \
CANGLING_TILE_AUTH_TOKEN="${TILE_TOKEN}" \
CANGLING_TILE_DATABASE="catalog_test" \
CATALOG_ALLOW_LOOPBACK_REMOTE_PULL="1" \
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

echo "==> 8. 校验共享目录批量扫描幂等性、视觉看图 MCP、推理掩膜回流与版本固化数据集..."
python3 - "${SCAN_SHARE_DIR}" <<'PY'
import os, sys, time, warnings
warnings.filterwarnings("ignore")
from osgeo import gdal, osr

base = sys.argv[1]
os.makedirs(os.path.join(base, "sub"), exist_ok=True)
drv = gdal.GetDriverByName("GTiff")
srs = osr.SpatialReference()
srs.ImportFromEPSG(4326)
wkt = srs.ExportToWkt()
seed = int(time.time() * 1000) % 180

for idx, rel in enumerate(["batch_a.tif", "sub/batch_b.tif"]):
    p = os.path.join(base, rel)
    ds = drv.Create(p, 96, 96, 3, gdal.GDT_Byte)
    ds.SetGeoTransform([114.0 + idx * 0.2, 0.001, 0.0, 35.0, 0.0, -0.001])
    ds.SetProjection(wkt)
    for b in (1, 2, 3):
        band = ds.GetRasterBand(b)
        band.WriteRaster(0, 0, 96, 96, bytes(((i + seed + idx * 29 + b * 17) % 240) + 5 for i in range(96 * 96)))
    ds.FlushCache()
    ds = None
PY

SCAN1_JSON="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/scan-directory" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"directory\":\"${SCAN_SHARE_DIR}\",\"options\":{\"satellite_id\":\"GF02\",\"constellation\":\"GAOFEN\"}}")"
SCAN2_JSON="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/scan-directory" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"directory\":\"${SCAN_SHARE_DIR}\",\"options\":{\"satellite_id\":\"GF02\",\"constellation\":\"GAOFEN\"}}")"

python3 -c '
import json, sys
r1 = json.loads(sys.argv[1])
r2 = json.loads(sys.argv[2])
assert r1["scanned_files"] == 2 and r1["ingested_count"] == 2 and r1["failed_count"] == 0, r1
assert r2["scanned_files"] == 2 and r2["ingested_count"] == 0 and r2["deduplicated_count"] == 2, r2
ing1 = r1["ingested_count"]
ded2 = r2["deduplicated_count"]
print(f"共享目录递归扫描与二次 SHA-256 幂等跳过验证通过: 首次入库={ing1}, 二次跳过={ded2}")
' "${SCAN1_JSON}" "${SCAN2_JSON}"

# 校验多模态视觉看图 MCP 工具 inspect_item_quicklook
VLM_MCP="$(curl -fsS -X POST "${BASE_URL}/mcp" \
  -H "Content-Type: application/json" \
  -H "MCP-Protocol-Version: 2025-06-18" \
  -d "{
    \"jsonrpc\": \"2.0\",
    \"id\": 20,
    \"method\": \"tools/call\",
    \"params\": {
      \"name\": \"inspect_item_quicklook\",
      \"arguments\": { \"itemId\": \"${ARCHIVE_ITEM_ID}\" }
    }
  }")"
python3 -c '
import base64, json, sys
resp = json.loads(sys.argv[1])
content = resp["result"]["content"]
img_blk = next(c for c in content if c["type"] == "image")
assert img_blk["mimeType"] == "image/webp", img_blk
raw = base64.b64decode(img_blk["data"])
assert raw[:4] == b"RIFF" and raw[8:12] == b"WEBP", raw[:16]
print(f"MCP 多模态看图工具 inspect_item_quicklook 校验通过 (WebP {len(raw)} bytes)")
' "${VLM_MCP}"

# 模拟 cangling-daemon 回流挂载无损 PNG 分割掩膜资产 (derived_mask)
MASK_B64="$(python3 -c '
import base64, io
from PIL import Image
im = Image.new("L", (64, 64), 1)
buf = io.BytesIO()
im.save(buf, format="PNG")
print(base64.b64encode(buf.getvalue()).decode())
' 2>/dev/null || printf 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=')"

DERIVED_RESP="$(curl -fsS -X POST "${BASE_URL}/api/v1/items/${ARCHIVE_ITEM_ID}/derived-assets" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"asset_key\":\"derived_mask\",\"asset_role\":\"labels\",\"mime_type\":\"image/png\",\"data_base64\":\"${MASK_B64}\",\"extra_metadata\":{\"task\":\"farmland\",\"classes\":[0,1]}}")"

# 通过 MCP create_model_dataset 固化冻结版本化数据集并核验不可变 Manifest
DS_CODE="zhengzhou-farmland-$(date +%s)"
DS_MCP="$(curl -fsS -X POST "${BASE_URL}/mcp" \
  -H "Content-Type: application/json" \
  -H "MCP-Protocol-Version: 2025-06-18" \
  -d "{
    \"jsonrpc\": \"2.0\",
    \"id\": 21,
    \"method\": \"tools/call\",
    \"params\": {
      \"name\": \"create_model_dataset\",
      \"arguments\": {
        \"code\": \"${DS_CODE}\",
        \"name\": \"郑州耕地测试样本集\",
        \"taskType\": \"farmland\",
        \"itemIds\": [\"${ARCHIVE_ITEM_ID}\"],
        \"tileSize\": 512,
        \"overlap\": 64,
        \"freeze\": true
      }
    }
  }")"

MANIFEST_JSON="$(curl -fsS "${BASE_URL}/api/v1/model/datasets/${DS_CODE}/manifest")"
python3 -c '
import json, sys
mcp_sc = json.loads(sys.argv[1])["result"]["structuredContent"]
mf = json.loads(sys.argv[2])
assert mcp_sc["isFrozen"] is True, mcp_sc
assert mf["is_frozen"] is True and mf["item_count"] == 1, mf
assert mf["manifest_sha256"] == mcp_sc["manifestSha256"], (mf["manifest_sha256"], mcp_sc["manifestSha256"])
entry = mf["items"][0]
assert entry["data_asset_href"].startswith("posix://cog/"), entry
assert entry["label_asset_href"].startswith("posix://derived/"), entry
code = mf["code"]
sha = mf["manifest_sha256"][:12]
print(f"模型数据集版本固化与推理掩膜关联 Manifest 验证通过: code={code}, sha256={sha}...")
' "${DS_MCP}" "${MANIFEST_JSON}"

echo "==> 9. 校验内嵌 cangling-desktop WASM 三维地球静态资源与 Argon2 管理员 Cookie 会话鉴权..."
WASM_CT="$(curl -fsSI "${BASE_URL}/ui/earth/pkg/cangling_desktop_bg.wasm" | tr -d '\r' | awk -F': ' 'tolower($1)=="content-type"{print $2}')"
WASM_SIZE="$(curl -fsS "${BASE_URL}/ui/earth/pkg/cangling_desktop_bg.wasm" | wc -c)"
python3 -c '
import sys
sz = int(sys.argv[1])
ct = sys.argv[2].strip()
assert sz > 5000000, f"cangling-desktop WASM 资源体积异常: {sz}"
assert ct == "application/wasm", f"WASM Content-Type 异常: {ct}"
print(f"cangling-desktop WASM 三维地球引擎内嵌校验通过 ({sz} bytes, {ct})")
' "${WASM_SIZE}" "${WASM_CT}"

UNAUTH_CODE="$(curl -s -o /dev/null -w "%{http_code}" "${BASE_URL}/api/v1/ingest/jobs")"
[[ "${UNAUTH_CODE}" == "401" ]] || { echo "未登录访问受保护队列接口应返回 401，实际: ${UNAUTH_CODE}"; exit 1; }

BAD_LOGIN_CODE="$(curl -s -o /dev/null -w "%{http_code}" -X POST "${BASE_URL}/api/v1/auth/login" \
  -H "Content-Type: application/json" \
  -d '{"username":"admin","password":"WrongPassword123"}')"
[[ "${BAD_LOGIN_CODE}" == "401" ]] || { echo "错误管理员密码应返回 401，实际: ${BAD_LOGIN_CODE}"; exit 1; }

COOKIE_JAR="$(mktemp)"
LOGIN_JSON="$(curl -fsS -c "${COOKIE_JAR}" -X POST "${BASE_URL}/api/v1/auth/login" \
  -H "Content-Type: application/json" \
  -d "{\"username\":\"admin\",\"password\":\"${CATALOG_ADMIN_PWD}\"}")"
AUTH_STATUS_JSON="$(curl -fsS -b "${COOKIE_JAR}" "${BASE_URL}/api/v1/auth/status")"
JOBS_JSON="$(curl -fsS -b "${COOKIE_JAR}" "${BASE_URL}/api/v1/ingest/jobs?limit=20")"

python3 -c '
import json, sys
lg = json.loads(sys.argv[1])
st = json.loads(sys.argv[2])
jobs = json.loads(sys.argv[3])
assert lg["authenticated"] is True and lg["username"] == "admin", lg
assert st["authenticated"] is True and st["configured"] is True, st
kinds = {j["source_kind"] for j in jobs}
assert "KEEPER_UPLOAD" in kinds and "SHARED_DIR_SCAN" in kinds, kinds
print(f"Argon2 管理员 Cookie 会话登录与受保护流水队列查询验证通过 (共 {len(jobs)} 条入库记录)")
' "${LOGIN_JSON}" "${AUTH_STATUS_JSON}" "${JOBS_JSON}"

curl -fsS -b "${COOKIE_JAR}" -c "${COOKIE_JAR}" -X POST "${BASE_URL}/api/v1/auth/logout" >/dev/null
AFTER_LOGOUT_CODE="$(curl -s -o /dev/null -w "%{http_code}" -b "${COOKIE_JAR}" "${BASE_URL}/api/v1/ingest/jobs")"
rm -f "${COOKIE_JAR}"
[[ "${AFTER_LOGOUT_CODE}" == "401" ]] || { echo "注销后会话访问受保护接口应返回 401，实际: ${AFTER_LOGOUT_CODE}"; exit 1; }
echo "管理员会话安全注销校验通过"

echo "==> 10. 校验外部标准 STAC 目录幂等同步 (VENDOR_HARVEST + imagery_offerings) 与 Cangling Keeper 桌面桥接套件..."
MOCK_STAC_PORT=17699
python3 - "${MOCK_STAC_PORT}" <<'PY' &
import json, re, sys, time
from http.server import BaseHTTPRequestHandler, HTTPServer
from osgeo import gdal, osr

port = int(sys.argv[1])
drv = gdal.GetDriverByName("GTiff")
mem_path = "/vsimem/mock_remote_pull.tif"
ds = drv.Create(mem_path, 128, 128, 1, gdal.GDT_UInt16, options=["TILED=YES"])
ds.SetGeoTransform([765000.0, 10.0, 0.0, 3855000.0, 0.0, -10.0])
srs = osr.SpatialReference()
srs.ImportFromEPSG(32649)
ds.SetProjection(srs.ExportToWkt())
buf = bytearray()
for i in range(128 * 128):
    v = 400 + (i % 2200)
    buf.extend(v.to_bytes(2, "little"))
ds.GetRasterBand(1).WriteRaster(0, 0, 128, 128, bytes(buf), buf_type=gdal.GDT_UInt16)
ds.FlushCache()
ds = None
f = gdal.VSIFOpenL(mem_path, "rb")
gdal.VSIFSeekL(f, 0, 2)
sz = gdal.VSIFTellL(f)
gdal.VSIFSeekL(f, 0, 0)
TIF_BYTES = gdal.VSIFReadL(1, sz, f)
gdal.VSIFCloseL(f)
gdal.Unlink(mem_path)

RUN_TS = int(time.time())
FC = {
    "type": "FeatureCollection",
    "features": [
        {
            "type": "Feature",
            "stac_version": "1.0.0",
            "id": f"S2A_50SKA_20260818_PULLDEMO_{RUN_TS}",
            "collection": "sentinel-2-l2a",
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[113.80, 34.70], [114.05, 34.70], [114.05, 34.90], [113.80, 34.90], [113.80, 34.70]]]
            },
            "properties": {
                "datetime": f"2026-08-18T03:{RUN_TS % 60:02d}:11Z",
                "platform": "sentinel-2a",
                "constellation": "sentinel-2",
                "eo:cloud_cover": 1.8,
                "gsd": 10.0
            },
            "assets": {
                "red": {"href": f"http://127.0.0.1:{port}/B04.tif", "type": "image/tiff; application=geotiff; profile=cloud-optimized", "roles": ["data"]},
                "green": {"href": f"http://127.0.0.1:{port}/B03.tif", "type": "image/tiff; application=geotiff; profile=cloud-optimized", "roles": ["data"]},
                "blue": {"href": f"http://127.0.0.1:{port}/B02.tif", "type": "image/tiff; application=geotiff; profile=cloud-optimized", "roles": ["data"]},
                "nir": {"href": f"http://127.0.0.1:{port}/B08.tif", "type": "image/tiff; application=geotiff; profile=cloud-optimized", "roles": ["data"]}
            }
        }
    ]
}

class Handler(BaseHTTPRequestHandler):
    def do_HEAD(self):
        self.send_response(200)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(len(TIF_BYTES)))
        self.send_header("Content-Type", "image/tiff")
        self.end_headers()
    def do_GET(self):
        total = len(TIF_BYTES)
        rh = self.headers.get("Range")
        if rh:
            m = re.match(r"bytes=(\d+)-(\d*)", rh)
            s = int(m.group(1))
            e = min(int(m.group(2)) if m.group(2) else total - 1, total - 1)
            chunk = TIF_BYTES[s:e+1]
            self.send_response(206)
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("Content-Range", f"bytes {s}-{e}/{total}")
            self.send_header("Content-Length", str(len(chunk)))
            self.send_header("Content-Type", "image/tiff")
            self.end_headers()
            self.wfile.write(chunk)
        else:
            self.send_response(200)
            self.send_header("Accept-Ranges", "bytes")
            self.send_header("Content-Length", str(total))
            self.send_header("Content-Type", "image/tiff")
            self.end_headers()
            self.wfile.write(TIF_BYTES)
    def do_POST(self):
        _ = self.rfile.read(int(self.headers.get("Content-Length", "0")))
        body = json.dumps(FC).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/geo+json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *args):
        pass

HTTPServer(("127.0.0.1", port), Handler).serve_forever()
PY
MOCK_STAC_PID=$!
sleep 0.4

STAC_SYNC_1="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/sync-stac" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"search_url\":\"http://127.0.0.1:${MOCK_STAC_PORT}/v1/search\",\"vendor_code\":\"EARTH_SEARCH\",\"collections\":[\"sentinel-2-l2a\"],\"limit\":10}")"
STAC_SYNC_2="$(curl -fsS -X POST "${BASE_URL}/api/v1/ingest/sync-stac" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"search_url\":\"http://127.0.0.1:${MOCK_STAC_PORT}/v1/search\",\"vendor_code\":\"EARTH_SEARCH\",\"collections\":[\"sentinel-2-l2a\"],\"limit\":10}")"

HARVESTED_ITEM_ID="$(python3 -c '
import json, sys
r1 = json.loads(sys.argv[1])
r2 = json.loads(sys.argv[2])
assert r1["synced_count"] == 1 and r1["failed_count"] == 0, r1
assert r2["synced_count"] == 1 and r2["failed_count"] == 0, r2
assert r1["items"][0]["item_id"] == r2["items"][0]["item_id"], (r1, r2)
assert r1["items"][0]["offering_id"] == r2["items"][0]["offering_id"], (r1, r2)
print(r1["items"][0]["item_id"])
' "${STAC_SYNC_1}" "${STAC_SYNC_2}")"

HARVEST_DETAIL="$(curl -fsS "${BASE_URL}/api/v1/items/${HARVESTED_ITEM_ID}")"
python3 -c '
import json, sys
d = json.loads(sys.argv[1])
assert d["item"]["availability_status"] == "REMOTE_CATALOG", d
assert len(d["offerings"]) == 1 and d["offerings"][0]["vendor_code"] == "EARTH_SEARCH", d
hid = d["item"]["id"]
print(f"外部 STAC 目录幂等同步与 imagery_offerings 渠道归并校验通过: item_id={hid}")
' "${HARVEST_DETAIL}"

# 校验 Keeper MCP get_keeper_earth_overlay 与零依赖桥接 CLI (stage-earth + export-asset)
EARTH_MCP="$(curl -fsS -X POST "${BASE_URL}/mcp" \
  -H "Content-Type: application/json" \
  -H "MCP-Protocol-Version: 2025-06-18" \
  -d "{
    \"jsonrpc\": \"2.0\",
    \"id\": 30,
    \"method\": \"tools/call\",
    \"params\": {
      \"name\": \"get_keeper_earth_overlay\",
      \"arguments\": { \"itemId\": \"${ARCHIVE_ITEM_ID}\" }
    }
  }")"

STAGE_OUT="$(python3 "${ROOT_DIR}/integrations/cangling-keeper/catalog_keeper_cli.py" \
  --base-url "${BASE_URL}" \
  stage-earth "${ARCHIVE_ITEM_ID}" --project-dir "${KEEPER_PROJ_DIR}" --max-side 512)"

EXPORT_OUT="$(python3 "${ROOT_DIR}/integrations/cangling-keeper/catalog_keeper_cli.py" \
  --base-url "${BASE_URL}" \
  export-asset "${ARCHIVE_ITEM_ID}" --asset-key derived_mask -o "${KEEPER_PROJ_DIR}/exported_mask.png")"

python3 -c '
import json, os, sys
mcp_sc = json.loads(sys.argv[1])["result"]["structuredContent"]
st = json.loads(sys.argv[2])
ex = json.loads(sys.argv[3])
proj = sys.argv[4]
assert mcp_sc["supportsImageOverlay"] is True and len(mcp_sc["earthImagePolygon"]) == 4, mcp_sc
assert os.path.isfile(os.path.join(proj, st["overlayImagePath"])), st
assert os.path.isfile(os.path.join(proj, st["footprintPath"])), st
assert ex["verified"] is True and os.path.isfile(ex["outputPath"]), ex
overlay_bytes = st["overlayImageBytes"]
print(f"Cangling Keeper 三维地球北向上贴图暂存 ({overlay_bytes} bytes PNG) 与 SHA-256 资产导出验证通过")
' "${EARTH_MCP}" "${STAGE_OUT}" "${EXPORT_OUT}" "${KEEPER_PROJ_DIR}"

echo "==> 11. 校验 16-bit 四波段多光谱波段重组拉伸 (4,1,2 假彩色 & NDVI) 与数据集动态镶嵌瓦片..."
TMP_OUT_DS="$(mktemp)"
curl -fsS -o "${TMP_OUT_DS}" "${BASE_URL}/tiles/dataset/${DS_CODE}/13/${TILE_X}/${TILE_Y}.webp?bands=3,2,1&stretch=auto"
MOSAIC_INFO_JSON="$(curl -fsS "${BASE_URL}/api/v1/model/datasets/${DS_CODE}/mosaic-info")"
python3 -c '
import json, sys
b = open(sys.argv[1], "rb").read()
info = json.loads(sys.argv[2])
assert len(b) > 32 and b[:4] == b"RIFF" and b[8:12] == b"WEBP", b[:16]
assert info["itemCount"] == 1 and len(info["bbox"]) == 4, info
print(f"数据集动态镶嵌瓦片与自定义波段拉伸验证通过 (z=13, {len(b)} bytes WebP)")
' "${TMP_OUT_DS}" "${MOSAIC_INFO_JSON}"
rm -f "${TMP_OUT_DS}"

echo "==> 12. 校验外部目录一键后台拉取原图入库 (REMOTE_PULL -> 16-bit 四波段合成 -> 原地升级 LOCAL_ARCHIVE)..."
PULL_JOB_JSON="$(curl -fsS -X POST "${BASE_URL}/api/v1/items/${HARVESTED_ITEM_ID}/pull" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d '{"prefer_multispectral":true}')"

PULL_JOB_ID="$(python3 -c 'import json, sys; j = json.loads(sys.argv[1]); assert j["source_kind"] == "REMOTE_PULL", j; print(j["job_id"])' "${PULL_JOB_JSON}")"

for _ in {1..40}; do
  CUR_JOB="$(curl -fsS -H "Authorization: Bearer ${CATALOG_TOKEN}" "${BASE_URL}/api/v1/ingest/jobs/${PULL_JOB_ID}")"
  CUR_STATUS="$(python3 -c 'import json, sys; print(json.loads(sys.argv[1])["status"])' "${CUR_JOB}")"
  if [[ "${CUR_STATUS}" == "COMPLETED" || "${CUR_STATUS}" == "FAILED" ]]; then
    break
  fi
  sleep 0.25
done

UPGRADED_DETAIL="$(curl -fsS "${BASE_URL}/api/v1/items/${HARVESTED_ITEM_ID}")"
python3 -c '
import json, sys
job = json.loads(sys.argv[1])
det = json.loads(sys.argv[2])
assert job["status"] == "COMPLETED" and job["received_bytes"] > 0, job
assert det["item"]["availability_status"] == "LOCAL_ARCHIVE" and det["item"]["has_quicklook"] is True, det["item"]
cog_asset = next(a for a in det["assets"] if a["asset_key"] == "visual_cog")
assert cog_asset["raster_meta"]["bands"] == 4, cog_asset
jid = job["job_id"]
rb = job["received_bytes"]
print(f"外部目录异步拉取 4 波段合成与原地升级 LOCAL_ARCHIVE 验证通过: job_id={jid}, bytes={rb}")
' "${CUR_JOB}" "${UPGRADED_DETAIL}"

echo "==> 13. 校验 S3_INTERNAL + POSIX_SHARED 混合双存储引擎 (RustFS 归档 + .stac.json 身份证 + /vsis3/ 切片 + 预签名直链 + 混合样本集镶嵌)..."
S3_CATALOG_PORT="$((CATALOG_PORT + 1))"
S3_BASE_URL="http://127.0.0.1:${S3_CATALOG_PORT}"
S3_TEST_BUCKET="cangling-smoke-s3"

DATABASE_URL="postgres://${PG_USER}:${PG_PASS}@127.0.0.1:${PG_PORT}/${PG_DB}" \
CATALOG_LISTEN_ADDR="127.0.0.1:${S3_CATALOG_PORT}" \
CATALOG_PUBLIC_BASE_URL="${S3_BASE_URL}" \
CATALOG_DATA_DIR="${DATA_DIR}" \
CATALOG_AUTH_TOKEN="${CATALOG_TOKEN}" \
CATALOG_ADMIN_PASSWORD="${CATALOG_ADMIN_PWD}" \
CATALOG_SCAN_ALLOWED_ROOTS="${S3_SCAN_DIR}" \
CATALOG_S3_ENDPOINT="http://127.0.0.1:${S3_API_PORT}" \
CATALOG_S3_BUCKET="${S3_TEST_BUCKET}" \
CATALOG_S3_REGION="cn-north-1" \
CATALOG_S3_ACCESS_KEY="${S3_AK}" \
CATALOG_S3_SECRET_KEY="${S3_SK}" \
CATALOG_SKIP_MIGRATE="true" \
"${ROOT_DIR}/target/debug/cangling-catalog" &
S3_SERVER_PID=$!

for _ in {1..30}; do
  if curl -fsS "${S3_BASE_URL}/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.3
done

S3_HEALTH="$(curl -fsS "${S3_BASE_URL}/health")"
python3 -c '
import json, sys
h = json.loads(sys.argv[1])
assert h["storage_backend"] == "S3_INTERNAL" and h["s3_bucket"] == sys.argv[2], h
be, bk = h["storage_backend"], h["s3_bucket"]
print(f"S3 存储引擎启动健康自检通过: backend={be}, bucket={bk}")
' "${S3_HEALTH}" "${S3_TEST_BUCKET}"

python3 - "${S3_SCAN_DIR}" <<'PY'
import os, sys, time, warnings
warnings.filterwarnings("ignore")
from osgeo import gdal, osr

out_tif = os.path.join(sys.argv[1], "s3_utm49n_ms4.tif")
drv = gdal.GetDriverByName("GTiff")
srs = osr.SpatialReference()
srs.ImportFromEPSG(32649)
ds = drv.Create(out_tif, 256, 256, 4, gdal.GDT_UInt16)
ds.SetGeoTransform([752000.0, 10.0, 0.0, 3849000.0, 0.0, -10.0])
ds.SetProjection(srs.ExportToWkt())
seed = int(time.time() * 1000) % 700 + 200
import array
for b in range(1, 5):
    arr = array.array("H", [((i * 7 + seed + b * 211) % 2800) + 150 for i in range(256 * 256)])
    ds.GetRasterBand(b).WriteRaster(0, 0, 256, 256, arr.tobytes())
ds.FlushCache()
ds = None
PY

S3_SCAN_JSON="$(curl -fsS -X POST "${S3_BASE_URL}/api/v1/ingest/scan-directory" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"directory\":\"${S3_SCAN_DIR}\",\"options\":{\"satellite_id\":\"S2B\",\"constellation\":\"SENTINEL-2\"}}")"

S3_ITEM_ID="$(python3 -c '
import json, sys
r = json.loads(sys.argv[1])
assert r["ingested_count"] == 1 and r["failed_count"] == 0, r
print(r["items"][0]["item_id"])
' "${S3_SCAN_JSON}")"

S3_ITEM_DETAIL="$(curl -fsS "${S3_BASE_URL}/api/v1/items/${S3_ITEM_ID}")"
S3_PRESIGN_JSON="$(curl -fsS "${S3_BASE_URL}/api/v1/items/${S3_ITEM_ID}/assets/visual_cog/presign")"
S3_RS_JSON="$(curl -fsS "${S3_BASE_URL}/api/v1/model/items/${S3_ITEM_ID}/raster-source")"

python3 - "${S3_ITEM_DETAIL}" "${S3_PRESIGN_JSON}" "${S3_RS_JSON}" "${S3_TEST_BUCKET}" "${TEST_DIR}/s3-disks" <<'PY'
import glob, json, os, sys, urllib.request

det = json.loads(sys.argv[1])
pre = json.loads(sys.argv[2])
rs = json.loads(sys.argv[3])
bucket = sys.argv[4]
s3_disks = sys.argv[5]

cog = next(a for a in det["assets"] if a["asset_key"] == "visual_cog")
ql = next(a for a in det["assets"] if a["asset_key"] == "quicklook")
assert cog["storage_backend"] == "S3_INTERNAL" and cog["href"].startswith(f"s3://{bucket}/cog/"), cog
assert ql["storage_backend"] == "S3_INTERNAL" and ql["href"].startswith(f"s3://{bucket}/quicklooks/"), ql
assert rs["path"].startswith(f"/vsis3/{bucket}/cog/"), rs
assert pre["storageBackend"] == "S3_INTERNAL" and "X-Amz-Signature=" in pre["url"], pre

# 验证预签名 URL 免密 Range 读取前 16 字节 TIFF 魔数
req = urllib.request.Request(pre["url"], headers={"Range": "bytes=0-15"})
with urllib.request.urlopen(req, timeout=10) as r:
    hdr = r.read()
    assert r.status == 206 and hdr[:4] == b"II*\x00", (r.status, hdr)

# 验证底层 4 盘纠删码目录中已自动伴随生成 .stac.json 自描述灾备身份证
item_id = det["item"]["id"]
sidecars = glob.glob(os.path.join(s3_disks, "disk1", bucket, "cog", "*", "*", f"{item_id}.stac.json", "xl.meta"))
assert len(sidecars) == 1, f"未在 S3 磁盘分片中找到伴随 .stac.json: {item_id}"
print(f"S3 归档、伴随 .stac.json 身份证、Daemon /vsis3/ 路径与预签名 Range 直读全部通过: item_id={item_id}")
PY

# 验证 S3 /vsis3/ 动态假彩色瓦片、快视图读取与“POSIX + S3 跨存储后端混合样本集动态镶嵌”
TMP_S3_TILE="$(mktemp)"
TMP_S3_QL="$(mktemp)"
TMP_HYB_TILE="$(mktemp)"
curl -fsS -o "${TMP_S3_QL}" "${S3_BASE_URL}/api/v1/items/${S3_ITEM_ID}/quicklook.webp"
curl -fsS -o "${TMP_S3_TILE}" "${S3_BASE_URL}/tiles/raster/${S3_ITEM_ID}/13/${TILE_X}/${TILE_Y}.webp?bands=4,1,2&stretch=auto"

HYB_DS_CODE="hybrid-posix-s3-$(date +%s)"
curl -fsS -X POST "${S3_BASE_URL}/api/v1/model/datasets" \
  -H "Authorization: Bearer ${CATALOG_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "{\"code\":\"${HYB_DS_CODE}\",\"name\":\"POSIX与S3混合镶嵌测试集\",\"task_type\":\"farmland\",\"item_ids\":[\"${ARCHIVE_ITEM_ID}\",\"${S3_ITEM_ID}\"],\"freeze\":true}" >/dev/null

curl -fsS -o "${TMP_HYB_TILE}" "${S3_BASE_URL}/tiles/dataset/${HYB_DS_CODE}/13/${TILE_X}/${TILE_Y}.webp?bands=1,2,3&stretch=auto"
python3 -c '
import sys
for p in sys.argv[1:]:
    b = open(p, "rb").read()
    assert len(b) > 32 and b[:4] == b"RIFF" and b[8:12] == b"WEBP", (p, b[:16])
print("GDAL /vsis3/ 动态假彩色瓦片与 POSIX+S3 双存储混合样本集镶嵌渲染验证通过")
' "${TMP_S3_QL}" "${TMP_S3_TILE}" "${TMP_HYB_TILE}"
rm -f "${TMP_S3_TILE}" "${TMP_S3_QL}" "${TMP_HYB_TILE}"

echo "==> 端到端冒烟测试全部通过！"
