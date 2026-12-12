# Cangling Catalog 设计文档中心 (`design/`)

本目录用于记录 **`cangling-catalog`（全局空间数据管理与编目中心）** 的核心架构思路、元数据标准、存储模型及接口演进方案。任何涉及核心数据模型、跨系统接口契约或底层存储引擎的重大变更，均应先在本目录沉淀设计文档。

## 文档索引

1. [01-system-architecture.md](./01-system-architecture.md) — **总体架构与核心定位**
   - 全局数据管理中心的边界与职责
   - 多源异构卫星编目接入（Harvester / Connector 架构）
   - “本地归档资产 + 远端商业编目”混合管理模型
   - 对外统一查询、快视图分发与按需数据访问服务
2. [02-metadata-schema-and-storage.md](./02-metadata-schema-and-storage.md) — **全球卫星影像元数据模型与数据库设计**
   - STAC (SpatioTemporal Asset Catalog) 规范对齐与多模态扩展（光学 / SAR / 高光谱 / 视频）
   - PostgreSQL + PostGIS 核心表结构设计（字典表、时空检索主表、多角色资产表、商业渠道与计价表）
   - 亿级影像分区策略、空间与 JSONB 复合索引设计
   - 关键空间工程问题：跨 `±180°` 反子午线切分、长条带（Strip）与分景（Scene）兼容、AOI 有效覆盖率计算

## 演进路线规划（Roadmap）

- **Phase 1：统一编目底座建设**
  - 落地 PostgreSQL + PostGIS 核心 Schema 与数据库迁移机制
  - 完成全球主流商业与开源星座字典初始化
  - 提供符合 STAC API 规范的基础时空检索接口（空间范围 + 时间窗口 + 分辨率 + 云量 + 传感器类型）
- **Phase 2：多源连接器（Connectors）与快视图中心**
  - 构建标准化 ETL 管道，接入国内外主流卫星厂商增量编目（Maxar、Airbus、Planet、长光卫星、高景、Sentinel 等）
  - 建立快视图（Thumbnail / Georeferenced Quicklook）标准化转储与地图贴图服务
  - 实现跨代理商同景去重与多渠道报价挂载
- **Phase 3：全局资产访问与高阶智能选景**
  - 本地归档 COG（Cloud Optimized GeoTIFF）动态切片直连访问
  - 针对任意用户 AOI 的自动最优拼单/选景算法（综合云量、时效、分辨率与最低采购成本）
  - 引入 H3 全球离散格网统计与亿级规模检索加速（如 OpenSearch 协同或读写分离）
