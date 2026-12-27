//! 遥感影像定量分析与探查模块（`cangling-catalog` 内置三期能力）
//!
//! - **第一期**：多波段 / SAR 双域（线性 + 对数分贝）256 桶直方图、分位数统计、局部视野 DRA 与 COG 结构体检；
//! - **第二期**：原生 16-bit / Float32 像元探针（中心像元 + `3×3` 邻域均值、光谱波长、实时 `NDVI` / `NDWI` 与 SAR `dB`）；
//! - **第三期**：沿测地折线等距采样的空间剖面线（Spatial Transect）断面分析。

use std::path::{Path, PathBuf};

use catalog_core::CatalogError;
use gdal::{
    Dataset, GeoTransform, GeoTransformEx as _, Metadata as _,
    raster::{ColorInterpretation, GdalDataType, ResampleAlg},
    spatial_ref::{AxisMappingStrategy, CoordTransform, SpatialRef},
};
use serde::{Deserialize, Serialize};

pub const ANALYTICS_SCHEMA_VERSION: u32 = 1;
const HIST_BINS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SarCalibrationHint {
    None,
    /// 入库时已将线性后向散射按 `[min_db, max_db] -> [1, 65535]` 分贝量化的 `UInt16` 栅格（如 Sentinel-1 RTC）
    PreQuantizedDb { min_db: f64, max_db: f64 },
    /// 线性振幅/功率栅格（如 Capella `_GEO_` `UInt16`，可选附带 `scale_factor` 辐射定标因子）
    LinearAmplitude { scale_factor: Option<f64> },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CogStructureProfile {
    pub width: u32,
    pub height: u32,
    pub band_count: usize,
    pub usable_color_bands: usize,
    pub data_type: String,
    pub crs: String,
    pub block_size: [u32; 2],
    pub compression: String,
    pub is_tiled_cog: bool,
    pub overviews: Vec<[u32; 2]>,
    pub nodata: Option<f64>,
    pub valid_pixel_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BandHistogramStats {
    pub band: usize,
    pub name: String,
    pub wavelength_nm: Option<f64>,
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    pub stddev: f64,
    pub p005: f64,
    pub p02: f64,
    pub p50: f64,
    pub p98: f64,
    pub p995: f64,
    pub is_log_domain: bool,
    pub hist_min: f64,
    pub hist_max: f64,
    pub bins: Vec<u32>,
    pub recommended_mode: String,
    pub recommended_min: f64,
    pub recommended_max: f64,
    pub recommended_gamma: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RasterAnalyticsReport {
    pub schema_version: u32,
    /// `"scene"`（整景统计）或 `"viewport"`（当前视野 / AOI 局部统计 DRA）
    pub scope: String,
    pub bbox_wgs84: Option<[f64; 4]>,
    pub scene_count: usize,
    /// 多景合并统计时，若检测到跨传感器/不同定标量纲（如对数 dB 量化与线性振幅混合、数值中位数跨度 > 8× 或波段/位深不一致）则为 `true`
    #[serde(default)]
    pub heterogeneous_domains: bool,
    pub structure: CogStructureProfile,
    pub bands: Vec<BandHistogramStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BandProbeSample {
    pub band: usize,
    pub name: String,
    pub wavelength_nm: Option<f64>,
    pub center_value: f64,
    pub mean_3x3: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RasterPointProbe {
    pub lon: f64,
    pub lat: f64,
    pub pixel_col: f64,
    pub pixel_row: f64,
    pub crs: String,
    pub data_type: String,
    pub bands: Vec<BandProbeSample>,
    pub ndvi: Option<f64>,
    pub ndwi: Option<f64>,
    pub sar_db: Option<f64>,
    pub sar_db_3x3: Option<f64>,
    pub sar_db_unit: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransectSamplePoint {
    pub index: usize,
    pub distance_m: f64,
    pub lon: f64,
    pub lat: f64,
    pub valid: bool,
    pub bands: Vec<f64>,
    pub ndvi: Option<f64>,
    pub ndwi: Option<f64>,
    pub sar_db: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RasterTransectReport {
    pub total_length_m: f64,
    pub step_count: usize,
    pub valid_count: usize,
    pub band_names: Vec<String>,
    pub has_ndvi: bool,
    pub has_ndwi: bool,
    pub has_sar_db: bool,
    pub sar_db_unit: Option<String>,
    pub is_log_domain: bool,
    pub points: Vec<TransectSamplePoint>,
}

fn gdal_dtype_label(dt: GdalDataType) -> &'static str {
    match dt {
        GdalDataType::UInt8 => "UInt8",
        GdalDataType::Int8 => "Int8",
        GdalDataType::UInt16 => "UInt16",
        GdalDataType::Int16 => "Int16",
        GdalDataType::UInt32 => "UInt32",
        GdalDataType::Int32 => "Int32",
        GdalDataType::UInt64 => "UInt64",
        GdalDataType::Int64 => "Int64",
        GdalDataType::Float32 => "Float32",
        GdalDataType::Float64 => "Float64",
        GdalDataType::Unknown => "Unknown",
    }
}

fn detect_usable_color_bands(ds: &Dataset) -> usize {
    let total = ds.raster_count();
    if total <= 1 {
        return total;
    }
    let has_trailing_alpha = ds
        .rasterband(total)
        .ok()
        .is_some_and(|rb| rb.color_interpretation() == ColorInterpretation::AlphaBand);
    if has_trailing_alpha {
        total.saturating_sub(1).max(1)
    } else {
        total
    }
}

fn infer_band_name_and_wavelength(
    ds: &Dataset,
    band_idx: usize,
    usable_color_bands: usize,
    is_sar_hint: bool,
) -> (String, Option<f64>) {
    let Ok(rb) = ds.rasterband(band_idx) else {
        return (format!("Band {band_idx}"), None);
    };
    let wl = rb
        .metadata_item("WAVELENGTH", "")
        .or_else(|| rb.metadata_item("wavelength_nm", ""))
        .or_else(|| rb.metadata_item("CENTRAL_WAVELENGTH_NM", ""))
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| *v > 100.0 && *v < 20_000.0);

    let desc = rb.description().unwrap_or_default().trim().to_string();
    if !desc.is_empty() && !desc.eq_ignore_ascii_case("undefined") {
        return (desc, wl);
    }

    if is_sar_hint && usable_color_bands == 1 {
        return ("SAR 后向散射".into(), None);
    }
    if is_sar_hint && usable_color_bands == 2 {
        let pol = if band_idx == 1 { "SAR 同极化" } else { "SAR 交叉极化" };
        return (pol.into(), None);
    }

    match rb.color_interpretation() {
        ColorInterpretation::RedBand => ("Red (红光)".into(), wl.or(Some(665.0))),
        ColorInterpretation::GreenBand => ("Green (绿光)".into(), wl.or(Some(560.0))),
        ColorInterpretation::BlueBand => ("Blue (蓝光)".into(), wl.or(Some(490.0))),
        ColorInterpretation::GrayIndex if usable_color_bands == 1 => ("单波段强度".into(), wl),
        _ => {
            if usable_color_bands == 4 {
                match band_idx {
                    1 => ("B1 Red (红光)".into(), wl.or(Some(665.0))),
                    2 => ("B2 Green (绿光)".into(), wl.or(Some(560.0))),
                    3 => ("B3 Blue (蓝光)".into(), wl.or(Some(490.0))),
                    4 => ("B4 NIR (近红外)".into(), wl.or(Some(842.0))),
                    _ => (format!("Band {band_idx}"), wl),
                }
            } else if usable_color_bands == 3 {
                match band_idx {
                    1 => ("Red (红光)".into(), wl.or(Some(665.0))),
                    2 => ("Green (绿光)".into(), wl.or(Some(560.0))),
                    3 => ("Blue (蓝光)".into(), wl.or(Some(490.0))),
                    _ => (format!("Band {band_idx}"), wl),
                }
            } else {
                (format!("Band {band_idx}"), wl)
            }
        }
    }
}

fn probe_embedded_capella_scale_factor(ds: &Dataset) -> Option<f64> {
    let desc = ds.metadata_item("TIFFTAG_IMAGEDESCRIPTION", "")?;
    let val: serde_json::Value = serde_json::from_str(desc.trim()).ok()?;
    val.get("collect")
        .and_then(|c| c.get("image"))
        .and_then(|im| im.get("scale_factor"))
        .or_else(|| val.get("scale_factor"))
        .and_then(|v| v.as_f64())
        .filter(|&sf| sf > 0.0 && sf.is_finite())
}

fn convert_value_to_sar_db(
    raw_val: f64,
    calib: SarCalibrationHint,
    embedded_scale: Option<f64>,
) -> Option<(f64, &'static str)> {
    if !raw_val.is_finite() || raw_val <= 0.0 {
        return None;
    }
    match calib {
        SarCalibrationHint::None => None,
        SarCalibrationHint::PreQuantizedDb { min_db, max_db } => {
            let t = ((raw_val - 1.0) / 65534.0).clamp(0.0, 1.0);
            let db = min_db + t * (max_db - min_db);
            Some((((db * 100.0).round()) / 100.0, "γ⁰ dB"))
        }
        SarCalibrationHint::LinearAmplitude { scale_factor } => {
            if let Some(sf) = scale_factor.or(embedded_scale) {
                let amp = (raw_val * sf).max(1e-12);
                let db = 20.0 * amp.log10();
                Some((((db * 100.0).round()) / 100.0, "σ⁰ dB"))
            } else {
                // 未嵌入定标系数的 16-bit 振幅图：给出相对于满量程 65535 的相对分贝读数 dBFS 与对数振幅
                let db = 20.0 * (raw_val / 65535.0).max(1e-12).log10();
                Some((((db * 100.0).round()) / 100.0, "dBFS"))
            }
        }
    }
}

fn round4(v: f64) -> f64 {
    if !v.is_finite() {
        0.0
    } else {
        (v * 10_000.0).round() / 10_000.0
    }
}

/// 将可选的 WGS84 `[west, south, east, north]` 视口投影裁剪到栅格原生像素窗口 `(x0, y0, win_w, win_h)`。
fn project_wgs84_bbox_to_pixel_window(
    ds: &Dataset,
    gt: &GeoTransform,
    bbox_wgs84: [f64; 4],
) -> Option<(usize, usize, usize, usize)> {
    let (src_w, src_h) = ds.raster_size();
    if src_w == 0 || src_h == 0 {
        return None;
    }
    let inv_gt = gt.invert().ok()?;
    let mut src_srs = ds.spatial_ref().ok()?;
    src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let mut wgs84 = SpatialRef::from_epsg(4326).ok()?;
    wgs84.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let ct = CoordTransform::new(&wgs84, &src_srs).ok()?;

    let [w, s, e, n] = bbox_wgs84;
    if e <= w || n <= s {
        return None;
    }
    let mut xs = Vec::with_capacity(25);
    let mut ys = Vec::with_capacity(25);
    for iy in 0..5 {
        let lat = s + (n - s) * (iy as f64) / 4.0;
        for ix in 0..5 {
            let lon = w + (e - w) * (ix as f64) / 4.0;
            xs.push(lon);
            ys.push(lat);
        }
    }
    let mut zs = vec![0.0; xs.len()];
    ct.transform_coords(&mut xs, &mut ys, &mut zs).ok()?;

    let mut min_c = f64::INFINITY;
    let mut max_c = f64::NEG_INFINITY;
    let mut min_r = f64::INFINITY;
    let mut max_r = f64::NEG_INFINITY;
    for (&gx, &gy) in xs.iter().zip(ys.iter()) {
        if gx.is_finite() && gy.is_finite() {
            let (c, r) = inv_gt.apply(gx, gy);
            if c.is_finite() && r.is_finite() {
                min_c = min_c.min(c);
                max_c = max_c.max(c);
                min_r = min_r.min(r);
                max_r = max_r.max(r);
            }
        }
    }
    if !min_c.is_finite() || max_c <= 0.0 || min_c >= (src_w as f64) || max_r <= 0.0 || min_r >= (src_h as f64) {
        return None;
    }
    let x0 = (min_c.floor().max(0.0) as usize).min(src_w - 1);
    let y0 = (min_r.floor().max(0.0) as usize).min(src_h - 1);
    let x1 = (max_c.ceil().clamp((x0 + 1) as f64, src_w as f64)) as usize;
    let y1 = (max_r.ceil().clamp((y0 + 1) as f64, src_h as f64)) as usize;
    Some((x0, y0, x1 - x0, y1 - y0))
}

/// 第一期：计算单景或多景镶嵌（整景 / 当前地图视野 `viewport_bbox_wgs84`）的多波段/SAR 双域 256 桶直方图、分位数与 COG 结构体检报告。
pub fn compute_raster_analytics_stats(
    paths: &[PathBuf],
    viewport_bbox_wgs84: Option<[f64; 4]>,
    is_sar_hint: bool,
) -> Result<RasterAnalyticsReport, CatalogError> {
    if paths.is_empty() {
        return Err(CatalogError::NotFound("未提供可分析的本地 COG 栅格路径".into()));
    }
    let primary_ds = Dataset::open(&paths[0]).map_err(|e| {
        CatalogError::Internal(format!("打开栅格 {} 统计直方图失败: {e}", paths[0].display()))
    })?;
    let (width, height) = primary_ds.raster_size();
    let band_count = primary_ds.raster_count();
    if width == 0 || height == 0 || band_count == 0 {
        return Err(CatalogError::InvalidInput("栅格尺寸或波段数为 0".into()));
    }
    let usable_color = detect_usable_color_bands(&primary_ds);
    let b1 = primary_ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取主波段失败: {e}")))?;
    let dtype = gdal_dtype_label(b1.band_type()).to_string();
    let is_uint8 = b1.band_type() == GdalDataType::UInt8;
    let nodata = b1.no_data_value();
    let (bx, by) = b1.block_size();
    let ov_count = b1.overview_count().unwrap_or(0).max(0) as usize;
    let mut overviews = Vec::with_capacity(ov_count);
    for idx in 0..ov_count {
        if let Ok(ov) = b1.overview(idx) {
            let (ow, oh) = ov.size();
            overviews.push([ow as u32, oh as u32]);
        }
    }
    let compression = primary_ds
        .metadata_item("COMPRESSION", "IMAGE_STRUCTURE")
        .unwrap_or_else(|| "NONE".into());
    let layout = primary_ds
        .metadata_item("LAYOUT", "IMAGE_STRUCTURE")
        .unwrap_or_default();
    let is_tiled_cog = layout.eq_ignore_ascii_case("COG") || (bx <= 1024 && by <= 1024 && by > 1);
    let crs = primary_ds
        .spatial_ref()
        .ok()
        .and_then(|s| s.authority().or_else(|_| s.to_wkt()).ok())
        .unwrap_or_else(|| "EPSG:4326".into());

    let max_scenes = paths.len().min(10);
    let mut per_band_samples: Vec<Vec<f32>> = vec![Vec::new(); usable_color];
    let mut total_sampled_cells = 0_usize;
    let mut valid_sampled_cells = 0_usize;
    // 记录每景主波段的快速辐射特征：(dtype, usable_bands, is_log_domain, p50)
    let mut scene_signatures: Vec<(String, usize, bool, f64)> = Vec::with_capacity(max_scenes);

    for scene_path in paths.iter().take(max_scenes) {
        let Ok(ds) = Dataset::open(scene_path) else {
            continue;
        };
        let (sw, sh) = ds.raster_size();
        let sc_raw_usable = detect_usable_color_bands(&ds);
        let sc_usable = sc_raw_usable.min(usable_color);
        if sw == 0 || sh == 0 || sc_usable == 0 {
            continue;
        }
        let Ok(sc_b1) = ds.rasterband(1) else {
            continue;
        };
        let sc_dtype = gdal_dtype_label(sc_b1.band_type()).to_string();
        let sc_is_uint8 = sc_b1.band_type() == GdalDataType::UInt8;
        let Ok(gt) = ds.geo_transform() else {
            continue;
        };
        let win = if let Some(vbox) = viewport_bbox_wgs84 {
            match project_wgs84_bbox_to_pixel_window(&ds, &gt, vbox) {
                Some(w) => w,
                None => continue,
            }
        } else {
            (0, 0, sw, sh)
        };
        let (wx0, wy0, ww, wh) = win;
        let out_w = ww.clamp(1, 512);
        let out_h = wh.clamp(1, 512);
        let cell_len = out_w * out_h;

        let mut band_bufs: Vec<Vec<f32>> = Vec::with_capacity(sc_usable);
        let mut band_nds: Vec<Option<f64>> = Vec::with_capacity(sc_usable);
        let mut read_ok = true;
        for b_no in 1..=sc_usable {
            let Ok(rb) = ds.rasterband(b_no) else {
                read_ok = false;
                break;
            };
            band_nds.push(rb.no_data_value());
            match rb.read_as::<f32>(
                (wx0 as isize, wy0 as isize),
                (ww, wh),
                (out_w, out_h),
                Some(ResampleAlg::NearestNeighbour),
            ) {
                Ok(buf) => band_bufs.push(buf.into_shape_and_vec().1),
                Err(_) => {
                    read_ok = false;
                    break;
                }
            }
        }
        if !read_ok || band_bufs.is_empty() {
            continue;
        }

        let b0_start_len = per_band_samples[0].len();
        total_sampled_cells += cell_len;
        for i in 0..cell_len {
            let mut any_valid = false;
            for bi in 0..sc_usable {
                let v = band_bufs[bi][i];
                if !v.is_finite() {
                    continue;
                }
                if let Some(nd) = band_nds[bi]
                    && ((v as f64) - nd).abs() <= 1e-5
                {
                    continue;
                }
                if !sc_is_uint8 && v == 0.0 {
                    continue;
                }
                any_valid = true;
                per_band_samples[bi].push(v);
            }
            if any_valid {
                valid_sampled_cells += 1;
            }
        }

        let sc_b0_slice = &per_band_samples[0][b0_start_len..];
        if sc_b0_slice.len() >= 16 {
            let step = (sc_b0_slice.len() / 4096).max(1);
            let mut sub: Vec<f32> = sc_b0_slice.iter().step_by(step).copied().collect();
            sub.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let m = sub.len();
            let q = |permille: usize| -> f64 {
                sub[((m.saturating_sub(1)) * permille / 1000).min(m - 1)] as f64
            };
            let sp002 = q(2);
            let sp005 = q(5);
            let sp50 = q(500);
            let sp995 = q(995);
            let sc_skew = (sp50 - sp005) / (sp995 - sp005).max(1e-9);
            let sc_is_log = (sc_raw_usable == 1 || is_sar_hint)
                && !sc_is_uint8
                && sp002 > 0.0
                && sc_skew < 0.25;
            scene_signatures.push((sc_dtype, sc_raw_usable, sc_is_log, sp50));
        }
    }

    let sampled_scene_count = if !scene_signatures.is_empty() {
        scene_signatures.len()
    } else if valid_sampled_cells > 0 {
        1
    } else {
        max_scenes
    };
    let heterogeneous_domains = if scene_signatures.len() >= 2 {
        let (ref dt0, ub0, log0, _) = scene_signatures[0];
        let mut min_med = f64::INFINITY;
        let mut max_med = 0.0_f64;
        let mut mismatch = false;
        for (dt, ub, is_lg, med) in &scene_signatures {
            if dt != dt0 || *ub != ub0 || *is_lg != log0 {
                mismatch = true;
            }
            if *med > 0.0 && med.is_finite() {
                min_med = min_med.min(*med);
                max_med = max_med.max(*med);
            }
        }
        mismatch || (min_med.is_finite() && min_med > 0.0 && (max_med / min_med) > 8.0)
    } else {
        false
    };

    let valid_pixel_pct = if total_sampled_cells > 0 {
        (((valid_sampled_cells as f64) / (total_sampled_cells as f64)) * 10_000.0).round() / 100.0
    } else {
        0.0
    };

    let mut band_reports = Vec::with_capacity(usable_color);
    for b_idx in 1..=usable_color {
        let (b_name, wl_nm) =
            infer_band_name_and_wavelength(&primary_ds, b_idx, usable_color, is_sar_hint);
        let vals = &mut per_band_samples[b_idx - 1];
        if vals.is_empty() {
            band_reports.push(BandHistogramStats {
                band: b_idx,
                name: b_name,
                wavelength_nm: wl_nm,
                min: 0.0,
                max: 0.0,
                mean: 0.0,
                stddev: 0.0,
                p005: 0.0,
                p02: 0.0,
                p50: 0.0,
                p98: 0.0,
                p995: 0.0,
                is_log_domain: false,
                hist_min: 0.0,
                hist_max: 255.0,
                bins: vec![0; HIST_BINS],
                recommended_mode: "minmax".into(),
                recommended_min: 0.0,
                recommended_max: 255.0,
                recommended_gamma: 1.0,
            });
            continue;
        }

        vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let n = vals.len();
        let pick = |permille: usize| -> f64 {
            let idx = ((n.saturating_sub(1)) * permille) / 1000;
            vals[idx.min(n - 1)] as f64
        };
        let min_v = vals[0] as f64;
        let max_v = vals[n - 1] as f64;
        let sum: f64 = vals.iter().map(|&x| x as f64).sum();
        let mean = sum / (n as f64);
        let var: f64 = vals
            .iter()
            .map(|&x| {
                let d = (x as f64) - mean;
                d * d
            })
            .sum::<f64>()
            / (n as f64);
        let stddev = var.sqrt();

        let p002 = pick(2);
        let p005 = pick(5);
        let p008 = pick(8);
        let p015 = pick(15);
        let p02 = pick(20);
        let p50 = pick(500);
        let p98 = pick(980);
        let p995 = pick(995);
        let p998 = pick(998);
        let p999 = pick(999);

        let skew_span = (p995 - p005).max(1e-9);
        let skew_ratio = (p50 - p005) / skew_span;
        let is_log_domain =
            (usable_color == 1 || is_sar_hint) && !is_uint8 && p002 > 0.0 && skew_ratio < 0.25;

        let hist_min = if is_log_domain {
            p002.max(1e-7)
        } else {
            p002
        };
        let hist_max = if p999 > hist_min + 1e-6 {
            p999
        } else if max_v > hist_min + 1e-6 {
            max_v
        } else {
            hist_min + 1.0
        };

        let mut bins = vec![0_u32; HIST_BINS];
        if is_log_domain {
            let l_min = hist_min.ln();
            let l_span = (hist_max.ln() - l_min).max(1e-6);
            for &raw in vals.iter() {
                let v = (raw as f64).max(1e-7);
                if v < hist_min || v > hist_max {
                    continue;
                }
                let u = ((v.ln() - l_min) / l_span).clamp(0.0, 0.999999);
                let bi = (u * (HIST_BINS as f64)) as usize;
                bins[bi] += 1;
            }
        } else {
            let span = (hist_max - hist_min).max(1e-6);
            for &raw in vals.iter() {
                let v = raw as f64;
                if v < hist_min || v > hist_max {
                    continue;
                }
                let u = ((v - hist_min) / span).clamp(0.0, 0.999999);
                let bi = (u * (HIST_BINS as f64)) as usize;
                bins[bi] += 1;
            }
        }

        let (rec_mode, rec_min, rec_max, rec_gamma) = if is_log_domain {
            let r_lo = p008.max(1e-6);
            let r_hi = p998.max(r_lo * 1.05);
            ("logminmax".to_string(), round4(r_lo), round4(r_hi), 1.62)
        } else if viewport_bbox_wgs84.is_some() {
            let r_lo = p015;
            let r_hi = p98.max(r_lo + 1.0);
            (
                "minmax".to_string(),
                round4(r_lo),
                round4(r_hi),
                if is_uint8 { 1.0 } else { 1.15 },
            )
        } else {
            let r_lo = p02;
            let r_hi = p98.max(r_lo + 1.0);
            (
                "minmax".to_string(),
                round4(r_lo),
                round4(r_hi),
                if is_uint8 { 1.0 } else { 1.12 },
            )
        };

        band_reports.push(BandHistogramStats {
            band: b_idx,
            name: b_name,
            wavelength_nm: wl_nm,
            min: round4(min_v),
            max: round4(max_v),
            mean: round4(mean),
            stddev: round4(stddev),
            p005: round4(p005),
            p02: round4(p02),
            p50: round4(p50),
            p98: round4(p98),
            p995: round4(p995),
            is_log_domain,
            hist_min: round4(hist_min),
            hist_max: round4(hist_max),
            bins,
            recommended_mode: rec_mode,
            recommended_min: rec_min,
            recommended_max: rec_max,
            recommended_gamma: rec_gamma,
        });
    }

    Ok(RasterAnalyticsReport {
        schema_version: ANALYTICS_SCHEMA_VERSION,
        scope: if viewport_bbox_wgs84.is_some() {
            "viewport".into()
        } else {
            "scene".into()
        },
        bbox_wgs84: viewport_bbox_wgs84,
        scene_count: sampled_scene_count,
        heterogeneous_domains,
        structure: CogStructureProfile {
            width: width as u32,
            height: height as u32,
            band_count,
            usable_color_bands: usable_color,
            data_type: dtype,
            crs,
            block_size: [bx as u32, by as u32],
            compression,
            is_tiled_cog,
            overviews,
            nodata,
            valid_pixel_pct,
        },
        bands: band_reports,
    })
}

/// 第二期：在指定 WGS84 `(lon, lat)` 坐标处探查原生 Level-0 栅格中心像元值、`3×3` 邻域均值、光谱指数及 SAR 后向散射分贝值。
pub fn probe_raster_point(
    path: &Path,
    lon: f64,
    lat: f64,
    is_sar_hint: bool,
    sar_calib: SarCalibrationHint,
) -> Result<Option<RasterPointProbe>, CatalogError> {
    let ds = Dataset::open(path)
        .map_err(|e| CatalogError::Internal(format!("打开栅格探针读取失败: {e}")))?;
    probe_open_dataset_point(&ds, lon, lat, is_sar_hint, sar_calib)
}

fn probe_open_dataset_point(
    ds: &Dataset,
    lon: f64,
    lat: f64,
    is_sar_hint: bool,
    sar_calib: SarCalibrationHint,
) -> Result<Option<RasterPointProbe>, CatalogError> {
    let (w, h) = ds.raster_size();
    let usable = detect_usable_color_bands(ds);
    if w == 0 || h == 0 || usable == 0 {
        return Ok(None);
    }
    let gt = ds
        .geo_transform()
        .map_err(|e| CatalogError::InvalidInput(format!("读取 GeoTransform 失败: {e}")))?;
    let inv_gt = gt
        .invert()
        .map_err(|e| CatalogError::InvalidInput(format!("求逆 GeoTransform 失败: {e}")))?;
    let mut src_srs = ds
        .spatial_ref()
        .map_err(|e| CatalogError::InvalidInput(format!("读取 CRS 失败: {e}")))?;
    src_srs.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let crs_label = src_srs
        .authority()
        .or_else(|_| src_srs.to_wkt())
        .unwrap_or_else(|_| "EPSG:4326".into());

    let mut wgs84 = SpatialRef::from_epsg(4326)
        .map_err(|e| CatalogError::Internal(format!("初始化 EPSG:4326 失败: {e}")))?;
    wgs84.set_axis_mapping_strategy(AxisMappingStrategy::TraditionalGisOrder);
    let ct = CoordTransform::new(&wgs84, &src_srs)
        .map_err(|e| CatalogError::InvalidInput(format!("初始化探针坐标转换失败: {e}")))?;

    let mut xs = [lon];
    let mut ys = [lat];
    let mut zs = [0.0_f64];
    if ct.transform_coords(&mut xs, &mut ys, &mut zs).is_err() {
        return Ok(None);
    }
    let (col, row) = inv_gt.apply(xs[0], ys[0]);
    if !col.is_finite()
        || !row.is_finite()
        || col < 0.0
        || col >= (w as f64)
        || row < 0.0
        || row >= (h as f64)
    {
        return Ok(None);
    }

    let cx = (col.floor() as isize).clamp(0, (w as isize) - 1);
    let cy = (row.floor() as isize).clamp(0, (h as isize) - 1);
    let wx0 = (cx - 1).max(0);
    let wy0 = (cy - 1).max(0);
    let wx1 = (cx + 2).min(w as isize);
    let wy1 = (cy + 2).min(h as isize);
    let ww = (wx1 - wx0) as usize;
    let wh = (wy1 - wy0) as usize;
    let local_cx = (cx - wx0) as usize;
    let local_cy = (cy - wy0) as usize;

    let b1 = ds
        .rasterband(1)
        .map_err(|e| CatalogError::Internal(format!("读取主波段失败: {e}")))?;
    let is_uint8 = b1.band_type() == GdalDataType::UInt8;
    let dtype = gdal_dtype_label(b1.band_type()).to_string();

    // 若携带显式非 SCL 透明 Alpha 通道且中心像元为 0，则视为有效区外
    let total_bands = ds.raster_count();
    if total_bands > usable
        && let Ok(ab) = ds.rasterband(total_bands)
        && ab.band_type() == GdalDataType::UInt8
    {
        let desc = ab.description().unwrap_or_default().to_ascii_lowercase();
        if !desc.contains("scl")
            && !desc.contains("cloud")
            && let Ok(abuf) = ab.read_as::<u8>((cx, cy), (1, 1), (1, 1), None)
            && abuf.data()[0] == 0
        {
            return Ok(None);
        }
    }

    let mut band_samples = Vec::with_capacity(usable);
    let mut any_center_valid = false;
    for b_idx in 1..=usable {
        let rb = ds
            .rasterband(b_idx)
            .map_err(|e| CatalogError::Internal(format!("读取波段 {b_idx} 失败: {e}")))?;
        let nd = rb.no_data_value();
        let buf = rb
            .read_as::<f64>((wx0, wy0), (ww, wh), (ww, wh), None)
            .map_err(|e| CatalogError::Internal(format!("读取 3x3 探针窗口失败: {e}")))?;
        let data = buf.data();
        let center_v = data[local_cy * ww + local_cx];
        let is_valid = |v: f64| -> bool {
            if !v.is_finite() {
                return false;
            }
            if let Some(nd_val) = nd
                && (v - nd_val).abs() <= 1e-5
            {
                return false;
            }
            if !is_uint8 && v == 0.0 {
                return false;
            }
            true
        };
        if is_valid(center_v) {
            any_center_valid = true;
        }
        let mut sum = 0.0;
        let mut cnt = 0_usize;
        for &v in data {
            if is_valid(v) {
                sum += v;
                cnt += 1;
            }
        }
        let mean_v = if cnt > 0 { sum / (cnt as f64) } else { center_v };
        let (b_name, wl_nm) = infer_band_name_and_wavelength(ds, b_idx, usable, is_sar_hint);
        band_samples.push(BandProbeSample {
            band: b_idx,
            name: b_name,
            wavelength_nm: wl_nm,
            center_value: round4(center_v),
            mean_3x3: round4(mean_v),
        });
    }

    if !any_center_valid {
        return Ok(None);
    }

    let (ndvi, ndwi) = if !is_sar_hint && usable >= 4 {
        let red = band_samples[0].center_value;
        let green = band_samples[1].center_value;
        let nir = band_samples[3].center_value;
        let v_ndvi = if (nir + red).abs() > 1e-6 {
            Some(round4(((nir - red) / (nir + red)).clamp(-1.0, 1.0)))
        } else {
            None
        };
        let v_ndwi = if (green + nir).abs() > 1e-6 {
            Some(round4(((green - nir) / (green + nir)).clamp(-1.0, 1.0)))
        } else {
            None
        };
        (v_ndvi, v_ndwi)
    } else {
        (None, None)
    };

    let embedded_sf = if is_sar_hint {
        probe_embedded_capella_scale_factor(ds)
    } else {
        None
    };
    let eff_calib = if is_sar_hint && calib_is_none(sar_calib) {
        SarCalibrationHint::LinearAmplitude {
            scale_factor: embedded_sf,
        }
    } else {
        sar_calib
    };
    let (sar_db, sar_db_unit) =
        match convert_value_to_sar_db(band_samples[0].center_value, eff_calib, embedded_sf) {
            Some((db, unit)) => (Some(db), Some(unit.to_string())),
            None => (None, None),
        };
    let sar_db_3x3 =
        convert_value_to_sar_db(band_samples[0].mean_3x3, eff_calib, embedded_sf).map(|(db, _)| db);

    Ok(Some(RasterPointProbe {
        lon: (lon * 1e6).round() / 1e6,
        lat: (lat * 1e6).round() / 1e6,
        pixel_col: (col * 100.0).round() / 100.0,
        pixel_row: (row * 100.0).round() / 100.0,
        crs: crs_label,
        data_type: dtype,
        bands: band_samples,
        ndvi,
        ndwi,
        sar_db,
        sar_db_3x3,
        sar_db_unit,
    }))
}

fn calib_is_none(c: SarCalibrationHint) -> bool {
    matches!(c, SarCalibrationHint::None)
}

fn haversine_m(a: [f64; 2], b: [f64; 2]) -> f64 {
    const R: f64 = 6_371_008.8;
    let dlat = (b[1] - a[1]).to_radians();
    let dlon = (b[0] - a[0]).to_radians();
    let lat1 = a[1].to_radians();
    let lat2 = b[1].to_radians();
    let h = (dlat * 0.5).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon * 0.5).sin().powi(2);
    2.0 * R * h.sqrt().clamp(0.0, 1.0).asin()
}

/// 第三期：沿用户绘制的 WGS84 折线 `coords_lonlat` 等距测地采样 `steps`（`16..=256`）个断面点。
pub fn sample_raster_transect(
    paths: &[PathBuf],
    coords_lonlat: &[[f64; 2]],
    steps: usize,
    is_sar_hint: bool,
    sar_calib: SarCalibrationHint,
) -> Result<RasterTransectReport, CatalogError> {
    if paths.is_empty() {
        return Err(CatalogError::NotFound("未提供用于空间剖面分析的本地 COG 资产".into()));
    }
    if coords_lonlat.len() < 2 {
        return Err(CatalogError::InvalidInput("空间剖面线至少需要 2 个经纬度顶点".into()));
    }
    let clamped_steps = steps.clamp(16, 256);

    let mut seg_cum = Vec::with_capacity(coords_lonlat.len());
    seg_cum.push(0.0_f64);
    let mut total_len = 0.0_f64;
    for win in coords_lonlat.windows(2) {
        let d = haversine_m(win[0], win[1]);
        total_len += d;
        seg_cum.push(total_len);
    }
    if total_len < 0.05 {
        return Err(CatalogError::InvalidInput("剖面线起止距离过短，请在地图上拉出有效线段".into()));
    }

    let mut open_datasets = Vec::with_capacity(paths.len().min(12));
    for p in paths.iter().take(12) {
        if let Ok(ds) = Dataset::open(p) {
            open_datasets.push(ds);
        }
    }
    if open_datasets.is_empty() {
        return Err(CatalogError::Internal("打开空间剖面目标 COG 失败".into()));
    }

    let primary = &open_datasets[0];
    let usable = detect_usable_color_bands(primary);
    let band_names: Vec<String> = (1..=usable)
        .map(|b| infer_band_name_and_wavelength(primary, b, usable, is_sar_hint).0)
        .collect();
    let is_uint8 = primary
        .rasterband(1)
        .ok()
        .is_some_and(|b| b.band_type() == GdalDataType::UInt8);

    let mut points = Vec::with_capacity(clamped_steps);
    let mut valid_count = 0_usize;
    let mut has_ndvi = false;
    let mut has_ndwi = false;
    let mut has_sar_db = false;
    let mut sar_unit: Option<String> = None;

    for idx in 0..clamped_steps {
        let target_d = if clamped_steps <= 1 {
            0.0
        } else {
            total_len * (idx as f64) / ((clamped_steps - 1) as f64)
        };
        let mut seg_i = 0_usize;
        while seg_i + 2 < seg_cum.len() && seg_cum[seg_i + 1] < target_d {
            seg_i += 1;
        }
        let d0 = seg_cum[seg_i];
        let d1 = seg_cum[seg_i + 1];
        let t = if d1 > d0 + 1e-9 {
            ((target_d - d0) / (d1 - d0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p0 = coords_lonlat[seg_i];
        let p1 = coords_lonlat[seg_i + 1];
        let lon = p0[0] + (p1[0] - p0[0]) * t;
        let lat = p0[1] + (p1[1] - p0[1]) * t;

        let mut hit_probe: Option<RasterPointProbe> = None;
        for ds in &open_datasets {
            if let Ok(Some(pr)) = probe_open_dataset_point(ds, lon, lat, is_sar_hint, sar_calib) {
                hit_probe = Some(pr);
                break;
            }
        }

        if let Some(pr) = hit_probe {
            valid_count += 1;
            if pr.ndvi.is_some() {
                has_ndvi = true;
            }
            if pr.ndwi.is_some() {
                has_ndwi = true;
            }
            if pr.sar_db.is_some() {
                has_sar_db = true;
                if sar_unit.is_none() {
                    sar_unit = pr.sar_db_unit.clone();
                }
            }
            let vals: Vec<f64> = pr
                .bands
                .iter()
                .map(|b| if is_sar_hint { b.mean_3x3 } else { b.center_value })
                .collect();
            points.push(TransectSamplePoint {
                index: idx,
                distance_m: (target_d * 100.0).round() / 100.0,
                lon: pr.lon,
                lat: pr.lat,
                valid: true,
                bands: vals,
                ndvi: pr.ndvi,
                ndwi: pr.ndwi,
                sar_db: pr.sar_db_3x3.or(pr.sar_db),
            });
        } else {
            points.push(TransectSamplePoint {
                index: idx,
                distance_m: (target_d * 100.0).round() / 100.0,
                lon: (lon * 1e6).round() / 1e6,
                lat: (lat * 1e6).round() / 1e6,
                valid: false,
                bands: Vec::new(),
                ndvi: None,
                ndwi: None,
                sar_db: None,
            });
        }
    }

    let is_log_domain = is_sar_hint && !is_uint8 && matches!(sar_calib, SarCalibrationHint::LinearAmplitude { .. } | SarCalibrationHint::None);

    Ok(RasterTransectReport {
        total_length_m: (total_len * 100.0).round() / 100.0,
        step_count: clamped_steps,
        valid_count,
        band_names,
        has_ndvi,
        has_ndwi,
        has_sar_db,
        sar_db_unit: sar_unit,
        is_log_domain,
        points,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdal::{DriverManager, raster::Buffer};

    #[test]
    fn analytics_histogram_probe_and_transect_work_on_4band_optical_and_skewed_sar() {
        let tmp = tempfile::tempdir().unwrap();
        let gtiff = DriverManager::get_driver_by_name("GTiff").unwrap();

        // 1) 4-band 16-bit Optical GeoTIFF (left half = water, right half = dense vegetation)
        let opt_path = tmp.path().join("optical_4b.tif");
        {
            let mut ds = gtiff
                .create_with_band_type::<u16, _>(&opt_path, 64, 64, 4)
                .unwrap();
            ds.set_geo_transform(&[120.50, 0.001, 0.0, 31.30, 0.0, -0.001])
                .unwrap();
            let srs = SpatialRef::from_epsg(4326).unwrap();
            ds.set_spatial_ref(&srs).unwrap();

            for b_idx in 1..=4 {
                let mut px = vec![0_u16; 64 * 64];
                for r in 0..64 {
                    for c in 0..64 {
                        px[r * 64 + c] = if c < 32 {
                            // Water: low NIR (180), higher Green (650) -> NDWI > 0, NDVI < 0
                            match b_idx {
                                1 => 320,
                                2 => 650,
                                3 => 520,
                                _ => 180,
                            }
                        } else {
                            // Vegetation: high NIR (3200), low Red (360) -> NDVI > 0.7
                            match b_idx {
                                1 => 360,
                                2 => 720,
                                3 => 310,
                                _ => 3200,
                            }
                        };
                    }
                }
                let mut rb = ds.rasterband(b_idx).unwrap();
                rb.set_no_data_value(Some(0.0)).unwrap();
                let mut buf = Buffer::new((64, 64), px);
                rb.write((0, 0), (64, 64), &mut buf).unwrap();
            }
            ds.flush_cache().unwrap();
        }

        let stats = compute_raster_analytics_stats(std::slice::from_ref(&opt_path), None, false).unwrap();
        assert_eq!(stats.structure.usable_color_bands, 4);
        assert_eq!(stats.structure.data_type, "UInt16");
        assert!((stats.structure.valid_pixel_pct - 100.0).abs() < 0.01);
        assert_eq!(stats.bands.len(), 4);
        assert_eq!(stats.bands[3].bins.len(), 256);

        // Viewport DRA over right half (vegetation only)
        let dra = compute_raster_analytics_stats(
            std::slice::from_ref(&opt_path),
            Some([120.535, 31.24, 120.562, 31.295]),
            false,
        )
        .unwrap();
        assert_eq!(dra.scope, "viewport");
        assert!((dra.bands[3].min - 3200.0).abs() < 1e-3);

        // Probe vegetation pixel
        let pr_veg = probe_raster_point(&opt_path, 120.548, 31.270, false, SarCalibrationHint::None)
            .unwrap()
            .unwrap();
        assert!(pr_veg.ndvi.unwrap() > 0.75);
        assert!(pr_veg.ndwi.unwrap() < -0.50);

        // Transect from water (west) to vegetation (east)
        let tr = sample_raster_transect(
            std::slice::from_ref(&opt_path),
            &[[120.508, 31.270], [120.556, 31.270]],
            32,
            false,
            SarCalibrationHint::None,
        )
        .unwrap();
        assert_eq!(tr.step_count, 32);
        assert_eq!(tr.valid_count, 32);
        assert!(tr.has_ndvi && tr.has_ndwi);
        assert!(tr.points[0].ndvi.unwrap() < -0.2);
        assert!(tr.points[31].ndvi.unwrap() > 0.75);

        // 2) Skewed 16-bit SAR raster auto-selects logminmax histogram & calibrated dB probe
        let sar_path = tmp.path().join("capella_sar.tif");
        {
            let mut ds = gtiff
                .create_with_band_type::<u16, _>(&sar_path, 64, 64, 1)
                .unwrap();
            ds.set_geo_transform(&[121.50, 0.001, 0.0, 25.06, 0.0, -0.001])
                .unwrap();
            let srs = SpatialRef::from_epsg(4326).unwrap();
            ds.set_spatial_ref(&srs).unwrap();
            let mut px = vec![210_u16; 64 * 64];
            for k in 0..40 {
                px[k * 64 + 32] = 4500;
            }
            let mut rb = ds.rasterband(1).unwrap();
            rb.set_no_data_value(Some(0.0)).unwrap();
            let mut buf = Buffer::new((64, 64), px);
            rb.write((0, 0), (64, 64), &mut buf).unwrap();
            drop(rb);
            ds.flush_cache().unwrap();
        }
        let sar_stats =
            compute_raster_analytics_stats(std::slice::from_ref(&sar_path), None, true).unwrap();
        assert!(sar_stats.bands[0].is_log_domain);
        assert_eq!(sar_stats.bands[0].recommended_mode, "logminmax");

        let sar_probe = probe_raster_point(
            &sar_path,
            121.510,
            25.040,
            true,
            SarCalibrationHint::LinearAmplitude {
                scale_factor: Some(1e-3),
            },
        )
        .unwrap()
        .unwrap();
        // 20 * log10(210 * 0.001) = 20 * log10(0.21) ≈ -13.56 dB
        assert!((sar_probe.sar_db.unwrap() - (-13.56)).abs() < 0.1);
    }
}
