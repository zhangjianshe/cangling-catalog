# 13. 内置纯 Rust 机器学习辅助样本标注联合设计（K-Means 聚类 + 随机森林快标）

> **状态**：设计定稿（Design First）  
> **适用模块**：`crates/catalog-tile`、`crates/catalog-server`、`crates/catalog-server/web/`  
> **关联文档**：[06-dataset-samples-and-inference-assets.md](./06-dataset-samples-and-inference-assets.md)、[07-ui-design-guidelines.md](./07-ui-design-guidelines.md)

---

## 1. 背景与设计目标

当前 ImageBot 样本工程工作台已具备「责任格驱动标注 + 手绘多边形/旋转框/网格刷类 + 前端 Canvas 魔术棒 + 外部 GPU AI 提取 + 拓扑修编」能力，但在实际遥感样本生产中仍存在两类高频效率瓶颈：

1. **冷启动成本高**：面对全新区域、新传感器或无预训练模型覆盖的地物类型时，人工需从零勾绘大量初始多边形；前端魔术棒（Flood-Fill）仅能提取空间连通的单个对象，无法一次性圈出整格内离散分布的同类地物（如零散水体、林斑、农田）。
2. **重复标注耗时长**：同一景/同一区域的样本工程往往包含 10~100 个责任格，人工标完前 1~2 个责任格后，其余责任格仍需重复勾绘相似光谱与纹理特征的地物。

本设计在 **`crates/catalog-tile` 内置纯 Rust（`unsafe_code = "deny"`）CPU 机器学习引擎**，将 **K-Means 无监督聚类** 与 **随机森林（Random Forest）有监督分类** 联合引入责任格样本标注工作流，实现：

- **零外部重依赖 & 零 GPU 占用**：不依赖 Python / PyTorch / GPU 节点，单二进制开箱即用，内网离线环境 100% 可用；
- **多波段原生精度**：后端直接经 GDAL 读取责任格窗口的原始多波段 COG（含 NIR / SWIR 与 16-bit 辐射精度），显著优于前端 8-bit RGB 渲染瓦片；
- **递进式标注闭环**：**K-Means 零样本冷启动（0 → 1）** → **随机森林格内少样本精标（1 → 10）** → **随机森林跨责任格批量预标与不确定性派单（10 → N）** → 导出标准数据集喂给深度学习训练（UNet / SegFormer / SAM2）。

---

## 2. 总体架构与模块划分

```mermaid
flowchart LR
    UI["WebUI 样本浮动工具栏<br/>(光谱聚类 / 随机森林浮窗)"] -->|REST JSON| API["catalog-server<br/>/api/v1/model/datasets/{code}/ml-assist/*"]
    API -->|鉴权 & 责任格 BBOX| TILE["catalog-tile::ml_assist"]
    subgraph TILE_BOX["catalog-tile::ml_assist (纯 Rust · CPU)"]
        COG["1. 多波段 COG 窗口读取<br/>(GDAL / PNG 兜底)"]
        FEAT["2. 统一遥感特征栈<br/>(波段 + 光谱指数 + 积分图纹理 + T1/T2 差分)"]
        KM["3A. K-Means++ 聚类引擎"]
        RF["3B. CART 随机森林引擎<br/>(训练 / 预测 / 概率 / 熵)"]
        POLY["4. 形态学滤波 & 矢量化<br/>(复用 builtin_extract 边界追踪 + RDP)"]
        COG --> FEAT
        FEAT --> KM
        FEAT --> RF
        KM --> POLY
        RF --> POLY
    end
    TILE --> TILE_BOX
    POLY -->|EPSG:4326 GeoJSON + 簇/置信度元数据| UI
    UI -->|一键采纳| SAVE["POST /samples 批量入格<br/>(走现有拓扑防重叠与撤销栈)"]
```

### Rust 代码模块组织

在 `crates/catalog-tile/src/` 下新增 `ml_assist/` 子模块，并复用 `builtin_extract.rs` 中已验证的形态学滤波、连通域边界追踪与 RDP 简化能力：

| 模块路径 | 职责 |
| --- | --- |
| `catalog-tile/src/ml_assist/mod.rs` | 对外统一入口、请求/响应结构定义、全局尺寸/超时护栏 |
| `catalog-tile/src/ml_assist/features.rs` | 责任格多波段 COG 窗口提取、光谱指数（NDVI/NDWI/NDBI）与积分图 `O(1)` 局部均值/标准差纹理计算、双时相 `Δ` 特征拼接、Z-Score 标准化 |
| `catalog-tile/src/ml_assist/kmeans.rs` | K-Means++ 初始化、Lloyd / Mini-Batch 迭代聚类、簇代表色与像元占比统计 |
| `catalog-tile/src/ml_assist/random_forest.rs` | 纯 Rust CART（Gini 不纯度）决策树、Bootstrap 采样、特征子空间 `sqrt(D)` 随机分裂、并行训练与概率/熵推理、会话级 LRU 模型缓存 |
| `catalog-tile/src/ml_assist/polygonize.rs` | 按簇 ID 或类别 ID 提取二值掩膜 → 形态学开闭去噪 → 最小面积过滤 → CCW 无自相交 `EPSG:4326` GeoJSON 多边形输出 |

---

## 3. 统一遥感特征工程（Feature Stack）

K-Means 与随机森林共享同一套特征提取流水线，保证特征空间一致且代码复用率最大化。

### 3.1 数据读取与尺度护栏
- **优先链路**：通过 `catalog-tile` 现有数据集镶嵌解析器定位与责任格 BBOX 相交的本地 COG 文件，按责任格地理范围（`EPSG:4326` 投影至源影像 CRS）直接读取原始多波段栅格窗口（保留 `u16` / `f32` 动态范围，不经前端色阶压缩）。
- **兜底链路**：若当前采区仅有 3 波段 8-bit 渲染图（或无法直读多波段），自动回退至责任格渲染 RGBA PNG 解码（与 `builtin_extract.rs` 一致）。
- **工作分辨率护栏**：推理网格最长边默认 `max_dim = 512`（可选 `384 ~ 1024`，硬上限 `1024`），既保证亚米/米级边界清晰，又将单格有效像元数控制在 `≤ 1M` 内，确保 CPU 秒级返回。

### 3.2 特征维度构造（按波段自动装配）
设每个有效像元特征向量维度为 `D`（典型范围 `6 ~ 18` 维）：

| 特征组 | 条件 | 特征项 | 作用 |
| --- | --- | --- | --- |
| **基础光谱** | 始终启用 | `R, G, B`（+ `NIR`, `SWIR1`, `SWIR2` 若存在） | 区分颜色与基础反射特性 |
| **光谱指数** | 含 NIR / SWIR 时自动启用 | `NDVI = (NIR-R)/(NIR+R+ε)`<br/>`NDWI = (G-NIR)/(G+NIR+ε)`<br/>`NDBI = (SWIR-NIR)/(SWIR+NIR+ε)`<br/>3 波段兜底：`ExG = 2G-R-B`、亮度 `L`、饱和度 `S` | 强分离植被、水体、不透水面，抗地形阴影 |
| **局部空间纹理** | 始终启用（基于二维前缀积分图 `O(W·H)` 计算） | 亮度通道 `3×3` 与 `5×5` 局部均值、局部标准差（纹理粗糙度） | 有效区分**高纹理居民地/林地**与**低纹理裸土/水面/耕地** |
| **双时相差分** | 仅 `change_detection` 工程启用 | `ΔR, ΔG, ΔB, ΔL, |ΔL|`（+ `ΔNDVI, ΔNDWI` 若含 NIR） | 直接捕捉 T1→T2 真实变化并区分季节性植被波动 |

- **标准化**：K-Means 对欧氏距离敏感，进入聚类前按当前责任格有效像元对每一维执行稳健标准化（中位数 + IQR 或 Mean/Std，裁剪至 `[-4, 4]`）；随机森林对单调变换不敏感，直接使用原始数值特征（便于跨责任格迁移时保持物理量纲一致）。

---

## 4. K-Means 无监督聚类引擎设计（冷启动）

### 4.1 算法实现细节
1. **采样加速（Mini-Batch / 分层子采样初始化）**：
   - 若有效像元数 `N > 65,536`，先均匀步长抽取 `≤ 32,768` 个像元执行 **K-Means++** 确定初始中心（固定种子默认 `42`，保证同参数下结果可复现）。
   - 执行 Lloyd 迭代（`max_iter = 25`，中心位移 `< 1e-4` 提前收敛），最后全量分配所有有效像元至最近中心。
2. **后处理与簇元数据**：
   - 对每个聚类簇 `c ∈ [0, K-1]` 统计：像元占比 `area_ratio`、真实椭球面积 `area_km2`、平均 RGB 预览色 `mean_rgb`、平均 NDVI（若有），并按面积降序编号。
   - 对每个簇独立执行形态学闭/开去噪与 `min_area_m2` 碎斑过滤，生成简化后的 `EPSG:4326` MultiPolygon / Polygon 列表。

### 4.2 交互流程
1. 用户选中责任格 → 点击样本浮动工具栏 **「光谱聚类」** 按钮 → 弹出轻量配置浮窗（`K = 6`、最小图斑面积、是否含纹理特征）。
2. 点击「生成聚类」→ `0.3 ~ 1.2s` 返回 `K` 个簇的 GeoJSON 预览，三维地球上以各簇半透明色块叠加显示，浮窗列出 `K` 个簇色卡（含面积占比与复选框）。
3. 用户可在**地图上直接点击簇色块**或在**浮窗中勾选 1~多个簇**，指定目标样本类别（默认当前右侧选中的样本类别）→ 点击「采纳所选簇入格」，自动合并为当前类别的多边形样本并走现有拓扑防重叠 + `Ctrl+Z` 撤销栈保存。

---

## 5. 随机森林（Random Forest）引擎设计（少样本精标 & 跨格迁移）

### 5.1 样本采集与类别均衡
- **训练样本来源**（支持混合）：
  1. **当前责任格已有标注多边形**（直接复用用户在格内画好的 2~N 类样本）；
  2. **轻量种子笔刷（Seed Scribbles）**：前端新增临时多段线/点选笔刷（仅内存态，不污染正式样本表），用户只需在目标地物与背景上各划 2~3 笔即可触发训练；
  3. **同工程已完成责任格**（跨格迁移模式）：从指定 `source_cell_ids` 聚合多格标注作为更丰富的训练集。
- **栅格化与均衡采样**：
  - 将 `EPSG:4326` 样本几何光栅化至当前推理网格（扫描线填充，背景类支持显式负样本或按未标区域可选采样）；
  - 每类上限采样 `max_samples_per_class = 2,000`（总样本上限 `20,000`），避免大面积类别（如耕地）淹没小面积类别（如水体/道路）；类别权重自动按 `1 / count` 反比加权计算 Gini 不纯度。

### 5.2 纯 Rust CART 随机森林实现
- **无外部重依赖**：在 `random_forest.rs` 中实现紧凑数组布局（Flat Arena `Vec<Node>`）的 CART 分类树，内存连续、缓存友好、零指针跳转：
  ```rust
  struct TreeNode {
      feature_idx: u16,     // 分裂特征下标；u16::MAX 表示叶节点
      threshold: f32,       // 分裂阈值
      left_child: u32,      // 左子节点索引
      right_child: u32,     // 右子节点索引
      class_probs_offset: u32, // 叶节点在 flat probs 数组中的起始偏移
  }
  ```
- **超参数默认值（兼顾速度与泛化）**：
  - `n_trees = 64`（可选 `32 ~ 128`）
  - `max_depth = 14`
  - `min_samples_leaf = 4`
  - `max_features = ceil(sqrt(D))`
  - 候选阈值：对每维采用 **32-bin 分位数直方图分裂**（Histogram-based CART，类似 LightGBM 思想），把节点分裂复杂度从 `O(N log N)` 降至 `O(N)`，**64 棵树在 CPU 上训练仅需 150~400ms**！
- **推理输出**：
  - 汇总 `n_trees` 棵树的叶节点概率均值，得到每个有效像元的：
    - 预测类别 `pred_class_id`；
    - 最大置信度 `confidence = max_c P(c) ∈ [0, 1]`；
    - 预测不确定性（归一化 Shannon 熵）：
      $$H(x) = -\frac{1}{\ln C}\sum_{c=1}^{C} P(c)\ln(P(c)+\varepsilon) \in [0, 1]$$
  - 每个生成的多边形图斑携带 `properties.confidence`（图斑内像元平均置信度）与 `properties.area_m2`，前端可通过**置信度滑块实时过滤**（无需重新请求后端！）。

### 5.3 会话级模型缓存与跨责任格批量预标
- 训练完成后在 `AppState` 中维护一个轻量 **LRU 内存缓存**（如 `rf_model_cache: RwLock<LruCache<Uuid, CachedRfModel>>`，上限 32 个模型，单模型 `< 1 MB`，TTL 30 分钟），返回 `model_token` 给前端。
- 用户在完成第 1 个责任格后，可点击 **「用本模型预标其他责任格」**，勾选 1~20 个未完成责任格，后端复用 `model_token` 逐格推理并直接写入草稿图斑（或返回汇总预览 + 各格平均不确定性熵），实现 **1 格带 N 格** 的批量提效。

---

## 6. 后端 API 契约（REST）

所有接口均挂在现有数据集/样本工程鉴权中间件下（需具备样本编辑权限，遵循 `project_id` + `source_id` 上下文解析），几何统一为 **WGS84 `EPSG:4326`**，`area_m2` 基于椭球地理计算：

| 方法与路径 | 说明 | 核心请求参数 | 核心响应字段 |
| --- | --- | --- | --- |
| `POST /api/v1/model/datasets/{code}/ml-assist/kmeans` | 对指定责任格执行 K-Means 聚类 | `cell_id`, `project_id`, `source_id`, `k` (`3..12`), `include_texture` (`bool`), `min_area_m2`, `max_dim` | `clusters[]` (`cluster_id`, `mean_rgb`, `area_ratio`, `area_m2`, `feature_count`), `featureCollection`（带 `cluster_id` 属性） |
| `POST /api/v1/model/datasets/{code}/ml-assist/rf/train-predict` | 用当前格/指定格样本 + 可选笔刷训练随机森林并预测当前格 | `cell_id`, `project_id`, `source_id`, `train_cell_ids[]`, `scribbles[]` (`class_id`, `geometry`), `n_trees`, `min_confidence`, `min_area_m2` | `model_token`, `oob_accuracy`, `class_metrics[]`, `mean_entropy`, `featureCollection`（带 `class_id`, `confidence`, `area_m2`） |
| `POST /api/v1/model/datasets/{code}/ml-assist/rf/predict-cells` | 复用 `model_token` 批量预标多个责任格或计算不确定性排行 | `model_token`, `cell_ids[]`, `mode` (`"preview"` \| `"commit"` \| `"uncertainty_only"`), `min_confidence`, `min_area_m2` | `results[]` (`cell_id`, `feature_count`, `mean_confidence`, `mean_entropy`, `committed_count`) |

> **数据库变更评估**：Phase 1 & Phase 2 的模型缓存存放在服务内存 LRU 中，采纳后的图斑直接写入现有 `cc_dataset_samples` 表，**无需新增数据库表或执行 DDL 迁移**；若 Phase 3 需要持久化跨会话 RF 模板，再按 `cc_` 命名规范新增 `cc_sample_ml_models` 表。

---

## 7. 前端 UI/UX 交互设计（遵循 `07-ui-design-guidelines.md`）

1. **工具栏入口**：
   - 在样本浮动工具栏 `.ds-sample-floating-dock` 紧邻「魔术棒」右侧新增两个 `26px` 图标按钮（支持向上弹出悬停 Tip，未选中责任格时禁用）：
     - **光谱聚类 (K-Means)**
     - **随机森林快标 (RF)**
2. **非遮挡浮窗布局**：
   - 点击工具按钮在地图右上角弹出直角几何浮窗（`z-index: 22`，与探针/量测/显示样式浮窗同级，支持标题栏拖拽与 `Esc` 优先关闭，不遮挡左侧样本工程卡与上方 HUD 栏）。
   - 同行按钮/输入框/下拉框严格等高 `26px`，滑块（置信度阈值、最小图斑面积）复用全局统一滑块样式。
3. **预览与采纳闭环**：
   - 预览图斑使用独立临时图层渲染（虚线高亮边 + 置信度透明度映射），**调整置信度 / 最小面积滑块时前端即时过滤预览**；
   - 点击「采纳入格」时复用现有 `POST /api/v1/model/datasets/{code}/samples` 批量创建与拓扑防重叠分割逻辑，支持 `Ctrl+Z` 一键撤销。

---

## 8. 性能预算与风险护栏

| 指标 | 目标值（8 核 CPU） | 保护措施 |
| --- | --- | --- |
| 特征提取（`512×512 × 10` 维） | `< 120 ms` | 强制 `max_dim ≤ 1024`；积分图 `O(W·H)` |
| K-Means（`K=6, 25 iter`） | `150 ~ 500 ms` | 子采样初始化 + 早停阈值 `1e-4` |
| RF 训练（`64 trees, 10k samples`） | `150 ~ 400 ms` | 32-bin 直方图分裂 + `std::thread::scope` / `rayon` 并行 |
| RF 推理 + 矢量化（`512×512`） | `200 ~ 600 ms` | 全流程放入 `tokio::task::spawn_blocking`，限制并发信号量（如最多 2 路并发重计算，避免阻塞瓦片服务） |
| 内存峰值 | `< 64 MB / 请求` | 单例模型 `< 1 MB`，LRU 上限 32 个 |

---

## 9. 分期实施路线图

- **Phase 1（K-Means 聚类选区闭环）**：
  - 实现 `ml_assist::{features, kmeans, polygonize}`；
  - 暴露 `POST .../ml-assist/kmeans` 接口；
  - 前端工具栏新增「光谱聚类」浮窗 + 地图点选簇归类入格。
- **Phase 2（随机森林格内快标）**：
  - 实现 `ml_assist::random_forest`（直方图 CART + OOB 精度 + 概率/熵 + LRU 缓存）；
  - 暴露 `POST .../ml-assist/rf/train-predict` 接口；
  - 前端新增「随机森林」浮窗、轻量种子笔刷、置信度/面积实时过滤滑块与一键采纳。
- **Phase 3（跨责任格批量预标 + 变化检测 + 主动学习）**：
  - 暴露 `POST .../ml-assist/rf/predict-cells`；
  - 在责任格列表新增「批量预标」与按预测熵排序的「高价值待标推荐」；
  - 接入双时相 `Δ` 特征用于变化检测去伪变化。
