// =============================================================================
// ImageBot 遥感深度神经网络交互式拓扑图生成器 (arch_topology.js)
// 覆盖 4 大监督任务 16 款内置架构 + 通用基座 (SAM2.1 / FTW) + model-plugins 动态插件架构
// 支持结合样本集/模型契约实时推导每一阶段张量维度 [B, C, H, W]、模块点击检视与无级缩放拖拽
// =============================================================================

const STAGE_LANES = [
  { key: "input", label: "INPUT · 输入层", x: 24, w: 196 },
  { key: "backbone", label: "BACKBONE · 骨干特征金字塔", x: 264, w: 222 },
  { key: "neck", label: "NECK / FUSION · 多尺度与跨期融合", x: 530, w: 228 },
  { key: "head", label: "HEAD · 任务解码预测头", x: 802, w: 218 },
  { key: "output", label: "LOSS / OUTPUT · 监督与输出", x: 1064, w: 194 },
];

function escSvg(val) {
  return String(val ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function divSz(sz, factor) {
  return Math.max(1, Math.round(sz / factor));
}

function fmtCHW(c, h, w) {
  return `[B, ${c}, ${h}, ${w}]`;
}

/**
 * 根据 archSpec 及输入上下文 { inChannels, imgSize, numFgClasses, bitDepthLabel }
 * 生成结构化网络拓扑蓝图 { meta, highlights, nodes, edges }
 */
export function buildArchitectureTopologyBlueprint(archSpec, ctx = {}) {
  const archId = String(archSpec?.arch_id || "segformer_b2").trim();
  const lowId = archId.toLowerCase();
  const taskType = String(archSpec?.task_type || "segmentation").toLowerCase();
  const engineKind = String(archSpec?.engine_kind || "pytorch").toLowerCase();
  const supports16b = Boolean(archSpec?.supports_multiband_16bit);

  const H = Math.max(128, Number(ctx.imgSize) || Number(archSpec?.recommended_patch_size) || 512);
  const C = supports16b ? Math.max(1, Number(ctx.inChannels) || 3) : 3;
  const K = Math.max(1, Number(ctx.numFgClasses) || 4);
  const segClasses = K + 1; // 0: 背景 + K 类前景
  const bitLabel =
    ctx.bitDepthLabel || (supports16b && C > 3 ? `${C}B 16-bit GeoTIFF` : `${C}B RGB/多波段`);

  const h2 = divSz(H, 2);
  const h4 = divSz(H, 4);
  const h8 = divSz(H, 8);
  const h16 = divSz(H, 16);
  const h32 = divSz(H, 32);

  // ---------------------------------------------------------------------------
  // 1. SegFormer-B2 (分层无位置编码 Transformer + 全 MLP 汇聚解码)
  // ---------------------------------------------------------------------------
  if (lowId === "segformer_b2") {
    return {
      paramsEst: "27.5M",
      flopsEst: `${((42.8 * (H / 512) * (H / 512))).toFixed(1)} GFLOPs`,
      backboneName: "MiT-B2 (Mix Vision Transformer)",
      headName: "All-MLP Multi-Scale Decoder",
      lossSummary: "0.7 × CrossEntropy + 0.3 × Multi-Class Dice (ignore=255)",
      highlights: [
        "去除固定尺寸位置编码，改用 Mix-FFN 中的 3×3 深度卷积隐式注入局部位置，训练 512px 后可直接滑窗推理 1024px 切片而不掉点",
        "Overlap Patch Merging 保持块间边缘连续性，避免建筑与道路在 Patch 边界断裂",
        "四级特征 (1/4 ~ 1/32) 统一经轻量 MLP 对齐至 256 维并在 1/4 分辨率融合，兼顾局部边缘与百米级长程上下文",
      ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "多源遥感影像切片",
          sub: `${bitLabel} · 反射率归一化`,
          shape: fmtCHW(C, H, H),
          stride: "1× (原分辨率)",
          ops: `Input Normalize (${C} 通道自适应首层卷积适配)`,
          role: "接收 8-bit RGB 或 16-bit 多光谱反射率切片，首层 Overlap Patch Embed 自动根据样本集波段数重构卷积核通道。",
        },
        {
          id: "s1",
          lane: 1,
          y: 66,
          h: 82,
          kind: "backbone",
          title: "Stage 1 · MiT Block ×3",
          sub: "Overlap Patch 7×7 s=4 · SR=8",
          shape: fmtCHW(64, h4, h4),
          stride: "1/4 分辨率",
          ops: "OverlapConv(7×7, s=4) + Efficient Self-Attn(R=8) ×3",
          role: "高空间分辨率浅层特征，重点保留房屋角点、田埂细线与道路边缘高频纹理。",
        },
        {
          id: "s2",
          lane: 1,
          y: 170,
          h: 82,
          kind: "backbone",
          title: "Stage 2 · MiT Block ×4",
          sub: "Overlap Patch 3×3 s=2 · SR=4",
          shape: fmtCHW(128, h8, h8),
          stride: "1/8 分辨率",
          ops: "OverlapConv(3×3, s=2) + Efficient Self-Attn(R=4) + Mix-FFN ×4",
          role: "中尺度地物纹理与局部构型编码（单栋厂房、水塘、林斑结构）。",
        },
        {
          id: "s3",
          lane: 1,
          y: 274,
          h: 82,
          kind: "backbone",
          title: "Stage 3 · MiT Block ×6",
          sub: "Overlap Patch 3×3 s=2 · SR=2",
          shape: fmtCHW(320, h16, h16),
          stride: "1/16 分辨率",
          ops: "OverlapConv(3×3, s=2) + Efficient Self-Attn(R=2) + Mix-FFN ×6",
          role: "主力深层语义编码阶段（6 层 Transformer 块），区分光谱相似的耕地、林草与裸土。",
        },
        {
          id: "s4",
          lane: 1,
          y: 378,
          h: 82,
          kind: "backbone",
          title: "Stage 4 · MiT Block ×3",
          sub: "Overlap Patch 3×3 s=2 · 全局注意力",
          shape: fmtCHW(512, h32, h32),
          stride: "1/32 分辨率",
          ops: "OverlapConv(3×3, s=2) + Global Self-Attn(R=1) ×3",
          role: "全切片长程全局自注意力，消除大面积水体、园区内部空洞与局部阴影误判。",
        },
        {
          id: "mlp_proj",
          lane: 2,
          y: 132,
          h: 96,
          kind: "neck",
          title: "四路 Linear MLP 通道对齐",
          sub: "统一投影至 C=256 并上采样至 1/4",
          shape: `4 × ${fmtCHW(256, h4, h4)}`,
          stride: "统一对齐至 1/4",
          ops: "4 × Linear(Cᵢ → 256) + Bilinear Upsample(→ H/4, W/4)",
          role: "将 64/128/320/512 四个尺度的特征统一映射为同维张量并恢复到 1/4 空间网格。",
        },
        {
          id: "mlp_fuse",
          lane: 2,
          y: 266,
          h: 92,
          kind: "neck",
          title: "多尺度拼接与轻量融合",
          sub: "Concat(1024) → Conv 1×1 + BN + ReLU",
          shape: fmtCHW(256, h4, h4),
          stride: "1/4 融合特征图",
          ops: "Concat(dim=1) [1024ch] → Conv1×1(1024→256) + SyncBN + ReLU",
          role: "一次性聚合浅层精细边界与深层类别语义，参数量仅为传统重型解码器的 1/5。",
        },
        {
          id: "head",
          lane: 3,
          y: 196,
          h: 92,
          kind: "head",
          title: "语义掩膜预测头",
          sub: `Dropout(0.1) + Conv 1×1 → 4× 上采样`,
          shape: fmtCHW(segClasses, H, H),
          stride: "1× 像素级分类概率",
          ops: `Conv1×1(256 → ${segClasses}) + Bilinear 4× Upsample`,
          role: `输出背景 (0) + ${K} 类地物的逐像元 Logits，推理阶段结合有效掩膜提取闭合多边形。`,
        },
        {
          id: "out",
          lane: 4,
          y: 196,
          h: 92,
          kind: "output",
          title: "CE + Dice 联合监督",
          sub: "ignore_index=255 · 矢量多边形输出",
          shape: `Mask [B, ${H}, ${H}]`,
          stride: "WGS84 GeoJSON 图斑",
          ops: "0.7×CrossEntropy(ignore=255) + 0.3×MulticlassDice",
          role: "训练时自动跳过影像无效黑边 (255)，Dice 项抑制前景小地物类别不平衡；推理输出 WGS84 拓扑多边形。",
        },
      ],
      edges: [
        { from: "in", to: "s1" },
        { from: "s1", to: "s2", dir: "v" },
        { from: "s2", to: "s3", dir: "v" },
        { from: "s3", to: "s4", dir: "v" },
        { from: "s1", to: "mlp_proj", label: "1/4" },
        { from: "s2", to: "mlp_proj", label: "1/8" },
        { from: "s3", to: "mlp_proj", label: "1/16" },
        { from: "s4", to: "mlp_proj", label: "1/32" },
        { from: "mlp_proj", to: "mlp_fuse", dir: "v" },
        { from: "mlp_fuse", to: "head" },
        { from: "head", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 2. UNet++ ConvNeXt 双头防粘连分割 (unetpp_convnext_dual)
  // ---------------------------------------------------------------------------
  if (lowId === "unetpp_convnext_dual") {
    return {
      paramsEst: "31.8M",
      flopsEst: `${((54.6 * (H / 512) * (H / 512))).toFixed(1)} GFLOPs`,
      backboneName: "ConvNeXt-Tiny (7×7 Depthwise)",
      headName: "UNet++ Nested Decoder + 语义/边界防粘连双头",
      lossSummary: "0.7 CE + 0.3 Dice (语义掩膜) + 0.25 BCE (地块边界嵴线)",
      highlights: [
        "专为高密度相邻耕地地块与连片建筑设计：同时监督 masks/ 区域类别与 boundaries/ 边界轮廓",
        "UNet++ 嵌套密集跳跃连接缩小编码器与解码器之间的语义鸿沟，田埂与屋脊定位达到亚像元锐度",
        "推理阶段当边界分支概率 P(boundary) > 0.62 时自动沿地块分界线切开粘连图斑，彻底解决大片地块粘成一团的问题",
      ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "多光谱/RGB 遥感切片",
          sub: `${bitLabel} · 原生支持 16-bit`,
          shape: fmtCHW(C, H, H),
          stride: "1× (原分辨率)",
          ops: `ConvNeXt Stem (${C} → 96ch)`,
          role: "支持 3~12 波段 16-bit 原始反射率（如红边/近红外波段增强植被田埂对比度）。",
        },
        {
          id: "e1",
          lane: 1,
          y: 66,
          h: 82,
          kind: "backbone",
          title: "ConvNeXt Stage 1 (X⁰,⁰~X¹,⁰)",
          sub: "7×7 DWConv + LayerNorm · 浅层边缘",
          shape: fmtCHW(96, h4, h4),
          stride: "1/4 分辨率",
          ops: "DWConv7×7 + LN + Linear(4×) + GELU ×3",
          role: "7×7 大核深度可分离卷积兼具 CNN 局部边缘锐度与 Transformer 大感受野。",
        },
        {
          id: "e2",
          lane: 1,
          y: 170,
          h: 82,
          kind: "backbone",
          title: "ConvNeXt Stage 2 (X²,⁰)",
          sub: "Downsample 2×2 + Block ×3",
          shape: fmtCHW(192, h8, h8),
          stride: "1/8 分辨率",
          ops: "LN + Conv2×2(s=2) + ConvNeXtBlock ×3",
          role: "提取地块排布方向、垄沟纹理与建筑屋顶几何特征。",
        },
        {
          id: "e3",
          lane: 1,
          y: 274,
          h: 82,
          kind: "backbone",
          title: "ConvNeXt Stage 3 (X³,⁰)",
          sub: "深层主力阶段 · Block ×9",
          shape: fmtCHW(384, h16, h16),
          stride: "1/16 分辨率",
          ops: "ConvNeXtBlock(384ch) ×9",
          role: "9 层深层残差瓶颈建模复杂农林交错带与城乡地物类别差异。",
        },
        {
          id: "e4",
          lane: 1,
          y: 378,
          h: 82,
          kind: "backbone",
          title: "ConvNeXt Stage 4 (X⁴,⁰)",
          sub: "高层全局上下文 · Block ×3",
          shape: fmtCHW(768, h32, h32),
          stride: "1/32 分辨率",
          ops: "ConvNeXtBlock(768ch) ×3",
          role: "全局大尺度地块语义锚定，抑制大棚反光与田间阴影干扰。",
        },
        {
          id: "nest_mid",
          lane: 2,
          y: 118,
          h: 102,
          kind: "neck",
          title: "UNet++ 嵌套密集跳跃网格",
          sub: "X⁰,¹ / X¹,¹ / X²,¹ → X⁰,² / X¹,² 逐级过渡",
          shape: fmtCHW(128, h4, h4),
          stride: "多级密集重连",
          ops: "DenseConcat([X^{i,0}..X^{i,j-1}, Up(X^{i+1,j-1})]) + Conv3×3",
          role: "通过中间过渡卷积节点渐进弥合浅层几何边缘与深层语义特征，避免传统 UNet 长跨度直接拼接造成的边缘模糊。",
        },
        {
          id: "nest_top",
          lane: 2,
          y: 264,
          h: 96,
          kind: "neck",
          title: "高分辨率精细解码特征 X⁰,⁴",
          sub: "全尺度汇聚上采样至原图尺寸",
          shape: fmtCHW(64, H, H),
          stride: "1× 全分辨率特征",
          ops: "UpConv2× + SCSE 空间通道注意力精修",
          role: "输出与输入切片像素 1:1 对齐的 64 维精细特征张量，同时供给语义头与边界头。",
        },
        {
          id: "head_seg",
          lane: 3,
          y: 126,
          h: 92,
          kind: "head",
          title: "分支 A · 语义类别掩膜头",
          sub: `监督 masks/ · ${segClasses} 类输出`,
          shape: fmtCHW(segClasses, H, H),
          stride: "1× 语义掩膜",
          ops: `Conv3×3(64→64) + Conv1×1(64→${segClasses})`,
          role: `预测每个像素所属的地物类别 (0..${K})。`,
        },
        {
          id: "head_bnd",
          lane: 3,
          y: 262,
          h: 96,
          kind: "head",
          title: "分支 B · 地块防粘连边界头",
          sub: "监督 boundaries/ · 边缘嵴线概率",
          shape: fmtCHW(1, H, H),
          stride: "1× 边界概率图",
          ops: "Conv3×3(64→32) + BN + ReLU + Conv1×1(32→1)",
          role: "专门学习相邻同类别图斑（如紧挨着的两块耕地或两栋房屋）之间的分界细线。",
        },
        {
          id: "out",
          lane: 4,
          y: 184,
          h: 112,
          kind: "output",
          title: "双头联合损失 & 边界切分",
          sub: "CE+Dice + 0.25·BCE → 独立地块矢量",
          shape: `Mask + Edge [${H}×${H}]`,
          stride: "防粘连独立 GeoJSON",
          ops: "L = 0.7·CE + 0.3·Dice + 0.25·BCE_boundary",
          role: "推理时利用 P(edge) > 0.62 自动剥离相邻粘连图斑，输出边界独立、互不粘连的高质量地块多边形。",
        },
      ],
      edges: [
        { from: "in", to: "e1" },
        { from: "e1", to: "e2", dir: "v" },
        { from: "e2", to: "e3", dir: "v" },
        { from: "e3", to: "e4", dir: "v" },
        { from: "e1", to: "nest_mid", label: "Dense Skip" },
        { from: "e2", to: "nest_mid" },
        { from: "e3", to: "nest_mid" },
        { from: "e4", to: "nest_top", label: "Up 1/32" },
        { from: "nest_mid", to: "nest_top", dir: "v" },
        { from: "nest_top", to: "head_seg", label: "语义流" },
        { from: "nest_top", to: "head_bnd", label: "边界流" },
        { from: "head_seg", to: "out" },
        { from: "head_bnd", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 3. UPerNet + Swin (upernet_swin_base)
  // ---------------------------------------------------------------------------
  if (lowId === "upernet_swin_base") {
    return {
      paramsEst: "59.8M",
      flopsEst: `${((92.4 * (H / 512) * (H / 512))).toFixed(1)} GFLOPs`,
      backboneName: "Swin Transformer (W-MSA / SW-MSA)",
      headName: "UPerNet (PPM 金字塔池化 + FPN 多尺度解析)",
      lossSummary: "0.7 × CrossEntropy + 0.3 × Multi-Class Dice",
      highlights: [
        "规则窗口 (W-MSA) 与移位窗口 (SW-MSA) 交替自注意力，以线性计算复杂度捕获跨窗口地物拓扑关联",
        "顶层 1/32 特征经 PPM (1×1, 2×2, 3×3, 6×6) 提取多粒度全局场景先验，消除大尺度地类碎片化",
        "自顶向下 FPN 横向融合四级特征，极其适合林草湿农城乡复合多类别精细遥感制图",
      ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "多波段遥感影像切片",
          sub: `${bitLabel} · 4×4 Patch Partition`,
          shape: fmtCHW(C, H, H),
          stride: "1×",
          ops: `PatchEmbed 4×4 (${C} → 96/128ch)`,
          role: "将多波段切片划分为不重叠 4×4 视觉词元序列。",
        },
        {
          id: "sw1",
          lane: 1,
          y: 66,
          h: 82,
          kind: "backbone",
          title: "Swin Stage 1 (W/SW-MSA ×2)",
          sub: "Window=7×7 · 局部边缘注意力",
          shape: fmtCHW(128, h4, h4),
          stride: "1/4 分辨率",
          ops: "W-MSA + SW-MSA + Relative Pos Bias",
          role: "窗口内高分辨率局部结构建模，保持建筑物与道路几何边界。",
        },
        {
          id: "sw2",
          lane: 1,
          y: 170,
          h: 82,
          kind: "backbone",
          title: "Swin Stage 2 (Patch Merge + ×2)",
          sub: "2×2 邻域词元合并升维",
          shape: fmtCHW(256, h8, h8),
          stride: "1/8 分辨率",
          ops: "PatchMerging + SwinBlock ×2",
          role: "跨窗口信息交互，聚合街区、农田网格与河道走向特征。",
        },
        {
          id: "sw3",
          lane: 1,
          y: 274,
          h: 82,
          kind: "backbone",
          title: "Swin Stage 3 (深层注意力 ×18)",
          sub: "高容量多类别语义判别核心",
          shape: fmtCHW(512, h16, h16),
          stride: "1/16 分辨率",
          ops: "PatchMerging + SwinBlock ×18",
          role: "18 层移位窗口注意力深度解耦易混淆复杂地类（乔木/灌木/果园/耕地）。",
        },
        {
          id: "sw4",
          lane: 1,
          y: 378,
          h: 82,
          kind: "backbone",
          title: "Swin Stage 4 (全局语义 ×2)",
          sub: "高层场景上下文特征",
          shape: fmtCHW(1024, h32, h32),
          stride: "1/32 分辨率",
          ops: "PatchMerging + SwinBlock ×2",
          role: "输出切片级宏观区域语义表征，送入 PPM 金字塔池化。",
        },
        {
          id: "ppm",
          lane: 2,
          y: 332,
          h: 96,
          kind: "neck",
          title: "PPM 金字塔场景池化模块",
          sub: "AdaptivePool (1×1, 2×2, 3×3, 6×6)",
          shape: fmtCHW(512, h32, h32),
          stride: "1/32 多尺度池化",
          ops: "4-Scale AdaptiveAvgPool2d + Conv1×1 + Concat",
          role: "在 4 种不同空间尺度上聚合全局上下文，防止大型湖泊、机场或工业园内部被误判。",
        },
        {
          id: "fpn",
          lane: 2,
          y: 128,
          h: 112,
          kind: "neck",
          title: "UPer FPN 自顶向下特征金字塔",
          sub: "P5→P4→P3→P2 横向连接与四路拼接",
          shape: fmtCHW(512, h4, h4),
          stride: "1/4 全尺度聚合",
          ops: "Lateral Conv1×1 + Top-Down Add + Concat(4×512) → 512",
          role: "将 PPM 全局先验逐级向下注入 P4/P3/P2 并拼接融合为高分辨统一语义特征图。",
        },
        {
          id: "head",
          lane: 3,
          y: 196,
          h: 92,
          kind: "head",
          title: "UPer 统一感知分类头",
          sub: `Conv 3×3 + Conv 1×1 → ${segClasses} 类`,
          shape: fmtCHW(segClasses, H, H),
          stride: "1× 像素级分类",
          ops: `Conv3×3(512→512) + BN + ReLU + Conv1×1(→${segClasses}) + 4×Up`,
          role: "输出高空间一致性多类别分割概率图。",
        },
        {
          id: "out",
          lane: 4,
          y: 196,
          h: 92,
          kind: "output",
          title: "多类语义监督 & 矢量化",
          sub: "CE + Dice · 拓扑多边形提取",
          shape: `Mask [B, ${H}, ${H}]`,
          stride: "WGS84 LULC 图斑",
          ops: "0.7×CE(ignore=255) + 0.3×Dice",
          role: "适用于自然资源多要素土地覆被（LULC）精细分类制图。",
        },
      ],
      edges: [
        { from: "in", to: "sw1" },
        { from: "sw1", to: "sw2", dir: "v" },
        { from: "sw2", to: "sw3", dir: "v" },
        { from: "sw3", to: "sw4", dir: "v" },
        { from: "sw4", to: "ppm" },
        { from: "ppm", to: "fpn", dir: "v", label: "P5 Top-Down" },
        { from: "sw1", to: "fpn", label: "C2" },
        { from: "sw2", to: "fpn", label: "C3" },
        { from: "sw3", to: "fpn", label: "C4" },
        { from: "fpn", to: "head" },
        { from: "head", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 4. DeepLabV3+ ResNet50 (deeplabv3p_resnet50)
  // ---------------------------------------------------------------------------
  if (lowId === "deeplabv3p_resnet50") {
    return {
      paramsEst: "26.7M",
      flopsEst: `${((43.2 * (H / 512) * (H / 512))).toFixed(1)} GFLOPs`,
      backboneName: "Dilated ResNet-50 (Output Stride 16)",
      headName: "ASPP 空洞空间金字塔 + 浅层细节解码器",
      lossSummary: "0.7 × CrossEntropy + 0.3 × Multi-Class Dice",
      highlights: [
        "多膨胀率并行空洞卷积 (rate = 1, 6, 12, 18) 在不损失空间分辨率的前提下成倍扩大感受野",
        "引入 1/4 浅层低维特征 (48ch) 跳跃融合，显著改善传统空洞网络物体轮廓圆滑失真的缺陷",
        "纯标准卷积算子构成，导出 ONNX / TensorRT 边缘推理兼容性最佳，适合光学/SAR 水体、光伏与大棚提取",
      ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "光学 / SAR 遥感切片",
          sub: `${bitLabel} · 多模态兼容`,
          shape: fmtCHW(C, H, H),
          stride: "1×",
          ops: `Conv7×7(s=2) + MaxPool(s=2) (${C}ch)`,
          role: "同时适配多光谱光学与 SAR 后向散射切片（如洪涝水体淹没提取）。",
        },
        {
          id: "low",
          lane: 1,
          y: 108,
          h: 88,
          kind: "backbone",
          title: "ResNet Layer 1 (浅层细节)",
          sub: "Bottleneck ×3 · 保留锐利边缘",
          shape: fmtCHW(256, h4, h4),
          stride: "1/4 分辨率",
          ops: "ResNet Bottleneck(64→256) ×3",
          role: "提供高空间定位精度的水陆岸线、光伏阵列边框等低级几何特征。",
        },
        {
          id: "mid",
          lane: 1,
          y: 222,
          h: 84,
          kind: "backbone",
          title: "ResNet Layer 2 & Layer 3",
          sub: "Bottleneck ×4 + ×6 · 中层语义",
          shape: fmtCHW(1024, h16, h16),
          stride: "1/8 → 1/16",
          ops: "Layer2 [512ch, 1/8] → Layer3 [1024ch, 1/16]",
          role: "逐级提取区域纹理与目标结构语义（抑制 SAR 相干斑噪声）。",
        },
        {
          id: "high",
          lane: 1,
          y: 334,
          h: 88,
          kind: "backbone",
          title: "ResNet Layer 4 (空洞卷积级)",
          sub: "Dilated Bottleneck rate=2 · 不再下采样",
          shape: fmtCHW(2048, h16, h16),
          stride: "1/16 (OS=16)",
          ops: "Dilated Bottleneck(2048ch, dilation=2) ×3",
          role: "将常规 1/32 下采样改为空洞卷积保持 1/16 分辨率，兼顾大感受野与空间密度。",
        },
        {
          id: "aspp",
          lane: 2,
          y: 274,
          h: 104,
          kind: "neck",
          title: "ASPP 空洞空间金字塔池化",
          sub: "1×1 + Atrous(r=6,12,18) + ImagePool",
          shape: fmtCHW(256, h16, h16),
          stride: "1/16 多感受野",
          ops: "Parallel [Conv1×1, Atrous3×3(6,12,18), GlobalPool] → Conv1×1(256)",
          role: "5 路并行多采样率空洞分支同时捕获小型池塘与宽阔江河等跨尺度目标。",
        },
        {
          id: "low_proj",
          lane: 2,
          y: 108,
          h: 88,
          kind: "neck",
          title: "浅层特征 1×1 降维抑制",
          sub: "256ch → 48ch (防止浅层掩盖深层语义)",
          shape: fmtCHW(48, h4, h4),
          stride: "1/4 低维引导",
          ops: "Conv1×1(256 → 48) + BN + ReLU",
          role: "将浅层通道压缩至 48 维，使得解码融合以 ASPP 256 维深层语义为主导、浅层边缘为辅。",
        },
        {
          id: "dec",
          lane: 3,
          y: 196,
          h: 98,
          kind: "head",
          title: "DeepLabV3+ 融合精修解码头",
          sub: `Concat(256+48) → 3×3 Conv×2 → 4×Up`,
          shape: fmtCHW(segClasses, H, H),
          stride: "1× 语义掩膜",
          ops: `Concat[304ch] → SeparableConv3×3(256)×2 → Conv1×1(${segClasses})`,
          role: "融合空洞多尺度语义与 1/4 边界细节，4 倍双线性上采样恢复原分辨率掩膜。",
        },
        {
          id: "out",
          lane: 4,
          y: 196,
          h: 92,
          kind: "output",
          title: "CE + Dice 监督 & 矢量化",
          sub: "ignore=255 · 规整边界多边形输出",
          shape: `Mask [B, ${H}, ${H}]`,
          stride: "WGS84 GeoJSON",
          ops: "0.7×CE + 0.3×Dice → Contour Vectorize",
          role: "输出规整连贯的水体、光伏、大棚等专题矢量图层。",
        },
      ],
      edges: [
        { from: "in", to: "low" },
        { from: "low", to: "mid", dir: "v" },
        { from: "mid", to: "high", dir: "v" },
        { from: "low", to: "low_proj", label: "1/4 Skip" },
        { from: "high", to: "aspp" },
        { from: "low_proj", to: "dec" },
        { from: "aspp", to: "dec", label: "4× Up" },
        { from: "dec", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 5. YOLO26 OBB / HBB (yolo26m_obb, yolo26s_obb, yolo26m_hbb & yolo26* plugins)
  // ---------------------------------------------------------------------------
  if (lowId.startsWith("yolo26") || (engineKind.startsWith("ultralytics") && lowId.includes("26"))) {
    const isObb = engineKind === "ultralytics_obb" || Boolean(archSpec?.supports_obb);
    const isSmall = lowId.includes("26s");
    const isLarge = lowId.includes("26l") || lowId.includes("26x");
    const chs = isSmall ? [128, 256, 512] : isLarge ? [256, 512, 1024] : [192, 384, 576];
    const paramsEst = isSmall ? "9.6M" : isLarge ? "26.4M" : "19.8M";

    return {
      paramsEst,
      flopsEst: `${(((isSmall ? 23.5 : 51.2) * (H / 640) * (H / 640))).toFixed(1)} GFLOPs`,
      backboneName: `YOLO26-${isSmall ? "Small" : isLarge ? "Large" : "Medium"} CSP + C2PSA`,
      headName: isObb
        ? "One-to-One 无 NMS 端到端有向旋转框头 (No-DFL)"
        : "One-to-One 无 NMS 端到端水平检测头 (No-DFL)",
      lossSummary: isObb
        ? "ProgLoss + STAL 小目标感知分配 + Rotated Box/Angle Loss (MuSGD, 免 NMS)"
        : "ProgLoss + STAL 小目标感知分配 + Direct IoU Box Loss (MuSGD, 免 NMS)",
      highlights: [
        "端到端无 NMS (NMS-Free One-to-One Head)：彻底消除港口并排停靠舰船、密集停车场车辆在传统 NMS 阈值下的重叠误删",
        "移除 DFL 分布焦点回归层，直接回归精确几何框" + (isObb ? "与方向角 θ ∈ [-π/2, π/2)" : "") + "，大幅提升推理速度与 ONNX/边缘端导出兼容性",
        "内置 STAL (Small-Target-Aware Label Assignment) 小目标感知分配与 ProgLoss 渐进平衡策略，显著提升遥感高空微小目标召回率",
      ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "遥感检测切片 (RGB)",
          sub: `8-bit RGB · Mosaic / 旋转增强`,
          shape: fmtCHW(3, H, H),
          stride: "1×",
          ops: "Conv3×3(s=2) ×2 Stem → 1/4 特征图",
          role: `输入 ${H}×${H} 俯视遥感切片，训练阶段自动启用多角度旋转与 Mosaic 小目标拼接增强。`,
        },
        {
          id: "p3",
          lane: 1,
          y: 86,
          h: 86,
          kind: "backbone",
          title: "Backbone P3 · 小目标高敏层",
          sub: "C3k2 多分支跨阶段块",
          shape: fmtCHW(chs[0], h8, h8),
          stride: "Stride 8 (1/8)",
          ops: `Conv(s=2) + C3k2(${chs[0]}ch)`,
          role: `高空间网格密度 (${h8}×${h8})，负责捕捉车辆、小型快艇、铁塔等 8~32px 密集微小遥感目标。`,
        },
        {
          id: "p4",
          lane: 1,
          y: 202,
          h: 86,
          kind: "backbone",
          title: "Backbone P4 · 中尺度目标层",
          sub: "C3k2 深层几何朝向编码",
          shape: fmtCHW(chs[1], h16, h16),
          stride: "Stride 16 (1/16)",
          ops: `Conv(s=2) + C3k2(${chs[1]}ch)`,
          role: "覆盖飞机、中型货轮、储罐、变电站等中等尺寸设施的主体结构与主轴朝向。",
        },
        {
          id: "p5",
          lane: 1,
          y: 318,
          h: 92,
          kind: "backbone",
          title: "Backbone P5 · SPPF + C2PSA",
          sub: "多尺度池化 + 空间位置自注意力",
          shape: fmtCHW(chs[2], h32, h32),
          stride: "Stride 32 (1/32)",
          ops: `C3k2 + SPPF(k=5) + C2PSA Spatial Attention`,
          role: "C2PSA 空间注意力聚焦岸线、跑道与复杂背景中的显著目标，负责大型舰船、桥梁等大尺度目标。",
        },
        {
          id: "fpn_up",
          lane: 2,
          y: 122,
          h: 98,
          kind: "neck",
          title: "Top-Down FPN 语义下传",
          sub: "Upsample + Concat + C3k2 (P5→P4→P3)",
          shape: fmtCHW(chs[0], h8, h8),
          stride: "1/32 → 1/8 上采样",
          ops: "NearestUpsample(2×) + Concat + C3k2",
          role: "将 P5 抗杂波高层语义注入 P3 小目标网格，配合 STAL 策略大幅降低海浪、屋顶杂波虚警。",
        },
        {
          id: "pan_dn",
          lane: 2,
          y: 264,
          h: 102,
          kind: "neck",
          title: "Bottom-Up PAN 双向金字塔",
          sub: "输出三尺度特征 N3(1/8), N4(1/16), N5(1/32)",
          shape: `N3:${chs[0]} / N4:${chs[1]} / N5:${chs[2]}`,
          stride: "三尺度双向对齐",
          ops: "Conv3×3(s=2) + Concat + C3k2 → [N3, N4, N5]",
          role: "将浅层亚像素定位信息反向回传至大目标层，确保长宽比悬殊的舰船、桥梁首尾框定精准。",
        },
        {
          id: "head_o2o",
          lane: 3,
          y: 118,
          h: 110,
          kind: "head",
          title: isObb ? "One-to-One 无 NMS 旋转头" : "One-to-One 无 NMS 正框头",
          sub: isObb
            ? `解耦 Cls(${K}) + Direct Box(4) + Angle θ(1)`
            : `解耦 Cls(${K}) + Direct Box(4, No-DFL)`,
          shape: isObb ? `[B, Top300, ${K + 5}]` : `[B, Top300, ${K + 4}]`,
          stride: "一对一直接匹配",
          ops: isObb
            ? "DWConv Cls + No-DFL (cx,cy,w,h) + Sigmoid Angle(θ)"
            : "DWConv Cls + No-DFL Direct (cx,cy,w,h)",
          role: "每个真实目标仅激活唯一最优预测锚点（无冗余重框），移除 DFL 离散积分直接输出连续几何坐标。",
        },
        {
          id: "stal_aux",
          lane: 3,
          y: 268,
          h: 96,
          kind: "head",
          title: "STAL + ProgLoss 训练分配器",
          sub: "小目标感知标签分配 · MuSGD 优化",
          shape: "仅训练期生效 (推理 0 开销)",
          stride: "动态正样本强化",
          ops: "Small-Target-Aware Assignment + Progressive Loss Balancing",
          role: "训练期对微小旋转目标放宽中心先验并渐进平衡一对多辅助梯度与一对一主头，推理时完全裁剪零耗时。",
        },
        {
          id: "out",
          lane: 4,
          y: 186,
          h: 110,
          kind: "output",
          title: isObb ? "免 NMS 四顶点旋转 GeoJSON" : "免 NMS 水平矩形 GeoJSON",
          sub: isObb ? "xywhr → 四角像素 → WGS84 经纬度" : "xyxy → WGS84 闭合矩形",
          shape: isObb ? "OBB (cx, cy, w, h, θ°)" : "HBB (minLon..maxLat)",
          stride: "零后处理直出矢量",
          ops: isObb ? "Top-K Filter → xywhr_to_corners → EPSG:4326" : "Top-K Filter → EPSG:4326 Polygon",
          role: isObb
            ? "无需跑耗时且易误删的旋转多边形 NMS，直接映射为带精确航向角 angle_deg 的 WGS84 有向矩形要素。"
            : "直接映射为标准 WGS84 经纬度矩形要素并写入样本工程或数据集解译图层。",
        },
      ],
      edges: [
        { from: "in", to: "p3" },
        { from: "p3", to: "p4", dir: "v" },
        { from: "p4", to: "p5", dir: "v" },
        { from: "p5", to: "fpn_up", label: "P5" },
        { from: "p4", to: "fpn_up", label: "P4" },
        { from: "p3", to: "fpn_up", label: "P3" },
        { from: "fpn_up", to: "pan_dn", dir: "v" },
        { from: "pan_dn", to: "head_o2o", label: "N3/N4/N5" },
        { from: "pan_dn", to: "stal_aux", label: "训练辅助" },
        { from: "stal_aux", to: "head_o2o", dir: "v" },
        { from: "head_o2o", to: "out", label: "免 NMS" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 6. YOLO11 OBB / HBB (yolo11m_obb, yolo11s_obb, yolo11m_hbb & other Ultralytics)
  // ---------------------------------------------------------------------------
  if (engineKind.startsWith("ultralytics") || lowId.startsWith("yolo11")) {
    const isObb = engineKind === "ultralytics_obb" || Boolean(archSpec?.supports_obb);
    const isSmall = lowId.includes("11s") || lowId.includes("small");
    const chs = isSmall ? [128, 256, 512] : [256, 512, 512];
    const totalAnchors = h8 * h8 + h16 * h16 + h32 * h32;

    return {
      paramsEst: isSmall ? "9.7M" : "20.9M",
      flopsEst: `${(((isSmall ? 22.8 : 68.2) * (H / 640) * (H / 640))).toFixed(1)} GFLOPs`,
      backboneName: `YOLO11-${isSmall ? "Small" : "Medium"} (C3k2 + C2PSA)`,
      headName: isObb
        ? "One-to-Many 解耦旋转头 (DFL + Angle + ProbIoU)"
        : "One-to-Many 解耦检测头 (DFL + CIoU)",
      lossSummary: isObb
        ? "ProbIoU 高斯协方差旋转损失 + DFL + BCE + Rotated NMS"
        : "CIoU + DFL + BCE + Standard NMS",
      highlights: [
        isObb
          ? "采用 ProbIoU 二维高斯分布旋转框损失函数，彻底解决 ±90° 角度周期跳变引起的梯度不连续"
          : "解耦分类分支与 DFL (Distribution Focal Loss) 边界分布回归分支，边界框定位稳健",
        "TaskAlignedAssigner一对多动态正样本分配，小样本遥感数据集下梯度充足、收敛极快",
        isObb
          ? "推理后经旋转框 NMS 去重并自动反算四顶点地理经纬度与目标朝向角 angle_deg"
          : "推理后经高速 NMS 去重并输出标准 WGS84 水平外接矩形",
      ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "遥感检测切片 (RGB)",
          sub: "8-bit RGB · 四顶点归一化标签",
          shape: fmtCHW(3, H, H),
          stride: "1×",
          ops: "Conv3×3(s=2) ×2 Stem",
          role: "读取样本集 images/ 与 labels/ 归一化坐标标签。",
        },
        {
          id: "p3",
          lane: 1,
          y: 86,
          h: 86,
          kind: "backbone",
          title: "YOLO11 Stage P3 (1/8)",
          sub: "C3k2 轻量跨阶段特征",
          shape: fmtCHW(chs[0], h8, h8),
          stride: "Stride 8",
          ops: `Conv(s=2) + C3k2(${chs[0]}ch)`,
          role: `生成 ${h8}×${h8} 细粒度锚点网格，捕捉密集小型车辆与船只。`,
        },
        {
          id: "p4",
          lane: 1,
          y: 202,
          h: 86,
          kind: "backbone",
          title: "YOLO11 Stage P4 (1/16)",
          sub: "C3k2 中层结构特征",
          shape: fmtCHW(chs[1], h16, h16),
          stride: "Stride 16",
          ops: `Conv(s=2) + C3k2(${chs[1]}ch)`,
          role: `生成 ${h16}×${h16} 中尺度网格，检测飞机、储罐、风电机组。`,
        },
        {
          id: "p5",
          lane: 1,
          y: 318,
          h: 92,
          kind: "backbone",
          title: "YOLO11 Stage P5 (SPPF+C2PSA)",
          sub: "金字塔池化 + 空间注意力增强",
          shape: fmtCHW(chs[2], h32, h32),
          stride: "Stride 32",
          ops: `C3k2 + SPPF + C2PSA(${chs[2]}ch)`,
          role: `生成 ${h32}×${h32} 大感受野特征，覆盖大型舰船、港口岸桥与球场。`,
        },
        {
          id: "neck",
          lane: 2,
          y: 192,
          h: 104,
          kind: "neck",
          title: "PAN-FPN 双向特征金字塔",
          sub: "自顶向下语义 + 自底向上定位融合",
          shape: `Anchors = ${totalAnchors}`,
          stride: "P3 + P4 + P5 三路汇聚",
          ops: "Top-Down Upsample/C3k2 + Bottom-Up Downsample/C3k2",
          role: `在三层尺度上共生成 ${totalAnchors} 个无锚框 (Anchor-Free) 密集预测位置。`,
        },
        {
          id: "head",
          lane: 3,
          y: 186,
          h: 112,
          kind: "head",
          title: isObb ? "解耦 OBB 旋转检测头 (DFL)" : "解耦 HBB 水平检测头 (DFL)",
          sub: isObb
            ? `Cls(${K}) + DFL Box(64) + Angle θ(1)`
            : `Cls(${K}) + DFL Box(64)`,
          shape: isObb
            ? `[B, ${K + 65}, ${totalAnchors}]`
            : `[B, ${K + 64}, ${totalAnchors}]`,
          stride: "One-to-Many 密集预测",
          ops: isObb
            ? "Cls Conv + DFL Integral(4×16) + Angle Head(1)"
            : "Cls Conv + DFL Integral(4×16)",
          role: isObb
            ? "同时预测类别概率、四边离散分布积分距离与旋转弧度 θ，训练采用 ProbIoU 损失。"
            : "预测类别概率与四边距离分布积分，训练采用 CIoU + DFL 损失。",
        },
        {
          id: "out",
          lane: 4,
          y: 186,
          h: 112,
          kind: "output",
          title: isObb ? "Rotated NMS & 地理映射" : "NMS 去重 & 地理映射",
          sub: isObb ? "ProbIoU / 旋转多边形 NMS 去重" : "IoU=0.45 标准 NMS 去重",
          shape: isObb ? "WGS84 旋转矩形" : "WGS84 水平外接框",
          stride: "GeoJSON FeatureCollection",
          ops: isObb ? "Rotated NMS(iou=0.45) → EPSG:4326 OBB" : "Batched NMS(iou=0.45) → EPSG:4326 HBB",
          role: "过滤低置信度与重叠候选框，转换像素四角坐标为精确 WGS84 经纬度多边形。",
        },
      ],
      edges: [
        { from: "in", to: "p3" },
        { from: "p3", to: "p4", dir: "v" },
        { from: "p4", to: "p5", dir: "v" },
        { from: "p3", to: "neck", label: "1/8" },
        { from: "p4", to: "neck", label: "1/16" },
        { from: "p5", to: "neck", label: "1/32" },
        { from: "neck", to: "head" },
        { from: "head", to: "out", label: isObb ? "Rotated NMS" : "NMS" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 7. Oriented R-CNN / OrientedFpnDetector (oriented_rcnn_r50)
  // ---------------------------------------------------------------------------
  if (lowId === "oriented_rcnn_r50") {
    return {
      paramsEst: "41.1M",
      flopsEst: `${((86.5 * (H / 800) * (H / 800))).toFixed(1)} GFLOPs`,
      backboneName: "ResNet-50 + Lateral FPN",
      headName: "有向中心峰值分类塔 + 连续双倍角 (sin2θ, cos2θ) 旋转回归塔",
      lossSummary: "Focal Heatmap Loss + 1.5 × SmoothL1 (dx, dy, log_w, log_h, sin2θ, cos2θ)",
      highlights: [
        "采用连续周期三角函数编码 (sin2θ, cos2θ) 回归旋转角 θ = ½·atan2(sin2θ, cos2θ)，彻底消除 ±90° 周期边界跳变误差",
        "ResNet50 C3/C4/C5 经自顶向下 FPN 汇聚至 Stride=8 高分辨特征面，兼具深层语义抗杂波能力与精确中心定位",
        "3×3 局部峰值池化抑制 + Shapely 精确几何多边形 IoU NMS，在 SAR 港口岸线强杂波与高分机场场景下虚警极低",
      ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "高分光学 / SAR 切片",
          sub: `${bitLabel} · ReflectPad 32px 对齐`,
          shape: fmtCHW(C, H, H),
          stride: "1×",
          ops: "ResNet-50 Stem + Reflect Padding",
          role: "支持 640~1024px 大幅面切片输入，边缘镜像填充消除切片边界截断伪影。",
        },
        {
          id: "c3",
          lane: 1,
          y: 88,
          h: 84,
          kind: "backbone",
          title: "ResNet-50 Stage C3",
          sub: "Bottleneck ×4 · 高空间定位精度",
          shape: fmtCHW(512, h8, h8),
          stride: "1/8 分辨率",
          ops: "ResNet Stage3 [512ch]",
          role: "保留舰船、飞机机翼与车辆的精细几何边缘信息。",
        },
        {
          id: "c4",
          lane: 1,
          y: 202,
          h: 84,
          kind: "backbone",
          title: "ResNet-50 Stage C4",
          sub: "Bottleneck ×6 · 强抗杂波语义",
          shape: fmtCHW(1024, h16, h16),
          stride: "1/16 分辨率",
          ops: "ResNet Stage4 [1024ch]",
          role: "区分真实舰船/飞机与海岸礁石、跑道标线、SAR 旁瓣伪影。",
        },
        {
          id: "c5",
          lane: 1,
          y: 316,
          h: 84,
          kind: "backbone",
          title: "ResNet-50 Stage C5",
          sub: "Bottleneck ×3 · 大尺度上下文",
          shape: fmtCHW(2048, h32, h32),
          stride: "1/32 分辨率",
          ops: "ResNet Stage5 [2048ch]",
          role: "提供大型航母/货轮、跨江大桥等百米级目标的整体构型上下文。",
        },
        {
          id: "fpn",
          lane: 2,
          y: 192,
          h: 104,
          kind: "neck",
          title: "FPN 横向降维与自顶向下融合",
          sub: "Lat(512/1024/2048→192) + P5→P4→P3",
          shape: fmtCHW(192, h8, h8),
          stride: "Stride 8 融合特征",
          ops: "3×Conv1×1(→192) + NearestUp + Conv3×3+BN+ReLU",
          role: "将三层金字塔统一投影至 192 维并在 1/8 高分辨率网格融合。",
        },
        {
          id: "cls_t",
          lane: 3,
          y: 124,
          h: 94,
          kind: "head",
          title: "Focal 中心热力分类塔",
          sub: `先验偏置 -2.19 · ${K} 类目标中心峰值`,
          shape: fmtCHW(K, h8, h8),
          stride: "1/8 峰值热力图",
          ops: `Conv3×3(192→160) + BN + ReLU + Conv1×1(→${K})`,
          role: "预测目标旋转中心点高斯热力峰值，结合 3×3 MaxPool 提取局部极值中心。",
        },
        {
          id: "reg_t",
          lane: 3,
          y: 256,
          h: 98,
          kind: "head",
          title: "6 参数连续旋转框回归塔",
          sub: "(dx, dy, log_w, log_h, sin2θ, cos2θ)",
          shape: fmtCHW(6, h8, h8),
          stride: "1/8 几何与双倍角",
          ops: "Conv3×3(192→160) + BN + ReLU + Conv1×1(→6)",
          role: "同时回归亚网格中心偏移 (dx,dy)、对数长宽与连续双倍角三角分量 (sin2θ, cos2θ)。",
        },
        {
          id: "out",
          lane: 4,
          y: 186,
          h: 110,
          kind: "output",
          title: "多边形精确旋转 NMS",
          sub: "Shapely 旋转交并比去重 → WGS84",
          shape: "OBB 四顶点 GeoJSON",
          stride: "高精度旋转矢量",
          ops: "Peak Pool + Polygon IoU NMS(0.45) → EPSG:4326",
          role: "基于真实旋转多边形交集面积过滤重叠框，输出带中心坐标与航向角的 WGS84 要素。",
        },
      ],
      edges: [
        { from: "in", to: "c3" },
        { from: "c3", to: "c4", dir: "v" },
        { from: "c4", to: "c5", dir: "v" },
        { from: "c3", to: "fpn", label: "Lat3" },
        { from: "c4", to: "fpn", label: "Lat4" },
        { from: "c5", to: "fpn", label: "Lat5" },
        { from: "fpn", to: "cls_t" },
        { from: "fpn", to: "reg_t" },
        { from: "cls_t", to: "out" },
        { from: "reg_t", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 8. BIT 双时相语义 Token Transformer 变化检测 (bit_resnet34)
  // ---------------------------------------------------------------------------
  if (lowId === "bit_resnet34") {
    const cdClasses = Math.max(2, K <= 1 ? 2 : segClasses);
    return {
      paramsEst: "11.9M",
      flopsEst: `${((26.4 * (H / 512) * (H / 512))).toFixed(1)} GFLOPs`,
      backboneName: "共享权重孪生 ResNet-34 (Siamese Backbone)",
      headName: "Semantic Tokenizer + Bi-Temporal Transformer + 差分分类头",
      lossSummary: "0.65 × CrossEntropy + 0.35 × Change Dice (ignore=255)",
      highlights: [
        "T1 前期与 T2 后期影像通过完全共享权重的孪生 ResNet-34 提取对齐特征，确保同物同表征",
        "核心创新 Semantic Tokenizer：将数万个空间像素浓缩为紧凑的语义概念 Token，在概念空间执行跨期 Transformer 交互",
        "有效滤除农作物季节枯荣、太阳高度角阴影偏移、不同传感器辐射色差引起的「伪变化」，专注真实工程建设与用地性质变化",
      ],
      nodes: [
        {
          id: "in_t1",
          lane: 0,
          y: 120,
          h: 92,
          kind: "input",
          title: "前期影像切片 T1 (A/)",
          sub: `${bitLabel} · 基准时相`,
          shape: fmtCHW(C, H, H),
          stride: "时相 T1",
          ops: `T1 Warped Patch (${C} 波段配准对齐)`,
          role: "变化监测基准期影像切片（与 T2 严格同地理包络框、同空间分辨率配准）。",
        },
        {
          id: "in_t2",
          lane: 0,
          y: 270,
          h: 92,
          kind: "input",
          title: "后期影像切片 T2 (B/)",
          sub: `${bitLabel} · 监测时相`,
          shape: fmtCHW(C, H, H),
          stride: "时相 T2",
          ops: `T2 Warped Patch (${C} 波段配准对齐)`,
          role: "变化监测对比期影像切片，支持跨传感器/跨季度多时相输入。",
        },
        {
          id: "siam_t1",
          lane: 1,
          y: 120,
          h: 92,
          kind: "backbone",
          title: "孪生 ResNet-34 分支 T1",
          sub: "权重 100% 共享 · 投影至 64 维",
          shape: fmtCHW(64, h4, h4),
          stride: "1/4 空间特征 F₁",
          ops: "Shared ResNet34(S1~S3) + UpsampleFuse → Conv1×1(64)",
          role: "提取前期影像高分辨率多尺度语义特征图 F₁。",
        },
        {
          id: "siam_t2",
          lane: 1,
          y: 270,
          h: 92,
          kind: "backbone",
          title: "孪生 ResNet-34 分支 T2",
          sub: "与 T1 共享同一组卷积核参数",
          shape: fmtCHW(64, h4, h4),
          stride: "1/4 空间特征 F₂",
          ops: "Shared ResNet34(S1~S3) + UpsampleFuse → Conv1×1(64)",
          role: "使用完全相同的滤波器提取后期影像特征 F₂，保证不变地物在特征空间高度一致。",
        },
        {
          id: "tok",
          lane: 2,
          y: 118,
          h: 100,
          kind: "neck",
          title: "空间注意力语义 Tokenizer",
          sub: "压缩空间像素为紧凑语义词元 T₁, T₂",
          shape: "[B, 2×L, 64] (L=8 Tokens)",
          stride: "紧凑概念空间",
          ops: "SpatialSoftmax(Conv1×1(F))ᵀ · F → Concat[T₁, T₂]",
          role: "将两期特征图浓缩为 2×8 个高级地物概念词元（如建筑、植被、裸土、水体），剥离高频光照噪声。",
        },
        {
          id: "biformer",
          lane: 2,
          y: 262,
          h: 102,
          kind: "neck",
          title: "跨时相 Transformer 编解码",
          sub: "Token 自注意力对齐 → Cross-Attn 投回像素",
          shape: `F₁', F₂' ${fmtCHW(64, h4, h4)}`,
          stride: "跨期上下文校准",
          ops: "TransformerEncoder(T₁⊕T₂) + CrossAttn(Fᵢ, Tᵢ')",
          role: "在两期 Token 间建模全局辐射与物候偏移，再通过交叉注意力校准回两期空间特征图 F₁'、F₂'。",
        },
        {
          id: "diff_head",
          lane: 3,
          y: 192,
          h: 102,
          kind: "head",
          title: "特征绝对差分与变化解码头",
          sub: `|F₁' − F₂'| → Conv 3×3 ×2 → 4× 上采样`,
          shape: fmtCHW(cdClasses, H, H),
          stride: "1× 变化概率图",
          ops: `|F₁' - F₂'| → Conv3×3(64) → Conv1×1(${cdClasses}) + 4×Up`,
          role: "计算经跨期上下文校准后的特征绝对残差，精准激活真实新增/拆除/推填土变化区域。",
        },
        {
          id: "out",
          lane: 4,
          y: 192,
          h: 102,
          kind: "output",
          title: "变化图斑监督 & 矢量提取",
          sub: "CE + Change Dice → 变化多边形",
          shape: `Change Mask [${H}×${H}]`,
          stride: "WGS84 变化图斑",
          ops: "0.65×CE + 0.35×Dice → Polygonize",
          role: "仅在 T1 与 T2 共同有效重叠区输出高置信度变化矢量图斑，供卫片执法与耕地非农化巡查。",
        },
      ],
      edges: [
        { from: "in_t1", to: "siam_t1" },
        { from: "in_t2", to: "siam_t2" },
        { from: "siam_t1", to: "siam_t2", dir: "v", label: "权重共享" },
        { from: "siam_t1", to: "tok", label: "F₁" },
        { from: "siam_t2", to: "tok", label: "F₂" },
        { from: "tok", to: "biformer", dir: "v" },
        { from: "siam_t1", to: "biformer" },
        { from: "siam_t2", to: "biformer" },
        { from: "biformer", to: "diff_head", label: "|F₁'−F₂'|" },
        { from: "diff_head", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 9. ChangeFormer-B2 / SNUNet-CD 双时相变化检测
  // ---------------------------------------------------------------------------
  if (lowId === "changeformer_b2" || lowId === "snunet_cd") {
    const isCf = lowId === "changeformer_b2";
    const cdClasses = Math.max(2, K <= 1 ? 2 : segClasses);
    return {
      paramsEst: isCf ? "29.4M" : "12.1M",
      flopsEst: `${(((isCf ? 58.0 : 44.6) * (H / 512) * (H / 512))).toFixed(1)} GFLOPs`,
      backboneName: isCf
        ? "共享权重孪生分层 Transformer (4 Stages)"
        : "孪生双分支卷积编码器 (Siamese Encoder L1~L4)",
      headName: isCf
        ? "四尺度特征差分模块 + All-MLP 变化解码器"
        : "Nested Dense Siamese 跳跃网格 + ECAM 通道注意力头",
      lossSummary: "0.65 × CrossEntropy + 0.35 × Change Dice",
      highlights: isCf
        ? [
            "在 1/4、1/8、1/16、1/32 四个金字塔尺度分别独立计算可学习特征差分，兼顾大范围拆迁与零星违建",
            "共享权重分层 Transformer 在编码阶段即具备全局感受野，对建筑阴影变化与视角轻微倾斜鲁棒性强",
            "多尺度差分特征统一上采样至 1/4 拼接解码，变化图斑边缘锐利清晰",
          ]
        : [
            "将孪生网络与 UNet++ 密集跳跃连接深度结合，T1 与 T2 在每一个嵌套过渡节点实时交互融合",
            "浅层高频定位特征无需经过深层下采样即可直达末端，对几米宽的道路硬化、零星违建棚房极度敏感",
            "末端 ECAM (集成通道注意力模块) 自动加权聚合 4 组不同语义深度的候选变化图",
          ],
      nodes: [
        {
          id: "in_t1",
          lane: 0,
          y: 120,
          h: 92,
          kind: "input",
          title: "前期影像切片 T1 (A/)",
          sub: `${bitLabel} · 前时相`,
          shape: fmtCHW(C, H, H),
          stride: "时相 T1",
          ops: `T1 Input (${C}ch)`,
          role: "双时相配准前期切片。",
        },
        {
          id: "in_t2",
          lane: 0,
          y: 270,
          h: 92,
          kind: "input",
          title: "后期影像切片 T2 (B/)",
          sub: `${bitLabel} · 后时相`,
          shape: fmtCHW(C, H, H),
          stride: "时相 T2",
          ops: `T2 Input (${C}ch)`,
          role: "双时相配准后期切片。",
        },
        {
          id: "enc1",
          lane: 1,
          y: 120,
          h: 92,
          kind: "backbone",
          title: isCf ? "孪生 Transformer 编码器 T1" : "孪生卷积金字塔分支 T1",
          sub: "输出四级特征 F₁¹(1/4) ~ F₁⁴(1/32)",
          shape: `[64, 128, 320, 512]`,
          stride: "1/4 ~ 1/32 四尺度",
          ops: isCf ? "Shared MiT-B2 Stages 1~4" : "Shared Res-Conv Blocks L1~L4",
          role: "提取 T1 从边缘细节到宏观场景的四级特征金字塔。",
        },
        {
          id: "enc2",
          lane: 1,
          y: 270,
          h: 92,
          kind: "backbone",
          title: isCf ? "孪生 Transformer 编码器 T2" : "孪生卷积金字塔分支 T2",
          sub: "共享权重输出 F₂¹(1/4) ~ F₂⁴(1/32)",
          shape: `[64, 128, 320, 512]`,
          stride: "1/4 ~ 1/32 四尺度",
          ops: isCf ? "Shared MiT-B2 Stages 1~4" : "Shared Res-Conv Blocks L1~L4",
          role: "提取 T2 对齐的四级特征金字塔。",
        },
        {
          id: "fusion",
          lane: 2,
          y: 186,
          h: 112,
          kind: "neck",
          title: isCf ? "四尺度可学习特征差分模块" : "Nested Siamese 密集跳跃网格",
          sub: isCf
            ? "Dᵢ = Conv3×3(Concat(F₁ⁱ, F₂ⁱ, |F₁ⁱ−F₂ⁱ|))"
            : "T1⊕T2 多层级嵌套密集重连 X⁰,¹ ~ X⁰,⁴",
          shape: isCf ? `4 × ${fmtCHW(256, h4, h4)}` : `4 × ${fmtCHW(64, H, H)}`,
          stride: isCf ? "1/4 多尺度差分汇聚" : "1× 密集多深度特征",
          ops: isCf
            ? "4 × DiffBlock + LinearProj(256) + Upsample(1/4)"
            : "Nested Dense Skip Concat([T1, T2, Up])",
          role: isCf
            ? "不仅计算绝对差 |F₁−F₂|，还拼接两期原始上下文让网络自主判别「从什么变成了什么」。"
            : "在每一级跳跃连接处同步融合前后两期特征，最大限度保留细小变化图斑的轮廓锐度。",
        },
        {
          id: "head",
          lane: 3,
          y: 192,
          h: 102,
          kind: "head",
          title: isCf ? "多尺度 MLP 变化解码头" : "ECAM 集成通道注意力头",
          sub: isCf ? "Concat(1024) → Fuse → 4× 上采样" : "通道注意力自适应加权四组浅深输出",
          shape: fmtCHW(cdClasses, H, H),
          stride: "1× 像素级变化概率",
          ops: isCf
            ? `Conv1×1(1024→256) + Conv1×1(→${cdClasses}) + 4×Up`
            : `ECAM(256ch) + Conv1×1(256→${cdClasses})`,
          role: "综合多尺度变化证据，输出无空洞、边缘贴合的像素级变化概率图。",
        },
        {
          id: "out",
          lane: 4,
          y: 192,
          h: 102,
          kind: "output",
          title: "变化掩膜监督 & 矢量化",
          sub: "0.65 CE + 0.35 Dice → GeoJSON",
          shape: `Change Mask [${H}×${H}]`,
          stride: "WGS84 变化图斑",
          ops: "CE + Dice → Valid Overlap Masking → Polygonize",
          role: "输出变化检测矢量要素。",
        },
      ],
      edges: [
        { from: "in_t1", to: "enc1" },
        { from: "in_t2", to: "enc2" },
        { from: "enc1", to: "enc2", dir: "v", label: "权重共享" },
        { from: "enc1", to: "fusion", label: "F₁¹~F₁⁴" },
        { from: "enc2", to: "fusion", label: "F₂¹~F₂⁴" },
        { from: "fusion", to: "head" },
        { from: "head", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 10. 遥感场景分类家族 (convnextv2_tiny, swinv2_small & classification plugins)
  // ---------------------------------------------------------------------------
  if (taskType === "classification") {
    const isSwin = lowId.includes("swin") || lowId.includes("vit");
    const clsCount = Math.max(2, K);
    return {
      paramsEst: isSwin ? "49.6M" : "28.6M",
      flopsEst: `${(((isSwin ? 11.5 : 4.5) * (H / 256) * (H / 256))).toFixed(1)} GFLOPs`,
      backboneName: isSwin ? "Swin-Transformer-V2 Small" : "ConvNeXt-V2 Tiny (with GRN)",
      headName: "Global Avg Pool + LayerNorm + 场景分类头",
      lossSummary: "CrossEntropyLoss (单场景分类) / BCEWithLogitsLoss (多标签筛查)",
      highlights: isSwin
        ? [
            "采用 Scaled Cosine Attention 与对数空间连续相对位置偏置 (Log-CPB)，跨不同格网分辨率迁移极稳健",
            "擅长捕获机场跑道构型、港口码头排布、光伏电站阵列、工业园区等宏观空间结构关系",
            "推理阶段直接为样本工程责任格回填对应场景分类标签 ID",
          ]
        : [
            "引入 GRN (Global Response Normalization 全局响应归一化)，增强通道间特征竞争，防止特征坍缩",
            "纯卷积归纳偏置在小样本（几十至几百个责任格）遥感场景分类中极难过拟合，收敛速度极快",
            "原生支持 8-bit RGB 与 16-bit 多波段格网切片，适合大范围场景初筛与云雪/模糊数据质检",
          ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "责任格网场景切片",
          sub: `${bitLabel} · 格网级标签`,
          shape: fmtCHW(C, H, H),
          stride: "1×",
          ops: `Patchify Stem 4×4 s=4 (${C} → 96ch)`,
          role: "每个样本工程责任格切片对应一个或多个宏观遥感场景类别。",
        },
        {
          id: "st12",
          lane: 1,
          y: 118,
          h: 94,
          kind: "backbone",
          title: isSwin ? "Swin-V2 Stage 1 & 2" : "ConvNeXt-V2 Stage 1 & 2",
          sub: isSwin ? "Cosine W-MSA / SW-MSA (96→192ch)" : "7×7 DWConv + GRN ×[3, 3] (96→192ch)",
          shape: fmtCHW(192, h8, h8),
          stride: "1/4 → 1/8",
          ops: isSwin ? "SwinV2Block(96)×2 → PatchMerge → (192)×2" : "ConvNeXtV2Block(96)×3 → Down → (192)×3",
          role: "提取格网内的基础地物纹理密度（建筑密度、水网纹理、植被覆盖度）。",
        },
        {
          id: "st34",
          lane: 1,
          y: 256,
          h: 98,
          kind: "backbone",
          title: isSwin ? "Swin-V2 Stage 3 & 4" : "ConvNeXt-V2 Stage 3 & 4",
          sub: isSwin ? "深层窗口注意力 ×[18, 2] (384→768ch)" : "深层 GRN 残差块 ×[9, 3] (384→768ch)",
          shape: fmtCHW(768, h32, h32),
          stride: "1/16 → 1/32",
          ops: isSwin ? "SwinV2Block(384)×18 → PatchMerge → (768)×2" : "ConvNeXtV2Block(384)×9 → Down → (768)×3",
          role: "聚合全格网宏观空间布局构型特征，区分商业区、工业园、机场、港区、农田等高级场景概念。",
        },
        {
          id: "pool",
          lane: 2,
          y: 196,
          h: 92,
          kind: "neck",
          title: "全局空间池化与归一化",
          sub: "GlobalAvgPool2d + LayerNorm(768)",
          shape: `[B, 768]`,
          stride: "全局特征向量",
          ops: `Mean(dim=[-2, -1]) [${h32}×${h32} → 1×1] + LayerNorm`,
          role: "将二维空间特征图浓缩为旋转/平移不变的 768 维场景表征嵌入向量。",
        },
        {
          id: "head",
          lane: 3,
          y: 196,
          h: 92,
          kind: "head",
          title: "线性场景分类预测头",
          sub: `Linear(768 → ${clsCount})`,
          shape: `[B, ${clsCount}]`,
          stride: "类别概率分布",
          ops: `Dropout(0.1) + Linear(768, ${clsCount})`,
          role: `输出 ${clsCount} 个候选遥感场景类别的 Logits 与 Softmax 置信度。`,
        },
        {
          id: "out",
          lane: 4,
          y: 196,
          h: 92,
          kind: "output",
          title: "Top-1 判读 & 责任格回填",
          sub: "CrossEntropy · 自动标记格网场景",
          shape: `Scene Class ID`,
          stride: "格网级场景属性",
          ops: "Argmax / Threshold → cell.class_ids",
          role: "推理时直接为样本工程责任格打上场景标签，或生成全数据集格网级专题筛查图。",
        },
      ],
      edges: [
        { from: "in", to: "st12" },
        { from: "st12", to: "st34", dir: "v" },
        { from: "st34", to: "pool" },
        { from: "pool", to: "head" },
        { from: "head", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 11. 预置通用基座模型 (SAM 2.1 / FTW 耕地基座 / CVA-SAM2)
  // ---------------------------------------------------------------------------
  if (taskType === "foundation" || lowId.includes("sam2") || lowId.includes("ftw")) {
    const isFtw = lowId.includes("ftw");
    return {
      paramsEst: isFtw ? "13.2M" : "80.8M",
      flopsEst: isFtw ? "18.4 GFLOPs" : "142.0 GFLOPs",
      backboneName: isFtw ? "EfficientNet-B3 (双时相/四波段耕地基座)" : "SAM 2.1 Hiera-Base+ ViT Encoder",
      headName: isFtw ? "3-Class Interior/Boundary/Bg UNet Decoder" : "Prompt Encoder + Two-Way Mask Decoder",
      lossSummary: "预置零样本/跨国遥感预训练权重（无需训练直接 ✨AI 提取）",
      highlights: isFtw
        ? [
            "基于全球 24 国 Fields of The World (FTW) 多光谱耕地数据集预训练，原生输出地块内部、地块边界与背景三通道",
            "天然具备地块边界剥离防粘连能力，极其适合 0.5m~10m 光学与多光谱农田图斑快速冷启动提取",
          ]
        : [
            "Meta SAM 2.1 Hiera 分层视觉基座配合自适应网格点提示生成器，无需事先训练即可零样本分割任意规整地物",
            "内置 IoU 质量打分头与形态学多边形化后处理，为新样本工程提供极速冷启动辅助标注",
          ],
      nodes: [
        {
          id: "in",
          lane: 0,
          y: 196,
          h: 92,
          kind: "input",
          title: "当前责任格底图窗口",
          sub: isFtw ? "RGB / 4波段多光谱 GeoTIFF" : "实时重采样切片 + 网格点提示",
          shape: fmtCHW(isFtw ? 4 : 3, H, H),
          stride: "1×",
          ops: isFtw ? "Percentile Stretch & Band Align" : "Image Normalize + Auto Point Grid",
          role: "点击样本工具栏 ✨AI 按钮时实时裁剪当前责任格影像送入 ib-modules (:7609)。",
        },
        {
          id: "enc",
          lane: 1,
          y: 196,
          h: 96,
          kind: "backbone",
          title: isFtw ? "EfficientNet-B3 编码器" : "Hiera-Base+ 分层 ViT 编码器",
          sub: isFtw ? "MBConv + SE 通道注意力" : "多尺度窗口与全局注意力图像嵌入",
          shape: fmtCHW(256, h16, h16),
          stride: "1/4 ~ 1/16 多尺度",
          ops: isFtw ? "EfficientNet-B3 Stages 1~5" : "Hiera ViT + FPN Neck [256ch]",
          role: "提取高泛化性零样本遥感视觉特征嵌入。",
        },
        {
          id: "prompt",
          lane: 2,
          y: 196,
          h: 96,
          kind: "neck",
          title: isFtw ? "UNet 多尺度跳跃融合层" : "Prompt & 双向交叉注意力",
          sub: isFtw ? "融合浅层田埂与深层农田语义" : "Prompt Tokens ↔ Image Embedding 交互",
          shape: isFtw ? fmtCHW(64, H, H) : "[Prompts, 256] ↔ [256, 64, 64]",
          stride: "零样本空间对齐",
          ops: isFtw ? "UNet UpBlocks ×4" : "Two-Way Transformer (Token↔Image ×2)",
          role: isFtw ? "恢复至原分辨率农田边缘特征。" : "每个空间提示点自动聚焦其所在的完整独立地物实例。",
        },
        {
          id: "head",
          lane: 3,
          y: 196,
          h: 96,
          kind: "head",
          title: isFtw ? "三分类内部/边界解码头" : "多候选掩膜头 + IoU 评分头",
          sub: isFtw ? "[背景, 耕地内部, 耕地边界]" : "输出实例掩膜与预测 IoU 置信度",
          shape: isFtw ? fmtCHW(3, H, H) : "[N_inst, H, W] + IoU Score",
          stride: "实例级掩膜",
          ops: isFtw ? "Conv1×1(64 → 3) + Softmax" : "TransposedConv Upsample + Hypernetwork MLP",
          role: isFtw ? "利用边界通道切开紧密相邻地块。" : "自动筛选高 IoU 得分且互不重叠的独立地物实例掩膜。",
        },
        {
          id: "out",
          lane: 4,
          y: 196,
          h: 96,
          kind: "output",
          title: "拓扑闭合矢量化回填",
          sub: "Douglas-Peucker 化简 → 责任格图斑",
          shape: "WGS84 Polygon 要素集",
          stride: "直接写入样本工程",
          ops: "Contour Extract + Simplify + EPSG:4326 Project",
          role: "毫秒级回填至三维地球当前选中责任格，作业员可直接用 E/M/X 键微调后生成高质量训练集！",
        },
      ],
      edges: [
        { from: "in", to: "enc" },
        { from: "enc", to: "prompt" },
        { from: "prompt", to: "head" },
        { from: "head", to: "out" },
      ],
    };
  }

  // ---------------------------------------------------------------------------
  // 12. 动态插件模型通用自适应拓扑图 (model-plugins: SMP / Custom PyTorch)
  // ---------------------------------------------------------------------------
  return {
    paramsEst: "Plugin Dynamic",
    flopsEst: "依自定义层而定",
    backboneName: `${archSpec?.family || "Custom Plugin"} (${archId})`,
    headName: `Task Head (${taskType})`,
    lossSummary:
      taskType === "detection"
        ? "Detection Focal / Box Loss"
        : "0.7 × CrossEntropy + 0.3 × Multi-Class Dice (ignore=255)",
    highlights: [
      `该架构通过 model-plugins 插件机制动态注册（来源: ${archSpec?.source_kind || "PLUGIN"}，引擎: ${engineKind}）`,
      `自动接入 ib-modules 统一遥感数据加载器（支持 ${supports16b ? "16-bit 多波段 GeoTIFF 与 " : ""}8-bit 标准切片及遥感 8 向几何增强）`,
      "训练产出的最佳权重统一封装为 ib_checkpoint_v1 自包含格式，一键发布后由 :7609 推理服务自动热加载",
    ],
    nodes: [
      {
        id: "in",
        lane: 0,
        y: 196,
        h: 92,
        kind: "input",
        title: "标准化样本集切片输入",
        sub: `${bitLabel} · 遥感增强流水线`,
        shape: fmtCHW(C, H, H),
        stride: "1×",
        ops: `SampleSet DataLoader (${C}ch, ${H}×${H})`,
        role: "由 ib-modules 统一读取 sample_set_manifest.json 并完成波段归一化与增强。",
      },
      {
        id: "enc_low",
        lane: 1,
        y: 122,
        h: 92,
        kind: "backbone",
        title: "插件骨干浅层特征提取",
        sub: `${archSpec?.family || "Custom Backbone"} · 浅中层`,
        shape: fmtCHW(128, h4, h4),
        stride: "1/2 ~ 1/4",
        ops: "Plugin Encoder Stem & Early Stages",
        role: "提取高空间分辨率局部几何边缘与纹理特征。",
      },
      {
        id: "enc_high",
        lane: 1,
        y: 262,
        h: 92,
        kind: "backbone",
        title: "插件骨干深层语义编码",
        sub: "高层大感受野特征表征",
        shape: fmtCHW(512, h16, h16),
        stride: "1/16 ~ 1/32",
        ops: "Plugin Deep Feature Stages",
        role: "提取类别判别深层语义特征。",
      },
      {
        id: "neck",
        lane: 2,
        y: 192,
        h: 100,
        kind: "neck",
        title: "多尺度特征聚合 / 解码层",
        sub: "跳跃连接与空间上采样恢复",
        shape: fmtCHW(128, h2, h2),
        stride: "多尺度特征融合",
        ops: "Feature Fusion / Skip Decoder",
        role: "融合浅层边缘与深层语义信息。",
      },
      {
        id: "head",
        lane: 3,
        y: 192,
        h: 100,
        kind: "head",
        title: `自定义任务预测头 (${archSpec?.primary_metric || "mIoU"})`,
        sub: `适配样本集 ${K} 个业务类别`,
        shape: fmtCHW(segClasses, H, H),
        stride: "1× 预测输出",
        ops: `Task Output Projection (num_classes=${segClasses})`,
        role: "根据绑定样本集的实际前景类别数动态初始化最终输出通道。",
      },
      {
        id: "out",
        lane: 4,
        y: 192,
        h: 100,
        kind: "output",
        title: "ib_checkpoint_v1 & 矢量解译",
        sub: "最优权重自动校验 + 热加载推理",
        shape: "best.pt → GeoJSON",
        stride: "训练/解译全闭环",
        ops: "Loss Backprop + Evaluator + Mosaic Inferencer",
        role: "与内置模型享受完全一致的实时曲线监控、验证对比图生成与一键模型发布能力。",
      },
    ],
    edges: [
      { from: "in", to: "enc_low" },
      { from: "enc_low", to: "enc_high", dir: "v" },
      { from: "enc_low", to: "neck", label: "Skip" },
      { from: "enc_high", to: "neck" },
      { from: "neck", to: "head" },
      { from: "head", to: "out" },
    ],
  };
}

/**
 * 将拓扑蓝图渲染为高锐度、适配 Primer 深/浅双主题的纯矢量 SVG 字符串
 */
export function renderTopologySvgMarkup(blueprint, selectedNodeId = null) {
  const nodes = blueprint.nodes || [];
  const edges = blueprint.edges || [];
  const nodeById = new Map(nodes.map((n) => [n.id, n]));

  const maxBottom = nodes.reduce((mx, n) => Math.max(mx, n.y + (n.h || 88)), 460);
  const svgW = 1282;
  const svgH = Math.max(500, maxBottom + 36);

  // 1. 泳道背景列与顶部阶段标题
  const lanesHtml = STAGE_LANES.map(
    (ln, idx) => `
      <g class="topo-lane">
        <rect x="${ln.x - 8}" y="14" width="${ln.w + 16}" height="${svgH - 28}" class="topo-lane-bg" />
        <rect x="${ln.x - 8}" y="14" width="${ln.w + 16}" height="28" class="topo-lane-head" />
        <text x="${ln.x}" y="32" class="topo-lane-title">${idx + 1}. ${escSvg(ln.label)}</text>
      </g>
    `
  ).join("");

  // 2. 有向连接线（支持水平跨列三次贝塞尔曲线与同列垂直级联箭头）
  const edgesHtml = edges
    .map((e, idx) => {
      const s = nodeById.get(e.from);
      const t = nodeById.get(e.to);
      if (!s || !t) return "";
      const sLane = STAGE_LANES[s.lane] || STAGE_LANES[0];
      const tLane = STAGE_LANES[t.lane] || STAGE_LANES[0];
      const sh = s.h || 88;
      const th = t.h || 88;
      const isHi = selectedNodeId && (e.from === selectedNodeId || e.to === selectedNodeId);

      let pathD = "";
      let lx = 0;
      let ly = 0;

      if (e.dir === "v" || s.lane === t.lane) {
        const x = sLane.x + sLane.w * 0.5;
        const goingDown = t.y >= s.y;
        const y1 = goingDown ? s.y + sh : s.y;
        const y2 = goingDown ? t.y - 4 : t.y + th + 4;
        pathD = `M ${x} ${y1} L ${x} ${y2}`;
        lx = x + 8;
        ly = (y1 + y2) * 0.5 + 3;
      } else {
        const x1 = sLane.x + sLane.w;
        const y1 = s.y + sh * 0.5;
        const x2 = tLane.x - 4;
        const y2 = t.y + th * 0.5;
        const dx = Math.max(24, (x2 - x1) * 0.52);
        pathD = `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
        lx = (x1 + x2) * 0.5;
        ly = (y1 + y2) * 0.5 - 6;
      }

      const marker = isHi ? "url(#topo-arrow-hi)" : "url(#topo-arrow)";
      const labelHtml = e.label
        ? `<g class="topo-edge-label-g">
             <text x="${lx}" y="${ly}" text-anchor="${
               e.dir === "v" ? "start" : "middle"
             }" class="topo-edge-label ${isHi ? "is-hi" : ""}">${escSvg(e.label)}</text>
           </g>`
        : "";

      return `
        <g class="topo-edge-g" data-from="${escSvg(e.from)}" data-to="${escSvg(e.to)}" data-edge-idx="${idx}">
          <path d="${pathD}" class="topo-edge ${isHi ? "is-hi" : ""}" marker-end="${marker}" />
          ${labelHtml}
        </g>
      `;
    })
    .join("");

  // 3. 模块节点卡片（严格直角 rx=0，配备 clipPath 防止任何长公式溢出外框）
  const clipDefsHtml = nodes
    .map((n, idx) => {
      const ln = STAGE_LANES[n.lane] || STAGE_LANES[0];
      return `<clipPath id="topo-clip-${idx}"><rect x="${ln.x + 5}" y="${n.y + 2}" width="${
        ln.w - 11
      }" height="${(n.h || 88) - 4}" /></clipPath>`;
    })
    .join("");

  const nodesHtml = nodes
    .map((n, idx) => {
      const ln = STAGE_LANES[n.lane] || STAGE_LANES[0];
      const x = ln.x;
      const y = n.y;
      const w = ln.w;
      const h = n.h || 88;
      const isSel = n.id === selectedNodeId;
      const pillY = y + h - 25;
      const pillW = w - 20;

      return `
        <g class="topo-node kind-${escSvg(n.kind || "backbone")} ${isSel ? "is-selected" : ""}"
           data-node-id="${escSvg(n.id)}" tabindex="0" role="button" aria-label="${escSvg(n.title)}">
          <rect x="${x}" y="${y}" width="${w}" height="${h}" rx="0" ry="0" class="topo-node-box" />
          <rect x="${x}" y="${y}" width="3.5" height="${h}" rx="0" ry="0" class="topo-node-bar" />
          <g clip-path="url(#topo-clip-${idx})">
            <text x="${x + 11}" y="${y + 20}" class="topo-node-title">${escSvg(n.title)}</text>
            <text x="${x + 11}" y="${y + 38}" class="topo-node-sub">${escSvg(n.sub)}</text>
            <rect x="${x + 10}" y="${pillY}" width="${pillW}" height="18" rx="0" ry="0" class="topo-shape-pill" />
            <text x="${x + 16}" y="${pillY + 12.5}" class="topo-shape-text">${escSvg(n.shape)}</text>
          </g>
        </g>
      `;
    })
    .join("");

  return `
    <svg class="tr-topo-svg" viewBox="0 0 ${svgW} ${svgH}" width="${svgW}" height="${svgH}" xmlns="http://www.w3.org/2000/svg">
      <defs>
        ${clipDefsHtml}
        <pattern id="topo-tech-grid" width="24" height="24" patternUnits="userSpaceOnUse">
          <path d="M 24 0 L 0 0 0 24" fill="none" class="topo-grid-line" stroke-width="0.6" />
        </pattern>
        <marker id="topo-arrow" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto-start-reverse">
          <path d="M 0 1.5 L 9 5 L 0 8.5 z" class="topo-arrow-path" />
        </marker>
        <marker id="topo-arrow-hi" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
          <path d="M 0 1.2 L 9.2 5 L 0 8.8 z" class="topo-arrow-hi-path" />
        </marker>
      </defs>
      <rect x="0" y="0" width="${svgW}" height="${svgH}" fill="url(#topo-tech-grid)" />
      ${lanesHtml}
      <g class="topo-edges-layer">${edgesHtml}</g>
      <g class="topo-nodes-layer">${nodesHtml}</g>
    </svg>
  `;
}
