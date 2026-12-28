use std::{
    collections::HashMap,
    io::{Cursor, Read as _, Write as _},
    path::{Component, Path, PathBuf},
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use catalog_core::{
    AiWorkerHeartbeatInput, CatalogError, CompleteTrainingRunInput, CreateSampleSetRecordInput,
    CreateTrainingProjectInput, CreateTrainingRunInput, DatasetGridCell, DatasetLabelClass,
    DatasetSampleFeature, PublishTrainingRunInput, SampleSet, TrainingRunEventInput,
    UpdateTrainingProjectInput, UpsertDatasetAssetInput, UpsertSampleSetGrantInput, hex_encode,
    merge_remote_sensing_architectures, normalize_resource_code, scan_shared_model_plugin_specs,
};
use catalog_tile::{
    OutputTileFormat, RasterStyleSpec, colorize_sample_mask_png, mask_png_contains_index,
    rasterize_grid_patch_boundary_mask_png, rasterize_grid_patch_mask_png,
    render_mosaic_window_in_process, render_raw_multiband_geotiff_patch,
    render_tiff_patch_preview_png,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    ApiError, AppState, authorize_dataset_access, authorize_sample_project_access,
    compute_sliding_windows_for_cell, extract_obb_four_corners_wgs84, require_repo,
    try_resolve_request_principal, verify_authenticated_write_user, verify_machine_or_admin,
};

const TRAIN_HEARTBEAT_LEASE_SECS: i64 = 90;
const TRAIN_TOKEN_TTL_SECS: i64 = 86400;

pub(crate) fn build_training_routes() -> Router<AppState> {
    let weights_upload_route = Router::new()
        .route(
            "/api/v1/training/runs/{run_id}/upload-weights",
            post(api_upload_training_run_weights),
        )
        .layer(DefaultBodyLimit::max(512 * 1024 * 1024));

    Router::new()
        .route(
            "/api/v1/training/architectures",
            get(api_list_training_architectures),
        )
        .route("/api/v1/training/workers", get(api_list_ai_workers))
        .route(
            "/api/v1/training/workers/heartbeat",
            post(api_ai_worker_heartbeat),
        )
        .route(
            "/api/v1/training/workers/offline",
            post(api_ai_worker_offline),
        )
        .route(
            "/api/v1/training/workers/claim",
            post(api_claim_training_run),
        )
        // 样本集（Sample Sets）生成、查询、授权管理与下载
        .route(
            "/api/v1/model/sample-projects/{project_code_or_id}/sample-sets",
            post(api_generate_sample_set_from_project),
        )
        .route("/api/v1/model/sample-sets", get(api_list_sample_sets))
        .route(
            "/api/v1/model/sample-sets/{id_or_code}",
            get(api_get_sample_set)
                .patch(api_update_sample_set)
                .delete(api_delete_sample_set),
        )
        .route(
            "/api/v1/model/sample-sets/{id_or_code}/grants",
            get(api_list_sample_set_grants).post(api_upsert_sample_set_grant),
        )
        .route(
            "/api/v1/model/sample-sets/{id_or_code}/grants/{grant_id}",
            delete(api_delete_sample_set_grant),
        )
        .route(
            "/api/v1/model/sample-sets/{id_or_code}/download.zip",
            get(api_download_sample_set_zip),
        )
        .route(
            "/api/v1/model/sample-sets/{id_or_code}/browse",
            get(api_browse_sample_set),
        )
        .route(
            "/api/v1/model/sample-sets/{id_or_code}/file",
            get(api_get_sample_set_file),
        )
        // 模型训练项目与实验运行
        .route(
            "/api/v1/training/projects",
            get(api_list_training_projects).post(api_create_training_project),
        )
        .route(
            "/api/v1/training/projects/{code_or_id}",
            get(api_get_training_project)
                .patch(api_update_training_project)
                .delete(api_delete_training_project),
        )
        .route(
            "/api/v1/training/projects/{code_or_id}/runs",
            get(api_list_training_runs).post(api_create_training_run),
        )
        .route(
            "/api/v1/training/runs/{run_id}",
            get(api_get_training_run).delete(api_delete_training_run),
        )
        .route(
            "/api/v1/training/runs/{run_id}/stop",
            post(api_stop_training_run),
        )
        .route(
            "/api/v1/training/runs/{run_id}/events",
            post(api_report_training_run_event),
        )
        .route(
            "/api/v1/training/runs/{run_id}/complete",
            post(api_complete_training_run),
        )
        .route(
            "/api/v1/training/runs/{run_id}/previews/{filename}",
            get(api_get_training_run_preview),
        )
        .route(
            "/api/v1/training/runs/{run_id}/publish",
            post(api_publish_training_run_model),
        )
        // 已发布 AI 模型库与数据集全图解译
        .route("/api/v1/ai-models", get(api_list_ai_models))
        .route(
            "/api/v1/ai-models/{id_or_code}",
            get(api_get_ai_model)
                .patch(api_update_ai_model)
                .delete(api_delete_ai_model),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/ai-infer",
            post(api_run_dataset_ai_inference),
        )
        .merge(weights_upload_route)
}

pub(crate) fn resolve_safe_shared_subpath(
    base_dir: &Path,
    rel: &str,
) -> Result<PathBuf, CatalogError> {
    let trimmed = rel.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return Err(CatalogError::InvalidInput("共享存储子路径不能为空".into()));
    }
    let rel_path = Path::new(trimmed);
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(CatalogError::InvalidInput(format!(
                    "非法的共享存储相对路径: {rel}"
                )));
            }
        }
    }
    Ok(base_dir.join(rel_path))
}

fn compute_dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(meta) = entry.metadata() {
                if meta.is_dir() {
                    total += compute_dir_size_bytes(&p);
                } else if meta.is_file() {
                    total += meta.len();
                }
            }
        }
    }
    total
}

fn verify_worker_or_run_lease(
    headers: &HeaderMap,
    state: &AppState,
    run_id: Uuid,
    lease_token_opt: Option<&str>,
) -> Result<(), CatalogError> {
    let now_unix = Utc::now().timestamp();
    if let Some(tok) = lease_token_opt.map(str::trim).filter(|s| !s.is_empty())
        && state
            .lease_signer
            .verify(tok, run_id, "train_run", now_unix)
            .is_ok()
    {
        return Ok(());
    }
    if let Some(auth_val) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        && let Some(bearer) = auth_val.trim().strip_prefix("Bearer ")
    {
        let token = bearer.trim();
        if !state.auth_token.is_empty() && token == state.auth_token.as_ref() {
            return Ok(());
        }
        if state
            .lease_signer
            .verify(token, run_id, "train_run", now_unix)
            .is_ok()
        {
            return Ok(());
        }
    }
    Err(CatalogError::Unauthorized(
        "缺少有效的训练容器 Bearer Token 或任务租约令牌 (lease_token)".into(),
    ))
}

async fn require_authenticated_training_user(
    headers: &HeaderMap,
    state: &AppState,
) -> Result<crate::Principal, CatalogError> {
    try_resolve_request_principal(headers, state)
        .await?
        .ok_or_else(|| CatalogError::Unauthorized("模型训练模块需登录账号后方可访问".into()))
}

async fn load_authorized_training_project(
    repo: &catalog_storage::CatalogRepository,
    code_or_id: &str,
    principal: &crate::Principal,
) -> Result<catalog_core::TrainingProject, CatalogError> {
    let proj = repo
        .get_training_project(code_or_id, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到模型训练项目: {code_or_id}")))?;
    if !principal.is_admin() && proj.created_by != principal.username && !proj.can_edit {
        let is_member = repo
            .is_training_project_member(proj.training_project_id, &principal.username)
            .await?;
        if !is_member {
            return Err(CatalogError::Forbidden("无权访问其他用户的模型训练项目".into()));
        }
    }
    Ok(proj)
}

async fn api_list_training_architectures(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    require_authenticated_training_user(&headers, &state).await?;
    let db_specs = if let Ok(repo) = require_repo(&state) {
        repo.list_dynamic_training_architectures()
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let fs_plugin_specs = scan_shared_model_plugin_specs(&state.ai_shared_dir);
    let architectures = merge_remote_sensing_architectures(db_specs, fs_plugin_specs);
    Ok(Json(json!({
        "architectures": architectures,
        "shared_ai_dir": state.ai_shared_dir.display().to_string(),
        "plugin_dir": state.ai_shared_dir.join("model-plugins").display().to_string(),
    })))
}

async fn api_list_ai_workers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    require_authenticated_training_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let workers = repo.list_ai_workers().await?;
    let online_count = workers.iter().filter(|w| w.is_online).count();
    Ok(Json(json!({
        "online_count": online_count,
        "total_count": workers.len(),
        "workers": workers,
    })))
}

async fn api_ai_worker_heartbeat(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AiWorkerHeartbeatInput>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    if req.worker_id.trim().is_empty() {
        return Err(CatalogError::InvalidInput("worker_id 不能为空".into()).into());
    }
    let reclaimed = repo.upsert_ai_worker_heartbeat(&req).await?;
    for (rid, pid, rnum, owner) in reclaimed {
        state.realtime.emit_owner_or_admin(
            "training.run_updated",
            &owner,
            json!({
                "run_id": rid,
                "training_project_id": pid,
                "run_number": rnum,
                "status": "FAILED",
                "action": "reclaimed",
            }),
        );
    }
    state
        .realtime
        .notify_ai_worker_heartbeat(&req, req.active_run_id);
    let mut command = "IDLE";
    if let Some(active_id) = req.active_run_id
        && let Some(run) = repo.get_training_run(active_id).await?
    {
        command = if run.status == "STOPPING" || run.status == "STOPPED" {
            "STOP"
        } else {
            "CONTINUE"
        };
    }
    Ok(Json(json!({
        "ok": true,
        "command": command,
        "shared_ai_dir": state.ai_shared_dir.display().to_string(),
    })))
}

#[derive(Debug, Deserialize)]
struct AiWorkerOfflinePayload {
    worker_id: String,
}

async fn api_ai_worker_offline(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AiWorkerOfflinePayload>,
) -> Result<impl IntoResponse, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let wid = req.worker_id.trim();
    if wid.is_empty() {
        return Err(CatalogError::InvalidInput("worker_id 不能为空".into()).into());
    }
    let repo = require_repo(&state)?;
    repo.mark_ai_worker_offline(wid).await?;
    state.realtime.notify_ai_worker_offline(wid);
    Ok(Json(json!({ "ok": true, "worker_id": wid, "status": "OFFLINE" })))
}

// =============================================================================
// 1. 样本工程 -> 服务器共享目录样本集（Sample Set）生成与授权管理
// =============================================================================

#[derive(Debug, Deserialize)]
struct GenerateSampleSetPayload {
    code: Option<String>,
    name: Option<String>,
    description: Option<String>,
    /// `rgb_8bit` (默认) | `multiband_16bit`
    channel_mode: Option<String>,
    patch_size: Option<u32>,
    overlap: Option<u32>,
    skip_empty: Option<bool>,
    include_boundary: Option<bool>,
    remap_contiguous: Option<bool>,
    decloud: Option<bool>,
    auto_val_split: Option<bool>,
    max_patches: Option<usize>,
    is_public: Option<bool>,
}

struct PreparedCellWindowJob {
    source_prefix: String,
    dataset_code: String,
    compare_dataset_code: Option<String>,
    gsd_m: f64,
    completed_core_boxes: Vec<[f64; 4]>,
    samples: Vec<DatasetSampleFeature>,
    cells: Vec<(DatasetGridCell, Vec<(usize, usize, [f64; 4])>, Vec<PathBuf>, Vec<PathBuf>)>,
}

async fn api_generate_sample_set_from_project(
    State(state): State<AppState>,
    AxumPath(project_code_or_id): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<GenerateSampleSetPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = repo
        .get_sample_project(&project_code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本工程: {project_code_or_id}")))?;
    let grant =
        authorize_sample_project_access(&state, repo, &proj, &headers, None, false).await?;
    if !grant.can_export_samples() && !principal.is_admin() && proj.created_by != principal.username
    {
        return Err(CatalogError::Forbidden(
            "当前账号未获授该样本工程的「样本导出/生成样本集」权限".into(),
        )
        .into());
    }

    let patch_size = req
        .patch_size
        .unwrap_or(proj.default_patch_size)
        .clamp(128, 2048);
    let max_ovl = (patch_size * 3 / 4).max(1);
    let overlap_raw = if proj.task_type == "classification" {
        req.overlap.unwrap_or(0).min(max_ovl)
    } else {
        req.overlap.unwrap_or(proj.default_overlap).min(max_ovl)
    };
    let overlap = (overlap_raw / 2) * 2;
    let skip_empty = req.skip_empty.unwrap_or(false);
    let include_boundary = req.include_boundary.unwrap_or(true);
    let remap_contiguous = req.remap_contiguous.unwrap_or(true);
    let decloud_on = req.decloud.unwrap_or(true);
    let auto_val_split = req.auto_val_split.unwrap_or(true);
    let max_patches = req.max_patches.unwrap_or(1200).clamp(1, 5000);
    let channel_mode = match req
        .channel_mode
        .as_deref()
        .unwrap_or("rgb_8bit")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "multiband_16bit" | "16bit" | "geotiff" => "multiband_16bit".to_string(),
        _ => "rgb_8bit".to_string(),
    };

    let multi_source = proj.sources.len() > 1;
    let mut source_jobs: Vec<PreparedCellWindowJob> = Vec::new();
    let mut total_planned_windows = 0usize;
    let mut effective_gsd = proj.target_gsd_m;

    for (src_idx, src) in proj.sources.iter().enumerate() {
        if total_planned_windows >= max_patches {
            break;
        }
        let (_, spec_opt) = repo
            .compute_dataset_grid_spec_full(
                &src.dataset_code,
                Some(&proj.grid_config),
                proj.target_gsd_m,
                Some(patch_size),
                Some(overlap),
            )
            .await?;
        let Some(spec) = spec_opt else {
            continue;
        };
        if effective_gsd.is_none() {
            effective_gsd = Some(spec.gsd_m);
        }
        let all_cells = repo
            .list_dataset_grid_cells_scoped(src.dataset_id, Some(proj.project_id))
            .await?;
        let completed_cells: Vec<DatasetGridCell> = all_cells
            .into_iter()
            .filter(|c| {
                let done = c.status == "COMPLETED" || c.status == "APPROVED";
                if proj.task_type == "classification" {
                    done && !c.class_ids.is_empty()
                } else {
                    done
                }
            })
            .collect();
        if completed_cells.is_empty() {
            continue;
        }

        let completed_core_boxes: Vec<[f64; 4]> =
            completed_cells.iter().map(|c| c.core_bbox).collect();
        let samples = repo
            .list_dataset_samples_scoped(src.dataset_id, Some(proj.project_id), None)
            .await?;

        let mut prepared_cells = Vec::new();
        for cell in completed_cells {
            if total_planned_windows >= max_patches {
                break;
            }
            let mut windows = if proj.task_type == "classification" {
                vec![(0usize, 0usize, cell.core_bbox)]
            } else {
                compute_sliding_windows_for_cell(&cell, spec.gsd_m, patch_size, overlap)
            };
            if total_planned_windows + windows.len() > max_patches {
                windows.truncate(max_patches - total_planned_windows);
            }
            if windows.is_empty() {
                continue;
            }
            let mut union_win = windows[0].2;
            for &(_, _, b) in &windows[1..] {
                union_win[0] = union_win[0].min(b[0]);
                union_win[1] = union_win[1].min(b[1]);
                union_win[2] = union_win[2].max(b[2]);
                union_win[3] = union_win[3].max(b[3]);
            }
            let (_, hrefs_t1) = repo
                .resolve_dataset_mosaic_window_sources(&src.dataset_code, Some(union_win))
                .await?;
            let mut paths_t1 = Vec::new();
            for h in &hrefs_t1 {
                if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
                    paths_t1.push(p);
                }
            }
            let mut paths_t2 = Vec::new();
            if proj.task_type == "change_detection"
                && let Some(ref cmp_code) = src.compare_dataset_code
            {
                let (_, hrefs_t2) = repo
                    .resolve_dataset_mosaic_window_sources(cmp_code, Some(union_win))
                    .await?;
                for h in &hrefs_t2 {
                    if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
                        paths_t2.push(p);
                    }
                }
            }
            total_planned_windows += windows.len();
            prepared_cells.push((cell, windows, paths_t1, paths_t2));
        }

        if !prepared_cells.is_empty() {
            let safe_ds: String = src
                .dataset_code
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(28)
                .collect();
            let prefix = if multi_source {
                format!("s{:02}_{safe_ds}_", src_idx + 1)
            } else {
                String::new()
            };
            source_jobs.push(PreparedCellWindowJob {
                source_prefix: prefix,
                dataset_code: src.dataset_code.clone(),
                compare_dataset_code: src.compare_dataset_code.clone(),
                gsd_m: spec.gsd_m,
                completed_core_boxes,
                samples,
                cells: prepared_cells,
            });
        }
    }

    if source_jobs.is_empty() {
        return Err(CatalogError::Conflict(
            if proj.task_type == "classification" {
                "当前场景分类工程尚无已完成且赋标签的责任格，请先完成标注后再生成样本集".into()
            } else {
                "当前样本工程尚无状态为「已完成」或「已审核」的责任格，请先完成至少 1 个责任格后再生成样本集".into()
            },
        )
        .into());
    }

    let raw_code = req
        .code
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&proj.code);
    let ss_code = normalize_resource_code(raw_code, "sampleset")?;
    let next_ver = repo.next_sample_set_version(&ss_code).await?;
    let ss_name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("{} · 样本集 v{}", proj.name, next_ver));
    let rel_storage = format!("sample-sets/{ss_code}_v{next_ver}");

    let created_ss = repo
        .create_sample_set_record(&CreateSampleSetRecordInput {
            code: ss_code.clone(),
            version: Some(next_ver),
            name: ss_name,
            description: req.description.clone().or_else(|| proj.description.clone()),
            source_project_id: Some(proj.project_id),
            source_project_code: Some(proj.code.clone()),
            source_project_name: Some(proj.name.clone()),
            task_type: proj.task_type.clone(),
            channel_mode: channel_mode.clone(),
            band_count: 3,
            band_names: vec!["R".into(), "G".into(), "B".into()],
            patch_size: patch_size as i32,
            overlap: overlap as i32,
            target_gsd_m: effective_gsd,
            label_classes: proj.label_classes.clone(),
            storage_path: rel_storage.clone(),
            is_public: req.is_public.unwrap_or(proj.is_public),
            created_by: principal.username.clone(),
        })
        .await?;

    let target_dir = resolve_safe_shared_subpath(&state.ai_shared_dir, &rel_storage)?;
    let repo_bg = repo.clone();
    let realtime_bg = state.realtime.clone();
    let ss_id = created_ss.sample_set_id;
    let proj_clone = proj.clone();
    let run_synchronously = total_planned_windows <= 32;

    state.realtime.emit_authenticated(
        "training.sample_set_updated",
        json!({
            "sample_set_id": ss_id,
            "status": "GENERATING",
        }),
    );

    let worker_fut = async move {
        let style = match RasterStyleSpec::parse_with_decloud(
            None,
            None,
            Some(if decloud_on { "1" } else { "0" }),
        ) {
            Ok(s) => s,
            Err(e) => {
                let _ = repo_bg.fail_sample_set_record(ss_id, &e.to_string()).await;
                return;
            }
        };

        let repo_prog = repo_bg.clone();
        let build_res = tokio::task::spawn_blocking(move || -> Result<(i32, i64, String, Value, Value, i32, Vec<String>), CatalogError> {
            if target_dir.exists() {
                let _ = std::fs::remove_dir_all(&target_dir);
            }
            std::fs::create_dir_all(&target_dir)
                .map_err(|e| CatalogError::Internal(format!("创建样本集共享目录失败: {e}")))?;

            let is_16bit = channel_mode == "multiband_16bit" && proj_clone.task_type != "detection";
            let img_ext = if is_16bit { "tif" } else { "png" };
            let mut detected_bands = 3usize;
            let mut detected_band_names = vec!["R".to_string(), "G".to_string(), "B".to_string()];

            let task = proj_clone.task_type.as_str();
            let classes = &proj_clone.label_classes;
            let fg_classes: Vec<&DatasetLabelClass> = if classes.iter().any(|c| c.id > 0) {
                classes.iter().filter(|c| c.id > 0).collect()
            } else {
                classes.iter().collect()
            };
            let mut class_id_to_yolo_idx: HashMap<i32, usize> = HashMap::new();
            let mut class_id_to_train_idx: HashMap<i32, i32> = HashMap::new();
            let mut train_index_to_class_id: Vec<i32> = vec![0];
            let mut class_id_to_key: HashMap<i32, String> = HashMap::new();
            let mut class_instance_counts: HashMap<String, usize> = HashMap::new();
            class_id_to_train_idx.insert(0, 0);
            for (idx, c) in fg_classes.iter().enumerate() {
                class_id_to_yolo_idx.insert(c.id, idx);
                let train_idx = (idx + 1).min(254) as i32;
                class_id_to_train_idx.insert(c.id, train_idx);
                train_index_to_class_id.push(c.id);
            }
            for c in classes {
                let safe_k: String = c
                    .key
                    .chars()
                    .map(|ch| {
                        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                            ch
                        } else {
                            '_'
                        }
                    })
                    .collect();
                class_id_to_key.insert(
                    c.id,
                    if safe_k.is_empty() {
                        format!("class_{}", c.id)
                    } else {
                        safe_k
                    },
                );
            }

            // 检测是否所有责任格都在同一 split（无显式 val），若是且开启 auto_val_split 则每 5 个窗口抽 1 个作为 val
            let has_explicit_val = source_jobs.iter().any(|sj| {
                sj.cells
                    .iter()
                    .any(|(c, _, _, _)| c.sample_split.eq_ignore_ascii_case("val"))
            });

            let mut exported_manifest = Vec::new();
            let mut coco_images = Vec::new();
            let mut coco_annotations = Vec::new();
            let mut next_coco_img_id = 1_u64;
            let mut next_coco_ann_id = 1_u64;
            let mut cd_split_lists: HashMap<String, Vec<String>> = HashMap::new();
            let mut cls_csv_lines = vec![
                "filepath,split,source_dataset,cell_code,primary_class_id,primary_class_key,all_class_ids,all_class_keys,west,south,east,north".to_string(),
            ];
            let mut split_counter: HashMap<String, i32> = HashMap::new();
            let mut global_win_seq = 0usize;

            let write_rel_file = |rel: &str, bytes: &[u8]| -> Result<(), CatalogError> {
                let full = target_dir.join(rel);
                if let Some(p) = full.parent() {
                    std::fs::create_dir_all(p).map_err(|e| {
                        CatalogError::Internal(format!("创建样本子目录失败 ({rel}): {e}"))
                    })?;
                }
                std::fs::write(&full, bytes)
                    .map_err(|e| CatalogError::Internal(format!("写入样本文件失败 ({rel}): {e}")))
            };

            for sjob in &source_jobs {
                for (cell, windows, paths_t1, paths_t2) in &sjob.cells {
                    if paths_t1.is_empty() {
                        continue;
                    }
                    if task == "change_detection" && paths_t2.is_empty() {
                        continue;
                    }
                    let multi_win = windows.len() > 1;

                    for &(sub_r, sub_c, win_bbox) in windows {
                        global_win_seq += 1;
                        let split_name = if !has_explicit_val
                            && auto_val_split
                            && total_planned_windows >= 4
                            && global_win_seq % 5 == 0
                        {
                            "val".to_string()
                        } else {
                            let s = cell.sample_split.trim().to_ascii_lowercase();
                            if s.is_empty() { "train".to_string() } else { s }
                        };

                        let [pw, ps, pe, pn] = win_bbox;
                        let base_stem = if multi_win {
                            format!(
                                "{}{}_r{sub_r:02}_c{sub_c:02}",
                                sjob.source_prefix, cell.cell_code
                            )
                        } else {
                            format!("{}{}", sjob.source_prefix, cell.cell_code)
                        };

                        if task == "classification" {
                            if cell.class_ids.is_empty() {
                                continue;
                            }
                            let primary_cid = cell.class_ids[0];
                            let primary_key = class_id_to_key
                                .get(&primary_cid)
                                .cloned()
                                .unwrap_or_else(|| format!("class_{primary_cid}"));
                            *class_instance_counts.entry(primary_key.clone()).or_insert(0) += 1;

                            let img_rel = format!("{split_name}/{primary_key}/{base_stem}.{img_ext}");
                            if is_16bit {
                                let (bc, bnames) = render_raw_multiband_geotiff_patch(
                                    paths_t1,
                                    win_bbox,
                                    patch_size,
                                    patch_size,
                                    &target_dir.join(&img_rel),
                                )?;
                                detected_bands = bc;
                                detected_band_names = bnames;
                            } else {
                                let img_png = render_mosaic_window_in_process(
                                    paths_t1,
                                    "EPSG:4326",
                                    win_bbox,
                                    patch_size,
                                    patch_size,
                                    OutputTileFormat::Png,
                                    &style,
                                )?;
                                write_rel_file(&img_rel, &img_png)?;
                            }

                            let all_ids_str = cell
                                .class_ids
                                .iter()
                                .map(ToString::to_string)
                                .collect::<Vec<_>>()
                                .join(";");
                            let all_keys_str = cell
                                .class_ids
                                .iter()
                                .map(|cid| {
                                    class_id_to_key
                                        .get(cid)
                                        .cloned()
                                        .unwrap_or_else(|| format!("class_{cid}"))
                                })
                                .collect::<Vec<_>>()
                                .join(";");
                            cls_csv_lines.push(format!(
                                "{img_rel},{split_name},{},{},{primary_cid},{primary_key},{all_ids_str},{all_keys_str},{pw:.7},{ps:.7},{pe:.7},{pn:.7}",
                                sjob.dataset_code, cell.cell_code
                            ));
                            *split_counter.entry(split_name.clone()).or_insert(0) += 1;
                            exported_manifest.push(json!({
                                "patch_id": base_stem,
                                "source_dataset": sjob.dataset_code,
                                "gsd_m": sjob.gsd_m,
                                "split": split_name,
                                "image": img_rel,
                                "class_ids": cell.class_ids,
                                "bbox_epsg4326": win_bbox,
                            }));
                            continue;
                        }

                        let window_samples: Vec<DatasetSampleFeature> = sjob
                            .samples
                            .iter()
                            .filter(|s| {
                                s.feature_kind == "ANNOTATION" && {
                                    let [sw, ss, se, sn] = s.bbox;
                                    !(se < pw || sw > pe || sn < ps || ss > pn)
                                }
                            })
                            .cloned()
                            .collect();
                        if skip_empty && window_samples.is_empty() {
                            continue;
                        }
                        for ws in &window_samples {
                            let k = class_id_to_key
                                .get(&ws.class_id)
                                .cloned()
                                .unwrap_or_else(|| format!("class_{}", ws.class_id));
                            *class_instance_counts.entry(k).or_insert(0) += 1;
                        }

                        let neighbor_completed: Vec<[f64; 4]> = sjob
                            .completed_core_boxes
                            .iter()
                            .copied()
                            .filter(|&[cw, cs, ce, cn]| {
                                !(ce <= pw || cw >= pe || cn <= ps || cs >= pn)
                            })
                            .collect();

                        if task == "detection" {
                            let lon_span = (pe - pw).max(1e-12);
                            let lat_span = (pn - ps).max(1e-12);
                            let psize_f = patch_size as f64;
                            let mut yolo_lines = Vec::new();
                            let mut dota_lines = Vec::new();
                            let mut patch_coco_anns = Vec::new();

                            for s in &window_samples {
                                let [sw, ss, se, sn] = s.bbox;
                                let iw = (se.min(pe) - sw.max(pw)).max(0.0);
                                let ih = (sn.min(pn) - ss.max(ps)).max(0.0);
                                let orig_a = ((se - sw).max(1e-12)) * ((sn - ss).max(1e-12));
                                if (iw * ih) / orig_a < 0.25 {
                                    continue;
                                }
                                let corners_ll = extract_obb_four_corners_wgs84(s);
                                let mut norm_pts = [[0.0_f64; 2]; 4];
                                let mut px_pts = [[0.0_f64; 2]; 4];
                                let mut min_x = psize_f;
                                let mut min_y = psize_f;
                                let mut max_x = 0.0_f64;
                                let mut max_y = 0.0_f64;
                                for (k, &[lon, lat]) in corners_ll.iter().enumerate() {
                                    let nx = ((lon - pw) / lon_span).clamp(0.0, 1.0);
                                    let ny = ((pn - lat) / lat_span).clamp(0.0, 1.0);
                                    let px = nx * psize_f;
                                    let py = ny * psize_f;
                                    norm_pts[k] = [nx, ny];
                                    px_pts[k] = [px, py];
                                    min_x = min_x.min(px);
                                    min_y = min_y.min(py);
                                    max_x = max_x.max(px);
                                    max_y = max_y.max(py);
                                }
                                if (max_x - min_x) < 1.5 || (max_y - min_y) < 1.5 {
                                    continue;
                                }
                                let yolo_idx = class_id_to_yolo_idx
                                    .get(&s.class_id)
                                    .copied()
                                    .unwrap_or(0);
                                let cls_key = class_id_to_key
                                    .get(&s.class_id)
                                    .cloned()
                                    .unwrap_or_else(|| format!("class_{}", s.class_id));
                                let difficult = s
                                    .properties
                                    .get("cangling:difficult")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false);
                                yolo_lines.push(format!(
                                    "{yolo_idx} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6} {:.6}",
                                    norm_pts[0][0],
                                    norm_pts[0][1],
                                    norm_pts[1][0],
                                    norm_pts[1][1],
                                    norm_pts[2][0],
                                    norm_pts[2][1],
                                    norm_pts[3][0],
                                    norm_pts[3][1],
                                ));
                                dota_lines.push(format!(
                                    "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} {} {}",
                                    px_pts[0][0],
                                    px_pts[0][1],
                                    px_pts[1][0],
                                    px_pts[1][1],
                                    px_pts[2][0],
                                    px_pts[2][1],
                                    px_pts[3][0],
                                    px_pts[3][1],
                                    cls_key,
                                    if difficult { 1 } else { 0 }
                                ));
                                patch_coco_anns.push(json!({
                                    "id": next_coco_ann_id,
                                    "image_id": next_coco_img_id,
                                    "category_id": s.class_id,
                                    "bbox": [min_x, min_y, (max_x - min_x), (max_y - min_y)],
                                    "area": (max_x - min_x) * (max_y - min_y),
                                    "segmentation": [[
                                        px_pts[0][0], px_pts[0][1],
                                        px_pts[1][0], px_pts[1][1],
                                        px_pts[2][0], px_pts[2][1],
                                        px_pts[3][0], px_pts[3][1]
                                    ]],
                                    "iscrowd": if difficult { 1 } else { 0 },
                                }));
                                next_coco_ann_id += 1;
                            }
                            if skip_empty && yolo_lines.is_empty() {
                                continue;
                            }
                            let img_png = render_mosaic_window_in_process(
                                paths_t1,
                                "EPSG:4326",
                                win_bbox,
                                patch_size,
                                patch_size,
                                OutputTileFormat::Png,
                                &style,
                            )?;
                            let img_rel = format!("images/{split_name}/{base_stem}.png");
                            let yolo_rel = format!("labels/{split_name}/{base_stem}.txt");
                            let dota_rel = format!("labelTxt/{split_name}/{base_stem}.txt");
                            write_rel_file(&img_rel, &img_png)?;
                            write_rel_file(&yolo_rel, yolo_lines.join("\n").as_bytes())?;
                            write_rel_file(&dota_rel, dota_lines.join("\n").as_bytes())?;

                            coco_images.push(json!({
                                "id": next_coco_img_id,
                                "file_name": img_rel,
                                "width": patch_size,
                                "height": patch_size,
                                "split": split_name,
                                "bbox_epsg4326": win_bbox,
                            }));
                            next_coco_img_id += 1;
                            let box_cnt = patch_coco_anns.len();
                            coco_annotations.extend(patch_coco_anns);

                            *split_counter.entry(split_name.clone()).or_insert(0) += 1;
                            exported_manifest.push(json!({
                                "patch_id": base_stem,
                                "source_dataset": sjob.dataset_code,
                                "gsd_m": sjob.gsd_m,
                                "split": split_name,
                                "image": img_rel,
                                "yolo_obb_label": yolo_rel,
                                "dota_label": dota_rel,
                                "object_count": box_cnt,
                                "bbox_epsg4326": win_bbox,
                            }));
                            continue;
                        }

                        if task == "change_detection" {
                            let a_rel = format!("A/{split_name}/{base_stem}.{img_ext}");
                            let b_rel = format!("B/{split_name}/{base_stem}.{img_ext}");
                            let lbl_rel = format!("label/{split_name}/{base_stem}.png");
                            if is_16bit {
                                let (bc, bnames) = render_raw_multiband_geotiff_patch(
                                    paths_t1,
                                    win_bbox,
                                    patch_size,
                                    patch_size,
                                    &target_dir.join(&a_rel),
                                )?;
                                let _ = render_raw_multiband_geotiff_patch(
                                    paths_t2,
                                    win_bbox,
                                    patch_size,
                                    patch_size,
                                    &target_dir.join(&b_rel),
                                )?;
                                detected_bands = bc;
                                detected_band_names = bnames;
                            } else {
                                let img_a = render_mosaic_window_in_process(
                                    paths_t1,
                                    "EPSG:4326",
                                    win_bbox,
                                    patch_size,
                                    patch_size,
                                    OutputTileFormat::Png,
                                    &style,
                                )?;
                                let img_b = render_mosaic_window_in_process(
                                    paths_t2,
                                    "EPSG:4326",
                                    win_bbox,
                                    patch_size,
                                    patch_size,
                                    OutputTileFormat::Png,
                                    &style,
                                )?;
                                write_rel_file(&a_rel, &img_a)?;
                                write_rel_file(&b_rel, &img_b)?;
                            }
                            let mask_samples: Vec<DatasetSampleFeature>;
                            let mask_samples_ref: &[DatasetSampleFeature] = if remap_contiguous {
                                mask_samples = window_samples
                                    .iter()
                                    .map(|s| {
                                        let mut cloned = s.clone();
                                        if let Some(&t_idx) =
                                            class_id_to_train_idx.get(&s.class_id)
                                        {
                                            cloned.class_id = t_idx;
                                        }
                                        cloned
                                    })
                                    .collect();
                                &mask_samples
                            } else {
                                &window_samples
                            };
                            let mask_png = rasterize_grid_patch_mask_png(
                                &neighbor_completed,
                                mask_samples_ref,
                                win_bbox,
                                patch_size,
                            )?;
                            write_rel_file(&lbl_rel, &mask_png)?;
                            cd_split_lists
                                .entry(split_name.clone())
                                .or_default()
                                .push(format!("{base_stem}.{img_ext}"));
                            *split_counter.entry(split_name.clone()).or_insert(0) += 1;
                            exported_manifest.push(json!({
                                "patch_id": base_stem,
                                "t1_dataset": sjob.dataset_code,
                                "t2_dataset": sjob.compare_dataset_code,
                                "split": split_name,
                                "image_t1": a_rel,
                                "image_t2": b_rel,
                                "change_mask": lbl_rel,
                                "change_polygons_in_window": window_samples.len(),
                                "bbox_epsg4326": win_bbox,
                            }));
                            continue;
                        }

                        // 默认：segmentation
                        let img_rel = format!("images/{split_name}/{base_stem}.{img_ext}");
                        let mask_rel = format!("masks/{split_name}/{base_stem}.png");
                        if is_16bit {
                            let (bc, bnames) = render_raw_multiband_geotiff_patch(
                                paths_t1,
                                win_bbox,
                                patch_size,
                                patch_size,
                                &target_dir.join(&img_rel),
                            )?;
                            detected_bands = bc;
                            detected_band_names = bnames;
                        } else {
                            let img_png = render_mosaic_window_in_process(
                                paths_t1,
                                "EPSG:4326",
                                win_bbox,
                                patch_size,
                                patch_size,
                                OutputTileFormat::Png,
                                &style,
                            )?;
                            write_rel_file(&img_rel, &img_png)?;
                        }
                        let mask_samples: Vec<DatasetSampleFeature>;
                        let mask_samples_ref: &[DatasetSampleFeature] = if remap_contiguous {
                            mask_samples = window_samples
                                .iter()
                                .map(|s| {
                                    let mut cloned = s.clone();
                                    if let Some(&t_idx) = class_id_to_train_idx.get(&s.class_id) {
                                        cloned.class_id = t_idx;
                                    }
                                    cloned
                                })
                                .collect();
                            &mask_samples
                        } else {
                            &window_samples
                        };
                        let mask_png = rasterize_grid_patch_mask_png(
                            &neighbor_completed,
                            mask_samples_ref,
                            win_bbox,
                            patch_size,
                        )?;
                        write_rel_file(&mask_rel, &mask_png)?;

                        let mut boundary_rel_opt = None;
                        if include_boundary {
                            let bnd_png = rasterize_grid_patch_boundary_mask_png(
                                &neighbor_completed,
                                &window_samples,
                                win_bbox,
                                patch_size,
                            )?;
                            let bnd_rel = format!("boundaries/{split_name}/{base_stem}.png");
                            write_rel_file(&bnd_rel, &bnd_png)?;
                            boundary_rel_opt = Some(bnd_rel);
                        }
                        *split_counter.entry(split_name.clone()).or_insert(0) += 1;
                        exported_manifest.push(json!({
                            "patch_id": base_stem,
                            "source_dataset": sjob.dataset_code,
                            "gsd_m": sjob.gsd_m,
                            "split": split_name,
                            "image": img_rel,
                            "mask": mask_rel,
                            "boundary_mask": boundary_rel_opt,
                            "foreground_features_in_window": window_samples.len(),
                            "bbox_epsg4326": win_bbox,
                        }));

                        if global_win_seq % 8 == 0 {
                            let pct = (global_win_seq as f64 / (total_planned_windows.max(1) as f64)) * 95.0;
                            let rp = repo_prog.clone();
                            tokio::runtime::Handle::current().spawn(async move {
                                let _ = rp.update_sample_set_progress(ss_id, pct).await;
                            });
                        }
                    }
                }
            }

            if exported_manifest.is_empty() {
                return Err(CatalogError::Conflict(
                    "筛选后无有效样本切片可写入样本集（如勾选了跳过纯背景，请确认已完成责任格内存在有效图斑）".into(),
                ));
            }

            if task == "detection" {
                let mut yaml_lines = vec![
                    "# ImageBot YOLO-OBB / Detection Sample Set Config".to_string(),
                    "path: .".to_string(),
                    "train: images/train".to_string(),
                    "val: images/val".to_string(),
                    "names:".to_string(),
                ];
                for (idx, c) in fg_classes.iter().enumerate() {
                    yaml_lines.push(format!("  {idx}: {}", c.key));
                }
                write_rel_file("dataset.yaml", yaml_lines.join("\n").as_bytes())?;
                let coco_cats: Vec<Value> = fg_classes
                    .iter()
                    .map(|c| json!({ "id": c.id, "name": c.key, "title_zh": c.name }))
                    .collect();
                let coco_doc = json!({
                    "images": coco_images,
                    "annotations": coco_annotations,
                    "categories": coco_cats,
                });
                write_rel_file(
                    "annotations_coco.json",
                    serde_json::to_string_pretty(&coco_doc)
                        .unwrap_or_default()
                        .as_bytes(),
                )?;
            } else if task == "change_detection" {
                for (sp, names) in &cd_split_lists {
                    write_rel_file(&format!("list/{sp}.txt"), names.join("\n").as_bytes())?;
                }
            } else if task == "classification" {
                write_rel_file("labels.csv", cls_csv_lines.join("\n").as_bytes())?;
            }

            let train_cnt = split_counter.get("train").copied().unwrap_or(0);
            let val_cnt = split_counter.get("val").copied().unwrap_or(0);
            let test_cnt = split_counter.get("test").copied().unwrap_or(0);
            let total_cnt = exported_manifest.len() as i32;
            let split_counts = json!({
                "train": train_cnt,
                "val": val_cnt,
                "test": test_cnt,
                "total": total_cnt,
            });
            let class_stats = serde_json::to_value(&class_instance_counts).unwrap_or_else(|_| json!({}));

            let manifest_doc = json!({
                "schema": "imagebot.sample_set.v1",
                "sample_set_id": ss_id,
                "code": ss_code,
                "version": next_ver,
                "source_project_code": proj_clone.code,
                "source_project_name": proj_clone.name,
                "task_type": task,
                "channel_mode": channel_mode,
                "image_ext": img_ext,
                "band_count": detected_bands,
                "band_names": detected_band_names,
                "patch_size": patch_size,
                "overlap": overlap,
                "target_gsd_m": effective_gsd,
                "remap_contiguous": remap_contiguous,
                "ignore_index": 255,
                "train_index_to_class_id": train_index_to_class_id,
                "label_classes": proj_clone.label_classes,
                "split_counts": split_counts,
                "class_stats": class_stats,
                "patches": exported_manifest,
                "generated_at": Utc::now().to_rfc3339(),
            });
            let manifest_bytes = serde_json::to_vec_pretty(&manifest_doc)
                .map_err(|e| CatalogError::Internal(format!("序列化样本集清单失败: {e}")))?;
            let mut hasher = Sha256::new();
            hasher.update(&manifest_bytes);
            let sha = hex_encode(&hasher.finalize());
            write_rel_file("sample_set_manifest.json", &manifest_bytes)?;

            let dir_bytes = compute_dir_size_bytes(&target_dir) as i64;
            Ok((
                total_cnt,
                dir_bytes,
                sha,
                split_counts,
                class_stats,
                detected_bands as i32,
                detected_band_names,
            ))
        })
        .await;

        match build_res {
            Ok(Ok((patch_cnt, dir_bytes, sha, split_counts, class_stats, bc, bnames))) => {
                let _ = repo_bg
                    .complete_sample_set_record(
                        ss_id,
                        patch_cnt,
                        dir_bytes,
                        None,
                        &sha,
                        &split_counts,
                        &class_stats,
                        bc,
                        &bnames,
                    )
                    .await;
                realtime_bg.emit_authenticated(
                    "training.sample_set_updated",
                    json!({
                        "sample_set_id": ss_id,
                        "status": "READY",
                        "patch_count": patch_cnt,
                    }),
                );
            }
            Ok(Err(e)) => {
                let _ = repo_bg.fail_sample_set_record(ss_id, &e.to_string()).await;
                realtime_bg.emit_authenticated(
                    "training.sample_set_updated",
                    json!({
                        "sample_set_id": ss_id,
                        "status": "FAILED",
                    }),
                );
            }
            Err(join_err) => {
                let _ = repo_bg
                    .fail_sample_set_record(ss_id, &format!("样本集生成工作线程崩溃: {join_err}"))
                    .await;
                realtime_bg.emit_authenticated(
                    "training.sample_set_updated",
                    json!({
                        "sample_set_id": ss_id,
                        "status": "FAILED",
                    }),
                );
            }
        }
    };

    if run_synchronously {
        worker_fut.await;
        let fresh = repo
            .get_sample_set(
                &created_ss.sample_set_id.to_string(),
                Some(&principal.username),
                principal.is_admin(),
            )
            .await?
            .unwrap_or(created_ss);
        if fresh.status == "FAILED" {
            return Err(CatalogError::Conflict(
                fresh
                    .error_message
                    .unwrap_or_else(|| "样本集生成失败".into()),
            )
            .into());
        }
        Ok((StatusCode::CREATED, Json(json!({ "sample_set": fresh }))))
    } else {
        tokio::spawn(worker_fut);
        Ok((
            StatusCode::ACCEPTED,
            Json(json!({ "sample_set": created_ss })),
        ))
    }
}

#[derive(Debug, Deserialize, Default)]
struct ListSampleSetsQuery {
    task_type: Option<String>,
    source_project_id: Option<Uuid>,
    training_project_id: Option<Uuid>,
}

async fn api_list_sample_sets(
    State(state): State<AppState>,
    Query(q): Query<ListSampleSetsQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let principal = try_resolve_request_principal(&headers, &state).await?;
    let viewer = principal.as_ref().map(|p| p.username.as_str());
    let is_admin = principal.as_ref().is_some_and(|p| p.is_admin());
    let items = repo
        .list_sample_sets(
            q.task_type.as_deref(),
            q.source_project_id,
            q.training_project_id,
            viewer,
            is_admin,
        )
        .await?;
    Ok(Json(json!({
        "sample_sets": items,
        "shared_ai_dir": state.ai_shared_dir.display().to_string(),
    })))
}

async fn api_get_sample_set(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let principal = try_resolve_request_principal(&headers, &state).await?;
    let viewer = principal.as_ref().map(|p| p.username.as_str());
    let is_admin = principal.as_ref().is_some_and(|p| p.is_admin());
    let ss = repo
        .get_sample_set(&id_or_code, viewer, is_admin)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
    if !ss.can_reference {
        return Err(CatalogError::Forbidden("无权查看该私有样本集详情".into()).into());
    }
    let grants = if ss.can_manage {
        repo.list_sample_set_grants(ss.sample_set_id).await?
    } else {
        Vec::new()
    };
    let abs_path = resolve_safe_shared_subpath(&state.ai_shared_dir, &ss.storage_path)?;
    Ok(Json(json!({
        "sample_set": ss,
        "full_storage_path": abs_path.display().to_string(),
        "grants": grants,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct BrowseSampleSetQuery {
    split: Option<String>,
    class_id: Option<i32>,
    q: Option<String>,
    page: Option<usize>,
    page_size: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct SampleSetFileQuery {
    path: String,
    #[serde(default)]
    render: Option<String>,
}

fn parse_hex_color_rgb(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        )
    {
        return [r, g, b];
    }
    if s.len() == 3
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..1], 16),
            u8::from_str_radix(&s[1..2], 16),
            u8::from_str_radix(&s[2..3], 16),
        )
    {
        return [r * 17, g * 17, b * 17];
    }
    fallback
}

fn fallback_palette_rgb(idx: usize) -> [u8; 3] {
    const PALETTE: [[u8; 3]; 10] = [
        [239, 68, 68],
        [56, 189, 248],
        [34, 197, 94],
        [245, 158, 11],
        [168, 85, 247],
        [236, 72, 153],
        [20, 184, 166],
        [251, 146, 60],
        [99, 102, 241],
        [132, 204, 22],
    ];
    PALETTE[idx % PALETTE.len()]
}

fn build_sample_set_mask_color_lut(
    ss: &SampleSet,
    manifest_opt: Option<&Value>,
) -> [[u8; 4]; 256] {
    let mut lut = [[0_u8; 4]; 256];
    let classes: Vec<DatasetLabelClass> = manifest_opt
        .and_then(|m| m.get("label_classes"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .filter(|v: &Vec<DatasetLabelClass>| !v.is_empty())
        .unwrap_or_else(|| ss.label_classes.clone());

    let by_id: HashMap<i32, &DatasetLabelClass> = classes.iter().map(|c| (c.id, c)).collect();
    let remap_contiguous = manifest_opt
        .and_then(|m| m.get("remap_contiguous"))
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let train_to_cid: Vec<i32> = manifest_opt
        .and_then(|m| m.get("train_index_to_class_id"))
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_else(|| {
            let mut v = vec![0];
            for c in classes.iter().filter(|c| c.id > 0) {
                v.push(c.id);
            }
            v
        });

    for idx in 1..255usize {
        let mapped_cid = if remap_contiguous {
            train_to_cid.get(idx).copied()
        } else {
            Some(idx as i32)
        };
        let rgb = if let Some(cid) = mapped_cid
            && let Some(cls) = by_id.get(&cid)
        {
            parse_hex_color_rgb(&cls.color, fallback_palette_rgb(idx - 1))
        } else if idx == 1 && classes.len() == 1 {
            parse_hex_color_rgb(&classes[0].color, fallback_palette_rgb(0))
        } else {
            fallback_palette_rgb(idx - 1)
        };
        lut[idx] = [rgb[0], rgb[1], rgb[2], 195];
    }
    // 0 (background) 与 255 (ignore_index) 保持全透明，不遮挡底图
    lut[0] = [0, 0, 0, 0];
    lut[255] = [0, 0, 0, 0];
    lut
}

fn parse_yolo_label_boxes(
    txt: &str,
    fg_classes: &[DatasetLabelClass],
) -> Vec<Value> {
    let mut out = Vec::new();
    for raw_line in txt.lines() {
        let parts: Vec<&str> = raw_line.split_whitespace().collect();
        if parts.len() < 5 {
            continue;
        }
        let Ok(yolo_idx) = parts[0].parse::<usize>() else {
            continue;
        };
        let nums: Vec<f64> = parts[1..]
            .iter()
            .filter_map(|s| s.parse::<f64>().ok())
            .collect();
        let pts: [[f64; 2]; 4] = if nums.len() >= 8 {
            [
                [nums[0].clamp(0.0, 1.0), nums[1].clamp(0.0, 1.0)],
                [nums[2].clamp(0.0, 1.0), nums[3].clamp(0.0, 1.0)],
                [nums[4].clamp(0.0, 1.0), nums[5].clamp(0.0, 1.0)],
                [nums[6].clamp(0.0, 1.0), nums[7].clamp(0.0, 1.0)],
            ]
        } else if nums.len() >= 4 {
            let (cx, cy, w, h) = (nums[0], nums[1], nums[2], nums[3]);
            let x0 = (cx - 0.5 * w).clamp(0.0, 1.0);
            let y0 = (cy - 0.5 * h).clamp(0.0, 1.0);
            let x1 = (cx + 0.5 * w).clamp(0.0, 1.0);
            let y1 = (cy + 0.5 * h).clamp(0.0, 1.0);
            [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
        } else {
            continue;
        };
        let cls_opt = fg_classes.get(yolo_idx);
        let cid = cls_opt.map(|c| c.id).unwrap_or((yolo_idx + 1) as i32);
        let cname = cls_opt
            .map(|c| c.name.clone())
            .unwrap_or_else(|| format!("类别 #{cid}"));
        let col = cls_opt
            .map(|c| c.color.clone())
            .unwrap_or_else(|| "#38bdf8".to_string());
        out.push(json!({
            "yolo_index": yolo_idx,
            "class_id": cid,
            "class_name": cname,
            "color": col,
            "points": pts,
        }));
    }
    out
}

async fn api_browse_sample_set(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    Query(q): Query<BrowseSampleSetQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let principal = try_resolve_request_principal(&headers, &state).await?;
    let viewer = principal.as_ref().map(|p| p.username.as_str());
    let is_admin = principal.as_ref().is_some_and(|p| p.is_admin());
    let ss = repo
        .get_sample_set(&id_or_code, viewer, is_admin)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
    if !ss.can_reference {
        return Err(CatalogError::Forbidden("无权浏览该私有样本集切片内容".into()).into());
    }

    let ss_dir = resolve_safe_shared_subpath(&state.ai_shared_dir, &ss.storage_path)?;
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(24).clamp(1, 96);
    let split_filter = q
        .split
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .filter(|s| !s.is_empty() && s != "all");
    let kw_filter = q
        .q
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .filter(|s| !s.is_empty());
    let class_filter = q.class_id;

    let ss_clone = ss.clone();
    let payload = tokio::task::spawn_blocking(move || -> Result<Value, CatalogError> {
        let manifest_path = ss_dir.join("sample_set_manifest.json");
        if !manifest_path.is_file() {
            return Ok(json!({
                "sample_set": ss_clone,
                "has_manifest": false,
                "has_boundary_masks": false,
                "split_totals": { "all": 0, "train": 0, "val": 0, "test": 0 },
                "class_legend": [],
                "total_filtered": 0,
                "page": 1,
                "page_size": page_size,
                "total_pages": 1,
                "patches": [],
            }));
        }
        let manifest_bytes = std::fs::read(&manifest_path)
            .map_err(|e| CatalogError::Internal(format!("读取样本集清单失败: {e}")))?;
        let manifest: Value = serde_json::from_slice(&manifest_bytes)
            .map_err(|e| CatalogError::Internal(format!("解析样本集清单 JSON 失败: {e}")))?;

        let classes: Vec<DatasetLabelClass> = manifest
            .get("label_classes")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .filter(|v: &Vec<DatasetLabelClass>| !v.is_empty())
            .unwrap_or_else(|| ss_clone.label_classes.clone());
        let fg_classes: Vec<DatasetLabelClass> = if classes.iter().any(|c| c.id > 0) {
            classes.iter().filter(|c| c.id > 0).cloned().collect()
        } else {
            classes.clone()
        };
        let by_id: HashMap<i32, &DatasetLabelClass> = classes.iter().map(|c| (c.id, c)).collect();

        let remap_contiguous = manifest
            .get("remap_contiguous")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let train_to_cid: Vec<i32> = manifest
            .get("train_index_to_class_id")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_else(|| {
                let mut v = vec![0];
                for c in &fg_classes {
                    v.push(c.id);
                }
                v
            });

        let class_stats_obj = manifest
            .get("class_stats")
            .and_then(Value::as_object)
            .or_else(|| ss_clone.class_stats.as_object());
        let class_legend: Vec<Value> = fg_classes
            .iter()
            .map(|c| {
                let safe_k: String = c
                    .key
                    .chars()
                    .map(|ch| {
                        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                            ch
                        } else {
                            '_'
                        }
                    })
                    .collect();
                let cnt = class_stats_obj
                    .and_then(|m| m.get(&c.key).or_else(|| m.get(&safe_k)))
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                json!({
                    "id": c.id,
                    "key": c.key,
                    "name": c.name,
                    "color": c.color,
                    "count": cnt,
                })
            })
            .collect();

        let raw_patches = manifest
            .get("patches")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut split_all = 0usize;
        let mut split_train = 0usize;
        let mut split_val = 0usize;
        let mut split_test = 0usize;
        let mut has_boundary_masks = false;

        for p in &raw_patches {
            split_all += 1;
            match p
                .get("split")
                .and_then(Value::as_str)
                .unwrap_or("train")
                .to_ascii_lowercase()
                .as_str()
            {
                "val" | "valid" | "validation" => split_val += 1,
                "test" => split_test += 1,
                _ => split_train += 1,
            }
            if p.get("boundary_mask")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.is_empty())
            {
                has_boundary_masks = true;
            }
        }

        // 计算按 class_id 过滤时的目标像素值（面向多类别分割掩膜）
        let target_mask_indices: Vec<u8> = if let Some(fcid) = class_filter {
            if remap_contiguous {
                train_to_cid
                    .iter()
                    .enumerate()
                    .filter(|&(idx, &cid)| idx > 0 && idx < 255 && cid == fcid)
                    .map(|(idx, _)| idx as u8)
                    .collect()
            } else if (1..=254).contains(&fcid) {
                vec![fcid as u8]
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

        let task = ss_clone.task_type.as_str();
        let mut filtered_refs: Vec<&Value> = Vec::with_capacity(raw_patches.len());

        for p in &raw_patches {
            let p_split = p
                .get("split")
                .and_then(Value::as_str)
                .unwrap_or("train")
                .to_ascii_lowercase();
            let norm_split = match p_split.as_str() {
                "val" | "valid" | "validation" => "val",
                "test" => "test",
                _ => "train",
            };
            if let Some(ref want_sp) = split_filter
                && norm_split != want_sp
            {
                continue;
            }

            if let Some(ref kw) = kw_filter {
                let pid = p.get("patch_id").and_then(Value::as_str).unwrap_or("");
                let sds = p
                    .get("source_dataset")
                    .or_else(|| p.get("t1_dataset"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let t2ds = p.get("t2_dataset").and_then(Value::as_str).unwrap_or("");
                let cls_hit = p
                    .get("class_ids")
                    .and_then(Value::as_array)
                    .is_some_and(|arr| {
                        arr.iter().any(|v| {
                            v.as_i64()
                                .and_then(|id| by_id.get(&(id as i32)))
                                .is_some_and(|c| {
                                    c.name.to_ascii_lowercase().contains(kw)
                                        || c.key.to_ascii_lowercase().contains(kw)
                                })
                        })
                    });
                if !pid.to_ascii_lowercase().contains(kw)
                    && !sds.to_ascii_lowercase().contains(kw)
                    && !t2ds.to_ascii_lowercase().contains(kw)
                    && !cls_hit
                {
                    continue;
                }
            }

            if let Some(fcid) = class_filter {
                let matched = match task {
                    "classification" => p
                        .get("class_ids")
                        .and_then(Value::as_array)
                        .is_some_and(|arr| arr.iter().any(|v| v.as_i64() == Some(i64::from(fcid)))),
                    "detection" => {
                        if let Some(lbl_rel) = p.get("yolo_obb_label").and_then(Value::as_str)
                            && let Ok(lbl_path) = resolve_safe_shared_subpath(&ss_dir, lbl_rel)
                            && let Ok(txt) = std::fs::read_to_string(&lbl_path)
                        {
                            parse_yolo_label_boxes(&txt, &fg_classes)
                                .iter()
                                .any(|b| b.get("class_id").and_then(Value::as_i64) == Some(i64::from(fcid)))
                        } else {
                            false
                        }
                    }
                    "change_detection" => {
                        let cnt = p
                            .get("change_polygons_in_window")
                            .and_then(Value::as_i64)
                            .unwrap_or(0);
                        if fg_classes.len() <= 1
                            && fg_classes.first().is_none_or(|c| c.id == fcid)
                        {
                            cnt > 0
                        } else if let Some(m_rel) = p.get("change_mask").and_then(Value::as_str)
                            && let Ok(m_path) = resolve_safe_shared_subpath(&ss_dir, m_rel)
                            && let Ok(bytes) = std::fs::read(&m_path)
                        {
                            mask_png_contains_index(&bytes, &target_mask_indices)
                        } else {
                            false
                        }
                    }
                    _ => {
                        let cnt = p
                            .get("foreground_features_in_window")
                            .and_then(Value::as_i64)
                            .unwrap_or(0);
                        if fg_classes.len() <= 1
                            && fg_classes.first().is_none_or(|c| c.id == fcid)
                        {
                            cnt > 0
                        } else if let Some(m_rel) = p.get("mask").and_then(Value::as_str)
                            && let Ok(m_path) = resolve_safe_shared_subpath(&ss_dir, m_rel)
                            && let Ok(bytes) = std::fs::read(&m_path)
                        {
                            mask_png_contains_index(&bytes, &target_mask_indices)
                        } else {
                            false
                        }
                    }
                };
                if !matched {
                    continue;
                }
            }

            filtered_refs.push(p);
        }

        let total_filtered = filtered_refs.len();
        let total_pages = total_filtered.div_ceil(page_size).max(1);
        let safe_page = page.min(total_pages);
        let start = (safe_page - 1) * page_size;
        let end = (start + page_size).min(total_filtered);

        let mut page_items = Vec::with_capacity(end.saturating_sub(start));
        for p in &filtered_refs[start..end] {
            let mut item = (*p).clone();
            if let Some(obj) = item.as_object_mut() {
                if task == "classification" {
                    let cids: Vec<i32> = obj
                        .get("class_ids")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|v| v.as_i64().map(|n| n as i32))
                                .collect()
                        })
                        .unwrap_or_default();
                    let cls_list: Vec<Value> = cids
                        .iter()
                        .map(|cid| {
                            if let Some(c) = by_id.get(cid) {
                                json!({ "id": c.id, "key": c.key, "name": c.name, "color": c.color })
                            } else {
                                json!({ "id": cid, "key": format!("class_{cid}"), "name": format!("#{cid}"), "color": "#64748b" })
                            }
                        })
                        .collect();
                    obj.insert("classes".into(), Value::Array(cls_list));
                } else if task == "detection" {
                    let boxes = if let Some(lbl_rel) = obj.get("yolo_obb_label").and_then(Value::as_str)
                        && let Ok(lbl_path) = resolve_safe_shared_subpath(&ss_dir, lbl_rel)
                        && let Ok(txt) = std::fs::read_to_string(&lbl_path)
                    {
                        parse_yolo_label_boxes(&txt, &fg_classes)
                    } else {
                        Vec::new()
                    };
                    obj.insert("boxes".into(), Value::Array(boxes));
                }
            }
            page_items.push(item);
        }

        Ok(json!({
            "sample_set": ss_clone,
            "has_manifest": true,
            "has_boundary_masks": has_boundary_masks,
            "split_totals": {
                "all": split_all,
                "train": split_train,
                "val": split_val,
                "test": split_test,
            },
            "class_legend": class_legend,
            "total_filtered": total_filtered,
            "page": safe_page,
            "page_size": page_size,
            "total_pages": total_pages,
            "patches": page_items,
        }))
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("读取样本集浏览数据线程异常: {e}")))??;

    Ok(Json(payload))
}

async fn api_get_sample_set_file(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    Query(q): Query<SampleSetFileQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let principal = try_resolve_request_principal(&headers, &state).await?;
    let viewer = principal.as_ref().map(|p| p.username.as_str());
    let is_admin = principal.as_ref().is_some_and(|p| p.is_admin());
    let ss = repo
        .get_sample_set(&id_or_code, viewer, is_admin)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
    if !ss.can_reference {
        return Err(CatalogError::Forbidden("无权读取该私有样本集文件".into()).into());
    }

    let ss_dir = resolve_safe_shared_subpath(&state.ai_shared_dir, &ss.storage_path)?;
    let file_path = resolve_safe_shared_subpath(&ss_dir, &q.path)?;
    let render_mode = q
        .render
        .unwrap_or_else(|| "auto".to_string())
        .trim()
        .to_ascii_lowercase();

    let (bytes, content_type) =
        tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, &'static str), CatalogError> {
            if !file_path.is_file() {
                return Err(CatalogError::NotFound("请求的样本切片文件不存在".into()));
            }
            let ext = file_path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            if render_mode == "color_mask" && ext == "png" {
                let raw = std::fs::read(&file_path)
                    .map_err(|e| CatalogError::Internal(format!("读取样本掩膜失败: {e}")))?;
                let manifest_opt: Option<Value> = std::fs::read(ss_dir.join("sample_set_manifest.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok());
                let lut = build_sample_set_mask_color_lut(&ss, manifest_opt.as_ref());
                let png = colorize_sample_mask_png(&raw, &lut, true)?;
                return Ok((png, "image/png"));
            }

            if render_mode == "boundary_mask" && ext == "png" {
                let raw = std::fs::read(&file_path)
                    .map_err(|e| CatalogError::Internal(format!("读取边界掩膜失败: {e}")))?;
                let mut bnd_lut = [[0_u8; 4]; 256];
                bnd_lut[1] = [16, 185, 129, 95];
                bnd_lut[2] = [34, 211, 238, 245];
                let png = colorize_sample_mask_png(&raw, &bnd_lut, false)?;
                return Ok((png, "image/png"));
            }

            if (ext == "tif" || ext == "tiff") && render_mode != "raw" {
                let png = render_tiff_patch_preview_png(&file_path)?;
                return Ok((png, "image/png"));
            }

            let raw = std::fs::read(&file_path)
                .map_err(|e| CatalogError::Internal(format!("读取样本文件失败: {e}")))?;
            let mime = match ext.as_str() {
                "png" => "image/png",
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "json" => "application/json",
                "csv" | "txt" | "yaml" | "yml" => "text/plain; charset=utf-8",
                "tif" | "tiff" => "image/tiff",
                _ => "application/octet-stream",
            };
            Ok((raw, mime))
        })
        .await
        .map_err(|e| CatalogError::Internal(format!("样本文件渲染线程异常: {e}")))??;

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "private, max-age=3600"),
        ],
        Bytes::from(bytes),
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
struct UpdateSampleSetPayload {
    name: Option<String>,
    description: Option<String>,
    is_public: Option<bool>,
}

async fn api_update_sample_set(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<UpdateSampleSetPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ss = repo
        .get_sample_set(&id_or_code, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
    if !ss.can_manage {
        return Err(CatalogError::Forbidden("仅样本集创建人或管理员可修改样本集设置".into()).into());
    }
    repo.update_sample_set_meta(
        ss.sample_set_id,
        req.name.as_deref(),
        req.description.as_deref(),
        req.is_public,
    )
    .await?;
    let updated = repo
        .get_sample_set(
            &ss.sample_set_id.to_string(),
            Some(&principal.username),
            principal.is_admin(),
        )
        .await?
        .ok_or_else(|| CatalogError::NotFound("样本集不存在".into()))?;
    state.realtime.emit_authenticated(
        "training.sample_set_updated",
        json!({ "sample_set_id": ss.sample_set_id, "action": "updated" }),
    );
    Ok(Json(json!({ "sample_set": updated })))
}

async fn api_delete_sample_set(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ss = repo
        .get_sample_set(&id_or_code, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
    if !ss.can_manage {
        return Err(CatalogError::Forbidden("仅样本集创建人或管理员可删除样本集".into()).into());
    }
    if let Some(rel) = repo.delete_sample_set(ss.sample_set_id).await?
        && let Ok(full) = resolve_safe_shared_subpath(&state.ai_shared_dir, &rel)
        && full.starts_with(&state.ai_shared_dir)
    {
        let _ = std::fs::remove_dir_all(full);
    }
    state.realtime.emit_authenticated(
        "training.sample_set_updated",
        json!({ "sample_set_id": ss.sample_set_id, "action": "deleted" }),
    );
    Ok(Json(json!({ "deleted": true, "sample_set_id": ss.sample_set_id })))
}

async fn api_list_sample_set_grants(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ss = repo
        .get_sample_set(&id_or_code, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
    if !ss.can_manage {
        return Err(
            CatalogError::Forbidden("仅样本集创建人或管理员可查看与管理授权列表".into()).into(),
        );
    }
    let grants = repo.list_sample_set_grants(ss.sample_set_id).await?;
    Ok(Json(json!({
        "sample_set_id": ss.sample_set_id,
        "owner": ss.created_by,
        "is_public": ss.is_public,
        "grants": grants,
    })))
}

async fn api_upsert_sample_set_grant(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<UpsertSampleSetGrantInput>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ss = repo
        .get_sample_set(&id_or_code, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
    if !ss.can_manage {
        return Err(CatalogError::Forbidden("仅样本集创建人或管理员可授予引用权限".into()).into());
    }
    let grant = repo
        .upsert_sample_set_grant(ss.sample_set_id, &req, &principal.username)
        .await?;
    let grants = repo.list_sample_set_grants(ss.sample_set_id).await?;
    state.realtime.emit_authenticated(
        "training.sample_set_updated",
        json!({ "sample_set_id": ss.sample_set_id, "action": "grant_upserted" }),
    );
    Ok(Json(json!({ "grant": grant, "grants": grants })))
}

async fn api_delete_sample_set_grant(
    State(state): State<AppState>,
    AxumPath((id_or_code, grant_id)): AxumPath<(String, Uuid)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ss = repo
        .get_sample_set(&id_or_code, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
    if !ss.can_manage {
        return Err(CatalogError::Forbidden("仅样本集创建人或管理员可撤销授权".into()).into());
    }
    let removed = repo
        .delete_sample_set_grant(ss.sample_set_id, grant_id)
        .await?;
    let grants = repo.list_sample_set_grants(ss.sample_set_id).await?;
    state.realtime.emit_authenticated(
        "training.sample_set_updated",
        json!({ "sample_set_id": ss.sample_set_id, "action": "grant_deleted" }),
    );
    Ok(Json(json!({ "removed": removed, "grants": grants })))
}

#[derive(Debug, Deserialize, Default)]
struct DownloadSampleSetQuery {
    run_id: Option<Uuid>,
    lease_token: Option<String>,
}

fn zip_directory_recursive(src_dir: &Path) -> Result<Vec<u8>, CatalogError> {
    use zip::write::SimpleFileOptions;
    let cursor = Cursor::new(Vec::new());
    let mut zw = zip::ZipWriter::new(cursor);
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    fn walk(
        base: &Path,
        cur: &Path,
        zw: &mut zip::ZipWriter<Cursor<Vec<u8>>>,
        stored: SimpleFileOptions,
        deflated: SimpleFileOptions,
    ) -> Result<(), CatalogError> {
        let entries = std::fs::read_dir(cur)
            .map_err(|e| CatalogError::Internal(format!("读取样本集目录失败: {e}")))?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.file_name().and_then(|s| s.to_str()) == Some("archive.zip") {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, zw, stored, deflated)?;
            } else if p.is_file() {
                let rel = p
                    .strip_prefix(base)
                    .map_err(|e| CatalogError::Internal(e.to_string()))?
                    .to_string_lossy()
                    .replace('\\', "/");
                let is_precompressed =
                    rel.ends_with(".png") || rel.ends_with(".tif") || rel.ends_with(".webp");
                let opts = if is_precompressed { stored } else { deflated };
                zw.start_file(&rel, opts)
                    .map_err(|e| CatalogError::Internal(format!("打包样本条目失败: {e}")))?;
                let mut f = std::fs::File::open(&p)
                    .map_err(|e| CatalogError::Internal(format!("读取样本文件失败: {e}")))?;
                let mut buf = Vec::new();
                f.read_to_end(&mut buf)
                    .map_err(|e| CatalogError::Internal(format!("读取样本内容失败: {e}")))?;
                zw.write_all(&buf)
                    .map_err(|e| CatalogError::Internal(format!("写入压缩流失败: {e}")))?;
            }
        }
        Ok(())
    }

    walk(src_dir, src_dir, &mut zw, stored, deflated)?;
    let finished = zw
        .finish()
        .map_err(|e| CatalogError::Internal(format!("封口样本集 ZIP 失败: {e}")))?;
    Ok(finished.into_inner())
}

async fn api_download_sample_set_zip(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    Query(q): Query<DownloadSampleSetQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let mut worker_authorized = false;
    if let (Some(rid), Some(ltok)) = (q.run_id, q.lease_token.as_deref())
        && state
            .lease_signer
            .verify(ltok, rid, "train_run", Utc::now().timestamp())
            .is_ok()
        && let Some(run) = repo.get_training_run(rid).await?
        && let Some(ss) = repo.get_sample_set(&id_or_code, None, true).await?
        && run.sample_set_id == Some(ss.sample_set_id)
    {
        worker_authorized = true;
    }

    let ss: SampleSet = if worker_authorized {
        repo.get_sample_set(&id_or_code, None, true)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?
    } else {
        let principal = try_resolve_request_principal(&headers, &state).await?;
        let viewer = principal.as_ref().map(|p| p.username.as_str());
        let is_admin = principal.as_ref().is_some_and(|p| p.is_admin());
        let found = repo
            .get_sample_set(&id_or_code, viewer, is_admin)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到样本集: {id_or_code}")))?;
        if !found.can_download {
            return Err(CatalogError::Forbidden(
                "当前账号仅获授容器内训练引用权，未获授原始样本包下载权限".into(),
            )
            .into());
        }
        found
    };

    if ss.status != "READY" {
        return Err(
            CatalogError::Conflict(format!("样本集当前状态为 {}，尚未准备就绪", ss.status)).into(),
        );
    }

    let dir = resolve_safe_shared_subpath(&state.ai_shared_dir, &ss.storage_path)?;
    if !dir.is_dir() {
        return Err(
            CatalogError::NotFound(format!("服务器共享目录中不存在样本集文件: {}", ss.storage_path))
                .into(),
        );
    }
    let zip_bytes = tokio::task::spawn_blocking(move || zip_directory_recursive(&dir))
        .await
        .map_err(|e| CatalogError::Internal(format!("打包线程失败: {e}")))??;
    let fname = format!("{}_v{}.zip", ss.code, ss.version);
    let disp = format!("attachment; filename=\"{fname}\"");

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_DISPOSITION, disp),
        ],
        zip_bytes,
    )
        .into_response())
}

// =============================================================================
// 2. 模型训练项目与训练实验调度
// =============================================================================

#[derive(Debug, Deserialize, Default)]
struct ListTrainingProjectsQuery {
    task_type: Option<String>,
    scope: Option<String>,
}

async fn api_list_training_projects(
    State(state): State<AppState>,
    Query(q): Query<ListTrainingProjectsQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = require_authenticated_training_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let include_all = principal.is_admin() && q.scope.as_deref() == Some("all");
    let projects = repo
        .list_training_projects(
            q.task_type.as_deref(),
            Some(&principal.username),
            principal.is_admin(),
            include_all,
        )
        .await?;
    Ok(Json(json!({ "projects": projects })))
}

async fn api_create_training_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateTrainingProjectInput>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let project = repo
        .create_training_project(&req, &principal.username, principal.is_admin())
        .await?;
    Ok((StatusCode::CREATED, Json(json!({ "project": project }))))
}

async fn api_get_training_project(
    State(state): State<AppState>,
    AxumPath(code_or_id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = require_authenticated_training_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = load_authorized_training_project(repo, &code_or_id, &principal).await?;
    let runs = repo.list_training_runs(proj.training_project_id).await?;
    let sample_set = if let Some(ss_id) = proj.sample_set_id {
        repo.get_sample_set(
            &ss_id.to_string(),
            Some(&principal.username),
            principal.is_admin(),
        )
        .await?
    } else {
        None
    };
    let models = repo
        .list_ai_models(None, true, Some(&principal.username), principal.is_admin())
        .await?
        .into_iter()
        .filter(|m| m.training_project_id == Some(proj.training_project_id))
        .collect::<Vec<_>>();
    Ok(Json(json!({
        "project": proj,
        "sample_set": sample_set,
        "runs": runs,
        "published_models": models,
    })))
}

async fn api_update_training_project(
    State(state): State<AppState>,
    AxumPath(code_or_id): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<UpdateTrainingProjectInput>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = repo
        .get_training_project(&code_or_id, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到模型训练项目: {code_or_id}")))?;
    if !proj.can_edit {
        return Err(CatalogError::Forbidden("无权编辑该模型训练项目".into()).into());
    }
    let updated = repo
        .update_training_project(
            proj.training_project_id,
            &proj.task_type,
            &req,
            &principal.username,
            principal.is_admin(),
        )
        .await?;
    Ok(Json(json!({ "project": updated })))
}

async fn api_delete_training_project(
    State(state): State<AppState>,
    AxumPath(code_or_id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = repo
        .get_training_project(&code_or_id, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到模型训练项目: {code_or_id}")))?;
    if !principal.is_admin() && proj.created_by != principal.username {
        return Err(
            CatalogError::Forbidden("仅模型训练项目创建人或管理员可删除项目".into()).into(),
        );
    }
    let runs = repo.list_training_runs(proj.training_project_id).await?;
    if runs
        .iter()
        .any(|r| r.status == "RUNNING" || r.status == "STOPPING")
    {
        return Err(
            CatalogError::Conflict("该项目仍有正在运行中的训练任务，请先停止训练后再删除".into())
                .into(),
        );
    }
    repo.delete_training_project(proj.training_project_id)
        .await?;
    Ok(Json(json!({ "deleted": true })))
}

async fn api_list_training_runs(
    State(state): State<AppState>,
    AxumPath(code_or_id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = require_authenticated_training_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = load_authorized_training_project(repo, &code_or_id, &principal).await?;
    let runs = repo.list_training_runs(proj.training_project_id).await?;
    Ok(Json(json!({ "runs": runs })))
}

async fn api_create_training_run(
    State(state): State<AppState>,
    AxumPath(code_or_id): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<CreateTrainingRunInput>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = repo
        .get_training_project(&code_or_id, Some(&principal.username), principal.is_admin())
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到模型训练项目: {code_or_id}")))?;
    if !proj.can_edit {
        return Err(CatalogError::Forbidden("无权在该模型训练项目下启动训练任务".into()).into());
    }

    let ss_id = req.sample_set_id.or(proj.sample_set_id).ok_or_else(|| {
        CatalogError::InvalidInput("请先为模型训练项目绑定一个已授权的训练样本集".into())
    })?;
    let ss = repo
        .verify_sample_set_reference_authorized(
            ss_id,
            &principal.username,
            principal.is_admin(),
            Some(proj.training_project_id),
        )
        .await?;

    let run = repo
        .create_training_run(&proj, &ss, &req, &principal.username)
        .await?;
    state.realtime.emit_owner_or_admin(
        "training.run_updated",
        &proj.created_by,
        json!({
            "run_id": run.run_id,
            "training_project_id": proj.training_project_id,
            "run_number": run.run_number,
            "status": run.status,
            "action": "queued",
        }),
    );
    Ok((StatusCode::CREATED, Json(json!({ "run": run }))))
}

async fn api_get_training_run(
    State(state): State<AppState>,
    AxumPath(run_id): AxumPath<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = require_authenticated_training_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let run = repo
        .get_training_run(run_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到训练实验记录: {run_id}")))?;
    load_authorized_training_project(repo, &run.training_project_id.to_string(), &principal)
        .await?;
    Ok(Json(json!({ "run": run })))
}

async fn api_stop_training_run(
    State(state): State<AppState>,
    AxumPath(run_id): AxumPath<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let run = repo
        .get_training_run(run_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到训练任务: {run_id}")))?;
    let proj = repo
        .get_training_project(
            &run.training_project_id.to_string(),
            Some(&principal.username),
            principal.is_admin(),
        )
        .await?
        .ok_or_else(|| CatalogError::NotFound("所属训练项目不存在".into()))?;
    if !proj.can_edit {
        return Err(CatalogError::Forbidden("无权停止该训练任务".into()).into());
    }
    let updated = repo.request_stop_training_run(run_id).await?;
    state.realtime.emit_owner_or_admin(
        "training.run_updated",
        &proj.created_by,
        json!({
            "run_id": run_id,
            "training_project_id": proj.training_project_id,
            "status": updated.as_ref().map(|r| r.status.as_str()).unwrap_or("STOPPING"),
            "action": "stopping",
        }),
    );
    Ok(Json(json!({ "run": updated })))
}

async fn api_delete_training_run(
    State(state): State<AppState>,
    AxumPath(run_id): AxumPath<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let run = repo
        .get_training_run(run_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到训练任务: {run_id}")))?;
    if run.status == "RUNNING" || run.status == "STOPPING" {
        return Err(CatalogError::Conflict("运行中的训练任务请先停止后再删除".into()).into());
    }
    let proj = repo
        .get_training_project(
            &run.training_project_id.to_string(),
            Some(&principal.username),
            principal.is_admin(),
        )
        .await?
        .ok_or_else(|| CatalogError::NotFound("所属训练项目不存在".into()))?;
    if !proj.can_edit {
        return Err(CatalogError::Forbidden("无权删除该训练实验记录".into()).into());
    }
    if let Some(ref wd) = run.work_dir
        && let Ok(full) = resolve_safe_shared_subpath(&state.ai_shared_dir, wd)
        && full.starts_with(&state.ai_shared_dir)
    {
        let _ = std::fs::remove_dir_all(full);
    }
    repo.delete_training_run(run_id).await?;
    state.realtime.emit_owner_or_admin(
        "training.run_updated",
        &proj.created_by,
        json!({
            "run_id": run_id,
            "training_project_id": proj.training_project_id,
            "action": "deleted",
        }),
    );
    Ok(Json(json!({ "deleted": true })))
}

// =============================================================================
// 3. 独立训练容器 (ib-modules Worker) 租约认领、事件回传、预览图与发布模型
// =============================================================================

async fn api_claim_training_run(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<AiWorkerHeartbeatInput>,
) -> Result<Response, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let reclaimed = repo.upsert_ai_worker_heartbeat(&req).await?;
    for (rid, pid, rnum, owner) in reclaimed {
        state.realtime.emit_owner_or_admin(
            "training.run_updated",
            &owner,
            json!({
                "run_id": rid,
                "training_project_id": pid,
                "run_number": rnum,
                "status": "FAILED",
                "action": "reclaimed",
            }),
        );
    }

    let gpu_desc = match (&req.gpu_name, req.vram_total_mb) {
        (Some(name), Some(mb)) => Some(format!("{name} ({mb} MiB)")),
        (Some(name), None) => Some(name.clone()),
        _ => req.device_kind.clone(),
    };
    let supported_archs = req.supported_archs.as_deref().unwrap_or(&[]);
    let Some(run) = repo
        .claim_next_queued_training_run(
            &req.worker_id,
            gpu_desc.as_deref(),
            supported_archs,
            TRAIN_HEARTBEAT_LEASE_SECS,
        )
        .await?
    else {
        state
            .realtime
            .notify_ai_worker_heartbeat(&req, req.active_run_id);
        return Ok(StatusCode::NO_CONTENT.into_response());
    };

    state
        .realtime
        .notify_ai_worker_heartbeat(&req, Some(run.run_id));
    state.realtime.emit_owner_or_admin(
        "training.run_updated",
        &run.created_by,
        json!({
            "run_id": run.run_id,
            "training_project_id": run.training_project_id,
            "run_number": run.run_number,
            "status": run.status,
            "worker_id": req.worker_id,
            "action": "claimed",
        }),
    );

    let ss_id = run.sample_set_id.ok_or_else(|| {
        CatalogError::Conflict("该训练任务关联的样本集已被删除，无法执行".into())
    })?;
    let ss = repo
        .get_sample_set(&ss_id.to_string(), None, true)
        .await?
        .ok_or_else(|| CatalogError::NotFound("训练关联的样本集不存在".into()))?;

    let exp_unix = Utc::now().timestamp() + TRAIN_TOKEN_TTL_SECS;
    let lease_token = state
        .lease_signer
        .issue(run.run_id, "train_run", exp_unix)?;
    let download_url = format!(
        "{}/api/v1/model/sample-sets/{}/download.zip?run_id={}&lease_token={}",
        state.public_base_url.trim_end_matches('/'),
        ss.sample_set_id,
        run.run_id,
        lease_token
    );

    Ok(Json(json!({
        "run": run,
        "sample_set": ss,
        "lease_token": lease_token,
        "shared_ai_dir": state.ai_shared_dir.display().to_string(),
        "sample_set_download_url": download_url,
    }))
    .into_response())
}

async fn api_report_training_run_event(
    State(state): State<AppState>,
    AxumPath(run_id): AxumPath<Uuid>,
    headers: HeaderMap,
    Json(ev): Json<TrainingRunEventInput>,
) -> Result<impl IntoResponse, ApiError> {
    verify_worker_or_run_lease(&headers, &state, run_id, ev.lease_token.as_deref())?;
    let repo = require_repo(&state)?;
    let cmd = repo
        .append_training_run_event(run_id, &ev, TRAIN_HEARTBEAT_LEASE_SECS)
        .await?;
    if let Ok(Some(run)) = repo.get_training_run(run_id).await {
        state.realtime.emit_owner_or_admin(
            "training.run_updated",
            &run.created_by,
            json!({
                "run_id": run.run_id,
                "training_project_id": run.training_project_id,
                "run_number": run.run_number,
                "status": run.status,
                "current_epoch": run.current_epoch,
                "total_epochs": run.total_epochs,
                "progress_pct": run.progress_pct,
                "best_metric_value": run.best_metric_value,
                "action": "progress",
            }),
        );
    }
    Ok(Json(json!({
        "ok": true,
        "command": cmd,
    })))
}

async fn api_complete_training_run(
    State(state): State<AppState>,
    AxumPath(run_id): AxumPath<Uuid>,
    headers: HeaderMap,
    Json(req): Json<CompleteTrainingRunInput>,
) -> Result<impl IntoResponse, ApiError> {
    verify_worker_or_run_lease(&headers, &state, run_id, req.lease_token.as_deref())?;
    let repo = require_repo(&state)?;
    let run = repo.complete_training_run(run_id, &req).await?;
    state.realtime.emit_owner_or_admin(
        "training.run_updated",
        &run.created_by,
        json!({
            "run_id": run.run_id,
            "training_project_id": run.training_project_id,
            "run_number": run.run_number,
            "status": run.status,
            "best_metric_value": run.best_metric_value,
            "action": "completed",
        }),
    );
    Ok(Json(json!({ "ok": true, "run": run })))
}

#[derive(Debug, Deserialize, Default)]
struct UploadWeightsQuery {
    kind: Option<String>,
    lease_token: Option<String>,
}

async fn api_upload_training_run_weights(
    State(state): State<AppState>,
    AxumPath(run_id): AxumPath<Uuid>,
    Query(q): Query<UploadWeightsQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<impl IntoResponse, ApiError> {
    verify_worker_or_run_lease(&headers, &state, run_id, q.lease_token.as_deref())?;
    let repo = require_repo(&state)?;
    let run = repo
        .get_training_run(run_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到训练任务: {run_id}")))?;
    let work_dir = run
        .work_dir
        .unwrap_or_else(|| format!("training-runs/run_{run_id}"));
    let fname = match q.kind.as_deref() {
        Some("onnx") => "model.onnx",
        Some("last") => "last.pt",
        _ => "best.pt",
    };
    let rel_path = format!("{work_dir}/checkpoints/{fname}");
    let full_path = resolve_safe_shared_subpath(&state.ai_shared_dir, &rel_path)?;
    if let Some(p) = full_path.parent() {
        std::fs::create_dir_all(p)
            .map_err(|e| CatalogError::Internal(format!("创建权重目录失败: {e}")))?;
    }
    let mut hasher = Sha256::new();
    hasher.update(&body);
    let sha = hex_encode(&hasher.finalize());
    std::fs::write(&full_path, &body)
        .map_err(|e| CatalogError::Internal(format!("保存回传模型权重失败: {e}")))?;
    Ok(Json(json!({
        "ok": true,
        "relative_path": rel_path,
        "sha256": sha,
        "size_bytes": body.len(),
    })))
}

async fn api_get_training_run_preview(
    State(state): State<AppState>,
    AxumPath((run_id, filename)): AxumPath<(Uuid, String)>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return Err(CatalogError::InvalidInput("预览图文件名非法".into()).into());
    }
    let principal = require_authenticated_training_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let run = repo
        .get_training_run(run_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound("训练实验不存在".into()))?;
    load_authorized_training_project(repo, &run.training_project_id.to_string(), &principal)
        .await?;
    let wd = run
        .work_dir
        .ok_or_else(|| CatalogError::NotFound("该实验无工作目录".into()))?;
    let rel = format!("{wd}/val_previews/{filename}");
    let full = resolve_safe_shared_subpath(&state.ai_shared_dir, &rel)?;
    let bytes = std::fs::read(&full)
        .map_err(|_| CatalogError::NotFound(format!("未找到验证集预览图: {filename}")))?;
    let ctype = mime_guess::from_path(&full)
        .first_or_octet_stream()
        .as_ref()
        .to_string();
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, ctype),
            (header::CACHE_CONTROL, "private, max-age=60".to_string()),
        ],
        bytes,
    )
        .into_response())
}

async fn api_publish_training_run_model(
    State(state): State<AppState>,
    AxumPath(run_id): AxumPath<Uuid>,
    headers: HeaderMap,
    Json(req): Json<PublishTrainingRunInput>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let run = repo
        .get_training_run(run_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到训练实验: {run_id}")))?;
    let proj = repo
        .get_training_project(
            &run.training_project_id.to_string(),
            Some(&principal.username),
            principal.is_admin(),
        )
        .await?
        .ok_or_else(|| CatalogError::NotFound("所属模型训练项目不存在".into()))?;
    if !proj.can_edit {
        return Err(CatalogError::Forbidden("无权发布该项目的训练成果为 AI 模型".into()).into());
    }

    let ckpt_rel = run
        .best_checkpoint_path
        .as_deref()
        .or(run.last_checkpoint_path.as_deref())
        .ok_or_else(|| {
            CatalogError::Conflict("该训练实验尚未生成可发布的模型权重文件 (best.pt)".into())
        })?;
    let src_ckpt = resolve_safe_shared_subpath(&state.ai_shared_dir, ckpt_rel)?;
    if !src_ckpt.is_file() {
        return Err(CatalogError::NotFound(format!(
            "服务器共享存储中未找到训练权重文件: {ckpt_rel}"
        ))
        .into());
    }

    let raw_code = req
        .code
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&proj.code);
    let model_code = normalize_resource_code(raw_code, "ib-model")?;
    let model_ver = req
        .version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("v1.{}", run.run_number));
    let safe_ver: String = model_ver
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' })
        .collect();

    let pub_rel_dir = format!("published-models/{model_code}_{safe_ver}");
    let pub_abs_dir = resolve_safe_shared_subpath(&state.ai_shared_dir, &pub_rel_dir)?;
    std::fs::create_dir_all(&pub_abs_dir)
        .map_err(|e| CatalogError::Internal(format!("创建发布模型目录失败: {e}")))?;

    let dst_weights_rel = format!("{pub_rel_dir}/weights.pt");
    let dst_weights_abs = pub_abs_dir.join("weights.pt");
    std::fs::copy(&src_ckpt, &dst_weights_abs)
        .map_err(|e| CatalogError::Internal(format!("固化拷贝模型权重失败: {e}")))?;

    let ckpt_bytes = std::fs::read(&dst_weights_abs)
        .map_err(|e| CatalogError::Internal(format!("校验发布权重哈希失败: {e}")))?;
    let mut hasher = Sha256::new();
    hasher.update(&ckpt_bytes);
    let sha = hex_encode(&hasher.finalize());

    let mut dst_onnx_rel = None;
    if let Some(ref onnx_rel) = run.onnx_path
        && let Ok(src_onnx) = resolve_safe_shared_subpath(&state.ai_shared_dir, onnx_rel)
        && src_onnx.is_file()
    {
        let rel = format!("{pub_rel_dir}/model.onnx");
        if std::fs::copy(&src_onnx, pub_abs_dir.join("model.onnx")).is_ok() {
            dst_onnx_rel = Some(rel);
        }
    }

    let ss_opt = if let Some(ss_id) = run.sample_set_id {
        repo.get_sample_set(&ss_id.to_string(), None, true).await?
    } else {
        None
    };
    let label_classes = ss_opt
        .as_ref()
        .map(|s| s.label_classes.clone())
        .unwrap_or_default();
    let img_size = run
        .hyperparams
        .get("img_size")
        .and_then(Value::as_i64)
        .or_else(|| ss_opt.as_ref().map(|s| s.patch_size as i64))
        .unwrap_or(512);
    let input_spec = json!({
        "channel_mode": ss_opt.as_ref().map(|s| s.channel_mode.as_str()).unwrap_or("rgb_8bit"),
        "band_count": ss_opt.as_ref().map(|s| s.band_count).unwrap_or(3),
        "band_names": ss_opt.as_ref().map(|s| s.band_names.clone()).unwrap_or_else(|| vec!["R".into(), "G".into(), "B".into()]),
        "patch_size": img_size,
        "recommend_gsd_m": ss_opt.as_ref().and_then(|s| s.target_gsd_m),
        "default_threshold": req.default_threshold.unwrap_or(0.5),
    });
    let metrics_summary = json!({
        "primary_metric_name": run.primary_metric_name,
        "best_metric_value": run.best_metric_value,
        "best_epoch": run.best_epoch,
        "latest_val_loss": run.latest_val_loss,
        "eval_report": run.eval_report,
    });

    let manifest_doc = json!({
        "schema": "imagebot.published_model.v1",
        "code": model_code,
        "version": model_ver,
        "name": req.name.trim(),
        "task_type": run.task_type,
        "arch_id": run.arch_id,
        "input_spec": input_spec,
        "label_classes": label_classes,
        "metrics_summary": metrics_summary,
        "weights_file": "weights.pt",
        "weights_sha256": sha,
        "published_by": principal.username,
        "published_at": Utc::now().to_rfc3339(),
    });
    let _ = std::fs::write(
        pub_abs_dir.join("model_manifest.json"),
        serde_json::to_vec_pretty(&manifest_doc).unwrap_or_default(),
    );

    let published = repo
        .create_published_ai_model(
            &model_code,
            &model_ver,
            req.name.trim(),
            req.description.as_deref(),
            &run.task_type,
            &run.arch_id,
            Some(proj.training_project_id),
            Some(run.run_id),
            run.sample_set_id,
            &input_spec,
            &label_classes,
            &metrics_summary,
            &dst_weights_rel,
            dst_onnx_rel.as_deref(),
            Some(&sha),
            req.is_public.unwrap_or(true),
            &principal.username,
        )
        .await?;

    state.realtime.emit_authenticated(
        "training.ai_model_updated",
        json!({
            "model_id": published.model_id,
            "code": published.code,
            "version": published.version,
            "action": "published",
        }),
    );
    Ok((StatusCode::CREATED, Json(json!({ "model": published }))))
}

// =============================================================================
// 4. 已发布 AI 模型管理与数据集全图批量解译
// =============================================================================

#[derive(Debug, Deserialize, Default)]
struct ListAiModelsQuery {
    task_type: Option<String>,
    include_archived: Option<bool>,
}

async fn api_list_ai_models(
    State(state): State<AppState>,
    Query(q): Query<ListAiModelsQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let principal = try_resolve_request_principal(&headers, &state).await?;
    let viewer = principal.as_ref().map(|p| p.username.as_str());
    let is_admin = principal.as_ref().is_some_and(|p| p.is_admin());
    let models = repo
        .list_ai_models(
            q.task_type.as_deref(),
            q.include_archived.unwrap_or(false),
            viewer,
            is_admin,
        )
        .await?;
    Ok(Json(json!({ "models": models })))
}

async fn api_get_ai_model(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let principal = try_resolve_request_principal(&headers, &state).await?;
    let viewer = principal.as_ref().map(|p| p.username.as_str());
    let is_admin = principal.as_ref().is_some_and(|p| p.is_admin());
    let model = repo
        .get_ai_model(&id_or_code)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到 AI 模型: {id_or_code}")))?;
    if model.source_kind != "BUILTIN"
        && !model.is_public
        && !is_admin
        && viewer != Some(model.published_by.as_str())
    {
        return Err(CatalogError::Forbidden("无权查看该私有发布的 AI 模型".into()).into());
    }
    Ok(Json(json!({ "model": model })))
}

#[derive(Debug, Deserialize)]
struct UpdateAiModelPayload {
    status: Option<String>,
    is_public: Option<bool>,
}

async fn api_update_ai_model(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<UpdateAiModelPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let m = repo
        .get_ai_model(&id_or_code)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到 AI 模型: {id_or_code}")))?;
    if !principal.is_admin() && m.published_by != principal.username {
        return Err(CatalogError::Forbidden("仅模型发布人或管理员可修改模型状态".into()).into());
    }
    let updated = repo
        .update_ai_model_status(m.model_id, req.status.as_deref(), req.is_public)
        .await?;
    state.realtime.emit_authenticated(
        "training.ai_model_updated",
        json!({
            "model_id": m.model_id,
            "status": updated.as_ref().map(|x| x.status.as_str()),
            "action": "updated",
        }),
    );
    Ok(Json(json!({ "model": updated })))
}

async fn api_delete_ai_model(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let m = repo
        .get_ai_model(&id_or_code)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到 AI 模型: {id_or_code}")))?;
    if m.source_kind == "BUILTIN" {
        return Err(CatalogError::Conflict("系统预置基座模型不可删除（可归档停用）".into()).into());
    }
    if !principal.is_admin() && m.published_by != principal.username {
        return Err(CatalogError::Forbidden("仅模型发布人或管理员可删除模型".into()).into());
    }
    if !m.weights_path.starts_with("builtin://")
        && let Ok(full) = resolve_safe_shared_subpath(&state.ai_shared_dir, &m.weights_path)
        && let Some(dir) = full.parent()
        && dir.starts_with(&state.ai_shared_dir)
    {
        let _ = std::fs::remove_dir_all(dir);
    }
    repo.delete_ai_model(m.model_id).await?;
    state.realtime.emit_authenticated(
        "training.ai_model_updated",
        json!({ "model_id": m.model_id, "action": "deleted" }),
    );
    Ok(Json(json!({ "deleted": true })))
}

#[derive(Debug, Deserialize)]
struct RunDatasetAiInferencePayload {
    model_id: String,
    compare_dataset_code: Option<String>,
    title: Option<String>,
    version_tag: Option<String>,
    threshold: Option<f64>,
    max_tiles: Option<usize>,
}

async fn api_run_dataset_ai_inference(
    State(state): State<AppState>,
    AxumPath(code_or_id): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<RunDatasetAiInferencePayload>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let grant = authorize_dataset_access(&state, repo, &ds, &headers, None, true).await?;
    if !grant.perms.can_edit_imagery() && !principal.is_admin() {
        return Err(
            CatalogError::Forbidden("需要数据集影像编辑权限方可执行全图 AI 解译并写入成果资产".into())
                .into(),
        );
    }

    let model = repo
        .get_ai_model(&req.model_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到所选 AI 模型: {}", req.model_id)))?;
    if model.source_kind != "BUILTIN"
        && !model.is_public
        && !principal.is_admin()
        && model.published_by != principal.username
    {
        return Err(CatalogError::Forbidden("无权调用其他用户私有发布的 AI 模型".into()).into());
    }
    let base_url = state.ai_extract_url.as_ref().ok_or_else(|| {
        CatalogError::Conflict("当前未连接 ib-modules AI 推理服务 (CATALOG_AI_EXTRACT_URL)".into())
    })?;

    let (bbox, hrefs_t1) = repo
        .resolve_dataset_mosaic_window_sources(&ds.code, None)
        .await?;
    let mut paths_t1 = Vec::new();
    for h in &hrefs_t1 {
        if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
            paths_t1.push(p.to_string_lossy().into_owned());
        }
    }
    if paths_t1.is_empty() {
        return Err(CatalogError::Conflict("当前数据集暂无本地归档 COG 原图，请先完成原图入库".into()).into());
    }

    let mut paths_t2 = Vec::new();
    let mut cmp_ds_id = None;
    if model.task_type == "change_detection" {
        let cmp_code = req.compare_dataset_code.as_deref().ok_or_else(|| {
            CatalogError::InvalidInput("变化检测模型解译需指定后时相 (T2) 对比数据集".into())
        })?;
        let cmp_ds = repo
            .get_model_dataset(cmp_code)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到对比数据集: {cmp_code}")))?;
        cmp_ds_id = Some(cmp_ds.dataset_id);
        let (_, hrefs_t2) = repo
            .resolve_dataset_mosaic_window_sources(&cmp_ds.code, None)
            .await?;
        for h in &hrefs_t2 {
            if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
                paths_t2.push(p.to_string_lossy().into_owned());
            }
        }
    }

    let weights_full_path = if model.weights_path.starts_with("builtin://") {
        model.weights_path.clone()
    } else {
        resolve_safe_shared_subpath(&state.ai_shared_dir, &model.weights_path)?
            .display()
            .to_string()
    };

    let params = json!({
        "threshold": req.threshold.unwrap_or(0.5),
        "max_tiles": req.max_tiles.unwrap_or(36).clamp(1, 256),
    });
    let infer_job = repo
        .create_ai_inference_job(
            ds.dataset_id,
            cmp_ds_id,
            model.model_id,
            &params,
            &principal.username,
        )
        .await?;

    let payload = json!({
        "job_id": infer_job.job_id,
        "bbox": bbox,
        "t1_cog_paths": paths_t1,
        "t2_cog_paths": paths_t2,
        "threshold": req.threshold.unwrap_or(0.5),
        "max_tiles": req.max_tiles.unwrap_or(36).clamp(1, 256),
        "published_model": {
            "model_id": model.model_id,
            "code": model.code,
            "version": model.version,
            "name": model.name,
            "task_type": model.task_type,
            "arch_id": model.arch_id,
            "weights_path": weights_full_path,
            "input_spec": model.input_spec,
            "label_classes": model.label_classes,
        }
    });

    let endpoint = format!("{base_url}/v1/infer-mosaic");
    let resp = state
        .ai_http_client
        .post(&endpoint)
        .timeout(std::time::Duration::from_secs(300))
        .json(&payload)
        .send()
        .await
        .map_err(|e| CatalogError::Internal(format!("请求 ib-modules 解译引擎失败: {e}")))?;
    let val: Value = resp
        .json()
        .await
        .map_err(|e| CatalogError::Internal(format!("解析解译响应失败: {e}")))?;
    if !val.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        let err_msg = val
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("全图 AI 解译执行失败");
        return Err(CatalogError::Internal(err_msg.to_string()).into());
    }

    let features = val
        .get("features")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let feat_cnt = features.len();
    let fc_doc = json!({
        "type": "FeatureCollection",
        "features": features,
    });
    let fc_bytes = serde_json::to_vec(&fc_doc)
        .map_err(|e| CatalogError::Internal(format!("序列化解译 GeoJSON 失败: {e}")))?;
    let mut hasher = Sha256::new();
    hasher.update(&fc_bytes);
    let sha = hex_encode(&hasher.finalize());

    let asset_id = Uuid::new_v4();
    let ver_tag = req
        .version_tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("{}-{}", model.code, model.version));
    let asset_title = req
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("{} ({}) 自动解译成果", model.name, model.version));

    let rel_asset_path = format!(
        "datasets/{}/inferences/{asset_id}_ai_infer.geojson",
        ds.code
    );
    let (stored_href, _, _) = state
        .storage
        .write_managed_bytes(&rel_asset_path, &fc_bytes)
        .await?;

    let (saved_asset, _) = repo
        .upsert_dataset_asset(&UpsertDatasetAssetInput {
            asset_id,
            dataset_id: ds.dataset_id,
            asset_category: "INFERENCE".into(),
            asset_key: ver_tag,
            title: asset_title,
            data_format: "VECTOR".into(),
            model_name: Some(format!("{} {}", model.name, model.version)),
            source_item_id: None,
            footprint_geojson: None,
            bbox: Some(bbox),
            feature_count: Some(feat_cnt as i32),
            storage_backend: state.storage.active_backend_kind(),
            href: stored_href,
            mime_type: "application/geo+json".into(),
            file_size_bytes: Some(fc_bytes.len() as i64),
            checksum_sha256: Some(sha),
            raster_meta: None,
            extra_metadata: json!({
                "model_id": model.model_id,
                "arch_id": model.arch_id,
                "detected_features": feat_cnt,
                "inference_ms": val.get("inference_ms"),
            }),
            created_by: Some(principal.username),
        })
        .await?;

    let processed_tiles = val
        .get("processed_tiles")
        .and_then(Value::as_i64)
        .unwrap_or(1) as i32;
    let _ = repo
        .complete_ai_inference_job(
            infer_job.job_id,
            "COMPLETED",
            processed_tiles,
            processed_tiles,
            feat_cnt as i32,
            Some(saved_asset.asset_id),
            None,
        )
        .await;

    state.realtime.emit_authenticated(
        "dataset.ai_inference_completed",
        json!({
            "dataset_id": ds.dataset_id,
            "dataset_code": ds.code,
            "asset_id": saved_asset.asset_id,
            "feature_count": feat_cnt,
        }),
    );

    Ok(Json(json!({
        "ok": true,
        "feature_count": feat_cnt,
        "detected_count": feat_cnt,
        "asset": saved_asset,
    })))
}
