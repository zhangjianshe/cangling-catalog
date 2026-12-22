-- 0002_seed_constellations_and_satellites.sql
-- 全球主流商业与开源遥感星座及主力卫星字典初始化（幂等执行）

INSERT INTO cc_constellations (code, name, operator, is_commercial, description)
VALUES
    ('JILIN-1',    '吉林一号星座',         '长光卫星 (CGSTL)',        TRUE,  '国内亚米级商业光学/高光谱/夜光/视频遥感星座'),
    ('SUPERVIEW',  '高景系列星座',         '中国四维 (China Siwei)',   TRUE,  '四维商业亚米级高分辨率光学与雷达遥感星座'),
    ('BEIJING',    '北京系列星座',         '二十一世纪空间技术',       TRUE,  '北京二号/三号高分辨率敏捷商业光学卫星'),
    ('GAOFEN',     '高分专项系列',         'CNSA / 中国资源卫星中心',  FALSE, '国家高分辨率对地观测系统光学与 SAR 系列卫星'),
    ('PIESAT',     '宏图一号 SAR 星座',    '航天宏图',                TRUE,  '商业分布式干涉 X 波段 SAR 雷达星座'),
    ('WORLDVIEW',  'WorldView / GeoEye',  'Maxar Technologies',      TRUE,  '国际 0.3m-0.5m 顶级超高分辨率商业光学星座'),
    ('PLEIADES',   'Pleiades / Neo',      'Airbus Defence and Space',TRUE,  '国际 0.3m-0.5m 敏捷高分辨率商业光学星座'),
    ('PLANET',     'PlanetScope / SkySat','Planet Labs',             TRUE,  '全球高频日度覆盖多光谱与亚米级光学星座'),
    ('CAPELLA',    'Capella X-SAR',       'Capella Space',           TRUE,  '商业亚米级聚束模式高分辨率 X 波段 SAR 星座'),
    ('ICEYE',      'ICEYE X-SAR',         'ICEYE',                   TRUE,  '全球大型商业小型化 X 波段 SAR 雷达星座'),
    ('SENTINEL-1', 'Sentinel-1 SAR',      'ESA (Copernicus)',        FALSE, '欧洲哥白尼计划免费开源 C 波段双极化 SAR 卫星'),
    ('SENTINEL-2', 'Sentinel-2 MSI',      'ESA (Copernicus)',        FALSE, '欧洲哥白尼计划免费开源 10m 多光谱宽幅光学卫星'),
    ('LANDSAT',    'Landsat 8/9',         'USGS / NASA',             FALSE, '全球长时序免费开源 15m/30m 陆地观测光学与热红外卫星')
ON CONFLICT (code) DO UPDATE SET
    name = EXCLUDED.name,
    operator = EXCLUDED.operator,
    is_commercial = EXCLUDED.is_commercial,
    description = EXCLUDED.description;

INSERT INTO cc_satellites (satellite_id, constellation, norad_id, sensor_type, native_gsd_m, swath_width_km, bands_spec, launch_date, status)
VALUES
    ('JL1GF02A',   'JILIN-1',    44779, 'OPTICAL', 0.750, 40.00, '[{"name":"PAN","gsd":0.75},{"name":"B","gsd":3.0},{"name":"G","gsd":3.0},{"name":"R","gsd":3.0},{"name":"NIR","gsd":3.0}]'::jsonb, '2019-11-13', 'ACTIVE'),
    ('JL1KF01A',   'JILIN-1',    45044, 'OPTICAL', 0.500, 150.00,'[{"name":"PAN","gsd":0.50},{"name":"B","gsd":2.0},{"name":"G","gsd":2.0},{"name":"R","gsd":2.0},{"name":"NIR","gsd":2.0}]'::jsonb, '2020-01-15', 'ACTIVE'),
    ('SV1-01',     'SUPERVIEW',  41907, 'OPTICAL', 0.500, 12.00, '[{"name":"PAN","gsd":0.50},{"name":"B","gsd":2.0},{"name":"G","gsd":2.0},{"name":"R","gsd":2.0},{"name":"NIR","gsd":2.0}]'::jsonb, '2016-12-28', 'ACTIVE'),
    ('SVNEO-1',    'SUPERVIEW',  52350, 'OPTICAL', 0.300, 15.00, '[{"name":"PAN","gsd":0.30},{"name":"MS","gsd":1.20}]'::jsonb, '2022-04-29', 'ACTIVE'),
    ('BJ3N',       'BEIJING',    53602, 'OPTICAL', 0.300, 14.50, '[{"name":"PAN","gsd":0.30},{"name":"MS","gsd":1.20}]'::jsonb, '2022-08-24', 'ACTIVE'),
    ('GF02',       'GAOFEN',     40118, 'OPTICAL', 0.800, 45.00, '[{"name":"PAN","gsd":0.80},{"name":"B","gsd":3.2},{"name":"G","gsd":3.2},{"name":"R","gsd":3.2},{"name":"NIR","gsd":3.2}]'::jsonb, '2014-08-19', 'ACTIVE'),
    ('GF03',       'GAOFEN',     41727, 'SAR',     1.000, 10.00, '[{"band":"C","polarizations":["HH","HV","VH","VV"]}]'::jsonb, '2016-08-09', 'ACTIVE'),
    ('PIESAT-1A',  'PIESAT',     56113, 'SAR',     0.500, 10.00, '[{"band":"X","polarizations":["HH","VV"]}]'::jsonb, '2023-03-30', 'ACTIVE'),
    ('WV03',       'WORLDVIEW',  40115, 'OPTICAL', 0.310, 13.10, '[{"name":"PAN","gsd":0.31},{"name":"VNIR-8","gsd":1.24},{"name":"SWIR-8","gsd":3.70}]'::jsonb, '2014-08-13', 'ACTIVE'),
    ('WV02',       'WORLDVIEW',  35946, 'OPTICAL', 0.460, 16.40, '[{"name":"PAN","gsd":0.46},{"name":"VNIR-8","gsd":1.84}]'::jsonb, '2009-10-08', 'ACTIVE'),
    ('PHR1A',      'PLEIADES',   38012, 'OPTICAL', 0.500, 20.00, '[{"name":"PAN","gsd":0.50},{"name":"B","gsd":2.0},{"name":"G","gsd":2.0},{"name":"R","gsd":2.0},{"name":"NIR","gsd":2.0}]'::jsonb, '2011-12-17', 'ACTIVE'),
    ('PNEO3',      'PLEIADES',   48268, 'OPTICAL', 0.300, 14.00, '[{"name":"PAN","gsd":0.30},{"name":"MS-6","gsd":1.20}]'::jsonb, '2021-04-29', 'ACTIVE'),
    ('PSSCENE',    'PLANET',     NULL,  'OPTICAL', 3.000, 32.50, '[{"name":"8-Band SuperDove","gsd":3.0}]'::jsonb, '2020-01-01', 'ACTIVE'),
    ('CAPELLA-10', 'CAPELLA',    56000, 'SAR',     0.500, 5.00,  '[{"band":"X","polarizations":["HH","VV"]}]'::jsonb, '2023-03-16', 'ACTIVE'),
    ('ICEYE-X2',   'ICEYE',      43800, 'SAR',     1.000, 5.00,  '[{"band":"X","polarizations":["VV"]}]'::jsonb, '2018-12-03', 'ACTIVE'),
    ('S1A',        'SENTINEL-1', 39634, 'SAR',     5.000, 250.00,'[{"band":"C","polarizations":["VV","VH","HH","HV"]}]'::jsonb, '2014-04-03', 'ACTIVE'),
    ('S2A',        'SENTINEL-2', 40697, 'OPTICAL', 10.000,290.00,'[{"name":"B02","gsd":10.0},{"name":"B03","gsd":10.0},{"name":"B04","gsd":10.0},{"name":"B08","gsd":10.0}]'::jsonb, '2015-06-23', 'ACTIVE'),
    ('S2B',        'SENTINEL-2', 42063, 'OPTICAL', 10.000,290.00,'[{"name":"B02","gsd":10.0},{"name":"B03","gsd":10.0},{"name":"B04","gsd":10.0},{"name":"B08","gsd":10.0}]'::jsonb, '2017-03-07', 'ACTIVE'),
    ('LC08',       'LANDSAT',    39084, 'OPTICAL', 15.000,185.00,'[{"name":"PAN","gsd":15.0},{"name":"OLI-MS","gsd":30.0},{"name":"TIRS","gsd":100.0}]'::jsonb, '2013-02-11', 'ACTIVE'),
    ('LC09',       'LANDSAT',    49260, 'OPTICAL', 15.000,185.00,'[{"name":"PAN","gsd":15.0},{"name":"OLI2-MS","gsd":30.0},{"name":"TIRS2","gsd":100.0}]'::jsonb, '2021-09-27', 'ACTIVE')
ON CONFLICT (satellite_id) DO UPDATE SET
    constellation = EXCLUDED.constellation,
    sensor_type = EXCLUDED.sensor_type,
    native_gsd_m = EXCLUDED.native_gsd_m,
    swath_width_km = EXCLUDED.swath_width_km,
    bands_spec = EXCLUDED.bands_spec,
    status = EXCLUDED.status;
