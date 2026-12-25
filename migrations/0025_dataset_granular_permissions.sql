-- 0025: 数据集协作者与数据集级 AccessToken 升级 5 位 0/1 权限位字符串（如 "10000"、"01001"）
-- 5 位从左到右依次对应：[0]只读、[1]影像编辑、[2]样本编辑、[3]样本审核、[4]样本导出
-- 设计说明见 design/02-metadata-schema-and-storage.md §3.20 与 design/talks.md #154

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
    WHEN permission ~ '^[01]{5}$' AND permission <> '00000' THEN permission
    WHEN permission = 'write' THEN '01111'
    WHEN permission = 'read' OR permission = '00000' THEN '10000'
    WHEN position(',' in permission) > 0 THEN
        (CASE WHEN position('imagery_edit' in permission) = 0
               AND position('sample_edit' in permission) = 0
               AND position('sample_review' in permission) = 0
               AND position('sample_export' in permission) = 0 THEN '1' ELSE '0' END)
        || (CASE WHEN position('imagery_edit' in permission) > 0 THEN '1' ELSE '0' END)
        || (CASE WHEN position('sample_edit' in permission) > 0 THEN '1' ELSE '0' END)
        || (CASE WHEN position('sample_review' in permission) > 0 THEN '1' ELSE '0' END)
        || (CASE WHEN position('sample_export' in permission) > 0 THEN '1' ELSE '0' END)
    ELSE '10000'
END;

UPDATE cc_dataset_access_tokens
SET permission = CASE
    WHEN permission ~ '^[01]{5}$' AND permission <> '00000' THEN permission
    WHEN permission = 'write' THEN '01111'
    WHEN permission = 'read' OR permission = '00000' THEN '10000'
    WHEN position(',' in permission) > 0 THEN
        (CASE WHEN position('imagery_edit' in permission) = 0
               AND position('sample_edit' in permission) = 0
               AND position('sample_review' in permission) = 0
               AND position('sample_export' in permission) = 0 THEN '1' ELSE '0' END)
        || (CASE WHEN position('imagery_edit' in permission) > 0 THEN '1' ELSE '0' END)
        || (CASE WHEN position('sample_edit' in permission) > 0 THEN '1' ELSE '0' END)
        || (CASE WHEN position('sample_review' in permission) > 0 THEN '1' ELSE '0' END)
        || (CASE WHEN position('sample_export' in permission) > 0 THEN '1' ELSE '0' END)
    ELSE '10000'
END;

ALTER TABLE cc_dataset_collaborators
    ALTER COLUMN permission TYPE VARCHAR(16);

ALTER TABLE cc_dataset_access_tokens
    ALTER COLUMN permission TYPE VARCHAR(16);

ALTER TABLE cc_dataset_collaborators
    ADD CONSTRAINT cc_dataset_collaborators_permission_chk
    CHECK (permission ~ '^[01]{5}$' AND permission <> '00000');

ALTER TABLE cc_dataset_access_tokens
    ADD CONSTRAINT cc_dataset_access_tokens_permission_chk
    CHECK (permission ~ '^[01]{5}$' AND permission <> '00000');
