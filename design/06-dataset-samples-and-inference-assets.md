# 06 — 数据集大尺度/自适应责任网格分包（Adaptive Work Grid）与模型滑窗切片架构规范

本文档定义 `cangling-catalog` 面向规模化遥感 AI 团队协同样本生产与模型推理闭环的核心架构：**将「面向作业人员的责任网格（`cc_dataset_grid_cells`）」与「面向深度学习模型的输出训练切片（`export-patches.zip`）」彻底解耦**，并与版本化解译成果（`cc_dataset_assets`）形成数据飞轮。

---

## 1. 为什么要将「作业责任格」与「模型输出切片」解耦？

1. **面向人的作业效率与工作量均衡**：
   - 若直接以模型小切片（如 `512×512 px`，在 `0.65m` 亚米级卫片上仅 `333m × 333m`）作为派单格子，县域尺度会产生十余万个微格；作业员频繁切格打卡打断心流，且稀疏农田区一格可能 0 个目标、密集村庄一格 200 个目标，按格计件极不公平。
   - **大尺度/自适应责任格**：作业责任格默认采用 **`4096×4096 px`**（可调 `2048 / 4096 / 8192 px`，在 `0.65m` 影像上约 `1.33 km ~ 5.32 km`），并支持 **四叉树目标密度自适应切格（Adaptive Quadtree）**：
     - 优先利用数据集已挂载的 AI 预解译矢量图斑（或已有样本 / 影像低分辨率梯度纹理复杂度）估算局部目标密度；
     - 从大格（如 `8192 px`）向下四叉树递归细分（最细至 `1024 px`），直至每格预估包含 **约 `20` 个目标地物（参数可配）**——稀疏大田保持大格一次扫完，密集村落/大棚区自动细分为小格，实现多人派单工作量均衡。
2. **面向模型的一次标注、多规格重叠滑窗输出**：
   - 作业员完成一个大责任格（如 `4096×4096 px`）并打卡 **「完成本格」**，即确立了一整块完备标注真值区（未画图斑区域全部为可靠负样本 `0`）。
   - **导出时按目标模型任意切块**：导出接口接收本次目标模型所需的 `patch_size`（如 `256` / `512` / `1024`）与样本间重叠像素 `overlap`（如 `0` / `64` / `128` / `256`），在每个已完成大责任格上按步长 $\text{stride} = \text{patch\_size} - \text{overlap}$ 自动执行**二维滑动窗口切块**：
     - 例如 `1` 个已完成的 `2048×2048` 责任格，按 `patch_size = 512, overlap = 128`（步长 `384`，外扩单侧缓冲 `64 px`）导出时，自动产出 **$6 \times 6 = 36$ 张尺寸恒定为 `512×512`、相互重叠 `128 px` 的标准训练对**；换训练 `1024×1024` 模型时直接改参数重新导出即可，无需重标一笔。
3. **严格防空间数据泄漏（Spatial Data Leakage Prevention）**：
   - `train / val / test` 划分绑定在**大责任格（`cc_dataset_grid_cells.sample_split`）**层级；同一责任格滑窗切出的所有重叠小切片全部进入同一划分目录（如 `images/train/...`），彻底杜绝重叠切片跨训练/验证集泄漏。

```mermaid
flowchart LR
  Mosaic["数据集去云镶嵌底图 + AI 预解译密度"] --> Quad["生成大尺度固定格 (2048~8192px)<br/>或四叉树等工作量责任格 (~20 地物/格)"]
  Quad --> Assign["抽样派单给不同协作者<br/>绑定格级 train/val/test 划分"]
  Assign --> Annotate["作业员在责任格内零缓冲贴边标绘<br/>打卡「完成本格」"]
  Annotate --> Slide["导出时按目标模型规格滑窗切块<br/>(如 512×512 + overlap 128, 外圈未标区置 255)"]
  Slide --> Model["多模型训练与推理解译 (cc_dataset_assets)"]
  Model -->|"预解译密度反哺四叉树切格 & 图斑回流"| Quad
```

---

## 2. 滑窗切块与边缘缓冲的精确几何规则

设已完成责任格的核心范围为 `core_bbox`（地面对应 $B_w \times B_h$ 像素），导出请求指定目标模型输入尺寸为 $T = \text{patch\_size}$（如 `512` 或 `1024`），相邻样本重叠像素为 $O = \text{overlap}$（$0 \le O \le T/2$），单侧外扩缓冲为 $P = \lfloor O / 2 \rfloor$，滑窗步长为 $S = T - O$：

1. **采样域**：以 `core_bbox` 向四周外扩单侧缓冲 $P$ 像素得到采样域 `domain_bbox`（宽度 $W_d = B_w + 2P$），使紧贴责任格边界的地物也能获得完整 $P$ 像素周边卫片上下文。
2. **滑窗坐标序列**：
   - 若 $W_d \le T$（如四叉树最细小格小于等于导出尺寸），以 `core_bbox` 中心对齐裁出单张 $T \times T$ 切片；
   - 若 $W_d > T$，沿横纵方向以步长 $S$ 滑动生成起点序列 $0, S, 2S, \dots$，最后一窗对齐末端 $W_d - T$（保证每张导出切片尺寸**恒定为精确的 $T \times T$**，绝不产生残缺边角片或 `512 + 2×overlap` 非标尺寸）。
3. **无损掩膜像素赋值**：
   - `0..=254`：凡落在**任何已完成责任格 `core_bbox` 并集**内的像素，有 `ANNOTATION` 图斑填 `class_id (1..254)`，空白区填可靠负样本 `0`；
   - `255` (`ignore_index`)：仅在最外圈切片伸出到**尚未完成标注的邻居责任格**的那 $P$ 像素边缘条带内自动填 `255`（内部所有滑窗切片 100% 像素均为有效真值 `0` 或 `1..254`）。

---

## 3. 数据库建模与迁移规范（迁移 `0022`、`0023`、`0024`）

### 3.1 数据集网格配置与责任格表（`0023` + `0024`）

- `cc_model_datasets.grid_config JSONB`：持久化数据集责任格策略，默认：
  ```json
  {
    "grid_mode": "fixed",
    "block_px": 4096,
    "min_block_px": 1024,
    "max_block_px": 8192,
    "target_objects_per_cell": 20
  }
  ```
- `cc_dataset_grid_cells` 扩展字段（`migrations/0024_decoupled_adaptive_work_grid.sql`）：
  - `quad_level INTEGER NOT NULL DEFAULT 0`：四叉树细分层级（固定网格为 `0`，四叉树为 `0..=4`）；
  - `block_px INTEGER NOT NULL DEFAULT 4096`：该责任格对应的基准像素边长（如 `8192`、`4096`、`2048`、`1024`）；
  - `estimated_targets INTEGER`：切格时预估的格内目标地物数（供派单负载均衡参考）；
  - 唯一约束：`CONSTRAINT cc_dataset_grid_cells_unique_code UNIQUE (dataset_id, cell_code)`，同时在激活时校验 `NOT ST_Overlaps(core_geom, existing.core_geom)` 防止不同尺度责任格空间重叠。

---

## 4. REST API 契约演进

1. **查询与配置责任网格**
   - `GET /api/v1/model/datasets/{code_or_id}/grid`：返回当前 `gridConfig`、基准 `gsd_m`、推荐导出 `defaultExportSpec`（`patch_size`, `overlap`）、预估可导出的滑窗小切片总数 `estimatedExportPatches`、可指派协作者列表及已激活责任格清单。
   - `PUT /api/v1/model/datasets/{code_or_id}/grid/config`：更新数据集默认责任格策略（`grid_mode: "fixed" | "quadtree"`, `block_px`, `target_objects_per_cell`）。
2. **激活与均衡派单**
   - `POST /api/v1/model/datasets/{code_or_id}/grid/activate`：
     - 支持传入本次切格策略 `grid_mode`（`"fixed"` 固定大格 `2048/4096/8192 px`，或 `"quadtree"` 按 `target_objects_per_cell` 默认 `20` 地物/格自适应四叉树细分）、`count`（抽样格数或 `"all"`）、`assignees`（按预估地物工作量贪心均衡分配给各协作者！）；
     - 支持 `mode = "point"` 在地图上点击任意位置激活该处对应尺度的责任格（自动避开已激活格不发生重叠）。
3. **按目标模型规格滑窗导出训练集**
   - `GET /api/v1/model/datasets/{code_or_id}/samples/export-patches.zip?patch_size=512&overlap=128&split=...&skip_empty=false`：
     - 按请求指定的 `patch_size`（`256..=2048`）与 `overlap`（`0..=patch_size/2`）对所有 `COMPLETED` / `APPROVED` 大责任格执行滑窗切块，输出 `images/{split}/{cell_code}_r{rr}_c{cc}.png` + `masks/{split}/{cell_code}_r{rr}_c{cc}.png` + `dataset_meta.json`。

---

## 5. 协作者与 AccessToken 五位定长权限位串（迁移 `0025`）

为支撑「数据整理员、外包标注员、质检审核员、算法训练集群 Token」在同一数据集上的最小权限分工，`cc_dataset_collaborators.permission` 与 `cc_dataset_access_tokens.permission` 采用 **5 位 `0/1` 位掩码字符串（`^[01]{5}$`，如 `"01001"`）** 表示五个权限点：

| 位序号 | 示例位掩码 | 中文名称 | 授权能力边界 |
| :--- | :--- | :--- | :--- |
| 第 1 位 (`bit[0]`) | `"10000"` | **只读** | 纯只读浏览：查看数据集元数据、动态镶嵌瓦片、Manifest、变更日志，在线查看样本与解译图层（拥有任意非零位均自动具备基础只读能力） |
| 第 2 位 (`bit[1]`) | `"01000"` | **影像编辑** | 修改数据集参数/区划、增删参与影像、调整镶嵌顺序、锁定/解锁数据集版本 |
| 第 3 位 (`bit[2]`) | `"00100"` | **样本编辑** | 绘制/导入/修改/删除样本图斑、点选加格、本人责任格打卡 `COMPLETED`、上传解译成果及回流样本 |
| 第 4 位 (`bit[3]`) | `"00010"` | **样本审核** | 配置责任格规格、批量抽样派单与指派标注员、审核责任格（`APPROVED` / 驳回 `IN_PROGRESS`）、维护类别体系与跨人修图 |
| 第 5 位 (`bit[4]`) | `"00001"` | **样本导出** | 导出样本矢量 GeoJSON、下载无损掩膜 `mask.png`、下载滑窗切片包 `export-patches.zip` 及下载解译资产原文件 |

- 组合示例：`"10000"`（纯只读）、`"01001"`（影像编辑 + 样本导出）、`"00100"`（一线标注员）、`"00110"`（标注质检组长）、`"00001"`（自动化 AI 训练切片拉取 Token）、`"01111"`（全读写导出，兼容旧版 `"write"` 别名）。

---

## 6. 高效遥感几何标绘与 PostGIS 拓扑编辑工具链

针对亚米级卫片上斜向大棚/厂房、连片共边耕地、带状道路及自然弯曲水林边界的高频生产需求，平台提供前后端协同的专业 GIS/CAD 标绘工具链：

1. **前端实时米制几何绘制与磁吸引擎**：
   - **三点旋转矩形（`rot-rect`）**：第 1、2 点锁定底边朝向与长度，第 3 点在局部切平面米制空间（`ENU`）垂直推出严格 $90^\circ$ 正交斜矩形（消除经纬度余弦畸变）；
   - **道路中心线定宽缓冲（`road-line`）**：沿道路中心勾画折线并实时预览双线路缘（支持输入米数或 `Alt+滚轮` 调宽），提交后端通过 PostGIS `ST_Buffer(line::geography, width_m / 2.0, 'endcap=flat join=round')::geometry` 生成真实椭球等宽道路面；
   - **流式手绘套索（`lasso`）**：按住左键连续采样轨迹，松手在米制空间执行 Ramer-Douglas-Peucker（`RDP`）去抖动抽稀并自动闭合；
   - **顶点/边线磁吸（`Snapping`）**：默认开启（支持一键开关或按住 `Alt` 临时跳过），自动吸附邻近已有图斑顶点、边线投影点及当前责任格边界框，消除相邻图斑缝隙；
   - **复制平移阵列（`clone`）与一键直角化（`Q`）**：支持选中标准大棚/房屋连续点击阵列盖章摆放，支持对任意四边形/多边形在局部米制切平面执行正交直角规整，并内置多步操作撤销栈（`Ctrl+Z`）。
2. **后端 PostGIS 无缝拓扑算子接口**：
   - `POST /api/v1/model/datasets/{code_or_id}/samples/road-buffer`：输入 `LineString` 与 `width_m`，基于 `::geography` 椭球缓冲 + `ST_MakeValid` 生成精确宽度道路面样本；
   - `POST /api/v1/model/datasets/{code_or_id}/samples/split`：输入切分刀折线 `blade_line`（可选限定 `target_sample_ids`），在事务内通过 `ST_Split` 将相交样本面一刀切分为多个共边零缝隙、零重叠的独立子多边形并重算椭球面积 `area_m2`；
   - `POST /api/v1/model/datasets/{code_or_id}/samples/erase`：输入擦除多边形 `eraser_polygon`，通过 `ST_Difference` 对相交样本执行内部挖洞（`Hole`）或边缘裁剪。


---

## 7. 「影像底图数据集」与「样本工程（Sample Projects）」M:N 解耦及四类任务架构（迁移 `0026`）

### 7.1 为什么必须解耦「底图数据集」与「样本工程」？

单一影像数据集内嵌单套样本（`1:1` 强绑定）无法满足真实遥感 AI 生产中的四类标注范式：
1. **变化检测（`change_detection`）需要双时相底图对 `(T1, T2)`**：单数据集仅能合成单幅镶嵌影像，无法绑定前期基准底图 `T1` 与后期监测底图 `T2` 进行双底图卷帘对比与同步裁切配对输出（`A/ + B/ + label/`）。
2. **一图多标（`1 -> N` 复用）**：同一套高质量县域亚米级去云底图需同时服务于耕地地块分割、道路交通检测、违建变化监测等多个团队，无需重复克隆底图数据集。
3. **跨区多源汇聚（`N -> 1` 联合采样）**：稀有目标检测（船舶/飞机/储罐）及跨季节泛化分割需从多个区域、不同传感器数据集中抽样责任格，按统一 `label_classes` 与统一目标地面分辨率 `target_gsd_m` 合并打包为同一训练集。
4. **四类任务的几何真值、标注交互与模型训练格式截然不同**。

```mermaid
flowchart LR
  DS1["底图数据集 1 (T1 / 区域A)"] --> SRC["cc_sample_project_sources<br/>(支持单时相多采区 & T1↔T2 双时相对)"]
  DS2["底图数据集 2 (T2 / 区域B)"] --> SRC
  SRC --> PROJ["cc_sample_projects<br/>(4 类任务范式 + 全局类别字典 + 统一 target_gsd_m)"]
  PROJ --> SEG["1. 地物分割 (segmentation)<br/>images/ + masks/ + boundaries/ (防粘连三值边界)"]
  PROJ --> DET["2. 目标检测 (detection)<br/>有向旋转框 OBB / 正框 HBB → YOLO-OBB + DOTA + COCO"]
  PROJ --> CD["3. 变化检测 (change_detection)<br/>T1↔T2 双底图卷帘/空格闪现 → A/ + B/ + label/"]
  PROJ --> CLS["4. 场景分类 (classification)<br/>零手绘矢量·格级点选/框选刷类 → ImageFolder + labels.csv"]
```

### 7.2 四类标注任务的专属工作台与原生导出规范

| 任务范式 (`task_type`) | 地图浮动工具栏自适应形态 | 真值存储模型 | 原生导出归档结构 (`GET /api/v1/model/sample-projects/{id}/export.zip`) |
| :--- | :--- | :--- | :--- |
| **`segmentation`**<br>（地物 / 地块分割） | `浏览`、`多边形`、`斜矩形`、`道路线`、`套索`、`修顶点`、`一刀切`、`挖洞`、`复制`、`直角化`、`磁吸` | `cc_dataset_samples` 多边形要素（共边零缝隙拓扑） | `images/{split}/*.png` + `masks/{split}/*.png`（语义类别 `0..254`, 未标缓冲 `255`）+ **`boundaries/{split}/*.png`**（地块边界三值图：`0`=背景, `1`=实例内部, `2`=2px 实例分界线, `255`=忽略） |
| **`detection`**<br>（目标检测 OBB / HBB） | `浏览`、**`旋转框 (OBB，带主方向箭头)`**、**`正框 (HBB)`**、`修顶点`、`复制阵列`、**`困难样本 (Difficult)`** | `cc_dataset_samples` 4 点旋转框/正框 + `properties` (`cangling:box_type`, `cangling:angle_deg`, `cangling:obb_corners`, `cangling:difficult`) | `images/{split}/*.png` + **`labels/{split}/*.txt`（Ultralytics YOLO-OBB 归一化 4 点 + `dataset.yaml`）** + **`labelTxt/{split}/*.txt`（DOTA 像素坐标 + difficult）** + `annotations/instances_{split}.json`（自动剔除窗口截断保留率 `< 25%` 的边缘残框） |
| **`change_detection`**<br>（双时相变化检测） | `浏览`、**`T1↔T2 卷帘`**、**`闪现对比 (Space)`**、`多边形`、`斜矩形`、`套索`、`修顶点`、`一刀切`、`挖洞` | `cc_sample_project_sources` 绑定 `(dataset_id [T1], compare_dataset_id [T2])` + `cc_dataset_samples` 变化图斑 | 标准 **LEVIR-CD / Open-CD** 结构：**`A/{split}/*.png`**（T1 前期切片）+ **`B/{split}/*.png`**（T2 后期切片）+ **`label/{split}/*.png`**（无损变化掩膜）+ `list/{split}.txt` |
| **`classification`**<br>（场景分类） | `浏览`、**`点选赋类`**、**`框选刷类`**、**`擦除标签`**、**`多标签模式`**（隐藏复杂矢量画笔） | 直接写入 `cc_dataset_grid_cells.class_ids INTEGER[]` 并自动置为 `COMPLETED` | 标准 **PyTorch / timm `ImageFolder`** 结构：**`{split}/{class_key}/*.png`** + 根目录 **`labels.csv`**（完整记录单标签与多标签集合） |

### 7.3 样本工程核心 REST API 契约

- `GET /api/v1/model/sample-projects?dataset_id=...&task_type=...`：查询样本工程列表（支持筛选引用了指定底图数据集的样本工程）。
- `POST /api/v1/model/sample-projects`：创建样本工程并批量挂载单时相采区或 `(T1, T2)` 双时相采区对。
- `GET /api/v1/model/sample-projects/{project_code_or_id}`：获取样本工程详情、全部挂载采区（含 T1/T2 数据集元数据与空间范围）及统计摘要。
- `PATCH /api/v1/model/sample-projects/{project_code_or_id}` / `DELETE ...`：修改工程信息、类别字典、`target_gsd_m`、增删采区对或删除工程。
- `PATCH /api/v1/model/datasets/{code_or_id}/grid/cells`（及样本/网格接口全部兼容 `?project_id=...&source_id=...`）：支持在指定样本工程上下文下独立派发责任格、读写样本要素、为场景分类格批量刷入 `class_ids`。
- `GET /api/v1/model/sample-projects/{project_code_or_id}/export.zip?patch_size=512&overlap=64&split=...`：跨工程下全部已完成采区按 `task_type` 与 `target_gsd_m` 统一打包导出对应任务原生格式训练集。

- `GET /api/v1/model/sample-projects/{project_code_or_id}/members`：查询样本工程作业人员与三点权限（`编辑 | 审核 | 导出`，编码 `"100"`～`"111"`）。
- `POST /api/v1/model/sample-projects/{project_code_or_id}/members`：批量添加样本工程作业人员或修改单人三点权限。
- `DELETE /api/v1/model/sample-projects/{project_code_or_id}/members/{username}`：从样本工程移除指定作业人员。
- `POST /api/v1/model/datasets/{code_or_id}/grid/assign`：选择一名或多名作业人员，对当前采区**未分配（`assignee IS NULL`）的责任格**按空间连续与数量均等原则自动平均分配。
- `POST /api/v1/model/datasets/{code_or_id}/samples` / `.../samples/road-buffer` / `PATCH .../samples/{sample_id}` 支持可选布尔字段 **`avoid_overlap`**（分割与变化检测工程默认开启）：入库或改点前由 PostGIS 自动对相交已有图斑执行 `ST_Difference` 拓扑避让并滤除 `< 0.12 m²` 碎屑，确保相邻多边形 100% 共边零重叠。
- `POST /api/v1/model/datasets/{code_or_id}/samples/resolve-overlaps`：按绘制先后顺序（`created_at ASC, sample_id ASC`，先画保留、后画裁边）对当前采区已存在二维面积重叠（`ST_Relate(..., '2********')`）的多边形执行一键拓扑裁齐，并返回修改前快照以支持前端 `Ctrl+Z` 一键撤销。
- `POST /api/v1/model/datasets/{code_or_id}/samples/break`：面向 `Shift + 点击` 多选对象工作流，使用最后选中的多边形（`cutter_sample_id`）对其余已选多边形（`target_sample_ids`）执行 PostGIS `ST_Difference` + `ST_Dump` 切割拆分（贯穿时自动拆散为独立 `Polygon` 子对象），通过 `keep_cutter = false`（`Break` 不保留自己）或 `keep_cutter = true`（`Break All` 保留自己）控制是否保留末选切割对象。
- **重叠多边形绘制/编辑结束自动平面分割（`split_overlaps: true`）**：`POST .../samples`、`POST .../samples/road-buffer` 与 `PATCH .../samples/{sample_id}` 支持 `split_overlaps: true`（分割与变化检测工程未开启单向 `avoid_overlap` 时默认生效）。当新绘或修边后的多边形 $B$ 与已有 `ANNOTATION` 多边形 $A_1, \dots, A_m$ 存在 $\ge 0.12\text{ m}^2$ 二维面积交集时，自动在单事务内拆分为 `A_i \ B`（保留 $A_i$ 原类别）、`rem_B ∩ A_i`（赋予 $B$ 类别）与 `B \ ∪A_i`（赋予 $B$ 类别）各个互不重叠的独立 `Polygon` 子对象，并返回 `replacedSamples` 以支持 `Ctrl+Z` 一步完整撤销。
- `POST /api/v1/model/datasets/{code_or_id}/samples/merge`：将 `Shift + 点击` 多选的 $\ge 2$ 个多边形通过 PostGIS `ST_UnaryUnion` 合并为一个整体多边形（自动消融相邻共边，默认继承末选对象的类别与属性），支持 `Ctrl+Z` 一键撤销。
- `POST /api/v1/model/datasets/{code_or_id}/samples/batch-class`：在多选多个样本对象后点击右侧「样本类型」栏，将所有已选样本统一批量设定为目标样本类型，并返回 `previousClasses` 支持 `Ctrl+Z` 精确恢复各自原类别。
- **按选中责任格按需加载相交样本与编辑门控（`GET .../samples?cell_id=<uuid>`）**：进入样本工程时默认处于**全局责任格总览态**（仅请求 `GET .../grid` 展示责任网格线框，不拉取全量样本，矢量编辑工具置灰锁定）；当用户在地图或左侧任务列表点选某个责任格后，前端按该责任格 `patch_bbox`（`ST_Intersects` 命中 GiST 空间索引）**仅拉取并渲染与所选责任格相交的样本对象**，并校验该责任格归属与审核状态（未分配/指派给本人且非 `APPROVED` 时解锁编辑工具，指派他人或已 `APPROVED` 时只读预览；`一键去重叠` 同样自动限定在该责任格相交范围内）。


---

## 9. 责任格交互式 AI 自动提取架构（`POST .../grid/cells/{cell_id}/ai-extract`）

为提升作业员在单个责任格（`cc_dataset_grid_cells`）内的几何勾绘效率，同时严格恪守 `AGENTS.md` §1 **编目底座与特定 AI 推理运行时解耦**的原则，采用「编目中心标准供数与拓扑入库 + 可插拔外部 GPU 推理微服务 + 内置纯 Rust 多光谱/双时相兜底提取」的双层架构：

```mermaid
flowchart LR
  UI["样本浮动工具栏 AI 按钮"] -->|"POST .../grid/cells/{cell_id}/ai-extract"| CAT["cangling-catalog (Rust)"]
  CAT -->|"1. 渲染 core_bbox 去云镶嵌切片 (T1 / T2)"| TILE["catalog-tile 内存窗口引擎"]
  CAT -->|"2a. 优先调用 CATALOG_AI_EXTRACT_URL"| GPU["外部 GPU AI 微服务 (SAM 2.1 / FTW v3.1 / YOLO11-OBB / 双时相 CVA)"]
  CAT -->|"2b. 未配置或离线时自动降级"| RUST["内置纯 Rust 多光谱/双时相矢量提取器"]
  GPU -->|"返回 EPSG:4326 GeoJSON 图斑"| CAT
  RUST -->|"返回 EPSG:4326 GeoJSON 图斑"| CAT
  CAT -->|"3. PostGIS ST_MakeValid + 避让已有图斑 + 椭球面积入库"| PG[("PostGIS cc_dataset_samples")]
  CAT -->|"4. 返回新增样本列表 (支持 Ctrl+Z 整批一键撤销)"| UI
```

### 9.1 四大任务范式适配矩阵

| 样本工程范式 (`task_type`) | 外部 GPU 深度学习侧车 (`ai_extract_service.py`) | 内置纯 Rust 兜底提取器 (`catalog-tile`) | 产出几何与属性 |
| :--- | :--- | :--- | :--- |
| **`segmentation`**（地物分割） | 耕地类优选 `FTW v3.1`（4 波段 R+G+B+NIR）；通用地物采用 `SAM 2.1 Base` 零样本实例分割 | 类别语义自适应多光谱指数（NDVI / NDWI / 建筑亮度）+ 形态学连通域轮廓矢量化 | 互不重叠 `Polygon`，赋当前选中类别 ID |
| **`detection`**（目标检测） | `YOLO11m-OBB`（DOTA-v1.0 15 类旋转框）+ `SAM 2.1` 最小外接旋转矩形 | 高对比度显著目标连通域 + PCA 主轴最小外接旋转四点框 | 旋转矩形 `Polygon` + `properties.obb` |
| **`change_detection`**（变化检测） | 双时相辐射归一化 CVA（$\Delta\text{RGBN} + \Delta\text{NDVI} + \Delta\text{NDWI}$）引导 `SAM 2.1` 边界精化 | 双时相增益/偏置直方图配准差值 + 自适应阈值与形态学开闭滤波矢量化 | 变化图斑 `Polygon` |
| **`classification`**（场景分类） | 多光谱/视觉特征显著地物占比判别 | 多光谱指数占比判别 | 自动更新责任格 `class_ids` |

### 9.2 拓扑安全与可逆性约束

1. **严格空間边界与无重叠入库**：所有 AI 提取几何统一裁剪至当前责任格 `core_bbox`（`EPSG:4326`），默认采用 `replace_existing = false`（通过 PostGIS `ST_Difference` 自动避让该责任格内人工已绘样本，绝不覆盖人工成果；亦可选 `replace_existing = true` 清空本格后重提）。
2. **一步 `Ctrl+Z` 整批可逆**：接口返回本次新增的全部 `sample_id` 列表，前端将其作为单条批量新增记录压入 `dsSampleUndoStack`，按一次 `Ctrl+Z` 即可整批撤回。

### 9.3 纯前端离屏瓦片 Canvas「魔术棒」相邻同色像素提取与 60FPS 容差实时预览

针对坑塘水面、均一农田地块、大棚屋顶及双时相显著变化斑块等局部色彩一致的地物，在样本浮动工具栏绘制组提供 **纯前端魔术棒（Magic Wand，快捷键 `W`）** 即点即提工具：

1. **离屏同源瓦片 Canvas 缓存（零矢量线框污染、零服务端 GDAL 重采样开销）**：
   - 前端按当前选中责任格的空间范围（`core_bbox` / `patch_bbox`）计算最佳 Web Mercator（`EPSG:3857`）瓦片层级 `z`，直接拉取浏览器 HTTP 缓存中的同源影像瓦片 `/tiles/dataset/{code}/{z}/{x}/{y}.webp`（完整携带当前波段、拉伸、去云参数，并在双时相变化检测卷帘/闪现模式下自动识别点击屏幕位置可见的 `T1` 或 `T2` 图层）；
   - 在内存离屏 `<canvas>` 拼绘并预计算 `3×3` 平滑 `Float32Array` 光谱场与有效掩膜，同一责任格内连续多次点选或拖拽调容差全程 `0` 网络请求。
2. **双准则 `TypedArray` 区域生长 + 实时拖拽容差预览**：
   - 以点击像素 `3×3` 邻域均值作为鲁棒种子光谱 $(R_0, G_0, B_0)$，同时约束全局种子感知色差 $d(p, p_0) \le \tau$ 与相邻像素梯度步长 $d(p, q) \le \max(6.5, 0.75\tau)$（容差 $\tau \in [2, 100]$），自动填补内部微小噪点孔洞、执行形态学闭运算并追踪逆时针 `EPSG:4326` 简化边界（单次计算 `2~5 ms`）；
   - 支持**单击即提**，亦支持**按住左键左右拖拽实时增减容差并在地图 60FPS 预览提取轮廓**（以及 HUD 容差框 / `Alt + 滚轮` 微调），松手后直接复用 `POST /api/v1/model/datasets/{code}/samples` 入库，天然衔接 PostGIS 防重叠单向裁边、重叠自动平面分割、椭球面积计算与 `Ctrl+Z` 撤销。

### 9.4 交互式「拉框选择」批量对象框选工具（`box-select`）

配合责任格 AI 自动提取与魔术棒快速生成大量图斑后的批量整理需求，在样本浮动工具栏「浏览与点选」旁提供 **拉框选择（Marquee Box-Select，快捷键 `X`）** 工具：

1. **精确几何相交 / 全包含判定**：在前端直接对当前责任格已加载样本（`Polygon` / `MultiPolygon` / `Point`）执行二维精确框选几何测试（顶点落入框内、框角点落入多边形内或任意多边形边与矩形四边精确线段相交），消除外接包络框（AABB）斜向空白区误选；按住 `Alt` 拉框切换为**严格全包含**模式。
2. **组合选择与批量操作联动**：支持单击点选/清空、`Shift + 拉框`（或 `Shift + 单击`）在既有选中集上追加选择；框选完成后无缝激活工具栏**批量删除（`Delete`）**、**右侧样本类型栏一键统一改类**、**多选合并（`G`）**与 **Break 切割（`B / Shift+B`）**。
