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
