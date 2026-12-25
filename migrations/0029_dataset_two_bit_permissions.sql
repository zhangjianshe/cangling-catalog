-- 0029: 样本工程独立解耦后，数据集协作者与数据集级 AccessToken 精简为 2 位 0/1 权限字符串（"10" 只读 / "01" 影像编辑）
-- 样本相关权限（编辑/审核/导出）统一由 cc_sample_project_members 3 位权限（"100".."111"）独立承载
-- 设计说明见 design/02-metadata-schema-and-storage.md §3.20 / §3.10 与 design/talks.md #172

DO $$
DECLARE
    rec RECORD;
BEGIN
    FOR rec IN
        SELECT c.conrelid::regclass::text AS tbl_name, c.conname
        FROM pg_constraint c
        WHERE c.conrelid IN ('cc_dataset_collaborators'::regclass, 'cc_dataset_access_tokens'::regclass)
          AND c.contype = 'c'
          AND pg_get_constraintdef(c.oid) ILIKE '%permission%'
    LOOP
        EXECUTE format('ALTER TABLE %s DROP CONSTRAINT IF EXISTS %I', rec.tbl_name, rec.conname);
    END LOOP;
END $$;

UPDATE cc_dataset_collaborators
SET permission = CASE
    WHEN permission ~ '^[01]{2}$' THEN
        CASE WHEN substr(permission, 2, 1) = '1' THEN '01' ELSE '10' END
    WHEN permission ~ '^[01]{5}$' THEN
        CASE WHEN substr(permission, 2, 1) = '1' THEN '01' ELSE '10' END
    WHEN lower(permission) IN ('write', 'all', 'imagery_edit')
         OR position('imagery_edit' in lower(permission)) > 0 THEN '01'
    ELSE '10'
END;

UPDATE cc_dataset_access_tokens
SET permission = CASE
    WHEN permission ~ '^[01]{2}$' THEN
        CASE WHEN substr(permission, 2, 1) = '1' THEN '01' ELSE '10' END
    WHEN permission ~ '^[01]{5}$' THEN
        CASE WHEN substr(permission, 2, 1) = '1' THEN '01' ELSE '10' END
    WHEN lower(permission) IN ('write', 'all', 'imagery_edit')
         OR position('imagery_edit' in lower(permission)) > 0 THEN '01'
    ELSE '10'
END;

ALTER TABLE cc_dataset_collaborators
    ADD CONSTRAINT cc_dataset_collaborators_permission_chk
    CHECK (permission ~ '^[01]{2}$' AND permission <> '00');

ALTER TABLE cc_dataset_access_tokens
    ADD CONSTRAINT cc_dataset_access_tokens_permission_chk
    CHECK (permission ~ '^[01]{2}$' AND permission <> '00');
