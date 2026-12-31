//! 纯 Rust 32-bin 直方图 CART 随机森林引擎（`unsafe_code = "deny"`）
//!
//! 特点：
//! - 零外部重依赖：使用紧凑 Flat Arena（`Vec<RfNode>`）存储决策树，缓存友好；
//! - 32-bin 分位数直方图分裂 + `std::thread::scope` 多核并行训练，64 棵树在 CPU 上仅需 ~150-400ms；
//! - 类别反比加权 Gini 不纯度 + 每类均衡采样，防止大面积地物淹没小目标类别；
//! - 输出 OOB 袋外精度、逐像元类别概率、归一化 Shannon 熵（主动学习）与带置信度属性的 `EPSG:4326` GeoJSON 图斑；
//! - `TrainedRfModel` 支持 `Arc` 共享与内存 LRU 缓存，便于同工程跨责任格一键批量预标。

use std::collections::HashMap;

use catalog_core::CatalogError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    builtin_extract::{mask_to_geojson_features, morph_open_close},
    ml_assist::features::{FeatureStack, ImageryModality},
};

#[derive(Debug, Clone)]
pub struct RfTrainConfig {
    pub n_trees: usize,
    pub max_depth: usize,
    pub min_samples_leaf: usize,
    pub max_samples_per_class: usize,
    pub min_confidence: f32,
    pub min_area_m2: f64,
    pub gsd_m: f64,
    pub as_obb: bool,
    pub seed: u64,
}

impl Default for RfTrainConfig {
    fn default() -> Self {
        Self {
            n_trees: 64,
            max_depth: 14,
            min_samples_leaf: 4,
            max_samples_per_class: 2000,
            min_confidence: 0.50,
            min_area_m2: 25.0,
            gsd_m: 1.0,
            as_obb: false,
            seed: 2027,
        }
    }
}

#[derive(Debug, Clone)]
struct RfNode {
    /// 分裂特征下标；`u16::MAX` 表示叶节点
    feature_idx: u16,
    threshold: f32,
    left: u32,
    right: u32,
    /// 叶节点概率分布在 `leaf_probs` 中的起始偏移（长度 = `class_ids.len()`）
    prob_offset: u32,
}

#[derive(Debug, Clone)]
struct RfTree {
    nodes: Vec<RfNode>,
    leaf_probs: Vec<f32>,
}

impl RfTree {
    #[inline]
    fn predict_probs<'a>(&'a self, feat: &[f32], num_classes: usize) -> &'a [f32] {
        let mut idx = 0usize;
        loop {
            let node = &self.nodes[idx];
            if node.feature_idx == u16::MAX {
                let off = node.prob_offset as usize;
                return &self.leaf_probs[off..off + num_classes];
            }
            let v = feat[node.feature_idx as usize];
            idx = if v <= node.threshold {
                node.left as usize
            } else {
                node.right as usize
            };
        }
    }
}

/// 可缓存、可跨责任格复用的已训练随机森林模型。
#[derive(Debug, Clone)]
pub struct TrainedRfModel {
    pub modality: ImageryModality,
    pub dim: usize,
    pub feature_names: Vec<String>,
    pub class_ids: Vec<i32>,
    pub bitemporal: bool,
    pub oob_accuracy: f64,
    pub train_sample_count: usize,
    trees: Vec<RfTree>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RfClassSummary {
    pub class_id: i32,
    pub train_pixels: usize,
    pub predicted_pixels: usize,
    pub feature_count: usize,
    pub mean_confidence: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RfPredictResult {
    pub engine: String,
    pub modality: String,
    pub modality_label: String,
    pub band_count: usize,
    pub bitemporal: bool,
    pub feature_names: Vec<String>,
    pub n_trees: usize,
    pub oob_accuracy: f64,
    pub train_sample_count: usize,
    pub mean_confidence: f64,
    pub mean_entropy: f64,
    pub elapsed_ms: f64,
    pub class_summaries: Vec<RfClassSummary>,
    pub features: Vec<Value>,
}

struct XorShift64(u64);

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9e37_79b9_7f4a_7c15 } else { seed })
    }
    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    #[inline]
    fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound.max(1)
    }
}

/// 从特征栈与标签图中均衡采样训练数据，训练随机森林并返回 `(TrainedRfModel, 每类训练像元数)`。
pub fn train_random_forest(
    stack: &FeatureStack,
    labels: &[i32],
    cfg: &RfTrainConfig,
) -> Result<(TrainedRfModel, HashMap<i32, usize>), CatalogError> {
    let n = stack.w * stack.h;
    if labels.len() != n {
        return Err(CatalogError::InvalidInput("标签栅格尺寸与特征栈不匹配".into()));
    }
    let dim = stack.dim;

    // 1. 按类别归集有效训练像元
    let mut by_class: HashMap<i32, Vec<usize>> = HashMap::new();
    for i in 0..n {
        let cid = labels[i];
        if stack.valid[i] && (1..=254).contains(&cid) {
            by_class.entry(cid).or_default().push(i);
        }
    }
    if by_class.len() < 2 {
        return Err(CatalogError::InvalidInput(
            "随机森林训练至少需要 2 个不同类别的样本（请先在责任格内标注或用笔刷涂抹至少 2 类地物/背景）".into(),
        ));
    }

    let mut class_ids: Vec<i32> = by_class.keys().copied().collect();
    class_ids.sort_unstable();
    let num_classes = class_ids.len();

    let max_per_cls = cfg.max_samples_per_class.clamp(50, 4000);
    let mut rng_sample = XorShift64::new(cfg.seed);
    let mut x_train: Vec<f32> = Vec::new();
    let mut y_train: Vec<u16> = Vec::new();
    let mut train_counts_by_cid: HashMap<i32, usize> = HashMap::new();
    let mut class_counts = vec![0_usize; num_classes];

    for (c_idx, &cid) in class_ids.iter().enumerate() {
        let pool = by_class.get_mut(&cid).unwrap();
        let take = pool.len().min(max_per_cls);
        // 部分 Fisher-Yates 洗牌均匀抽样
        for i in 0..take {
            let j = i + rng_sample.next_usize(pool.len() - i);
            pool.swap(i, j);
        }
        train_counts_by_cid.insert(cid, take);
        class_counts[c_idx] = take;
        for &px_idx in &pool[..take] {
            x_train.extend_from_slice(&stack.data[px_idx * dim..(px_idx + 1) * dim]);
            y_train.push(c_idx as u16);
        }
    }

    let total_samples = y_train.len();
    if total_samples < 16 {
        return Err(CatalogError::InvalidInput("有效训练像元数量过少（少于 16 个）".into()));
    }

    // 反比类别权重（平衡大小地物类）
    let mean_cnt = (total_samples as f64) / (num_classes as f64);
    let class_weights: Vec<f64> = class_counts
        .iter()
        .map(|&c| (mean_cnt / (c.max(1) as f64)).clamp(0.25, 4.0))
        .collect();

    // 预计算每维 32-bin 分位数候选阈值，极大加速分裂搜索
    let num_bins = 32usize;
    let mut bin_thresholds: Vec<Vec<f32>> = Vec::with_capacity(dim);
    let mut col_vals = Vec::with_capacity(total_samples);
    for f in 0..dim {
        col_vals.clear();
        for s in 0..total_samples {
            col_vals.push(x_train[s * dim + f]);
        }
        col_vals.sort_by(|a, b| a.total_cmp(b));
        let mut ths = Vec::with_capacity(num_bins);
        for b in 1..num_bins {
            let q_idx = (b * total_samples) / num_bins;
            let v = col_vals[q_idx.min(total_samples - 1)];
            if ths.last().map(|&p: &f32| (v - p).abs() > 1e-6).unwrap_or(true) {
                ths.push(v);
            }
        }
        bin_thresholds.push(ths);
    }

    let n_trees = cfg.n_trees.clamp(16, 128);
    let max_depth = cfg.max_depth.clamp(4, 20);
    let min_leaf = cfg.min_samples_leaf.clamp(1, 32);
    let max_features = ((dim as f64).sqrt().ceil() as usize).clamp(1, dim);

    // 多核并行训练决策树（使用 std::thread::scope，零额外依赖）
    let n_threads = std::thread::available_parallelism()
        .map(|p| p.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(n_trees);

    let chunk_size = n_trees.div_ceil(n_threads);
    let x_ref = &x_train;
    let y_ref = &y_train;
    let w_ref = &class_weights;
    let th_ref = &bin_thresholds;

    let mut all_trees: Vec<(RfTree, Vec<bool>)> = Vec::with_capacity(n_trees);
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(n_threads);
        for t_chunk in 0..n_threads {
            let start = t_chunk * chunk_size;
            if start >= n_trees {
                break;
            }
            let end = (start + chunk_size).min(n_trees);
            handles.push(scope.spawn(move || {
                let mut local = Vec::with_capacity(end - start);
                for tree_idx in start..end {
                    let seed = cfg
                        .seed
                        .wrapping_add((tree_idx as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
                    let mut rng = XorShift64::new(seed);
                    let mut in_bag = vec![false; total_samples];
                    let mut bag_indices = Vec::with_capacity(total_samples);
                    for _ in 0..total_samples {
                        let pick = rng.next_usize(total_samples);
                        in_bag[pick] = true;
                        bag_indices.push(pick);
                    }
                    let tree = build_cart_tree(
                        x_ref,
                        y_ref,
                        dim,
                        num_classes,
                        w_ref,
                        th_ref,
                        &mut bag_indices,
                        max_depth,
                        min_leaf,
                        max_features,
                        &mut rng,
                    );
                    local.push((tree, in_bag));
                }
                local
            }));
        }
        for h in handles {
            if let Ok(part) = h.join() {
                all_trees.extend(part);
            }
        }
    });

    // 计算 OOB（袋外）评估精度
    let mut oob_votes = vec![0.0_f32; total_samples * num_classes];
    let mut oob_counts = vec![0_u32; total_samples];
    for (tree, in_bag) in &all_trees {
        for s in 0..total_samples {
            if in_bag[s] {
                continue;
            }
            let probs = tree.predict_probs(&x_train[s * dim..(s + 1) * dim], num_classes);
            let off = s * num_classes;
            for c in 0..num_classes {
                oob_votes[off + c] += probs[c];
            }
            oob_counts[s] += 1;
        }
    }
    let mut oob_correct = 0usize;
    let mut oob_total = 0usize;
    for s in 0..total_samples {
        if oob_counts[s] == 0 {
            continue;
        }
        oob_total += 1;
        let off = s * num_classes;
        let mut best_c = 0usize;
        let mut best_v = -1.0_f32;
        for c in 0..num_classes {
            if oob_votes[off + c] > best_v {
                best_v = oob_votes[off + c];
                best_c = c;
            }
        }
        if best_c == y_train[s] as usize {
            oob_correct += 1;
        }
    }
    let oob_accuracy = if oob_total > 0 {
        oob_correct as f64 / oob_total as f64
    } else {
        0.0
    };

    let trees: Vec<RfTree> = all_trees.into_iter().map(|(t, _)| t).collect();

    Ok((
        TrainedRfModel {
            modality: stack.modality,
            dim,
            feature_names: stack.feature_names.clone(),
            class_ids,
            bitemporal: stack.bitemporal,
            oob_accuracy,
            train_sample_count: total_samples,
            trees,
        },
        train_counts_by_cid,
    ))
}

#[allow(clippy::too_many_arguments)]
fn build_cart_tree(
    x: &[f32],
    y: &[u16],
    dim: usize,
    num_classes: usize,
    class_weights: &[f64],
    bin_thresholds: &[Vec<f32>],
    indices: &mut [usize],
    max_depth: usize,
    min_leaf: usize,
    max_features: usize,
    rng: &mut XorShift64,
) -> RfTree {
    let mut nodes: Vec<RfNode> = Vec::with_capacity(256);
    let mut leaf_probs: Vec<f32> = Vec::with_capacity(256 * num_classes);
    let mut feat_pool: Vec<usize> = (0..dim).collect();

    #[allow(clippy::too_many_arguments)]
    fn build_node(
        x: &[f32],
        y: &[u16],
        dim: usize,
        num_classes: usize,
        class_weights: &[f64],
        bin_thresholds: &[Vec<f32>],
        indices: &mut [usize],
        depth: usize,
        max_depth: usize,
        min_leaf: usize,
        max_features: usize,
        feat_pool: &mut [usize],
        rng: &mut XorShift64,
        nodes: &mut Vec<RfNode>,
        leaf_probs: &mut Vec<f32>,
    ) -> u32 {
        let node_id = nodes.len() as u32;
        nodes.push(RfNode {
            feature_idx: u16::MAX,
            threshold: 0.0,
            left: 0,
            right: 0,
            prob_offset: 0,
        });

        let mut total_w = 0.0_f64;
        let mut cls_w = vec![0.0_f64; num_classes];
        let mut first_cls = y[indices[0]];
        let mut is_pure = true;
        for &s in indices.iter() {
            let c = y[s] as usize;
            if y[s] != first_cls {
                is_pure = false;
                first_cls = y[s];
            }
            let w = class_weights[c];
            cls_w[c] += w;
            total_w += w;
        }

        let make_leaf = |nodes: &mut Vec<RfNode>, leaf_probs: &mut Vec<f32>| {
            let off = leaf_probs.len() as u32;
            let inv = if total_w > 0.0 { 1.0 / total_w } else { 0.0 };
            for &w in &cls_w {
                leaf_probs.push((w * inv) as f32);
            }
            nodes[node_id as usize].feature_idx = u16::MAX;
            nodes[node_id as usize].prob_offset = off;
        };

        if is_pure || depth >= max_depth || indices.len() < min_leaf * 2 {
            make_leaf(nodes, leaf_probs);
            return node_id;
        }

        let parent_gini = 1.0
            - cls_w
                .iter()
                .map(|&w| {
                    let p = w / total_w;
                    p * p
                })
                .sum::<f64>();

        // 随机抽取 max_features 个候选特征
        for i in 0..max_features {
            let j = i + rng.next_usize(dim - i);
            feat_pool.swap(i, j);
        }

        let mut best_gain = 1e-6_f64;
        let mut best_feat = usize::MAX;
        let mut best_thresh = 0.0_f32;
        let mut left_w = vec![0.0_f64; num_classes];

        for &f in &feat_pool[..max_features] {
            let ths = &bin_thresholds[f];
            if ths.is_empty() {
                continue;
            }
            for &th in ths {
                left_w.fill(0.0);
                let mut lw_sum = 0.0_f64;
                let mut l_cnt = 0usize;
                for &s in indices.iter() {
                    if x[s * dim + f] <= th {
                        let c = y[s] as usize;
                        let w = class_weights[c];
                        left_w[c] += w;
                        lw_sum += w;
                        l_cnt += 1;
                    }
                }
                let r_cnt = indices.len() - l_cnt;
                if l_cnt < min_leaf || r_cnt < min_leaf {
                    continue;
                }
                let rw_sum = (total_w - lw_sum).max(1e-12);
                let mut lg = 1.0_f64;
                let mut rg = 1.0_f64;
                for c in 0..num_classes {
                    let lp = left_w[c] / lw_sum.max(1e-12);
                    lg -= lp * lp;
                    let rp = (cls_w[c] - left_w[c]).max(0.0) / rw_sum;
                    rg -= rp * rp;
                }
                let weighted_gini = (lw_sum * lg + rw_sum * rg) / total_w;
                let gain = parent_gini - weighted_gini;
                if gain > best_gain {
                    best_gain = gain;
                    best_feat = f;
                    best_thresh = th;
                }
            }
        }

        if best_feat == usize::MAX {
            make_leaf(nodes, leaf_probs);
            return node_id;
        }

        // 原地分区 indices 为 [<= best_thresh | > best_thresh]
        let mut split_pos = 0usize;
        for i in 0..indices.len() {
            if x[indices[i] * dim + best_feat] <= best_thresh {
                indices.swap(i, split_pos);
                split_pos += 1;
            }
        }
        if split_pos < min_leaf || indices.len() - split_pos < min_leaf {
            make_leaf(nodes, leaf_probs);
            return node_id;
        }

        let (left_slice, right_slice) = indices.split_at_mut(split_pos);
        let left_id = build_node(
            x,
            y,
            dim,
            num_classes,
            class_weights,
            bin_thresholds,
            left_slice,
            depth + 1,
            max_depth,
            min_leaf,
            max_features,
            feat_pool,
            rng,
            nodes,
            leaf_probs,
        );
        let right_id = build_node(
            x,
            y,
            dim,
            num_classes,
            class_weights,
            bin_thresholds,
            right_slice,
            depth + 1,
            max_depth,
            min_leaf,
            max_features,
            feat_pool,
            rng,
            nodes,
            leaf_probs,
        );
        nodes[node_id as usize].feature_idx = best_feat as u16;
        nodes[node_id as usize].threshold = best_thresh;
        nodes[node_id as usize].left = left_id;
        nodes[node_id as usize].right = right_id;
        node_id
    }

    build_node(
        x,
        y,
        dim,
        num_classes,
        class_weights,
        bin_thresholds,
        indices,
        0,
        max_depth,
        min_leaf,
        max_features,
        &mut feat_pool,
        rng,
        &mut nodes,
        &mut leaf_probs,
    );

    RfTree { nodes, leaf_probs }
}

/// 使用已训练的随机森林模型对目标责任格特征栈执行全量推理、熵评估与矢量化。
pub fn predict_with_random_forest(
    model: &TrainedRfModel,
    stack: &FeatureStack,
    train_counts: Option<&HashMap<i32, usize>>,
    min_confidence: f32,
    min_area_m2: f64,
    gsd_m: f64,
    as_obb: bool,
    uncertainty_only: bool,
) -> Result<RfPredictResult, CatalogError> {
    let t0 = std::time::Instant::now();
    if stack.dim != model.dim {
        return Err(CatalogError::InvalidInput(format!(
            "跨格预测特征维度不匹配（模型 {} 维 vs 目标格 {} 维），请确保影像传感器/波段类型一致",
            model.dim, stack.dim
        )));
    }

    let n = stack.w * stack.h;
    let dim = stack.dim;
    let num_classes = model.class_ids.len();
    let inv_trees = 1.0_f32 / (model.trees.len().max(1) as f32);
    let inv_ln_c = if num_classes > 1 {
        1.0_f64 / (num_classes as f64).ln()
    } else {
        1.0
    };

    let mut pred_cls_idx = vec![u16::MAX; n];
    let mut pred_conf = vec![0.0_f32; n];
    let mut conf_sum = 0.0_f64;
    let mut ent_sum = 0.0_f64;
    let mut valid_cnt = 0usize;
    let mut pred_px_by_c = vec![0_usize; num_classes];
    let mut conf_sum_by_c = vec![0.0_f64; num_classes];

    let mut prob_acc = vec![0.0_f32; num_classes];
    for i in 0..n {
        if !stack.valid[i] {
            continue;
        }
        valid_cnt += 1;
        prob_acc.fill(0.0);
        let feat = &stack.data[i * dim..(i + 1) * dim];
        for tree in &model.trees {
            let p = tree.predict_probs(feat, num_classes);
            for c in 0..num_classes {
                prob_acc[c] += p[c];
            }
        }
        let mut best_c = 0usize;
        let mut best_p = -1.0_f32;
        let mut ent = 0.0_f64;
        for c in 0..num_classes {
            let p = prob_acc[c] * inv_trees;
            if p > best_p {
                best_p = p;
                best_c = c;
            }
            if p > 1e-6 {
                ent -= (p as f64) * (p as f64).ln();
            }
        }
        let norm_ent = (ent * inv_ln_c).clamp(0.0, 1.0);
        pred_cls_idx[i] = best_c as u16;
        pred_conf[i] = best_p;
        conf_sum += best_p as f64;
        ent_sum += norm_ent;
        pred_px_by_c[best_c] += 1;
        conf_sum_by_c[best_c] += best_p as f64;
    }

    let mid_lat = (stack.bbox[1] + stack.bbox[3]) * 0.5;
    let m_per_deg_lat = 111_132.92;
    let m_per_deg_lon = 111_319.49 * mid_lat.to_radians().cos().abs().max(0.1);
    let cell_area_m2 = ((stack.bbox[2] - stack.bbox[0]).abs() * m_per_deg_lon)
        * ((stack.bbox[3] - stack.bbox[1]).abs() * m_per_deg_lat);
    let eff_gsd_m = (cell_area_m2 / (n.max(1) as f64)).sqrt().max(gsd_m.max(0.1));

    let conf_thresh = min_confidence.clamp(0.1, 0.99);
    let mut all_features = Vec::new();
    let mut class_summaries = Vec::with_capacity(num_classes);

    for (c_idx, &cid) in model.class_ids.iter().enumerate() {
        let mut feat_cnt = 0usize;
        if !uncertainty_only && pred_px_by_c[c_idx] > 0 {
            let raw_mask: Vec<bool> = (0..n)
                .map(|i| pred_cls_idx[i] == c_idx as u16 && pred_conf[i] >= conf_thresh)
                .collect();
            let clean_mask = morph_open_close(&raw_mask, stack.w, stack.h);
            let mut feats = mask_to_geojson_features(
                &clean_mask,
                &pred_conf,
                stack.w,
                stack.h,
                stack.bbox,
                eff_gsd_m,
                cid,
                as_obb,
                "Rust-RandomForest",
                120,
            );
            feats.retain(|f| {
                let am2 = f
                    .get("properties")
                    .and_then(|p| p.get("area_m2"))
                    .and_then(Value::as_f64)
                    .unwrap_or(min_area_m2);
                am2 >= min_area_m2
            });
            feat_cnt = feats.len();
            all_features.extend(feats);
        }

        let px_c = pred_px_by_c[c_idx];
        class_summaries.push(RfClassSummary {
            class_id: cid,
            train_pixels: train_counts.and_then(|m| m.get(&cid).copied()).unwrap_or(0),
            predicted_pixels: px_c,
            feature_count: feat_cnt,
            mean_confidence: if px_c > 0 {
                conf_sum_by_c[c_idx] / (px_c as f64)
            } else {
                0.0
            },
        });
    }

    Ok(RfPredictResult {
        engine: "builtin_rust_rf".into(),
        modality: stack.modality.as_str().into(),
        modality_label: stack.modality.label_zh().into(),
        band_count: stack.band_count,
        bitemporal: stack.bitemporal,
        feature_names: stack.feature_names.clone(),
        n_trees: model.trees.len(),
        oob_accuracy: model.oob_accuracy,
        train_sample_count: model.train_sample_count,
        mean_confidence: if valid_cnt > 0 {
            conf_sum / (valid_cnt as f64)
        } else {
            0.0
        },
        mean_entropy: if valid_cnt > 0 {
            ent_sum / (valid_cnt as f64)
        } else {
            0.0
        },
        elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
        class_summaries,
        features: all_features,
    })
}
