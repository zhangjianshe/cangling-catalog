# 02. 全球卫星影像元数据模型与数据库设计

## 1. 建模设计原则

1. **对齐 STAC 国际规范**：核心字段命名及语义遵循 STAC 1.0+ 标准及其官方扩展：
   - `eo`（Electro-Optical）：云量 `eo:cloud_cover`、波段信息。
   - `view`（View Geometry）：侧摆角 `view:off_nadir`、入射角 `view:incidence_angle`、太阳方位角/高度角。
   - `sar`（SAR）：频段 `sar:frequency_band`、极化方式 `sar:polarizations`、成像模式 `sar:instrument_mode`。
   - `sat`（Satellite）：升降轨状态 `sat:orbit_state`、相对轨道号。
2. **高频检索强类型列 + 模态专有 JSONB 扩展**：
   - 所有影像共有的时空与核心质量指标（采集时间、空间边界、分辨率 GSD、云量、侧摆角、卫星标识、传感器大类）抽取为数据库**原生强类型列**，构建高效复合索引。
   - 特定载荷独有属性（如 SAR 极化组合、高光谱通道列表、厂商特殊质量评分）统一存入 `properties JSONB` 字段，兼顾查询性能与未来新星种接入的零表结构变更。
3. **物理影像、文件资产与商业渠道三层解耦**：
   - `imagery_items` 描述客观物理成像事件；
   - `imagery_assets` 描述挂载在该影像下的各类文件（快视图、元数据 XML、本地 COG 原图）；
   - `imagery_offerings` 描述不同供应商渠道对该影像的售卖标识、库存状态与计价规则。

---

## 2. 数据库选型与扩展依赖

- **主数据库**：PostgreSQL 17+（兼容 15+，对齐现有集群 `cis-postgis`）
- **必需扩展**：
  - `postgis`：提供 `GEOMETRY` / `GEOGRAPHY` 空间数据类型、GIST 空间索引及空间交集/面积运算函数。
  - `pgcrypto` 或原生 `gen_random_uuid()`：生成全局 UUIDv7 / UUIDv4 主键。
  - `btree_gist`（可选）：支持将时间范围与空间几何组合成单棵 GiST 复合索引。

---

## 3. 核心表结构设计（PostgreSQL + PostGIS DDL 草案）

### 3.1 星座、卫星与传感器字典表

```sql
CREATE EXTENSION IF NOT EXISTS postgis;

-- 1. 星座与运营商字典表
CREATE TABLE constellations (
    code            VARCHAR(32) PRIMARY KEY,            -- 如 'WORLDVIEW', 'PLEIADES', 'JILIN-1', 'SENTINEL-2'
    name            VARCHAR(128) NOT NULL,
    operator        VARCHAR(128) NOT NULL,              -- 运营商: Maxar, Airbus, CGSTL, ESA...
    is_commercial   BOOLEAN NOT NULL DEFAULT TRUE,      -- 商业售卖 vs 免费开源
    description     TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 2. 卫星与主载荷参数表
CREATE TABLE satellites (
    satellite_id    VARCHAR(32) PRIMARY KEY,            -- 标准卫星代码，如 'WV03', 'PHR1A', 'JL1GF03D01', 'ICEYE-X2'
    constellation   VARCHAR(32) NOT NULL REFERENCES constellations(code),
    norad_id        INTEGER,                            -- NORAD 卫星编目号
    sensor_type     VARCHAR(16) NOT NULL,               -- 'OPTICAL', 'SAR', 'HYPERSPECTRAL', 'VIDEO', 'THERMAL'
    native_gsd_m    NUMERIC(6,3),                       -- 最高原生分辨率(米)
    swath_width_km  NUMERIC(8,2),                       -- 幅宽(公里)
    bands_spec      JSONB NOT NULL DEFAULT '[]',        -- 波段规格明细(名称、波长范围、各波段GSD)
    launch_date     DATE,
    status          VARCHAR(16) NOT NULL DEFAULT 'ACTIVE',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

### 3.2 影像核心元数据分区主表 (`imagery_items`)

```sql
CREATE TABLE imagery_items (
    id                  UUID NOT NULL DEFAULT gen_random_uuid(),
    stac_id             VARCHAR(160) NOT NULL,          -- 全局唯一可读标识，如 'MAXAR_WV03_104001008A...'
    canonical_hash      VARCHAR(64),                    -- 基于(卫星+采集起止时间+中心点格网)计算的物理指纹，用于跨渠道同景识别
    
    -- 平台与产品层级
    satellite_id        VARCHAR(32) NOT NULL,           -- 关联 satellites.satellite_id
    constellation       VARCHAR(32) NOT NULL,
    sensor_type         VARCHAR(16) NOT NULL,           -- 'OPTICAL' | 'SAR' | 'HYPERSPECTRAL' | 'VIDEO'
    parent_strip_id     VARCHAR(128),                   -- 所属长条带ID（条带级数据或分景归属条带）
    geometry_granularity VARCHAR(16) NOT NULL DEFAULT 'SCENE', -- 'SCENE'(标准分景) | 'STRIP'(连续条带) | 'TILE'(标准切片)
    product_level       VARCHAR(32),                    -- 'L1A', 'L1B', 'L2A', 'ORTHO_READY', 'GRD', 'SLC'
    
    -- 时空核心检索列（UTC标准时间 + WGS84几何）
    acquisition_time    TIMESTAMPTZ NOT NULL,           -- 采集中心时间（分区键）
    start_datetime      TIMESTAMPTZ,                    -- 条带/景起始采集时间
    end_datetime        TIMESTAMPTZ,                    -- 条带/景结束采集时间
    footprint           GEOMETRY(MultiPolygon, 4326) NOT NULL, -- 有效覆盖多边形（跨±180°经线已切分为MultiPolygon）
    bbox                DOUBLE PRECISION[4] NOT NULL,   -- [min_lon, min_lat, max_lon, max_lat]
    area_km2            NUMERIC(12,2) NOT NULL,         -- 真实椭球面积 ST_Area(footprint::geography)/1e6
    h3_res5_cells       BIGINT[],                       -- 可选：覆盖的 H3 (Resolution 5) 格网ID数组，用于热力统计与极速初筛
    
    -- 通用高频质量与观测几何指标
    gsd                 NUMERIC(6,3) NOT NULL,          -- 主产品地面分辨率(米)
    cloud_cover         NUMERIC(5,2),                   -- 云量百分比 (0.00 - 100.00；SAR 置为 NULL)
    off_nadir           NUMERIC(5,2),                   -- 侧摆角/离轴角 (度，0 - 90)
    sun_elevation       NUMERIC(5,2),                   -- 太阳高度角 (度，光学适用)
    incidence_angle     NUMERIC(5,2),                   -- 雷达入射角/观测入射角 (度)
    
    -- 多模态扩展属性 (严格对齐 STAC Item properties)
    properties          JSONB NOT NULL DEFAULT '{}',
    /*
       示例 (SAR):
       {
         "sar:frequency_band": "X",
         "sar:polarizations": ["VV", "VH"],
         "sar:instrument_mode": "Spotlight",
         "sat:orbit_state": "ascending"
       }
       示例 (光学):
       {
         "view:sun_azimuth": 148.2,
         "eo:snow_cover": 0.0,
         "cangling:pan_gsd": 0.31,
         "cangling:ms_gsd": 1.24
       }
    */
    
    -- 全局资产可用状态
    availability_status VARCHAR(20) NOT NULL DEFAULT 'REMOTE_CATALOG',
    -- 'LOCAL_ARCHIVE' (本地已有原图可直接分发)
    -- 'REMOTE_CATALOG' (外部厂商编目，需采购拉取)
    -- 'OFFLINE_TAPE' (本地冷备磁带/归档存储，需解冻)
    
    has_quicklook       BOOLEAN NOT NULL DEFAULT FALSE, -- 本地已生成 quicklook 或远端具备可按需代理转换缓存的缩略图资产时为 TRUE
    is_visible          BOOLEAN NOT NULL DEFAULT TRUE,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    
    PRIMARY KEY (id, acquisition_time)
) PARTITION BY RANGE (acquisition_time);
```

> **分区建议**：由于 90% 以上的遥感检索均带有时间区间过滤，按 `acquisition_time` 进行声明式范围分区（历史年份可**按年分区**，近 3 年高频增长期可**按月或按季度分区**），可将单分区行数控制在百万至千万级以内，保证空间索引常驻内存。

### 3.3 影像资产明细表 (`imagery_assets`)

```sql
CREATE TABLE imagery_assets (
    asset_id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    item_id             UUID NOT NULL,
    item_acq_time       TIMESTAMPTZ NOT NULL,           -- 配合分区主表关联检索
    asset_key           VARCHAR(32) NOT NULL,           -- 'thumbnail', 'quicklook', 'visual_cog', 'analytic_cog', 'raw_archive', 'rpc', 'metadata_xml', 'derived_mask'
    asset_role          VARCHAR(32) NOT NULL,           -- STAC roles: 'thumbnail', 'overview', 'data', 'metadata', 'labels'
    storage_backend     VARCHAR(32) NOT NULL,           -- 'POSIX_SHARED' (本地/NFS/Samba), 'S3_INTERNAL', 'VENDOR_PROXY', 'OSS_PUBLIC'
    href                TEXT NOT NULL,                  -- 受管相对路径 (posix://cog/2026/...)、内部S3路径 (s3://...) 或外部URI
    mime_type           VARCHAR(64) NOT NULL,           -- 'image/webp', 'image/tiff; application=geotiff; profile=cloud-optimized'
    file_size_bytes     BIGINT,
    checksum_sha256     VARCHAR(64),
    raster_meta         JSONB NOT NULL DEFAULT '{}',    -- 缓存精确 CRS、width、height、bands、geotransform[6]，直供预览瓦片与 cangling-daemon
    extra_metadata      JSONB NOT NULL DEFAULT '{}',    -- 如快视图四角贴图坐标、COG波段映射与拉伸统计值
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (item_id, asset_key)
);
```

### 3.4 商业渠道编目映射与计价规则表 (`imagery_offerings` & `pricing_policies`)

解决“同一物理景在多代理商重复出现”及“按面积裁切询价”问题：

```sql
CREATE TABLE imagery_offerings (
    offering_id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    item_id             UUID NOT NULL,
    vendor_code         VARCHAR(32) NOT NULL,           -- 渠道/供应商代码，如 'MAXAR_DIRECT', 'AIRBUS_ONEATLAS', 'AGENT_A'
    vendor_scene_id     VARCHAR(128) NOT NULL,          -- 该渠道内部景ID（下单时传递给渠道API的参数）
    vendor_catalog_raw  JSONB,                          -- 保留渠道原始关键字段备查
    min_order_area_km2  NUMERIC(8,2) DEFAULT 25.0,      -- 该渠道最小起订面积 (km²)
    min_order_width_km  NUMERIC(6,2) DEFAULT 2.0,       -- 裁切订单最小边长要求 (km)
    unit_price_per_km2  NUMERIC(10,2),                  -- 基准参考单价
    currency            VARCHAR(8) DEFAULT 'CNY',       -- 币种 ('CNY' / 'USD')
    delivery_sla_hours  INTEGER,                        -- 预计交付时效(小时)
    is_orderable        BOOLEAN NOT NULL DEFAULT TRUE,
    last_synced_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (vendor_code, vendor_scene_id)
);
```

### 3.5 数据导入与分片传输任务表 (`ingest_jobs`)

支撑 `cangling-keeper` 桌面工作站大文件断点续传导入、本地共享目录扫描入库及异步转 COG 流水线状态追踪：

```sql
CREATE TABLE ingest_jobs (
    job_id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    source_kind         VARCHAR(32) NOT NULL,           -- 'KEEPER_UPLOAD', 'SHARED_DIR_SCAN', 'VENDOR_HARVEST', 'REMOTE_PULL'
    source_ref          VARCHAR(256),                   -- 客户端会话标识、目录路径或连接器批次号
    file_name           VARCHAR(256) NOT NULL,
    expected_bytes      BIGINT,
    received_bytes      BIGINT NOT NULL DEFAULT 0,
    expected_sha256     VARCHAR(64),
    staging_path        TEXT,                           -- 临时分片落盘路径（完整校验 SHA-256 后再原子转入正式存储）
    status              VARCHAR(24) NOT NULL DEFAULT 'UPLOADING',
    -- 'UPLOADING' -> 'VERIFYING' -> 'NORMALIZING' (空间清洗/转COG/提快视图) -> 'COMPLETED' | 'FAILED'
    target_item_id      UUID,                           -- 入库成功后关联的 imagery_items.id
    error_message       TEXT,
    lease_expires_at    TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_ingest_jobs_status ON ingest_jobs (status, created_at DESC);
```

### 3.6 模型数据集快照与关联表 (`model_datasets` & `model_dataset_items`)

支撑 AI 模型训练样本集版本固化、在线 Patch 流式拉取以及向 `cangling-daemon` 批量下发推理任务：

```sql
CREATE TABLE model_datasets (
    dataset_id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code                VARCHAR(64) NOT NULL UNIQUE,    -- 如 'henan-farmland-2026q3-v1'
    name                VARCHAR(128) NOT NULL,
    task_type           VARCHAR(32) NOT NULL,           -- 对齐 cangling-protocol: 'buildings', 'roads', 'farmland', 'crop_classification', 'custom'
    aoi_geom            GEOMETRY(MultiPolygon, 4326),   -- 数据集目标空间范围（可选）
    filter_criteria     JSONB NOT NULL DEFAULT '{}',    -- 冻结创建该数据集时的时空/分辨率/云量筛选条件
    patch_spec          JSONB NOT NULL DEFAULT '{}',    -- 默认切片规格，如 {"tile_size": 512, "overlap": 64, "bands": [1,2,3], "target_gsd": 0.5}
    item_count          INTEGER NOT NULL DEFAULT 0,
    is_frozen           BOOLEAN NOT NULL DEFAULT FALSE, -- 冻结后禁止增删条目，保证训练实验可复现
    manifest_sha256     VARCHAR(64),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE model_dataset_items (
    dataset_id          UUID NOT NULL REFERENCES model_datasets(dataset_id) ON DELETE CASCADE,
    item_id             UUID NOT NULL,
    item_acq_time       TIMESTAMPTZ NOT NULL,
    role                VARCHAR(24) NOT NULL DEFAULT 'train', -- 'train' | 'val' | 'test' | 'inference'
    label_asset_id      UUID,                           -- 可选关联标注或已回流的解译掩膜 asset_id
    added_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (dataset_id, item_id)
);
```

### 3.6 Web 管理控制台管理员账户与会话表（`admin_users` & `admin_sessions`）

对应迁移脚本 `migrations/0003_admin_auth_tables.sql`，遵循苍灵三层鉴权规范：浏览器管理控制台通过 `Argon2id` 密码哈希校验并签发 `HttpOnly; SameSite=Strict` 会话 Cookie，杜绝在前端 URL 或页面脚本中暴露机器间 `Bearer Token`：

```sql
CREATE TABLE admin_users (
    username        VARCHAR(64) PRIMARY KEY,
    password_hash   TEXT NOT NULL,                      -- Argon2id PHC 字符串（严禁存储明文密码）
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE admin_sessions (
    token           VARCHAR(64) PRIMARY KEY,            -- UUID v4 随机不透明会话令牌
    username        VARCHAR(64) NOT NULL REFERENCES admin_users(username) ON DELETE CASCADE,
    expires_at      TIMESTAMPTZ NOT NULL,               -- 默认滑动有效期 2 小时（UTC）
    last_seen_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_admin_sessions_expires ON admin_sessions (expires_at);
```

---

## 4. 索引策略（面向亿级规模）

在 `imagery_items` 主表（自动级联到所有时间分区）上建立以下核心索引：

```sql
-- 1. 空间 GIST 索引（支撑框选、多边形相交 ST_Intersects）
CREATE INDEX idx_imagery_items_footprint ON imagery_items USING GIST (footprint);

-- 2. 高频属性复合 B-Tree 索引（时间倒序 + 传感器类型 + 分辨率 + 云量）
CREATE INDEX idx_imagery_items_core_filter
    ON imagery_items (acquisition_time DESC, sensor_type, gsd, cloud_cover)
    WHERE is_visible = TRUE;

-- 3. 卫星与条带溯源索引
CREATE INDEX idx_imagery_items_sat_acq ON imagery_items (satellite_id, acquisition_time DESC);
CREATE INDEX idx_imagery_items_strip ON imagery_items (parent_strip_id) WHERE parent_strip_id IS NOT NULL;
CREATE INDEX idx_imagery_items_stac_id ON imagery_items (stac_id);

-- 4. JSONB GIN 索引（支撑 SAR 极化方式、成像模式等动态键值查询）
CREATE INDEX idx_imagery_items_props_gin ON imagery_items USING GIN (properties jsonb_path_ops);
```

---

## 5. 关键空间工程规范

### 5.1 反子午线（`±180°` 经线）与几何合法性
- 全球极轨卫星经过太平洋反子午线时，原始四角经度可能出现 `[179.5, -179.6]`。若直接构造 `Polygon`，PostGIS 平面几何会将其视为横跨整个地球（`-179.6` 到 `+179.5`）的错误多边形。
- **强制规范**：所有 Connector 入库前必须检测经度跨度是否超过 `180°`，使用反子午线切分算法（如 GDAL / Shapely / PostGIS `ST_Split` 或 `ST_WrapX`）将其切分为沿 `180°` 与 `-180°` 闭合的 `MultiPolygon`，并执行 `ST_MakeValid` 确保无自相交环。

### 5.2 AOI 检索与有效覆盖率实时计算示例
当用户传入目标区域多边形 `:user_aoi`（WGS84）检索分辨率优于 1 米、云量低于 15% 的光学影像，并希望按覆盖率排序时：

```sql
WITH target AS (
    SELECT
        ST_GeomFromGeoJSON(:user_aoi_geojson)::geometry(Geometry, 4326) AS geom,
        ST_Area(ST_GeomFromGeoJSON(:user_aoi_geojson)::geography) / 1e6 AS aoi_area_km2
)
SELECT
    i.id,
    i.stac_id,
    i.satellite_id,
    i.acquisition_time,
    i.gsd,
    i.cloud_cover,
    i.availability_status,
    ROUND((ST_Area(ST_Intersection(i.footprint, t.geom)::geography) / 1e6)::numeric, 2) AS overlap_area_km2,
    ROUND(((ST_Area(ST_Intersection(i.footprint, t.geom)::geography) / 1e6) / NULLIF(t.aoi_area_km2, 0) * 100)::numeric, 2) AS aoi_coverage_pct
FROM imagery_items i
CROSS JOIN target t
WHERE i.is_visible = TRUE
  AND i.acquisition_time >= :start_time
  AND i.acquisition_time <= :end_time
  AND i.sensor_type = 'OPTICAL'
  AND i.gsd <= 1.0
  AND i.cloud_cover <= 15.0
  AND ST_Intersects(i.footprint, t.geom)
ORDER BY aoi_coverage_pct DESC, i.acquisition_time DESC
LIMIT 100;
```

---

## 6. 物理资产双存储引擎设计（`POSIX_SHARED` + `S3_INTERNAL` 混合并存）

为同时满足单机/部门级零外部依赖部署与百 TB ～ PB 级多节点横向扩容需求，`catalog-storage` 采用**“本地目录暂存 + 可插拔双归档后端混合并存”**架构：

1. **双模式平滑切换与历史数据混读**：
   - **未配置 `CATALOG_S3_ENDPOINT`（默认）**：新入库资产写入 `CATALOG_DATA_DIR` 下的 `raw/`、`cog/`、`quicklooks/`、`derived/`，数据库记录 `storage_backend = 'POSIX_SHARED'`、`href = 'posix://...'`。
   - **配置 `CATALOG_S3_ENDPOINT`（兼容 RustFS / MinIO / Ceph RGW / 云厂商 OSS）**：本地 `staging/` 仅作为分片断点接收与 GDAL 转码高速暂存区；定稿后的 COG、快视图与原始归档自动流式上传（大文件自动启用 **S3 Multipart Upload 分片上传**）至目标 Bucket，数据库记录 `storage_backend = 'S3_INTERNAL'`、`href = 's3://<bucket>/<key>'`。
   - **同库混合读取**：读取侧按每条 `imagery_assets` 自身的 `storage_backend` / `href` 协议头（`posix://` vs `s3://`）自动路由，即使同一套样本集内同时包含早期本地磁盘影像与新入库 S3 影像，动态镶嵌切片亦可无缝混读。
2. **GDAL `/vsis3/` 免下载实时瓦片与模型采样**：
   - 启动时通过 `gdal::config::set_config_option` 向进程内 `libgdal` 注入 S3 端点与凭证（支持 Path-Style 内网寻址）。
   - `PosixStorage::resolve_gdal_dataset_path` 自动将 `s3://<bucket>/<key>` 映射为 `/vsis3/<bucket>/<key>`，使 `catalog-tile` 与 `catalog-model` 无需下载整景几十 GB 原图，直接通过 HTTP `Range` 按块读取瓦片像素。
3. **S3 自描述灾备防线（伴随 `.stac.json` 元数据身份证）**：
   - 每次将影像归档至 `S3_INTERNAL` 时，自动在 S3 同目录伴随写入一份完整 STAC 1.0 Feature 快照（`cog/YYYY/MM/{item_id}.stac.json`，内含 `stac_id`、时空边界、卫星参数及各资产 `SHA-256` 校验码），确保极端情况下即使脱离数据库亦能自解释并支持 100% 反向扫描重建。
4. **环境变量契约（严禁硬编码凭证）**：
   - `CATALOG_S3_ENDPOINT`：S3 API 地址（如 `http://127.0.0.1:9000`）
   - `CATALOG_S3_PUBLIC_ENDPOINT`：可选，面向外部浏览器/客户端签发预签名直链的公开访问地址
   - `CATALOG_S3_BUCKET`：存储桶名（默认 `cangling-imagery`，启动时自动幂等建桶）
   - `CATALOG_S3_REGION`：签名区域（默认 `cn-north-1`）
   - `CATALOG_S3_ACCESS_KEY` / `CATALOG_S3_SECRET_KEY`：访问密钥对
   - `CATALOG_S3_PATH_STYLE`：是否启用 Path-Style 寻址（默认 `true`，适配内网 IP 与私有化 RustFS/MinIO）


---

## 7. 系统全局运行配置表（`catalog_system_settings`）

为支撑私有化离线内网与互联网混合部署场景下的全局策略控制（例如**全局允许或禁止联网查询外部卫星目录**），引入轻量级键值配置表（`migrations/0006_system_settings.sql`）：

```sql
CREATE TABLE IF NOT EXISTS catalog_system_settings (
    setting_key     VARCHAR(64) PRIMARY KEY,
    setting_value   JSONB NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

- **两级控制优先级（部署级边界优先于运行时开关）**：
  1. **部署级硬开关（`CATALOG_ALLOW_ONLINE_SEARCH`）**：设为 `false` 时（涉密/纯内网隔离部署），系统在进程级硬锁定禁止一切外部在线检索与 STAC 联网发现，管理员亦不可在界面越权开启。
  2. **管理员全局持久化开关（`setting_key = 'online_search_enabled'`）**：当 `CATALOG_ALLOW_ONLINE_SEARCH=true` 时，默认允许联网补充检索；管理员可在控制台通过 `POST /api/v1/settings/online-search` 动态开启或关闭全站联网查询策略，状态持久化至 `catalog_system_settings`。
