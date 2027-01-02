use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::{CatalogError, DatasetLabelClass};

fn default_arch_family() -> String {
    "Custom Architecture".into()
}

fn default_arch_metric() -> String {
    "mIoU".into()
}

fn default_arch_engine_kind() -> String {
    "pytorch".into()
}

fn default_arch_source_kind() -> String {
    "BUILTIN".into()
}

fn default_arch_patch_size() -> i32 {
    512
}

fn default_arch_batch_size() -> i32 {
    8
}

fn default_arch_epochs() -> i32 {
    30
}

fn default_arch_lr() -> f64 {
    5e-4
}

fn default_arch_vram_gb() -> f64 {
    4.0
}

/// 遥感主流 AI 模型架构描述元数据（由 `cangling-catalog` 与 `ib-modules` 共享统一的 `arch_id` 命名契约）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteSensingModelArchSpec {
    pub arch_id: String,
    pub name: String,
    #[serde(default = "default_arch_family")]
    pub family: String,
    pub task_type: String,
    #[serde(default = "default_arch_metric")]
    pub primary_metric: String,
    #[serde(default = "default_arch_engine_kind")]
    pub engine_kind: String,
    #[serde(default = "default_arch_source_kind")]
    pub source_kind: String,
    #[serde(default)]
    pub supports_multiband_16bit: bool,
    #[serde(default)]
    pub supports_obb: bool,
    #[serde(default = "default_arch_patch_size")]
    pub recommended_patch_size: i32,
    #[serde(default = "default_arch_batch_size")]
    pub recommended_batch_size: i32,
    #[serde(default = "default_arch_epochs")]
    pub recommended_epochs: i32,
    #[serde(default = "default_arch_lr")]
    pub recommended_lr: f64,
    #[serde(default = "default_arch_vram_gb")]
    pub min_vram_gb: f64,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

pub fn primary_metric_for_task(task_type: &str) -> &'static str {
    match task_type {
        "detection" => "mAP50",
        "change_detection" => "F1_change",
        "classification" => "Top1_Acc",
        _ => "mIoU",
    }
}

/// 返回平台四大遥感监督任务分类下的标准候选模型架构矩阵
pub fn builtin_remote_sensing_model_catalog() -> Vec<RemoteSensingModelArchSpec> {
    vec![
        // 1. 地物语义与地块实例分割 (segmentation)
        RemoteSensingModelArchSpec {
            arch_id: "segformer_b2".into(),
            name: "SegFormer-B2 (分层 Transformer 分割)".into(),
            family: "Transformer Segmentation".into(),
            task_type: "segmentation".into(),
            primary_metric: "mIoU".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 512,
            recommended_batch_size: 8,
            recommended_epochs: 30,
            recommended_lr: 6e-4,
            min_vram_gb: 4.0,
            summary: "无位置编码分层视觉 Transformer + 轻量全 MLP 解码器，天然适配 512~1024 多尺寸遥感切片，对建筑物、道路、水网与大范围 LULC 收敛快且显存友好。".into(),
            tags: vec!["推荐主力".into(), "多尺度".into(), "支持多波段".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "unetpp_convnext_dual".into(),
            name: "UNet++ ConvNeXt (地块边界防粘连双头)".into(),
            family: "Boundary-Aware CNN".into(),
            task_type: "segmentation".into(),
            primary_metric: "mIoU".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 512,
            recommended_batch_size: 8,
            recommended_epochs: 35,
            recommended_lr: 5e-4,
            min_vram_gb: 4.5,
            summary: "密集跳跃连接 UNet++ 搭配现代化 ConvNeXt 编码器，同时监督语义掩膜 (masks/) 与地块边缘 (boundaries/)，有效拆分紧密相邻的耕地地块与密集房屋，原生支持 16-bit 多光谱。".into(),
            tags: vec!["耕地/地块首选".into(), "防粘连双头".into(), "16-bit 多光谱".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "upernet_swin_base".into(),
            name: "UPerNet + Swin-Tiny/Base (多尺度金字塔分割)".into(),
            family: "Hierarchical Vision Transformer".into(),
            task_type: "segmentation".into(),
            primary_metric: "mIoU".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 512,
            recommended_batch_size: 4,
            recommended_epochs: 40,
            recommended_lr: 3e-4,
            min_vram_gb: 6.0,
            summary: "移动窗口自注意力编码器 + 统一感知解析金字塔池化头 (PPM + FPN)，适合复杂城乡复合地物、林草湿精细多类分割。".into(),
            tags: vec!["高精度多类".into(), "金字塔上下文".into(), "支持多波段".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "deeplabv3p_resnet50".into(),
            name: "DeepLabV3+ ResNet50 (空洞空间金字塔)".into(),
            family: "Atrous Spatial Pyramid".into(),
            task_type: "segmentation".into(),
            primary_metric: "mIoU".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 512,
            recommended_batch_size: 8,
            recommended_epochs: 30,
            recommended_lr: 8e-4,
            min_vram_gb: 3.5,
            summary: "经典 ASPP 多采样率空洞卷积 + 浅层细节融合解码器，适合水体、洪涝淹没区、光伏板与大棚等规整区域快速训练与边缘部署。".into(),
            tags: vec!["经典稳健".into(), "ONNX 友好".into(), "SAR/光学通用".into()],
        },
        // 2. 有向旋转框与密集小目标检测 (detection) — 含新一代无 NMS 端到端 YOLO26 与经典 YOLO11 / Oriented R-CNN
        RemoteSensingModelArchSpec {
            arch_id: "yolo26m_obb".into(),
            name: "YOLO26m-OBB (无 NMS 端到端有向旋转框检测)".into(),
            family: "End-to-End NMS-Free Oriented Detector".into(),
            task_type: "detection".into(),
            primary_metric: "mAP50".into(),
            engine_kind: "ultralytics_obb".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: false,
            supports_obb: true,
            recommended_patch_size: 640,
            recommended_batch_size: 8,
            recommended_epochs: 50,
            recommended_lr: 1e-3,
            min_vram_gb: 4.5,
            summary: "Ultralytics 新一代端到端无 NMS 有向旋转框架构（一对一匹配头 + ProgLoss/STAL 小目标标签分配 + MuSGD 混合优化），彻底消除密集排列舰船、飞机与车辆的后处理重叠框误删。".into(),
            tags: vec!["新一代主力".into(), "无 NMS 端到端".into(), "旋转框 OBB".into(), "小目标增强".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "yolo26s_obb".into(),
            name: "YOLO26s-OBB (轻量无 NMS 极速旋转框检测)".into(),
            family: "Lightweight NMS-Free Oriented Detector".into(),
            task_type: "detection".into(),
            primary_metric: "mAP50".into(),
            engine_kind: "ultralytics_obb".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: false,
            supports_obb: true,
            recommended_patch_size: 640,
            recommended_batch_size: 16,
            recommended_epochs: 50,
            recommended_lr: 1.5e-3,
            min_vram_gb: 3.0,
            summary: "移除 DFL 分布焦点分支并采用无 NMS 端到端直接解码，边缘与单卡滑窗推理吞吐率大幅提升，适合省域/港区海量切片快速旋转目标普查。".into(),
            tags: vec!["轻量极速".into(), "无 NMS 端到端".into(), "旋转框 OBB".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "yolo26m_hbb".into(),
            name: "YOLO26m-HBB (无 NMS 端到端水平正框目标检测)".into(),
            family: "End-to-End Horizontal Detector".into(),
            task_type: "detection".into(),
            primary_metric: "mAP50".into(),
            engine_kind: "ultralytics_hbb".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: false,
            supports_obb: false,
            recommended_patch_size: 640,
            recommended_batch_size: 8,
            recommended_epochs: 50,
            recommended_lr: 1e-3,
            min_vram_gb: 4.0,
            summary: "新一代无 NMS 端到端水平正框检测器，配合 STAL 小目标感知分配策略，在油气储罐、铁塔、变电站、光伏阵区等密集设施检测中召回率与导出兼容性俱佳。".into(),
            tags: vec!["新一代主力".into(), "无 NMS 端到端".into(), "水平正框 HBB".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "yolo11m_obb".into(),
            name: "YOLO11m-OBB (有向旋转框实时检测)".into(),
            family: "Single-Stage Oriented Detector".into(),
            task_type: "detection".into(),
            primary_metric: "mAP50".into(),
            engine_kind: "ultralytics_obb".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: false,
            supports_obb: true,
            recommended_patch_size: 640,
            recommended_batch_size: 8,
            recommended_epochs: 50,
            recommended_lr: 1e-3,
            min_vram_gb: 4.5,
            summary: "原生读取归一化四顶点旋转框标签，带角度分支与 ProbIoU 旋转损失，专为港口舰船、机场飞机、密集车辆、桥梁等任意朝向遥感目标设计。".into(),
            tags: vec!["经典主力".into(), "旋转框 OBB".into(), "高速收敛".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "yolo11s_obb".into(),
            name: "YOLO11s-OBB (轻量高速旋转框检测)".into(),
            family: "Lightweight Oriented Detector".into(),
            task_type: "detection".into(),
            primary_metric: "mAP50".into(),
            engine_kind: "ultralytics_obb".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: false,
            supports_obb: true,
            recommended_patch_size: 640,
            recommended_batch_size: 16,
            recommended_epochs: 50,
            recommended_lr: 1.5e-3,
            min_vram_gb: 3.0,
            summary: "极低显存开销与超高滑窗吞吐率，适合超大区域全图舰船、储罐、风力发电机快速普查解译。".into(),
            tags: vec!["轻量极速".into(), "旋转框 OBB".into(), "大范围普查".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "yolo11m_hbb".into(),
            name: "YOLO11m-HBB (标准水平正框目标检测)".into(),
            family: "Horizontal Object Detector".into(),
            task_type: "detection".into(),
            primary_metric: "mAP50".into(),
            engine_kind: "ultralytics_hbb".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: false,
            supports_obb: false,
            recommended_patch_size: 640,
            recommended_batch_size: 8,
            recommended_epochs: 50,
            recommended_lr: 1e-3,
            min_vram_gb: 4.0,
            summary: "面向无需区分方向角的设施目标（油气储罐、球场、变电站、铁塔、独立建筑），训练稳定且推理后处理极简。".into(),
            tags: vec!["水平正框 HBB".into(), "通用设施检测".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "oriented_rcnn_r50".into(),
            name: "Oriented R-CNN ResNet50-FPN (两阶段高精度旋转检测)".into(),
            family: "Two-Stage Oriented RPN".into(),
            task_type: "detection".into(),
            primary_metric: "mAP50".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: false,
            supports_obb: true,
            recommended_patch_size: 800,
            recommended_batch_size: 4,
            recommended_epochs: 36,
            recommended_lr: 5e-4,
            min_vram_gb: 6.0,
            summary: "采用中点偏移有向 RPN 与旋转 RoIAlign，消除角度周期边界突变，在高分卫片与 SAR 复杂岸线强杂波背景下虚警率极低。".into(),
            tags: vec!["两阶段高精度".into(), "抗 SAR 杂波".into(), "旋转框 OBB".into()],
        },
        // 3. 双时相变化检测 (change_detection)
        RemoteSensingModelArchSpec {
            arch_id: "bit_resnet34".into(),
            name: "BIT (双时相语义 Token Transformer)".into(),
            family: "Bi-Temporal Image Transformer".into(),
            task_type: "change_detection".into(),
            primary_metric: "F1_change".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 512,
            recommended_batch_size: 8,
            recommended_epochs: 40,
            recommended_lr: 5e-4,
            min_vram_gb: 4.0,
            summary: "将前期 T1 与后期 T2 特征图压缩为紧凑语义 Token 建模跨期上下文关系，能显著抑制季节物候、太阳高度角与传感器色调差异带来的伪变化。".into(),
            tags: vec!["推荐主力".into(), "抗物候伪变化".into(), "违建/耕地巡查".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "changeformer_b2".into(),
            name: "ChangeFormer-B2 (孪生分层 Transformer 变化检测)".into(),
            family: "Siamese Transformer".into(),
            task_type: "change_detection".into(),
            primary_metric: "F1_change".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 512,
            recommended_batch_size: 6,
            recommended_epochs: 45,
            recommended_lr: 4e-4,
            min_vram_gb: 5.5,
            summary: "共享权重孪生分层 Transformer 编码器配合多尺度特征差分融合解码器，对新增建筑拆建、矿山越界与林地砍伐边缘刻画清晰。".into(),
            tags: vec!["孪生 Transformer".into(), "边界锐利".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "snunet_cd".into(),
            name: "SNUNet-CD (密集跳跃连接孪生变化网络)".into(),
            family: "Dense Siamese UNet".into(),
            task_type: "change_detection".into(),
            primary_metric: "F1_change".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 512,
            recommended_batch_size: 8,
            recommended_epochs: 40,
            recommended_lr: 6e-4,
            min_vram_gb: 4.0,
            summary: "结合孪生网络与 NestedUNet 通道注意力机制，深层保留高频空间定位信息，对零星细小违建与道路硬化变化敏感度高。".into(),
            tags: vec!["细小变化敏感".into(), "快速推理".into()],
        },
        // 4. 遥感场景分类与格网筛查 (classification)
        RemoteSensingModelArchSpec {
            arch_id: "convnextv2_tiny".into(),
            name: "ConvNeXt-V2 Tiny (格网场景分类)".into(),
            family: "Modern Pure ConvNet".into(),
            task_type: "classification".into(),
            primary_metric: "Top1_Acc".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 256,
            recommended_batch_size: 16,
            recommended_epochs: 30,
            recommended_lr: 5e-4,
            min_vram_gb: 2.5,
            summary: "引入全局响应归一化 (GRN) 的纯卷积骨干，原生支持单标签与多标签格网分类，小样本极难过拟合，适合大范围网格初筛与云雪质检。".into(),
            tags: vec!["推荐主力".into(), "单/多标签通用".into(), "小样本稳健".into()],
        },
        RemoteSensingModelArchSpec {
            arch_id: "swinv2_small".into(),
            name: "Swin-Transformer-V2 Small (宏观结构场景分类)".into(),
            family: "Window Self-Attention".into(),
            task_type: "classification".into(),
            primary_metric: "Top1_Acc".into(),
            engine_kind: "pytorch".into(),
            source_kind: "BUILTIN".into(),
            supports_multiband_16bit: true,
            supports_obb: false,
            recommended_patch_size: 256,
            recommended_batch_size: 16,
            recommended_epochs: 35,
            recommended_lr: 3e-4,
            min_vram_gb: 3.5,
            summary: "长程空间构型感知出色，适合机场、港区、工业园区、光伏电站、居民区等复杂空间排布场景识别。".into(),
            tags: vec!["复杂设施场景".into(), "单/多标签通用".into()],
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleSet {
    pub sample_set_id: Uuid,
    pub code: String,
    pub version: i32,
    pub name: String,
    pub description: Option<String>,
    pub source_project_id: Option<Uuid>,
    pub source_project_code: Option<String>,
    pub source_project_name: Option<String>,
    pub task_type: String,
    pub channel_mode: String,
    pub band_count: i32,
    pub band_names: Vec<String>,
    pub patch_size: i32,
    pub overlap: i32,
    pub target_gsd_m: Option<f64>,
    pub label_classes: Vec<DatasetLabelClass>,
    pub split_counts: Value,
    pub class_stats: Value,
    pub storage_path: String,
    pub archive_zip_path: Option<String>,
    pub total_size_bytes: i64,
    pub patch_count: i32,
    pub manifest_sha256: Option<String>,
    pub status: String,
    pub progress_pct: f64,
    pub error_message: Option<String>,
    pub is_public: bool,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub can_manage: bool,
    #[serde(default)]
    pub can_reference: bool,
    #[serde(default)]
    pub can_download: bool,
    #[serde(default)]
    pub grant_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSampleSetRecordInput {
    pub code: String,
    pub version: Option<i32>,
    pub name: String,
    pub description: Option<String>,
    pub source_project_id: Option<Uuid>,
    pub source_project_code: Option<String>,
    pub source_project_name: Option<String>,
    pub task_type: String,
    pub channel_mode: String,
    pub band_count: i32,
    pub band_names: Vec<String>,
    pub patch_size: i32,
    pub overlap: i32,
    pub target_gsd_m: Option<f64>,
    pub label_classes: Vec<DatasetLabelClass>,
    pub storage_path: String,
    pub is_public: bool,
    pub created_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SampleSetGrant {
    pub grant_id: Uuid,
    pub sample_set_id: Uuid,
    pub grant_type: String,
    pub grantee_username: Option<String>,
    pub grantee_project_id: Option<Uuid>,
    pub grantee_project_code: Option<String>,
    pub grantee_project_name: Option<String>,
    pub can_download: bool,
    pub note: Option<String>,
    pub granted_by: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertSampleSetGrantInput {
    pub grant_type: String,
    pub grantee_username: Option<String>,
    pub grantee_project_id: Option<Uuid>,
    pub can_download: bool,
    pub note: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingProject {
    pub training_project_id: Uuid,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub task_type: String,
    pub sample_set_id: Option<Uuid>,
    pub sample_set_code: Option<String>,
    pub sample_set_version: Option<i32>,
    pub sample_set_name: Option<String>,
    pub sample_set_patch_count: Option<i32>,
    pub sample_set_storage_path: Option<String>,
    pub default_arch_id: String,
    pub default_hyperparams: Value,
    pub best_run_id: Option<Uuid>,
    pub best_metric_name: Option<String>,
    pub best_metric_value: Option<f64>,
    pub run_count: i64,
    pub active_run_status: Option<String>,
    pub published_model_count: i64,
    pub is_public: bool,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub can_edit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTrainingProjectInput {
    pub code: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub task_type: String,
    pub sample_set_id: Option<Uuid>,
    pub default_arch_id: Option<String>,
    pub default_hyperparams: Option<Value>,
    pub is_public: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateTrainingProjectInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub sample_set_id: Option<Uuid>,
    pub clear_sample_set: Option<bool>,
    pub default_arch_id: Option<String>,
    pub default_hyperparams: Option<Value>,
    pub is_public: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingRun {
    pub run_id: Uuid,
    pub training_project_id: Uuid,
    pub training_project_code: Option<String>,
    pub training_project_name: Option<String>,
    pub run_number: i32,
    pub run_name: Option<String>,
    pub sample_set_id: Option<Uuid>,
    pub sample_set_code_ver: Option<String>,
    pub sample_set_sha256: Option<String>,
    pub task_type: String,
    pub arch_id: String,
    pub pretrained_backbone: Option<String>,
    pub hyperparams: Value,
    pub status: String,
    #[serde(default)]
    pub priority: i32,
    pub worker_id: Option<String>,
    pub gpu_info: Option<String>,
    pub vram_used_mb: Option<i32>,
    pub lease_expires_at: Option<DateTime<Utc>>,
    pub current_epoch: i32,
    pub total_epochs: i32,
    pub progress_pct: f64,
    pub eta_seconds: Option<i32>,
    pub primary_metric_name: String,
    pub best_metric_value: Option<f64>,
    pub best_epoch: Option<i32>,
    pub latest_train_loss: Option<f64>,
    pub latest_val_loss: Option<f64>,
    pub latest_lr: Option<f64>,
    pub metrics_history: Value,
    pub eval_report: Option<Value>,
    pub preview_images: Value,
    pub log_tail: String,
    pub work_dir: Option<String>,
    pub best_checkpoint_path: Option<String>,
    pub last_checkpoint_path: Option<String>,
    pub onnx_path: Option<String>,
    pub weights_sha256: Option<String>,
    pub error_message: Option<String>,
    pub created_by: String,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTrainingRunInput {
    pub run_name: Option<String>,
    pub sample_set_id: Option<Uuid>,
    pub arch_id: Option<String>,
    pub pretrained_backbone: Option<String>,
    pub hyperparams: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiModelRecord {
    pub model_id: Uuid,
    pub code: String,
    pub version: String,
    pub name: String,
    pub description: Option<String>,
    pub source_kind: String,
    pub task_type: String,
    pub arch_id: String,
    pub training_project_id: Option<Uuid>,
    pub training_project_code: Option<String>,
    pub training_run_id: Option<Uuid>,
    pub training_run_number: Option<i32>,
    pub sample_set_id: Option<Uuid>,
    pub input_spec: Value,
    pub label_classes: Vec<DatasetLabelClass>,
    pub metrics_summary: Value,
    pub weights_path: String,
    pub onnx_path: Option<String>,
    pub weights_sha256: Option<String>,
    pub status: String,
    pub is_public: bool,
    pub published_by: String,
    pub published_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishTrainingRunInput {
    pub code: Option<String>,
    pub version: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub default_threshold: Option<f64>,
    pub is_public: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiWorkerNode {
    pub worker_id: String,
    pub hostname: Option<String>,
    pub capabilities: Vec<String>,
    pub device_kind: String,
    pub gpu_name: Option<String>,
    pub vram_total_mb: Option<i32>,
    pub vram_free_mb: Option<i32>,
    pub supported_archs: Vec<String>,
    pub active_run_id: Option<Uuid>,
    pub status: String,
    pub version: Option<String>,
    pub last_heartbeat_at: DateTime<Utc>,
    pub is_online: bool,
    #[serde(default)]
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiWorkerHeartbeatInput {
    pub worker_id: String,
    pub hostname: Option<String>,
    pub capabilities: Option<Vec<String>>,
    pub device_kind: Option<String>,
    pub gpu_name: Option<String>,
    pub vram_total_mb: Option<i32>,
    pub vram_free_mb: Option<i32>,
    pub supported_archs: Option<Vec<String>>,
    #[serde(default)]
    pub architecture_specs: Option<Vec<RemoteSensingModelArchSpec>>,
    pub active_run_id: Option<Uuid>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingRunEventInput {
    pub lease_token: Option<String>,
    pub current_epoch: Option<i32>,
    pub total_epochs: Option<i32>,
    pub progress_pct: Option<f64>,
    pub eta_seconds: Option<i32>,
    pub train_loss: Option<f64>,
    pub val_loss: Option<f64>,
    pub primary_metric_value: Option<f64>,
    pub best_metric_value: Option<f64>,
    pub best_epoch: Option<i32>,
    pub lr: Option<f64>,
    pub vram_used_mb: Option<i32>,
    pub gpu_info: Option<String>,
    pub epoch_point: Option<Value>,
    pub preview_images: Option<Vec<String>>,
    pub log_chunk: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteTrainingRunInput {
    pub lease_token: Option<String>,
    pub status: String, // "COMPLETED" | "FAILED" | "STOPPED"
    pub best_metric_value: Option<f64>,
    pub best_epoch: Option<i32>,
    pub latest_train_loss: Option<f64>,
    pub latest_val_loss: Option<f64>,
    pub eval_report: Option<Value>,
    pub preview_images: Option<Vec<String>>,
    pub best_checkpoint_path: Option<String>,
    pub last_checkpoint_path: Option<String>,
    pub onnx_path: Option<String>,
    pub weights_sha256: Option<String>,
    pub log_chunk: Option<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiInferenceJob {
    pub job_id: Uuid,
    #[serde(default)]
    pub project_id: Option<Uuid>,
    #[serde(default)]
    pub run_number: i32,
    pub dataset_id: Uuid,
    pub dataset_code: Option<String>,
    pub compare_dataset_id: Option<Uuid>,
    pub compare_dataset_code: Option<String>,
    pub model_id: Uuid,
    pub model_code: Option<String>,
    pub model_version: Option<String>,
    pub model_name: Option<String>,
    pub params: Value,
    pub status: String,
    #[serde(default)]
    pub priority: i32,
    pub worker_id: Option<String>,
    pub progress_pct: f64,
    pub processed_tiles: i32,
    pub total_tiles: i32,
    pub detected_count: i32,
    pub result_asset_id: Option<Uuid>,
    pub error_message: Option<String>,
    pub created_by: String,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InferenceProject {
    pub project_id: Uuid,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub dataset_id: Option<Uuid>,
    pub dataset_code: Option<String>,
    pub dataset_name: Option<String>,
    pub compare_dataset_id: Option<Uuid>,
    pub compare_dataset_code: Option<String>,
    pub compare_dataset_name: Option<String>,
    pub default_model_id: Option<Uuid>,
    pub default_model_name: Option<String>,
    pub default_model_version: Option<String>,
    pub aoi_mode: String,
    pub aoi_bbox: Option<[f64; 4]>,
    pub run_count: i64,
    pub asset_count: i64,
    pub latest_status: Option<String>,
    pub created_by: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateInferenceProjectInput {
    pub code: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub dataset_id: Option<Uuid>,
    pub compare_dataset_id: Option<Uuid>,
    pub default_model_id: Option<Uuid>,
    pub aoi_mode: Option<String>,
    pub aoi_bbox: Option<[f64; 4]>,
    pub created_by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateInferenceProjectInput {
    pub name: Option<String>,
    pub description: Option<String>,
    pub dataset_id: Option<Uuid>,
    pub compare_dataset_id: Option<Option<Uuid>>,
    pub default_model_id: Option<Option<Uuid>>,
    pub aoi_mode: Option<String>,
    pub aoi_bbox: Option<Option<[f64; 4]>>,
}

/// 校验并归一化模型/样本集代码标识
pub fn normalize_resource_code(raw: &str, prefix_fallback: &str) -> Result<String, CatalogError> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let mut out = String::with_capacity(trimmed.len().max(16));
    let mut prev_dash = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
            prev_dash = false;
        } else if ch == '-' || ch == ' ' || ch == '.' {
            if !out.is_empty() && !prev_dash {
                out.push('-');
                prev_dash = true;
            }
        }
    }
    let clean = out.trim_matches('-').to_string();
    if clean.is_empty() {
        let short = &Uuid::new_v4().simple().to_string()[..8];
        return Ok(format!("{prefix_fallback}-{short}"));
    }
    if clean.len() > 88 {
        return Ok(clean[..88].trim_end_matches('-').to_string());
    }
    Ok(clean)
}

pub fn hyperparams_from_arch_spec(spec: &RemoteSensingModelArchSpec) -> Value {
    json!({
        "epochs": spec.recommended_epochs,
        "batch_size": spec.recommended_batch_size,
        "lr": spec.recommended_lr,
        "img_size": spec.recommended_patch_size,
        "optimizer": "adamw",
        "scheduler": "cosine",
        "weight_decay": 0.01,
        "amp": true,
        "early_stop_patience": 10,
        "augment_preset": "rs_standard",
        "export_onnx": false
    })
}

pub fn default_hyperparams_for_arch(arch_id: &str) -> Value {
    if let Some(spec) = builtin_remote_sensing_model_catalog()
        .into_iter()
        .find(|m| m.arch_id == arch_id)
    {
        hyperparams_from_arch_spec(&spec)
    } else {
        json!({
            "epochs": 30,
            "batch_size": 8,
            "lr": 5e-4,
            "img_size": 512,
            "optimizer": "adamw",
            "scheduler": "cosine",
            "weight_decay": 0.01,
            "amp": true,
            "early_stop_patience": 10,
            "augment_preset": "rs_standard",
            "export_onnx": false
        })
    }
}

fn normalize_dynamic_arch_spec(
    mut spec: RemoteSensingModelArchSpec,
    default_source: &str,
) -> Option<RemoteSensingModelArchSpec> {
    spec.arch_id = spec.arch_id.trim().to_string();
    spec.task_type = spec.task_type.trim().to_ascii_lowercase();
    if spec.arch_id.is_empty()
        || !matches!(
            spec.task_type.as_str(),
            "segmentation" | "detection" | "change_detection" | "classification"
        )
    {
        return None;
    }
    if spec.name.trim().is_empty() {
        spec.name = spec.arch_id.clone();
    }
    if spec.family.trim().is_empty() {
        spec.family = "Plugin Architecture".into();
    }
    if spec.primary_metric.trim().is_empty()
        || (spec.task_type != "segmentation" && spec.primary_metric == "mIoU")
    {
        spec.primary_metric = primary_metric_for_task(&spec.task_type).into();
    }
    if spec.engine_kind.trim().is_empty() {
        spec.engine_kind = if spec.task_type == "detection" && spec.supports_obb {
            "ultralytics_obb".into()
        } else {
            "pytorch".into()
        };
    }
    spec.source_kind = default_source.into();
    if spec.summary.trim().is_empty() {
        spec.summary = format!(
            "通过 model-plugins 动态扩展注册的遥感 {} 模型架构 ({})。",
            spec.task_type, spec.arch_id
        );
    }
    if spec.tags.is_empty() {
        spec.tags = vec!["插件扩展".into()];
    }
    Some(spec)
}

fn parse_yaml_scalar_value(raw: &str) -> Value {
    let s = raw.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("null") || s == "~" {
        return Value::Null;
    }
    if (s.starts_with('"') && s.ends_with('"') && s.len() >= 2)
        || (s.starts_with('\'') && s.ends_with('\'') && s.len() >= 2)
    {
        return Value::String(s[1..s.len() - 1].to_string());
    }
    if s.starts_with('[') && s.ends_with(']') {
        if let Ok(arr) = serde_json::from_str::<Value>(s) {
            return arr;
        }
        let inner = &s[1..s.len() - 1];
        let items: Vec<Value> = inner
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(|part| parse_yaml_scalar_value(part))
            .collect();
        return Value::Array(items);
    }
    if s.eq_ignore_ascii_case("true") {
        return Value::Bool(true);
    }
    if s.eq_ignore_ascii_case("false") {
        return Value::Bool(false);
    }
    if let Ok(i) = s.parse::<i64>() {
        return Value::from(i);
    }
    if let Ok(f) = s.parse::<f64>() {
        return json!(f);
    }
    Value::String(s.to_string())
}

fn strip_unquoted_yaml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'#' if !in_single && !in_double => {
                if i == 0 || bytes[i - 1].is_ascii_whitespace() {
                    return &line[..i];
                }
            }
            _ => {}
        }
    }
    line
}

/// 轻量无第三方依赖的声明式 `models.yaml` 解析器（支持 `architectures:` / `models:` 列表或顶层 `- arch_id: ...` 列表）
fn parse_declarative_yaml_architectures(content: &str) -> Vec<RemoteSensingModelArchSpec> {
    let mut objects: Vec<Map<String, Value>> = Vec::new();
    let mut current: Option<Map<String, Value>> = None;
    let mut active_list_key: Option<String> = None;

    for raw_line in content.lines() {
        let cleaned = strip_unquoted_yaml_comment(raw_line).trim_end();
        let trimmed = cleaned.trim_start();
        if trimmed.is_empty() || trimmed == "---" {
            continue;
        }
        let indent = cleaned.len() - trimmed.len();
        if matches!(trimmed, "architectures:" | "models:") && indent == 0 {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- ") {
            let rest = rest.trim();
            if let Some((k, v)) = rest.split_once(':') {
                let key = k.trim();
                if key == "arch_id" || current.is_none() || indent <= 4 {
                    if let Some(fin) = current.take() {
                        objects.push(fin);
                    }
                    let mut map = Map::new();
                    map.insert(key.to_string(), parse_yaml_scalar_value(v));
                    current = Some(map);
                    active_list_key = None;
                    continue;
                }
            }
            if let (Some(map), Some(lk)) = (current.as_mut(), active_list_key.as_deref()) {
                let entry = map
                    .entry(lk.to_string())
                    .or_insert_with(|| Value::Array(Vec::new()));
                if let Some(arr) = entry.as_array_mut() {
                    arr.push(parse_yaml_scalar_value(rest));
                }
            }
            continue;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            let key = k.trim().to_string();
            let val_str = v.trim();
            if current.is_none() {
                current = Some(Map::new());
            }
            if let Some(map) = current.as_mut() {
                if val_str.is_empty() {
                    map.insert(key.clone(), Value::Array(Vec::new()));
                    active_list_key = Some(key);
                } else {
                    map.insert(key, parse_yaml_scalar_value(val_str));
                    active_list_key = None;
                }
            }
        }
    }
    if let Some(fin) = current.take() {
        objects.push(fin);
    }

    objects
        .into_iter()
        .filter_map(|m| serde_json::from_value::<RemoteSensingModelArchSpec>(Value::Object(m)).ok())
        .filter_map(|s| normalize_dynamic_arch_spec(s, "PLUGIN"))
        .collect()
}

fn extract_specs_from_json_value(val: Value) -> Vec<RemoteSensingModelArchSpec> {
    let items: Vec<Value> = match val {
        Value::Array(arr) => arr,
        Value::Object(mut map) => {
            if let Some(Value::Array(arr)) = map.remove("architectures") {
                arr
            } else if let Some(Value::Array(arr)) = map.remove("models") {
                arr
            } else if map.contains_key("arch_id") {
                vec![Value::Object(map)]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|v| serde_json::from_value::<RemoteSensingModelArchSpec>(v).ok())
        .filter_map(|s| normalize_dynamic_arch_spec(s, "PLUGIN"))
        .collect()
}

/// 扫描共享目录 `${CATALOG_SHARED_AI_DIR}/model-plugins/` 下的声明式 `.yaml`/`.json` 与 `ib-modules` 生成的 `.discovered_architectures.json`
pub fn scan_shared_model_plugin_specs(shared_ai_dir: &Path) -> Vec<RemoteSensingModelArchSpec> {
    let plugin_dir = shared_ai_dir.join("model-plugins");
    if !plugin_dir.is_dir() {
        return Vec::new();
    }
    let mut by_id: Vec<RemoteSensingModelArchSpec> = Vec::new();
    let mut upsert = |spec: RemoteSensingModelArchSpec| {
        if let Some(pos) = by_id.iter().position(|x| x.arch_id == spec.arch_id) {
            by_id[pos] = spec;
        } else {
            by_id.push(spec);
        }
    };

    // 1. 先读取 ib-modules 扫描写入的 .discovered_architectures.json（覆盖 Python @register_model 插件）
    let discovered_path = plugin_dir.join(".discovered_architectures.json");
    if discovered_path.is_file()
        && let Ok(txt) = std::fs::read_to_string(&discovered_path)
        && let Ok(val) = serde_json::from_str::<Value>(&txt)
    {
        for s in extract_specs_from_json_value(val) {
            upsert(s);
        }
    }

    // 2. 直接扫描目录内用户放置的 models.yaml / models.json / *.arch.yaml（即便 Worker 尚未启动也立即可见）
    if let Ok(entries) = std::fs::read_dir(&plugin_dir) {
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if !p.is_file() {
                continue;
            }
            let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if fname.starts_with('.') || fname.starts_with('_') || fname.contains(".example") {
                continue;
            }
            let low = fname.to_ascii_lowercase();
            if low.ends_with(".json") {
                if let Ok(txt) = std::fs::read_to_string(&p)
                    && let Ok(val) = serde_json::from_str::<Value>(&txt)
                {
                    for s in extract_specs_from_json_value(val) {
                        upsert(s);
                    }
                }
            } else if (low.ends_with(".yaml") || low.ends_with(".yml"))
                && let Ok(txt) = std::fs::read_to_string(&p)
            {
                for s in parse_declarative_yaml_architectures(&txt) {
                    upsert(s);
                }
            }
        }
    }
    by_id
}

/// 归并平台内置模型架构、`cc_training_architectures` 动态上报记录与共享目录 `model-plugins/` 插件清单
pub fn merge_remote_sensing_architectures(
    db_specs: Vec<RemoteSensingModelArchSpec>,
    fs_plugin_specs: Vec<RemoteSensingModelArchSpec>,
) -> Vec<RemoteSensingModelArchSpec> {
    let mut merged = builtin_remote_sensing_model_catalog();
    let builtin_ids: std::collections::HashSet<String> =
        merged.iter().map(|m| m.arch_id.clone()).collect();

    for mut s in db_specs {
        if builtin_ids.contains(&s.arch_id) && s.source_kind != "PLUGIN" {
            // 保留内置架构精心撰写的中文摘要与默认排序
            continue;
        }
        if s.source_kind.trim().is_empty() || s.source_kind == "BUILTIN" {
            s.source_kind = "WORKER".into();
        }
        if let Some(pos) = merged.iter().position(|m| m.arch_id == s.arch_id) {
            merged[pos] = s;
        } else {
            merged.push(s);
        }
    }

    for mut s in fs_plugin_specs {
        s.source_kind = "PLUGIN".into();
        if let Some(pos) = merged.iter().position(|m| m.arch_id == s.arch_id) {
            merged[pos] = s;
        } else {
            merged.push(s);
        }
    }
    merged
}
