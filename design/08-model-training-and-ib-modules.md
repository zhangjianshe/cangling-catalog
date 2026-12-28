# 08. 遥感 AI 模型训练中心、样本集授权体系与 `ib-modules` 算力引擎架构设计

本文档定义 `cangling-catalog`（ImageBot 空间数据管理与编目中心）新增 **「样本集（Sample Set）」**、**「模型训练（Model Training）」** 与 **「AI 模型发布与服务注册（Published AI Models）」** 三大能力模块的完整架构规范，以及独立遥感算法与容器算力工程 **`ib-modules`** 的模型选型、目录契约与跨容器通信协议。

---

## 1. 设计目标与全链路数据飞轮

在现有「数据入库 → 影像检索 → 数据集 → 样本工程」的基础上，打通从**交互标注样本固化**到**容器化 GPU 模型训练**再到**新模型发布反哺智能标注与全图解译**的闭环：

```mermaid
flowchart LR
    DS["数据集<br/>(cc_model_datasets)"] --> SP["样本工程<br/>(cc_sample_projects)"]
    SP -->|"固化切片至服务器共享目录"| SS["样本集 Sample Set<br/>(cc_sample_sets + 授权控制)"]
    SS -->|"经授权被模型项目引用"| TP["模型训练项目<br/>(cc_training_projects / runs)"]
    TP <-->|"出向租约 + 共享卷读写"| IB["独立训练/推理解译容器<br/>(ib-modules Docker)"]
    TP -->|"挑选最优实验一键发布"| AM["已发布 AI 模型库<br/>(cc_ai_models)"]
    AM -->|"1. 样本工具栏 ✨AI 一键提取"| SP
    AM -->|"2. 数据集全图批量解译"| DS
```

核心解耦原则（遵循 `AGENTS.md` 第 1 节系统边界准则）：
- **`cangling-catalog`（Rust 控制面与空间数据面）**：负责样本集切片生成与共享目录落盘、样本集细粒度授权校验、模型训练项目与实验记录管理、训练任务队列与租约调度、实时训练曲线展示、以及已发布 AI 模型注册表管理；**不在 Rust 主进程内耦合任何 Python / CUDA 深度学习运行时**。
- **`ib-modules`（Python + PyTorch + CUDA/GDAL 算力面）**：独立代码仓库（`/zjs/satway/dev/ib-modules`）与独立容器镜像（`harbor.cangling.cn:22002/cangling/ib-modules`），汇总遥感主流模型架构，统一提供**独立容器化模型训练（`worker` / `train`）**、**整集大图滑动窗口解译（`infer`）**与**低延迟责任格交互提取服务（`serve`）**。

---

## 2. 遥感影像主流 AI 模型分类与 `ib-modules` 选型矩阵

遥感卫星与航拍影像具有**俯视任意朝向、尺度跨度极大、多光谱/SAR 多模态（8-bit 与 16-bit 并存）、地块紧密相邻易粘连、跨期光照物候伪变化显著**等物理特性。

围绕平台四大核心监督任务范式（与 `cc_sample_projects.task_type` 严格 1:1 对齐）及零样本提示基座，`ib-modules` 建立 **4+1 类共 18 款内置主流模型体系**（并支持通过 `model-plugins/` 插件目录与 Worker 心跳动态注册任意新架构）：

| 模型大类 (`task_type`) | 典型遥感业务场景 | 选定模型架构（`arch_id`） | 核心技术优势与输入/输出特征 | 首期优先级 |
| --- | --- | --- | --- | --- |
| **1. 地物语义与地块分割**<br/>`segmentation` | 耕地地块、建筑物、道路水网、林草湿 LULC、光伏/大棚、SAR 水体提取 | ★ **`segformer_b2` / `segformer_b4`** | 分层无位置编码 Transformer，天然适配 `512~1024` 任意尺寸切片，收敛快、显存友好、全局上下文强 | P0（首期内置） |
| | | ★ **`unetpp_convnext_dual`**<br/>（UNet++ + 边界防粘连双头） | 同时监督 `masks/`（语义类别）与 `boundaries/`（地块轮廓边缘），有效解决密集农田与房屋图斑粘连；原生支持 **3~12 波段 16-bit** 输入 | P0（首期内置） |
| | | ★ **`upernet_swin_base`** | 多尺度金字塔池化 + Swin Transformer 骨干，复杂城乡混合地物与大范围土地覆被分类精度高 | P0（首期内置） |
| | | `upernet_prithvi_eo2` | 基于 NASA/IBM `Prithvi-EO-2.0` 多光谱遥感基础大模型微调，小样本（数十个责任格）泛化能力极强 | P1（插件扩展） |
| **2. 有向旋转框与目标检测**<br/>`detection` | 飞机、舰船（光学与 SAR）、车辆、储罐、桥梁、风机等任意朝向密集目标 | ★ **`yolo26m_obb` / `yolo26s_obb`** | 新一代无 NMS 端到端有向旋转框（OBB）检测架构（一对一匹配头 + ProgLoss/STAL 小目标标签分配 + MuSGD 优化），彻底消除密集排列舰船/车辆的后处理重叠误删 | P0（内置主力） |
| | | ★ **`yolo26m_hbb`** | 新一代无 NMS 端到端水平正框（HBB）检测器，配合 STAL 小目标感知分配策略，储罐/铁塔/光伏设施召回率与导出兼容性俱佳 | P0（内置主力） |
| | | ★ **`yolo11m_obb` / `yolo11s_obb`** | 经典工业级实时有向旋转框（OBB）检测器，原生读取平台导出的归一化四顶点 `labels/`，单卡 8GB 显存高速微调 | P0（首期内置） |
| | | ★ **`yolo11m_hbb`** | 标准水平外接框（HBB）快速目标检测，兼容无需方向角的常规设施与地物目标 | P0（首期内置） |
| | | ★ **`oriented_rcnn_r50`** | 两阶段高精度旋转检测标杆（Midpoint Offset 有向 RPN），针对高分卫片与 SAR 强杂波背景下的舰船/飞机抗虚警能力强 | P0（首期内置） |
| | | `rtmdet_rotated_m` | 高精度单阶段动态软标签分配旋转检测器，配合 SAHI 滑窗推理适合超大幅面小目标普查 | P1（插件扩展） |
| **3. 双时相变化检测**<br/>`change_detection` | 违建新增巡查、耕地非农化/非粮化、矿山越界开采、森林砍伐、灾害损毁评估 | ★ **`bit_resnet34`**<br/>（Bi-temporal Image Transformer） | 将前后两期（`T1/T2`）特征映射为紧凑语义 Token 建模时空关联，极强抑制季节物候与光照差异引起的伪变化 | P0（首期内置） |
| | | ★ **`changeformer_b2`** | 纯孪生分层 Transformer 编码器 + 多尺度差分解码器，建筑拆建与精细图斑变化边缘锐利 | P0（首期内置） |
| | | ★ **`snunet_cd`** | 孪生密集跳跃连接网络（Siamese NestedUNet），深层保留高频空间细节，细小违建图斑检出率高 | P0（首期内置） |
| **4. 遥感场景分类与筛查**<br/>`classification` | 格网级土地类型初筛、云雪/模糊数据质检、敏感设施网格筛查、多标签检索 | ★ **`convnextv2_tiny` / `base`** | 现代化纯卷积架构，同时支持单标签（CrossEntropy）与多标签（BCEWithLogits）格网分类，小样本不易过拟合 | P0（首期内置） |
| | | ★ **`swinv2_small`** | 窗口自注意力捕捉复杂空间排布纹理（如港区、机场、工业园、光伏阵列的宏观结构识别） | P0（首期内置） |
| | | `remoteclip_vit_b32` | 遥感图文对齐预训练骨干线性探测/微调，支持极少样本快速冷启动 | P1（扩展接入） |
| **5. 零样本与提示基础模型**<br/>`foundation`（推理服务内置） | 样本工程责任格 `✨AI` 一键自动提取、点/框交互辅助标注 | ★ **`sam2.1_b` / `ftw_efnetb3`** | 零样本通用地块/建筑分割与四波段耕地提取，内置于 `ib-modules serve` 模式，与用户新发布的业务模型并列供前端调用 | P0（首期内置） |

---

## 3. 「样本集（Sample Set）」共享存储模型与授权体系

将原「样本工程」的一次性浏览器下载 `.zip` 升级为平台级持久化资产 **「样本集（Sample Set）」**：

### 3.1 服务器共享存储目录布局（`CATALOG_SHARED_AI_DIR`）

`cangling-catalog` 与 `ib-modules` 容器挂载同一服务器共享存储根目录（环境变量 `CATALOG_SHARED_AI_DIR`，默认 `${CATALOG_DATA_DIR}/ai-shared`，生产环境宿主机路径 `/data/cangling-catalog/ai-shared`，容器内统一挂载路径 `/data/ai-shared`）：

```text
/data/ai-shared/
├── pretrained/                                 # 预置离线骨干与基座权重 (ResNet, SegFormer, ConvNeXt, YOLO26, YOLO11, SAM2.1...)
├── model-plugins/                              # 免编译动态扩展插件目录（YAML/JSON 声明式架构 + @register_model Python 自定义网络 + weights/）
│   ├── models.yaml                             # 零代码声明新增 Ultralytics / SMP / timm 变体与推荐超参
│   ├── custom_*.py                             # 使用 @register_model 装饰器注册任意自定义 PyTorch nn.Module 网络
│   └── weights/                                # 插件架构配套的离线预训练权重 (.pt / .pth)
├── sample-sets/                                # 固化样本集目录（训练容器只读挂载 :ro）
│   └── <sample_set_code>_v<version>/
│       ├── sample_set_manifest.json            # 自描述清单：任务类型、类别映射、波段规格、GSD、各 split 数量、SHA-256
│       ├── archive.zip                         # （可选按需生成）供有权限用户浏览器一键下载备份
│       ├── images/{train,val,test}/            # 8-bit PNG 或 16-bit 多波段 GeoTIFF (.tif)
│       ├── masks/{train,val,test}/             # [segmentation] 单通道类别索引掩膜
│       ├── boundaries/{train,val,test}/        # [segmentation] 地块防粘连边界掩膜
│       ├── labels/{train,val,test}/            # [detection] YOLO-OBB / HBB 归一化标签 + dataset.yaml + annotations_coco.json
│       ├── A/ , B/ , label/                    # [change_detection] 前期 T1、后期 T2 与变化掩膜
│       └── {train,val,test}/<class>/ + labels.csv  # [classification] 格网分类切片与多标签表
├── training-runs/                              # 训练过程工作区与产物目录
│   └── <training_project_code>/
│       └── run_<seq>_<short_id>/
│           ├── job_spec.json                   # 训练快照配置（锁定的样本集路径、模型架构、超参数、类别表）
│           ├── train.log                       # 实时标准输出与异常堆栈日志
│           ├── metrics.jsonl                   # 逐 Epoch 结构化指标序列
│           ├── eval_report.json                # 最优权重在 val/test 上的混淆矩阵与逐类精度明细
│           ├── val_previews/                   # 验证集可视化对比拼图 (epoch_005.webp, best_grid.webp)
│           └── checkpoints/
│               ├── best.pt                     # 验证集主指标最优权重
│               ├── last.pt                     # 最新轮次断点续训权重
│               └── model.onnx                  # （可选导出）标准化跨语言推理图
└── published-models/                           # 已发布正式 AI 模型仓库（不可变版本化目录）
    └── <model_code>_<version>/
        ├── model_manifest.json                 # 模型卡片：架构、输入通道/位深、均值方差、类别 ID/名称/色表、推荐 GSD 与阈值
        ├── weights.pt                          # 固化推理权重
        └── model.onnx                          # （可选）ONNX 加速权重
```

### 3.2 样本集生成、引用与细粒度授权规则

1. **从样本工程生成样本集**：
   - 在「样本工程」中拥有「导出/生成样本集」权限（创建者、管理员或 `permission` 第 3 位为 `1` 的成员）可点击 **「生成样本集」**；
   - 支持配置：**样本集名称与版本号**（如 `henan-wheat-2026` `v1`）、**通道与位深模式**（`RGB 8-bit 标准图像` 或 `原生 16-bit 多波段 GeoTIFF`）、**切片尺寸与重叠像素**、以及**共享范围**（`私有需授权` / `公开共享`）；
   - 后台异步执行滑窗裁剪与栅格化落盘至 `/data/ai-shared/sample-sets/<code_vN>/`，生成确定性 `manifest_sha256` 后状态置为 `READY`。
2. **外部已有样本集注册（兼容存量数据）**：
   - 管理员也可将服务器上已放入共享白名单目录的标准格式样本目录直接注册为受管 `Sample Set`。
3. **样本集授权控制（Authorization before Training Reference）**：
   - **谁可以管理授权**：样本集创建者（`created_by`）或系统管理员（`admin`）；
   - **三种可被模型训练项目引用的合法条件（满足其一即可）**：
     1. 当前训练项目操作者即为样本集创建者或系统管理员；
     2. 样本集已设为团队公开（`is_public = TRUE`）；
     3. 样本集在 `cc_sample_set_grants` 表中已显式授权给**该用户（`grantee_username`）**或**该模型训练项目（`grantee_project_id`）**（且未过期）。
   - 未获授权的私有样本集在训练项目绑定接口（`POST /api/v1/training/projects` / `POST /api/v1/training/runs`）中一律返回 `403 Forbidden`，防止未授权跨项目读取敏感样本路径。

---

## 4. 数据库建模设计（严格遵守 `cc_` 命名规范）

所有新增持久化对象均在版本化迁移脚本 `migrations/0034_model_training_and_sample_sets.sql` 中创建，表名统一 `cc_` 前缀，索引统一 `idx_cc_` 前缀，约束统一 `cc_` 前缀：

### 4.1 `cc_sample_sets`（训练样本集主表）
- `sample_set_id UUID PRIMARY KEY`
- `code VARCHAR(96) NOT NULL` + `version INTEGER NOT NULL DEFAULT 1`（唯一约束 `cc_sample_sets_code_ver_uniq (code, version)`）
- `name VARCHAR(200) NOT NULL`、`description TEXT`
- `source_project_id UUID REFERENCES cc_sample_projects(project_id) ON DELETE SET NULL`
- `task_type VARCHAR(32) NOT NULL`（`segmentation` | `detection` | `change_detection` | `classification`）
- `channel_mode VARCHAR(32) NOT NULL DEFAULT 'rgb_8bit'`（`rgb_8bit` | `multiband_16bit`）
- `band_count INTEGER NOT NULL DEFAULT 3`、`band_names JSONB NOT NULL DEFAULT '["R","G","B"]'`
- `patch_size INTEGER NOT NULL DEFAULT 512`、`overlap INTEGER NOT NULL DEFAULT 64`、`target_gsd_m DOUBLE PRECISION`
- `label_classes JSONB NOT NULL DEFAULT '[]'`
- `split_counts JSONB NOT NULL DEFAULT '{}'`（如 `{"train": 420, "val": 96, "test": 48, "total": 564}`）
- `class_stats JSONB NOT NULL DEFAULT '{}'`
- `storage_path TEXT NOT NULL`（相对于 `CATALOG_SHARED_AI_DIR` 的规范化子路径，禁止 `..` 路径穿越）
- `archive_zip_path TEXT`、`total_size_bytes BIGINT NOT NULL DEFAULT 0`、`manifest_sha256 VARCHAR(64)`
- `status VARCHAR(24) NOT NULL DEFAULT 'GENERATING'`（`GENERATING` | `READY` | `FAILED`）、`error_message TEXT`
- `is_public BOOLEAN NOT NULL DEFAULT FALSE`
- `created_by VARCHAR(100) NOT NULL`、`created_at TIMESTAMPTZ`、`updated_at TIMESTAMPTZ`

### 4.2 `cc_sample_set_grants`（样本集引用授权表）
- `grant_id UUID PRIMARY KEY`
- `sample_set_id UUID NOT NULL REFERENCES cc_sample_sets(sample_set_id) ON DELETE CASCADE`
- `grant_type VARCHAR(24) NOT NULL`（`USER` | `TRAINING_PROJECT`）
- `grantee_username VARCHAR(64) REFERENCES cc_admin_users(username) ON DELETE CASCADE`
- `grantee_project_id UUID`（外键指向 `cc_training_projects(training_project_id) ON DELETE CASCADE`）
- `can_download BOOLEAN NOT NULL DEFAULT FALSE`（是否同时允许下载原始样本包，或仅允许在容器内训练引用）
- `granted_by VARCHAR(64) NOT NULL`、`expires_at TIMESTAMPTZ`、`created_at TIMESTAMPTZ`

### 4.3 `cc_training_projects`（模型训练项目主表）
- `training_project_id UUID PRIMARY KEY`
- `code VARCHAR(96) NOT NULL UNIQUE`、`name VARCHAR(200) NOT NULL`、`description TEXT`
- `task_type VARCHAR(32) NOT NULL`（创建后固定，约束仅能绑定同 `task_type` 的样本集与模型架构）
- `sample_set_id UUID REFERENCES cc_sample_sets(sample_set_id) ON DELETE SET NULL`（项目当前绑定的主训练样本集）
- `default_arch_id VARCHAR(64) NOT NULL`（如 `segformer_b2`、`yolo11m_obb`、`bit_resnet34`、`convnextv2_tiny`）
- `default_hyperparams JSONB NOT NULL DEFAULT '{}'`
- `best_run_id UUID`、`best_metric_name VARCHAR(32)`、`best_metric_value DOUBLE PRECISION`
- `is_public BOOLEAN NOT NULL DEFAULT FALSE`
- `created_by VARCHAR(100) NOT NULL`、`created_at TIMESTAMPTZ`、`updated_at TIMESTAMPTZ`

### 4.4 `cc_training_project_members`（模型训练项目协作者表）
- 复合主键 `(training_project_id, username)`，`permission VARCHAR(16)`（`10` 只读查看实验曲线，`01` 发起/停止训练与发布模型）。

### 4.5 `cc_training_runs`（训练实验与容器任务表）
- `run_id UUID PRIMARY KEY`、`training_project_id UUID NOT NULL REFERENCES cc_training_projects(...) ON DELETE CASCADE`
- `run_number INTEGER NOT NULL`（项目内递增序号 `#1, #2, #3...`）
- `sample_set_id UUID NOT NULL REFERENCES cc_sample_sets(...)`、`sample_set_sha256 VARCHAR(64)`
- `arch_id VARCHAR(64) NOT NULL`、`pretrained_backbone VARCHAR(128)`
- `hyperparams JSONB NOT NULL`（`epochs`, `batch_size`, `lr`, `optimizer`, `scheduler`, `amp`, `img_size`, `augment_preset`, `loss_weights` 等）
- `status VARCHAR(24) NOT NULL DEFAULT 'QUEUED'`（`QUEUED` | `RUNNING` | `STOPPING` | `STOPPED` | `COMPLETED` | `FAILED`）
- `worker_id VARCHAR(120)`、`gpu_info TEXT`、`lease_expires_at TIMESTAMPTZ`
- `current_epoch INTEGER NOT NULL DEFAULT 0`、`total_epochs INTEGER NOT NULL DEFAULT 50`、`progress_pct DOUBLE PRECISION NOT NULL DEFAULT 0`
- `primary_metric_name VARCHAR(32)`（分割 `mIoU`、检测 `mAP50`、变化检测 `F1_change`、分类 `Top1_Acc`）
- `best_metric_value DOUBLE PRECISION`、`best_epoch INTEGER`、`latest_train_loss DOUBLE PRECISION`、`latest_val_loss DOUBLE PRECISION`
- `metrics_history JSONB NOT NULL DEFAULT '[]'`（逐 Epoch 曲线点数组）
- `eval_report JSONB`（逐类别指标与混淆矩阵）、`preview_images JSONB NOT NULL DEFAULT '[]'`
- `work_dir TEXT`、`best_checkpoint_path TEXT`、`onnx_path TEXT`、`error_message TEXT`
- `created_by VARCHAR(100) NOT NULL`、`started_at TIMESTAMPTZ`、`finished_at TIMESTAMPTZ`、`created_at TIMESTAMPTZ`

### 4.6 `cc_ai_models`（已发布 AI 模型注册表）
- `model_id UUID PRIMARY KEY`
- `code VARCHAR(96) NOT NULL`、`version VARCHAR(32) NOT NULL DEFAULT 'v1.0'`（唯一约束 `cc_ai_models_code_ver_uniq`）
- `name VARCHAR(200) NOT NULL`、`description TEXT`
- `source_kind VARCHAR(24) NOT NULL DEFAULT 'TRAINED'`（`BUILTIN` 内置基座模型 | `TRAINED` 训练项目发布 | `IMPORTED` 外部导入）
- `task_type VARCHAR(32) NOT NULL`、`arch_id VARCHAR(64) NOT NULL`
- `training_project_id UUID REFERENCES cc_training_projects(...) ON DELETE SET NULL`
- `training_run_id UUID REFERENCES cc_training_runs(...) ON DELETE SET NULL`
- `sample_set_id UUID REFERENCES cc_sample_sets(...) ON DELETE SET NULL`
- `input_spec JSONB NOT NULL`（`channel_mode`, `band_count`, `patch_size`, `recommend_gsd_m`, `normalize_mean`, `normalize_std`, `default_threshold`）
- `label_classes JSONB NOT NULL DEFAULT '[]'`
- `metrics_summary JSONB NOT NULL DEFAULT '{}'`
- `weights_path TEXT NOT NULL`、`onnx_path TEXT`、`weights_sha256 VARCHAR(64)`
- `status VARCHAR(24) NOT NULL DEFAULT 'ACTIVE'`（`ACTIVE` | `ARCHIVED`）、`is_public BOOLEAN NOT NULL DEFAULT TRUE`
- `published_by VARCHAR(100) NOT NULL`、`published_at TIMESTAMPTZ NOT NULL DEFAULT NOW()`

### 4.7 `cc_training_architectures`（动态训练网络架构注册表，迁移 `0035`）
- `arch_id VARCHAR(96) PRIMARY KEY`（约束 `cc_training_architectures_pkey`）
- `name VARCHAR(200) NOT NULL`、`family VARCHAR(120) NOT NULL`
- `task_type VARCHAR(32) NOT NULL`（约束 `cc_training_architectures_task_chk`：`segmentation` | `detection` | `change_detection` | `classification`）
- `primary_metric VARCHAR(32) NOT NULL`、`engine_kind VARCHAR(32) NOT NULL DEFAULT 'pytorch'`
- `source_kind VARCHAR(24) NOT NULL DEFAULT 'WORKER'`（约束 `cc_training_architectures_source_chk`：`BUILTIN` | `WORKER` | `PLUGIN`）
- `supports_multiband_16bit BOOLEAN`、`supports_obb BOOLEAN`
- `recommended_patch_size INTEGER`、`recommended_batch_size INTEGER`、`recommended_epochs INTEGER`、`recommended_lr DOUBLE PRECISION`、`min_vram_gb DOUBLE PRECISION`
- `summary TEXT`、`tags JSONB`、`extra_meta JSONB`、`registered_by_worker VARCHAR(128)`、`enabled BOOLEAN`、`sort_order INTEGER`、`last_seen_at TIMESTAMPTZ`

---

## 5. `cangling-catalog` 与独立训练容器通信协议及插件扩展机制

为兼顾**单机 Docker Compose 部署**、**多机独立 GPU 服务器扩展**以及**企业防火墙零入向端口暴露安全性**，采用与 `cangling-data-worker` 一致的 **「出向 HTTP 租约控制面 + 共享卷零拷贝数据面（支持流式 HTTP 远端回退）+ 可选 MQTT 实时广播」** 协议：

```mermaid
sequenceDiagram
    participant UI as WebUI (模型训练 Tab)
    participant Cat as cangling-catalog (:7605)
    participant Vol as 服务器共享目录 (/data/ai-shared)
    participant Wk as ib-modules 训练容器 (Worker)

    UI->>Cat: 1. 创建训练实验 (选择已授权样本集 + SegFormer/YOLO11 + 超参)
    Cat->>Cat: 校验样本集授权 & 写入 cc_training_runs (QUEUED)
    Wk->>Cat: 2. POST /api/v1/training/workers/claim (携带 Worker Token & GPU 显存信息)
    Cat-->>Wk: 签发 Run 租约 (job_spec + sample_set 共享路径 + run_lease_token)
    Wk->>Wk: 3. 启动隔离训练子进程 (PyTorch AMP / CUDA)
    Wk->>Vol: 直接零拷贝读取 /data/ai-shared/sample-sets/<code_vN>/
    loop 每个 Step / Epoch
        Wk->>Vol: 写入最佳权重 best.pt、train.log 与 val_previews/
        Wk->>Cat: 4. POST /api/v1/training/runs/{run_id}/events (Epoch Loss/mIoU/显存/日志增量)
        Cat-->>Wk: 返回控制指令 { "command": "CONTINUE" | "STOP" }
        UI->>Cat: 实时刷新 Loss/mIoU 双曲线、验证集预测对比图与终端日志
    end
    Wk->>Cat: 5. POST /api/v1/training/runs/{run_id}/complete (最优指标 + 逐类评估报告 + 权重 SHA256)
    UI->>Cat: 6. 点击「发布为 AI 模型」 -> 固化至 /data/ai-shared/published-models/ 并注册 cc_ai_models
```

关键工程保障：
1. **子进程显存彻底回收与安全急停**：`ib-modules` Worker 守护进程本身不占用 CUDA 上下文，每次认领训练任务时以独立 Python 子进程启动 `trainer`；当用户在前端点击「停止训练」后，下一次心跳（`<= 2s`）返回 `"STOP"`，守护进程向训练子进程发送 `SIGTERM` 保存当前最佳权重并退出，CUDA 显存 100% 干净释放，绝不泄漏。
2. **租约超时自愈**：若训练容器宿主机意外断电，`lease_expires_at`（如 90 秒无心跳）到期后 `cangling-catalog` 自动将该 Run 标记为异常中断（支持基于 `last.pt` 一键断点续训）。
3. **跨机无共享目录透明兜底**：若独立 GPU 服务器未挂载 NFS 共享盘，`ib-modules` 检测到本地不存在 `/data/ai-shared/sample-sets/<path>` 时，自动使用 `run_lease_token` 从 `cangling-catalog` 流式拉取样本集归档并在训练结束后回传 `best.pt`，同一镜像无需修改任何代码即可跨机横向扩容。
4. **动态模型架构注册 + `model-plugins/` 插件目录热扫描 + 按能力匹配认领**：
   - **免重编译插件目录（`${CATALOG_SHARED_AI_DIR}/model-plugins/`）**：同时支持两类插件扩展：
     1. **零代码声明式扩展（`models.yaml` / `models.json` / `*.arch.yaml`）**：直接声明新的 `Ultralytics`（如 `YOLO26l-OBB`、自定义 YAML 结构与 `.pt` 预训练权重）、`SMP`（任意 `Unet/UPerNet/Segformer` + 编码器组合）或 `timm` 分类骨干；
     2. **自定义 PyTorch 网络插件（`*.py` + `@register_model` 装饰器）**：放入任意自定义 `nn.Module` 构建函数，无需重打 Docker 镜像即可同时接入 `train-run` 训练子进程与 `:7609` `serve` 热加载推理引擎。
   - **Worker 心跳自动上报与持久化**：`ib-modules` 在心跳与认领请求（`POST /api/v1/training/workers/{heartbeat,claim}`）中自动扫描 `model-plugins/` 并携带完整的 `architecture_specs` 与 `supported_archs`，`cangling-catalog` 幂等 Upsert 至 `cc_training_architectures` 并与共享目录插件清单合并返回给前端，无需重新编译 Rust 服务端即可在「更换网络模型」与「发起新训练」面板中立即可选。
   - **按 `supported_archs` 精准匹配认领**：`claim_next_queued_training_run` 仅允许算力节点认领其 `supported_archs` 包含目标 `r.arch_id` 的排队任务，杜绝多节点异构部署时旧版容器误领新版 `yolo26*` 或私有插件任务。
5. **全平台统一 WebSocket 实时事件推送总线（`GET /api/v1/ws/events`）**：
   - 服务端内置基于 `tokio::sync::broadcast` 的多租户权限感知实时事件中枢（`RealtimeEventHub`），前端单页应用建立一条持久 WebSocket 长连接（含指数退避自动重连、登录/退出身份热切换与 `25s` 保活心跳）；
   - **实时推送主题（Topics）**：
     - `training.worker_status`：`ib-modules` 算力节点上线（`OFFLINE -> ONLINE` 零延迟推送）、认领/释放任务、显存变化及后台巡检检测到心跳超时下线（`ONLINE -> OFFLINE`）时即时推送到在线用户界面；
     - `training.architectures_updated`：Worker 上报新插件模型或共享目录 `model-plugins/` 文件变更时实时推送；
     - `training.run_updated`：实验入队、被认领、逐 Epoch 损失/精度/预览图/日志回传、平滑急停与完成状态按项目归属权限精准推送；
     - `training.sample_set_updated` / `training.ai_model_updated` / `dataset.ai_inference_completed` / `ingest.pipeline_updated`：跨样本集生成、模型发布与数据入库流水线的统一实时状态同步，彻底替代高频盲轮询。

---

## 6. 前端「模型训练」主 Tab 界面与交互规范

严格遵循 [`design/07-ui-design-guidelines.md`](./07-ui-design-guidelines.md) 视觉体系（Primer 深/浅双主题、全局 `border-radius: 0` 直角几何、`1px solid var(--line)` 统一分割线、`26px / 30px` 等高控件、带搜索的选择对话框）：

1. **顶栏主导航扩展**：
   - 顶栏一级 Tab 顺序：**`数据入库` | `影像检索` | `数据集` | `样本工程` | `模型训练` | `卫星轨道`**。
2. **样本工程联动改造**：
   - 原样本工程中的「导出训练包」升级为 **「生成样本集」**（落盘服务器共享目录并自动纳入样本集列表，同时保留生成后一键下载 `.zip` 的便捷按钮）。
3. **「模型训练」双栏全屏工作台**：
   - **左栏（`412px`）**：
     - 顶部子导航切换：**`模型项目` | `样本集库` | `已发布模型`**；
     - 「模型项目」视图：按四大任务类型过滤筛选、关键词搜索、「+ 新建项目」按钮、项目卡片列表（展示任务标签、关联样本集、最佳精度指标与运行状态呼吸灯）；
     - 「样本集库」视图：查看所有公开与本人可用样本集、存储路径、切片数量，样本集所有者可点击「授权管理」向其他用户或训练项目授予/撤销引用权限；
     - 「已发布模型」视图：管理内置与训练发布的全部 AI 模型（启用/归档、查看关联训练溯源与精度报告）；
     - 左栏底部固定展示 **GPU 算力节点状态栏**（在线 `ib-modules` 容器数、GPU 型号与实时显存条）。
   - **右栏（模型项目详情与实验中心）**：
     - 头部：项目名称、任务分类、当前绑定样本集（点击弹出带搜索的「选择已授权样本集」对话框）、历史最高精度卡片，以及「启动新训练」「停止训练」「发布为 AI 模型」主操作按钮；
     - 主体四页签：**`实时训练与曲线`**（实验轮次列表 + Canvas 实时 Loss/精度双折线图 + 验证集 `原图 / 真值 / 预测` 对比画廊 + 实时日志终端）、**`逐类精度评估`**（Per-Class IoU/AP/F1 表格与混淆矩阵）、**`模型与超参配置`**（从该任务分类下的候选模型中选择架构并配置超参模板）、**`已发布版本`**。

---

## 7. 分阶段实施路线（Implementation Phases）

- **Stage 1：数据库 Schema 与样本集（Sample Set）固化及授权后端 + 前端改造**
  - 新增迁移 `0034_model_training_and_sample_sets.sql`（`cc_sample_sets`、`cc_sample_set_grants`、`cc_training_projects`、`cc_training_project_members`、`cc_training_runs`、`cc_ai_models`）；
  - 实现样本工程异步/同步生成共享目录样本集（支持 `RGB 8-bit` 与 `16-bit 多波段 GeoTIFF`）及样本集授权管理 REST API。
- **Stage 2：新建独立仓库 `/zjs/satway/dev/ib-modules` 与统一 Docker 镜像**
  - 初始化 `ib-modules` Python 工程与 `Dockerfile`（CUDA + GDAL/Rasterio + PyTorch）；
  - 实现四大分类首期主力模型（分割：`SegFormer` / `UNet++-Boundary` / `UPerNet-Swin`；检测：`YOLO11-OBB` / `YOLO11-HBB` / `Oriented-RCNN`；变化检测：`BIT` / `ChangeFormer` / `SNUNet-CD`；场景分类：`ConvNeXt-V2` / `Swin-V2`；基座：`SAM 2.1` / `FTW`）；
  - 实现 `worker`（训练与批量解译守护进程）与 `serve`（热加载已发布模型的 `:7609` 交互推理服务）。
- **Stage 3：`cangling-catalog` 训练调度 API 与「模型训练」主 Tab 前端工作台**
  - 实现 `/api/v1/training/*` 与 `/api/v1/ai-models/*` 全套接口（项目 CRUD、Worker 心跳/认领/事件回调/急停控制、一键发布模型）；
  - 实现前端「模型训练」主 Tab（项目列表、样本集授权管理、新建训练参数面板、实时 Loss/指标折线图、验证集预测对比画廊、日志流与一键发布对话框）。
- **Stage 4：模型发布闭环联调与容器编排集成**
  - 打通已发布模型自动出现在「样本工程 → ✨AI 自动提取」模型列表与「数据集 → 全图批量解译」任务中；
  - 在本地 GPU（`RTX 4060`）与 `deploy/docker-compose.yaml` 中完成真实样本集生成 → 容器化训练 → 模型发布 → 智能提取端到端联调验证。
