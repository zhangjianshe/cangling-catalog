-- 0027_sample_project_members.sql
-- 样本工程独立作业人员与三点权限表（cc_sample_project_members）
-- 权限编码采用 3 位 '0'/'1' 字符串：
--   第 1 位 (bit 0)：编辑（绘制/修改样本、点选加格、打卡完成责任格）
--   第 2 位 (bit 1)：审核（批量添加责任格、分配责任格、质检审核通过/退回、维护类别）
--   第 3 位 (bit 2)：导出（导出样本矢量 GeoJSON 与原生深度学习训练包 ZIP）

CREATE TABLE IF NOT EXISTS cc_sample_project_members (
    project_id          UUID NOT NULL
                        CONSTRAINT cc_sample_proj_members_proj_fk
                        REFERENCES cc_sample_projects(project_id) ON DELETE CASCADE,
    username            VARCHAR(64) NOT NULL
                        CONSTRAINT cc_sample_proj_members_user_fk
                        REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    permission          VARCHAR(16) NOT NULL DEFAULT '100'
                        CONSTRAINT cc_sample_proj_members_perm_chk
                        CHECK (permission ~ '^[01]{3}$'),
    added_by            VARCHAR(64) NOT NULL DEFAULT 'admin',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT cc_sample_project_members_pkey PRIMARY KEY (project_id, username)
);

CREATE INDEX IF NOT EXISTS idx_cc_sample_proj_members_user
    ON cc_sample_project_members (username);
