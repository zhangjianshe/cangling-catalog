-- 为已同步入库且挂载了远端缩略图/预览图资产的外部目录记录回填 has_quicklook = TRUE，支撑列表与地图直接展示快视图
UPDATE cc_imagery_items i
SET has_quicklook = TRUE,
    updated_at = NOW()
WHERE i.has_quicklook = FALSE
  AND EXISTS (
      SELECT 1
      FROM cc_imagery_assets a
      WHERE a.item_id = i.id
        AND a.asset_key IN ('quicklook', 'remote_thumbnail', 'remote_rendered_preview', 'thumbnail', 'rendered_preview')
        AND a.href NOT LIKE '%/demo_thumb.jpg'
  );
