# 11 — 模型动态插件接入指南（Model Plugin Integration Guide）

> 适用对象：遥感算法工程师、平台研发人员
> 生效版本：`cangling-catalog v0.2.16+` / `ib-modules v0.2.0+`
> 实操范例：[`sam2_hiera_unet_lora.py`](../test/runtime-data/ai-shared/model-plugins/sam2_hiera_unet_lora.py)（Meta SAM 2.1 Hiera-Base+ LoRA + 地块边界防粘连双头 UNet）

---

## 1. 动态插件机制总览

`cangling-catalog` 与 `ib-modules` 之间实现了**完全解耦的「动态模型注册 + 共享目录热扫描 + WebSocket 实时广播」机制**。新增一个遥感模型架构（无论是 Ultralytics YOLO 新版本、SMP 分割预设、timm 分类骨干，还是任意自定义 PyTorch `nn.Module`），**无需修改 `cangling-catalog` Rust 代码、无需重新编译前端、无需重建 Docker 镜像**。

### 1.1 运行时发现与同步链路

```mermaid
flowchart LR
    A["放置插件文件至\n${CATALOG_SHARED_AI_DIR}/model-plugins/"] --> B["ib-modules 心跳线程\nscan_model_plugins() 增量指纹扫描"]
    B --> C["写入共享发现缓存\n.discovered_architectures.json"]
    B --> D["心跳上报新架构列表\nPOST /api/v1/training/workers/heartbeat"]
    D --> E["cangling-catalog 合并内置+插件架构\nWebSocket 广播 training.architectures_updated"]
    E --> F["前端「模型训练」实时出现新模型卡片\n支持选型 / 训练 / 发布 / 原生分辨率解译"]
```

### 1.2 支持的两种插件形态

| 形态 | 文件后缀 | 适用场景 | 是否写 Python 代码 |
| --- | --- | --- | --- |
| **声明式插件（零代码）** | `*.yaml` / `*.yml` / `*.json` | 接入新版本 Ultralytics YOLO OBB/HBB、SMP（`segmentation-models-pytorch`）组合、timm 分类骨干 | 否（仅配置） |
| **自定义 PyTorch 插件（完整可编程）** | `*.py`（带 `@register_model` 装饰器） | 接入基础模型微调（如 SAM2 + LoRA）、自定义双头/多模态网络、自定义损失前置结构 | 是（单文件自包含） |

---

## 2. 插件目录约定

`ib-modules` 会自动扫描以下目录（按优先级）：
1. `${CATALOG_SHARED_AI_DIR}/model-plugins/`（**推荐主目录**，与 `cangling-catalog` 共享卷，自动被前后端双向感知）
2. 环境变量 `IB_MODEL_PLUGINS_DIR` 指定的额外目录（多目录用 `:` 分隔）

> 注意：以 `.` 或 `_` 开头的文件会被忽略（例如系统自动维护的 `.discovered_architectures.json`）。

---

## 3. 方式一：零代码声明式插件（YAML / JSON）

适合快速接入新的 Ultralytics 检测模型或 SMP 分割组合，例如在 `model-plugins/my_yolo_and_smp.yaml` 中写入：

```yaml
architectures:
  - arch_id: yolo26l_obb_custom
    name: "YOLO26l-OBB (高精度大参数旋转框)"
    family: "End-to-End NMS-Free Oriented Detector"
    task_type: detection          # segmentation | detection | change_detection | classification
    engine_kind: ultralytics_obb  # pytorch | ultralytics_obb | ultralytics_hbb
    init_weights: yolo26l-obb.pt
    supports_obb: true
    supports_multiband_16bit: false
    recommended_patch_size: 1024
    recommended_batch_size: 4
    recommended_epochs: 60
    recommended_lr: 0.001
    min_vram_gb: 8.0
    summary: "大参数量 YOLO26 旋转框检测器，适合高密港口舰船、机场飞机精细检测。"
    tags: ["YOLO26", "旋转框", "插件扩展"]

  - arch_id: fpn_efficientnet_b4
    name: "FPN + EfficientNet-B4 (轻量多尺度分割)"
    family: "Feature Pyramid CNN"
    task_type: segmentation
    engine_kind: pytorch
    smp_arch: FPN
    encoder_name: efficientnet-b4
    encoder_weights: imagenet
    supports_multiband_16bit: true
    recommended_patch_size: 512
    recommended_batch_size: 8
    recommended_epochs: 30
    recommended_lr: 0.0005
    min_vram_gb: 4.5
    summary: "EfficientNet-B4 搭配经典 FPN 解码器，适合轻量快速地物分割。"
    tags: ["轻量", "SMP 预设", "插件扩展"]
```

保存文件后，等待下一次 Worker 心跳（≤ 10 秒），新架构会自动出现在「模型训练 → 新建/编辑项目 → 候选模型架构」与「算力资源」中。

---

## 4. 方式二：自定义 PyTorch 插件（以 SAM2.1 Hiera-UNet LoRA 为实操范例）

当需要接入基础模型微调（如 **SAM2 + LoRA**）、自定义双头网络或特殊多波段融合结构时，在 `model-plugins/` 下新建一个 `.py` 文件，使用 `@register_model(...)` 注册构建函数即可。

### 4.1 必须遵守的接口契约

1. **装饰器签名**：
   ```python
   from ib_modules.registry import register_model

   @register_model(
       arch_id="sam2_hiera_unet_lora",      # 全局唯一英文标识（字母/数字/下划线）
       name="SAM2.1 Hiera-UNet LoRA (...)", # 前端展示名称
       family="Foundation Model LoRA Segmentation",
       task_type="segmentation",            # segmentation | detection | change_detection | classification
       primary_metric="mIoU",               # mIoU | mAP50 | F1_change | Top1_Acc
       engine_kind="pytorch",
       supports_multiband_16bit=True,       # 是否支持 >3 波段 16-bit 多光谱输入
       supports_obb=False,
       recommended_patch_size=512,
       recommended_batch_size=4,
       recommended_epochs=25,
       recommended_lr=3e-4,
       min_vram_gb=6.0,
       summary="简要说明架构特性与适用场景...",
       tags=("SAM2.1 底座", "LoRA 少样本微调", "防粘连双头", "插件扩展"),
   )
   def build_my_model(in_channels: int = 3, num_classes: int = 2, pretrained: bool = True, **kwargs) -> nn.Module:
       ...
   ```
2. **模型前向传播约定（按任务类型）**：
   - **语义分割（`segmentation`）**：
     - 输入：`x: Tensor[B, in_channels, H, W]`（`H, W` 可能为 `256 / 512 / 1024 / 2048` 或非 32 倍数，模型内部应自行补齐并裁回 `(H, W)`）；
     - 输出：`logits: Tensor[B, num_classes, H, W]`（其中索引 `0` 为背景，`1..num_classes-1` 为前景类）；
     - **可选防粘连双头协议**：若设置 `self.has_boundary_head = True`，则支持 `forward(x, return_boundary=True)` 返回 `(seg_logits, bnd_logits)`（`bnd_logits` 形状 `[B, 1, H, W]`）。`trainer.py` 会自动对 `boundaries/` 掩膜施加边界监督，`inferencer.py` 会在全图解译时自动沿高置信度边界脊线切分粘连地块。
   - **变化检测（`change_detection`）**：`forward(x_t1, x_t2) -> Tensor[B, num_classes, H, W]`。
   - **场景分类（`classification`）**：`forward(x) -> Tensor[B, num_classes]`。
3. **权重与显存最佳实践**：
   - 预训练权重优先从 `IB_WEIGHTS_DIR` 或 `${CATALOG_SHARED_AI_DIR}/weights/` 读取本地离线文件，确保离线/内网环境稳定；
   - 大参数骨干（如 SAM2 Hiera-Base+ `72.7M`）建议**冻结主干 + 仅训练 LoRA 低秩适配器与解码器**（可训练参数仅 `4.05M`，RTX 4060 8GB 开启 FP16 `batch=4, 512×512` 峰值显存仅 `~4.5 GB`）；
   - 多波段适配：若 `in_channels > 3`（如 4 波段 16-bit GF-7），在首层 `patch_embed` / `conv1` 用 RGB 预训练权重均值初始化扩展通道，并解冻首层参与微调。

### 4.2 实操范例：`sam2_hiera_unet_lora.py` 关键实现解析

完整源码见 [`model-plugins/sam2_hiera_unet_lora.py`](../test/runtime-data/ai-shared/model-plugins/sam2_hiera_unet_lora.py)，核心步骤仅 4 步：

1. **1:1 映射加载 Meta SAM 2.1 官方权重**（298/298 全量零缺失）：
   - 使用 `timm.create_model("sam2_hiera_base_plus", features_only=True, pretrained=False)` 构建 4 级多尺度特征编码器（通道 `[112, 224, 448, 896]`，步长 `[4, 8, 16, 32]`）；
   - 将本地 `sam2.1_b.pt` 中的 `image_encoder.trunk.*` 映射为 `model.*`（并将 `.mlp.layers.0/1.` 映射为 `.mlp.fc1/fc2.`），自动插值 `pos_embed` 并扩展多波段 `patch_embed`。
2. **注入 LoRA 低秩适配器（48 层注意力投影）**：
   - 冻结骨干全部权重，替换所有 `.attn.qkv` 与 `.attn.proj` 为 `LoRALinear(r=8, alpha=16.0)`（`lora_b` 零初始化保证第 0 轮无损起点）。
3. **接入 4 级 UNet 解码器 + 边界防粘连双头**：
   - 自顶向下融合 `1/32 → 1/16 → 1/8 → 1/4 → 1/1` 特征，输出 `seg_head` 与 `boundary_head`，设置 `self.has_boundary_head = True`。
4. **通过 `@register_model` 声明元信息并自动热发现**。

---

## 5. 上线验证清单（4 步快速自检）

每次新增插件后，执行以下 4 步即可确认全链路无误：

1. **本地单元测试（前向/反向/显存/多尺寸）**：
   ```bash
   PYTHONPATH="/zjs/satway/dev/ib-modules" \
   CATALOG_SHARED_AI_DIR="/zjs/satway/dev/cangling-catalog/test/runtime-data/ai-shared" \
   IB_WEIGHTS_DIR="/zjs/satway/dev/cangling-catalog/scripts/ai_model_demo/weights" \
   python3 -c '
   import torch
   from ib_modules.registry import scan_model_plugins, build_pytorch_model
   print([p.arch_id for p in scan_model_plugins(force=True)])
   m = build_pytorch_model("sam2_hiera_unet_lora", in_channels=3, num_classes=2, img_size=512, pretrained=True).cuda()
   x = torch.randn(4, 3, 512, 512, device="cuda")
   with torch.amp.autocast("cuda", dtype=torch.float16):
       seg, bnd = m(x, return_boundary=True)
       (seg.mean() + bnd.mean()).backward()
   print("OK:", seg.shape, bnd.shape, f"peak={torch.cuda.max_memory_allocated()/1048576:.0f}MB")
   '
   ```
2. **检查发现缓存**：确认 `${CATALOG_SHARED_AI_DIR}/model-plugins/.discovered_architectures.json` 已自动生成并包含目标 `arch_id`。
3. **检查 `cangling-catalog` 接口**：
   ```bash
   curl -s -H "Authorization: Bearer <TOKEN>" http://127.0.0.1:7605/api/v1/training/architectures | grep sam2_hiera_unet_lora
   ```
4. **前端端到端闭环**：
   - 在「模型训练」新建或编辑训练项目，选择新插件模型（带 `插件扩展` 标签）发起训练；
   - 训练完成后一键「发布为 AI 模型」；
   - 在「数据集 → 解译 → AI 全图解译」中选中该模型，执行原生分辨率滑窗解译，成果自动入 PostGIS `cc_inference_features` 并视口流式叠加至三维地球。
