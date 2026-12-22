-- 0010_satellite_orbit_tle.sql
-- 卫星两行根数（TLE）缓存列：支撑「卫星与接口」页的实时轨道位置与星下点轨迹预报（SGP4）
-- 同时校正历史种子中错误的 NORAD 编号（经 CelesTrak 名称检索核对），并补充 Sentinel-2C。

ALTER TABLE cc_satellites
    ADD COLUMN IF NOT EXISTS tle_name       VARCHAR(64),
    ADD COLUMN IF NOT EXISTS tle_line1      VARCHAR(80),
    ADD COLUMN IF NOT EXISTS tle_line2      VARCHAR(80),
    ADD COLUMN IF NOT EXISTS tle_epoch      TIMESTAMPTZ,   -- 根数历元 (UTC)
    ADD COLUMN IF NOT EXISTS tle_source     VARCHAR(32),   -- CELESTRAK / TLE_API / MANUAL
    ADD COLUMN IF NOT EXISTS tle_fetched_at TIMESTAMPTZ;   -- 最近获取时间 (UTC)

-- NORAD 编号校正
UPDATE cc_satellites SET norad_id = 45016 WHERE satellite_id = 'JL1KF01A';   -- JILIN-1 KUANFU 01
UPDATE cc_satellites SET norad_id = 52320 WHERE satellite_id = 'SVNEO-1';    -- SUPERVIEW NEO-1 01
UPDATE cc_satellites SET norad_id = 53587 WHERE satellite_id = 'BJ3N';       -- BEIJING-3B
UPDATE cc_satellites SET norad_id = 56153 WHERE satellite_id = 'PIESAT-1A';  -- PIESAT-1 A
UPDATE cc_satellites SET norad_id = 44777 WHERE satellite_id = 'JL1GF02A';   -- JILIN-1 GAOFEN 2A
-- SuperView-1 01 已再入大气层、Capella-10 编号无法核实：清空编号，避免误用其它卫星根数
UPDATE cc_satellites SET norad_id = NULL, status = 'DECAYED' WHERE satellite_id = 'SV1-01';
UPDATE cc_satellites SET norad_id = NULL WHERE satellite_id = 'CAPELLA-10';

INSERT INTO cc_satellites (satellite_id, constellation, norad_id, sensor_type, native_gsd_m, swath_width_km, bands_spec, launch_date, status)
VALUES
    ('S2C', 'SENTINEL-2', 60989, 'OPTICAL', 10.000, 290.00,
     '[{"name":"B02","gsd":10.0},{"name":"B03","gsd":10.0},{"name":"B04","gsd":10.0},{"name":"B08","gsd":10.0}]'::jsonb,
     '2024-09-05', 'ACTIVE')
ON CONFLICT (satellite_id) DO UPDATE SET norad_id = EXCLUDED.norad_id;
