# 04. 高分系列原始影像 (`cangling-data-gf`) GPU 预处理接入与多机分布式队列设计

## 1. 背景与设计目标

国产高分系列（`GF-1`、`GF-2`、`GF-6`、`GF-7` 等）原始 L1A 分发包通常以 `.tar.gz` / `.tgz` / `.tar` 压缩包或解包目录形式交付，内部包含无嵌入式投影坐标系的原始传感器几何 TIFF（`*-MSS*.tiff` 多光谱 + 可选 `*-PAN*.tiff` 全色）、有理多项式相机模型（`*.rpb` / `*_rpc.txt`）及产品元数据（`*.xml`），且原生轨道 RPC 通常存在 `15 ~ 60 m` 的系统定位偏移与瑞利大气雾霾。

为遵循 `AGENTS.md` 中的**解耦原则**与**空间时间数据红线**，重度像素计算算子独立封装于 `cangling-data-gf` 引擎，`cangling-catalog` 在入库层通过**“本机流式子进程 + 跨主机无状态 GPU Worker 队列”双模式**无缝衔接：

1. **自动识别高分原始包**：在客户端分片上传（`/api/v1/ingest/sessions`）、共享目录扫描（`/api/v1/ingest/scan-directory`）与自动盯盘（`AUTO_WATCH_DIR`）中自动识别：
   - `.tar.gz` / `.tgz` / `.tar` 高分原始景压缩包；
   - 含 `*.rpb` / `*_rpc.txt` 伴随文件的解包景目录（自动将同景 `MSS` 与 `PAN` 作为单一逻辑景整体入库，避免拆成两个缺 CRS 的待审核单文件）；
   - 携带同目录 `.rpb` 或内嵌 GDAL `RPC` 元数据域的单文件 L1A 栅格。
2. **双模式弹性调度**：
   - **本地直连模式（`CATALOG_GF_PREPROC_MODE=local`，默认）**：编目服务直接拉起本机 `cangling-data-gf run --json-progress --cog-compress zstd`，实时消费标准输出 JSON 进度流更新 `ingest_jobs.review_context`（`progress_pct`、`progress_stage`），完成后将产出的 `analytic_cog.tif`（16-bit 4 波段分析级 ZSTD COG）、`visual_cog.tif`（8-bit RGBA 真彩色 ZSTD COG）与 `quicklook.webp` 晋升归档至受管存储（`POSIX_SHARED` 或 `S3_INTERNAL`）。
   - **多机分布式 GPU Worker 模式（`CATALOG_GF_PREPROC_MODE=worker`）**：入库阶段仅将原始包归档并创建 `status = 'PENDING'`、`source_kind = 'GF_PREPROC'` 的待处理任务；部署在多台 GPU 服务器上的 `cangling-data-gf worker` 进程通过 HTTP 协调接口基于 PostgreSQL `FOR UPDATE SKIP LOCKED` 原子认领任务、上报进度心跳并回传预处理报告完成入库，实现跨机器线性水平扩展。

---

## 2. 环境变量配置契约

| 环境变量 | 默认值 | 说明 |
| :--- | :--- | :--- |
| `CATALOG_GF_PREPROC_BIN` | 自动探测 `PATH` 或同级构建产物 `cangling-data-gf` | `cangling-data-gf` 可执行文件路径 |
| `CATALOG_GF_PREPROC_MODE` | `local` | `local`（本机子进程实时预处理）或 `worker`（投递至分布式 `PENDING` 队列由多机 Worker 并发认领） |
| `CATALOG_GF_COMPUTE_DEVICE` | `auto` | 计算设备偏好：`auto`（优先独显 GPU，无 GPU 回退多核 CPU）、`gpu`、`cpu` |
| `CATALOG_GF_COG_COMPRESS` | `zstd` | 输出 COG 压缩算法：`zstd`（默认高速高压缩比 + GPU 金字塔单次写出）、`lzw`、`deflate` |
| `CATALOG_GF_DEFAULT_DEM` | 空（使用景平均高程） | 默认地形高程 DEM GeoTIFF 路径（如 SRTM 30m） |
| `CATALOG_GF_DEFAULT_REF_RASTER` | 空 | 默认几何精校正参考正射底图 GeoTIFF 路径（开启亚像素自动位置校准） |

---

## 3. 多机分布式 GPU Worker 协调 API 契约

所有协调接口均挂载在 `/api/v1/ingest/gf-preproc/*` 下，复用平台统一的写权限认证（Bearer `CATALOG_AUTH_TOKEN`、管理员会话或具备写权限的个人访问令牌）：

1. **`POST /api/v1/ingest/gf-preproc/enqueue`**：手动或外部流水线显式提交服务器可访问的高分原始包/目录路径入队（`status = 'PENDING'`, `source_kind = 'GF_PREPROC'`）。
2. **`POST /api/v1/ingest/gf-preproc/claim`**：
   - 请求体：`{ "worker_id": "gpu-node01-a1b2c3d4", "hostname": "gpu-node01", "gpu_adapters": ["NVIDIA GeForce RTX 4060 ..."], "device_preference": "auto" }`
   - 行为：使用 `SELECT ... FROM ingest_jobs WHERE status = 'PENDING' AND (source_kind = 'GF_PREPROC' OR (review_context->>'gf_queue')::boolean IS TRUE) ORDER BY created_at ASC FOR UPDATE SKIP LOCKED LIMIT 1` 原子认领任务，状态置为 `NORMALIZING`，并分配受管输出暂存目录。
   - 响应：有任务返回 `200 OK`（`ClaimedPreprocessJob` JSON），队列空闲返回 `204 No Content`。
3. **`POST /api/v1/ingest/gf-preproc/{job_id}/progress`**：
   - 请求体：`{ "worker_id": "...", "stage": "ortho_and_fuse", "percent": 54.0, "message": "..." }`
   - 行为：更新 `ingest_jobs.review_context` 中的 `progress_pct`、`progress_stage`、`gf_worker_id` 及 `updated_at` 心跳时间。
4. **`POST /api/v1/ingest/gf-preproc/{job_id}/complete`**：
   - 请求体：`{ "worker_id": "...", "success": true, "report": { ... }, "error": null }`
   - 行为：校验 `PreprocessReport` 与 `stac_item.json`，严格执行 `NormalizedFootprint` WGS84 `MultiPolygon` 空间红线校验，将 `analytic_cog`、`visual_cog`、`quicklook`、`raw_archive` 归档入库并原子更新 `imagery_items` + `imagery_assets`，将任务标记为 `COMPLETED`（失败则标记为 `FAILED` 并记录错误详情）。
5. **`GET /api/v1/ingest/gf-preproc/workers`**：查询近期活跃的分布式 GPU Worker 节点列表及最后心跳状态。

---

## 4. COG 内嵌 `CANGLING` 扩展 GeoTIFF Tag 自描述规范（`cangling.cog.v1`）

为保证单个处理后的 `analytic_cog.tif` 或 `visual_cog.tif` 在脱离同目录 `stac_item.json` / `.xml` 后仍具备完整的身份溯源、精确有效边界与精度质量背书，`cangling-data` 在未压缩暂存阶段（`TiledGeoTiffStaging`）向数据集与各波段注入三层扩展 Tag，并由 GDAL `COG` 驱动一次性流式打包进文件头前 `16 KB` 主 IFD 区（严禁在 COG 生成后以 `GA_Update` 追加以免破坏 `LAYOUT=COG` 头部结构）：

1. **第一层：TIFF 标准基线 Tag**
   - `TIFFTAG_SOFTWARE` (`305`)：`cangling-data/<ver> (<backend>)`
   - `TIFFTAG_DATETIME` (`306`)：采集时间 UTC（`YYYY:MM:DD HH:MM:SS`）
   - `TIFFTAG_IMAGEDESCRIPTION` (`270`)：单行人类可读摘要（含卫星、传感器、UTC 时间、GSD 与几何配准 RMSE）
2. **第二层：Dataset 级 `TIFF Tag 42112 (GDAL_METADATA)` 默认域 `CANGLING_*` 键值 + `CANGLING_JSON` 载荷**
   - **键名约束**：GDAL 底层 `Name=Value` 解析器同时以 `=` 和 `:` 分隔键值，故 TIFF Tag 键名统一采用大写下划线 `CANGLING_*`（QGIS / ArcGIS / `gdalinfo` 开箱可读），包括：`CANGLING_SCHEMA` (`1.0`)、`CANGLING_SCENE_ID`、`CANGLING_ASSET_ROLE`、`CANGLING_SATELLITE`、`CANGLING_SENSOR`、`CANGLING_PRODUCT_LEVEL`、`CANGLING_ACQ_TIME_UTC`、`CANGLING_GSD_M`、`CANGLING_AREA_KM2`、`CANGLING_CLOUD_COVER_PCT`、`CANGLING_OFF_NADIR_DEG`、`CANGLING_SUN_ELEV_DEG`、`CANGLING_SUN_AZIM_DEG`、`CANGLING_DEM_SOURCE`、`CANGLING_ELEV_MIN_MAX_MEAN_M`、`CANGLING_COREG_APPLIED`、`CANGLING_COREG_REF`、`CANGLING_COREG_INLIERS`、`CANGLING_COREG_RMSE_BEFORE_M`、`CANGLING_COREG_RMSE_M`、`CANGLING_PAN_SHARPEN`、`CANGLING_RADIOMETRIC`、`CANGLING_PROCESSOR`。
   - **`CANGLING_JSON` 结构化载荷**：内嵌符合 `AGENTS.md` 红线的紧凑 JSON（`< 3 KB`），包含精确 Level-0 四角有效边界 `footprint_epsg4326`（`EPSG:4326 [lon, lat]` `MultiPolygon`）、`bbox_epsg4326`、UTC 起止时间以及对齐 STAC 1.0+ 的 `properties`（`eo:*`、`view:*`、`cangling:*`）。
3. **第三层：Band 级逐波段光谱与辐射元数据**
   - 每个 `RasterBand` 写入可读 `Description`（如 `Blue (B1, 450-520nm)`）及默认域 `CANGLING_COMMON_NAME`、`CANGLING_WAVELENGTH_UM`、`CANGLING_FWHM_UM`、`CANGLING_BAND_RANGE_NM`、`CANGLING_UNIT`、`CANGLING_HAZE_FLOOR_DN`、`CANGLING_STRETCH_RANGE_DN`。
4. **`cangling-catalog` 自描述识别与 UI 联动**
   - 单文件 `.tif` 独立入库时，若探查到 `CANGLING_JSON`（且栅格四至未发生二次裁剪），自动无损恢复真实卫星/星座、UTC 采集时间、精确四角有效 `footprint`（消除外包矩形 `NoData` 黑边）、云量、侧摆角与全部 `cangling:*` 几何/高程精度属性；
   - 详情面板 **「数据文件」** 列表项自动提取并展示波段波长信息及 COG 内嵌几何配准精度徽标（如 `RMSE 2.25m`）。


---

## 5. 四波段云/云影检测（改进型 `MFC`）、自适应 `HOT` 薄云退霾与无损动态去云镶嵌规范

针对国产高分（`GF-1`、`GF-2`、`GF-6`、`GF-7` 等）仅具备 `[Blue, Green, Red, NIR]` 4 个波段（无短波红外与热红外波段）的载荷特征，采用 **「单景自适应 `HOT` 薄云退霾 + 无损伴生 `MFC` 软羽化云/云影掩膜 + 数据集动态 Porter-Duff 补洞镶嵌」** 双层架构：

1. **自适应 `HOT` 薄云/薄霾辐射校正（`DehazeMode::Auto | On | Off`，默认 `Auto`）**：
   - 在正射阶段同步统计 `64×64` 粗网格晴空暗目标分位数，拟合晴空蓝-红基线 $B_{\text{clear}} = a \cdot R + b$ 并提取空间平滑的过剩薄霾路径辐射场 $\Delta H(x,y) = \max(0, \text{HOT}_{P20}(x,y) - \text{HOT}_{\text{floor}})$（高斯核平滑尺度 `~300–500 m`，避免单栋高亮建筑或大棚局部失真；在不透明厚云核内自动衰减 $\Delta H \to 0$）。
   - 按瑞利/米氏波长散射比例（$\Delta B : \Delta G : \Delta R : \Delta \text{NIR} = 1.00 : 0.76 : 0.58 : 0.30$）在 Stage-6 流式分块内同步扣除薄霾路径辐射并补偿透射率对比度；完全晴空景 $\max \Delta H \approx 0$ 时自动跳过（零色偏）。
2. **改进型 `MFC`（Multi-Feature Combined）四波段厚云与云阴影检测 + 余弦软羽化掩膜（`cloud_mask.tif`）**：
   - 直接在内存 `~16–24 m` GSD 金字塔层执行：
     - **光谱联合初筛**：综合高四波段归一化亮度、低光谱色散（白度 Whiteness）、高 $\text{HOT}$ 偏移以及低 $|\text{NDVI}|$ / $|\text{NDWI}|$；
     - **空间尺度与边缘纹理防误判**：按物理面积剔除孤立高亮人工建筑（如 `< 0.012 km²` 的白色彩钢瓦厂房、塑料大棚），并结合内部高频边缘密度抑制规则亮屋顶误检；
     - **太阳几何投影云影配对**：读取元数据 `SolarAzimuth` 与 `SolarElevation`，沿反太阳方位角在云高 `0.4 ~ 5.5 km` 投影路径上匹配近红外（`NIR`）局部暗区（排除 `NDWI > 0.18` 的真实水体），锁定伴生云阴影；
     - **距离场余弦软羽化**：对厚云与云影向外膨胀 `~45 m` 并建立 `~75 m` 余弦渐变过渡带，输出单波段 `UInt8` ZSTD COG 伴生资产 `cloud_mask.tif`（`0` = 景外无效值 `NoData`；`2..=254` = 厚云/云影/羽化过渡权重；`255` = `100%` 晴空像素），不破坏 `analytic_cog.tif` 原始 `u16` 像素。
   - 同步计算像素级实测 `cangling:cloud_cover_measured_pct` 与 `cangling:cloud_shadow_pct` 注入 `CANGLING_*` GeoTIFF Tag、精度报告与 `eo:cloud_cover`（修正原始 XML 虚报 `0%` 或缺失云量的问题）。
3. **数据集动态无云软融合镶嵌与历史存量懒加载补全（`catalog-tile` `decloud=1`）**：
   - 单景预览默认展示完整原图；数据集多景镶嵌默认开启 `decloud=1`（可在地图顶部工具栏一键开关对比）：按 `sort_order ASC` 自顶向下执行 Porter-Duff `over` 软权重合成——晴空区（`255`）顶层直接占满并提前短路，厚云/云影区（`<= 16`）自动透明穿透并经余弦羽化带无缝融合下层无云历史影像；
   - **无黑洞兜底**：若某像素在所有重叠历史景中均为云区，自动回退保留晴空权重最高（云最薄）一景的真实像素，绝不产生黑洞；
   - **存量历史 COG 自动补全**：对早期已入库尚未携带 `*_cloud_mask.tif` 的本地 4 波段/3 波段 COG，首次去云镶嵌时自动从其内置金字塔层计算并原子落盘缓存伴生 `*_cloud_mask.tif`。


---

## 6. 演进说明：由高分专属预处理升级为全类型统一多流水线引擎

自 2026-12-24 重构起，`cangling-data` 已从仅处理高分 L1A RPC 原始包扩展为承接平台全量栅格入库的**统一多流水线处理引擎**（自动识别并路由 `L1_RPC_ORTHO`、`L2_MULTIBAND`、`ORTHO_RASTER` 三类流水线），`cangling-catalog` 进程内不再直接承担重型多波段合成与 COG 转码。完整职责边界、流水线路由矩阵与标准产物契约详见 [05-unified-data-pipeline-architecture.md](05-unified-data-pipeline-architecture.md)。
