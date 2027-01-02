use catalog_core::{
    AiInferenceJob, AiModelRecord, AiWorkerHeartbeatInput, AiWorkerNode, CatalogError,
    CompleteTrainingRunInput, CreateInferenceProjectInput, CreateSampleSetRecordInput,
    CreateTrainingProjectInput, CreateTrainingRunInput, DatasetLabelClass, InferenceProject,
    RemoteSensingModelArchSpec, SampleSet, SampleSetGrant, TrainingProject, TrainingRun,
    TrainingRunEventInput, UpdateInferenceProjectInput, UpdateTrainingProjectInput,
    UpsertSampleSetGrantInput, builtin_remote_sensing_model_catalog,
    default_hyperparams_for_arch, hyperparams_from_arch_spec, normalize_resource_code,
    normalize_sample_task_type, primary_metric_for_task,
};
use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use sqlx::Row;
use uuid::Uuid;

use crate::CatalogRepository;

fn db_err(ctx: &str, e: impl std::fmt::Display) -> CatalogError {
    CatalogError::Internal(format!("{ctx}: {e}"))
}

fn parse_label_classes_json(val: Value) -> Vec<DatasetLabelClass> {
    serde_json::from_value(val).unwrap_or_default()
}

fn parse_string_vec_json(val: Value) -> Vec<String> {
    serde_json::from_value(val).unwrap_or_default()
}

impl CatalogRepository {
    // =========================================================================
    // 1. 样本集 (cc_sample_sets) 与细粒度引用授权 (cc_sample_set_grants)
    // =========================================================================

    pub async fn next_sample_set_version(&self, code: &str) -> Result<i32, CatalogError> {
        let max_v: Option<i32> =
            sqlx::query_scalar("SELECT MAX(version) FROM cc_sample_sets WHERE code = $1")
                .bind(code)
                .fetch_one(self.pool())
                .await
                .map_err(|e| db_err("查询样本集最大版本号失败", e))?;
        Ok(max_v.unwrap_or(0) + 1)
    }

    pub async fn create_sample_set_record(
        &self,
        input: &CreateSampleSetRecordInput,
    ) -> Result<SampleSet, CatalogError> {
        let code = normalize_resource_code(&input.code, "sampleset")?;
        let task_type = normalize_sample_task_type(&input.task_type);
        let channel_mode = match input.channel_mode.trim().to_ascii_lowercase().as_str() {
            "multiband_16bit" | "16bit" | "geotiff" => "multiband_16bit",
            _ => "rgb_8bit",
        };
        let version = match input.version {
            Some(v) if v >= 1 => v,
            _ => self.next_sample_set_version(&code).await?,
        };
        let band_names_val = serde_json::to_value(&input.band_names).unwrap_or_else(|_| json!([]));
        let classes_val = serde_json::to_value(&input.label_classes).unwrap_or_else(|_| json!([]));

        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO cc_sample_sets (
                code, version, name, description,
                source_project_id, source_project_code, source_project_name,
                task_type, channel_mode, band_count, band_names,
                patch_size, overlap, target_gsd_m, label_classes,
                storage_path, status, progress_pct, is_public, created_by
            ) VALUES (
                $1, $2, $3, $4,
                $5, $6, $7,
                $8, $9, $10, $11,
                $12, $13, $14, $15,
                $16, 'GENERATING', 1.0, $17, $18
            )
            RETURNING sample_set_id
            "#,
        )
        .bind(&code)
        .bind(version)
        .bind(input.name.trim())
        .bind(input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(input.source_project_id)
        .bind(input.source_project_code.as_deref())
        .bind(input.source_project_name.as_deref())
        .bind(task_type)
        .bind(channel_mode)
        .bind(input.band_count.clamp(1, 256))
        .bind(band_names_val)
        .bind(input.patch_size.clamp(64, 4096))
        .bind(input.overlap.clamp(0, 2048))
        .bind(input.target_gsd_m)
        .bind(classes_val)
        .bind(&input.storage_path)
        .bind(input.is_public)
        .bind(&input.created_by)
        .fetch_one(self.pool())
        .await
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("cc_sample_sets_code_ver_uniq") {
                CatalogError::Conflict(format!("样本集编码与版本已存在: {code} v{version}"))
            } else {
                db_err("创建样本集记录失败", e)
            }
        })?;

        self.get_sample_set(&id.to_string(), Some(&input.created_by), true)
            .await?
            .ok_or_else(|| CatalogError::Internal("创建样本集后读取失败".into()))
    }

    pub async fn update_sample_set_progress(
        &self,
        sample_set_id: Uuid,
        progress_pct: f64,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_sample_sets SET progress_pct = $2, updated_at = NOW() WHERE sample_set_id = $1",
        )
        .bind(sample_set_id)
        .bind(progress_pct.clamp(0.0, 99.5))
        .execute(self.pool())
        .await
        .map_err(|e| db_err("更新样本集生成进度失败", e))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn complete_sample_set_record(
        &self,
        sample_set_id: Uuid,
        patch_count: i32,
        total_size_bytes: i64,
        archive_zip_path: Option<&str>,
        manifest_sha256: &str,
        split_counts: &Value,
        class_stats: &Value,
        band_count: i32,
        band_names: &[String],
    ) -> Result<(), CatalogError> {
        let band_names_val = serde_json::to_value(band_names).unwrap_or_else(|_| json!(["R", "G", "B"]));
        sqlx::query(
            r#"
            UPDATE cc_sample_sets
            SET status = 'READY',
                progress_pct = 100.0,
                patch_count = $2,
                total_size_bytes = $3,
                archive_zip_path = $4,
                manifest_sha256 = $5,
                split_counts = $6,
                class_stats = $7,
                band_count = $8,
                band_names = $9,
                error_message = NULL,
                updated_at = NOW()
            WHERE sample_set_id = $1
            "#,
        )
        .bind(sample_set_id)
        .bind(patch_count.max(0))
        .bind(total_size_bytes.max(0))
        .bind(archive_zip_path)
        .bind(manifest_sha256)
        .bind(split_counts)
        .bind(class_stats)
        .bind(band_count.clamp(1, 256))
        .bind(band_names_val)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("完成样本集元数据写入失败", e))?;
        Ok(())
    }

    pub async fn fail_sample_set_record(
        &self,
        sample_set_id: Uuid,
        error_message: &str,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            r#"
            UPDATE cc_sample_sets
            SET status = 'FAILED',
                error_message = $2,
                updated_at = NOW()
            WHERE sample_set_id = $1
            "#,
        )
        .bind(sample_set_id)
        .bind(error_message)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("标记样本集生成失败出错", e))?;
        Ok(())
    }

    fn map_sample_set_row(
        row: &sqlx::postgres::PgRow,
        viewer_username: Option<&str>,
        is_admin: bool,
    ) -> SampleSet {
        let created_by: String = row.get("created_by");
        let is_public: bool = row.get("is_public");
        let user_granted: bool = row.try_get("user_granted").unwrap_or(false);
        let proj_granted: bool = row.try_get("proj_granted").unwrap_or(false);
        let grant_download: bool = row.try_get("grant_download").unwrap_or(false);
        let is_owner = viewer_username.is_some_and(|u| u == created_by);
        let can_manage = is_admin || is_owner;
        let can_reference = can_manage || is_public || user_granted || proj_granted;
        let can_download = can_manage || is_public || grant_download;

        SampleSet {
            sample_set_id: row.get("sample_set_id"),
            code: row.get("code"),
            version: row.get("version"),
            name: row.get("name"),
            description: row.get("description"),
            source_project_id: row.get("source_project_id"),
            source_project_code: row.get("source_project_code"),
            source_project_name: row.get("source_project_name"),
            task_type: row.get("task_type"),
            channel_mode: row.get("channel_mode"),
            band_count: row.get("band_count"),
            band_names: parse_string_vec_json(row.get("band_names")),
            patch_size: row.get("patch_size"),
            overlap: row.get("overlap"),
            target_gsd_m: row.get("target_gsd_m"),
            label_classes: parse_label_classes_json(row.get("label_classes")),
            split_counts: row.get("split_counts"),
            class_stats: row.get("class_stats"),
            storage_path: row.get("storage_path"),
            archive_zip_path: row.get("archive_zip_path"),
            total_size_bytes: row.get("total_size_bytes"),
            patch_count: row.get("patch_count"),
            manifest_sha256: row.get("manifest_sha256"),
            status: row.get("status"),
            progress_pct: row.get("progress_pct"),
            error_message: row.get("error_message"),
            is_public,
            created_by,
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
            can_manage,
            can_reference,
            can_download,
            grant_count: row.try_get("grant_count").unwrap_or(0),
        }
    }

    pub async fn get_sample_set(
        &self,
        id_or_code: &str,
        viewer_username: Option<&str>,
        is_admin: bool,
    ) -> Result<Option<SampleSet>, CatalogError> {
        let viewer = viewer_username.unwrap_or("");
        let parsed_uuid = Uuid::parse_str(id_or_code.trim()).ok();
        let row_opt = if let Some(uid) = parsed_uuid {
            sqlx::query(
                r#"
                SELECT s.*,
                    (SELECT COUNT(*) FROM cc_sample_set_grants g WHERE g.sample_set_id = s.sample_set_id) AS grant_count,
                    EXISTS(
                        SELECT 1 FROM cc_sample_set_grants g
                        WHERE g.sample_set_id = s.sample_set_id
                          AND g.grant_type = 'USER'
                          AND g.grantee_username = $2
                          AND (g.expires_at IS NULL OR g.expires_at > NOW())
                    ) AS user_granted,
                    EXISTS(
                        SELECT 1 FROM cc_sample_set_grants g
                        WHERE g.sample_set_id = s.sample_set_id
                          AND g.grant_type = 'USER'
                          AND g.grantee_username = $2
                          AND g.can_download = TRUE
                          AND (g.expires_at IS NULL OR g.expires_at > NOW())
                    ) AS grant_download,
                    FALSE AS proj_granted
                FROM cc_sample_sets s
                WHERE s.sample_set_id = $1
                "#,
            )
            .bind(uid)
            .bind(viewer)
            .fetch_optional(self.pool())
            .await
            .map_err(|e| db_err("按 ID 查询样本集失败", e))?
        } else {
            let trimmed = id_or_code.trim();
            let (code_part, ver_opt) = if let Some((c, v)) = trimmed.rsplit_once(":v") {
                (c, v.parse::<i32>().ok())
            } else if let Some((c, v)) = trimmed.rsplit_once("_v") {
                if let Ok(vn) = v.parse::<i32>() {
                    (c, Some(vn))
                } else {
                    (trimmed, None)
                }
            } else {
                (trimmed, None)
            };
            sqlx::query(
                r#"
                SELECT s.*,
                    (SELECT COUNT(*) FROM cc_sample_set_grants g WHERE g.sample_set_id = s.sample_set_id) AS grant_count,
                    EXISTS(
                        SELECT 1 FROM cc_sample_set_grants g
                        WHERE g.sample_set_id = s.sample_set_id
                          AND g.grant_type = 'USER'
                          AND g.grantee_username = $3
                          AND (g.expires_at IS NULL OR g.expires_at > NOW())
                    ) AS user_granted,
                    EXISTS(
                        SELECT 1 FROM cc_sample_set_grants g
                        WHERE g.sample_set_id = s.sample_set_id
                          AND g.grant_type = 'USER'
                          AND g.grantee_username = $3
                          AND g.can_download = TRUE
                          AND (g.expires_at IS NULL OR g.expires_at > NOW())
                    ) AS grant_download,
                    FALSE AS proj_granted
                FROM cc_sample_sets s
                WHERE s.code = $1 AND ($2::integer IS NULL OR s.version = $2)
                ORDER BY s.version DESC
                LIMIT 1
                "#,
            )
            .bind(code_part)
            .bind(ver_opt)
            .bind(viewer)
            .fetch_optional(self.pool())
            .await
            .map_err(|e| db_err("按编码查询样本集失败", e))?
        };

        Ok(row_opt.map(|r| Self::map_sample_set_row(&r, viewer_username, is_admin)))
    }

    pub async fn list_sample_sets(
        &self,
        task_type: Option<&str>,
        source_project_id: Option<Uuid>,
        for_training_project_id: Option<Uuid>,
        viewer_username: Option<&str>,
        is_admin: bool,
    ) -> Result<Vec<SampleSet>, CatalogError> {
        let (items, _) = self
            .list_sample_sets_paged(
                task_type,
                source_project_id,
                for_training_project_id,
                None,
                None,
                None,
                viewer_username,
                is_admin,
            )
            .await?;
        Ok(items)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn list_sample_sets_paged(
        &self,
        task_type: Option<&str>,
        source_project_id: Option<Uuid>,
        for_training_project_id: Option<Uuid>,
        query_text: Option<&str>,
        limit: Option<i64>,
        offset: Option<i64>,
        viewer_username: Option<&str>,
        is_admin: bool,
    ) -> Result<(Vec<SampleSet>, i64), CatalogError> {
        let viewer = viewer_username.unwrap_or("");
        let task_filter = task_type
            .map(str::trim)
            .filter(|t| !t.is_empty() && *t != "all");
        let kw_pattern = query_text
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| format!("%{}%", q));

        let total: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)::bigint
            FROM cc_sample_sets s
            WHERE ($2::text IS NULL OR s.task_type = $2)
              AND ($3::uuid IS NULL OR s.source_project_id = $3)
              AND (
                  $6::text IS NULL
                  OR s.name ILIKE $6
                  OR s.code ILIKE $6
                  OR COALESCE(s.source_project_code, '') ILIKE $6
                  OR COALESCE(s.source_project_name, '') ILIKE $6
                  OR s.created_by ILIKE $6
              )
              AND (
                  $5 = TRUE
                  OR s.is_public = TRUE
                  OR s.created_by = $1
                  OR EXISTS(
                      SELECT 1 FROM cc_sample_set_grants g
                      WHERE g.sample_set_id = s.sample_set_id
                        AND (
                            (g.grant_type = 'USER' AND g.grantee_username = $1)
                            OR ($4::uuid IS NOT NULL AND g.grant_type = 'TRAINING_PROJECT' AND g.grantee_project_id = $4)
                            OR (g.grant_type = 'TRAINING_PROJECT' AND EXISTS(
                                SELECT 1 FROM cc_training_projects tp
                                WHERE tp.training_project_id = g.grantee_project_id AND tp.created_by = $1
                            ))
                        )
                        AND (g.expires_at IS NULL OR g.expires_at > NOW())
                  )
              )
            "#,
        )
        .bind(viewer)
        .bind(task_filter)
        .bind(source_project_id)
        .bind(for_training_project_id)
        .bind(is_admin)
        .bind(kw_pattern.as_deref())
        .fetch_one(self.pool())
        .await
        .map_err(|e| db_err("统计样本集总数失败", e))?;

        let rows = sqlx::query(
            r#"
            SELECT s.*,
                (SELECT COUNT(*) FROM cc_sample_set_grants g WHERE g.sample_set_id = s.sample_set_id) AS grant_count,
                EXISTS(
                    SELECT 1 FROM cc_sample_set_grants g
                    WHERE g.sample_set_id = s.sample_set_id
                      AND g.grant_type = 'USER'
                      AND g.grantee_username = $1
                      AND (g.expires_at IS NULL OR g.expires_at > NOW())
                ) AS user_granted,
                EXISTS(
                    SELECT 1 FROM cc_sample_set_grants g
                    WHERE g.sample_set_id = s.sample_set_id
                      AND g.grant_type = 'USER'
                      AND g.grantee_username = $1
                      AND g.can_download = TRUE
                      AND (g.expires_at IS NULL OR g.expires_at > NOW())
                ) AS grant_download,
                EXISTS(
                    SELECT 1 FROM cc_sample_set_grants g
                    WHERE g.sample_set_id = s.sample_set_id
                      AND g.grant_type = 'TRAINING_PROJECT'
                      AND ($4::uuid IS NOT NULL AND g.grantee_project_id = $4)
                      AND (g.expires_at IS NULL OR g.expires_at > NOW())
                ) AS proj_granted
            FROM cc_sample_sets s
            WHERE ($2::text IS NULL OR s.task_type = $2)
              AND ($3::uuid IS NULL OR s.source_project_id = $3)
              AND (
                  $6::text IS NULL
                  OR s.name ILIKE $6
                  OR s.code ILIKE $6
                  OR COALESCE(s.source_project_code, '') ILIKE $6
                  OR COALESCE(s.source_project_name, '') ILIKE $6
                  OR s.created_by ILIKE $6
              )
              AND (
                  $5 = TRUE
                  OR s.is_public = TRUE
                  OR s.created_by = $1
                  OR EXISTS(
                      SELECT 1 FROM cc_sample_set_grants g
                      WHERE g.sample_set_id = s.sample_set_id
                        AND (
                            (g.grant_type = 'USER' AND g.grantee_username = $1)
                            OR ($4::uuid IS NOT NULL AND g.grant_type = 'TRAINING_PROJECT' AND g.grantee_project_id = $4)
                            OR (g.grant_type = 'TRAINING_PROJECT' AND EXISTS(
                                SELECT 1 FROM cc_training_projects tp
                                WHERE tp.training_project_id = g.grantee_project_id AND tp.created_by = $1
                            ))
                        )
                        AND (g.expires_at IS NULL OR g.expires_at > NOW())
                  )
              )
            ORDER BY s.updated_at DESC, s.version DESC
            LIMIT $7 OFFSET $8
            "#,
        )
        .bind(viewer)
        .bind(task_filter)
        .bind(source_project_id)
        .bind(for_training_project_id)
        .bind(is_admin)
        .bind(kw_pattern.as_deref())
        .bind(limit)
        .bind(offset.unwrap_or(0).max(0))
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询样本集列表失败", e))?;

        Ok((
            rows.iter()
                .map(|r| Self::map_sample_set_row(r, viewer_username, is_admin))
                .collect(),
            total,
        ))
    }

    pub async fn update_sample_set_meta(
        &self,
        sample_set_id: Uuid,
        name: Option<&str>,
        description: Option<&str>,
        is_public: Option<bool>,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            r#"
            UPDATE cc_sample_sets
            SET name = COALESCE($2, name),
                description = CASE WHEN $3::text IS NOT NULL THEN NULLIF($3, '') ELSE description END,
                is_public = COALESCE($4, is_public),
                updated_at = NOW()
            WHERE sample_set_id = $1
            "#,
        )
        .bind(sample_set_id)
        .bind(name.map(str::trim).filter(|s| !s.is_empty()))
        .bind(description.map(str::trim))
        .bind(is_public)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("更新样本集信息失败", e))?;
        Ok(())
    }

    pub async fn delete_sample_set(&self, sample_set_id: Uuid) -> Result<Option<String>, CatalogError> {
        let storage_path: Option<String> = sqlx::query_scalar(
            "DELETE FROM cc_sample_sets WHERE sample_set_id = $1 RETURNING storage_path",
        )
        .bind(sample_set_id)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("删除样本集记录失败", e))?;
        Ok(storage_path)
    }

    /// 校验某个用户或训练项目是否已获授权引用该样本集
    pub async fn verify_sample_set_reference_authorized(
        &self,
        sample_set_id: Uuid,
        actor_username: &str,
        is_admin: bool,
        training_project_id: Option<Uuid>,
    ) -> Result<SampleSet, CatalogError> {
        let row = sqlx::query(
            r#"
            SELECT s.*,
                0::bigint AS grant_count,
                EXISTS(
                    SELECT 1 FROM cc_sample_set_grants g
                    WHERE g.sample_set_id = s.sample_set_id
                      AND g.grant_type = 'USER'
                      AND g.grantee_username = $2
                      AND (g.expires_at IS NULL OR g.expires_at > NOW())
                ) AS user_granted,
                EXISTS(
                    SELECT 1 FROM cc_sample_set_grants g
                    WHERE g.sample_set_id = s.sample_set_id
                      AND g.grant_type = 'USER'
                      AND g.grantee_username = $2
                      AND g.can_download = TRUE
                      AND (g.expires_at IS NULL OR g.expires_at > NOW())
                ) AS grant_download,
                EXISTS(
                    SELECT 1 FROM cc_sample_set_grants g
                    WHERE g.sample_set_id = s.sample_set_id
                      AND g.grant_type = 'TRAINING_PROJECT'
                      AND ($3::uuid IS NOT NULL AND g.grantee_project_id = $3)
                      AND (g.expires_at IS NULL OR g.expires_at > NOW())
                ) AS proj_granted
            FROM cc_sample_sets s
            WHERE s.sample_set_id = $1
            "#,
        )
        .bind(sample_set_id)
        .bind(actor_username)
        .bind(training_project_id)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("校验样本集授权失败", e))?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {sample_set_id}")))?;

        let ss = Self::map_sample_set_row(&row, Some(actor_username), is_admin);
        if !ss.can_reference {
            return Err(CatalogError::Forbidden(format!(
                "样本集「{} (v{})」为私有资产，需由所有者（{}）或管理员授权后方可被训练项目引用",
                ss.name, ss.version, ss.created_by
            )));
        }
        Ok(ss)
    }

    pub async fn list_sample_set_grants(
        &self,
        sample_set_id: Uuid,
    ) -> Result<Vec<SampleSetGrant>, CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT g.*,
                   tp.code AS grantee_project_code,
                   tp.name AS grantee_project_name
            FROM cc_sample_set_grants g
            LEFT JOIN cc_training_projects tp ON tp.training_project_id = g.grantee_project_id
            WHERE g.sample_set_id = $1
            ORDER BY g.created_at DESC
            "#,
        )
        .bind(sample_set_id)
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询样本集授权列表失败", e))?;

        Ok(rows
            .into_iter()
            .map(|r| SampleSetGrant {
                grant_id: r.get("grant_id"),
                sample_set_id: r.get("sample_set_id"),
                grant_type: r.get("grant_type"),
                grantee_username: r.get("grantee_username"),
                grantee_project_id: r.get("grantee_project_id"),
                grantee_project_code: r.get("grantee_project_code"),
                grantee_project_name: r.get("grantee_project_name"),
                can_download: r.get("can_download"),
                note: r.get("note"),
                granted_by: r.get("granted_by"),
                expires_at: r.get("expires_at"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn upsert_sample_set_grant(
        &self,
        sample_set_id: Uuid,
        input: &UpsertSampleSetGrantInput,
        granted_by: &str,
    ) -> Result<SampleSetGrant, CatalogError> {
        let gtype = input.grant_type.trim().to_ascii_uppercase();
        let grant_id: Uuid = match gtype.as_str() {
            "USER" => {
                let uname = input
                    .grantee_username
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| CatalogError::InvalidInput("被授权用户名不能为空".into()))?;
                let user_exists: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM cc_admin_users WHERE username = $1)",
                )
                .bind(uname)
                .fetch_one(self.pool())
                .await
                .map_err(|e| db_err("校验被授权用户失败", e))?;
                if !user_exists {
                    return Err(CatalogError::NotFound(format!("用户不存在: {uname}")));
                }
                sqlx::query_scalar(
                    r#"
                    INSERT INTO cc_sample_set_grants (
                        sample_set_id, grant_type, grantee_username, can_download, note, granted_by, expires_at
                    ) VALUES ($1, 'USER', $2, $3, $4, $5, $6)
                    ON CONFLICT (sample_set_id, grantee_username) WHERE grant_type = 'USER'
                    DO UPDATE SET
                        can_download = EXCLUDED.can_download,
                        note = EXCLUDED.note,
                        granted_by = EXCLUDED.granted_by,
                        expires_at = EXCLUDED.expires_at,
                        created_at = NOW()
                    RETURNING grant_id
                    "#,
                )
                .bind(sample_set_id)
                .bind(uname)
                .bind(input.can_download)
                .bind(input.note.as_deref().map(str::trim).filter(|s| !s.is_empty()))
                .bind(granted_by)
                .bind(input.expires_at)
                .fetch_one(self.pool())
                .await
                .map_err(|e| db_err("保存用户样本集授权失败", e))?
            }
            "TRAINING_PROJECT" => {
                let pid = input
                    .grantee_project_id
                    .ok_or_else(|| CatalogError::InvalidInput("被授权训练项目 ID 不能为空".into()))?;
                sqlx::query_scalar(
                    r#"
                    INSERT INTO cc_sample_set_grants (
                        sample_set_id, grant_type, grantee_project_id, can_download, note, granted_by, expires_at
                    ) VALUES ($1, 'TRAINING_PROJECT', $2, $3, $4, $5, $6)
                    ON CONFLICT (sample_set_id, grantee_project_id) WHERE grant_type = 'TRAINING_PROJECT'
                    DO UPDATE SET
                        can_download = EXCLUDED.can_download,
                        note = EXCLUDED.note,
                        granted_by = EXCLUDED.granted_by,
                        expires_at = EXCLUDED.expires_at,
                        created_at = NOW()
                    RETURNING grant_id
                    "#,
                )
                .bind(sample_set_id)
                .bind(pid)
                .bind(input.can_download)
                .bind(input.note.as_deref().map(str::trim).filter(|s| !s.is_empty()))
                .bind(granted_by)
                .bind(input.expires_at)
                .fetch_one(self.pool())
                .await
                .map_err(|e| db_err("保存训练项目样本集授权失败", e))?
            }
            other => {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的授权目标类型: {other}（仅支持 USER 或 TRAINING_PROJECT）"
                )));
            }
        };

        let all = self.list_sample_set_grants(sample_set_id).await?;
        all.into_iter()
            .find(|g| g.grant_id == grant_id)
            .ok_or_else(|| CatalogError::Internal("授权保存成功但读取失败".into()))
    }

    pub async fn delete_sample_set_grant(
        &self,
        sample_set_id: Uuid,
        grant_id: Uuid,
    ) -> Result<bool, CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_sample_set_grants WHERE sample_set_id = $1 AND grant_id = $2",
        )
        .bind(sample_set_id)
        .bind(grant_id)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("撤销样本集授权失败", e))?;
        Ok(res.rows_affected() > 0)
    }

    // =========================================================================
    // 2. 模型训练项目 (cc_training_projects)
    // =========================================================================

    fn map_training_project_row(
        row: &sqlx::postgres::PgRow,
        viewer_username: Option<&str>,
        is_admin: bool,
    ) -> TrainingProject {
        let created_by: String = row.get("created_by");
        let member_write: bool = row.try_get("member_write").unwrap_or(false);
        let can_edit =
            is_admin || viewer_username.is_some_and(|u| u == created_by) || member_write;

        TrainingProject {
            training_project_id: row.get("training_project_id"),
            code: row.get("code"),
            name: row.get("name"),
            description: row.get("description"),
            task_type: row.get("task_type"),
            sample_set_id: row.get("sample_set_id"),
            sample_set_code: row.try_get("sample_set_code").unwrap_or(None),
            sample_set_version: row.try_get("sample_set_version").unwrap_or(None),
            sample_set_name: row.try_get("sample_set_name").unwrap_or(None),
            sample_set_patch_count: row.try_get("sample_set_patch_count").unwrap_or(None),
            sample_set_storage_path: row.try_get("sample_set_storage_path").unwrap_or(None),
            default_arch_id: row.get("default_arch_id"),
            default_hyperparams: row.get("default_hyperparams"),
            best_run_id: row.get("best_run_id"),
            best_metric_name: row.get("best_metric_name"),
            best_metric_value: row.get("best_metric_value"),
            run_count: row.try_get("run_count").unwrap_or(0),
            active_run_status: row.try_get("active_run_status").unwrap_or(None),
            published_model_count: row.try_get("published_model_count").unwrap_or(0),
            is_public: row.get("is_public"),
            created_by,
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
            can_edit,
        }
    }

    pub async fn list_training_projects(
        &self,
        task_type: Option<&str>,
        viewer_username: Option<&str>,
        is_admin: bool,
        include_all: bool,
    ) -> Result<Vec<TrainingProject>, CatalogError> {
        let viewer = viewer_username.unwrap_or("").trim();
        let show_all = is_admin && include_all;
        if !show_all && viewer.is_empty() {
            return Ok(Vec::new());
        }
        let rows = sqlx::query(
            r#"
            SELECT tp.*,
                ss.code AS sample_set_code,
                ss.version AS sample_set_version,
                ss.name AS sample_set_name,
                ss.patch_count AS sample_set_patch_count,
                ss.storage_path AS sample_set_storage_path,
                (SELECT COUNT(*) FROM cc_training_runs r WHERE r.training_project_id = tp.training_project_id) AS run_count,
                (
                    SELECT r.status FROM cc_training_runs r
                    WHERE r.training_project_id = tp.training_project_id
                      AND r.status IN ('RUNNING', 'QUEUED', 'STOPPING')
                    ORDER BY CASE r.status WHEN 'RUNNING' THEN 0 WHEN 'STOPPING' THEN 1 ELSE 2 END, r.run_number DESC
                    LIMIT 1
                ) AS active_run_status,
                (SELECT COUNT(*) FROM cc_ai_models m WHERE m.training_project_id = tp.training_project_id) AS published_model_count,
                EXISTS(
                    SELECT 1 FROM cc_training_project_members pm
                    WHERE pm.training_project_id = tp.training_project_id
                      AND pm.username = $1 AND pm.permission = '01'
                ) AS member_write
            FROM cc_training_projects tp
            LEFT JOIN cc_sample_sets ss ON ss.sample_set_id = tp.sample_set_id
            WHERE ($2::text IS NULL OR tp.task_type = $2)
              AND (
                  $3 = TRUE
                  OR tp.created_by = $1
                  OR EXISTS(
                      SELECT 1 FROM cc_training_project_members pm
                      WHERE pm.training_project_id = tp.training_project_id AND pm.username = $1
                  )
              )
            ORDER BY tp.updated_at DESC
            "#,
        )
        .bind(viewer)
        .bind(task_type.filter(|t| !t.trim().is_empty() && *t != "all"))
        .bind(show_all)
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询模型训练项目列表失败", e))?;

        Ok(rows
            .iter()
            .map(|r| Self::map_training_project_row(r, viewer_username, is_admin))
            .collect())
    }

    pub async fn is_training_project_member(
        &self,
        training_project_id: Uuid,
        username: &str,
    ) -> Result<bool, CatalogError> {
        let u = username.trim();
        if u.is_empty() {
            return Ok(false);
        }
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM cc_training_project_members WHERE training_project_id = $1 AND username = $2)",
        )
        .bind(training_project_id)
        .bind(u)
        .fetch_one(self.pool())
        .await
        .map_err(|e| db_err("校验训练项目成员权限失败", e))?;
        Ok(exists)
    }

    pub async fn get_training_project(
        &self,
        code_or_id: &str,
        viewer_username: Option<&str>,
        is_admin: bool,
    ) -> Result<Option<TrainingProject>, CatalogError> {
        let viewer = viewer_username.unwrap_or("");
        let parsed_uuid = Uuid::parse_str(code_or_id.trim()).ok();
        let row_opt = sqlx::query(
            r#"
            SELECT tp.*,
                ss.code AS sample_set_code,
                ss.version AS sample_set_version,
                ss.name AS sample_set_name,
                ss.patch_count AS sample_set_patch_count,
                ss.storage_path AS sample_set_storage_path,
                (SELECT COUNT(*) FROM cc_training_runs r WHERE r.training_project_id = tp.training_project_id) AS run_count,
                (
                    SELECT r.status FROM cc_training_runs r
                    WHERE r.training_project_id = tp.training_project_id
                      AND r.status IN ('RUNNING', 'QUEUED', 'STOPPING')
                    ORDER BY CASE r.status WHEN 'RUNNING' THEN 0 WHEN 'STOPPING' THEN 1 ELSE 2 END, r.run_number DESC
                    LIMIT 1
                ) AS active_run_status,
                (SELECT COUNT(*) FROM cc_ai_models m WHERE m.training_project_id = tp.training_project_id) AS published_model_count,
                EXISTS(
                    SELECT 1 FROM cc_training_project_members pm
                    WHERE pm.training_project_id = tp.training_project_id
                      AND pm.username = $3 AND pm.permission = '01'
                ) AS member_write
            FROM cc_training_projects tp
            LEFT JOIN cc_sample_sets ss ON ss.sample_set_id = tp.sample_set_id
            WHERE ($1::uuid IS NOT NULL AND tp.training_project_id = $1)
               OR tp.code = $2
            LIMIT 1
            "#,
        )
        .bind(parsed_uuid)
        .bind(code_or_id.trim())
        .bind(viewer)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("查询模型训练项目详情失败", e))?;

        Ok(row_opt.map(|r| Self::map_training_project_row(&r, viewer_username, is_admin)))
    }

    pub async fn create_training_project(
        &self,
        input: &CreateTrainingProjectInput,
        created_by: &str,
        is_admin: bool,
    ) -> Result<TrainingProject, CatalogError> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(CatalogError::InvalidInput("模型训练项目名称不能为空".into()));
        }
        let task_type = normalize_sample_task_type(&input.task_type);
        let raw_code = input
            .code
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(name);
        let code = normalize_resource_code(raw_code, "train")?;

        if let Some(ss_id) = input.sample_set_id {
            let ss = self
                .verify_sample_set_reference_authorized(ss_id, created_by, is_admin, None)
                .await?;
            if ss.task_type != task_type {
                return Err(CatalogError::InvalidInput(format!(
                    "样本集任务类型 ({}) 与模型训练项目类型 ({}) 不一致",
                    ss.task_type, task_type
                )));
            }
        }

        let default_arch = input
            .default_arch_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(match task_type {
                "detection" => "yolo26m_obb",
                "change_detection" => "bit_resnet34",
                "classification" => "convnextv2_tiny",
                _ => "segformer_b2",
            });
        let hparams = match input.default_hyperparams.clone() {
            Some(v) => v,
            None => self.resolve_hyperparams_for_arch(default_arch).await,
        };

        let id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO cc_training_projects (
                code, name, description, task_type, sample_set_id,
                default_arch_id, default_hyperparams, best_metric_name,
                is_public, created_by
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            RETURNING training_project_id
            "#,
        )
        .bind(&code)
        .bind(name)
        .bind(input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(task_type)
        .bind(input.sample_set_id)
        .bind(default_arch)
        .bind(hparams)
        .bind(primary_metric_for_task(task_type))
        .bind(false)
        .bind(created_by)
        .fetch_one(self.pool())
        .await
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("cc_training_projects_code_uniq") {
                CatalogError::Conflict(format!("模型训练项目编码已存在: {code}"))
            } else {
                db_err("创建模型训练项目失败", e)
            }
        })?;

        self.get_training_project(&id.to_string(), Some(created_by), is_admin)
            .await?
            .ok_or_else(|| CatalogError::Internal("创建训练项目后读取失败".into()))
    }

    pub async fn update_training_project(
        &self,
        training_project_id: Uuid,
        task_type: &str,
        input: &UpdateTrainingProjectInput,
        actor_username: &str,
        is_admin: bool,
    ) -> Result<TrainingProject, CatalogError> {
        if let Some(ss_id) = input.sample_set_id {
            let ss = self
                .verify_sample_set_reference_authorized(
                    ss_id,
                    actor_username,
                    is_admin,
                    Some(training_project_id),
                )
                .await?;
            if ss.task_type != task_type {
                return Err(CatalogError::InvalidInput(format!(
                    "所选样本集任务类型 ({}) 与当前模型项目 ({}) 不匹配",
                    ss.task_type, task_type
                )));
            }
        }

        let clear_ss = input.clear_sample_set.unwrap_or(false);
        sqlx::query(
            r#"
            UPDATE cc_training_projects
            SET name = COALESCE($2, name),
                description = CASE WHEN $3::text IS NOT NULL THEN NULLIF($3, '') ELSE description END,
                sample_set_id = CASE
                    WHEN $4 = TRUE THEN NULL
                    WHEN $5::uuid IS NOT NULL THEN $5
                    ELSE sample_set_id
                END,
                default_arch_id = COALESCE($6, default_arch_id),
                default_hyperparams = COALESCE($7, default_hyperparams),
                is_public = COALESCE($8, is_public),
                updated_at = NOW()
            WHERE training_project_id = $1
            "#,
        )
        .bind(training_project_id)
        .bind(input.name.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(input.description.as_deref().map(str::trim))
        .bind(clear_ss)
        .bind(input.sample_set_id)
        .bind(input.default_arch_id.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(input.default_hyperparams.as_ref())
        .bind(input.is_public)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("更新模型训练项目失败", e))?;

        self.get_training_project(&training_project_id.to_string(), Some(actor_username), is_admin)
            .await?
            .ok_or_else(|| CatalogError::NotFound("模型训练项目不存在".into()))
    }

    pub async fn delete_training_project(&self, training_project_id: Uuid) -> Result<bool, CatalogError> {
        let res = sqlx::query("DELETE FROM cc_training_projects WHERE training_project_id = $1")
            .bind(training_project_id)
            .execute(self.pool())
            .await
            .map_err(|e| db_err("删除模型训练项目失败", e))?;
        Ok(res.rows_affected() > 0)
    }

    // =========================================================================
    // 3. 训练实验运行 (cc_training_runs) 与 Worker 租约调度 (cc_ai_workers)
    // =========================================================================

    fn map_training_run_row(row: &sqlx::postgres::PgRow) -> TrainingRun {
        TrainingRun {
            run_id: row.get("run_id"),
            training_project_id: row.get("training_project_id"),
            training_project_code: row.try_get("training_project_code").unwrap_or(None),
            training_project_name: row.try_get("training_project_name").unwrap_or(None),
            run_number: row.get("run_number"),
            run_name: row.get("run_name"),
            sample_set_id: row.get("sample_set_id"),
            sample_set_code_ver: row.get("sample_set_code_ver"),
            sample_set_sha256: row.get("sample_set_sha256"),
            task_type: row.get("task_type"),
            arch_id: row.get("arch_id"),
            pretrained_backbone: row.get("pretrained_backbone"),
            hyperparams: row.get("hyperparams"),
            status: row.get("status"),
            priority: row.try_get("priority").unwrap_or(0),
            worker_id: row.get("worker_id"),
            gpu_info: row.get("gpu_info"),
            vram_used_mb: row.get("vram_used_mb"),
            lease_expires_at: row.get("lease_expires_at"),
            current_epoch: row.get("current_epoch"),
            total_epochs: row.get("total_epochs"),
            progress_pct: row.get("progress_pct"),
            eta_seconds: row.get("eta_seconds"),
            primary_metric_name: row.get("primary_metric_name"),
            best_metric_value: row.get("best_metric_value"),
            best_epoch: row.get("best_epoch"),
            latest_train_loss: row.get("latest_train_loss"),
            latest_val_loss: row.get("latest_val_loss"),
            latest_lr: row.get("latest_lr"),
            metrics_history: row.get("metrics_history"),
            eval_report: row.get("eval_report"),
            preview_images: row.get("preview_images"),
            log_tail: row.get("log_tail"),
            work_dir: row.get("work_dir"),
            best_checkpoint_path: row.get("best_checkpoint_path"),
            last_checkpoint_path: row.get("last_checkpoint_path"),
            onnx_path: row.get("onnx_path"),
            weights_sha256: row.get("weights_sha256"),
            error_message: row.get("error_message"),
            created_by: row.get("created_by"),
            started_at: row.get("started_at"),
            finished_at: row.get("finished_at"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }

    pub async fn create_training_run(
        &self,
        proj: &TrainingProject,
        ss: &SampleSet,
        input: &CreateTrainingRunInput,
        created_by: &str,
    ) -> Result<TrainingRun, CatalogError> {
        if ss.status != "READY" {
            return Err(CatalogError::Conflict(format!(
                "样本集「{} v{}」当前状态为 {}，需待生成就绪 (READY) 后再启动训练",
                ss.name, ss.version, ss.status
            )));
        }
        if ss.task_type != proj.task_type {
            return Err(CatalogError::InvalidInput(format!(
                "样本集任务类型 ({}) 与模型项目类型 ({}) 不一致",
                ss.task_type, proj.task_type
            )));
        }

        let arch_id = input
            .arch_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&proj.default_arch_id);

        let mut hparams = self.resolve_hyperparams_for_arch(arch_id).await;
        if let (Some(base), Some(proj_hp)) = (hparams.as_object_mut(), proj.default_hyperparams.as_object()) {
            for (k, v) in proj_hp {
                base.insert(k.clone(), v.clone());
            }
        }
        if let (Some(base), Some(override_hp)) = (
            hparams.as_object_mut(),
            input.hyperparams.as_ref().and_then(Value::as_object),
        ) {
            for (k, v) in override_hp {
                base.insert(k.clone(), v.clone());
            }
        }
        let total_epochs = hparams
            .get("epochs")
            .and_then(Value::as_i64)
            .unwrap_or(30)
            .clamp(1, 1000) as i32;

        let mut tx = self
            .pool()
            .begin()
            .await
            .map_err(|e| db_err("开启创建训练实验事务失败", e))?;

        let _: Option<Uuid> = sqlx::query_scalar(
            "SELECT training_project_id FROM cc_training_projects WHERE training_project_id = $1 FOR UPDATE",
        )
        .bind(proj.training_project_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| db_err("锁定模型项目失败", e))?;

        let next_num: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(run_number), 0) + 1 FROM cc_training_runs WHERE training_project_id = $1",
        )
        .bind(proj.training_project_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| db_err("计算训练实验轮次序号失败", e))?;

        let run_name = input
            .run_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Run #{next_num} · {arch_id}"));
        let ss_code_ver = format!("{}_v{}", ss.code, ss.version);
        let work_dir = format!(
            "training-runs/{}/run_{:03}_{}",
            proj.code,
            next_num,
            &Uuid::new_v4().simple().to_string()[..6]
        );
        let metric_name = primary_metric_for_task(&proj.task_type);

        let run_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO cc_training_runs (
                training_project_id, run_number, run_name,
                sample_set_id, sample_set_code_ver, sample_set_sha256,
                task_type, arch_id, pretrained_backbone, hyperparams,
                status, total_epochs, primary_metric_name, work_dir, created_by
            ) VALUES (
                $1, $2, $3,
                $4, $5, $6,
                $7, $8, $9, $10,
                'QUEUED', $11, $12, $13, $14
            )
            RETURNING run_id
            "#,
        )
        .bind(proj.training_project_id)
        .bind(next_num)
        .bind(&run_name)
        .bind(ss.sample_set_id)
        .bind(&ss_code_ver)
        .bind(ss.manifest_sha256.as_deref())
        .bind(&proj.task_type)
        .bind(arch_id)
        .bind(input.pretrained_backbone.as_deref())
        .bind(&hparams)
        .bind(total_epochs)
        .bind(metric_name)
        .bind(&work_dir)
        .bind(created_by)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| db_err("写入训练实验任务失败", e))?;

        sqlx::query(
            "UPDATE cc_training_projects SET updated_at = NOW() WHERE training_project_id = $1",
        )
        .bind(proj.training_project_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| db_err("刷新训练项目更新时间失败", e))?;

        tx.commit()
            .await
            .map_err(|e| db_err("提交训练实验事务失败", e))?;

        self.get_training_run(run_id)
            .await?
            .ok_or_else(|| CatalogError::Internal("创建训练实验后读取失败".into()))
    }

    pub async fn list_training_runs(
        &self,
        training_project_id: Uuid,
    ) -> Result<Vec<TrainingRun>, CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT r.*, tp.code AS training_project_code, tp.name AS training_project_name
            FROM cc_training_runs r
            JOIN cc_training_projects tp ON tp.training_project_id = r.training_project_id
            WHERE r.training_project_id = $1
            ORDER BY r.run_number DESC
            "#,
        )
        .bind(training_project_id)
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询训练实验列表失败", e))?;

        Ok(rows.iter().map(Self::map_training_run_row).collect())
    }

    pub async fn get_training_run(&self, run_id: Uuid) -> Result<Option<TrainingRun>, CatalogError> {
        let row = sqlx::query(
            r#"
            SELECT r.*, tp.code AS training_project_code, tp.name AS training_project_name
            FROM cc_training_runs r
            JOIN cc_training_projects tp ON tp.training_project_id = r.training_project_id
            WHERE r.run_id = $1
            "#,
        )
        .bind(run_id)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("查询训练实验详情失败", e))?;

        Ok(row.as_ref().map(Self::map_training_run_row))
    }

    pub async fn request_stop_training_run(
        &self,
        run_id: Uuid,
    ) -> Result<Option<TrainingRun>, CatalogError> {
        sqlx::query(
            r#"
            UPDATE cc_training_runs
            SET status = CASE
                    WHEN status = 'QUEUED' THEN 'STOPPED'
                    WHEN status = 'RUNNING' THEN 'STOPPING'
                    ELSE status
                END,
                finished_at = CASE WHEN status = 'QUEUED' THEN NOW() ELSE finished_at END,
                updated_at = NOW()
            WHERE run_id = $1
            "#,
        )
        .bind(run_id)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("请求中止训练任务失败", e))?;

        self.get_training_run(run_id).await
    }

    pub async fn delete_training_run(&self, run_id: Uuid) -> Result<bool, CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_training_runs WHERE run_id = $1 AND status NOT IN ('RUNNING', 'STOPPING')",
        )
        .bind(run_id)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("删除训练实验记录失败", e))?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn upsert_ai_worker_heartbeat(
        &self,
        input: &AiWorkerHeartbeatInput,
    ) -> Result<Vec<(Uuid, Uuid, i32, String)>, CatalogError> {
        let caps = serde_json::to_value(
            input
                .capabilities
                .clone()
                .unwrap_or_else(|| vec!["train".into(), "infer".into()]),
        )
        .unwrap_or_else(|_| json!(["train", "infer"]));
        let archs =
            serde_json::to_value(input.supported_archs.clone().unwrap_or_default()).unwrap_or_else(|_| json!([]));

        sqlx::query(
            r#"
            INSERT INTO cc_ai_workers (
                worker_id, hostname, capabilities, device_kind, gpu_name,
                vram_total_mb, vram_free_mb, supported_archs, active_run_id,
                status, version, last_heartbeat_at, updated_at
            ) VALUES (
                $1, $2, $3, $4, $5,
                $6, $7, $8, $9,
                'ONLINE', $10, NOW(), NOW()
            )
            ON CONFLICT (worker_id) DO UPDATE SET
                hostname = EXCLUDED.hostname,
                capabilities = EXCLUDED.capabilities,
                device_kind = EXCLUDED.device_kind,
                gpu_name = EXCLUDED.gpu_name,
                vram_total_mb = EXCLUDED.vram_total_mb,
                vram_free_mb = EXCLUDED.vram_free_mb,
                supported_archs = EXCLUDED.supported_archs,
                active_run_id = EXCLUDED.active_run_id,
                status = 'ONLINE',
                version = EXCLUDED.version,
                last_heartbeat_at = NOW(),
                updated_at = NOW()
            "#,
        )
        .bind(input.worker_id.trim())
        .bind(input.hostname.as_deref())
        .bind(caps)
        .bind(input.device_kind.as_deref().unwrap_or("cuda"))
        .bind(input.gpu_name.as_deref())
        .bind(input.vram_total_mb)
        .bind(input.vram_free_mb)
        .bind(archs)
        .bind(input.active_run_id)
        .bind(input.version.as_deref())
        .execute(self.pool())
        .await
        .map_err(|e| db_err("更新 AI Worker 心跳失败", e))?;

        // 同步持久化 Worker 上报的扩展/插件模型架构元数据至 cc_training_architectures
        if let Some(ref specs) = input.architecture_specs
            && !specs.is_empty()
        {
            let builtin_ids: std::collections::HashSet<String> =
                builtin_remote_sensing_model_catalog()
                    .into_iter()
                    .map(|m| m.arch_id)
                    .collect();
            for (idx, spec) in specs.iter().enumerate() {
                let aid = spec.arch_id.trim();
                let ttype = spec.task_type.trim().to_ascii_lowercase();
                if aid.is_empty()
                    || !matches!(
                        ttype.as_str(),
                        "segmentation" | "detection" | "change_detection" | "classification"
                    )
                {
                    continue;
                }
                if builtin_ids.contains(aid) && spec.source_kind != "PLUGIN" {
                    continue;
                }
                let src_kind = if spec.source_kind == "PLUGIN" {
                    "PLUGIN"
                } else {
                    "WORKER"
                };
                let tags_val =
                    serde_json::to_value(&spec.tags).unwrap_or_else(|_| json!(["插件扩展"]));
                let _ = sqlx::query(
                    r#"
                    INSERT INTO cc_training_architectures (
                        arch_id, name, family, task_type, primary_metric,
                        engine_kind, source_kind, supports_multiband_16bit, supports_obb,
                        recommended_patch_size, recommended_batch_size, recommended_epochs,
                        recommended_lr, min_vram_gb, summary, tags,
                        registered_by_worker, enabled, sort_order, last_seen_at, updated_at
                    ) VALUES (
                        $1, $2, $3, $4, $5,
                        $6, $7, $8, $9,
                        $10, $11, $12,
                        $13, $14, $15, $16,
                        $17, TRUE, $18, NOW(), NOW()
                    )
                    ON CONFLICT (arch_id) DO UPDATE SET
                        name = EXCLUDED.name,
                        family = EXCLUDED.family,
                        task_type = EXCLUDED.task_type,
                        primary_metric = EXCLUDED.primary_metric,
                        engine_kind = EXCLUDED.engine_kind,
                        source_kind = EXCLUDED.source_kind,
                        supports_multiband_16bit = EXCLUDED.supports_multiband_16bit,
                        supports_obb = EXCLUDED.supports_obb,
                        recommended_patch_size = EXCLUDED.recommended_patch_size,
                        recommended_batch_size = EXCLUDED.recommended_batch_size,
                        recommended_epochs = EXCLUDED.recommended_epochs,
                        recommended_lr = EXCLUDED.recommended_lr,
                        min_vram_gb = EXCLUDED.min_vram_gb,
                        summary = CASE
                            WHEN EXCLUDED.summary <> '' THEN EXCLUDED.summary
                            ELSE cc_training_architectures.summary
                        END,
                        tags = EXCLUDED.tags,
                        registered_by_worker = EXCLUDED.registered_by_worker,
                        last_seen_at = NOW(),
                        updated_at = NOW()
                    "#,
                )
                .bind(aid)
                .bind(if spec.name.trim().is_empty() {
                    aid
                } else {
                    spec.name.trim()
                })
                .bind(if spec.family.trim().is_empty() {
                    "Plugin Architecture"
                } else {
                    spec.family.trim()
                })
                .bind(&ttype)
                .bind(if spec.primary_metric.trim().is_empty() {
                    primary_metric_for_task(&ttype)
                } else {
                    spec.primary_metric.trim()
                })
                .bind(if spec.engine_kind.trim().is_empty() {
                    "pytorch"
                } else {
                    spec.engine_kind.trim()
                })
                .bind(src_kind)
                .bind(spec.supports_multiband_16bit)
                .bind(spec.supports_obb)
                .bind(spec.recommended_patch_size.max(64))
                .bind(spec.recommended_batch_size.max(1))
                .bind(spec.recommended_epochs.max(1))
                .bind(spec.recommended_lr)
                .bind(spec.min_vram_gb.max(0.0))
                .bind(spec.summary.trim())
                .bind(tags_val)
                .bind(input.worker_id.trim())
                .bind(100 + (idx as i32))
                .execute(self.pool())
                .await;
            }
        }

        // 若当前 Worker 正在执行某个训练任务，每次 5s 心跳自动续期 lease_expires_at（90s），保证长 Epoch 永不误判超时
        if let Some(active_id) = input.active_run_id {
            let _ = sqlx::query(
                r#"
                UPDATE cc_training_runs
                SET lease_expires_at = NOW() + INTERVAL '90 seconds'
                WHERE run_id = $1
                  AND status IN ('RUNNING', 'STOPPING')
                "#,
            )
            .bind(active_id)
            .execute(self.pool())
            .await;
        }

        // 自动回收两类僵尸运行中任务并返回给上层用于 WebSocket 即时广播：
        // 1. 当前 Worker 已重启/空闲（active_run_id 与库中仍归属该 worker_id 的 RUNNING 任务不一致且超过 15s 未更新）
        // 2. 任意租约已过期超过 30s 的失联训练任务
        let rows = sqlx::query(
            r#"
            UPDATE cc_training_runs
            SET status = 'FAILED',
                error_message = COALESCE(
                    error_message,
                    CASE
                        WHEN worker_id = $1 AND run_id IS DISTINCT FROM $2 THEN '算力节点已重启或训练子进程异常退出'
                        ELSE '训练容器心跳租约超时中断'
                    END
                ),
                eta_seconds = 0,
                lease_expires_at = NULL,
                finished_at = NOW(),
                updated_at = NOW()
            WHERE status IN ('RUNNING', 'STOPPING')
              AND (
                  (worker_id = $1 AND run_id IS DISTINCT FROM $2 AND updated_at < NOW() - INTERVAL '15 seconds')
                  OR (lease_expires_at IS NOT NULL AND lease_expires_at < NOW() - INTERVAL '30 seconds')
              )
            RETURNING run_id, training_project_id, run_number, created_by
            "#,
        )
        .bind(input.worker_id.trim())
        .bind(input.active_run_id)
        .fetch_all(self.pool())
        .await
        .unwrap_or_default();

        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.get::<Uuid, _>("run_id"),
                    r.get::<Uuid, _>("training_project_id"),
                    r.get::<i32, _>("run_number"),
                    r.get::<String, _>("created_by"),
                )
            })
            .collect())
    }

    pub async fn reclaim_expired_training_runs(
        &self,
    ) -> Result<Vec<(Uuid, Uuid, i32, String)>, CatalogError> {
        let rows = sqlx::query(
            r#"
            UPDATE cc_training_runs
            SET status = 'FAILED',
                error_message = COALESCE(error_message, '训练容器心跳租约超时中断'),
                eta_seconds = 0,
                lease_expires_at = NULL,
                finished_at = NOW(),
                updated_at = NOW()
            WHERE status IN ('RUNNING', 'STOPPING')
              AND lease_expires_at IS NOT NULL
              AND lease_expires_at < NOW() - INTERVAL '30 seconds'
            RETURNING run_id, training_project_id, run_number, created_by
            "#,
        )
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("回收租约超时训练任务失败", e))?;

        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.get::<Uuid, _>("run_id"),
                    r.get::<Uuid, _>("training_project_id"),
                    r.get::<i32, _>("run_number"),
                    r.get::<String, _>("created_by"),
                )
            })
            .collect())
    }

    pub async fn mark_ai_worker_offline(&self, worker_id: &str) -> Result<(), CatalogError> {
        sqlx::query(
            r#"
            UPDATE cc_ai_workers
            SET status = 'OFFLINE',
                active_run_id = NULL,
                last_heartbeat_at = NOW() - INTERVAL '120 seconds',
                updated_at = NOW()
            WHERE worker_id = $1
            "#,
        )
        .bind(worker_id.trim())
        .execute(self.pool())
        .await
        .map_err(|e| db_err("标记 AI Worker 离线状态失败", e))?;
        Ok(())
    }

    pub async fn list_ai_workers(&self) -> Result<Vec<AiWorkerNode>, CatalogError> {
        let rows = sqlx::query("SELECT * FROM cc_ai_workers ORDER BY last_heartbeat_at DESC")
            .fetch_all(self.pool())
            .await
            .map_err(|e| db_err("查询 AI 算力节点列表失败", e))?;
        let now = Utc::now();
        Ok(rows
            .into_iter()
            .map(|r| {
                let hb: DateTime<Utc> = r.get("last_heartbeat_at");
                let is_online = (now - hb).num_seconds() <= 45;
                AiWorkerNode {
                    worker_id: r.get("worker_id"),
                    hostname: r.get("hostname"),
                    capabilities: parse_string_vec_json(r.get("capabilities")),
                    device_kind: r.get("device_kind"),
                    gpu_name: r.get("gpu_name"),
                    vram_total_mb: r.get("vram_total_mb"),
                    vram_free_mb: r.get("vram_free_mb"),
                    supported_archs: parse_string_vec_json(r.get("supported_archs")),
                    active_run_id: r.get("active_run_id"),
                    status: if is_online { "ONLINE".into() } else { "OFFLINE".into() },
                    version: r.get("version"),
                    last_heartbeat_at: hb,
                    is_online,
                    paused: r.try_get("paused").unwrap_or(false),
                }
            })
            .collect())
    }

    pub async fn is_ai_worker_paused(&self, worker_id: &str) -> Result<bool, CatalogError> {
        let paused: Option<bool> = sqlx::query_scalar(
            "SELECT paused FROM cc_ai_workers WHERE worker_id = $1",
        )
        .bind(worker_id.trim())
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("查询算力节点暂停状态失败", e))?;
        Ok(paused.unwrap_or(false))
    }

    pub async fn set_ai_worker_paused(
        &self,
        worker_id: &str,
        paused: bool,
    ) -> Result<bool, CatalogError> {
        let res = sqlx::query(
            "UPDATE cc_ai_workers SET paused = $1, updated_at = NOW() WHERE worker_id = $2",
        )
        .bind(paused)
        .bind(worker_id.trim())
        .execute(self.pool())
        .await
        .map_err(|e| db_err("更新算力节点暂停状态失败", e))?;
        if res.rows_affected() == 0 {
            return Err(CatalogError::NotFound(format!(
                "未找到算力节点: {}",
                worker_id.trim()
            )));
        }
        Ok(paused)
    }

    pub async fn list_dynamic_training_architectures(
        &self,
    ) -> Result<Vec<RemoteSensingModelArchSpec>, CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT arch_id, name, family, task_type, primary_metric,
                   engine_kind, source_kind, supports_multiband_16bit, supports_obb,
                   recommended_patch_size, recommended_batch_size, recommended_epochs,
                   recommended_lr, min_vram_gb, summary, tags
            FROM cc_training_architectures
            WHERE enabled = TRUE
            ORDER BY sort_order ASC, arch_id ASC
            "#,
        )
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询动态注册训练模型架构列表失败", e))?;

        Ok(rows
            .into_iter()
            .map(|r| RemoteSensingModelArchSpec {
                arch_id: r.get("arch_id"),
                name: r.get("name"),
                family: r.get("family"),
                task_type: r.get("task_type"),
                primary_metric: r.get("primary_metric"),
                engine_kind: r.get("engine_kind"),
                source_kind: r.get("source_kind"),
                supports_multiband_16bit: r.get("supports_multiband_16bit"),
                supports_obb: r.get("supports_obb"),
                recommended_patch_size: r.get("recommended_patch_size"),
                recommended_batch_size: r.get("recommended_batch_size"),
                recommended_epochs: r.get("recommended_epochs"),
                recommended_lr: r.get("recommended_lr"),
                min_vram_gb: r.get("min_vram_gb"),
                summary: r.get("summary"),
                tags: parse_string_vec_json(r.get("tags")),
            })
            .collect())
    }

    pub async fn resolve_hyperparams_for_arch(&self, arch_id: &str) -> Value {
        if let Some(spec) = builtin_remote_sensing_model_catalog()
            .into_iter()
            .find(|m| m.arch_id == arch_id)
        {
            return hyperparams_from_arch_spec(&spec);
        }
        if let Ok(Some(row)) = sqlx::query(
            r#"
            SELECT recommended_patch_size, recommended_batch_size, recommended_epochs, recommended_lr
            FROM cc_training_architectures
            WHERE arch_id = $1
            "#,
        )
        .bind(arch_id)
        .fetch_optional(self.pool())
        .await
        {
            let patch_sz: i32 = row.get("recommended_patch_size");
            let batch_sz: i32 = row.get("recommended_batch_size");
            let epochs: i32 = row.get("recommended_epochs");
            let lr: f64 = row.get("recommended_lr");
            return json!({
                "epochs": epochs,
                "batch_size": batch_sz,
                "lr": lr,
                "img_size": patch_sz,
                "optimizer": "adamw",
                "scheduler": "cosine",
                "weight_decay": 0.01,
                "amp": true,
                "early_stop_patience": 10,
                "augment_preset": "rs_standard",
                "export_onnx": false
            });
        }
        default_hyperparams_for_arch(arch_id)
    }

    pub async fn claim_next_queued_training_run(
        &self,
        worker_id: &str,
        gpu_info: Option<&str>,
        supported_archs: &[String],
        lease_seconds: i64,
    ) -> Result<Option<TrainingRun>, CatalogError> {
        let lease_until = Utc::now() + Duration::seconds(lease_seconds.max(600));
        let claimed_id: Option<Uuid> = sqlx::query_scalar(
            r#"
            WITH next_run AS (
                SELECT run_id
                FROM cc_training_runs
                WHERE status = 'QUEUED'
                  AND (cardinality($4::text[]) = 0 OR arch_id = ANY($4))
                ORDER BY priority DESC, created_at ASC
                FOR UPDATE SKIP LOCKED
                LIMIT 1
            )
            UPDATE cc_training_runs r
            SET status = 'RUNNING',
                worker_id = $1,
                gpu_info = COALESCE($2, r.gpu_info),
                lease_expires_at = $3,
                started_at = COALESCE(r.started_at, NOW()),
                updated_at = NOW()
            FROM next_run
            WHERE r.run_id = next_run.run_id
            RETURNING r.run_id
            "#,
        )
        .bind(worker_id)
        .bind(gpu_info)
        .bind(lease_until)
        .bind(supported_archs)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("认领训练任务失败", e))?;

        match claimed_id {
            Some(id) => self.get_training_run(id).await,
            None => Ok(None),
        }
    }

    pub async fn append_training_run_event(
        &self,
        run_id: Uuid,
        ev: &TrainingRunEventInput,
        lease_seconds: i64,
    ) -> Result<String, CatalogError> {
        let existing = self
            .get_training_run(run_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到训练任务: {run_id}")))?;

        let mut hist: Vec<Value> = existing
            .metrics_history
            .as_array()
            .cloned()
            .unwrap_or_default();
        if let Some(ref pt) = ev.epoch_point {
            if let Some(ep) = pt.get("epoch").and_then(Value::as_i64) {
                hist.retain(|item| item.get("epoch").and_then(Value::as_i64) != Some(ep));
            }
            hist.push(pt.clone());
        }

        let mut log_tail = existing.log_tail;
        if let Some(ref chunk) = ev.log_chunk
            && !chunk.is_empty()
        {
            if !log_tail.is_empty() && !log_tail.ends_with('\n') {
                log_tail.push('\n');
            }
            log_tail.push_str(chunk);
            const MAX_LOG_BYTES: usize = 49152;
            if log_tail.len() > MAX_LOG_BYTES {
                let mut cut = log_tail.len() - MAX_LOG_BYTES;
                while !log_tail.is_char_boundary(cut) {
                    cut += 1;
                }
                log_tail = log_tail[cut..].to_string();
            }
        }

        let previews_val = ev
            .preview_images
            .as_ref()
            .map(|v| serde_json::to_value(v).unwrap_or_else(|_| json!([])));
        let lease_until = Utc::now() + Duration::seconds(lease_seconds.max(600));

        let status: String = sqlx::query_scalar(
            r#"
            UPDATE cc_training_runs
            SET current_epoch = COALESCE($2, current_epoch),
                total_epochs = COALESCE($3, total_epochs),
                progress_pct = COALESCE($4, progress_pct),
                eta_seconds = COALESCE($5, eta_seconds),
                latest_train_loss = COALESCE($6, latest_train_loss),
                latest_val_loss = COALESCE($7, latest_val_loss),
                best_metric_value = COALESCE($8, best_metric_value),
                best_epoch = COALESCE($9, best_epoch),
                latest_lr = COALESCE($10, latest_lr),
                vram_used_mb = COALESCE($11, vram_used_mb),
                gpu_info = COALESCE($12, gpu_info),
                metrics_history = $13,
                preview_images = COALESCE($14, preview_images),
                log_tail = $15,
                lease_expires_at = $16,
                updated_at = NOW()
            WHERE run_id = $1
            RETURNING status
            "#,
        )
        .bind(run_id)
        .bind(ev.current_epoch)
        .bind(ev.total_epochs)
        .bind(ev.progress_pct.map(|p| p.clamp(0.0, 99.9)))
        .bind(ev.eta_seconds)
        .bind(ev.train_loss)
        .bind(ev.val_loss)
        .bind(ev.best_metric_value.or(ev.primary_metric_value))
        .bind(ev.best_epoch)
        .bind(ev.lr)
        .bind(ev.vram_used_mb)
        .bind(ev.gpu_info.as_deref())
        .bind(Value::Array(hist))
        .bind(previews_val)
        .bind(log_tail)
        .bind(lease_until)
        .fetch_one(self.pool())
        .await
        .map_err(|e| db_err("更新训练实时事件失败", e))?;

        Ok(if status == "STOPPING" || status == "STOPPED" {
            "STOP".into()
        } else {
            "CONTINUE".into()
        })
    }

    pub async fn complete_training_run(
        &self,
        run_id: Uuid,
        input: &CompleteTrainingRunInput,
    ) -> Result<TrainingRun, CatalogError> {
        let existing = self
            .get_training_run(run_id)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到训练任务: {run_id}")))?;

        let final_status = match input.status.trim().to_ascii_uppercase().as_str() {
            "COMPLETED" => "COMPLETED",
            "STOPPED" => "STOPPED",
            _ => "FAILED",
        };
        let mut log_tail = existing.log_tail;
        if let Some(ref chunk) = input.log_chunk
            && !chunk.is_empty()
        {
            if !log_tail.is_empty() && !log_tail.ends_with('\n') {
                log_tail.push('\n');
            }
            log_tail.push_str(chunk);
        }
        let previews_val = input
            .preview_images
            .as_ref()
            .map(|v| serde_json::to_value(v).unwrap_or_else(|_| json!([])));

        let best_val = input.best_metric_value.or(existing.best_metric_value);
        sqlx::query(
            r#"
            UPDATE cc_training_runs
            SET status = $2,
                progress_pct = CASE WHEN $2 = 'COMPLETED' THEN 100.0 ELSE progress_pct END,
                best_metric_value = COALESCE($3, best_metric_value),
                best_epoch = COALESCE($4, best_epoch),
                latest_train_loss = COALESCE($5, latest_train_loss),
                latest_val_loss = COALESCE($6, latest_val_loss),
                eval_report = COALESCE($7, eval_report),
                preview_images = COALESCE($8, preview_images),
                best_checkpoint_path = COALESCE($9, best_checkpoint_path),
                last_checkpoint_path = COALESCE($10, last_checkpoint_path),
                onnx_path = COALESCE($11, onnx_path),
                weights_sha256 = COALESCE($12, weights_sha256),
                log_tail = $13,
                error_message = $14,
                eta_seconds = 0,
                lease_expires_at = NULL,
                finished_at = NOW(),
                updated_at = NOW()
            WHERE run_id = $1
            "#,
        )
        .bind(run_id)
        .bind(final_status)
        .bind(best_val)
        .bind(input.best_epoch)
        .bind(input.latest_train_loss)
        .bind(input.latest_val_loss)
        .bind(input.eval_report.as_ref())
        .bind(previews_val)
        .bind(input.best_checkpoint_path.as_deref())
        .bind(input.last_checkpoint_path.as_deref())
        .bind(input.onnx_path.as_deref())
        .bind(input.weights_sha256.as_deref())
        .bind(log_tail)
        .bind(input.error_message.as_deref())
        .execute(self.pool())
        .await
        .map_err(|e| db_err("完成训练实验状态写入失败", e))?;

        if final_status == "COMPLETED"
            && let Some(val) = best_val
        {
            sqlx::query(
                r#"
                UPDATE cc_training_projects
                SET best_run_id = CASE
                        WHEN best_metric_value IS NULL OR $3 >= best_metric_value THEN $2
                        ELSE best_run_id
                    END,
                    best_metric_name = $4,
                    best_metric_value = CASE
                        WHEN best_metric_value IS NULL OR $3 >= best_metric_value THEN $3
                        ELSE best_metric_value
                    END,
                    updated_at = NOW()
                WHERE training_project_id = $1
                "#,
            )
            .bind(existing.training_project_id)
            .bind(run_id)
            .bind(val)
            .bind(&existing.primary_metric_name)
            .execute(self.pool())
            .await
            .map_err(|e| db_err("同步模型项目最优精度指标失败", e))?;
        }

        self.get_training_run(run_id)
            .await?
            .ok_or_else(|| CatalogError::Internal("完成训练后读取记录失败".into()))
    }

    // =========================================================================
    // 4. 已发布 AI 模型注册表 (cc_ai_models) 与全图解译任务 (cc_ai_inference_jobs)
    // =========================================================================

    fn map_ai_model_row(row: &sqlx::postgres::PgRow) -> AiModelRecord {
        AiModelRecord {
            model_id: row.get("model_id"),
            code: row.get("code"),
            version: row.get("version"),
            name: row.get("name"),
            description: row.get("description"),
            source_kind: row.get("source_kind"),
            task_type: row.get("task_type"),
            arch_id: row.get("arch_id"),
            training_project_id: row.get("training_project_id"),
            training_project_code: row.try_get("training_project_code").unwrap_or(None),
            training_run_id: row.get("training_run_id"),
            training_run_number: row.try_get("training_run_number").unwrap_or(None),
            sample_set_id: row.get("sample_set_id"),
            input_spec: row.get("input_spec"),
            label_classes: parse_label_classes_json(row.get("label_classes")),
            metrics_summary: row.get("metrics_summary"),
            weights_path: row.get("weights_path"),
            onnx_path: row.get("onnx_path"),
            weights_sha256: row.get("weights_sha256"),
            status: row.get("status"),
            is_public: row.get("is_public"),
            published_by: row.get("published_by"),
            published_at: row.get("published_at"),
            updated_at: row.get("updated_at"),
        }
    }

    pub async fn list_ai_models(
        &self,
        task_type: Option<&str>,
        include_archived: bool,
        viewer_username: Option<&str>,
        is_admin: bool,
    ) -> Result<Vec<AiModelRecord>, CatalogError> {
        let viewer = viewer_username.unwrap_or("").trim();
        let rows = sqlx::query(
            r#"
            SELECT m.*,
                   tp.code AS training_project_code,
                   r.run_number AS training_run_number
            FROM cc_ai_models m
            LEFT JOIN cc_training_projects tp ON tp.training_project_id = m.training_project_id
            LEFT JOIN cc_training_runs r ON r.run_id = m.training_run_id
            WHERE ($1::text IS NULL OR m.task_type = $1 OR m.task_type = 'foundation')
              AND ($2 = TRUE OR m.status = 'ACTIVE')
              AND (
                  m.source_kind = 'BUILTIN'
                  OR m.is_public = TRUE
                  OR $3 = TRUE
                  OR ($4::text <> '' AND m.published_by = $4)
              )
            ORDER BY CASE m.source_kind WHEN 'TRAINED' THEN 0 ELSE 1 END, m.published_at DESC
            "#,
        )
        .bind(task_type.filter(|t| !t.trim().is_empty() && *t != "all"))
        .bind(include_archived)
        .bind(is_admin)
        .bind(viewer)
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询已发布 AI 模型列表失败", e))?;

        Ok(rows.iter().map(Self::map_ai_model_row).collect())
    }

    pub async fn get_ai_model(&self, id_or_code: &str) -> Result<Option<AiModelRecord>, CatalogError> {
        let parsed_uuid = Uuid::parse_str(id_or_code.trim()).ok();
        let (code_part, ver_opt) = if let Some((c, v)) = id_or_code.trim().rsplit_once(':') {
            (c, Some(v))
        } else {
            (id_or_code.trim(), None)
        };
        let row = sqlx::query(
            r#"
            SELECT m.*,
                   tp.code AS training_project_code,
                   r.run_number AS training_run_number
            FROM cc_ai_models m
            LEFT JOIN cc_training_projects tp ON tp.training_project_id = m.training_project_id
            LEFT JOIN cc_training_runs r ON r.run_id = m.training_run_id
            WHERE ($1::uuid IS NOT NULL AND m.model_id = $1)
               OR (m.code = $2 AND ($3::text IS NULL OR m.version = $3))
            ORDER BY m.published_at DESC
            LIMIT 1
            "#,
        )
        .bind(parsed_uuid)
        .bind(code_part)
        .bind(ver_opt)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("查询 AI 模型详情失败", e))?;

        Ok(row.as_ref().map(Self::map_ai_model_row))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_published_ai_model(
        &self,
        code: &str,
        version: &str,
        name: &str,
        description: Option<&str>,
        task_type: &str,
        arch_id: &str,
        training_project_id: Option<Uuid>,
        training_run_id: Option<Uuid>,
        sample_set_id: Option<Uuid>,
        input_spec: &Value,
        label_classes: &[DatasetLabelClass],
        metrics_summary: &Value,
        weights_path: &str,
        onnx_path: Option<&str>,
        weights_sha256: Option<&str>,
        is_public: bool,
        published_by: &str,
    ) -> Result<AiModelRecord, CatalogError> {
        let clean_code = normalize_resource_code(code, "model")?;
        let clean_ver = version.trim();
        let ver = if clean_ver.is_empty() { "v1.0" } else { clean_ver };
        let classes_val = serde_json::to_value(label_classes).unwrap_or_else(|_| json!([]));

        let model_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO cc_ai_models (
                code, version, name, description, source_kind,
                task_type, arch_id, training_project_id, training_run_id, sample_set_id,
                input_spec, label_classes, metrics_summary,
                weights_path, onnx_path, weights_sha256,
                status, is_public, published_by
            ) VALUES (
                $1, $2, $3, $4, 'TRAINED',
                $5, $6, $7, $8, $9,
                $10, $11, $12,
                $13, $14, $15,
                'ACTIVE', $16, $17
            )
            RETURNING model_id
            "#,
        )
        .bind(&clean_code)
        .bind(ver)
        .bind(name.trim())
        .bind(description.map(str::trim).filter(|s| !s.is_empty()))
        .bind(task_type)
        .bind(arch_id)
        .bind(training_project_id)
        .bind(training_run_id)
        .bind(sample_set_id)
        .bind(input_spec)
        .bind(classes_val)
        .bind(metrics_summary)
        .bind(weights_path)
        .bind(onnx_path)
        .bind(weights_sha256)
        .bind(is_public)
        .bind(published_by)
        .fetch_one(self.pool())
        .await
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("cc_ai_models_code_ver_uniq") {
                CatalogError::Conflict(format!("模型编码与版本号已存在: {clean_code} ({ver})"))
            } else {
                db_err("发布 AI 模型写入注册表失败", e)
            }
        })?;

        self.get_ai_model(&model_id.to_string())
            .await?
            .ok_or_else(|| CatalogError::Internal("发布模型后读取失败".into()))
    }

    pub async fn update_ai_model_status(
        &self,
        model_id: Uuid,
        status: Option<&str>,
        is_public: Option<bool>,
    ) -> Result<Option<AiModelRecord>, CatalogError> {
        let norm_status = status.map(|s| {
            if s.trim().eq_ignore_ascii_case("ARCHIVED") {
                "ARCHIVED"
            } else {
                "ACTIVE"
            }
        });
        sqlx::query(
            r#"
            UPDATE cc_ai_models
            SET status = COALESCE($2, status),
                is_public = COALESCE($3, is_public),
                updated_at = NOW()
            WHERE model_id = $1
            "#,
        )
        .bind(model_id)
        .bind(norm_status)
        .bind(is_public)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("更新 AI 模型状态失败", e))?;

        self.get_ai_model(&model_id.to_string()).await
    }

    pub async fn delete_ai_model(&self, model_id: Uuid) -> Result<bool, CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_ai_models WHERE model_id = $1 AND source_kind != 'BUILTIN'",
        )
        .bind(model_id)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("删除 AI 模型失败", e))?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn create_ai_inference_job_with_project(
        &self,
        project_id: Option<Uuid>,
        dataset_id: Uuid,
        compare_dataset_id: Option<Uuid>,
        model_id: Uuid,
        params: &Value,
        created_by: &str,
    ) -> Result<AiInferenceJob, CatalogError> {
        let run_number: i32 = if let Some(pid) = project_id {
            sqlx::query_scalar(
                "SELECT COALESCE(MAX(run_number), 0)::INT + 1 FROM cc_ai_inference_jobs WHERE project_id = $1",
            )
            .bind(pid)
            .fetch_one(self.pool())
            .await
            .map_err(|e| db_err("计算解译项目执行序号失败", e))?
        } else {
            1
        };
        let job_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO cc_ai_inference_jobs (
                project_id, run_number, dataset_id, compare_dataset_id, model_id, params, status, created_by
            ) VALUES ($1, $2, $3, $4, $5, $6, 'QUEUED', $7)
            RETURNING job_id
            "#,
        )
        .bind(project_id)
        .bind(run_number)
        .bind(dataset_id)
        .bind(compare_dataset_id)
        .bind(model_id)
        .bind(params)
        .bind(created_by)
        .fetch_one(self.pool())
        .await
        .map_err(|e| db_err("创建全图 AI 解译任务失败", e))?;

        if let Some(pid) = project_id {
            let _ = sqlx::query(
                "UPDATE cc_inference_projects SET dataset_id = COALESCE(dataset_id, $2), updated_at = NOW() WHERE project_id = $1",
            )
            .bind(pid)
            .bind(dataset_id)
            .execute(self.pool())
            .await;
        }

        self.get_ai_inference_job(job_id)
            .await?
            .ok_or_else(|| CatalogError::Internal("创建全图解译任务后读取失败".into()))
    }

    pub async fn create_ai_inference_job(
        &self,
        dataset_id: Uuid,
        compare_dataset_id: Option<Uuid>,
        model_id: Uuid,
        params: &Value,
        created_by: &str,
    ) -> Result<AiInferenceJob, CatalogError> {
        self.create_ai_inference_job_with_project(
            None,
            dataset_id,
            compare_dataset_id,
            model_id,
            params,
            created_by,
        )
        .await
    }

    fn map_ai_inference_job_row(r: &sqlx::postgres::PgRow) -> AiInferenceJob {
        AiInferenceJob {
            job_id: r.get("job_id"),
            project_id: r.try_get("project_id").ok().flatten(),
            run_number: r.try_get("run_number").unwrap_or(1),
            dataset_id: r.get("dataset_id"),
            dataset_code: r.get("dataset_code"),
            compare_dataset_id: r.get("compare_dataset_id"),
            compare_dataset_code: r.get("compare_dataset_code"),
            model_id: r.get("model_id"),
            model_code: r.get("model_code"),
            model_version: r.get("model_version"),
            model_name: r.get("model_name"),
            params: r.get("params"),
            status: r.get("status"),
            priority: r.try_get("priority").unwrap_or(0),
            worker_id: r.get("worker_id"),
            progress_pct: r.get("progress_pct"),
            processed_tiles: r.get("processed_tiles"),
            total_tiles: r.get("total_tiles"),
            detected_count: r.get("detected_count"),
            result_asset_id: r.get("result_asset_id"),
            error_message: r.get("error_message"),
            created_by: r.get("created_by"),
            started_at: r.get("started_at"),
            finished_at: r.get("finished_at"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }
    }

    pub async fn get_ai_inference_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<AiInferenceJob>, CatalogError> {
        let row = sqlx::query(
            r#"
            SELECT j.*,
                   d1.code AS dataset_code,
                   d2.code AS compare_dataset_code,
                   m.code AS model_code,
                   m.version AS model_version,
                   m.name AS model_name
            FROM cc_ai_inference_jobs j
            JOIN cc_model_datasets d1 ON d1.dataset_id = j.dataset_id
            LEFT JOIN cc_model_datasets d2 ON d2.dataset_id = j.compare_dataset_id
            JOIN cc_ai_models m ON m.model_id = j.model_id
            WHERE j.job_id = $1
            "#,
        )
        .bind(job_id)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("查询全图解译任务详情失败", e))?;

        Ok(row.as_ref().map(Self::map_ai_inference_job_row))
    }

    pub async fn list_dataset_ai_inference_jobs(
        &self,
        dataset_id: Uuid,
        limit: i64,
    ) -> Result<Vec<AiInferenceJob>, CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT j.*,
                   d1.code AS dataset_code,
                   d2.code AS compare_dataset_code,
                   m.code AS model_code,
                   m.version AS model_version,
                   m.name AS model_name
            FROM cc_ai_inference_jobs j
            JOIN cc_model_datasets d1 ON d1.dataset_id = j.dataset_id
            LEFT JOIN cc_model_datasets d2 ON d2.dataset_id = j.compare_dataset_id
            JOIN cc_ai_models m ON m.model_id = j.model_id
            WHERE j.dataset_id = $1
            ORDER BY j.created_at DESC
            LIMIT $2
            "#,
        )
        .bind(dataset_id)
        .bind(limit.clamp(1, 50))
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询数据集解译任务列表失败", e))?;

        Ok(rows.iter().map(Self::map_ai_inference_job_row).collect())
    }

    pub async fn list_dataset_inference_scene_geoms(
        &self,
        dataset_id: Uuid,
    ) -> Result<(Vec<Value>, Option<f64>), CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT ST_AsGeoJSON(i.footprint)::jsonb AS fp_json,
                   i.gsd::double precision AS gsd_m
            FROM cc_model_dataset_items di
            JOIN cc_imagery_items i
              ON i.id = di.item_id AND i.acquisition_time = di.item_acq_time
            WHERE di.dataset_id = $1
              AND i.footprint IS NOT NULL
            "#,
        )
        .bind(dataset_id)
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询数据集景轮廓与分辨率失败", e))?;

        let mut fps = Vec::with_capacity(rows.len());
        let mut gsds: Vec<f64> = Vec::new();
        for r in rows {
            if let Ok(fp) = r.try_get::<Value, _>("fp_json")
                && !fp.is_null()
            {
                fps.push(fp);
            }
            if let Ok(Some(g)) = r.try_get::<Option<f64>, _>("gsd_m")
                && g.is_finite()
                && g > 0.0
            {
                gsds.push(g);
            }
        }
        gsds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let median_gsd = if gsds.is_empty() {
            None
        } else {
            Some(gsds[gsds.len() / 2])
        };
        Ok((fps, median_gsd))
    }

    pub async fn claim_next_queued_ai_inference_job(
        &self,
        worker_id: &str,
        lease_seconds: i64,
    ) -> Result<Option<AiInferenceJob>, CatalogError> {
        let lease_until = Utc::now() + Duration::seconds(lease_seconds.max(600));
        let claimed_id: Option<Uuid> = sqlx::query_scalar(
            r#"
            WITH next_job AS (
                SELECT job_id
                FROM cc_ai_inference_jobs
                WHERE status = 'QUEUED'
                ORDER BY priority DESC, created_at ASC
                FOR UPDATE SKIP LOCKED
                LIMIT 1
            )
            UPDATE cc_ai_inference_jobs j
            SET status = 'RUNNING',
                worker_id = $1,
                lease_expires_at = $2,
                started_at = COALESCE(j.started_at, NOW()),
                updated_at = NOW()
            FROM next_job
            WHERE j.job_id = next_job.job_id
            RETURNING j.job_id
            "#,
        )
        .bind(worker_id.trim())
        .bind(lease_until)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("认领异步 AI 解译任务失败", e))?;

        match claimed_id {
            Some(id) => self.get_ai_inference_job(id).await,
            None => Ok(None),
        }
    }

    pub async fn update_ai_inference_job_progress(
        &self,
        job_id: Uuid,
        processed_tiles: i32,
        total_tiles: i32,
        detected_count: i32,
        progress_pct: f64,
        lease_seconds: i64,
    ) -> Result<String, CatalogError> {
        let lease_until = Utc::now() + Duration::seconds(lease_seconds.max(600));
        let status: String = sqlx::query_scalar(
            r#"
            UPDATE cc_ai_inference_jobs
            SET processed_tiles = GREATEST(0, $2),
                total_tiles = GREATEST(0, $3),
                detected_count = GREATEST(0, $4),
                progress_pct = $5,
                lease_expires_at = $6,
                updated_at = NOW()
            WHERE job_id = $1
            RETURNING status
            "#,
        )
        .bind(job_id)
        .bind(processed_tiles)
        .bind(total_tiles)
        .bind(detected_count)
        .bind(progress_pct.clamp(0.0, 99.9))
        .bind(lease_until)
        .fetch_one(self.pool())
        .await
        .map_err(|e| db_err("更新异步 AI 解译任务进度失败", e))?;

        Ok(if status == "STOPPING" || status == "STOPPED" {
            "STOP".into()
        } else {
            "CONTINUE".into()
        })
    }

    pub async fn request_stop_ai_inference_job(
        &self,
        job_id: Uuid,
    ) -> Result<Option<AiInferenceJob>, CatalogError> {
        sqlx::query(
            r#"
            UPDATE cc_ai_inference_jobs
            SET status = CASE
                    WHEN status = 'QUEUED' THEN 'STOPPED'
                    WHEN status = 'RUNNING' THEN 'STOPPING'
                    ELSE status
                END,
                finished_at = CASE WHEN status = 'QUEUED' THEN NOW() ELSE finished_at END,
                lease_expires_at = CASE WHEN status = 'QUEUED' THEN NULL ELSE lease_expires_at END,
                updated_at = NOW()
            WHERE job_id = $1
            "#,
        )
        .bind(job_id)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("请求中止异步 AI 解译任务失败", e))?;

        self.get_ai_inference_job(job_id).await
    }

    pub async fn reclaim_expired_ai_inference_jobs(
        &self,
    ) -> Result<Vec<(Uuid, Uuid, Option<String>, String)>, CatalogError> {
        let rows = sqlx::query(
            r#"
            UPDATE cc_ai_inference_jobs j
            SET status = 'FAILED',
                error_message = COALESCE(j.error_message, '解译容器心跳租约超时中断'),
                lease_expires_at = NULL,
                finished_at = NOW(),
                updated_at = NOW()
            FROM cc_model_datasets d
            WHERE d.dataset_id = j.dataset_id
              AND j.status IN ('RUNNING', 'STOPPING')
              AND j.lease_expires_at IS NOT NULL
              AND j.lease_expires_at < NOW() - INTERVAL '30 seconds'
            RETURNING j.job_id, j.dataset_id, d.code AS dataset_code, j.created_by
            "#,
        )
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("回收超时 AI 解译任务失败", e))?;

        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.get::<Uuid, _>("job_id"),
                    r.get::<Uuid, _>("dataset_id"),
                    r.try_get::<Option<String>, _>("dataset_code").unwrap_or(None),
                    r.get::<String, _>("created_by"),
                )
            })
            .collect())
    }

    pub async fn complete_ai_inference_job(
        &self,
        job_id: Uuid,
        status: &str,
        processed_tiles: i32,
        total_tiles: i32,
        detected_count: i32,
        result_asset_id: Option<Uuid>,
        error_message: Option<&str>,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            r#"
            UPDATE cc_ai_inference_jobs
            SET status = $2,
                progress_pct = CASE WHEN $2 = 'COMPLETED' THEN 100.0 ELSE progress_pct END,
                processed_tiles = $3,
                total_tiles = $4,
                detected_count = $5,
                result_asset_id = $6,
                error_message = $7,
                lease_expires_at = NULL,
                started_at = COALESCE(started_at, NOW()),
                finished_at = NOW(),
                updated_at = NOW()
            WHERE job_id = $1
            "#,
        )
        .bind(job_id)
        .bind(status)
        .bind(processed_tiles)
        .bind(total_tiles)
        .bind(detected_count)
        .bind(result_asset_id)
        .bind(error_message)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("更新全图解译任务完成状态失败", e))?;
        Ok(())
    }

    pub async fn delete_ai_inference_job(&self, job_id: Uuid) -> Result<bool, CatalogError> {
        let res = sqlx::query("DELETE FROM cc_ai_inference_jobs WHERE job_id = $1")
            .bind(job_id)
            .execute(self.pool())
            .await
            .map_err(|e| db_err("删除 AI 解译任务记录失败", e))?;
        Ok(res.rows_affected() > 0)
    }

    // -----------------------------------------------------------------------
    // 大规模 AI 解译矢量成果 PostGIS 空间特征库 (cc_inference_features)
    // -----------------------------------------------------------------------

    pub async fn count_inference_features(&self, asset_id: Uuid) -> Result<i64, CatalogError> {
        let cnt: i64 = sqlx::query_scalar(
            "SELECT COUNT(*)::BIGINT FROM cc_inference_features WHERE asset_id = $1",
        )
        .bind(asset_id)
        .fetch_one(self.pool())
        .await
        .map_err(|e| db_err("统计解译矢量特征数量失败", e))?;
        Ok(cnt)
    }

    /// 批量将 GeoJSON Feature 数组入库至 `cc_inference_features`（自动 ST_MakeValid + RFC 7946 CCW + 椭球面积计算）。
    pub async fn bulk_insert_inference_features(
        &self,
        asset_id: Uuid,
        dataset_id: Uuid,
        features: &[Value],
    ) -> Result<i64, CatalogError> {
        if features.is_empty() {
            return Ok(0);
        }
        let mut tx = self
            .pool()
            .begin()
            .await
            .map_err(|e| db_err("开启解译图斑入库事务失败", e))?;

        let mut inserted_total: i64 = 0;
        for chunk in features.chunks(400) {
            let mut class_ids: Vec<i32> = Vec::with_capacity(chunk.len());
            let mut class_names: Vec<Option<String>> = Vec::with_capacity(chunk.len());
            let mut confs: Vec<Option<f64>> = Vec::with_capacity(chunk.len());
            let mut geom_strs: Vec<String> = Vec::with_capacity(chunk.len());
            let mut props_list: Vec<Value> = Vec::with_capacity(chunk.len());

            for f in chunk {
                let Some(geom) = f.get("geometry") else {
                    continue;
                };
                let Ok(g_str) = serde_json::to_string(geom) else {
                    continue;
                };
                let props = f.get("properties").cloned().unwrap_or_else(|| json!({}));
                let cid = props
                    .get("class_id")
                    .or_else(|| props.get("category_id"))
                    .and_then(Value::as_i64)
                    .unwrap_or(1) as i32;
                let cname = props
                    .get("class_name")
                    .or_else(|| props.get("class"))
                    .or_else(|| props.get("label"))
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let conf = props.get("confidence").and_then(Value::as_f64);
                class_ids.push(cid);
                class_names.push(cname);
                confs.push(conf);
                geom_strs.push(g_str);
                props_list.push(props);
            }
            if geom_strs.is_empty() {
                continue;
            }
            let res = sqlx::query(
                r#"
                WITH raw_rows AS (
                    SELECT
                        cid,
                        cname,
                        conf,
                        props,
                        ST_Multi(
                            ST_CollectionExtract(
                                ST_ForcePolygonCCW(
                                    ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON(g_txt), 4326))
                                ),
                                3
                            )
                        ) AS norm_geom
                    FROM UNNEST(
                        $3::INT[],
                        $4::TEXT[],
                        $5::DOUBLE PRECISION[],
                        $6::TEXT[],
                        $7::JSONB[]
                    ) AS t(cid, cname, conf, g_txt, props)
                )
                INSERT INTO cc_inference_features (
                    asset_id, dataset_id, class_id, class_name, confidence, area_m2, geom, properties
                )
                SELECT
                    $1,
                    $2,
                    cid,
                    cname,
                    conf,
                    COALESCE(ST_Area(norm_geom::geography), 0.0),
                    norm_geom,
                    props
                FROM raw_rows
                WHERE norm_geom IS NOT NULL AND NOT ST_IsEmpty(norm_geom)
                "#,
            )
            .bind(asset_id)
            .bind(dataset_id)
            .bind(&class_ids)
            .bind(&class_names)
            .bind(&confs)
            .bind(&geom_strs)
            .bind(&props_list)
            .execute(&mut *tx)
            .await
            .map_err(|e| db_err("批量写入 cc_inference_features 失败", e))?;
            inserted_total += res.rows_affected() as i64;
        }

        tx.commit()
            .await
            .map_err(|e| db_err("提交解译图斑入库事务失败", e))?;
        Ok(inserted_total)
    }

    /// 按视口 `bbox` + 服务端 `ST_SimplifyPreserveTopology` LOD 抽稀查询图斑（命中 GiST 索引，按面积降序）。
    pub async fn query_inference_features_viewport(
        &self,
        asset_id: Uuid,
        bbox: Option<[f64; 4]>,
        simplify_deg: f64,
        strip_holes: bool,
        limit: i64,
    ) -> Result<(Vec<Value>, i64), CatalogError> {
        let lim = limit.clamp(1, 2000);
        let simp = simplify_deg.clamp(0.0, 0.05);
        let total_cnt = self.count_inference_features(asset_id).await?;
        if total_cnt == 0 {
            return Ok((Vec::new(), 0));
        }

        let (has_bbox, w, s, e, n) = match bbox {
            Some([w, s, e, n]) if w < e && s < n => (true, w, s, e, n),
            _ => (false, -180.0, -90.0, 180.0, 90.0),
        };

        let rows = sqlx::query(
            r#"
            WITH filtered AS (
                SELECT
                    feature_id,
                    class_id,
                    class_name,
                    confidence,
                    area_m2,
                    properties,
                    geom
                FROM cc_inference_features
                WHERE asset_id = $1
                  AND ($2 = FALSE OR ST_Intersects(geom, ST_MakeEnvelope($3, $4, $5, $6, 4326)))
                ORDER BY area_m2 DESC
                LIMIT $7
            ),
            lod AS (
                SELECT
                    feature_id,
                    class_id,
                    class_name,
                    confidence,
                    area_m2,
                    properties,
                    CASE
                        WHEN $9 THEN (
                            SELECT ST_Multi(ST_Collect(ST_MakePolygon(ST_ExteriorRing(d.geom))))
                            FROM ST_Dump(
                                CASE WHEN $8 > 0 THEN ST_SimplifyPreserveTopology(filtered.geom, $8) ELSE filtered.geom END
                            ) AS d
                            WHERE GeometryType(d.geom) = 'POLYGON'
                        )
                        ELSE (
                            CASE WHEN $8 > 0 THEN ST_SimplifyPreserveTopology(filtered.geom, $8) ELSE filtered.geom END
                        )
                    END AS out_geom
                FROM filtered
            )
            SELECT
                feature_id,
                class_id,
                class_name,
                confidence,
                area_m2,
                properties,
                ST_AsGeoJSON(ST_ForcePolygonCCW(out_geom), 6)::JSONB AS geom_json
            FROM lod
            WHERE out_geom IS NOT NULL AND NOT ST_IsEmpty(out_geom)
            "#,
        )
        .bind(asset_id)
        .bind(has_bbox)
        .bind(w)
        .bind(s)
        .bind(e)
        .bind(n)
        .bind(lim)
        .bind(simp)
        .bind(strip_holes)
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("视口空间查询 cc_inference_features 失败", e))?;

        let mut features = Vec::with_capacity(rows.len());
        for r in rows {
            let fid: Uuid = r.get("feature_id");
            let cid: i32 = r.get("class_id");
            let cname: Option<String> = r.try_get("class_name").ok().flatten();
            let conf: Option<f64> = r.try_get("confidence").ok().flatten();
            let area_m2: f64 = r.get("area_m2");
            let mut props: Value = r.try_get("properties").unwrap_or_else(|_| json!({}));
            let geom_json: Value = r.get("geom_json");
            if let Some(map) = props.as_object_mut() {
                map.insert("feature_id".into(), json!(fid));
                map.insert("class_id".into(), json!(cid));
                if let Some(cn) = cname {
                    map.insert("class_name".into(), json!(cn));
                }
                if let Some(cf) = conf {
                    map.insert("confidence".into(), json!(cf));
                }
                map.insert("area_m2".into(), json!((area_m2 * 100.0).round() / 100.0));
            }
            features.push(json!({
                "type": "Feature",
                "id": fid,
                "properties": props,
                "geometry": geom_json,
            }));
        }

        Ok((features, total_cnt))
    }

    /// PostGIS 原生 `ST_AsMVT` 矢量瓦片渲染（EPSG:3857 切片，支持任意标准 MVT 客户端 / QGIS / MapLibre）。
    pub async fn render_inference_asset_mvt(
        &self,
        asset_id: Uuid,
        z: i32,
        x: i32,
        y: i32,
    ) -> Result<Vec<u8>, CatalogError> {
        let tile: Option<Vec<u8>> = sqlx::query_scalar(
            r#"
            WITH bounds AS (
                SELECT ST_TileEnvelope($2, $3, $4) AS env3857
            ),
            mvtgeom AS (
                SELECT
                    f.feature_id::TEXT AS feature_id,
                    f.class_id,
                    COALESCE(f.class_name, '') AS class_name,
                    ROUND(f.area_m2::NUMERIC, 2)::DOUBLE PRECISION AS area_m2,
                    ST_AsMVTGeom(
                        ST_Transform(f.geom, 3857),
                        bounds.env3857,
                        4096,
                        64,
                        true
                    ) AS geom
                FROM cc_inference_features f, bounds
                WHERE f.asset_id = $1
                  AND f.geom && ST_Transform(bounds.env3857, 4326)
                  AND ST_Intersects(f.geom, ST_Transform(bounds.env3857, 4326))
            )
            SELECT ST_AsMVT(mvtgeom.*, 'inference', 4096, 'geom')
            FROM mvtgeom
            WHERE geom IS NOT NULL
            "#,
        )
        .bind(asset_id)
        .bind(z)
        .bind(x)
        .bind(y)
        .fetch_one(self.pool())
        .await
        .map_err(|e| db_err("生成解译矢量 MVT 瓦片失败", e))?;
        Ok(tile.unwrap_or_default())
    }

    /// 在线编辑单条解译图斑（修改类别、属性或几何边界并重算椭球面积）。
    pub async fn update_inference_feature(
        &self,
        asset_id: Uuid,
        feature_id: Uuid,
        class_id: Option<i32>,
        class_name: Option<&str>,
        geom_geojson: Option<&Value>,
        properties_patch: Option<&Value>,
    ) -> Result<Option<Value>, CatalogError> {
        let geom_str = match geom_geojson {
            Some(g) => Some(
                serde_json::to_string(g)
                    .map_err(|e| CatalogError::InvalidInput(format!("无效 GeoJSON 几何: {e}")))?,
            ),
            None => None,
        };
        let row = sqlx::query(
            r#"
            WITH next_geom AS (
                SELECT
                    CASE
                        WHEN $5::TEXT IS NOT NULL THEN ST_Multi(
                            ST_CollectionExtract(
                                ST_ForcePolygonCCW(
                                    ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($5), 4326))
                                ),
                                3
                            )
                        )
                        ELSE NULL
                    END AS g
            )
            UPDATE cc_inference_features f
            SET class_id = COALESCE($3, f.class_id),
                class_name = COALESCE($4, f.class_name),
                geom = COALESCE(ng.g, f.geom),
                area_m2 = CASE WHEN ng.g IS NOT NULL THEN COALESCE(ST_Area(ng.g::geography), f.area_m2) ELSE f.area_m2 END,
                properties = CASE WHEN $6::JSONB IS NOT NULL THEN f.properties || $6::JSONB ELSE f.properties END,
                updated_at = NOW()
            FROM next_geom ng
            WHERE f.asset_id = $1 AND f.feature_id = $2
            RETURNING
                f.feature_id,
                f.class_id,
                f.class_name,
                f.confidence,
                f.area_m2,
                f.properties,
                ST_AsGeoJSON(ST_ForcePolygonCCW(f.geom), 6)::JSONB AS geom_json
            "#,
        )
        .bind(asset_id)
        .bind(feature_id)
        .bind(class_id)
        .bind(class_name)
        .bind(geom_str.as_deref())
        .bind(properties_patch)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("更新解译图斑失败", e))?;

        Ok(row.map(|r| {
            let fid: Uuid = r.get("feature_id");
            let cid: i32 = r.get("class_id");
            let cname: Option<String> = r.try_get("class_name").ok().flatten();
            let area_m2: f64 = r.get("area_m2");
            let mut props: Value = r.try_get("properties").unwrap_or_else(|_| json!({}));
            if let Some(map) = props.as_object_mut() {
                map.insert("feature_id".into(), json!(fid));
                map.insert("class_id".into(), json!(cid));
                if let Some(cn) = cname {
                    map.insert("class_name".into(), json!(cn));
                }
                map.insert("area_m2".into(), json!((area_m2 * 100.0).round() / 100.0));
            }
            json!({
                "type": "Feature",
                "id": fid,
                "properties": props,
                "geometry": r.get::<Value, _>("geom_json"),
            })
        }))
    }

    /// 删除单条误检解译图斑并同步更新 `cc_dataset_assets.feature_count`。
    pub async fn delete_inference_feature(
        &self,
        asset_id: Uuid,
        feature_id: Uuid,
    ) -> Result<(bool, i64), CatalogError> {
        let res = sqlx::query(
            "DELETE FROM cc_inference_features WHERE asset_id = $1 AND feature_id = $2",
        )
        .bind(asset_id)
        .bind(feature_id)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("删除解译图斑失败", e))?;
        let deleted = res.rows_affected() > 0;
        let remaining = self.count_inference_features(asset_id).await?;
        if deleted {
            let _ = sqlx::query(
                "UPDATE cc_dataset_assets SET feature_count = $2 WHERE asset_id = $1",
            )
            .bind(asset_id)
            .bind(remaining as i32)
            .execute(self.pool())
            .await;
        }
        Ok((deleted, remaining))
    }

    /// 全量从 PostGIS 导出最新修编后的 RFC 7946 CCW GeoJSON Features（供 GeoJSON / GPKG / FGB 多格式下载）。
    pub async fn export_inference_features_geojson(
        &self,
        asset_id: Uuid,
    ) -> Result<Vec<Value>, CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT
                feature_id,
                class_id,
                class_name,
                confidence,
                area_m2,
                properties,
                ST_AsGeoJSON(ST_ForcePolygonCCW(geom), 6)::JSONB AS geom_json
            FROM cc_inference_features
            WHERE asset_id = $1
            ORDER BY area_m2 DESC
            "#,
        )
        .bind(asset_id)
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("导出解译矢量图斑失败", e))?;

        let mut features = Vec::with_capacity(rows.len());
        for r in rows {
            let fid: Uuid = r.get("feature_id");
            let cid: i32 = r.get("class_id");
            let cname: Option<String> = r.try_get("class_name").ok().flatten();
            let conf: Option<f64> = r.try_get("confidence").ok().flatten();
            let area_m2: f64 = r.get("area_m2");
            let mut props: Value = r.try_get("properties").unwrap_or_else(|_| json!({}));
            if let Some(map) = props.as_object_mut() {
                map.insert("feature_id".into(), json!(fid));
                map.insert("class_id".into(), json!(cid));
                if let Some(cn) = cname {
                    map.insert("class_name".into(), json!(cn));
                }
                if let Some(cf) = conf {
                    map.insert("confidence".into(), json!(cf));
                }
                map.insert("area_m2".into(), json!((area_m2 * 100.0).round() / 100.0));
            }
            features.push(json!({
                "type": "Feature",
                "id": fid,
                "properties": props,
                "geometry": r.get::<Value, _>("geom_json"),
            }));
        }
        Ok(features)
    }

    /// 手绘补画单条解译图斑并写入 PostGIS `cc_inference_features`，同步递增 `cc_dataset_assets.feature_count`。
    pub async fn insert_single_inference_feature(
        &self,
        asset_id: Uuid,
        dataset_id: Uuid,
        class_id: i32,
        class_name: Option<&str>,
        geom_geojson: &Value,
        properties: &Value,
    ) -> Result<(Value, i64), CatalogError> {
        let g_str = serde_json::to_string(geom_geojson)
            .map_err(|e| CatalogError::InvalidInput(format!("无效 GeoJSON 几何: {e}")))?;
        let row = sqlx::query(
            r#"
            WITH norm AS (
                SELECT ST_Multi(
                    ST_CollectionExtract(
                        ST_ForcePolygonCCW(
                            ST_MakeValid(ST_SetSRID(ST_GeomFromGeoJSON($5), 4326))
                        ),
                        3
                    )
                ) AS g
            )
            INSERT INTO cc_inference_features (
                asset_id, dataset_id, class_id, class_name, confidence, area_m2, geom, properties
            )
            SELECT
                $1,
                $2,
                $3,
                $4,
                1.0,
                COALESCE(ST_Area(norm.g::geography), 0.0),
                norm.g,
                $6
            FROM norm
            WHERE norm.g IS NOT NULL AND NOT ST_IsEmpty(norm.g)
            RETURNING
                feature_id,
                class_id,
                class_name,
                confidence,
                area_m2,
                properties,
                ST_AsGeoJSON(ST_ForcePolygonCCW(geom), 6)::JSONB AS geom_json
            "#,
        )
        .bind(asset_id)
        .bind(dataset_id)
        .bind(class_id)
        .bind(class_name)
        .bind(&g_str)
        .bind(properties)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("写入手绘解译图斑失败", e))?
        .ok_or_else(|| CatalogError::InvalidInput("多边形几何无效或面积为空".into()))?;

        let total = self.count_inference_features(asset_id).await?;
        let _ = sqlx::query("UPDATE cc_dataset_assets SET feature_count = $2 WHERE asset_id = $1")
            .bind(asset_id)
            .bind(total as i32)
            .execute(self.pool())
            .await;

        let fid: Uuid = row.get("feature_id");
        let cid: i32 = row.get("class_id");
        let cname: Option<String> = row.try_get("class_name").ok().flatten();
        let area_m2: f64 = row.get("area_m2");
        let mut props: Value = row.try_get("properties").unwrap_or_else(|_| json!({}));
        if let Some(map) = props.as_object_mut() {
            map.insert("feature_id".into(), json!(fid));
            map.insert("class_id".into(), json!(cid));
            if let Some(cn) = cname {
                map.insert("class_name".into(), json!(cn));
            }
            map.insert("area_m2".into(), json!((area_m2 * 100.0).round() / 100.0));
        }
        let feat = json!({
            "type": "Feature",
            "id": fid,
            "properties": props,
            "geometry": row.get::<Value, _>("geom_json"),
        });
        Ok((feat, total))
    }

    // -----------------------------------------------------------------------
    // 独立一级模块「AI 解译」项目管理 (cc_inference_projects)
    // -----------------------------------------------------------------------

    fn map_inference_project_row(r: &sqlx::postgres::PgRow) -> InferenceProject {
        let raw_bbox: Option<Vec<f64>> = r.try_get("aoi_bbox").ok().flatten();
        let aoi_bbox = raw_bbox.and_then(|v| {
            if v.len() == 4 {
                Some([v[0], v[1], v[2], v[3]])
            } else {
                None
            }
        });
        InferenceProject {
            project_id: r.get("project_id"),
            code: r.get("code"),
            name: r.get("name"),
            description: r.try_get("description").ok().flatten(),
            dataset_id: r.try_get("dataset_id").ok().flatten(),
            dataset_code: r.try_get("dataset_code").ok().flatten(),
            dataset_name: r.try_get("dataset_name").ok().flatten(),
            compare_dataset_id: r.try_get("compare_dataset_id").ok().flatten(),
            compare_dataset_code: r.try_get("compare_dataset_code").ok().flatten(),
            compare_dataset_name: r.try_get("compare_dataset_name").ok().flatten(),
            default_model_id: r.try_get("default_model_id").ok().flatten(),
            default_model_name: r.try_get("default_model_name").ok().flatten(),
            default_model_version: r.try_get("default_model_version").ok().flatten(),
            aoi_mode: r.get("aoi_mode"),
            aoi_bbox,
            run_count: r.try_get("run_count").unwrap_or(0),
            asset_count: r.try_get("asset_count").unwrap_or(0),
            latest_status: r.try_get("latest_status").ok().flatten(),
            created_by: r.get("created_by"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        }
    }

    pub async fn list_inference_projects(
        &self,
        username: &str,
        is_admin: bool,
        dataset_id_filter: Option<Uuid>,
        q: Option<&str>,
    ) -> Result<Vec<InferenceProject>, CatalogError> {
        let q_like = q
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.to_lowercase()));
        let rows = sqlx::query(
            r#"
            SELECT
                p.project_id,
                p.code,
                p.name,
                p.description,
                p.dataset_id,
                d1.code AS dataset_code,
                d1.name AS dataset_name,
                p.compare_dataset_id,
                d2.code AS compare_dataset_code,
                d2.name AS compare_dataset_name,
                p.default_model_id,
                m.name AS default_model_name,
                m.version AS default_model_version,
                p.aoi_mode,
                p.aoi_bbox,
                (SELECT COUNT(*)::BIGINT FROM cc_ai_inference_jobs j WHERE j.project_id = p.project_id) AS run_count,
                (SELECT COUNT(*)::BIGINT FROM cc_dataset_assets a WHERE a.inference_project_id = p.project_id) AS asset_count,
                (SELECT j.status FROM cc_ai_inference_jobs j WHERE j.project_id = p.project_id ORDER BY j.created_at DESC LIMIT 1) AS latest_status,
                p.created_by,
                p.created_at,
                p.updated_at
            FROM cc_inference_projects p
            LEFT JOIN cc_model_datasets d1 ON d1.dataset_id = p.dataset_id
            LEFT JOIN cc_model_datasets d2 ON d2.dataset_id = p.compare_dataset_id
            LEFT JOIN cc_ai_models m ON m.model_id = p.default_model_id
            WHERE ($1 = TRUE OR p.created_by = $2)
              AND ($3::UUID IS NULL OR p.dataset_id = $3 OR p.compare_dataset_id = $3)
              AND (
                    $4::TEXT IS NULL
                    OR LOWER(p.name) LIKE $4
                    OR LOWER(p.code) LIKE $4
                    OR LOWER(COALESCE(d1.name, '')) LIKE $4
                    OR LOWER(COALESCE(p.description, '')) LIKE $4
                  )
            ORDER BY p.updated_at DESC, p.created_at DESC
            LIMIT 200
            "#,
        )
        .bind(is_admin)
        .bind(username)
        .bind(dataset_id_filter)
        .bind(q_like.as_deref())
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询 AI 解译项目列表失败", e))?;

        Ok(rows.iter().map(Self::map_inference_project_row).collect())
    }

    pub async fn get_inference_project(
        &self,
        id_or_code: &str,
    ) -> Result<Option<InferenceProject>, CatalogError> {
        let trimmed = id_or_code.trim();
        let by_uuid = Uuid::parse_str(trimmed).ok();
        let row = sqlx::query(
            r#"
            SELECT
                p.project_id,
                p.code,
                p.name,
                p.description,
                p.dataset_id,
                d1.code AS dataset_code,
                d1.name AS dataset_name,
                p.compare_dataset_id,
                d2.code AS compare_dataset_code,
                d2.name AS compare_dataset_name,
                p.default_model_id,
                m.name AS default_model_name,
                m.version AS default_model_version,
                p.aoi_mode,
                p.aoi_bbox,
                (SELECT COUNT(*)::BIGINT FROM cc_ai_inference_jobs j WHERE j.project_id = p.project_id) AS run_count,
                (SELECT COUNT(*)::BIGINT FROM cc_dataset_assets a WHERE a.inference_project_id = p.project_id) AS asset_count,
                (SELECT j.status FROM cc_ai_inference_jobs j WHERE j.project_id = p.project_id ORDER BY j.created_at DESC LIMIT 1) AS latest_status,
                p.created_by,
                p.created_at,
                p.updated_at
            FROM cc_inference_projects p
            LEFT JOIN cc_model_datasets d1 ON d1.dataset_id = p.dataset_id
            LEFT JOIN cc_model_datasets d2 ON d2.dataset_id = p.compare_dataset_id
            LEFT JOIN cc_ai_models m ON m.model_id = p.default_model_id
            WHERE ($1::UUID IS NOT NULL AND p.project_id = $1)
               OR LOWER(p.code) = LOWER($2)
            LIMIT 1
            "#,
        )
        .bind(by_uuid)
        .bind(trimmed)
        .fetch_optional(self.pool())
        .await
        .map_err(|e| db_err("查询 AI 解译项目详情失败", e))?;

        Ok(row.as_ref().map(Self::map_inference_project_row))
    }

    pub async fn create_inference_project(
        &self,
        input: &CreateInferenceProjectInput,
    ) -> Result<InferenceProject, CatalogError> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(CatalogError::InvalidInput("解译项目名称不能为空".into()));
        }
        let code = normalize_resource_code(
            input.code.as_deref().unwrap_or(name),
            "inf-proj",
        )?;
        let aoi_mode = match input.aoi_mode.as_deref().unwrap_or("viewport") {
            "custom_bbox" => "custom_bbox",
            "full_dataset" => "full_dataset",
            _ => "viewport",
        };
        let bbox_vec: Option<Vec<f64>> = input.aoi_bbox.map(|b| b.to_vec());
        let project_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO cc_inference_projects (
                code, name, description, dataset_id, compare_dataset_id,
                default_model_id, aoi_mode, aoi_bbox, created_by
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            RETURNING project_id
            "#,
        )
        .bind(&code)
        .bind(name)
        .bind(input.description.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        .bind(input.dataset_id)
        .bind(input.compare_dataset_id)
        .bind(input.default_model_id)
        .bind(aoi_mode)
        .bind(bbox_vec)
        .bind(&input.created_by)
        .fetch_one(self.pool())
        .await
        .map_err(|e| {
            let msg = e.to_string();
            if msg.contains("cc_inference_projects_code_key") {
                CatalogError::Conflict(format!("解译项目编码已存在: {code}"))
            } else {
                db_err("创建 AI 解译项目失败", e)
            }
        })?;

        self.get_inference_project(&project_id.to_string())
            .await?
            .ok_or_else(|| CatalogError::Internal("创建解译项目后读取失败".into()))
    }

    pub async fn update_inference_project(
        &self,
        project_id: Uuid,
        input: &UpdateInferenceProjectInput,
    ) -> Result<Option<InferenceProject>, CatalogError> {
        let cur = match self.get_inference_project(&project_id.to_string()).await? {
            Some(p) => p,
            None => return Ok(None),
        };
        let next_name = input
            .name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&cur.name);
        let next_desc = match &input.description {
            Some(d) => {
                let t = d.trim();
                if t.is_empty() { None } else { Some(t.to_string()) }
            }
            None => cur.description.clone(),
        };
        let next_ds = input.dataset_id.or(cur.dataset_id);
        let next_cmp = match input.compare_dataset_id {
            Some(v) => v,
            None => cur.compare_dataset_id,
        };
        let next_model = match input.default_model_id {
            Some(v) => v,
            None => cur.default_model_id,
        };
        let next_mode = input.aoi_mode.as_deref().unwrap_or(&cur.aoi_mode);
        let next_bbox: Option<Vec<f64>> = match input.aoi_bbox {
            Some(opt) => opt.map(|b| b.to_vec()),
            None => cur.aoi_bbox.map(|b| b.to_vec()),
        };

        sqlx::query(
            r#"
            UPDATE cc_inference_projects
            SET name = $2,
                description = $3,
                dataset_id = $4,
                compare_dataset_id = $5,
                default_model_id = $6,
                aoi_mode = $7,
                aoi_bbox = $8,
                updated_at = NOW()
            WHERE project_id = $1
            "#,
        )
        .bind(project_id)
        .bind(next_name)
        .bind(next_desc.as_deref())
        .bind(next_ds)
        .bind(next_cmp)
        .bind(next_model)
        .bind(next_mode)
        .bind(next_bbox)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("更新 AI 解译项目失败", e))?;

        self.get_inference_project(&project_id.to_string()).await
    }

    pub async fn delete_inference_project(&self, project_id: Uuid) -> Result<bool, CatalogError> {
        let res = sqlx::query("DELETE FROM cc_inference_projects WHERE project_id = $1")
            .bind(project_id)
            .execute(self.pool())
            .await
            .map_err(|e| db_err("删除 AI 解译项目失败", e))?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn list_user_ai_inference_jobs(
        &self,
        username: &str,
        is_admin: bool,
        dataset_id_filter: Option<Uuid>,
        limit: i64,
    ) -> Result<Vec<AiInferenceJob>, CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT j.*,
                   d1.code AS dataset_code,
                   d2.code AS compare_dataset_code,
                   m.code AS model_code,
                   m.version AS model_version,
                   m.name AS model_name
            FROM cc_ai_inference_jobs j
            JOIN cc_model_datasets d1 ON d1.dataset_id = j.dataset_id
            LEFT JOIN cc_model_datasets d2 ON d2.dataset_id = j.compare_dataset_id
            JOIN cc_ai_models m ON m.model_id = j.model_id
            WHERE ($1 = TRUE OR j.created_by = $2)
              AND ($3::UUID IS NULL OR j.dataset_id = $3 OR j.compare_dataset_id = $3)
            ORDER BY j.created_at DESC
            LIMIT $4
            "#,
        )
        .bind(is_admin)
        .bind(username)
        .bind(dataset_id_filter)
        .bind(limit.clamp(1, 200))
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询用户 AI 解译任务列表失败", e))?;

        Ok(rows.iter().map(Self::map_ai_inference_job_row).collect())
    }

    pub async fn list_project_ai_inference_jobs(
        &self,
        project_id: Uuid,
        limit: i64,
    ) -> Result<Vec<AiInferenceJob>, CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT j.*,
                   d1.code AS dataset_code,
                   d2.code AS compare_dataset_code,
                   m.code AS model_code,
                   m.version AS model_version,
                   m.name AS model_name
            FROM cc_ai_inference_jobs j
            JOIN cc_model_datasets d1 ON d1.dataset_id = j.dataset_id
            LEFT JOIN cc_model_datasets d2 ON d2.dataset_id = j.compare_dataset_id
            JOIN cc_ai_models m ON m.model_id = j.model_id
            WHERE j.project_id = $1
            ORDER BY j.created_at DESC
            LIMIT $2
            "#,
        )
        .bind(project_id)
        .bind(limit.clamp(1, 100))
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询解译项目任务历史失败", e))?;

        Ok(rows.iter().map(Self::map_ai_inference_job_row).collect())
    }

    pub async fn list_active_compute_training_runs(
        &self,
        username: Option<&str>,
        is_admin: bool,
        limit: i64,
    ) -> Result<Vec<TrainingRun>, CatalogError> {
        let rows = sqlx::query(
            r#"
            SELECT r.*, tp.code AS training_project_code, tp.name AS training_project_name
            FROM cc_training_runs r
            JOIN cc_training_projects tp ON tp.training_project_id = r.training_project_id
            WHERE r.status IN ('RUNNING', 'STOPPING', 'QUEUED')
              AND ($1 = TRUE OR ($2::TEXT IS NOT NULL AND r.created_by = $2))
            ORDER BY
              CASE r.status
                WHEN 'RUNNING' THEN 0
                WHEN 'STOPPING' THEN 1
                ELSE 2
              END,
              r.priority DESC,
              r.created_at ASC
            LIMIT $3
            "#,
        )
        .bind(is_admin)
        .bind(username)
        .bind(limit.clamp(1, 200))
        .fetch_all(self.pool())
        .await
        .map_err(|e| db_err("查询活跃训练任务队列失败", e))?;

        Ok(rows.iter().map(Self::map_training_run_row).collect())
    }

    pub async fn adjust_compute_task_priority(
        &self,
        kind: &str,
        id: Uuid,
        action: &str,
        explicit_priority: Option<i32>,
    ) -> Result<i32, CatalogError> {
        let is_inference = match kind {
            "inference" => true,
            "training" => false,
            _ => {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的算力任务类型: {kind}"
                )));
            }
        };

        let row: Option<(String, i32)> = if is_inference {
            sqlx::query_as("SELECT status, priority FROM cc_ai_inference_jobs WHERE job_id = $1")
                .bind(id)
                .fetch_optional(self.pool())
                .await
                .map_err(|e| db_err("查询解译任务优先级失败", e))?
        } else {
            sqlx::query_as("SELECT status, priority FROM cc_training_runs WHERE run_id = $1")
                .bind(id)
                .fetch_optional(self.pool())
                .await
                .map_err(|e| db_err("查询训练任务优先级失败", e))?
        };

        let Some((status, cur_prio)) = row else {
            return Err(CatalogError::NotFound("未找到目标算力任务".into()));
        };
        if status != "QUEUED" {
            return Err(CatalogError::InvalidInput(
                "仅排队等待中 (QUEUED) 的任务支持调整调度优先级".into(),
            ));
        }

        let new_prio = match action {
            "top" => {
                let max_prio: i32 = if is_inference {
                    sqlx::query_scalar(
                        "SELECT COALESCE(MAX(priority), 0) FROM cc_ai_inference_jobs WHERE status = 'QUEUED' AND job_id <> $1",
                    )
                    .bind(id)
                    .fetch_one(self.pool())
                    .await
                    .map_err(|e| db_err("查询最高解译优先级失败", e))?
                } else {
                    sqlx::query_scalar(
                        "SELECT COALESCE(MAX(priority), 0) FROM cc_training_runs WHERE status = 'QUEUED' AND run_id <> $1",
                    )
                    .bind(id)
                    .fetch_one(self.pool())
                    .await
                    .map_err(|e| db_err("查询最高训练优先级失败", e))?
                };
                if cur_prio > max_prio {
                    cur_prio
                } else {
                    (max_prio + 10).clamp(-1000, 1000)
                }
            }
            "up" => (cur_prio + 10).clamp(-1000, 1000),
            "down" => (cur_prio - 10).clamp(-1000, 1000),
            "reset" => 0,
            "set" => explicit_priority.unwrap_or(0).clamp(-1000, 1000),
            _ => {
                return Err(CatalogError::InvalidInput(format!(
                    "不支持的优先级调整动作: {action}"
                )));
            }
        };

        if is_inference {
            sqlx::query(
                "UPDATE cc_ai_inference_jobs SET priority = $1, updated_at = NOW() WHERE job_id = $2 AND status = 'QUEUED'",
            )
            .bind(new_prio)
            .bind(id)
            .execute(self.pool())
            .await
            .map_err(|e| db_err("更新解译任务优先级失败", e))?;
        } else {
            sqlx::query(
                "UPDATE cc_training_runs SET priority = $1, updated_at = NOW() WHERE run_id = $2 AND status = 'QUEUED'",
            )
            .bind(new_prio)
            .bind(id)
            .execute(self.pool())
            .await
            .map_err(|e| db_err("更新训练任务优先级失败", e))?;
        }

        Ok(new_prio)
    }

    pub async fn set_asset_inference_project(
        &self,
        asset_id: Uuid,
        project_id: Uuid,
    ) -> Result<(), CatalogError> {
        sqlx::query(
            "UPDATE cc_dataset_assets SET inference_project_id = $2 WHERE asset_id = $1",
        )
        .bind(asset_id)
        .bind(project_id)
        .execute(self.pool())
        .await
        .map_err(|e| db_err("关联解译资产至解译项目失败", e))?;
        Ok(())
    }
}
