---
name: cangling-catalog
description: 连接 ImageBot 全局空间数据管理与编目中心 (cangling-catalog)，执行多源遥感时空检索、VLM 快视图看图验云、Keeper 三维地球北向上精确叠加预览、本地影像断点续传归档及版本化 AI 训练数据集固化。
---

# Cangling Catalog 空间编目与三维地球联动工作流

优先使用本轮实际声明的 `cangling-catalog` MCP 工具（Streamable HTTP `POST /mcp`）完成空间检索、看图判读与数据集组装；需要向 Keeper 三维地球叠加影像或执行大文件分片导入/导出时，配合 `earth-workbench` 工具与零依赖桥接脚本 `catalog_keeper_cli.py`。

## 1. 时空检索与多模态看图验云

1. **查询载荷字典**：调用 `list_constellations_and_satellites` 获取真实登记的星座与卫星标识，不猜测星座代号。
2. **精确时空与覆盖率检索**：调用 `search_catalog_items`，传入 WGS84 `bounds: [west, south, east, north]`、UTC `startDatetime` / `endDatetime`、`sensorType`（`OPTICAL` / `SAR`）、`maxGsd` 与 `maxCloudCover`。返回结果中的 `aoiCoveragePct` 为 PostGIS `::geography` 真实椭球交集覆盖率。
3. **VLM 视觉判读**：整景平均云量不代表目标区无云遮挡。对候选归档影像（`availabilityStatus == "LOCAL_ARCHIVE"`）调用 `inspect_item_quicklook({"itemId": "..."})`，直接读取返回的 `image/webp` 多模态图像块核验目标区域云影与清晰度。
4. **单景元数据与渠道核查**：调用 `get_catalog_item({"itemId": "..."})` 查看挂载的物理资产（`visual_cog`、`derived_mask` 等）与渠道编目映射（`offerings`）。

## 2. 在 Keeper 原生三维地球上精确配准叠加

严禁将未重投影的 UTM / 投影原始影像直接铺到经纬度外接矩形！应使用 `cangling-catalog` 提供的 `EPSG:4326` 北向上重投影透明贴图接口：

1. 调用 MCP 工具 `get_keeper_earth_overlay({"itemId": "..."})`。
2. 下载返回的 `footprintGeojsonUrl` 至当前 Keeper 项目 `resources/vectors/<stacId>.geojson`，调用 `earth_add_geojson_layer({"path": "resources/vectors/<stacId>.geojson"})` 叠加真实边界（支持跨 `±180°` 反子午线双多边形）。
3. 若返回 `supportsImageOverlay == true`：
   - 下载 `overlayPngUrl`（服务端已由 GDAL 重投影至 `EPSG:4326` 北向上、无数据区透明且边长 `<= 2048px`）至项目 `resources/images/previews/<stacId>.png`；
   - 直接使用返回的有序四角 `earthImagePolygon`（`[[west, north], [east, north], [east, south], [west, south]]`）调用 `earth_add_image_layer({"path": "resources/images/previews/<stacId>.png", "polygon": earthImagePolygon})`。
   - 若 `crossesAntimeridian == true`（`supportsImageOverlay == false`），说明影像跨越日期变更线，只加载矢量边界，不强行加载矩形贴图。
4. 使用返回的 `recommendedCamera` 调用 `earth_fly_to`，随后调用 `earth_get_view` 核对当前窗口 `online`、`sceneApplied`、`cameraApplied` 与 `layerReportCurrent`。

也可在授权命令行中一键暂存项目叠加资源：
```bash
python3 integrations/cangling-keeper/catalog_keeper_cli.py \
  --base-url "${CATALOG_URL:-http://127.0.0.1:7605}" \
  stage-earth "<itemId>" --project-dir .
```

## 3. 桌面端大文件断点续传导入与无损资产导出

- **断点续传导入本地 GeoTIFF**（自动计算 SHA-256 秒传查重、HMAC Lease 分片上传、自动转码 COG 与透明 WebP 快视图）：
  ```bash
  CATALOG_AUTH_TOKEN="<WRITE_TOKEN>" python3 integrations/cangling-keeper/catalog_keeper_cli.py \
    --base-url "${CATALOG_URL:-http://127.0.0.1:7605}" \
    upload /path/to/scene.tif --constellation SENTINEL-2 --satellite-id S2A
  ```
- **导出标准 COG 原图或无损 PNG 解译掩膜**（自动核验服务端 SHA-256）：
  ```bash
  python3 integrations/cangling-keeper/catalog_keeper_cli.py \
    --base-url "${CATALOG_URL:-http://127.0.0.1:7605}" \
    export-asset "<itemId>" --asset-key visual_cog -o data/scene_cog.tif
  ```

## 4. 版本化 AI 训练数据集固化

筛选确认高质量影像后，调用 MCP 工具 `create_model_dataset`（指定 `code`、`name`、`taskType`、`itemIds`、`freeze: true`），生成带不可变 `manifestSha256` 指纹的数据集快照，供下游训练管线或 `cangling-daemon` 批量解译直接拉取。
