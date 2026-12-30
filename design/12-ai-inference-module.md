# 12 — 独立一级模块「AI 解译」架构与交互设计

> 状态：设计评审中（2026-12-30）
> 关联文档：[07-ui-design-guidelines.md](./07-ui-design-guidelines.md)、[09-native-gsd-sliding-window-inference.md](./09-native-gsd-sliding-window-inference.md)、[10-postgis-inference-features.md](./10-postgis-inference-features.md)

---

## 1. 产品定位与业务闭环

将「AI 解译」从「数据集」子 Tab 升级为**顶栏独立一级模块**，打通平台完整遥感 AI 生产流水线：

```
数据入库 → 影像检索 → 数据集 → 样本工程 → 模型训练 → 【AI 解译】 → 成果导出 / 回流微调
```

- **用户维度隔离**：与「模型训练」一致，未登录时顶栏 Tab 可见，点击触发登录并自动跳转；登录后仅展示当前用户创建的解译项目（管理员可查看全部），每个用户独立管理自己的解译项目与成果。
- **项目化多次解译**：一个「解译项目」绑定主影像数据集（T1，可选配对 T2 跨季数据集）、默认 AI 模型及空间范围；项目内可发起多次解译（`Run #1 / #2 / #3 ...`，自由切换不同模型、阈值、滑窗尺寸、AOI 范围），历次结果独立保留、可同屏叠加对比与单独删除。
- **所见即所得的预览与在线修编**：依托三维地球与 PostGIS `cc_inference_features` 空间主库，支持视口流式预览、卷帘核验、单图斑改类/删误检/补画漏检/顶点微调，以及 `.gpkg` / `.fgb` / `.geojson` 一键导出。

---

## 2. 数据建模与数据库演进（迁移 `0037_inference_projects.sql`）

严格遵循 `cc_` 命名规范，**零冗余复用**现有 `cc_ai_inference_jobs`、`cc_dataset_assets` 与 `cc_inference_features`：

### 2.1 新建主表：`cc_inference_projects`

| 列名 | 类型 | 说明 |
| --- | --- | --- |
| `project_id` | `UUID PRIMARY KEY DEFAULT gen_random_uuid()` | 解译项目主键 |
| `code` | `TEXT NOT NULL UNIQUE` | 唯一项目编码（留空自动生成） |
| `name` | `TEXT NOT NULL` | 解译项目名称（如「商河县 2024 耕地双时相提取」） |
| `description` | `TEXT` | 项目备注说明 |
| `dataset_id` | `UUID NOT NULL` | 关联主时相（T1）影像数据集（FK `cc_model_datasets`） |
| `compare_dataset_id` | `UUID` | 可选：关联第二时相（T2）影像数据集（FTW 双时相 / 变化检测） |
| `default_model_id` | `UUID` | 默认选用的已发布 AI 模型（FK `cc_ai_models`） |
| `aoi_mode` | `TEXT NOT NULL DEFAULT 'full_dataset'` | 默认范围：`viewport` / `custom_bbox` / `full_dataset` |
| `aoi_bbox` | `DOUBLE PRECISION[]` | 可选默认空间外接框 `[w, s, e, n]`（EPSG:4326） |
| `created_by` | `TEXT NOT NULL` | 所属用户（用于按账号严格隔离） |
| `created_at` / `updated_at` | `TIMESTAMPTZ` | UTC 审计时间 |

索引：`idx_cc_inf_proj_owner (created_by, updated_at DESC)`、`idx_cc_inf_proj_dataset (dataset_id)`。

### 2.2 扩展关联表

- **`cc_ai_inference_jobs`**：新增 `project_id UUID REFERENCES cc_inference_projects(project_id) ON DELETE CASCADE`、`run_number INTEGER NOT NULL DEFAULT 1`、`run_title TEXT`，新增索引 `idx_cc_inf_job_project (project_id, created_at DESC)`。
- **`cc_dataset_assets`**：新增 `inference_project_id UUID REFERENCES cc_inference_projects(project_id) ON DELETE SET NULL`，使项目内每次解译产出的成果既归属该项目，又天然继承 PostGIS `cc_inference_features` 视口抽稀、MVT 与导出能力。

---

## 3. 后端 REST API 契约

| 接口 | 方法 | 说明 |
| --- | --- | --- |
| `/api/v1/inference/projects` | `GET` | 列出当前用户的解译项目（支持分页与关键字检索，附带最新解译次数、图斑总数与运行状态） |
| `/api/v1/inference/projects` | `POST` | 创建解译项目（绑定 T1 数据集、可选 T2 数据集、默认模型） |
| `/api/v1/inference/projects/{id}` | `GET / PATCH / DELETE` | 查看项目详情（含全部历史解译记录与成果列表）/ 编辑项目 / 删除项目 |
| `/api/v1/inference/projects/{id}/runs` | `POST` | 在该项目下发起一次新解译（复用 `cc_ai_inference_jobs` 异步队列与 WebSocket `dataset.ai_inference_updated` 推送） |
| `/api/v1/model/datasets/{code}/assets/{aid}/features` | `GET / POST` | 视口流式拉取图斑（已有）+ **新增 `POST` 手绘补画漏检多边形写入 PostGIS** |
| `/api/v1/model/datasets/{code}/assets/{aid}/features/{fid}` | `PATCH / DELETE` | 单图斑在线修改类别/顶点几何、删除误检（已有） |
| `/api/v1/model/datasets/{code}/assets/{aid}/export` | `GET` | 导出最新修编版 `.gpkg` / `.fgb` / `.geojson`（已有） |

---

## 4. 前端三维地球联动工作台设计

严格遵守 `design/07-ui-design-guidelines.md`（Primer 双主题、直角几何、确定性 `z-index`、同高控件）：

1. **顶栏新增一级 Tab「AI 解译」**（`data-tab="inference"`），位于「模型训练」右侧。
2. **三维地球舞台 + 左上角解译项目浮卡**：
   - 未打开项目时，左侧展示紧凑「解译项目列表 / 新建解译项目」入口（或打开项目选择器）；
   - 打开某个解译项目后，三维地球自动加载其绑定的 **T1 影像底图**（如有 T2 可一键切换 T1/T2 或开启卷帘对比），左上浮卡包含：
     - **项目头**：项目标题、绑定 T1（+T2）数据集信息、**「+ 发起解译」** 主按钮、编辑/切换/删除项目按钮；
     - **「解译记录」Tab**：按 `#1 / #2 / #3` 展示本项目每次解译（实时进度条 + 停止按钮、模型名、参数、图斑数、面积、时间），每条支持：
       - **👁 叠加预览**（PostGIS 视口流式加载，支持多条成果同屏开关对比）；
       - **✏️ 进入编辑**（锁定当前成果进入在线修编模式）；
       - **🎯 定位**、**GPKG / GeoJSON 导出**、**🗑 删除**；
     - **「在线修编」浮动工具栏**（进入某次解译成果编辑模式后显示在地图上方，复用样本标注的成熟交互）：
       - **点选修编**：点击任意图斑高亮轮廓，底部操作条支持**改类**、**删除误检（`X` 键）**、**顶点编辑（`E` 键）**；
       - **补画漏检**：多边形绘制工具，闭合后直接 `POST .../features` 写入 PostGIS；
       - **框选批量删除**：拉框批量清除成片误检图斑；
       - **卷帘核验**：一键开启 T1 原图 vs 解译结果卷帘对比。
3. **数据集「解译」Tab 兼容**：保留原数据集「解译」Tab 以便快速查看该数据集关联的成果，同时提供一键跳转到「AI 解译」模块。

---

## 5. 分期实施计划

- **Phase 1（数据层 + 后端 API）**：迁移 `0037_inference_projects.sql`、`cc_inference_projects` CRUD、项目内发起解译（自动递增 `run_number`）、新增 `POST .../features`（补画漏检）与批量删除接口。
- **Phase 2（一级模块 UI + 预览与编辑闭环）**：顶栏「AI 解译」Tab、项目新建/切换/编辑弹窗、项目浮卡（解译记录列表 + 实时 WS 进度 + 多成果叠加对比 + GPKG/GeoJSON 导出）、在线图斑修编工具栏（点选改类/删除/补画多边形/卷帘对比）。
