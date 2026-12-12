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

echo "==> 端到端冒烟测试全部通过！"
