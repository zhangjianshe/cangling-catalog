//! 内置纯 Rust 机器学习辅助样本标注引擎（K-Means 聚类 + 随机森林快标）
//!
//! 参见设计文档 `design/13-rust-ml-assisted-sample-annotation.md`。

pub mod features;
pub mod kmeans;
pub mod random_forest;

pub use features::{
    FeatureStack, ImageryModality, extract_cell_feature_stack, extract_rgb_buffer_feature_stack,
    rasterize_training_labels_on_grid,
};
pub use kmeans::{KMeansClusterSummary, KMeansConfig, KMeansResult, run_kmeans_clustering};
pub use random_forest::{
    RfClassSummary, RfPredictResult, RfTrainConfig, TrainedRfModel, predict_with_random_forest,
    train_random_forest,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic_stack(modality: ImageryModality) -> (FeatureStack, Vec<i32>) {
        let (w, h) = (64, 64);
        let n = w * h;
        let dim = 4;
        let mut data = vec![0.0_f32; n * dim];
        let mut valid = vec![true; n];
        let mut preview_rgb = vec![[0_u8; 3]; n];
        let mut labels = vec![0_i32; n];

        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                // 左半：类别 12（水体/低值）；右半：类别 51（建筑/高值）
                if x < w / 2 {
                    data[i * dim] = 20.0 + (x % 5) as f32;
                    data[i * dim + 1] = 35.0 + (y % 4) as f32;
                    data[i * dim + 2] = 90.0;
                    data[i * dim + 3] = -0.35;
                    preview_rgb[i] = [20, 45, 110];
                    if y >= 8 && y < 24 && x >= 6 && x < 24 {
                        labels[i] = 12;
                    }
                } else {
                    data[i * dim] = 210.0 + (x % 6) as f32;
                    data[i * dim + 1] = 195.0 + (y % 5) as f32;
                    data[i * dim + 2] = 185.0;
                    data[i * dim + 3] = 0.65;
                    preview_rgb[i] = [210, 195, 185];
                    if y >= 8 && y < 24 && x >= 38 && x < 56 {
                        labels[i] = 51;
                    }
                }
                if x == 0 && y == 0 {
                    valid[i] = false;
                }
            }
        }

        let stack = FeatureStack {
            w,
            h,
            dim,
            bbox: [117.10, 37.20, 117.11, 37.21],
            modality,
            band_count: 4,
            bitemporal: false,
            feature_names: vec!["B1".into(), "B2".into(), "B3".into(), "IDX".into()],
            data,
            valid,
            preview_rgb,
        };
        (stack, labels)
    }

    #[test]
    fn kmeans_clusters_distinct_regions_into_polygons() {
        let (stack, _) = synthetic_stack(ImageryModality::OpticalMultispectral);
        let res = run_kmeans_clustering(
            &stack,
            &KMeansConfig {
                k: 2,
                min_area_m2: 1.0,
                gsd_m: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(res.k, 2);
        assert!(res.features.len() >= 2);
        assert_eq!(res.modality, "optical_multispectral");
    }

    #[test]
    fn random_forest_trains_and_predicts_high_accuracy() {
        let (stack, labels) = synthetic_stack(ImageryModality::SarDualPol);
        let cfg = RfTrainConfig {
            n_trees: 32,
            min_area_m2: 1.0,
            gsd_m: 1.0,
            ..Default::default()
        };
        let (model, counts) = train_random_forest(&stack, &labels, &cfg).unwrap();
        assert!(model.oob_accuracy > 0.90, "oob={}", model.oob_accuracy);

        let pred = predict_with_random_forest(
            &model,
            &stack,
            Some(&counts),
            0.5,
            1.0,
            1.0,
            false,
            false,
        )
        .unwrap();
        assert!(pred.mean_confidence > 0.85);
        assert!(pred.mean_entropy < 0.45);
        assert!(pred.features.len() >= 2);
    }
}
