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

- **核心元数据与空间引擎**：PostgreSQL 15+ & PostGIS（按采集时间声明式分区 + GiST 空间索引 + `JSONB` GIN 模态扩展索引）
- **元数据交换标准**：兼容 OGC API - Features / STAC 1.0+（含 `eo`、`sar`、`view`、`sat` 标准扩展）
- **对象存储层**：S3 兼容存储（MinIO / 云厂商 OSS），承载标准化快视图（WebP / Georeferenced Quicklook）、原始元数据备份及本地 COG 影像
- **可选扩展加速**：Redis（热点区域检索缓存）、OpenSearch / Elasticsearch（亿级以上全库多维聚合加速）、TiTiler（COG 动态瓦片渲染）

---

## 设计文档导航

项目的核心架构思路、数据库建表草案与空间工程规范沉淀于 [`design/`](./design/) 目录：

- [设计文档索引与演进路线图](./design/README.md)
- [01. 全局数据管理中心总体架构设计](./design/01-system-architecture.md)
- [02. 全球卫星影像元数据模型与数据库设计](./design/02-metadata-schema-and-storage.md)

---

## 仓库目录规划

```text
cangling-catalog/
├── design/                 # 架构设计、数据模型规范与演进方案 (ADR)
├── migrations/             # (规划中) 数据库版本化迁移脚本 (PostgreSQL + PostGIS)
├── connectors/             # (规划中) 多源卫星厂商与本地归档编目接入适配器
├── internal/ or src/       # (规划中) 核心检索服务、资产分发网关与空间清洗引擎
├── scripts/                # (规划中) 运维工具、字典初始化与批量数据校验脚本
├── AGENTS.md               # AI 智能体与开发者协作工程契约
└── README.md               # 项目总览说明
```
