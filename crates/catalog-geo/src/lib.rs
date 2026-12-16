//! `catalog-geo` — Cangling Catalog 空间数据红线引擎
//!
//! 强制落实 AGENTS.md 空间数据铁律：
//! 1. 统一 WGS84 (`EPSG:4326`) 经纬度顺序 `[lon, lat]` 及边界合法性校验；
//! 2. 自动检测跨太平洋 `±180°` 反子午线多边形，并在平面切分为闭合的 `MultiPolygon`；
//! 3. 基于 WGS84 等积球半径（Authalic Radius `6371.0071809 km`）球面角超公式计算真实平方公里面积，严禁对经纬度平面求面积；
//! 4. XYZ 瓦片到 `EPSG:3857` / `EPSG:4326` 包围盒的精确坐标换算。

use std::f64::consts::PI;

use catalog_core::CatalogError;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// WGS84 椭球等积球半径（米），满足 4 * pi * R_AUTHALIC^2 == WGS84 椭球总表面积。
const WGS84_AUTHALIC_RADIUS_M: f64 = 6_371_007.180_918_475;
/// Web Mercator (`EPSG:3857`) 赤道半周长（米）。
const WEB_MERCATOR_HALF_WORLD_M: f64 = 20_037_508.342_789_244;

/// 经过清洗的合法 WGS84 (`EPSG:4326`) MultiPolygon 空间边界及衍生空间指标。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NormalizedFootprint {
    /// `MultiPolygon` 坐标层级: `polygons -> rings -> [lon, lat]`（所有环均已首尾闭合）
    pub coordinates: Vec<Vec<Vec<[f64; 2]>>>,
    /// `[min_lon, min_lat, max_lon, max_lat]`
    pub bbox: [f64; 4],
    /// 基于椭球等积球面计算的真实面积（平方公里）
    pub area_km2: f64,
    /// 是否发生了跨 `±180°` 反子午线切分
    pub crossed_antimeridian: bool,
}

impl NormalizedFootprint {
    /// 从任意 GeoJSON `Polygon` 或 `MultiPolygon` 解析、校验、执行反子午线切分并计算椭球面积。
    pub fn from_geojson(value: &Value) -> Result<Self, CatalogError> {
        let geom_type = value
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| CatalogError::InvalidInput("GeoJSON 缺少 type 字段".into()))?;
        let coords = value
            .get("coordinates")
            .ok_or_else(|| CatalogError::InvalidInput("GeoJSON 缺少 coordinates 字段".into()))?;

        let raw_polygons: Vec<Vec<Vec<[f64; 2]>>> = match geom_type {
            "Polygon" => vec![parse_polygon_coords(coords)?],
            "MultiPolygon" => {
                let arr = coords.as_array().ok_or_else(|| {
                    CatalogError::InvalidInput("MultiPolygon coordinates 必须为数组".into())
                })?;
                if arr.is_empty() {
                    return Err(CatalogError::InvalidInput("MultiPolygon 不能为空".into()));
                }
                arr.iter()
                    .map(parse_polygon_coords)
                    .collect::<Result<Vec<_>, _>>()?
            }
            other => {
                return Err(CatalogError::InvalidInput(format!(
                    "仅支持 Polygon 或 MultiPolygon，实际收到: {other}"
                )));
            }
        };

        Self::from_polygons(raw_polygons)
    }

    /// 从四角或外环点列表快速构造标准化 MultiPolygon。
    pub fn from_exterior_ring(ring: Vec<[f64; 2]>) -> Result<Self, CatalogError> {
        Self::from_polygons(vec![vec![ring]])
    }

    pub fn from_polygons(raw_polygons: Vec<Vec<Vec<[f64; 2]>>>) -> Result<Self, CatalogError> {
        if raw_polygons.is_empty() {
            return Err(CatalogError::InvalidInput("多边形列表不能为空".into()));
        }

        let mut normalized_polygons = Vec::new();
        let mut crossed_antimeridian = false;

        for poly in raw_polygons {
            if poly.is_empty() {
                return Err(CatalogError::InvalidInput("多边形缺少外环".into()));
            }
            let closed_rings = poly
                .into_iter()
                .map(validate_and_close_ring)
                .collect::<Result<Vec<_>, _>>()?;

            let exterior = &closed_rings[0];
            if ring_crosses_antimeridian(exterior) {
                crossed_antimeridian = true;
                // 对跨反子午线的外环在 [0, 360] 连续经度空间沿 180° 经线切分为东西两个合法多边形
                let split_rings = split_ring_at_antimeridian(exterior)?;
                for split_ext in split_rings {
                    normalized_polygons.push(vec![split_ext]);
                }
            } else {
                normalized_polygons.push(closed_rings);
            }
        }

        if normalized_polygons.is_empty() {
            return Err(CatalogError::InvalidInput(
                "空间清洗后未产生有效多边形".into(),
            ));
        }

        let bbox = compute_multipolygon_bbox(&normalized_polygons);
        let area_km2 = compute_multipolygon_ellipsoidal_area_km2(&normalized_polygons);

        Ok(Self {
            coordinates: normalized_polygons,
            bbox,
            area_km2: (area_km2 * 100.0).round() / 100.0,
            crossed_antimeridian,
        })
    }

    pub fn to_geojson(&self) -> Value {
        json!({
            "type": "MultiPolygon",
            "coordinates": self.coordinates,
        })
    }

    pub fn center_lon_lat(&self) -> [f64; 2] {
        [
            0.5 * (self.bbox[0] + self.bbox[2]),
            0.5 * (self.bbox[1] + self.bbox[3]),
        ]
    }
}

fn parse_polygon_coords(value: &Value) -> Result<Vec<Vec<[f64; 2]>>, CatalogError> {
    let rings = value
        .as_array()
        .ok_or_else(|| CatalogError::InvalidInput("Polygon 坐标必须为环数组".into()))?;
    if rings.is_empty() {
        return Err(CatalogError::InvalidInput(
            "Polygon 至少包含一个外环".into(),
        ));
    }
    let mut out = Vec::with_capacity(rings.len());
    for ring in rings {
        let pts = ring
            .as_array()
            .ok_or_else(|| CatalogError::InvalidInput("线性环必须为坐标点数组".into()))?;
        let mut parsed_ring = Vec::with_capacity(pts.len());
        for pt in pts {
            let pair = pt
                .as_array()
                .ok_or_else(|| CatalogError::InvalidInput("坐标点必须为 [lon, lat] 数组".into()))?;
            if pair.len() < 2 {
                return Err(CatalogError::InvalidInput(
                    "坐标点至少需要 [lon, lat] 两个数值".into(),
                ));
            }
            let lon = pair[0]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("经度不是有效浮点数".into()))?;
            let lat = pair[1]
                .as_f64()
                .ok_or_else(|| CatalogError::InvalidInput("纬度不是有效浮点数".into()))?;
            parsed_ring.push([lon, lat]);
        }
        out.push(parsed_ring);
    }
    Ok(out)
}

fn validate_and_close_ring(mut ring: Vec<[f64; 2]>) -> Result<Vec<[f64; 2]>, CatalogError> {
    for &[lon, lat] in &ring {
        if !lon.is_finite() || !lat.is_finite() {
            return Err(CatalogError::InvalidInput(
                "存在 NaN 或无穷大空间坐标".into(),
            ));
        }
        if !(-180.0..=180.0).contains(&lon) {
            return Err(CatalogError::InvalidInput(format!(
                "经度超出 WGS84 [-180, 180] 范围: {lon}"
            )));
        }
        if !(-90.0..=90.0).contains(&lat) {
            return Err(CatalogError::InvalidInput(format!(
                "纬度超出 WGS84 [-90, 90] 范围: {lat}"
            )));
        }
    }

    // 去除相邻重复顶点
    ring.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12);

    if ring.len() < 3 {
        return Err(CatalogError::InvalidInput(
            "有效多边形线性环至少需要 3 个不重合顶点".into(),
        ));
    }

    let first = ring[0];
    let last = ring[ring.len() - 1];
    if (first[0] - last[0]).abs() > 1e-12 || (first[1] - last[1]).abs() > 1e-12 {
        ring.push(first);
    }

    if ring.len() < 4 {
        return Err(CatalogError::InvalidInput(
            "闭合线性环至少需要 4 个坐标点".into(),
        ));
    }
    Ok(ring)
}

/// 检测相邻顶点是否存在经度跳变 `> 180°`（跨太平洋 `±180°` 反子午线典型特征）。
pub fn ring_crosses_antimeridian(closed_ring: &[[f64; 2]]) -> bool {
    closed_ring.windows(2).any(|w| {
        let dlon = (w[1][0] - w[0][0]).abs();
        dlon > 180.0 && dlon < 360.0
    })
}

fn split_ring_at_antimeridian(
    closed_ring: &[[f64; 2]],
) -> Result<Vec<Vec<[f64; 2]>>, CatalogError> {
    // 将闭合环去掉末尾重复点后映射到 [0, 360] 连续经度空间（负经度 + 360）
    let open_pts: Vec<[f64; 2]> = closed_ring[..closed_ring.len() - 1]
        .iter()
        .map(|&[lon, lat]| [if lon < 0.0 { lon + 360.0 } else { lon }, lat])
        .collect();

    // 使用 Sutherland-Hodgman 半平面裁剪算法分别裁剪出 [0, 180]（东半球侧）与 [180, 360]（西半球侧）
    let east_half = clip_half_plane(&open_pts, |x| x <= 180.0);
    let west_half_shifted = clip_half_plane(&open_pts, |x| x >= 180.0);

    let mut result = Vec::new();
    if east_half.len() >= 3
        && let Ok(closed) = validate_and_close_ring(east_half)
    {
        result.push(closed);
    }
    if west_half_shifted.len() >= 3 {
        let west_half: Vec<[f64; 2]> = west_half_shifted
            .into_iter()
            .map(|[x, y]| [x - 360.0, y])
            .collect();
        if let Ok(closed) = validate_and_close_ring(west_half) {
            result.push(closed);
        }
    }

    if result.is_empty() {
        return Err(CatalogError::InvalidInput(
            "跨 ±180° 反子午线多边形切分失败，输入几何退化".into(),
        ));
    }
    Ok(result)
}

fn clip_half_plane<F>(polygon: &[[f64; 2]], inside: F) -> Vec<[f64; 2]>
where
    F: Fn(f64) -> bool,
{
    if polygon.is_empty() {
        return Vec::new();
    }
    let mut output = Vec::new();
    let mut prev = polygon[polygon.len() - 1];
    let mut prev_in = inside(prev[0]);

    for &curr in polygon {
        let curr_in = inside(curr[0]);
        if curr_in {
            if !prev_in && let Some(inter) = intersect_x_180(prev, curr) {
                output.push(inter);
            }
            output.push(curr);
        } else if prev_in && let Some(inter) = intersect_x_180(prev, curr) {
            output.push(inter);
        }
        prev = curr;
        prev_in = curr_in;
    }
    output
}

fn intersect_x_180(a: [f64; 2], b: [f64; 2]) -> Option<[f64; 2]> {
    let dx = b[0] - a[0];
    if dx.abs() < 1e-15 {
        return None;
    }
    let t = (180.0 - a[0]) / dx;
    let lat = (a[1] + t * (b[1] - a[1])).clamp(-90.0, 90.0);
    Some([180.0, lat])
}

fn compute_multipolygon_bbox(polygons: &[Vec<Vec<[f64; 2]>>]) -> [f64; 4] {
    let mut min_lon = f64::INFINITY;
    let mut min_lat = f64::INFINITY;
    let mut max_lon = f64::NEG_INFINITY;
    let mut max_lat = f64::NEG_INFINITY;

    for poly in polygons {
        for ring in poly {
            for &[lon, lat] in ring {
                min_lon = min_lon.min(lon);
                min_lat = min_lat.min(lat);
                max_lon = max_lon.max(lon);
                max_lat = max_lat.max(lat);
            }
        }
    }
    [min_lon, min_lat, max_lon, max_lat]
}

/// 基于 WGS84 等积球（Authalic Sphere）积分计算真实多边形平方公里面积（外环减内洞）。
pub fn compute_multipolygon_ellipsoidal_area_km2(polygons: &[Vec<Vec<[f64; 2]>>]) -> f64 {
    let mut total_m2 = 0.0;
    for poly in polygons {
        if let Some((exterior, holes)) = poly.split_first() {
            let mut poly_m2 = ring_spherical_area_m2(exterior);
            for hole in holes {
                poly_m2 = (poly_m2 - ring_spherical_area_m2(hole)).max(0.0);
            }
            total_m2 += poly_m2;
        }
    }
    total_m2 / 1_000_000.0
}

fn ring_spherical_area_m2(closed_ring: &[[f64; 2]]) -> f64 {
    if closed_ring.len() < 4 {
        return 0.0;
    }
    let mut sum = 0.0;
    for window in closed_ring.windows(2) {
        let lon1 = window[0][0].to_radians();
        let lat1 = window[0][1].to_radians();
        let lon2 = window[1][0].to_radians();
        let lat2 = window[1][1].to_radians();
        sum += (lon2 - lon1) * (2.0 + lat1.sin() + lat2.sin());
    }
    (sum.abs() * WGS84_AUTHALIC_RADIUS_M * WGS84_AUTHALIC_RADIUS_M) / 2.0
}

/// 计算标准 Web Mercator XYZ 瓦片对应的 `EPSG:3857` 米制范围 `[min_x, min_y, max_x, max_y]`。
pub fn xyz_tile_bounds_3857(z: u32, x: u32, y: u32) -> Result<[f64; 4], CatalogError> {
    if z > 24 {
        return Err(CatalogError::InvalidInput(format!(
            "缩放级别超出上限: z={z}"
        )));
    }
    let n = 1_u64 << z;
    if u64::from(x) >= n || u64::from(y) >= n {
        return Err(CatalogError::InvalidInput(format!(
            "瓦片坐标越界: z={z}, x={x}, y={y}"
        )));
    }
    let world = WEB_MERCATOR_HALF_WORLD_M * 2.0;
    let tile_span = world / (n as f64);
    let min_x = -WEB_MERCATOR_HALF_WORLD_M + (x as f64) * tile_span;
    let max_x = min_x + tile_span;
    let max_y = WEB_MERCATOR_HALF_WORLD_M - (y as f64) * tile_span;
    let min_y = max_y - tile_span;
    Ok([min_x, min_y, max_x, max_y])
}

/// 计算标准 Web Mercator XYZ 瓦片在 `EPSG:4326` 下的经纬度范围 `[west, south, east, north]`。
pub fn xyz_tile_bounds_4326(z: u32, x: u32, y: u32) -> Result<[f64; 4], CatalogError> {
    if z > 24 {
        return Err(CatalogError::InvalidInput(format!(
            "缩放级别超出上限: z={z}"
        )));
    }
    let n = 1_u64 << z;
    if u64::from(x) >= n || u64::from(y) >= n {
        return Err(CatalogError::InvalidInput(format!(
            "瓦片坐标越界: z={z}, x={x}, y={y}"
        )));
    }
    let nf = n as f64;
    let west = (x as f64) / nf * 360.0 - 180.0;
    let east = ((x + 1) as f64) / nf * 360.0 - 180.0;
    let north = mercator_tile_y_to_lat(y as f64, nf);
    let south = mercator_tile_y_to_lat((y + 1) as f64, nf);
    Ok([west, south, east, north])
}

fn mercator_tile_y_to_lat(y: f64, n: f64) -> f64 {
    let rad = (PI * (1.0 - 2.0 * y / n)).sinh().atan();
    rad.to_degrees()
}

pub mod orbit;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_antimeridian_crossing_polygon_into_two_valid_parts() {
        // 跨越太平洋 ±180° 经线的典型卫星单景（东经 179.5° 到 西经 179.5°，跨度仅 1°，而非横跨全球 359°）
        let ring = vec![
            [179.5, 10.0],
            [-179.5, 10.0],
            [-179.5, 11.0],
            [179.5, 11.0],
            [179.5, 10.0],
        ];
        let norm = NormalizedFootprint::from_exterior_ring(ring).unwrap();
        assert!(norm.crossed_antimeridian);
        assert_eq!(norm.coordinates.len(), 2);

        // 切分后的两个子多边形总面积应等于约 1° × 1° 在北纬 10.5° 处的真实面积 (~12,100 km²)
        // 绝不能变成横跨 359° 的百万平方公里错误面积！
        assert!(
            norm.area_km2 > 11_500.0 && norm.area_km2 < 12_600.0,
            "unexpected antimeridian area: {} km²",
            norm.area_km2
        );
    }

    #[test]
    fn ellipsoidal_area_reflects_latitude_cosine_shrinkage() {
        // 赤道附近 1° x 1° (~12,308 km²) vs 北纬 60° 附近 1° x 1° (~6,100 km²)
        let eq = NormalizedFootprint::from_exterior_ring(vec![
            [100.0, 0.0],
            [101.0, 0.0],
            [101.0, 1.0],
            [100.0, 1.0],
        ])
        .unwrap();

        let high_lat = NormalizedFootprint::from_exterior_ring(vec![
            [100.0, 59.5],
            [101.0, 59.5],
            [101.0, 60.5],
            [100.0, 60.5],
        ])
        .unwrap();

        assert!(eq.area_km2 > 12_000.0 && eq.area_km2 < 12_600.0);
        assert!(high_lat.area_km2 > 5_900.0 && high_lat.area_km2 < 6_400.0);
    }

    #[test]
    fn rejects_out_of_range_coordinates() {
        let bad = NormalizedFootprint::from_exterior_ring(vec![
            [181.0, 30.0],
            [182.0, 30.0],
            [182.0, 31.0],
        ]);
        assert!(bad.is_err());
    }

    #[test]
    fn xyz_bounds_validate_and_cover_world_at_z0() {
        let b4326 = xyz_tile_bounds_4326(0, 0, 0).unwrap();
        assert!((b4326[0] + 180.0).abs() < 1e-9);
        assert!((b4326[2] - 180.0).abs() < 1e-9);
        assert!(xyz_tile_bounds_3857(1, 2, 0).is_err());
    }
}
