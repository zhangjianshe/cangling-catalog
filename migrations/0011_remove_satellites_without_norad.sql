-- 0011_remove_satellites_without_norad.sql
-- 删除无法核实 NORAD 编号、不能做轨道预报的卫星字典条目（PlanetScope 星群统称 PSSCENE、已再入的 SV1-01、编号无法核实的 CAPELLA-10）。
-- 仅删除卫星字典行；cc_imagery_items 中引用这些 satellite_id 的历史影像不受影响，仍可正常检索。

DELETE FROM cc_satellites
WHERE norad_id IS NULL
  AND satellite_id IN ('PSSCENE', 'SV1-01', 'CAPELLA-10');
