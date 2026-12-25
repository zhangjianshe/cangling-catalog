# 05. `cangling-catalog` 与 `cangling-data` 统一多流水线职责解耦与重构规范

## 1. 重构背景与架构原则

在早期迭代中，仅国产高分 L1A 带 RPC 的原始压缩包（`GF1~GF7` / `JL1`）交由独立的 `cangling-data` 引擎处理；而外部目录远程拉取（`REMOTE_PULL` 的 Sentinel-2 / Landsat）、本地分波段目录（`.SAFE` / Collection-2）以及普通已正射单文件栅格（`DOM` / 无人机正射 `.tif` / SAR）仍在 `cangling-catalog` Web 服务进程内直接调用 GDAL 合成与转码 COG。该“双轨割裂”模式带来了三项核心问题：

1. **产物标准不一致**：`cangling-data` 产出非破坏式伴生 `cloud_mask.tif`、`HOT` 空间退霾及完整的三层 `CANGLING_*` 自描述 GeoTIFF Tag；而 `cangling-catalog` 内部直转支路使用了旧式第 5 波段 `Alpha=0` 硬抠洞且缺乏统一的 `HOT` 退霾与 `CANGLING_*` 扩展元数据。
2. **控制面与计算面资源争抢**：大体积多波段合成、金字塔构建与 ZSTD COG 压缩直接占用 `cangling-catalog` Web API / 动态切片服务的内存与 CPU，无法利用外部多台 GPU/CPU `cangling-data worker` 节点横向扩展。
3. **流水线可观测性割裂**：非高分任务绕过了工作终端队列，导致「数据入库」实时拓扑中的 `任务中心 -> 工作终端 -> 专属流水线` 无法完整反映全量入库处理态势。

为此，按平台职责边界彻底收口为**「`cangling-catalog` 管获取、调度、存储与展示；`cangling-data` 管多类型识别、多流水线处理与标准化产出」**的统一架构：

```mermaid
flowchart LR
    subgraph Catalog["cangling-catalog（获取 · 调度 · 存储 · 展示）"]
        A1["自动盯盘 / 目录扫描"]
        A2["客户端分片推送"]
        A3["外部目录拉取 (HTTP Range 下载波段)"]
        Q["统一待处理任务队列 (cc_ingest_jobs)"]
        S["受管对象存储 (S3 / POSIX) & PostGIS 编目库"]
        V["动态去云切片 (catalog-tile) & 三维地球展示"]
    end

    subgraph DataEngine["cangling-data（多流水线计算引擎 · Worker 集群）"]
        R["影像类型路由器 (SceneInputClassifier)"]
        P1["Pipeline A: L1_RPC_ORTHO\n(RPC+DEM正射 · 精配准 · 全色融合 · 退霾去云 · COG)"]
        P2["Pipeline B: L2_MULTIBAND\n(分波段对齐合成 · HOT退霾 · SCL+MFC云掩膜 · COG)"]
        P3["Pipeline C: ORTHO_RASTER\n(正射DOM/无人机/SAR · 边界提取 · 光学去云 · COG)"]
        B["统一标准产物包\n(COG + CANGLING_* Tag + cloud_mask.tif + quicklook.webp + stac_item.json)"]
    end

    A1 --> Q
    A2 --> Q
    A3 --> Q
    Q -->|"claim / 本地按需子进程"| R
    R --> P1 --> B
    R --> P2 --> B
    R --> P3 --> B
    B -->|"归档晋升 & 原子入库"| S --> V
```

---

## 2. 职责边界定义

### 2.1 `cangling-catalog`（空间数据底座控制面与服务面）
- **三路数据获取与落盘暂存**：
  1. **自动盯盘 / 共享目录扫描（`AUTO_WATCH_DIR` / `SHARED_DIR_SCAN`）**：负责文件传输静默期检测、SHA-256 幂等去重、缺失空间参考拦截（转 `NEEDS_REVIEW` 或 `REJECTED`），并将原始包/文件登记入队。
  2. **客户端分片推送（`CLIENT_UPLOAD`）**：负责分片接收校验、SHA-256 去重、原始包备份及任务派发。
  3. **外部目录远程拉取（`REMOTE_PULL`）**：负责受动态并发限流器保护的 128 KiB HTTP Range 断点分块下载（将远端多光谱单波段 `B02/B03/B04/B08/SCL` 或单文件 GeoTIFF 拉取至本地 `staging/remote_pull_{job_id}/` 并写入 `scene_manifest.json` 溯源清单），**不再在 `cangling-catalog` 进程内执行多波段合并、云掩膜生成或 COG 转码**，下载完毕立即移交 `cangling-data` 处理。
- **分布式任务调度与弹性兜底**：
  - 维护 `cc_ingest_jobs` 状态机、Worker 原子认领（`FOR UPDATE SKIP LOCKED`）、实时进度心跳与孤立任务恢复；
  - 当有外部 `cangling-data worker` 在线时由外部节点并行消费；无外部 Worker 在线时自动拉起按需独立子进程 `local-auto-proc`（`cangling-data run --json-progress`）消费队列，空闲即退。
- **存储管理与可视化分发**：
  - 接收 `cangling-data` 标准化产物包，严格复核 `AGENTS.md` 五条时空数据红线（`EPSG:4326 [lon, lat]` `MultiPolygon`、反子午线切分、椭球面积、`UTC TIMESTAMPTZ`、STAC `cangling:*` 属性），晋升至 `S3_INTERNAL` / `POSIX_SHARED` 并更新 `cc_imagery_items` / `cc_imagery_assets`；
  - 提供 STAC / REST / MCP 检索、单景与数据集动态去云镶嵌切片（协同 `cangling-tile` 缓存）及三维地球交互界面。

### 2.2 `cangling-data`（统一多流水线遥感处理引擎）
- **输入自动探查与流水线路由（`PipelineKind`）**：
  支持输入目录、单文件栅格（`.tif` / `.tiff` / `.jp2`）或压缩归档包（`.tar.gz` / `.tgz` / `.tar` / `.zip`），并支持读取可选的同目录 `scene_manifest.json`（携带外部编目已知的景号、卫星平台、采集 UTC 时间、云量、太阳角等先验元数据），按以下优先级自动路由：

| 流水线类型 (`PipelineKind`) | 触发识别特征 | 处理环节（对齐 UI 四阶段：`解包预检 -> 配准正射 -> 去云退霾 -> COG封装`） |
| :--- | :--- | :--- |
| **`L1RpcOrtho`** (`l1_rpc_ortho`) | 含 `.rpb` / `*_rpc.txt` 或 GDAL `RPC` 元数据域的原始卫星景（如 `GF1~GF7`、`JL1`、`ZY3`） | 1. 解包与 XML/RPC 探查<br>2. DEM 地形加载 + 基准 DOM 亚像素精配准 + GPU/CPU RPC 正射与 Gram-Schmidt 全色融合<br>3. Auto-DOS 定标 + 自适应 `HOT` 薄云退霾 + 4 波段 `MFC` 云与云影伴生掩膜<br>4. ZSTD COG 封装（注入 `CANGLING_*` Tag）+ 快视图 + HTML 精度质检报告 |
| **`L2Multiband`** (`l2_multiband`) | 含分离光谱波段（`B02/B03/B04[/B08]` + 可选 `SCL` / `MTL` / `MTD_*.xml` / `scene_manifest.json`）的已正射目录或压缩包（如 `Sentinel-2 L2A`、`Landsat C2`、`REMOTE_PULL` 下载包） | 1. 解包/清单解析与多波段网格一致性校验<br>2. 分波段重采样对齐合成为标准 4 波段 `[Blue, Green, Red, NIR]`（或 3 波段 RGB）正射网格（已正射数据自动跳过 RPC 几何校正，仅剔除 `SCL==0` 幅外无效值）<br>3. 自适应 `HOT` 薄云退霾 + `SCL`（若有）与 4 波段 `MFC` 融合生成余弦软羽化伴生 `cloud_mask.tif`（绝不向主 COG 写入破坏性 `Alpha=0` 云洞）<br>4. ZSTD COG 封装（注入 `CANGLING_*` Tag）+ 晴空感知快视图 + 处理质检报告 |
| **`OrthoRaster`** (`ortho_raster`) | 具备合法嵌入式投影 CRS 与仿射变换的单文件（或包内单文件）已正射 GeoTIFF / JP2（如航空/无人机 `DOM`、已有正射卫片、自描述 `CANGLING_JSON` COG、SAR 幅度图） | 1. 栅格头、波段角色与内嵌 `CANGLING_JSON` 自描述元数据预检<br>2. 保持原生正射几何（或按需重投影），追踪真实非 `NoData` 有效像元边界生成精确 `EPSG:4326 MultiPolygon` 足迹<br>3. 对 3/4 波段光学影像执行自适应 `HOT` 退霾检测与 `MFC` 伴生 `cloud_mask.tif` 提取；对 8-bit DOM / RGBA / 单双波段 SAR 保持原始辐射值无损通过<br>4. ZSTD COG 金字塔封装（注入 `CANGLING_*` Tag）+ 晴空感知快视图 + 处理质检报告 |

---

## 3. 统一标准产物契约（Standard Output Bundle）

所有三条流水线在 `output_dir` 下输出统一结构的产物清单，供 `cangling-catalog` 单一归档器（`archive_data_preprocess_outputs`）无分支消费：

1. **主栅格 COG（至少存在其一，支持双产物）**：
   - `analytic_cog.tif`：`UInt16` / `Float32` 多光谱或定量分析级 ZSTD COG（含内部金字塔与三层 `CANGLING_*` GeoTIFF Tag，无破坏性云洞）；
   - `visual_cog.tif`：`UInt8` 真彩色预览或原生 8-bit DOM ZSTD COG（当输入本身为 8-bit RGB/RGBA DOM 时，仅产出 `visual_cog.tif`，避免无意义膨胀为 16-bit）。
2. **非破坏式伴生晴空权重掩膜（光学 3/4 波段景必产）**：
   - `cloud_mask.tif`：单波段 `UInt8` ZSTD COG（`0` = 幅外 `NoData`；`2..=16` = 厚云核/配对云影；`17..=254` = `~85 m` 余弦软羽化过渡带；`255` = 晴空地表）。
3. **快视图与元数据质检文件（必产）**：
   - `quicklook.webp`：基于晴空感知分位数拉伸生成的透明背景 WebP 快视图；
   - `stac_item.json`：严格符合 STAC 1.0+ 与 `AGENTS.md` 红线的元数据文档，新增 `"cangling:pipeline_kind": "l1_rpc_ortho" | "l2_multiband" | "ortho_raster"` 字段；
   - `preprocess_report.json` 与 `accuracy_report.html`：统一记录流水线类型、各阶段耗时、几何来源、退霾与实测云量/云影指标。

---

## 4. 协调接口与向后兼容策略

1. **Worker 协调路由双挂载**：
   - 新增语义化统一路由 `/api/v1/ingest/data-preproc/{enqueue,claim,workers}` 与 `/api/v1/ingest/data-preproc/{job_id}/{progress,complete}`；
   - 完整保留原有 `/api/v1/ingest/gf-preproc/*` 路由别名与 JSON 字段兼容，已部署的 `cangling-data worker` 无需更改启动参数即可平滑升级承接全部三类流水线任务。
2. **来源追溯不丢失**：
   - 入队至统一 Worker 队列的任务保留原始入口 `source_kind`（`AUTO_WATCH_DIR`、`CLIENT_UPLOAD`、`REMOTE_PULL`、`SHARED_DIR_SCAN`），通过 `review_context.data_queue = true`（兼容 `gf_queue = true`）标识待 Worker 领用，确保「数据入库」面板左侧三入口实时状态灯与右侧 Worker 流水线动画精确联动。
3. **`scene_manifest.json` 先验元数据透传**：
   - 当 `cangling-catalog` 从外部 STAC 目录拉取影像或管理员在人工审核中补全空间范围时，在暂存输入目录写入 `scene_manifest.json`（含 `stac_id`、`satellite_id`、`constellation`、`product_level`、`acquisition_time`、`cloud_cover`、`sun_azimuth`、`sun_elevation`、`extra_properties`），`cangling-data` 读取后直接融合进 `CANGLING_*` GeoTIFF Tag 与 `stac_item.json`，实现外部编目属性零丢失。

---

## 5. 分步实施与验证计划

1. **阶段一（`cangling-data` 多流水线扩展）**：
   - 新增 `src/manifest.rs` 与 `src/multi_pipeline.rs`，实现 `SceneInputClassifier`（自动识别 `L1RpcOrtho` / `L2Multiband` / `OrthoRaster`）以及 `L2Multiband`、`OrthoRaster` 两条标准化流水线，复用 `cloud.rs`（自适应 `HOT` 退霾 + `SCL/MFC` 云掩膜）、`cog_writer.rs`（`CANGLING_*` Tag 注入 + ZSTD COG）与 `accuracy_report.rs`。
2. **阶段二（`cangling-catalog` 统一委派重构）**：
   - 升级 `archive_gf_preprocess_outputs` 支持 `visual_cog`-only（8-bit DOM）与全流水线类型归档；
   - 重构 `remote_pull.rs`、`scan_shared_directory_and_ingest_with_reimport`、`api_complete_upload_session` 及 `/api/v1/ingest/data-preproc/*`，将多波段合成、退霾去云与 COG 转码统一委派给 `cangling-data`（支持分布式 Worker 队列与本地 `cangling-data run` 子进程双模式）。
3. **阶段三（全链路测试验证）**：
   - `cangling-data` 单元与端到端测试：覆盖 L1A RPC 景、L2A 多波段（含 `SCL` 云掩膜融合）景、8-bit/16-bit 已正射 GeoTIFF 三类流水线；
   - `cangling-catalog` 全工作区测试与本地实例实测：验证三类数据经 `cangling-data` 入库后的 `CANGLING_*` 波段元数据、`cloud_mask.tif` 生成、数据集「去云融合」开关与流水线实时拓扑展示。
