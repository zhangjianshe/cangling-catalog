-- 0040_sample_project_manager_permission.sql
-- 扩展样本工程作业人员权限表 cc_sample_project_members 为 4 位 '0'/'1' 字符串：
--   第 1 位 (bit 0)：编辑（标绘/修改/导入图斑、打卡完成本人责任格）
--   第 2 位 (bit 1)：审核（质检审核通过/退回责任格、跨人修图）
--   第 3 位 (bit 2)：导出（导出样本矢量 GeoJSON 与生成/下载样本集）
--   第 4 位 (bit 3)：负责人（管理人员与权限、编辑样本工程配置、创建/分配/删除责任格、维护样本类别、锁定版本）

ALTER TABLE cc_sample_project_members
    DROP CONSTRAINT IF EXISTS cc_sample_proj_members_perm_chk;

UPDATE cc_sample_project_members
SET permission = permission || '0'
WHERE permission ~ '^[01]{3}$';

ALTER TABLE cc_sample_project_members
    ALTER COLUMN permission SET DEFAULT '1000',
    ADD CONSTRAINT cc_sample_proj_members_perm_chk
        CHECK (permission ~ '^[01]{3,4}$');
