# 09. 原生像素 GSD 对齐、重叠去缝与异步全图 AI 解译设计方案

## 1. 背景与问题诊断

当前数据集全图 AI 解译（`POST /api/v1/model/datasets/{code}/ai-infer`）采用的是**同步 HTTP + 固定最大分块数（`max_tiles`）等分外接框**模式，在真实大幅面遥感影像生产中存在以下四类工程缺陷：

1. **尺度域偏移（Scale / GSD Domain Shift）**：训练切片均基于样本集原生分辨率（如 `0.65 m/px`，`512×512` 对应约 `332.8m × 332.8m`），而按 `max_tiles=64` 将几十公里幅面压缩切分时，等效采样分辨率退化至 `5~10 m/px`，导致小目标漏检、地块边界粘连与误分类。
2. **无重叠切块接缝（Tile Seam Artifacts）**：现有网格切块 `overlap = 0`，跨接缝地块被硬切两半，窗口边缘缺乏上下文导致锯齿与截断。
3. **空块浪费**：多景斜轨影像的外接矩形（`bbox`）常包含大量 NoData 空白角，按外接框遍历会产生 30%~60% 无效推理。
4. **同步 HTTP 超时阻塞**：原生像素滑窗在整景幅面上可达数百至上千块，同步 300 秒 HTTP 等待既会阻塞前端弹窗，又无法支持实时进度反馈与中途急停。

---

## 2. 核心设计目标

1. **严格对齐训练分辨率（Native GSD Alignment）**：按模型训练 GSD（`target_gsd_m`）或影像原生 GSD 锁定单窗物理尺寸，彻底消除尺度域偏移。
2. **重叠滑窗 + 边缘去缝 + 跨块融合**：引入 `overlap_px`（默认 `64 px`，`12.5%`），分割/变化检测执行中心核区裁剪 + 同类相邻图斑 `unary_union` 融合；目标检测（OBB/HBB）执行缓冲带过滤 + 跨块地理坐标 NMS 去重。
3. **三类空间范围 + 实时分块预估**：支持「当前地球视野（秒级验证）」「地图框选 AOI」「整个数据集全幅面（异步后台）」，弹窗实时计算预计分块数、预计耗时及 GSD 尺度匹配提醒。
4. **异步任务队列 + WebSocket 实时进度与急停**：复用 `cc_ai_inference_jobs` 表与 `ib-modules` Worker 守护进程 + `GET /api/v1/ws/events` 实时总线，支持多块并行进度回传、中途平滑停止与完成后自动叠加图层。

---

## 3. 关键算法设计（`ib-modules` 推理引擎）

### 3.1 物理滑窗尺寸与分辨率对齐

设模型切片尺寸为 $P = \text{patch\_size}$（默认 `512 px`），重叠宽度为 $O = \text{overlap\_px}$（默认 `64 px`，步长 $S = P - O = 448\text{ px}$）：

- **目标采样 GSD 确定策略（`gsd_mode`）**：
  - `model_gsd`（默认推荐）：优先使用 `model.input_spec.target_gsd_m`；若模型未声明（如零样本基座 `SAM 2.1`），自动回退到数据集参与影像的原生中位 `gsd`。
  - `native_imagery`：严格使用当前数据集参与影像的原生最小 `gsd`。
- **单窗地理跨度锁定**：
  - 纬向高度 $\Delta \text{lat} = \frac{P \cdot \text{GSD}}{110540.0}$，经向宽度 $\Delta \text{lon} = \frac{P \cdot \text{GSD}}{111320.0 \cdot \cos(\text{mid\_lat})}$；
  - 滑窗步长按 $S / P$ 比例推进，确保每一块送入网络的图像像素尺度与训练切片 **1:1 一致**。
- **尺度失配预警**：前端与后端同步计算 $\text{ratio} = \text{dataset\_gsd} / \text{model\_gsd}$，若 $\text{ratio} > 2.0$ 或 $\text{ratio} < 0.5$，在解译弹窗中给出醒目提示（如“当前影像 2.0m 明显粗于模型训练分辨率 0.65m，小目标可能漏检”）。

### 3.2 空块剪枝（Footprint & NoData Pruning）

- 切分网格后，先与数据集各有效景的 `footprint` 多边形求交（`ST_Intersects` / `shapely.intersects`），**直接跳过完全落在有效成像区之外的空白窗口**；
- 实际读取像素后，若窗口内有效像元占比 `< 1%`（全黑/全 NoData），直接跳过模型前向计算，显著减少无效 GPU 开销。

### 3.3 跨窗去缝与后处理融合

| 任务大类 | 重叠缓冲处理 | 跨窗合并策略 |
| --- | --- | --- |
| **地物分割 (`segmentation`)** | 推理完整 $P \times P$ 窗口，矢量化前裁掉内侧邻接边的 $O/2$ 像素缓冲带（仅保留中心核区；最外圈边界保留到 AOI 边缘） | 按 `class_id` 分组，对共享或距离 $\le 1\text{ px}$ 的跨块多边形执行 `shapely.unary_union` + `simplify(0.5 px)` + `make_valid`，彻底消除拼接缝 |
| **变化检测 (`change_detection`)** | 同地物分割，双时相 T1/T2 对齐同窗口读取与中心核区裁剪 | 按变化类别执行 `unary_union` 融合，过滤面积过小的噪点碎斑 |
| **目标检测 (`detection` OBB/HBB)** | 全窗推理，丢弃几何中心落在非外边界 $O/2$ 缓冲带内的截断检测框 | 按 `class_id` 对跨窗候选框执行地理空间旋转框/水平框 NMS（`IoU >= 0.45`），保留最高置信度框 |
| **场景分类 (`classification`)** | 无重叠原生格网（$O = 0$）逐格推理 | 输出每个责任格多边形及 Top-1 类别与置信度属性 |

---

## 4. 异步调度协议与数据库复用（零破坏性迁移）

直接复用现有 [`cc_ai_inference_jobs`](./02-metadata-schema-and-storage.md) 表（迁移 `0034` 已预置全部字段：`params JSONB`、`status`、`worker_id`、`lease_expires_at`、`progress_pct`、`processed_tiles`、`total_tiles`、`detected_count`、`result_asset_id`、`error_message`）：

```mermaid
sequenceDiagram
    participant UI as WebUI (数据集卡片)
    participant Cat as cangling-catalog (:7605)
    participant Wk as ib-modules Worker
    UI->>Cat: 1. POST /api/v1/model/datasets/{code}/ai-infer (aoi_mode, aoi_bbox, gsd_mode, overlap_px, threshold)
    Cat-->>UI: 202 Accepted { job } (状态 QUEUED，零阻塞)
    Wk->>Cat: 2. POST /api/v1/ai-inference/jobs/claim (每 2.5s 轮询，按能力认领)
    Cat-->>Wk: 200 OK { job, dataset, t1_cog_paths, t2_cog_paths, footprints, published_model, lease_token }
    loop 原生 GSD 重叠滑窗逐块推理 (每 5~10 块或 1.5s 回报)
        Wk->>Cat: 3. POST /api/v1/ai-inference/jobs/{job_id}/progress (processed_tiles, total_tiles, detected_count)
        Cat-->>Wk: { command: "CONTINUE" | "STOP" }
        Cat-->>UI: WS push: dataset.ai_inference_updated (实时刷新进度条)
    end
    Wk->>Cat: 4. POST /api/v1/ai-inference/jobs/{job_id}/complete (GeoJSON FeatureCollection + 统计)
    Cat->>Cat: 5. 写入 cc_dataset_assets (VECTOR) 并更新任务 COMPLETED
    Cat-->>UI: WS push: dataset.ai_inference_updated (status=COMPLETED, asset_id)
    UI->>UI: 6. 自动刷新「解译成果」列表并叠加新矢量图层至三维地球
```

### 新增 / 升级 REST API 契约

1. **`POST /api/v1/model/datasets/{code}/ai-infer`**（升级为异步入队，返回 `202 Accepted`）：
   - 请求参数：
     - `model_id`：已发布或预置 AI 模型 ID
     - `compare_dataset_code`：可选（变化检测后时相 T2 数据集）
     - `aoi_mode`：`"viewport"` | `"custom_bbox"` | `"full_dataset"`
     - `aoi_bbox`：`[min_lon, min_lat, max_lon, max_lat]`（`viewport` / `custom_bbox` 必填，服务端自动与数据集 `bbox` 求交）
     - `gsd_mode`：`"model_gsd"`（默认）| `"native_imagery"`
     - `overlap_px`：`0` | `64`（默认）| `128`
     - `threshold`：`0.1 ~ 0.9`（默认 `0.45`）
     - `merge_seam_polygons`：`bool`（默认 `true`）
     - `title`：可选输出解译成果名称
   - 预估接口（可选或前端本地实时算）：前端基于数据集 `bbox`、影像 `gsd`、模型 `patch_size` / `target_gsd_m` 与 `overlap_px` 即时算出预估块数与时间；后端入队时校验最大安全上限（默认 `4096` 块，防止误操作提交千万级超大任务）。
2. **`GET /api/v1/model/datasets/{code}/ai-infer/jobs`**：查询当前数据集最近解译任务列表（含运行中进度与历史失败/完成记录）。
3. **`POST /api/v1/ai-inference/jobs/{job_id}/stop`**：用户点击「停止」时将 `QUEUED -> STOPPED` 或 `RUNNING -> STOPPING`，Worker 在下一次进度回报（`<= 1.5s`）收到 `"STOP"` 后优雅中止并释放显存。
4. **Worker 内部调度端点**（沿用 `CATALOG_AUTH_TOKEN` / `lease_token` 鉴权）：
   - `POST /api/v1/ai-inference/jobs/claim`
   - `POST /api/v1/ai-inference/jobs/{job_id}/progress`
   - `POST /api/v1/ai-inference/jobs/{job_id}/complete`
   - 心跳租约 `90s` 自动续期，孤儿任务在后台 4s Watchdog 中自动回收为 `FAILED` 并推送 WebSocket。

---

## 5. 前端交互设计（遵循 `design/07-ui-design-guidelines.md`）

1. **升级「数据集 AI 智能解译」对话框（`#modal-ds-ai-infer`）**：
   - **解译空间范围（三段式切换）**：
     - `当前地球视野`（默认，显示交集面积与预估块数，如 `约 9 块 · 预计 3 秒`）
     - `地图框选 AOI`（点击暂时收起弹窗在三维地球画框，画完自动回弹弹窗并显示框选范围与预估块数）
     - `整个数据集全幅面`（显示全幅面原生像素预估块数与预计耗时）
   - **分辨率对齐与去缝参数**：
     - 展示一行紧凑的分辨率信息条：`模型训练 GSD: 0.65m · 影像原生 GSD: 0.65m · 切片 512px`（若尺度差异 > 2x 显示琥珀色提醒）；
     - 「滑窗重叠边距」下拉框：`64 px (12.5% 去缝推荐)` / `128 px (25% 高精度)` / `0 px (无重叠快速)`（取代旧的「最大滑窗分块数」）；
     - 保留「置信度阈值」与「输出解译成果标题」。
2. **数据集卡片「解译成果」页签内置实时进度条**：
   - 提交后立刻关闭弹窗并切到数据集卡片的「解译成果」Tab；
   - 顶部展示进行中任务卡片：模型名 + 范围标签 + 实时进度条（`已完成 18 / 64 块 (28.1%) · 已提取 94 个图斑`）+ 「停止」按钮；
   - 收到 WebSocket `dataset.ai_inference_updated`（`COMPLETED`）时自动刷新成果列表，并将新生成的矢量成果图层自动勾选叠加到三维地球上！

---

## 6. 分阶段实施计划

- **Phase 1（后端异步解译队列与 WebSocket 总线）**：扩展 `catalog-storage/src/training_pg.rs`、`catalog-server/src/training_api.rs`、`catalog-server/src/realtime_ws.rs`，实现异步入队、Worker 认领/进度/急停/完成、租约回收及 `dataset.ai_inference_updated` 广播。
- **Phase 2（`ib-modules` 原生 GSD 重叠滑窗与去缝融合引擎）**：升级 `ib_modules/engine/inferencer.py` 与 `ib_modules/runtime/worker_daemon.py`，实现原生 GSD 网格切分、Footprint/NoData 空块剪枝、中心核区裁剪、`unary_union` 跨块合并、OBB/HBB 全局 NMS 及独立子进程/进度回报。
- **Phase 3（前端弹窗升级与实时进度条联调）**：升级 `index.html`、`styles.css`、`training.js`、`app.js`，支持三种空间范围（含三维地球框选 AOI）、GSD 匹配预估、实时进度条与急停，并在本地 RTX 4060 完成「当前视野原生解译」与「整图异步解译」端到端验证。
