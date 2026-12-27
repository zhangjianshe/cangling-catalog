# 03. 跨系统协议契约与 ImageBot 生态集成规范

本文档定义 `cangling-catalog` 与 ImageBot 既有基础设施（`cangling-gdal`、`cangling-tile`、`cangling-keeper`、`cangling-broker`、`cangling-daemon`）对接的精确接口契约与工程约束。

---

## 1. `cangling-gdal-core` Git 依赖规范

`cangling-catalog` 不在仓库内复制或修改 GDAL 底层绑定源码，统一在根 `Cargo.toml` 的 `[workspace.dependencies]` 中通过 **Git 依赖**固定提交哈希（`rev`）或版本标签（`tag`）引入 `cangling-gdal-core`：

```toml
[workspace.dependencies]
cangling-gdal-core = { git = "ssh://git@github.com/zhangjianshe/cangling-gdal.git", rev = "<pinned-commit-sha>" }
# 若上层 Crate 需直接共享 GDAL 原生类型，须与 cangling-gdal-core 保持完全相同的 georust/gdal rev，避免链接冲突
```

> **构建前置提醒**：
> 1. 确保 `cangling-gdal` 仓库已推送至团队统一的 Git 远端（GitHub `zhangjianshe/cangling-gdal` 或内网 `git.cangling.cn`），每次升级显式更新 `rev` 并纳入 `Cargo.lock`。
> 2. 编译与运行环境对齐 `cangling-base` 中的 `gdal-base`（GDAL ≥ 3.8 / 推荐 3.13，`pkg-config` + `libclang`），所有重投影、窗口裁切与图像编码均走进程内 `/vsimem`，**严禁 `Command::new("gdalwarp")` 拉起外部子进程**。

---

## 2. 自有瓦片输出与 `cangling-tile` 缓存协同契约

`cangling-catalog` **完全独立于 `cangling-map`**，自带栅格预览瓦片与景框矢量瓦片服务，并支持可选配置 `cangling-tile` 作为持久化瓦片缓存。

### 2.1 对外瓦片与预览路由及双轨图像格式准则

- **可视化预览层默认 `WebP`**：快视图与地图/三维地球动态浏览瓦片默认通过 `cangling-gdal-core` 进程内原生 `WEBP` 驱动（`QUALITY=82` + `-dstalpha` 透明通道）一步直出，自动消除卫星倾斜条带边缘的 `NoData` 黑三角并大幅节省网络带宽与 `cangling-tile` 缓存空间；同时保留 `.png` / `.jpg` 后缀按需兼容传统桌面 GIS 客户端。
- **AI 模型供数层强制无损 `PNG` / `GeoTIFF`**：面向模型训练切片（`/api/v1/model/items/{id}/patch`）与分类掩膜（Mask）默认使用 `PNG`（无损像素级保真），严禁默认使用有损 WebP 污染光谱特征或分类标签。

| 路由 | 用途 | 输出格式 | 说明 |
| :--- | :--- | :--- | :--- |
| `GET /api/v1/items/{id}/quicklook.webp` | 单景快视图直出 | `image/webp` | 原生带透明边界，16-bit 影像自动按整景 2%–98% 分位数拉伸 |
| `GET /api/v1/items/{id}/earth-overlay.png` | Keeper 三维地球北向上贴图 | `image/png` | 由 GDAL 重投影至 `EPSG:4326` 北向上透明 PNG（边长 `<= 2048px`） |
| `GET /tiles/raster/{item_id}/{z}/{x}/{y}.{ext}` | 单景实景动态栅格瓦片 | `webp` (默认推荐) / `png` / `jpg` | 支持 `bands=1,2,3\|4,1,2\|4\|ndvi:4,1\|ndwi:2,4\|sar_gray[:b]\|sar_inferno[:b]\|sar_cividis[:b]\|sar_water[:b]` 与 `stretch=auto\|s2\|sar\|sar_target\|sar_water\|minmax:min,max[,gamma]\|logminmax:min,max[,gamma]\|none` |
| `GET /tiles/dataset/{code_or_id}/{z}/{x}/{y}.{ext}` | 版本化数据集动态镶嵌瓦片 | `webp` (默认推荐) / `png` / `jpg` | PostGIS 空间裁剪命中景并按“最低云量优先 + 最新采集时间”像素级透明合成镶嵌，支持相同 `bands` / `stretch` 参数 |
| `GET /api/v1/items/{id}/stats` / `GET /api/v1/datasets/{code}/stats` | 辐射直方图与 COG 结构体检 | `application/json` | 支持整景 JSONB 缓存读取及可选 `?bbox=w,s,e,n` 当前视野局部统计（DRA），自动输出 256 桶线性/对数直方图、分位数与金字塔结构 |
| `GET /api/v1/items/{id}/probe` / `GET /api/v1/datasets/{code}/probe` | 原生 16-bit/Float32 像元探针 | `application/json` | 读取指定 `?lon=&lat=` 处中心像元与 `3×3` 邻域均值、光谱反射率/极化物理量及实时 `NDVI` / `NDWI` / SAR `dB` |
| `POST /api/v1/items/{id}/transect` / `POST /api/v1/datasets/{code}/transect` | 空间剖面线定量采样 | `application/json` | 沿折线等距测地采样 `16~256` 点，返回累积距离 `distance_m`、各波段原生值及衍生光谱指数/雷达后向散射断面 |
| `GET /tiles/footprints/{z}/{x}/{y}.pbf` | 全球/区域景框覆盖网 | `application/vnd.mapbox-vector-tile` | PostGIS `ST_AsMVT` 直出，支撑百万级景边界实时预览 |

### 2.2 对接 `cangling-tile` 缓存读写协议（可选配置）

通过环境变量控制：
- `CANGLING_TILE_URL`：例如 `http://127.0.0.1:7601`（为空时不启用远程瓦片缓存，仅使用进程内字节级 LRU）。
- `CANGLING_TILE_AUTH_TOKEN`：对应 `cangling-tile` 写入所需的 Bearer Token。
- `CANGLING_TILE_DATABASE`：默认 `catalog`。

**缓存键映射与交互时序**：
1. **样式确定性命名**：将 `(item_id, bands, stretch, resampling)` 规范化计算短哈希，构造 `cangling-tile` 的图层标识 `item_key = "{item_id}_{style_hash8}"`（默认真彩色为 `{item_id}_default`）。
2. **Read-Through（读穿透）**：
   - 收到栅格瓦片请求时，先请求 `GET {CANGLING_TILE_URL}/tiles/{database}/{item_key}/{z}/{x}/{y}.{ext}`；
   - 若返回 `200 OK`，直接零拷贝流式透传字节流给客户端；
   - 若返回 `404` 或连接超时（快速熔断，不阻塞预览），回退本地 `cangling-gdal-core` 实时从 COG 渲染瓦片。
3. **Write-Back（异步写回）**：
   - 实时渲染出的瓦片立即返回前端，同时投递至后台有界异步通道，调用 `cangling-tile` 的批量写入接口 `POST {CANGLING_TILE_URL}/api/v1/tiles/batch`（携带 `Authorization: Bearer <TOKEN>`）持久化缓存。

---

## 3. Agent MCP 接口规范（对接 `cangling-keeper`）

严格遵循与 `cangling-map` 及 `cangling-keeper` 相同的 **无状态 Streamable HTTP MCP** 实现规范：

- **端点**：`POST /mcp`（`Content-Type: application/json`，校验 `MCP-Protocol-Version` 支持 `2025-03-26`、`2025-06-18`、`2025-11-25`）。
- **安全边界**：默认拒绝未知浏览器 `Origin`（通过 `CATALOG_MCP_ALLOWED_ORIGINS` 配置白名单）；支持配置可选 Bearer Token 以访问受控私有资产；请求体上限 `32 KiB`。
- **绝对 URL 构造**：通过环境变量 `CATALOG_PUBLIC_BASE_URL` 构造返回给 Agent 的资源绝对地址，不信任请求头中的 `Host` / `X-Forwarded-Host`。

### 3.1 核心 MCP Tools 清单（共 6 项）

1. **`list_constellations_and_satellites`**：获取全局已登记的商业与开源遥感星座、卫星及设计分辨率字典。
2. **`search_catalog_items`**
   - **输入**：`bounds` (`[west, south, east, north]`) 或 `aoiGeojson`、`startDatetime`、`endDatetime`、`sensorType` (`OPTICAL` / `SAR` / ...)、`maxGsd`、`maxCloudCover`、`availabilityStatus`、`limit` (`1..=50`)。
   - **输出**（文本 JSON + `structuredContent`）：命中总数、每景核心元数据摘要、椭球交集覆盖面积 `overlapAreaKm2` 与 `aoiCoveragePct`、快视图 URL、动态瓦片模板 URL。**不包含复杂原始多边形顶点数组**。
3. **`get_catalog_item`**
   - **输入**：`itemId`（UUID 或 STAC ID）。
   - **输出**：完整 STAC 属性、挂载资产清单（`assets`）、各商业/开源渠道编目映射（`offerings`），以及完整原始景边界的独立下载端点 `footprintGeojsonUrl` + `footprintBytes` + `footprintSha256`。
4. **`inspect_item_quicklook`**
   - **输入**：`itemId`。
   - **输出**：返回 MCP 标准图像内容块（`type: "image"`, `mimeType: "image/webp"`，尺寸有界压缩）及拍摄参数摘要，供 Keeper 挂载的多模态视觉模型（VLM）直接验云和判读目标区域清晰度。
5. **`get_keeper_earth_overlay`**
   - **输入**：`itemId`。
   - **输出**：面向 Keeper `earth-workbench` 的 `EPSG:4326` 北向上重投影贴图参数（`overlayPngUrl`、有序四角 `earthImagePolygon: [[west,north],[east,north],[east,south],[west,south]]`、`footprintGeojsonUrl` 与 `recommendedCamera`），消除投影旋转影像直接贴图的几何配准失真。
6. **`create_model_dataset`**
   - **输入**：`code`、`name`、`taskType`、`itemIds`、`tileSize`、`overlap`、`freeze` (`bool`)。
   - **输出**：固化后的 `datasetId`、`itemCount`、`manifestUrl` 与 `manifestSha256`。

---

## 4. `cangling-keeper` 桌面端集成契约（数据输入、输出与地球预览）

重型数据本地输入输出统一集成至 **`cangling-keeper`** 工作站中，复用 Keeper 现有的本地文件系统访问能力、后台同步任务管理器与内嵌三维地球（`@cangling/earth`）：

### 4.1 重型数据输入（本地扫描 -> 断点续传导入）

```mermaid
sequenceDiagram
    participant K as Cangling Keeper (本地桌面端)
    participant C as cangling-catalog (控制与I/O接口)
    participant S as StorageBackend & Ingest Worker

    K->>K: 扫描本地影像文件/目录，计算文件大小与 SHA-256
    K->>C: POST /api/v1/ingest/sessions (文件名, 字节数, sha256)
    alt 库内已存在相同 SHA-256 资产
        C-->>K: 200 OK (秒传命中 existing item_id)
    else 需要上传
        C-->>K: 201 Created (job_id, upload_lease_token, received_offset)
        loop 分块流式断点续传 (如 16 MiB/chunk)
            K->>C: PATCH /api/v1/ingest/sessions/{job_id} (Content-Range + Lease)
            C->>S: 顺序写入 staging 临时文件并推进 offset
            C-->>K: 204 No Content (最新 offset)
        end
        K->>C: POST /api/v1/ingest/sessions/{job_id}/complete
        C->>S: 核对全量 SHA-256 -> 触发异步清洗/转COG/提快视图 -> 写入 PostGIS
        C-->>K: 202 Accepted (跟踪入库转换进度)
    end
```

### 4.2 重型数据输出（批量高速导出至本地磁盘）
1. 用户在 Keeper（通过界面勾选或通过 Agent 对话筛选）选定目标影像集或数据集，调用 `POST /api/v1/export/manifests` 获取带短期签名的导出清单（每项含 `download_url`、`file_size_bytes`、`checksum_sha256`、推荐相对保存路径）。
2. Keeper 复用内置的 **HTTP `Range` 断点续传下载器**：先写入 `.part` 临时文件，下载完成后核对 `SHA-256` 无误再原子重命名为正式 GeoTIFF/元数据文件，支持网络中断恢复与本地已存在同哈希文件自动跳过。

### 4.3 Keeper 三维地球联动预览
- Keeper 在检索列表或 Agent 回复卡片中点击某景影像时：
  - 加载 `footprintGeojsonUrl` 渲染精确景边界框；
  - 若为 `REMOTE_CATALOG`，使用 `quicklook.webp` + 四角坐标通过 `image-overlay` 贴地预览；
  - 若为 `LOCAL_ARCHIVE`，直接将 `/tiles/raster/{item_id}/{z}/{x}/{y}.webp` 挂载为地球动态影像图层（`tiles-overlay`），实现无损缩放查看。

### 4.4 远端编目按需异步拉取本地归档（`REMOTE_CATALOG` -> `LOCAL_ARCHIVE`）
- **触发端点**：`POST /api/v1/items/{item_id}/pull`（受管理员会话或 Bearer Token 保护）
  - 可选请求体：`{ "crop_bbox": [west, south, east, north], "prefer_multispectral": true }`
  - 服务端校验远端资产 URL（内置 SSRF 防护）、立即在 `ingest_jobs` 创建 `source_kind = 'REMOTE_PULL'` 任务并返回 `202 Accepted`（含 `job_id`）。
- **后台执行与进度可观测**：
  - 后台任务通过 128 KiB 分块断点续传 HTTP Range 代理拉取远端 COG（若识别到分离的 `red/green/blue[/nir]` 16-bit 波段则自动合成为多波段 GeoTIFF，支持按 `crop_bbox` 在线窗口裁切），实时将已拉取字节数回写 `ingest_jobs.received_bytes`。
  - 拉取完成后自动执行 `NORMALIZING`（转码标准 COG + 生成透明 WebP 快视图），原地将该条目升级为 `LOCAL_ARCHIVE` 并置任务状态为 `COMPLETED`。
  - 前端与客户端均可通过 `GET /api/v1/ingest/jobs` 或 `GET /api/v1/ingest/jobs/{job_id}` 实时轮询拉取进度。

---

## 5. 模型数据供给与 `cangling-daemon` 协同接口

### 5.1 在线 ROI / Patch 窗口直出（免整景下载训练/验证）
- **端点**：`GET /api/v1/model/items/{item_id}/patch`
- **参数**：
  - 空间窗口：`bbox=minx,miny,maxx,maxy&crs=EPSG:4326` **或** 像素窗口：`px=x,y,w,h`
  - 输出规格：`width=512&height=512&bands=1,2,3&format=gtiff|png|raw_f32`
- **实现**：服务端通过 `cangling-gdal-core` 直接按 COG 内部块索引定位读取对应窗口并在 `/vsimem` 编码返回，单次请求仅读取几十 KB ~ 数 MB 字节，支撑远程 GPU 训练节点高并发流式采样。

### 5.2 对接 `cangling-daemon` 推理流水线与成果回流
1. **标准 `RasterSource` 导出**：`GET /api/v1/model/items/{item_id}/raster-source` 直接返回与 `cangling-protocol::RasterSource` 字段严格一致的 JSON（`path`、`width`、`height`、`bands`、`crs`、`geotransform: [f64; 6]`），元数据来自入库时 `cangling-gdal-core` 实测结果，绝不猜测像素尺寸或投影。
2. **版本化数据集清单**：`GET /api/v1/model/datasets/{code}/manifest` 返回不可变的样本条目与标注资产列表（含 `SHA-256` 指纹），保障模型迭代评估前后一致。
3. **推理掩膜/解译成果回流**：`cangling-daemon` 完成建筑物、道路、耕地等推理后，可通过 `POST /api/v1/items/{item_id}/derived-assets` 将生成的掩膜栅格（Mask COG）或解译矢量挂载回原影像条目，立即复用同一套瓦片引擎在 WebUI 与 Keeper 地球上叠加审阅。


---

## 6. 行政区划检索、PostGIS 原生空间加速与多源接入接口

> **边界原则**：`cangling-catalog` 以同库 **PostGIS 原生表（`cc_admin_regions` + `cc_admin_region_subdivided`）** 作为首选高性能行政区划引擎，同时向下兼容 `cangling-map` 远端服务与本地只读 `admin.sqlite` 单文件兜底。

### 6.1 三级数据源解析优先级
1. **同库 PostGIS 原生引擎优先（`source = "postgis"`，`cc_admin_regions` 非空时自动激活）**：
   - 联想检索：通过 `GIN (search_grams)`（中文 1-gram/2-gram + 行政代码前缀）与 `GIN (search_text gin_trgm_ops)` 毫秒级检索省/市/县/乡/村五级区划。
   - 影像空间求交加速：前端或调用方在 `POST /api/v1/search` 与 `POST /api/v1/items/online-discover` 中直接携带 `admin_region_id`，服务端同库关联 `cc_admin_region_subdivided`（`ST_Subdivide(geom, 256)` 预切分网格）直接探测 `cc_imagery_items` 的 `GiST` 索引，免去数 MB 级复杂省市 GeoJSON 的跨网传输与实时解析。
2. **远端 `cangling-map` 次级联动（配置 `CANGLING_MAP_URL` 且 PostGIS 区划表为空时）**：
   - 联想检索调用 `POST {CANGLING_MAP_URL}/mcp`（工具 `search_administrative_regions`），边界拉取调用 `GET {CANGLING_MAP_URL}/api/admin/regions/{revision}/{id}/boundary.geojson`。
3. **本地只读 `admin.sqlite` 离线兜底（`CATALOG_ADMIN_SQLITE` 或自动探测 `/data/admin.sqlite` / `../cangling-map/data/admin.sqlite`）**：
   - 当 PostGIS 尚未导入区划且未配置 `CANGLING_MAP_URL` 时，只读查询 `admin_units` 表。

### 6.2 对外 REST 端点与多源导入工具契约
- `GET /api/v1/admin/regions/search?q=<keyword>&level=<optional>&limit=<1..30>`：
  - 按中文名称、行政区划代码（如 `410100`）或多词层级组合（如 `河南 鼓楼`）检索候选区划列表，返回 `id`、`region_id`、`name`、`admin_level`、`level_label`、`adcode`、`parent_label`、`bbox` (`[west, south, east, north]`) 及 `has_boundary`。
- `GET /api/v1/admin/regions/{id}/boundary?revision=<optional>`：
  - 返回该行政区的 `EPSG:4326` GeoJSON `MultiPolygon` 几何对象、真实椭球面积 `area_km2` 及包络框 `bbox`。
- `GET /api/v1/admin/regions/stats` / `POST /api/v1/admin/regions/import-batch` / `POST /api/v1/admin/regions/rebuild-subdivided`（管理员会话或机器 Bearer Token）：
  - 支持查看 PostGIS 各层级行政区划与切分网格统计、远程批量幂等 Upsert 区划记录及在线重建 `ST_Subdivide` 空间切分索引表。
- **CLI 多源导入子命令（`cangling-catalog import-admin-regions`）**：
  - 支持 `--sqlite <admin.sqlite>` 一键全量导入既有五级行政区划库，或 `--geojson <file.geojson|file.jsonl>`（可由 Shapefile / GeoPackage / FileGDB 经 `ogr2ogr -t_srs EPSG:4326` 转换）自定义字段映射导入权威政区矢量，并在数据库侧自动完成 `ST_MakeValid`、`::geography` 椭球面积归算与 `ST_Subdivide(geom, 256)` 切片构建。


### 6.3 本地未命中自动联网发现（Plan A）与全局联网策略控制
- **配置环境变量**：
  - `CATALOG_ALLOW_ONLINE_SEARCH`（布尔值，默认 `true`；部署时设为 `false` 即进入离线隔离锁定模式，全局禁止联网查询）；
  - `CATALOG_ONLINE_STAC_URL`（默认 `https://earth-search.aws.element84.com/v1/search`）；
  - `CATALOG_ONLINE_STAC_VENDOR`（默认 `EARTH_SEARCH`）；
  - `CATALOG_ONLINE_STAC_COLLECTIONS`（逗号分隔集合列表，默认 `sentinel-2-l2a,landsat-c2-l2`）。
- **全局策略查询与管理员切换接口**：
  - `GET /api/v1/settings/online-search`（同时内聚输出于 `/health`）：返回 `{ "deployment_allowed": bool, "runtime_enabled": bool, "effective_enabled": bool, "provider_vendor": "...", "collections": [...] }`。
  - `POST /api/v1/settings/online-search`（需管理员登录或机器 Token）：请求 `{ "enabled": bool }`，当 `deployment_allowed = true` 时更新并持久化全局开关；若 `deployment_allowed = false` 则返回 `409 Conflict` 拒绝开启。
- **按需联网补齐检索接口（`POST /api/v1/items/online-discover`）**：
  - 当客户端在已选定有界空间范围（如“孟州市”行政边界或 `bbox`，跨度受 `<= 25°` 保护）检索本地库返回 `0` 景，且 `effective_enabled = true` 时自动调用；
  - 服务端严格使用部署配置的 `CATALOG_ONLINE_STAC_URL`（不接受客户端传入任意 URL，杜绝 SSRF），按该区域的 `bbox`、采集时间区间与星座映射向外部公开目录拉取元数据、幂等写入 `imagery_items (REMOTE_CATALOG)`，随即用精确行政多边形 `intersects` 二次过滤并计算区域覆盖率返回。
