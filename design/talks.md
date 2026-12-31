# Cangling Catalog 讨论与决策记录 (`talks.md`)

本文档按编号顺序精简记录项目演进过程中的每次讨论、架构权衡与关键结论。

---

### #001 — 建立讨论归档机制
- **日期**：2026-12-12
- **议题**：讨论记录规范化与 `AGENTS.md` 约束写入
- **结论与产出**：
  - 建立 `design/talks.md`，后续每次讨论均按递增编号精简记录核心议题与结论。
  - 将“每次讨论编号精简记录至 `design/talks.md`”写入 `AGENTS.md` 协作工作流规范。

### #002 — 新增远端版本发布脚本 (`release.sh`)
- **日期**：2026-12-12
- **议题**：一键发布至远端并自动递增修订版本号
- **结论与产出**：
  - 新增根目录 `VERSION`（初始基线 `0.1.0`）与可执行脚本 `release.sh`。
  - 每次执行 `./release.sh` 默认自动递增修订号（`patch`，亦支持 `minor`/`major` 与自定义发布说明），自动更新 `VERSION`、提交变更、创建 Git 附注标签 `vX.Y.Z` 并推送分支与标签至远端 `origin`。

### #003 — 全栈平台架构探讨（存储、预览、MCP、模型供数、WebUI 与桌面端）
- **日期**：2026-12-12
- **议题**：面向数据管理存储、在线预览、Agent MCP 服务、模型数据供给、WebUI 管理与桌面端重型数据 I/O 的整体技术架构选型
- **结论与建议草案**：
  - **架构范式**：采用**“控制流与数据流分离（Control Plane + Spatial Data Plane）+ 单一业务内核多协议暴露 + Web/Desktop 前端同源”**架构，避免 GB 级影像流经业务 API 网关。
  - **存储与处理底座**：`PostgreSQL + PostGIS`（元数据/时空索引） + `MinIO / S3`（原始归档、标准化 COG、快视图、模型样本包） + `Redis + Worker`（异步空间红线清洗、自动转 COG、快视图提取）。
  - **统一服务与多协议层（推荐 Python FastAPI 生态）**：同一领域内核对外提供：① 管理与直传签名 REST API；② 标准 `STAC API`；③ **MCP Server**（Streamable HTTP / stdio，面向 Agent 提供语义化时空检索、快视图多模态巡检与选景工具）；④ **Model Data Service & Python SDK**（基于 COG HTTP Range 按需裁切 Patch 流式喂数 + `GeoParquet/STAC` 版本化样本集快照）。
  - **分级空间预览服务**：快视图贴图（L1） + **TiTiler** 动态 COG 栅格瓦片与波段拉伸（L2） + **Martin** PostGIS MVT 矢量瓦片渲染百万级景框（L3）。
  - **双端交互层**：**WebUI**（React/Vue + MapLibre GL JS）负责可视化编目管理与调度；**桌面端**推荐 **Tauri v2（Rust 内核 + 复用 Web 前端组件）**，利用 Rust 处理本地大文件扫描预检、S3 多分片断点续传直传/高速批量导出及本地 GIS 软件联动。

### #004 — 后端核心语言路线确认：转向 Rust 编译型同构架构
- **日期**：2026-12-12
- **议题**：评估采用编译型语言 Rust 作为核心架构语言（结合团队已有大量 Rust 模块背景）
- **结论与架构演进**：
  - **强烈推荐以 Rust 作为核心主力语言**：契合团队现有 Rust 模块积累，具备单二进制轻量交付、极高并发吞吐与内存安全优势。
  - **跨端编译级同构复用（Rust Workspace）**：服务端（`Axum`）、异步入库 Worker、MCP 服务（`rmcp`）、桌面端（`Tauri v2`）甚至未来的模型高速加载 SDK（`PyO3`）可共享同一套核心 Crate（领域模型、STAC 契约、空间红线校验、S3 分片传输协议）。
  - **空间与栅格分工策略**：
    - 轻量端（桌面端 Tauri）：使用纯 Rust 生态（`geo`、`tiff`、`quick-xml`、`aws-sdk-s3`）做本地头文件/XML 解析、预检与分片直传，保持客户端安装包零重型 C++ 动态库依赖。
    - 服务端/Worker：结合纯 Rust 云原生库（`h3o`、`stac`、`async-tiff`、`object_store` 实现极速 COG Range 动态瓦片预览与模型 Patch 喂数）与 `gdal` crate（绑定系统 `libgdal` 处理异构卫星原图转 COG）。

### #005 — ImageBot 既有项目全景盘点与架构对齐收敛
- **日期**：2026-12-12
- **议题**：全面扫描团队既有 20+ 个关联项目仓库，提炼工程基因并收敛 `cangling-catalog` 融合架构方案
- **既有资产关键发现**：
  1. **空间与地图底座（Rust）**：已有 `cangling-gdal`（GDAL 3.13 进程内 `/vsimem` 封装 `cangling-gdal-core`）、`cangling-map`（Rust+Axum OGC WMS/WMTS/3DTiles 服务，已内置 `2025-06-18` Streamable HTTP `/mcp` 接口与影像瓦片仓）、`cangling-tile`（集中式 `.s` 分片瓦片缓存服务）。
  2. **桌面端、地球与 Agent 宿主（Rust）**：已有 `cangling-keeper`（跨 Windows/Linux 的单二进制 Rust+Axum 本机工作站，内置 ReAct Agent、MCP 客户端、大文件 Range 断点续传/SHA-256 校验与内嵌三维地球）及 `cangling-desktop`（`wgpu` 原生+WASM 三维地球引擎）。
  3. **算力调度与消息底座（Rust）**：已有 `cangling-broker`（替代 Kafka/ZK 的轻量 gRPC+MQTT 消息队列与 Leader 租约选举服务）、`cangling-daemon`（基于 `cangling-gdal-core` 的昇腾/海光/NVIDIA 遥感切片推理节点）及 `cangling-brain`。
  4. **工程与部署基因**：极简中间件（核心库已有 `PostgreSQL 17 + PostGIS`，共享存储以 **本地目录 / NFS / Samba** 为主，拒绝无谓引入 Redis/Kafka/Mongo）、单二进制内置原生 HTML/ESM WebUI（`rust-embed` + 离线 OpenLayers/Earth，三层鉴权隔离 `公开读 / Bearer Token 或 HMAC 租约机器接口 / Cookie 管理员后台`）、`hub.cangling.cn`（Zot `amd64+arm64`）+ `cangling-update` 离线交付体系。
- **架构收敛结论**：
  - 放弃引入外部异构重组件（无需额外引入 Python TiTiler、Redis、MinIO 强依赖或重型 Electron/Tauri 前端构建链），完全融入 ImageBot 原生 Rust 体系：
  - **直接复用** `cangling-gdal-core`（元数据提取、重投影、COG/快视图生成、在线窗口裁切预览与模型喂数）、对接 `cangling-broker`（异步入库任务分发与事件广播）、按需联动 `cangling-tile` / `cangling-map`（预览瓦片缓存与图层发布）、无缝对接 `cangling-keeper`（MCP 协议规范对齐 + 桌面端重型数据 I/O 协同）与 `cangling-daemon`（向多算力解译流水线直供标准 `RasterSource` 与样本切片）。

### #006 — 敲定三大核心集成边界并正式落盘架构设计规范
- **日期**：2026-12-12
- **议题**：确认 `cangling-gdal` 依赖方式、桌面端落地载体以及与 `cangling-map` / `cangling-tile` 的边界划分
- **最终决策与产出**：
  1. **`cangling-gdal-core` 引用方式**：采用 **Git 依赖**（固定 `rev`/`tag`）引入，不内置源码拷贝，编译/运行遵循进程内 GDAL `/vsimem` 规范。
  2. **桌面端载体**：重型本地数据分片断点续传导入、批量导出及三维地球选景预览统一**集成至 `cangling-keeper`** 中，`cangling-catalog` 提供配套的 HMAC 租约传输 API 与 Streamable HTTP `POST /mcp` 服务，并自带 `rust-embed` 管理 WebUI。
  3. **瓦片输出与缓存边界**：**完全独立于 `cangling-map`**，由 `cangling-catalog` 自有瓦片模块直接负责动态栅格瓦片（XYZ）与景框矢量瓦片（MVT）渲染输出，并支持通过配置可选接入 **`cangling-tile`** 作为持久化 Read-Through / Write-Back 瓦片缓存。
  4. **文档同步产出**：更新了 `design/01-system-architecture.md`、`design/02-metadata-schema-and-storage.md`、`design/README.md` 与 `README.md`，新增了 `design/03-protocols-and-ecosystem-integration.md` 详细定义跨系统接口契约。

### #007 — 发布 v0.1.1 架构与协议设计基线版本
- **日期**：2026-12-12
- **议题**：执行首次版本发布，将总体架构、存储模型与 ImageBot 生态集成协议规范归档至远端仓库
- **结论与产出**：
  - 执行 `./release.sh` 递增修订号至 `v0.1.1`，完成设计先行阶段的基线打标与远端同步。

### #008 — 初始化 Phase 1 Rust Cargo Workspace 工程骨架与 PostGIS 迁移脚本
- **日期**：2026-12-12
- **议题**：落地 Phase 1 八模块 Cargo Workspace、PostGIS 分区建表与全球星座字典迁移脚本
- **结论与产出**：
  - 建立 `migrations/0001_init_catalog_schema.sql`（核心表、年度范围分区、GiST/GIN 索引、`ingest_jobs`、`model_datasets`）与 `0002_seed_constellations_and_satellites.sql`（国内外主流商业与开源星座/卫星字典初始化）。
  - 落地 8 个 Workspace Crates：`catalog-core`、`catalog-geo`（含跨 `±180°` 反子午线切分与椭球真实面积计算）、`catalog-storage`、`catalog-tile`（Git 依赖 `cangling-gdal-core` 进程内 `/vsimem` 渲染 + `cangling-tile` Read-Through/Write-Back 缓存）、`catalog-ingest`、`catalog-mcp`（`2025-06-18` Streamable HTTP MCP）、`catalog-model`（在线 Patch 裁切 + `cangling-daemon` `RasterSource` 导出）及 `catalog-server`（Axum 0.8 + `rust-embed` 内置管理 WebUI + Keeper HMAC 断点续传接口）。
  - 升级 `release.sh` 支持同步递增 `VERSION` 与 `Cargo.toml` 版本号并在发布前自动执行 `cargo check` 与 `cargo test` 预检。

### #009 — 提交推送 `cangling-gdal` 至远端仓库并切换真实 Git 依赖
- **日期**：2026-12-12
- **议题**：将 `cangling-gdal` 推送至 `origin` (`git@github.com:zhangjianshe/cangling-gdal.git`) 并解除本地开发期源镜像
- **结论与产出**：
  - 在 `cangling-gdal` 中补充 `.gitignore` 排除运行期 `vector-projection-cache/`，验证 9 项单元测试通过后提交并推送至 `origin/main`（commit `d5db6c0718970a5d3a90e0f5c62eff12b5051903`）。
  - 移除 `cangling-catalog` 本地临时源映射，将 `Cargo.toml` 与 `Cargo.lock` 中的 `cangling-gdal-core` 正式锁定至远端最新提交 `d5db6c0718970a5d3a90e0f5c62eff12b5051903` 并通过全量测试校验。

### #010 — 建立 `test/` 本地隔离集成测试环境 (Docker Compose + 端到端冒烟脚本)
- **日期**：2026-12-12
- **议题**：构建包含 PostGIS、`cangling-tile` 与 `cangling-broker` 的本地一键测试环境
- **结论与产出**：
  - 新增 `test/docker-compose.yml` 与 `test/.env.example`，使用团队标准镜像 `hub.cangling.cn/cangling/postgis:17`、`cangling-tile:latest`、`cangling-broker:latest`，默认映射至隔离端口（`15432`、`17601`、`17500/17501`）避免与宿主机已有容器冲突。
  - 新增 `test/smoke-test.sh` 与 `test/README.md`，自动串联验证 PostGIS 分区迁移、星座字典初始化、跨 `±180°` 反子午线入库清洗、`::geography` 真实椭球交集覆盖率检索、MVT 景框矢量瓦片直出以及 `POST /mcp` (`2025-06-18`) 调用。

### #011 — Phase 1 后续研发优先级与迭代路线梳理
- **日期**：2026-12-12
- **议题**：在 Workspace 骨架与 Compose 测试环境就绪后，规划下一阶段高价值落地顺序
- **建议演进顺序**：
  1. **里程碑归档（`v0.1.2`）**：先将 Phase 1 八模块代码、PostGIS 迁移与 `test/` 环境发布打标。
  2. **打通“真实 GeoTIFF 入库 → 自动转 COG/快视图 → 动态瓦片与 `cangling-tile` 缓存”全链路（最高技术优先级）**：将上传会话持久化至 `ingest_jobs` 表，补齐 GDAL 实测 `RasterMeta`（CRS/`geotransform`/四角转 WGS84 边界）、自动生成 COG 与 `quicklook.webp`，跑通真实栅格瓦片输出与 `cangling-tile` 读写缓存闭环。
  3. **完善模型数据集与多模态 MCP 工具**：落地 `model_datasets` 版本冻结/清单导出、推理掩膜回流接口，以及面向 VLM 看图验云的 `inspect_item_quicklook` MCP 工具。
  4. **升级内置地图可视化管理 WebUI**：引入管理员 Cookie 登录鉴权（对齐 `cangling-tile`/`cangling-broker`）与离线地图预览（叠加 MVT 景框、快视图与动态栅格瓦片）。
  5. **首批实用数据接入器（Connectors）**：优先实现“内网 NFS/Samba 共享目录存量影像批量扫描入库器”与“开源 Sentinel-2 STAC 增量采集连接器”。
  6. **`cangling-keeper` 联动与容器化交付**：补齐双架构 `Dockerfile` 推送 `hub.cangling.cn`，并在 `cangling-keeper` 中接入 Catalog MCP 与本地大文件上传/导出面板。

### #012 — 发布 v0.1.2 并打通真实栅格入库转 COG、快视图、动态瓦片缓存与模型切片全闭环
- **日期**：2026-12-12
- **议题**：发布 `v0.1.2` Phase 1 基线，随后落地真实 GeoTIFF 分片上传 → PostGIS `ingest_jobs` 持久化 → 进程内转 COG / WebP 快视图 → 动态栅格瓦片与 `cangling-tile` 缓存 → 在线模型 Patch 全链路
- **结论与产出**：
  - 执行 `./release.sh` 将 Phase 1 工程基线发布打标为 **`v0.1.2`**。
  - 在 `catalog-storage` 中落地 `ingest_jobs` 表持久化、同 SHA-256 资产秒传查重与多资产原子入库。
  - 在 `catalog-ingest` 中实现真实栅格进程内 GDAL 元数据实测（强制 `TraditionalGisOrder` 防经纬度轴翻转）、四边采样重投影至 WGS84、实测中心像元米制 GSD、GDAL `COG` 驱动转码以及 `/vsimem` WebP 快视图生成。
  - 在 `catalog-server` 中上线数据库驱动的断点续传、秒传查重、自动入库以及 `/api/v1/items/{id}/quicklook.webp` 接口，并在 `test/smoke-test.sh` 中用真实 `EPSG:32649` GeoTIFF 端到端实测通过快视图、动态瓦片回写 `cangling-tile` 缓存命中、`DaemonRasterSource` 与在线模型 PNG Patch 裁切全流程。

### #013 — 图像与瓦片输出格式权衡：WebP vs PNG
- **日期**：2026-12-12
- **议题**：评估编目中心在快视图、动态地图瓦片与 AI 模型供数场景下使用 WebP 还是 PNG 更优
- **结论与规范建议**：
  - **不做一刀切，采用“按消费端分级双轨制”**：
    1. **可视化预览层（快视图、地图/地球动态瓦片、VLM 视觉 MCP）默认首选 `WebP`**（保留 `.png` URL 后缀按需兼容老旧 GIS 软件）：兼具 **Alpha 透明通道**（可彻底消除卫星倾斜条带边缘的 NoData 黑三角，这是 JPEG 做不到的）与 **高压缩率**（相比 PNG 缩减 50%~80% 体积，大幅节省网络带宽及 `cangling-tile` SQLite 分片与内存 LRU 容量），且 `cangling-desktop`、`cangling-tile`、`cangling-keeper` 均已原生支持 WebP。
    2. **AI 模型训练/推理层（模型 Patch 切片、分割分类掩膜 Mask）强制默认 `PNG`（8-bit 无损 RGB/标签掩膜）或 `GeoTIFF`（多波段/16-bit 原始定量值）**：严禁对模型输入和类别标签使用有损 WebP，避免色度下采样与边缘伪影破坏光谱特征或篡改类别 ID。
  - **后续性能优化点**：可在 `cangling-gdal-core` 中直接开放 GDAL 3.13 原生 `WEBP` 驱动（或直传 RGBA 缓冲编码），省去“GDAL 编 PNG 再转 WebP”的二次编解码开销。

### #014 — 在 `cangling-gdal` 与 `cangling-catalog` 中落地原生 GDAL WebP 直出与透明边界支持
- **日期**：2026-12-12
- **议题**：按“预览默认 WebP + 模型默认无损 PNG”双轨策略，消除二次 PNG→WebP 编解码开销并支持单波段/多光谱透明黑边
- **结论与产出**：
  - 在 `cangling-gdal` (`cangling-gdal-core` / `cangling-gdal-cli`) 中新增 `ImageFormat::Webp`，通过进程内 GDAL `WEBP` 驱动（`QUALITY=82` + `-dstalpha`）一步直出带透明通道的 WebP（自动兼容 1 波段 SAR/全色、3 波段 RGB、4+ 波段多光谱及非 8-bit 拉伸），推送至 `origin/main`（commit `9b368216580234f1848b91d0b81ddfb3053f0233`）。
  - 升级 `cangling-catalog` 锁定最新 `cangling-gdal-core` 提交，移除 `catalog-tile` 中冗余的 PNG 解码转 WebP 流程，实现快视图与动态预览瓦片的原生一步直出，并同步更新 `design/03-protocols-and-ecosystem-integration.md`。

### #015 — 核心栅格与原生 WebP 闭环完成后的下一阶段推进建议
- **日期**：2026-12-12
- **议题**：确定核心栅格数据面跑通后的下一步研发重点
- **建议推进路线**：
  1. **先执行 `./release.sh` 发布 `v0.1.3`**：固化“真实 GeoTIFF 入库转 COG + 原生透明 WebP + `cangling-tile` 缓存协同”里程碑。
  2. **阶段 A（推荐优先：补齐后端数据接入与 AI/MCP 完整闭环）**：
     - 实现 **共享目录递归批量扫描入库（`SHARED_DIR_SCAN` API + CLI 子命令）**，直接纳管内网 NFS/Samba 存量影像；
     - 补齐 `catalog-mcp` 中的 **`inspect_item_quicklook`**（返回多模态 `image/webp` 块供 VLM 看图判云）与 **`create_model_dataset`**；
     - 落地 `model_datasets` 版本固化、Manifest 导出及 `cangling-daemon` 推理掩膜回流挂载接口（`derived-assets`）。
  3. **阶段 B（紧随其后：升级离线 OpenLayers 地图可视化管理 WebUI + 管理员登录鉴权）**：
     - 复用团队离线 OpenLayers 资源与 `argon2` Cookie 会话鉴权，在内置控制台实现地图框选检索、景框渲染、快视图/动态实景瓦片在线叠加预览、目录扫描触发与数据集管理。
  4. **阶段 C（生态交付）**：外部卫星 STAC Connector、多架构 `Dockerfile` 以及 `cangling-keeper` 桌面端导入/导出与三维地球联动集成。

### #016 — 发布 v0.1.3 并完成阶段 A（共享目录批量扫描入库 + 视觉 MCP + 模型数据集与推理掩膜回流）
- **日期**：2026-12-12
- **议题**：发布 `v0.1.3` 后，补齐内网共享目录批量扫描、多模态看图 MCP 工具、模型数据集版本冻结与推理解译掩膜回流闭环
- **结论与产出**：
  - 发布并推送 **`v0.1.3`** 里程碑（Commit `132df5f`）。
  - **共享目录递归批量扫描入库（`SHARED_DIR_SCAN`）**：新增 `cangling-catalog scan <dir>` CLI 子命令与 `POST /api/v1/ingest/scan-directory` 接口（含 `CATALOG_SCAN_ALLOWED_ROOTS` 根目录白名单防越界校验、单文件异常隔离与 SHA-256 幂等跳过）。
  - **多模态视觉与数据集 MCP 工具**：在 `POST /mcp` 中新增 `inspect_item_quicklook`（返回 `image/webp` 多模态图像内容块供 VLM 看图判云）与 `create_model_dataset`（创建并冻结版本化数据集）。
  - **模型数据集与推理解译回流 API**：上线 `GET/POST /api/v1/model/datasets`、`POST .../freeze`、`GET .../manifest`（含确定性 `manifest_sha256` ETag）以及 `POST /api/v1/items/{id}/derived-assets`（强制拦截对 `role=labels` 使用有损 WebP，保障分类掩膜无损保真，并自动关联至数据集 Manifest）。

### #017 — 发布 v0.1.4 并完成阶段 B（Argon2 管理员会话鉴权 + 离线 OpenLayers 地图可视化管理控制台）
- **日期**：2026-12-12
- **议题**：继续推进阶段 B，发布 `v0.1.4` 固化阶段 A 后端闭环后，落地三层安全鉴权与内嵌式离线 OpenLayers 空间资产可视化控制台
- **结论与产出**：
  - 发布并推送 **`v0.1.4`** 里程碑（Commit `8bc30f2`）。
  - **三层安全鉴权闭环（`0003_admin_auth_tables.sql` + `AdminAuthService`）**：新增 `admin_users` 与 `admin_sessions` 表（并同步更新 `design/02-metadata-schema-and-storage.md`）；支持 `CATALOG_ADMIN_PASSWORD` 幂等引导与 `cangling-catalog reset-password` 子命令；提供 `GET /api/v1/auth/status`、`POST /api/v1/auth/login`（4 路并发限流 + 400ms 失败延时 + `HttpOnly; SameSite=Strict` 会话 Cookie）与 `POST /api/v1/auth/logout`；后台写接口统一支持“浏览器管理员 Cookie 或机器间 Bearer Token”双轨鉴权，前端零机器密钥暴露。
  - **离线 OpenLayers 地图管理控制台（`crates/catalog-server/web/`）**：通过 `rust-embed` 内嵌离线 `ol.js` / `ol.css`，默认提供纯离线 WGS84 经纬网暗色画布（可选配置内网/在线 XYZ 底图）、PostGIS `ST_AsMVT` 全球景框矢量网图层、地图矩形框选 AOI、选中景透明 `WebP` 快视图叠加、本地归档景动态 COG `WebP` 瓦片图层与透明度调节，以及“时空检索 / 入库与目录扫描 / 版本化模型数据集 / 星座字典与协议配置”四大工作台面板。
  - **全量质量门禁与九阶段冒烟验证**：`cargo clippy -- -D warnings`、17 项单元测试及 `test/smoke-test.sh` 全 9 阶段实测全部通过。

### #018 — 发布 v0.1.5 并完成阶段 C（外部 STAC 幂等同步连接器 + 生产容器化 Dockerfile + Cangling Keeper 桌面与三维地球集成）
- **日期**：2026-12-13
- **议题**：发布 `v0.1.5` 固化阶段 B 后，完成阶段 C 生态交付与生产容器化收官
- **结论与产出**：
  - 发布并推送 **`v0.1.5`** 里程碑（Commit `41dd447`）。
  - **外部标准 STAC 目录幂等同步连接器（`crates/catalog-ingest/src/stac_sync.rs`）**：实现 `POST /api/v1/ingest/sync-stac` 接口、`cangling-catalog sync-stac` CLI 子命令及 Web 控制台同步卡片；兼容 Element84 Earth Search / Planetary Computer 等 STAC 1.0+ `/search` 服务，内置云元数据地址 SSRF 拦截、反子午线 `±180°` 自动切分、椭球面积计算、`canonical_hash` 同景归并（严格保护既有 `LOCAL_ARCHIVE` 与本地 `POSIX_SHARED` 资产不被远端条目降级覆盖），并幂等维护 `imagery_offerings (vendor_code, vendor_scene_id)` 商业/开源渠道映射。
  - **生产级容器化构建体系（`Dockerfile` + `tools/install-gdal-prefix.sh`）**：编写开启 `GTiff` + `COG` + `WEBP` + `PNG` + `JPEG` 驱动的私有精简 GDAL 3.10.3 编译脚本与多阶段非特权（`uid=10001`）生产 `Dockerfile`（支持 BuildKit `--mount=type=ssh` 与内置 `HEALTHCHECK`）。
  - **桌面端 `cangling-keeper` 集成套件（`integrations/cangling-keeper/`）**：服务端新增 `GET /api/v1/items/{id}/earth-overlay(.png)` 与第 6 个 MCP 工具 `get_keeper_earth_overlay`（输出经 GDAL 重投影的 `EPSG:4326` 北向上透明 PNG 贴图与有序四角 `earthImagePolygon`，100% 匹配 Keeper `earth-workbench` 规范）；提供零第三方依赖 Python 标准库桥接客户端 `catalog_keeper_cli.py`（支持 `upload` 断点续传、`stage-earth` 三维地球资源暂存、`export-asset` SHA-256 校验导出）、Keeper 专用技能包 `SKILL.md` 与 `mcp-server.json`。
  - **十阶段全链路冒烟验证**：全工作区 `cargo clippy -- -D warnings`、19 项单元测试及 `test/smoke-test.sh` 全 10 阶段实测全部通过。

### #019 — 核验 `cangling-base` 中的 `harbor.cangling.cn:22002/cangling/gdal-base` 基础镜像兼容性
- **日期**：2026-12-13
- **议题**：检查 `cangling-base/gdal-base` 构建的 `harbor.cangling.cn:22002/cangling/gdal-base:v4.2.35` 镜像是否满足 `cangling-catalog` 的编译与运行要求
- **核验结论**：
  - **核心能力 100% 满足且超出需求**：该镜像基于 Ubuntu 22.04.5 LTS（`GLIBC 2.35`）源码编译了完整版 **GDAL 3.13.0**（`libgdal.so.39.3.13.0`），同时保留了 `/usr/local/include/gdal.h`、`/usr/local/bin/gdal-config` 与 `/usr/local/lib/pkgconfig/gdal.pc`（满足 `gdal-sys` `bindgen` 编译），内置 `GTiff`、`COG`（含 `LIBDEFLATE`/`ZSTD`）、**`WEBP`**、`PNG`、`JPEG`、`MEM`、`GeoJSON`、`GPKG`、`ESRI Shapefile`、`MVT` 以及额外的 `JP2OpenJPEG`（原生支持 Sentinel-2 `.jp2`）与 `HDF5`/`NetCDF` 驱动和中文字体，容器内实测 `EPSG:32649 -> EPSG:4326` 透明 `WEBP` 与 `COG` 转码全部通过。
  - **两项工程对接注意事项**：① Builder 与 Runtime 阶段须**同源基于 `gdal-base:v4.2.35`（Ubuntu 22.04 / `GLIBC 2.35`）**，不可混用 Debian 12 Bookworm（`GLIBC 2.36`）构建阶段，且在 Builder 中显式安装 `clang libclang-dev pkg-config` 并设置 `PKG_CONFIG_PATH=/usr/local/lib/pkgconfig`；② 显式指定版本标签 `:v4.2.35` 并在 Runtime 阶段切换为非特权用户运行。

### #020 — 评估 `gdal-base` 升级至 Ubuntu 26.04 LTS (`resolute`) 及最新 `rustc` 兼容性
- **日期**：2026-12-13
- **议题**：评估将 `cangling-base/gdal-base` 升级至 Ubuntu 26.04 LTS 的可行性，以及对新版 `rustc`（Rust Edition 2024 / `rustc 1.99.x`）的支持情况
- **评估结论**：
  - **完全可行且更适配最新 `rustc`**：经本机已缓存的 `Ubuntu 26.04.1 LTS (resolute)` 镜像实测，其搭载 `GLIBC 2.43`、`PROJ 9.7.1`（`libproj25`）、`GEOS 3.14.1`（`libgeos-c1t64`）、`libtiff6 4.7.0`、`libwebp7 1.5.0` 与新版 `libclang`，不仅通过 `rustup` 100% 原生支持最新 `rustc`（如本机 `rustc 1.99.1` 及 Rust Edition 2024），系统自带工具链也全面进入 Edition 2024 世代，对 `gdal-sys` `bindgen` 头文件解析兼容性更佳。
  - **`gdal-base/Dockerfile` 升级需同步修改的 4 项包名与环境迁移**：① Runtime 动态库需适配 `t64` 与新 SONAME（`libproj22 -> libproj25`、`libtiff5 -> libtiff6`、`libgeos-c1v5 -> libgeos-c1t64`、`libpng16-16 -> libpng16-16t64`、`libcurl4 -> libcurl4t64`、`libxml2 -> libxml2-16` 并补齐 `libdeflate0` 及新版 `libhdf5`/`libnetcdf` 包名）；② `openjdk-11` 已从 26.04 官方源退役，需升级至 `openjdk-21-jdk` / `openjdk-21-jre-headless`（或 25 LTS）；③ `docker-ce-cli` 源需确认 `resolute` 分支或改用系统源 `docker.io` / `docker-compose-v2`；④ 26.04 容器内（`GLIBC 2.43`）编译出的二进制应运行在同代 26.04 容器内，勿反向拷回 24.04/22.04 裸机运行。

### #021 — 核验 `cis-server` / `cis-map` 在 Ubuntu 26.04 `gdal-base` 容器中的运行兼容性
- **日期**：2026-12-13
- **议题**：检查基于 `gdal-base` 运行的 `cis-server`（及 `cis-map`）在升级到 Ubuntu 26.04 LTS 后是否兼容
- **实测与字节码解包诊断结论**：
  - **OS 与 Native 层完全兼容**：解包检查 `cis-server-1.0.0.jar` 并在 `Ubuntu 26.04.1 (GLIBC 2.43)` 容器内实测，`gdal-3.13.0.jar` JNI、`webp-imageio-0.1.6` 内嵌 `libwebp-imageio.so`（`ldd` 全部就绪）、`sqlite-jdbc`、`zstd-jni` 以及外部进程依赖的 `/bin/kill`、`/usr/bin/script`、`/usr/bin/setsid`、`docker compose` 均 100% 兼容。
  - **直接换用 Ubuntu 26.04 默认 OpenJDK 21 会触发两处阻断性崩溃**：
    1. **Spring 字节码上限阻断**：`cis-server` 当前实际打包的是 `Spring Boot 2.3.12.RELEASE`（`spring-core-5.2.15.RELEASE`），解包验证其内置 `org.springframework.asm.Opcodes` 最高仅支持到 **`V15`（Java 15, `major=59`）**；若 `gdal-base` 用 JDK 21 默认编译出 `major=65` 的 `gdal.jar` 或触发高版本类扫描，会直接抛 `Unsupported class file major version 65`。
    2. **JDK 17/21 模块强封装（JEP 403）反射崩溃**：`cis-server/Dockerfile` 使用 `CMD ["java", ..., "-jar", "app.jar"]`，而 OpenJDK 不会自动读取 `gdal-base` 里配置的 `ENV JAVA_OPTS`（仅读取 `JDK_JAVA_OPTIONS`）；在 JDK 11 下因默认 `--illegal-access=permit` 能正常跑，一旦换成移除该开关的 JDK 21，`Spring 5.2 CGLIB` / `Druid 1.1.14` / `Nutz 1.r.69` 反射调用会立即抛 `InaccessibleObjectException`。
  - **零业务改动的最佳兼容升级方案**：将 `gdal-base` 底座升级至 **Ubuntu 26.04 LTS**（满足新版 `rustc 1.99`、`GLIBC 2.43` 与新版 `PROJ`/`GEOS`），但**容器内 Java 运行时采用 Eclipse Temurin OpenJDK 11（独立官方二进制或 Adoptium 源安装至 `/usr/lib/jvm/default-java`）**，并将 JNI 路径写入 JVM 原生识别的 `JDK_JAVA_OPTIONS="-Djava.library.path=/usr/local/lib/jni"`。这样 `cangling-catalog`（Rust 2024）与 `cis-server`（Spring Boot 2.3 / Java 8-11）可零代码修改在同一基础镜像上 100% 稳定共存。

### #022 — 升级发布 `cangling-base v4.2.36`（Ubuntu 26.04 `gdal-base` + `nginx-rtmp` 漏洞修复）并同步 `cangling-catalog`
- **日期**：2026-12-13
- **议题**：按兼容方案升级 `cangling-base` 中的 `gdal-base` 与 `nginx-rtmp` 修复近期安全漏洞并发布新版本，同步对接 `cangling-catalog/Dockerfile`
- **结论与产出**：
  - **`cangling-base/gdal-base/Dockerfile` 升级**：底座升级至 **Ubuntu 26.04 LTS (`resolute`, `GLIBC 2.43`)**，GDAL 升级至 **`3.13.4`**（补齐 `libdeflate-dev`），双架构（`amd64`/`arm64`）集成最新安全补丁版 **Eclipse Temurin OpenJDK/JRE 11 (`11.0.33.1+1`)** 并新增 JVM 原生 `JDK_JAVA_OPTIONS`（兼顾 `cis-server` 零代码兼容与最新 `rustc 1.99` / Edition 2024）；通过 `ldd + dpkg -S` 自动解析运行时包名并在构建期做缺库断言，彻底根除跨 LTS SONAME 断链隐患。
  - **`cangling-base/nginx-rtmp/Dockerfile` 安全升级（本地实测编译通过）**：底座升级至 **Ubuntu 26.04 LTS**，Nginx 从存在多处高危漏洞的 `1.31.0` 升级至 **`1.31.11`**（修复 `CVE-2026-141138` `ngx_http_mp4_module` 缓冲区溢出、`CVE-2026-123007`/`123633` HTTP/2 堆损坏与 UAF、`CVE-2026-141132`/`141133` 内存越界与泄露、`CVE-2026-141128`/`118899` TLS 1.3 DoS）；用现代 **PCRE2 (`libpcre2-dev`)** 替代已弃用的 PCRE1 (`libpcre3-dev`)，开启 `-D_FORTIFY_SOURCE=2 -fstack-protector-strong`、Full RELRO 与默认 `server_tokens off;`，并修复 `docker-nginx.yml` 输出步骤引用。
  - **版本发布与对接**：提交并执行 `cangling-base/release.sh` 发布 **`v4.2.36`** 触发远端多架构镜像流水线；同步将 `cangling-catalog/Dockerfile` 切换为直接基于 `harbor.cangling.cn:22002/cangling/gdal-base:v4.2.36` 同源多阶段构建。

### #023 — 发布 `cangling-catalog v0.1.6` 固化阶段 C 生态交付与生产容器化
- **日期**：2026-12-13
- **议题**：执行 `./release.sh` 发布 `v0.1.6`，正式固化外部 STAC 目录同步连接器、基于 `gdal-base:v4.2.36` 的生产级 `Dockerfile` 及 `cangling-keeper` 桌面与三维地球集成套件
- **结论与产出**：通过全量编译与 19 项单元测试预检，自动递增修订版本号至 **`v0.1.6`**，提交、打标签并推送至远端 `origin/main`。

### #024 — `v0.1.6` 之后的高阶演进路线（Phase 2 深化 & Phase 3 智能选景）规划
- **日期**：2026-12-13
- **议题**：对照架构设计蓝图（`design/01~03`），梳理 `v0.1.6` 基础闭环完成后的下一步高价值开发方向
- **候选演进阶段**：
  1. **方向 A（多光谱/16-bit 动态波段拉伸 + 数据集动态镶嵌预览瓦片）**：真正实装 `?bands=4,3,2&stretch=auto|minmax` 16-bit 遥感波段重组拉伸渲染及 `GET /tiles/dataset/{code}/{z}/{x}/{y}.webp` 多景实时镶嵌图层，并在内置 OpenLayers 控制台提供波段切换器与数据集整图预览。
  2. **方向 B（任意 AOI 自动最优选景 / 拼单覆盖求解引擎 + MCP 工具）**：基于 PostGIS 椭球几何实现贪心集合覆盖（Greedy Set-Cover），综合云量、分辨率、时效与 `imagery_offerings` 单价输出最少景/最低成本拼单方案、总覆盖率与盲区矢量（供 Agent 与 WebUI 一键调用）。
  3. **方向 C（国产卫星 `GF/JL1/SuperView` 原始景包 XML/RPC 自动解析 + 10GB+ 大文件后台异步转码队列 & `cangling-broker` 协同）**：免手工填参自动解析国产卫星标准 XML 元数据，并将重型 COG 转码下沉至异步 Worker 池与进度广播。
  4. **方向 D（H3 全球离散格网资产热力统计 + S3/OSS 对象存储后端 & 批量签名导出清单）**：填充 `h3_res5_cells` 支撑低层级全球数据密度热力图，并补齐 `POST /api/v1/export/manifests` 与 S3 存储适配。

### #025 — 启动本地 `cangling-catalog` 实例并打开内置 OpenLayers 管理控制台体验验收
- **日期**：2026-12-13
- **议题**：拉起本地服务（连接测试库 PostGIS 17 + `cangling-tile` 缓存及已入库的测试影像与数据集），在浏览器中直观查看并检验内置管理 WebUI
- **运行参数**：监听 `0.0.0.0:7605`（访问地址 `http://127.0.0.1:7605`），挂载 `test/runtime-data` 与 `cangling_catalog_test` 数据库，管理员账户 `admin`。

### #026 — 落地方向 A（16-bit 多光谱波段拉伸 & 数据集跨投影带实时动态镶嵌）并下载真实 Sentinel-2 影像实测
- **日期**：2026-12-13
- **议题**：实装 16-bit 多光谱波段重组/光谱指数伪彩与整景分位数拉伸引擎、模型数据集多景实时动态镶嵌瓦片引擎、WebUI 波段/拉伸切换器与镶嵌预览，并从公开卫星源下载真实 16-bit 四波段影像进行端到端验收
- **结论与产出**：
  - **16-bit 多光谱波段重组与无接缝拉伸（`crates/catalog-tile`）**：支持 `?bands=1,2,3|4,1,2|4|ndvi:4,1|ndwi:2,4` 与 `?stretch=auto|s2|minmax:min,max[,gamma]|none`；针对非 8-bit 遥感栅格基于 COG 金字塔做整景 2%–98% 稳健分位数缓存拉伸（`BAND_PERCENTILE_CACHE`）及有效邻域双线性重采样，彻底消除跨瓦片色阶跳变缝与刈幅边缘黑边，同步赋能 `/tiles/raster/...`、`/earth-overlay.png`、`/api/v1/model/items/{id}/patch` 与入库快视图。
  - **数据集跨投影带实时动态镶嵌引擎（`crates/catalog-storage` + `crates/catalog-server`）**：新增 `GET /tiles/dataset/{code_or_id}/{z}/{x}/{y}.{ext}` 与 `GET /api/v1/model/datasets/{code_or_id}/mosaic-info`，通过 PostGIS GiST 空间反查命中瓦片的成员景，按 `cloud_cover ASC NULLS LAST, acquisition_time DESC` 最优像元优先合成并回写 `cangling-tile` 缓存。
  - **真实卫星数据下载与浏览器实测（`test/fetch-real-sentinel2.py`）**：从 Element84 Earth Search (AWS Open Data Sentinel-2 L2A) 下载郑州黄河大桥及黄河滩区两景跨 `UTM 49N`（`49SGU`, `EPSG:32649`）与 `UTM 50N`（`50SKD`, `EPSG:32650`）接缝重叠的真实 10m 16-bit 四波段（Red/Green/Blue/NIR）影像入库，同时同步 6 景远端 Earth Search STAC 目录记录；在内置 OpenLayers 控制台中实测真彩色、近红外假彩色（`4,1,2`）、`NDVI`、`NDWI` 及 `zhengzhou-yellowriver-s2-16bit` 跨 UTM 分带双景无缝动态镶嵌全部零错误通过，11 阶段 `test/smoke-test.sh` 全绿通过。

### #027 — 参考 `cangling-update` 统一 ImageBot 家族 WebUI 设计体系（Primer 深浅双主题 + 顶栏导航 + 品牌 SVG）
- **日期**：2026-12-14
- **议题**：对齐 `cangling-update` 的视觉令牌、56px 顶栏横向图标导航、品牌插画资产、更多菜单与深浅色双主题体系
- **结论与产出**：
  - **品牌资产与交互统一**：同步内嵌 `cangling-update` 的 `image-bot.svg` 顶栏品牌标识与 `login-illustration.svg` 卫星麦田日出登录插画；将主导航移入 56px 顶栏 `.top-nav`（配 16px 线性 SVG 图标与 `2px` 激活底线），右侧统一提供 **`更多 ▾`** 下拉菜单（集成 **`系统信息`** 浮层、**`修改密码`** 在线改密对话框、**`深色 / 浅色`** 主题切换与会话退出）。
  - **后端在线改密接口**：在 `AdminAuthService` 与 `catalog-server` 中新增 `POST /api/v1/auth/change-password`（校验原密码、更新 Argon2id 哈希、清理旧会话并无缝轮换签发新 `HttpOnly; SameSite=Strict` 会话 Cookie）。
  - **Primer 深浅色双主题与 GIS 画布联动**：全面切换至 `cangling-update` 同款 Primer/GitHub `:root[data-theme="dark"|"light"]` 色彩与直角分割线/6px 控件圆角规范（自动继承 `cangling-update-theme` 本地偏好），并使 OpenLayers 离线经纬网与 MVT 景框配色随深浅主题实时联动；浏览器双主题验收与 11 阶段 `test/smoke-test.sh` 全绿通过。

### #028 — 景框网（MVT）与高亮景框改为纯线框无填充渲染
- **日期**：2026-12-14
- **议题**：移除 `景框网 (MVT)` 与选中景高亮框的多边形半透明填充色，避免多景重叠时遮盖底图与动态镶嵌影像色彩
- **结论与产出**：在 `crates/catalog-server/web/app.js` 中移除 `mvtFootprintsLayer` 与 `highlightVector` 的 `Fill` 样式，仅保留 `Stroke` 矢量边框并配置 `forEachFeatureAtPixel` `hitTolerance: 6` 保障线框点击拾取体验；同时补充 `crates/catalog-server/build.rs`（`cargo:rerun-if-changed=web`）确保内嵌静态资源变更自动触发重编译。

### #029 — 精简左侧工作面板各 Tab 页头（移除副标题描述与底部分割线）
- **日期**：2026-12-14
- **议题**：删除每个 Tab 面板标题下方的副标题说明文字与横线分割线，使界面更加干净紧凑
- **结论与产出**：移除 `index.html` 四个 Tab（`时空检索`、`入库与扫描`、`模型数据集`、`字典与生态`）`.pane-head` 下的 `.hint` 描述段落，并去掉 `styles.css` 中 `.pane-head` 的 `border-bottom` 横线。

### #030 — 实现不依赖操作系统语言环境的全中文 Primer 日期时间选择器
- **日期**：2026-12-14
- **议题**：解决原生 `<input type="datetime-local">` 在英文操作系统/浏览器环境下显示英文月份与 AM/PM 的问题，统一使用全中文日期时间选择框
- **结论与产出**：在 `index.html`、`styles.css` 与 `app.js` 中实现离线零依赖的全中文 Primer 双主题日期时间选择器（`YYYY年 M月`、`日 一 二 三 四 五 六`、`00时..23时 / 00分..59分`、`清空 / 此刻 / 确定`），支持手动键盘输入及起始时间默认 `00:00`、截止时间默认 `23:59:59Z` 的 UTC 时间区间解析。

### #031 — 将界面中的专业缩写 `GSD` 统一替换为直观中文分辨率说明
- **日期**：2026-12-14
- **议题**：将检索条件、影像卡片、详情抽屉及卫星字典中的 `GSD` 缩写改为业务人员一目了然的中文分辨率表述
- **结论与产出**：检索条件由“最高 GSD (m)”改为 **`分辨率 ≤ (米)`**（附悬停提示说明数值越小越清晰），影像列表改为 **`分辨率 10.00m`**，详情抽屉改为 **`空间分辨率 (单像素)`**，星座载荷字典表头改为 **`设计分辨率`**。

### #032 — 全站 UI 文案去术语化改造（统一改为直白易懂的中文名称）
- **日期**：2026-12-14
- **议题**：将 WebUI 中所有遥感与开发专业缩写/英文枚举值全面替换为直白易懂的日常中文名称
- **结论与产出**：
  - **顶栏与导航**：`时空检索 / 入库与扫描 / 模型数据集 / 字典与生态` 改为 **`影像检索 / 数据入库 / 模型样本集 / 卫星与接口`**；`PostGIS 在线 / 瓦片直出+Tile缓存 / STAC API` 改为 **`数据库正常 / 切片缓存已启用 / 标准元数据接口`**。
  - **影像状态与属性**：`归档 COG / 远端编目 (LOCAL_ARCHIVE / REMOTE_CATALOG)` 改为 **`本地有原图 / 外部目录`**；`OPTICAL / SAR / HYPERSPECTRAL` 改为 **`光学可见光 / 雷达影像 (全天候穿云) / 高光谱影像`**；`Bounds / AOI / Zoom / WGS84` 改为 **`经纬度范围 / 在地图上框选区域 / 缩放级别 / 经纬度`**。
  - **地图控制条与详情面板**：`景框网 (MVT) / 快视图 / 动态 COG / 波段 / 拉伸 / 底图 XYZ` 改为 **`拍摄范围框 / 缩略预览图 / 高清原图 / 色彩模式 / 亮度增强 / 背景底图`**（预设改为 **`自然真彩色 / 植被增强假彩色 / 植被长势分析 / 水体河道提取 / 自动均衡亮度 / 哨兵卫星标准亮度`**）；详情抽屉资产文件名（`raw_archive`、`visual_cog`、`quicklook`）、入库状态（`COMPLETED`、`KEEPER_UPLOAD`、`SHARED_DIR_SCAN`）与样本集状态（`已锁定版本`、`样本清单`、`在地图拼接预览`）全部转为直白中文。

### #033 — 影像卡片与详情抽屉的“元数据”按钮改为紧凑图标按钮
- **日期**：2026-12-14
- **议题**：将“元数据”文字按钮替换为文档图标按钮，减少卡片视觉噪音并使详情抽屉操作栏单行排布
- **结论与产出**：在 `styles.css` 与 `app.js` 中新增 `.btn-icon` 与 Primer 风格 `METADATA_SVG_ICON` 文档图标（保留 `title="查看元数据"` 悬停提示与 `aria-label` 无障碍标签），统一替换检索结果卡片与详情抽屉中的元数据按钮。

### #034 — 全局统一控件与卡片圆角尺寸为 `6px`
- **日期**：2026-12-14
- **议题**：统一全站所有圆角控件（标签、缩略图、插画、OpenLayers 缩放按钮等）的圆角半径为 `6px`
- **结论与产出**：清理 `styles.css` 中残留的 `4px` / `5px` 局部圆角及 `ol.css` 默认 `2px` 缩放按钮圆角，除直角结构分割线（`0`）与圆形状态指示点（`50%`）外，全局圆角严格统一为 **`6px`**。

### #035 — 新增外部目录一键后台拉取原图入库（`REMOTE_PULL`）与任务队列实时进度追踪
- **日期**：2026-12-14
- **议题**：为公开 `外部目录`（`REMOTE_CATALOG`）影像提供界面一键拉取原图到本地库并原地升级为 `本地有原图`（`LOCAL_ARCHIVE`）的能力，且全程在任务列表中可查看进度
- **结论与产出**：
  - **数据库与协议演进**：新增 `migrations/0004_ingest_jobs_remote_pull.sql`（扩展 `ingest_jobs.source_kind` 支持 `REMOTE_PULL`），同步更新 `design/02-metadata-schema-and-storage.md` 与 `design/03-protocols-and-ecosystem-integration.md`。
  - **128 KiB 并发断点分块拉取与多波段合成归档引擎（`crates/catalog-ingest/src/remote_pull.rs`）**：内置 SSRF 防护与进程内 HTTP Range 分块代理，自动识别单文件 GeoTIFF 或分离的 16-bit 四波段（红/绿/蓝/近红外），支持按经纬度窗口在线裁切或整景自适应拉取，实时回写 `ingest_jobs.received_bytes`，完成后转码标准 COG + 透明 WebP 快视图并原地升级 `imagery_items` 为 `LOCAL_ARCHIVE`（保留原 ID、时空指纹与渠道报价记录）。
  - **异步 API 与 WebUI 任务联动**：新增 `POST /api/v1/items/{id}/pull` 与 `GET /api/v1/ingest/jobs/{job_id}`；右侧详情抽屉新增 **`拉取原图入库`** 弹窗与内嵌实时进度框，顶栏 **`数据入库`** 标签实时显示进行中任务角标，**`最近入库记录`** 每 1.5s 自动轮询展示 **`远程原图拉取`** 状态、已传输字节数与 **`在地图上查看`** 跳转。浏览器实测 AWS S3 真实 `S2B_49SGU_20261202_0_L2A` 16-bit 四波段拉取升级与 12 阶段 `test/smoke-test.sh` 全绿通过。

### #036 — 外部目录（`REMOTE_CATALOG`）快视图按需拉取、原生投影纠偏重投影缓存与地图自动贴图
- **日期**：2026-12-14
- **议题**：解决 `外部目录` 影像在检索结果与地图上仅显示空范围框的问题，实现列表缩略图与地图框内贴地快视图自动展示
- **结论与产出**：
  - **历史回填与同步标记**：新增 `migrations/0005_backfill_remote_quicklook_flag.sql` 回填已同步且携带 `remote_thumbnail` / `remote_rendered_preview` 资产记录的 `has_quicklook = TRUE`，并在 `crates/catalog-ingest/src/stac_sync.rs` 同步阶段自动识别设置 `has_quicklook`。
  - **按需拉取与原生投影纠偏缓存（Read-Through WebP Cache）**：扩展 `GET /api/v1/items/{id}/quicklook.webp`（`crates/catalog-server/src/main.rs` + `crates/catalog-ingest/src/remote_pull.rs`），当本地尚未生成 `quicklook` 时，经 SSRF 校验拉取远端缩略图，自动利用景 `proj:epsg`（如 Sentinel-2 UTM `32649` / `32650`）反解原生平面投影范围并重投影至 `EPSG:4326` 透明边角 RGBA WebP，使倾斜 UTM 轨道景框四角严丝合缝贴合且框外完全透明，随后持久化写入 `PosixStorage` 与 `imagery_assets`（后续访问零远端延迟）。
  - **地图自动铺底贴图与选中置顶**：将 `crates/catalog-server/web/app.js` 中的 `quicklookLayer` 升级为 `ol.layer.Group`，自动对当前命中的 `外部目录` 景按空间网格去重（优先挑选云量最低的一景）在地图框内铺底贴图，同时将用户点击选中的当前景快视图置顶高亮展示。

### #037 — 修复经纬网格（`graticuleLayer`）被卫星影像图层遮挡的问题
- **日期**：2026-12-14
- **议题**：调整地图图层叠放顺序，使经纬网格线与经纬度刻度标签始终叠加在底图、快视图及高清 COG 瓦片上方且清晰可读
- **结论与产出**：在 `crates/catalog-server/web/app.js` 中将 `graticuleLayer` 的图层栈顺序上移至所有栅格图层（`basemapLayer`、`quicklookLayer`、`datasetMosaicLayer`、`cogTilesLayer`）之上、`mvtFootprintsLayer` 矢量范围框之下；适度提升深/浅色主题下网格虚线对比度与经纬度文字描边光晕，并为地图点击拾取增加 `layerFilter: (layer) => layer === mvtFootprintsLayer` 防止网格线干扰范围框点击。

### #038 — 存储选型研讨（COG vs 切片缓存、S3/MinIO 多节点高可用）与 `cangling-base/nginx-rtmp` 开启四层 `stream` 代理模块
- **日期**：2026-12-14
- **议题**：明确 COG 与 `cangling-tile` 按需热缓存的分工边界、S3/MinIO 多盘纠删码及负载均衡机制，并为 `cangling-base` 的 `nginx-rtmp` 基础镜像补齐 TCP/UDP 四层转发能力与完整文档
- **结论与产出**：
  - **架构共识**：单机/低并发 SSD 场景可直接由 COG 实时直出（`CANGLING_TILE_URL` 留空即可）；多省市高并发、多景“一张图”动态镶嵌或后端挂载 NAS/S3 对象存储时，保留 `cangling-tile` 作为透明按需热缓存收益显著。海量 PB 级横向扩容可采用对等无中心 MinIO（纠删码跨机打散 + 前置 Nginx `least_conn` 零感知故障切换）。
  - **`cangling-base` 镜像增强**：在 `/zjs/satway/dev/cangling-base/nginx-rtmp/Dockerfile` 中新增 `--with-stream`、`--with-stream_ssl_module`、`--with-stream_ssl_preread_module` 与 `--with-stream_realip_module` 四层代理模块，并编写了完整的 `/zjs/satway/dev/cangling-base/README.md`（涵盖七层 S3 大文件流式负载均衡、四层 PostGIS/TCP 端口转发、无人机 RTMP/HLS 流媒体网关及安全加固基线说明）。

### #039 — 绘制 `IMAGEBOT` 品牌矢量徽标（`design/imagebot-logo.svg`：润土田野地块 + 升起的太阳 + 遥感卫星）
- **日期**：2026-12-15
- **议题**：围绕“润土”意象及“田野地块、升起的太阳、卫星、`IMAGEBOT`”四大核心视觉要素设计纯矢量 SVG 品牌 LOGO
- **结论与产出**：完成了 `640×400`（`16:10` 黄金顶栏适配比例）纯矢量无外部字体依赖的 [design/imagebot-logo.svg](file:///zjs/satway/dev/cangling-catalog/design/imagebot-logo.svg)——包含全幅贴合地球弧形地平线的翠绿与金黄透视田野地块、东方初升朝阳与光芒、沿轨道运行并投射遥感扫描波束锁定目标地块的光学双翼卫星，以及底部深林绿铭牌上的纯路径几何字标 `IMAGE·BOT`（在小至 `80×50px` 顶栏与深/浅色双主题背景下均保持清晰辨识度）。

### #040 — 本地搭建 4 盘纠删码 S3 对象存储测试环境（RustFS `v1.0.7`）与遥感 COG 直读容灾验证
- **日期**：2026-12-15
- **议题**：在本机搭建可体验的 S3 对象存储集群，验证桶管理、`.stac.json` 自描述元数据伴随归档、预签名直链、GDAL `/vsis3/` 免下载直读及底层多盘纠删码坏盘容灾
- **结论与产出**：
  - **选型发现**：原开源版 MinIO 已被官方归档停更并下线公共二进制与镜像源（`dl.min.io` 返回 `410 Gone`）；选用同为纯 Rust 编写、采用宽松 `Apache-2.0` 协议、100% 兼容 S3 API 与可视化控制台的 **`RustFS v1.0.7`**（`ghcr.io/rustfs/rustfs:1.0.7`）。
  - **环境与脚本交付**：在 [test/docker-compose.yml](file:///zjs/satway/dev/cangling-catalog/test/docker-compose.yml) 中新增 `s3` 服务（挂载 `./s3-disks/disk1..disk4` 四块虚拟磁盘开启本地纠删码，暴露 `:9000` S3 API 与 `:9001` Web 管理后台），并交付零外部依赖的全流程体验脚本 [test/s3-demo.py](file:///zjs/satway/dev/cangling-catalog/test/s3-demo.py)，实测上传两景 16-bit 4 波段哨兵 2 号 COG + 快视图 + `.stac.json` 身份证、预签名 `Range` 直读、GDAL `/vsis3/` 直读及模拟单盘分片丢失无感还原全部通过。

### #041 — 正式落地 `POSIX_SHARED` + `S3_INTERNAL` 混合双存储引擎（含 Multipart 上传、`.stac.json` 伴随灾备身份证与 GDAL `/vsis3/` 直读）
- **日期**：2026-12-15
- **议题**：在 `cangling-catalog` 全链路接通“本地文件目录 + 内部 S3 对象存储”双后端并存架构，并与本机 4 盘纠删码 `RustFS` 联调验证
- **结论与产出**：
  - **S3 存储驱动（`crates/catalog-storage/src/s3.rs` & `posix.rs`）**：纯安全 Rust（`unsafe_code = "deny"`）实现兼容 AWS SigV4 的 `S3Storage`，支持启动幂等建桶、小文件单次上传、`>16 MiB` 大型卫星 COG **Multipart Upload 流式分片上传**、HTTP `Range` 流式转发与 15 分钟有效预签名下载直链（`GET /api/v1/items/{id}/assets/{asset_key}/presign`），并同步更新了 [02-metadata-schema-and-storage.md](file:///zjs/satway/dev/cangling-catalog/design/02-metadata-schema-and-storage.md)。
  - **自描述 `.stac.json` 灾备身份证与同库混读**：入库与远程拉取（`crates/catalog-ingest`）归档至 S3 时自动伴随写入 `cog/YYYY/MM/{item_id}.stac.json`；`resolve_gdal_dataset_path` 按资产 `href` 自动路由本地路径与 `/vsis3/<bucket>/<key>`，使历史本地目录影像与新入库 S3 影像可在同一数据库乃至同一模型样本集动态镶嵌中无缝混读。
  - **WebUI 与 13 阶段冒烟测试**：前端 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js) 在详情抽屉清晰区分 `S3 对象存储` 与 `本地目录存储`，并在顶栏 `系统信息` 展示当前激活存储引擎；扩展 [test/smoke-test.sh](file:///zjs/satway/dev/cangling-catalog/test/smoke-test.sh) 第 13 阶段全链路回归验证通过。


### #042 — WebUI 系统名称由“空间编目”更名为“数据资产”
- **日期**：2026-12-15
- **议题**：将 Web 管理界面中的系统展示名称统一由“空间编目”调整为更直观的“数据资产”
- **结论与产出**：已同步更新 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)（页面 `<title>`、左上角品牌主标题 `<h1>`、管理员登录弹窗标题）与 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)（`系统信息` 服务版本展示及离线提示文案），统一改为 **`数据资产`**。

### #043 — WebUI 全局圆角调整为 `4px`
- **日期**：2026-12-15
- **议题**：将 Web 界面的全局圆角尺寸由 `6px` 统一收紧为更利落的 `4px`
- **结论与产出**：已更新 [styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css) 中全局 `*` 圆角基线及所有按钮、卡片、输入框、弹窗、提示条与地图缩放控件的 `border-radius` 为 **`4px`**（结构分割线继续保持 `0` 直角，在线状态圆点保持 `50%`），并同步更新 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html) 站点图标圆角为 `rx='4'`。

### #044 — 检索栏“框选区域 / 清空区域 / 回到全景”收纳为标题行右侧紧凑图标按钮
- **日期**：2026-12-15
- **议题**：将检索条件中“经纬度范围”输入框下方的三个文字按钮改为图标按钮，并上移至提示标题行右侧，节省左侧栏纵向空间
- **结论与产出**：已更新 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css) 与 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)，将“在地图上框选区域”、“清空区域”、“回到全景”替换为 `24×24px` 矢量图标按钮并置于 `经纬度范围 [西, 南, 东, 北]` 标题行右侧（保留完整悬浮提示与框选激活高亮态）。

### #045 — 拍摄时间条件升级为一体化双月联动时间范围选择器（`开始时间 至 结束时间`）
- **日期**：2026-12-15
- **议题**：将检索条件中原本拆分为两个独立弹窗的“开始拍摄时间 / 结束拍摄时间”合并为业界主流的一体化时间范围选择弹出框
- **结论与产出**：已升级 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css) 与 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)：
  - 左侧检索栏合并为单行一体化范围输入框 `开始时间 至 结束时间`（带行内一键清空按钮）；
  - 点击弹出全中文 **双月相邻联动日历 + 左侧 7 项快捷范围（今天 / 最近 7 天 / 最近 30 天 / 最近 90 天 / 最近半年 / 最近 1 年 / 今年以来）+ 鼠标悬停区间色带实时预览 + 起止时刻（`HH:mm`）选择** 浮层，两次点击自动按时间先后归整起止区间。

### #046 — 强化表单字段标题视觉层级与占位符对比度
- **日期**：2026-12-15
- **议题**：解决检索表单中字段提示标题（如“经纬度范围”、“拍摄时间范围”等）与输入框内示例占位文字灰度接近、层级不明显的问题
- **结论与产出**：已更新 [styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)，将所有 `.field` 标题提亮加粗至主字色（`13px`、`font-weight: 600`、`color: var(--text)`），同时将 `input::placeholder` / `textarea::placeholder` 统一收淡为辅助弱字色 `var(--subtle)`，并适度拉开字段组垂直间距（`gap: 10px`），形成清晰的“深色加粗标题 → 清晰实填值 → 浅灰占位示例”三级对比。

### #047 — 空间范围输入框支持 `cangling-map` 行政区划联想与精确多边形检索
- **日期**：2026-12-15
- **议题**：在检索栏的经纬度范围输入框中支持直接输入行政区划名称/代码，从地图服务获取候选区划列表，选中后按真实行政区范围检索卫星影像
- **结论与产出**：
  - **后端双源接入（`crates/catalog-storage/src/admin_regions.rs` & `crates/catalog-server/src/main.rs`）**：支持通过 `CANGLING_MAP_URL` 调用 `cangling-map` 的 `/mcp`（`search_administrative_regions`）与 `/api/admin/regions/{revision}/{id}/boundary.geojson` 接口，并支持 `CATALOG_ADMIN_SQLITE`（含自动探测本地 `admin.sqlite`）只读直连兜底；内置省/市行政代码层级自动解析以区分同名区县（如多地“鼓楼区”），对外暴露 `GET /api/v1/admin/regions/search` 与 `GET /api/v1/admin/regions/{id}/boundary`（详见 [03-protocols-and-ecosystem-integration.md](file:///zjs/satway/dev/cangling-catalog/design/03-protocols-and-ecosystem-integration.md) 第 6 节）。
  - **前端复合智能输入与精确边界检索（`index.html` / `styles.css` / `app.js`）**：同一输入框同时兼容手输 `西,南,东,北` 坐标与输入省/市/区县/乡镇名或 6 位行政代码实时下拉联想；选中区划后在 OpenLayers 地图绘制真实 WGS84 行政边界多边形并自动缩放定位，调用 `POST /api/v1/search` 的 `intersects` 字段执行 PostGIS 精确多边形相交检索（无矢量边界时自动回退至 `bbox`）。

### #048 — 行政区划与过滤检索未命中数据时自动清空地图残留影像与景框
- **日期**：2026-12-15
- **议题**：选择某个无影像数据的行政区划后，右侧地图应清空此前残留的影像瓦片、快视图、景框与详情卡片，仅保留当前所选行政区划边界
- **结论与产出**：已更新 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)：
  - 检索返回 `0` 景（或先前选中影像不在本次命中结果内）时，自动调用 `clearActiveSceneInspection()` 清空高清 COG 图层、快视图图层、选中高亮框及右侧详情面板（并自动退出数据集拼接预览态）；
  - MVT 矢量景框图层同步按当前检索结果集过滤重绘（未命中时返回 `null` 样式并立即触发 `changed()`），确保无数据时地图干净地仅展示所选行政区划矢量轮廓。

### #049 — 本地无结果自动联网检索补齐（Plan A）与部署级/管理员全局联网开关控制
- **日期**：2026-12-15
- **议题**：搜索本地尚未同步过的新行政区划（如“孟州市”）时支持自动联网检索公开卫星目录补齐结果，并提供部署期与系统级全局联网允许/禁止配置能力
- **结论与产出**：
  - **两级全局联网策略（`migrations/0006_system_settings.sql` + `CATALOG_ALLOW_ONLINE_SEARCH`）**：部署期可通过 `CATALOG_ALLOW_ONLINE_SEARCH=false` 硬锁定为纯内网离线模式（进程级阻断外部在线发现）；当部署允许联网（`true`）时，管理员亦可在顶栏 `更多 ▾ -> 系统信息` 中一键全局允许或禁止联网查询（通过 `POST /api/v1/settings/online-search` 持久化入库）。
  - **自动联网发现闭环（`POST /api/v1/items/online-discover`）**：当选定空间范围（如“孟州市”）本地库命中 `0` 景且全局允许联网、未勾选“只看本地有原图”时，前端实时提示“正在联网检索公开卫星目录…”并调用服务端受控 STAC 发现接口（固定服务端配置源防 SSRF、有界跨度保护），幂等入库后立即用精确行政区多边形 `intersects` 过滤并在地图上刷出景框与地理配准快视图；下次再搜同一区域直接毫秒级本地命中。

### #050 — 行政区划检索改为严格按“国 → 省 → 市 → 县/区 → 乡/镇 → 村社”层级优先排序
- **日期**：2026-12-15
- **议题**：输入简称（如“罗山”）时，OSM 无后缀自然村（`罗山`、`level=10`）因字面全等排到了`罗山县`（`level=6`）之前，不符合按省市县乡行政级别优先检索的习惯
- **结论与产出**：已更新 [admin_regions.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/admin_regions.rs)，将主排序键调整为 **`level ASC`（国家 2 → 省级 4 → 地市 5 → 区县 6 → 乡镇 8 → 村社 10）**，同级别内再按精确/前缀匹配度、是否具备矢量多边形边界（`has_boundary DESC`）、名称长度与标准行政代码排序，确保搜“罗山”首选“罗山县 → 罗山街道 → 罗山村”。

### #051 — 检索栏云量上限缺省值设为 `20%` 并同步下推至外部 STAC 联网检索
- **日期**：2026-12-15
- **议题**：将检索面板“云量 ≤ (%)”默认值设为 `20`，避免默认搜出大量满幅厚云纯白影像
- **结论与产出**：已将 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html) 中 `#f-cloud` 缺省值设为 **`20`**，同时在 [stac_sync.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/stac_sync.rs) 与 [main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs) 中把 `max_cloud_cover` 下推至外部 STAC 查询（`query.eo:cloud_cover.lte`，并对不支持 Query 扩展的端点自动无损降级），使首次联网发现直接拉取低云量晴空清晰影像（若需查看含厚云的全部过境记录，清空该数值即可）。

### #052 — 地图新增经纬度坐标直达定位框（如输入 `130.0,40.3` 直接跳转并打点标注）
- **日期**：2026-12-15
- **议题**：在地图画布上增加经纬度快速定位输入框，输入如 `130.0,40.3` 后直接平滑飞抵该坐标位置
- **结论与产出**：已在地图左下角悬浮栏新增坐标定位控件（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）：严格遵循 WGS84 `[经度, 纬度]` 规范（兼容英文逗号、中文逗号或空格分隔），回车或点击“定位”即平滑缩放飞抵目标点并在地图上绘制靶心坐标标签（支持一键清除定位点）。

### #053 — 空间范围输入框获取焦点时弹出历史搜索记录列表
- **日期**：2026-12-15
- **议题**：空间范围搜索框获取焦点或点击时，自动弹出历史空间搜索记录窗口以便快速复用切换
- **结论与产出**：已在 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js) 与 [styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css) 中落地 `localStorage` 持久化空间搜索历史（最多保留最近 5 条去重记录，同时涵盖**行政区划**与**经纬度框选范围**）：输入框获焦或清空时立即弹出“历史空间搜索”列表，支持单击/回车一键回填定位并重新检索、单条 `×` 移除及“清空历史”，开始键入新关键字时无缝切换为实时行政区划联想。

### #054 — 空间范围为空时默认按当前地图可视窗口范围检索
- **日期**：2026-12-15
- **议题**：未填写行政区划或经纬度框时，点击“查询影像”默认以右侧地图当前可视窗口作为空间检索范围
- **结论与产出**：已更新 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js) 与 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)：当 `#f-bbox` 为空时自动读取 OpenLayers 当前地图视野计算 WGS84 包络框（含宽跨度 `>175°` 中点插值防反子午线误判保护），检索汇总显示 `· 当前地图范围`；且当用户平移/定位到某局部区域（如通过左下角经纬度定位到 `130.0,40.3`，跨度 `≤ 25°`）直接点击“查询影像”时，若本地未命中也会自动按当前地图视野触发联网公开卫星检索。

### #055 — 拍摄时间范围缺省值设为“最近 7 天”
- **日期**：2026-12-15
- **议题**：进入检索页面时，拍摄时间范围默认初始化为最近 7 天（同时契合数据库 `acquisition_time` 分区裁剪性能优化）
- **结论与产出**：已在 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js) 的 `initZhDateTimePicker()` 初始化阶段默认调用 `applyDateRangePreset("7d")`，页面加载即自动填入最近 7 天（`00:00` 至今日 `23:59`），若需检索全量历史时间可随时点击时间框右侧 `×` 清空或点选其他快捷范围。

### #056 — 地图左下角经纬度快速定位框新增最近 5 条历史定位记录浮窗
- **日期**：2026-12-15
- **议题**：为地图左下角的经纬度快速定位输入框也增加最近 5 条历史记录弹出选择能力
- **结论与产出**：已在 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css) 与 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js) 中为 `#form-map-goto` 新增向上弹出的“历史定位位置”浮窗（基于 `localStorage` 键 `cangling_catalog_goto_history_v1` 去重保留最近 5 条坐标，支持获焦弹出、单击一键飞抵打点、单条 `×` 删除及“清空历史”）。

### #057 — 使用自研 `cangling-desktop` WebAssembly 三维地球替换 WebUI 中的 OpenLayers
- **日期**：2026-12-15
- **议题**：移除内置 WebUI 中的第三方 2D OpenLayers 依赖，统一升级为团队自研 `cangling-desktop` 原生 Rust/wgpu WebAssembly 三维地球引擎
- **结论与产出**：
  1. **三维地球运行时内嵌**：移除 `crates/catalog-server/web/vendor/openlayers/`，将 `cangling-desktop` 编译产出的 WebAssembly 运行时（`pkg/cangling_desktop.js`、`pkg/cangling_desktop_bg.wasm`、`data-worker*.js`、`navigation-mode.js`、`weather*.js` 及字体许可证）内嵌至 `crates/catalog-server/web/earth/`，以同源 `<iframe src="/ui/earth/index.html">` 隔离 `winit` 全屏画布与全局键盘快捷键监听，默认优先采用跨环境高兼容的 `webgl2` 后端（支持 `?backend=webgpu` 切换与自动降级）。
  2. **三维矢量与多光谱贴图桥接**：通过 `keeper_command`（`get_view` / `set_view` / `pick` / `layers` / `set_background` / `vector_scene` / `vector_pick` / `image_scene`）与 `keeper_image` 完整承接原有全部交互能力——包括行政区划精确边界与景框线框贴地绘制（含 `20,000` 顶点预算自适应抽稀）、球面单击 `vector_pick` 选景、屏幕框选射线求交转 WGS84 包络框、当前地球视野范围自动提取、左下角经纬度历史飞抵定位、经纬网格与明暗主题背景同步、以及 `LOCAL_ARCHIVE` 16-bit 多光谱波段重组/数据集动态镶嵌（新增 `GET /api/v1/model/datasets/{code_or_id}/earth-overlay.png`）与 `REMOTE_CATALOG` 透明去黑边快视图的三维地形贴合叠加。

### #058 — 空间检索“分辨率 ≤ (米)”缺省值设为 12 米
- **日期**：2026-12-15
- **议题**：将检索过滤栏中“分辨率 ≤ (米)”的默认上限设为 `12` 米（既完整涵盖 `10m` Sentinel-2 及亚米/米级高分商业影像，又默认过滤低分辨率粗略影像）
- **结论与产出**：已将 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html) 中 `#f-gsd` 输入框的默认值更新为 `value="12"`（`placeholder="如 12"`），页面初始化与自动检索即默认携带 `max_gsd: 12`。

### #059 — 三维地球渲染帧率（FPS）优化（从 ~10 FPS 提升至满帧流畅渲染）
- **日期**：2026-12-15
- **议题**：排查并解决切换三维地球后画布帧率仅约 10 FPS 的性能瓶颈
- **结论与产出**：定位并消除了五处叠加的每帧 CPU/GPU 瓶颈：
  1. **保留稳定 `WebGL2` 内嵌默认后端 + 无条件后台 Worker 拉流**：实测 Linux Chrome 内嵌 `<iframe>` 下全屏 `WebGPU/Vulkan` 交换链分配会出现黑屏（与 `cangling-keeper` 记录一致），因此在 [earth/index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/index.html) 中保持 `webgl2` 为默认稳定后端（输出 `WEBGL_debug_renderer_info` 硬件型号），同时无条件启用 `startDataWorker()` 将瓦片与 DEM 网络 I/O 移出主渲染线程。
  2. **按需单层栅格叠加**：`ImageLayerRenderer::update` 每帧会遍历球面四叉树为每个可见图层创建 `wgpu::BindGroup`；现改为仅在用户点击选中某景影像或开启样本集拼接时挂载 1 层贴图，日常浏览零 `ImageLayer` 开销。
  3. **默认关闭全国多级县乡白线重绘（保留地名注记）**：对齐 `cangling-keeper` 默认 `{ boundaries: false }`（省市县地名注记照常显示，避免 DEM 载入时全屏县界网格反复重建，顶部“行政疆界”可随时手动勾选）。
  4. **矢量顶点预算压缩 10 倍**：`VectorLayerRenderer::update` 每帧在 WASM 单线程对所有顶点采样 DEM 并调用 `queue.write_buffer`；将区划边界抽稀上限从 `3200` 降至 `320`、选中景框降至 `160`、结果景框总上限降至 `900`，每帧 CPU 投影与缓冲区写入量下降 90% 以上。
  5. **移除全屏 GPU 画布上方的 5 处 CSS `backdrop-filter: blur(...)`**：消除浏览器合成器每帧对三维 `<iframe>` 帧缓冲区的多次高斯模糊回读。

### #060 — 移除地图左上角 `+ / − / 3D / N` 按钮并将图层色彩控制面板改为地图上方独立 Topbar
- **日期**：2026-12-15
- **议题**：去掉地图左上角冗余的 `+ / − / 3D / N` 按钮（地球右下角已内置原生三维罗盘与视角操控），并将地图顶部的悬浮图层与色彩模式面板提取为位于地图上方的独立 Topbar
- **结论与产出**：已重构 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[earth/index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/index.html) 与 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)：移除 `.earth-nav-toolbar`，将右侧 `.map-stage` 改为“顶部独立 `.map-hud-top` 操作顶栏 + 中间无遮挡 `.map-canvas-area` 三维地球视口 + 底部独立 `.map-statusbar` 状态栏”三段式纵向布局，不再遮挡地球左上角标识与底部比例尺/缓存信息。

### #061 — 移除全局顶栏右侧状态胶囊标签（`数据库正常` / `切片缓存已启用` / `访客只读`）
- **日期**：2026-12-15
- **议题**：精简全局顶栏右侧区域，去掉“数据库正常”“切片缓存已启用”“访客只读”三个状态标签（对应详情已统一归口在“更多 ▾ -> 系统信息”中）
- **结论与产出**：已从 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html) 与 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js) 中移除 `#status-pill`、`#tile-pill`、`#auth-badge` 及其 DOM 更新逻辑，顶栏右侧仅保留干净的“管理员登录”与“更多 ▾”操作按钮。

### #062 — 三维地球多级持久化瓦片缓存与 WASM `ETag/304` 秒开加速
- **日期**：2026-12-15
- **议题**：解决每次打开页面时三维地球底图图片没有缓存、重复从外网加载导致启动较慢的问题
- **结论与产出**：定位到原 `cangling-desktop` 的 `data-worker.js` 对 `cangling-imagery-agri-*` 卫星影像瓦片显式禁用了 `CacheStorage` 且强制附加了 `{ cache: "no-cache" }`，同时 `serve_embedded_file` 未下发 `ETag` 导致刷新时重复传输并重编译 `13.16 MB` WASM；现已构建三级持久化加速体系：
  1. **L1 浏览器持久化缓存（`CacheStorage` + `IndexedDB` 双引擎 + 24h SWR）**：重写 [data-worker.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/data-worker.js)，将 `cangling-imagery-agri-*` 全球卫星底图、OSM 底图、DEM 高程与地名区划全部纳入 `CacheStorage` 秒级命中（24 小时后台静默异步刷新），并在局域网 HTTP IP 访问（浏览器禁用 `CacheStorage`）时自动降级到 `IndexedDB` 持久化缓存。
  2. **L2 服务端本地磁盘 Read-Through 缓存（`GET /api/v1/earth-cache`）**：在 [crates/catalog-tile/src/lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-tile/src/lib.rs) 与 [crates/catalog-server/src/main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs) 中新增严格域名白名单（仅限 `agri.cangling.cn:22002` 与 `tile.openstreetmap.org`）的服务端磁盘穿透缓存（`{CATALOG_DATA_DIR}/earth_cache/`），即便新浏览器首次打开或按 `Ctrl+Shift+R` 强刷也直接命中本机 SSD。
  3. **编译期 `ETag` + `304 Not Modified`**：`serve_embedded_file` 基于 `rust-embed` 编译期 SHA-256 输出强 `ETag`，二次打开/刷新页面时 `13.16 MB` WASM 直接返回 `0` 字节 `304` 并复用 V8 已编译机器码缓存。

### #063 — 解决近地放大选景时矢量贴地自适应细分爆炸导致的帧率骤降（WASM 脏状态保留缓冲 + 视口裁剪）
- **日期**：2026-12-15
- **议题**：近距离放大查看单景预览图（如相机高度 `5~20 km`）且静止无操作时，帧率从 ~110 FPS 骤降至 9~22 FPS
- **结论与产出**：通过对照实验分离确认单景 `ImageLayer` 贴图本身帧率高达 **110 FPS**，全部瓶颈来自 `VectorLayerRenderer::update`（即使相机完全静止也每帧重新按 `1~7m` 步长调用数万次多级 `TerrainLayer::sample` 并执行 `glBufferSubData` 全量上传）。现已双层根治：
  1. **WASM 引擎层（`crates/catalog-server/web/earth/pkg/cangling_desktop_bg.wasm`）**：为 `VectorLayerRenderer::update` 增加 `(view_projection, eye_m, viewport, terrain_dirty)` 脏状态缓存（相机静止且无新 DEM 到达时零 CPU 采样、零缓冲区上传，直接复用 GPU 保留顶点缓冲）、复用相邻细分端点投影消除 2 倍重复 DEM 采样，并将细分下限对齐 30m DEM 真实分辨率（`>= 35m` / `18px` 屏幕弦长）；
  2. **前端桥接层（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：新增 Liang-Barsky 视口缓冲区线段裁剪与完全重合景框去重，剔除视野外冗余线框。

### #064 — 数据入库自动化流水线、缺失信息转人工审核（`NEEDS_REVIEW`）与按天任务统计看板
- **日期**：2026-12-15
- **议题**：重构优化“数据入库”页面，直观呈现自动化入库全流程（含内置自动盯盘监听），对缺少空间参考（CRS）或地理坐标范围（GeoTransform）等无法自动归一化的影像自动转入“待人工审核”队列支持补全重入库，并支持待处理/正在处理/待审核统计与按天任务趋势统计
- **结论与产出**：
  1. **Schema 迁移（[0007_ingest_jobs_review_and_watch.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0007_ingest_jobs_review_and_watch.sql)）**：扩展 `ingest_jobs.source_kind` 新增 `AUTO_WATCH_DIR`，`status` 新增 `PENDING`、`NEEDS_REVIEW`、`REJECTED`，并增加 `review_context JSONB` 记录实测像素宽高、波段、暂存归档路径及缺失元数据字段明细。
  2. **自动盯盘与智能分流流水线（`catalog-ingest`）**：内置后台自动目录巡检器（`CATALOG_WATCH_DIR` / Web 在线启停与一键巡检）；当 GDAL 打开栅格成功但缺少合法 CRS、缺少仿射地理变换（如无坐标纯 TIFF）或投影越界时，自动保留原文件并转入 `NEEDS_REVIEW`，管理员在页面弹窗补全坐标系/四至经纬度与卫星信息后即可调用 `POST /api/v1/ingest/jobs/{job_id}/resolve-review` 原地盖章重走标准 COG + 透明快视图入库（或一键驳回忽略）。
  3. **实时队列指标与按天统计看板（`GET /api/v1/ingest/stats` + 新版 `#tab-ingest`）**：展示四阶段自动化流水线、实时统计卡片（待处理、正在处理、待人工审核、已完成/失败）、最近 14 天按日分段柱状图及状态分类过滤工作台。

### #065 — 数据入库页面重构为“上部三列总览 + 下部左三标签右地球”分屏结构并绘制流水线示意图
- **日期**：2026-12-15
- **议题**：将数据入库页面重新布局为上下结构：上部横排 3 列（1. 处理信息、2. 自动流水线图示、3. 按天任务统计），下部左右结构（左侧为 `任务队列 / 手动扫描 / 卫星目录同步` 三标签页，右侧为三维地球）
- **结论与产出**：
  1. **自动化流水线矢量示意图（[ingest-pipeline.svg](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/ingest-pipeline.svg)）**：专门绘制高对比度四阶段流水线与异常分流回流图（`① 自动监听接入 → ② 空间信息预检 → ③ 统一转码切片 → ④ 标准化入库`，以及“缺坐标系/四至范围 → 待人工审核 → 补全回流转码”闭环路径）。
  2. **零地球重载的 CSS Grid 上下+左右复合布局（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：通过 `.shell.mode-ingest` 双行网格在不移动 `#earth-frame` DOM 节点的前提下切换为“上部全宽三列总览带 + 下部左三标签工作区与右侧 ImageBot 三维地球”，切换标签页时三维地球零重载平滑自适应视口。

### #066 — 自动盯盘动态雷达监控图标迁入自动流水线卡片 & 处理信息四区域拟物化大图标与内部直角边框
- **日期**：2026-12-15
- **议题**：将“处理信息”面板中的自动盯盘状态与控制迁移至“自动流水线”卡片中并用动态监控图标表示；“处理信息”四个统计区域采用无机器人的 2.5D 拟物化空间业务大图标，内部边框统一改为直角（`0px` 圆角）
- **结论与产出**：已更新 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js) 并生成 4 张透明通道 2.5D 空间业务大图标（`crates/catalog-server/web/icons/kpi-*.png`：地图卷轴包裹+沙漏、地球仪+转码齿轮、放大镜+等高线图纸、多层切片归档立方体+完成对勾，`66×66px`）；自动盯盘控制迁入“自动流水线”标题栏并以带旋转扫描束与扩散脉冲波纹的动态雷达监控图标呈现；“处理信息”四个统计区域内部统一采用纯直角边框（`border-radius: 0`）。

### #067 — 修复混合/跨区域模型样本集（如 `dataset-2026-12-14`）三维地球拼接预览高清原图无法清晰显示问题
- **日期**：2026-12-15
- **议题**：修复“郑州训练数据集 (`dataset-2026-12-14`)”点击“在地图拼接预览”时右侧三维地球上看不到高清原图的问题
- **根因定位**：`dataset-2026-12-14` 同时包含 2 景 `9.5×9.5 km` 本地已归档 4 波段高清 COG 原图（郑州东与开封）以及 2 景尚未下载原图的 `110×110 km` `REMOTE_CATALOG` 外部目录景；原 `get_dataset_mosaic_extent` 取全部 4 景并集外接框（约 `195×113 km`）渲染单张 `1024×591` 贴图，导致两景本地高清 COG 被压缩至仅 `49×49` 像素（仅占画面 `0.85%`）且相机被拉高至 `390 km` 高空无法看清。
- **结论与产出**：
  1. **仓储与接口层（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：新增 `list_dataset_mosaic_scenes` 返回数据集内每景条目的 `has_local_cog` 状态与独立边界，`get_dataset_mosaic_extent` 优先采用具备本地归档 COG 的紧凑包络框。
  2. **三维地球逐景满分辨率贴图与图块快切（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：当数据集内本地 COG `<= 8` 景时，为每景本地 COG 独立挂载满分辨率 `1280px` 动态渲染层（彻底消除跨区空白间隔的像素稀释）并绘制高亮金色边界框；跨区域分散样本集自动飞抵首景高清原图视野，并在顶部拼接横幅提供 **`全景 / 原图1 / 原图2`** 一键飞行切换。

### #068 — 模型样本集列表化极简重设计与右侧拼接信息面板联动
- **日期**：2026-12-15
- **议题**：重新设计“模型样本集”条目：采用底部横线分隔的极简列表样式（第一行：标题 + 版本锁定状态图标；第二行：用途 + 景数；移除冗余校验码与“样本清单/拼接预览”按钮），点击选择后直接在右侧地图加载拼接画面并展示完整拼接信息面板
- **结论与产出**：已更新 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js) 与 [main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)：左侧 `#datasets-list` 改为底边横线分隔的两行列表（锁图标区分已锁定/未锁定草稿）；点击列表项即激活右侧三维地球高清拼接渲染并展开 `#dataset-inspector-card` 拼接信息抽屉（展示样本集编码、业务用途、高清原图/未下载组成、训练切片规格、拼接四至范围、SHA-256 校验码及逐景定位列表）。

### #069 — “数据集”页签更名、顶部检索索引与底部分页、左置无背景图标化列表
- **日期**：2026-12-15
- **议题**：将“模型样本集”更名为“数据集”；去掉左侧列表上方标题栏，改为顶部检索索引框并在列表底部增加分页；列表项第一行将锁定图标移至标题文字左侧，第二行用途与影像景数改用无背景纯矢量图标展示
- **结论与产出**：已更新 [index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css) 与 [app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)：顶栏及相关交互文案统一更名为“数据集”；左侧顶部改为即时检索过滤框（支持按名称、编码、用途检索），底部新增紧凑分页导航；列表项所有图标（左置版本锁图标、第二行用途标签图标与影像图层图标）均去除背景框与边框。

### #070 — Sentinel-2 SCL 像素级云掩膜与拼接逐像素去云补齐
- **日期**：2026-12-15
- **议题**：拼接时对有云区域做掩膜，由下一景晴空像素补齐
- **结论与产出**：
  1. **拉取阶段（[remote_pull.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/remote_pull.rs)）**：多光谱拉取时自动获取同景 `SCL` 场景分类波段（优先 `scl` 资产，历史条目按 `sentinel-cogs` 同目录约定推导 `SCL.tif`），按最邻近重采样到输出网格，将云阴影(3)/中高概率云(8/9)/薄卷云(10)/坏像元(1)/无数据(0) 写入第 5 波段 Alpha=0；原始反射率值完整保留。SCL 失败时降级为不掩膜。条目 `properties` 记录 `cangling:cloud_mask_source=SCL` 与 `cangling:cloud_masked_pct`。
  2. **渲染阶段（[catalog-tile](file:///zjs/satway/dev/cangling-catalog/crates/catalog-tile/src/lib.rs)）**：Alpha 通道在无同尺寸金字塔时也按最邻近读取原分辨率，云像素视为透明，多景拼接时自动由下一优先级景补齐。
  3. **目录同步（[stac_sync.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/stac_sync.rs)）**：新同步条目收录 `scl` 资产。
  4. **实测**：`S2C_49SGU_20261127`（整景云量 44.6%）郑州东裁切窗口掩膜 95.1%；与同区晴空 `S2A_49SGU_20261129` 拼接后有效覆盖 84.2%，云区全部由晴空景补齐。
- **已知限制**：已入库的旧条目无 Alpha 掩膜，需重新拉取；8-bit 单文件（如 TCI）与非 Sentinel-2 数据暂不掩膜。

### #071 — 多用户账号体系、数据集归属（创建人/锁定人）与数据集删除
- **日期**：2026-12-15
- **议题**：数据集需记录用户信息并支持删除；用户体系扩展为多账号，各用户管理自己的数据集
- **结论**：
  1. 迁移 `0008`：`admin_users` 增加 `role/display_name/is_disabled/created_at`；`model_datasets` 增加 `created_by/locked_by/locked_at/description`，历史数据归属 `admin`。
  2. 角色 `admin` / `user`；普通用户只看到并管理自己的数据集，管理员看全部并负责入库、系统设置与用户管理；机器 Token 视同管理员（记为 `machine`）。
  3. 删除只移除数据集及成员关联，不动影像与原图；已锁定版本须输入数据集编码二次确认。
  4. 设计细节见 [02-metadata-schema-and-storage.md](file:///zjs/satway/dev/cangling-catalog/design/02-metadata-schema-and-storage.md) §3.9。

### #072 — 拼接面板去 AI 味重构、参与影像分页与数据集编辑对话框（参数修改 / 状态切换 / 追加新影像）
- **日期**：2026-12-16
- **议题**：引入开源前端设计规范（`impeccable` + `web-design-guidelines`）消除拼接面板 AI 模板感，补充多景分页，并支持编辑数据集参数、切换锁定/草稿状态与添加新影像
- **结论与产出**：
  1. **属性面板极简重构**：移除顶部彩色胶囊眉标、多色折行按钮与嵌套灰卡片，改为单行静默工具栏、`<dl>` 水平对齐属性表（`tabular-nums` 等宽数字 + 内联 SHA-256 复制）及扁平细线影像列表（每页 5 景自动分页）。
  2. **数据集编辑与状态流转 API**：新增 `GET / PATCH /api/v1/model/datasets/{code_or_id}` 与 `POST .../unfreeze`，支持创建人或管理员修改名称/用途/备注/切片规格、在“草稿可编辑”与“已锁定版本”间切换状态、幂等追加/移除关联影像（`ON CONFLICT DO NOTHING`），并在重新锁定时自动重算确定性 `manifest_sha256`。
  3. **双入口添加新影像**：既可在「编辑数据集」对话框内切换为草稿后直接检索添加/移除影像，也可在「影像检索」勾选影像后通过「加入数据集 → 加入已有数据集」一键追加。

### #073 — 数据集「私有 / 开放共享」权限与「加入已有数据集」可搜索选择器
- **日期**：2026-12-16
- **议题**：加入数据集选择目标数据集时支持关键字搜索，且搜索范围严格限定为“当前登录用户自己的数据集”以及“其他用户设为开放共享的数据集”
- **结论与产出**：
  1. **迁移 `0009`（[0009_dataset_open_sharing.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0009_dataset_open_sharing.sql)）**：`model_datasets` 新增 `is_public BOOLEAN NOT NULL DEFAULT FALSE`（默认私有，创建或编辑数据集时可随时切换为“开放共享”）。
  2. **检索隔离与协作边界**：新增 `GET /api/v1/model/datasets?scope=appendable&q=...`，无论普通用户还是管理员，均严格查询 `(created_by = 当前用户 OR is_public = TRUE)` 并按 `q` 检索名称/编码/用途/创建人，杜绝把其他用户的私有数据集混入加图候选；开放共享数据集在未锁定（`is_frozen = FALSE`）状态下允许其他已登录用户协作追加新影像，而参数修改、状态/权限切换与删除仍仅限创建人或管理员。
  3. **可搜索目标选择器**：将「加入已有数据集」中的原生下拉框替换为支持实时关键字过滤与键盘导航的扁平搜索选择列表，清晰标注数据集归属（`我的` / `开放 · 创建人`）、景数与锁定状态。

### #074 — 公开卫星数据源可视化配置（含全局/分源在线搜索开关）与远程下载任务实时进度条展示
- **日期**：2026-12-16
- **议题**：
  1. 在「卫星与接口」页面增加公开卫星数据源（免费 STAC 资源）配置面板以及是否允许在线搜索开关；
  2. 在「数据入库 → 任务队列」中为正在下载/处理的任务补充总进度百分比、阶段说明与进度条展示（不再仅显示已下载字节数）。
- **结论与产出**：
  1. **公开数据源持久化与管理接口**：基于 `catalog_system_settings`（`setting_key = 'public_stac_sources'` 及 `'online_search_enabled'`）持久化多套公开 STAC 1.0+ 数据源（名称、渠道编码、`search_url`、默认检索集合、单源启用状态），新增 `POST /api/v1/settings/public-sources`（新增/编辑，强制 HTTPS 与 SSRF 安全校验）与 `DELETE /api/v1/settings/public-sources/{id}`，在「卫星与接口」页提供全局在线搜索开关与公开数据源增删改启停界面，并与「卫星目录同步」快捷填充联动。
  2. **远程拉取与分片上传细粒度进度**：`CatalogRepository::update_ingest_job_progress` 实时同步 `received_bytes`、预估/总计 `expected_bytes` 及 `review_context` 中的 `progress_pct`（`0~100`）、`progress_stage`、`bands_done/bands_total`；`REMOTE_PULL` 支持按 `512` 行条带与逐波段推进确定性百分比并动态收敛压缩体积预估，前端在「任务队列」与右侧详情面板同步展示进度条、百分比、当前波段/转码阶段、已下载/预估总量及实时速率。

### #075 — 「卫星与接口」左右结构重构与卫星实时轨道预报
- **日期**：2026-12-16
- **议题**：「卫星与接口」改为左侧三子标签（支持的卫星 / 公开数据源 / 对外服务）+ 右侧三维地球；点击卫星时在地球上显示实时轨道位置
- **结论与产出**：
  1. **迁移 `0010`**：`satellites` 增加 TLE 缓存列；校正 5 颗商业卫星的错误 NORAD 编号（原值实际指向 Starlink 等其它卫星），补充 S2C。详见 [02-metadata-schema-and-storage.md](file:///zjs/satway/dev/cangling-catalog/design/02-metadata-schema-and-storage.md) §3.10。
  2. **轨道预报**：自研 SGP4 近地分支（`catalog-geo::orbit`，与 Vallado 参考向量误差 < 1 m），新增 `GET /api/v1/satellites/{id}/orbit` 与离线手工导入 `POST /api/v1/satellites/{id}/tle`；联网获取受全局在线开关约束。
  3. **界面**：左侧按星座分组的卫星列表（可搜索）；右侧地球绘制已过轨迹（灰虚）、未来轨迹（金色）、未来约 8 分钟成像幅宽带与卫星当前位置标记，信息面板每秒刷新星下点、高度、速度、周期、倾角与根数历元，支持“跟随 / 定位 / 导入 TLE”。

### #076 — 删除无 NORAD 编号卫星，`cangling-desktop` 支持高空矢量绘制
- **日期**：2026-12-16
- **议题**：删除未找到编号的卫星；修改 `cangling-desktop` 让卫星轨道画在真实高度而不是贴地
- **结论与产出**：
  1. **迁移 `0011`**：删除 PSSCENE / SV1-01 / CAPELLA-10 卫星字典条目（历史影像不受影响）；`catalog-storage` 新增 `build.rs` 监听 `migrations/`，避免新迁移未被编译期嵌入而静默跳过。
  2. **`cangling-desktop` 矢量层（`src/vector_layer.rs`）**：顶点显式高度上限由 100 km 提高到 50 000 km；`> 10 km` 的顶点改用“视线是否穿过地球椭球”剔除，越过地平线的轨道仍可在太空背景上显示；新增高度范围与遮挡单元测试。同时把此前只存在于临时构建目录中的 #063 矢量脏状态缓存性能补丁正式合入 `cangling-desktop` 并修正其 `adaptive_step` 测试，避免引擎源码与 WebUI 内嵌产物分叉（162 项测试全部通过）。
  3. **WebUI**：轨道按真实高度绘制（已过/未来），另画贴地星下点轨迹、卫星到星下点的垂线与准星、幅宽带；选星时镜头倾斜约 38° 以显示高度差。

### #077 — 服务重启后入库任务自动恢复
- **日期**：2026-12-16
- **议题**：服务重启后，正在进行的远程拉取任务一直停在“正在拉取原图”，不会重新启动
- **原因**：拉取流水线是服务进程内的后台任务，进程退出即消失，数据库状态却仍为进行中，且旧任务没有记录拉取参数，无法重建。
- **结论与产出**：拉取请求参数写入 `review_context.pull_request`；运行中每 20 秒心跳；服务启动及每 30 秒原子认领心跳超时 90 秒的拉取任务并按原参数重新拉取（最多自动恢复 3 次，多实例安全）；其他无心跳的服务端处理任务超过 30 分钟无进展标记失败。详见 [02-metadata-schema-and-storage.md](file:///zjs/satway/dev/cangling-catalog/design/02-metadata-schema-and-storage.md) “服务重启后的任务恢复”。

### #078 — 数据集关联行政区划、椭球覆盖度/重叠度持久化与数据集内单景直接移除
- **日期**：2026-12-16
- **议题**：数据集支持关联行政区划，加入或变更影像后自动计算并持久化覆盖度（`coverage_pct`）与重叠度（`overlap_pct`）；同时确认并强化数据集中单景数据的移除交互
- **结论与产出**：
  1. **迁移 `0012`（[0012_dataset_region_coverage_overlap.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0012_dataset_region_coverage_overlap.sql)）**：`model_datasets` 新增 `region_code`、`region_name`、`region_area_km2`、`coverage_pct`、`overlap_pct` 五列，并对存量数据集完成椭球指标回填。
  2. **PostGIS 椭球空间指标自动重算（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)）**：严格基于 `::geography` 计算真实椭球平方公里数——`coverage_pct` 为成员影像并集覆盖目标行政区划面积的百分比（`0~100%`），`overlap_pct` 为 `≥2` 景重复叠加并集面积占已覆盖总并集面积的百分比（`0~100%`）；在创建数据集、追加影像、移除影像或修改行政区划时自动重算并落库。
  3. **行政区划选择器与右侧面板单景移除（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：在「新建数据集」（自动带入检索页当前所选行政区划）与「编辑数据集」中提供可搜索行政区划选择器，三维地球预览时同步叠加行政区划蓝色边界；在右侧拼接面板「参与影像」每行直接提供单景移除按钮（已锁定数据集点击移除时支持确认转为草稿并移除，仅解除数据集关联，保留编目原图），移除后即时刷新覆盖度与重叠度。

### #079 — LDAP 企业目录统一认证配置与双模登录接入（参考 `ldap.cangling.cn` / `gwt-template`）
- **日期**：2026-12-16
- **议题**：为系统添加 LDAP 配置管理界面与连通性测试，支持使用企业 LDAP（如 `ldap.cangling.cn`）账号或邮箱登录
- **结论与产出**：
  1. **对齐 `gwt-template` 与 `ldap.cangling.cn` 目录结构**：核实 `ldap.cangling.cn`（开放 `389` 与 Let's Encrypt `TLSv1.3 636` 端口，`RootDSE namingContexts = dc=cangling,dc=cn`，用户条目位于 `cn=*,ou=users,dc=cangling,dc=cn`，含 `uid`、`displayName`、`mail`、`cn` 属性）及 `gwt-template` `LdapSettings` 模型（`url`、`baseDn`、`searchPattern = (&(objectClass=inetOrgPerson)(|(uid={0})(mail={0})))`、`managerDn`、`managerPassword`）。
  2. **迁移 `0013` 与无外部新增依赖的纯 Rust 异步 LDAPv3/LDAPS 客户端（[0013_ldap_user_auth_source.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0013_ldap_user_auth_source.sql)、[ldap.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/ldap.rs)）**：`admin_users` 新增 `auth_source`（`local`/`ldap`）、`email`、`ldap_dn`；基于 `tokio` + `tokio-rustls` 实现完整 RFC 4511 BER 编解码与 RFC 4515 过滤器编译/防注入转义、5 秒超时保护与空口令防绕过校验。
  3. **配置 API 与前端交互（[auth.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/auth.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：提供 `GET/POST /api/v1/settings/ldap`（密码脱敏存储于 `catalog_system_settings`）与 `POST /api/v1/settings/ldap/test` 实时连通性/RootDSE 探测；在右上角设置菜单与用户管理中新增「LDAP 认证设置」弹窗（含一键填入 `ldap.cangling.cn` 预设与「测试连接」），登录弹窗实时展示 LDAP 启用状态并支持域账号 `uid` / 邮箱登录自动建号与角色治理。

### #080 — TAB 式数据集编辑弹窗、共享用户选择器协作者授权与数据集级读写 AccessToken
- **日期**：2026-12-16
- **议题**：将数据集编辑弹窗重构为多 TAB 结构，新增「协作者」TAB（通过可复用的共享用户选择对话框添加协作者并设置可读/可写权限）与「AccessToken」TAB（签发区分可读/可写权限的数据集访问令牌并支持编程访问）
- **结论与产出**：
  1. **迁移 `0014`（[0014_dataset_collaborators_and_access_tokens.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0014_dataset_collaborators_and_access_tokens.sql)）**：新增 `dataset_collaborators`（`read`/`write`）与 `dataset_access_tokens`（`clds_<32hex>` SHA-256 哈希落库、`read`/`write` 权限、可选过期时间与 `last_used_at` 追踪）。
  2. **统一数据集访问控制与外部 Token 鉴权（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：新增面向登录用户的活跃账号目录检索接口 `GET /api/v1/users/directory`、协作者管理接口 `GET/POST/DELETE /api/v1/model/datasets/{code}/collaborators` 与令牌管理接口 `GET/POST/DELETE /api/v1/model/datasets/{code}/tokens`；所有数据集读写接口及动态镶嵌瓦片 `/tiles/dataset/...` 统一接入会话角色 + 协作者权限 + `Bearer / X-Access-Token / ?access_token=` 校验。
  3. **前端三 TAB 编辑对话框与共享用户选择组件（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：`#modal-edit-dataset` 重构为「基本信息」「协作者」「AccessToken」三个 TAB；封装通用共享用户选择弹窗 `#modal-user-picker`（`openSharedUserPicker`）供协作者批量挑选与赋权；令牌创建后一次性展示明文并提供一键复制 Token 及带 Token 的 Manifest / XYZ 瓦片地址。

### #081 — 个人中心三 TAB 对话框：用户资料自助编辑、本地/LDAP 自助改密与个人访问令牌管理
- **日期**：2026-12-16
- **议题**：允许当前登录用户（含 LDAP 登录用户）点击右上角用户信息或菜单，编辑个人资料、修改密码并管理自己的访问 Token
- **结论与产出**：
  1. **迁移 `0015`（[0015_user_profile_and_personal_tokens.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0015_user_profile_and_personal_tokens.sql)）**：`admin_users` 新增 `profile_customized`（保护用户修改后的姓名/邮箱不被下次 LDAP 登录覆盖），新增 `user_access_tokens` 表存储个人访问令牌（`clpat_<44hex>`，`SHA-256` 哈希落库，区分 `read`/`write`）。
  2. **RFC 3062 LDAP 自助改密与个人令牌全局鉴权（[ldap.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/ldap.rs)、[auth.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/auth.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：基于 `ldap.cangling.cn` 支持的 `1.3.6.1.4.1.1466.20037` 扩展操作实现 LDAP 用户自助改密；新增 `GET/PATCH /api/v1/auth/profile` 与 `GET/POST/DELETE /api/v1/auth/tokens`；全局主体解析支持 `Bearer clpat_...` / `X-Access-Token` / `?access_token=` 并对只读个人令牌拦截写请求。
  3. **前端恒定尺寸三 TAB「用户信息」弹窗（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：点击顶栏用户胶囊或右上角菜单「用户信息 / 修改密码 / 我的 Token」直接打开对应 TAB，同时消除 `displayName === username` 时的重复括号显示。

---

## #082 — 2026-12-17：地球相机位置持久化恢复与加入数据集自动整景拉取原图

- **议题**：
  1. 地球初始化时恢复用户上次浏览停留的相机位置；左上角版本号去掉边框置于“数据资产”下方。
  2. 将外部公开目录影像（`REMOTE_CATALOG`）新建或追加到数据集时，自动派发**整景**原图后台下载与标准 COG 转码入库任务。
- **核心结论与变更**：
  1. **地球视角持久化**：`catalog-bridge.js` 防抖 + `visibilitychange`/`pagehide` 即时保存相机四元姿态（`longitude, latitude, height, tilt, heading`）至 `localStorage`（`cangling_catalog_earth_camera_v1`），刷新后直接恢复至上次视野并同步空间范围查询。
  2. **加入数据集自动整景下载（幂等 + 并发限流）**：
     - `CatalogRepository::find_active_remote_pull_job` 与 `start_remote_pull_job` 增加单景活动 `REMOTE_PULL` 任务幂等去重，避免重复拉取同一景；`REMOTE_PULL_SLOTS`（`Semaphore(2)`）控制批量整景拉取并发度。
     - `POST /api/v1/model/datasets` 与 `PATCH /api/v1/model/datasets/{code}` 在关联条目入库后，自动对其中状态为 `REMOTE_CATALOG` 的影像派发整景多光谱（`crop_bbox: None, prefer_multispectral: true`）后台拉取任务，完成后原地升级为 `LOCAL_ARCHIVE`，数据集动态拼接切片与总大小自动实时就绪。


---

## #083（2026-12-17）

- **议题**：数据集预览模式下地图点击单景影像保持全集边框可见，点击空白区域恢复当前数据集面板
- **核心结论与变更**：
  1. **保留数据集全量边框与镶嵌图层**：在数据集激活状态下（`state.activeMosaicDatasetCode`），于三维地球点选该数据集内某景影像边框或足迹内部时，`selectAndInspectScene(..., { preserveDatasetMosaic: true })` 保留当前数据集镶嵌上下文及全部参与影像矢量边框、行政区划边界与原图图层，仅将该被点选影像以青色高亮边框（`#22d3ee`）叠加并切换右侧详情卡片为单景详情。
  2. **点击其他位置或关闭单景详情自动恢复数据集面板**：在地球上点击数据集景范围之外的地面、地球外太空空白处（`emptyClick`），或点击单景详情面板右上角关闭按钮时，自动清除单景高亮并重新展开当前选中数据集的右侧信息面板（`#dataset-inspector-card`）。


---

## #084（2026-12-17）

- **议题**：数据集右侧检查器快捷切换“共享/私有”与“锁定/解锁”，以及数据集全生命周期历史记录审计
- **核心结论与变更**：
  1. **可写用户快捷操作**：对数据集拥有写权限（创建人、管理员、可写协作者或可写令牌）的用户，在数据集检查器“创建信息”行右侧提供右对齐快捷按钮切换“开放共享 / 私有”，在“版本状态”行右侧提供右对齐快捷按钮切换“锁定 / 解锁”，无需打开完整编辑弹窗即可一键完成状态变更。
  2. **数据集历史记录（迁移 `0016_dataset_activity_logs.sql`）**：新增 `dataset_activity_logs` 表，对存量数据集幂等回填初始记录，并在创建数据集、增删关联影像（精确记录实际新增/移除景数）、锁定/解锁版本、切换私有/开放共享及修改元数据时自动写入结构化审计流水，按时间倒序在数据集右侧面板实时展示。


---

## #085（2026-12-17）

- **议题**：数据集右侧面板重构为「基本信息 / 影像 / 历史记录」三标签页结构，简化操作栏为纯图标并移除“关闭预览”按钮
- **核心结论与变更**：
  1. **三 TAB 恒定尺寸面板**：将 `#dataset-inspector-card` 拆分为 `基本信息`、`影像`、`历史记录` 三个固定高度滚动标签页（切换标签页保持面板宽高恒定不跳变），并将原副标题中的数据集编码（支持一键复制）与任务分类迁移至 `基本信息` 标签页顶部属性表。
  2. **纯图标操作栏**：将数据集操作按钮（全景定位、复制动态拼接切片地址、编辑数据集、删除数据集）精简为无文字纯图标按钮与标签栏同行右侧排布，移除冗余的“关闭预览”文字按钮。


---

## #086（2026-12-17）

- **议题**：数据入库「任务队列」列表去 AI 化设计重构
- **核心结论与变更**：
  1. **去除嵌套卡片、胶囊标签与圆圈编号步骤链**：移除每条入库任务的外框圆角卡片、彩色背景状态胶囊以及冗余的 `① → ② → ③ → ④` 气泡步骤条，统一改用与「影像检索」「数据集」一致的通栏底边细分割线扁平列表（前导状态圆点 + 等宽文件名 + 无背景状态文本 + 紧凑图标定位按钮）。
  2. **平直下划线筛选栏与分页**：将顶部 5 个圆角筛选胶囊按钮重构为平直直角下划线筛选标签（`全部 / 待审核 / 进行中 / 已入库 / 失败`），待人工审核项去除双层黄框嵌套改为同行内联提示与紧凑操作按钮，并补充每页 10 条底部分页导航。


---

## #087（2026-12-17）

- **议题**：高分系列原始影像（GF-1/2/6/7 L1A）GPU 加速单景预处理与多机分布式扩展架构设计及 `cangling-data-gf` 实现
- **核心结论与变更**：
  1. **独立预处理引擎 `cangling-data-gf`**：在 `/zjs/satway/dev/cangling-data-gf` 建立独立 Rust 工程，支持输入原始目录或 `.tar.gz` 景包，融合完成 RPC00B + DEM 地形正射纠正、基于参考底图（`--ref-raster`）的 Sobel+ZNCC+亚像素抛物面+RANSAC 自动位置校准、4 波段 NIR 补偿 Gram-Schmidt/Brovey 全色锐化、以及全景 Auto-DOS 暗目标去雾辐射增强。
  2. **GPU (`wgpu` WGSL) 与多机并行接入契约**：采用 `wgpu` Vulkan/Metal/DX12 计算着色器（无 GPU 节点自动回退 `rayon` 多核 CPU），单景命令行通过 `run --json-progress` 输出实时流式 JSON 进度并产物化 `analytic_cog.tif`、`visual_cog.tif`、`quicklook.webp`、`stac_item.json` 与 `preprocess_report.json`；同时内置无状态 `worker` 子命令支持多台 GPU 机器并发拉取入库预处理任务。


---

## #088（2026-12-17）

- **议题**：高分 GPU 预处理引擎 `ZSTD` + GPU 金字塔单次 COG 写出加速，以及与 `cangling-catalog` 本地/分布式多机入库流程正式对接
- **核心结论与变更**：
  1. **GPU 金字塔多级下采样 + `ZSTD` 单次 COG 写出（提速 `3.75×`）**：在 `cangling-data-gf` 中新增 `downsample.wgsl` 计算着色器，在显存内链式生成 `1/2, 1/4, 1/8, 1/16, 1/32` 全套金字塔 Overview 并免读盘直出 `quicklook.webp`，通过 `build_overviews("NONE")` + `COMPRESS=ZSTD` + `OVERVIEWS=FORCE_USE_EXISTING` 单次写出双 COG。`1.24 亿像素` 整景 COG 阶段耗时由 `30.26 s` 降至 **`7.28 s`（提速 `4.16×`）**，整景总耗时由 `32.40 s` 降至 **`8.64 s`**。
  2. **`cangling-catalog` 入库无缝衔接（`0017_seed_gaofen_satellites.sql` + `gf_preproc.rs`）**：
     - 补全 `GF1` / `GF2` / `GF6` / `GF7` 卫星字典及真实 NORAD 轨道编号；
     - 在分片上传完成、共享目录扫描与自动盯盘中自动识别高分 `.tar.gz`/`.tgz`/`.tar` 压缩包及含 `.rpb` 的解包景目录（自动合并同景 `MSS` + `PAN`），同时归档 `16-bit analytic_cog`（供模型训练切片）与 `8-bit visual_cog`（供三维地球高清渲染）及透明 `quicklook.webp`；
     - 新增 `/api/v1/ingest/gf-preproc/{enqueue,claim,{job_id}/progress,{job_id}/complete,workers}` 五个多机分布式协调接口，基于 PostgreSQL `FOR UPDATE SKIP LOCKED` 支持多台 GPU 节点并发运行 `cangling-data-gf worker` 水平扩展。


---

## #089（2026-12-17）

- **议题**：数据入库「处理信息」面板展示 Worker 数量与直角小方框状态矩阵，以及无常驻 Worker 节点时自动拉起本机子进程兜底处理
- **核心结论与变更**：
  1. **Worker 实时心跳注册表（`GfWorkerRegistry`）**：在 `cangling-catalog` 内存中维护所有通过 `/api/v1/ingest/gf-preproc/claim`（含队列为空返回 `204` 的空闲轮询心跳）、`/progress` 与 `/complete` 上报的 Worker 节点状态（`IDLE` 空闲待命、`BUSY` 处理中、`OFFLINE` 离线超时），并通过 `GET /api/v1/ingest/stats` 的 `gf_workers` 字段随统计接口零额外开销同步输出。
  2. **无常驻 Worker 自动拉起本机进程兜底（`ensure_gf_fallback_processor`）**：当任务通过分片上传、共享目录扫描或 `/enqueue` 进入高分预处理队列且检测到当前在线外部常驻 Worker 数量为 `0` 时，服务端自动按需拉起本机 `cangling-data-gf` 子进程（注册为 `local-auto-proc` 虚拟节点）排空待处理队列，队列清空或外部常驻 Worker 上线后立即退出释放进程，保持空闲态零额外内存/显存占用。
  3. **「处理信息」直角小方框状态矩阵 UI**：在「数据入库 → 处理信息」面板底部新增严格直角的 Worker 状态栏（`border-radius: 0 !important`），显示在线 Worker 数量、状态摘要及每个 Worker 对应的 `13×13 px` 直角小方框（绿色空闲、青蓝脉冲处理中、灰色离线、无常驻节点时显示虚线框代表本机按需待命，悬停可查看节点 ID、主机、GPU 型号与当前任务进度）。


---

## #090（2026-12-17）

- **议题**：自动流水线卡片新增「配置」按钮与配置弹窗（监听目录、监听处理间隔、只读数据处理 Worker URL）
- **核心结论与变更**：
  1. **动态热更新与持久化监听配置（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：`AutoWatchState` 升级为 `RwLock<Option<PathBuf>>` + `AtomicU64` + `Notify` 即时唤醒机制，管理员通过 `POST /api/v1/ingest/auto-watch` 修改 `watch_dir`（严格校验白名单根目录并自动创建尚不存在的子目录）与 `interval_secs`（`5 ~ 86400` 秒）后立即生效，并持久化至 `catalog_system_settings`（`auto_watch_config`）跨重启保留。
  2. **只读数据处理 Worker URL 与 CLI 双向兼容（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[worker.rs](file:///zjs/satway/dev/cangling-data-gf/src/worker.rs)）**：流水线配置弹窗提供只读的「数据处理 Worker URL」（`<origin>/api/v1/ingest/gf-preproc`）与一键复制按钮；同时更新 `cangling-data-gf worker --coordinator-url` 自动兼容传入根地址或完整 `/api/v1/ingest/gf-preproc` 地址。
  3. **前端「自动流水线配置」弹窗（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：在「自动流水线」卡片右上角新增「配置」按钮，支持编辑监听目录、监听处理的间隔（秒）、定时开关及一键复制只读 Worker URL。


---

## #091（2026-12-17）

- **议题**：解除管理员配置自动流水线监听目录时误用 `CATALOG_SCAN_ALLOWED_ROOTS` 导致的 `401` 拦截，并为 `cangling-data-gf` 全量参数与无子命令启动支持环境变量
- **核心结论与变更**：
  1. **监听目录配置路径解耦与错误码修正（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：管理员在「自动流水线配置」中设置 `watch_dir` 不再受手动扫描白名单 `CATALOG_SCAN_ALLOWED_ROOTS` 限制（仅在显式配置专用 `CATALOG_WATCH_ALLOWED_ROOTS` 时才限制前缀，默认允许管理员配置任意常规服务端目录并支持 `~/...` 自动展开，仅拦截 `/etc`、`/proc`、`/sys` 等操作系统敏感目录），且所有路径校验错误统一返回 `400 InvalidInput` 而非误报“鉴权失败或租约已失效”。
  2. **`cangling-data-gf` 全量环境变量支持（[main.rs](file:///zjs/satway/dev/cangling-data-gf/src/main.rs)、[README.md](file:///zjs/satway/dev/cangling-data-gf/README.md)）**：为 `devices`、`probe`、`gen-sample`、`run`、`worker` 全部命令行参数绑定 `GF_*` 环境变量（同时兼容 `CANGLING_GF_*` 与 `CATALOG_AUTH_TOKEN`），并支持无子命令纯环境变量启动（根据 `GF_MODE` 或 `GF_COORDINATOR_URL` / `GF_INPUT` 自动进入 `worker` 或 `run` 模式），便于容器与多机服务编排。


---

## #092（2026-12-17）

- **议题**：自动监听入库（`AUTO_WATCH_DIR`）拷贝传输中文件的三层写入稳定性防误扫保护
- **核心结论与变更**：
  1. **三层传输稳定性保护（[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)）**：
     - **第一层（临时标记与静默冷却窗口）**：自动识别 `0` 字节占位文件、同目录关联临时文件（`.part` / `.tmp` / `.filepart` / `rsync` 隐藏文件，含解包高分景目录内尚未传完的伴随 `PAN/MSS` 子文件），并对 `mtime` 距当前不足 `CATALOG_WATCH_SETTLE_SECS`（默认 `8` 秒）的新近写入文件/目录直接静默暂缓；
     - **第二层（批量 `500 ms` 双次快照比对）**：针对 `cp -p` / `tar` 等保留历史 `mtime` 的持续写入流，单轮批量采样前后比对文件字节总数、目录子文件数及最新 `mtime`，变化者自动暂缓；
     - **第三层（SHA-256 哈希后一致性复核）**：大文件计算哈希完毕、建单入库前再次核对元数据快照，若哈希期间发生追加写入则在创建 `IngestJob` 前静默跳过，彻底杜绝半截文件产生 `FAILED` 脏记录。
  2. **可观测性反馈（[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-core/src/lib.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：`DirectoryScanReport` 与 `AutoWatchLastRun` 新增 `skipped_transferring_count`，在「自动流水线」底部状态栏与「立即巡检」提示中实时显示“传输中暂缓 N”，待拷贝完成后下一轮巡检自动无损入库。


---

## #093（2026-12-17）

- **议题**：数据入库「任务队列」缺省筛选为「进行中」
- **核心结论与变更**：
  1. 将 `state.ingestJobFilter` 初始默认值设为 `"ACTIVE"`，并将任务队列筛选栏默认激活项由「全部」切换为「进行中」（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）；同时保证在「进行中」默认视图下，后台远程原图拉取任务完成移出活动列表时仍能精准触发完成提示与地图刷新。


---

## #094（2026-12-17）

- **议题**：自动流水线巡检时间与任务队列时间的本地时区转换显示修正
- **核心结论与变更**：
  1. 后端按规范统一输出带 `Z` 的 UTC ISO-8601 时间（如 `08:11:09Z`），此前前端直接截取字符串 `slice(11, 19)` 导致未转换本地时区；现更新 `formatLocalHms` 与 `formatJobCompactTime`（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）统一通过 `new Date(iso)` 转换为浏览器当前本地时区（东八区显示为 `16:11:09`）。


---

## #095（2026-12-17）

- **议题**：Sentinel-2 与 Landsat 分波段（Multi-File Single-Band）整景目录自动识别与 4 波段多光谱合成入库
- **核心结论与变更**：
  1. **整景目录自动识别与子波段免拆分（[multiband_scene.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/multiband_scene.rs)、[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)）**：在目录递归扫描与自动监听（`AUTO_WATCH_DIR`）中新增 `detect_multiband_scene_dir`，自动识别三类公开卫星分波段整景目录：
     - STAC 本地归档分波段目录（含 `metadata.json` / `stac_item.json` + `source/*` 分波段文件）；
     - ESA Sentinel-2 `.SAFE` 标准解包目录（含 `MTD_MSIL*.xml` + `GRANULE/*/IMG_DATA/R10m/*.jp2`）；
     - 平铺分波段目录（同目录存放 `B02/B03/B04/B08` 或 `LC08/LC09 *_SR_B2..B5`）。
     命中后将整个景目录作为 **1 条整景任务**处理，不再向下递归拆分 `B01..B12`、`SCL`、`WVP`、`AOT`、`ST_*`、`QA_*` 等单波段与辅助文件。
  2. **流式 4 波段 + SCL 云掩膜合成与元数据继承**：按 `[Red, Green, Blue, NIR]`（并在存在 Sentinel-2 `SCL` 分类波段时附加第 5 波段像素级云/云阴影 `Alpha` 掩膜）流式合并输出单景 `ZSTD` 标准 COG 与透明 WebP 快视图，完整保留官方景号（`stac_id`）、卫星平台（`S2A/S2B/S2C`、`LANDSAT-8/9`）、云量、采集时间与产品级别，并以核心波段组合 `SHA-256` 保证重复巡检 100% 幂等。


---

## #096（2026-12-17）

- **议题**：自动监听目录中处理完毕（或已归档查重命中）的数据自动移动到「已完成目录」（`processed/`）
- **核心结论与变更**：
  1. **入库后自动移入已完成目录与扫描隔离（[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - 默认启用 `move_to_processed = true`，目标目录缺省为 `<监听目录>/processed`（亦支持管理员在「自动流水线配置」中自定义独立已完成目录路径）；
     - 当文件或分波段/高分整景目录完成标准化入库（`COMPLETED`，含分布式高分 Worker 回调完成与待人工审核补全通过）或经 `SHA-256` 确认为库内已归档条目时，自动将其移动至已完成目录，保留相对于监听目录的子目录结构、同名冲突自动附加时间戳后缀防覆盖、跨分区挂载自动回退复制并清理腾空后的空子目录；
     - 目录递归扫描器显式跳过 `<监听目录>/processed` 及自定义已完成目录，后续每轮巡检不再重复读取已移出文件计算哈希（空闲巡检 `0` 磁盘读开销）。
  2. **配置弹窗与状态栏展示（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：「自动流水线配置」弹窗新增「入库完成后源文件处理（移动到已完成目录 / 保留在原监听目录）」与「已完成目录（可选自定义）」配置项并持久化至 `auto_watch_config`，底部状态栏同步展示 `已归档移出 N`。


---

## #097（2026-12-17）

- **议题**：全库数据表、分区表、索引与迁移记录表统一增加 `cc_` 命名空间前缀，支持多服务共享同一 PostgreSQL 数据库实例
- **核心结论与变更**：
  1. **全量表名与索引 `cc_` 前缀规范化（[02-metadata-schema-and-storage.md](file:///zjs/satway/dev/cangling-catalog/design/02-metadata-schema-and-storage.md)、[AGENTS.md](file:///zjs/satway/dev/cangling-catalog/AGENTS.md)）**：
     - 全部 15 张业务表与 10 张年份分区子表统一收敛至 `cc_*` 前缀：`cc_constellations`、`cc_satellites`、`cc_imagery_items`（及 `cc_imagery_items_*` 分区）、`cc_imagery_assets`、`cc_imagery_offerings`、`cc_ingest_jobs`、`cc_system_settings`（原 `catalog_system_settings`）、`cc_admin_users`、`cc_admin_sessions`、`cc_user_access_tokens`、`cc_model_datasets`、`cc_model_dataset_items`、`cc_dataset_collaborators`、`cc_dataset_access_tokens`、`cc_dataset_activity_logs`；所有索引统一前缀 `idx_cc_*`。
     - 迁移历史表独立为 **`cc_schema_migrations`**（并使用专属会话咨询锁），彻底避免与其他基于 `sqlx` 的 ImageBot 微服务共用同一库时在 `_sqlx_migrations` 上发生冲突。
  2. **新库零污染建表 + 存量库事务级原地无损升级（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、`migrations/0001..0018`）**：
     - `migrations/0001..0018` 全部直接创建与操作 `cc_*` 表，确保接入全新库或已有其他服务表的共享库时绝不触碰任何无前缀表名；
     - `CatalogRepository::migrate()` 内置存量库自动识别与单事务原地升级逻辑：若检测到旧版 `cangling-catalog` 无前缀表（`imagery_items` + `imagery_assets` + `_sqlx_migrations`）且尚未迁移为 `cc_*`，则在单个事务内原子执行全部表、分区、索引与检查约束重命名并同步迁移历史至 `cc_schema_migrations`，实现存量数据零丢失平滑过渡。


---

## #098（2026-12-17）

- **议题**：将 `cc_` 数据库命名规范正式写入 `AGENTS.md` 工程红线；数据集详情面板禁止手动关闭并移除顶部拼接状态条
- **核心结论与变更**：
  1. **`AGENTS.md` 固化 `cc_` 数据库命名规范（[AGENTS.md](file:///zjs/satway/dev/cangling-catalog/AGENTS.md)）**：在「3. 数据建模与数据库演进规范」中单列强制规范，明确所有业务主表（`cc_*`）、声明式分区子表（`cc_imagery_items_*`）、迁移版本记录表（`cc_schema_migrations`）、索引（`idx_cc_*`）与表级命名约束（`cc_*`）均须严格使用 `cc_` 命名空间前缀，严禁新建无前缀表或写入默认 `_sqlx_migrations`。
  2. **数据集详情面板常驻不可关闭并移除顶部拼接状态条（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 移除右侧数据集属性面板（`#dataset-inspector-card`）右上角的 `×` 收起按钮（`#btn-close-ds-inspector`），选中数据集后右侧 3-TAB 面板（基本信息 / 分页影像列表 / 历史记录）保持常驻展示；在地球上点选单景边框查看单景详情后关闭单景弹窗或点击空白地球区域仍自动恢复当前数据集面板。
     - 彻底移除地球左上角数据集拼接状态横幅（`#mosaic-active-banner`、`.mosaic-banner` 及 `全景 / 原图1 / 原图2 / 拼接信息 / 关闭预览` DOM 与事件逻辑），避免多景原图数据集收起面板后顶部横幅拥挤难展示的问题。


---

## #099（2026-12-17）

- **议题**：数据集列表顶部移除刷新按钮，替换为收起左侧列表按钮，并在地图顶栏最左侧提供展开列表入口
- **核心结论与变更**：
  1. **左侧数据集列表收起与展开双态布局（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 移除数据集检索栏右侧低频的「刷新」图标按钮（`#btn-refresh-datasets`），原位替换为经典分栏收起图标按钮（`#btn-collapse-datasets`，`收起左侧数据集列表`）；
     - 收起后工作区网格切换为全宽地图画布（`.shell.workspace.datasets-sidebar-collapsed`），同时在地图上方图层工具栏（`.map-hud-top`）最左端（与原列表检索栏同一水平视觉带、完全不遮挡三维地球任何画布或内置控件）呈现配对的「`展开列表`」按钮（`#btn-expand-datasets`）；
     - 点击「`展开列表`」、再次点击顶部导航栏「`数据集`」或切换到其他一级导航标签页时，均自动恢复展开左侧栏并触发三维地球画布自适应重绘（`resize`）。


---

## #100（2026-12-17）

- **议题**：自动监听目录与子目录新增 `.zip` 影像压缩包自动识别、智能分流解包与入库支持
- **核心结论与变更**：
  1. **高分 GPU 预处理引擎 `cangling-data-gf` 原生支持 `.zip` 输入（[package.rs](file:///zjs/satway/dev/cangling-data-gf/src/package.rs)、[main.rs](file:///zjs/satway/dev/cangling-data-gf/src/main.rs)）**：在 `.tar.gz` / `.tgz` / `.tar` 基础上新增 `safe_unpack_zip`（支持 `Deflate` / `Deflate64` / `ZIP64`，内置 Zip-Slip 路径越界防护、符号链接拦截与 64 GiB 解压容量上限保护）。
  2. **编目中心 `catalog-ingest` 递归扫描 `.zip` 并按包内结构智能路由（[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)、[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)）**：
     - 递归扫描监听目录及各级子目录中的 `.zip` 文件，并享受完整三层传输稳定性保护、基于 `.zip` 原包 `SHA-256` 的幂等查重及完成后移入 `processed/<相对子目录>/`；
     - 先仅读取 `.zip` 中央目录（亚毫秒级，不解压像素）：若含 `.rpb` / `.rpc` / `_rpc.txt` 几何模型文件则直接路由至 `cangling-data-gf`（本地或分布式 GPU Worker）；
     - 若不含外部 `.rpb` 文件，则安全解压至受管临时目录并自动剥离单层外壳目录（忽略 `__MACOSX` 与隐藏元数据），自动识别并分流处理：① Sentinel-2 `.SAFE.zip` / Landsat / STAC 分波段包（合并为 4 波段 `ZSTD` COG）、② 内嵌 GDAL `RPC` 域的 L1A 原始景（转交 `cangling-data-gf`）、③ 标准正射 GeoTIFF / JP2 单景包（空间预检与标准化 COG 入库）。


---

## #101（2026-12-17）

- **议题**：修复新任务进入处理过程后「任务队列 -> 进行中」列表仍显示为空的前后端竞态与延迟登记问题
- **核心结论与变更**：
  1. **前端消除轮询停止竞态并保持「数据入库」页盯盘心跳（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 定位根因：此前任务队列默认筛选为「进行中」（`ACTIVE`）且初始无活动任务时，`loadIngestJobs` 立即调用了 `stopJobsPolling()`（甚至在 `Promise.all([loadIngestStats, loadIngestJobs])` 中覆盖了 `loadIngestStats` 检测到 `running_sweep: true` 后刚启动的轮询定时器），且点击「立即巡检」/「手动扫描」等待服务端返回期间未提前开启轮询，导致后台新任务启动后列表不再自动刷新。
     - 统一由 `syncIngestPollingMode()` 管理轮询速率：只要存在活动任务、目录巡检扫描中（`running_sweep` / `manualScanInFlight`）或 Worker 忙碌即保持 `1s` 高频进度刷新；停留在「数据入库」页且空闲时保持 `3s` 轻量心跳，新任务一进入处理立即自动切入高频刷新并渲染进度条。
  2. **后端大文件与压缩包在计算 `SHA-256` 前即刻预登记 `VERIFYING` 任务（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)）**：
     - 此前 2 GB 级 `.tar.gz` / `.zip` 需先读完磁盘算完 `SHA-256`（耗时数十秒）及归档对象存储后才写入 `cc_ingest_jobs`，导致流水线虽已显示“正在扫描处理中”，数据库“进行中”队列在前一分钟内仍无记录。
     - 新增路径级活动任务快筛（`find_active_or_review_job_by_source_ref`）与 `create_ingest_job` 幂等 `ON CONFLICT (job_id) DO UPDATE`：对 `>= 16 MB` 文件、压缩包及整景目录在读取 `SHA-256` 前即刻写入 `VERIFYING` 任务单（若复核发现仍在拷贝或命中库内查重则自动清理临时 `VERIFYING` 单，不留脏记录），使任务从第 1 秒起即可在「进行中」队列实时看到阶段进度。


---

## #102（2026-12-17）

- **议题**：「自动流水线配置」弹窗升级为双 TAB 对话框（`目录监听` | `GF系列`），支持禁止 `visual-cog` 输出以节省存储与归档耗时
- **核心结论与变更**：
  1. **固定尺寸双 TAB 配置弹窗与 `visual-cog` 开关（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 将 `#modal-pipeline-config` 改造为固定宽高、直角底线的双 TAB 对话框（切换标签页弹窗大小不变）：第 1 页「`目录监听`」（监听目录、处理间隔、定时开关、完成后移入已完成目录策略），第 2 页「`GF系列`」（允许/禁止输出 8-bit `visual_cog.tif`、COG 压缩算法 `ZSTD/LZW/DEFLATE`、全色锐化融合模式、以及只读高分数据处理 Worker URL）；
     - 勾选状态变更时说明文字同步联动提示。
  2. **后端持久化联动与单 `analytic_cog` 自然真彩色波段自适应（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)、[cog_writer.rs](file:///zjs/satway/dev/cangling-data-gf/src/cog_writer.rs)、[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-tile/src/lib.rs)）**：
     - `gf_emit_visual_cog`、`gf_cog_compress`、`gf_pan_sharpen` 统一持久化至 `cc_system_settings`（`auto_watch_config`），同步作用于本机 `cangling-data-gf run`（自动传递 `--no-visual-cog`）及分布式 Worker 任务认领载荷；
     - 在 `cangling-data-gf` 写出 4 波段 16-bit `analytic_cog.tif`（`[B1=Blue, B2=Green, B3=Red, B4=NIR]`）时写入 GDAL `ColorInterpretation` 波段色彩标记，并在 `catalog-tile` 的 `AutoRgb` 渲染器中自动识别 `[RedBand, GreenBand, BlueBand]`（`[3, 2, 1]`），确保禁止 `visual-cog` 后地球动态瓦片依然呈现准确自然真彩色而不会红蓝通道颠倒。


---

## #103（2026-12-18）

- **议题**：真实 `GF-1B`（15.84 亿像素）CPU vs GPU 基准对比报告与混合流水线性能优化（显存缓冲池复用 + 双缓冲异步分块 I/O + 零 PCIe 往返混合金字塔 + 单 COG 快视图直出）
- **核心结论与变更**：
  1. **混合加速流水线优化（[gpu.rs](file:///zjs/satway/dev/cangling-data-gf/src/gpu.rs)、[pipeline.rs](file:///zjs/satway/dev/cangling-data-gf/src/pipeline.rs)、[cog_writer.rs](file:///zjs/satway/dev/cangling-data-gf/src/cog_writer.rs)）**：
     - `GpuPreprocessor` 引入持久化 `GpuTileBufferPool` 与零拷贝 `padded_u16_cow`，消除每景 `2,000` 次 Vulkan 显存分配/释放与 `~10 GB` 临时字节克隆；
     - 正射融合阶段改造为 `sync_channel(2)` 双缓冲异步预读/GPU 计算/直方图写盘重叠流水线，使 `GF1B` 15.84 亿像素的核心正射与全色融合阶段从 `44.38 s` 降至 **`19.17 s`（`82.66 MPix/s`，比 24 核 32 线程 `i9-14900HX` 的 `42.00 s` 快 `2.19 倍`）**；
     - Level-1 `2×2` 低算术强度金字塔下采样改为主机 DDR5 内存原地并行与异步读盘重叠，消除 `~24 GB` 跨 PCIe `x8` 往返搬运，并在 `--no-visual-cog` 模式下直接从 `16-bit` 概览层极速渲染 `quicklook.webp`（省去 `15.84 亿`像素全尺寸 8-bit 渲染与 `1.58 GB` 内存）。
  2. **真实 `GF1B`（2.05 GB 原包，`39,904 × 39,706 × 4`）实测提速与零损验证**：
     - **GPU 双 COG 全流程**：`193.70 s` → **`128.55 s`（`2m 08.5s`，提速 `-33.6%`，反超 32 线程 `i9-14900HX` 的 `148.63 s` 达 `20.1 秒`，且主机 CPU 核时仅 `436.8 CPU·s` vs 纯 CPU `934.0 CPU·s`）**；
     - **GPU 单 COG（`--no-visual-cog`）全流程**：`167.61 s` → **`91.75 s`（`1m 31.8s`，提速 `-45.3%`，峰值内存降至 `8.14 GiB`，主机 CPU 核时仅 `281.4 CPU·s`，输出体积减少 `4.07 GB`）**；
     - **严格无损等价**：优化前后生成的 `7.01 GB` `analytic_cog.tif` 文件 `SHA-256`（`ff5fca88...`）**100% 逐字节完全一致**。


---

## #104（2026-12-18）

- **议题**：高分预处理与自动流水线配置新增「目标投影坐标系（Target CRS）」参数，缺省为国家 2000 大地坐标系 `CGCS2000 (EPSG:4490)`
- **核心结论与变更**：
  1. **`cangling-data-gf` 原生支持 `--target-crs` / `GF_TARGET_CRS`（[kernel_types.rs](file:///zjs/satway/dev/cangling-data-gf/src/kernel_types.rs)、[cog_writer.rs](file:///zjs/satway/dev/cangling-data-gf/src/cog_writer.rs)、[pipeline.rs](file:///zjs/satway/dev/cangling-data-gf/src/pipeline.rs)、[main.rs](file:///zjs/satway/dev/cangling-data-gf/src/main.rs)、[worker.rs](file:///zjs/satway/dev/cangling-data-gf/src/worker.rs)）**：
     - 缺省输出 **`EPSG:4490`（CGCS2000 国家 2000 经纬度）**，同时支持 `CGCS2000_GK3`（CGCS2000 3度带高斯-克吕格按景中心经度自动选带 `EPSG:4534..4554`）、`CGCS2000_GK6`（6度带 `EPSG:4502..4512`）、`EPSG:4326`（WGS84）、`WGS84_UTM`（自动分带）、`EPSG:3857`（Web Mercator）及任意自定义 `EPSG:<code>`；
     - `EPSG:4490` / `EPSG:4326` 零重采样开销单遍直出 COG；平面投影目标（高斯-克吕格 / UTM / Web Mercator）通过多线程 `gdalwarp -of COG` 自动按真实米级 GSD 重投影写出，并保持 STAC / 数据库 `footprint` 与 `bbox` 严格遵循 `EPSG:4326` 空间红线。
  2. **`cangling-catalog` 持久化配置与「GF系列」UI 选项（[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在「自动流水线配置 → `GF系列`」新增「目标投影坐标系」下拉框（缺省 `CGCS2000 经纬度 (EPSG:4490)`）与自定义 EPSG 输入框，持久化至 `cc_system_settings`（`auto_watch_config.gf_target_crs`），同步传递给本机 `cangling-data-gf` 与分布式 Worker 节点；入库时自动将实际输出 CRS 写入 `cangling:native_crs`。


---

## #105（2026-12-18）

- **议题**：高分影像预处理输出影像的同时同步生成精度与溯源报告（明确记录基准参考影像与高程模型 DEM），并在编目入库与前端资产列表归档展示
- **核心结论与变更**：
  1. **高分预处理引擎同步产出双格式精度报告（[accuracy_report.rs](file:///zjs/satway/dev/cangling-data-gf/src/accuracy_report.rs)、[dem.rs](file:///zjs/satway/dev/cangling-data-gf/src/dem.rs)、[pipeline.rs](file:///zjs/satway/dev/cangling-data-gf/src/pipeline.rs)、[cog_writer.rs](file:///zjs/satway/dev/cangling-data-gf/src/cog_writer.rs)）**：
     - 每次输出 COG 影像时同步在输出目录生成人类可读的中文 `accuracy_report.md` 与机器可读的 `accuracy_report.json`，并挂载至 `stac_item.json` 与 `preprocess_report.json`；
     - 报告完整记录：① **目标空间参考系（如 `EPSG:4490` CGCS2000）、目标分辨率、栅格尺寸与覆盖面积**；② **高程模型（DEM）使用说明**（是否加载外部 DEM、文件名与路径、原始坐标系、估算分辨率、景内最小/均值/最大高程统计，未提供外部 DEM 时明确说明采用 RPC 常高程面）；③ **基准参考影像与几何精校正精度**（是否使用基准参考影像、文件名与路径、原始坐标系与分辨率、候选/匹配/RANSAC 内点数量、校正前后平面中误差 RMSE（米/像元）、仿射补偿系数与自动精度评定等级，未配置基准底图时明确标注为星载原始 RPC 定位）；④ 融合、辐射校正与压缩配置。
  2. **编目入库归档与前端展示（[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `finalize_gf_output_dir_to_bundle` 自动将 `accuracy_report.md` 与 `accuracy_report.json` 归档至受管存储 `reports/{date_prefix}/` 并挂载为 `cc_imagery_assets` 的 `accuracy_report` / `accuracy_report_json` 资产，同时将 `cangling:dem_source`、`cangling:reference_imagery`、`cangling:accuracy_grade` 写入 `cc_imagery_items.properties`；
     - 前端景详情资产列表新增「精度与溯源报告 (Markdown)」与「精度报告数据 (JSON)」中文标签，支持直接下载查看。


---

## #106（2026-12-18）

- **议题**：为 `cangling-data-gf run` 增加独立目录批处理能力（自动递归发现压缩包与已解压景目录，逐景处理并输出汇总报告）
- **核心结论与变更**：
  1. **批处理目录发现与顺序执行引擎（[batch.rs](file:///zjs/satway/dev/cangling-data-gf/src/batch.rs)、[main.rs](file:///zjs/satway/dev/cangling-data-gf/src/main.rs)）**：
     - 当 `cangling-data-gf run -i <PATH> -o <OUT>` 传入单个文件或单景已解压目录（直接含 `*.tif` + `*.rpb/.rpc`）时，保持原有单景直出模式 100% 兼容；
     - 当 `--input` 指向包含多个压缩包（`.tar.gz` / `.tgz` / `.tar` / `.zip`）或已解压景子目录的文件夹时，自动递归发现所有待处理景，按相对子路径分别输出至 `<output-dir>/<相对路径>/`（含每景 COG、快视图与 `accuracy_report.{md,json}`），并在输出根目录生成批处理汇总报告 `batch_report.json` 与 `batch_report.md`；
     - 新增 `--skip-existing`（`GF_SKIP_EXISTING`）断点续跑跳过已完成景，以及 `--fail-fast`（`GF_FAIL_FAST`）遇错即停开关（默认单景失败记录错误并继续处理后续景）。
  2. **端到端验证（[e2e_pipeline.rs](file:///zjs/satway/dev/cangling-data-gf/tests/e2e_pipeline.rs)）**：新增 `batch_directory_discovers_archives_and_subdirs_and_supports_skip_existing` 端到端测试验证混合压缩包/嵌套子目录扫描、汇总报告写出与断点跳过逻辑。


---

## #107（2026-12-18）

- **议题**：将预处理引擎工程 `cangling-data-gf` 正式更名为 `cangling-data`，为多格式遥感与空间数据扩展、独立源码仓库管理及 GitHub Actions Docker 镜像构建做准备
- **核心结论与变更**：
  1. **工程目录、Crate 与二进制全面更名（`/zjs/satway/dev/cangling-data`）**：
     - 目录由 `cangling-data-gf` 重命名为 `cangling-data`，`Cargo.toml` 包名及可执行文件名变更为 `cangling-data`（库名 `cangling_data`），同步更新 `AGENTS.md`、`README.md`、CLI 帮助信息、STAC `cangling:processor`、精度报告引擎标识、WGSL Shader 标签、测试与示例程序。
  2. **`cangling-catalog` 适配与向后兼容（[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)）**：
     - 默认自动探测路径切换为 `cangling-data`（优先 `/zjs/satway/dev/cangling-data/target/release/cangling-data` 与 `/usr/local/bin/cangling-data`），同时支持 `CATALOG_DATA_PREPROC_BIN` 与旧环境变量 `CATALOG_GF_PREPROC_BIN`。


---

## #108（2026-12-18）

- **议题**：为 `cangling-data` 增加原生 `cangling-broker` gRPC 进度与结果上报模块，支持 K3s 一次性容器任务模式
- **核心结论与变更**：
  1. **原生 gRPC 协议与工作流契约对齐（[broker_reporter.rs](file:///zjs/satway/dev/cangling-data/src/broker_reporter.rs)）**：
     - 对照 `cangling-broker/proto/queue.proto`（`dispatcher.v1.MessageQueue/AcceptMessages`）、`cangling-broker/python` 与 `cangling-ai/cangling/workflow/workflow.py`，采用 `tonic` + `prost` 零 `protoc` 依赖直接实现 gRPC 客户端（支持 `CL_BROKER_AUTH_TOKEN` Bearer 鉴权、`x-client-version` / `x-client-host` 元数据头、HTTP/2 Keepalive、断线指数退避重试与进程退出前可靠 `flush()`）；
     - 环境变量自动感知：仅当 `CL_BROKER_ADDR`（兼容 `KAFKA_SERVER_IP_PORT`）与 `CL_BROKER_TOPIC`（兼容 `KAFKA_TOPIC`）同时配置时自动建立连接，未配置时零网络开销静默跳过；
     - 完整发送与 `ImageBotEngine` 一致的生命周期消息：`node_begin` → `step_begin` / `step_progress` / `node_progress` / `step_end` → `output` → `node_end`；当配置 `NODE_OUTPUT` 时同步将输出产物路径与精度等级写入 `<NODE_OUTPUT>/output.json`。
  2. **单景与批处理全接入（[main.rs](file:///zjs/satway/dev/cangling-data/src/main.rs)、[README.md](file:///zjs/satway/dev/cangling-data/README.md)）**：`cangling-data run`（含纯环境变量无子命令启动）单景与目录批处理模式均已接入实时进度与成功/失败结果上报。


---

## #109（2026-12-21）

- **议题**：`cangling-data` 原生 `S3_*` 对象存储直连支持、`USER root` 容器镜像打包与无硬件 GPU 时自动回退原生多核引擎
- **核心结论与变更**：
  1. **原生 S3 输入/输出直连（[s3.rs](file:///zjs/satway/dev/cangling-data/src/s3.rs)、[main.rs](file:///zjs/satway/dev/cangling-data/src/main.rs)、[batch.rs](file:///zjs/satway/dev/cangling-data/src/batch.rs)）**：
     - 通过 `S3_*` 环境变量（`S3_ENDPOINT`、`S3_ACCESS_KEY`、`S3_SECRET_KEY`、`S3_REGION`、`S3_BUCKET`、`S3_PATH_STYLE`、`S3_SESSION_TOKEN`、`S3_ALLOW_INSECURE`）实现纯安全 Rust AWS SigV4 对象存储客户端；
     - `--input`（`GF_INPUT`）、`--output-dir`（`GF_OUTPUT_DIR`）、`--dem`（`GF_DEFAULT_DEM`）、`--ref-raster`（`GF_DEFAULT_REF_RASTER`）全面支持 `s3://<bucket>/<key_or_prefix>`（含单文件与批处理目录前缀拉取、本地临时目录高速 COG 构建、大于 16 MiB 自动 S3 Multipart 分片上传、S3 远端 `--skip-existing` 断点跳过），并将最终 `s3://...` 产物 URI 直接上报至 `cangling-broker` 与 `<NODE_OUTPUT>/output.json`。
  2. **容器 `USER root` 打包与软件 Vulkan 回退优化（[Dockerfile](file:///zjs/satway/dev/cangling-data/Dockerfile)、[Dockerfile.ci](file:///zjs/satway/dev/cangling-data/Dockerfile.ci)、[pipeline.rs](file:///zjs/satway/dev/cangling-data/src/pipeline.rs)）**：
     - 镜像运行时统一改为 `USER root`，消除挂载宿主机卷/K3s PVC 及直通 `/dev/dri` GPU 设备时的权限壁垒；
     - `--device auto` 模式下若仅探测到软件模拟 Vulkan（`llvmpipe` / `DeviceType::Cpu`），自动切换至性能更高的原生 `rayon` 多核 CPU 核函数。


---

## #110（2026-12-22）

- **议题**：修复入库任务队列点击「强制重新导入」后因历史任务 SHA-256 幂等拦截与扫描时序竞争导致不显示新任务的问题
- **核心结论与变更**：
  1. **解除已删影像与强制重导的历史任务 SHA-256 误拦截（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - `find_active_or_review_job_by_sha256` 中对 `COMPLETED` 状态增加 `AND target_item_id IS NOT NULL` 约束，避免影像被删除（`target_item_id` 置空）后仍被旧 `COMPLETED` 任务行误判去重跳过；
     - `api_reimport_ingest_job` 新增 `find_linked_item_ids_for_reimport` 与 `purge_historical_jobs_for_reimport`，彻底清理同源旧影像、旧受管文件及历史终态任务（`COMPLETED` / `FAILED` / `REJECTED` / `NEEDS_REVIEW`）。
  2. **消除扫描冷却延迟与前端筛选视图联动（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 强制重导改为调用 `run_immediate_watch_sweep_once`（跳过 `AUTO_WATCH_DIR` 的 `mtime` 冷却窗口与 `500ms` 双采样等待），并在接口返回前轮询等待新 `VERIFYING` 任务落库；
     - 前端重导成功后若当前处于「已完成 / 异常」筛选标签，自动切回「进行中」（`ACTIVE`）第一页并触发高频进度刷新；
     - 新增通用 Primer 深浅双主题二次确认模态框 `#modal-confirm-dialog`（`showConfirmDialog`），全面替换「强制重新导入」、「永久删除编目影像」、「吊销访问令牌」、「移除数据集样本」及「删除公开数据源」等全部浏览器原生 `window.confirm` 弹窗。


---

## #111（2026-12-22）

- **议题**：将预处理精度与溯源报告升级为包含全部样式、快视图与结构化数据的自包含单页 HTML（`accuracy_report.html`）
- **核心结论与变更**：
  1. **零外部依赖自包含单页 HTML 报告（[accuracy_report.rs](file:///zjs/satway/dev/cangling-data/src/accuracy_report.rs)、[pipeline.rs](file:///zjs/satway/dev/cangling-data/src/pipeline.rs)）**：
     - 新增 `render_accuracy_report_html` 与 `write_accuracy_report_html`，直接输出单个 `accuracy_report.html` 文件（内联 Primer 深/浅色双主题 CSS、`@media print` A4/PDF 打印排版、Base64 `data:image/webp` 正射透明快视图、校正前后 RMSE 对比条形图、6 参数 RPC 仿射补偿系数表、DEM 高程剖面标尺，以及 `<script id="accuracy-report-data" type="application/json">` 完整原始数据载荷与一键复制/下载 JSON 按钮）。
  2. **编目中心单文件归档与浏览器内联沙箱预览（[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 当输出包含 `accuracy_report.html` 时，`cangling-catalog` 仅归档该自包含单页 HTML 报告资产（`accuracy_report_html`），避免资产列表出现多份散装报告文件；
     - `/api/v1/items/{id}/assets/accuracy_report_html` 以 `Content-Disposition: inline` 配合 `Content-Security-Policy: sandbox ...` 安全沙箱头直接返回，点击资产即可在浏览器新标签页交互查阅、切换深浅色、导出 JSON 或打印 PDF。


---

## #112（2026-12-22）

- **议题**：消除按需在线检索产生大量 `EARTH_SEARCH:sentinel-2-l2a`（`VENDOR_HARVEST`）刷屏任务记录的问题
- **核心结论与变更**：
  1. **交互式在线检索静默元数据同步（[stac_sync.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/stac_sync.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - 新增 `sync_external_stac_search_quiet`，用户前端按需在线检索外部公开 STAC 目录时仅静默缓存元数据（`REMOTE_CATALOG`），不再向 `cc_ingest_jobs` 写入 `VENDOR_HARVEST` 任务单（仅显式调用管理员 `/api/v1/ingest/sync-stac` 或 CLI `sync-stac` 批量采集时才登记任务）。
  2. **任务行操作收敛（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 移除与整行点击重复的准星「定位查看」按钮；「强制重新导入」按钮仅对本地文件入库任务开放，对 `VENDOR_HARVEST` / `REMOTE_PULL` 自动隐藏。


---

## #113（2026-12-22）

- **议题**：将「强制重新导入」升级为**原地无损复用既有编目记录**（保持影像 `id`、模型数据集成员关联及外部引用不变）
- **核心结论与变更**：
  1. **三级身份匹配与原地原子替换 + 旧文件事务后 GC（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)）**：
     - 新增 `upsert_item_and_assets_with_gc` 与 `upsert_item_assets_and_gc_storage`：按 `canonical_hash` → `stac_id`（兼容精配准后景中心微移跨桶）→ `raw_archive` `checksum_sha256`（兼容普通单文件 GeoTIFF）三级匹配既有 `(id, acquisition_time)`；
     - 重导启动时**不再删除 `cc_imagery_items`**（重处理期间原影像与数据集始终在线可用，若预处理异常也不破坏旧数据）；待新产物就绪后在同一事务内原地更新几何/属性与 `cc_imagery_assets`（并自动移除旧版散装 `.md`/`.json` 报告行），事务提交后自动回收被取代的旧 S3/POSIX 物理文件。
  2. **瓦片缓存指纹轮换（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)）**：
     - 单景动态 XYZ 瓦片缓存前缀升级为 `{item.id}_{asset_sha8}`，数据集镶嵌缓存指纹始终混入成员资产 `href` 摘要，确保影像 `id` 不变的前提下重导完成后立即渲染最新精校正切片，绝不命中旧瓦片缓存。


---

## #114（2026-12-22）

- **议题**：补齐大型高分景在多级金字塔落盘、ZSTD COG 压缩与 S3 对象存储归档阶段的细粒度实时进度提示
- **核心结论与变更**：
  1. **多级金字塔落盘与 COG 压缩字节实时心跳（[cog_writer.rs](file:///zjs/satway/dev/cangling-data/src/cog_writer.rs)、[pipeline.rs](file:///zjs/satway/dev/cangling-data/src/pipeline.rs)）**：
     - `attach_gpu_overviews_u16_with_progress` / `attach_gpu_overviews_rgba8_with_progress` 按 `1/2..1/64` 层级逐层汇报金字塔写入进度；
     - `transcode_staging_to_cog_with_progress` 在 GDAL `create_copy` 压缩期间通过作用域监听线程每秒采样 `.tif` / `.tif.tmp` 实时落盘字节数（如 `已写出 620 MB · 14s`），彻底消除 16 GB+ 大景在 86%~96% 阶段长时间静止无提示的现象。
  2. **编目中心全链路子阶段透传与 S3 分片归档进度（[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)）**：
     - `translate_gf_stage_cn` 不再丢弃子阶段详情文本；子进程进度平滑映射至 `2%~91%`，并在 S3/受管存储归档阶段按 `16-bit 分析 COG`（92%）、`8-bit 真彩色 COG`（96%）、`快视图与单页 HTML 精度报告`（98%）分步刷新数据库进度。


---

## #115（2026-12-22）

- **议题**：建立外部基础空间数据库卷 `cangling-base-data`（`CANGLING_BASE_DATA_DIR` + 容器 Volume 挂载），并在 `cangling-data` 中落地多级 DEM 自动优选、EGM2008 正高→WGS84 椭球高自动归算与大底图按窗口低内存读取
- **核心结论与变更**：
  1. **构建本机 `/zjs/satway/cangling-base-data` 标准数据卷**：
     - 复制全国 1,131 幅 1 角秒（~30m）Copernicus DEM GLO-30 COG 与全球 ETOPO 2022 60s 兜底高程至 `dem/`，使用 `gdalbuildvrt -resolution highest -vrtnodata -32768` 构建 `relativeToVRT="1"` 跨挂载点可移植虚拟镶嵌 `china_cop30.vrt` 与 `global_etopo2022.vrt`；
     - 在 `geoid/` 内预置 NGA/PROJ 官方 `us_nga_egm08_25.tif`（EGM2008 2.5' 大地水准面差距格网）与 `egm96_15.gtx`；预留 `dem/custom/` 与 `ref/` 基准正射底图自动发现目录。
  2. **外部环境变量驱动与容器镜像 Volume 解耦（[base_data.rs](file:///zjs/satway/dev/cangling-data/src/base_data.rs)、[Dockerfile](file:///zjs/satway/dev/cangling-data/Dockerfile)、[Dockerfile.ci](file:///zjs/satway/dev/cangling-data/Dockerfile.ci)）**：
     - 新增 `CANGLING_BASE_DATA_DIR`（兼容别名 `GF_BASE_DATA_DIR` 与 CLI `--base-data-dir`，容器镜像默认 `ENV CANGLING_BASE_DATA_DIR=/cangling-base-data` 并声明 `VOLUME ["/data", "/app/work", "/cangling-base-data"]`），大体积基础数据不再打入镜像层，通过宿主机/K3s 只读 Volume 挂载即插即用；
     - 未显式传入 `--dem` / `--ref-raster` 时，自动按待处理景 WGS84 `bbox` 优选 `dem/custom/` → `dem/china_cop30.vrt` → `dem/global_etopo2022.vrt` 多级高程链，并在 `ref/` 中自动匹配空间重叠度与分辨率最优的基准底图。
  3. **EGM2008 正高 → WGS84/CGCS2000 椭球高基准归算与大底图窗口化读取（[dem.rs](file:///zjs/satway/dev/cangling-data/src/dem.rs)、[coregister.rs](file:///zjs/satway/dev/cangling-data/src/coregister.rs)、[accuracy_report.rs](file:///zjs/satway/dev/cangling-data/src/accuracy_report.rs)）**：
     - 自动采样景内 EGM2008/EGM96 大地水准面差距 $N$ 将正高 $H$ 归算为星载 RPC 物理定义的椭球高 $h = H + N$（同时支持沿海/境内外多级 DEM 无值区平滑互补，避免近海无值区被山地均高污染），并在单页 HTML 精度报告与编目 STAC 属性（`cangling:dem_vertical_datum`、`cangling:geoid_undulation_m`）中完整溯源；
     - 将投影坐标系基准底图与投影 DEM 由整幅读内存升级为**按重叠像素窗口 + 金字塔上限裁剪读取**，支持直接挂载全省/全国 TB 级高斯克吕格/UTM 投影 DOM VRT 而不发生内存暴涨。


---

## #116（2026-12-22）

- **议题**：消除 76%~80% 多级金字塔下采样/1/2 大层级落盘阶段以及 91%~98% 多 GB COG 上传 S3 阶段的进度静默窗口
- **核心结论与变更**：
  1. **多级金字塔逐级下采样与逐波段字节加权落盘进度（[cpu_kernel.rs](file:///zjs/satway/dev/cangling-data/src/cpu_kernel.rs)、[gpu.rs](file:///zjs/satway/dev/cangling-data/src/gpu.rs)、[cog_writer.rs](file:///zjs/satway/dev/cangling-data/src/cog_writer.rs)、[pipeline.rs](file:///zjs/satway/dev/cangling-data/src/pipeline.rs)）**：
     - 在 16-bit 与 8-bit 金字塔下采样循环中按 `1/4, 1/8, 1/16...` 逐层汇报尺寸与完成度；
     - 在向暂存 GeoTIFF 注入金字塔前新增「预分配 N 级金字塔目录」提示，并对大尺寸层级（如 4.3 GB 的 16-bit `1/2` 与 2.1 GB 的 8-bit `1/2`、`1/4` 层级）细化至**逐波段/通道 + 实时已写 MB / 总 MB** 汇报，同时拆分 16-bit 与 8-bit 暂存盘刷盘提示。
  2. **S3 大文件单遍流式哈希与分片实时 MB 进度（[s3.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/s3.rs)、[posix.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/posix.rs)、[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)）**：
     - `put_file_streaming_with_progress` 将原先「先全文件读一遍算 SHA-256、再全文件读第二遍分片上传」合并为**单遍分片读取同步计算全文件 SHA-256**（单景 GF-7 省去约 11.6 GB 磁盘重复读取），并按每 128 MiB 实时刷新 S3 归档进度（如 `2144 / 6758 MB · 32%`）。


---

## #117（2026-12-22）

- **议题**：优化单页 HTML 精度报告的 DEM 高程剖面展示，区分「本景覆盖窗口真实海拔（正高 $H$）」与「星载 RPC 归算椭球高（$h = H + N$）」
- **核心结论与变更**：
  1. **双基准高程统计保留（[dem.rs](file:///zjs/satway/dev/cangling-data/src/dem.rs)、[accuracy_report.rs](file:///zjs/satway/dev/cangling-data/src/accuracy_report.rs)）**：
     - `DemGrid` 在叠加大地水准面差距 $N$ 前保留景窗口内的原始海拔正高统计 `orthometric_stats_m`（`[min_H, max_H, mean_H]`），并同步写入 `DemProvenance`（`orthometric_min_m` / `orthometric_max_m` / `orthometric_mean_m`）；
     - HTML 报告 KPI 卡片与第 3 节高程剖面标尺明确标注 **「本景覆盖区海拔高程（正高 H）」** 与 **「仅统计当前景覆盖窗口」**，优先展示符合人眼直觉的海拔高度（如鲁北平原 `+1.5 ~ +33.5 m，平均海拔 13.3 m`），并在明细表中并列展示 **「RPC 归算椭球高范围（$h = H + N$）」**（`-5.7 ~ +26.2 m，N = -7.25 m`），彻底消除将局部窗口误认为全国 DEM 或将负椭球高误认为负海拔的歧义。


---

## #118（2026-12-22）

- **议题**：基于 `cis-map` (`TileTools` `.s` 离线瓦片库规范) 从 `192.168.3.235:/mnt/cangling/sfile/google/2024` 导出 `google-base` 基准正射影像与相对路径 `.vrt`
- **核心结论与变更**：
  1. **对齐 `cis-map` `TileTools` `.s` 分片存储规范与导出脚本（[export_google_base.py](file:///zjs/satway/dev/cangling-data/scripts/export_google_base.py)）**：
     - 完整适配 `vz = max(z, 9)` 目录分级（`chr('A' + vz)`）、`{dir}_{x // 256}_{y // 256}.s` SQLite 分片文件、`{chr('A' + z)}_{x // 64}_{y // 64}` 表名与 `ID = (x % 64) + 64 * (y % 64)` 瓦片主键寻址；
     - 支持**本机/NFS 直读**与**免依赖远程 SSH 二进制流式拉取**（远端存储节点仅需 Python3 标准库 `sqlite3`，按 SQLite 表批量扫描流式回传），内置 `z -> z-1 -> ... -> min-fallback-zoom` 多级父瓦片自动补洞、大区域按经纬度格网（或直接复用 `china-cop30` 1,131 幅中国陆域格网 `--preset china-land`）分幅导出标准 COG（含无值边界自动切无损压缩）、`--skip-existing` 断点续导以及 `--from-scene` 按高分原始景自动外扩导出；
     - 输出统一生成 `relativeToVRT="1"` 的 `<output-dir>/google_base.vrt` 及 `google-base/tiles/*.tif`，已实测通过 SSH 导出山东 GF-7 覆盖区 `z=16`（`~1.95 m` 分辨率，命中 `7128/7128`）基准底图至 `/zjs/satway/cangling-base-data/ref/google_base.vrt`。


---

## #119（2026-12-22）

- **议题**：在远端 `192.168.3.235` 上基于 `harbor.cangling.cn:22002/cangling/gdal-base:v4.2.37` 容器本地生成全国 `z=16` 自适应原级 `google-base` 基准影像并增量同步回本机
- **核心结论与变更**：
  1. **远端 `gdal-base` 容器化高速本地生成（[export_google_base.py](file:///zjs/satway/dev/cangling-data/scripts/export_google_base.py)、[run_remote_google_base_docker.sh](file:///zjs/satway/dev/cangling-data/scripts/run_remote_google_base_docker.sh)）**：
     - 在 `192.168.3.235`（16 核 / 61 GiB 内存，`/mnt/cangling/sfile` 剩余 1.15 TiB）启动常驻容器 `cangling-google-base-exporter`（镜像 `harbor.cangling.cn:22002/cangling/gdal-base:v4.2.37`），只读挂载 `/mnt/cangling/sfile/google/2024:/sfile:ro` 并使用 16 GiB `/dev/shm` 内存盘作为 `VRTRawRasterBand -> COG` 拼接暂存区，6 线程并发按中国陆域 1,131 幅格网清单（中东部核心区优先向外围扩散）执行 `z=16` 自适应原级导出（重点区 `0.5°×0.5°` 象限输出 `1.95 m`，其余区域按真实最高原级 `3.9 m / 7.8 m / 15.6 m` 输出，不虚增放大）；
     - 本机后台同步守护进程每 20 秒通过 `rsync` 增量拉取远端已完结的分幅 COG、`export_progress.json` 与 `relativeToVRT="1"` 的 `google_base.vrt` 至 `/zjs/satway/cangling-base-data/ref/`（双端均内置最小剩余磁盘空间阈值保护）。


---

## #120（2026-12-22）

- **议题**：调整顶部主导航顺序（「数据入库」置首、「影像检索」置次）并在数据集左侧检索栏「我的」按钮后新增 `+` 新建数据集入口
- **核心结论与变更**：
  1. **顶部主导航与首屏默认面板调整（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 顶部 `<nav class="top-nav">` 与左侧 `<aside class="sidebar">` 顺序调整为 **1. 数据入库 (`ingest`) -> 2. 影像检索 (`search`) -> 3. 数据集 (`datasets`) -> 4. 卫星与接口 (`dict`)**；
     - 首屏默认激活「数据入库」（`#app-shell.mode-ingest` + `#ingest-top-band` 默认展开 + 启动时自动拉取入库统计、任务队列与轮询心跳），后台静默预热首屏检索缓存且不污染入库视图三维地球矢量层。
  2. **数据集左侧边栏「我的」按钮后新增 `+` 直接新建数据集入口（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在 `#tab-datasets > .ds-index-bar` 的 `#ds-admin-scope-tabs`（「全部 | 我的」）右侧紧邻位置新增 `#btn-ds-create-new`（`+`）图标按钮；
     - 点击后打开独立「新建数据集」弹窗（隐藏「加入已有数据集」分段切换，不消费检索页临时勾选的 `selectedIds`，默认以可继续编辑的草稿状态创建 0 景初始数据集并自动定位打开详情面板），同时修复 `.day-range-btn[data-stats-days]` 选择器隔离，避免与数据集「全部 / 我的」切换互相干扰。


---

## #121（2026-12-22）

- **议题**：点击数据集列表项时，若关联有行政区划则自动定位至行政区划范围并在三维地球绘制区划边界轮廓
- **核心结论与变更**：
  1. **关联行政区划优先定位与视口裁剪时序修复（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 新增 `computeGeojsonBbox(geom)` 计算数据集 `aoiGeojson` 的精确经纬度包络框 `regionBbox`（并为仅存有 `regionCode` / `regionName` 的历史记录补充 `/api/v1/admin/regions` 边界几何兜底解析）；
     - 在 `activateDatasetMosaic` 中，当数据集关联有行政区划（含 0 景空数据集如 `商河县` 以及含样本数据集如 `资阳` / `河南省`）时，优先调用 `flyEarthToBbox(regionBbox, { padFactor: 1.75 })` 定位至该行政区划，并将相机跳转前置到 `syncEarthVectorScene()` 之前执行，消除切换不同地域数据集时因旧视口 `clipBox` 裁剪导致新行政区划轮廓不显示的问题；
     - 同步增强三维地球 `dataset-region-boundary` 高对比轮廓样式（暗色主题 `#38bdf8` / 亮色主题 `#0969da`）以及右侧详情面板「空间四至 / 定位按钮」对 0 景区划数据集的支持。


---

## #122（2026-12-22）

- **议题**：精简「编辑数据集」弹窗，移除基本信息标签页底部的「关联影像」管理区块
- **核心结论与变更**：
  1. **职责收敛与弹窗精简（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 从 `#modal-edit-dataset`（基本信息标签页）移除 `.edit-scenes-block`（「关联影像 / 去检索页挑图 / 查找影像」区块）及其前端查找与列表状态逻辑，并将弹窗高度收敛至 `510px` 紧凑布局；
     - 「编辑数据集」专注于元数据参数（版本状态、共享权限、名称、用途、切片规格、关联行政区划、备注）、协作者与 AccessToken 管理；样本影像的添加与移除统一通过「影像检索 -> 加入数据集」与数据集右侧详情面板「样本影像」标签页完成。


---

## #123（2026-12-22）

- **议题**：重构「数据集」标签页布局——顶栏仅展示「打开数据集」与「创建数据集」按钮，数据集检索与列表收敛至选择对话框，选中数据集后将数据集卡片作为左侧边栏呈现
- **核心结论与变更**：
  1. **顶栏双动作入口 + 选择对话框 + 左侧卡片侧边栏（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 切换至「数据集」标签页时，上方工具栏左侧仅显示 **`打开数据集`** 与 **`创建数据集`** 两个操作按钮；未选中数据集前默认隐藏左侧边栏，释放全幅三维地球视口；
     - 原数据集检索框、「全部 / 我的」范围切换、分页数据集列表整体移入独立的 **「打开数据集」选择对话框 (`#modal-dataset-picker`)**；
     - 当用户在对话框中选中任意数据集（或新建数据集完成）时，自动关闭选择对话框，并将 **数据集卡片 (`#dataset-inspector-card`，含基本信息 / 影像 / 历史记录三标签与快捷操作)** 作为完整的**左侧边栏**展开呈现，不再遮挡三维地球右侧视野（且点击单景影像时右侧单景检查器可与左侧数据集边栏并排共存）。


---

## #124（2026-12-22）

- **议题**：将数据集详情卡片改为地图左侧浮动面板，消除打开/切换/关闭数据集时三维地球画布重排导致的闪烁
- **核心结论与变更**：
  1. **全幅地球视口恒定 + 左上角浮动数据集卡片（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在「数据集」标签页下全程保持全幅三维地球视口（隐藏网格侧边栏列），不再随数据集打开或关闭改变 `#earth-frame` 的宽度与触发 `resize`；
     - 将 `#dataset-inspector-card`（`.dataset-float-card`）作为绝对定位浮层固定悬浮于地图左上角（`left: 12px; top: 12px;`，底部预留空间避让左下角经纬度快速定位框），既保持左侧卡片交互与右侧单景详情浮层互不遮挡，又彻底消除打开/切换/关闭数据集时的 WebGL 画布闪烁。


---

## #125（2026-12-22）

- **议题**：将地图左侧浮动数据集卡片底边延伸对齐至左下角经纬度定位组件正上方
- **核心结论与变更**：
  1. **纵向自适应贴合布局（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `#dataset-inspector-card.dataset-float-card` 由固定 `440px` 高度调整为 `top: 12px; bottom: 58px; height: auto;`（左下角 `.map-goto-box` 位于 `bottom: 12px`、高 `36px`，中间保留 `10px` 间距），并补充 `.map-goto-box:focus-within { z-index: 15 }` 确保经纬度历史候选浮层不被遮挡，同时将卡片内影像与历史记录单页条数提升至 `10` 条以充分利用纵向空间。


---

## #126（2026-12-22）

- **议题**：在数据集卡片「影像」子标签页中新增 `+` 添加影像入口，支持按关联行政区划检索本地高清影像、三维地球实时预览及单景/批量加入数据集
- **核心结论与变更**：
  1. **区划驱动的本地影像内联检索、预览与一键入集（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在数据集卡片「影像」子标签顶部工具栏右侧新增 **`+`**（`#btn-ds-scenes-add-toggle`）按钮；点击展开内联检索面板 `#ds-scenes-add-panel`（图标旋转为 `×` 可随时收起）；
     - 自动基于当前数据集关联的行政区划几何 `aoiGeojson` 调用 `POST /api/v1/items/search`（`availability_status = "LOCAL_ARCHIVE"`，`intersects = aoiGeojson`），按区划椭球重叠面积 `overlap_area_km2` 降序列出覆盖该行政区划的本地已入库高清影像（同时在三维地球上以琥珀色线框标出待选影像覆盖边界，支持景号/卫星即时筛选）；
     - **实时预览**：点击候选行缩略图、标题或「预览」按钮（或直接在三维地球上点击候选线框），立即在三维地球行政区划轮廓内叠加该景高清原图贴地渲染、青色高亮边界并在右侧打开单景详情与精度报告面板；再次点击可取消预览并回到区划全景；
     - **单景与批量加入**：支持单行 **`+ 添加`** 一键入集以及多选复选框 **`添加所选 (N)`** 批量入集（若数据集已锁定则自动弹出确认转为草稿并添加），添加后实时刷新数据集影像计数、区划覆盖度/重叠度与地球镶嵌画面。


---

## #127（2026-12-22）

- **议题**：优化数据集卡片「影像」子标签页列表呈现——以影像获取日期作为标题、支持按获取日期排序、移除单行添加按钮并将「预览中」改为非按钮状态指示器
- **核心结论与变更**：
  1. **日期标题化与排序支持（[catalog-core/src/lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-core/src/lib.rs)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `DatasetMosaicSceneEntry` 补充返回 `acquisition_time` 与 `satellite_id`；候选检索列表与已关联影像列表统一将**影像获取日期/时间**（`YYYY-MM-DD HH:mm` / `YYYY-MM-DD`）作为主标题，副标题展示 `卫星 · 分辨率 · 区划覆盖面积 / 文件大小`（原始景号保留于悬停提示与搜索匹配中）；
     - 新增日期排序切换按钮（候选列表支持 `日期 ↓` / `日期 ↑` / `面积 ↓` 一键切换，默认按获取日期最新优先；已关联列表支持 `日期 ↓` / `日期 ↑` 切换）。
  2. **极简化行内操作与非按钮「预览中」状态指示（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 移除候选行右侧冗余的单行 `+ 添加` 与 `预览` 按钮；勾选左侧复选框后统一通过顶部 `添加所选 (N)` 批量入集；
     - 点击整行即可在三维地球切换该景预览，当前正在预览的条目右侧仅以轻量化圆点状态指示 `● 预览中`（`pointer-events: none` 纯指示器）标识。


---

## #128（2026-12-23）

- **议题**：修复高分影像矢量边框与正射有效图像边缘错位问题，并实现三维地球近景预览动态加载 COG 原图全分辨率窗口
- **核心结论与变更**：
  1. **从正射有效像素掩膜直接提取 1:1 矢量边框（[cangling-data/src/rpc.rs](file:///zjs/satway/dev/cangling-data/src/rpc.rs)、[cangling-data/src/pipeline.rs](file:///zjs/satway/dev/cangling-data/src/pipeline.rs)）**：
     - 新增 `extract_valid_footprint_from_mask`（含 3×3 噪点剔除、Y 单调有效扫描行包络追踪与保拓扑 RDP 简化），在正射与金字塔构建完成后直接从输出栅格真实非零有效像素掩膜提取 `footprint`、`bbox` 与椭球面积 `area_km2`；
     - 彻底消除 GF-7 等双相机（`PAN` 全色视场 vs `MSS` 多光谱视场存在 ~190 m 沿轨偏移）及原始 L1A 黑边导致的矢量外框与有效像素边缘错位，并同步修正现存本地高分影像库内 `footprint` 与 `bbox`。
  2. **三维地球预览双层渐进式高清 COG 原图流式加载（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `GET /api/v1/items/{id}/earth-overlay.png` 新增 `bbox=west,south,east,north` 局部空间窗口裁切渲染支持（按 `item.gsd` 原生分辨率上限自适应像素尺寸，最高 `2048px`，超出 `3.8 MiB` 自动无损透明切换 RGBA WebP 适配地球引擎单图层 `4 MiB` 上限）；
     - 前端采用 **「整景 1536px 基底常驻 + 近景（视角 < 35 km）按当前相机视野动态叠加 1792px 局部 COG 高分窗口」** 双层架构，并在 `catalog-bridge.js` 中保持上一帧高分块直至新窗口加载上传完成再原子切换，实现近景直接读取 COG Level-0（如 GF-7 `0.65 m`）原生清晰度且拖动缩放零闪烁。


---

## #129（2026-12-23）

- **议题**：三维地球预览升级为标准 `EPSG:3857` XYZ 透明四叉树叠加瓦片层并全链路贯通 `cangling-tile` 持久化缓存
- **核心结论与变更**：
  1. **三维地球引擎新增原生透明 `EPSG:3857` XYZ 叠加四叉树瓦片层（[overlay_tile.rs](file:///zjs/satway/dev/cangling-desktop/src/overlay_tile.rs)、[overlay_tile.wgsl](file:///zjs/satway/dev/cangling-desktop/src/overlay_tile.wgsl)、[tile.rs](file:///zjs/satway/dev/cangling-desktop/src/tile.rs)、[keeper_renderer.rs](file:///zjs/satway/dev/cangling-desktop/src/keeper_renderer.rs)）**：
     - 直接复用基础地球 DEM 高程地形网格 `SurfaceMesh` 并在片段着色器中按 Web Mercator `EPSG:3857` 精确仿射映射 UV，实现与地球地形 100% 贴合、零深度冲突（Z-fighting）及无双线性半透明重复混合；
     - 支持 `bounds: [west, south, east, north]` 局部包围盒四叉树裁剪与自适应局部根节点层级（例如 `~30 km` 单景自动从 `z=9/10` 最多 4 张根瓦片起步，绝不请求范围外的全球瓦片），并在遇到全透明 `alpha == 0` 瓦片时自动标记 `NoData` 剪枝整棵子四叉树；
     - 支持波段/拉伸切换时的 `retiring` 旧图层保持过渡，新瓦片首帧就绪前无缝兜底零闪烁，重新编译 `wasm32-unknown-unknown` 嵌入 `crates/catalog-server/web/earth/pkg/`。
  2. **前后端全链路切换至标准 `256×256` `EPSG:3857` XYZ 切片与 `cangling-tile` 二级缓存（[crates/catalog-tile/src/lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-tile/src/lib.rs)、[data-worker.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/data-worker.js)、[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 移除原先相机移动时反复裁切 `1792px` `EPSG:4326` 动态窗口的 `earth-overlay.png?bbox=...` 调度，单景本地 COG 与多景数据集动态镶嵌统一走 `/tiles/raster/{item_id}/{z}/{x}/{y}.webp` 与 `/tiles/dataset/{code}/{z}/{x}/{y}.webp`（按影像物理分辨率 `gsd` 自适应限制 `maxLevel`，避免无意义过放大碎片请求）；
     - 完整命中后端 `cangling-tile` Read-Through / Write-Back 持久化缓存（单景缓存键绑定资产 `sha256` 前缀、数据集缓存键绑定命中景列表哈希 `rev8`，重导入或增删数据集影像自动失效更新），并在 `catalog-tile` 中对无交集空瓦片做 `OnceLock` 内存零开销短路返回，在 `data-worker.js` 中增加会话级 L1 LRU 内存缓存与同源凭据透传。


---

## #130（2026-12-23）

- **议题**：消除高分正射影像矢量边框与图像边缘之间的 ~15m 间隙及顶/底拐角水平削角（恢复 1:1 真实近直角拐点）
- **核心结论与变更**：
  1. **根因分析**：
     - 原先基于 `1/32` 概览层（`~21 m/px`）的逐行 Y 单调扫描线算法（`first_x[y] .. last_x[y]`）在顶行 `y_top` 与底行 `y_bot` 会将斜向条带拐角同一概览行内的左右端点直接连成一条水平线段（产生 `60～300 m` 的水平削角切口），且 `alpha > 0` 阈值把平均值下采样后仅含微量边缘像素的整块 `21 m` 概览格网全部算入外框，导致底边外扩 `~16.6 m`、右边因底角西偏而向内偏移 `~11 m`。
  2. **像素格网有向轮廓追踪 + Level-0 原生分辨率拐点吸附（[cangling-data/src/rpc.rs](file:///zjs/satway/dev/cangling-data/src/rpc.rs)、[cangling-data/src/pipeline.rs](file:///zjs/satway/dev/cangling-data/src/pipeline.rs)）**：
     - 改用 X/Y 完全对称的 `50%` 覆盖度（`alpha >= 128`）二维像素格网有向边界闭环追踪（彻底消除行扫描水平削角），并以距质心最远的真实条带角点及对角点作为闭环 RDP 锚点，使倾斜轨道矩形天然保留 4 个尖锐近直角顶点；
     - 新增 `snap_footprint_corners_to_level0`：对每个宏观角点直接读取 Level-0（`1:1` 全分辨率，如 GF-7 `0.65 m`）局部小窗口，沿角平分线外法向精确吸附至最外侧有效像素角点（实测与 Level-0 原图 `0.65 m` 像素外角点误差 `0.0 px`），并同步更新现存库内全部高分影像 `footprint` / `bbox` 及关联数据集覆盖率指标。


---

## #131（2026-12-23）

- **议题**：消除高分双相机（GF-7 `PAN` + `MSS`）左上角输出画布水平裁切（Cutting Corner）与边缘未融合低分条带
- **核心结论与变更**：
  1. **根因分析**：
     - GF-7 后视全色相机（`PAN`）与多光谱相机（`MSS`）沿轨视场存在约 `190 m` 偏移（北侧 `MSS` 比 `PAN` 多伸出约 `45～190 m`）；
     - 原先 `OrthoGridSpec` 仅按 `PAN` 相机中心高程包络框设定输出画布顶边 `origin_lat = 37.574620`（无外扩余量），而正射核在 `PAN` 无覆盖区回退输出了 `2.6 m` 未融合 `MSS` 像素，导致北侧伸出的 `MSS` 三角区在 `row = 0` 被输出 GeoTIFF 顶边水平“一刀平切”（产生约 `216 m` 宽的水平平顶切角与局部 `2.6 m` 模糊边缘）。
  2. **严格 `PAN ∩ MSS` 有效融合域 + `DEM` 高差包络安全余量外扩（[preproc.wgsl](file:///zjs/satway/dev/cangling-data/src/shaders/preproc.wgsl)、[cpu_kernel.rs](file:///zjs/satway/dev/cangling-data/src/cpu_kernel.rs)、[pipeline.rs](file:///zjs/satway/dev/cangling-data/src/pipeline.rs)）**：
     - 在 GPU（`preproc.wgsl`）与 CPU（`cpu_kernel.rs`）正射融合核中，当开启全色融合（`pan_mode != None`）时严格要求 `PAN` 与 `MSS` 同时有效（`PAN ∩ MSS`），确保全色融合产品 `100%` 像素均为真实 `0.65 m` 融合清晰度，彻底消除边缘 `2.6 m` 模糊楔形条带；
     - 在 `pipeline.rs` 中综合场景 DEM 最低/最高椭球高程包络计算 `OrthoGridSpec` 范围，并向四周外扩 `max(32 * GSD, 25 m)` 安全透明缓冲余量，确保任何地形起伏或双相机条带的 4 个真实 `~90°` 直角拐点绝不触碰输出栅格画布边界（`row = 0` / `col = 0`），图像本身与矢量外框四角均呈现完整直角。


---

## #132（2026-12-23）

- **议题**：在详情卡片「数据文件」列表项中直接展示 GeoTIFF / COG 的波段数、位深数据类型与逐波段通道顺序信息
- **核心结论与变更**：
  1. **GDAL 逐波段元数据自动探查与历史资产自愈回填（[crates/catalog-ingest/src/lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)、[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)、[stac_sync.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/stac_sync.rs)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - 新增 `probe_gdal_dataset_bands` / `probe_raster_file_meta_and_bands`，在本地/高分/远端拉取入库时直接从 GDAL `RasterBand` 读取真实位深类型（`UInt16` / `UInt8` / `Float32` 等）、颜色解释、波段描述与无效值，对齐 STAC `eo:bands` / `raster:bands` 规范写入 `cc_imagery_assets.extra_metadata["bands"]`（外部 STAC 同步亦保留 `eo:bands` / `raster:bands`）；
     - 在 `GET /api/v1/items/{id}` 中对尚未记录 `bands` 明细的历史受管 `.tif` 资产（含 `/vsis3/` 与本地目录）自动按需读取 4 KB TIFF IFD 头部补全并异步写回数据库，无需重导即可生效。
  2. **「数据文件」列表项波段标签条展示（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 在右侧影像详情卡片「数据文件」（`#insp-assets-list`）的每个 `.tif` 文件项内直接展示像素尺寸、坐标系、压缩编码以及波段规格徽标（如 `4 波段 · UInt16` / `5 波段 · UInt16`）与带光谱色点的逐波段顺序标签（如高分分析原图 `B1 蓝光` `B2 绿光` `B3 红光` `B4 近红外`、真彩预览原图 `B1 红光` `B2 绿光` `B3 蓝光` `B4 透明`、哨兵 2 拉取原图 `B1 红光(B04) .. B5 云掩膜`）。


---

## #133（2026-12-23）

- **议题**：将卫星采集身份、精确四角有效 Footprint、DEM 高程溯源、几何配准 RMSE 精度及逐波段光谱辐射指标通过 `CANGLING` 扩展 GeoTIFF Tag 内嵌至输出 COG 文件（`cangling.cog.v1`）
- **核心结论与变更**：
  1. **技术载体选型与两条底层红线（[design/04-gf-preprocess-and-distributed-workers.md](file:///zjs/satway/dev/cangling-catalog/design/04-gf-preprocess-and-distributed-workers.md)）**：
     - 摒弃易在 `gdalwarp -of COG` 时丢失且触发第三方软件未知 Tag 告警的私有数字 TIFF Tag（`65000+`），采用官方注册的 `TIFF Tag 42112 (GDAL_METADATA)` 默认域 `CANGLING_*` 扁平键 + `CANGLING_JSON` 结构化载荷 + 标准基线 Tag（`270/305/306`）+ `RasterBand` 逐波段元数据三层方案；
     - **红线 1（头部布局保护）**：严禁在 COG 生成后以 `GA_Update` 追加 Tag，统一在 `TiledGeoTiffStaging` 暂存阶段注入并一次性流式转码进 COG 前 `16 KB` IFD 头部，确保 `/vsis3/` 单次 Range 请求可读且 `LAYOUT=COG` 不受破坏；
     - **红线 2（键名分隔符保护）**：规避 GDAL `Name=Value` 解析器将 `:` 识别为键值分隔符的陷阱，TIFF Tag 键名统一采用 `CANGLING_*` 大写下划线前缀，`CANGLING_JSON` 内部属性保持 STAC `cangling:*` / `eo:*` / `view:*` 命名规范。
  2. **`cangling-data` 三层 Tag 生产注入与 `cangling-catalog` 自描述入库 / UI 展示联动（[cangling-data/src/cog_writer.rs](file:///zjs/satway/dev/cangling-data/src/cog_writer.rs)、[cangling-data/src/pipeline.rs](file:///zjs/satway/dev/cangling-data/src/pipeline.rs)、[crates/catalog-ingest/src/lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在 `analytic_cog.tif` 与 `visual_cog.tif` 中完整写入基线 Tag、Dataset `CANGLING_*` 精度/高程/成像指标、`CANGLING_JSON`（含精确四角 `footprint_epsg4326`）及逐波段波长/半波宽/辐射拉伸参数；
     - `catalog-ingest` 支持单文件自描述 COG 无损入库（自动还原真实卫星/星座、UTC 时间、精确四角有效 `footprint` 与 `cangling:*` 精度指标，已为 COG 时跳过冗余二次重编码），并在右侧「数据文件」列表项展示波段中心波长与内嵌几何精度徽标（如 `配准 RMSE 2.25m`）。


---

## #134（2026-12-23）

- **议题**：「数据入库 → 自动流水线」面板升级为实时数据驱动的多终端动态 SVG 拓扑流向图
- **核心结论与变更**：
  1. **可视化方案选型**：
     - `/anatomy` 适用于独立技术文档与 3D 静态/预设机械剖面演示，而在产品主控台顶栏中需要随真实在线终端数（`1..K`）动态伸缩拓扑、复用暗色/亮色主题 Token 并承载高频实时指标与交互过滤，因此采用 **`impeccable`（Operate 运维工作台规范 + Purposeful Motion）+ 动态内联 SVG 拓扑与贝塞尔脉冲流向动画**。
  2. **实时拓扑状态与推送客户端在线感知（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[cangling-client/src/api.rs](file:///zjs/satway/dev/cangling-client/src/api.rs)）**：
     - 新增 `ClientPresenceRegistry`（45 秒 TTL 心跳追踪 `x-cangling-client-id` 与 `cangling-client/*` 请求头及活跃分片上传会话）与 `get_pipeline_live_telemetry`，在 `GET /api/v1/ingest/stats` 中返回 `clients`（在线客户端数、推送中数量）与 `pipeline_live`（三路接收通道活跃任务数、任务队列/总任务数、本地活跃任务实时进度、影像数据库归档景数）。
  3. **五段式动态拓扑渲染（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - **接收服务（三入口）**：自动盯盘（实时显示运行/巡检/暂停/未配置状态）、客户端推送（实时显示在线客户端台数）、外部目录拉取（自动按需通道，不显示冗余数字，拉取任务活跃时自动点亮流向线）；
     - **任务中心**：汇入三路入口，实时展示**当前队列数**与**总任务数**（有待审任务时显示可点击的待审角标）；
     - **工作终端 + 专属流水线（`1..K` 动态扇出）**：按实际在线外部 Worker 数量动态生成 `K` 行工作终端；当无外部连接终端时自动显示 `1` 个**本地终端**；每个终端后方串联一条**专属流水线**（`解包预检 ▸ 配准正射 ▸ COG封装` 三段状态胶囊 + 实时进度条）；
     - **影像数据库（扇入汇聚）**：所有终端流水线最终汇聚至右侧影像数据库节点，活跃链路实时驱动虚线流向与数据包脉冲，空闲链路保持静稳。
  4. **面板视觉统一为 `anatomy` 精密制图板风格（`.anatomy-pipeline-plate`）**：
     - 对齐 `anatomy` `.iso-plate` 设计规范：直角 `1px` 细线外框（`border-radius: 0`，去除内部嵌套子框，暗色 `#131313` / 亮色 `#fbfbfa`）、四角等宽铭牌布局（左上 `Fig 1 · Pipeline · 自动流水线` + 雷达开关、右上监听路径与直角细线按钮、左下监控状态提示、右下 `tabular-nums` 实时工况读数）、顶部 `01..05` 工位刻度基准尺，以及带正交底座厚度唇边与端口焊盘的四阶单色细线立体图元。


---

## #135（2026-12-23）

- **议题**：主控台全界面精密制图板（`/anatomy`）样式统一及「处理信息」四区块等轴测精密仪器化升级
- **核心结论与变更**：
  1. **全界面制图板规范与顶栏/检索/底图交互精简（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)）**：
     - 去除节点底部阴影唇边，统一所有面板标题字号（`14px`）、直角 `1px` 细线边框与右上角紧贴分段按钮组（`.anat-btn-group`），盯盘路径显示完整服务端目录，移除「处理信息」底部冗余 Worker 条；
     - 顶栏管理员胶囊与设置齿轮按钮统一为 `30px` 等高，设置菜单精简个人项；「影像检索」移除条目「查看标准元数据」按钮并补充「搜索结果」栏标题；地图工具栏底图配置改为右侧紧凑图层图标按钮并在弹出框底部新增「关闭」按钮；
     - 「自动流水线 → 影像数据库」升级为双行上下分栏指标（`今日新增 / 全部`、`仓库规模` 自动换算 `MB/GB/TB/PB/EB`），彻底消除大数值水平挤压冲突。
  2. **「处理信息」4 个状态区块升级为 `/anatomy` 等轴测精密仪器图元（[build-kpi-icons.mjs](file:///zjs/satway/dev/cangling-catalog/docs/anatomy-pipeline/build-kpi-icons.mjs)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 基于 `anatomy` 几何内核（`iso-kit.mjs` + `lathe.mjs` + `audit.mjs` + `lines.mjs` 零碰撞/零悬空线端审计通过）构建四台微缩等轴测实体仪器，替代原有卡通光栅 PNG 图标：
       - `01 · 待处理`：四柱重力进料卡匣与滚花弹簧擒纵旋钮台（32 个实体构件）；
       - `02 · 正在处理`：双轨龙门正射扫描台（23 个实体构件，任务处理中或悬停时载物滑台沿等轴测导轨平顺往复扫描）；
       - `03 · 待人工审核`：十字游标光学检视放大镜台（20 个实体构件）；
       - `04 · 已标准化入库`：三抽屉 COG 归档柜与刻度密封转塔（29 个实体构件）；
     - 注入完整 `--anatomy-*` 四阶明暗面与 `0.62px` `non-scaling-stroke` 细线变量，原生联动深色（`#131313/#161616`）与亮色（`#fbfbfa/#ffffff`）双主题切换。


---

## #136（2026-12-23）

- **议题**：新增管理员「系统参数」双栏配置对话框（基础数据目录 + 瓦片缓存配置）及分页组件多页折叠优化
- **核心结论与变更**：
  1. **分页组件放大与多页折叠（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 放大 `‹` / `›` 翻页导航字号至 `19px` 并统一抽离 `buildCompactPaginationHtml`，当总页数 `> 6` 时自动折叠为最多 `7` 槽位（首尾页直达 + 可点击 `±5` 页快跳省略号 `…`）。
  2. **管理员「系统参数」菜单与左右双栏配置对话框（[02-metadata-schema-and-storage.md](file:///zjs/satway/dev/cangling-catalog/design/02-metadata-schema-and-storage.md)、[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-tile/src/lib.rs)、[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)）**：
     - 顶栏设置菜单对管理员角色开放「系统参数」入口，打开左右两列配置对话框（左侧导航分类列表，右侧对应参数表单与实时状态巡检，便于后续持续横向扩展其他系统参数分类）；
     - **基础数据目录**：配置并持久化 `CANGLING_BASE_DATA_DIR` 根目录及可选默认 DEM / 基准正射影像覆盖路径，支持一键在线检测 `dem/`（`china_cop30.vrt`、`global_etopo2022.vrt`、`custom/`）、`geoid/`（`us_nga_egm08_25.tif` / `egm96_15.gtx`）与 `ref/` 基准 DOM 资源清单并实时热同步至 `catalog-ingest`；
     - **瓦片缓存配置**：支持在线启停并热更新 `cangling-tile` 远程瓦片缓存（服务地址、缓存库名、脱敏 Bearer Token 与连通性测试）以及三维地球底图本地磁盘缓存（`earth_cache` 启停、占用统计与一键清理），统一持久化于 `cc_system_settings`（`setting_key = 'system_params_config'`）。


---

## #137（2026-12-23）

- **议题**：接入 `cangling-auth`（`https://auth.cangling.cn`）OIDC 1.0 / OAuth 2.1 统一身份认证与 JWT 离线验签
- **核心结论与变更**：
  1. **数据库扩展与存量账号平滑衔接（[0019_oidc_user_auth_source.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0019_oidc_user_auth_source.sql)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)）**：
     - `cc_admin_users` 新增 `oidc_sub` 唯一部分索引（`idx_cc_admin_users_oidc_sub`），扩展 `cc_admin_users_auth_source_check` 支持 `'oidc'`；支持存量 LDAP 账号按同名平滑归并至 OIDC 主体且完整保留数据集与 PAT 资产。
  2. **引入 `auth-sdk` 实现 PKCE `S256` 单点登录与 Bearer JWT 离线验签（[oidc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/oidc.rs)、[auth.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/auth.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - 新增 `/api/v1/auth/oidc/login` 与 `/api/v1/auth/oidc/callback`，使用 HMAC 签名的短期 HttpOnly Cookie 托管 PKCE `code_verifier`/`state`/`nonce`，会话 Cookie 升级为 `SameSite=Lax` 以兼容跨站 OIDC 302 回跳；
     - 请求鉴权链支持直接离线验签 `cangling-auth` 签发的 Bearer JWT（支持用户令牌与 `client_credentials` M2M / Worker 令牌）。
  3. **管理员「系统参数 → 统一身份认证」热配置与前端 SSO 登录体验（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在「系统参数配置」双栏弹窗新增「统一身份认证」分类，支持配置 Issuer、Client ID/Secret、Scopes、管理员角色映射、回调地址一键复制与在线 Discovery 连通性测试；登录框支持一键跳转 ImageBot 统一身份 SSO 登录（同时保留本地应急密码登录折叠入口）。


---

## #138（2026-12-24）

- **议题**：线上 `https://auth.cangling.cn` 对接、精简登录对话框布局及移除编目中心内置直连 LDAP 功能
- **核心结论与变更**：
  1. **线上 `https://auth.cangling.cn` 对接与跨 Issuer 切换保护**：
     - 在线上 `https://auth.cangling.cn` 注册编目专属权限域（`catalog:read`、`catalog:write`、`data:worker`）与机密客户端 `cangling-catalog`（`skip_consent = true`），支持切换系统 `issuer_url` 时自动释放旧认证中心绑定的 `oidc_sub`。
  2. **登录对话框精简**：
     - 移除登录弹窗上方说明横幅与认证状态提示条，主体仅保留用户名与密码输入框；底部操作栏左侧放置「使用 ImageBot 统一登录」，右侧按钮统一为「本地登录」与「关闭」。
  3. **彻底下线内置直连 LDAP 模块与配置（[0020_remove_ldap_auth.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0020_remove_ldap_auth.sql)）**：
     - 企业目录现统一由 `cangling-auth` 联邦托管，移除 `crates/catalog-server/src/ldap.rs`、`/api/v1/settings/ldap*` 路由、管理员菜单「LDAP 认证设置」及配置弹窗 `#modal-ldap-settings`；新增 `0020_remove_ldap_auth.sql` 将历史 `ldap` 账号平滑升级为 `oidc` 来源、清理 `ldap_auth_config` 配置并删除废弃列 `ldap_dn`。


## #139 — 2026-12-24：全栈生产部署模板（`deploy/`）与 `10.0.0.149` 统一网关接入

- **时间**：2026-12-24
- **议题**：将 `cangling-catalog`、`cangling-data` 计算终端、`cangling-tile`、`cangling-broker` 与已有的 `cangling-auth` + `openldap` 集成至统一 Docker Compose 栈，前置 Nginx 网关，保留独立 `https://auth.cangling.cn` 的同时在 `https://catalog.cangling.cn/auth` 下提供认证服务，并沉淀项目 `deploy/` 模板。
- **核心结论与变更**：
  1. **`cangling-auth` 双路径原生挂载（`v0.1.5`）**：在 `cangling-auth` 服务端同时注册根路径 `/` 与 `.nest("/auth", ...)` 路由，配合前端 `BASE_PATH` 自适应与 `X-Forwarded-Prefix` 重定向保持，使同一 `cangling-auth` 实例同时支持 `https://auth.cangling.cn` 与 `https://catalog.cangling.cn/auth/`。
  2. **项目 `deploy/` 部署模板沉淀（`v0.2.2`）**：在 `deploy/` 下新增 `docker-compose.yaml`、`nginx.conf`、`.env.example`、`traefik-catalog.cangling.cn.yml` 与 `README.md`，通过前置 Nginx 统一分发 `/`（Catalog）、`/auth/`（Auth）、`/tilecache/`（Tile Cache）、`/msg/` 与 `/events/mqtt`（Broker），并将外部空间基准数据目录（`BASE_DATA_DIR`）以只读卷挂载至编目服务与 `cangling-data-worker` 供后续热补充。


---

## #140 — 2026-12-24：接入 OIDC RP-Initiated Logout 1.0 实现编目与 `cangling-auth` 单点联动退出

- **时间**：2026-12-24
- **议题**：在 `cangling-catalog` 点击「退出」时同步销毁 SSO 认证中心（`cangling-auth`）上的登录会话，避免只清除本地会话后重新点击统一登录又被静默免密放行。
- **核心结论与变更**：
  1. **OIDC 会话来源与 `id_token_hint` 追踪（[oidc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/oidc.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - 通过 `HttpOnly; SameSite=Lax` 的 `cc_oidc_sess` Cookie 区分本地密码登录（`local`）与统一身份登录（保存 `id_token` 或 `oidc` 标识），解决同名 `admin` 本地账号通过 SSO 登录时 `auth_source` 仍为 `local` 的识别问题。
  2. **RP-Initiated Logout 1.0 联动登出（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `POST /api/v1/auth/logout` 在销毁本地 `cc_admin_sessions` 的同时，基于 OIDC Discovery `end_session_endpoint`（`/oauth2/logout`）返回携带 `client_id`、`post_logout_redirect_uri`、`id_token_hint` 与 `state=oidc_logout_ok` 的 `sso_logout_url`；
     - 前端收到 `sso_logout_url` 后自动导航至 `cangling-auth` 销毁 `ca_sso_sid` 全局 SSO 会话并回跳至编目中心首页，同时在 `cangling-auth` `v0.1.6` 支持已注册 `redirect_uris` 同源根路径 `/` 的安全回跳放行。


---

## #141 — 2026-12-24：统一认证中心切换至 `https://catalog.cangling.cn/auth` 并下线独立 `auth.cangling.cn`

- **时间**：2026-12-24
- **议题**：将统一身份认证中心（`cangling-auth`）正式收敛至 `https://catalog.cangling.cn/auth` 同域子路径对外提供 OIDC 1.0 / OAuth 2.1 服务，并在外层 Traefik 网关与容器端口映射中禁用 `auth.cangling.cn`。
- **核心结论与变更**：
  1. **同域子路径 OIDC Issuer 收敛**：将 `AUTH_ISSUER_URL` 与 `CATALOG_OIDC_ISSUER_URL`（含持久化 `cc_system_settings.oidc_auth_config`）统一切换为 `https://catalog.cangling.cn/auth`，所有标准端点（`/.well-known/openid-configuration`、`/oauth2/authorize`、`/oauth2/token`、`/oauth2/userinfo`、`/oauth2/jwks`、`/oauth2/logout`）均收敛于 `https://catalog.cangling.cn/auth/*` 下。
  2. **禁用 `auth.cangling.cn` 与收敛端口暴露**：在 `10.0.0.149` Traefik 动态路由中移出 `auth.cangling.cn.yml` 停用独立域名访问，并在 `deploy/docker-compose.yaml` 中移除 `cangling-auth` 宿主机 `7608` 端口直通映射，仅保留内部网络由前置 Nginx `/auth/` 反向代理暴露。


---

## #142 — 2026-12-24：`10.0.0.150` 数据盘在线无损扩容至 `4T` 并整体迁移统一编目与认证服务栈

- **时间**：2026-12-24
- **议题**：将 `10.0.0.150`（PVE `VM 103`）的数据盘 `/data` 从 `2T` 在线扩容为 `4T`，并将整套统一服务栈（`nginx`、`cangling-catalog`、`cangling-data-worker`、`cangling-tile`、`cangling-broker`、`cangling-auth`、`openldap`、`postgis`）从系统盘较紧的 `10.0.0.149` 整体迁移至 `10.0.0.150`，`10.0.0.149` 仅保留外层 Traefik 网关转发至 `http://10.0.0.150:7600`。
- **核心结论与变更**：
  1. **在线无损扩容至 `4T`**：在宿主机 PVE `c4d2` 卷组将 `vm-103-disk-0` 扩容至 `4096G`，并在 `10.0.0.150` 内通过 `growpart /dev/vda 1` + `resize2fs /dev/vda1` 在线将 `/data` 扩容至 `4.0T`（可用余量 `3.6T`）。
  2. **跨节点 Traefik 解耦与全栈迁移**：在 `deploy/docker-compose.yaml` 中将容器内 `catalog.cangling.cn` 解析地址解耦为 `TRAEFIK_INTERNAL_IP`（默认 `10.0.0.149`），使部署于 `10.0.0.150`（`HOST_BIND_IP=10.0.0.150`）的编目容器在拉取同域 `/auth` OIDC Discovery/Token 时直达外层 Traefik TLS 网关；完整迁移 LDAP 目录与 SQLite 认证数据至 `/data/cangling-stack`，落盘数据统一置于 `/data/cangling-catalog` 与 `/data/cangling-base-data`，并下线 `10.0.0.149` 上的重复容器。


---

## #143 — 2026-12-24：数据集影像镶嵌叠加顺序（人工调整 + 一键自动排序）及默认展开影像标签页

- **时间**：2026-12-24
- **议题**：为数据集关联影像增加持久化的镶嵌叠加顺序，支持人工拖拽/上下移动调整顺序与一键「自动排序」（后拍摄在上、云多在下），同时将数据集浮动卡片打开时的初始标签页设为「影像」。
- **核心结论与变更**：
  1. **数据库与镶嵌引擎顺序持久化（[0021_dataset_items_mosaic_order.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0021_dataset_items_mosaic_order.sql)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)）**：
     - `cc_model_dataset_items` 新增 `sort_order` 与索引 `idx_cc_dataset_items_sort_order`，扩展 `cc_dataset_activity_logs_action_type_check` 支持 `'REORDER_ITEMS'`；
     - `list_dataset_mosaic_scenes`、`resolve_dataset_mosaic_tile_sources`、`resolve_dataset_mosaic_window_sources` 与 `get_model_dataset_manifest` 统一按 `di.sort_order ASC` 返回，调整顺序后浏览器与 `cangling-tile` 瓦片修订哈希自动刷新重绘。
  2. **人工调序与自动排序接口及卡片交互（[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 新增 `POST /api/v1/model/datasets/{code_or_id}/items/reorder`，支持人工拖拽/上下移动（`item_ids`）与一键「自动排序」（`auto_sort: true`，按云量由少到多、拍摄时间由近到远重排）；
     - 打开数据集卡片时默认选中「影像」子标签页，并在列表中直观展示镶嵌层序号（`1..N`）、云量及拖拽/上下移操作按钮。


---

## #144 — 2026-12-24：三维地球 GPU 硬件级「卷帘对比」（数据集/单景影像 vs 地球底图）

- **时间**：2026-12-24
- **议题**：在地图画布上增加窗帘（卷帘）拉动对比功能，将数据集镶嵌影像（或当前预览单景影像）与地球底图进行左右实时对比显示。
- **核心结论与变更**：
  1. **三维地球 GPU 硬件裁剪（`cangling-desktop` WASM `overlay_split`）**：
     - 在三维渲染通道绘制完地球底图与 DEM 地形后，对 `images` 与 `overlay_tiles` 施加 `wgpu::RenderPass::set_scissor_rect(0, 0, split_w, fb_h)` 硬件裁剪，随后立即恢复全视口裁剪框以保证行政区划蓝线、经纬网格与景范围框横跨卷帘两侧连续显示；零额外瓦片请求、零显存翻倍，支持倾斜三维地形视角下严丝合缝对齐。
  2. **前端地图工具栏与双向互斥窗帘拉杆交互（[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在地图顶部工具栏（`行政疆界`、`经纬网格` 旁）新增互斥的 `左右卷帘对比`（`#btn-layer-swipe`）与 `上下卷帘对比`（`#btn-layer-swipe-y`）两个按下/弹起图标开关；
     - 新增 `#map-swipe-curtain` 悬浮分隔线、显示侧一键互换按钮（`#btn-swipe-swap`，支持左/右或上/下翻转数据集与底图显示位置）及拖拽手柄（支持双击复位、方向键微调及动态图层标签），非手柄区域完全透传三维地球交互。


---

## #145 — 2026-12-24：三维地球空载与漫游帧率（FPS）性能优化

- **时间**：2026-12-24
- **议题**：排查并消除三维地球在空载状态下 FPS 于 `50~70` 区间波动微掉帧、漫游加载时帧率偏低的性能瓶颈。
- **核心结论与变更**：
  1. **恢复 WebGL2 零拷贝双缓冲交换（[earth/index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/index.html)、[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)）**：
     - 移除全局 `preserveDrawingBuffer: true` 强制全屏帧缓冲拷贝；改为在主 TAB 切换尺寸变更前通过同步 `render_now` 指令在同一 JS 任务内抓取帧快照，兼顾无闪烁切换与每帧零拷贝上屏。
  2. **静止射线缓存、HUD 文字脏标记与隐藏图层短路（`cangling-desktop` WASM）**：
     - 相机与 DEM 未变化时直接复用 `visible_terrain_samples` 160 条射线采样结果与 GPU 相机 Uniform，避免静止时每帧重复求交与骨骼角色 JSON 重建；
     - `boundaries_visible == false` 时跳过后台 `administration.update()` 多级行政区矢量瓦片与乡镇标注轮询；
     - 为 `Hud::prepare()` / `Hud::trim()`（`glyphon` 文字排版与图集裁剪）引入脏标记，文字与屏幕坐标未变化时零 CPU 排版、零顶点重传。
  3. **按需跨界帧事件与平滑 FPS 计量（`web.rs`、[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)）**：
     - 引入 `watch_frames` 按需开关：仅在交互与惯性运动窗口内派发 `cangling-earth-frame` 并同步视角，静止空闲时零 WASM↔JS DOM 事件与 `setTimeout` JSON 轮询；FPS 统计窗口升级为 `1.0s` 平滑计量消除半秒量化跳变。


---

## #146 — 2026-12-24：流水线接入改进型 `MFC` 四波段云/云影检测掩膜、自适应 `HOT` 薄云退霾与数据集动态无云软镶嵌

- **时间**：2026-12-24
- **议题**：为国产高分 4 波段（`[B, G, R, NIR]`）预处理流水线与数据集多时相镶嵌接入去云能力（先落地路线 1 `MFC` 物理+空间纹理+太阳几何云/云影掩膜与软羽化补洞 + 路线 2 自适应 `HOT` 单景薄云/去霾辐射校正，预留后续路线 3 ONNX 分割扩展）。
- **核心结论与变更**：
  1. **`cangling-data` 新增 `cloud` 模块（自适应 `HOT` 退霾 + 改进型 `MFC` 云/云影检测）**：
     - 在正射与辐射阶段融合粗网格晴空线 `HOT` 薄霾路径辐射场自适应扣除（`DehazeMode::Auto`，晴空零色偏、不捏造纹理）；
     - 在 `~16–24m` 金字塔层执行四波段光谱白度 + `HOT` + 连通域物理面积/边缘锐度防彩钢瓦误判 + 太阳方位/高度角几何投影云影配对 + 余弦距离场软羽化，无损产出伴生 `cloud_mask.tif`（单波段 `UInt8` ZSTD COG）并修正实测云量指标、更新精度报告与 `CANGLING_*` GeoTIFF Tag。
  2. **`cangling-catalog` 入库归档、存量懒加载补全与动态去云软镶嵌（`catalog-tile` & Web UI）**：
     - `gf_preproc` 自动归档伴生 `cloud_mask` 资产；对历史存量无伴生掩膜的本地 COG 支持从内置金字塔层按需懒加载生成并缓存 `*_cloud_mask.tif`；
     - `catalog-tile` 扩展 `RasterStyleSpec::decloud`（`cangling-tile` 独立缓存签名 `dc=1`），在数据集多景镶嵌中采用 Porter-Duff 软权重穿透顶层厚云/云影并用下层无云影像无缝填补（全云区自动兜底保留最薄云像素防黑洞）；前端自动流水线拓扑图新增「去云退霾」环节，地图工具栏新增「去云融合」开关。


---

## #147 外部目录远程拉取（`REMOTE_PULL`）并发参数纳入系统参数热配置

- **时间**：2026-12-24
- **议题**：将外部卫星目录直接拉取任务（`REMOTE_PULL`）的并发数量上限从硬编码常量升级为「系统参数」可视化持久化与实时热生效配置
- **核心结论与变更**：
  1. **可热伸缩并发限流器**：将 `catalog-ingest/src/remote_pull.rs` 中的静态 `Semaphore::new(2)` 升级为支持运行时动态扩缩容的 `DynamicConcurrencyLimiter`（范围 `1 ~ 32`，默认 `2`，支持 `CATALOG_REMOTE_PULL_CONCURRENCY` 环境变量初始化），并支持动态配置单任务中断自动恢复重试上限（`0 ~ 10`，默认 `3`）。调大上限时立即唤醒等待队列中的拉取任务；调小上限时不中断已在下载中的任务，平滑收敛并发槽位。
  2. **系统参数持久化与界面集成**：在 `SystemParamsStored`（持久化于 `cc_system_settings.system_params_config`）及 `/api/v1/settings/system-params` 接口中新增 `remote_pull` 配置段与实时槽位统计（当前生效上限、运行中任务数、排队等待数）；前端「系统参数配置」对话框新增「远程拉取配置」页签，并支持在「数据入库」实时拓扑图中直接点击「外部目录拉取」节点快捷打开该配置页。


---

## #148 修复含云 Sentinel-2 / 16-bit 多光谱影像拉取入库后画面整体发黑问题

- **时间**：2026-12-24
- **议题**：用户下载含云哨兵二号（`S2C_50SNG_20261214_0_L2A`，云量 `25.75%`）处理入库后画面整体发黑的根因定位与修复
- **核心结论与变更**：
  1. **双重根因**：
     - **拉伸分位数被厚云拉高**：原 `get_or_compute_scene_percentiles` 对整景全部非零像元统计 `[P02, P98]`，26% 的高反射率厚白云（`DN = 8,400 ~ 19,170`）把 `P98` 顶至 `~9,000`，导致晴空冬季农田地表（`DN ~ 670 ~ 1,150`）被压缩至 `RGB(11 ~ 29)` 接近纯黑；
     - **单景 `SCL` Alpha 镂空**：`REMOTE_PULL` 将 `SCL` 云/云影（占全幅 `36.26%`）写为第 5 波段 `Alpha = 0`，单景渲染时又把这部分高亮云层直接置为透明镂空，形成“右侧 36% 被挖空 + 左侧 64% 晴空地表被压缩成纯黑”的整景发黑现象。
  2. **修复方案**：
     - **晴空感知自适应拉伸**：`catalog-tile` 统计 16-bit 分位数时自动联合剔除 `SCL` / `Alpha` 非晴空像元、伴生 `*_cloud_mask.tif` 云影区及三可见光波段高亮无色差厚云像元，并加入残余薄云晕长尾上限保护（`low + (P88 - low) * 1.55`），对无云高分影像保持原有拉伸完全不变，对含云哨兵影像将晴空地表拉伸上限精准收敛至 `~2,360`（对齐 ESA 官方 TCI 标准）；
     - **非破坏式 `SCL` 渲染与多景去云联动**：单景查看、快视图与未开启去云融合时不再将 `SCL` 云波段当作幅外透明镂空（正常显示明亮地面与白色云层）；多景数据集开启「去云融合」时将 `SCL` 权重与 `MFC` 伴生掩膜融合，由下层无云历史影像平滑替换云层（无下层覆盖时自动保留原像素防黑洞）；同时在 `quicklook.webp` 接口为已入库的含云存量影像提供一次性自动重绘自愈。


---

## #149 `cangling-catalog` 与 `cangling-data` 职责彻底解耦及统一多流水线重构

- **时间**：2026-12-24
- **议题**：按“编目中心管获取/调度/存储/展示，数据引擎管多类型流水线处理与标准化入库产物”的目标架构制定重构方案并落地代码与验证
- **核心结论与变更**：
  1. **架构设计归档**：新增 [05-unified-data-pipeline-architecture.md](05-unified-data-pipeline-architecture.md) 并更新 `04-gf-preprocess-and-distributed-workers.md`。
  2. **`cangling-data` 多流水线路由引擎**：新增输入分类器与 `L1_RPC_ORTHO`（原始 RPC 卫片正射+配准+融合+退霾去云）、`L2_MULTIBAND`（Sentinel-2/Landsat/远程拉取分波段对齐+HOT退霾+`SCL+MFC` 软羽化伴生 `cloud_mask.tif`）、`ORTHO_RASTER`（已正射 DOM/无人机/单文件 GeoTIFF 精确有效足迹提取+光学去云+无损 ZSTD COG）三条流水线，统一输出 `COG + CANGLING_* Tag + cloud_mask.tif + quicklook.webp + stac_item.json + accuracy_report.html`。
  3. **`cangling-catalog` 计算剥离与统一委派**：外部目录拉取（`REMOTE_PULL`）、自动盯盘/目录扫描与客户端上传在完成原始文件/波段获取与空间参考初筛后，统一通过 `scene_manifest.json` 透传先验元数据并移交 `cangling-data`（支持分布式 Worker 队列认领与本地按需子进程兜底，新增 `/api/v1/ingest/data-preproc/*` 路由并兼容 `/api/v1/ingest/gf-preproc/*`）。

---

## #150 任务队列筛选标签细化：新增「接收中」并将「全部」调整为「排队中」

- **时间**：2026-12-24
- **议题**：对齐统一流水线架构下的任务生命周期，将任务队列筛选标签按阶段精确拆分
- **核心结论与变更**：
  1. **六阶段正交标签页**：任务队列子面板顶栏调整为 `接收中`（`RECEIVING`：`UPLOADING` / `VERIFYING`，正在从外部目录下载或接收客户端分片上传与完整性校验）、`排队中`（`QUEUED`：`PENDING`，替代原“全部”，表示已接收或扫描完毕、等待调度至 `cangling-data` Worker 的任务）、`进行中`（`NORMALIZING`，已调度至 Worker 正在执行流水线处理）、`待审核`（`NEEDS_REVIEW`）、`已入库`（`COMPLETED`）、`失败`（`FAILED` / `REJECTED`）。
  2. **统计与拓扑联动**：`IngestJobQueueSummary` 新增 `receiving_count` 与 `queued_count` 细分计数；上方「处理信息 → 待处理」卡片动态回显 `排队 X · 接收 Y`，点击「任务中心」节点直达 `排队中`，点击「客户端推送」节点直达 `接收中`。

---

## #151 数据集交互样本标绘（`cc_dataset_samples`）与解译结果资产（`cc_dataset_assets`）设计及落地

- **时间**：2026-12-24
- **议题**：为数据集扩充「样本」与「解译结果」两类业务资产，支持基于当前数据集镶嵌影像在地图上直接人工交互绘制样本并与 AI 解译结果闭环打通
- **核心结论与变更**：
  1. **设计先行归档**：新增 [06-dataset-samples-and-inference-assets.md](06-dataset-samples-and-inference-assets.md) 并同步更新 `02-metadata-schema-and-storage.md`（迁移 `0022`）。
  2. **双态建模（活样本 vs 版本化解译资产）**：
     - `cc_model_datasets.label_classes` 维护数据集类别与配色体系；
     - `cc_dataset_samples` 采用 PostGIS 空间要素表存储地图交互绘制或导入的标注图斑（`ANNOTATION`）与完备标注样方框（`ROI_BOX`），支持在线导出 GeoJSON 与实时栅格化无损 `mask.png` 训练切片，锁定数据集时冻结修改并纳入 `manifest_sha256`；
     - `cc_dataset_assets` 采用 S3/本地目录受管存储管理模型产出的多版本解译结果（矢量 `GeoJSON / FlatGeobuf` 或无损掩膜 `PNG / ZSTD COG`），支持地图叠加、卷帘对比及「一键采纳转入样本库」数据飞轮。

---

## #152 升级为规则网格协同分包标绘（Grid Tasking）与恒定 `512/1024` 含缓冲切片导出机制

- **时间**：2026-12-24
- **议题**：用基于数据集 `patch_spec`（`512` / `1024`）自动生成的固定规则网格替代手工自由画样方框，支持多人分格领任务标注，并澄清与实现「带 `overlap` 缓冲区但保持模型输入恒为标准 `512×512` / `1024×1024`」的切片导出机制
- **核心结论与变更**：
  1. **核心格与缓冲区的精确几何关系（恒定模型输入维度）**：
     - 模型输入尺寸始终恒定为 $T \times T$（`tile_size = 512` 或 `1024`），绝不产生 `512 + 2×overlap` 的非标输入尺寸；
     - 设单侧缓冲 $P = \lfloor \text{overlap} / 2 \rfloor$（如 `overlap = 64` 时 $P = 32\text{ px}$），则地图上用于多人无重叠分包的**核心责任格步长**为 $S_{\text{core}} = T - 2P$（如 `448 × 448 px`）；
     - 导出已完成任务格时，以 `core_bbox` 向四周各外扩 $P$ 像素得到 `patch_bbox`（精确对应 $448 + 2 \times 32 = \mathbf{512 \times 512}$）：影像片具备完整边缘上下文，掩膜片在已完成格区域输出 `0`（可靠负样本）或 `1..K`（正样本），在外围 $P$ 像素缓冲环中尚未标注的邻居格区域自动填 `255` (`ignore_index`)。
  2. **规则网格任务分包表（迁移 `0023`：`cc_dataset_grid_cells`）**：
     - 支持在数据集有效范围内空间均匀抽样激活、地图点选激活或全量激活任务格，并均衡轮询指派给数据集协作者；
     - 任务格具备 `PENDING -> IN_PROGRESS -> COMPLETED -> APPROVED` 状态流转及按格绑定 `train / val / test` 划分，一键打包导出标准 `images/ + masks/ + metadata.json` ZIP 训练集。

---

## #153 解耦「大尺度/四叉树自适应作业责任格」与「按模型规格重叠滑窗切片导出」

- **时间**：2026-12-24
- **议题**：解决原 `448px` 责任格在亚米级县域影像上过小碎裂的问题，按作业人员单格最佳工作量（如每格约 20 个地物，或 `2048~8192 px` 大格）划分责任格，并在导出时按模型要求的尺寸与重叠度动态滑窗切块输出
- **核心结论与变更**：
  1. **责任格与模型输入切片彻底解耦（迁移 `0024`）**：
     - 责任格面向人的作业效率设计，默认升至 `4096×4096 px`（可选 `2048 / 4096 / 8192 px`），并新增 **四叉树目标密度自适应切格（`quadtree`）**：优先读取数据集已有的 AI 预解译矢量图斑（或已标样本 / 卫片低分纹理边缘密度）从 `8192 px` 向下递归四叉树细分至最细 `1024 px`，使每格预估包含约 `20` 个目标（`target_objects_per_cell` 可配），并按预估工作量贪心均衡分派给各协作者。
  2. **按目标模型规格任意重叠滑窗导出**：
     - `GET .../samples/export-patches.zip` 支持动态传入 `patch_size`（`256 / 512 / 1024`）与 `overlap`（`0 / 64 / 128 / 256`），对已完成的责任格以步长 `patch_size - overlap`（外扩单侧缓冲 `overlap/2`）自动二维滑窗切出多张恒定 `patch_size × patch_size` 重叠样本对；
     - `train / val / test` 划分保持绑定在大责任格层级，确保重叠滑窗切片绝不跨训练/验证集发生空间数据泄漏。


---

## #154 数据集协作者与 AccessToken 升级五位定长 `0/1` 权限位串（`"10000"` / `"01001"`：只读 / 影像编辑 / 样本编辑 / 样本审核 / 样本导出）

- **时间**：2026-12-24
- **议题**：将数据集协作者（用户）与数据集级 `AccessToken` 原有的二元 `read / write` 权限升级为可自由组合的五个细粒度权限点，并使用 5 位 `0/1` 定长位串（每一位对应一个权限点，如 `"01001"`）持久化与传输
- **核心结论与变更**：
  1. **5 位 `0/1` 权限位串编码（迁移 `0025`）**：
     - `cc_dataset_collaborators.permission` 与 `cc_dataset_access_tokens.permission` 采用 `^[01]{5}$`（且非 `'00000'`）的 5 位位掩码字符串，从左到右依次表示：`bit[0]` 只读、`bit[1]` 影像编辑、`bit[2]` 样本编辑、`bit[3]` 样本审核、`bit[4]` 样本导出（例如 `"10000"` 为只读，`"01001"` 为影像编辑 + 样本导出，`"01111"` 为全读写导出）；
     - 历史 `"read"` / `"write"` 记录及 API 简写自动兼容映射为 `"10000"` / `"01111"`；新增 `PATCH /api/v1/model/datasets/{code_or_id}/tokens/{token_id}` 支持在线调整已有令牌的 5 位权限位串。
  2. **前后端全链路最小权限管控与质检闭环**：
     - 后端按操作动作精确校验对应位，并在责任格列表中为具备第 4 位「样本审核」（或 `owner`）的用户开放「审核通过 (`APPROVED`) / 退回重标」质检操作；
     - 「编辑数据集 → 协作者 / AccessToken」及「添加协作者」弹窗支持直观点击组合五个权限点并实时同步展示 5 位 `0/1` 权限码（如 `01001`）。


---

## #155 数据集高效遥感几何标绘与 PostGIS 拓扑编辑工具链（旋转矩形 / 道路定宽缓冲 / 流式套索 / 磁吸 / 一刀切分 / 挖洞 / 复制阵列 / 直角化）

- **时间**：2026-12-25
- **议题**：面向大棚/建筑、连片耕地地块、道路及自然水林边界的高效生产需求，全面升级数据集「样本」工作台的交互绘制与拓扑编辑能力
- **核心结论与变更**：
  1. **前端米制几何绘制、磁吸咬合与快捷操作**：
     - 新增 **三点旋转矩形（`rot-rect`）**（局部切平面米制正交投影，3 次点击绘制任意朝向直角大棚/厂房）、**流式手绘套索（`lasso`）**（按住拖滑 + 米制 `Douglas-Peucker` 自动抽稀）、**复制平移阵列（`clone`）**（选中图斑连续点击盖章摆放成排大棚）、**一键直角化（`Q`）**、**顶点右键删点**、**顶点/边线/责任格框自动磁吸** 及 **`Ctrl+Z` 多步操作撤销栈**。
  2. **后端 PostGIS 精确椭球缓冲与零缝隙拓扑算子**：
     - 新增 `POST .../samples/road-buffer`（基于 `ST_Buffer(line::geography, width_m / 2.0, 'endcap=flat join=round')` 生成真实地理米宽的道路面样本）；
     - 新增 `POST .../samples/split`（基于 `ST_Split` 沿折线一刀切分连片地块，共边零缝隙零重叠）与 `POST .../samples/erase`（基于 `ST_Difference` 在大面内部镂空挖洞或裁剪边缘）。


---

## #156 「影像底图数据集」与「样本工程（Sample Projects）」M:N 解耦及四类标注任务全栈架构

- **时间**：2026-12-25
- **议题**：突破原有「单数据集 1:1 内嵌样本 + 单一分割掩膜导出」对地物分割、目标检测、变化检测、场景分类四类任务的限制，设计并落地 M:N 解耦的样本工程体系
- **核心结论与变更**：
  1. **底图与样本工程 M:N 解耦（迁移 `0026`：`cc_sample_projects` + `cc_sample_project_sources`）**：
     - 同一底图数据集可被多个不同任务/类别体系的样本工程只读复用（`1 -> N`）；同一样本工程可挂载多个区域/传感器的数据集采区并按统一 `target_gsd_m` 重采样聚合导出（`N -> 1`）；
     - 变化检测样本工程在采区层原生绑定 **`(dataset_id [T1 前期底图], compare_dataset_id [T2 后期底图])`** 双时相配对；历史单数据集内的既有样本与责任格由迁移脚本自动无损升级为默认样本工程。
  2. **四类任务自适应地图工作台与原生模型格式导出器**：
     - **地物分割（`segmentation`）**：保留多边形/拓扑切分/道路定宽缓冲工具，导出新增 **`boundaries/` 地块实例分界三值掩膜（内部/边界/背景）** 防止相邻同类别图斑粘连；
     - **目标检测（`detection`）**：提供带车船头朝向箭头的 **有向旋转框（OBB）**、**正框（HBB）** 与 **困难样本（`difficult`）** 标记，滑窗自动过滤截断残框并原生导出 **YOLO-OBB（含 `dataset.yaml`）+ DOTA + COCO**；
     - **变化检测（`change_detection`）**：地图自动进入 **`T1 前期影像 ↔ T2 后期影像`** WebGL 双底图卷帘对比与 **`Space` 空格键快速闪现对比**，同步裁切输出 **LEVIR-CD / Open-CD 标准 `A/ + B/ + label/`** 三目录包；
     - **场景分类（`classification`）**：免手绘多边形，提供格级 **点选赋类 / 框选刷类 / 多标签开关**（持久化于 `cc_dataset_grid_cells.class_ids`），直接导出 **`ImageFolder` (`{split}/{class_key}/*.png`) + `labels.csv`**。


---

## #157 顶部一级导航菜单新增「样本工程」独立工作区入口

- **时间**：2026-12-25
- **议题**：在一级导航菜单「数据集」右侧新增「样本工程」独立一级入口（`影像检索 | 数据入库 | 数据集 | 样本工程 | 卫星与接口`）
- **核心结论与变更**：
  1. **全幅三维地球样本工程专属工作区（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在顶栏 `.top-nav` 中紧邻「数据集」之后新增 **`样本工程`**（`data-tab="sample-projects"`），与「数据集」共享全幅无侧栏三维地球布局（切换零闪烁），并在地图顶部操作栏左侧展示 **`打开样本工程`** 与 **`创建样本工程`** 专属按钮；
     - 新增 **`打开样本工程` 选择器弹窗（`#modal-sample-project-picker`）**：支持按任务范式（`全部 | 分割 | 检测 | 变化 | 分类`）与关键词（工程名称/编码/关联底图采区/创建人）即时过滤与分页浏览，直观展示任务徽标、多源底图采区或 `T1 ↔ T2` 双时相摘要、统一重采样 GSD、责任格完成进度及一键下载原生训练集 ZIP / 配置 / 删除操作；
     - 点击任一样本工程（或新建保存工程）后自动加载其挂载的底图数据集镶嵌画面，**直接落入卡片 `样本` 标签页** 并自动弹出右侧浮动 **样本工具栏** 与靠右竖排 **样本类型栏**（变化检测工程自动开启 `T1 ↔ T2` 双底图卷帘对比）。


---

## #158 数据集卡片与样本工程卡片彻底独立解耦（数据集移除「样本」TAB，样本工程采用专属工作台卡片）

- **时间**：2026-12-25
- **议题**：消除「样本工程」打开时复用「数据集卡片」的耦合，移除数据集卡片中的「样本」TAB，并为样本工程提供全新的独立样本工程卡片
- **核心结论与变更**：
  1. **数据集卡片纯粹化（`#dataset-inspector-card`）**：
     - 从数据集卡片中移除 **`样本`** 标签页与对应面板，保留纯粹的四标签结构：**`基本信息 | 影像 | 解译 | 历史`**；
     - 在「数据集」工作区浏览数据集时不再加载或绘制任何样本工程的责任网格与标注图斑，亦不弹出样本浮动工具栏。
  2. **全新独立样本工程工作台卡片（`#sample-project-inspector-card`）**：
     - 浮动停靠于地图左侧（`#dataset-inspector-card` 保持隐藏），顶栏展示锁定状态图标、四类任务范式徽标（地物分割 / 目标检测 / 变化检测 / 场景分类）、工程名称及快捷操作栏（定位、导出训练集、配置工程、删除工程）；
     - 内设专属三标签页：**`标注作业`**（默认激活，承载底图采区快捷切换条、标准训练集导出面板、责任网格抽样派单/质检审核与标注对象列表，并联动地图上方浮动样本工具栏与右侧竖排样本类型栏）、**`底图采区`**（多源挂载数据集 / `T1 ↔ T2` 双时相对切换及当前采区单景图层只读显隐控制）与 **`工程信息`**（工程编码、任务范式与导出目录规范、类别字典色卡、分辨率重采样策略、总体进度及共享/版本锁定快捷开关）。


---

## #159 点选激活责任格保持当前视角不自动缩放并支持连续点选加格

- **时间**：2026-12-25
- **议题**：点选激活创建新的责任格后禁止自动缩放（zoom）相机视图，支持在宏观视角下连续点击创建多个责任格
- **核心结论与变更**：
  1. **连续点选加格零视角跳变（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `activateGridCellAtLonLat` 激活新责任格后改为 `focusDatasetGridCell(created.cell_id, { flyTo: false })`，不再触发 `flyEarthToBbox` 拉近镜头，且静默激活不再弹出 Toast 提示干扰连续操作；
     - 持续保持 `pick-grid`（点选加格）工具处于激活态（配合右键拖动平移地图、滚轮缩放），用户可在宏观区域连续左键点击批量布设责任格，直至按 `Esc` 或点击「退出」结束加格（若需单独拉近某一格，点击责任格列表行或右侧准星定位图标即可）。


---

## #160 样本工程「标注作业」TAB 聚焦责任网格并支持列表视图 / Grid 视图切换

- **时间**：2026-12-25
- **议题**：精简样本工程卡片「标注作业」TAB，移除顶部采区列表与底部目标对象列表，释放全幅纵向空间承载责任格，并新增列表视图与 Grid 网格视图切换按钮
- **核心结论与变更**：
  1. **「标注作业」面板纯粹聚焦责任网格（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 从「标注作业」TAB 中移除冗余的顶部采区切换条（采区管理与切换统一由「底图采区」TAB 承载）及底部单个目标列表，同时解除责任格容器的原 `168px` 高度限制以铺满卡片滚动区；
     - 在地图浮动样本工具栏补充「删除」按钮并支持 `Delete` / `Backspace` 快捷键直接删除地图上选中的标注对象（支持 `Ctrl+Z` 撤销）。
  2. **责任格列表视图（List）↔ 网格视图（Grid）一键切换**：
     - 在责任格筛选栏右侧新增分段图标切换器（列表视图 / 3 列紧凑 Grid 卡片视图），两种视图均完整支持点击定位聚焦、一键打卡「完成」及质检「审核」。


---

## #161 精简样本工程卡片右上角图标栏并将「导出训练包」升级为独立模态对话框

- **时间**：2026-12-25
- **议题**：移除样本工程卡片标签栏右侧冗余的「下载」「删除」图标按钮，并将「导出训练包」由卡片内联展开面板改为独立弹出对话框
- **核心结论与变更**：
  1. **样本工程卡片标签栏图标精简（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `#sp-insp-links` 移除「下载」与「删除」图标按钮，仅保留高频的 **`定位`** 与 **`编辑配置`** 按钮（工程删除入口保留在配置对话框左下角与工程列表操作中）。
  2. **「导出训练包」独立弹出对话框（`#modal-export-sample-patches`）（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 点击「导出训练包」不再挤压卡片内责任格列表空间，而是弹出独立对话框，集中展示当前工程与挂载采区概览、对应任务范式的导出目录结构说明、模型切片尺寸/滑窗重叠度、防粘连边界掩膜 `boundaries/` / 跳过纯背景 / 去云软羽化选项与预计导出切片数，点击「下载训练包 ZIP」执行下载并自动关闭对话框。


---

## #162 样本工程「批量添加责任格」与「分配责任格」解耦及新增「作业人员」权限管理 TAB

- **时间**：2026-12-25
- **议题**：将原「抽样派单」拆分为独立的「批量添加」（弹窗生成未分配责任格）与「分配责任格」（弹窗选择作业人对未分配责任格平均分配），并在样本工程卡片顶部新增「作业人员」TAB 管理人员与（编辑、审核、导出）三点权限
- **核心结论与变更**：
  1. **样本工程专属作业人员与三点权限模型（迁移 `0027`：`cc_sample_project_members`）**：
     - 新增 `cc_sample_project_members`（遵循 `cc_` / `idx_cc_` 命名规范），采用 3 位 `'0'/'1'` 权限串分别映射 **`[0]编辑`、`[1]审核`、`[2]导出`**，支持样本工程独立于底层影像数据集管理专属标注团队与细粒度授权；
     - 样本工程卡片顶部导航扩充为 **`标注作业 | 底图采区 | 作业人员 | 工程信息`**，「作业人员」TAB 支持通过用户选择器添加人员、实时点按切换每个人的 `编辑 / 审核 / 导出` 权限胶囊及移除人员。
  2. **「批量添加」与「分配责任格」两阶段独立弹窗工作流**：
     - **批量添加责任格（`#modal-sp-batch-add-grid`）**：按四叉树自适应或固定像素规格批量生成未分配责任格（`assignee = NULL`），并支持清空未锁定网格；
     - **分配责任格（`#modal-sp-assign-grid` + `POST .../grid/assign`）**：自动统计当前采区未分配责任格总数，勾选参与作业的人员后实时预览人均分配格数，确认后按空间相邻顺序将未分配责任格平均分配给所选作业人。


---

## #163 标注作业 TAB 固定顶部三行操作栏、仅下方责任格列表独立滚动

- **时间**：2026-12-25
- **议题**：「标注作业」TAB 保持上方三行（导入/导出行、责任格操作行、筛选与视图切换行）固定在顶部不随内容滚走，滚动区域仅限下方责任格任务列表
- **核心结论与变更**：
  1. **Flex 分离固定头栏与独立滚动列表（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 将 `#sp-insp-pane-work` 与 `#sp-insp-pane-work > .ds-grid-panel` 设为 `overflow: hidden`，并将顶部三行（`.ds-insp-pane-head`、`.ds-grid-head`、`.ds-grid-filter-bar`）设为 `flex-shrink: 0` 固定在上方；
     - 仅将下方 `#ds-grid-cells-list` 设为 `flex: 1 1 0; min-height: 0; overflow-y: auto`（同时为 `.ds-grid-cells-list.is-grid-view` 设置 `align-content: start` 防止少量卡片时纵向拉伸）。


---

## #164 分割与变化检测新增「防重叠自动避让（Avoid Overlap）」开关与已有重叠多边形「去重叠」一键拓扑裁齐

- **时间**：2026-12-25
- **议题**：解决用斜矩形/多边形连续勾绘紧邻大棚、建筑或耕地时边缘易产生细长重叠窄条（导致实例防粘连边界 `boundaries/` 出现双边伪影及面积重复计算）的问题
- **核心结论与变更**：
  1. **绘制与修边实时拓扑避让（`avoid_overlap`，默认开启）**：
     - 在 `catalog-storage`（`insert_dataset_samples_batch_scoped_opts`、`insert_road_buffer_dataset_sample_scoped_opts`、`update_dataset_sample`）中引入 PostGIS `ST_Difference` + `< 0.12 m²` 碎屑滤除逻辑；
     - 在地物分割与变化检测工具栏新增 **`防重叠`** 开关（默认激活，快捷键 `V`）：开启状态下使用多边形、斜矩形、套索、道路线、复制、修顶点或直角化时，新绘/修改图斑若局部越界伸入相邻已有图斑，松手入库瞬间自动贴着旧图斑边界裁齐为 **100% 共边零重叠多边形**。
  2. **已有重叠多边形一键拓扑修齐（`POST /api/v1/model/datasets/{code}/samples/resolve-overlaps`）**：
     - 工具栏同步提供 **`去重叠`** 按钮：基于 DE-9IM `ST_Relate(..., '2********')` 精准检出存在二维面积重叠的多边形，按绘制先后（先画保留、后画避让）批量裁去重叠窄条，并返回修改前快照接入前端 `Ctrl+Z` 撤销栈。


---

## #165 样本工程作业模式下屏蔽空白处点击弹出影像详情面板，并将底图影像边框置为中性灰

- **时间**：2026-12-25
- **议题**：在样本工程作业时，点击责任格/样本区域外不应弹出单景影像信息面板（`#inspector-card`），且将底图单景影像的亮黄色边框改为低调的灰色以免干扰标注视线
- **核心结论与变更**：
  1. **屏蔽样本工程模式下的地图点击单景查图（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在 `handleEarthGroundClick` 与 `handleEarthScenePickByItemId` 中拦截 `state.workspaceCardMode === "sample-project"`：点击样本或责任格之外的区域时仅取消当前样本选中态，不再触发 `selectAndInspectScene` 弹出 `#inspector-card`。
  2. **样本工程模式下底图单景边框改为中性灰色（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在 `syncEarthVectorScene` 中，当处于 `sample-project` 模式时，将 `dataset-mosaic-local` 与 `dataset-mosaic-remote` 影像轮廓线由高亮琥珀黄 `#f0b429` 切换为中性灰（深色主题 `#8b949e` / 浅色主题 `#6e7781`），避免与责任格及标注多边形产生色彩混淆。


---

## #166 样本多边形 `Shift + 点击` 多选与末选对象 `Break（不保留自己）` / `Break All（保留自己）` 切割拆分

- **时间**：2026-12-25
- **议题**：支持按住 `Shift + 点击` 顺序选择多个样本对象，并用**最后选中的一个对象**将其余已选对象 `Break` 分割（可选“不保留自己”或“`Break All` 保留自己”）
- **核心结论与变更**：
  1. **三维地球桥接与前端有序多选高亮（[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 地球 Canvas `vectorPick` / `groundClick` 透传 `shiftKey` 与落点经纬度，嵌套重叠图斑点击按面积从小到大优先命中；
     - 维护有序选择队列 `state.dsSelectedSampleIds`：多选 `>= 2` 个对象时，前序被切割目标显示**青色高亮（`#22d3ee`）**，最后选中的切割刀对象显示**亮橙色高亮（`#fb923c`）**，并将 `防重叠` 默认置为按需开启以便自由绘制重叠切割图形。
  2. **PostGIS `ST_Difference + ST_Dump` 切割拆分接口与工具栏操作（`POST .../samples/break`）**：
     - 后端 `break_dataset_samples_by_cutter_scoped` 使用最后选中对象对其余已选相交多边形求差集并执行 `ST_Dump` 连通块拆散（贯穿切割自动拆成多个独立 `Polygon` 对象）；
     - 工具栏新增 **`Break`**（`keep_cutter = false`，切割其他已选对象后移除自己，快捷键 `B`）与 **`Break All`**（`keep_cutter = true`，切割其他已选对象并保留自己，快捷键 `Shift+B`），全量接入 `Ctrl+Z` 一键撤销。


---

## #167 样本浮动工具栏全面升级为 `28×28` 矢量几何图标 + 即时悬停 Tip

- **时间**：2026-12-25
- **议题**：将地图上方的样本浮动工具栏（分割 / 检测 / 变化 / 分类）由多行长文字按钮升级为紧凑单行几何矢量图标 + 悬停 Tip（含功能说明、开关状态与快捷键）
- **核心结论与变更**：
  1. **全套 `16×16` 几何矢量图标与按下/弹起交互（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 统一替换 21 个跨任务工具与开关按钮（浏览、多边形、斜矩形、道路线、套索、旋转框 OBB、正框 HBB、点选/框选刷类、修顶点、一刀切、挖洞、`Break` 虚线裁刀、`Break All` 实心保留刀、复制、直角化、困难样本、删除、磁吸、防重叠、去重叠、撤销）为 `28×28` 几何图标按钮，单行紧凑停靠在样本工程卡片右侧，不再折行遮挡卫星底图。
  2. **低延迟 Primer 悬停 Tip 与动态状态提示（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 采用 `data-tip` 即时浮层提示替代浏览器慢速原生 `title`，并根据开关状态与多选对象数量动态更新提示文案（如 `Break 分割 · 不保留自己（将用末选橙色对象切割其余 N 个对象 · B）`），同时杜绝 `.textContent` 覆盖 SVG 图标。


---

## #168 支持按空格键（Space）与回车键（Enter）同样结束当前样本绘制或顶点编辑

- **时间**：2026-12-25
- **议题**：在样本标绘与修边过程中，除 `Enter` 外，支持按 **`Space`（空格键）** 同样立即结束当前几何绘制或顶点编辑
- **核心结论与变更**：
  1. **捕获阶段统一拦截 `Enter` / `Space` 完成当前编辑（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)）**：
     - 在多边形（`≥3` 点）、挖洞（`≥3` 点）、道路线（`≥2` 点）、一刀切（`≥2` 点）草稿绘制中，按 **`Space`** 或 **`Enter`** 均调用 `finishActivePolygonDraft()` 闭合提交；在「修顶点（`modify`）」模式下按 **`Space`** 或 **`Enter`** 结束顶点编辑回到浏览态；
     - 浮动工具栏按钮点击后自动 `blur()` 释放焦点并在 `keydown` 捕获阶段拦截空格默认行为，杜绝按空格误触发焦点按钮点击（变化检测的 `Space` 闪现仅在未处于绘制/编辑态的浏览模式下触发）。


---

## #169 多选合并（Merge）、重叠绘制自动平面分割与多选批量设定样本类型

- **时间**：2026-12-25
- **议题**：完善样本工程多边形平面拓扑编辑闭环：1. 多选后允许合并；2. 绘制或编辑多边形与其他多边形存在重叠时，编辑结束直接将各个多边形相互分割；3. 多选后可统一设定新的样本类型
- **核心结论与变更**：
  1. **绘制/编辑重叠多边形自动相互平面分割（`split_overlaps: true`，[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在分割与变化检测任务中（未开启单向 `avoid_overlap` 时），绘制多边形（多边形、斜矩形、套索、道路定宽缓冲、复制阵列）或修改顶点/直角化结束时，后端 `try_planar_mutual_split_polygon_in_tx` 自动检测二维重叠面积 $\ge 0.12\text{ m}^2$ 的相邻多边形（仅共边磁吸贴合不误触发），在单事务内把重叠区与各自外侧余量拆散为 `A_i \ B`、`rem_B ∩ A_i`、`B \ ∪A_i` 各个 100% 互不重叠的独立 `Polygon` 对象，整体支持 `Ctrl+Z` 一步撤销。
  2. **多选一键合并（`POST .../samples/merge`，快捷键 `G`，[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 浮动图标工具栏新增 **`合并`** 几何图标按钮（`#btn-ds-merge-selected`）与即时 `data-tip` 提示；`Shift + 点击` 多选 $\ge 2$ 个多边形后点击或按 `G`，通过 PostGIS `ST_UnaryUnion` 消融内部公共边线融合为单个整体多边形，支持 `Ctrl+Z` 撤销回合并前各图斑。
  3. **多选统一设定样本类型（`POST .../samples/batch-class`）**：
     - 当多选多个对象（或在浏览/修顶点模式下选中已有对象）时，右侧类型栏标题自动提示 `样本类型 · 改选(N)`，点击任一类别标签立即批量更新全部已选对象的样本类型与渲染颜色，保持多选状态并支持 `Ctrl+Z` 精确恢复每个对象原先各自的类别。


---

## #170 修复多边形合并产生 `GeometryCollection` 导致地球矢量层拒收卡死的问题

- **时间**：2026-12-25
- **议题**：排查修复执行多选合并后地图无变化且无法继续其他标绘/选择操作的故障
- **核心结论与变更**：
  1. **根因定位**：相邻多边形合并时，原先经 `ST_AsGeoJSON` 默认 9 位小数截断后再执行 `ST_MakeValid` 且未套用 `ST_CollectionExtract(..., 3)`，导致公共缝隙处的零面积退化边被剥离为 `[Polygon, LineString]` 的 `GeometryCollection`；而三维地球 WebAssembly 矢量引擎 `keeper_command("vector_scene", ...)` 仅接受 6 种标准原子几何（不含 `GeometryCollection`），一旦列表中混入一条 `GeometryCollection` 即整批拒绝更新 `vector_scene`，造成画布冻结在合并前画面且后续任何矢量交互均无法在地球上刷新。
  2. **三层根治（[0028_repair_sample_geometry_collections.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0028_repair_sample_geometry_collections.sql)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - **库表迁移与强约束**：新增 `0028` 迁移自动修复存量 `GEOMETRYCOLLECTION` 记录并加上 `cc_dataset_samples_geom_no_collection_check` 表级约束；
     - **后端零损合并与提取**：`merge_dataset_samples_scoped` 改为在数据库内直接对二进制 `geom` 执行 `ST_UnaryUnion` + `ST_Buffer(..., 0.0)` + `ST_CollectionExtract(..., 3)` 一步写入，彻底消除 GeoJSON 9 位小数往返截断，同时所有分割/写入路径统一补齐 `ST_CollectionExtract` 与 15 位精度；
     - **前端渲染兜底**：新增 `sanitizeEarthRenderableGeometry` 自动展开清洗任何潜在 `GeometryCollection`，保证单条异常几何绝不阻塞地球矢量层刷新。


---

## #171 按选中责任格按需拉取/显示相交对象与单格编辑权限门控

- **时间**：2026-12-25
- **议题**：改造样本工程作业流为「仅在选中某个责任格后才拉取并显示与该责任格相交的编辑对象，并解锁编辑工具」
- **核心结论与变更**：
  1. **未选责任格（全局网格总览态）**：
     - 打开样本工程或切换采区时默认不选中任何责任格，仅调用 `GET .../grid` 渲染责任网格线框（含工程总样本数摘要），**零样本拉取、零多边形渲染**，浮动工具栏中所有矢量标绘与拓扑编辑工具置灰锁定（场景分类刷格工具与点选添加责任格除外）。
  2. **选中责任格（单格按需空间相交加载 + 协同门控，[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `GET /api/v1/model/datasets/{code_or_id}/samples?cell_id=<uuid>` 基于所选责任格的 `patch_bbox`（核心框 + 外扩缓冲圈）执行 `ST_Intersects` GiST 索引检索，仅返回与该责任格相交的图斑（兼顾接边跨界对象磁吸）；
     - 校验责任格编辑资格：已 `APPROVED`（质检审核通过）或指派给其他作业员（且当前用户无审核权限）的责任格进入**只读查看态**，前后端同步拦截写操作；`一键去重叠` 携带 `cell_id` 仅处理当前责任格相交图斑，点击「退出选格」或按 `Esc` 即可收起样本退回全局网格总览。


---

## #172 数据集协作者与专属 AccessToken 移除样本相关权限点（收敛为 2 位权限串）

- **时间**：2026-12-25
- **议题**：样本工程已与影像数据集完全独立并拥有自身的作业人员权限体系，需将数据集协作者与数据集级 `AccessToken` 中的样本相关权限（样本编辑、样本审核、样本导出）全部移除
- **核心结论与变更**：
  1. **数据库迁移与约束收敛（[0029_dataset_two_bit_permissions.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0029_dataset_two_bit_permissions.sql)）**：
     - 将 `cc_dataset_collaborators.permission` 与 `cc_dataset_access_tokens.permission` 存量 5 位权限记录自动按第 2 位（影像编辑）折叠迁移为 2 位规范串 `"10"`（只读）或 `"01"`（影像编辑）；
     - 更新检查约束 `cc_dataset_collaborators_permission_chk` 与 `cc_dataset_access_tokens_permission_chk` 为 `CHECK (permission ~ '^[01]{2}$' AND permission <> '00')`。
  2. **前后端权限模型与解译资产鉴权对齐（[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-core/src/lib.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `DatasetPermissionSet` 持久化解析与输出改为 2 位 `"10"` / `"01"`（拒绝 `sample_edit` / `sample_review` / `sample_export`，同时对历史 5 位串保留兼容折叠）；样本工程自身的 `cc_sample_project_members` 3 位权限（`[0]编辑、[1]审核、[2]导出`）保持不变；
     - 前端「编辑数据集 → 协作者 / AccessToken」及「添加数据集协作者」弹窗移除 `样本编辑 / 样本审核 / 样本导出` 三个按钮，仅展示 **`只读`** 与 **`影像编辑`** 及 2 位权限码（`10` / `01`）；数据集卡片「解译」页签改为依据数据集权限判定（`只读` 可查看/下载 `INFERENCE` 解译成果，`影像编辑` 可上传/删除解译成果）。


---

## #173 全局 1–254 非连续样本分类库、自定义类别扩展与自托管 Nerd Fonts 图标集成

- **时间**：2026-12-25
- **议题**：支持全局预定义 `1~254` 非连续样本类别体系（供样本工程按需勾选或自定义扩展），并引入离线自托管 Nerd Fonts 图标体系美化与标识各类别
- **核心结论与变更**：
  1. **自托管 Nerd Fonts 符号字体（[NerdSymbols.woff](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/fonts/NerdSymbols.woff)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 使用 `pyftsubset` 提取 `U+E000-F8FF` 与 `U+F0000-FFFFD` 共 10,390 个 Nerd Fonts 符号字形封装为单文件内嵌资源 `/ui/fonts/NerdSymbols.woff`（1.1 MB，无需外网 CDN，跨客户端零方块渲染），通过 `unicode-range` 隔离保护正文字体度量。
  2. **全局 `1~254` 分段地物分类库与工程选类/自定义机制（[0030_global_sample_label_catalog.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0030_global_sample_label_catalog.sql)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 新建 `cc_sample_label_catalog` 表，按六大遥感专题号段（`10~179` 非连续预留空号）预置 42 类标准地物/目标及专属配色与 Nerd Font 图标，保留 `200~254` 为工程自定义扩展号段（`0` 为背景、`255` 为 `ignore_index`）；
     - 新增 `/api/v1/model/label-catalog` 查询与维护接口；前端在「新建/配置样本工程」、地图右侧「样本类型 → + 类别」及「全局样本分类库」弹窗中支持按专题勾选全局类别、可视化挑选 Nerd Font 图标、自定义任意未占用的 `1~254` 非连续编号，并在「导出训练包」弹窗中支持切换「保留全局类别 ID（附带 LUT 映射表）」与「自动紧凑重排为连续 `1..K`」。


---

## #174 样本类型浮动栏单行紧凑排版优化与选中责任格组合聚光取景高亮

- **时间**：2026-12-25
- **议题**：优化地图右侧样本类型浮动栏布局（去掉选中项左侧加粗边框、修复多字折行），并增强三维地球上当前选中责任格的视觉高亮辨识度
- **核心结论与变更**：
  1. **样本类型浮动栏单行排版（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 将冗余的「色块 + 彩色图标」合并为 `20×20` 同色系圆角图标徽标（`.ds-class-icon-badge`），加宽浮动栏至 `186px`，名称强制单行左对齐、`#ID` 右对齐，选中项采用均匀 `1px` 边框无左侧加粗内阴影。
  2. **选中责任格取景框高亮与左边框视口截断修复（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - **修复平移时责任格左侧边框被视口框提前裁掉的问题**：扩大宽屏横向视口裁剪余量（`×1.65`），并对责任格框线直接输出完整闭合五点 `LineString` 环，不做线段截断，确保四条边在任意平移位置始终完整闭合；
     - **随缩放自适应加粗外框 + 四角亮黄 L 型取景角标（不压暗外部底图）**：去掉外围暗幕遮罩，统一采用标准逆时针（`CCW`）矩形 `Polygon` 构建紧贴外沿的自适应亮青色加粗环带与四角 L 型取景角标，完全不遮挡格内外底图纹理；
     - **左侧列表/网格双视图联动定位**：地图点选责任格时自动滚动居中左侧对应条目（若被筛选条件隐藏则自动切回「全部」）并显示醒目「当前」标签。


---

## #175 全量 10,390 个 Nerd Fonts 图标语义检索与分类分页浏览器

- **时间**：2026-12-25
- **议题**：在样本类别配置面板中支持直接搜索、按字集分类浏览并点选全部 10,390 个内嵌 Nerd Fonts 字形，修复图标输入框的符号字体回显
- **核心结论与变更**：
  1. **内嵌全量图标语义字典（[nerd-glyphs.json](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/fonts/nerd-glyphs.json)）**：
     - 从原版字体提取全部 10,390 个 PUA 图标的真实语义名与码位（Material Design 6,880、Font Awesome 1,645、Codicons 438、Octicons 308、Weather 228、Dev/Seti 891），按需异步加载缓存。
  2. **全量图标检索与分页选择器（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 为 `#inp-sp-lc-icon` 挂载 `CanglingNerdSymbols` 首选符号字体解决文本输入框方框 `☒` 问题，并实时回显当前字形的语义名与码位（如 `md-grid · U+F02C1`）；
     - 新增「更多图标 (10,390) ▾」展开栏，支持**中文语义词（如“卫星/雷达/树/船/光伏/桥”）、英文词根（如 `satellite` / `solar`）及 16 进制码位**毫秒级检索、7 大图标字集标签筛选与每页 140 个无卡顿分页点选。


---

## #176 新增管理员专属「系统日志」菜单、五大模块分级采集与服务端分页检索

- **时间**：2026-12-25
- **议题**：在顶部系统设置菜单中新增仅管理员可见的「系统日志」功能，支持按模块区分与分页浏览系统重要日志
- **核心结论与变更**：
  1. **数据库表与存量重要事件回填（[0031_system_audit_logs.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0031_system_audit_logs.sql)）**：
     - 新建 `cc_system_logs` 表（严格遵循 `cc_` / `idx_cc_` 命名规范），将系统重要事件划分为五大模块：`auth`（认证与账号）、`ingest`（数据入库）、`dataset`（影像数据集）、`sample`（样本工程）、`system`（系统与运维），以及三个级别（`INFO` / `WARN` / `ERROR`），并在首次迁移时自动回填存量入库任务、数据集/样本工程关键里程碑与账号初始化记录。
  2. **全链路重要事件埋点与管理员分页接口（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - 在仓储层统一收敛入库任务终态（`COMPLETED` / `FAILED` / `NEEDS_REVIEW` / `REJECTED`）与数据集/样本网格关键动作（过滤高频单图斑点击噪音），并在认证登录/登出/失败拦截、用户与令牌管理、样本工程与全局分类库维护、训练包导出、系统参数与缓存运维接口补齐异步非阻塞审计写入；
     - 新增管理员专属接口 `GET /api/v1/admin/system-logs`（校验 `verify_machine_or_admin`），支持按 `module`、`level`、`q`（摘要/操作人/动作/目标检索）及 `page` / `page_size` 服务端分页，同时返回各模块实时计数。
  3. **前端管理员「系统日志」菜单与对话框（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在右上角设置菜单新增 `#btn-system-logs`（`系统日志`，与 `系统参数`、`用户管理` 同级，仅管理员登录后显示）；
     - 弹窗顶部提供模块切换标签栏（`全部` / `认证与账号` / `数据入库` / `影像数据集` / `样本工程` / `系统与运维`，附带数量角标）、级别筛选（`全部级别` / `信息` / `告警` / `错误`）与关键词搜索，中部表格展示时间、模块标签、级别、操作动作、执行人、重要摘要及可展开的 JSON 详情，底部提供标准分页导航。


---

## #177 部署 `v0.2.5` 至 `10.0.0.150` 并接入 GitHub HMAC-SHA256 Webhook 自动同步部署

- **时间**：2026-12-25
- **议题**：将 `cangling-catalog` `v0.2.5` 上线至 `10.0.0.150`（`https://catalog.cangling.cn`），并建设基于 `X-Hub-Signature-256` 验签的 Webhook 自动同步部署机制
- **核心结论与变更**：
  1. **`10.0.0.150` 上线 `v0.2.5`**：拉取 Harbor 镜像 `cangling-catalog:0.2.5`，自动完成 `0022`~`0031` 数据库迁移并校验公网 `https://catalog.cangling.cn/health` 健康就绪。
  2. **新增 HMAC-SHA256 验签部署守护服务（[catalog_deploy_webhook.py](file:///zjs/satway/dev/cangling-catalog/deploy/webhook/catalog_deploy_webhook.py)、[cangling-catalog-webhook.service](file:///zjs/satway/dev/cangling-catalog/deploy/webhook/cangling-catalog-webhook.service)、[nginx.conf](file:///zjs/satway/dev/cangling-catalog/deploy/nginx.conf)）**：
     - 在 `10.0.0.150` 部署 `cangling-catalog-webhook.service`（监听宿主机 `9605` 端口，前置 Nginx 暴露 `https://catalog.cangling.cn/_deploy/webhook`），强制校验 `/etc/cangling-catalog-webhook/webhook.secret` 的 `X-Hub-Signature-256` 签名；
     - 接收 GitHub `release`（`published`/`released`）与 `push`（`refs/tags/vX.Y.Z`）事件，单线程队列串行执行防降级校验、Harbor 镜像拉取重试（最多等待 3 分钟兼容并发推送）、幂等 Digest 比对、原子更新 `/data/cangling-stack/.env`、滚动重建 `cangling-catalog` 与 `/health` 版本核验，并落盘部署审计日志 `/var/log/cangling-catalog-webhook/deployments.jsonl`；
     - 同步升级 [release.sh](file:///zjs/satway/dev/cangling-catalog/release.sh)，一键串联测试编译、Harbor 镜像推送、Git 打标推送与 GitHub Release 创建，闭环触发 `10.0.0.150` 自动升级。


---

## #178 卷帘滑块 `2/3` 位置与下方标签组、点选添加责任格尺寸下拉框、以及变化检测双时相 T1/T2 独立与同步色调调节

- **时间**：2026-12-26
- **议题**：
  1. 垂直/水平卷帘对比时，将滑块放在竖线从上到下 `2/3` 处，影像 Tip 与切换按钮置于滑块正下方；
  2. 「点选加格」前面增加责任格大小下拉框，按所选尺寸点击添加责任格；
  3. 解决变化检测样本标注时仅能调整上层 T2 显示模式而无法调整下层 T1、跨期哨兵影像自适应分位数色调不一致难以判读的问题。
- **核心结论与变更**：
  1. **卷帘滑块 `2/3` 布局与滑块下方标签/切换聚合（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 左右水平拖动时，滑块定位在竖线 `top: 66.67%`（从上到下 `2/3` 处），将左右影像 Tip 与互换按钮紧凑排列于滑块正下方（`calc(66.67% + 24px)`），彻底避开顶部浮动样本工具栏；上下垂直拖动时同样将上下影像 Tip（`▲` / `▼`）与互换按钮置于滑块正下方（贴近画布底边时自动上翻防裁切）。
  2. **点选加格前置尺寸下拉框（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - 在「点选加格」按钮左侧新增 `#sel-sp-pick-grid-size`（`512 px` / `1024 px` / `2048 px` / `4096 px` / `8192 px` / `四叉树`），实时回显对应地面跨度，点击地图时直接按所选规格激活责任格；后端 `mode == "point"` 放开全体具备样本编辑权限成员按所选尺寸生成责任格，并在与异构规格责任格空间重叠时给出明确冲突提示。
  3. **变化检测 T1/T2 同步与分层独立色彩/亮度调节（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 修复切换顶部「色彩模式」「亮度增强」「去云融合」时未联动刷新底层 `syncEarthBaseLayers()`（前期 T1）的缺陷；
     - 顶部工具栏在变化检测模式下自动出现 **`[T1+T2] [上层 T2] [下层 T1]`** 分段目标选择器：既支持一键同步统一两期色彩/亮度，也支持分别单独微调上层 T2 或下层 T1（含新增固定色阶提亮 `+25%` / `+50%`、压暗去雾 `-20%` 等预设），并对跨期 Sentinel-2 变化检测默认锁定 `哨兵标准色阶 (s2)` 消除单景分位数自适应色偏。


---

## #179 全局下拉框左右对称 Padding 优化与样本工程采区改为带搜索分页的数据集选择对话框

- **时间**：2026-12-26
- **议题**：
  1. 修复全局 `<select>` 下拉框右侧原生箭头过于贴边、左右 Padding 不对称的问题；
  2. 样本工程挂载影像底图采区（单数据集及双时相 T1/T2 配对）在海量数据集场景下不宜使用 `<select>` 平铺，改为复用「打开数据集」那种带搜索、范围筛选与分页的对话框进行选择。
- **核心结论与变更**：
  1. **全局 `<select>` 双主题矢量箭头与对称边距（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：统一启用 `appearance: none` 与深/浅主题自适应 `--select-chevron`，标准下拉框左右边距严格对称（左侧 `10px`、右侧箭头距边框 `10px`），紧凑型工具栏下拉框统一 `7px~8px` 对称内边距。
  2. **复用带搜索与分页的 `#modal-dataset-picker` 选择采区数据集（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 为 `#modal-dataset-picker` 扩展选择回调模式 `openDatasetPickerForSelection`（自动提升 `z-index: 76` 叠于样本工程弹窗之上，隐藏编辑/删除干扰按钮，高亮标记「当前已选」并支持名称/编码/用途/用户检索与分页）；
     - 将样本工程采区行（`.sp-source-row`）中的 T1 / T2 `<select>` 替换为 `.sp-ds-picker-btn` 触发按钮，点击「+ 添加采区」时直接弹出搜索选择对话框（取消未选时自动清理空行）。


---

## #180 样本浮动工具栏新增「AI 自动提取」按钮（可插拔 GPU 模型侧车 + 纯 Rust 多光谱/双时相兜底）

- **时间**：2026-12-26
- **议题**：在样本工具栏添加 AI 按钮，对当前选中的责任格自动执行地物/目标/变化提取并返回结果直接落图编辑
- **核心结论与变更**：
  1. **解耦双层推理架构（[06-dataset-samples-and-inference-assets.md](file:///zjs/satway/dev/cangling-catalog/design/06-dataset-samples-and-inference-assets.md)、[ai_extract_service.py](file:///zjs/satway/dev/cangling-catalog/scripts/ai_model_demo/ai_extract_service.py)）**：
     - 优先通过 `CATALOG_AI_EXTRACT_URL`（默认 `http://127.0.0.1:7609`）调用外部 Python/GPU 推理服务（常驻缓存 `SAM 2.1 Base`、`FTW v3.1` 4 波段耕地模型、`YOLO11m-OBB` 旋转框检测与双时相辐射归一化变化检测）；
     - 当外部 GPU 服务未部署或离线时，自动无缝切换至 `catalog-tile` 内置纯 Rust 多光谱/双时相提取器（零 `unsafe` 连通域轮廓追踪 + Douglas-Peucker 抽稀 + PCA 旋转外接框），确保纯 Rust 容器环境（如 `10.0.0.150`）同样开箱可用。
  2. **接口与拓扑安全（`POST /api/v1/model/datasets/{code_or_id}/grid/cells/{cell_id}/ai-extract`）**：
     - 裁剪至所选责任格 `core_bbox`，默认通过 PostGIS `ST_Difference` 自动避让格内已有手工图斑并执行两两去重、`ST_MakeValid` 与 `::geography` 真实面积入库，写入 `properties.ai_extracted = true`。
  3. **前端一键提取与右键参数配置（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 样本浮动工具栏新增 **`AI`** 星芒按钮（快捷键 `A`）：左键单击立即对当前选中责任格执行自动提取并赋予右侧当前选中的样本类别，提取期间按钮显示加载动画，结果实时渲染落图并压入单步 `Ctrl+Z` 批量撤销栈；右键点击（或点击 HUD `AI 设置`）可切换具体模型、灵敏度及追加/覆盖模式。


---

## #181 样本浮动工具栏新增纯前端「魔术棒」相邻同色像素自动提取与实时容差预览工具

- **时间**：2026-12-26
- **议题**：在样本工具栏添加魔术棒按钮，采用纯前端离屏瓦片 Canvas Flood-Fill 将点击位置的相邻同色连通像素自动提取为矢量多边形样本
- **核心结论与变更**：
  1. **离屏同源瓦片 Canvas 缓存与双时相图层感知（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 直接复用浏览器已加载的同源 XYZ 影像瓦片 `/tiles/dataset/{code}/{z}/{x}/{y}.webp`（携带当前波段、拉伸、去云样式，并在变化检测卷帘/闪现模式下自动识别点击屏幕坐标可见的 `T1` 或 `T2` 图层）拼绘到离屏 `<canvas>`，彻底避免 WebGL `readPixels` 受地图矢量边框、责任格高亮线与 3D 透视畸变干扰，且无需新增后端 GDAL 接口。
  2. **前端 `TypedArray` 双准则泛洪生长 + 60FPS 拖拽容差实时预览**：
     - 在浏览器侧以 `Float32Array` / `Uint8Array` 执行 `3×3` 种子邻域鲁棒均值、全局感知色差 + 局部梯度步长双准则 4 邻域泛洪、微小孔洞填补、形态学闭运算、无自相交边界环追踪与反墨卡托 `EPSG:4326` 坐标抽稀（单帧 `2~5 ms`）；
     - 样本工具栏绘制组新增 **魔术棒** 按钮（`data-sample-tool="magic-wand"`，快捷键 `W`），既支持**左键单击即提**，也支持**按住左键左右拖拽实时增减容差并在地图 60FPS 动态预览连通轮廓**（同时提供 HUD `容差` 输入框与 `Alt + 滚轮` 快捷微调），松手后复用 `POST .../samples` 入库，完整兼容防重叠裁边、重叠自动分割与 `Ctrl+Z` 一键撤销。


---

## #182 样本浮动工具栏新增「拉框选择」批量对象框选按钮

- **时间**：2026-12-26
- **议题**：在样本工具栏添加拉框选择目标按钮，支持拖拽框选多个已标注/AI 提取的样本对象以执行批量删除、合并或统一修改类别
- **核心结论与变更**：
  1. **工具栏入口与青色选框视觉反馈（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 在「浏览与点选」指针按钮右侧紧邻新增 **拉框选择** 按钮（`data-sample-tool="box-select"`，快捷键 `X`，覆盖分割、目标检测与变化检测三大矢量范式），拖拽时显示青色虚线半透明选框（`.is-box-select-rect`）。
  2. **精确多边形-矩形相交测试与组合键（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 实现多边形环与选框的精确几何相交判定（拒绝仅 AABB 包络框重叠导致的斜向误选）：默认拖拽**相交即选**，按住 `Alt + 拖拽` 为**严格全包含**，按住 `Shift + 拖拽/单击` 为**追加多选**，原地单击空白处清空选择、右键拖拽平滑平移地图；框选结果即时联动批量删除（`Delete`）、右侧样本类型栏批量改类、合并（`G`）与 Break 分割（`B`）。


---

## #183 责任格列表按最近修改时间（操作时间）倒序排列

- **时间**：2026-12-26
- **议题**：责任格列表（含列表视图与宫格视图）统一按照最近修改时间 / 实际标注操作时间倒序排列，使刚点选加格、分配、打卡/审核或正在格内绘制/修改/删除/AI提取样本的责任格自动置顶
- **核心结论与变更**：
  1. **后端复合最后操作时间与写操作自动触达（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - `list_dataset_grid_cells_scoped` 与 `get_dataset_grid_cell_scoped` 通过单次 `LEFT JOIN LATERAL` 同时聚合 `annotation_count` 与格内相交样本最新修改时间 `MAX(s.updated_at)`，以 `GREATEST(gc.updated_at, COALESCE(ss.latest_sample_at, gc.updated_at))` 作为责任格综合最近操作时间并按 `DESC` 倒序返回；
     - 新增 `touch_dataset_grid_cell_updated_at` 并在 `ensure_grid_cell_editable_if_specified`（覆盖新增、修改顶点、删除、一刀切分、挖洞、Break、合并、批量改类及 AI 提取等全部写操作）通过校验后自动刷新 `cc_dataset_grid_cells.updated_at = NOW()`，确保即便删除格内最后一条样本也能准确记录最新操作时刻（纯点击切换浏览责任格不改写时间戳，避免列表浏览跳动）。
  2. **前端乐观时间戳同步与悬停提示（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `renderDatasetGridPanel` 对筛选后的责任格按 `updated_at || created_at` 严格倒序排列（同时间戳按 `cell_code` 稳定兜底），并在本地增删改样本、拖拽修点、直角化及批量改类成功后即时刷新当前格 `updated_at` 并置顶展示，悬停提示同步显示最近操作时间。


---

## #184 三维地球底图新增微软必应地图、Google 地图与天地图公开瓦片一键配置预设

- **时间**：2026-12-26
- **议题**：在三维地球底图源配置面板中添加免费公开的微软地图（Bing Maps）、Google 地图与天地图（国家地理信息公共服务平台）瓦片链接预设与协议适配
- **核心结论与变更**：
  1. **支持微软必应 QuadKey（`{q}` / `{quadkey}`）及多子域并发分流（[data-worker.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/data-worker.js)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 针对微软必应 VirtualEarth 公开卫星/混合瓦片采用四叉树编码 `{q}` 的协议特性，`app.js` 在向地球 WASM 传递 `customUrl` 时自动桥接 `{z}/{x}/{y}` 坐标参数，由 `data-worker.js` 在请求前实时换算为标准 QuadKey 并自动轮询 `ecn.t0..t3.tiles.virtualearth.net` 子域（同时对 Google `mt0..mt3` 与天地图 `t0..t7` 自动多子域分流）。
  2. **四类主流公开底图一键切换与天地图个人浏览器端 `tk` 本地持久化（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 底图弹出面板预设区扩充为分组标签芯片：**微软卫星 / 微软混合**、**Google 影像 / Google 混合 / Google 地形**、**天地图影像 / 天地图矢量 / 天地图地形**（统一采用无加密偏移的球面墨卡托 `_w` 坐标系以与卫星 COG 严格套合）以及 **ArcGIS 影像 / ArcGIS 地形**；
     - 免 Key 预设点击即一键应用生效；遵循 `AGENTS.md` §4 不在代码仓库硬编码密钥的原则，天地图预设提供专属 `天地图 Key (tk)` 本地持久化输入框（一次粘贴保存至浏览器 `localStorage` 后即可在天地图影像/矢量/地形间一键切换）。


---

## #185 行政区划升级为 PostGIS 原生同库存储与 `ST_Subdivide` 空间切分检索加速

- **时间**：2026-12-26
- **议题**：对比 `admin.sqlite` 与 `PostGIS` 的检索及空间求交性能，推进将行政区划主引擎迁移至 PostGIS（`cc_admin_regions` + `cc_admin_region_subdivided`），提供多源导入能力并同步启用本地与线上环境
- **核心结论与变更**：
  1. **PostGIS 双表结构与双 GIN 倒排索引（[0032_postgis_admin_regions.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0032_postgis_admin_regions.sql)、[02-metadata-schema-and-storage.md](file:///zjs/satway/dev/cangling-catalog/design/02-metadata-schema-and-storage.md)）**：
     - 新增 `cc_admin_regions`（存储国/省/市/县/乡/村多级区划、`EPSG:4326` `MultiPolygon` 边界、`::geography` 椭球面积 `area_km2`、中文 1-gram/2-gram 词元数组 `search_grams` 与全文检索列 `search_text`）及 `cc_admin_region_subdivided`（存储 `ST_Subdivide(geom, 256)` 预切分的 `<=256` 顶点小多边形网格与 `GiST` 索引）；
     - 结合 `GIN (search_grams)`、`GIN (search_text gin_trgm_ops)` 与“优先检索 `admin_level <= 8`、按需下探村社级”分级策略，将 52 万级中文区划模糊联想耗时压缩至毫秒级。
  2. **同库零拷贝求交加速与多源导入工具（[admin_regions.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/admin_regions.rs)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `AdminRegionService` 升级为 `postgis` 优先 → `cangling-map` 次选 → `local-sqlite` 兜底；
     - `CatalogSearchFilter` 新增 `admin_region_id`，`search_items` 与 `online-discover` 直接同库关联 `cc_admin_region_subdivided` 执行 `GiST` 空间过滤并按相交小切片汇总 `::geography` 椭球交集覆盖率，免去前后端传输与重复解析数 MB 省市大几何；
     - 新增 `cangling-catalog import-admin-regions` CLI 子命令（支持 `--sqlite` 与 `--geojson`/`.jsonl` 多源权威矢量导入）及管理员远程批量同步接口（`/api/v1/admin/regions/import-batch`、`/rebuild-subdivided`），使容器化无状态生产环境（`catalog.cangling.cn`）无需挂载外部 SQLite 文件即可拥有完整五级行政区划检索能力。
  3. **公开 SAR 卫星（Planetary Computer `sentinel-1-rtc` 与 Capella 亚米级 GEC）在线拉取与对数分贝量化适配（[remote_pull.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/remote_pull.rs)、[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)）**：
     - 内置 Planetary Computer 公开数据源新增 `sentinel-1-rtc` 集合与 Azure Blob Storage 匿名 SAS 自动签名（`maybe_sign_planetary_computer_url`），并将远端 `Float32` 线性雷达后向散射系数 $\gamma^0$ 自动按 `[-35 dB, +5 dB] -> [1, 65535]` 对数分贝量化归档（`0` 为透明 NoData），同时补齐本地扫描/预处理流水线对 `SENTINEL-1`、`CAPELLA`、`ICEYE`、`PIESAT`、`GF03` 等 SAR 平台的传感器类型自动识别与云量置空。


---

## #186 数据入库「已入库」影像列表新增多选框与批量加入数据集功能

- **时间**：2026-12-26
- **议题**：为数据入库面板中「已入库」影像列表添加选择勾选框（Checkbox），对齐影像检索列表提供全选/取消全选及批量加入到数据集（追加至已有数据集或新建数据集）功能
- **核心结论与变更**：
  1. **前端「已入库」勾选框与批量操作栏（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在「数据入库 → 任务队列 → 已入库」列表上方新增 `#ingest-batch-bar` 批量操作栏（含已选/可选景数提示、**全选当前已入库影像**、**取消全选**及**加入数据集 (`N`)** 按钮），并在每条有效已入库记录右侧新增 `.chk-select-ingest-scene` 勾选框（独立点击不触发地图跳转定位，独立维护 `state.ingestSelectedIds` 避免与检索页历史勾选互相串扰）；
     - 复用统一的 `modal-dataset` 对话框，支持将勾选的已入库高清影像一键**追加至已有个人/协作数据集**或**直接创建新数据集**，提交成功后自动清空入库页临时勾选并跳转激活目标数据集镶嵌视图。
  2. **后端已入库任务关联有效性保护（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)）**：
     - `list_recent_ingest_jobs_filtered` 通过 `EXISTS (SELECT 1 FROM cc_imagery_items ...)` 自动过滤对应编目影像已被删除的历史孤立 `COMPLETED` 任务记录，确保「已入库」列表展示与勾选加入数据集的所有影像 ID 均真实有效。


---

## #187 原生支持静态 STAC 目录（`catalog.json` / `collection.json`）并发同步与 Capella Open Data `GEO` 亚米级 SAR 批量接入

- **时间**：2026-12-26
- **议题**：支持在系统内直接检索与一键拉取 Capella Open Data 全球公开亚米级（`0.25m ~ 0.5m`）X 波段 SAR 影像
- **核心结论与变更**：
  1. **后端静态 STAC 目录并发抓取与 Capella 元数据归一化（[stac_sync.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/stac_sync.rs)）**：
     - `sync_external_stac_search` 自动识别以 `/catalog.json` 或 `/collection.json` 结尾的 S3 静态 STAC 目录（通过 `collections` 关键字过滤子集合并并发抓取 Item JSON，全程经过 `validate_stac_search_url` SSRF 校验）；
     - 针对 Capella Open Data 自动优选经地形与大地水准面精校正的 **`_GEO_`** 产品（过滤未做地形精校正的 `_GEC_` 与斜距复数 `_SLC_`），自动从 `sar:pixel_spacing_range` / `sar:pixel_spacing_azimuth` 提取亚米级真实分辨率（`0.25m ~ 0.5m`），收录大写 `HH` / `VV` 原图 GeoTIFF 与 `_thumb.png` 快视图链接并自动归一化至 `s3.us-west-2.amazonaws.com` 区域端点。
  2. **前端「卫星目录同步」新增 Capella 快捷预设与批量入库（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在「数据入库 → 卫星目录同步」快捷数据源栏新增 **Capella Open Data（港口/城市/基建专题）** 与 **Capella Open Data（亚洲与全球城市）** 一键填入芯片，并将两批共约 200 景 `_GEO_` 亚米级 SAR 编目同步至本地库，支持在「影像检索」按地图框选、`CAPELLA` 星座过滤、浏览贴地快视图及一键窗口/整景拉取归档。


---

## #188 单波段 SAR 卫星影像专属对数分贝（Log-dB）动态范围拉伸与感知均匀伪彩色表渲染

- **时间**：2026-12-27
- **议题**：为单波段 SAR 影像（如 Capella 16-bit 线性振幅 `_GEO_` 与 Sentinel-1 16-bit 分贝量化 `RTC`）提供专属的非线性暗部增强拉伸与科学伪彩色表实时瓦片渲染
- **核心结论与变更**：
  1. **后端瓦片引擎 SAR 自适应对数拉伸与单波段伪彩色映射（[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-tile/src/lib.rs)）**：
     - 在 `StretchMode` 中新增 `SarLogDb`（`stretch=sar`，陆地/建筑均衡对数拉伸）、`SarTarget`（`stretch=sar_target`，海面舰船/机场飞机强散射目标高反差抑制杂波）与 `SarWater`（`stretch=sar_water`，水体岸线/洪涝低回波增强）；
     - 自动依据整景有效像元偏态比 `(P50 - P1) / (P99.5 - P1)` 识别**线性振幅/功率数据**（如 Capella 16-bit 偏态比 `< 0.25`，先执行自然对数/分贝空间映射再按分位数与伽马归一化，并在 `Default` 默认模式下对单波段重度右偏线性 SAR 自动启用对数自适应拉伸、跳过光学薄云高光截断）与**已分贝量化数据**（如 Sentinel-1 RTC），实现跨传感器零过曝、暗部道路岸线纹理清晰；
     - 在 `BandSelection` 中新增 `SingleBandColormap`（`bands=sar_gray[:b] | sar_inferno[:b] | sar_cividis[:b] | sar_water[:b]`），内置 **雷达高对比灰度（S 曲线微反差）**、**`Inferno` 目标热力色带**、**`Cividis` 蓝黄感知均匀科学色带** 与 **水体青蓝反相色带**，无缝兼容单景瓦片、数据集镶嵌、双时相卷帘独立调色及 `cangling-tile` 样式签名缓存。
  2. **地图顶部 HUD 色彩模式与亮度增强分组扩展（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在顶部工具栏「色彩模式」与「亮度增强」下拉框中采用光学多光谱 / SAR 雷达单波段分组呈现，一键切换 4 种 SAR 单波段色表与 3 种 SAR 专属动态范围增强模式。


---

## #189 倾斜轨道栅格入库自动剔除 `NoData` 透明空白三角区、提取紧致有效覆盖多边形与存量景框修复

- **时间**：2026-12-27
- **议题**：解决极轨卫星倾斜条带（如 Sentinel-1 RTC、Capella GEO、Landsat WRS-2、Sentinel-2 半幅切片）转码为正北 GeoTIFF/COG 后，景框（`footprint_geojson`）显示为包含四周 `NoData` 空白三角角的外围大矩形、与实际倾斜影像不贴合的问题
- **核心结论与变更**：
  1. **原生投影空间有效像元紧致凸包提取（[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/lib.rs)、[gf_preproc.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-ingest/src/gf_preproc.rs)）**：
     - 新增 `extract_valid_dataset_footprint`：在 `<= 512 × 512` 下采样网格上联合颜色波段 `NoData` / 零值填充（自动绕过 Sentinel-2 `SCL` 云权重通道，确保条带内厚云不被误判为空白区）及显式透明 `AlphaBand` 构建有效像元掩膜；
     - 当有效像元占比 `< 98.5%` 时，提取每行首尾有效像元外角点，在原生投影像素空间执行 **Monotone-Chain 二维凸包 + 闭环道格拉斯-普克（Douglas-Peucker）折点化简 + 边线加密重投影至 `EPSG:4326`**，并通过 `NormalizedFootprint` 完成反子午线切分与椭球真实面积计算；
     - 同时接入 `inspect_convert_cog_and_quicklook`（本地单文件/远程拉取直转管线）与 `finalize_gf_output_dir_to_bundle`（`cangling-data` `ortho_raster` 等预处理管线），在紧致边界收缩时同步按新 `bbox` 重新渲染 `quicklook.webp`。
  2. **存量 `LOCAL_ARCHIVE` 景框批量自愈子命令（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - 新增 `cangling-catalog repair-footprints` 运维子命令与 `CatalogRepository::update_item_footprint_and_bbox` 接口，一键扫描并修复存量已归档倾斜条带影像的 `footprint`、`bbox`、`area_km2` 与 `quicklook.webp`。


---

## #190 地图顶部 HUD 四项图层叠加复选框收纳为紧凑多选下拉菜单

- **时间**：2026-12-27
- **议题**：将地图顶部工具栏平铺的「拍摄范围框」「缩略预览图」「高清原图」「去云融合」4 个复选框收缩收纳至一个多选下拉框中，节省工具栏横向空间
- **核心结论与变更**：
  1. **前端多选图层下拉菜单（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 新增 `#hud-layers-dropdown`（「图层显示 `4/4` ▾」按钮 + `#hud-layers-popover` 悬浮多选面板），保留原 4 个复选框 ID 与联动逻辑不变，动态更新已开启项数量角标与悬浮提示，并支持连续勾选、点击外部/三维地球画布或按 `Esc` 自动收起。


---

## #191 三期递进引入遥感影像基础统计与定量探查能力（直方图交互调光 & 局部 DRA / 原生像元探针 & 成像几何罗盘 / 空间剖面线）

- **时间**：2026-12-27
- **议题**：按第一期 → 第二期 → 第三期节奏，系统性引入遥感影像基础统计分析与交互式定量探查能力
- **核心结论与变更**：
  1. **第一期（辐射直方图、三游标交互调光、局部视野 DRA 与 COG 结构体检）**：
     - `catalog-tile` 新增 `StretchMode::LogMinMax`（`stretch=logminmax:min,max[,gamma]`，支持对 SAR 线性振幅数据在对数空间自定义黑/白场与伽马）及 `compute_raster_analytics_stats`（256 桶线性/对数双域自适应直方图、`Min/Max/Mean/StdDev`、`P0.5/P2/P50/P98/P99.5` 分位数、有效像元占比、分块/压缩与金字塔层级探查）；
     - 整景统计结果自动缓存于既有 `cc_imagery_assets.extra_metadata["stats"]`（零新表），并支持 `?bbox=w,s,e,n` 实时局部视野统计（`/api/v1/items/{id}/stats` 与 `/api/v1/datasets/{code}/stats`）；
     - 单景详情与数据集详情面板接入高分屏 Canvas 直方图、`Min / Gamma / Max` 三手柄交互滑块及 **「局部视野拉伸 (DRA)」** 一键提亮。
  2. **第二期（原生 16-bit/Float32 像元探针与太阳/雷达成像几何微罗盘）**：
     - 新增 `/api/v1/items/{id}/probe` 与 `/api/v1/datasets/{code}/probe`（支持单景与多景/双时相穿透读取原生中心值、`3×3` 邻域均值、实时 `NDVI` / `NDWI` 与 SAR 后向散射分贝 `dB`）；
     - 地图顶部工具栏新增「像元探针」开关与悬浮光谱/后向散射卡片；单景详情面板新增 `56×56` 极坐标**成像几何罗盘**（直观标示光学太阳入射/阴影方向或 SAR 升降轨航向与侧视叠掩方向）。
  3. **第三期（空间剖面线定量断面采样与联动图表）**：
     - 新增 `POST /api/v1/items/{id}/transect` 与 `POST /api/v1/datasets/{code}/transect`，沿测地折线等距采样 `32~256` 个断面点；
     - 地图顶部工具栏新增「空间剖面线」工具，在三维地球点选起止点绘制青色测地断面线，底部弹出交互式剖面折线图（鼠标悬停图表实时在三维地球上同步高亮对应空间游标点）。


---

## #192 系统参数整合卫星目录同步与联网查询配置、补全区划数据库巡检与导航菜单样式统一

- **时间**：2026-12-27
- **议题**：在基础数据目录探测中补全 `admin.sql` / `admin.sqlite` 与 PostGIS 区划库状态巡检，将「卫星目录同步」与「联网查询/公开数据源配置」统一收口至「系统参数」对话框，并将系统参数左侧导航列表统一为顶部弹出菜单项样式
- **核心结论与变更**：
  1. **基础空间数据目录巡检补全行政区划库探测（`admin_regions.rs`、`main.rs`、`app.js`）**：`probe_base_data_inventory` 新增扫描基础数据根目录及 `admin/` 子目录下的 `admin.sql` / `admin.sqlite` 文件体积，同时联动展示同库 PostGIS `cc_admin_regions` 已入库区划条数与外部挂载备用库状态；`resolve_sqlite_candidate` 支持自动发现 `CANGLING_BASE_DATA_DIR` 下的 `admin.sqlite`。
  2. **卫星目录同步与联网查询配置统一收口至系统参数（`index.html`、`app.js`）**：将原「数据入库 -> 卫星目录同步」子标签与「卫星与接口 -> 公开数据源」子标签合并迁移至「系统参数 -> 目录同步与查询」面板；「系统信息」浮窗中的全局联网状态提供「去配置」一键直达入口。
  3. **系统参数左栏列表与顶部弹出菜单样式对齐（`styles.css`）**：统一使用零左右外间距（`padding: 6px 0`、项宽贴边通栏、`15×15` 描边图标 + 标题）与悬浮菜单层级修复（`header z-index: 46`），同时在 `/health` 与「系统信息」中展示空间数据库实例名称及 `PostgreSQL / PostGIS` 版本号。
  4. **对外服务协议与接口文档集中收口至系统参数（`index.html`、`styles.css`、`app.js`）**：在「系统参数」新增「对外服务与接口」面板，统一汇总鉴权约定、标准 STAC API v1.0 端点、MCP 智能体 Streamable HTTP 配置与 6 项内置 Tools、XYZ/镶嵌/MVT 动态瓦片模板及 AI 模型供数/定量分析 REST 接口文档，并将原顶栏「卫星与接口」精简为专注实时轨道预报的「卫星轨道」页签；同步完成全仓品牌文案向 `ImageBot` 的统一升级。


---

## #193 修复几何精度报告快视图溢出、统一侧栏分割线色阶并沉淀项目 AI UI 设计规范

- **时间**：2026-12-27
- **议题**：修复单页 HTML 几何精度报告中快视图溢出边框问题，对齐左侧工作栏右边框与顶栏下边框色阶，并将持续打磨沉淀的 UI/UX 规范正式写入项目 AI 协作准则
- **核心结论与变更**：
  1. **修复单页 HTML 几何精度报告预览框溢出（`gf_preproc.rs`、`main.rs`）**：新增 `normalize_accuracy_report_html_bytes`，将报告内 `.ql-mid` 升级为 `grid-template-columns: auto minmax(0, 1fr) auto` 并为 `.ql-frame` / `.ql-img` 补齐 `min-width: 0; overflow: hidden; width: 100%; object-fit: contain`，同时在归档入库与 `/api/v1/items/{id}/assets/accuracy_report_html` 在线读取两端生效（存量已归档报告无需重跑即可直接修复展示，并同步抬头为 `ImageBot Spatial Data Engine`）。
  2. **统一主结构边框色阶与界面细节收敛（`styles.css`、`index.html`、`app.js`）**：将 `aside.sidebar` 右边框由偏深的 `var(--line-hover)` 统一为与顶栏 `header` / `.map-hud-top` 一致的 `1px solid var(--line)`；移除检索面板冗余顶部标题与设置菜单「服务健康状态」项，「全局样本分类库」设为仅登录态可见，「行政疆界 / 经纬网格」并入「图层显示 (`4/6`)」下拉框，空间剖面线指标下拉框与按钮统一 `26px` 等高。
  3. **沉淀 AI 可继承的前端与空间交互设计规范（`design/07-ui-design-guidelines.md`、`AGENTS.md`）**：新建完整《WebUI 视觉体系与空间交互设计规范》并在 `AGENTS.md` 第 5 节写入强制前端设计红线，供后续任意 AI 模型无缝接力演进。


---

## #194 三维地球 HUD 品牌水印升级为 `ImageBot` 并输出多层 Logo 显隐控制 API

- **时间**：2026-12-27
- **议题**：将 `cangling-desktop` 三维球左上角 `CANGLING EARTH` 水印替换为 `ImageBot`，并输出 API 允许运行时显示或隐藏该 Logo，同步更新至 `cangling-catalog`
- **核心结论与变更**：
  1. **`cangling-desktop` 原生与 WASM 渲染层改造（`src/hud.rs`、`src/keeper_renderer.rs`、`src/keeper_bridge.rs`）**：将左上角 GPU 矢量字形水印由 `CANGLING EARTH` 更换为 `ImageBot`（及按键说明标题 `ImageBot · 按键说明`），新增 `Hud::set_logo_visible(bool)` / `Hud::is_logo_visible()`，在 `keeper_command` 中输出 `"set_logo_visible"` / `"get_logo_visible"` 及 `"layers"` 的 `logo` 字段，并通过 `#[wasm_bindgen]` 直接导出 `set_logo_visible(visible)` 与 `is_logo_visible()`。
  2. **`cangling-catalog` 桥接与 UI 图层开关同步（`web/earth/pkg/*`、`catalog-bridge.js`、`web/index.html`、`web/app.js`）**：同步最新编译的 `cangling_desktop_bg.wasm`，在 `catalogEarth`（别名 `imageBotEarth`）暴露 `setLogoVisible(visible)` / `isLogoVisible()` 并在顶层暴露 `window.imageBotSetEarthLogoVisible(visible)`，同时在顶栏「图层显示 (`5/7`)」下拉菜单新增「品牌水印」即时开关。


---

## #195 三维地球整球远景下新增仿 Google Earth 边缘大气散射光晕与随球自转周边高亮云图层

- **时间**：2026-12-27
- **议题**：在三维地球远景（能看到整个地球弧度时）添加仿 Google Earth 的地球周边高亮大气散射光晕与高层云带图层，同时保证拉近浏览卫星影像时不遮挡中心区域
- **核心结论与变更**：
  1. **WGS84 椭球解析大气边缘与高层云着色器（[atmosphere.rs](file:///zjs/satway/dev/cangling-desktop/src/atmosphere.rs)、[atmosphere.wgsl](file:///zjs/satway/dev/cangling-desktop/src/atmosphere.wgsl)）**：
     - 基于无精度抵消的单位椭球射线最近逼近向量 $\mathbf{o}_\perp = \mathbf{o} - (\mathbf{o}\cdot\hat{\mathbf{d}})\hat{\mathbf{d}}$，在球体外侧（$r_{\min} \ge 1$）绘制向太空深黑背景平滑指数衰减的冰蓝白—瑞利钴蓝大气日冕层，在球体周边内侧（$0.54 \le r_{\min} < 1$）叠加瑞利空气透视蓝雾与基于地球固连 ECEF 三维域扭曲 FBM（含赤道辐合带与中纬西风气旋切变）的高亮云带，并在 $r_{\min} = 1$ 地平线处实现 $C^\infty$ 连续无缝衔接，顺带彻底消除低层级瓦片网格边缘折线锯齿；
     - **中心留白与高度自适应淡出**：球面中心（$r_{\min} < 0.54$）直接 `discard` 保持卫片清晰通透；随相机高度自动平滑过渡（`> 2,100 km` 整球视角完全显现，`320 km ~ 2,100 km` 平滑渐隐，`< 320 km` 完全关闭且跳过 Draw Call 零 GPU 开销），并自动适配 sRGB 与 WebGL2 线性帧缓冲色阶。
  2. **显隐 API 与顶栏「图层显示 → 大气云层」开关（`keeper_renderer.rs`、`keeper_bridge.rs`、`catalog-bridge.js`、`index.html`、`app.js`）**：输出 WASM `set_atmosphere_visible(bool)` / `catalogEarth.setAtmosphereVisible(bool)`，并在顶栏「图层显示 (`6/8`) ▾」下拉菜单新增默认勾选的「大气云层」开关。


---

## #196 移除服务端目录手动扫描，替换为带实时分片进度的影像/压缩包上传面板，并新增 `IMAGEBOT` 自有校准影像缺省平台与传感器归类

- **时间**：2026-12-27
- **议题**：移除数据入库面板中的服务端路径「手动扫描」，提供支持大文件分片进度提示的浏览器影像与整景压缩包上传功能（上传完毕后直通入库流水线）；为无伴随元数据的已几何校准 GeoTIFF 定义平台自有缺省卫星与传感器类型直通入库
- **核心结论与变更**：
  1. **平台自有缺省星座字典与智能载荷判别（`migrations/0033_seed_imagebot_custom_constellation.sql`、`crates/catalog-ingest/src/lib.rs`、`gf_preproc.rs`）**：
     - 新增迁移 `0033` 在 `cc_constellations` 中注册 `IMAGEBOT`（「ImageBot 自有校准影像」），不写入 `cc_satellites` 以保持实时轨道列表纯净；
     - 新增 `resolve_default_platform_and_sensor` 与文件名日期提取：当上传的 GeoTIFF 具备合法 CRS + GeoTransform 但无伴随元数据且不匹配已知卫星前缀时，自动按波段语义归类为 `IMAGEBOT` 系列下的 **`IB-ORTHO`（`OPTICAL`）**、**`IB-SAR`（`SAR`）** 或 **`IB-HSI`（`HYPERSPECTRAL`）**，免人工审核直通 COG 标准化入库。
  2. **分片流式上传接口增强与前端「影像上传」页签（`crates/catalog-server/src/main.rs`、`index.html`、`styles.css`、`app.js`）**：
     - `/api/v1/ingest/sessions/{job_id}` 新增 `DELETE` 取消清理、`?async=1` 上传完成即异步移交后台流水线（`< 50ms` 返回 `202 ACCEPTED`）、服务端落盘 SHA-256 二次幂等去重，以及通用 `.zip`（含多波段 `.SAFE.zip`、RPC 景与单景校准 GeoTIFF `.zip`）自动解包预检；
     - 前端移除「手动扫描」，新增「影像上传」子页签：支持拖拽/多选 `.tif/.tiff/.jp2/.tar.gz/.tgz/.zip`、`8 MiB` 分片 XHR 实时字节速率与剩余时间进度条、中途取消、上传完成自动进入流水线并联动追踪入库进度与一键「定位查看」。


---

## #197 地图顶栏自定义下拉组件统一与数据集视图地图底部透明影像时间轴

- **时间**：2026-12-27
- **议题**：统一地图 HUD 顶栏「图层显示」「色彩模式」「亮度增强」下拉控件的白底输入框色阶与激活样式，将原生下拉框升级为自定义贴边分组弹出菜单；在数据集视图地图底部新增高通透影像时间轴标明当前数据集影像时间范围
- **核心结论与变更**：
  1. **地图 HUD 自定义下拉菜单统一（`index.html`、`styles.css`、`app.js`）**：
     - 「图层显示」「色彩模式」「亮度增强」触发器统一使用 `var(--bg-input)` 底色与 `26px` 等高几何，点击/展开态统一使用 `border-color: var(--accent-emphasis); box-shadow: 0 0 0 3px var(--bg-active)`；
     - 「色彩模式」与「亮度增强」由原生 `<select>` 升级为自定义贴边弹出菜单（零水平外边距、加深高对比度分组标题、当前项勾选标识，并与双时相 `T1/T2` 切换、SAR 波段自动色阶联动及直方图交互调光动态项双向实时同步）。
  2. **数据集视图地图底部透明影像时间轴（`#dataset-timeline-bar`）**：
     - 在数据集视图下，于地图底部「左下角经纬度定位框右侧 ↔ 右下角三维地球比例尺左侧」区间渲染轻量半透明无模糊时间轴（通过 `ResizeObserver` 与三维球 `NavLayout` 比例尺公式自适应对齐，并将左侧 `#dataset-inspector-card` 底边抬高至 `bottom: 76px` 留出空间）；
     - 自动提取并展示当前数据集起止采集时间、时间跨度、景数统计、比例刻度与各景时间节点（同刻多景自动聚合轮换），支持悬停查看单景元数据及点击定位预览单景。


---

## #198 移除地球缺省模式点击自动查景弹窗并新增 ImageBot Earth WASM 流式体积与进度指示

- **时间**：2026-12-27
- **议题**：修复三维地球在缺省浏览模式下点击球面会触发单景影像查询并弹出右侧影像详情面板的问题；为首次加载 `12.73 MB` `ImageBot Earth` WebAssembly 核心引擎提供实时字节进度条与文件大小/网速指示
- **核心结论与变更**：
  1. **三维地球缺省模式无干扰交互收敛（`app.js`）**：
     - 移除页面启动时在「数据入库」默认页签静默执行的 `runSearch({ isInitialLoad: true })` 全视野预检索，并将后台入库/拉取完成的 `refreshSearchIfActive()` 约束为仅在「影像检索」激活且已执行过检索时刷新；
     - 在缺省地球浏览模式（未开启像元探针、空间剖面线、区域框选或样本工具）下，点击地球仅收起浮层下拉菜单，不再自动请求 `/api/v1/items/{id}` 或弹出 `#inspector-card`（单景信息面板仅在点击左侧检索结果、任务行、数据集影像项或底部时间轴节点时显式打开，关闭面板时同步清理球面单景叠加层）。
  2. **ImageBot Earth WASM 流式加载进度条与体积/网速指示（`earth/index.html`、`catalog-bridge.js`、`main.rs`、`deploy/nginx.conf`）**：
     - 基于 `ReadableStream` 包装 `Response` 直通 `WebAssembly.instantiateStreaming`（零额外内存拷贝、边下载边流式编译），在同步深/浅主题底色的加载卡片中实时显示进度条、百分比、已下载/总大小（`xx.xx / 12.73 MB`）、传输速率（`MB/s`）与本地缓存命中状态；
     - 服务端静态资源响应新增 `X-Uncompressed-Length` 标头，并在 `deploy/nginx.conf` 中开启 `application/wasm` Gzip 压缩（公网首次传输由 `12.73 MB` 降至约 `4.2 MB`，且流式进度条在反代分块压缩下仍能精确显示 `100%` 字节进度）。


---

## #199 遥感 AI 模型训练模块、共享样本集授权体系与独立算力项目 `ib-modules` 架构设计

- **时间**：2026-12-27
- **议题**：规划并设计「模型训练」主模块：明确主流遥感模型分类与选型，新建 `ib-modules` 独立模型与 Docker 容器项目，将样本工程导出升级为带服务器共享存储地址与授权控制的「样本集（Sample Set）」，设计独立训练容器与 `cangling-catalog` 的通信机制及训练成果发布为新 AI 模型的完整闭环
- **核心结论与设计方案**（详见 [`design/08-model-training-and-ib-modules.md`](./08-model-training-and-ib-modules.md)）：
  1. **主流遥感模型 4+1 分类与选型**：对齐平台四大任务建立标准模型矩阵——**地物语义/地块分割**（`SegFormer-B2/B4`、`UNet++-ConvNeXt` 双头防粘连、`UPerNet-Swin` / `Prithvi-EO2`）、**旋转/水平目标检测**（`YOLO11-OBB`、`YOLO11-HBB`、`Oriented R-CNN`、`Rotated-RTMDet`）、**双时相变化检测**（`BIT`、`ChangeFormer`、`SNUNet-CD`）、**场景分类**（`ConvNeXt-V2`、`Swin-V2`、`RemoteCLIP`），并内置 `SAM 2.1 / FTW` 零样本基座。
  2. **独立项目 `ib-modules` 与统一 Docker 镜像**：新建 `/zjs/satway/dev/ib-modules`（镜像 `harbor.cangling.cn:22002/cangling/ib-modules`），单一镜像通过命令切换 `worker`（独立子进程训练与全图批量解译）、`serve`（热加载内置与新发布模型提供 `:7609` 交互提取）及 `cli`（单次沙箱容器执行）三种角色。
  3. **样本集（Sample Set）与授权引用**：样本工程生成持久化样本集落盘至服务器共享目录 `CATALOG_SHARED_AI_DIR/sample-sets/`（支持 8-bit RGB 与 16-bit 多波段 GeoTIFF），通过 `cc_sample_sets` 与 `cc_sample_set_grants` 实现公开共享或按用户/按训练项目显式授权后方可被训练工程引用。
  4. **跨容器通信与模型发布飞轮**：采用「Worker 主动出向 HTTP 租约认领与逐 Epoch 指标/急停捎带回调 + 共享存储卷零拷贝读写（兼顾无共享盘 HTTP 流式回退）」协议；训练完成后一键发布至 `cc_ai_models`，即刻可供样本工程 `✨AI` 按钮自动提取与数据集全图批量解译调用。

---

## #200 完成遥感模型训练主模块、共享样本集授权与 `ib-modules` 独立模型库/容器镜像全链路研发落地

- **时间**：2026-12-27
- **议题**：按批准的 `08-model-training-and-ib-modules.md` 方案，完成 `cangling-catalog` 模型训练主模块与独立算力工程 `/zjs/satway/dev/ib-modules`（含统一 Docker 镜像）的端到端开发与 GPU 实测验证
- **核心结论与变更**：
  1. **数据库 Schema 迁移与仓储层（[0034_model_training_and_sample_sets.sql](file:///zjs/satway/dev/cangling-catalog/migrations/0034_model_training_and_sample_sets.sql)、[training.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-core/src/training.rs)、[training_pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/training_pg.rs)）**：
     - 新增 `cc_sample_sets`、`cc_sample_set_grants`、`cc_training_projects`、`cc_training_project_members`、`cc_training_runs`、`cc_ai_models`、`cc_ai_inference_jobs` 与 `cc_ai_workers` 八张核心表（严格遵守 `cc_` / `idx_cc_` 前缀规范），预置 3 款零样本基座并统一注册四大任务分类共 13 款主流遥感模型架构；
     - 实现私有样本集引用鉴权门禁（`verify_sample_set_reference_authorized`）、`FOR UPDATE SKIP LOCKED` 并发安全训练任务租约认领、逐轮指标历史与验证对比图归档。
  2. **16-bit 多波段样本集落盘引擎与 REST API（[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-tile/src/lib.rs)、[training_api.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/training_api.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)）**：
     - `catalog-tile` 新增 `render_raw_multiband_geotiff_patch`，支持将多景镶嵌窗口直接重投影输出为无损 16-bit 多波段 `DEFLATE` GeoTIFF 切片（保留全部光谱通道反射率原值与波段语义描述）；
     - 样本工程支持一键在服务器共享目录 `CATALOG_SHARED_AI_DIR/sample-sets/<code_vN>/` 生成包含 `sample_set_manifest.json`、自动 80/20 训练验证划分、防粘连边界掩膜 `boundaries/` 及 OBB/DOTA/双时相/分类清单的持久化样本集，并提供按用户/训练项目细粒度授权及 `.zip` 流式下载；
     - 提供完整的训练项目 CRUD、Worker 租约认领/事件回传/急停捎带、训练成果一键固化发布至 `published-models/` 以及责任格 `✨ AI` 与数据集全图滑窗解译热加载转发。
  3. **独立算力项目 `ib-modules` 与统一容器镜像（[ib-modules](file:///zjs/satway/dev/ib-modules)）**：
     - 汇总实现地物分割（`segformer_b2`、`unetpp_convnext_dual` 双头边界监督、`upernet_swin_base`、`deeplabv3p_resnet50`）、旋转/水平目标检测（`yolo11m_obb`、`yolo11s_obb`、`yolo11m_hbb`、`oriented_rcnn_r50`）、双时相变化检测（`bit_resnet34`、`changeformer_b2`、`snunet_cd`）及场景分类（`convnextv2_tiny`、`swinv2_small`）共 13 款监督架构与 `SAM 2.1 / FTW / CVA` 零样本引擎（含离线安全权重初始化回退）；
     - 构建统一容器镜像 `harbor.cangling.cn:22002/cangling/ib-modules:0.1.0`（`:latest`），通过 `serve` / `worker` / `all` 入口同时支撑独立子进程 AMP GPU 训练、验证集 `原图 | 真值 | 预测` WebP 对比图生成及已发布模型 LRU 热加载滑窗 GeoJSON 解译。
  4. **顶栏「模型训练」主模块与前端闭环（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[training.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/training.js)）**：
     - 顶栏新增 **`模型训练`** 主页签（遵循 Primer 双主题直角边框规范，不销毁底层三维地球上下文），左侧管理「模型项目 | 样本集库（含共享路径与授权管理）| 已发布模型」及底部在线容器 GPU 显存状态栏，右侧提供双 Canvas 实时 Loss/精度曲线、验证集对比图画廊、实时 `train.log` 终端、逐类精度评估表、模型架构卡片矩阵与一键发布上线；
     - 样本工程「导出训练包」升级为「生成样本集」，样本工具栏 `✨ AI` 右键模型选择器与数据集「解译 → AI 全图解译」动态联动所有新发布的训练模型。


---

## #201 数据集时间轴去模糊透明背景与前端 WebGL2 透明度/色相显示样式实时调节对话框

- **时间**：2026-12-28
- **议题**：移除数据集视图底部时间轴的毛玻璃模糊滤镜，仅保留干净半透明背景；在地图 HUD 顶栏卷帘对比按钮前新增「透明度与色相显示样式调节」按钮与浮动调节对话框，支持前端 60FPS 零瓦片重传实时调色
- **核心结论与变更**：
  1. **数据集底部时间轴去模糊（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 移除 `.dataset-timeline-bar` 的 `backdrop-filter: blur(4px)` 与 `-webkit-backdrop-filter`，保留 `rgba(10, 14, 22, 0.36)` 轻量半透明背景，使下层卫星影像纹理清晰透出不发糊。
  2. **三维地球 WebGL2 GPU 着色器级双通道实时调色（`cangling-desktop` WASM `v=11`、[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)）**：
     - 在 `tile.wgsl`（地球底图 / 变化检测前期 `T1`）、`overlay_tile.wgsl`（数据集镶嵌与单景 COG 切片）与 `image_layer.wgsl`（快视图贴图层）中注入 `@group(2) @binding(0) var<uniform> raster_style: RasterStyle`，实现中性灰保持的 Rodrigues 色相旋转、Rec.709 饱和度、对比反差、明暗亮度、暗部伽马、反相负片与独立 Alpha 不透明度混合；
     - 相比对 `<iframe>` 施加 CSS `filter`，GPU Uniform 通道可将「叠加卫星影像」与「底层地球底图 / `T1`」完全独立控制——调低叠加影像透明度时仅卫星影像平滑半透淡出以透视核对底层道路与水系，矢量边界、责任格、样本图斑与 HUD 文字保持 100% 锐利原色，且全程 60FPS 零后端瓦片重请求。
  3. **地图顶栏触发按钮与可拖拽调节浮窗（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 在 `.hud-icon-toggles` 最前端（`#btn-layer-swipe` 左侧）新增 `26×26` 等高描边滑块图标按钮 `#btn-layer-display-style`（激活自定义参数时右上角显示强调色状态点）；
     - 点击弹出 `#map-display-style-card`（`z-index: 22`，遵循 Primer 双主题直角无圆角规范，右侧单景详情卡展开时自动左移避让，支持按住标题栏自由拖拽与 `Esc` 逐层关闭），内置 `叠加影像 | 底图 / T1 | 全部同步` 目标切换、6 项实时滑块（双击任意滑块单项复位）、`反相负片` 开关、`半透 55% / 鲜艳 / 冷调 / 去色` 快捷预设与一键重置。

---

## #202 数据集直方图四周标准留白、多景/单景统计源切换与跨传感器异构定标检测优化

- **时间**：2026-12-28
- **议题**：修复左侧数据集卡片「直方图」页签四周紧贴边框缺少内边距的问题，消除多景异构定标影像（如对数 dB 量化的 `Sentinel-1` 与线性振幅 `CAPELLA-18`）合并统计造成与右侧单景直方图不一致的歧义
- **核心结论与变更**：
  1. **数据集直方图四周对称内边距（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - 将 `#ds-insp-pane-analytics .insp-analytics-wrap` 内边距从 `6px 2px 8px` 调整为 `12px 14px 14px`（与卡片标题栏及列表 `14px` 水平网格对齐），确保画布、双端黑白场滑块手柄与底部标签四周留有舒展呼吸空间。
  2. **统一 `analytic_cog` 统计资产优先级、支持单景统计源切换与异构量纲识别（[analytics.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-tile/src/analytics.rs)、[main.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/src/main.rs)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `/api/v1/model/datasets/{code}/stats` 统一改为通过 `pick_primary_local_cog_asset` 优先读取 16-bit `analytic_cog`，并新增 `?item_id=`（按单景精确统计并复用单景缓存）与 `?exclude_items=`（自动剔除用户在影像列表中隐藏的图层）；
     - `RasterAnalyticsReport` 新增 `heterogeneous_domains` 自动检测（识别跨景位深、波段数、线性/对数域差异或中位数跨度 `> 8×`），多景合并模式下顶部明确标记 **`多景合并 (N景)`**、底部标记 **`N景镶嵌`**（不再误导性展示第 1 景像素尺寸），并在混合异构定标影像时给出清晰提示及防拉偏保护；
     - 多景数据集直方图顶部新增 `26px` 等高 **`统计源`** 下拉切换器（支持在 `全部显隐影像合并` 与 `#1..#N` 各单景间一键切换）；当用户在右侧打开数据集中某景影像详情时，若未手动锁定其他统计源，左侧自动对齐至该景直方图，确保左右对比完全一致。

---

## #203 三维地球右下角导航罗盘与帧率（FPS）区域显隐 API 及 `cangling-catalog` 默认隐藏

- **时间**：2026-12-28
- **议题**：为 `cangling-desktop` 三维地球右下角的指北针、航向/俯仰调节滑块及实时 `FPS` 读数区域增加显隐控制 API，并在 `cangling-catalog` 中默认隐藏
- **核心结论与变更**：
  1. **三维地球引擎显隐控制与比例尺自适应归位（`cangling-desktop` WASM `v=12`）**：
     - 在 `Hud`、`NavigationHud`（`navigation.wgsl`）、`Renderer`、`keeper_renderer.rs` 与 `keeper_bridge.rs` 中新增 `set_nav_visible(visible)` / `is_nav_visible()`（及 `keeper_command` 的 `set_nav_visible` / `get_nav_visible` / `layers.nav` / `render_status.navVisible`）；
     - 隐藏该区域时：同步隐藏 `FPS` 读数、指北针与双行航向/俯仰滑块并释放该区域的鼠标点击/滚轮拦截（透传地球交互），同时将地面比例尺与视角高度读数平滑右移贴齐画布右下角。
  2. **`cangling-catalog` 默认隐藏与前端 API / 图层开关接入（[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `catalogEarth` 新增 `setNavVisible(visible)` / `isNavVisible()`，全局窗口新增 `window.imageBotSetEarthNavVisible(visible)` / `window.imageBotIsEarthNavVisible()`，在 `cangling-catalog` 中默认设为 `false`（启动即隐藏，无首帧闪烁）；
     - 地图顶栏「图层显示（`6/9`）」下拉框新增默认未勾选的「导航罗盘」开关，支持按需随时开启或隐藏，并与数据集底部时间轴右边界动态对齐比例尺位置；
     - 将地图 HUD 工具组中的「透明度与色相显示样式调节」按钮（`#btn-layer-display-style`）移至该图标组最右侧（`空间剖面线` 之后），并更换为高辨识度描边调色盘图标。

---

## #204 全局数字与英文字母统一内嵌使用 Iosevka 字体

- **时间**：2026-12-28
- **议题**：核查现有 NerdFont 字体文件，并将全系统的数字、英文字母与常用科学度量符号统一使用 `Iosevka` 字体渲染
- **核心结论与变更**：
  1. **字库核查与四字重轻量 WOFF2 子集内嵌（`crates/catalog-server/web/fonts/Iosevka-*.woff2`）**：
     - 原有 `NerdSymbols.woff` 为纯图标字体（`U+E000-F8FF, U+F0000-FFFFD`），不包含拉丁字母与数字；
     - 从本机 `IosevkaTerm Nerd Font` 提取包含完整英文字母、数字、标点、希腊统计符号（`γ`、`μ`、`σ`）、上下标（`km²`、`γ⁰`）与数学运算符（`°`、`×`、`±`、`≤`、`≥`、`→`）及等宽数字特性（`tnum` / `lnum` / `zero`）的 4 字重子集 `Iosevka-{Regular,Medium,SemiBold,Bold}.woff2`（单字重仅 `57 KB`），随二进制直接内嵌分发，确保任意客户端无需预装字体即可一致呈现。
  2. **全局 CSS 变量与 Canvas 图表统一接入（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[earth/index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[training.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/training.js)）**：
     - 注册 `ImageBotIosevka`（`400/500/600/700`）`@font-face` 并置于 `--font-sans`、`--font-mono`、`--anat-mono`、三维地球流式加载卡片及空间剖面线/模型训练 Canvas 图表字体栈首位，实现全系统英文与数字统一由 `Iosevka` 渲染、中文平滑回落至系统黑体、Nerd 图标保持由 `CanglingNerdSymbols` 渲染。

---

## #205 经纬度定位输入框移至地图右上角及移除三维地球左侧漫游模式与天气按钮

- **时间**：2026-12-28
- **议题**：将地图左下角的经纬度快速定位输入框移动至地图右上角，并移除三维地球左侧的漫游模式切换按钮与天气模拟按钮
- **核心结论与变更**：
  1. **经纬度定位框固定右上角、右侧窗口垂直下排并保留右下角地图比例尺（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、`cangling-desktop` WASM `v=13`）**：
     - `.map-goto-box`（`#form-map-goto`）恒定固定在地图右上角（`top: 12px; right: 12px;`，不再随右侧卡片展开而向左跳动），定位历史下拉框向下展开；
     - 右侧所有悬浮面板（`#inspector-card`、`#orbit-card`、`.ds-float-classbar`、`#map-display-style-card`）统一自定位框下方 `top: 56px` 起始，且底部保留 `58px~76px` 空间（`max-height: calc(100% - 114px)`），与三维地球右下角紧凑贴边比例尺（`right: 14px, bottom: 12..42px`，移除与底栏重复的高度文字）形成上/中/下三段清晰布局，确保地图比例尺在任何窗口展开时均完整可见；
     - 数据集视图底部透明时间轴 `#dataset-timeline-bar` 左边界释放至 `left: 14px`，右边界精确衔接右下角比例尺左侧。
  2. **移除三维地球左侧漫游模式与天气按钮（[earth/index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/index.html)）**：
     - 移除 `earth/index.html` 中加载的 `navigation-mode.js`、`weather.js` 及 `weather.css`，使三维地球左侧画面保持干净纯粹。

---

## #206 数据集底部时间刻度线升级为方案 A（光学取景器精密游标尺）

- **时间**：2026-12-28
- **议题**：基于四套多时相高级展示方案对比评估，将数据集视图地图底部时间轴替换为方案 A（光学取景器精密游标尺）
- **核心结论与变更**：
  1. **镶嵌景明细穿透 `sensor_type` 传感器模态（[lib.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-core/src/lib.rs)、[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)）**：
     - `DatasetMosaicSceneEntry` 与 `/api/v1/model/datasets/{code}/mosaic` 查询新增 `sensor_type`（`OPTICAL` / `SAR`），前端同时保留常见雷达卫星代号（`S1A-D`、`CAPELLA`、`GF3`、`LT1`、`ALOS2` 等）兜底识别。
  2. **无框零模糊平视 HUD 精密游标尺、模态采样立针与实时游标准星（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[07-ui-design-guidelines.md](file:///zjs/satway/dev/cangling-catalog/design/07-ui-design-guidelines.md)）**：
     - 去掉外层矩形黑框与 `3px` 粗渐变进度条，宽度收敛在左侧数据集窗口右边缘（`left: 422px`）与右侧详情窗口左边缘（`right: 376px`）之间的中央通道内，采用无框无毛玻璃模糊的底部线性渐暗衬底、无额外角标修饰的纯日期起止端点以及模态计数摘要（如 `跨度 34 天 · 2 景 (2 SAR)`）；
     - 依轨道像素宽度自适应渲染三级精密刻线（主刻线 + `Iosevka` 日期/时刻标签、半格中刻线、细分游标刻线）及两端 `3.5%` 呼吸余量（单期成像自动展开 `±12h` 标尺窗口）；
     - 各景采集时刻渲染为立于直尺基准线上的垂直采样立针：**光学**为 `45°` 旋转翠绿菱形针头（`#4ade80`），**SAR** 为青蓝方形准星针头（`#38bdf8`），远端未归档为琥珀色（`#f59e0b`），同刻多景簇显示 `×N` 角标并支持点击逐景轮换预览；
     - 鼠标滑过轨道时实时驱动 `1px` 亮黄游标准星（`#facc15`）与 `Iosevka` 浮动时刻读数（靠近右端自动左翻，悬停采样立针时自动吸附准星并让位立针详情气泡）。

---

## #207 时间刻度收敛至中央走廊后经纬度定位框回归左下角对称布局

- **时间**：2026-12-28
- **议题**：底部时间刻度线收敛至「左侧窗口右边 ↔ 右侧窗口左边」中央区域后，将经纬度快速定位框移回地图左下角，使底部形成「左定位框 · 中时间游标尺 · 右比例尺」对称三段布局
- **核心结论与变更**：
  1. **左下角定位框与左右窗口顶底齐平（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[07-ui-design-guidelines.md](file:///zjs/satway/dev/cangling-catalog/design/07-ui-design-guidelines.md)）**：
     - `.map-goto-box`（`#form-map-goto`）移至地图左下角（`left: 12px; bottom: 12px;`），历史记录浮层（`.goto-history-popover`）恢复向上展开（`bottom: calc(100% + 4px)`）；
     - 释放地图右上角空间后，右侧窗口（`#inspector-card`、`#orbit-card`、`.ds-float-classbar`、`#map-display-style-card`）恢复 `top: 12px` 与左侧窗口（`#dataset-inspector-card`、`#sample-project-inspector-card`）顶部严格齐平，两侧窗口底部均留出 `58px` 净空（左下角承托定位框、中央放置精密游标尺时间轴、右下角完整露出地图比例尺）。

---

## #208 时间刻度去角标、像元探针右上角自由拖拽及新增地图 WGS84 距离与面积量测工具

- **时间**：2026-12-28
- **议题**：去掉时间刻度起止日期两侧直角线；将像元探针浮窗改为与色相显示样式对话框一致的默认位置与自由拖拽交互；新增地图距离与面积量测工具
- **核心结论与变更**：
  1. **时间刻度起止日期精简与像元探针右上角可拖拽重构（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 移除 `#dataset-timeline-bar` 首尾日期旁的左右 L 型直角角标线，保持纯粹日期读数；
     - 抽取通用 `bindFloatingMapCardDrag(headId, cardId)` 标题栏拖拽控制器，将 `#map-probe-card` 缺省停靠位统一至右上角 `top: 12px; right: 12px;`（与 `#map-display-style-card` 一致，右侧详情卡或样式浮窗展开时自动向左避让，支持自由拖拽）。
  2. **新增地图 WGS84 椭球测地距离与面积量测工具（`#btn-layer-measure` + `#map-measure-card`）**：
     - 在地图顶部工具栏（空间剖面线右侧、调色盘按钮左侧）新增直尺量测开关，浮窗同样默认停靠右上角并支持标题栏自由拖拽；
     - **测距模式（折线）**：基于 WGS84 椭球 Vincenty 测地反算实时计算总长度（`m` / `km` / `海里`）、首尾直线距离、分段长与前向方位角；
     - **测面模式（多边形）**：基于测地大圆弧长边加密与 WGS84 等积球面（Authalic Sphere，$R_q = 6371007.18\text{ m}$）积分计算真实椭球面积（兼容跨 `±180°` 反子午线），同步展示 `m²` / `km²`、`公顷 (ha)`、`市亩 (亩)` 与围合周长；
     - 三维地球端采用原生恒定像素 `Point` 顶点 + 大圆加密折线/半透明多边形 + 60FPS 动态橡皮筋预览线渲染，支持双击 / 点击首点 / `Enter` / `空格` 完成标绘、`Backspace` 撤销点、`Esc` 逐层退出，以及一键复制读数文本或标准 `EPSG:4326` GeoJSON。

---

## #209 空间剖面图窗口自由拖拽与地图距离/面积量测 60FPS 零重建丝滑优化

- **时间**：2026-12-28
- **议题**：1. 允许空间剖面图窗口（`#map-transect-card`）按住标题栏自由拖动；2. 彻底消除地图距离与面积量测时的鼠标跟随卡顿
- **核心结论与变更**：
  1. **空间剖面线浮窗标题栏自由拖拽（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - `#map-transect-head` 接入通用 `bindFloatingMapCardDrag("map-transect-head", "map-transect-card")`，拖起瞬间自动清除居中 `translateX(-50%)` 保证零位移跳变，同时跳过指标 `<select>` 与按钮点击事件。
  2. **量测卡顿根因定位与 60+FPS 零 WebGL 重建架构（[catalog-bridge.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/catalog-bridge.js)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - **根因 1**：`catalog-bridge.js` 原状态栏 `pointermove` 存在 `220 ms`（仅 `4.5 FPS`）与相机移动后 `260 ms` 的节流门限，导致橡皮筋跟随跳帧；新增按需开启的 `setFastPointerTracking(true)`，仅在量测标绘进行中将采样提速至 `14 ms`（`~70 Hz`、`1 px` 灵敏度），空闲浏览时零额外开销；
     - **根因 2**：原每次鼠标移动均触发 `syncEarthVectorScene()`（全场景数十个景框/区划/样本多边形在 JS 侧裁剪重算 + WASM 侧三角剖分与 WebGL 缓冲区重建）以及浮窗 `innerHTML` 全量重建；现将已确认顶点提交至三维 WebGL 矢量层，而**动态橡皮筋线段与测面闭合预览多边形**通过 WASM 轻量相机矩阵投影 `projectCoordinates`（单帧 `< 0.03 ms`）绘制在顶层无事件拦截 `#map-measure-live-svg` 上，同时浮窗读数改为仅增量更新文本节点的 `updateMapMeasureLiveNumbersOnly()`，实现全程 60~120FPS 丝滑跟手。

---

## #210 开源配准遥感基准集自动拉取与五大任务范式本地样本工程/训练样本集组装

- **时间**：2026-12-28
- **议题**：从免账号公开遥感开放存储（SpaceNet、RarePlanes、Sen1Floods11、EuroSAT-MS）拉取带真实地理配准（GeoTIFF `CRS + GeoTransform`）的影像与专家真值，自动化组装为本地样本工程并发布共享训练样本集
- **核心结论与变更**：
  1. **幂等开源样本组装工具（[import_open_rs_samples.py](file:///zjs/satway/dev/cangling-catalog/scripts/import_open_rs_samples.py)）**：
     - 全链路走官方 REST API 幂等执行：SHA-256 入库会话秒传去重 → Sentinel-2 L1C 13 波段清洗为标准 4 波段 `[R, G, B, NIR]` `uint16` 与 Sentinel-1 SAR `NaN` 清洗量化 → 底图数据集构建 → 对齐 `1~254` 全局样本分类库（`cc_sample_label_catalog`）创建样本工程 → 激活并完结责任格（自动按 `train/val` 划分） → `EPSG:4326` 矢量修复/最小外接有向矩形（OBB）导入 → 同步生成 `ai-shared/sample-sets/` 共享训练样本集；
     - 针对 `2.06 GB` 的 `EuroSATallBands.zip`，利用 HTTP `Range (206 Partial Content)` 仅读取中央目录与所需配准单景 GeoTIFF（总下载量 `< 6 MB`）。
  2. **本地已就绪的五大精品样本工程与训练样本集**：
     - `openrs-spacenet-buildings`（`segmentation`）：升级为 SpaceNet-6 荷兰鹿特丹 `0.5m` WorldView-2 亚米级正射影像双采区（`1,344` 栋 `3D-BAG` 建筑物分割，映射 `51 居民住宅`，`20` 个 `~256m` 责任格，`80` 张切片）；
     - `openrs-rareplanes-aircraft`（`detection`）：RarePlanes 双机场 `0.3m` WorldView-3 正射 COG，`254` 架飞机有向检测框 OBB（映射 `102 固定翼飞机`，`49` 张 `YOLO-OBB/DOTA/COCO` 切片）；
     - `openrs-sn7-urban-change`（`change_detection`）：SpaceNet-7 `2018-01 (T1) ↔ 2020-01 (T2)` 双时相配对，`203` 处新建房屋变化图斑（映射 `151 新增建设图斑`，`18` 组双时相切片）；
     - `openrs-sen1floods-water`（`segmentation`）：Sen1Floods11 玻利维亚与印度两大洪灾区同区域 Sentinel-1 SAR + Sentinel-2 光学配对，`324` 个洪涝水体矢量图斑（映射 `31 河流渠系` / `32 湖泊水库`，`12` 张切片）；
     - `openrs-eurosat-landcover`（`classification`）：EuroSAT-MS 6 类欧洲真实 UTM 配准 Sentinel-2 地块（映射 `12/21/25/31/51/71`，`18` 个采区 1:1 居中单格包裹，`18` 张 `训练/验证` 分类切片）。

---

## #211 样本工程空间配准精度核查与建筑物分割工程升级至 `0.5m` 亚米级正射影像

- **时间**：2026-12-28
- **议题**：核查 `openrs-spacenet-buildings` 在街区亚米级视野下与三维地球底图接边看似“未配准”的根因，并将城市建筑物分割工程从 `4.77m` 中分辨率升级至 `0.5m` 亚米级正射底图
- **核心结论与变更**：
  1. **配准核查结论（无投影偏移，系 `16~20×` 分辨率悬殊 + 跨年份新增地物导致的视觉错觉）**：
     - 对后端 `EPSG:3857` 瓦片引擎、三维地球 `overlay_tile.rs` 四叉树 UV 变换与 `ArcGIS World_Imagery` 同级瓦片逐像素叠加与相位相关实测表明：原 SpaceNet-7（`4.77m` PlanetScope）瓦片及矢量图斑与三维地球底图的真实空间配准误差 `< 1.8 m`（小于 `0.4` 个原生像元），全部五大开源样本工程（含 `0.3m` RarePlanes、Sen1Floods11、EuroSAT-MS）地理坐标均精确对齐；
     - 原先在 `~0.25 m/px` 街区尺度下看似“错位”由三重因素叠加造成：① `4.77 m/px` 影像放大近 `20` 倍后边界道路与渠道弯曲被严重糊化；② SpaceNet-7 拍摄于 `2020-01`，而左侧 `2024` 底图上的光伏阵列在 `2020` 年尚未建设，在影像接边处突然截断；③ `512 px` 责任格在 `4.77m` 下达 `1.93 km/格`，左下角农田渠系区无房屋分布。
  2. **升级 `openrs-spacenet-buildings` 至 SpaceNet-6 荷兰鹿特丹 `0.5m` WorldView-2 亚米级正射影像（[import_open_rs_samples.py](file:///zjs/satway/dev/cangling-catalog/scripts/import_open_rs_samples.py)）**：
     - 从 AWS Open Data SpaceNet-6 选取鹿特丹南部高密住宅街区（`ds-openrs-sn6-rotterdam-a`，`1800×718`）与中心混合城区（`ds-openrs-sn6-rotterdam-b`，`1787×1165`）两片 `0.50m` Maxar WorldView-2 全色锐化正射影像，严格裁剪至 `100%` 有效像元内接矩形（零条带黑边），接缝处跨幅建筑物图斑经 `UTM 31N` 拓扑融合后转换至 `EPSG:4326`；
     - 重建 `openrs-spacenet-buildings`（`SpaceNet-6 鹿特丹 0.5m 城市建筑物高密分割工程`）：责任格尺度收敛至合理的 **`约 256 m / 格`**（`20` 个已完结责任格、`1,344` 栋亚米级 `3D-BAG` 建筑物轮廓），与三维地球底图街道及屋檐接边精度 **`< 0.3 m`**，并同步重发 `80` 张 `512×512` 亚米级共享训练样本集切片。

---

## #212 精简样本工程责任格列表视图冗余徽标（移除行内 `255m` 尺寸与 `当前` 标签）

- **时间**：2026-12-28
- **议题**：精简样本工程「标注作业」责任格列表视图行内容，不再重复显示单格米数徽标（如 `255m`）与 `当前` 标签
- **核心结论与变更**：
  1. **列表行信息减负与空间释放（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)）**：
     - 责任格顶部已汇总展示单格物理边长（如 `约 256 m / 格`），且选中行已通过浅蓝高亮底色、左侧青色指示条与蓝色加粗格号明确标识焦点状态；
     - 从 `.ds-grid-cell-row` 列表行中移除冗余的 `当前` 胶囊与物理边长徽标（悬停格号 `title` 仍保留像素与物理尺寸提示），仅保留格号、`train/val/test` 划分徽标与 `@作业人 · 已标数量`，避免横向拥挤截断作业人与计数信息。

---

## #213 划分标签全面中文化（训练/验证/测试）、样本单选/多选拖动（`M`）与快捷键地球事件彻底隔离

- **时间**：2026-12-28
- **议题**：1. 页面中所有 `train / val / test` 统一显示为 `训练 / 验证 / 测试`；2. 选中一个或多个样本目标时按 `M` 键（及工具栏新增按钮）可拖拽平移目标、按 `X` 删除、按 `E` 编辑顶点、按 `Esc` 退出当前模式，且确保事件不再透传给三维地球引擎
- **核心结论与变更**：
  1. **数据集划分全界面中文化（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[training.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/training.js)、[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)）**：
     - 新增 `formatSampleSplitLabel()`，将责任格列表/网格徽标、样本集切片分布统计（`训练 X / 验证 Y / 测试 Z`）、批量加格/导出提示及训练监控曲线图例全面统一为中文 **`训练` / `验证` / `测试`**（底层 API 与磁盘目录契约保持 `train/val/test` 不变）。
  2. **新增单目标/多目标批量拖拽平移工具（`move` / `M` 键）与 `E` / `X` / `Esc` 高频快捷键体系**：
     - 浮动工具栏几何编辑组首项新增 **`移动目标 (M)`** 十字四向箭头按钮（`data-sample-tool="move"`），支持单选或 `Shift+点击` / 拉框多选后按 **`M`** 键在局部米制切平面 `60 FPS` 整体刚体拖拽平移（同步平移 OBB 有向框 `cangling:obb_corners` 朝向箭头，整组支持 `Ctrl+Z` 一步撤销）；
     - 统一高频编辑键位：**`M`** 拖动目标、**`E`** 编辑顶点（多选时同步展示全部已选多边形顶点控制柄）、**`X`**（兼容 `Delete / Backspace`）删除单个或多个已选对象、**`Esc`** 退出当前工具模式（拖拽中途按 `Esc` 自动回滚当前位移并退回浏览态）；原拉框选择与磁吸快捷键分别平滑迁移至 `R` 与 `N`。
  3. **跨 `iframe` 捕获阶段事件阻断（彻底杜绝透传三维地球，[earth/index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/earth/index.html)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：
     - 定位到点击地球矢量图斑后浏览器焦点落入 `#earth-frame` 子窗口、按键会先触发 WASM `winit` 相机控制（如 `KeyE` 倾斜视角）的根因；在 `earth/index.html` 最顶层（WASM 加载前）注册 `capture: true` 的 `keydown/keyup` 拦截钩子 `__catalogInterceptEarthKeyDown`，命中样本快捷键时立即执行 `preventDefault + stopPropagation + stopImmediatePropagation` 并吞掉配对 `keyup`，同时 `#sample-draw-glass` 全程阻断指针冒泡，确保按键与拖拽目标时三维地球镜头零抖动、零误触发。

---

## #214 `训练` / `验证` / `测试` 划分标签 Primer 双主题语义色彩区分

- **时间**：2026-12-28
- **议题**：为 `训练`、`验证`、`测试` 三种样本划分 Tag 配置不同的语义颜色以便快速视觉区分
- **核心结论与变更**：
  1. **对齐收敛曲线色系的双主题三色徽标（[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[training.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/training.js)）**：
     - **`训练`（`.is-split-train`）**：Primer 科技蓝（深色 `#58a6ff` / 浅色 `#0969da`），与训练损失曲线色一致；
     - **`验证`（`.is-split-val`）**：Primer 琥珀金（深色 `#e3b341` / 浅色 `#9a6700`），与验证损失曲线色一致；
     - **`测试`（`.is-split-test`）**：Primer 紫罗兰（深色 `#a371f7` / 浅色 `#8250df`），与绿色「✓ 已完成」状态按钮形成清晰区隔；
     - 同步覆盖样本工程责任格列表/网格视图及模型训练样本集库与样本集选择弹窗。

---

## #215 场景分类（`classification`）选中责任格的场景类型四维联动显隐与直改交互

- **时间**：2026-12-28
- **议题**：优化场景分类样本工程中点选某个责任格时无法直观看到该责任格当前已设场景类型的问题
- **核心结论与变更**：
  1. **四处同步显式回显与一键直改（[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)）**：
     - **地图顶部悬浮 HUD 栏（`#sample-draw-hud`）**：解除原 `classification` 浏览态下隐藏 HUD 的限制，点选任一责任格后立即以带类别主色圆点的醒目胶囊展示 `当前责任格 B512_Rxxx_Cxxx · 场景类型：[● 类别名 #ID]`（未赋类显示 `尚未设置场景类型`），支持按 `X` 清空该格标签、按 `Esc` 退出选格；
     - **右侧悬浮「场景类型」分类栏（`#ds-sample-class-palette`）**：选中责任格后抬头切换为 `场景类型 · 当前格`，对当前责任格已绑定的一个或多个场景类别高亮主题色边条与 `✓` 勾选标记；在默认浏览模式下直接点击右侧任意类别即可即时修改（多标签模式下增减）当前选中责任格的场景类型；
     - **左侧责任格列表/网格与顶部摘要**：在责任格列表行内紧接 `训练/验证/测试` 标签后前置展示彩色场景类别胶囊（避免排在 `@admin` 后被截断），左侧顶部摘要同步显示 `当前格 B512_... · 场景：xxx`。

---

## #216 修复 UTM 子午线收敛角导致的倾斜影像边缘空责任格与单格对称居中包裹

- **时间**：2026-12-28
- **议题**：排查 EuroSAT 采区下出现“3 个责任格仅 1 个有影像”及“责任格与影像存在微偏角未完全对齐”的几何成因与根治优化
- **核心结论与变更**：
  1. **双重空间几何成因**：
     - **UTM 投影子午线收敛旋转角**：EuroSAT 切片在 UTM 横轴墨卡托平面（`EPSG:32632/32633`）下为 `640m × 640m` 正方形，投影转换至全球统一的 WGS84 经纬度（`EPSG:4326`）后带 $1.5^\circ \sim 3^\circ$ 子午线收敛旋转角，而系统责任格为严格沿正东-正北经纬线切分的轴对齐矩形，因此影像轮廓线与经纬责任格存在微小的投影收敛夹角；
     - **外接包络框微膨胀触发邻格微弱相交**：`640m` 旋转正方形的经纬度外接框膨胀至 `~659m`，右侧与下侧各有约 `15m`（面积占比 `< 2%`）斜边尖角越过原 `640m` 首格边界，而原 `filter_valid_coverage_grid_coords_scoped` 仅判断 `ST_Intersects`（碰触一丝尖角即激活整格），导致每个采区额外生成 2 个 `98%` 无影像的空责任格。
  2. **引擎级根治与 EuroSAT 工程重建（[pg.rs](file:///zjs/satway/dev/cangling-catalog/crates/catalog-storage/src/pg.rs)、[import_open_rs_samples.py](file:///zjs/satway/dev/cangling-catalog/scripts/import_open_rs_samples.py)）**：
     - **批量布格最小有效影像覆盖率门限**：`filter_valid_coverage_grid_coords_scoped` 新增 `ST_Area(ST_Intersection(img_geom, cell_env)) >= LEAST(cell_area * 0.15, img_area * 0.50)`，自动剔除倾斜条带/切片边缘 `< 15%` 擦边空碎格，同时兼容单小景完整落入单格的场景；
     - **单行/单列责任格对称居中锚定**：`compute_dataset_grid_spec_full` 在 `total_cols == 1` 或 `total_rows == 1` 且格宽略大于影像外接框时，自动将网格原点相对影像中心对称居中（消除偏挂在西北角造成的东南侧空余）；
     - **重建 `openrs-eurosat-landcover`**：将 `target_gsd_m` 调至 `1.32m`（`675.8m / 格` 对称完整包裹旋转后的 `640m` UTM 地块），18 个采区严格收敛为 **`18` 个 1:1 居中有效责任格**（零空责任格），同步重发 `18` 张 `100%` 满幅场景分类训练样本集。


---

## #217 — 样本工程「标注作业」聚合列出全工程所有采区责任格与点击跨采区自动联动定位
- **时间**：2026-12-28
- **议题**：多采区样本工程下，「标注作业」责任网格列表此前仅返回当前地图加载的单一采区责任格，必须先切到「底图采区」选中某个采区才能看到对应责任格；升级为统一列出全工程所有采区责任格并支持点击跨采区无缝切图定位。
- **核心结论与变更**：
  1. **全工程责任格聚合查询与跨采区操作（`catalog-core` / `catalog-storage` / `catalog-server`）**：
     - `DatasetGridCell` 新增可选元数据 `dataset_code` 与 `source_name`；`CatalogRepository::list_sample_project_grid_cells` 按 `project_id` 关联 `cc_model_datasets` 与 `cc_sample_project_sources`，一次性返回工程下全部挂载采区的责任格列表及工程总样本数。
     - `update_dataset_grid_cells_scoped` 与 `assign_unassigned_grid_cells_evenly_scoped` 支持在 `project_id` 作用域下直接按格实际所属 `dataset_id` 跨采区更新完成/审核/场景分类状态及全工程未分配责任格均衡派单。
  2. **前端列表展示、采区标识与点击跨采区自动切图飞跃（`web/app.js` / `web/styles.css`）**：
     - `#ds-grid-cells-list`（含 `全部 / 我的 / 待完成 / 已完成` 统计、`分配责任格` 与导出切片估算）统一聚合展示全工程所有采区的责任格；多采区工程（`sources.length > 1`）自动前置紧凑采区徽标 `.ds-cell-src-tag`（`采1`..`采N`，当前地图采区高亮着色，悬停提示完整采区名称）。
     - 点击非当前地图采区的责任格或「定位」按钮时，`focusDatasetGridCell` 自动切换 `activeSampleSourceId` 并加载对应采区底图镶嵌（含变化检测双时相配对），无缝聚焦该格、拉取相交图斑并驱动三维地球飞往目标 `patch_bbox`；三维地球视口内的网格线框渲染、顶点磁吸与地图点选继续按 `getActiveSourceGridCells()` 严格限定在当前显示的底图采区。


---

## #218 — 地图顶栏精简为「打开 / 创建 / 浏览样本集」及双栏多任务样本集浏览器
- **时间**：2026-12-28
- **议题**：将「样本工程」顶栏按钮精简为「打开」「创建」，并新增「浏览样本集」按钮弹出双栏对话框：左侧列出当前账号可打开的样本集，右侧提供适配四类遥感标注任务的样本切片查看 UI。
- **核心结论与变更**：
  1. **顶栏按钮精简与入口联动（`web/index.html` / `web/app.js` / `web/training.js`）**：
     - `#hud-sample-projects-actions` 按钮统一精简为 `打开`、`创建`、`浏览样本集`（等高 `26px`）；同时在「模型训练 → 样本集库」卡片同步提供「浏览切片」快捷入口。
  2. **样本集分页浏览、彩色掩膜轮廓渲染与 16-bit GeoTIFF 直读预览接口（`catalog-tile` / `training_api.rs`）**：
     - 新增 `GET /api/v1/model/sample-sets/{id_or_code}/browse`（校验 `can_reference` 权限，支持按 `train / val / test` 划分、类别 `class_id`、切片关键字过滤分页，并自动解析 `detection` 的 YOLO-OBB / HBB 归一化四点框坐标与 `classification` 场景类别）。
     - 新增 `GET /api/v1/model/sample-sets/{id_or_code}/file`（防路径穿越校验，支持 `render=color_mask` 将类别索引掩膜按 `label_classes` 着色为带 `1px` 增强边缘的透明 RGBA PNG、`render=boundary_mask` 渲染三值防粘连边界掩膜，以及将 `16-bit` 多波段 `.tif` 切片自动按 `2%~98%` 分位数拉伸为 8-bit RGB PNG）。
  3. **双栏样本集浏览器对话框（`#modal-sample-set-browser`）**：
     - 左栏采用零左右外边距贴边通栏列表，支持按关键字及 `全部 / 分割 / 检测 / 变化 / 分类` 过滤当前账号可访问的公开、自有及获授权样本集。
     - 右栏根据样本集任务类型自适应渲染：**语义分割**（`叠加 / 双联 / 原图 / 掩膜 / 边界` + 实时掩膜透明度滑块 + 右侧详情原图↔掩膜拖动卷帘）、**目标检测**（矢量 SVG 旋转框与类别标签开关 + 悬停联动目标清单）、**双时相变化检测**（`T1+T2 双联 / T2+变化 / T1 前期 / 变化掩膜` + 详情页 `T1 ↔ T2` 拖动卷帘对比）、**场景分类**（彩色场景标签卡片），并支持键盘 `← / →` 翻片、「打开源工程」、「下载 ZIP」与「在三维地球定位该切片」。


---

## #219 — 样本集浏览器去掉顶部刷新按钮并支持右侧预览窗鼠标滚轮缩放与拖拽平移
- **时间**：2026-12-28
- **议题**：移除「浏览样本集」对话框顶部的刷新按钮，并为右侧单张切片预览窗口支持鼠标滚轮放大/缩小。
- **核心结论与变更**：
  1. **移除顶部刷新按钮（`web/index.html` / `web/app.js`）**：去掉 `#modal-sample-set-browser` 标题栏的「刷新」按钮（每次打开对话框自动拉取最新样本集列表）。
  2. **右侧预览窗锚点滚轮缩放与拖拽平移（`web/app.js` / `web/styles.css`）**：
     - `#ssb-detail-stage` 支持以**鼠标指针位置为缩放锚点**的滚轮平滑放大/缩小（`100% ~ 1000%`），放大后按住左键可自由拖拽平移、双击复位（或未放大时双击放大至 `250%`），右上角配备紧凑 `− / 100% / +` 缩放指示器。
     - 缩放变换层 `.ssb-zoom-content` 在双时相 `T1 ↔ T2` 卷帘、语义分割 `原图 ↔ 掩膜` 卷帘以及目标检测 SVG 旋转框层之间保持严格亚像素同步（放大 `≥ 2.4×` 时自动切换像素级锐利采样 `image-rendering: pixelated`，检测框矢量线宽与类别字号随缩放自适应）。


---

## #220 — 模型训练工作台 v2 整体重构：左右严格双向联动、项目↔实验对比双栏与交互式收敛分析
- **时间**：2026-12-28
- **议题**：解决原「模型训练」界面左右页签脱节、「项目」与「单次训练（Run）」层级动作混杂、新建训练混入查看页签及图表/预览交互粗糙等问题。
- **核心结论与变更**：
  1. **左栏收口为两项且左右严格联动（`训练项目` | `AI 模型库`）**：
     - 左栏宽度由 `412px` 收紧至 `312px` 并移除多余刷新按钮；原独立死页签「样本集库」统一收口复用至双栏 **「浏览样本集」**（直接支持切片检视、授权管理、删除及一键「以此新建训练项目」）。
     - 切换到「AI 模型库」时，右侧主舞台同步切换为 **「AI 模型规格与溯源检视台」**（展示适用影像分辨率 GSD/波段位深契约、训练项目与 `Run #k` 溯源跳转、输出类别体系及一键跳往数据集执行解译）；底部算力节点栏支持点击展开查看所有 GPU/容器节点与离线启动命令复制。
  2. **项目内采用「项目头 + 左：实验记录对比列 + 右：单次训练详情台」**：
     - 项目头仅承载项目级信息（绑定样本集、直接点开「浏览切片」与「授权管理」、发起新训练弹窗 `#modal-tr-launch-run`）。
     - 左侧实验记录列清晰展示 `Run #N..#1` 的架构、样本集版本、核心超参差异、`★最佳` 标记与已发布状态，支持勾选最多 3 次历史实验在右侧图表中叠加虚线对比。
     - 右侧单次训练详情台将 **「克隆调参重训」「停止本次训练」「★ 发布本次为 AI 模型」「删除」** 明确归属在具体 `Run #k` 上；**交互式鼠标悬停十字读数曲线**与**带进度条的逐类精度明细表**同屏并排展示，**验证集预测对比大图**支持鼠标滚轮无级缩放与拖拽平移，容器日志支持按运行状态智能展开/折叠。


---

## #221 — 模型训练模块登录态展示门控与训练项目按登录用户关联隔离
- **时间**：2026-12-28
- **议题**：模型训练模块需用户登录后才在界面展示，且训练项目与具体登录用户账号关联隔离。
- **核心结论与变更**：
  1. **前端登录态显隐与会话切换清理（`web/index.html` / `web/app.js` / `web/training.js`）**：
     - 顶栏「模型训练」按钮（`#nav-tab-training`）及样本集浏览器中的「以此新建训练项目」按钮（`#btn-ssb-create-tr-proj`）仅在 `state.authenticated === true` 时展示；未登录状态下禁止切入 `training` 视图且不发起任何 `/api/v1/training/*` 请求。
     - 用户退出登录时自动关闭所有训练相关弹窗、清空前端缓存状态与轮询定时器，并自动从「模型训练」视图安全切回「影像检索」；切换不同账号登录时自动重置并拉取新账号专属的训练项目列表。
     - 新建/编辑训练项目弹窗移除“公开展示训练项目”复选框，明确「训练项目归属个人账号隔离、发布后的 AI 模型可按需选择公开共享或仅个人可用」的职责边界，并在项目头部展示归属账号徽标 `@username`。
  2. **后端训练接口强制鉴权与按用户隔离（`catalog-storage/src/training_pg.rs` / `catalog-server/src/training_api.rs`）**：
     - `/api/v1/training/projects`、`/api/v1/training/projects/{code_or_id}`、`.../runs`、`/api/v1/training/runs/{run_id}`、`.../previews/{filename}`（`Cache-Control: private`）、`/api/v1/training/architectures` 与 `/api/v1/training/workers` 全部强制要求登录凭证（未登录返回 `401 Unauthorized`），同时保留 `ib-modules` 容器节点的 Bearer/租约令牌通道不受影响。
     - `list_training_projects` 移除 `OR tp.is_public = TRUE` 越权可见分支，默认严格按当前登录用户过滤（`tp.created_by = viewer` 或 `cc_training_project_members` 显式成员；管理员默认同样展示「我的项目」，并可通过 `scope=all` 切换审计全部用户项目）；非项目归属用户访问他人训练项目、实验记录或验证预览图一律返回 `403 Forbidden`；私有发布的 AI 模型（`is_public = FALSE`）亦仅对发布者本人与管理员可见和可调用。

---

## #222 — 模型训练工作台细节打磨：用户授权联想下拉、项目头换样本集/换网络模型、恢复预测对比图与日志、算力资源独立 TAB
- **时间**：2026-12-28
- **议题**：完善授权给平台用户时的用户名搜索联想下拉、精简项目栏与绑定样本集栏按钮、新增「更换网络模型」入口、修复并显式化单次训练中间/最佳对比图与实时日志、并将算力资源提升为左侧栏独立 TAB。
- **核心结论与变更**：
  1. **样本集授权用户实时联想搜索下拉框（`#ss-grant-user-suggest`）**：在「样本集共享存储与引用授权管理」中选择「授权给平台用户」时，输入或聚焦用户名框实时查询 `/api/v1/users/directory?q=...`，采用零左右外边距贴边通栏列表展示匹配用户的姓名、`@username`、邮箱及 `创建人 / 已授权` 状态，支持鼠标点选与键盘 `↑ / ↓ / Enter / Esc` 选择。
  2. **左侧项目工具栏与项目头部按钮重构 + 新增「更换网络模型」**：
     - 移除左栏「训练项目」搜索工具栏中的「样本集」按钮，移除右侧项目头「绑定样本集」行中的「授权管理」按钮；
     - 在项目头同时回显当前「绑定样本集」与「默认网络模型」，右上角操作栏规范排列为 **`编辑项目 | 更换样本集 | 更换网络模型 | + 发起新训练`**；新增 `#modal-tr-arch-picker` 支持在线切换项目默认网络模型架构。
  3. **修复并升级单次训练「验证预测对比图」与「训练实时日志」展示**：
     - 修复 `.tr-run-scroll`（纵向 Flex 容器）内直接子级 `.tr-card` 因 `overflow: hidden` 未设 `flex-shrink: 0` 被压缩至 `0px` 高度以及已完成实验日志默认折叠隐藏的问题；
     - 在单次训练 KPI 状态条下方新增 **`收敛曲线与精度 | 验证预测对比图 (N) | 训练实时日志 (行数)`** 三子页签，直观展示各轮中间验证对比（`epoch_001.webp`…）与最佳权重对比（`best.webp`，支持滚轮无级放大）以及支持一键复制的 `train.log` 终端。
  4. **「算力资源」独立为左栏第 3 个一级 TAB（`训练项目 | AI 模型库 | 算力资源`）**：移除原左栏底部的折叠状态条，将「算力资源」作为左栏第 3 个 TAB 并与右侧 `#tr-worker-workspace`（集群 KPI、节点 GPU/显存进度条监控及本地/Docker GPU 容器接入命令复制）严格双向联动。

---

## #223 — 训练项目头部极简化（移除三枚冗余 TAG、样本集/网络结构分行对齐、右侧按钮顶部对齐）与左栏列表精简
- **时间**：2026-12-28
- **议题**：移除项目名称后方的三枚 TAG、将绑定样本集与网络结构拆分为对齐的两行、右侧操作按钮垂直靠上对齐，并将项目创建信息移至左侧项目列表第二行同时去掉左栏精度百分比 TAG。
- **核心结论与变更**：
  1. **项目头部减负与两行垂直对齐（`web/index.html` / `web/styles.css` / `web/training.js`）**：移除项目标题行右侧的 `@owner`、`★ 最佳精度` 与 `已发布模型` 三枚 TAG；将「绑定样本集」与「网络结构」拆入 `.tr-proj-resource-rows` 独立两行（固定标签列宽 `64px` 左对齐）；`.tr-proj-header` 改为 `align-items: flex-start` 使右侧按钮组垂直靠上与标题齐平。
  2. **左侧训练项目列表精简**：去掉列表项右上角的 `★ 20.7%` 最佳精度 TAG，并在第二行统一展示项目创建信息（`@创建人 · YYYY-MM-DD`）与实验次数。

---

## #224 — 单次训练顶栏恒高防跳变、去重实验标题与真正多选勾选叠加对比曲线
- **时间**：2026-12-28
- **议题**：切换不同训练记录时右侧上部高度跳动、标题与列表出现重复的 `Run #2 · segformer_b2`、以及左侧训练记录复选框无法同时勾选多项进行曲线对比。
- **核心结论与变更**：
  1. **右侧上部恒定高度零跳动（`web/styles.css`）**：将 `.tr-run-topbar` 锁定恒高 `62px`、标题行与超参行均锁定单行恒高（`20px` / `18px`，所有徽标统一 `20px` 等高），并将 `.tr-kpi-cell` 锁定恒高 `68px` 与显式行高，消除切换含/不含 `★ 项目最佳` 或 `已发布模型` 标签实验时的纵向抖动。
  2. **去重默认生成的实验标题（`web/training.js`）**：新增 `extractCustomRunNote(run)` 自动剥离后端缺省生成的 `Run #N · <arch_id>` 冗余名称，仅在用户填写了真实实验备注时附加显示，消除右侧标题 `Run #2 · Run #2 · segformer_b2` 与左侧列表 `segformer_b2 · Run #2 · segformer_...` 的重复。
  3. **训练记录自由多选勾选对比（`web/training.js` / `web/styles.css`）**：移除当前选中行复选框的 `disabled` 限制与切换行时自动清空勾选的副作用，支持自由多选勾选多条训练记录（如同时勾选 `Run #2` 与 `Run #1`）并独立点击任意行切换右侧主检视实验，实时在收敛曲线图中叠加对比曲线与色标。

---

## #225 — 任务分类徽标中文光学垂直居中与左侧列表摘要行跨中英字体基线对齐
- **时间**：2026-12-28
- **议题**：修复「地物分割」分类徽标文字在边框内偏上未垂直居中，以及下方 `@admin · 2026-12-28 · 实验 2 次` 三项因中英混排字体度量差异导致的上下错位。
- **核心结论与变更**：
  1. **任务分类徽标垂直居中（`web/styles.css`）**：`.ds-proj-task-badge` 原先继承以 `ImageBotIosevka` 为首的 `--font-sans`，浏览器以西文字体较大下伸部（descender）作为行盒支柱导致纯中文分类字形向上偏移约 `1.7px`；现改为 `display: inline-flex; align-items: center; height: 20px; line-height: 1` 并以中文无衬线字体栈作为徽标行盒支柱，上下留白严格对称。
  2. **摘要三项跨字体基线对齐（`web/styles.css` / `web/training.js`）**：将 `@admin`、`2026-12-28`、`实验 N 次` 拆分为统一行高（`line-height: 16px`）的 `.tr-meta-item`，外层 `.tr-side-item-meta` 改为 `align-items: baseline` 共享同一字形基线（英文与数字仍由 `ImageBotIosevka` 渲染），分隔符统一使用垂直居中的 `3×3px` 几何圆点 `.tr-meta-sep`。

---

## #226 — 移除单次训练冗余蓝色进度横条并改为「整行等分固定 TAB + 下方内容区独立滚动」
- **时间**：2026-12-28
- **议题**：移除五格 KPI 上方的冗余蓝色横条，并将下方三个检视 TAB 改为充满整行且固定不随内容滚走，仅让下方当前激活的 TAB 内容独立滚动。
- **核心结论与变更**：
  1. **删除冗余蓝色进度条（`web/index.html` / `web/styles.css` / `web/training.js`）**：移除 `.tr-progress-bar-slim`（轮次与百分比进度已由紧邻的五格 KPI 条完整展示）。
  2. **整行三等分固定 TAB 与下方内容区独立滚动**：将五格 KPI 状态条（`.tr-run-fixed-kpis`）与三等分整行通栏页签（`.tr-run-subtabs`，`grid-template-columns: repeat(3, minmax(0, 1fr))`）提取至滚动容器外部固定展示，仅下方的 `#tr-run-tab-scroll` 承载当前激活的 TAB 内容独立滚动，并消除了训练日志的双层嵌套滚动条。

---

## #227 — 训练项目头部上下分层：右侧按钮仅占「标题+摘要」两行高度，「绑定样本集」与「网络结构」各占独立全宽单行
- **时间**：2026-12-28
- **议题**：避免右侧四个操作按钮挤压下方「绑定样本集」与「网络结构」的横向空间导致折行，让右侧按钮仅与「标题 + 摘要」两行并排，下方两项各占全宽独立单行。
- **核心结论与变更**：
  1. **项目头部上下两层网格化（`web/index.html` / `web/styles.css` / `web/training.js`）**：上层 `.tr-proj-header-top` 左右并排承载「标题行 + 单行省略号摘要」与右侧 4 个操作按钮；下层 `.tr-proj-resource-rows` 占满 `100%` 全宽，「绑定样本集」（含划分徽标与「浏览切片」）与「网络结构」各自固定为不折行（`flex-wrap: nowrap`）的独立单行。


---

## #228 — 落地「动态模型注册 + `model-plugins` 插件目录热扫描 + 按节点能力认领」机制并集成 `YOLO26`（`yolo26m_obb` / `yolo26s_obb` / `yolo26m_hbb`）
- **时间**：2026-12-28
- **议题**：打通无需重编译 `cangling-catalog` 或重打 `ib-modules` 镜像即可扩展新神经网络架构的动态插件机制，并原生集成新一代无 NMS 端到端检测模型 `YOLO26`（`yolo26m_obb`、`yolo26s_obb`、`yolo26m_hbb`）。
- **核心结论与变更**：
  1. **原生集成 `YOLO26` 三款遥感检测架构（`ib-modules` + `catalog-core`）**：新增 `yolo26m_obb`（无 NMS 端到端有向旋转框主力）、`yolo26s_obb`（轻量极速旋转框普查）与 `yolo26m_hbb`（无 NMS 水平正框检测），升级通用 `resolve_ultralytics_init_model` 按「插件 `weights/` → 共享目录 `pretrained/` → `IB_WEIGHTS_DIR` → Ultralytics 8.4 原生 `yolo26*.yaml` → 内置离线兜底 YAML」多级解析，离线与在线环境均可 100% 稳定初始化训练与推理。
  2. **`model-plugins/` 双模式插件热扫描机制（`ib_modules/registry.py`）**：自动扫描 `${CATALOG_SHARED_AI_DIR}/model-plugins/`（及 `IB_PLUGINS_DIR`），同时支持**零代码声明式 `models.yaml` / `models.json`**（可直接扩展任意 `Ultralytics` / `SMP` / `timm` 模型变体）与 **`@register_model` Python 自定义网络模块（`*.py`）**，并在训练子进程（`train-run`）与 `:7609` 推理服务（`serve`）中同步热加载。
  3. **数据库动态架构注册表与按节点能力匹配领任务（迁移 `0035_dynamic_training_architectures.sql`）**：新增 `cc_training_architectures` 表，`ib-modules` Worker 在 `/heartbeat` 与 `/claim` 时自动上报 `architecture_specs` 与 `supported_archs`；`GET /api/v1/training/architectures` 自动归并内置架构、`cc_training_architectures` 动态记录与共享目录 `model-plugins/` 清单；`claim_next_queued_training_run` 增加 `r.arch_id = ANY($4)` 能力匹配过滤，防止旧版节点误领其不支持的新模型任务，并在前端「算力资源」与架构选择弹窗中展示「插件扩展」标识与插件挂载指引。


---

## #229 — 集成交互式 SVG 遥感神经网络结构拓扑可视化检视器（动态张量维度推导 + 模块遥感机理检视）
- **时间**：2026-12-28
- **议题**：为平台内置的四大类 16 款遥感网络（含 `YOLO26`、`UNet++ 双头`、`SegFormer`、`BIT` 等）、预置通用基座与 `model-plugins` 动态扩展模型提供图形化的网络结构展示。
- **核心结论与变更**：
  1. **模块化分层数据流拓扑与实时张量推导引擎（`web/arch_topology.js`）**：按 `INPUT 输入层 → BACKBONE 骨干特征金字塔 → NECK/FUSION 多尺度与跨期融合 → HEAD 解码预测头 → LOSS/OUTPUT 监督与地理输出` 五泳道绘制纯矢量 SVG 拓扑图（Primer 深/浅双主题 CSS 变量、全局 `border-radius: 0` 直角几何、`Iosevka` 等宽张量胶囊），自动代入当前项目绑定样本集或已发布模型契约的真实波段数 `C`、切片尺寸 `H×W` 与类别数 `K`，并支持实时切换规格观察全网络每一层 `[B, C, H, W]` 变化。
  2. **五处联动触发入口与无级缩放检视弹窗（`web/index.html` / `web/styles.css` / `web/training.js` / `web/app.js`）**：在项目头部「网络结构 → 查看结构图」、单次训练头部架构芯片、「更换网络模型」卡片、「发起新训练」卡片以及「AI 模型库 → 查看网络结构」全面打通；弹窗（`z-index: 74`，支持 `Esc` 逐层关闭）支持鼠标滚轮无级缩放、左键拖拽平移、点击任意功能块高亮出入向动态数据流并在右侧面板查看算子构成与遥感工程设计机理，同时支持在弹窗顶部直接横向对比切换模型并一键选用。


---

## #230 — 优化网络结构拓扑可视化对话框顶栏与契约控制条单行紧凑布局
- **时间**：2026-12-28
- **议题**：修复网络结构可视化弹窗中 `波段 C` / `切片 H×W` / `目标类 K` 标签因全局表单 `width: 100%` 样式挤压产生两行折行、契约栏掉入第二行以及浅色主题下右上角缩放浮块偏黑的问题。
- **核心结论与变更**：
  1. **契约控制条与标题栏单行紧凑化（`web/index.html` / `web/styles.css`）**：显式覆盖全局 `select, input[type="number"] { width: 100% }`，为 `波段 C`（`126px`）、`切片 H×W`（`108px`）、`类别 K`（`54px` 居中数字框）与标题栏 `切换架构`（`246px`）设定紧凑固定宽度，所有前置标签 `white-space: nowrap; flex-shrink: 0` 严禁竖向断行，整条 `.tr-topo-contract-bar` 稳定保持在 `38px` 单行内左右对齐。
  2. **精简重复文案与跨任务规格状态联动（`web/training.js`）**：移除契约栏左侧与弹窗标题/右侧详情重复的 `· 骨干: ...` 尾缀；当用户在弹窗内切换至其他任务大类的模型时自动将来源徽标由「已代入样本集」切换为「架构推荐规格」（手动修改参数时切换为「手动试算规格」）。
  3. **画布双主题缩放控件与节点防溢出裁剪（`web/styles.css` / `web/arch_topology.js`）**：将拓扑画布右上角 `.ssb-zoom-hud` 改为引用 Primer 双主题变量（`var(--bg-2)` / `var(--line)` / `var(--text)`），消除浅色主题白底上的突兀黑框，并为 SVG 节点增加 `clipPath` 与加宽泳道间距。


---

## #231 — 新增全平台统一 WebSocket 实时消息推送总线（`/api/v1/ws/events`），实现 `ib-modules` 算力上下线、训练曲线与入库流水线零延迟同步
- **时间**：2026-12-28
- **议题**：解决 `ib-modules` 算力节点启动上线或离线时前端 UI 未收到实时通知仍停留在旧状态的问题，统一建立服务端 WebSocket 实时事件推送通道。
- **核心结论与变更**：
  1. **服务端统一实时事件中枢（`crates/catalog-server/src/realtime_ws.rs` + `GET /api/v1/ws/events`）**：启用 `axum` 原生 `ws` 特性，基于 `tokio::sync::broadcast` 实现带会话身份校验与租户隔离的 `RealtimeEventHub`（公开入库事件对所有连接可见，算力/架构/样本集/模型事件仅向已登录会话推送，`training.run_updated` 严格按项目所有者或管理员过滤投递），内置 `25s` WebSocket Ping 保活。
  2. **算力上下线与插件目录状态机监控**：`ib-modules` 调用 `/heartbeat` 或 `/claim` 上线、认领任务或变更架构列表时零延迟广播 `training.worker_status` / `training.architectures_updated`；后台 `4s` 守护协程自动检测 `> 45s` 心跳超时的离线节点、`model-plugins/` 插件文件变动与超时僵尸任务，主动推送 `OFFLINE` 状态变更，并同步打通 `ingest.pipeline_updated` 入库流水线进度事件。
  3. **前端全局 WebSocket 总线与平滑节流更新（`web/app.js` / `web/training.js`）**：浏览器端维护单一自动重连 WebSocket 长连接（登录/登出时自动重握手升级会话身份），收到 `training.worker_status` 时内存即时刷新节点在线徽标与显存条并弹出上下线提示，收到 `training.run_updated` / `ingest.pipeline_updated` 时按 `180ms~350ms` 合并窗口丝滑刷新训练曲线、日志及入库队列。


---

## #232 — 模型训练顶部全宽通栏子页签升级与算力资源右侧纵向滚动修复

- **时间**：2026-12-28
- **议题**：
  1. 将「模型训练」模块原先挤压在左侧栏内的三项 TAB（`训练项目 | AI 模型库 | 算力资源`）改为横跨整个模型训练工作区顶部的一整行通栏 TAB，选中后在下方双栏区域分别展示对应内容。
  2. 修复「算力资源」右侧详情与接入说明区域无法显示纵向滚动条、卡片内容被弹性压缩裁切的问题。
- **核心结论与变更**：
  1. **顶部全宽三等分通栏子页签（`#tr-top-subtabs` + `.shell.mode-training`）**：将 `#tr-top-subtabs` 提升为 `#app-shell` 的顶行全宽子级（`grid-column: 1 / -1; grid-row: 1; height: 36px; grid-template-columns: repeat(3, minmax(0, 1fr))`，统一 `1px solid var(--line)` 结构分割线与底部 `2px` 激活色条）；下方第二行（`grid-row: 2`）完整承载 `312px` 左侧筛选列表栏与右侧主工作台（选中 `训练项目`、`AI 模型库` 或 `算力资源` 时双栏同步切换展示），底层三维地球 `main.map-stage` 保持隐藏保活不重建。
  2. **修复算力资源与 AI 模型库右侧面板纵向滚动条（`.tr-model-body > * { flex-shrink: 0 }`）**：由于 `.tr-card` 设置了 `overflow: hidden`，在列向 Flex 容器 `.tr-model-body` 中默认 `min-height: auto` 退化为 `0` 导致卡片被纵向挤压截断而不触发容器溢出滚动；显式为 `.tr-model-body > *` 补充 `flex-shrink: 0` 并规范 `.tr-model-workspace` / `.tr-model-body` 的 `flex: 1 1 0%; min-height: 0; overflow-y: auto;`，使算力指标条、节点详情、启动命令与插件扩展说明卡片保持完整高度并出现顺畅的纵向滚动条。


---

## #233 — 模型训练顶部通栏子页签按内容宽度排列与左侧训练项目列表收起/展开按钮

- **时间**：2026-12-28
- **议题**：
  1. 模型训练顶部子页签栏占据整行宽度，但每个 TAB 项不做三等分拉伸，按实际内容确定宽度靠左排列。
  2. 在顶部「训练项目」TAB 右侧紧邻添加「收起 / 展开」按钮，控制左侧 `312px` 训练项目列表栏的收起与展开，使右侧实验记录对比与收敛曲线工作台可铺满全宽。
- **核心结论与变更**：
  1. **通栏底条 + 按内容自适应 TAB 宽度（`.tr-top-subtabs`）**：外层 `#tr-top-subtabs` 保持 `grid-column: 1 / -1; width: 100%; border-bottom: 1px solid var(--line)` 占据整行，内部改为 `display: flex; justify-content: flex-start`，各 `.tr-side-subtab` 采用 `width: auto; flex: 0 0 auto; padding: 0 18px; border-right: 1px solid var(--line)` 按实际文字与计数徽标自适应紧凑宽度。
  2. **左侧训练项目栏一键收起/展开（`#btn-tr-toggle-projects-sidebar` + `.tr-projects-collapsed`）**：紧跟在「训练项目」子 TAB 右侧新增等高分栏收起/展开按钮（配备侧栏开合指示 SVG 图标与 `收起` / `展开` 文案，切换时无水平位移）；收起时 `#app-shell.mode-training.tr-projects-collapsed` 自动隐藏左侧 `312px` 项目列表并将右侧训练工作台扩展至全宽，同时在下一动画帧自适应重绘高分屏 Loss 与验证精度 Canvas 曲线；切换至「AI 模型库」或「算力资源」时自动恢复双栏列表展示，互不干扰。


---

## #234 — 修复孤儿训练任务长时间僵死（2h 租约）及回收后缺少 WebSocket 反馈问题

- **时间**：2026-12-29
- **议题**：检查已运行的 `ib-modules` 训练任务为何停留在 `RUNNING` 状态不再推进且前端无消息反馈。
- **根因定位**：
  1. `Run #3`（`211b5dc1-...`）在早期迭代重启 `ib-modules` 进程时被中断成为孤儿任务，但 `TRAIN_LEASE_TTL_SECS` 被硬编码为 `7200` 秒（2 小时），且 `upsert_ai_worker_heartbeat` 未结合同一 `worker_id` 新上报的 `active_run_id = NULL` 即时判定旧任务已死亡，导致孤儿任务在库中僵死 2 小时。
  2. `upsert_ai_worker_heartbeat` 回收超时任务时未返回受影响行，服务端未向前端广播 `training.run_updated` WebSocket 事件，页面不会自动刷新状态。
  3. `trainer.py` 在加载样本集与构建预训练骨干期间未通过 `on_event` 推送阶段日志，首轮 Epoch 前前端无进度反馈。
- **核心修复**：
  1. **租约与鉴权分离 + 节点重启即时回收（`training_pg.rs` / `training_api.rs` / `realtime_ws.rs`）**：将心跳租约 `TRAIN_HEARTBEAT_LEASE_SECS` 缩短为 `90s`（签名令牌 `TRAIN_TOKEN_TTL_SECS` 保持 `86400s`），每次 5s 节点心跳自动为 `active_run_id` 续期 90s（长 Epoch 永不误判超时）；当同一 `worker_id` 上报空闲或切换任务超过 `15s` 时立即将残留孤儿任务标记为 `FAILED` 并通过 WebSocket 实时推送 `training.run_updated`；后台 4s 巡检协程 `spawn_realtime_watchdog` 同步调用 `reclaim_expired_training_runs()` 兜底回收失联节点任务并广播。
  2. **训练启动阶段实时回传日志（`ib-modules` `trainer.py` / `worker_daemon.py`）**：在样本集加载完成、模型就绪进入训练循环时即刻通过 `on_event` 推送 `progress_pct` 与日志行；修复 FP16 梯度溢出时 `scheduler.step()` 先于 `optimizer.step()` 的 PyTorch 警告，并在 `worker_daemon.py` 中校验 `/complete` 回调状态码。


---

## #235 — 未登录全量展示顶栏主 TAB（点击验证登录并自动跳转）与训练项目数字后内嵌收起/展开图标按钮

- **时间**：2026-12-29
- **议题**：
  1. 未登录状态下顶栏主 TAB 菜单全部展示（不再隐藏「模型训练」），点击需登录的 TAB 时触发登录验证并在登录成功后自动跳转进入。
  2. 将左侧训练项目列表的收起/展开按钮内嵌到「训练项目」TAB 的计数徽标之后，避免独立占格像第四个页签。
- **核心结论与变更**：
  1. **主 TAB 常显 + 登录拦截自动回跳（`index.html` / `app.js` / `design/07-ui-design-guidelines.md`）**：移除 `#nav-tab-training` 的未登录隐藏逻辑；在 `switchTab("training")` 中拦截未登录点击并记录 `state.pendingTabAfterLogin = "training"`，登录弹窗验证成功后自动调用 `switchTab(pendingTab)` 跳转进入。
  2. **内嵌「训练项目」数字后的 `22×22` 收起/展开图标按钮（`index.html` / `styles.css` / `training.js`）**：将 `#tr-subtab-group-projects` 统一为单一 TAB 单元格（共用激活态底色与底部蓝条，仅在右侧与「AI 模型库」间保留一根 `1px solid var(--line)` 分割线），`#btn-tr-toggle-projects-sidebar` 紧随 `#tr-count-projects` 数字徽标之后以紧凑 `22×22` 图标按钮呈现。


---

## #236 — 精简新建/编辑数据集表单并升级「数据集用途」预设下拉框

- **时间**：2026-12-29
- **议题**：数据集与样本工程已彻底解耦，移除新建/编辑数据集弹窗中早期遗留的切片尺寸与重叠宽度输入，将自由文本「任务用途」优化为面向影像资产管理的「数据集用途」下拉预设。
- **核心结论与变更**：
  1. 移除 `#modal-dataset` 与 `#modal-edit-dataset` 中的 `训练小图尺寸 (像素)`、`相邻重叠宽度 (像素)` 表单项（后端 API 兼容默认 `patch_spec` 且编辑时不覆盖历史值）。
  2. 将 `#ds-task` / `#edit-ds-task` 升级为标准 `<select>` 下拉框（`区域底图镶嵌`、`多时相变化监测`、`遥感专题解译`、`AI 样本底图源`、`应急与灾害监测`、`其他归档影像`），编辑历史数据集时自动兼容保留原有旧值选项；同步优化示例与锁定提示文案。


---

## #237 — 「打开数据集」选择器移除行内编辑/删除按钮并优化列表排版与等高检索栏

- **时间**：2026-12-29
- **议题**：移除「打开数据集」对话框每行右侧的编辑与删除按钮（统一收口至打开后的左侧数据集详情卡操作），并同步优化选择器整体视觉层级与对齐。
- **核心结论与变更**：
  1. **移除行内编辑/删除图标（`app.js`）**：清理 `renderModelDatasetsList` 中的编辑与删除按钮，聚焦高效检索与点选打开。
  2. **检索栏同行等高与双行信息重构（`styles.css` / `app.js`）**：将顶部「全部 / 我的」范围切换按钮高度由 `24px` 统一对齐至 `var(--control-h)`（`30px`）与搜索框严格等高；第一行呈现「锁定图标 + 名称 + 用途标签 + 创建日期 / 已打开标识」，第二行去除繁杂小图标，以等宽编码、`N 景 · 体积`、区划覆盖度、`@创建人` 及 `开放/私有` 徽标清晰分层展示，弹窗宽度适度拓宽至 `630px`。


---

## #238 — 优化新建/编辑模型训练项目弹窗布局（加宽、同行等高样本集选择、精简底部说明）

- **时间**：2026-12-29
- **议题**：加宽「新建/编辑模型训练项目」弹窗（`#modal-tr-project`），将「检索选择样本集」按钮与只读输入框并排置于同一行并删除底部冗长说明。
- **核心结论与变更**：
  1. 弹窗宽度由 `560px` 拓宽至 `min(680px, 94vw)`，精简「项目标识码（留空自动生成）」标签避免换行错位，使第一行左右输入框严格水平对齐。
  2. 新增 `.tr-proj-ss-row` 将 `#inp-tr-proj-ss-display` 与 `#btn-tr-proj-pick-ss` 并排同行且严格等高（`var(--control-h)` = `30px`）。
  3. 删除底部账号隔离说明段落，整体表单更紧凑清爽。


---

## #239 — 精简训练项目头部展示（项目说明收口为标题悬停 Tip、去除样本集/网络结构描边底色与切分 TAG）

- **时间**：2026-12-29
- **议题**：精简模型训练项目头部区域：将项目说明改为项目标题的 `title` 悬停提示；将「绑定样本集」改名为「样本集」并移除其后的训练/验证 TAG；样本集与网络结构描述文字去掉边框与背景。
- **核心结论与变更**：
  1. 移除 `#tr-proj-desc` 独立行，将 `proj.description` 绑定至 `#tr-proj-title` / `#tr-proj-code` 的 `title` 提示，进一步压缩头部纵向占用高度。
  2. 将标签 `绑定样本集` 改为 `样本集`（`.tr-bound-ss-label` 统一 `min-width: 56px` 与 `网络结构` 左对齐），移除 `#tr-bound-ss-splits` 训练/验证切分标签，并将 `.tr-bound-ss-info` 改为无边框透明底纯文本样式。


---

## #240 — 样本集列表接口与「浏览样本集」左栏新增后端分页与关键字检索

- **时间**：2026-12-29
- **议题**：为「浏览样本集」左侧列表及后端 `GET /api/v1/model/sample-sets` 增加分页查询能力。
- **核心结论与变更**：
  1. **后端分页与模糊搜索（`training_pg.rs` / `training_api.rs`）**：新增 `list_sample_sets_paged` 并在 `GET /api/v1/model/sample-sets` 中支持 `page`、`page_size`（`1..=100`，默认 `12`）、`q`（按名称/编码/来源工程/创建人 `ILIKE` 检索）与 `task_type` 参数，返回 `total`、`page`、`page_size`、`total_pages`；不传 `page`/`page_size` 时完全向后兼容原有全量返回。
  2. **「浏览样本集」左栏分页条（`index.html` / `styles.css` / `app.js`）**：左栏底部新增 `#ssb-set-pagination`（`共 N 个 · 第 X / Y 页` + `上一页` / `下一页`，与右侧切片分页底栏对齐）；输入关键词（`200ms` 防抖）或切换任务分类时自动重置回第 1 页并触发服务端分页查询。


---

## #241 — 原生像素 GSD 对齐、重叠去缝与异步全图 AI 解译架构设计

- **时间**：2026-12-29
- **议题**：解决当前按 `max_tiles` 等分大幅面导致的尺度域偏移（GSD 不匹配）、无重叠拼缝与同步 HTTP 阻塞超时问题，先完成架构设计。
- **核心结论与变更**：
  - 新增设计文档 [`design/09-native-gsd-sliding-window-inference.md`](./09-native-gsd-sliding-window-inference.md)：
    1. 按模型训练 GSD（`target_gsd_m`）或影像原生 GSD 锁定物理滑窗尺寸，结合 `64px/128px` 重叠步长、Footprint/NoData 空块剪枝、中心核区裁剪、`unary_union` 跨块融合与 OBB/HBB 全局 NMS，消除尺度偏差与拼缝。
    2. 复用 `cc_ai_inference_jobs` 与 `ib-modules` Worker 租约认领机制，将数据集解译改造为异步队列（`202 Accepted`）+ WebSocket `dataset.ai_inference_updated` 实时进度推送与平滑急停。
    3. 前端解译弹窗升级为「当前地球视野 / 地图框选 AOI / 整个数据集全幅面」三选一 + GSD 尺度比对与实时分块/耗时预估，并在「解译成果」页签顶部实时展示进度条与完成后自动叠加。


---

## #242 — 落地原生像素 GSD 对齐、重叠去缝与异步 WebSocket 进度全图 AI 解译

- **时间**：2026-12-29
- **议题**：按 [`design/09-native-gsd-sliding-window-inference.md`](./09-native-gsd-sliding-window-inference.md) 完成 Phase 1~3 全栈实现与联调。
- **核心结论与变更**：
  1. **Phase 1（后端异步解译队列与 WebSocket 实时推送）**：在 `training_pg.rs` / `training_api.rs` / `realtime_ws.rs` 落地 `POST /api/v1/model/datasets/{code}/ai-infer`（`202 Accepted` 异步入队）、`GET .../ai-infer/jobs`、`POST /api/v1/ai-inference/jobs/{claim,progress,complete,stop}`、Watchdog 租约超时自动回收与 `dataset.ai_inference_updated` 主题广播。
  2. **Phase 2（`ib-modules` 原生 GSD 重叠滑窗与去缝引擎）**：升级 `inferencer.py` 与 `worker_daemon.py`，实现按模型/影像原生 GSD 锁定物理滑窗、Footprint 空块剪枝、内部重叠核区裁剪、`shapely.unary_union` 跨块无缝融合、OBB/HBB 地理空间 NMS 去重以及每 `4` 块/`1.5s` 流式进度与急停回传。
  3. **Phase 3（前端弹窗与实时进度条）**：升级 `#modal-ds-ai-infer`（当前地球视野 / 地图框选 AOI / 整个数据集全幅面 + 模型/影像 GSD 尺度比对与实时分块估算 + 重叠去缝边距选择），并在数据集卡片「解译成果」页签顶部展示进行中任务的实时进度条与「停止」按钮，完成后自动刷新并叠加新矢量图层。


---

## #243 — 优化原生解译弹窗：连体按钮组、可调滑窗切片尺寸与放开大任务提交限制

- **时间**：2026-12-29
- **议题**：
  1. 解译空间范围三项切换改为单行连体边框按钮组（避免原 2 列网格导致第三项换行）。
  2. 支持用户自主选择滑窗切片尺寸（`256 / 512 / 1024 / 2048 px`），大幅面全图解译可增大切片显著减少块数与耗时。
  3. 取消 `> 4096` 块禁止提交的硬阻断，改为大范围异步后台任务提示（支持随时点击「停止」中止）。
- **核心结论与变更**：
  1. 新增 `.ds-infer-aoi-group` / `.ds-infer-aoi-btn` 单行三等分连体按钮组，与「AI 全图解译 | + 上传成果」风格完全一致。
  2. 前端与后端（`training_api.rs`）新增 `patch_size` 可选覆盖参数（`128 ~ 2048 px`），切换模型时默认回填模型训练切片尺寸，并支持实时重算预计分块数与耗时。
  3. 移除前后端 `4096` 块硬性报错阻断，大范围任务仅显示非阻塞提示并允许正常入队异步执行。


---

## #244 — 「打开数据集」列表升级为「最近打开时间优先 + 创建日期次序」排序

- **时间**：2026-12-29
- **议题**：优化「打开数据集」弹窗的默认排序，优先展示当前用户最近打开使用过的数据集，其余未打开过的按创建日期倒序排列。
- **核心结论与变更**：
  - 在 `app.js` 中按用户账号隔离记录最近打开时间戳（`cangling_catalog_recent_datasets_v1:<username>`，最多保留最近 200 条）；`activateDatasetMosaic` 打开数据集时自动刷新时间戳，`renderDatasetsListAndPagination` 按 `最近打开时间 DESC -> 创建时间 DESC` 双级排序。

---

## #245 — 固定数据集 AI 解译弹窗估算区域高度防止切换范围跳动

- **时间**：2026-12-29
- **议题**：在「数据集 AI 智能解译（原生分辨率）」弹窗中切换「当前地球视野 / 地图框选 AOI / 整个数据集全幅面」时，弹窗高度随估算与提示文案行数变化而上下跳动。
- **核心结论与变更**：
  1. **锁定估算信息栏固定高度**（`styles.css`）：为 `.ds-ai-infer-gsd-bar` 设定固定高度 `height: 98px`（`min-height/max-height: 98px; overflow-y: auto; justify-content: flex-start; flex-shrink: 0`），确保切换任意解译空间范围、切片尺寸或触发大范围/尺度提醒时，弹窗整体尺寸与上方指标行位置均保持稳定不跳动。
  2. **静态资源版本更新**（`index.html`）：更新 `/ui/styles.css?v=257`。

---

## #246 — 修复 `ib-modules` 滑窗推理未透传 `patch_size` 的 Bug 并启用 FP16 与显存保护

- **时间**：2026-12-29
- **议题**：保留前端 `256/512/1024/2048px` 滑窗切片选项以适配未来大显存 GPU，修复后端 `infer_window_with_published_model()` 忽略用户所选 `patch_size` 而回退到训练 `meta["img_size"]` 导致大窗口被下采样破坏原生 GSD 对齐的 Bug。
- **核心结论与变更**：
  1. **透传 `infer_img_size=patch_px`**（`ib-modules/ib_modules/engine/inferencer.py`）：`infer_dataset_native_sliding_window()` 将用户选择的 `patch_px` 透传给 `infer_window_with_published_model()`；分割、检测、变化检测及内置基座均按真实 `patch_px` 读取 1:1 原生像素进行推理（场景分类保持模型固定 `meta["img_size"]`），并按面积比例同步放宽单片目标/多边形数量上限。
  2. **CUDA FP16 自动混合精度与 OOM 友好提示**：PyTorch 推理阶段在 CUDA 上启用 `torch.amp.autocast("cuda", dtype=torch.float16)` 降低显存占用；捕获 CUDA OOM 后自动清理显存缓存并返回中文可操作提示。

---

## #247 — 优化数据集「解译」成果列表行布局

- **时间**：2026-12-29
- **议题**：数据集浮卡「解译」Tab 列表中，较长的模型名称徽章与成果标题挤在同一行且不截断，导致标题被挤压折成多行竖排、模型徽章溢出右侧并遮挡定位/下载/删除按钮。
- **核心结论与变更**：
  1. **重构为三层防溢出结构**（`app.js` / `styles.css`）：
     - 左侧图层显隐眼睛按钮 `.ds-eye-btn` 顶部对齐首行；
     - 首行 `.ds-infer-head`：左侧单行省略标题 `.ds-infer-title`（悬停 `title` 提示完整名称）+ 右侧固定不挤压的操作按钮组 `.ds-row-actions`；
     - 次行 `.ds-infer-tags`：承载格式徽章（`矢量图斑`/`栅格掩膜`）与支持单行省略截断的模型徽章 `.ds-badge-mini.is-model`（悬停显示完整模型名）；
     - 末行 `.ds-infer-sub-line`：完整通栏展示图斑数、面积、文件大小与生成时间。
  2. **静态资源版本更新**（`index.html`）：更新 `/ui/styles.css?v=258` 与 `/ui/app.js?v=261`。

---

## #248 — 修复矢量解译 GeoJSON 拉取失败（含 0 图斑空结果）并将主标题「数据资产」更名为「影像工厂」

- **时间**：2026-12-29
- **议题**：
  1. 点击解译成果（含 0 图斑空 GeoJSON 结果）眼睛按钮叠加图层时弹出「拉取矢量解译 GeoJSON 失败」；
  2. 将前端主品牌标题「数据资产」统一更名为「影像工厂」。
- **核心结论与变更**：
  1. **修复同源相对路径与凭据拉取**（`app.js`）：后端早已为 0 图斑成果正确落盘 `{"type":"FeatureCollection","features":[]}`（42 B），前端报错是因为 `toggleDatasetAssetOverlay()` 与下载链接优先使用了后端拼出的绝对 `downloadUrl`（`http://127.0.0.1:7605/...`），在通过 `localhost`/局域网 IP/代理域名访问时触发跨源且未携带 `credentials: "same-origin"`。现统一改为同源相对路径 `/api/v1/model/datasets/{code}/assets/{id}/download` + `{ credentials: "same-origin" }`，并在 0 图斑空结果加载成功时友好提示「已加载解译结果（共 0 个图斑，空结果）」。
  2. **品牌更名「影像工厂」**（`index.html` / `app.js`）：同步更新页面 `<title>`、顶栏 `<h1>`、登录弹窗标题及系统状态面板服务名称为「影像工厂」，并更新 `/ui/app.js?v=262`。

---

## #249 — 导入武汉大学 LoveDA 中国农田 0.6m 耕地地块分割样本集（200 张）

- **时间**：2026-12-29
- **议题**：面向 GF-7（0.65m）耕地地块分割预训练与泛化验证，下载公开亚米级中国农村耕地分割样本并组装为平台标准样本集。
- **核心结论与变更**：
  1. **新增导入脚本**（`scripts/import_loveda_farmland.py`）：从 HuggingFace `chloechia/loveda` 并发筛选耕地像素占比 `18%–90%` 的高代表性中国农村切片，共采集 **160 张训练 + 40 张验证 = 200 张切片**（102.0 MB）。
  2. **1:1 尺度对齐与双头边界掩膜**：将原始 `1024×1024 @ 0.30m` 重采样至 `512×512 @ 0.60m`（与 GF-7 `0.65m` 几乎 1:1 对齐），重映射为二分类耕地掩膜（`1=旱地耕地 dry_farmland (id=12)`，`0=背景`，`255=Ignore`）并自动提取 3×3 形态学地块边界掩膜（`boundaries/`），可直接用于 `SegFormer-B2` / `UNet++ ConvNeXt 双头` / `UPerNet` / `DeepLabV3+` 训练。
  3. **入库注册**：写入 `test/runtime-data/ai-shared/sample-sets/openrs-loveda-farmland_v1/` 并注册为公开 `READY` 样本集 `openrs-loveda-farmland (v1)`，已通过 API 校验。

---

## #250 — 修复 AI 解译前端 WebSocket 进度丢失与 S3 COG 无法被算力节点读取的双重 Bug

- **时间**：2026-12-29
- **议题**：提交异步原生分辨率 AI 解译任务后，前端进度卡片始终停留在「排队等待算力节点」收不到实时进度消息；且 2600 块滑窗仅用 5 秒便以 `0 图斑` 结束。
- **核心结论与变更**：
  1. **修复前端 WS 事件变量名笔误**（`training.js`）：`handleRealtimeEvent()` 内解构变量名为 `p`，但处理 `dataset.ai_inference_updated` 时误写为未定义的 `payload`，导致每条实时进度推送均抛出 `ReferenceError` 而中断更新。已修正为 `handleDatasetInferRealtimeEvent(p)`，并同步更新 `training.js?v=243`、`app.js?v=263`。
  2. **修复 S3 COG 路径无法被独立算力节点读取的 Bug**（`training_api.rs` / `ib-modules/ib_modules/models/foundation.py`）：此前 `api_claim_ai_inference_job()` 直接下发 `/vsis3/...`，独立算力节点无 S3 凭据导致 `rasterio.open` 全部静默失败、2600 块被空跳过（0 图斑）。现改为对 `s3://` 资产下发 4 小时预签名 `/vsicurl/{presigned_url}`，并在 `ib-modules` `warp_mosaic_bands()` 中配置 `rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", CPL_VSIL_CURL_USE_HEAD="NO", GDAL_HTTP_PROXY="")`，无需在 Worker 暴露任何 S3 密钥即可按 Range 高速读取云端 COG 原图。

---

## #251 — 自动清理历史失败解译任务卡片并提升地图矢量图斑渲染上限

- **时间**：2026-12-29
- **议题**：新的原生分辨率 AI 解译成功完成后（如提取 3644 个耕地图斑），旧的 `FAILED` 任务卡片仍残留在新结果上方；且前端单层矢量渲染上限 `2500` 会截断大范围解译结果。
- **核心结论与变更**：
  1. **历史失败卡片自动收起**（`training.js`）：`renderDatasetAiInferJobsBox()` 改为仅展示活跃任务（`QUEUED/RUNNING/STOPPING`），且仅当最新一条记录本身为 `FAILED` 时才展示失败提示，一旦有新任务提交或成功完成即自动隐藏历史失败卡片。
  2. **提升解译图斑渲染上限**（`app.js`）：将 `buildDatasetInferenceAndSampleVectorLayers()` 的 `maxRender` 由 `2500` 提升至 `12000`，确保数千级耕地图斑完整呈现。
  3. **静态资源版本更新**（`index.html` / `app.js`）：更新 `training.js?v=244`、`app.js?v=264`。

---

## #252 — 为大规模 AI 解译矢量图斑增加视口裁剪、LOD 抽稀与 WebGL 顶点数预算保护

- **时间**：2026-12-29
- **议题**：打开 `3644 图斑`（11.1 MB、35.7 万顶点、974 个带孔多边形）的矢量解译成果时，直接整体送入 `ImageBot Earth` 触发 WebGL/WASM 矢量缓冲上限导致地球上看不到任何图斑。
- **核心结论与变更**：
  1. **首次加载预建空间包围盒与面积索引**（`app.js`）：新增 `computeGeojsonFeatureBbox()` 与 `getPreparedInferenceFeatures()`，按面积降序预排图斑，远景优先显示主要大地块、近景按视口完整呈现所有细碎图斑。
  2. **视口裁剪 + 随视距自适应 LOD + 顶点数预算**（`app.js`）：在 `buildDatasetInferenceAndSampleVectorLayers()` 中按 `clipBox` 剔除视口外图斑，按相机高度动态抽稀多边形顶点数（`20 / 36 / 72 / 140` 顶点/图斑，高空 `> 8 km` 自动忽略亚像素内孔），并将单色层总顶点数稳定控制在 `22,000` 以内，彻底避免 WebGL `Uint16` 缓冲溢出并保持流畅帧率；同时微调填充不透明度至 `0.28` 提升绿地叠加辨识度。
  3. **静态资源版本更新**（`index.html`）：更新 `/ui/app.js?v=265`。

---

## #253 — 修复 AI 解译矢量多边形顺时针绕序（CW）导致三维地球背面剔除不可见的问题

- **时间**：2026-12-29
- **议题**：打开 `3644 图斑` 矢量解译成果开关后地球上仍看不到结果。经核查发现全部 3644 个多边形外环均为顺时针绕序（CW=100%, CCW=0%），原因是 `cv2.findContours` 像素坐标 Y 轴向下映射到地理纬度向上时发生翻转，触发三维地球 WebGL 背面剔除；且开启结果开关时未自动定位到成果空间范围。
- **核心结论与变更**：
  1. **前端自动归一化为 RFC 7946 逆时针绕序（CCW）**（`app.js`）：新增 `signedRingArea()`、`orientLinearRing()`、`normalizeGeojsonPolygonWinding()`，加载解译 GeoJSON 时自动将所有外环统一转为 CCW、内孔转为 CW，并将填充不透明度提升至 `0.32`、描边 `1.0`。
  2. **打开图层自动定位至成果范围**（`app.js`）：在 `toggleDatasetAssetOverlay()` 中交互式开启矢量解译图层时，若资产带有 `bbox`，自动调用 `flyEarthToSampleOrAssetBbox(asset.bbox)` 飞至成果区域。
  3. **静态资源版本更新**（`index.html`）：更新 `/ui/app.js?v=266`。

---

## #254 — 适配 ImageBot Earth WASM 填充与网格预算上限并增加纯描边自动降级

- **时间**：2026-12-29
- **议题**：核查 `ImageBot Earth` WASM 发现其内置 `polygon fill budget exceeded` / `GeoJSON mesh limit exceeded` / `polygon triangulation failed` 硬限制，22,000 顶点的大规模解译图斑触发该异常导致整个 `vector_scene` 被拒（连带区划蓝线与景框黄线一并消失）。
- **核心结论与变更**：
  1. **紧贴可见屏幕裁剪 + 严格网格预算**（`app.js`）：解译图层采用紧贴屏幕的裁剪框（`0.42× clipBox`），总预算控制在 `4,200` 顶点 / `240` 图斑以内、统一剥离复杂内孔并抽稀重排为 CCW，避免触发 `earcutr` 剖分失败与 WASM 填充预算超限。
  2. **自动降级兜底**（`app.js`）：`syncEarthVectorScene()` 捕获 `earth.setVectorScene()` 异常时，自动将 `ds-infer-vec-*` 降级为无填充纯描边模式（`fillOpacity: 0.0`）重试，保证解译图斑必然可见且绝不牵连其他矢量图层。
  3. **静态资源版本更新**（`index.html`）：更新 `/ui/app.js?v=267`。

---

## #255 — 升级大规模 AI 解译成果为 PostGIS 空间主库 + 视口流式抽稀 + MVT 矢量瓦片 + GPKG/FGB 导出与在线修编

- **时间**：2026-12-29
- **议题**：按工业级 GIS 分层存储思路升级大范围 AI 解译矢量成果，彻底告别浏览器整包拉取十余 MB GeoJSON，并支持在线修编与桌面 GIS（QGIS/ArcGIS）多格式导出。
- **核心结论与变更**：
  1. **设计文档与迁移 `0036`**（`design/10-postgis-inference-features.md`、`migrations/0036_postgis_inference_features.sql`）：新建 `cc_inference_features`（`GEOMETRY(MultiPolygon, 4326)` + `idx_cc_inf_feat_geom_gist` + `idx_cc_inf_feat_asset_area`），入库强制 `ST_MakeValid` + `ST_ForcePolygonCCW` + 椭球面积 `ST_Area(::geography)`。
  2. **PostGIS 存储层与存量懒回填**（`training_pg.rs`、`training_api.rs`）：
     - 解译完成时自动批量写入 `cc_inference_features`；存量历史 GeoJSON 资产首次访问时自动从 S3/POSIX 懒回填至 PostGIS；
     - 新增 `GET .../assets/{id}/features`（视口 GiST 索引查询 + `ST_SimplifyPreserveTopology` 服务端 LOD 抽稀 + 可选去内孔）；
     - 新增 `GET /tiles/dataset-asset-mvt/{code}/{id}/{z}/{x}/{y}.pbf`（PostGIS 原生 `ST_AsMVT` 矢量瓦片）；
     - 新增 `PATCH/DELETE .../assets/{id}/features/{fid}`（单图斑在线改类/修编/删误检并同步更新 `feature_count`）；
     - 新增 `GET .../assets/{id}/export?format=geojson|gpkg|fgb`（借助 `ogr2ogr` 实时导出 GeoPackage `.gpkg` / FlatGeobuf `.fgb` / 最新修编版 GeoJSON）。
  3. **前端视口流式加载与快捷修编**（`app.js`、`index.html`）：点击 👁 开关改为按视口防抖流式请求 `/features`（单次仅 ~30–100 KB），成果行新增一键 `GPKG` 导出按钮，地图点选提示条新增「删除图斑」在线修编按钮，更新 `/ui/app.js?v=268`。

---

## #256 — 为 8-bit RGB 模型推理 16-bit 高分原图增加 2%–98% 百分位辐射拉伸对齐

- **时间**：2026-12-29
- **议题**：使用 8-bit RGB 样本（如 LoveDA）训练的分割/检测模型直接推理 16-bit GF-7 原图时，按固定高分母归一化会导致画面整体发暗、田埂对比度偏低，出现明显域偏移。
- **核心结论与变更**：
  1. **逐波段 2%–98% 线性拉伸对齐**（`ib-modules/ib_modules/engine/inferencer.py`）：在 `_prepare_window_tensor()` 中，当模型为 `rgb_8bit` 且输入 COG 为 16-bit（`p99.5 > 255`）时，基于有效像元按波段计算 `[p2, p98]` 并线性映射至 `[0.0, 1.0]`（含最小动态跨度保护防暗区噪声放大），与前端影像渲染对比度保持一致；`multiband_16bit` 原生多光谱模型保持原有 16-bit 辐射归一化不变。
  2. 已重启 `ib-modules` 算力节点生效。

---

## #257 — 修复重复解译覆盖旧成果的问题并新增可删除的「解译任务列表」

- **时间**：2026-12-29
- **议题**：同一数据集使用同一模型再次提交 AI 解译时，旧解译成果被覆盖消失；且缺少可查看并删除历史解译任务的列表。
- **核心结论与变更**：
  1. **每次解译生成独立成果记录**（`training_api.rs`）：默认 `version_tag`（`asset_key`）由 `{model.code}-{model.version}` 升级为带精确时间戳 `{model.code}-{model.version}-YYYYMMDDHHMMSS`，避免 `upsert_dataset_asset` 触发同 key 覆盖，历次解译成果全部保留在「解译」列表中供独立显隐对比与删除。
  2. **新增删除解译任务接口与可折叠任务列表**（`training_pg.rs`、`training_api.rs`、`training.js`、`styles.css`）：新增 `DELETE /api/v1/ai-inference/jobs/{job_id}`（支持删除已完成/失败/已停止任务）；在数据集「解译」面板顶部展示运行中任务卡片及可展开的「解译任务列表 (N)」，每条记录显示状态徽章、分块数、图斑数、时间与「删除」按钮。
  3. **静态资源版本更新**（`index.html` / `app.js`）：更新 `styles.css?v=259`、`training.js?v=245`、`app.js?v=269`。

---

## #258 — 通过动态插件机制接入 SAM2.1 Hiera-UNet LoRA 并编写模型插件接入指南

- **时间**：2026-12-29
- **议题**：以 Meta SAM 2.1 为基础分割底座进行 LoRA 少样本微调，并借此沉淀完整的动态模型插件接入规范文档。
- **核心结论与变更**：
  1. **动态插件接入 `sam2_hiera_unet_lora`**（`test/runtime-data/ai-shared/model-plugins/sam2_hiera_unet_lora.py`）：
     - 1:1 映射加载本地 `sam2.1_b.pt` 全部 298 个 Hiera-Base+ 骨干张量（零缺失、离线可用），自动适配多波段 16-bit 输入；
     - 冻结主干并向 48 个注意力 `qkv/proj` 层注入 LoRA 低秩适配器（`r=8, alpha=16`，仅 `4.05M / 72.73M` 可训练参数），挂载 4 级多尺度 UNet 解码器与地块边界防粘连双头（`has_boundary_head=True`）；
     - RTX 4060 实测 `512×512, batch=4` FP16 训练峰值显存仅 `~4.48 GB`，`1024×1024` 推理流畅通过；零代码修改自动热发现上报 `cangling-catalog`。
  2. **沉淀模型插件接入指南**（`design/11-model-plugin-integration-guide.md`）：完整记录声明式 YAML/JSON 与自定义 PyTorch `@register_model` 插件开发契约、SAM2.1 LoRA 实战范例与 4 步上线验证清单。

---

## #259 — 优化模型架构选择卡片排版与底部规格栏

- **时间**：2026-12-29
- **议题**：在「更换网络模型」与「发起新训练实验」弹窗中，长模型名称（如 `SAM2.1 Hiera-UNet LoRA`）与 `插件扩展`、`arch_id`、`结构图` 挤在同一行，导致标题被挤压竖排折成 6–7 行，且 `插件扩展` 标签重复出现、过多参数徽章视觉杂乱。
- **核心结论与变更**：
  1. **分层卡片骨架**（`training.js`、`styles.css`）：
     - 首行 `.tr-arch-card-head`：仅放模型名称（全宽不挤压）+ 右上角 `结构图` 按钮；
     - 次行 `.tr-arch-card-sub`：独立展示等宽 `arch_id` 与状态徽章（`当前默认` / `插件扩展`），并自动去重 `tags` 中重复的 `插件扩展`；
     - 中段 `.tr-arch-desc` + 语义特性标签 `.tr-arch-tags`（`flex: 1` 撑齐同行两列卡片高度）；
     - 底部规格栏 `.tr-arch-card-foot`：以浅分割线收口展示显存要求、评价指标与推荐超参（`512px · 25 轮 · lr=0.0003`）。
  2. **静态资源版本更新**：`styles.css?v=260`、`training.js?v=246`、`app.js?v=270`。

---

## #260 — 导入 Fields of The World (FTW) 高标准独立耕地地块边界样本集（182 张 / 6,947 独立地块）

- **时间**：2026-12-30
- **议题**：解决 LoveDA 粗粒度农田掩膜导致相邻地块粘连的问题，下载真正具备官方地籍级独立边界的耕地地块数据集并组装入库。
- **核心结论与变更**：
  1. **新增 FTW 高速导入脚本**（`scripts/import_ftw_parcels.py`）：直连 Source Cooperative CDN（`kerner-lab/fields-of-the-world`），筛选荷兰/丹麦/法国/奥地利规整平原高边界密度 `semantic_3class` 切片，共采集 **145 训练 + 37 验证 = 182 张切片**（含 **6,947 个独立耕地地块**，平均每张切片 38 块清晰分离的农田，总大小 `61.1 MB`）。
  2. **原生三类防粘连监督**：`masks/` 仅保留独立地块内部（将原始地籍边界类 `2` 留作物理分离间隙，避免连片粘连），`boundaries/` 直接写入真实地籍田埂边界监督掩膜，完美匹配 `SAM2.1 Hiera-UNet LoRA` 与 `UNet++ ConvNeXt 双头` 模型；影像按 2%–98% 拉伸并重采样至 `512×512 @ 3.0m`。
  3. **入库注册**：写入 `test/runtime-data/ai-shared/sample-sets/openrs-ftw-parcels_v1/` 并注册为公开 `READY` 样本集 `openrs-ftw-parcels (v1)`，已通过 API 校验。

---

## #261 — 升级内置 FTW 耕地基座支持真双时相（T1+T2）数据集滑窗解译与 10m 原生尺度对齐

- **时间**：2026-12-30
- **议题**：商河县 10m Sentinel-2 实测表明 FTW 真双时相（2024-05 + 2024-08）零样本切出 542 块独立田块，远胜单时相兜底（87 块）；同时排查发现 `builtin://prue_efnetb3_ccby_checkpoint.ckpt` 此前未匹配 `"ftw" in b_key` 路由且缺少 `target_gsd_m=10.0`。
- **核心结论与变更**：
  1. **升级 `ib-modules` FTW 真双时相引擎**（`foundation.py` / `inferencer.py`）：`extract_ftw_farmland()` 支持传入 `cog_t2` 与动态 `out_dim`（256~2048px）并启用 CUDA FP16，传入 T2 时执行真 8 通道 `[T1_RGBN, T2_RGBN]` 推理，未传 T2 时平滑降级单时相；修复 `prue/efnet/ftw` 内置权重路由匹配。
  2. **后端与数据库配置**（`training_api.rs`、`cc_ai_models`）：`api_run_dataset_ai_inference()` 放开任意双时相能力模型（含 FTW）可选传入 `compare_dataset_code`；更新 `ftw-farmland-efnetb3` 的 `input_spec` 补充 `target_gsd_m: 10.0` 与 `supports_bitemporal: true`。
  3. **前端弹窗支持 FTW 选第二时相数据集**（`training.js`、`app.js`、`index.html`）：选中 FTW 基座时自动展开「对比第二时相 (T2) 数据集」可选下拉框，并默认按 10m 模型 GSD 估算滑窗分块数，更新 `training.js?v=247`、`app.js?v=271`。

---

## #262 — 数据集 AI 解译置信度改为滑块样式并优化第二时相 (T2) 数据集空间重叠分组

- **时间**：2026-12-30
- **议题**：将「数据集 AI 智能解译」弹窗中的置信度阈值数字框改为滑块交互，并优化第二时相 (T2) 数据集选择体验。
- **核心结论与变更**：
  1. **置信度滑块控件**（`index.html`、`styles.css`、`training.js`）：替换为等高（`30px`）滑块条（`0.10 ~ 0.90`，步长 `0.05`）+ 实时数值读数，切换模型时自动同步模型 `default_threshold`，并与右侧成果标题输入框严格同行等高对齐。
  2. **第二时相 (T2) 空间重叠智能分组**（`training.js`）：下拉框自动按与当前数据集 `bbox` 的空间相交关系分组，将「同区域空间重叠数据集（推荐配对）」置顶并标注景数，方便快速配对跨季双时相数据集。
  3. **静态资源版本更新**：`styles.css?v=261`、`training.js?v=248`、`app.js?v=272`。

### #263 — 2026-12-30
- **议题**：将「AI 解译」升级为独立一级模块，按用户隔离管理解译项目、支持同一项目多次解译及在线结果预览与修编，并在数据集「解译」Tab 反向列出参与项目直达跳转。
- **核心结论与变更**：
  1. **设计文档与数据库**：新增 `design/12-ai-inference-module.md` 与 `migrations/0037_inference_projects.sql`（新建 `cc_inference_projects` 表及索引 `idx_cc_inf_proj_owner/dataset/cmp_dataset`，为 `cc_ai_inference_jobs` 增加 `project_id`/`run_number`，为 `cc_dataset_assets` 增加 `inference_project_id`）。
  2. **后端 REST API**：在 `crates/catalog-core/src/training.rs`、`crates/catalog-storage/src/training_pg.rs`、`crates/catalog-server/src/training_api.rs` 新增 `/api/v1/inference/projects` 完整 CRUD（按 `created_by` 用户隔离、管理员可查看全部、支持 `?dataset_code=` 反查参与项目），并在 `POST /api/v1/model/datasets/{code}/assets/{asset_id}/features` 支持在线补画多边形入库（`ST_MakeValid` + `ST_ForcePolygonCCW` + 椭球面积计算）。
  3. **前端一级工作台（对齐「样本工程」布局）**：在 `index.html`、`styles.css?v=263`、`app.js?v=274`、`training.js?v=250` 新增顶栏「AI 解译」一级 Tab、左上角 HUD「打开 / 创建」按钮、左侧浮动工作台卡片 `#inference-project-card`（展示 T1/T2 与默认模型、实时任务进度、多轮解译成果列表与 👁 叠加/GPKG 导出）、浮动在线修编工具条 `#inf-edit-dock`（点选改类/删误检 + 地图手绘补画多边形）以及数据集「解译」Tab 参与项目直达入口。

### #264 — 2026-12-30
- **议题**：精简「新建 AI 解译项目」弹窗（仅保留项目名称与说明），并将「打开 AI 解译项目」统一为全局固定尺寸分页对话框模式（去新建按钮 + 顶部过滤 + 分页列表 + 底部固定分页 Bar）。
- **核心结论与变更**：
  1. 新增迁移 `migrations/0038_inference_projects_optional_dataset.sql` 将 `cc_inference_projects.dataset_id` 设为可空，更新 `catalog-core`/`catalog-storage`/`catalog-server` 支持仅凭「项目名称 + 说明」创建项目，并在首次发起解译选择目标数据集时自动回填绑定。
  2. 重构 `#modal-inf-project` 为精简双字段表单（项目名称 + 说明）+ `.modal-foot`；重构 `#modal-inf-project-picker` 复用 `.ds-picker-modal` 固定尺寸（`630×600px`），移除右上角新建按钮，统一顶部 `.ds-index-bar` 过滤栏、中间滚动分页列表与底部常驻 `.ds-pagination` 分页条。
  3. 在 `#modal-ds-ai-infer` 新增项目模式下的目标数据集 `T1` 下拉选择，切换时自动同步三维地球底图与空间重叠 `T2` 推荐列表。

### #265 — 2026-12-30
- **议题**：将「AI 解译」项目内每次解译任务升级为手绘草图风格的可视化流水线节点卡片（`D1 / D2 / 范围 → Model / 参数 → 进度 / 提示 → 目标数 / 完成`），支持点击各节点弹出专属配置框。
- **核心结论与变更**：
  1. 在 `index.html`、`styles.css?v=266`、`app.js?v=277` 中将 `#inference-project-card` 升级为 `556px` 宽度的可视化流水线列表 `#inf-proj-pipeline-list`，每张任务卡横向呈现 4 阶段节点与 SVG 汇聚箭头。
  2. 新增 4 个轻量节点弹窗：`#modal-inf-pick-dataset`（D1/D2 数据集选择，D2 自动按空间重叠置顶推荐且支持一键清除）、`#modal-inf-pick-aoi`（当前视野 / 地图框选 AOI / 全幅面，联动三维地球拉框）、`#modal-inf-pick-model`（训练模型与基座模型选择）、`#modal-inf-pick-params`（GSD 对齐、滑窗尺寸、重叠去缝、全局 Primer 置信度滑块）。
  3. 进度条支持运行中动态斜纹与实时百分比（如 `38%`），完成后显示 `100%` 与绿色「完成」状态标；右侧结果圆形节点展示提取目标个数（如 `380个`），点击直接切换三维地球结果叠加预览，底部保留修编 / 定位 / GPKG / 复用 / 删除快捷操作。

### #266 — 2026-12-30
- **议题**：去掉多余的「AI 解译项目」容器外壳，将一级模块「AI 解译」扁平化为开箱即用的按用户隔离解译任务工作台（方案 1）。
- **核心结论与变更**：
  1. 后端在 `training_pg.rs` / `training_api.rs` 新增 `GET /api/v1/ai-inference/jobs`（按当前登录用户隔离，支持 `?dataset_code=` 反查，并一次性关联返回成果资产列表）。
  2. 前端移除顶栏 HUD 的「打开 / 创建」按钮以及 `#modal-inf-project-picker`、`#modal-inf-project` 两个项目弹窗；切换至「AI 解译」Tab 直接展开当前用户的解译任务卡片（含检索、全部/进行中/完成筛选及标题旁「+ 新建解译任务」按钮）。
  3. 点击「+ 新建解译任务」或任一历史任务直接打开靠上定位、可拖动的非模式「AI 解译流水线」浮窗；「数据集 → 解译」Tab 改为直接展示关联 AI 解译任务并支持一键跳转打开流水线。

### #267 — 2026-12-30
- **议题**：完善「AI 解译」可拖动 Anatomy 流水线、多时相数据集检索预览、农情月旬与主粮物候期选择器、GPU 推理心跳租约加固、行政区划瓦片裁剪与哨兵标准色阶默认策略，准备发布 `v0.2.17`。
- **核心结论与变更**：
  1. **可拖动流水线与交互体验**：将「浏览任务」「新建解译任务」收口至顶栏 HUD，流水线顶栏改造为无底框通栏 `move` 拖动条；点击任务行直接定位影像与行政区划，点击「流水线」按钮作为显示/隐藏 Toggle；任务列表与流水线均提供 `D1` / `D2` 一键切底图按钮；删除任务统一使用全局自定义确认弹窗并在后端 `DELETE /api/v1/ai-inference/jobs/{job_id}` 级联清理成果资产、矢量图斑及受管文件。
  2. **数据集预览加景 & 农情时间选择器**：点击流水线中已选数据集标题弹出无地图双栏预览与影像检索添加对话框；全局中文时间选择器新增 12 个月上/中/下旬可拖动月旬时间轴与「主粮下拉（冬小麦/夏玉米/单季稻/大豆/棉花）+ 播种期/旺长期/收割期」快捷预设；新建数据集自动以「行政区划简称 + 采集日期」填充中文名。
  3. **行政区划范围与像素级裁剪**：解译范围新增「数据集行政区划 (`dataset_region`)」并设为缺省；`catalog-tile` 与 `/tiles/dataset/{code}/{z}/{x}/{y}.webp?clip_region=1` 新增行政区划多边形 Alpha 透明裁剪（地图「图层显示」默认勾选「按区划裁剪」）；加载 Sentinel-2 影像/数据集时自动应用「哨兵标准色阶 (`s2`)」保持自然真彩色跨期同尺度。
  4. **大范围推理可靠性与诊断日志**：新增 GPU 算力解译日志诊断弹窗；`training_pg.rs` 与 `ib-modules`（`v0.2.1`）加固 600s 租约下限、边缘融合分批进度上报与 12s 后台心跳续租线程，杜绝全县级大范围推理入库超时中断。

### #268 — 2026-12-30
- **议题**：前端架构三阶段性能优化（Brotli/Gzip + `CATALOG_WEB_DIR` 热读取 + 原生 ES Modules 拆分 + `esbuild` 打包压缩）、将「算力资源」独立为一级模块并优化 AI 解译任务列表交互，发布 `v0.2.18`。
- **核心结论与变更**：
  1. **服务端压缩与热读取**：`Cargo.toml` 与 `main.rs` 启用 `tower-http` `CompressionLayer`（Brotli + Gzip），并新增 `CATALOG_WEB_DIR` 开发期磁盘直读开关；生产模式透明优先提供 `esbuild` 压缩产物 `dist/app.min.js` 与 `dist/styles.min.css`，首屏总传输体积从 `2.48 MB` 降至 `419 KB`（下降 **83.1%**）。
  2. **原生 ES Modules 模块化拆分与构建脚本**：建立 `crates/catalog-server/web/js/` 目录，从 `app.js` 拆出 `js/core/utils.js`、`js/modules/date_picker.js`、`js/modules/inference.js` 与 `js/modules/compute.js`，并新增极速构建脚本 `scripts/build_web.mjs`（JS/CSS 压缩耗时 < 100ms）。
  3. **独立一级模块「算力资源」**：顶栏新增「算力资源」一级 Tab 及在线节点实时徽标，从「模型训练」移出冗余子页；工作台新增集群显存总览、实时训练/解译任务负载、节点迷你显存预警条、支持架构过滤及 Tab 收口版接入指南，并接入 WebSocket 实时推送。
  4. **AI 解译任务列表细节完善**：任务删除按钮换为垃圾桶 SVG 图标、`GPKG` 改为「导出」，并修复退出在线修编后「修编中」按钮状态未及时恢复的问题。

### #269 — 2027-01-01
- **议题**：规划内置纯 Rust 机器学习辅助样本标注引擎（K-Means 无监督聚类冷启动 + 随机森林少样本快标与跨责任格批量预标），输出联合设计文档。
- **核心结论与变更**：
  1. 新增联合设计文档 `design/13-rust-ml-assisted-sample-annotation.md`，明确在 `crates/catalog-tile/src/ml_assist/` 下以纯 Rust（`unsafe_code = "deny"`、零 Python/GPU 依赖）内置统一多波段遥感特征栈（原生 16-bit COG 光谱 + NDVI/NDWI/NDBI + 积分图局部纹理 + 双时相差分）、K-Means++ 聚类引擎与 32-bin 直方图 CART 随机森林引擎。
  2. 确立分期实施路径：Phase 1 落地「当前责任格 K-Means 聚类选区归类」，Phase 2 落地「随机森林格内少样本快标（含种子笔刷、OOB 精度、置信度/面积实时滑块过滤）」，Phase 3 扩展「跨责任格批量预标、变化检测差分去伪变化与基于预测熵的主动学习派单」。
  3. 明确 API 契约（`/ml-assist/kmeans`、`/ml-assist/rf/train-predict`、`/ml-assist/rf/predict-cells`）、并发信号量与内存 LRU 模型缓存护栏（无需新增数据库表）。
