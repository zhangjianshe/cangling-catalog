//! 内置纯 Rust（`unsafe_code = "deny"`）责任格多光谱 / 双时相自动提取兜底引擎
//!
//! 当外部 GPU Python AI 微服务（`CATALOG_AI_EXTRACT_URL`）未部署或离线（例如纯内网单容器部署）时，
//! 自动回退至本模块执行：
//! - **变化检测 (`change_detection`)**：有效掩膜腐蚀 -> 分位数中值/IQR 辐射配准 -> 归一化双时相色差场 ->
//!   中值绝对偏差（MAD）自适应阈值 -> 形态学开闭滤波 -> 连通域边界追踪 + RDP 拓扑化简；
//! - **语义分割 (`segmentation`)**：按当前激活类别语义自适应打分（水体/耕地植被/建筑道路/通用显著前景 Otsu） ->
//!   形态学开闭滤波 -> 无自相交 CCW `EPSG:4326` 多边形；
//! - **目标检测 (`detection`)**：连通域显著目标提取 -> 局部米制坐标系 2D PCA 最小外接旋转框（OBB 四角点）；
//! - **场景分类 (`classification`)**：基于有效像素光谱特征自动匹配工程类别体系。

use std::collections::{HashMap, VecDeque};

use catalog_core::{CatalogError, DatasetLabelClass};
use image::ImageFormat;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone)]
pub struct BuiltinExtractRequest<'a> {
    pub task_type: &'a str,
    pub bbox: [f64; 4],
    pub gsd_m: f64,
    pub sensitivity: f64,
    pub active_class_id: i32,
    pub active_class_name: &'a str,
    pub label_classes: &'a [DatasetLabelClass],
    pub t1_png: &'a [u8],
    pub t2_png: Option<&'a [u8]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltinExtractResult {
    pub engine: String,
    pub model_used: String,
    pub class_ids: Vec<i32>,
    pub features: Vec<Value>,
}

struct RgbaGrid {
    w: usize,
    h: usize,
    r: Vec<f32>,
    g: Vec<f32>,
    b: Vec<f32>,
    valid: Vec<bool>,
}

fn decode_and_downsample_png(png_bytes: &[u8], max_dim: usize) -> Result<RgbaGrid, CatalogError> {
    let img = image::load_from_memory_with_format(png_bytes, ImageFormat::Png)
        .map_err(|e| CatalogError::Internal(format!("解码责任格窗口 PNG 失败: {e}")))?
        .to_rgba8();
    let (src_w, src_h) = (img.width() as usize, img.height() as usize);
    if src_w == 0 || src_h == 0 {
        return Err(CatalogError::InvalidInput("责任格渲染图像尺寸为空".into()));
    }
    let scale = ((src_w.max(src_h)) as f64 / (max_dim.max(32) as f64)).max(1.0);
    let dst_w = ((src_w as f64 / scale).round() as usize).max(16);
    let dst_h = ((src_h as f64 / scale).round() as usize).max(16);
    let resized = if dst_w != src_w || dst_h != src_h {
        image::imageops::resize(
            &img,
            dst_w as u32,
            dst_h as u32,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };

    let n = dst_w * dst_h;
    let mut r = Vec::with_capacity(n);
    let mut g = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    let mut valid = Vec::with_capacity(n);
    for px in resized.pixels() {
        let [rv, gv, bv, av] = px.0;
        r.push(rv as f32);
        g.push(gv as f32);
        b.push(bv as f32);
        valid.push(av > 24 && (rv > 2 || gv > 2 || bv > 2));
    }
    Ok(RgbaGrid {
        w: dst_w,
        h: dst_h,
        r,
        g,
        b,
        valid,
    })
}

fn percentile_sorted(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f32 * q.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub(crate) fn median_and_iqr(vals: &[f32], mask: &[bool]) -> (f32, f32) {
    let mut v: Vec<f32> = vals
        .iter()
        .zip(mask.iter())
        .filter_map(|(&x, &ok)| if ok && x.is_finite() { Some(x) } else { None })
        .collect();
    if v.is_empty() {
        return (0.0, 1.0);
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let med = percentile_sorted(&v, 0.5);
    let iqr = (percentile_sorted(&v, 0.75) - percentile_sorted(&v, 0.25)).max(1.0);
    (med, iqr)
}

fn box_blur_3x3(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut out = vec![0.0_f32; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let mut sum = 0.0_f32;
            let mut cnt = 0_u32;
            for yy in y0..=y1 {
                for xx in x0..=x1 {
                    sum += src[yy * w + xx];
                    cnt += 1;
                }
            }
            out[y * w + x] = sum / (cnt.max(1) as f32);
        }
    }
    out
}

fn erode_bool_3x3(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            if !mask[y * w + x] {
                continue;
            }
            let mut all_ok = true;
            'nbr: for dy in -1_isize..=1 {
                for dx in -1_isize..=1 {
                    let ny = y as isize + dy;
                    let nx = x as isize + dx;
                    if ny < 0
                        || ny >= h as isize
                        || nx < 0
                        || nx >= w as isize
                        || !mask[ny as usize * w + nx as usize]
                    {
                        all_ok = false;
                        break 'nbr;
                    }
                }
            }
            out[y * w + x] = all_ok;
        }
    }
    out
}

fn dilate_bool_3x3(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let mut any_ok = false;
            'nbr: for yy in y0..=y1 {
                for xx in x0..=x1 {
                    if mask[yy * w + xx] {
                        any_ok = true;
                        break 'nbr;
                    }
                }
            }
            out[y * w + x] = any_ok;
        }
    }
    out
}

pub(crate) fn morph_open_close(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    // Open (erode -> dilate) removes isolated speckle; Close (dilate -> erode) fills small pinholes.
    let opened = dilate_bool_3x3(&erode_bool_3x3(mask, w, h), w, h);
    erode_bool_3x3(&dilate_bool_3x3(&opened, w, h), w, h)
}

fn otsu_threshold(scores: &[f32], valid: &[bool]) -> f32 {
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    let mut total = 0_usize;
    for (&s, &ok) in scores.iter().zip(valid.iter()) {
        if ok && s.is_finite() {
            min_v = min_v.min(s);
            max_v = max_v.max(s);
            total += 1;
        }
    }
    if total < 8 || (max_v - min_v) <= 1e-6 {
        return max_v;
    }
    let mut hist = [0_u32; 128];
    let span = max_v - min_v;
    for (&s, &ok) in scores.iter().zip(valid.iter()) {
        if ok && s.is_finite() {
            let bin = (((s - min_v) / span) * 127.0).round().clamp(0.0, 127.0) as usize;
            hist[bin] += 1;
        }
    }
    let mut sum_all = 0.0_f64;
    for (i, &c) in hist.iter().enumerate() {
        sum_all += (i as f64) * (c as f64);
    }
    let mut sum_bg = 0.0_f64;
    let mut w_bg = 0_u32;
    let mut best_var = -1.0_f64;
    let mut best_bin = 64_usize;
    for (i, &c) in hist.iter().enumerate() {
        w_bg += c;
        if w_bg == 0 {
            continue;
        }
        let w_fg = (total as u32).saturating_sub(w_bg);
        if w_fg == 0 {
            break;
        }
        sum_bg += (i as f64) * (c as f64);
        let m_bg = sum_bg / (w_bg as f64);
        let m_fg = (sum_all - sum_bg) / (w_fg as f64);
        let between = (w_bg as f64) * (w_fg as f64) * (m_bg - m_fg) * (m_bg - m_fg);
        if between > best_var {
            best_var = between;
            best_bin = i;
        }
    }
    min_v + ((best_bin as f32 + 0.5) / 128.0) * span
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClassSemanticHint {
    Water,
    Vegetation,
    BuiltUp,
    Generic,
}

fn infer_class_semantic(class_id: i32, class_name: &str) -> ClassSemanticHint {
    let low = class_name.to_lowercase();
    if (30..=49).contains(&class_id)
        || ["水", "河", "湖", "塘", "库", "海", "渠", "water", "river", "lake", "pond"]
            .iter()
            .any(|k| low.contains(k))
    {
        return ClassSemanticHint::Water;
    }
    if (10..=29).contains(&class_id)
        || [
            "耕", "田", "林", "草", "农", "果", "茶", "绿", "植", "crop", "farm", "field", "tree",
            "forest", "grass",
        ]
        .iter()
        .any(|k| low.contains(k))
    {
        return ClassSemanticHint::Vegetation;
    }
    if (50..=119).contains(&class_id)
        || [
            "建", "房", "宅", "厂", "棚", "路", "道", "街", "桥", "场", "矿", "光", "build",
            "house", "road", "urban", "industrial", "roof",
        ]
        .iter()
        .any(|k| low.contains(k))
    {
        return ClassSemanticHint::BuiltUp;
    }
    ClassSemanticHint::Generic
}

fn grid_vertex_to_lonlat(vx: usize, vy: usize, w: usize, h: usize, bbox: [f64; 4]) -> [f64; 2] {
    let [west, south, east, north] = bbox;
    let lon = west + (vx as f64 / (w.max(1) as f64)) * (east - west);
    let lat = north - (vy as f64 / (h.max(1) as f64)) * (north - south);
    [
        (lon * 1e7).round() / 1e7,
        (lat * 1e7).round() / 1e7,
    ]
}

/// Trace the outer simple boundary cycle (in grid vertex coordinates `(0..=w, 0..=h)`) of a 4-connected pixel set.
/// Uses right-hand turn priority at degree-4 pinch vertices so figure-8 touches split cleanly into simple cycles.
fn trace_component_outer_grid_ring(
    pixels: &[(usize, usize)],
    comp_grid: &[u32],
    comp_id: u32,
    w: usize,
    h: usize,
) -> Option<Vec<(usize, usize)>> {
    // Directed boundary edges keeping component interior on the RIGHT in `(x_right, y_down)`:
    // Top edge: (x, y) -> (x+1, y)  dir=0 (East)
    // Right edge: (x+1, y) -> (x+1, y+1) dir=1 (South)
    // Bottom edge: (x+1, y+1) -> (x, y+1) dir=2 (West)
    // Left edge: (x, y+1) -> (x, y) dir=3 (North)
    let mut adj: HashMap<(usize, usize), Vec<((usize, usize), u8)>> = HashMap::new();
    for &(x, y) in pixels {
        if y == 0 || comp_grid[(y - 1) * w + x] != comp_id {
            adj.entry((x, y)).or_default().push(((x + 1, y), 0));
        }
        if x + 1 >= w || comp_grid[y * w + (x + 1)] != comp_id {
            adj.entry((x + 1, y)).or_default().push(((x + 1, y + 1), 1));
        }
        if y + 1 >= h || comp_grid[(y + 1) * w + x] != comp_id {
            adj.entry((x + 1, y + 1)).or_default().push(((x, y + 1), 2));
        }
        if x == 0 || comp_grid[y * w + (x - 1)] != comp_id {
            adj.entry((x, y + 1)).or_default().push(((x, y), 3));
        }
    }
    if adj.is_empty() {
        return None;
    }

    let mut best_ring: Option<Vec<(usize, usize)>> = None;
    let mut best_area2: i64 = 0;

    while let Some(&start_v) = adj.keys().min() {
        let Some(first_list) = adj.get_mut(&start_v) else {
            break;
        };
        if first_list.is_empty() {
            adj.remove(&start_v);
            continue;
        }
        let (mut curr, mut dir) = first_list.pop().unwrap();
        if first_list.is_empty() {
            adj.remove(&start_v);
        }
        let mut ring = vec![start_v];
        let mut guard = 0_usize;
        let max_steps = pixels.len() * 4 + 8;

        while curr != start_v && guard < max_steps {
            guard += 1;
            ring.push(curr);
            let Some(next_list) = adj.get_mut(&curr) else {
                break;
            };
            if next_list.is_empty() {
                adj.remove(&curr);
                break;
            }
            // Right-turn preference `(dir + 1) % 4` keeps pinch vertices simple without crossing.
            let preferred_dir = (dir + 1) % 4;
            let pick_idx = next_list
                .iter()
                .position(|&(_, d)| d == preferred_dir)
                .unwrap_or(0);
            let (nxt, nxt_dir) = next_list.swap_remove(pick_idx);
            if next_list.is_empty() {
                adj.remove(&curr);
            }
            curr = nxt;
            dir = nxt_dir;
        }

        if curr == start_v && ring.len() >= 4 {
            // Merge collinear grid vertices before measuring area
            let mut compact: Vec<(usize, usize)> = Vec::with_capacity(ring.len());
            let m = ring.len();
            for i in 0..m {
                let prev = ring[(i + m - 1) % m];
                let pt = ring[i];
                let next = ring[(i + 1) % m];
                let dx1 = pt.0 as i64 - prev.0 as i64;
                let dy1 = pt.1 as i64 - prev.1 as i64;
                let dx2 = next.0 as i64 - pt.0 as i64;
                let dy2 = next.1 as i64 - pt.1 as i64;
                if dx1 * dy2 != dy1 * dx2 {
                    compact.push(pt);
                }
            }
            if compact.len() >= 4 {
                let mut area2: i64 = 0;
                for i in 0..compact.len() {
                    let a = compact[i];
                    let b = compact[(i + 1) % compact.len()];
                    area2 += (a.0 as i64) * (b.1 as i64) - (b.0 as i64) * (a.1 as i64);
                }
                let abs_area2 = area2.abs();
                if abs_area2 > best_area2 {
                    best_area2 = abs_area2;
                    best_ring = Some(compact);
                }
            }
        }
    }

    best_ring
}

fn point_seg_dist_sq(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-20 {
        let px = p[0] - a[0];
        let py = p[1] - a[1];
        return px * px + py * py;
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0);
    let proj_x = a[0] + t * dx;
    let proj_y = a[1] + t * dy;
    let ex = p[0] - proj_x;
    let ey = p[1] - proj_y;
    ex * ex + ey * ey
}

fn rdp_open(pts: &[[f64; 2]], eps_sq: f64, out: &mut Vec<[f64; 2]>) {
    if pts.len() <= 2 {
        if let Some(&first) = pts.first()
            && out.last().copied() != Some(first)
        {
            out.push(first);
        }
        if pts.len() == 2 && out.last().copied() != Some(pts[1]) {
            out.push(pts[1]);
        }
        return;
    }
    let a = pts[0];
    let b = pts[pts.len() - 1];
    let mut max_d2 = -1.0_f64;
    let mut split_idx = 0_usize;
    for (i, &p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d2 = point_seg_dist_sq(p, a, b);
        if d2 > max_d2 {
            max_d2 = d2;
            split_idx = i;
        }
    }
    if max_d2 > eps_sq && split_idx > 0 {
        rdp_open(&pts[..=split_idx], eps_sq, out);
        rdp_open(&pts[split_idx..], eps_sq, out);
    } else {
        if out.last().copied() != Some(a) {
            out.push(a);
        }
        if out.last().copied() != Some(b) {
            out.push(b);
        }
    }
}

fn segments_properly_intersect(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let orient = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| -> f64 {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let o1 = orient(a, b, c);
    let o2 = orient(a, b, d);
    let o3 = orient(c, d, a);
    let o4 = orient(c, d, b);
    (o1 * o2 < -1e-18) && (o3 * o4 < -1e-18)
}

fn ring_has_self_intersection(open_ring: &[[f64; 2]]) -> bool {
    let n = open_ring.len();
    if n < 4 {
        return false;
    }
    for i in 0..n {
        let a = open_ring[i];
        let b = open_ring[(i + 1) % n];
        for j in (i + 2)..n {
            if i == 0 && j + 1 == n {
                continue;
            }
            let c = open_ring[j];
            let d = open_ring[(j + 1) % n];
            if segments_properly_intersect(a, b, c, d) {
                return true;
            }
        }
    }
    false
}

fn simplify_and_orient_ccw_ring(open_pts: &[[f64; 2]], tol_deg: f64) -> Option<Vec<[f64; 2]>> {
    if open_pts.len() < 3 {
        return None;
    }
    let mut candidate = open_pts.to_vec();
    if open_pts.len() >= 6 && tol_deg > 0.0 {
        let anchor = open_pts[0];
        let mut far_idx = 1_usize;
        let mut far_d2 = -1.0_f64;
        for (i, &p) in open_pts.iter().enumerate().skip(1) {
            let dx = p[0] - anchor[0];
            let dy = p[1] - anchor[1];
            let d2 = dx * dx + dy * dy;
            if d2 > far_d2 {
                far_d2 = d2;
                far_idx = i;
            }
        }
        let mut half1 = Vec::new();
        let mut half2 = Vec::new();
        let mut chain2 = open_pts[far_idx..].to_vec();
        chain2.push(anchor);
        rdp_open(&open_pts[..=far_idx], tol_deg * tol_deg, &mut half1);
        rdp_open(&chain2, tol_deg * tol_deg, &mut half2);
        if !half1.is_empty() && !half2.is_empty() {
            half1.pop();
            half2.pop();
            half1.extend(half2);
            if half1.len() >= 3 && !ring_has_self_intersection(&half1) {
                candidate = half1;
            }
        }
    }

    let mut signed_area2 = 0.0_f64;
    for i in 0..candidate.len() {
        let a = candidate[i];
        let b = candidate[(i + 1) % candidate.len()];
        signed_area2 += a[0] * b[1] - b[0] * a[1];
    }
    if signed_area2.abs() <= 1e-16 {
        return None;
    }
    // GeoJSON RFC 7946 exterior ring: Counter-Clockwise (signed_area2 > 0)
    if signed_area2 < 0.0 {
        candidate.reverse();
    }
    candidate.push(candidate[0]);
    Some(candidate)
}

fn approx_ring_area_m2(closed_ring: &[[f64; 2]]) -> f64 {
    if closed_ring.len() < 4 {
        return 0.0;
    }
    let open_n = closed_ring.len() - 1;
    let mid_lat = closed_ring[..open_n].iter().map(|p| p[1]).sum::<f64>() / (open_n as f64);
    let cos_lat = mid_lat.to_radians().cos().max(0.15);
    let mut area2 = 0.0_f64;
    for i in 0..open_n {
        let x1 = closed_ring[i][0] * 111_320.0 * cos_lat;
        let y1 = closed_ring[i][1] * 110_540.0;
        let x2 = closed_ring[i + 1][0] * 111_320.0 * cos_lat;
        let y2 = closed_ring[i + 1][1] * 110_540.0;
        area2 += x1 * y2 - x2 * y1;
    }
    area2.abs() * 0.5
}

fn ring_to_pca_obb(closed_ring: &[[f64; 2]]) -> Option<([[f64; 2]; 4], f64, f64, f64)> {
    if closed_ring.len() < 4 {
        return None;
    }
    let open = &closed_ring[..closed_ring.len() - 1];
    let n = open.len() as f64;
    let lon0 = open.iter().map(|p| p[0]).sum::<f64>() / n;
    let lat0 = open.iter().map(|p| p[1]).sum::<f64>() / n;
    let sx = 111_320.0 * lat0.to_radians().cos().max(0.15);
    let sy = 110_540.0;

    let pts_m: Vec<[f64; 2]> = open
        .iter()
        .map(|p| [(p[0] - lon0) * sx, (p[1] - lat0) * sy])
        .collect();
    let mut cxx = 0.0_f64;
    let mut cyy = 0.0_f64;
    let mut cxy = 0.0_f64;
    for p in &pts_m {
        cxx += p[0] * p[0];
        cyy += p[1] * p[1];
        cxy += p[0] * p[1];
    }
    let theta = 0.5 * (2.0 * cxy).atan2(cxx - cyy);
    let (ct, st) = (theta.cos(), theta.sin());

    let mut min_u = f64::INFINITY;
    let mut max_u = f64::NEG_INFINITY;
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for p in &pts_m {
        let u = p[0] * ct + p[1] * st;
        let v = -p[0] * st + p[1] * ct;
        min_u = min_u.min(u);
        max_u = max_u.max(u);
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }
    let width_m = (max_u - min_u).max(0.5);
    let height_m = (max_v - min_v).max(0.5);
    let uv_corners = [
        [min_u, min_v],
        [max_u, min_v],
        [max_u, max_v],
        [min_u, max_v],
    ];
    let mut corners = [[0.0_f64; 2]; 4];
    for (i, uv) in uv_corners.iter().enumerate() {
        let mx = uv[0] * ct - uv[1] * st;
        let my = uv[0] * st + uv[1] * ct;
        let lon = ((lon0 + mx / sx) * 1e7).round() / 1e7;
        let lat = ((lat0 + my / sy) * 1e7).round() / 1e7;
        corners[i] = [lon, lat];
    }
    let angle_deg = theta.to_degrees();
    Some((corners, width_m, height_m, angle_deg))
}

pub(crate) fn mask_to_geojson_features(
    fg_mask: &[bool],
    score_field: &[f32],
    w: usize,
    h: usize,
    bbox: [f64; 4],
    gsd_m: f64,
    active_class_id: i32,
    as_obb: bool,
    model_tag: &str,
    max_features: usize,
) -> Vec<Value> {
    let mut comp_grid = vec![0_u32; w * h];
    let mut components: Vec<(u32, Vec<(usize, usize)>, f32)> = Vec::new();
    let mut next_id = 1_u32;
    let mut queue = VecDeque::new();
    let min_px = if as_obb { 6_usize } else { 10_usize };
    let max_px = (w * h * 88) / 100;

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !fg_mask[idx] || comp_grid[idx] != 0 {
                continue;
            }
            let cid = next_id;
            next_id += 1;
            comp_grid[idx] = cid;
            queue.push_back((x, y));
            let mut pixels = Vec::new();
            let mut score_sum = 0.0_f32;
            while let Some((cx, cy)) = queue.pop_front() {
                pixels.push((cx, cy));
                score_sum += score_field[cy * w + cx];
                let nbrs = [
                    (cx.wrapping_sub(1), cy, cx > 0),
                    (cx + 1, cy, cx + 1 < w),
                    (cx, cy.wrapping_sub(1), cy > 0),
                    (cx, cy + 1, cy + 1 < h),
                ];
                for (nx, ny, ok) in nbrs {
                    if ok {
                        let nidx = ny * w + nx;
                        if fg_mask[nidx] && comp_grid[nidx] == 0 {
                            comp_grid[nidx] = cid;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }
            if pixels.len() >= min_px && pixels.len() <= max_px {
                let mean_score = score_sum / (pixels.len() as f32);
                components.push((cid, pixels, mean_score));
            }
        }
    }

    let deg_per_px =
        ((bbox[2] - bbox[0]) / (w.max(1) as f64)).max((bbox[3] - bbox[1]) / (h.max(1) as f64));
    let tol_deg = deg_per_px * 1.15;
    let min_area_m2 = (gsd_m.max(0.3) * gsd_m.max(0.3) * 16.0).max(8.0);

    let mut candidates: Vec<(f64, Value)> = Vec::new();
    for (cid, pixels, mean_score) in &components {
        let Some(grid_ring) = trace_component_outer_grid_ring(pixels, &comp_grid, *cid, w, h)
        else {
            continue;
        };
        let open_lonlat: Vec<[f64; 2]> = grid_ring
            .iter()
            .map(|&(vx, vy)| grid_vertex_to_lonlat(vx, vy, w, h, bbox))
            .collect();
        let Some(closed_ring) = simplify_and_orient_ccw_ring(&open_lonlat, tol_deg) else {
            continue;
        };
        let area_m2 = approx_ring_area_m2(&closed_ring);
        if area_m2 < min_area_m2 {
            continue;
        }
        let conf = (0.55 + (*mean_score as f64).clamp(0.0, 1.0) * 0.42).clamp(0.50, 0.98);
        if as_obb {
            if let Some((corners, w_m, h_m, angle_deg)) = ring_to_pca_obb(&closed_ring) {
                let mut obb_ring = corners.to_vec();
                if let Some(ccw_obb) = simplify_and_orient_ccw_ring(&obb_ring, 0.0) {
                    obb_ring = ccw_obb;
                } else {
                    obb_ring.push(corners[0]);
                }
                candidates.push((
                    area_m2 * conf,
                    json!({
                        "type": "Feature",
                        "geometry": {
                            "type": "Polygon",
                            "coordinates": [obb_ring],
                        },
                        "properties": {
                            "class_id": active_class_id,
                            "confidence": (conf * 1000.0).round() / 1000.0,
                            "ai_extracted": true,
                            "ai_model": model_tag,
                            "cangling:obb_corners": corners,
                            "obb": {
                                "width_m": (w_m * 100.0).round() / 100.0,
                                "height_m": (h_m * 100.0).round() / 100.0,
                                "angle_deg": (angle_deg * 100.0).round() / 100.0,
                            }
                        }
                    }),
                ));
            }
        } else {
            candidates.push((
                area_m2 * conf,
                json!({
                    "type": "Feature",
                    "geometry": {
                        "type": "Polygon",
                        "coordinates": [closed_ring],
                    },
                    "properties": {
                        "class_id": active_class_id,
                        "confidence": (conf * 1000.0).round() / 1000.0,
                        "ai_extracted": true,
                        "ai_model": model_tag,
                    }
                }),
            ));
        }
    }

    candidates.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    candidates
        .into_iter()
        .take(max_features.max(1))
        .map(|(_, f)| f)
        .collect()
}

pub fn extract_cell_features_builtin_from_png(
    req: &BuiltinExtractRequest<'_>,
) -> Result<BuiltinExtractResult, CatalogError> {
    let task = req.task_type.trim().to_ascii_lowercase();
    let sens = req.sensitivity.clamp(0.05, 0.95) as f32;
    let active_cid = req.active_class_id.clamp(1, 254);
    let g1 = decode_and_downsample_png(req.t1_png, 256)?;
    let n = g1.w * g1.h;

    if task == "classification" {
        let mut cnt = 0_usize;
        let mut water_votes = 0_usize;
        let mut veg_votes = 0_usize;
        let mut built_votes = 0_usize;
        for i in 0..n {
            if !g1.valid[i] {
                continue;
            }
            cnt += 1;
            let (r, g, b) = (g1.r[i], g1.g[i], g1.b[i]);
            let lum = 0.299 * r + 0.587 * g + 0.114 * b;
            let exg = 2.0 * g - r - b;
            if b > r + 8.0 && lum < 115.0 {
                water_votes += 1;
            } else if exg > 18.0 {
                veg_votes += 1;
            } else if lum > 135.0 && exg.abs() < 22.0 {
                built_votes += 1;
            }
        }
        let dominant = if cnt > 0 && water_votes * 3 > cnt {
            ClassSemanticHint::Water
        } else if cnt > 0 && veg_votes * 3 > cnt {
            ClassSemanticHint::Vegetation
        } else if cnt > 0 && built_votes * 3 > cnt {
            ClassSemanticHint::BuiltUp
        } else {
            ClassSemanticHint::Generic
        };
        let picked = req
            .label_classes
            .iter()
            .find(|c| c.id > 0 && infer_class_semantic(c.id, &c.name) == dominant)
            .map(|c| c.id)
            .unwrap_or(active_cid);
        return Ok(BuiltinExtractResult {
            engine: "builtin_rust".into(),
            model_used: "Rust-MultiSpectral-SceneCls".into(),
            class_ids: vec![picked],
            features: Vec::new(),
        });
    }

    if task == "change_detection" {
        let t2_bytes = req.t2_png.ok_or_else(|| {
            CatalogError::InvalidInput("双时相变化检测 AI 提取需要同时提供 T1 与 T2 影像窗口".into())
        })?;
        let g2 = decode_and_downsample_png(t2_bytes, 256)?;
        if g2.w != g1.w || g2.h != g1.h {
            return Err(CatalogError::Internal(
                "T1 与 T2 窗口栅格尺寸不一致".into(),
            ));
        }
        let joint_valid: Vec<bool> = g1
            .valid
            .iter()
            .zip(g2.valid.iter())
            .map(|(&a, &b)| a && b)
            .collect();
        let eroded_valid = erode_bool_3x3(&joint_valid, g1.w, g1.h);
        if eroded_valid.iter().filter(|&&v| v).count() < 32 {
            return Ok(BuiltinExtractResult {
                engine: "builtin_rust".into(),
                model_used: "Rust-BiTemporal-CVA".into(),
                class_ids: Vec::new(),
                features: Vec::new(),
            });
        }

        let (m1r, q1r) = median_and_iqr(&g1.r, &eroded_valid);
        let (m2r, q2r) = median_and_iqr(&g2.r, &eroded_valid);
        let (m1g, q1g) = median_and_iqr(&g1.g, &eroded_valid);
        let (m2g, q2g) = median_and_iqr(&g2.g, &eroded_valid);
        let (m1b, q1b) = median_and_iqr(&g1.b, &eroded_valid);
        let (m2b, q2b) = median_and_iqr(&g2.b, &eroded_valid);

        let b1r = box_blur_3x3(&g1.r, g1.w, g1.h);
        let b1g = box_blur_3x3(&g1.g, g1.w, g1.h);
        let b1b = box_blur_3x3(&g1.b, g1.w, g1.h);
        let b2r = box_blur_3x3(&g2.r, g2.w, g2.h);
        let b2g = box_blur_3x3(&g2.g, g2.w, g2.h);
        let b2b = box_blur_3x3(&g2.b, g2.w, g2.h);

        let mut diff = vec![0.0_f32; n];
        let mut valid_diffs = Vec::with_capacity(n);
        for i in 0..n {
            if !eroded_valid[i] {
                continue;
            }
            let r1_aligned = (b1r[i] - m1r) * (q2r / q1r) + m2r;
            let g1_aligned = (b1g[i] - m1g) * (q2g / q1g) + m2g;
            let b1_aligned = (b1b[i] - m1b) * (q2b / q1b) + m2b;
            let dr = b2r[i] - r1_aligned;
            let dg = b2g[i] - g1_aligned;
            let db = b2b[i] - b1_aligned;
            let mag = (dr * dr + dg * dg + db * db).sqrt() / 441.67_f32;
            diff[i] = mag;
            valid_diffs.push(mag);
        }
        valid_diffs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med_d = percentile_sorted(&valid_diffs, 0.5);
        let mut abs_devs: Vec<f32> = valid_diffs.iter().map(|&d| (d - med_d).abs()).collect();
        abs_devs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mad = (percentile_sorted(&abs_devs, 0.5) * 1.4826).max(0.015);
        // sensitivity 0.5 -> k=3.2; sensitivity 0.8 -> k=2.1; sensitivity 0.2 -> k=4.3
        let k = (4.9 - 3.4 * sens).clamp(1.6, 5.2);
        let thresh = (med_d + k * mad).max(0.075 - 0.03 * sens);

        let raw_fg: Vec<bool> = (0..n)
            .map(|i| eroded_valid[i] && diff[i] >= thresh)
            .collect();
        let clean_fg = morph_open_close(&raw_fg, g1.w, g1.h);
        let norm_score: Vec<f32> = diff
            .iter()
            .map(|&d| ((d - thresh) / (thresh.max(0.05))).clamp(0.1, 1.0))
            .collect();
        let feats = mask_to_geojson_features(
            &clean_fg,
            &norm_score,
            g1.w,
            g1.h,
            req.bbox,
            req.gsd_m,
            active_cid,
            false,
            "Rust-BiTemporal-CVA",
            96,
        );
        return Ok(BuiltinExtractResult {
            engine: "builtin_rust".into(),
            model_used: "Rust-BiTemporal-CVA".into(),
            class_ids: Vec::new(),
            features: feats,
        });
    }

    // Segmentation or Detection on single/mosaic T1 window
    let eroded_valid = erode_bool_3x3(&g1.valid, g1.w, g1.h);
    if eroded_valid.iter().filter(|&&v| v).count() < 24 {
        return Ok(BuiltinExtractResult {
            engine: "builtin_rust".into(),
            model_used: "Rust-SpectralContour".into(),
            class_ids: Vec::new(),
            features: Vec::new(),
        });
    }
    let br = box_blur_3x3(&g1.r, g1.w, g1.h);
    let bg = box_blur_3x3(&g1.g, g1.w, g1.h);
    let bb = box_blur_3x3(&g1.b, g1.w, g1.h);
    let (mr, _) = median_and_iqr(&br, &eroded_valid);
    let (mg, _) = median_and_iqr(&bg, &eroded_valid);
    let (mb, _) = median_and_iqr(&bb, &eroded_valid);
    let hint = if task == "detection" {
        ClassSemanticHint::Generic
    } else {
        infer_class_semantic(active_cid, req.active_class_name)
    };

    let mut score = vec![0.0_f32; n];
    for i in 0..n {
        if !eroded_valid[i] {
            continue;
        }
        let (r, g, b) = (br[i], bg[i], bb[i]);
        let lum = 0.299 * r + 0.587 * g + 0.114 * b;
        let exg = 2.0 * g - r - b;
        let s = match hint {
            ClassSemanticHint::Water => ((b + 0.5 * g - 1.2 * r) + (160.0 - lum) * 0.7).max(0.0),
            ClassSemanticHint::Vegetation => (exg + 35.0).max(0.0),
            ClassSemanticHint::BuiltUp => (lum - exg.max(0.0) * 0.9).max(0.0),
            ClassSemanticHint::Generic => {
                let dr = r - mr;
                let dg = g - mg;
                let db = b - mb;
                (dr * dr + dg * dg + db * db).sqrt()
            }
        };
        score[i] = s;
    }

    let base_t = otsu_threshold(&score, &eroded_valid);
    let scale = (1.30 - 0.60 * sens).clamp(0.65, 1.35);
    let thresh = (base_t * scale).max(1e-3);
    let raw_fg: Vec<bool> = (0..n)
        .map(|i| eroded_valid[i] && score[i] >= thresh)
        .collect();
    let clean_fg = morph_open_close(&raw_fg, g1.w, g1.h);
    let max_s = score
        .iter()
        .copied()
        .fold(thresh + 1.0, f32::max);
    let norm_score: Vec<f32> = score
        .iter()
        .map(|&s| ((s - thresh) / (max_s - thresh).max(1.0)).clamp(0.1, 1.0))
        .collect();
    let as_obb = task == "detection";
    let model_tag = if as_obb {
        "Rust-PCA-OBB"
    } else {
        "Rust-SpectralContour"
    };
    let feats = mask_to_geojson_features(
        &clean_fg,
        &norm_score,
        g1.w,
        g1.h,
        req.bbox,
        req.gsd_m,
        active_cid,
        as_obb,
        model_tag,
        120,
    );
    Ok(BuiltinExtractResult {
        engine: "builtin_rust".into(),
        model_used: model_tag.into(),
        class_ids: Vec::new(),
        features: feats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    fn encode_test_png(img: &ImageBuffer<Rgba<u8>, Vec<u8>>) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, ImageFormat::Png).unwrap();
        buf.into_inner()
    }

    #[test]
    fn builtin_extract_supports_bitemporal_change_and_obb_detection() {
        let t1 = ImageBuffer::from_pixel(128, 128, Rgba([58, 92, 54, 255]));
        let mut t2 = t1.clone();
        // Add a new bright constructed building block in T2 (x: 40..84, y: 36..78)
        for y in 36..78 {
            for x in 40..84 {
                t2.put_pixel(x, y, Rgba([218, 214, 206, 255]));
            }
        }
        let png1 = encode_test_png(&t1);
        let png2 = encode_test_png(&t2);
        let bbox = [120.60, 31.28, 120.62, 31.30];

        let cd_res = extract_cell_features_builtin_from_png(&BuiltinExtractRequest {
            task_type: "change_detection",
            bbox,
            gsd_m: 10.0,
            sensitivity: 0.5,
            active_class_id: 51,
            active_class_name: "新增建筑",
            label_classes: &[],
            t1_png: &png1,
            t2_png: Some(&png2),
        })
        .unwrap();
        assert_eq!(cd_res.engine, "builtin_rust");
        assert!(!cd_res.features.is_empty(), "expected change polygon");
        let ring = cd_res.features[0]["geometry"]["coordinates"][0]
            .as_array()
            .unwrap();
        assert!(ring.len() >= 5);
        assert_eq!(ring.first(), ring.last());

        let obb_res = extract_cell_features_builtin_from_png(&BuiltinExtractRequest {
            task_type: "detection",
            bbox,
            gsd_m: 0.8,
            sensitivity: 0.5,
            active_class_id: 145,
            active_class_name: "船舶",
            label_classes: &[],
            t1_png: &png2,
            t2_png: None,
        })
        .unwrap();
        assert!(!obb_res.features.is_empty(), "expected OBB detection");
        let corners = obb_res.features[0]["properties"]["cangling:obb_corners"]
            .as_array()
            .unwrap();
        assert_eq!(corners.len(), 4);
    }
}
