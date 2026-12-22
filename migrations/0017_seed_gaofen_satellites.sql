-- 0017_seed_gaofen_satellites.sql
-- 补全高分系列主力光学卫星标准代号（GF1 / GF2 / GF6 / GF7，均附带真实 NORAD 轨道编号以兼容三维实时轨道展示）

INSERT INTO cc_constellations (code, name, operator, is_commercial, description)
VALUES (
    'GAOFEN',
    '高分专项系列',
    'CNSA / 中国资源卫星应用中心',
    FALSE,
    '国家高分辨率对地观测系统光学与 SAR 系列卫星'
)
ON CONFLICT (code) DO NOTHING;

INSERT INTO cc_satellites (satellite_id, constellation, norad_id, sensor_type, native_gsd_m, swath_width_km, bands_spec, launch_date, status)
VALUES
    ('GF1', 'GAOFEN', 39150, 'OPTICAL', 2.000, 60.00, '[{"name":"PAN","gsd":2.0},{"name":"B","gsd":8.0},{"name":"G","gsd":8.0},{"name":"R","gsd":8.0},{"name":"NIR","gsd":8.0},{"name":"WFV","gsd":16.0}]'::jsonb, '2013-04-26', 'ACTIVE'),
    ('GF2', 'GAOFEN', 40118, 'OPTICAL', 0.800, 45.00, '[{"name":"PAN","gsd":0.8},{"name":"B","gsd":3.2},{"name":"G","gsd":3.2},{"name":"R","gsd":3.2},{"name":"NIR","gsd":3.2}]'::jsonb, '2014-08-19', 'ACTIVE'),
    ('GF6', 'GAOFEN', 43484, 'OPTICAL', 2.000, 90.00, '[{"name":"PAN","gsd":2.0},{"name":"B","gsd":8.0},{"name":"G","gsd":8.0},{"name":"R","gsd":8.0},{"name":"NIR","gsd":8.0},{"name":"WFV-8Band","gsd":16.0}]'::jsonb, '2018-06-02', 'ACTIVE'),
    ('GF7', 'GAOFEN', 44703, 'OPTICAL', 0.650, 20.00, '[{"name":"BWD-PAN","gsd":0.65},{"name":"FWD-PAN","gsd":0.80},{"name":"MUX-4Band","gsd":2.60}]'::jsonb, '2019-11-03', 'ACTIVE')
ON CONFLICT (satellite_id) DO UPDATE SET
    constellation = EXCLUDED.constellation,
    norad_id = EXCLUDED.norad_id,
    sensor_type = EXCLUDED.sensor_type,
    native_gsd_m = EXCLUDED.native_gsd_m,
    swath_width_km = EXCLUDED.swath_width_km,
    bands_spec = EXCLUDED.bands_spec,
    status = EXCLUDED.status;
