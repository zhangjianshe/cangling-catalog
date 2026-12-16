//! 近地卫星轨道预报（SGP4 近地分支，WGS-72 引力常数，与 Vallado《Revisiting Spacetrack Report #3》参考实现一致）
//!
//! - 输入：标准两行根数（TLE）；
//! - 输出：TEME 惯性系位置/速度，及换算到 WGS84 的星下点经纬度 `[lon, lat]`（EPSG:4326）与椭球高；
//! - 仅支持轨道周期 < 225 分钟的近地轨道（对地观测卫星均属此类），深空轨道直接返回错误。

use std::f64::consts::PI;

use catalog_core::CatalogError;

const TWO_PI: f64 = 2.0 * PI;
const DEG2RAD: f64 = PI / 180.0;
const MINUTES_PER_DAY: f64 = 1440.0;

// WGS-72 引力常数（SGP4 根数即按此常数拟合）
const MU: f64 = 398_600.8;
const RE_KM: f64 = 6378.135;
const J2: f64 = 0.001_082_616;
const J3: f64 = -0.000_002_538_81;
const J4: f64 = -0.000_001_655_97;

// WGS84 椭球（星下点换算）
const WGS84_A_KM: f64 = 6378.137;
const WGS84_F: f64 = 1.0 / 298.257_223_563;

fn xke() -> f64 {
    60.0 / (RE_KM * RE_KM * RE_KM / MU).sqrt()
}

/// 解析后的两行根数
#[derive(Debug, Clone)]
pub struct TwoLineElements {
    pub norad_id: u32,
    /// 历元（儒略日，UTC）
    pub epoch_jd: f64,
    pub inclination_deg: f64,
    pub raan_deg: f64,
    pub eccentricity: f64,
    pub arg_perigee_deg: f64,
    pub mean_anomaly_deg: f64,
    /// 平均运动（圈/天）
    pub mean_motion_rev_day: f64,
    pub bstar: f64,
}

impl TwoLineElements {
    /// 历元 Unix 毫秒
    pub fn epoch_unix_ms(&self) -> i64 {
        jd_to_unix_ms(self.epoch_jd)
    }

    /// 轨道周期（分钟）
    pub fn period_minutes(&self) -> f64 {
        MINUTES_PER_DAY / self.mean_motion_rev_day
    }
}

fn tle_checksum_ok(line: &str) -> bool {
    let bytes = line.as_bytes();
    if bytes.len() < 69 {
        return false;
    }
    let mut sum = 0u32;
    for &b in &bytes[..68] {
        if b.is_ascii_digit() {
            sum += u32::from(b - b'0');
        } else if b == b'-' {
            sum += 1;
        }
    }
    let Some(expect) = (bytes[68] as char).to_digit(10) else {
        return false;
    };
    sum % 10 == expect
}

fn field(line: &str, start: usize, end: usize) -> Result<&str, CatalogError> {
    line.get(start..end)
        .map(str::trim)
        .ok_or_else(|| CatalogError::InvalidInput("TLE 行长度不足".into()))
}

fn parse_f64(s: &str, what: &str) -> Result<f64, CatalogError> {
    s.parse::<f64>()
        .map_err(|_| CatalogError::InvalidInput(format!("TLE 字段 {what} 非法: '{s}'")))
}

/// 解析 TLE 中 “假定小数点 + 指数” 写法（如 ` 20349-4` → 0.20349e-4）
fn parse_implied_exp(raw: &str, what: &str) -> Result<f64, CatalogError> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(0.0);
    }
    let (sign, body) = match s.as_bytes()[0] {
        b'-' => (-1.0, &s[1..]),
        b'+' => (1.0, &s[1..]),
        _ => (1.0, s),
    };
    let split = body
        .rfind(['-', '+'])
        .filter(|&i| i > 0)
        .ok_or_else(|| CatalogError::InvalidInput(format!("TLE 字段 {what} 非法: '{raw}'")))?;
    let mantissa = parse_f64(&format!("0.{}", &body[..split]), what)?;
    let exp = body[split..]
        .parse::<i32>()
        .map_err(|_| CatalogError::InvalidInput(format!("TLE 字段 {what} 指数非法: '{raw}'")))?;
    Ok(sign * mantissa * 10f64.powi(exp))
}

/// 解析并校验两行根数（含校验位、卫星编号一致性）
pub fn parse_tle(line1: &str, line2: &str) -> Result<TwoLineElements, CatalogError> {
    let l1 = line1.trim_end();
    let l2 = line2.trim_end();
    if !l1.starts_with("1 ") || !l2.starts_with("2 ") || l1.len() < 69 || l2.len() < 69 {
        return Err(CatalogError::InvalidInput(
            "TLE 格式非法：需两行且分别以 '1 ' 与 '2 ' 开头、每行 69 字符".into(),
        ));
    }
    if !l1.is_ascii() || !l2.is_ascii() {
        return Err(CatalogError::InvalidInput("TLE 只能包含 ASCII 字符".into()));
    }
    if !tle_checksum_ok(l1) || !tle_checksum_ok(l2) {
        return Err(CatalogError::InvalidInput("TLE 校验位不匹配".into()));
    }
    let id1 = field(l1, 2, 7)?;
    let id2 = field(l2, 2, 7)?;
    if id1 != id2 {
        return Err(CatalogError::InvalidInput("TLE 两行卫星编号不一致".into()));
    }
    let norad_id = id1
        .parse::<u32>()
        .map_err(|_| CatalogError::InvalidInput(format!("TLE 卫星编号非法: '{id1}'")))?;

    let yy = parse_f64(field(l1, 18, 20)?, "epoch_year")? as i32;
    let year = if yy < 57 { 2000 + yy } else { 1900 + yy };
    let epoch_days = parse_f64(field(l1, 20, 32)?, "epoch_day")?;
    let bstar = parse_implied_exp(field(l1, 53, 61)?, "bstar")?;

    let inclination_deg = parse_f64(field(l2, 8, 16)?, "inclination")?;
    let raan_deg = parse_f64(field(l2, 17, 25)?, "raan")?;
    let eccentricity = parse_f64(&format!("0.{}", field(l2, 26, 33)?), "eccentricity")?;
    let arg_perigee_deg = parse_f64(field(l2, 34, 42)?, "arg_perigee")?;
    let mean_anomaly_deg = parse_f64(field(l2, 43, 51)?, "mean_anomaly")?;
    let mean_motion_rev_day = parse_f64(field(l2, 52, 63)?, "mean_motion")?;
    if mean_motion_rev_day <= 0.0 || !(0.0..1.0).contains(&eccentricity) {
        return Err(CatalogError::InvalidInput(
            "TLE 平均运动或偏心率超出有效范围".into(),
        ));
    }

    let epoch_jd = julian_day(year, 1, 1, 0, 0, 0.0) - 1.0 + epoch_days;

    Ok(TwoLineElements {
        norad_id,
        epoch_jd,
        inclination_deg,
        raan_deg,
        eccentricity,
        arg_perigee_deg,
        mean_anomaly_deg,
        mean_motion_rev_day,
        bstar,
    })
}

pub fn julian_day(year: i32, mon: i32, day: i32, hr: i32, minute: i32, sec: f64) -> f64 {
    let y = f64::from(year);
    let m = f64::from(mon);
    367.0 * y - (7.0 * (y + ((m + 9.0) / 12.0).floor()) * 0.25).floor()
        + (275.0 * m / 9.0).floor()
        + f64::from(day)
        + 1_721_013.5
        + ((sec / 60.0 + f64::from(minute)) / 60.0 + f64::from(hr)) / 24.0
}

pub fn unix_ms_to_jd(unix_ms: i64) -> f64 {
    (unix_ms as f64) / 86_400_000.0 + 2_440_587.5
}

pub fn jd_to_unix_ms(jd: f64) -> i64 {
    ((jd - 2_440_587.5) * 86_400_000.0).round() as i64
}

/// 格林尼治平恒星时（IAU-82，弧度）
pub fn gmst_rad(jd_ut1: f64) -> f64 {
    let tut1 = (jd_ut1 - 2_451_545.0) / 36_525.0;
    let mut temp = -6.2e-6 * tut1 * tut1 * tut1
        + 0.093_104 * tut1 * tut1
        + (876_600.0 * 3600.0 + 8_640_184.812_866) * tut1
        + 67_310.548_41;
    temp = (temp * DEG2RAD / 240.0) % TWO_PI;
    if temp < 0.0 {
        temp += TWO_PI;
    }
    temp
}

/// SGP4 近地分支初始化结果
#[derive(Debug, Clone)]
pub struct Sgp4Propagator {
    pub tle: TwoLineElements,
    isimp: bool,
    ecco: f64,
    inclo: f64,
    nodeo: f64,
    argpo: f64,
    mo: f64,
    bstar: f64,
    no_unkozai: f64,
    con41: f64,
    x1mth2: f64,
    x7thm1: f64,
    cc1: f64,
    cc4: f64,
    cc5: f64,
    d2: f64,
    d3: f64,
    d4: f64,
    delmo: f64,
    eta: f64,
    argpdot: f64,
    omgcof: f64,
    sinmao: f64,
    t2cof: f64,
    t3cof: f64,
    t4cof: f64,
    t5cof: f64,
    xlcof: f64,
    aycof: f64,
    xmcof: f64,
    nodecf: f64,
    mdot: f64,
    nodedot: f64,
}

/// TEME 惯性系状态（km、km/s）
#[derive(Debug, Clone, Copy)]
pub struct TemeState {
    pub r_km: [f64; 3],
    pub v_km_s: [f64; 3],
}

/// 星下点
#[derive(Debug, Clone, Copy)]
pub struct SubSatellitePoint {
    pub lon_deg: f64,
    pub lat_deg: f64,
    pub alt_km: f64,
    pub speed_km_s: f64,
}

impl Sgp4Propagator {
    pub fn new(tle: TwoLineElements) -> Result<Self, CatalogError> {
        let xke = xke();
        let x2o3 = 2.0 / 3.0;
        let j3oj2 = J3 / J2;

        let ecco = tle.eccentricity;
        let inclo = tle.inclination_deg * DEG2RAD;
        let nodeo = tle.raan_deg * DEG2RAD;
        let argpo = tle.arg_perigee_deg * DEG2RAD;
        let mo = tle.mean_anomaly_deg * DEG2RAD;
        let bstar = tle.bstar;
        let no_kozai = tle.mean_motion_rev_day / (MINUTES_PER_DAY / TWO_PI);

        // ---- initl ----
        let eccsq = ecco * ecco;
        let omeosq = 1.0 - eccsq;
        let rteosq = omeosq.sqrt();
        let cosio = inclo.cos();
        let cosio2 = cosio * cosio;
        let ak = (xke / no_kozai).powf(x2o3);
        let d1 = 0.75 * J2 * (3.0 * cosio2 - 1.0) / (rteosq * omeosq);
        let mut del = d1 / (ak * ak);
        let adel = ak * (1.0 - del * del - del * (1.0 / 3.0 + 134.0 * del * del / 81.0));
        del = d1 / (adel * adel);
        let no_unkozai = no_kozai / (1.0 + del);
        let ao = (xke / no_unkozai).powf(x2o3);
        let sinio = inclo.sin();
        let po = ao * omeosq;
        let con42 = 1.0 - 5.0 * cosio2;
        let con41 = -con42 - cosio2 - cosio2;
        let posq = po * po;
        let rp = ao * (1.0 - ecco);

        if TWO_PI / no_unkozai >= 225.0 {
            return Err(CatalogError::InvalidInput(
                "该卫星为深空轨道（周期 ≥ 225 分钟），当前仅支持近地轨道预报".into(),
            ));
        }

        // ---- sgp4init 近地部分 ----
        let ss = 78.0 / RE_KM + 1.0;
        let qzms2t = ((120.0 - 78.0) / RE_KM).powi(4);
        let isimp = rp < 220.0 / RE_KM + 1.0;
        let mut sfour = ss;
        let mut qzms24 = qzms2t;
        let perige = (rp - 1.0) * RE_KM;
        if perige < 156.0 {
            sfour = perige - 78.0;
            if perige < 98.0 {
                sfour = 20.0;
            }
            qzms24 = ((120.0 - sfour) / RE_KM).powi(4);
            sfour = sfour / RE_KM + 1.0;
        }
        let pinvsq = 1.0 / posq;
        let tsi = 1.0 / (ao - sfour);
        let eta = ao * ecco * tsi;
        let etasq = eta * eta;
        let eeta = ecco * eta;
        let psisq = (1.0 - etasq).abs();
        let coef = qzms24 * tsi.powi(4);
        let coef1 = coef / psisq.powf(3.5);
        let cc2 = coef1
            * no_unkozai
            * (ao * (1.0 + 1.5 * etasq + eeta * (4.0 + etasq))
                + 0.375 * J2 * tsi / psisq * con41 * (8.0 + 3.0 * etasq * (8.0 + etasq)));
        let cc1 = bstar * cc2;
        let cc3 = if ecco > 1.0e-4 {
            -2.0 * coef * tsi * j3oj2 * no_unkozai * sinio / ecco
        } else {
            0.0
        };
        let x1mth2 = 1.0 - cosio2;
        let cc4 = 2.0
            * no_unkozai
            * coef1
            * ao
            * omeosq
            * (eta * (2.0 + 0.5 * etasq) + ecco * (0.5 + 2.0 * etasq)
                - J2 * tsi / (ao * psisq)
                    * (-3.0 * con41 * (1.0 - 2.0 * eeta + etasq * (1.5 - 0.5 * eeta))
                        + 0.75
                            * x1mth2
                            * (2.0 * etasq - eeta * (1.0 + etasq))
                            * (2.0 * argpo).cos()));
        let cc5 = 2.0 * coef1 * ao * omeosq * (1.0 + 2.75 * (etasq + eeta) + eeta * etasq);
        let cosio4 = cosio2 * cosio2;
        let temp1 = 1.5 * J2 * pinvsq * no_unkozai;
        let temp2 = 0.5 * temp1 * J2 * pinvsq;
        let temp3 = -0.46875 * J4 * pinvsq * pinvsq * no_unkozai;
        let mdot = no_unkozai
            + 0.5 * temp1 * rteosq * con41
            + 0.0625 * temp2 * rteosq * (13.0 - 78.0 * cosio2 + 137.0 * cosio4);
        let argpdot = -0.5 * temp1 * con42
            + 0.0625 * temp2 * (7.0 - 114.0 * cosio2 + 395.0 * cosio4)
            + temp3 * (3.0 - 36.0 * cosio2 + 49.0 * cosio4);
        let xhdot1 = -temp1 * cosio;
        let nodedot = xhdot1
            + (0.5 * temp2 * (4.0 - 19.0 * cosio2) + 2.0 * temp3 * (3.0 - 7.0 * cosio2)) * cosio;
        let omgcof = bstar * cc3 * argpo.cos();
        let xmcof = if ecco > 1.0e-4 {
            -x2o3 * coef * bstar / eeta
        } else {
            0.0
        };
        let nodecf = 3.5 * omeosq * xhdot1 * cc1;
        let t2cof = 1.5 * cc1;
        let xlcof = if (cosio + 1.0).abs() > 1.5e-12 {
            -0.25 * j3oj2 * sinio * (3.0 + 5.0 * cosio) / (1.0 + cosio)
        } else {
            -0.25 * j3oj2 * sinio * (3.0 + 5.0 * cosio) / 1.5e-12
        };
        let aycof = -0.5 * j3oj2 * sinio;
        let delmo = (1.0 + eta * mo.cos()).powi(3);
        let sinmao = mo.sin();
        let x7thm1 = 7.0 * cosio2 - 1.0;

        let (mut d2, mut d3, mut d4, mut t3cof, mut t4cof, mut t5cof) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        if !isimp {
            let cc1sq = cc1 * cc1;
            d2 = 4.0 * ao * tsi * cc1sq;
            let temp = d2 * tsi * cc1 / 3.0;
            d3 = (17.0 * ao + sfour) * temp;
            d4 = 0.5 * temp * ao * tsi * (221.0 * ao + 31.0 * sfour) * cc1;
            t3cof = d2 + 2.0 * cc1sq;
            t4cof = 0.25 * (3.0 * d3 + cc1 * (12.0 * d2 + 10.0 * cc1sq));
            t5cof = 0.2
                * (3.0 * d4 + 12.0 * cc1 * d3 + 6.0 * d2 * d2 + 15.0 * cc1sq * (2.0 * d2 + cc1sq));
        }

        Ok(Self {
            tle,
            isimp,
            ecco,
            inclo,
            nodeo,
            argpo,
            mo,
            bstar,
            no_unkozai,
            con41,
            x1mth2,
            x7thm1,
            cc1,
            cc4,
            cc5,
            d2,
            d3,
            d4,
            delmo,
            eta,
            argpdot,
            omgcof,
            sinmao,
            t2cof,
            t3cof,
            t4cof,
            t5cof,
            xlcof,
            aycof,
            xmcof,
            nodecf,
            mdot,
            nodedot,
        })
    }

    /// 以历元起算的分钟数预报 TEME 状态
    pub fn propagate_minutes(&self, tsince: f64) -> Result<TemeState, CatalogError> {
        let xke = xke();
        let x2o3 = 2.0 / 3.0;
        let vkmpersec = RE_KM * xke / 60.0;
        let t = tsince;

        let xmdf = self.mo + self.mdot * t;
        let argpdf = self.argpo + self.argpdot * t;
        let nodedf = self.nodeo + self.nodedot * t;
        let mut argpm = argpdf;
        let mut mm = xmdf;
        let t2 = t * t;
        let mut nodem = nodedf + self.nodecf * t2;
        let mut tempa = 1.0 - self.cc1 * t;
        let mut tempe = self.bstar * self.cc4 * t;
        let mut templ = self.t2cof * t2;

        if !self.isimp {
            let delomg = self.omgcof * t;
            let delmtemp = 1.0 + self.eta * xmdf.cos();
            let delm = self.xmcof * (delmtemp.powi(3) - self.delmo);
            let temp = delomg + delm;
            mm = xmdf + temp;
            argpm = argpdf - temp;
            let t3 = t2 * t;
            let t4 = t3 * t;
            tempa = tempa - self.d2 * t2 - self.d3 * t3 - self.d4 * t4;
            tempe += self.bstar * self.cc5 * (mm.sin() - self.sinmao);
            templ += self.t3cof * t3 + t4 * (self.t4cof + t * self.t5cof);
        }

        let mut nm = self.no_unkozai;
        let mut em = self.ecco;
        let inclm = self.inclo;
        if nm <= 0.0 {
            return Err(CatalogError::Internal("SGP4 平均运动非正".into()));
        }
        let am = (xke / nm).powf(x2o3) * tempa * tempa;
        nm = xke / am.powf(1.5);
        em -= tempe;
        if !(-0.001..1.0).contains(&em) {
            return Err(CatalogError::Internal(
                "SGP4 偏心率发散（根数可能已过期）".into(),
            ));
        }
        if em < 1.0e-6 {
            em = 1.0e-6;
        }
        mm += self.no_unkozai * templ;
        let mut xlm = mm + argpm + nodem;
        nodem %= TWO_PI;
        argpm %= TWO_PI;
        xlm %= TWO_PI;
        mm = (xlm - argpm - nodem) % TWO_PI;

        let sinip = inclm.sin();
        let cosip = inclm.cos();
        let ep = em;
        let xincp = inclm;
        let argpp = argpm;
        let nodep = nodem;
        let mp = mm;

        // 长周期项
        let axnl = ep * argpp.cos();
        let mut temp = 1.0 / (am * (1.0 - ep * ep));
        let aynl = ep * argpp.sin() + temp * self.aycof;
        let xl = mp + argpp + nodep + temp * self.xlcof * axnl;

        // 开普勒方程
        let u = (xl - nodep) % TWO_PI;
        let mut eo1 = u;
        let mut tem5: f64 = 9999.9;
        let mut ktr = 1;
        let (mut sineo1, mut coseo1) = (0.0, 0.0);
        while tem5.abs() >= 1.0e-12 && ktr <= 10 {
            sineo1 = eo1.sin();
            coseo1 = eo1.cos();
            tem5 = 1.0 - coseo1 * axnl - sineo1 * aynl;
            tem5 = (u - aynl * coseo1 + axnl * sineo1 - eo1) / tem5;
            if tem5.abs() >= 0.95 {
                tem5 = if tem5 > 0.0 { 0.95 } else { -0.95 };
            }
            eo1 += tem5;
            ktr += 1;
        }

        // 短周期项
        let ecose = axnl * coseo1 + aynl * sineo1;
        let esine = axnl * sineo1 - aynl * coseo1;
        let el2 = axnl * axnl + aynl * aynl;
        let pl = am * (1.0 - el2);
        if pl < 0.0 {
            return Err(CatalogError::Internal("SGP4 半通径为负".into()));
        }
        let rl = am * (1.0 - ecose);
        let rdotl = am.sqrt() * esine / rl;
        let rvdotl = pl.sqrt() / rl;
        let betal = (1.0 - el2).sqrt();
        temp = esine / (1.0 + betal);
        let sinu = am / rl * (sineo1 - aynl - axnl * temp);
        let cosu = am / rl * (coseo1 - axnl + aynl * temp);
        let mut su = sinu.atan2(cosu);
        let sin2u = (cosu + cosu) * sinu;
        let cos2u = 1.0 - 2.0 * sinu * sinu;
        temp = 1.0 / pl;
        let temp1 = 0.5 * J2 * temp;
        let temp2 = temp1 * temp;

        let mrt = rl * (1.0 - 1.5 * temp2 * betal * self.con41) + 0.5 * temp1 * self.x1mth2 * cos2u;
        su -= 0.25 * temp2 * self.x7thm1 * sin2u;
        let xnode = nodep + 1.5 * temp2 * cosip * sin2u;
        let xinc = xincp + 1.5 * temp2 * cosip * sinip * cos2u;
        let mvt = rdotl - nm * temp1 * self.x1mth2 * sin2u / xke;
        let rvdot = rvdotl + nm * temp1 * (self.x1mth2 * cos2u + 1.5 * self.con41) / xke;

        let (sinsu, cossu) = su.sin_cos();
        let (snod, cnod) = xnode.sin_cos();
        let (sini, cosi) = xinc.sin_cos();
        let xmx = -snod * cosi;
        let xmy = cnod * cosi;
        let ux = xmx * sinsu + cnod * cossu;
        let uy = xmy * sinsu + snod * cossu;
        let uz = sini * sinsu;
        let vx = xmx * cossu - cnod * sinsu;
        let vy = xmy * cossu - snod * sinsu;
        let vz = sini * cossu;

        if mrt < 1.0 {
            return Err(CatalogError::Internal(
                "SGP4 预报显示卫星已再入大气层".into(),
            ));
        }

        Ok(TemeState {
            r_km: [mrt * ux * RE_KM, mrt * uy * RE_KM, mrt * uz * RE_KM],
            v_km_s: [
                (mvt * ux + rvdot * vx) * vkmpersec,
                (mvt * uy + rvdot * vy) * vkmpersec,
                (mvt * uz + rvdot * vz) * vkmpersec,
            ],
        })
    }

    /// 预报指定 UTC 时刻（Unix 毫秒）的星下点（WGS84 `[lon, lat]` + 椭球高）
    pub fn sub_satellite_point(&self, unix_ms: i64) -> Result<SubSatellitePoint, CatalogError> {
        let jd = unix_ms_to_jd(unix_ms);
        let tsince = (jd - self.tle.epoch_jd) * MINUTES_PER_DAY;
        let st = self.propagate_minutes(tsince)?;
        let (lon_deg, lat_deg, alt_km) = teme_to_geodetic(&st.r_km, jd);
        let v = st.v_km_s;
        Ok(SubSatellitePoint {
            lon_deg,
            lat_deg,
            alt_km,
            speed_km_s: (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
        })
    }
}

/// TEME → ECEF（GMST 旋转，忽略极移）→ WGS84 大地坐标，返回 (lon°, lat°, 高 km)，经度规范到 [-180, 180)
pub fn teme_to_geodetic(r_teme: &[f64; 3], jd_utc: f64) -> (f64, f64, f64) {
    let theta = gmst_rad(jd_utc);
    let (s, c) = theta.sin_cos();
    let x = c * r_teme[0] + s * r_teme[1];
    let y = -s * r_teme[0] + c * r_teme[1];
    let z = r_teme[2];

    let e2 = WGS84_F * (2.0 - WGS84_F);
    let p = (x * x + y * y).sqrt();
    let lon = y.atan2(x);
    let mut lat = z.atan2(p * (1.0 - e2));
    let mut alt = 0.0;
    for _ in 0..6 {
        let sin_lat = lat.sin();
        let n = WGS84_A_KM / (1.0 - e2 * sin_lat * sin_lat).sqrt();
        alt = p / lat.cos() - n;
        lat = z.atan2(p * (1.0 - e2 * n / (n + alt)));
    }
    let mut lon_deg = lon / DEG2RAD;
    if lon_deg >= 180.0 {
        lon_deg -= 360.0;
    } else if lon_deg < -180.0 {
        lon_deg += 360.0;
    }
    (lon_deg, lat / DEG2RAD, alt)
}

/// 将星下点序列按反子午线（±180°）切分为多段折线，避免出现横跨全球的错误连线
pub fn split_track_at_antimeridian(points: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let mut segments: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut cur: Vec<[f64; 2]> = Vec::new();
    for &pt in points {
        if let Some(&prev) = cur.last() {
            let dlon = pt[0] - prev[0];
            if dlon.abs() > 180.0 {
                // 线性插值求与 ±180° 的交点纬度
                let (edge_prev, edge_next, shifted) = if dlon < 0.0 {
                    (180.0, -180.0, pt[0] + 360.0)
                } else {
                    (-180.0, 180.0, pt[0] - 360.0)
                };
                let span = shifted - prev[0];
                let frac = if span.abs() < 1e-12 {
                    0.0
                } else {
                    (edge_prev - prev[0]) / span
                };
                let lat_cross = prev[1] + (pt[1] - prev[1]) * frac.clamp(0.0, 1.0);
                cur.push([edge_prev, lat_cross]);
                if cur.len() >= 2 {
                    segments.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                cur.push([edge_next, lat_cross]);
            }
        }
        cur.push(pt);
    }
    if cur.len() >= 2 {
        segments.push(cur);
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    // Vallado SGP4 验证用例 00005（近地、e=0.186，覆盖完整非简化分支）
    const L1: &str = "1 00005U 58002B   00179.78495062  .00000023  00000-0  28098-4 0  4753";
    const L2: &str = "2 00005  34.2682 348.7242 1859667 331.7664  19.3264 10.82419157413667";

    fn assert_close(a: [f64; 3], b: [f64; 3], tol: f64) {
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < tol, "分量 {i}: {} vs {}", a[i], b[i]);
        }
    }

    #[test]
    fn matches_vallado_reference_vectors() {
        let tle = parse_tle(L1, L2).unwrap();
        assert_eq!(tle.norad_id, 5);
        let prop = Sgp4Propagator::new(tle).unwrap();

        let s0 = prop.propagate_minutes(0.0).unwrap();
        assert_close(
            s0.r_km,
            [7_022.465_292_66, -1_400.082_967_55, 0.039_951_55],
            1e-3,
        );
        assert_close(
            s0.v_km_s,
            [1.893_841_015, 6.405_893_759, 4.534_807_250],
            1e-6,
        );

        let s360 = prop.propagate_minutes(360.0).unwrap();
        assert_close(
            s360.r_km,
            [-7_154.031_202_02, -3_783.176_825_04, -3_536.194_122_94],
            1e-3,
        );
        assert_close(
            s360.v_km_s,
            [4.741_887_409, -4.151_817_765, -2.093_935_425],
            1e-6,
        );
    }

    #[test]
    fn sentinel2a_sub_satellite_point_is_plausible() {
        let l1 = "1 40697U 15028A   26349.96275249  .00000010  00000+0  20349-4 0  9992";
        let l2 = "2 40697  98.5633  62.1434 0001222  90.9053 269.2270 14.30824601599724";
        let tle = parse_tle(l1, l2).unwrap();
        let epoch_ms = tle.epoch_unix_ms();
        let prop = Sgp4Propagator::new(tle).unwrap();
        for k in 0..20 {
            let p = prop.sub_satellite_point(epoch_ms + k * 300_000).unwrap();
            assert!((780.0..820.0).contains(&p.alt_km), "高度 {}", p.alt_km);
            assert!(p.lat_deg.abs() <= 82.0);
            assert!((-180.0..180.0).contains(&p.lon_deg));
            assert!((7.3..7.6).contains(&p.speed_km_s));
        }
    }

    #[test]
    fn rejects_bad_checksum_and_splits_antimeridian() {
        let bad = L1.replace("4753", "4754");
        assert!(parse_tle(&bad, L2).is_err());

        let segs = split_track_at_antimeridian(&[
            [178.0, 10.0],
            [179.5, 11.0],
            [-179.0, 12.0],
            [-177.0, 13.0],
        ]);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].last().unwrap()[0], 180.0);
        assert_eq!(segs[1][0][0], -180.0);
        assert!(
            segs.iter()
                .all(|s| s.windows(2).all(|w| (w[1][0] - w[0][0]).abs() <= 180.0))
        );
    }
}
