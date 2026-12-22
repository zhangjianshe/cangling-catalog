-- 0014: 数据集协作者权限（可读/可写）与数据集级 AccessToken（可读/可写）表
-- 设计说明见 design/02-metadata-schema-and-storage.md §3.13 及 design/talks.md #080

CREATE TABLE IF NOT EXISTS cc_dataset_collaborators (
    dataset_id  UUID        NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    username    VARCHAR(64) NOT NULL REFERENCES cc_admin_users(username) ON DELETE CASCADE,
    permission  VARCHAR(16) NOT NULL CHECK (permission IN ('read', 'write')),
    added_by    VARCHAR(64),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (dataset_id, username)
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_collaborators_user
    ON cc_dataset_collaborators (username, permission);

CREATE TABLE IF NOT EXISTS cc_dataset_access_tokens (
    token_id     UUID        PRIMARY KEY DEFAULT gen_random_uuid(),
    dataset_id   UUID        NOT NULL REFERENCES cc_model_datasets(dataset_id) ON DELETE CASCADE,
    name         VARCHAR(64) NOT NULL,
    token_prefix VARCHAR(24) NOT NULL,
    token_hash   VARCHAR(64) NOT NULL UNIQUE,
    permission   VARCHAR(16) NOT NULL CHECK (permission IN ('read', 'write')),
    expires_at   TIMESTAMPTZ,
    last_used_at TIMESTAMPTZ,
    created_by   VARCHAR(64) NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cc_dataset_access_tokens_dataset
    ON cc_dataset_access_tokens (dataset_id, created_at DESC);
