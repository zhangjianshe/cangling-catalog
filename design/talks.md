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

### #027 — 参考 `cangling-update` 统一苍灵家族 WebUI 设计体系（Primer 深浅双主题 + 顶栏导航 + 品牌 SVG）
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
  2. **零地球重载的 CSS Grid 上下+左右复合布局（[index.html](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/index.html)、[styles.css](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/styles.css)、[app.js](file:///zjs/satway/dev/cangling-catalog/crates/catalog-server/web/app.js)）**：通过 `.shell.mode-ingest` 双行网格在不移动 `#earth-frame` DOM 节点的前提下切换为“上部全宽三列总览带 + 下部左三标签工作区与右侧苍灵三维地球”，切换标签页时三维地球零重载平滑自适应视口。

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
