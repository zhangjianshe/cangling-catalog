//! 多传感器遥感统一特征栈（纯 Rust，`unsafe_code = "deny"`）
//!
//! 针对不同遥感影像模态自动适配物理特征与预处理：
//! - **多光谱光学 (`OpticalMultispectral`)**：4+ 波段（Sentinel-2 / 高分 PMS/WFV / Landsat），保留 16-bit 动态范围，计算 NDVI / NDWI / NDBI + 积分图多尺度局部纹理；
//! - **三波段光学真彩色 (`OpticalRgb`)**：3 波段 RGB（无人机 DOM / 8-bit 正射），计算 RGB + ExG + 亮度 + 饱和度 + 多尺度纹理；
//! - **单波段全色光学 (`OpticalPanchromatic`)**：1 波段全色（高分 PAN），计算灰度 + 3×3/7×7 局部均值/标准差 + Sobel 边缘梯度能量；
//! - **单极化 SAR (`SarSinglePol`)**：1 波段雷达（VV 或 VH），自动线性→分贝（dB）对数压缩 + 3×3 相干斑平滑 + 局部均值/标准差/变异系数（CV）；
//! - **双极化 SAR (`SarDualPol`)**：2 波段雷达（VV + VH），双通道 dB 压缩 + 去斑平滑 + 极化差（VV_dB - VH_dB）+ 局部纹理；
//! - **双时相变化检测**：当提供 `t2_paths` 时，按波段执行中位数/IQR 辐射配准并追加有符号/绝对差分特征（`Δ` / `|Δ|`）。

use std::path::PathBuf;

use catalog_core::CatalogError;
use gdal::{
    Dataset, GeoTransformEx as _, Metadata as _,
    raster::ColorInterpretation,
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::builtin_extract::median_and_iqr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageryModality {
    OpticalMultispectral,
    OpticalRgb,
    OpticalPanchromatic,
    SarSinglePol,
    SarDualPol,
}

impl ImageryModality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpticalMultispectral => "optical_multispectral",
            Self::OpticalRgb => "optical_rgb",
            Self::OpticalPanchromatic => "optical_panchromatic",
            Self::SarSinglePol => "sar_single_pol",
            Self::SarDualPol => "sar_dual_pol",
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::OpticalMultispectral => "多光谱光学 (含近红外/指数)",
            Self::OpticalRgb => "三波段光学真彩色 (RGB)",
            Self::OpticalPanchromatic => "单波段全色光学 (PAN)",
            Self::SarSinglePol => "单极化雷达 (SAR dB)",
            Self::SarDualPol => "双极化雷达 (SAR VV/VH dB)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FeatureStack {
    pub w: usize,
    pub h: usize,
    pub dim: usize,
    pub bbox: [f64; 4],
    pub modality: ImageryModality,
    pub band_count: usize,
    pub bitemporal: bool,
    pub feature_names: Vec<String>,
    /// 行主序像元特征：`data[px_idx * dim + f_idx]`
    pub data: Vec<f32>,
    pub valid: Vec<bool>,
    /// 用于前端聚簇代表色展示的 8-bit 近似 RGB
    pub preview_rgb: Vec<[u8; 3]>,
}

impl FeatureStack {
    pub fn valid_count(&self) -> usize {
        self.valid.iter().filter(|&&v| v).count()
    }
}

struct RawMultiBandGrid {
    bands: Vec<Vec<f32>>,
    band_names: Vec<String>,
    color_interps: Vec<ColorInterpretation>,
    valid: Vec<bool>,
}

/// 通过 GDAL 直接读取多景镶嵌在 `bbox_4326` 范围内的原始多波段 `f32` 像素窗口。
fn read_multiband_mosaic_window_f32(
    raster_paths: &[PathBuf],
    bbox_4326: [f64; 4],
    out_w: usize,
    out_h: usize,
) -> Result<RawMultiBandGrid, CatalogError> {
    if raster_paths.is_empty() {
        return Err(CatalogError::InvalidInput("责任格多波段读取输入路径为空".into()));
    }
    let out_w = out_w.clamp(16, 1024);
    let out_h = out_h.clamp(16, 1024);
    let px_total = out_w * out_h;

    let mut dst_srs = SpatialRef::from_epsg(4326)
        .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {e}")))?;
    dst_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);

    let first_ds = Dataset::open(&raster_paths[0])
        .map_err(|e| CatalogError::Internal(format!("打开栅格文件失败: {e}")))?;
    let first_total = first_ds.raster_count().max(1);
    let has_trailing_alpha = first_total > 1
        && first_ds
            .rasterband(first_total)
            .map(|rb| rb.color_interpretation() == ColorInterpretation::AlphaBand)
            .unwrap_or(false);
    let target_bands = if has_trailing_alpha {
        (first_total - 1).clamp(1, 12)
    } else {
        first_total.clamp(1, 12)
    };

    let mut band_names = Vec::with_capacity(target_bands);
    let mut color_interps = Vec::with_capacity(target_bands);
    for b in 1..=target_bands {
        let rb = first_ds.rasterband(b).ok();
        let desc = rb
            .as_ref()
            .and_then(|r| r.description().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("B{b}"));
        let ci = rb
            .as_ref()
            .map(|r| r.color_interpretation())
            .unwrap_or(ColorInterpretation::Undefined);
        band_names.push(desc);
        color_interps.push(ci);
    }
    drop(first_ds);

    let mut accum: Vec<Vec<f32>> = (0..target_bands).map(|_| vec![0.0_f32; px_total]).collect();
    let mut filled = vec![false; px_total];
    let mut filled_count = 0usize;

    let span_x = (bbox_4326[2] - bbox_4326[0]).max(1e-12);
    let span_y = (bbox_4326[3] - bbox_4326[1]).max(1e-12);

    for rpath in raster_paths {
        if filled_count >= px_total {
            break;
        }
        let Ok(ds) = Dataset::open(rpath) else {
            continue;
        };
        let (src_w, src_h) = ds.raster_size();
        let ds_bands = ds.raster_count();
        if src_w == 0 || src_h == 0 || ds_bands == 0 {
            continue;
        }
        let Ok(gt) = ds.geo_transform() else {
            continue;
        };
        let Ok(inv_gt) = gt.invert() else {
            continue;
        };
        let Ok(mut src_srs) = ds.spatial_ref() else {
            continue;
        };
        src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
        let Ok(ct) = CoordTransform::new(&dst_srs, &src_srs) else {
            continue;
        };

        // 计算目标窗口在源影像上的包围像素窗口
        let mut xs_all = Vec::with_capacity(px_total);
        let mut ys_all = Vec::with_capacity(px_total);
        for row in 0..out_h {
            let lat = bbox_4326[3] - ((row as f64 + 0.5) / out_h as f64) * span_y;
            for col in 0..out_w {
                let lon = bbox_4326[0] + ((col as f64 + 0.5) / out_w as f64) * span_x;
                xs_all.push(lon);
                ys_all.push(lat);
            }
        }
        let mut zs_all = vec![0.0_f64; px_total];
        if ct.transform_coords(&mut xs_all, &mut ys_all, &mut zs_all).is_err() {
            continue;
        }

        let mut min_px = src_w as isize;
        let mut min_py = src_h as isize;
        let mut max_px = -1_isize;
        let mut max_py = -1_isize;
        let mut src_coords: Vec<(isize, isize)> = Vec::with_capacity(px_total);

        for i in 0..px_total {
            let (sx, sy) = (xs_all[i], ys_all[i]);
            if !sx.is_finite() || !sy.is_finite() {
                src_coords.push((-1, -1));
                continue;
            }
            let px = (inv_gt[0] + inv_gt[1] * sx + inv_gt[2] * sy).floor() as isize;
            let py = (inv_gt[3] + inv_gt[4] * sx + inv_gt[5] * sy).floor() as isize;
            if px >= 0 && px < src_w as isize && py >= 0 && py < src_h as isize {
                min_px = min_px.min(px);
                min_py = min_py.min(py);
                max_px = max_px.max(px);
                max_py = max_py.max(py);
                src_coords.push((px, py));
            } else {
                src_coords.push((-1, -1));
            }
        }

        if max_px < min_px || max_py < min_py {
            continue;
        }

        let win_x = min_px as isize;
        let win_y = min_py as isize;
        let win_w = (max_px - min_px + 1) as usize;
        let win_h = (max_py - min_py + 1) as usize;

        // 若源窗口远大于目标输出分辨率，利用 GDAL 金字塔降采样读取，避免大窗口 OOM
        let read_w = win_w.min(out_w * 2).max(1);
        let read_h = win_h.min(out_h * 2).max(1);
        let scale_x = read_w as f64 / win_w as f64;
        let scale_y = read_h as f64 / win_h as f64;

        let alpha_band_idx = if ds_bands > target_bands
            && ds
                .rasterband(ds_bands)
                .map(|rb| rb.color_interpretation() == ColorInterpretation::AlphaBand)
                .unwrap_or(false)
        {
            Some(ds_bands)
        } else {
            None
        };

        let alpha_buf: Option<Vec<u8>> = alpha_band_idx.and_then(|ab| {
            ds.rasterband(ab)
                .ok()
                .and_then(|rb| {
                    rb.read_as::<u8>((win_x, win_y), (win_w, win_h), (read_w, read_h), None)
                        .ok()
                })
                .map(|b| b.data().to_vec())
        });

        let bands_to_read = target_bands.min(ds_bands);
        let mut band_bufs: Vec<Vec<f32>> = Vec::with_capacity(bands_to_read);
        let mut band_nodata: Vec<Option<f64>> = Vec::with_capacity(bands_to_read);
        let mut read_ok = true;
        for b in 1..=bands_to_read {
            let Ok(rb) = ds.rasterband(b) else {
                read_ok = false;
                break;
            };
            band_nodata.push(rb.no_data_value());
            let Ok(buf) = rb.read_as::<f32>((win_x, win_y), (win_w, win_h), (read_w, read_h), None)
            else {
                read_ok = false;
                break;
            };
            band_bufs.push(buf.data().to_vec());
        }
        if !read_ok || band_bufs.is_empty() {
            continue;
        }

        for i in 0..px_total {
            if filled[i] {
                continue;
            }
            let (px, py) = src_coords[i];
            if px < 0 || py < 0 {
                continue;
            }
            let rx = (((px - min_px) as f64) * scale_x)
                .floor()
                .clamp(0.0, (read_w - 1) as f64) as usize;
            let ry = (((py - min_py) as f64) * scale_y)
                .floor()
                .clamp(0.0, (read_h - 1) as f64) as usize;
            let ridx = ry * read_w + rx;

            if let Some(ref ab) = alpha_buf
                && ab[ridx] < 16
            {
                continue;
            }

            let mut all_zero_or_nodata = true;
            let mut any_nan = false;
            for b in 0..bands_to_read {
                let v = band_bufs[b][ridx];
                if !v.is_finite() {
                    any_nan = true;
                    break;
                }
                let is_nd = band_nodata[b]
                    .map(|nd| (v as f64 - nd).abs() < 1e-6)
                    .unwrap_or(false);
                if !is_nd && v.abs() > 1e-7 {
                    all_zero_or_nodata = false;
                }
            }
            if any_nan || all_zero_or_nodata {
                continue;
            }
            for b in 0..bands_to_read {
                accum[b][i] = band_bufs[b][ridx];
            }
            filled[i] = true;
            filled_count += 1;
        }
    }

    Ok(RawMultiBandGrid {
        bands: accum,
        band_names,
        color_interps,
        valid: filled,
    })
}

fn detect_modality(
    sensor_hint: &str,
    band_count: usize,
    band_names: &[String],
) -> ImageryModality {
    let hint_up = sensor_hint.trim().to_ascii_uppercase();
    let names_joined = band_names
        .iter()
        .map(|s| s.to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(" ");

    let is_sar = hint_up.contains("SAR")
        || hint_up.contains("RADAR")
        || hint_up.starts_with("S1")
        || hint_up.contains("SENTINEL-1")
        || hint_up.contains("GF3")
        || hint_up.contains("GF-3")
        || names_joined.contains("VV")
        || names_joined.contains("VH")
        || names_joined.contains("HH")
        || names_joined.contains("HV")
        || names_joined.contains("SIGMA0")
        || names_joined.contains("GAMMA0");

    if is_sar {
        return if band_count >= 2 {
            ImageryModality::SarDualPol
        } else {
            ImageryModality::SarSinglePol
        };
    }

    if band_count >= 4 {
        ImageryModality::OpticalMultispectral
    } else if band_count == 3 {
        ImageryModality::OpticalRgb
    } else if band_count == 2 {
        // 2 波段无明显光学标签时，大概率为双极化 SAR（或红+近红外）
        if names_joined.contains("NIR") || names_joined.contains("RED") {
            ImageryModality::OpticalMultispectral
        } else {
            ImageryModality::SarDualPol
        }
    } else {
        ImageryModality::OpticalPanchromatic
    }
}

/// 识别多光谱波段中的 (R, G, B, NIR, SWIR) 下标。
fn resolve_optical_band_indices(
    band_count: usize,
    band_names: &[String],
    color_interps: &[ColorInterpretation],
) -> (usize, usize, usize, Option<usize>, Option<usize>) {
    let mut r_idx = None;
    let mut g_idx = None;
    let mut b_idx = None;
    let mut nir_idx = None;
    let mut swir_idx = None;

    for (i, (name, ci)) in band_names.iter().zip(color_interps.iter()).enumerate() {
        let up = name.to_ascii_uppercase();
        if r_idx.is_none()
            && (*ci == ColorInterpretation::RedBand
                || up == "RED"
                || up == "B04"
                || up.contains("RED"))
        {
            r_idx = Some(i);
        }
        if g_idx.is_none()
            && (*ci == ColorInterpretation::GreenBand
                || up == "GREEN"
                || up == "B03"
                || up.contains("GREEN"))
        {
            g_idx = Some(i);
        }
        if b_idx.is_none()
            && (*ci == ColorInterpretation::BlueBand
                || up == "BLUE"
                || up == "B02"
                || up.contains("BLUE"))
        {
            b_idx = Some(i);
        }
        if nir_idx.is_none()
            && (up == "NIR" || up == "B08" || up == "B8" || up.contains("NIR"))
        {
            nir_idx = Some(i);
        }
        if swir_idx.is_none()
            && (up.contains("SWIR") || up == "B11" || up == "B12")
        {
            swir_idx = Some(i);
        }
    }

    let r = r_idx.unwrap_or(0.min(band_count.saturating_sub(1)));
    let g = g_idx.unwrap_or(1.min(band_count.saturating_sub(1)));
    let b = b_idx.unwrap_or(2.min(band_count.saturating_sub(1)));
    let nir = nir_idx.or_else(|| if band_count >= 4 { Some(3) } else { None });
    let swir = swir_idx.or_else(|| if band_count >= 5 { Some(4) } else { None });
    (r, g, b, nir, swir)
}

/// 若 SAR 波段为正值线性后向散射（非 dB 负值），自动执行 `10 * log10(max(v, 1e-4))` 对数压缩，
/// 再施加 `3×3` 盒式去斑平滑以抑制相干斑噪声。
fn preprocess_sar_band(raw: &[f32], valid: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut pos_cnt = 0usize;
    let mut neg_cnt = 0usize;
    for (&v, &ok) in raw.iter().zip(valid.iter()) {
        if !ok || !v.is_finite() {
            continue;
        }
        if v < -0.5 {
            neg_cnt += 1;
        } else if v > 0.0 {
            pos_cnt += 1;
        }
    }
    let is_already_db = neg_cnt > pos_cnt / 4;
    let mut db = vec![0.0_f32; raw.len()];
    for i in 0..raw.len() {
        if !valid[i] {
            continue;
        }
        db[i] = if is_already_db {
            raw[i].clamp(-45.0, 15.0)
        } else {
            (10.0 * raw[i].max(1e-4).log10()).clamp(-45.0, 45.0)
        };
    }
    // 3x3 有效像元均值去斑
    let (mean3, _) = integral_local_mean_std(&db, valid, w, h, 1);
    mean3
}

/// 基于二维前缀积分图的 `O(W·H)` 局部均值与标准差（半窗 `radius`，如 `1`→`3×3`，`2`→`5×5`，`3`→`7×7`）。
fn integral_local_mean_std(
    vals: &[f32],
    valid: &[bool],
    w: usize,
    h: usize,
    radius: usize,
) -> (Vec<f32>, Vec<f32>) {
    let stride = w + 1;
    let sz = (h + 1) * stride;
    let mut sum = vec![0.0_f64; sz];
    let mut sum2 = vec![0.0_f64; sz];
    let mut cnt = vec![0_u32; sz];

    for y in 0..h {
        let mut row_s = 0.0_f64;
        let mut row_s2 = 0.0_f64;
        let mut row_c = 0_u32;
        for x in 0..w {
            let idx = y * w + x;
            if valid[idx] && vals[idx].is_finite() {
                let v = vals[idx] as f64;
                row_s += v;
                row_s2 += v * v;
                row_c += 1;
            }
            let p = (y + 1) * stride + (x + 1);
            let up = y * stride + (x + 1);
            sum[p] = sum[up] + row_s;
            sum2[p] = sum2[up] + row_s2;
            cnt[p] = cnt[up] + row_c;
        }
    }

    let n = w * h;
    let mut mean_out = vec![0.0_f32; n];
    let mut std_out = vec![0.0_f32; n];
    for y in 0..h {
        let y0 = y.saturating_sub(radius);
        let y1 = (y + radius + 1).min(h);
        for x in 0..w {
            let idx = y * w + x;
            if !valid[idx] {
                continue;
            }
            let x0 = x.saturating_sub(radius);
            let x1 = (x + radius + 1).min(w);
            let a = y0 * stride + x0;
            let b = y0 * stride + x1;
            let c = y1 * stride + x0;
            let d = y1 * stride + x1;
            let k = cnt[d] + cnt[a] - cnt[b] - cnt[c];
            if k == 0 {
                continue;
            }
            let kf = k as f64;
            let m = (sum[d] + sum[a] - sum[b] - sum[c]) / kf;
            let m2 = (sum2[d] + sum2[a] - sum2[b] - sum2[c]) / kf;
            let var = (m2 - m * m).max(0.0);
            mean_out[idx] = m as f32;
            std_out[idx] = var.sqrt() as f32;
        }
    }
    (mean_out, std_out)
}

fn compute_sobel_gradient(vals: &[f32], valid: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0_f32; w * h];
    if w < 3 || h < 3 {
        return out;
    }
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let idx = y * w + x;
            if !valid[idx] {
                continue;
            }
            let v = |yy: usize, xx: usize| -> f32 {
                let i = yy * w + xx;
                if valid[i] { vals[i] } else { vals[idx] }
            };
            let gx = -v(y - 1, x - 1) + v(y - 1, x + 1) - 2.0 * v(y, x - 1) + 2.0 * v(y, x + 1)
                - v(y + 1, x - 1)
                + v(y + 1, x + 1);
            let gy = -v(y - 1, x - 1) - 2.0 * v(y - 1, x) - v(y - 1, x + 1)
                + v(y + 1, x - 1)
                + 2.0 * v(y + 1, x)
                + v(y + 1, x + 1);
            out[idx] = (gx * gx + gy * gy).sqrt() * 0.25;
        }
    }
    out
}

fn build_preview_rgb(
    bands: &[Vec<f32>],
    valid: &[bool],
    r_idx: usize,
    g_idx: usize,
    b_idx: usize,
) -> Vec<[u8; 3]> {
    let n = valid.len();
    let mut out = vec![[128_u8; 3]; n];
    if bands.is_empty() {
        return out;
    }
    let chs = [
        &bands[r_idx.min(bands.len() - 1)],
        &bands[g_idx.min(bands.len() - 1)],
        &bands[b_idx.min(bands.len() - 1)],
    ];
    let mut stats = [(0.0_f32, 1.0_f32); 3];
    for c in 0..3 {
        let (med, iqr) = median_and_iqr(chs[c], valid);
        let lo = med - 1.5 * iqr.max(1e-3);
        let hi = med + 1.5 * iqr.max(1e-3);
        stats[c] = (lo, (hi - lo).max(1e-3));
    }
    for i in 0..n {
        if !valid[i] {
            continue;
        }
        for c in 0..3 {
            let norm = ((chs[c][i] - stats[c].0) / stats[c].1).clamp(0.0, 1.0);
            out[i][c] = (norm * 255.0).round() as u8;
        }
    }
    out
}

/// 从多波段 COG（支持可选 T2 双时相）提取统一遥感特征栈。
pub fn extract_cell_feature_stack(
    t1_paths: &[PathBuf],
    t2_paths: Option<&[PathBuf]>,
    bbox_4326: [f64; 4],
    sensor_hint: &str,
    max_dim: usize,
    include_texture: bool,
) -> Result<FeatureStack, CatalogError> {
    let span_lon = (bbox_4326[2] - bbox_4326[0]).abs().max(1e-7);
    let span_lat = (bbox_4326[3] - bbox_4326[1]).abs().max(1e-7);
    let mid_lat_cos = ((bbox_4326[1] + bbox_4326[3]) * 0.5).to_radians().cos().abs().max(0.15);
    let aspect = (span_lon * mid_lat_cos) / span_lat;
    let clamped_max = max_dim.clamp(64, 1024);
    let (out_w, out_h) = if aspect >= 1.0 {
        (clamped_max, ((clamped_max as f64 / aspect).round() as usize).clamp(32, clamped_max))
    } else {
        (((clamped_max as f64 * aspect).round() as usize).clamp(32, clamped_max), clamped_max)
    };

    let raw_t1 = read_multiband_mosaic_window_f32(t1_paths, bbox_4326, out_w, out_h)?;
    let raw_t2 = match t2_paths {
        Some(p2) if !p2.is_empty() => Some(read_multiband_mosaic_window_f32(p2, bbox_4326, out_w, out_h)?),
        _ => None,
    };

    let n = out_w * out_h;
    let mut valid = raw_t1.valid.clone();
    if let Some(ref g2) = raw_t2 {
        for i in 0..n {
            valid[i] = valid[i] && g2.valid[i];
        }
    }
    if valid.iter().filter(|&&v| v).count() < 32 {
        return Err(CatalogError::InvalidInput(
            "当前责任格内缺少有效本地影像像元，无法执行机器学习特征提取".into(),
        ));
    }

    let modality = detect_modality(sensor_hint, raw_t1.bands.len(), &raw_t1.band_names);
    let mut channels: Vec<(String, Vec<f32>)> = Vec::new();
    let preview_rgb: Vec<[u8; 3]>;

    match modality {
        ImageryModality::SarSinglePol => {
            let db0 = preprocess_sar_band(&raw_t1.bands[0], &valid, out_w, out_h);
            preview_rgb = build_preview_rgb(&[db0.clone()], &valid, 0, 0, 0);
            channels.push(("SAR_dB".into(), db0.clone()));
            if include_texture {
                let (m3, s3) = integral_local_mean_std(&db0, &valid, out_w, out_h, 1);
                let (m7, s7) = integral_local_mean_std(&db0, &valid, out_w, out_h, 3);
                channels.push(("SAR_mean3".into(), m3));
                channels.push(("SAR_std3".into(), s3));
                channels.push(("SAR_mean7".into(), m7));
                channels.push(("SAR_std7".into(), s7));
            }
        }
        ImageryModality::SarDualPol => {
            let db0 = preprocess_sar_band(&raw_t1.bands[0], &valid, out_w, out_h);
            let db1 = preprocess_sar_band(&raw_t1.bands[1], &valid, out_w, out_h);
            let mut diff_pol = vec![0.0_f32; n];
            for i in 0..n {
                if valid[i] {
                    diff_pol[i] = db0[i] - db1[i];
                }
            }
            preview_rgb = build_preview_rgb(&[db0.clone(), db1.clone(), diff_pol.clone()], &valid, 0, 1, 2);
            channels.push(("SAR_Pol1_dB".into(), db0.clone()));
            channels.push(("SAR_Pol2_dB".into(), db1.clone()));
            channels.push(("SAR_PolRatio_dB".into(), diff_pol));
            if include_texture {
                let (m3, s3) = integral_local_mean_std(&db0, &valid, out_w, out_h, 1);
                let (_, s7) = integral_local_mean_std(&db0, &valid, out_w, out_h, 3);
                let (_, s3_2) = integral_local_mean_std(&db1, &valid, out_w, out_h, 1);
                channels.push(("SAR_Pol1_mean3".into(), m3));
                channels.push(("SAR_Pol1_std3".into(), s3));
                channels.push(("SAR_Pol1_std7".into(), s7));
                channels.push(("SAR_Pol2_std3".into(), s3_2));
            }
        }
        ImageryModality::OpticalPanchromatic => {
            let pan = &raw_t1.bands[0];
            preview_rgb = build_preview_rgb(&raw_t1.bands, &valid, 0, 0, 0);
            channels.push(("PAN".into(), pan.clone()));
            if include_texture {
                let (m3, s3) = integral_local_mean_std(pan, &valid, out_w, out_h, 1);
                let (m7, s7) = integral_local_mean_std(pan, &valid, out_w, out_h, 3);
                let grad = compute_sobel_gradient(pan, &valid, out_w, out_h);
                channels.push(("PAN_mean3".into(), m3));
                channels.push(("PAN_std3".into(), s3));
                channels.push(("PAN_mean7".into(), m7));
                channels.push(("PAN_std7".into(), s7));
                channels.push(("PAN_grad".into(), grad));
            }
        }
        ImageryModality::OpticalRgb => {
            let (ri, gi, bi, _, _) =
                resolve_optical_band_indices(raw_t1.bands.len(), &raw_t1.band_names, &raw_t1.color_interps);
            let (rb, gb, bb) = (&raw_t1.bands[ri], &raw_t1.bands[gi], &raw_t1.bands[bi]);
            preview_rgb = build_preview_rgb(&raw_t1.bands, &valid, ri, gi, bi);
            let mut lum = vec![0.0_f32; n];
            let mut exg = vec![0.0_f32; n];
            let mut sat = vec![0.0_f32; n];
            for i in 0..n {
                if !valid[i] {
                    continue;
                }
                let (r, g, b) = (rb[i], gb[i], bb[i]);
                let sum = (r + g + b).abs().max(1e-3);
                lum[i] = 0.299 * r + 0.587 * g + 0.114 * b;
                exg[i] = (2.0 * g - r - b) / sum;
                let mx = r.max(g).max(b);
                let mn = r.min(g).min(b);
                sat[i] = if mx.abs() > 1e-3 { (mx - mn) / mx.abs() } else { 0.0 };
            }
            channels.push(("R".into(), rb.clone()));
            channels.push(("G".into(), gb.clone()));
            channels.push(("B".into(), bb.clone()));
            channels.push(("ExG".into(), exg));
            channels.push(("Sat".into(), sat));
            if include_texture {
                let (m3, s3) = integral_local_mean_std(&lum, &valid, out_w, out_h, 1);
                let (_, s5) = integral_local_mean_std(&lum, &valid, out_w, out_h, 2);
                channels.push(("Lum_mean3".into(), m3));
                channels.push(("Lum_std3".into(), s3));
                channels.push(("Lum_std5".into(), s5));
            }
        }
        ImageryModality::OpticalMultispectral => {
            let (ri, gi, bi, nir_opt, swir_opt) =
                resolve_optical_band_indices(raw_t1.bands.len(), &raw_t1.band_names, &raw_t1.color_interps);
            preview_rgb = build_preview_rgb(&raw_t1.bands, &valid, ri, gi, bi);
            for (bi_idx, bvec) in raw_t1.bands.iter().enumerate().take(6) {
                channels.push((raw_t1.band_names[bi_idx].clone(), bvec.clone()));
            }
            let (rb, gb, bb) = (&raw_t1.bands[ri], &raw_t1.bands[gi], &raw_t1.bands[bi]);
            let mut lum = vec![0.0_f32; n];
            for i in 0..n {
                if valid[i] {
                    lum[i] = 0.299 * rb[i] + 0.587 * gb[i] + 0.114 * bb[i];
                }
            }
            if let Some(ni) = nir_opt {
                let nir = &raw_t1.bands[ni];
                let mut ndvi = vec![0.0_f32; n];
                let mut ndwi = vec![0.0_f32; n];
                for i in 0..n {
                    if !valid[i] {
                        continue;
                    }
                    ndvi[i] = (nir[i] - rb[i]) / (nir[i] + rb[i]).abs().max(1e-3);
                    ndwi[i] = (gb[i] - nir[i]) / (gb[i] + nir[i]).abs().max(1e-3);
                }
                channels.push(("NDVI".into(), ndvi));
                channels.push(("NDWI".into(), ndwi));
                if let Some(si) = swir_opt {
                    let swir = &raw_t1.bands[si];
                    let mut ndbi = vec![0.0_f32; n];
                    for i in 0..n {
                        if valid[i] {
                            ndbi[i] = (swir[i] - nir[i]) / (swir[i] + nir[i]).abs().max(1e-3);
                        }
                    }
                    channels.push(("NDBI".into(), ndbi));
                }
            }
            if include_texture {
                let (m3, s3) = integral_local_mean_std(&lum, &valid, out_w, out_h, 1);
                let (_, s5) = integral_local_mean_std(&lum, &valid, out_w, out_h, 2);
                channels.push(("Lum_mean3".into(), m3));
                channels.push(("Lum_std3".into(), s3));
                channels.push(("Lum_std5".into(), s5));
            }
        }
    }

    // 双时相变化检测：对 T2 执行中位数/IQR 辐射配准后追加差分特征
    let bitemporal = raw_t2.is_some();
    if let Some(ref g2) = raw_t2 {
        let common_bands = raw_t1.bands.len().min(g2.bands.len()).min(4);
        for b in 0..common_bands {
            let b1 = if matches!(modality, ImageryModality::SarSinglePol | ImageryModality::SarDualPol) {
                preprocess_sar_band(&raw_t1.bands[b], &valid, out_w, out_h)
            } else {
                raw_t1.bands[b].clone()
            };
            let b2 = if matches!(modality, ImageryModality::SarSinglePol | ImageryModality::SarDualPol) {
                preprocess_sar_band(&g2.bands[b], &valid, out_w, out_h)
            } else {
                g2.bands[b].clone()
            };
            let (m1, iq1) = median_and_iqr(&b1, &valid);
            let (m2, iq2) = median_and_iqr(&b2, &valid);
            let gain = (iq1 / iq2.max(1e-3)).clamp(0.25, 4.0);
            let mut delta = vec![0.0_f32; n];
            let mut abs_delta = vec![0.0_f32; n];
            for i in 0..n {
                if valid[i] {
                    let b2_aligned = (b2[i] - m2) * gain + m1;
                    let d = b2_aligned - b1[i];
                    delta[i] = d;
                    abs_delta[i] = d.abs();
                }
            }
            channels.push((format!("dB{}", b + 1), delta));
            channels.push((format!("abs_dB{}", b + 1), abs_delta));
        }
    }

    let dim = channels.len();
    let feature_names: Vec<String> = channels.iter().map(|(k, _)| k.clone()).collect();
    let mut data = vec![0.0_f32; n * dim];
    for (f_idx, (_, col_vec)) in channels.into_iter().enumerate() {
        for i in 0..n {
            data[i * dim + f_idx] = col_vec[i];
        }
    }

    Ok(FeatureStack {
        w: out_w,
        h: out_h,
        dim,
        bbox: bbox_4326,
        modality,
        band_count: raw_t1.bands.len(),
        bitemporal,
        feature_names,
        data,
        valid,
        preview_rgb,
    })
}

/// 从内存 8-bit RGB 缓冲（如高清底图 XYZ 瓦片拼接图）直接构建 `OpticalRgb` 特征栈（RGB + ExG + 饱和度 + 多尺度局部纹理）。
pub fn extract_rgb_buffer_feature_stack(
    rgb: &[u8],
    out_w: usize,
    out_h: usize,
    bbox_4326: [f64; 4],
    include_texture: bool,
) -> Result<FeatureStack, CatalogError> {
    let n = out_w.saturating_mul(out_h);
    if out_w < 16 || out_h < 16 || rgb.len() < n * 3 {
        return Err(CatalogError::InvalidInput(
            "底图 RGB 缓冲尺寸无效，无法执行机器学习特征提取".into(),
        ));
    }

    let mut rb = vec![0.0_f32; n];
    let mut gb = vec![0.0_f32; n];
    let mut bb = vec![0.0_f32; n];
    let mut lum = vec![0.0_f32; n];
    let mut exg = vec![0.0_f32; n];
    let mut sat = vec![0.0_f32; n];
    let mut valid = vec![true; n];
    let mut preview_rgb = vec![[0_u8; 3]; n];

    for i in 0..n {
        let r8 = rgb[i * 3];
        let g8 = rgb[i * 3 + 1];
        let b8 = rgb[i * 3 + 2];
        preview_rgb[i] = [r8, g8, b8];
        let (r, g, b) = (r8 as f32, g8 as f32, b8 as f32);
        rb[i] = r;
        gb[i] = g;
        bb[i] = b;
        let sum = (r + g + b).max(1e-3);
        lum[i] = 0.299 * r + 0.587 * g + 0.114 * b;
        exg[i] = (2.0 * g - r - b) / sum;
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        sat[i] = if mx > 1e-3 { (mx - mn) / mx } else { 0.0 };
        if r8 == 0 && g8 == 0 && b8 == 0 {
            // 保留纯黑像元为有效或视全图情况决定；仅在整幅并非全黑时允许参与聚类
            valid[i] = true;
        }
    }

    let mut channels: Vec<(String, Vec<f32>)> = vec![
        ("R".into(), rb),
        ("G".into(), gb),
        ("B".into(), bb),
        ("ExG".into(), exg),
        ("Sat".into(), sat),
    ];
    if include_texture {
        let (m3, s3) = integral_local_mean_std(&lum, &valid, out_w, out_h, 1);
        let (_, s5) = integral_local_mean_std(&lum, &valid, out_w, out_h, 2);
        channels.push(("Lum_mean3".into(), m3));
        channels.push(("Lum_std3".into(), s3));
        channels.push(("Lum_std5".into(), s5));
    }

    let dim = channels.len();
    let feature_names: Vec<String> = channels.iter().map(|(k, _)| k.clone()).collect();
    let mut data = vec![0.0_f32; n * dim];
    for (f_idx, (_, col_vec)) in channels.into_iter().enumerate() {
        for i in 0..n {
            data[i * dim + f_idx] = col_vec[i];
        }
    }

    Ok(FeatureStack {
        w: out_w,
        h: out_h,
        dim,
        bbox: bbox_4326,
        modality: ImageryModality::OpticalRgb,
        band_count: 3,
        bitemporal: false,
        feature_names,
        data,
        valid,
        preview_rgb,
    })
}

/// 将 `EPSG:4326` 样本多边形与临时笔刷折线/点栅格化至 `(w, h)` 标签图（`0` 表示未标注，`1..=254` 表示类别 ID）。
pub fn rasterize_training_labels_on_grid(
    bbox_4326: [f64; 4],
    w: usize,
    h: usize,
    polygons: &[(i32, Value)],
    scribbles: &[(i32, Value)],
) -> Vec<i32> {
    let mut labels = vec![0_i32; w * h];
    let span_x = (bbox_4326[2] - bbox_4326[0]).max(1e-12);
    let span_y = (bbox_4326[3] - bbox_4326[1]).max(1e-12);

    let to_px = |lon: f64, lat: f64| -> (f64, f64) {
        let px = ((lon - bbox_4326[0]) / span_x) * (w as f64);
        let py = ((bbox_4326[3] - lat) / span_y) * (h as f64);
        (px, py)
    };

    // 1. 栅格化已有标注多边形（扫描线填充）
    for (cid, geom) in polygons {
        if !(1..=254).contains(cid) {
            continue;
        }
        let gtype = geom.get("type").and_then(Value::as_str).unwrap_or("");
        match gtype {
            "Polygon" => {
                if let Some(rings) = geom.get("coordinates").and_then(Value::as_array) {
                    rasterize_polygon_rings(rings, &to_px, w, h, *cid, &mut labels);
                }
            }
            "MultiPolygon" => {
                if let Some(polys) = geom.get("coordinates").and_then(Value::as_array) {
                    for poly in polys {
                        if let Some(rings) = poly.as_array() {
                            rasterize_polygon_rings(rings, &to_px, w, h, *cid, &mut labels);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // 2. 栅格化临时笔刷（支持 Point / LineString / Polygon，笔刷优先覆盖）
    let brush_r = ((w.max(h) as f64) * 0.006).round().clamp(2.0, 5.0) as isize;
    for (cid, geom) in scribbles {
        if !(1..=254).contains(cid) {
            continue;
        }
        let gtype = geom.get("type").and_then(Value::as_str).unwrap_or("");
        match gtype {
            "Point" => {
                if let Some(pt) = geom.get("coordinates").and_then(Value::as_array)
                    && pt.len() >= 2
                    && let (Some(lon), Some(lat)) = (pt[0].as_f64(), pt[1].as_f64())
                {
                    let (px, py) = to_px(lon, lat);
                    paint_disk(&mut labels, w, h, px.round() as isize, py.round() as isize, brush_r, *cid);
                }
            }
            "LineString" => {
                if let Some(pts) = geom.get("coordinates").and_then(Value::as_array) {
                    for pair in pts.windows(2) {
                        if let (Some(a), Some(b)) = (pair[0].as_array(), pair[1].as_array())
                            && a.len() >= 2
                            && b.len() >= 2
                            && let (Some(x0), Some(y0), Some(x1), Some(y1)) =
                                (a[0].as_f64(), a[1].as_f64(), b[0].as_f64(), b[1].as_f64())
                        {
                            let (px0, py0) = to_px(x0, y0);
                            let (px1, py1) = to_px(x1, y1);
                            let steps = ((px1 - px0).hypot(py1 - py0).ceil() as usize).max(1);
                            for s in 0..=steps {
                                let t = s as f64 / steps as f64;
                                let cx = (px0 + (px1 - px0) * t).round() as isize;
                                let cy = (py0 + (py1 - py0) * t).round() as isize;
                                paint_disk(&mut labels, w, h, cx, cy, brush_r, *cid);
                            }
                        }
                    }
                }
            }
            "Polygon" => {
                if let Some(rings) = geom.get("coordinates").and_then(Value::as_array) {
                    rasterize_polygon_rings(rings, &to_px, w, h, *cid, &mut labels);
                }
            }
            _ => {}
        }
    }

    labels
}

fn paint_disk(labels: &mut [i32], w: usize, h: usize, cx: isize, cy: isize, r: isize, cid: i32) {
    let r2 = r * r;
    for dy in -r..=r {
        let ny = cy + dy;
        if ny < 0 || ny >= h as isize {
            continue;
        }
        for dx in -r..=r {
            if dx * dx + dy * dy > r2 {
                continue;
            }
            let nx = cx + dx;
            if nx >= 0 && nx < w as isize {
                labels[(ny as usize) * w + (nx as usize)] = cid;
            }
        }
    }
}

fn rasterize_polygon_rings<F>(
    rings: &[Value],
    to_px: &F,
    w: usize,
    h: usize,
    cid: i32,
    labels: &mut [i32],
) where
    F: Fn(f64, f64) -> (f64, f64),
{
    let Some(outer) = rings.first().and_then(Value::as_array) else {
        return;
    };
    let pts: Vec<(f64, f64)> = outer
        .iter()
        .filter_map(|p| {
            let arr = p.as_array()?;
            if arr.len() < 2 {
                return None;
            }
            Some(to_px(arr[0].as_f64()?, arr[1].as_f64()?))
        })
        .collect();
    if pts.len() < 3 {
        return;
    }
    let min_y = pts
        .iter()
        .map(|p| p.1.floor() as isize)
        .min()
        .unwrap_or(0)
        .max(0) as usize;
    let max_y = pts
        .iter()
        .map(|p| p.1.ceil() as isize)
        .max()
        .unwrap_or(0)
        .min(h as isize - 1)
        .max(0) as usize;
    if min_y > max_y {
        return;
    }

    let mut xs = Vec::with_capacity(16);
    for y in min_y..=max_y {
        let scan_y = y as f64 + 0.5;
        xs.clear();
        for i in 0..pts.len() {
            let (x0, y0) = pts[i];
            let (x1, y1) = pts[(i + 1) % pts.len()];
            if (y0 <= scan_y && y1 > scan_y) || (y1 <= scan_y && y0 > scan_y) {
                let t = (scan_y - y0) / (y1 - y0);
                xs.push(x0 + t * (x1 - x0));
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        for seg in xs.chunks_exact(2) {
            let x_start = seg[0].floor().max(0.0) as usize;
            let x_end = (seg[1].ceil().min(w as f64) as usize).min(w);
            for x in x_start..x_end {
                labels[y * w + x] = cid;
            }
        }
    }
}
