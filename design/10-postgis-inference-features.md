# 10 — 大规模 AI 解译矢量成果的 PostGIS 空间化存储、视口流式传输与在线修编架构

> 状态：实施中（2026-12-29）
> 关联文档：[02-metadata-schema-and-storage.md](./02-metadata-schema-and-storage.md)、[09-native-gsd-sliding-window-inference.md](./09-native-gsd-sliding-window-inference.md)

---

## 1. 背景与痛点

原生分辨率滑窗解译单次即可产出数千至数十万个高精度地块多边形（例如 194 km² 商河耕地即包含 `3,644` 图斑、`35.7 万` 顶点、`10.6 MB` GeoJSON）：
1. **传输瓶颈**：前端整包拉取十余 MB GeoJSON 文本耗时且易造成内存抖动；
2. **渲染瓶颈**：`ImageBot Earth` WASM 引擎存在单层 `polygon fill budget` / `GeoJSON mesh limit` 上限，整包送入或遇到顺时针绕序（CW）与复杂内孔时易触发剖分失败；
3. **编辑与分发**：整文件 GeoJSON 难以在浏览器端做单图斑删除/改类/顶点修编，也不便直接导入 QGIS/ArcGIS 编辑大范围成果。

---

## 2. 核心设计：PostGIS 空间主库 + 按需多格式分发

### 2.1 数据模型：`cc_inference_features`（迁移 `0036`）

严格遵循 `cc_` 命名规范与空间数据红线：

- **表名**：`cc_inference_features`
- **关键列**：
  - `feature_id UUID PRIMARY KEY DEFAULT gen_random_uuid()`
  - `asset_id UUID NOT NULL`（外键 `cc_inf_feat_asset_fk` 关联 `cc_dataset_assets(asset_id) ON DELETE CASCADE`）
  - `dataset_id UUID NOT NULL`（外键 `cc_inf_feat_dataset_fk` 关联 `cc_model_datasets(dataset_id) ON DELETE CASCADE`）
  - `class_id INTEGER NOT NULL DEFAULT 1`
  - `class_name TEXT`
  - `confidence DOUBLE PRECISION`
  - `area_m2 DOUBLE PRECISION NOT NULL DEFAULT 0`（统一基于 `ST_Area(geom::geography)` 椭球面积计算）
  - `geom GEOMETRY(MultiPolygon, 4326) NOT NULL`（入库时经 `ST_MakeValid` + `ST_ForcePolygonCCW` + `ST_CollectionExtract(..., 3)` + `ST_Multi` 强制合法化与 RFC 7946 逆时针绕序归一化）
  - `properties JSONB NOT NULL DEFAULT '{}'::jsonb`
  - `created_at / updated_at TIMESTAMPTZ`
- **索引**：
  - `idx_cc_inf_feat_geom_gist`：`USING GIST (geom)`（支撑毫秒级视口 `ST_Intersects` 与 `ST_AsMVT`）
  - `idx_cc_inf_feat_asset_area`：`(asset_id, area_m2 DESC)`（支撑远景优先返回主地块 LOD）
  - `idx_cc_inf_feat_dataset`：`(dataset_id)`

### 2.2 写入与存量资产懒回填（Lazy Backfill）

- **实时入库**：`api_complete_ai_inference_job()` 在保存 `VECTOR` 类型解译资产时，同步将全部多边形批量写入 `cc_inference_features`（同时仍保留原始 GeoJSON 归档于 S3/POSIX 作为冷备份）。
- **存量懒回填**：若前端请求视口图斑或 MVT 瓦片时，发现历史 `VECTOR` 解译资产尚未在 `cc_inference_features` 中建表数据（表计数为 0 但 `feature_count > 0`），后端自动从 S3/POSIX 读取原始 GeoJSON 一次性回填至 PostGIS，无需人工迁移脚本。

### 2.3 对外接口契约

| 接口 | 用途 | 核心机制 |
| --- | --- | --- |
| `GET /api/v1/model/datasets/{code}/assets/{asset_id}/features` | 前端视口流式拉取 | 参数 `bbox=w,s,e,n`、`simplify_deg`、`strip_holes=true|false`、`limit`（默认 200）；命中 GiST 索引按 `area_m2 DESC` 返回 `ST_SimplifyPreserveTopology` 抽稀后的 RFC 7946 CCW GeoJSON，单次响应仅 `20–120 KB`。 |
| `GET /tiles/dataset-asset/{code}/{asset_id}/{z}/{x}/{y}.pbf` | 标准 MVT 矢量瓦片 | 直接使用 PostGIS `ST_AsMVT` + `ST_AsMVTGeom(ST_Transform(geom, 3857), ST_TileEnvelope(z, x, y), 4096, 64, true)`，供 QGIS / MapLibre / WebGL 引擎百万级流式渲染。 |
| `PATCH /api/v1/model/datasets/{code}/assets/{asset_id}/features/{feature_id}` | 单图斑在线修编 | 支持修改 `class_id`、`class_name`、`geometry`（重算椭球面积）或 `properties`。 |
| `DELETE /api/v1/model/datasets/{code}/assets/{asset_id}/features/{feature_id}` | 单图斑一键删误检 | 删除指定误检图斑并同步更新 `cc_dataset_assets.feature_count`。 |
| `GET /api/v1/model/datasets/{code}/assets/{asset_id}/download?format=geojson\|gpkg\|fgb` | 多格式离线导出 | `geojson` 直接从 PostGIS 导出最新修编版本；`gpkg`（GeoPackage）与 `fgb`（FlatGeobuf）通过 `ogr2ogr` 实时转换输出，方便桌面 GIS 直接编辑或流式分析。 |

---

## 3. 前端交互升级

1. **告别整包拉取**：点击解译成果 👁 开关不再整包下载十余 MB GeoJSON，而是按当前地球视口 `bbox` + 相机高度对应的 `simplify_deg` 请求 `/features`（相机平移/缩放防抖 `200ms` 自动刷新当前视口）；
2. **在线快速修编**：点击地图上任意解译图斑后，底部选中提示条支持一键「删除误检图斑」并实时刷新视口；
3. **多格式下载**：成果行下载按钮默认支持下载 GeoJSON，并新增一键导出 `.gpkg`（GeoPackage）供 QGIS 深度编辑。
