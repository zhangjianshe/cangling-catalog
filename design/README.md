# Cangling Catalog 设计文档中心 (`design/`)

本目录用于记录 **`cangling-catalog`（全局空间数据管理与编目中心）** 的核心架构思路、元数据标准、存储模型及接口演进方案。任何涉及核心数据模型、跨系统接口契约或底层存储引擎的重大变更，均应先在本目录沉淀设计文档。

## 文档索引

1. [01-system-architecture.md](./01-system-architecture.md) — **总体架构与核心定位**
   - ImageBot Rust 单二进制/Workspace 架构与核心生态边界
   - `cangling-gdal-core`（Git 依赖）标准化入库与空间红线清洗
   - 自有瓦片预览引擎（独立于 `cangling-map`，支持可选 `cangling-tile` 持久化缓存）
   - 内置管理 WebUI、`cangling-keeper` 桌面端协同、MCP 服务与模型供数网关
2. [02-metadata-schema-and-storage.md](./02-metadata-schema-and-storage.md) — **全球卫星影像元数据模型与数据库设计**
   - STAC 1.0+ 规范对齐与多模态扩展（光学 / SAR / 高光谱 / 视频）
   - PostgreSQL 17+ & PostGIS 核心表结构（字典表、时空检索分区主表、多角色资产表、商业渠道表、导入任务表 `ingest_jobs`、模型数据集快照表 `model_datasets`）
   - 亿级影像分区策略、空间与 JSONB 复合索引设计
   - 关键空间工程问题：跨 `±180°` 反子午线切分、长条带（Strip）与分景（Scene）兼容、AOI 有效覆盖率计算
3. [03-protocols-and-ecosystem-integration.md](./03-protocols-and-ecosystem-integration.md) — **跨系统协议契约与 ImageBot 生态集成规范**
   - `cangling-gdal-core` Git 依赖规范与进程内 `/vsimem` 约束
   - 自有动态栅格/景框矢量瓦片路由及 `cangling-tile` Read-Through / Write-Back 缓存协议
   - Streamable HTTP `POST /mcp` 规范（对齐 `2025-06-18` 与 `cangling-keeper` 上下文防爆策略）
   - `cangling-keeper` 桌面端分片断点续传导入/批量导出协议与三维地球联动
   - 面向 AI 训练的在线 ROI/Patch 窗口直出与 `cangling-daemon` `RasterSource` 对接
4. [04-s3-object-storage-and-review-flow.md](./04-s3-object-storage-and-review-flow.md) — **S3 对象存储与人工审核工作流规范**
   - `PosixStorage` 本地共享目录与内部 S3 对象存储双后端融合及 `/vsis3/` 流式按块读取
   - 缺空间参考影像人工补全审核状态机（`NEEDS_REVIEW`）与伴随 `.stac.json` 灾备快照
5. [05-unified-data-pipeline-architecture.md](./05-unified-data-pipeline-architecture.md) — **编目中心与多流水线处理引擎统一协同架构**
   - `cangling-catalog` 与 `cangling-data` 职责解耦及三大接入通道统一委派机制
   - `l1_rpc_ortho`、`l2_multiband`、`ortho_raster` 三类影像自适应流水线路由与去云退霾
6. [06-dataset-samples-and-inference-assets.md](./06-dataset-samples-and-inference-assets.md) — **数据集交互样本标绘与多版本解译结果资产架构规范**
   - `cc_dataset_samples` PostGIS 交互样本要素表（含类别字典与 `ROI_BOX` 完备负样本采样区）
   - `cc_dataset_assets` 受管多版本解译结果（矢量 GeoJSON/FGB 与无损分类掩膜 COG/PNG）、卷帘对比与一键回流样本数据飞轮
7. [07-ui-design-guidelines.md](./07-ui-design-guidelines.md) — **WebUI 视觉体系与空间交互设计规范（AI 协同前端准则）**
   - ImageBot 双主题直角几何风格、统一 `1px solid var(--line)` 结构分割线与确定性 `z-index` 防遮挡层级栈
   - 同行控件等高、下拉框对称内边距、贴边零外边距弹出菜单、系统参数集中收口与弹性容器防溢出规范
   - 三维地球亚米级自适应标绘、数据集/样本工程解耦架构及责任格驱动的交互标注工作流规范
8. [08-model-training-and-ib-modules.md](./08-model-training-and-ib-modules.md) — **遥感 AI 模型训练中心、样本集授权体系与 `ib-modules` 算力引擎架构设计**
   - 四大遥感监督任务模型分类体系（地物分割 / 旋转目标检测 / 双时相变化检测 / 场景分类）与 `ib-modules` 统一容器镜像设计
   - 样本工程升级「样本集（Sample Set）」共享目录存储模型与跨用户/跨项目引用授权机制
   - `cangling-catalog` 与独立 GPU 训练容器的出向租约控制面 + 共享卷零拷贝通信协议，以及模型发布反哺标注/全图解译闭环
9. [talks.md](./talks.md) — **讨论与决策记录**
   - 按顺序编号精简记录每次架构、需求与工程讨论的核心结论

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
