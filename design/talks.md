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

### #005 — 苍灵（Cangling）既有项目全景盘点与架构对齐收敛
- **日期**：2026-12-12
- **议题**：全面扫描团队既有 20+ 个关联项目仓库，提炼工程基因并收敛 `cangling-catalog` 融合架构方案
- **既有资产关键发现**：
  1. **空间与地图底座（Rust）**：已有 `cangling-gdal`（GDAL 3.13 进程内 `/vsimem` 封装 `cangling-gdal-core`）、`cangling-map`（Rust+Axum OGC WMS/WMTS/3DTiles 服务，已内置 `2025-06-18` Streamable HTTP `/mcp` 接口与影像瓦片仓）、`cangling-tile`（集中式 `.s` 分片瓦片缓存服务）。
  2. **桌面端、地球与 Agent 宿主（Rust）**：已有 `cangling-keeper`（跨 Windows/Linux 的单二进制 Rust+Axum 本机工作站，内置 ReAct Agent、MCP 客户端、大文件 Range 断点续传/SHA-256 校验与内嵌三维地球）及 `cangling-desktop`（`wgpu` 原生+WASM 三维地球引擎）。
  3. **算力调度与消息底座（Rust）**：已有 `cangling-broker`（替代 Kafka/ZK 的轻量 gRPC+MQTT 消息队列与 Leader 租约选举服务）、`cangling-daemon`（基于 `cangling-gdal-core` 的昇腾/海光/NVIDIA 遥感切片推理节点）及 `cangling-brain`。
  4. **工程与部署基因**：极简中间件（核心库已有 `PostgreSQL 17 + PostGIS`，共享存储以 **本地目录 / NFS / Samba** 为主，拒绝无谓引入 Redis/Kafka/Mongo）、单二进制内置原生 HTML/ESM WebUI（`rust-embed` + 离线 OpenLayers/Earth，三层鉴权隔离 `公开读 / Bearer Token 或 HMAC 租约机器接口 / Cookie 管理员后台`）、`hub.cangling.cn`（Zot `amd64+arm64`）+ `cangling-update` 离线交付体系。
- **架构收敛结论**：
  - 放弃引入外部异构重组件（无需额外引入 Python TiTiler、Redis、MinIO 强依赖或重型 Electron/Tauri 前端构建链），完全融入苍灵原生 Rust 体系：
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
- **议题**：执行首次版本发布，将总体架构、存储模型与苍灵生态集成协议规范归档至远端仓库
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
