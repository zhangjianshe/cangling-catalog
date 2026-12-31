//! 纯 Rust K-Means++ 无监督光谱聚类引擎（`unsafe_code = "deny"`）
//!
//! 针对遥感责任格特征栈执行稳健标准化 → 子采样 K-Means++ 初始化 → Lloyd 迭代收敛 →
//! 簇级统计与 `EPSG:4326` 矢量图斑生成，用于零样本冷启动快速圈选同类地物。

use catalog_core::CatalogError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    builtin_extract::{mask_to_geojson_features, median_and_iqr, morph_open_close},
    ml_assist::features::FeatureStack,
};

#[derive(Debug, Clone)]
pub struct KMeansConfig {
    pub k: usize,
    pub max_iter: usize,
    pub min_area_m2: f64,
    pub gsd_m: f64,
    pub as_obb: bool,
    pub seed: u64,
}

impl Default for KMeansConfig {
    fn default() -> Self {
        Self {
            k: 6,
            max_iter: 25,
            min_area_m2: 25.0,
            gsd_m: 1.0,
            as_obb: false,
            seed: 42,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KMeansClusterSummary {
    pub cluster_id: usize,
    pub mean_rgb: [u8; 3],
    pub color_hex: String,
    pub pixel_count: usize,
    pub area_ratio: f64,
    pub area_m2: f64,
    pub feature_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KMeansResult {
    pub engine: String,
    pub modality: String,
    pub modality_label: String,
    pub band_count: usize,
    pub bitemporal: bool,
    pub feature_names: Vec<String>,
    pub k: usize,
    pub iterations: usize,
    pub elapsed_ms: f64,
    pub clusters: Vec<KMeansClusterSummary>,
    pub features: Vec<Value>,
}

struct XorShift64(u64);

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed })
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1_u64 << 53) as f64))
    }
}

/// 区分度高的聚类预设色板（用于无监督簇预览着色）
const CLUSTER_PALETTE: [&str; 12] = [
    "#2da44e", "#0969da", "#d97706", "#8250df", "#cf222e", "#0891b2", "#65a30d", "#db2777",
    "#2563eb", "#ea580c", "#7c3aed", "#059669",
];

fn sq_dist(a: &[f32], b: &[f32]) -> f32 {
    let mut s = 0.0_f32;
    for i in 0..a.len() {
        let d = a[i] - b[i];
        s += d * d;
    }
    s
}

/// 对特征栈执行稳健标准化（中位数 + IQR，裁剪至 `[-4, 4]`），避免单波段量纲主导欧氏距离。
fn standardize_features(stack: &FeatureStack) -> Vec<f32> {
    let n = stack.w * stack.h;
    let d = stack.dim;
    let mut norm = vec![0.0_f32; n * d];
    let mut col = vec![0.0_f32; n];
    for f in 0..d {
        for i in 0..n {
            col[i] = stack.data[i * d + f];
        }
        let (med, iqr) = median_and_iqr(&col, &stack.valid);
        let denom = iqr.max(1e-3);
        for i in 0..n {
            if stack.valid[i] {
                norm[i * d + f] = ((col[i] - med) / denom).clamp(-4.0, 4.0);
            }
        }
    }
    norm
}

pub fn run_kmeans_clustering(
    stack: &FeatureStack,
    cfg: &KMeansConfig,
) -> Result<KMeansResult, CatalogError> {
    let t0 = std::time::Instant::now();
    let k = cfg.k.clamp(2, 12);
    let max_iter = cfg.max_iter.clamp(5, 60);
    let n = stack.w * stack.h;
    let d = stack.dim;

    let valid_indices: Vec<usize> = (0..n).filter(|&i| stack.valid[i]).collect();
    if valid_indices.len() < k * 4 {
        return Err(CatalogError::InvalidInput(
            "责任格内有效像元数量不足，无法执行 K-Means 聚类".into(),
        ));
    }

    let norm = standardize_features(stack);

    // 1. 均匀子采样（最多 24,576 像元）用于 K-Means++ 初始化与快速迭代
    let max_sample = 24_576_usize;
    let step = (valid_indices.len() / max_sample).max(1);
    let sample_ids: Vec<usize> = valid_indices.iter().step_by(step).copied().collect();

    let mut rng = XorShift64::new(cfg.seed);
    let mut centers: Vec<Vec<f32>> = Vec::with_capacity(k);

    // K-Means++ 初始化
    let first_idx = sample_ids[(rng.next_u64() as usize) % sample_ids.len()];
    centers.push(norm[first_idx * d..(first_idx + 1) * d].to_vec());

    let mut min_d2 = vec![f32::MAX; sample_ids.len()];
    for _ in 1..k {
        let last_c = centers.last().unwrap();
        let mut total_d2 = 0.0_f64;
        for (si, &px_idx) in sample_ids.iter().enumerate() {
            let d2 = sq_dist(&norm[px_idx * d..(px_idx + 1) * d], last_c);
            if d2 < min_d2[si] {
                min_d2[si] = d2;
            }
            total_d2 += min_d2[si] as f64;
        }
        if total_d2 <= 1e-12 {
            let pick = sample_ids[(rng.next_u64() as usize) % sample_ids.len()];
            centers.push(norm[pick * d..(pick + 1) * d].to_vec());
            continue;
        }
        let target = rng.next_f64() * total_d2;
        let mut acc = 0.0_f64;
        let mut chosen = sample_ids[0];
        for (si, &px_idx) in sample_ids.iter().enumerate() {
            acc += min_d2[si] as f64;
            if acc >= target {
                chosen = px_idx;
                break;
            }
        }
        centers.push(norm[chosen * d..(chosen + 1) * d].to_vec());
    }

    // 2. Lloyd 迭代（在子采样集上快速收敛）
    let mut iters_done = 0usize;
    let mut sums = vec![vec![0.0_f64; d]; k];
    let mut counts = vec![0_usize; k];
    for iter in 0..max_iter {
        iters_done = iter + 1;
        for c in 0..k {
            sums[c].fill(0.0);
            counts[c] = 0;
        }
        for &px_idx in &sample_ids {
            let feat = &norm[px_idx * d..(px_idx + 1) * d];
            let mut best_c = 0usize;
            let mut best_d = f32::MAX;
            for (c, center) in centers.iter().enumerate() {
                let dist = sq_dist(feat, center);
                if dist < best_d {
                    best_d = dist;
                    best_c = c;
                }
            }
            counts[best_c] += 1;
            for f in 0..d {
                sums[best_c][f] += feat[f] as f64;
            }
        }
        let mut max_shift = 0.0_f32;
        for c in 0..k {
            if counts[c] == 0 {
                continue;
            }
            let inv = 1.0 / (counts[c] as f64);
            let mut shift = 0.0_f32;
            for f in 0..d {
                let nv = (sums[c][f] * inv) as f32;
                let diff = nv - centers[c][f];
                shift += diff * diff;
                centers[c][f] = nv;
            }
            max_shift = max_shift.max(shift.sqrt());
        }
        if max_shift < 1e-4 {
            break;
        }
    }

    // 3. 全量分配每个有效像元至最近聚类中心，并统计面积与平均 RGB
    let mut assign = vec![u8::MAX; n];
    let mut full_counts = vec![0_usize; k];
    let mut rgb_sums = vec![[0_u64; 3]; k];
    for &px_idx in &valid_indices {
        let feat = &norm[px_idx * d..(px_idx + 1) * d];
        let mut best_c = 0usize;
        let mut best_d = f32::MAX;
        for (c, center) in centers.iter().enumerate() {
            let dist = sq_dist(feat, center);
            if dist < best_d {
                best_d = dist;
                best_c = c;
            }
        }
        assign[px_idx] = best_c as u8;
        full_counts[best_c] += 1;
        let rgb = stack.preview_rgb[px_idx];
        rgb_sums[best_c][0] += rgb[0] as u64;
        rgb_sums[best_c][1] += rgb[1] as u64;
        rgb_sums[best_c][2] += rgb[2] as u64;
    }

    // 按面积降序重排簇编号 0..K-1
    let mut order: Vec<usize> = (0..k).collect();
    order.sort_by(|&a, &b| full_counts[b].cmp(&full_counts[a]));

    let mid_lat = (stack.bbox[1] + stack.bbox[3]) * 0.5;
    let m_per_deg_lat = 111_132.92;
    let m_per_deg_lon = 111_319.49 * mid_lat.to_radians().cos().abs().max(0.1);
    let cell_area_m2 = ((stack.bbox[2] - stack.bbox[0]).abs() * m_per_deg_lon)
        * ((stack.bbox[3] - stack.bbox[1]).abs() * m_per_deg_lat);
    let px_area_m2 = cell_area_m2 / (n.max(1) as f64);
    let total_valid = valid_indices.len().max(1) as f64;
    let eff_gsd_m = px_area_m2.sqrt().max(cfg.gsd_m.max(0.1));

    let ones_score = vec![1.0_f32; n];
    let mut clusters = Vec::with_capacity(k);
    let mut all_features = Vec::new();

    for (new_id, &orig_c) in order.iter().enumerate() {
        let cnt = full_counts[orig_c];
        if cnt == 0 {
            continue;
        }
        let raw_mask: Vec<bool> = (0..n).map(|i| assign[i] == orig_c as u8).collect();
        let clean_mask = morph_open_close(&raw_mask, stack.w, stack.h);
        let mut feats = mask_to_geojson_features(
            &clean_mask,
            &ones_score,
            stack.w,
            stack.h,
            stack.bbox,
            eff_gsd_m,
            (new_id + 1) as i32,
            cfg.as_obb,
            "Rust-KMeans",
            80,
        );
        // 过滤低于最小面积阈值的碎斑，并写入 cluster_id 与预览颜色
        let color_hex = CLUSTER_PALETTE[new_id % CLUSTER_PALETTE.len()].to_string();
        feats.retain(|f| {
            let am2 = f
                .get("properties")
                .and_then(|p| p.get("area_m2"))
                .and_then(Value::as_f64)
                .unwrap_or(cfg.min_area_m2);
            am2 >= cfg.min_area_m2
        });
        for f in &mut feats {
            if let Some(props) = f.get_mut("properties").and_then(Value::as_object_mut) {
                props.insert("cluster_id".into(), Value::from(new_id));
                props.insert("color".into(), Value::from(color_hex.clone()));
            }
        }
        let feat_cnt = feats.len();
        all_features.extend(feats);

        let mean_rgb = [
            (rgb_sums[orig_c][0] / cnt as u64).min(255) as u8,
            (rgb_sums[orig_c][1] / cnt as u64).min(255) as u8,
            (rgb_sums[orig_c][2] / cnt as u64).min(255) as u8,
        ];
        clusters.push(KMeansClusterSummary {
            cluster_id: new_id,
            mean_rgb,
            color_hex,
            pixel_count: cnt,
            area_ratio: (cnt as f64) / total_valid,
            area_m2: (cnt as f64) * px_area_m2,
            feature_count: feat_cnt,
        });
    }

    Ok(KMeansResult {
        engine: "builtin_rust_kmeans".into(),
        modality: stack.modality.as_str().into(),
        modality_label: stack.modality.label_zh().into(),
        band_count: stack.band_count,
        bitemporal: stack.bitemporal,
        feature_names: stack.feature_names.clone(),
        k: clusters.len(),
        iterations: iters_done,
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        clusters,
        features: all_features,
    })
}
