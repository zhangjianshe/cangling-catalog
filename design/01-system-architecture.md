# 01. 全局数据管理中心总体架构设计

## 1. 系统定位与架构边界

`cangling-catalog` 是 ImageBot 体系中的**全局空间数据管理与编目中心（Single Source of Truth for Geospatial Assets）**，采用 **Rust (`Axum 0.8` + `Tokio` + `sqlx`)** 构建为自包含的高性能服务，统一负责全球商业/开源遥感编目汇聚、本地空间资产归档、实时预览瓦片输出、AI Agent MCP 服务以及面向模型的样本与推理数据供给。

### 1.1 核心生态边界（已确认决策）

1. **底层栅格引擎复用**：通过 **Git 依赖**引入团队自研的 `cangling-gdal`（`cangling-gdal-core`，基于 GDAL 3.13 进程内 C API 与 `/vsimem` 内存虚拟文件系统），统一承接影像元数据探查、空间重投影、COG/快视图转码、实时瓦片渲染与模型样本窗口裁切。
2. **独立瓦片输出 + 可选 `cangling-tile` 缓存**：
   - **完全独立于 `cangling-map`**：`cangling-catalog` 自身直接负责栅格动态预览瓦片（XYZ WebP/PNG）与海量景框矢量瓦片（PostGIS MVT）的渲染输出，不依赖 `cangling-map` 中转。
   - **可配置挂载 `cangling-tile`**：当配置了 `CANGLING_TILE_URL`（及写入令牌 `CANGLING_TILE_AUTH_TOKEN`）时，自动将 `cangling-tile` 作为分布式持久化瓦片缓存层（Read-Through / Write-Back）；未配置时退化为进程内字节级 LRU + 实时渲染，保证单机极简运行。
3. **桌面端能力集成至 `cangling-keeper`**：
   - 不单独维护臃肿的独立 GUI 客户端框架；重型本地数据的**扫描预检、分片断点续传导入、按选景清单批量导出、Agent 对话选景与三维地球（`@cangling/earth`）预览联动**统一集成到跨平台（Windows/Linux）工作站 **`cangling-keeper`** 中。
   - `cangling-catalog` 服务端同时内置轻量管理 **WebUI**（`rust-embed` 原生模块化 HTML/ESM + 内嵌 **`cangling-desktop` WebAssembly/wgpu 三维地球引擎**），用于空间资产三维可视化检索、编目运维、字典配置、采集任务监控与权限管理。
4. **极简中间件依赖**：
   - 主数据库复用 `PostgreSQL 17 + PostGIS`（如 `cis-postgis`）；
   - 多实例 Master 租约选举、异步入库任务分发与进度事件广播对接 **`cangling-broker`**（不引入 Redis / Kafka / ZooKeeper）；
   - 物理文件存储通过 `StorageBackend` 抽象，原生优先支持内网 **POSIX 共享目录（本地 `/data`、NFS、Samba）**，同时支持可选 **S3 / OSS 兼容对象存储**。

---

## 2. 总体逻辑与生态协同架构

```mermaid
flowchart TB
    subgraph Clients["交互与消费层"]
        WEB["内置管理 WebUI\n(rust-embed 原生ESM + cangling-desktop WASM 三维地球)"]
        KEEPER["Cangling Keeper 桌面工作站\n(本地大文件I/O同步 + ReAct Agent + 内嵌三维地球)"]
        MODEL["cangling-daemon & AI 训练集群\n(Ascend / Hygon / NVIDIA 遥感模型推理与训练)"]
    end

    subgraph Catalog["cangling-catalog 核心服务 (Rust Workspace)"]
        direction TB
        subgraph Gateways["多协议接入层 (Axum 0.8)"]
            REST["管理与 STAC API\n(/api/v1/*, /stac/v1/*)"]
            IO_API["分片传输与租约网关\n(HMAC Lease / HTTP Range 断点续传)"]
            TILE_API["自有瓦片与快视图引擎\n(/tiles/raster/*, /tiles/footprints/*)"]
            MCP_API["Streamable HTTP MCP\n(POST /mcp, 对齐 2025-06-18 规范)"]
            MODEL_API["模型供数与成果回流网关\n(在线 Patch 裁切 / Dataset 快照 / RasterSource)"]
        end

        subgraph Engine["领域核心与空间处理层"]
            CORE["catalog-core & catalog-geo\n(STAC 建模 / WGS84 归一化 / ±180°反子午线切分)"]
            GDAL_ADAPTER["cangling-gdal-core (Git 依赖)\n(进程内 GDAL 3.13 /vsimem 探查、重采样、裁切编码)"]
            INGEST["异步入库与外部厂商 Connectors\n(同景指纹去重 / 自动转 COG / 提取 WebP 快视图)"]
        end
    end

    subgraph Infra["基础设施与协同服务层"]
        PG[("PostgreSQL 17 + PostGIS\n元数据分区主库 / 渠道库 / 数据集快照")]
        FS[("统一物理存储层 StorageBackend\nPOSIX 目录 (NFS/Samba/Local) | S3/OSS")]
        TILE_CACHE["cangling-tile (可选配置)\n集中式 .s 分片瓦片持久化缓存"]
        BROKER["cangling-broker (可选多实例配置)\nMaster 租约选举 / 异步任务队列 / 进度事件"]
    end

    WEB -->|"管理员 Cookie 会话"| REST & TILE_API
    KEEPER <==>|"1. Bearer/HMAC 租约分片上传与批量导出"| IO_API
    KEEPER <-->|"2. POST /mcp (智能检索/快视图验云/上球链接)"| MCP_API
    KEEPER -->|"3. 地球叠加预览瓦片"| TILE_API
    MODEL <==>|"拉取训练 Patch / RasterSource / 回写解译掩膜"| MODEL_API

    Gateways --> CORE --> GDAL_ADAPTER
    REST & IO_API & MCP_API & MODEL_API & INGEST --> PG
    IO_API & TILE_API & MODEL_API & INGEST <--> FS
    TILE_API -.->|"Read-Through / Write-Back"| TILE_CACHE
    INGEST <-->|"gRPC / MQTT 任务与选举"| BROKER
```

---

## 3. 核心模块职责划分

### 3.1 编目采集与标准化入库引擎（`catalog-ingest`）
- **双通道数据接入**：
  1. **外部卫星厂商 Connectors**：插件化增量拉取国内外商业与开源卫星存档编目（`REMOTE_CATALOG`），仅同步标准化元数据与快视图。
  2. **本地实景导入（Keeper 推送 / 共享目录扫描）**：接收 `cangling-keeper` 分片上传或指定受管共享目录中的原始影像包（GeoTIFF + XML/RPC），校验 SHA-256 后触发异步标准化流水线，生成本地 COG 与配准快视图，状态置为 `LOCAL_ARCHIVE`（若已存在对应远端编目则按物理指纹自动归并升级）。
- **强制空间红线清洗**：调用 `cangling-gdal-core` 与 PostGIS 在入库前统一完成 CRS 转 `EPSG:4326`、跨 `±180°` 反子午线多边形切分、`ST_MakeValid` 拓扑修复、真实椭球面积（`::geography`）计算以及 UTC 时间归一化。

### 3.2 自有预览与瓦片输出引擎（`catalog-tile`）
- **三级实时预览体系**：
  1. **L1 快视图预览**：直接输出标准化 WebP 快视图及四角地理坐标，支撑检索列表和三维地球极速贴图（兼容 `REMOTE_CATALOG` 与 `LOCAL_ARCHIVE`）。
  2. **L2 动态栅格瓦片（自有渲染）**：针对 `LOCAL_ARCHIVE` 影像（优先读取 COG 金字塔），通过 `cangling-gdal-core` 在进程内 `/vsimem` 完成目标瓦片窗口读取、重投影、波段组合（如真彩色、近红外假彩色、SAR 极化通道）与动态拉伸，直接输出 `256×256` / `512×512` WebP/PNG XYZ 瓦片。
  3. **L3 百万级景框矢量瓦片**：通过 PostGIS `ST_AsMVT` 输出全球/区域覆盖景框（Footprints）矢量瓦片，支撑大跨度缩放浏览。
- **`cangling-tile` 缓存协同**：
  - 配置 `CANGLING_TILE_URL` 后，栅格瓦片请求先按 `(database="catalog", item="{item_id}_{style_hash}", z, x, y)` 查询 `cangling-tile`；未命中时由 `cangling-catalog` 实时渲染并返回客户端，同时异步通过 Bearer Token 写回 `cangling-tile`（支持批量预热与失效清理）。

### 3.3 Agent MCP 服务层（`catalog-mcp`）
- 内置无状态 **Streamable HTTP `POST /mcp`** 端点（兼容 `2025-03-26`、`2025-06-18`、`2025-11-25` 协议版本），与 `cangling-keeper` 的账户级 MCP 客户端零适配对接。
- **上下文保护原则**：MCP 工具绝不向大模型直接倾倒长篇原始多边形坐标串或大体积二进制数据；统一返回精简结构化摘要（`structuredContent`）、有界尺寸快视图、以及携带 `SHA-256` 与字节大小的资源下载 URI（供 Keeper 下载核验后渲染至内嵌地球或存入结果快照）。

### 3.4 模型供数与解译协同层（`catalog-model`）
- **面向在线训练/微调**：提供基于地理包围盒或像素窗口的**在线 Patch / Chip 流式直出接口**（无需拷贝整景几十 GB 原图即可按需拉取 `512×512` 等训练切片），以及不可变的**版本化数据集快照（Dataset Snapshot）**。
- **面向 `cangling-daemon` 多算力推理**：直接导出符合 `cangling-protocol` 规范的 `RasterSource`（精确 `crs`、`geotransform`、波段数与受管文件路径/流地址），驱动昇腾/海光/NVIDIA 节点执行建筑物、道路、耕地等解译流水线，并支持将产出的掩膜栅格或矢量成果反向挂载为该景影像的衍生资产（Derived Assets）。

### 3.5 安全与鉴权边界
严格对齐 ImageBot 基础服务三权分离规范：
1. **公开/签名浏览层**：公开编目元数据检索、快视图与预览瓦片 `GET` 接口（私有资产使用短期 HMAC 签名 URL）。
2. **机器与 Keeper 传输层**：入库上传、数据同步、模型批量拉取及集群内部调用采用 `Authorization: Bearer <CANGLING_CATALOG_AUTH_TOKEN>` 或短期受限 **HMAC 传输租约（Upload/Export Lease）**。
3. **内置管理 WebUI 层**：`/ui/*` 管理接口强制校验管理员 Cookie 会话（`argon2` 密码哈希存储），禁止在浏览器 URL 中传递内部服务令牌。

---

## 4. Cargo Workspace 推荐工程结构

```text
cangling-catalog/
├── Cargo.toml                      # Rust Workspace 根配置 (统一版本与 lint: unsafe_code = "deny")
├── VERSION                         # 版本基线（与 Cargo.toml workspace.package.version 同步）
├── release.sh                      # 递增修订号、预检测试、打标签并推送远端发布脚本
├── design/                         # 架构设计、数据库模型、协议规范与讨论记录 (talks.md)
├── migrations/                     # PostgreSQL + PostGIS 版本化 SQL 迁移脚本 (sqlx migrate)
└── crates/
    ├── catalog-core/               # 领域模型、STAC 类型契约、配置解析与统一错误定义
    ├── catalog-geo/                # 空间红线校验：WGS84 转换、±180°反子午线切分、H3 网格计算
    ├── catalog-storage/            # PostGIS 数据访问层 (sqlx) + StorageBackend (POSIX / S3)
    ├── catalog-tile/               # 基于 cangling-gdal-core (Git) 的动态瓦片渲染 + cangling-tile 缓存客户端
    ├── catalog-ingest/             # 异步入库清洗流水线（转 COG / 快视图生成）与厂商 Connectors
    ├── catalog-mcp/                # Streamable HTTP MCP 协议适配器与 Agent 工具集
    ├── catalog-model/              # 在线训练 Patch 裁切、数据集快照管理与 cangling-daemon 对接
    └── catalog-server/             # Axum 主服务二进制（挂载所有 API + rust-embed 内置管理 WebUI）
```
