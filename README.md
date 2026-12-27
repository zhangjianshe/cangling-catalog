# Cangling Catalog (`cangling-catalog`)

**全局空间数据管理与编目中心** —— 统一汇聚全球公开发售商业卫星影像、开源公共遥感数据与本地归档空间资产，对外提供标准化时空检索、快视图预览与统一数据访问的基础底座。

---

## 核心定位

在多源遥感与空间数据应用场景中，`cangling-catalog` 扮演 **全局空间资产单一事实源（Single Source of Truth）** 的角色：

1. **全球编目统一汇聚**：通过插件化连接器（Connectors）持续同步国内外主流商业卫星（Maxar、Airbus、Planet、吉林一号、高景、Capella、ICEYE 等）及开源卫星（Sentinel、Landsat）的过境存档元数据。
2. **多模态统一建模**：基于国际 **STAC (SpatioTemporal Asset Catalog)** 标准规范，在统一时空底座上兼容光学（全色/多光谱/高光谱/夜光/视频）与 SAR 雷达等多模态载荷属性。
3. **“远端编目 + 本地实景”一体化生命周期管理**：无缝衔接“外部厂商可售编目（仅元数据与快视图）”与“内部已归档资产（本地原图与 COG）”，避免数据采购回传后产生元数据孤岛。
4. **对外统一查询与资产访问**：向上游门户、选景订购系统、三维地球底座及 AI 解译流水线提供毫秒级时空检索、AOI 有效覆盖率计算、快视图地图贴图、COG 动态切片与受控签名下载服务。

---

## 技术架构概览

- **核心服务栈**：Rust (`Axum 0.8` + `Tokio` + `sqlx` + Git 依赖 `cangling-gdal-core`)，编译为自包含二进制并内置原生模块化管理 WebUI（`rust-embed` + 离线 OpenLayers）
- **核心元数据与空间引擎**：PostgreSQL 17+ & PostGIS（按采集时间声明式分区 + GiST 空间索引 + `JSONB` GIN 模态扩展索引）
- **物理存储后端**：`StorageBackend` 统一抽象，优先支持内网共享文件系统（本地 `/data`、NFS、Samba）及可选 S3/OSS 对象存储
- **自有预览与瓦片缓存**：独立于 `cangling-map`，基于 `cangling-gdal-core` 进程内 `/vsimem` 实时输出动态栅格瓦片（XYZ WebP/PNG）与 PostGIS MVT 景框瓦片，可按需配置对接 `cangling-tile` 作为持久化瓦片缓存
- **智能体、桌面端与模型协同**：内置 Streamable HTTP `POST /mcp` 服务；桌面端大文件断点续传导入导出与三维地球预览集成至 `cangling-keeper`；面向 AI 训练与 `cangling-daemon` 多算力推理提供在线 Patch 切片与版本化数据集快照

---

## 设计文档导航

项目的核心架构思路、数据库建表草案与空间工程规范沉淀于 [`design/`](./design/) 目录：

- [设计文档索引与演进路线图](./design/README.md)
- [01. 全局数据管理中心总体架构设计](./design/01-system-architecture.md)
- [02. 全球卫星影像元数据模型与数据库设计](./design/02-metadata-schema-and-storage.md)
- [03. 跨系统协议契约与 ImageBot 生态集成规范](./design/03-protocols-and-ecosystem-integration.md)
- [07. WebUI 视觉体系与空间交互设计规范](./design/07-ui-design-guidelines.md)
- [架构讨论与决策记录](./design/talks.md)

---

## 仓库目录结构

```text
cangling-catalog/
├── Cargo.toml              # Rust Workspace 根配置 (Edition 2024, unsafe_code = "deny")
├── design/                 # 架构设计、数据模型规范、生态契约与讨论记录 (talks.md)
├── migrations/             # PostgreSQL 17 + PostGIS 版本化迁移与全球星座字典初始化脚本
├── crates/
│   ├── catalog-core/       # 核心领域模型、STAC 1.0+ 契约、物理景指纹与 HMAC 传输租约
│   ├── catalog-geo/        # 空间红线引擎（WGS84 校验、±180°反子午线切分、椭球等积面积、XYZ 换算）
│   ├── catalog-storage/    # PostGIS 时空检索与 MVT 仓储层 + 防路径穿越 POSIX 分片存储层
│   ├── catalog-tile/       # 基于 cangling-gdal-core (/vsimem) 自有栅格瓦片引擎 + cangling-tile 缓存协同
│   ├── catalog-ingest/     # 本地影像转 COG、透明 WebP 快视图、共享目录扫描与外部 STAC 同步连接器
│   ├── catalog-mcp/        # 无状态 Streamable HTTP MCP 服务 (兼容 2025-06-18 / Cangling Keeper)
│   ├── catalog-model/      # 在线训练 Patch 切片采样与 cangling-daemon RasterSource 对接
│   └── catalog-server/     # Axum 0.8 主服务二进制（含 Argon2 鉴权与离线 OpenLayers 管理控制台）
├── integrations/
│   └── cangling-keeper/    # 桌面端 Cangling Keeper 专用技能包、MCP 配置与零依赖断点续传/地球配准 CLI
├── tools/                  # 宿主机/离线备用私有精简 GDAL 编译脚本
├── test/                   # 本地隔离集成测试环境 (Docker Compose: PostGIS 17 + Tile + Broker & 10 阶段冒烟脚本)
├── Dockerfile              # 基于 harbor.cangling.cn:22002/cangling/gdal-base:v4.2.36 的多阶段生产镜像构建脚本
├── AGENTS.md               # AI 智能体与开发者协作工程契约
├── README.md               # 项目总览说明
├── VERSION                 # 当前语义化版本号 (SemVer)
└── release.sh              # 同步递增版本号、执行测试预检、打标签并发布至远端脚本
```

## 快速构建与启动

```bash
# 1. 编译并运行全量单元与协议集成测试
cargo test --workspace --locked

# 2. 启动服务（连接 PostGIS 自动执行建表与星座字典迁移，默认监听 0.0.0.0:7605）
DATABASE_URL="postgres://postgres:password@127.0.0.1:5432/cangling_catalog" \
CATALOG_DATA_DIR="./data" \
CATALOG_AUTH_TOKEN="change-me" \
CATALOG_ADMIN_PASSWORD="ChangeMeAdmin#2026" \
cargo run -p catalog-server

# 3. 生产容器镜像构建（需挂载 GitHub SSH Agent 以拉取组内 cangling-gdal 依赖）
DOCKER_BUILDKIT=1 docker build --ssh default -t hub.cangling.cn/cangling/cangling-catalog:latest .
```
