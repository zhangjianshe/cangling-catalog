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
- [03. 跨系统协议契约与苍灵生态集成规范](./design/03-protocols-and-ecosystem-integration.md)
- [架构讨论与决策记录](./design/talks.md)

---

## 仓库目录规划

```text
cangling-catalog/
├── Cargo.toml              # (规划中) Rust Workspace 根配置
├── design/                 # 架构设计、数据模型规范、生态契约与讨论记录 (talks.md)
├── migrations/             # (规划中) 数据库版本化迁移脚本 (PostgreSQL + PostGIS)
├── crates/                 # (规划中) 核心领域、空间清洗、存储、自有瓦片、入库、MCP、模型供数与主服务
├── AGENTS.md               # AI 智能体与开发者协作工程契约
├── README.md               # 项目总览说明
├── VERSION                 # 当前语义化版本号 (SemVer)
└── release.sh              # 一键修订版本号、打标签并发布至远端脚本
```
