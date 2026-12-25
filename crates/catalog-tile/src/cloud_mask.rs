//! Companion `*_cloud_mask.tif` reader & lazy 4-band `MFC` cloud/shadow mask backfill for historical COGs.
//!
//! Clear-sky weight encoding (`UInt8`):
//! - `0`       : Out-of-swath `NoData`
//! - `2..=16`  : Thick cloud core (`2`) or paired cloud shadow / thin-cloud buffer (`12..14`)
//! - `17..=254`: Raised-cosine soft feather ramp (`~85 m` transition zone)
//! - `255`     : `100%` clear-sky ground pixel

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use gdal::raster::{Buffer, ColorInterpretation, RasterCreationOptions, ResampleAlg};
use gdal::{Dataset, DriverManager, Metadata as _};

static UNMASKABLE_PATHS: OnceLock<RwLock<HashSet<PathBuf>>> = OnceLock::new();
static BACKFILL_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();

fn unmaskable_set() -> &'static RwLock<HashSet<PathBuf>> {
    UNMASKABLE_PATHS.get_or_init(|| RwLock::new(HashSet::new()))
}

fn backfill_key_lock(mask_path: &Path) -> Arc<Mutex<()>> {
    let map_mutex = BACKFILL_LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map_mutex.lock().unwrap_or_else(|e| e.into_inner());
    guard
        .entry(mask_path.to_path_buf())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn local_cloud_mask_cache_root() -> PathBuf {
    std::env::var_os("CATALOG_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("cangling-catalog"))
        .join("cloud-masks")
}

fn sanitize_rel_segment(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct CloudMaskPlan {
    /// Local POSIX path where the `*_cloud_mask.tif` COG is stored or cached.
    pub local_mask_path: PathBuf,
    /// Optional remote VSI companion mask path (e.g. `/vsis3/bucket/cog/2025/05/{id}_cloud_mask.tif`).
    pub remote_mask_path: Option<PathBuf>,
    /// Preferred 4-band `_analytic.tif` path for backfill (local or `/vsis3/...`), tried before `fallback_src_path`.
    pub preferred_analytic_path: PathBuf,
    /// Original raster path (`visual_cog` or `analytic_cog`).
    pub fallback_src_path: PathBuf,
}

/// Derive the canonical companion `{base_stem}_cloud_mask.tif` resolution plan for both local POSIX
/// rasters and remote GDAL VSI rasters (`/vsis3/...`, `/vsicurl/...`).
pub fn resolve_cloud_mask_plan(raster_path: &Path) -> Option<CloudMaskPlan> {
    let path_str = raster_path.to_str()?;
    let parent = raster_path.parent()?;
    let stem = raster_path.file_stem()?.to_str()?;
    if stem.ends_with("_cloud_mask") {
        return None;
    }
    let base_stem = stem
        .strip_suffix("_analytic")
        .or_else(|| stem.strip_suffix("_visual"))
        .unwrap_or(stem);

    if path_str.starts_with("/vsi") {
        let parent_rel = sanitize_rel_segment(parent.to_str()?.trim_start_matches('/'));
        let local_mask_path = local_cloud_mask_cache_root()
            .join(parent_rel)
            .join(format!("{base_stem}_cloud_mask.tif"));
        let remote_mask_path = Some(parent.join(format!("{base_stem}_cloud_mask.tif")));
        let preferred_analytic_path = parent.join(format!("{base_stem}_analytic.tif"));
        Some(CloudMaskPlan {
            local_mask_path,
            remote_mask_path,
            preferred_analytic_path,
            fallback_src_path: raster_path.to_path_buf(),
        })
    } else {
        let local_mask_path = parent.join(format!("{base_stem}_cloud_mask.tif"));
        let preferred_analytic_path = parent.join(format!("{base_stem}_analytic.tif"));
        Some(CloudMaskPlan {
            local_mask_path,
            remote_mask_path: None,
            preferred_analytic_path,
            fallback_src_path: raster_path.to_path_buf(),
        })
    }
}

/// Derive the canonical local mask path and preferred backfill source path.
pub fn companion_cloud_mask_paths(raster_path: &Path) -> Option<(PathBuf, PathBuf)> {
    let plan = resolve_cloud_mask_plan(raster_path)?;
    let src = if !plan.preferred_analytic_path.to_string_lossy().starts_with("/vsi")
        && plan.preferred_analytic_path.is_file()
    {
        plan.preferred_analytic_path
    } else {
        plan.fallback_src_path
    };
    Some((plan.local_mask_path, src))
}

fn materialize_remote_mask_to_local(remote_mask: &Path, dest_mask_path: &Path) -> Result<(), String> {
    let remote_ds = Dataset::open(remote_mask).map_err(|e| e.to_string())?;
    if remote_ds.raster_count() == 0 {
        return Err("empty remote cloud_mask dataset".into());
    }
    let parent = dest_mask_path
        .parent()
        .ok_or_else(|| "invalid mask parent dir".to_string())?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let cog_drv = DriverManager::get_driver_by_name("COG").map_err(|e| e.to_string())?;
    let opts = RasterCreationOptions::from_iter([
        "COMPRESS=ZSTD",
        "BLOCKSIZE=256",
        "OVERVIEWS=AUTO",
        "RESAMPLING=AVERAGE",
    ]);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_path = parent.join(format!(
        ".tmp_rcm_{}_{}.tif",
        std::process::id(),
        nonce % 1_000_000_000
    ));
    let copy_res = remote_ds.create_copy(&cog_drv, &tmp_path, &opts);
    if let Err(err) = copy_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    drop(copy_res);
    std::fs::rename(&tmp_path, dest_mask_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        e.to_string()
    })
}

/// Sample or lazily backfill the companion `*_cloud_mask.tif` clear-sky weight window (`win_w * win_h`)
/// aligned 1:1 with the current overview window `(win_x0, win_y0, win_w, win_h)` at `(level_w, level_h)`.
#[allow(clippy::too_many_arguments)]
pub fn load_or_build_cloud_mask_window(
    raster_path: &Path,
    src_w: usize,
    src_h: usize,
    level_w: usize,
    level_h: usize,
    win_x0: isize,
    win_y0: isize,
    win_w: usize,
    win_h: usize,
) -> Option<Vec<u8>> {
    if src_w == 0 || src_h == 0 || level_w == 0 || level_h == 0 || win_w == 0 || win_h == 0 {
        return None;
    }
    let plan = resolve_cloud_mask_plan(raster_path)?;
    let mut mask_path = plan.local_mask_path;

    if !mask_path.is_file() {
        if unmaskable_set()
            .read()
            .ok()
            .is_some_and(|s| s.contains(&mask_path))
        {
            return None;
        }
        let key_lock = backfill_key_lock(&mask_path);
        let _guard = key_lock.lock().unwrap_or_else(|e| e.into_inner());

        if !mask_path.is_file() {
            if unmaskable_set()
                .read()
                .ok()
                .is_some_and(|s| s.contains(&mask_path))
            {
                return None;
            }
            if let Some(parent) = mask_path.parent()
                && std::fs::create_dir_all(parent).is_err()
            {
                // Read-only local parent dir: redirect to writable local cache root
                if let Some(fname) = mask_path.file_name() {
                    let fallback_cache = local_cloud_mask_cache_root().join("local").join(fname);
                    if let Some(fp) = fallback_cache.parent() {
                        let _ = std::fs::create_dir_all(fp);
                    }
                    mask_path = fallback_cache;
                }
            }

            if !mask_path.is_file() {
                // 1) If remote VSI already has `{base_stem}_cloud_mask.tif` uploaded during ingest, cache it locally
                let mut ready = false;
                if let Some(ref remote_mask) = plan.remote_mask_path
                    && materialize_remote_mask_to_local(remote_mask, &mask_path).is_ok()
                    && mask_path.is_file()
                {
                    ready = true;
                }
                // 2) Otherwise lazily backfill from 4-band `_analytic.tif` (preferred) or `fallback_src_path`
                if !ready {
                    let try_preferred = plan.preferred_analytic_path != plan.fallback_src_path
                        && (!plan
                            .preferred_analytic_path
                            .to_string_lossy()
                            .starts_with('/')
                            || plan
                                .preferred_analytic_path
                                .to_string_lossy()
                                .starts_with("/vsi")
                            || plan.preferred_analytic_path.is_file());
                    if try_preferred
                        && backfill_cloud_mask_from_cog(&plan.preferred_analytic_path, &mask_path)
                            .is_ok()
                        && mask_path.is_file()
                    {
                        ready = true;
                    } else if backfill_cloud_mask_from_cog(&plan.fallback_src_path, &mask_path)
                        .is_ok()
                        && mask_path.is_file()
                    {
                        ready = true;
                    }
                }
                if !ready {
                    if let Ok(mut set_guard) = unmaskable_set().write() {
                        set_guard.insert(mask_path);
                    }
                    return None;
                }
            }
        }
    }

    let mask_ds = Dataset::open(&mask_path).ok()?;
    let (mw, mh) = mask_ds.raster_size();
    if mw == 0 || mh == 0 || mask_ds.raster_count() == 0 {
        return None;
    }
    let band = mask_ds.rasterband(1).ok()?;

    // Map `[win_x0 .. win_x0 + win_w]` in `(level_w, level_h)` proportionally into `(mw, mh)`
    let rx = (mw as f64) / (level_w as f64);
    let ry = (mh as f64) / (level_h as f64);
    let mx0_f = (win_x0 as f64) * rx;
    let my0_f = (win_y0 as f64) * ry;
    let mx1_f = ((win_x0 as usize + win_w) as f64) * rx;
    let my1_f = ((win_y0 as usize + win_h) as f64) * ry;

    let mx0 = (mx0_f.floor() as isize).clamp(0, (mw as isize) - 1);
    let my0 = (my0_f.floor() as isize).clamp(0, (mh as isize) - 1);
    let mx1 = (mx1_f.ceil() as isize).clamp(mx0 + 1, mw as isize);
    let my1 = (my1_f.ceil() as isize).clamp(my0 + 1, mh as isize);

    band.read_as::<u8>(
        (mx0, my0),
        ((mx1 - mx0) as usize, (my1 - my0) as usize),
        (win_w, win_h),
        Some(ResampleAlg::Bilinear),
    )
    .ok()
    .map(|b| b.into_shape_and_vec().1)
}

/// Lazily generate and atomically persist `{base_stem}_cloud_mask.tif` from an existing 3- or 4-band COG's
/// built-in pyramid overview (`~16m–24m` GSD) so historical scenes gain instant MFC cloud/shadow removal.
fn backfill_cloud_mask_from_cog(src_cog_path: &Path, dest_mask_path: &Path) -> Result<(), String> {
    let ds = Dataset::open(src_cog_path).map_err(|e| e.to_string())?;
    let (src_w, src_h) = ds.raster_size();
    let total_bands = ds.raster_count();
    if src_w < 16 || src_h < 16 || total_bands < 3 {
        return Err("insufficient bands or dimensions for optical MFC cloud mask".into());
    }

    // Skip rasters that already carry an explicit SCL cloud mask alpha band (`cangling:cloud_mask_source = SCL`)
    let alpha_band_idx = (1..=total_bands).find(|&b| {
        ds.rasterband(b)
            .map(|rb| rb.color_interpretation() == ColorInterpretation::AlphaBand)
            .unwrap_or(false)
    });
    let usable_bands = match alpha_band_idx {
        Some(ab) if ab == total_bands => total_bands.saturating_sub(1),
        _ => total_bands,
    };
    if usable_bands < 3 {
        return Err("fewer than 3 spectral bands".into());
    }

    let gt = ds.geo_transform().map_err(|e| e.to_string())?;
    let srs_opt = ds.spatial_ref().ok();
    let is_geographic = srs_opt.as_ref().is_some_and(|s| s.is_geographic());
    let base_gsd_m = if is_geographic {
        (gt[1].abs() * 111_320.0).max(0.2)
    } else {
        gt[1].abs().max(0.2)
    };

    // Choose overview closest to ~16m GSD (or cap dimensions to <= 1800 px)
    let desired_gsd_m = 16.0_f64;
    let max_dim_cap = 1800_usize;
    let b1 = ds.rasterband(1).map_err(|e| e.to_string())?;
    let ov_count = b1.overview_count().unwrap_or(0).max(0) as usize;
    let mut ov_w = src_w;
    let mut ov_h = src_h;
    let mut chosen_ov: Option<usize> = None;

    if ov_count > 0 {
        let mut best_diff = f64::INFINITY;
        for idx in 0..ov_count {
            if let Ok(ov) = b1.overview(idx) {
                let (w, h) = ov.size();
                if w >= 32 && h >= 32 {
                    let factor = (src_w as f64) / (w as f64);
                    let ov_gsd = base_gsd_m * factor;
                    let size_penalty = if w.max(h) > max_dim_cap { 50.0 } else { 0.0 };
                    let diff = (ov_gsd - desired_gsd_m).abs() + size_penalty;
                    if diff < best_diff {
                        best_diff = diff;
                        ov_w = w;
                        ov_h = h;
                        chosen_ov = Some(idx);
                    }
                }
            }
        }
    }
    if chosen_ov.is_none() && ov_w.max(ov_h) > max_dim_cap {
        let scale = (max_dim_cap as f64) / (ov_w.max(ov_h) as f64);
        ov_w = ((ov_w as f64) * scale).round().max(32.0) as usize;
        ov_h = ((ov_h as f64) * scale).round().max(32.0) as usize;
    }

    let eff_gsd_m = base_gsd_m * ((src_w as f64) / (ov_w as f64));

    // Detect RGB vs BGR+NIR band ordering from band descriptions / color interpretations
    let read_count = usable_bands.min(4);
    let b1_desc = b1.description().unwrap_or_default().to_ascii_lowercase();
    let is_bgr_nir = read_count == 4
        && (b1_desc.contains("blue")
            || b1.color_interpretation() == ColorInterpretation::BlueBand
            || ds
                .metadata_item("CANGLING_SCHEMA", "")
                .is_some());

    let mut band_bufs: Vec<Vec<u16>> = Vec::with_capacity(read_count);
    for b_idx in 1..=read_count {
        let rb = ds.rasterband(b_idx).map_err(|e| e.to_string())?;
        let vec_u16 = if let Some(ov_i) = chosen_ov
            && let Ok(ov_b) = rb.overview(ov_i)
            && ov_b.size() == (ov_w, ov_h)
        {
            ov_b.read_as::<u16>((0, 0), (ov_w, ov_h), (ov_w, ov_h), None)
                .map_err(|e| e.to_string())?
                .into_shape_and_vec()
                .1
        } else {
            rb.read_as::<u16>((0, 0), (src_w, src_h), (ov_w, ov_h), None)
                .map_err(|e| e.to_string())?
                .into_shape_and_vec()
                .1
        };
        band_bufs.push(vec_u16);
    }

    let is_scl_alpha = alpha_band_idx.is_some_and(|ab_idx| {
        ds.rasterband(ab_idx)
            .ok()
            .and_then(|rb| rb.description().ok())
            .is_some_and(|d| d.to_ascii_uppercase().contains("SCL"))
    });

    let alpha_valid: Option<Vec<u8>> = alpha_band_idx.and_then(|ab_idx| {
        let ab = ds.rasterband(ab_idx).ok()?;
        if let Some(ov_i) = chosen_ov
            && let Ok(ov_b) = ab.overview(ov_i)
            && ov_b.size() == (ov_w, ov_h)
        {
            if ov_b.band_type() == gdal::raster::GdalDataType::UInt16 {
                ov_b.read_as::<u16>((0, 0), (ov_w, ov_h), (ov_w, ov_h), None)
                    .ok()
                    .map(|b| {
                        b.into_shape_and_vec()
                            .1
                            .into_iter()
                            .map(|v| (v >> 8) as u8)
                            .collect()
                    })
            } else {
                ov_b.read_as::<u8>((0, 0), (ov_w, ov_h), (ov_w, ov_h), None)
                    .ok()
                    .map(|b| b.into_shape_and_vec().1)
            }
        } else if ab.band_type() == gdal::raster::GdalDataType::UInt16 {
            ab.read_as::<u16>(
                (0, 0),
                (src_w, src_h),
                (ov_w, ov_h),
                Some(ResampleAlg::NearestNeighbour),
            )
            .ok()
            .map(|b| {
                b.into_shape_and_vec()
                    .1
                    .into_iter()
                    .map(|v| (v >> 8) as u8)
                    .collect()
            })
        } else {
            ab.read_as::<u8>(
                (0, 0),
                (src_w, src_h),
                (ov_w, ov_h),
                Some(ResampleAlg::NearestNeighbour),
            )
            .ok()
            .map(|b| b.into_shape_and_vec().1)
        }
    });

    // Interleave into standard `[B, G, R, NIR]` (when `band_count == 4`) or `[R, G, B, 0]` (`band_count == 3`)
    let total_px = ov_w * ov_h;
    let mut interleaved = vec![0_u16; total_px * 4];
    for i in 0..total_px {
        // Only zero out pixels for true footprint/swath alpha masks; SCL alpha == 0 marks in-swath cloud/shadow
        if !is_scl_alpha
            && let Some(ref av) = alpha_valid
            && av[i] == 0
        {
            continue;
        }
        let off = i * 4;
        if read_count >= 4 {
            if is_bgr_nir {
                interleaved[off] = band_bufs[0][i];
                interleaved[off + 1] = band_bufs[1][i];
                interleaved[off + 2] = band_bufs[2][i];
                interleaved[off + 3] = band_bufs[3][i];
            } else {
                // `[R, G, B, NIR]` -> reorder to `[B, G, R, NIR]`
                interleaved[off] = band_bufs[2][i];
                interleaved[off + 1] = band_bufs[1][i];
                interleaved[off + 2] = band_bufs[0][i];
                interleaved[off + 3] = band_bufs[3][i];
            }
        } else {
            // 3-band `[R, G, B]`
            interleaved[off] = band_bufs[0][i];
            interleaved[off + 1] = band_bufs[1][i];
            interleaved[off + 2] = band_bufs[2][i];
            interleaved[off + 3] = 0;
        }
    }

    let sun_az = ds
        .metadata_item("CANGLING_SUN_AZIM_DEG", "")
        .and_then(|s| s.parse::<f64>().ok());
    let sun_el = ds
        .metadata_item("CANGLING_SUN_ELEV_DEG", "")
        .and_then(|s| s.parse::<f64>().ok());

    let mut weights = compute_mfc_clear_weights(
        &interleaved,
        ov_w,
        ov_h,
        read_count,
        eff_gsd_m,
        sun_az,
        sun_el,
    );

    // Fuse Sentinel-2 L2A SCL cloud/shadow mask into clear-sky weights with soft feathering
    if is_scl_alpha && let Some(ref av) = alpha_valid {
        let feather_px = ((85.0 / eff_gsd_m.max(1.0)).round() as usize).clamp(2, 18);
        let mut scl_dist = vec![u16::MAX; total_px];
        let mut queue = VecDeque::new();
        for i in 0..total_px {
            if weights[i] == 0 {
                continue;
            }
            if av[i] < 200 {
                scl_dist[i] = 0;
                queue.push_back(i);
            }
        }
        let max_d = feather_px as u16;
        while let Some(idx) = queue.pop_front() {
            let d = scl_dist[idx];
            if d >= max_d {
                continue;
            }
            let x = idx % ov_w;
            let y = idx / ov_w;
            let nd = d + 1;
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx < ov_w && ny < ov_h {
                    let ni = ny * ov_w + nx;
                    if weights[ni] > 0 && nd < scl_dist[ni] {
                        scl_dist[ni] = nd;
                        queue.push_back(ni);
                    }
                }
            }
        }
        for i in 0..total_px {
            if weights[i] == 0 {
                continue;
            }
            let d = scl_dist[i];
            let scl_w = if d == 0 {
                let raw = av[i];
                if raw == 0 {
                    4_u8
                } else {
                    raw.clamp(4, 16)
                }
            } else if d <= max_d {
                let t = (d as f32) / ((max_d + 1) as f32);
                let cos_t = 0.5 * (1.0 - (std::f32::consts::PI * t).cos());
                (16.0 + cos_t * 239.0).round().clamp(16.0, 255.0) as u8
            } else {
                255_u8
            };
            weights[i] = weights[i].min(scl_w);
        }
    }

    let mem_drv = DriverManager::get_driver_by_name("MEM").map_err(|e| e.to_string())?;
    let mut mem_ds = mem_drv
        .create_with_band_type::<u8, _>("", ov_w, ov_h, 1)
        .map_err(|e| e.to_string())?;

    let proj = ds.projection();
    if !proj.is_empty() {
        let _ = mem_ds.set_projection(&proj);
    }
    let scale_x = (src_w as f64) / (ov_w as f64);
    let scale_y = (src_h as f64) / (ov_h as f64);
    mem_ds
        .set_geo_transform(&[
            gt[0],
            gt[1] * scale_x,
            gt[2] * scale_x,
            gt[3],
            gt[4] * scale_y,
            gt[5] * scale_y,
        ])
        .map_err(|e| e.to_string())?;
    let _ = mem_ds.set_metadata_item("CANGLING_ASSET_ROLE", "cloud_mask", "");
    let _ = mem_ds.set_metadata_item("CANGLING_CLOUD_MASK_ALGORITHM", "MFC-4Band-v1-backfill", "");

    {
        let mut out_b = mem_ds.rasterband(1).map_err(|e| e.to_string())?;
        let _ = out_b.set_no_data_value(Some(0.0));
        let mut buf = Buffer::new((ov_w, ov_h), weights);
        out_b
            .write((0, 0), (ov_w, ov_h), &mut buf)
            .map_err(|e| e.to_string())?;
    }

    let cog_drv = DriverManager::get_driver_by_name("COG").map_err(|e| e.to_string())?;
    let opts = RasterCreationOptions::from_iter([
        "COMPRESS=ZSTD",
        "BLOCKSIZE=256",
        "OVERVIEWS=AUTO",
        "RESAMPLING=AVERAGE",
    ]);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let parent = dest_mask_path
        .parent()
        .ok_or_else(|| "invalid mask parent dir".to_string())?;
    let tmp_path = parent.join(format!(
        ".tmp_cm_{}_{}.tif",
        std::process::id(),
        nonce % 1_000_000_000
    ));
    let copy_res = mem_ds.create_copy(&cog_drv, &tmp_path, &opts);
    if let Err(err) = copy_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    drop(copy_res);
    if let Err(err) = std::fs::rename(&tmp_path, dest_mask_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.to_string());
    }
    Ok(())
}

/// Core 4-Band `MFC` Cloud & Cloud-Shadow clear-sky weight generator (`0` = nodata, `2..=254` = cloud/shadow/feather, `255` = clear).
pub fn compute_mfc_clear_weights(
    pixels_4ch: &[u16],
    width: usize,
    height: usize,
    band_count: usize,
    pixel_gsd_m: f64,
    sun_azimuth_deg: Option<f64>,
    sun_elevation_deg: Option<f64>,
) -> Vec<u8> {
    let total = width * height;
    let gsd = pixel_gsd_m.max(1.0);
    if total == 0 || pixels_4ch.len() < total * 4 || band_count < 3 {
        return vec![255; total];
    }

    let has_nir = band_count >= 4;
    let (idx_b, idx_g, idx_r, idx_nir) = if has_nir {
        (0, 1, 2, 3)
    } else {
        (2, 1, 0, 0)
    };

    let mut valid_mask = vec![false; total];
    let mut b_vals = Vec::with_capacity(total / 4);
    let mut g_vals = Vec::with_capacity(total / 4);
    let mut r_vals = Vec::with_capacity(total / 4);
    let mut n_vals = Vec::with_capacity(total / 4);
    let mut max_val_seen = 0u16;
    let mut valid_count = 0usize;

    for i in 0..total {
        let off = i * 4;
        let p0 = pixels_4ch[off];
        let p1 = pixels_4ch[off + 1];
        let p2 = pixels_4ch[off + 2];
        let p3 = pixels_4ch[off + 3];
        if p0 == 0 && p1 == 0 && p2 == 0 && p3 == 0 {
            continue;
        }
        valid_mask[i] = true;
        valid_count += 1;
        max_val_seen = max_val_seen.max(p0).max(p1).max(p2).max(p3);
        if valid_count % 3 == 0 {
            b_vals.push(pixels_4ch[off + idx_b]);
            g_vals.push(pixels_4ch[off + idx_g]);
            r_vals.push(pixels_4ch[off + idx_r]);
            n_vals.push(pixels_4ch[off + idx_nir]);
        }
    }

    if valid_count < 32 || b_vals.len() < 16 {
        return valid_mask
            .into_iter()
            .map(|v| if v { 255 } else { 0 })
            .collect();
    }

    b_vals.sort_unstable();
    g_vals.sort_unstable();
    r_vals.sort_unstable();
    n_vals.sort_unstable();

    let pct = |arr: &[u16], q_pct: usize| -> f32 {
        arr[(arr.len() * q_pct / 100).min(arr.len() - 1)] as f32
    };

    let sensor_full_scale = if max_val_seen <= 255 {
        255.0_f32
    } else if max_val_seen <= 1023 {
        1023.0_f32
    } else if max_val_seen <= 4095 {
        4095.0_f32
    } else {
        (pct(&b_vals, 99).max(pct(&r_vals, 99)) * 1.05).clamp(4095.0, 65535.0)
    };
    let phys_clear_cap = sensor_full_scale * 0.44;

    let scale_b = (pct(&b_vals, 68) * 1.38)
        .min(phys_clear_cap)
        .max(sensor_full_scale * 0.12);
    let scale_g = (pct(&g_vals, 68) * 1.38)
        .min(phys_clear_cap)
        .max(sensor_full_scale * 0.12);
    let scale_r = (pct(&r_vals, 68) * 1.38)
        .min(phys_clear_cap)
        .max(sensor_full_scale * 0.12);
    let scale_n = (pct(&n_vals, 72) * 1.32)
        .min(sensor_full_scale * 0.55)
        .max(sensor_full_scale * 0.14);

    let med_vis_norm = {
        let nb = pct(&b_vals, 45) / scale_b;
        let ng = pct(&g_vals, 45) / scale_g;
        let nr = pct(&r_vals, 45) / scale_r;
        ((nb + ng + nr) / 3.0).clamp(0.18, 0.95)
    };
    let med_nir_norm = (pct(&n_vals, 45) / scale_n).clamp(0.18, 0.95);

    let mut vis_norm = vec![0.0_f32; total];
    let mut nir_norm = vec![0.0_f32; total];
    let mut ndwi_buf = vec![0.0_f32; total];
    let mut cloud_prob = vec![0.0_f32; total];

    for i in 0..total {
        if !valid_mask[i] {
            continue;
        }
        let off = i * 4;
        let nb = (pixels_4ch[off + idx_b] as f32) / scale_b;
        let ng = (pixels_4ch[off + idx_g] as f32) / scale_g;
        let nr = (pixels_4ch[off + idx_r] as f32) / scale_r;
        let nn = (pixels_4ch[off + idx_nir] as f32) / scale_n;

        let mean_vis = (nb + ng + nr) * (1.0 / 3.0);
        vis_norm[i] = mean_vis;
        nir_norm[i] = nn;

        let whiteness_dev =
            ((nb - mean_vis).abs() + (ng - mean_vis).abs() + (nr - mean_vis).abs())
                / (mean_vis + 0.06);
        let ndvi = if has_nir {
            (nn - nr) / (nn + nr + 0.03)
        } else {
            0.0
        };
        let ndwi = if has_nir {
            (ng - nn) / (ng + nn + 0.03)
        } else {
            (ng - nr) / (ng + nr + 0.03)
        };
        ndwi_buf[i] = ndwi;

        let hot = nb - (0.82 * nr + 0.08);
        if mean_vis < 1.05 || nb < 1.08 || (has_nir && nn < 0.88) {
            continue;
        }
        if whiteness_dev > 0.34 || ndvi > 0.32 {
            continue;
        }

        let s_bright = ((mean_vis - 1.05) / 0.55).clamp(0.0, 1.0);
        let s_white = (1.0 - whiteness_dev / 0.34).clamp(0.0, 1.0);
        let s_hot = ((hot - 0.12) / 0.42).clamp(0.0, 1.0);
        let s_veg = if has_nir {
            (1.0 - (ndvi.max(0.0) / 0.32)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        cloud_prob[i] =
            (0.42 * s_bright + 0.28 * s_white + 0.20 * s_hot + 0.10 * s_veg).clamp(0.0, 1.0);
    }

    let mut rel_grad = vec![0.0_f32; total];
    if width >= 3 && height >= 3 {
        for y in 1..(height - 1) {
            for x in 1..(width - 1) {
                let idx = y * width + x;
                if !valid_mask[idx] {
                    continue;
                }
                let gx = (vis_norm[idx + 1] - vis_norm[idx - 1]).abs();
                let gy = (vis_norm[idx + width] - vis_norm[idx - width]).abs();
                rel_grad[idx] = (gx + gy) / (vis_norm[idx] + 0.12);
            }
        }
    }

    let mut cloud_class = vec![0_u8; total];
    let mut visited = vec![false; total];
    let mut queue = VecDeque::new();
    let px_area_m2 = gsd * gsd;
    let min_cloud_area_m2 = 15_000.0_f64;
    let medium_cloud_area_m2 = 55_000.0_f64;

    for start in 0..total {
        if visited[start] || !valid_mask[start] || cloud_prob[start] < 0.46 {
            continue;
        }
        visited[start] = true;
        queue.clear();
        queue.push_back(start);

        let mut members = Vec::new();
        let mut max_prob = 0.0_f32;
        let mut max_vis = 0.0_f32;
        let mut grad_sum = 0.0_f64;
        let mut min_x = start % width;
        let mut max_x = min_x;
        let mut min_y = start / width;
        let mut max_y = min_y;

        while let Some(cur) = queue.pop_front() {
            members.push(cur);
            max_prob = max_prob.max(cloud_prob[cur]);
            max_vis = max_vis.max(vis_norm[cur]);
            grad_sum += rel_grad[cur] as f64;
            let cx = cur % width;
            let cy = cur / width;
            min_x = min_x.min(cx);
            max_x = max_x.max(cx);
            min_y = min_y.min(cy);
            max_y = max_y.max(cy);

            let y0 = cy.saturating_sub(1);
            let y1 = (cy + 1).min(height - 1);
            let x0 = cx.saturating_sub(1);
            let x1 = (cx + 1).min(width - 1);
            for ny in y0..=y1 {
                for nx in x0..=x1 {
                    let ni = ny * width + nx;
                    if !visited[ni] && valid_mask[ni] && cloud_prob[ni] >= 0.40 {
                        visited[ni] = true;
                        queue.push_back(ni);
                    }
                }
            }
        }

        let area_m2 = (members.len() as f64) * px_area_m2;
        if area_m2 < min_cloud_area_m2 {
            continue;
        }
        let mean_grad = grad_sum / (members.len() as f64);
        let bbox_area = ((max_x - min_x + 1) * (max_y - min_y + 1)).max(1) as f64;
        let rect_fill = (members.len() as f64) / bbox_area;
        if area_m2 < medium_cloud_area_m2
            && max_vis < 1.85
            && (mean_grad > 0.34 || rect_fill > 0.78)
        {
            continue;
        }
        if max_prob < 0.54 {
            continue;
        }
        for &idx in &members {
            cloud_class[idx] = if cloud_prob[idx] >= 0.68 || vis_norm[idx] >= 1.55 {
                2
            } else {
                1
            };
        }
    }

    let cloud_px_count = cloud_class.iter().filter(|&&c| c > 0).count();
    let mut shadow_mask = vec![false; total];
    if cloud_px_count > 0 {
        let az_deg = sun_azimuth_deg.unwrap_or(152.0);
        let el_deg = sun_elevation_deg.unwrap_or(52.0).clamp(12.0, 82.0);
        let az_rad = az_deg.to_radians();
        let cot_el = 1.0 / el_deg.to_radians().tan();
        let dir_x = -az_rad.sin();
        let dir_y = az_rad.cos();

        let mut dark_candidate = vec![false; total];
        for i in 0..total {
            if !valid_mask[i] || cloud_class[i] > 0 {
                continue;
            }
            if has_nir && ndwi_buf[i] > 0.16 {
                continue;
            }
            let dark_vis = vis_norm[i] < med_vis_norm * 0.64;
            let dark_nir = !has_nir || nir_norm[i] < med_nir_norm * 0.60;
            if dark_vis && dark_nir {
                dark_candidate[i] = true;
            }
        }

        let mut shadow_seeds = vec![false; total];
        let step_h_m = (gsd * 2.0).clamp(160.0, 320.0);
        let tol_px = ((36.0 / gsd).round() as isize).clamp(1, 3);

        for cy in 0..height {
            for cx in 0..width {
                let ci = cy * width + cx;
                if cloud_class[ci] == 0 {
                    continue;
                }
                let mut h_m = 350.0_f64;
                while h_m <= 5200.0 {
                    let ground_shift_m = h_m * cot_el;
                    let sx = (cx as f64 + dir_x * (ground_shift_m / gsd)).round() as isize;
                    let sy = (cy as f64 + dir_y * (ground_shift_m / gsd)).round() as isize;
                    if sx < 0 || sy < 0 || sx >= width as isize || sy >= height as isize {
                        break;
                    }
                    for dy in -tol_px..=tol_px {
                        let ny = sy + dy;
                        if ny < 0 || ny >= height as isize {
                            continue;
                        }
                        for dx in -tol_px..=tol_px {
                            let nx = sx + dx;
                            if nx < 0 || nx >= width as isize {
                                continue;
                            }
                            let si = (ny as usize) * width + (nx as usize);
                            if dark_candidate[si] {
                                shadow_seeds[si] = true;
                            }
                        }
                    }
                    h_m += step_h_m;
                }
            }
        }

        let max_grow_steps = ((450.0 / gsd).round() as u16).clamp(3, 40);
        let mut grow_q: VecDeque<(usize, u16)> = VecDeque::new();
        for (i, &seed) in shadow_seeds.iter().enumerate() {
            if seed {
                shadow_mask[i] = true;
                grow_q.push_back((i, 0));
            }
        }
        while let Some((cur, dist)) = grow_q.pop_front() {
            if dist >= max_grow_steps {
                continue;
            }
            let cx = cur % width;
            let cy = cur / width;
            for (nx, ny) in [
                (cx.wrapping_sub(1), cy),
                (cx + 1, cy),
                (cx, cy.wrapping_sub(1)),
                (cx, cy + 1),
            ] {
                if nx < width && ny < height {
                    let ni = ny * width + nx;
                    if !shadow_mask[ni] && dark_candidate[ni] {
                        shadow_mask[ni] = true;
                        grow_q.push_back((ni, dist + 1));
                    }
                }
            }
        }
    }

    const INF_DIST: u32 = 1_000_000;
    let mut chamfer = vec![INF_DIST; total];
    for i in 0..total {
        if cloud_class[i] > 0 || shadow_mask[i] {
            chamfer[i] = 0;
        }
    }
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            let mut d = chamfer[idx];
            if d == 0 {
                continue;
            }
            if x > 0 {
                d = d.min(chamfer[idx - 1] + 3);
            }
            if y > 0 {
                d = d.min(chamfer[idx - width] + 3);
                if x > 0 {
                    d = d.min(chamfer[idx - width - 1] + 4);
                }
                if x + 1 < width {
                    d = d.min(chamfer[idx - width + 1] + 4);
                }
            }
            chamfer[idx] = d;
        }
    }
    for y in (0..height).rev() {
        for x in (0..width).rev() {
            let idx = y * width + x;
            let mut d = chamfer[idx];
            if d == 0 {
                continue;
            }
            if x + 1 < width {
                d = d.min(chamfer[idx + 1] + 3);
            }
            if y + 1 < height {
                d = d.min(chamfer[idx + width] + 3);
                if x + 1 < width {
                    d = d.min(chamfer[idx + width + 1] + 4);
                }
                if x > 0 {
                    d = d.min(chamfer[idx + width - 1] + 4);
                }
            }
            chamfer[idx] = d;
        }
    }

    let buffer_m = 45.0_f64;
    let feather_span_m = 85.0_f64;
    let mut clear_weights = vec![0_u8; total];

    for i in 0..total {
        if !valid_mask[i] {
            clear_weights[i] = 0;
            continue;
        }
        if cloud_class[i] == 2 {
            clear_weights[i] = 2;
            continue;
        }
        if cloud_class[i] == 1 || shadow_mask[i] {
            clear_weights[i] = 12;
            continue;
        }
        let dist_m = ((chamfer[i] as f64) / 3.0) * gsd;
        if dist_m <= buffer_m {
            clear_weights[i] = 14;
        } else if dist_m < buffer_m + feather_span_m {
            let t = ((dist_m - buffer_m) / feather_span_m).clamp(0.0, 1.0);
            let cos_w = 0.5 * (1.0 - (std::f64::consts::PI * t).cos());
            clear_weights[i] = (14.0 + (255.0 - 14.0) * cos_w).round().clamp(14.0, 255.0) as u8;
        } else {
            clear_weights[i] = 255;
        }
    }
    clear_weights
}
