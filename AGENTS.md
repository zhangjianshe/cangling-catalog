# AGENTS.md — Cangling Catalog 协作与工程规范

本文档为参与 `cangling-catalog`（全局空间数据管理与编目中心）开发、重构与架构演进的 AI 编程助手（Agents）及工程师提供上下文约束与技术准则。在编写代码、设计接口或修改数据库结构前，请先阅读本文档及 `design/` 目录下的设计规范。

---

## 1. 系统边界与职责认知

- **核心职责**：`cangling-catalog` 是**全局空间数据底座**，专注于多源遥感与空间数据的**元数据标准化接入、时空索引检索、快视图/COG 资产访问分发、以及商业渠道编目映射**。
- **解耦原则**：
  - 保持编目中心与具体上层业务流程（如复杂的购物车结算财务流、特定行业 AI 解译业务逻辑）解耦。
  - 外部厂商的私有字段与协议差异**必须在 Connector（接入适配层）内部消化**，严禁将未经清洗的厂商私有坐标格式或非标字段直接污染核心表结构。

---

## 2. 空间与时间数据红线（Mandatory Data Invariants）

处理任何全球卫星影像元数据时，必须严格遵守以下五条数据铁律：

1. **统一空间参考系（CRS）**：
   - 所有入库的空间几何边界（`footprint`）与包络框（`bbox`）必须统一转换为 **WGS84 经纬度坐标（`EPSG:4326`）**，且坐标顺序严格遵循 GeoJSON / PostGIS 规范的 **`[经度 longitude, 纬度 latitude]`**。
2. **反子午线（`±180°` 经线）与几何合法性强制处理**：
   - 全球卫星轨道经常跨越太平洋 `±180°` 经线或极区。主表几何列统一采用 `GEOMETRY(MultiPolygon, 4326)`。
   - 入库前**必须**检测并切分跨反子午线多边形，并执行几何有效性修复（等价于 PostGIS `ST_MakeValid`），严禁出现自相交环、顶点未闭合或横跨全球 `[-179°, +179°]` 的错误包络框。
3. **面积计算准则**：
   - 计算景面积（`area_km2`）或用户 AOI 交集覆盖面积时，**必须基于椭球地理坐标系（PostGIS `::geography` 或等积投影）** 计算真实平方公里数，严禁直接对 `EPSG:4326` 平面度数求面积。
4. **统一时间标准**：
   - 所有采集时间（`acquisition_time`、`start_datetime`、`end_datetime`）及系统审计时间必须使用带时区的 **`TIMESTAMPTZ` 并归一化为 UTC**。
5. **对齐 STAC 规范**：
   - 字段命名与多模态扩展属性优先遵循 **STAC 1.0+** 标准及官方扩展（`eo:*`、`sar:*`、`view:*`、`sat:*`）；平台自有扩展属性统一添加 `cangling:` 命名空间前缀（例如 `cangling:pan_gsd`）。

---

## 3. 数据建模与数据库演进规范

1. **统一 `cc_` 数据库命名规范（Mandatory `cc_` Naming Convention）**：
   - 为支持 ImageBot 平台多微服务安全共享同一 PostgreSQL 数据库实例与 `public` Schema 而不发生对象名冲突，本工程所有数据库对象**必须严格遵循 `cc_` 命名空间前缀规则**：
     - **业务主表（Tables）**：所有持久化表必须以 **`cc_` 开头**（例如 `cc_constellations`、`cc_satellites`、`cc_imagery_items`、`cc_imagery_assets`、`cc_imagery_offerings`、`cc_ingest_jobs`、`cc_system_settings`、`cc_admin_users`、`cc_admin_sessions`、`cc_user_access_tokens`、`cc_model_datasets`、`cc_model_dataset_items`、`cc_dataset_collaborators`、`cc_dataset_access_tokens`、`cc_dataset_activity_logs` 等），严禁新建任何无 `cc_` 前缀的数据表。
     - **分区子表（Declarative Partitions）**：所有声明式分区子表（含预置历史/季度分区、默认兜底分区 `cc_imagery_items_default` 以及运行时动态创建的年度分区 `cc_imagery_items_yYYYY`）必须统一以 **`cc_` 开头**。
     - **迁移版本表（Schema Migrations）**：DDL 迁移状态必须记录在专属表 **`cc_schema_migrations`** 中，严禁使用无前缀的默认 `_sqlx_migrations`，以免与其他共库微服务的迁移历史互相干扰。
     - **索引与命名约束（Indexes & Constraints）**：所有显式创建的索引（B-Tree / GiST / GIN / Unique）必须统一使用 **`idx_cc_` 前缀**（如 `idx_cc_items_footprint_gist`）；显式命名的表级约束（`CHECK` / `UNIQUE` / `FOREIGN KEY`）统一使用 **`cc_` 前缀**。
2. **三层核心解耦模型**：
   - **`cc_imagery_items`（物理影像层）**：描述客观成像事件，按 `acquisition_time` 进行范围分区。高频通用过滤条件（时间、空间边界、传感器大类、分辨率 `gsd`、云量 `cloud_cover`、侧摆角 `off_nadir`）使用强类型列；特定载荷属性（如 SAR 极化、成像模式）放入 `properties JSONB`。
   - **`cc_imagery_assets`（资产文件层）**：挂载快视图、元数据 XML、本地 COG 原图等，支持同一景影像从 `REMOTE_CATALOG` 平滑升级为 `LOCAL_ARCHIVE`。
   - **`cc_imagery_offerings`（商业渠道层）**：挂载不同供应商/代理商的原始景 ID、起订面积限制与参考单价，实现跨渠道同景归并。
3. **查询性能保护**：
   - 针对 `cc_imagery_items` 的检索 SQL **应尽可能携带 `acquisition_time` 过滤条件**以触发 PostgreSQL 分区裁剪（Partition Pruning），避免全分区扫描。
   - 禁止在百万/亿级空间查询的 `WHERE` 子句中对 `footprint` 列套用非索引友好的转换函数（如应使用 `ST_Intersects(footprint, :aoi_geom)` 命中 GiST 索引，仅在 `SELECT` 投影阶段对命中结果集转换为 `::geography` 计算精确交集面积）。
4. **Schema 变更流程**：
   - 严禁手动修改生产/测试库表结构而不留存脚本；所有 DDL 变更必须通过版本化迁移文件管理（严格遵守 `cc_` / `idx_cc_` 命名规范），并同步更新 `design/02-metadata-schema-and-storage.md`。

---

## 4. 文档与协作工作流

- **设计先行（Design First）**：在引入新的存储组件（如 OpenSearch、TiTiler、H3 索引库）、新增核心表或修改对外 API 契约前，先在 `design/` 目录下新增或更新设计文档。
- **讨论记录归档**：将每次讨论按顺序编号（如 `#001`、`#002`），以精简结构（时间、议题、核心结论/变更）持续追加记录到 `design/talks.md` 文档中。
- **幂等与可观测性**：所有数据采集 Connector 与 ETL 任务必须设计为**幂等（Idempotent Upsert）**，重复重放同一时间窗口的数据不得产生重复脏记录，且需保留清晰的来源追溯标识（`vendor_code` + `vendor_scene_id`）。
- **安全性**：任何供应商 API Key、对象存储 AK/SK、数据库连接串严禁硬编码或提交至 Git 仓库，统一通过环境变量注入。
