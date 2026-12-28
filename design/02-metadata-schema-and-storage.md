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
   - `cc_imagery_items` 描述客观物理成像事件；
   - `cc_imagery_assets` 描述挂载在该影像下的各类文件（快视图、元数据 XML、本地 COG 原图）；
   - `cc_imagery_offerings` 描述不同供应商渠道对该影像的售卖标识、库存状态与计价规则。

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
CREATE TABLE cc_constellations (
    code            VARCHAR(32) PRIMARY KEY,            -- 如 'WORLDVIEW', 'PLEIADES', 'JILIN-1', 'SENTINEL-2'
    name            VARCHAR(128) NOT NULL,
    operator        VARCHAR(128) NOT NULL,              -- 运营商: Maxar, Airbus, CGSTL, ESA...
    is_commercial   BOOLEAN NOT NULL DEFAULT TRUE,      -- 商业售卖 vs 免费开源
    description     TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 2. 卫星与主载荷参数表
CREATE TABLE cc_satellites (
    satellite_id    VARCHAR(32) PRIMARY KEY,            -- 标准卫星代码，如 'WV03', 'PHR1A', 'JL1GF03D01', 'ICEYE-X2'
    constellation   VARCHAR(32) NOT NULL REFERENCES cc_constellations(code),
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

    ('GF1',        'GAOFEN',     39150, 'OPTICAL', 2.000, 60.00, '[{"name":"PAN","gsd":2.0},{"name":"B","gsd":8.0},{"name":"G","gsd":8.0},{"name":"R","gsd":8.0},{"name":"NIR","gsd":8.0},{"name":"WFV","gsd":16.0}]'::jsonb, '2013-04-26', 'ACTIVE'),
    ('GF2',        'GAOFEN',     40118, 'OPTICAL', 0.800, 45.00, '[{"name":"PAN","gsd":0.8},{"name":"B","gsd":3.2},{"name":"G","gsd":3.2},{"name":"R","gsd":3.2},{"name":"NIR","gsd":3.2}]'::jsonb, '2014-08-19', 'ACTIVE'),
    ('GF6',        'GAOFEN',     43484, 'OPTICAL', 2.000, 90.00, '[{"name":"PAN","gsd":2.0},{"name":"B","gsd":8.0},{"name":"G","gsd":8.0},{"name":"R","gsd":8.0},{"name":"NIR","gsd":8.0},{"name":"WFV-8Band","gsd":16.0}]'::jsonb, '2018-06-02', 'ACTIVE'),
    ('GF7',        'GAOFEN',     44703, 'OPTICAL', 0.650, 20.00, '[{"name":"BWD-PAN","gsd":0.65},{"name":"FWD-PAN","gsd":0.80},{"name":"MUX-4Band","gsd":2.60}]'::jsonb, '2019-11-03', 'ACTIVE')

### 3.2 影像核心元数据分区主表 (`cc_imagery_items`)

```sql
CREATE TABLE cc_imagery_items (
    id                  UUID NOT NULL DEFAULT gen_random_uuid(),
    stac_id             VARCHAR(160) NOT NULL,          -- 全局唯一可读标识，如 'MAXAR_WV03_104001008A...'
    canonical_hash      VARCHAR(64),                    -- 基于(卫星+采集起止时间+中心点格网)计算的物理指纹，用于跨渠道同景识别
    
    -- 平台与产品层级
    satellite_id        VARCHAR(32) NOT NULL,           -- 关联 cc_satellites.satellite_id
    constellation       VARCHAR(32) NOT NULL,
    sensor_type         VARCHAR(16) NOT NULL,           -- 'OPTICAL' | 'SAR' | 'HYPERSPECTRAL' | 'VIDEO'
    parent_strip_id     VARCHAR(128),                   -- 所属长条带ID（条带级数据或分景归属条带）
    geometry_granularity VARCHAR(16) NOT NULL DEFAULT 'SCENE', -- 'SCENE'(标准分景) | 'STRIP'(连续条带) | 'TILE'(标准切片)
    product_level       VARCHAR(32),                    -- 'L1A', 'L1B', 'L2A', 'ORTHO_READY', 'GRD', 'SLC'
    
    -- 时空核心检索列（UTC标准时间 + WGS84几何）
    acquisition_time    TIMESTAMPTZ NOT NULL,           -- 采集中心时间（分区键）
    start_datetime      TIMESTAMPTZ,                    -- 条带/景起始采集时间
    end_datetime        TIMESTAMPTZ,                    -- 条带/景结束采集时间
    footprint           GEOMETRY(MultiPolygon, 4326) NOT NULL, -- 真实有效像元覆盖多边形（剔除正北 GeoTIFF 四周 NoData 空白三角角，跨±180°经线已切分为MultiPolygon）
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

### 3.3 影像资产明细表 (`cc_imagery_assets`)

```sql
CREATE TABLE cc_imagery_assets (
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

### 3.4 商业渠道编目映射与计价规则表 (`cc_imagery_offerings` & `pricing_policies`)

解决“同一物理景在多代理商重复出现”及“按面积裁切询价”问题：

```sql
CREATE TABLE cc_imagery_offerings (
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

### 3.5 自动化数据导入、人工审核与分片传输任务表 (`cc_ingest_jobs`)

支撑后台自动目录监听（`AUTO_WATCH_DIR`）、共享目录批量扫描（`SHARED_DIR_SCAN`）、`cangling-keeper` 桌面工作站大文件断点续传（`KEEPER_UPLOAD`）、外部目录拉取（`REMOTE_PULL`）、缺失空间元数据人工审核补全（`NEEDS_REVIEW`）及按天入库统计：

```sql
CREATE TABLE cc_ingest_jobs (
    job_id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    source_kind         VARCHAR(32) NOT NULL,           -- 'AUTO_WATCH_DIR', 'KEEPER_UPLOAD', 'SHARED_DIR_SCAN', 'VENDOR_HARVEST', 'REMOTE_PULL', 'GF_PREPROC'
    source_ref          VARCHAR(256),                   -- 客户端会话标识、源文件路径或连接器批次号
    file_name           VARCHAR(256) NOT NULL,
    expected_bytes      BIGINT,
    received_bytes      BIGINT NOT NULL DEFAULT 0,
    expected_sha256     VARCHAR(64),
    staging_path        TEXT,                           -- 临时分片落盘路径（完整校验 SHA-256 后再原子转入正式存储）
    status              VARCHAR(24) NOT NULL DEFAULT 'UPLOADING',
    -- 'PENDING' | 'UPLOADING' -> 'VERIFYING' -> 'NORMALIZING' (空间清洗/转COG/提快视图) -> 'COMPLETED' | 'NEEDS_REVIEW' (缺CRS/范围待人工审核) | 'REJECTED' | 'FAILED'
    target_item_id      UUID,                           -- 入库成功后关联的 cc_imagery_items.id
    error_message       TEXT,                           -- 失败报错或待人工审核缺失项说明
    review_context      JSONB NOT NULL DEFAULT '{}'::jsonb, -- 待审核上下文（raw_href、实测宽高波段、缺失字段列表等）
    lease_expires_at    TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_cc_ingest_jobs_status ON cc_ingest_jobs (status, created_at DESC);
CREATE INDEX idx_cc_ingest_jobs_created_at ON cc_ingest_jobs (created_at DESC);
```

### 3.6 模型数据集快照与关联表 (`cc_model_datasets` & `cc_model_dataset_items`)

支撑 AI 模型训练样本集版本固化、在线 Patch 流式拉取以及向 `cangling-daemon` 批量下发推理任务：

```sql
CREATE TABLE cc_model_datasets (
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

CREATE TABLE cc_model_dataset_items (
    dataset_id          UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    item_id             UUID NOT NULL,
    item_acq_time       TIMESTAMPTZ NOT NULL,
    role                VARCHAR(24) NOT NULL DEFAULT 'train', -- 'train' | 'val' | 'test' | 'inference'
    label_asset_id      UUID,                           -- 可选关联标注或已回流的解译掩膜 asset_id
    added_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (dataset_id, item_id)
);
```

### 3.6 Web 管理控制台管理员账户与会话表（`cc_admin_users` & `cc_admin_sessions`）

对应迁移脚本 `migrations/0003_admin_auth_tables.sql`，遵循 ImageBot 三层鉴权规范：浏览器管理控制台通过 `Argon2id` 密码哈希校验并签发 `HttpOnly; SameSite=Strict` 会话 Cookie，杜绝在前端 URL 或页面脚本中暴露机器间 `Bearer Token`：

```sql
CREATE TABLE cc_admin_users (
    username        VARCHAR(64) PRIMARY KEY,
    password_hash   TEXT NOT NULL,                      -- Argon2id PHC 字符串（严禁存储明文密码）
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE cc_admin_sessions (
    token           VARCHAR(64) PRIMARY KEY,            -- UUID v4 随机不透明会话令牌
    username        VARCHAR(64) NOT NULL REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    expires_at      TIMESTAMPTZ NOT NULL,               -- 默认滑动有效期 2 小时（UTC）
    last_seen_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_cc_admin_sessions_expires ON cc_admin_sessions (expires_at);
```

---

## 4. 索引策略（面向亿级规模）

在 `cc_imagery_items` 主表（自动级联到所有时间分区）上建立以下核心索引：

```sql
-- 1. 空间 GIST 索引（支撑框选、多边形相交 ST_Intersects）
CREATE INDEX idx_cc_imagery_items_footprint ON cc_imagery_items USING GIST (footprint);

-- 2. 高频属性复合 B-Tree 索引（时间倒序 + 传感器类型 + 分辨率 + 云量）
CREATE INDEX idx_cc_imagery_items_core_filter
    ON cc_imagery_items (acquisition_time DESC, sensor_type, gsd, cloud_cover)
    WHERE is_visible = TRUE;

-- 3. 卫星与条带溯源索引
CREATE INDEX idx_cc_imagery_items_sat_acq ON cc_imagery_items (satellite_id, acquisition_time DESC);
CREATE INDEX idx_cc_imagery_items_strip ON cc_imagery_items (parent_strip_id) WHERE parent_strip_id IS NOT NULL;
CREATE INDEX idx_cc_imagery_items_stac_id ON cc_imagery_items (stac_id);

-- 4. JSONB GIN 索引（支撑 SAR 极化方式、成像模式等动态键值查询）
CREATE INDEX idx_cc_imagery_items_props_gin ON cc_imagery_items USING GIN (properties jsonb_path_ops);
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
FROM cc_imagery_items i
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
   - **同库混合读取**：读取侧按每条 `cc_imagery_assets` 自身的 `storage_backend` / `href` 协议头（`posix://` vs `s3://`）自动路由，即使同一套样本集内同时包含早期本地磁盘影像与新入库 S3 影像，动态镶嵌切片亦可无缝混读。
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

## 7. 系统全局运行配置表（`cc_system_settings`）

为支撑私有化离线内网与互联网混合部署场景下的全局策略控制（例如**全局允许或禁止联网查询外部卫星目录**），引入轻量级键值配置表（`migrations/0006_system_settings.sql`）：

```sql
CREATE TABLE IF NOT EXISTS cc_system_settings (
    setting_key     VARCHAR(64) PRIMARY KEY,
    setting_value   JSONB NOT NULL,
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

- **两级控制优先级与公开 STAC 数据源持久化配置**：
  1. **部署级硬开关（`CATALOG_ALLOW_ONLINE_SEARCH`）**：设为 `false` 时（涉密/纯内网隔离部署），系统在进程级硬锁定禁止一切外部在线检索与 STAC 联网发现，管理员亦不可在界面越权开启。
  2. **管理员全局持久化开关（`setting_key = 'online_search_enabled'`）**：当 `CATALOG_ALLOW_ONLINE_SEARCH=true` 时，默认允许联网检索；管理员可在「卫星与接口」页或顶栏系统信息面板通过 `POST /api/v1/settings/online-search` 动态开启或关闭全站在线搜索策略，状态持久化至 `cc_system_settings`。
  3. **公开卫星数据源列表（`setting_key = 'public_stac_sources'`）**：以 JSONB 数组持久化配置的免费公开 STAC 1.0+ 数据源（包含 `id`、`name`、`vendor_code`、`search_url`、`collections`、`enabled`），默认内置 Element84 Earth Search (AWS Open Data) 与 Microsoft Planetary Computer 预设；管理员可通过 `POST /api/v1/settings/public-sources` 与 `DELETE /api/v1/settings/public-sources/{id}` 在线增删改及启停各数据源（所有 `search_url` 均强制经过 HTTPS 与内网/元数据地址 SSRF 校验）。
  4. **全局系统运行参数（`setting_key = 'system_params_config'`）**：管理员可通过顶栏「系统参数」双栏配置对话框（`GET/POST /api/v1/settings/system-params`）在线维护并热更新：
     - **基础数据目录（`base_data`）**：`base_data_dir`（覆盖 `CANGLING_BASE_DATA_DIR`，供 `cangling-data` 自动匹配 `dem/`、`geoid/` 与 `ref/` 基准影像）、可选显式 `default_dem` 与 `default_ref_raster`，支持 `POST /api/v1/settings/system-params/probe-base-data` 在线巡检目录资源就绪状态；
     - **瓦片缓存配置（`tile_cache`）**：`remote_enabled`、`base_url`（`CANGLING_TILE_URL`）、`database`（`CANGLING_TILE_DATABASE`）、脱敏存储的 `auth_token`（`CANGLING_TILE_AUTH_TOKEN`，GET 接口仅返回 `has_auth_token`）以及三维地球底图本地磁盘缓存开关 `earth_disk_cache_enabled`，支持 `POST /api/v1/settings/system-params/test-tile-cache` 连通性探测与 `POST /api/v1/settings/system-params/clear-earth-cache` 磁盘缓存清理。
- **入库与远程拉取任务细粒度进度（`cc_ingest_jobs.expected_bytes` + `cc_ingest_jobs.review_context`）**：
  - `REMOTE_PULL` 在通过本地 Range 代理探测远端 COG 头与空间窗口后自动写入预估总字节数 `expected_bytes`，并在分条带（`512` 行 Strip）/分波段拉取及本地 COG 金字塔转码各阶段向 `review_context` 增量合并 `{ "progress_pct": 0..100, "progress_stage": "...", "bands_done": k, "bands_total": n }`，供任务队列与详情面板展示实时进度条、百分比、当前波段阶段与传输速率。

- **服务重启后的任务恢复（无 Schema 变更）**：
  - `REMOTE_PULL` 创建时把原始请求写入 `review_context.pull_request`（`crop_bbox`、`prefer_multispectral`）；流水线运行期间每 20 秒刷新 `updated_at` 作为心跳。
  - 服务启动 3 秒后及此后每 30 秒执行恢复：用 `UPDATE … WHERE job_id IN (SELECT … FOR UPDATE SKIP LOCKED)` 原子认领心跳超过 90 秒的进行中 `REMOTE_PULL`（多实例部署下同一任务只会被一个实例认领），按记录参数从头重新拉取，`review_context.resume_count` 累加，超过 3 次标记失败；若目标条目已是 `LOCAL_ARCHIVE` 则直接标记完成；旧版任务缺少参数时，整景拉取按默认参数恢复，区域裁切标记失败并提示重新发起。
  - 其他服务端处理任务（目录扫描、自动盯盘、上传后的校验/转码）无心跳，超过 30 分钟无进展即标记失败；自动盯盘目录中的源文件会在下次巡检时重新入库。客户端驱动的 `KEEPER_UPLOAD + UPLOADING` 断点续传不受影响。

### 3.9 多用户账号体系、数据集归属与开放共享（迁移 `0008`、`0009`）

```sql
ALTER TABLE cc_admin_users
    ADD COLUMN role          VARCHAR(16) NOT NULL DEFAULT 'user' CHECK (role IN ('admin', 'user')),
    ADD COLUMN display_name  VARCHAR(64),
    ADD COLUMN is_disabled   BOOLEAN     NOT NULL DEFAULT FALSE,
    ADD COLUMN created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW();

ALTER TABLE cc_model_datasets
    ADD COLUMN created_by   VARCHAR(64),                 -- 创建人用户名；机器 Token 调用记为 'machine'
    ADD COLUMN locked_by    VARCHAR(64),                 -- 锁定版本操作人
    ADD COLUMN locked_at    TIMESTAMPTZ,                 -- 锁定时间 (UTC)
    ADD COLUMN description  TEXT,                        -- 备注
    ADD COLUMN is_public    BOOLEAN NOT NULL DEFAULT FALSE; -- FALSE = 私有（仅自己），TRUE = 开放共享
CREATE INDEX idx_cc_model_datasets_owner_created  ON cc_model_datasets (created_by, created_at DESC);
CREATE INDEX idx_cc_model_datasets_public_created ON cc_model_datasets (is_public, created_at DESC);
```

- **角色**：`admin`（全部数据集运维、入库与系统设置、用户管理）与 `user`（检索影像、管理自己的数据集、浏览及向未锁定的开放共享数据集追加新影像）。内置账号 `admin` 恒为管理员；机器 Bearer Token 视同管理员，操作人记为 `machine`。
- **可见性与“加入已有数据集”检索边界**：
  - `GET /api/v1/model/datasets`：普通用户默认返回 `created_by = 本人 OR is_public = TRUE`（传 `scope=mine` 仅返回本人）；管理员默认返回全库（传 `scope=mine` 仅返回本人）。
  - **加入已有数据集检索（`GET /api/v1/model/datasets?scope=appendable&q=...`）**：**无论普通用户还是管理员**，统一严格过滤 `WHERE (created_by = 当前用户 OR is_public = TRUE)` 并按关键字 `q` 匹配名称、编码、用途或创建人，确保向已有数据集加图时绝不混入其他用户的私有数据集。
  - **协作追加规则**：对 `is_public = TRUE` 的开放共享数据集，其他已登录用户可在该数据集处于**未锁定（`is_frozen = FALSE`）**状态时通过 `PATCH` 追加新影像（`add_item_ids`）；修改数据集参数、切换私有/开放属性、切换锁定状态、移除既有影像及删除数据集仍严格仅限创建人或管理员。
- **删除**：`DELETE /api/v1/model/datasets/{code}`，仅创建人或管理员可删；已锁定版本须在请求体中提交 `confirm_code` 与数据集编码完全一致。删除仅移除 `cc_model_datasets` 及级联的 `cc_model_dataset_items`，不删除任何影像条目、资产或原图文件。
- **用户管理**（仅管理员）：`GET/POST /api/v1/users`、`POST /api/v1/users/{username}/password`（重置密码并注销其会话）、`POST /api/v1/users/{username}/disabled`（停用/启用，停用即刻注销会话；不可停用 `admin`）。

### 3.10 卫星轨道根数缓存与实时轨道预报（迁移 `0010`）

```sql
ALTER TABLE cc_satellites
    ADD COLUMN tle_name       VARCHAR(64),
    ADD COLUMN tle_line1      VARCHAR(80),
    ADD COLUMN tle_line2      VARCHAR(80),
    ADD COLUMN tle_epoch      TIMESTAMPTZ,   -- 根数历元 (UTC)
    ADD COLUMN tle_source     VARCHAR(32),   -- CELESTRAK / TLE_API / MANUAL
    ADD COLUMN tle_fetched_at TIMESTAMPTZ;   -- 最近获取时间 (UTC)
```

- **根数获取**：`GET /api/v1/satellites/{satellite_id}/orbit` 读取缓存；缓存超过 6 小时且部署与运行时均允许联网（`CATALOG_ALLOW_ONLINE_SEARCH` + `online_search_enabled`）时，按 `norad_id` 先查 CelesTrak、失败回退 `tle.ivanstanojevic.me`，严格校验校验位与 NORAD 编号一致后回写。刷新失败时继续用旧根数预报，并在响应中标记 `stale`。
- **离线部署**：管理员通过 `POST /api/v1/satellites/{satellite_id}/tle`（`{name?, line1, line2}`）手工导入，编号须与登记的 `norad_id` 一致。
- **预报算法**：`catalog-geo::orbit` 内置 SGP4 近地分支（WGS-72 根数常数，经 Vallado 00005 参考向量验证），TEME → GMST 旋转 → WGS84 大地坐标，输出星下点 `[lon, lat]`（EPSG:4326）与椭球高；周期 ≥ 225 分钟的深空轨道不支持。
- **响应内容**：当前星下点、高度、速度，轨道周期 / 倾角 / 近远地点，按时间采样的 `samples: [[t_ms, lon, lat, alt_km], …]`（默认过去半圈 + 未来 1.5 圈、步长 30 s、上限 2000 点），以及在 ±180° 处切分的 `ground_track`（`MultiLineString`）。
- **种子校正**：迁移同时校正了 JL1GF02A / JL1KF01A / SVNEO-1 / BJ3N / PIESAT-1A 的错误 NORAD 编号，并补充 S2C（60989）。
- **删除无编号卫星（迁移 `0011`）**：删除无法核实 NORAD 编号、不能预报轨道的 PSSCENE / SV1-01 / CAPELLA-10 字典条目；`cc_satellites` 无外键约束，引用这些 `satellite_id` 的历史影像（当前 1 景 CAPELLA-10）保持不变、仍可检索。
- **高空绘制**：WebUI 以 `[lon, lat, 高度米]` 将轨道画在真实高度（`cangling-desktop` 矢量层已支持 `-100 km ~ 50 000 km` 显式高度，`> 10 km` 的顶点按地球椭球视线遮挡剔除），同时保留贴地星下点轨迹、星下点垂线与幅宽带。

### 3.11 数据集关联行政区划、椭球覆盖度/重叠度持久化与单景移除（迁移 `0012`）

```sql
ALTER TABLE cc_model_datasets
    ADD COLUMN region_code     VARCHAR(32),          -- 行政区划代码/标识（如 '410100'）
    ADD COLUMN region_name     VARCHAR(128),         -- 行政区划显示名称（如 '河南省 · 郑州市'）
    ADD COLUMN region_area_km2 NUMERIC(12, 3),       -- 行政区划椭球面积（km²，ST_Area(::geography)/1e6）
    ADD COLUMN coverage_pct    NUMERIC(6, 2),        -- 区域覆盖度（0 ~ 100%，未关联区划时为 NULL）
    ADD COLUMN overlap_pct     NUMERIC(6, 2);        -- 多景重叠度（0 ~ 100%，已覆盖区内 ≥2 景重复覆盖面积占比）
```

- **行政区划绑定**：新建或编辑数据集时可搜索并绑定 `AdminRegionService` 提供的省/市/县/乡行政区划；其边界经 `NormalizedFootprint` 归一化为 WGS84 `MultiPolygon` 存入 `cc_model_datasets.aoi_geom`，同时记录 `region_code`、`region_name` 与椭球面积 `region_area_km2`。
- **椭球覆盖度与重叠度计算（`::geography`）**：每当数据集创建、追加影像、移除影像或变更关联行政区划时，仓储层在同一事务后自动执行 `recompute_dataset_spatial_metrics`：
  - 若数据集关联了行政区划（`aoi_geom IS NOT NULL`），先将各成员影像 `footprint` 与 `aoi_geom` 求交并提取多边形分量 $C_i$（未关联区划时取 $C_i = \text{footprint}$）；
  - 总覆盖并集 $U = \bigcup_i C_i$，多景重叠并集 $O = \bigcup_{i < j} (C_i \cap C_j)$；
  - **覆盖度（`coverage_pct`）**：$\text{clamp}\big(\text{ST\_Area}(U::\text{geography}) / \text{ST\_Area}(\text{aoi\_geom}::\text{geography}) \times 100,\ 0,\ 100\big)$（未关联行政区划时为 `NULL`）；
  - **重叠度（`overlap_pct`）**：当 $\text{ST\_Area}(U::\text{geography}) > 0$ 时为 $\text{clamp}\big(\text{ST\_Area}(O::\text{geography}) / \text{ST\_Area}(U::\text{geography}) \times 100,\ 0,\ 100\big)$，否则为 `0.00`。
- **数据集中单景删除**：在右侧「拼接信息 → 参与影像」列表及「编辑数据集」对话框中均支持直接将单景影像从数据集中移除（仅删除 `cc_model_dataset_items` 关联行并自动重算 `item_count`、`coverage_pct`、`overlap_pct`，绝不删除编目库中的影像记录或原图资产）。

### 3.12 LDAP 企业统一身份认证配置与双模账号融合（迁移 `0013`）

```sql
ALTER TABLE cc_admin_users
    ADD COLUMN auth_source VARCHAR(16) NOT NULL DEFAULT 'local'
        CHECK (auth_source IN ('local', 'ldap')),
    ADD COLUMN email       VARCHAR(128),
    ADD COLUMN ldap_dn     TEXT;
```

- **配置持久化与密钥脱敏**：
  - LDAP 连接参数持久化于 `cc_system_settings`（`setting_key = 'ldap_auth_config'`），同时支持环境变量（`CATALOG_LDAP_URL`、`CATALOG_LDAP_BASE_DN`、`CATALOG_LDAP_SEARCH_PATTERN`、`CATALOG_LDAP_MANAGER_DN`、`CATALOG_LDAP_MANAGER_PASSWORD`、`CATALOG_LDAP_ENABLED`）作为初始引导值，严禁在源码或迁移脚本中硬编码任何绑定密钥。
  - 对齐 ImageBot `gwt-template` / `ldap.cangling.cn` 目录结构：默认支持 `ldaps://ldap.cangling.cn:636`（或 `ldap://ldap.cangling.cn:389`），`base_dn = dc=cangling,dc=cn`，检索过滤规则 `(&(objectClass=inetOrgPerson)(|(uid={0})(mail={0})))`（对 `{0}` 执行 RFC 4515 特殊字符转义防注入），可选管理绑定 `manager_dn` + `manager_password`（兼容允许匿名检索目录与需管理账号检索目录两种部署形态）。
  - `GET /api/v1/settings/ldap` 始终将已保存的 `manager_password` 脱敏，仅返回 `has_manager_password: bool`；管理员更新非密码字段时若密码留空则自动保留原绑定密码。
- **登录与自动落库授权流**：
  - 内置 `admin` 与 `auth_source = 'local'` 账号优先走本地 Argon2id 校验；当启用 LDAP 且目标账号为 `ldap` 来源或本地未命中时，执行异步 LDAPv3 子树检索（解析真实条目 DN，如 `cn=...,ou=users,dc=cangling,dc=cn` 及 `uid`、`displayName`/`cn`、`mail`）并使用用户口令对条目 DN 执行 Simple Bind（强制拦截空口令防止 RFC 4513 Unauthenticated Bind 绕过）。
  - 验证通过后幂等 Upsert 至 `cc_admin_users`（`auth_source = 'ldap'`，首次创建按 `default_role` 赋权，后续登录保留管理员在控制台对该账号的角色升降级与 `is_disabled` 停用控制），签发统一的 `HttpOnly; SameSite=Strict` 会话 Cookie。

### 3.13 数据集协作者权限（可读/可写）与数据集级 AccessToken 授权体系（迁移 `0014`）

```sql
CREATE TABLE cc_dataset_collaborators (
    dataset_id  UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    username    VARCHAR(64) NOT NULL REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    permission  VARCHAR(16) NOT NULL CHECK (permission IN ('read', 'write')),
    added_by    VARCHAR(64),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (dataset_id, username)
);

CREATE TABLE cc_dataset_access_tokens (
    token_id     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id   UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    name         VARCHAR(64) NOT NULL,
    token_prefix VARCHAR(24) NOT NULL,
    token_hash   VARCHAR(64) NOT NULL UNIQUE, -- SHA-256 十六进制摘要（明文仅创建瞬间返回一次）
    permission   VARCHAR(16) NOT NULL CHECK (permission IN ('read', 'write')),
    expires_at   TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    created_by   VARCHAR(64) NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

- **协作者分级授权（`read` / `write`）**：
  - **`read`（可读）**：即使数据集为私有（`is_public = FALSE`），协作者也可在数据集列表中查看并预览其三维镶嵌、下载 `manifest` 及拉取动态镶嵌瓦片。
  - **`write`（可写）**：除可读权限外，支持在检索页将该数据集作为「加入已有数据集」目标追加影像，支持打开数据集编辑窗口修改参数、移除单景影像、切换开放共享/私有状态以及锁定/解锁版本；**删除整个数据集、管理协作者与管理 AccessToken** 仍严格限制为数据集创建人（`created_by`）或系统管理员（`admin`）。
- **数据集级 `AccessToken`（`clds_<32hex>`，区分 `read` / `write`）**：
  - 数据库仅存储 `SHA-256(token)` 摘要与掩码前缀 `token_prefix`，明文仅在创建时一次性返回。
  - 支持通过 `Authorization: Bearer clds_...`、`X-Access-Token: clds_...`（或 `X-Dataset-Token`）请求头以及 `?access_token=clds_...` URL 查询参数鉴权（兼容 QGIS / Cesium / OpenLayers 瓦片模板与 AI 训练集群拉取 Manifest）；`write` 级别令牌还可通过 `PATCH /api/v1/model/datasets/{code}`、`/freeze`、`/unfreeze` 编程写入或固化数据集，每次命中自动刷新 `last_used_at`。

### 3.14 个人中心（用户资料编辑、本地/LDAP 自助改密与个人访问令牌 PAT）（迁移 `0015`）

```sql
ALTER TABLE cc_admin_users
    ADD COLUMN profile_customized BOOLEAN NOT NULL DEFAULT FALSE;

CREATE TABLE cc_user_access_tokens (
    token_id     UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    username     VARCHAR(64) NOT NULL REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    name         VARCHAR(64) NOT NULL,
    token_prefix VARCHAR(24) NOT NULL,
    token_hash   VARCHAR(64) NOT NULL UNIQUE, -- SHA-256 十六进制摘要
    permission   VARCHAR(16) NOT NULL CHECK (permission IN ('read', 'write')),
    expires_at   TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

- **个人资料自助编辑**：登录用户（本地与 LDAP 账号）均可编辑本人的 `display_name`（显示姓名）与 `email`（联系邮箱），保存时将 `profile_customized` 置为 `TRUE`，使后续 LDAP 登录不再覆盖用户自定义的姓名与邮箱。
- **双模自助修改密码（含 RFC 3062 LDAP Password Modify）**：
  - `auth_source = 'local'`：使用 Argon2id 校验当前密码并更新哈希；
  - `auth_source = 'ldap'`：使用用户当前口令对自身 `ldap_dn` 执行 Simple Bind 核验身份后，发起 **RFC 3062 LDAP Password Modify 扩展操作（OID `1.3.6.1.4.1.1466.20037`）** 直接在企业 OpenLDAP 目录（如 `ldap.cangling.cn`）中更新口令，并轮换当前 Web 会话 Cookie。
- **个人访问令牌（Personal Access Token，`clpat_<44hex>`）**：
  - 区分 `read`（只读检索与读取本人可见数据集/瓦片/清单）与 `write`（在本人角色权限范围内执行数据集创建、编辑、入库等写操作），同样仅存 `SHA-256` 哈希，支持 `Authorization: Bearer clpat_...`、`X-Access-Token: clpat_...` 或 `?access_token=clpat_...` 鉴权；个人中心同时汇总展示本人签发的数据集令牌以便集中管理与吊销。

### 3.15 数据集变更历史审计表（`cc_dataset_activity_logs`，迁移 `0016`）

```sql
CREATE TABLE cc_dataset_activity_logs (
    log_id      UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id  UUID        NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    action_type VARCHAR(32) NOT NULL CHECK (action_type IN (
        'CREATE',
        'ADD_ITEMS',
        'REMOVE_ITEMS',
        'LOCK',
        'UNLOCK',
        'SET_PUBLIC',
        'SET_PRIVATE',
        'UPDATE_META'
    )),
    actor       VARCHAR(64) NOT NULL,
    item_delta  INTEGER     NOT NULL DEFAULT 0,
    summary     TEXT        NOT NULL,
    details     JSONB       NOT NULL DEFAULT '{}'::jsonb,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX idx_cc_dataset_activity_logs_dataset_created
    ON cc_dataset_activity_logs (dataset_id, created_at DESC, log_id DESC);
```

- **覆盖事件类型**：
  - `CREATE`：创建数据集（记录初始关联影像景数与初始私有/开放共享状态）；
  - `ADD_ITEMS` / `REMOVE_ITEMS`：追加或移除数据集影像（`item_delta` 记录本次实际新增 `+N` 或移除 `-N` 的精确景数，避免重复入集虚增计数）；
  - `LOCK` / `UNLOCK`：版本固化锁定（记录 `manifest_sha256` 前缀）与解锁转为草稿；
  - `SET_PUBLIC` / `SET_PRIVATE`：在开放共享与私有状态之间切换；
  - `UPDATE_META`：修改名称、任务用途、切片规格、行政区划或备注等参数。
- **查询与级联清理**：随 `GET /api/v1/model/datasets/{code}/mosaic-info` 及独立接口 `GET /api/v1/model/datasets/{code}/logs` 按时间倒序返回；删除数据集时通过 `ON DELETE CASCADE` 自动清理关联历史记录。


### 3.16 OIDC / OAuth 2.1 (`cangling-auth`) 统一身份认证接入与直连 LDAP 下线（迁移 `0019`、`0020`）

```sql
ALTER TABLE cc_admin_users
    ADD COLUMN IF NOT EXISTS oidc_sub VARCHAR(128);

UPDATE cc_admin_users
SET auth_source = 'oidc', password_hash = '!oidc-external!', updated_at = NOW()
WHERE auth_source = 'ldap';

DELETE FROM cc_system_settings WHERE setting_key = 'ldap_auth_config';

ALTER TABLE cc_admin_users DROP CONSTRAINT IF EXISTS cc_admin_users_auth_source_check;
ALTER TABLE cc_admin_users
    ADD CONSTRAINT cc_admin_users_auth_source_check CHECK (auth_source IN ('local', 'oidc'));

ALTER TABLE cc_admin_users DROP COLUMN IF EXISTS ldap_dn;

CREATE UNIQUE INDEX IF NOT EXISTS idx_cc_admin_users_oidc_sub
    ON cc_admin_users (oidc_sub)
    WHERE oidc_sub IS NOT NULL;
```

- **单点登录（Authorization Code + PKCE `S256`）与直连 LDAP 收口**：
  - 企业 LDAP / AD 目录现统一由 `cangling-auth`（如 `https://auth.cangling.cn`）集中托管联邦认证，编目中心移除内置直连 LDAP 模块、配置表项 `ldap_auth_config` 及 `cc_admin_users.ldap_dn` 列。
  - 通过 `auth-sdk` 对接 `/api/v1/auth/oidc/login` 与 `/api/v1/auth/oidc/callback`，完成强制 PKCE `S256` 授权码兑换与 `id_token`（`iss`、`aud`、`exp`、`nonce`、`at_hash`）验签；历史 `ldap` 账号经 `0020` 迁移平滑转为 `oidc` 来源，保留其全部数据集归属（`created_by`）、协作者关系与个人访问令牌（`clpat_...`）；切换系统 `issuer_url` 时自动释放旧认证中心绑定的 `oidc_sub`。
- **Bearer JWT 离线公钥验签与系统参数持久化**：
  - API 鉴权链支持直接离线校验 `cangling-auth` 签发的 `RS256` / `ES256` Bearer Access Token（基于内存缓存的 `/oauth2/jwks` 公钥与未知 `kid` 自动热刷新），按 `roles` 与 `scope`（`catalog:read`、`catalog:write`、`data:worker`）映射操作权限。
  - OIDC 运行参数统一纳入 `cc_system_settings`（`setting_key = 'system_params_config'` 下的 `oidc` 子对象），支持在管理员「系统参数配置 → 统一身份认证」中在线探测 Discovery 端点并实时热生效。


### 3.17 数据集影像镶嵌叠加顺序与自动排序（迁移 `0021`）

```sql
ALTER TABLE cc_model_dataset_items
    ADD COLUMN IF NOT EXISTS sort_order INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_cc_dataset_items_sort_order
    ON cc_model_dataset_items (dataset_id, sort_order ASC, item_id ASC);

ALTER TABLE cc_dataset_activity_logs
    ADD CONSTRAINT cc_dataset_activity_logs_action_type_check
    CHECK (action_type IN (
        'CREATE', 'ADD_ITEMS', 'REMOVE_ITEMS', 'REORDER_ITEMS',
        'LOCK', 'UNLOCK', 'SET_PUBLIC', 'SET_PRIVATE', 'UPDATE_META'
    ));
```

- **镶嵌层级语义（`sort_order`）**：`0, 1, 2, ...` 从上至下依次对应镶嵌叠加的第 `1` 层（最顶层优先显示）至底层；动态镶嵌 XYZ 瓦片（`resolve_dataset_mosaic_tile_sources`）、整幅镶嵌窗口（`resolve_dataset_mosaic_window_sources`）、数据集清单（`get_model_dataset_manifest`）及详情面板列表统一按 `di.sort_order ASC` 渲染，调整顺序后瓦片修订摘要自动变更并刷新缓存。
- **人工调序与一键自动排序**：
  - `POST /api/v1/model/datasets/{code_or_id}/items/reorder` 支持传入显式 `item_ids` 序列进行拖拽/上下移动持久化，或传入 `auto_sort: true` 按 **`COALESCE(ROUND(cloud_cover, 0), 0) ASC, acquisition_time DESC`**（云量越少越靠上、云多置底；同云量档位下越新拍摄的影像越靠上）自动重排并记录 `REORDER_ITEMS` 生命周期日志。


### 3.18 数据集交互样本空间表与多版本解译结果资产表（迁移 `0022`）

详细业务语义与接口契约见 [06-dataset-samples-and-inference-assets.md](06-dataset-samples-and-inference-assets.md)。

```sql
ALTER TABLE cc_model_datasets
    ADD COLUMN IF NOT EXISTS label_classes JSONB NOT NULL DEFAULT '[]'::jsonb;

CREATE TABLE IF NOT EXISTS cc_dataset_samples (
    sample_id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id          UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    feature_kind        VARCHAR(16) NOT NULL DEFAULT 'ANNOTATION'
                        CONSTRAINT cc_dataset_samples_kind_check
                        CHECK (feature_kind IN ('ANNOTATION', 'ROI_BOX')),
    class_id            INTEGER NOT NULL DEFAULT 1,
    class_name          VARCHAR(64) NOT NULL DEFAULT '默认类别',
    class_color         VARCHAR(16) NOT NULL DEFAULT '#2ecc71',
    sample_split        VARCHAR(16) NOT NULL DEFAULT 'train'
                        CONSTRAINT cc_dataset_samples_split_check
                        CHECK (sample_split IN ('train', 'val', 'test')),
    geom                GEOMETRY(Geometry, 4326) NOT NULL,
    bbox                DOUBLE PRECISION[4] NOT NULL,
    area_m2             DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    source_item_id      UUID,
    notes               TEXT,
    properties          JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_by          VARCHAR(64),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_samples_ds_created
    ON cc_dataset_samples (dataset_id, feature_kind, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_cc_dataset_samples_geom_gist
    ON cc_dataset_samples USING GIST (geom);

CREATE TABLE IF NOT EXISTS cc_dataset_assets (
    asset_id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id          UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    asset_category      VARCHAR(24) NOT NULL DEFAULT 'INFERENCE'
                        CONSTRAINT cc_dataset_assets_category_check
                        CHECK (asset_category IN ('INFERENCE', 'SAMPLE_ARCHIVE')),
    asset_key           VARCHAR(64) NOT NULL,
    title               VARCHAR(128) NOT NULL,
    data_format         VARCHAR(24) NOT NULL
                        CONSTRAINT cc_dataset_assets_format_check
                        CHECK (data_format IN ('VECTOR', 'RASTER_MASK', 'ARCHIVE')),
    model_name          VARCHAR(96),
    source_item_id      UUID,
    footprint           GEOMETRY(MultiPolygon, 4326),
    bbox                DOUBLE PRECISION[4],
    area_km2            DOUBLE PRECISION,
    feature_count       INTEGER,
    storage_backend     VARCHAR(32) NOT NULL
                        CONSTRAINT cc_dataset_assets_backend_check
                        CHECK (storage_backend IN ('POSIX_SHARED', 'S3_INTERNAL')),
    href                TEXT NOT NULL,
    mime_type           VARCHAR(96) NOT NULL,
    file_size_bytes     BIGINT,
    checksum_sha256     VARCHAR(64),
    raster_meta         JSONB NOT NULL DEFAULT '{}'::jsonb,
    extra_metadata      JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_by          VARCHAR(64),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_dataset_assets_unique_key UNIQUE (dataset_id, asset_key)
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_assets_ds_cat
    ON cc_dataset_assets (dataset_id, asset_category, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_cc_dataset_assets_footprint_gist
    ON cc_dataset_assets USING GIST (footprint)
    WHERE footprint IS NOT NULL;

CREATE TABLE IF NOT EXISTS cc_dataset_grid_cells (
    cell_id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id          UUID NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    grid_row            INTEGER NOT NULL,
    grid_col            INTEGER NOT NULL,
    cell_code           VARCHAR(32) NOT NULL,
    core_bbox           DOUBLE PRECISION[4] NOT NULL,
    patch_bbox          DOUBLE PRECISION[4] NOT NULL,
    core_geom           GEOMETRY(Polygon, 4326) NOT NULL,
    status              VARCHAR(16) NOT NULL DEFAULT 'PENDING'
                        CONSTRAINT cc_dataset_grid_cells_status_check
                        CHECK (status IN ('PENDING', 'IN_PROGRESS', 'COMPLETED', 'APPROVED')),
    sample_split        VARCHAR(16) NOT NULL DEFAULT 'train'
                        CONSTRAINT cc_dataset_grid_cells_split_check
                        CHECK (sample_split IN ('train', 'val', 'test')),
    assignee            VARCHAR(64),
    assigned_by         VARCHAR(64),
    completed_by        VARCHAR(64),
    completed_at        TIMESTAMPTZ,
    reviewed_by         VARCHAR(64),
    reviewed_at         TIMESTAMPTZ,
    notes               TEXT,
    quad_level          INTEGER NOT NULL DEFAULT 0,
    block_px            INTEGER NOT NULL DEFAULT 4096,
    estimated_targets   INTEGER,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_dataset_grid_cells_unique_code UNIQUE (dataset_id, cell_code)
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_grid_cells_ds_status
    ON cc_dataset_grid_cells (dataset_id, status, assignee, grid_row, grid_col);
CREATE INDEX IF NOT EXISTS idx_cc_dataset_grid_cells_geom_gist
    ON cc_dataset_grid_cells USING GIST (core_geom);
```

- **大尺度/自适应责任网格与滑窗导出解耦（迁移 `0023` + `0024`）**：`cc_model_datasets.grid_config` 与 `cc_dataset_grid_cells` 支持大尺度固定责任格（`2048 / 4096 / 8192 px`）及按目标密度四叉树自适应切格（目标每格约 `20` 个地物）均衡派单给协作者；导出训练集时与责任格大小解耦，按目标模型任意 `patch_size`（如 `512` / `1024`）与 `overlap`（如 `64` / `128`）在已完成责任格上执行重叠滑窗切块并防跨划分空间泄漏；`cc_dataset_samples` 承载 PostGIS 矢量标注图斑；`cc_dataset_assets` 承载受管多版本解译成果并反哺四叉树密度估算与样本回流。

### 3.20 数据集协作者与 AccessToken 两位定长权限掩码字符串（迁移 `0025` → `0029`）

```sql
ALTER TABLE cc_dataset_collaborators
    ALTER COLUMN permission TYPE VARCHAR(16);
ALTER TABLE cc_dataset_access_tokens
    ALTER COLUMN permission TYPE VARCHAR(16);

ALTER TABLE cc_dataset_collaborators
    ADD CONSTRAINT cc_dataset_collaborators_permission_chk
    CHECK (permission ~ '^[01]{2}$' AND permission <> '00');

ALTER TABLE cc_dataset_access_tokens
    ADD CONSTRAINT cc_dataset_access_tokens_permission_chk
    CHECK (permission ~ '^[01]{2}$' AND permission <> '00');
```

- **2 位 `0/1` 权限位字符串（2-Bit Permission Bitstring：`"10"` 只读 / `"01"` 影像编辑，迁移 `0029`）**：
  - 随着样本工程（`cc_sample_projects`）与影像数据集（`cc_model_datasets`）彻底解耦并由 `cc_sample_project_members` 独立承载样本三点权限（编辑 / 审核 / 导出），数据集协作者（`cc_dataset_collaborators.permission`）与数据集专属令牌（`cc_dataset_access_tokens.permission`）移除全部样本相关权限位，精简为长度为 2 的 `'0'` / `'1'` 字符串编码：
    1. **第 1 位（`bit[0]`）— 只读（`"10"`）**：允许查看数据集详情、三维镶嵌瓦片、参与影像清单、Manifest、活动日志及在线浏览/下载模型解译成果图层；
    2. **第 2 位（`bit[1]`）— 影像编辑（`"01"`）**：在包含全部只读能力的基础上，允许编辑数据集基础信息与关联区划、增删参与影像、调整镶嵌叠加顺序、锁定/解锁版本，以及上传或删除数据集模型解译成果（`INFERENCE` 资产）。
  - **编码示例与向后兼容**：`"10"`（只读）、`"01"`（影像编辑）；存量 5 位权限串（如 `"10000"`、`"01001"`、`"01111"`）及历史 `"read"` / `"write"` 自动按第 2 位折叠迁移为 `"10"` 或 `"01"`；数据集创建人与系统管理员运行时恒为 `"owner"`。

### 3.21 样本工程与影像数据集 M:N 解耦及四类标注任务模型（迁移 `0026`）

```sql
CREATE TABLE IF NOT EXISTS cc_sample_projects (
    project_id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code                VARCHAR(96) NOT NULL
                        CONSTRAINT cc_sample_projects_code_unique UNIQUE,
    name                VARCHAR(200) NOT NULL,
    description         TEXT,
    task_type           VARCHAR(32) NOT NULL DEFAULT 'segmentation'
                        CONSTRAINT cc_sample_projects_task_chk
                        CHECK (task_type IN ('segmentation', 'detection', 'change_detection', 'classification')),
    label_classes       JSONB NOT NULL DEFAULT '[]'::jsonb,
    target_gsd_m        DOUBLE PRECISION,
    default_patch_size  INTEGER NOT NULL DEFAULT 512,
    default_overlap     INTEGER NOT NULL DEFAULT 64,
    grid_config         JSONB NOT NULL DEFAULT '{}'::jsonb,
    is_public           BOOLEAN NOT NULL DEFAULT FALSE,
    is_frozen           BOOLEAN NOT NULL DEFAULT FALSE,
    created_by          VARCHAR(100) NOT NULL DEFAULT 'admin',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS cc_sample_project_sources (
    source_id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    project_id          UUID NOT NULL
                        CONSTRAINT cc_sample_proj_src_proj_fk
                        REFERENCES cc_sample_projects(project_id) ON DELETE CASCADE,
    source_name         VARCHAR(160),
    dataset_id          UUID NOT NULL
                        CONSTRAINT cc_sample_proj_src_ds_fk
                        REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    compare_dataset_id  UUID
                        CONSTRAINT cc_sample_proj_src_cmp_fk
                        REFERENCES cc_model_datasets(dataset_id) ON DELETE SET NULL,
    sort_order          INTEGER NOT NULL DEFAULT 0,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

- **M:N 解耦设计（迁移 `0026`）**：
  1. `cc_model_datasets` 专注于纯粹的**单期正射镶嵌底图底座**；`cc_sample_projects` 作为独立一等公民承载**标注任务范式（`segmentation` 地物分割 / `detection` 目标检测 / `change_detection` 变化检测 / `classification` 场景分类）**、全局统一类别字典 `label_classes` 与跨数据集重采样目标地面分辨率 `target_gsd_m`。
  2. `cc_sample_project_sources` 支持同一底图数据集挂载任意多个不同标注工程（1 底图 → N 任务），也支持同一样本工程汇聚多个地区/传感器的底图数据集（N 底图 → 1 训练集）；在 `change_detection` 任务中，`dataset_id` 表示 **T1 前期基准底图**，`compare_dataset_id` 表示 **T2 后期监测底图**。
  3. `cc_dataset_grid_cells` 与 `cc_dataset_samples` 扩展 `project_id`、`source_id` 外键，且 `cc_dataset_grid_cells` 扩展 `class_ids INTEGER[]` 直接承载 `classification` 场景分类任务的格级单标签/多标签真值，唯一索引升级为 `(COALESCE(project_id, nil_uuid), dataset_id, cell_code)` 实现同底图多样本工程完全隔离。


### 3.8 样本工程独立作业人员与三点权限表（`cc_sample_project_members`，迁移 `0027`）

```sql
CREATE TABLE IF NOT EXISTS cc_sample_project_members (
    project_id          UUID NOT NULL
                        CONSTRAINT cc_sample_proj_members_proj_fk
                        REFERENCES cc_sample_projects(project_id) ON DELETE CASCADE,
    username            VARCHAR(64) NOT NULL
                        CONSTRAINT cc_sample_proj_members_user_fk
                        REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    permission          VARCHAR(16) NOT NULL DEFAULT '100'
                        CONSTRAINT cc_sample_proj_members_perm_chk
                        CHECK (permission ~ '^[01]{3}$'),
    added_by            VARCHAR(64) NOT NULL DEFAULT 'admin',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_sample_project_members_pkey PRIMARY KEY (project_id, username)
);
```

- **三点权限编码（`permission` 3 位 `'0'/'1'` 字符串）**：
  - `bit[0]`：**编辑**（绘制/修改/删除样本图斑、点选激活责任格、打卡完成责任格）；
  - `bit[1]`：**审核**（批量添加责任格、对未分配责任格平均分配给作业人员、质检审核通过/退回责任格、维护类别字典）；
  - `bit[2]`：**导出**（导出样本矢量 GeoJSON、导出四类深度学习标准训练包 ZIP）。

### 3.9 样本几何类型纯净性约束（`cc_dataset_samples_geom_no_collection_check`，迁移 `0028`）

- 迁移 `0028_repair_sample_geometry_collections.sql` 自动将历史因 `ST_MakeValid` 剥离退化线而形成的 `GEOMETRYCOLLECTION` 修复为规范 `Polygon` / `MultiPolygon`，并在 `cc_dataset_samples` 表新增检查约束 `cc_dataset_samples_geom_no_collection_check CHECK (GeometryType(geom) <> 'GEOMETRYCOLLECTION' AND NOT ST_IsEmpty(geom))`，确保空间样本表始终存储原子类型几何，与三维地球 WebAssembly 矢量引擎严格对齐。

### 3.10 全局预定义遥感样本分类字典（`cc_sample_label_catalog`，`1..=254` 非连续编码 + Nerd Fonts 图标，迁移 `0030`）

```sql
CREATE TABLE IF NOT EXISTS cc_sample_label_catalog (
    class_id            INTEGER NOT NULL
                        CONSTRAINT cc_sample_label_catalog_pkey PRIMARY KEY
                        CONSTRAINT cc_sample_label_catalog_id_chk CHECK (class_id BETWEEN 1 AND 254),
    class_key           VARCHAR(64) NOT NULL
                        CONSTRAINT cc_sample_label_catalog_key_unique UNIQUE,
    name                VARCHAR(64) NOT NULL,
    category_group      VARCHAR(32) NOT NULL DEFAULT 'custom'
                        CONSTRAINT cc_sample_label_catalog_group_chk
                        CHECK (category_group IN (
                            'agri_forest', 'water_wetland', 'building_facility',
                            'energy_industry', 'transport_target', 'terrain_change', 'custom'
                        )),
    color               VARCHAR(16) NOT NULL DEFAULT '#2ecc71',
    icon                VARCHAR(32) NOT NULL DEFAULT '',
    recommended_tasks   TEXT[] NOT NULL DEFAULT ARRAY['segmentation']::TEXT[],
    description         VARCHAR(200),
    is_builtin          BOOLEAN NOT NULL DEFAULT FALSE,
    sort_order          INTEGER NOT NULL DEFAULT 0,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_sample_label_catalog_group
    ON cc_sample_label_catalog (category_group, sort_order ASC, class_id ASC);
```

- **非连续全局编码与保留值语义**：
  - `0` 固定保留为已标注责任格内的**可靠背景（Background）**，`255` 固定保留为未标注区域（`ignore_index`）；
  - `1..=199` 按遥感专题分段预置 42 类标准地物与目标（耕地农林 `10~29`、水体湿地 `30~49`、建筑城镇 `50~69`、能源工矿 `70~89`、交通路网与移动目标 `90~129`、自然裸地与变化监测 `130~179`），中间预留空号供机构标准扩展；
  - `200..=254` 作为**用户自定义扩展号段**（新建自定义类别默认自动分配 `200..=254` 内首个空闲编号，亦允许指定 `1..=254` 任意未占用编号），彻底消除跨工程样本合并时的类别 ID 冲突；
  - 每个类别绑定自托管 `NerdSymbols.woff` 图标字形（`icon` 字段），在样本类型浮动栏、新建/配置工程弹窗及全局字典管理界面统一渲染；导出深度学习训练包时支持**保留全局非连续 ID（附带 `class_id_to_train_index` 查找表）**或**一键紧凑重排为连续 `1..K` 像素值**。

### 3.11 全局系统重要审计与运行日志表（`cc_system_logs`，按模块与级别分区检索，迁移 `0031`）

```sql
CREATE TABLE IF NOT EXISTS cc_system_logs (
    log_id              BIGSERIAL
                        CONSTRAINT cc_system_logs_pkey PRIMARY KEY,
    module              VARCHAR(32) NOT NULL
                        CONSTRAINT cc_system_logs_module_chk
                        CHECK (module IN ('auth', 'ingest', 'dataset', 'sample', 'system')),
    level               VARCHAR(16) NOT NULL DEFAULT 'INFO'
                        CONSTRAINT cc_system_logs_level_chk
                        CHECK (level IN ('INFO', 'WARN', 'ERROR')),
    action              VARCHAR(64) NOT NULL,
    actor               VARCHAR(96) NOT NULL DEFAULT 'system',
    target_id           VARCHAR(128),
    summary             TEXT NOT NULL,
    details             JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_system_logs_created_at
    ON cc_system_logs (created_at DESC, log_id DESC);
CREATE INDEX IF NOT EXISTS idx_cc_system_logs_module_created
    ON cc_system_logs (module, created_at DESC, log_id DESC);
CREATE INDEX IF NOT EXISTS idx_cc_system_logs_level_created
    ON cc_system_logs (level, created_at DESC, log_id DESC);
```

- **五大核心模块划分（`module`）**：
  - `auth`（认证与账号）：本地密码与 OIDC 单点登录/退出、登录失败告警、账号创建/停用/启用、密码重置、个人访问令牌签发与吊销；
  - `ingest`（数据入库）：本地目录扫描、上传会话、外部 STAC 拉取、高分预处理流水线完成/失败、待人工审核/驳回、影像资产删除；
  - `dataset`（影像数据集）：数据集创建/配置/删除、增删影像与镶嵌重排、版本锁定/解锁、开放共享切换、协作者与专属令牌变更、解译成果上传/清理；
  - `sample`（样本工程）：样本工程创建/配置/删除、作业人员权限维护、批量生成与分配责任格、质检审核、全局 `1~254` 分类字典维护、标准深度学习训练包导出；
  - `system`（系统与运维）：服务启动与数据库迁移就绪、系统运行参数更新、外部公开 STAC 源维护、地球三维瓦片缓存清理。
- **访问控制与分页检索**：仅系统管理员（`role = 'admin'`）或机器管理令牌可调用 `GET /api/v1/admin/system-logs` 按 `module`、`level`、关键词 `q` 进行服务端分页查询，并同步返回各模块日志计数摘要。

### 3.12 PostGIS 原生行政区划库与 `ST_Subdivide` 空间切分加速表（`cc_admin_regions` / `cc_admin_region_subdivided`，迁移 `0032`）

```sql
CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE IF NOT EXISTS cc_admin_regions (
    id              BIGINT GENERATED BY DEFAULT AS IDENTITY
                    CONSTRAINT cc_admin_regions_pkey PRIMARY KEY,
    source_id       VARCHAR(160) NOT NULL
                    CONSTRAINT cc_admin_regions_source_id_uq UNIQUE,
    admin_level     SMALLINT NOT NULL
                    CONSTRAINT cc_admin_regions_level_chk
                    CHECK (admin_level BETWEEN 2 AND 12),
    adcode          VARCHAR(16),
    name            VARCHAR(160) NOT NULL,
    name_zh         VARCHAR(160),
    name_en         VARCHAR(160),
    parent_label    VARCHAR(160),
    display_name    VARCHAR(320) NOT NULL,
    center_lon      DOUBLE PRECISION NOT NULL,
    center_lat      DOUBLE PRECISION NOT NULL,
    min_lon         DOUBLE PRECISION NOT NULL,
    min_lat         DOUBLE PRECISION NOT NULL,
    max_lon         DOUBLE PRECISION NOT NULL,
    max_lat         DOUBLE PRECISION NOT NULL,
    has_boundary    BOOLEAN NOT NULL DEFAULT FALSE,
    area_km2        DOUBLE PRECISION NOT NULL DEFAULT 0.0
                    CONSTRAINT cc_admin_regions_area_chk CHECK (area_km2 >= 0.0),
    geom            GEOMETRY(MultiPolygon, 4326),
    search_grams    TEXT[] NOT NULL DEFAULT ARRAY[]::TEXT[],
    search_text     TEXT NOT NULL DEFAULT '',
    revision        VARCHAR(64) NOT NULL DEFAULT 'postgis-v1',
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_grams_gin
    ON cc_admin_regions USING GIN (search_grams);
CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_search_trgm
    ON cc_admin_regions USING GIN (search_text gin_trgm_ops);
CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_level_order
    ON cc_admin_regions (admin_level ASC, has_boundary DESC, adcode ASC);
CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_adcode
    ON cc_admin_regions (adcode) WHERE adcode IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_geom_gist
    ON cc_admin_regions USING GIST (geom) WHERE geom IS NOT NULL;

CREATE TABLE IF NOT EXISTS cc_admin_region_subdivided (
    tile_id         BIGSERIAL
                    CONSTRAINT cc_admin_region_subdivided_pkey PRIMARY KEY,
    region_id       BIGINT NOT NULL
                    CONSTRAINT cc_admin_region_subdivided_region_fk
                    REFERENCES cc_admin_regions(id) ON DELETE CASCADE,
    admin_level     SMALLINT NOT NULL,
    geom            GEOMETRY(Polygon, 4326) NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cc_admin_region_subdivided_region_id
    ON cc_admin_region_subdivided (region_id);
CREATE INDEX IF NOT EXISTS idx_cc_admin_region_subdivided_geom_gist
    ON cc_admin_region_subdivided USING GIST (geom);
```

- **双 GIN 倒排索引 + 分级检索加速**：
  - 针对中文 1~2 字地名子串（如 `"罗山"`、`"鼓楼"`、`"苏"`）在标准 `pg_trgm` 下无法命中三元组内部子串的问题，`search_grams` 预提取区划名称、上级省市归属与行政代码的 1-gram / 2-gram 词元数组并建立 `GIN (search_grams)` 倒排索引，同时保留 `GIN (search_text gin_trgm_ops)` 覆盖英文、拼音与长标识检索；
  - 检索时优先查询 `admin_level <= 8`（国/省/市/县/乡镇共约 2.3 万条），仅当命中不足 `limit` 时才按需补齐 `admin_level > 8`（约 49.6 万条村社级），确保任意单字或双字联想均在 `1~3 ms` 内返回。
- **同库零拷贝求交与 `ST_Subdivide(geom, 256)` 空间切分**：
  - 所有具有矢量边界的区划入库时统一经 `NormalizedFootprint` / `ST_MakeValid` 清洗为 `EPSG:4326` `MultiPolygon`、按 `::geography` 计算真实椭球面积 `area_km2`，并通过 `(ST_Dump(ST_Subdivide(geom, 256))).geom` 拆解为最多 `256` 顶点的互不重叠小多边形写入 `cc_admin_region_subdivided`；
  - 检索影像（`POST /api/v1/search` / `POST /api/v1/items/online-discover`）传入 `admin_region_id` 时，无需前后端往返传输数 MB 的省市级复杂 GeoJSON，`WHERE` 子句直接以 `EXISTS (SELECT 1 FROM cc_admin_region_subdivided s WHERE s.region_id = :id AND ST_Intersects(i.footprint, s.geom))` 命中 `idx_cc_items_footprint_gist`，`SELECT` 投影阶段仅对相交小切片汇总 `::geography` 椭球交集面积，大幅降低复杂省市边界的几何求交开销。

### 3.24 平台自有校准影像缺省星座字典项（迁移 `0033`）

```sql
INSERT INTO cc_constellations (code, name, operator, is_commercial, description)
VALUES (
    'IMAGEBOT',
    'ImageBot 自有校准影像',
    'ImageBot Platform',
    FALSE,
    '用户上传或第三方已几何校准的标准正射 GeoTIFF、无人机航飞与多源融合栅格影像'
)
ON CONFLICT (code) DO UPDATE SET
    name = EXCLUDED.name,
    operator = EXCLUDED.operator,
    is_commercial = EXCLUDED.is_commercial,
    description = EXCLUDED.description;
```

- **设计约束**：用户通过 WebUI 分片上传或盯盘投递已具备合法空间参考（CRS + GeoTransform）但无伴随 XML/STAC 元数据且文件名无已知商业/开源卫星前缀的校准 GeoTIFF 时，入库引擎统一将其归入 `constellation = 'IMAGEBOT'`，并依据栅格波段特征自动赋予缺省卫星与载荷类型（光学正射 `IB-ORTHO / OPTICAL`、雷达后向散射 `IB-SAR / SAR`、16 波段以上高光谱 `IB-HSI / HYPERSPECTRAL`）直通入库；同时**不写入** `cc_satellites` 轨道表（无 NORAD 编号），保证「卫星轨道」页签仅展示真实在轨卫星。


---

## 10. 遥感 AI 样本集授权、模型训练与模型发布表（`0034_model_training_and_sample_sets.sql`）

为支撑「样本工程 → 服务器共享目录样本集（Sample Set）→ 授权模型项目训练（`ib-modules` 独立容器）→ 发布新 AI 模型」全链路闭环，新增以下 `cc_` 命名空间核心表（完整设计见 [`design/08-model-training-and-ib-modules.md`](./08-model-training-and-ib-modules.md)）：

- **`cc_sample_sets`**：持久化训练样本集主表，记录来源样本工程、任务类型（`segmentation` / `detection` / `change_detection` / `classification`）、通道位深模式（`rgb_8bit` / `multiband_16bit`）、切片规格、类别统计以及在服务器共享目录 `CATALOG_SHARED_AI_DIR` 下的相对路径 `storage_path` 与 `manifest_sha256`。
- **`cc_sample_set_grants`**：私有样本集引用授权表，支持样本集创建者或管理员按用户（`USER`）或按模型训练项目（`TRAINING_PROJECT`）授予训练引用与可选归档下载权限。
- **`cc_training_projects` & `cc_training_project_members`**：模型训练项目与协作者权限表，绑定任务类型、已授权样本集与历史最优训练实验指标。
- **`cc_training_runs`**：模型训练实验运行表，管理每次训练的候选模型架构（`arch_id`）、超参数快照、独立容器认领租约（`worker_id` / `lease_expires_at`）、状态机（`QUEUED -> RUNNING -> STOPPING -> STOPPED / COMPLETED / FAILED`）、逐 Epoch `metrics_history`、验证集预测对比图与最佳权重路径。
- **`cc_ai_models`**：平台 AI 模型注册表，统一纳管内置基座模型（`BUILTIN`）与训练项目正式发布的业务模型（`TRAINED`），供样本工程 `✨AI` 辅助提取与数据集全图批量解译（**`cc_ai_inference_jobs`**）直接调用。
- **`cc_ai_workers`**：独立 `ib-modules` GPU/CPU 容器算力节点心跳与设备显存状态表。


### 10.1 动态训练网络架构注册表（`0035_dynamic_training_architectures.sql`）

```sql
CREATE TABLE IF NOT EXISTS cc_training_architectures (
    arch_id                     VARCHAR(96)
                                CONSTRAINT cc_training_architectures_pkey PRIMARY KEY,
    name                        VARCHAR(200) NOT NULL,
    family                      VARCHAR(120) NOT NULL DEFAULT 'Custom Architecture',
    task_type                   VARCHAR(32) NOT NULL
                                CONSTRAINT cc_training_architectures_task_chk
                                CHECK (task_type IN ('segmentation', 'detection', 'change_detection', 'classification')),
    primary_metric              VARCHAR(32) NOT NULL DEFAULT 'mIoU',
    engine_kind                 VARCHAR(32) NOT NULL DEFAULT 'pytorch',
    source_kind                 VARCHAR(24) NOT NULL DEFAULT 'WORKER'
                                CONSTRAINT cc_training_architectures_source_chk
                                CHECK (source_kind IN ('BUILTIN', 'WORKER', 'PLUGIN')),
    supports_multiband_16bit    BOOLEAN NOT NULL DEFAULT FALSE,
    supports_obb                BOOLEAN NOT NULL DEFAULT FALSE,
    recommended_patch_size      INTEGER NOT NULL DEFAULT 512,
    recommended_batch_size      INTEGER NOT NULL DEFAULT 8,
    recommended_epochs          INTEGER NOT NULL DEFAULT 30,
    recommended_lr              DOUBLE PRECISION NOT NULL DEFAULT 0.0005,
    min_vram_gb                 DOUBLE PRECISION NOT NULL DEFAULT 4.0
                                CONSTRAINT cc_training_architectures_vram_chk CHECK (min_vram_gb >= 0.0),
    summary                     TEXT NOT NULL DEFAULT '',
    tags                        JSONB NOT NULL DEFAULT '[]'::jsonb,
    extra_meta                  JSONB NOT NULL DEFAULT '{}'::jsonb,
    registered_by_worker        VARCHAR(128),
    enabled                     BOOLEAN NOT NULL DEFAULT TRUE,
    sort_order                  INTEGER NOT NULL DEFAULT 100,
    last_seen_at                TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at                  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_training_archs_task_order
    ON cc_training_architectures (task_type ASC, sort_order ASC, arch_id ASC);
CREATE INDEX IF NOT EXISTS idx_cc_training_archs_enabled
    ON cc_training_architectures (enabled, updated_at DESC);
```

- **设计职责**：持久化记录由 `ib-modules` 算力节点心跳上报或共享目录 `model-plugins/` 插件扫描发现的扩展深度学习网络架构元数据及推荐超参数，与内置的 16 款遥感主力架构（含 `YOLO26` 系列 `yolo26m_obb` / `yolo26s_obb` / `yolo26m_hbb`）自动归并；同时配合 `cc_ai_workers.supported_archs` 在 `claim_next_queued_training_run` 阶段执行按节点架构能力过滤认领。
