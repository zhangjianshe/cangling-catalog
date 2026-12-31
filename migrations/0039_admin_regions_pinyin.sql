-- 0039_admin_regions_pinyin.sql
-- 为 PostGIS 行政区划表 cc_admin_regions 固化中文拼音首字母缩写与全拼检索列及索引
-- 严格遵守 AGENTS.md 命名规范（cc_ / idx_cc_）

ALTER TABLE cc_admin_regions
    ADD COLUMN IF NOT EXISTS pinyin_initials       VARCHAR(160) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS pinyin_short_initials VARCHAR(160) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS pinyin_full           VARCHAR(320) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS display_pinyin        TEXT NOT NULL DEFAULT '';

CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_py_init
    ON cc_admin_regions (pinyin_initials text_pattern_ops)
    WHERE pinyin_initials <> '';

CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_py_short_init
    ON cc_admin_regions (pinyin_short_initials text_pattern_ops)
    WHERE pinyin_short_initials <> '';

CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_py_full
    ON cc_admin_regions (pinyin_full text_pattern_ops)
    WHERE pinyin_full <> '';

CREATE INDEX IF NOT EXISTS idx_cc_admin_regions_disp_py_trgm
    ON cc_admin_regions USING GIN (display_pinyin gin_trgm_ops);
