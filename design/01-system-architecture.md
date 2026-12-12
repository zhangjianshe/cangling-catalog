# 01. 全局数据管理中心总体架构设计

## 1. 系统定位与愿景

`cangling-catalog` 是整个平台体系的**全局空间数据管理与编目中心（Single Source of Truth for Geospatial Assets）**，对外提供统一的数据发现、元数据查询与资产访问基础服务。

它不仅管理**本地已入库的自有/已采购遥感影像资产**，还统一汇聚**全球公开发售商业卫星及开源卫星的实时存档编目（Archive Catalog）**，向上游应用（选景订购门户、智能解译流水线、三维地球底座、行业业务系统）屏蔽不同卫星厂商在接口协议、坐标系、元数据格式与售卖规则上的差异。

---

## 2. 核心业务挑战

1. **多源异构协议并存**：国际厂商（如 Maxar、Planet、Airbus）多提供 REST / STAC API，部分国内外厂商或代理渠道采用私有 REST JSON、XML 元数据文件甚至离线 Shapefile 推送。
2. **多模态载荷差异大**：光学（全色/多光谱/高光谱/夜光/视频）关注云量、太阳高度角、侧摆角；SAR 雷达（X/C/L 波段）关注极化方式、成像模式（聚束/条带/扫描）、入射角与升降轨。
3. **“远端编目”与“本地实景”混合生命周期**：
   - **远端可售编目（`REMOTE_CATALOG`）**：仅在本地保存标准化元数据与快视图（Quicklook），原图仍在厂商库中，支持检索、贴图预览、覆盖率评估与触发采购下单。
   - **本地归档资产（`LOCAL_ARCHIVE`）**：原图已拉取或生产落盘至内部对象存储，支持 COG 动态瓦片渲染、波段运算、算法直读及内部二次分发。
4. **商业售卖形态复杂**：存在“长条带（Strip）按任意 AOI 裁切计价”、“标准分景（Scene）整景售卖”以及“同一物理景在多个代理渠道不同报价”的情况。

---

## 3. 逻辑分层架构

```mermaid
flowchart TD
    subgraph Sources["多源数据供给层"]
        S1["国际商业卫星 API\n(Maxar / Airbus / Planet / Capella / ICEYE)"]
        S2["国内商业卫星编目\n(吉林一号 / 高景 / 北京系列 / 宏图等)"]
        S3["开源公共卫星源\n(Sentinel / Landsat)"]
        S4["内部生产与历史归档\n(本地自有正射 / 镶嵌 / 采购回传)"]
    end

    subgraph Ingestion["编目接入与标准化层 (Harvester & ETL)"]
        C1["Vendor Connectors\n增量拉取 / Webhook 接收"]
        C2["空间几何清洗引擎\nWGS84 归一化 / ST_MakeValid / ±180°经线切分"]
        C3["STAC 映射与同景去重\n物理景指纹识别 & 多渠道挂载"]
        C4["快视图转储流水线\nThumbnail / WebP / 带坐标贴图生成"]
        C1 --> C2 --> C3 --> C4
    end

    subgraph Storage["核心存储引擎层"]
        DB[("PostgreSQL + PostGIS\n元数据 / 空间索引 / 分区主库")]
        OBJ[("对象存储 S3 / MinIO\n快视图 / 原始XML / 本地COG原图")]
        CACHE[("Redis / OpenSearch (可选扩展)\n热点查询缓存与亿级多维聚合加速")]
    end

    subgraph Gateway["统一查询与数据访问服务层"]
        API1["STAC & 增强时空检索 API\n(AOI交集 / 多维属性过滤 / 条带聚合)"]
        API2["资产访问与签名分发服务\n(预签名下载 / 权限控制 / 内部直读URI)"]
        API3["地图快视图与 COG 动态切片服务\n(Quicklook Overlay / XYZ Tiles)"]
        API4["选景评估与商业询价接口\n(有效覆盖率计算 / 起订面积校验 / 渠道比价)"]
    end

    Sources --> C1
    C3 --> DB
    C4 --> OBJ
    DB <--> CACHE
    DB --> Gateway
    OBJ --> Gateway
```

---

## 4. 核心模块职责划分

### 4.1 编目采集与连接器层（Catalog Harvester & Connectors）
- 采用 **Adapter（适配器）插件化设计**，每个卫星厂商或数据渠道对应一个独立 Connector。
- 支持**滑动时间窗口增量同步**与**幂等更新（Upsert）**，记录每次同步游标与异常重试日志。
- 在入库前统一完成脏数据拦截：剔除无效坐标、修复自相交多边形、统一转换时间至 UTC、将各厂商私有字段映射为标准 STAC 模型。

### 4.2 全局编目核心库（Catalog Core）
- 维护星座、卫星、传感器波段参数字典。
- 管理核心影像条目（Items）、条带（Strips）与物理资产（Assets）的关联关系。
- 追踪数据状态机流转：当客户采购某景 `REMOTE_CATALOG` 影像并回传落盘后，自动将本地原图与 COG 资产挂载至同一条目下，状态升级为 `LOCAL_ARCHIVE`，避免同一景影像出现两套割裂记录。

### 4.3 统一查询与资产访问网关（Query & Access Service）
- **标准兼容接口**：对外暴露兼容 **OGC API - Features / STAC API** 的标准接口（`/collections`、`/search`、`/items/{id}`），方便 GIS 客户端、Python SDK（`pystac-client`）及下游算法平台零成本接入。
- **业务增强检索接口**：
  - 传入任意多边形 AOI，实时返回每景影像的**有效交集面积（`overlap_area_km2`）**与**AOI 覆盖比例（`aoi_coverage_ratio`）**。
  - 支持多模态组合筛选（例如：“同时检索某区域 72 小时内分辨率优于 1 米的光学低云影像 + 所有极化方式的 SAR 影像”）。
- **统一资产访问层**：外部调用方无需关心底层文件存放在哪个桶或哪个厂商 CDN，通过 `cangling-catalog` 获取短期签名 URL、地图快视图贴图坐标或动态瓦片服务地址。
