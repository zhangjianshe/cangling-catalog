use std::{
    collections::HashMap,
    io::{Cursor, Read as _, Write as _},
    path::{Component, Path, PathBuf},
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Multipart, Path as AxumPath, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post},
};
use catalog_core::{
    AiWorkerHeartbeatInput, CatalogError, CompleteTrainingRunInput, CreateInferenceProjectInput,
    CreateSampleSetRecordInput, CreateTrainingProjectInput, CreateTrainingRunInput,
    DatasetGridCell, DatasetLabelClass, DatasetSampleFeature, PublishTrainingRunInput, SampleSet,
    TrainingRunEventInput, UpdateInferenceProjectInput, UpdateTrainingProjectInput,
    UpsertDatasetAssetInput, UpsertSampleSetGrantInput, hex_encode,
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

    let sample_set_import_route = Router::new()
        .route(
            "/api/v1/model/sample-sets/import",
            post(api_import_sample_set_zip),
        )
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024 * 1024));

    Router::new()
        .route(
            "/api/v1/training/architectures",
            get(api_list_training_architectures),
        )
        .route("/api/v1/training/workers", get(api_list_ai_workers))
        .route(
            "/api/v1/training/workers/{worker_id}/paused",
            patch(api_set_ai_worker_paused),
        )
        .route("/api/v1/compute/queue", get(api_get_compute_queue))
        .route(
            "/api/v1/compute/queue/{kind}/{id}/priority",
            patch(api_update_compute_queue_priority),
        )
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
        .route(
            "/api/v1/model/datasets/{code_or_id}/ai-infer/jobs",
            get(api_list_dataset_ai_inference_jobs),
        )
        .route(
            "/api/v1/ai-inference/jobs",
            get(api_list_user_ai_inference_jobs),
        )
        .route(
            "/api/v1/ai-inference/jobs/{job_id}/stop",
            post(api_stop_ai_inference_job),
        )
        .route(
            "/api/v1/ai-inference/jobs/{job_id}",
            delete(api_delete_ai_inference_job),
        )
        .route(
            "/api/v1/ai-inference/jobs/claim",
            post(api_claim_ai_inference_job),
        )
        .route(
            "/api/v1/ai-inference/jobs/{job_id}/progress",
            post(api_report_ai_inference_job_progress),
        )
        .merge(
            Router::new()
                .route(
                    "/api/v1/ai-inference/jobs/{job_id}/complete",
                    post(api_complete_ai_inference_job),
                )
                .layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/assets/{asset_id}/features",
            get(api_query_inference_asset_features).post(api_create_inference_feature),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/assets/{asset_id}/features/{feature_id}",
            axum::routing::patch(api_update_inference_feature).delete(api_delete_inference_feature),
        )
        .route(
            "/api/v1/inference/projects",
            get(api_list_inference_projects).post(api_create_inference_project),
        )
        .route(
            "/api/v1/inference/projects/{id_or_code}",
            get(api_get_inference_project)
                .patch(api_update_inference_project)
                .delete(api_delete_inference_project),
        )
        .route(
            "/api/v1/model/datasets/{code_or_id}/assets/{asset_id}/export",
            get(api_export_inference_asset_format),
        )
        .route(
            "/tiles/dataset-asset-mvt/{code_or_id}/{asset_id}/{z}/{x}/{y_pbf}",
            get(api_tile_inference_asset_mvt),
        )
        .merge(weights_upload_route)
        .merge(sample_set_import_route)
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

#[derive(Debug, Deserialize)]
struct AdjustComputePriorityRequest {
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    priority: Option<i32>,
}

async fn api_get_compute_queue(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let principal = try_resolve_request_principal(&headers, &state).await?;
    let is_admin = principal.as_ref().is_some_and(|p| p.is_admin());
    let viewer = principal.as_ref().map(|p| p.username.as_str());

    let inference_jobs = if let Some(u) = viewer {
        let all = repo
            .list_user_ai_inference_jobs(u, is_admin, None, 120)
            .await?;
        all.into_iter()
            .filter(|j| matches!(j.status.as_str(), "RUNNING" | "STOPPING" | "QUEUED"))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let training_runs = if viewer.is_some() {
        repo.list_active_compute_training_runs(viewer, is_admin, 120)
            .await?
    } else {
        Vec::new()
    };

    Ok(Json(json!({
        "can_manage_priority": is_admin,
        "inference_jobs": inference_jobs,
        "training_runs": training_runs,
    })))
}

async fn api_update_compute_queue_priority(
    State(state): State<AppState>,
    AxumPath((kind, id)): AxumPath<(String, Uuid)>,
    headers: HeaderMap,
    Json(req): Json<AdjustComputePriorityRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    if !principal.is_admin() {
        return Err(
            CatalogError::Forbidden("仅管理员可调整算力任务队列的调度优先级".into()).into(),
        );
    }
    let repo = require_repo(&state)?;
    let action = req
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("set");
    let new_prio = repo
        .adjust_compute_task_priority(&kind, id, action, req.priority)
        .await?;

    Ok(Json(json!({
        "ok": true,
        "kind": kind,
        "id": id,
        "priority": new_prio,
    })))
}

#[derive(Debug, Deserialize)]
struct SetWorkerPausedRequest {
    paused: bool,
}

async fn api_set_ai_worker_paused(
    State(state): State<AppState>,
    AxumPath(worker_id): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<SetWorkerPausedRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    if !principal.is_admin() {
        return Err(
            CatalogError::Forbidden("仅管理员可暂停或恢复算力节点接受任务".into()).into(),
        );
    }
    let repo = require_repo(&state)?;
    let paused = repo.set_ai_worker_paused(&worker_id, req.paused).await?;
    Ok(Json(json!({
        "ok": true,
        "worker_id": worker_id,
        "paused": paused,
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
    q: Option<String>,
    page: Option<i64>,
    page_size: Option<i64>,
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

    let is_paged = q.page.is_some() || q.page_size.is_some();
    let page = q.page.unwrap_or(1).max(1);
    let page_size_opt = if is_paged {
        Some(q.page_size.unwrap_or(12).clamp(1, 100))
    } else {
        None
    };
    let offset_opt = page_size_opt.map(|ps| (page - 1) * ps);

    let (items, total) = repo
        .list_sample_sets_paged(
            q.task_type.as_deref(),
            q.source_project_id,
            q.training_project_id,
            q.q.as_deref(),
            page_size_opt,
            offset_opt,
            viewer,
            is_admin,
        )
        .await?;

    let eff_page_size = page_size_opt.unwrap_or_else(|| total.max(1));
    let total_pages = if total <= 0 {
        1
    } else {
        (total + eff_page_size - 1) / eff_page_size
    };

    Ok(Json(json!({
        "sample_sets": items,
        "total": total,
        "page": if is_paged { page } else { 1 },
        "page_size": eff_page_size,
        "total_pages": total_pages,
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

    if repo.is_ai_worker_paused(&req.worker_id).await? {
        state
            .realtime
            .notify_ai_worker_heartbeat(&req, req.active_run_id);
        return Ok(StatusCode::NO_CONTENT.into_response());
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
    #[serde(default)]
    project_id: Option<Uuid>,
    model_id: String,
    compare_dataset_code: Option<String>,
    title: Option<String>,
    version_tag: Option<String>,
    threshold: Option<f64>,
    #[serde(default)]
    aoi_mode: Option<String>,
    #[serde(default)]
    aoi_bbox: Option<[f64; 4]>,
    #[serde(default)]
    gsd_mode: Option<String>,
    #[serde(default)]
    patch_size: Option<i32>,
    #[serde(default)]
    overlap_px: Option<i32>,
    #[serde(default)]
    merge_seam_polygons: Option<bool>,
}

fn intersect_wgs84_bbox(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let w = a[0].max(b[0]);
    let s = a[1].max(b[1]);
    let e = a[2].min(b[2]);
    let n = a[3].min(b[3]);
    if w.is_finite() && s.is_finite() && e.is_finite() && n.is_finite() && w < e && s < n {
        Some([w, s, e, n])
    } else {
        None
    }
}

fn estimate_native_gsd_grid(
    bbox: [f64; 4],
    target_gsd_m: f64,
    patch_px: i32,
    overlap_px: i32,
) -> (usize, usize, usize) {
    let [w, s, e, n] = bbox;
    let mid_lat = 0.5 * (s + n);
    let cos_lat = mid_lat.to_radians().cos().abs().max(0.15);
    let span_w_m = (e - w).abs() * 111_320.0 * cos_lat;
    let span_h_m = (n - s).abs() * 110_540.0;
    let gsd = target_gsd_m.clamp(0.05, 500.0);
    let p_m = (patch_px.max(64) as f64) * gsd;
    let stride_px = (patch_px - overlap_px).max(64) as f64;
    let stride_m = stride_px * gsd;
    let cols = if span_w_m <= p_m {
        1
    } else {
        1 + ((span_w_m - p_m) / stride_m).ceil().max(0.0) as usize
    };
    let rows = if span_h_m <= p_m {
        1
    } else {
        1 + ((span_h_m - p_m) / stride_m).ceil().max(0.0) as usize
    };
    (cols, rows, cols.saturating_mul(rows))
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
            CatalogError::Forbidden("需要数据集影像编辑权限方可执行 AI 解译并写入成果资产".into())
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

    let (ds_bbox, hrefs_t1) = repo
        .resolve_dataset_mosaic_window_sources(&ds.code, None)
        .await?;
    let mut paths_t1 = Vec::new();
    for h in &hrefs_t1 {
        if let Ok(p) = state.storage.resolve_gdal_dataset_path(h) {
            paths_t1.push(p.to_string_lossy().into_owned());
        }
    }
    if paths_t1.is_empty() {
        return Err(
            CatalogError::Conflict("当前数据集暂无本地归档 COG 原图，请先完成原图入库".into())
                .into(),
        );
    }

    let aoi_mode = match req.aoi_mode.as_deref().unwrap_or("viewport") {
        "custom_bbox" => "custom_bbox",
        "full_dataset" => "full_dataset",
        _ => "viewport",
    };
    let effective_bbox = if aoi_mode == "full_dataset" {
        ds_bbox
    } else if let Some(b) = req.aoi_bbox {
        intersect_wgs84_bbox(ds_bbox, b).ok_or_else(|| {
            CatalogError::InvalidInput("当前视野或框选范围与数据集影像无空间交集，请调整视野后重试".into())
        })?
    } else {
        ds_bbox
    };

    let mut cmp_ds_id = None;
    let mut cmp_ds_code = None;
    let raw_cmp_code = req
        .compare_dataset_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if model.task_type == "change_detection" {
        let cmp_code = raw_cmp_code.ok_or_else(|| {
            CatalogError::InvalidInput("变化检测模型解译需指定后时相 (T2) 对比数据集".into())
        })?;
        let cmp_ds = repo
            .get_model_dataset(cmp_code)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到对比数据集: {cmp_code}")))?;
        cmp_ds_id = Some(cmp_ds.dataset_id);
        cmp_ds_code = Some(cmp_ds.code.clone());
    } else if let Some(cmp_code) = raw_cmp_code {
        // 支持 FTW 等可选双时相分割基座传入跨季第二时相 (T2) 数据集以显著提升田块边界切分精度
        let cmp_ds = repo
            .get_model_dataset(cmp_code)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到第二时相数据集: {cmp_code}")))?;
        cmp_ds_id = Some(cmp_ds.dataset_id);
        cmp_ds_code = Some(cmp_ds.code.clone());
    }

    let (_, native_gsd_m) = repo
        .list_dataset_inference_scene_geoms(ds.dataset_id)
        .await?;
    let model_gsd_m = model
        .input_spec
        .get("target_gsd_m")
        .and_then(Value::as_f64)
        .filter(|g| g.is_finite() && *g > 0.0);
    let gsd_mode = if req.gsd_mode.as_deref() == Some("native_imagery") {
        "native_imagery"
    } else {
        "model_gsd"
    };
    let target_gsd_m = match gsd_mode {
        "native_imagery" => native_gsd_m.or(model_gsd_m).unwrap_or(0.65),
        _ => model_gsd_m.or(native_gsd_m).unwrap_or(0.65),
    };
    let default_patch_size = model
        .input_spec
        .get("patch_size")
        .and_then(Value::as_i64)
        .unwrap_or(512)
        .clamp(128, 2048) as i32;
    let patch_size = req
        .patch_size
        .unwrap_or(default_patch_size)
        .clamp(128, 2048);
    let overlap_px = if model.task_type == "classification" {
        0
    } else {
        req.overlap_px.unwrap_or(64).clamp(0, patch_size / 2)
    };
    let (_est_cols, _est_rows, est_tiles) =
        estimate_native_gsd_grid(effective_bbox, target_gsd_m, patch_size, overlap_px);

    let threshold = req.threshold.unwrap_or(0.45).clamp(0.05, 0.95);
    let merge_seam_polygons = req.merge_seam_polygons.unwrap_or(true);
    let ver_tag = req
        .version_tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            format!(
                "{}-{}-{}",
                model.code,
                model.version,
                Utc::now().format("%Y%m%d%H%M%S")
            )
        });
    let scope_label = match aoi_mode {
        "viewport" => "视野原生解译",
        "custom_bbox" => "框选 AOI 解译",
        _ => "全幅面原生解译",
    };
    let asset_title = req
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("{} ({}) {}", model.name, model.version, scope_label));

    let params = json!({
        "aoi_mode": aoi_mode,
        "aoi_bbox": effective_bbox,
        "gsd_mode": gsd_mode,
        "target_gsd_m": target_gsd_m,
        "native_gsd_m": native_gsd_m,
        "model_gsd_m": model_gsd_m,
        "patch_size": patch_size,
        "overlap_px": overlap_px,
        "threshold": threshold,
        "merge_seam_polygons": merge_seam_polygons,
        "estimated_tiles": est_tiles,
        "title": asset_title,
        "version_tag": ver_tag,
        "compare_dataset_code": cmp_ds_code,
    });

    let infer_job = repo
        .create_ai_inference_job_with_project(
            req.project_id,
            ds.dataset_id,
            cmp_ds_id,
            model.model_id,
            &params,
            &principal.username,
        )
        .await?;

    state.realtime.emit_owner_or_admin(
        "dataset.ai_inference_updated",
        &infer_job.created_by,
        json!({
            "job_id": infer_job.job_id,
            "project_id": infer_job.project_id,
            "run_number": infer_job.run_number,
            "dataset_id": infer_job.dataset_id,
            "dataset_code": ds.code,
            "model_name": model.name,
            "status": infer_job.status,
            "progress_pct": 0.0,
            "processed_tiles": 0,
            "total_tiles": est_tiles,
            "detected_count": 0,
            "action": "queued",
        }),
    );

    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "ok": true,
            "async": true,
            "job": infer_job,
        })),
    ))
}

async fn api_list_dataset_ai_inference_jobs(
    State(state): State<AppState>,
    AxumPath(code_or_id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let _ = authorize_dataset_access(&state, repo, &ds, &headers, None, false).await?;
    let jobs = repo
        .list_dataset_ai_inference_jobs(ds.dataset_id, 15)
        .await?;
    Ok(Json(json!({ "jobs": jobs })))
}

async fn api_stop_ai_inference_job(
    State(state): State<AppState>,
    AxumPath(job_id): AxumPath<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let existing = repo
        .get_ai_inference_job(job_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到解译任务: {job_id}")))?;
    if !principal.is_admin() && existing.created_by != principal.username {
        return Err(CatalogError::Forbidden("仅任务发起人或管理员可中止解译任务".into()).into());
    }
    let updated = repo.request_stop_ai_inference_job(job_id).await?;
    if let Some(ref j) = updated {
        state.realtime.emit_owner_or_admin(
            "dataset.ai_inference_updated",
            &j.created_by,
            json!({
                "job_id": j.job_id,
                "dataset_id": j.dataset_id,
                "dataset_code": j.dataset_code,
                "model_name": j.model_name,
                "status": j.status,
                "progress_pct": j.progress_pct,
                "processed_tiles": j.processed_tiles,
                "total_tiles": j.total_tiles,
                "detected_count": j.detected_count,
                "action": "stop_requested",
            }),
        );
    }
    Ok(Json(json!({ "job": updated })))
}

async fn api_delete_ai_inference_job(
    State(state): State<AppState>,
    AxumPath(job_id): AxumPath<Uuid>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let job = repo
        .get_ai_inference_job(job_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到解译任务: {job_id}")))?;
    if !principal.is_admin() && job.created_by != principal.username {
        return Err(CatalogError::Forbidden("仅任务发起人或管理员可删除解译任务记录".into()).into());
    }
    if matches!(job.status.as_str(), "QUEUED" | "RUNNING" | "STOPPING") {
        return Err(CatalogError::Conflict("任务仍在执行中，请先停止后再删除".into()).into());
    }
    let mut removed_asset = false;
    let mut removed_file = false;
    if let Some(asset_id) = job.result_asset_id {
        if let Ok(deleted_asset) = repo.delete_dataset_asset(job.dataset_id, asset_id).await {
            removed_asset = true;
            removed_file = state
                .storage
                .delete_managed_href(&deleted_asset.href)
                .await
                .unwrap_or(false);
        }
    }
    let deleted = repo.delete_ai_inference_job(job_id).await?;
    Ok(Json(json!({
        "ok": true,
        "deleted": deleted,
        "removed_asset": removed_asset,
        "removed_file": removed_file,
        "job_id": job_id,
    })))
}

#[derive(Debug, Deserialize)]
struct ClaimAiInferenceJobPayload {
    worker_id: String,
}

fn resolve_worker_cog_path(state: &AppState, href: &str) -> Result<String, CatalogError> {
    if href.trim().starts_with("s3://")
        && let Some(s3) = state.storage.s3()
    {
        let signed = s3.presign_get_href(href, 14_400)?;
        return Ok(format!("/vsicurl/{signed}"));
    }
    Ok(state
        .storage
        .resolve_gdal_dataset_path(href)?
        .to_string_lossy()
        .into_owned())
}

async fn api_claim_ai_inference_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ClaimAiInferenceJobPayload>,
) -> Result<Response, ApiError> {
    verify_machine_or_admin(&headers, &state).await?;
    let repo = require_repo(&state)?;
    if repo.is_ai_worker_paused(&req.worker_id).await? {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let Some(job) = repo
        .claim_next_queued_ai_inference_job(&req.worker_id, TRAIN_HEARTBEAT_LEASE_SECS)
        .await?
    else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };

    let ds_code = job
        .dataset_code
        .clone()
        .ok_or_else(|| CatalogError::Internal("解译任务缺少数据集编码".into()))?;
    let aoi_bbox: Option<[f64; 4]> = job
        .params
        .get("aoi_bbox")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let (bbox, hrefs_t1) = repo
        .resolve_dataset_mosaic_window_sources(&ds_code, aoi_bbox)
        .await?;
    let mut paths_t1 = Vec::new();
    for h in &hrefs_t1 {
        if let Ok(p) = resolve_worker_cog_path(&state, h) {
            paths_t1.push(p);
        }
    }
    let mut paths_t2 = Vec::new();
    if let Some(ref cmp_code) = job.compare_dataset_code
        && let Ok((_, hrefs_t2)) = repo
            .resolve_dataset_mosaic_window_sources(cmp_code, Some(bbox))
            .await
    {
        for h in &hrefs_t2 {
            if let Ok(p) = resolve_worker_cog_path(&state, h) {
                paths_t2.push(p);
            }
        }
    }

    let (footprints, _) = repo
        .list_dataset_inference_scene_geoms(job.dataset_id)
        .await?;

    let model = repo
        .get_ai_model(&job.model_id.to_string())
        .await?
        .ok_or_else(|| CatalogError::NotFound("解译任务关联 AI 模型不存在".into()))?;
    let weights_full_path = if model.weights_path.starts_with("builtin://") {
        model.weights_path.clone()
    } else {
        resolve_safe_shared_subpath(&state.ai_shared_dir, &model.weights_path)?
            .display()
            .to_string()
    };

    let exp_unix = Utc::now().timestamp() + TRAIN_TOKEN_TTL_SECS;
    let lease_token = state
        .lease_signer
        .issue(job.job_id, "infer_job", exp_unix)?;

    state.realtime.emit_owner_or_admin(
        "dataset.ai_inference_updated",
        &job.created_by,
        json!({
            "job_id": job.job_id,
            "project_id": job.project_id,
            "run_number": job.run_number,
            "dataset_id": job.dataset_id,
            "dataset_code": ds_code,
            "model_name": model.name,
            "status": "RUNNING",
            "worker_id": req.worker_id,
            "progress_pct": 0.0,
            "processed_tiles": 0,
            "total_tiles": job.params.get("estimated_tiles").and_then(Value::as_i64).unwrap_or(0),
            "detected_count": 0,
            "action": "claimed",
        }),
    );

    Ok(Json(json!({
        "job": job,
        "lease_token": lease_token,
        "bbox": bbox,
        "t1_cog_paths": paths_t1,
        "t2_cog_paths": paths_t2,
        "footprints": footprints,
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
    }))
    .into_response())
}

#[derive(Debug, Deserialize)]
struct ReportAiInferenceProgressPayload {
    lease_token: Option<String>,
    processed_tiles: i32,
    total_tiles: i32,
    detected_count: i32,
    progress_pct: f64,
}

async fn api_report_ai_inference_job_progress(
    State(state): State<AppState>,
    AxumPath(job_id): AxumPath<Uuid>,
    headers: HeaderMap,
    Json(req): Json<ReportAiInferenceProgressPayload>,
) -> Result<impl IntoResponse, ApiError> {
    if verify_machine_or_admin(&headers, &state).await.is_err() {
        let tok = req.lease_token.as_deref().unwrap_or("");
        state.lease_signer.verify(tok, job_id, "infer_job", Utc::now().timestamp())?;
    }
    let repo = require_repo(&state)?;
    let cmd = repo
        .update_ai_inference_job_progress(
            job_id,
            req.processed_tiles,
            req.total_tiles,
            req.detected_count,
            req.progress_pct,
            TRAIN_HEARTBEAT_LEASE_SECS,
        )
        .await?;
    if let Ok(Some(j)) = repo.get_ai_inference_job(job_id).await {
        state.realtime.emit_owner_or_admin(
            "dataset.ai_inference_updated",
            &j.created_by,
            json!({
                "job_id": j.job_id,
                "dataset_id": j.dataset_id,
                "dataset_code": j.dataset_code,
                "model_name": j.model_name,
                "status": j.status,
                "progress_pct": j.progress_pct,
                "processed_tiles": j.processed_tiles,
                "total_tiles": j.total_tiles,
                "detected_count": j.detected_count,
                "action": "progress",
            }),
        );
    }
    Ok(Json(json!({ "ok": true, "command": cmd })))
}

#[derive(Debug, Deserialize)]
struct CompleteAiInferenceJobPayload {
    lease_token: Option<String>,
    status: String,
    processed_tiles: Option<i32>,
    total_tiles: Option<i32>,
    #[serde(default)]
    features: Vec<Value>,
    inference_ms: Option<f64>,
    error_message: Option<String>,
}

async fn api_complete_ai_inference_job(
    State(state): State<AppState>,
    AxumPath(job_id): AxumPath<Uuid>,
    headers: HeaderMap,
    Json(req): Json<CompleteAiInferenceJobPayload>,
) -> Result<impl IntoResponse, ApiError> {
    if verify_machine_or_admin(&headers, &state).await.is_err() {
        let tok = req.lease_token.as_deref().unwrap_or("");
        state.lease_signer.verify(tok, job_id, "infer_job", Utc::now().timestamp())?;
    }
    let repo = require_repo(&state)?;
    let job = repo
        .get_ai_inference_job(job_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到解译任务: {job_id}")))?;
    let ds_code = job
        .dataset_code
        .clone()
        .ok_or_else(|| CatalogError::Internal("解译任务缺少数据集编码".into()))?;
    let final_status = match req.status.to_ascii_uppercase().as_str() {
        "COMPLETED" => "COMPLETED",
        "STOPPED" => "STOPPED",
        _ => "FAILED",
    };
    let processed = req.processed_tiles.unwrap_or(job.processed_tiles);
    let total = req.total_tiles.unwrap_or(job.total_tiles).max(processed);
    let feat_cnt = req.features.len();

    let mut saved_asset_id = None;
    if final_status == "COMPLETED" || (final_status == "STOPPED" && feat_cnt > 0) {
        let model = repo.get_ai_model(&job.model_id.to_string()).await?;
        let fc_doc = json!({
            "type": "FeatureCollection",
            "features": req.features,
        });
        let fc_bytes = serde_json::to_vec(&fc_doc)
            .map_err(|e| CatalogError::Internal(format!("序列化解译 GeoJSON 失败: {e}")))?;
        let mut hasher = Sha256::new();
        hasher.update(&fc_bytes);
        let sha = hex_encode(&hasher.finalize());

        let asset_id = Uuid::new_v4();
        let ver_tag = job
            .params
            .get("version_tag")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("infer-{}", &asset_id.to_string()[..8]));
        let asset_title = job
            .params
            .get("title")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .unwrap_or_else(|| {
                format!(
                    "{} 自动解译成果",
                    job.model_name.as_deref().unwrap_or("AI 模型")
                )
            });
        let aoi_bbox: Option<[f64; 4]> = job
            .params
            .get("aoi_bbox")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let rel_asset_path = format!(
            "datasets/{}/inferences/{asset_id}_ai_infer.geojson",
            ds_code
        );
        let (stored_href, _, _) = state
            .storage
            .write_managed_bytes(&rel_asset_path, &fc_bytes)
            .await?;
        let (saved_asset, _) = repo
            .upsert_dataset_asset(&UpsertDatasetAssetInput {
                asset_id,
                dataset_id: job.dataset_id,
                asset_category: "INFERENCE".into(),
                asset_key: ver_tag,
                title: asset_title,
                data_format: "VECTOR".into(),
                model_name: model
                    .as_ref()
                    .map(|m| format!("{} {}", m.name, m.version))
                    .or_else(|| job.model_name.clone()),
                source_item_id: None,
                footprint_geojson: None,
                bbox: aoi_bbox,
                feature_count: Some(feat_cnt as i32),
                storage_backend: state.storage.active_backend_kind(),
                href: stored_href,
                mime_type: "application/geo+json".into(),
                file_size_bytes: Some(fc_bytes.len() as i64),
                checksum_sha256: Some(sha),
                raster_meta: None,
                extra_metadata: json!({
                    "job_id": job.job_id,
                    "model_id": job.model_id,
                    "arch_id": model.as_ref().map(|m| m.arch_id.as_str()),
                    "aoi_mode": job.params.get("aoi_mode"),
                    "target_gsd_m": job.params.get("target_gsd_m"),
                    "overlap_px": job.params.get("overlap_px"),
                    "processed_tiles": processed,
                    "total_tiles": total,
                    "detected_features": feat_cnt,
                    "inference_ms": req.inference_ms,
                }),
                created_by: Some(job.created_by.clone()),
            })
            .await?;
        if let Some(pid) = job.project_id {
            let _ = repo.set_asset_inference_project(saved_asset.asset_id, pid).await;
        }
        if !req.features.is_empty() {
            if let Err(err) = repo
                .bulk_insert_inference_features(saved_asset.asset_id, job.dataset_id, &req.features)
                .await
            {
                tracing::warn!(
                    asset_id = %saved_asset.asset_id,
                    "同步解译图斑至 PostGIS cc_inference_features 失败: {err}"
                );
            }
        }
        saved_asset_id = Some(saved_asset.asset_id);
    }

    repo.complete_ai_inference_job(
        job_id,
        final_status,
        processed,
        total,
        feat_cnt as i32,
        saved_asset_id,
        req.error_message.as_deref(),
    )
    .await?;

    state.realtime.emit_owner_or_admin(
        "dataset.ai_inference_updated",
        &job.created_by,
        json!({
            "job_id": job.job_id,
            "project_id": job.project_id,
            "run_number": job.run_number,
            "dataset_id": job.dataset_id,
            "dataset_code": ds_code,
            "model_name": job.model_name,
            "status": final_status,
            "progress_pct": if final_status == "COMPLETED" { 100.0 } else { job.progress_pct },
            "processed_tiles": processed,
            "total_tiles": total,
            "detected_count": feat_cnt,
            "asset_id": saved_asset_id,
            "error_message": req.error_message,
            "action": "completed",
        }),
    );

    Ok(Json(json!({
        "ok": true,
        "job_id": job_id,
        "status": final_status,
        "asset_id": saved_asset_id,
        "detected_count": feat_cnt,
    })))
}

// ===========================================================================
// PostGIS 空间解译图斑（cc_inference_features）：懒回填 / 视口抽稀 / MVT / 修编 / 多格式导出
// ===========================================================================

async fn ensure_inference_features_hydrated(
    state: &AppState,
    repo: &catalog_storage::CatalogRepository,
    dataset_id: Uuid,
    asset: &catalog_core::DatasetAsset,
) -> Result<i64, CatalogError> {
    let existing = repo.count_inference_features(asset.asset_id).await?;
    if existing > 0 {
        return Ok(existing);
    }
    if !asset.data_format.eq_ignore_ascii_case("VECTOR") {
        return Ok(0);
    }
    if asset.feature_count.unwrap_or(0) <= 0 {
        return Ok(0);
    }
    // 存量资产懒回填：从 S3 / POSIX 读取历史 GeoJSON 一次性导入 PostGIS
    let raw = state.storage.read_all(&asset.href).await?;
    let parsed: Value = serde_json::from_slice(&raw)
        .map_err(|e| CatalogError::Internal(format!("解析历史解译 GeoJSON 失败: {e}")))?;
    let feats: Vec<Value> = if let Some(arr) = parsed.get("features").and_then(Value::as_array) {
        arr.clone()
    } else if parsed.get("type").and_then(Value::as_str) == Some("Feature") {
        vec![parsed]
    } else {
        Vec::new()
    };
    if feats.is_empty() {
        return Ok(0);
    }
    repo.bulk_insert_inference_features(asset.asset_id, dataset_id, &feats)
        .await
}

fn parse_bbox_csv(raw: &str) -> Option<[f64; 4]> {
    let nums: Vec<f64> = raw
        .split(',')
        .filter_map(|s| s.trim().parse::<f64>().ok())
        .collect();
    if nums.len() == 4
        && nums.iter().all(|v| v.is_finite())
        && nums[0] < nums[2]
        && nums[1] < nums[3]
    {
        Some([nums[0], nums[1], nums[2], nums[3]])
    } else {
        None
    }
}

#[derive(Debug, Deserialize, Default)]
struct QueryInferenceFeaturesParams {
    bbox: Option<String>,
    simplify_deg: Option<f64>,
    strip_holes: Option<bool>,
    limit: Option<i64>,
    access_token: Option<String>,
    token: Option<String>,
}

async fn api_query_inference_asset_features(
    State(state): State<AppState>,
    AxumPath((code_or_id, asset_id)): AxumPath<(String, Uuid)>,
    Query(q): Query<QueryInferenceFeaturesParams>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let _grant = authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;
    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;

    let _ = ensure_inference_features_hydrated(&state, repo, ds.dataset_id, &asset).await?;
    let bbox = q.bbox.as_deref().and_then(parse_bbox_csv);
    let simplify_deg = q.simplify_deg.unwrap_or(0.0);
    let strip_holes = q.strip_holes.unwrap_or(false);
    let limit = q.limit.unwrap_or(220);

    let (features, total_count) = repo
        .query_inference_features_viewport(asset_id, bbox, simplify_deg, strip_holes, limit)
        .await?;

    Ok(Json(json!({
        "type": "FeatureCollection",
        "asset_id": asset_id,
        "total_count": total_count,
        "returned_count": features.len(),
        "features": features,
    })))
}

#[derive(Debug, Deserialize)]
struct UpdateInferenceFeaturePayload {
    class_id: Option<i32>,
    class_name: Option<String>,
    geometry: Option<Value>,
    properties: Option<Value>,
}

async fn api_update_inference_feature(
    State(state): State<AppState>,
    AxumPath((code_or_id, asset_id, feature_id)): AxumPath<(String, Uuid, Uuid)>,
    headers: HeaderMap,
    Json(req): Json<UpdateInferenceFeaturePayload>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let _grant = authorize_dataset_access(&state, repo, &ds, &headers, None, true).await?;
    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;
    let _ = ensure_inference_features_hydrated(&state, repo, ds.dataset_id, &asset).await?;

    let updated = repo
        .update_inference_feature(
            asset_id,
            feature_id,
            req.class_id,
            req.class_name.as_deref(),
            req.geometry.as_ref(),
            req.properties.as_ref(),
        )
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到解译图斑: {feature_id}")))?;

    Ok(Json(json!({
        "ok": true,
        "feature": updated,
    })))
}

async fn api_delete_inference_feature(
    State(state): State<AppState>,
    AxumPath((code_or_id, asset_id, feature_id)): AxumPath<(String, Uuid, Uuid)>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let _grant = authorize_dataset_access(&state, repo, &ds, &headers, None, true).await?;
    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;
    let _ = ensure_inference_features_hydrated(&state, repo, ds.dataset_id, &asset).await?;

    let (deleted, remaining) = repo.delete_inference_feature(asset_id, feature_id).await?;
    if !deleted {
        return Err(CatalogError::NotFound(format!("未找到解译图斑: {feature_id}")).into());
    }
    Ok(Json(json!({
        "ok": true,
        "deleted": true,
        "feature_id": feature_id,
        "remaining_count": remaining,
    })))
}

#[derive(Debug, Deserialize, Default)]
struct ExportInferenceAssetQuery {
    format: Option<String>,
    access_token: Option<String>,
    token: Option<String>,
}

async fn api_export_inference_asset_format(
    State(state): State<AppState>,
    AxumPath((code_or_id, asset_id)): AxumPath<(String, Uuid)>,
    Query(q): Query<ExportInferenceAssetQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let _grant = authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;
    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;

    let _ = ensure_inference_features_hydrated(&state, repo, ds.dataset_id, &asset).await?;
    let features = repo.export_inference_features_geojson(asset_id).await?;
    let fc_bytes = serde_json::to_vec(&json!({
        "type": "FeatureCollection",
        "features": features,
    }))
    .map_err(|e| CatalogError::Internal(format!("序列化导出 GeoJSON 失败: {e}")))?;

    let fmt = q
        .format
        .as_deref()
        .unwrap_or("geojson")
        .trim()
        .to_ascii_lowercase();
    let safe_stem = normalize_resource_code(&asset.asset_key, &asset_id.to_string()[..8])
        .unwrap_or_else(|_| format!("infer-{}", &asset_id.to_string()[..8]));

    if fmt == "geojson" || fmt == "json" {
        let disp = format!("attachment; filename=\"{safe_stem}.geojson\"");
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/geo+json; charset=utf-8")
            .header(header::CONTENT_DISPOSITION, disp)
            .body(axum::body::Body::from(fc_bytes))
            .map_err(|e| CatalogError::Internal(format!("构造导出响应失败: {e}")).into());
    }

    let (driver, ext, mime) = match fmt.as_str() {
        "gpkg" | "geopackage" => ("GPKG", "gpkg", "application/geopackage+sqlite3"),
        "fgb" | "flatgeobuf" => ("FlatGeobuf", "fgb", "application/octet-stream"),
        _ => {
            return Err(CatalogError::InvalidInput(format!(
                "不支持的导出格式: {fmt}（支持 geojson / gpkg / fgb）"
            ))
            .into());
        }
    };

    let out_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, CatalogError> {
        let tmp_dir = std::env::temp_dir().join(format!("cc_export_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir)
            .map_err(|e| CatalogError::Internal(format!("创建临时导出目录失败: {e}")))?;
        let src_path = tmp_dir.join("input.geojson");
        let dst_path = tmp_dir.join(format!("output.{ext}"));
        std::fs::write(&src_path, &fc_bytes)
            .map_err(|e| CatalogError::Internal(format!("写入临时 GeoJSON 失败: {e}")))?;
        let status = std::process::Command::new("ogr2ogr")
            .arg("-f")
            .arg(driver)
            .arg(&dst_path)
            .arg(&src_path)
            .arg("-nln")
            .arg("inference")
            .output()
            .map_err(|e| CatalogError::Internal(format!("调用 ogr2ogr 转换 {driver} 失败: {e}")))?;
        let res = if status.status.success() {
            std::fs::read(&dst_path)
                .map_err(|e| CatalogError::Internal(format!("读取转换后 {driver} 文件失败: {e}")))
        } else {
            let stderr = String::from_utf8_lossy(&status.stderr);
            Err(CatalogError::Internal(format!(
                "ogr2ogr 转换 {driver} 失败: {stderr}"
            )))
        };
        let _ = std::fs::remove_dir_all(&tmp_dir);
        res
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("导出任务调度失败: {e}")))??;

    let disp = format!("attachment; filename=\"{safe_stem}.{ext}\"");
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_DISPOSITION, disp)
        .body(axum::body::Body::from(out_bytes))
        .map_err(|e| CatalogError::Internal(format!("构造 {driver} 导出响应失败: {e}")).into())
}

#[derive(Debug, Deserialize, Default)]
struct MvtTileQuery {
    access_token: Option<String>,
    token: Option<String>,
}

async fn api_tile_inference_asset_mvt(
    State(state): State<AppState>,
    AxumPath((code_or_id, asset_id, z, x, y_pbf)): AxumPath<(String, Uuid, i32, i32, String)>,
    Query(q): Query<MvtTileQuery>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let Some(y_str) = y_pbf.strip_suffix(".pbf") else {
        return Err(CatalogError::NotFound("仅支持 .pbf 矢量瓦片后缀".into()).into());
    };
    let y: i32 = y_str
        .parse()
        .map_err(|_| CatalogError::InvalidInput("无效瓦片 Y 坐标".into()))?;
    if !(0..=22).contains(&z) || x < 0 || y < 0 {
        return Err(CatalogError::InvalidInput("瓦片坐标越界".into()).into());
    }

    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let q_tok = q.access_token.as_deref().or(q.token.as_deref());
    let _grant = authorize_dataset_access(&state, repo, &ds, &headers, q_tok, false).await?;
    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;
    let _ = ensure_inference_features_hydrated(&state, repo, ds.dataset_id, &asset).await?;

    let pbf = repo.render_inference_asset_mvt(asset_id, z, x, y).await?;
    if pbf.is_empty() {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/vnd.mapbox-vector-tile")
        .header(header::CACHE_CONTROL, "public, max-age=60")
        .body(axum::body::Body::from(pbf))
        .map_err(|e| CatalogError::Internal(format!("构造 MVT 响应失败: {e}")).into())
}

// ===========================================================================
// 独立一级模块「AI 解译」项目管理与在线补画 API
// ===========================================================================

#[derive(Debug, Deserialize)]
struct CreateInferenceFeaturePayload {
    class_id: Option<i32>,
    class_name: Option<String>,
    geometry: Value,
    properties: Option<Value>,
}

async fn api_create_inference_feature(
    State(state): State<AppState>,
    AxumPath((code_or_id, asset_id)): AxumPath<(String, Uuid)>,
    headers: HeaderMap,
    Json(req): Json<CreateInferenceFeaturePayload>,
) -> Result<impl IntoResponse, ApiError> {
    let repo = require_repo(&state)?;
    let ds = repo
        .get_model_dataset(&code_or_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集: {code_or_id}")))?;
    let _grant = authorize_dataset_access(&state, repo, &ds, &headers, None, true).await?;
    let asset = repo
        .get_dataset_asset(ds.dataset_id, asset_id)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到数据集资产: {asset_id}")))?;
    let _ = ensure_inference_features_hydrated(&state, repo, ds.dataset_id, &asset).await?;

    let cid = req.class_id.unwrap_or(12);
    let props = req
        .properties
        .unwrap_or_else(|| json!({ "manual_added": true, "ai_extracted": false }));
    let (feature, total_count) = repo
        .insert_single_inference_feature(
            asset_id,
            ds.dataset_id,
            cid,
            req.class_name.as_deref(),
            &req.geometry,
            &props,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "ok": true,
            "feature": feature,
            "total_count": total_count,
        })),
    ))
}

#[derive(Debug, Deserialize, Default)]
struct ListUserInferenceJobsQuery {
    dataset_code: Option<String>,
    mine: Option<bool>,
    limit: Option<i64>,
}

async fn api_list_user_ai_inference_jobs(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListUserInferenceJobsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds_filter = if let Some(ref code) = q.dataset_code {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            None
        } else {
            repo.get_model_dataset(trimmed).await?.map(|d| d.dataset_id)
        }
    } else {
        None
    };
    let show_all = principal.is_admin() && !q.mine.unwrap_or(false);
    let jobs = repo
        .list_user_ai_inference_jobs(
            &principal.username,
            show_all,
            ds_filter,
            q.limit.unwrap_or(100),
        )
        .await?;

    let mut ds_ids: std::collections::HashSet<Uuid> = std::collections::HashSet::new();
    let mut job_asset_ids: std::collections::HashSet<Uuid> = std::collections::HashSet::new();
    for j in &jobs {
        if let Some(aid) = j.result_asset_id {
            ds_ids.insert(j.dataset_id);
            job_asset_ids.insert(aid);
        }
    }
    let mut assets = Vec::new();
    for ds_id in ds_ids {
        if let Ok(list) = repo.list_dataset_assets(ds_id, Some("INFERENCE")).await {
            for a in list {
                if job_asset_ids.contains(&a.asset_id) {
                    assets.push(a);
                }
            }
        }
    }

    Ok(Json(json!({
        "jobs": jobs,
        "assets": assets,
        "total": jobs.len(),
    })))
}

#[derive(Debug, Deserialize, Default)]
struct ListInferenceProjectsQuery {
    dataset_code: Option<String>,
    q: Option<String>,
}

async fn api_list_inference_projects(
    State(state): State<AppState>,
    Query(q): Query<ListInferenceProjectsQuery>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds_filter = if let Some(ref code) = q.dataset_code {
        let trimmed = code.trim();
        if trimmed.is_empty() {
            None
        } else {
            repo.get_model_dataset(trimmed).await?.map(|d| d.dataset_id)
        }
    } else {
        None
    };
    let projects = repo
        .list_inference_projects(
            &principal.username,
            principal.is_admin(),
            ds_filter,
            q.q.as_deref(),
        )
        .await?;
    Ok(Json(json!({
        "projects": projects,
        "total": projects.len(),
    })))
}

#[derive(Debug, Deserialize)]
struct CreateInferenceProjectBody {
    code: Option<String>,
    name: String,
    description: Option<String>,
    dataset_code: Option<String>,
    compare_dataset_code: Option<String>,
    default_model_id: Option<Uuid>,
    aoi_mode: Option<String>,
    aoi_bbox: Option<[f64; 4]>,
}

async fn api_create_inference_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateInferenceProjectBody>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let ds_id = if let Some(ds_code) = req
        .dataset_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let ds = repo
            .get_model_dataset(ds_code)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到主时相数据集: {ds_code}")))?;
        let _ = authorize_dataset_access(&state, repo, &ds, &headers, None, false).await?;
        Some(ds.dataset_id)
    } else {
        None
    };

    let cmp_ds_id = if let Some(cmp_code) = req
        .compare_dataset_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let cmp = repo
            .get_model_dataset(cmp_code)
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到第二时相数据集: {cmp_code}")))?;
        Some(cmp.dataset_id)
    } else {
        None
    };

    let proj = repo
        .create_inference_project(&CreateInferenceProjectInput {
            code: req.code,
            name: req.name,
            description: req.description,
            dataset_id: ds_id,
            compare_dataset_id: cmp_ds_id,
            default_model_id: req.default_model_id,
            aoi_mode: req.aoi_mode,
            aoi_bbox: req.aoi_bbox,
            created_by: principal.username,
        })
        .await?;
    Ok((StatusCode::CREATED, Json(json!({ "project": proj }))))
}

async fn api_get_inference_project(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let proj = repo
        .get_inference_project(&id_or_code)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到解译项目: {id_or_code}")))?;
    if !principal.is_admin() && proj.created_by != principal.username {
        return Err(CatalogError::Forbidden("无权访问其他用户的解译项目".into()).into());
    }
    let jobs = repo.list_project_ai_inference_jobs(proj.project_id, 50).await?;
    let project_assets = if let Some(ds_id) = proj.dataset_id {
        let all_ds_assets = repo.list_dataset_assets(ds_id, Some("INFERENCE")).await?;
        let job_asset_ids: std::collections::HashSet<Uuid> = jobs
            .iter()
            .filter_map(|j| j.result_asset_id)
            .collect();
        all_ds_assets
            .into_iter()
            .filter(|a| job_asset_ids.contains(&a.asset_id))
            .collect()
    } else {
        Vec::new()
    };

    Ok(Json(json!({
        "project": proj,
        "jobs": jobs,
        "assets": project_assets,
    })))
}

#[derive(Debug, Deserialize)]
struct UpdateInferenceProjectBody {
    name: Option<String>,
    description: Option<String>,
    dataset_code: Option<String>,
    compare_dataset_code: Option<String>,
    default_model_id: Option<String>,
    aoi_mode: Option<String>,
    aoi_bbox: Option<[f64; 4]>,
}

async fn api_update_inference_project(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
    Json(req): Json<UpdateInferenceProjectBody>,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let cur = repo
        .get_inference_project(&id_or_code)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到解译项目: {id_or_code}")))?;
    if !principal.is_admin() && cur.created_by != principal.username {
        return Err(CatalogError::Forbidden("仅项目创建人或管理员可编辑解译项目".into()).into());
    }
    let next_ds_id = if let Some(ref code) = req.dataset_code {
        let ds = repo
            .get_model_dataset(code.trim())
            .await?
            .ok_or_else(|| CatalogError::NotFound(format!("未找到主时相数据集: {code}")))?;
        Some(ds.dataset_id)
    } else {
        None
    };
    let next_cmp_id = if let Some(ref raw_cmp) = req.compare_dataset_code {
        let trimmed = raw_cmp.trim();
        if trimmed.is_empty() {
            Some(None)
        } else {
            let cmp = repo
                .get_model_dataset(trimmed)
                .await?
                .ok_or_else(|| CatalogError::NotFound(format!("未找到第二时相数据集: {trimmed}")))?;
            Some(Some(cmp.dataset_id))
        }
    } else {
        None
    };
    let next_model_id = if let Some(ref raw_m) = req.default_model_id {
        let trimmed = raw_m.trim();
        if trimmed.is_empty() {
            Some(None)
        } else {
            let mid = Uuid::parse_str(trimmed)
                .map_err(|_| CatalogError::InvalidInput("无效默认模型 ID".into()))?;
            Some(Some(mid))
        }
    } else {
        None
    };

    let updated = repo
        .update_inference_project(
            cur.project_id,
            &UpdateInferenceProjectInput {
                name: req.name,
                description: req.description,
                dataset_id: next_ds_id,
                compare_dataset_id: next_cmp_id,
                default_model_id: next_model_id,
                aoi_mode: req.aoi_mode,
                aoi_bbox: req.aoi_bbox.map(Some),
            },
        )
        .await?
        .ok_or_else(|| CatalogError::NotFound("解译项目不存在".into()))?;
    Ok(Json(json!({ "project": updated })))
}

async fn api_delete_inference_project(
    State(state): State<AppState>,
    AxumPath(id_or_code): AxumPath<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;
    let cur = repo
        .get_inference_project(&id_or_code)
        .await?
        .ok_or_else(|| CatalogError::NotFound(format!("未找到解译项目: {id_or_code}")))?;
    if !principal.is_admin() && cur.created_by != principal.username {
        return Err(CatalogError::Forbidden("仅项目创建人或管理员可删除解译项目".into()).into());
    }
    let deleted = repo.delete_inference_project(cur.project_id).await?;
    Ok(Json(json!({ "ok": true, "deleted": deleted, "project_id": cur.project_id })))
}

struct ImportedSampleSetSummary {
    task_type: String,
    channel_mode: String,
    band_count: i32,
    band_names: Vec<String>,
    patch_size: i32,
    overlap: i32,
    target_gsd_m: Option<f64>,
    label_classes: Vec<DatasetLabelClass>,
    patch_count: i32,
    total_size_bytes: i64,
    split_counts: Value,
    class_stats: Value,
    manifest_json: Value,
    manifest_sha256: String,
    generated_manifest: bool,
}

fn is_image_ext(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "tif" | "tiff" | "webp"
    )
}

fn sanitize_zip_rel_components(raw: &str) -> Option<Vec<String>> {
    let norm = raw.replace('\\', "/");
    let mut parts = Vec::new();
    for seg in norm.split('/') {
        let s = seg.trim();
        if s.is_empty() || s == "." {
            continue;
        }
        if s == ".." || s.contains('\0') {
            return None;
        }
        parts.push(s.to_string());
    }
    if parts.is_empty() {
        return None;
    }
    if parts[0] == "__MACOSX"
        || parts
            .last()
            .is_some_and(|f| f == ".DS_Store" || f.starts_with("._"))
    {
        return None;
    }
    Some(parts)
}

fn list_split_files_map(root: &Path, sub: &str, split: &str) -> Vec<(String, String, String)> {
    // Returns Vec<(stem, ext_lower, rel_path_posix)>
    let dir = root.join(sub).join(split);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if fname.starts_with('.') {
            continue;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let rel = format!("{sub}/{split}/{fname}");
        out.push((stem, ext, rel));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn parse_yolo_dataset_yaml_names(yaml_path: &Path) -> Vec<DatasetLabelClass> {
    let Ok(text) = std::fs::read_to_string(yaml_path) else {
        return Vec::new();
    };
    let palette = [
        "#22c55e", "#3b82f6", "#f59e0b", "#ef4444", "#a855f7", "#06b6d4", "#ec4899", "#84cc16",
    ];
    let mut classes = Vec::new();
    let mut in_names = false;
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("names:") {
            let rest = rest.trim();
            if rest.starts_with('[') && rest.ends_with(']') {
                for (idx, item) in rest[1..rest.len() - 1].split(',').enumerate() {
                    let cname = item.trim().trim_matches(|c| c == '\'' || c == '"');
                    if !cname.is_empty() {
                        classes.push(DatasetLabelClass {
                            id: (idx as i32) + 1,
                            key: cname.to_string(),
                            name: cname.to_string(),
                            color: palette[idx % palette.len()].to_string(),
                            icon: None,
                            category_group: None,
                        });
                    }
                }
                break;
            }
            in_names = true;
            continue;
        }
        if in_names {
            if !raw_line.starts_with(' ') && !raw_line.starts_with('\t') {
                break;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                if let Ok(idx) = k.trim().parse::<usize>() {
                    let cname = v.trim().trim_matches(|c| c == '\'' || c == '"');
                    if !cname.is_empty() {
                        classes.push(DatasetLabelClass {
                            id: (idx as i32) + 1,
                            key: cname.to_string(),
                            name: cname.to_string(),
                            color: palette[idx % palette.len()].to_string(),
                            icon: None,
                            category_group: None,
                        });
                    }
                }
            }
        }
    }
    classes
}

fn unpack_and_analyze_imported_sample_set(
    zip_path: &Path,
    dest_dir: &Path,
    code: &str,
    version: i32,
    requested_task_type: &str,
    requested_gsd_m: Option<f64>,
) -> Result<ImportedSampleSetSummary, CatalogError> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| CatalogError::InvalidInput(format!("无法读取上传的 ZIP 文件: {e}")))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| CatalogError::InvalidInput(format!("上传文件不是有效的 ZIP 压缩包: {e}")))?;

    // 第一遍扫描：检测是否存在统一单层顶层包装目录（例如 my_samples/images/...）
    let mut first_segments: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut has_root_file = false;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| CatalogError::InvalidInput(format!("读取 ZIP 条目失败: {e}")))?;
        let Some(parts) = sanitize_zip_rel_components(entry.name()) else {
            continue;
        };
        if parts.len() == 1 && !entry.is_dir() {
            has_root_file = true;
            break;
        }
        if parts.len() >= 2 {
            first_segments.insert(parts[0].clone());
        }
    }
    let strip_prefix: Option<String> = if !has_root_file && first_segments.len() == 1 {
        let only = first_segments.into_iter().next().unwrap();
        // 避免误剥离 images/masks/A/B/train/val 等标准一级目录
        if matches!(
            only.as_str(),
            "images" | "masks" | "boundaries" | "labels" | "labelTxt" | "A" | "B" | "label" | "train" | "val" | "test"
        ) {
            None
        } else {
            Some(only)
        }
    } else {
        None
    };

    std::fs::create_dir_all(dest_dir)
        .map_err(|e| CatalogError::Internal(format!("创建样本集存储目录失败: {e}")))?;

    let mut total_size_bytes: i64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| CatalogError::InvalidInput(format!("读取 ZIP 条目失败: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let Some(mut parts) = sanitize_zip_rel_components(entry.name()) else {
            continue;
        };
        if let Some(ref prefix) = strip_prefix
            && parts.first().map(String::as_str) == Some(prefix.as_str())
        {
            parts.remove(0);
        }
        if parts.is_empty() {
            continue;
        }
        let mut out_path = dest_dir.to_path_buf();
        for seg in &parts {
            out_path.push(seg);
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| CatalogError::Internal(format!("创建子目录失败: {e}")))?;
        }
        let mut out_file = std::fs::File::create(&out_path)
            .map_err(|e| CatalogError::Internal(format!("写入解压文件失败: {e}")))?;
        let copied = std::io::copy(&mut entry, &mut out_file)
            .map_err(|e| CatalogError::Internal(format!("解压样本文件失败: {e}")))?;
        total_size_bytes += copied as i64;
    }

    // 情况 A：压缩包内已包含标准 sample_set_manifest.json
    let manifest_path = dest_dir.join("sample_set_manifest.json");
    if manifest_path.is_file() {
        let raw_bytes = std::fs::read(&manifest_path)
            .map_err(|e| CatalogError::InvalidInput(format!("读取 sample_set_manifest.json 失败: {e}")))?;
        let mut manifest: Value = serde_json::from_slice(&raw_bytes).map_err(|e| {
            CatalogError::InvalidInput(format!("sample_set_manifest.json 格式无效: {e}"))
        })?;
        let task_type = if requested_task_type != "auto" && !requested_task_type.is_empty() {
            requested_task_type.to_string()
        } else {
            manifest
                .get("task_type")
                .and_then(Value::as_str)
                .unwrap_or("segmentation")
                .to_string()
        };
        let channel_mode = manifest
            .get("channel_mode")
            .and_then(Value::as_str)
            .unwrap_or("rgb_8bit")
            .to_string();
        let band_count = manifest
            .get("band_count")
            .and_then(Value::as_i64)
            .unwrap_or(3)
            .clamp(1, 32) as i32;
        let band_names: Vec<String> = manifest
            .get("band_names")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect()
            })
            .filter(|v: &Vec<String>| !v.is_empty())
            .unwrap_or_else(|| vec!["R".into(), "G".into(), "B".into()]);
        let patch_size = manifest
            .get("patch_size")
            .and_then(Value::as_i64)
            .unwrap_or(512)
            .clamp(32, 8192) as i32;
        let overlap = manifest
            .get("overlap")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .clamp(0, 2048) as i32;
        let target_gsd_m = requested_gsd_m
            .or_else(|| manifest.get("target_gsd_m").and_then(Value::as_f64));
        let label_classes: Vec<DatasetLabelClass> = manifest
            .get("label_classes")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let patches_len = manifest
            .get("patches")
            .and_then(Value::as_array)
            .map(|a| a.len() as i32)
            .unwrap_or(0);
        let split_counts = manifest
            .get("split_counts")
            .cloned()
            .unwrap_or_else(|| json!({ "train": patches_len, "val": 0, "test": 0, "total": patches_len }));
        let class_stats = manifest
            .get("class_stats")
            .cloned()
            .unwrap_or_else(|| json!({}));

        if let Some(obj) = manifest.as_object_mut() {
            obj.insert("code".into(), json!(code));
            obj.insert("version".into(), json!(version));
            obj.insert("task_type".into(), json!(task_type));
            if let Some(g) = target_gsd_m {
                obj.insert("target_gsd_m".into(), json!(g));
            }
        }
        let manifest_bytes = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| CatalogError::Internal(format!("序列化 manifest 失败: {e}")))?;
        let manifest_sha256 = hex_encode(&Sha256::digest(&manifest_bytes));
        std::fs::write(&manifest_path, &manifest_bytes)
            .map_err(|e| CatalogError::Internal(format!("写入 manifest 失败: {e}")))?;

        if patches_len == 0 {
            return Err(CatalogError::InvalidInput(
                "sample_set_manifest.json 中 patches 为空，未检测到有效切片样本".into(),
            ));
        }

        return Ok(ImportedSampleSetSummary {
            task_type,
            channel_mode,
            band_count,
            band_names,
            patch_size,
            overlap,
            target_gsd_m,
            label_classes,
            patch_count: patches_len,
            total_size_bytes,
            split_counts,
            class_stats,
            manifest_json: manifest,
            manifest_sha256,
            generated_manifest: false,
        });
    }

    // 情况 B：外部普通样本包（不含 sample_set_manifest.json），自动识别结构并生成标准清单
    let has_cd = dest_dir.join("A").is_dir() && dest_dir.join("B").is_dir();
    let has_det = dest_dir.join("images").is_dir()
        && (dest_dir.join("labels").is_dir()
            || dest_dir.join("labelTxt").is_dir()
            || dest_dir.join("dataset.yaml").is_file());
    let has_seg = dest_dir.join("images").is_dir() && dest_dir.join("masks").is_dir();
    let has_cls = dest_dir.join("train").is_dir()
        && std::fs::read_dir(dest_dir.join("train"))
            .ok()
            .is_some_and(|rd| rd.flatten().any(|e| e.path().is_dir()));

    let task_type = if requested_task_type != "auto" && !requested_task_type.is_empty() {
        requested_task_type.to_string()
    } else if has_cd {
        "change_detection".to_string()
    } else if has_det {
        "detection".to_string()
    } else if has_seg {
        "segmentation".to_string()
    } else if has_cls {
        "classification".to_string()
    } else {
        return Err(CatalogError::InvalidInput(
            "无法自动识别外部样本集结构：请包含 sample_set_manifest.json，或按标准目录组织（分割：images/+masks/；检测：images/+labels/；变化检测：A/+B/+label/；分类：train/<类别>/）".into(),
        ));
    };

    let splits = ["train", "val", "test"];
    let mut patches: Vec<Value> = Vec::new();
    let mut train_cnt = 0i32;
    let mut val_cnt = 0i32;
    let mut test_cnt = 0i32;
    let mut first_image_path: Option<PathBuf> = None;
    let mut image_ext = "png".to_string();
    let mut label_classes: Vec<DatasetLabelClass> = Vec::new();
    let mut train_index_to_class_id: Vec<i32> = vec![0, 1];

    match task_type.as_str() {
        "segmentation" => {
            for split in splits {
                let imgs = list_split_files_map(dest_dir, "images", split);
                let masks: HashMap<String, String> = list_split_files_map(dest_dir, "masks", split)
                    .into_iter()
                    .map(|(st, _, rel)| (st, rel))
                    .collect();
                let bounds: HashMap<String, String> =
                    list_split_files_map(dest_dir, "boundaries", split)
                        .into_iter()
                        .map(|(st, _, rel)| (st, rel))
                        .collect();
                for (stem, ext, img_rel) in imgs {
                    if !is_image_ext(&ext) {
                        continue;
                    }
                    let Some(mask_rel) = masks.get(&stem) else {
                        continue;
                    };
                    if first_image_path.is_none() {
                        first_image_path = Some(dest_dir.join(&img_rel));
                        image_ext = ext.clone();
                    }
                    let mut obj = json!({
                        "patch_id": stem,
                        "split": split,
                        "image": img_rel,
                        "mask": mask_rel,
                    });
                    if let Some(b_rel) = bounds.get(&stem) {
                        obj["boundary_mask"] = json!(b_rel);
                    }
                    if let Some(g) = requested_gsd_m {
                        obj["gsd_m"] = json!(g);
                    }
                    patches.push(obj);
                    match split {
                        "train" => train_cnt += 1,
                        "val" => val_cnt += 1,
                        _ => test_cnt += 1,
                    }
                }
            }
            label_classes.push(DatasetLabelClass {
                id: 1,
                key: "foreground".into(),
                name: "目标前景".into(),
                color: "#22c55e".into(),
                icon: None,
                category_group: None,
            });
        }
        "detection" => {
            label_classes = parse_yolo_dataset_yaml_names(&dest_dir.join("dataset.yaml"));
            if label_classes.is_empty() {
                label_classes.push(DatasetLabelClass {
                    id: 1,
                    key: "target".into(),
                    name: "检测目标".into(),
                    color: "#f59e0b".into(),
                    icon: None,
                    category_group: None,
                });
            }
            train_index_to_class_id = std::iter::once(0)
                .chain(label_classes.iter().map(|c| c.id))
                .collect();
            for split in splits {
                let imgs = list_split_files_map(dest_dir, "images", split);
                let yolo_lbls: HashMap<String, String> =
                    list_split_files_map(dest_dir, "labels", split)
                        .into_iter()
                        .map(|(st, _, rel)| (st, rel))
                        .collect();
                let dota_lbls: HashMap<String, String> =
                    list_split_files_map(dest_dir, "labelTxt", split)
                        .into_iter()
                        .map(|(st, _, rel)| (st, rel))
                        .collect();
                for (stem, ext, img_rel) in imgs {
                    if !is_image_ext(&ext) {
                        continue;
                    }
                    if first_image_path.is_none() {
                        first_image_path = Some(dest_dir.join(&img_rel));
                        image_ext = ext.clone();
                    }
                    let mut obj = json!({
                        "patch_id": stem,
                        "split": split,
                        "image": img_rel,
                    });
                    if let Some(y_rel) = yolo_lbls.get(&stem) {
                        obj["yolo_obb_label"] = json!(y_rel);
                    }
                    if let Some(d_rel) = dota_lbls.get(&stem) {
                        obj["dota_label"] = json!(d_rel);
                    }
                    patches.push(obj);
                    match split {
                        "train" => train_cnt += 1,
                        "val" => val_cnt += 1,
                        _ => test_cnt += 1,
                    }
                }
            }
        }
        "change_detection" => {
            for split in splits {
                let a_imgs = list_split_files_map(dest_dir, "A", split);
                let b_imgs: HashMap<String, String> = list_split_files_map(dest_dir, "B", split)
                    .into_iter()
                    .map(|(st, _, rel)| (st, rel))
                    .collect();
                let lbls: HashMap<String, String> = list_split_files_map(dest_dir, "label", split)
                    .into_iter()
                    .map(|(st, _, rel)| (st, rel))
                    .collect();
                for (stem, ext, a_rel) in a_imgs {
                    if !is_image_ext(&ext) {
                        continue;
                    }
                    let (Some(b_rel), Some(l_rel)) = (b_imgs.get(&stem), lbls.get(&stem)) else {
                        continue;
                    };
                    if first_image_path.is_none() {
                        first_image_path = Some(dest_dir.join(&a_rel));
                        image_ext = ext.clone();
                    }
                    patches.push(json!({
                        "patch_id": stem,
                        "split": split,
                        "image_t1": a_rel,
                        "image_t2": b_rel,
                        "change_mask": l_rel,
                    }));
                    match split {
                        "train" => train_cnt += 1,
                        "val" => val_cnt += 1,
                        _ => test_cnt += 1,
                    }
                }
            }
            label_classes.push(DatasetLabelClass {
                id: 1,
                key: "changed".into(),
                name: "变化区域".into(),
                color: "#ef4444".into(),
                icon: None,
                category_group: None,
            });
        }
        "classification" => {
            let palette = [
                "#22c55e", "#3b82f6", "#f59e0b", "#ef4444", "#a855f7", "#06b6d4", "#ec4899", "#84cc16",
            ];
            let mut class_key_to_id: HashMap<String, i32> = HashMap::new();
            for split in splits {
                let split_dir = dest_dir.join(split);
                let Ok(rd) = std::fs::read_dir(&split_dir) else {
                    continue;
                };
                let mut class_dirs: Vec<PathBuf> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                class_dirs.sort();
                for cdir in class_dirs {
                    let Some(ckey) = cdir.file_name().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    if ckey.starts_with('.') {
                        continue;
                    }
                    let next_id = (class_key_to_id.len() as i32) + 1;
                    let cid = *class_key_to_id.entry(ckey.to_string()).or_insert_with(|| {
                        let idx = (next_id - 1) as usize;
                        label_classes.push(DatasetLabelClass {
                            id: next_id,
                            key: ckey.to_string(),
                            name: ckey.to_string(),
                            color: palette[idx % palette.len()].to_string(),
                            icon: None,
                            category_group: None,
                        });
                        next_id
                    });
                    let Ok(files_rd) = std::fs::read_dir(&cdir) else {
                        continue;
                    };
                    for fe in files_rd.flatten() {
                        let fp = fe.path();
                        if !fp.is_file() {
                            continue;
                        }
                        let ext = fp
                            .extension()
                            .and_then(|s| s.to_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if !is_image_ext(&ext) {
                            continue;
                        }
                        let Some(fname) = fp.file_name().and_then(|s| s.to_str()) else {
                            continue;
                        };
                        let stem = fp
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or(fname)
                            .to_string();
                        let rel = format!("{split}/{ckey}/{fname}");
                        if first_image_path.is_none() {
                            first_image_path = Some(fp.clone());
                            image_ext = ext.clone();
                        }
                        patches.push(json!({
                            "patch_id": format!("{ckey}_{stem}"),
                            "split": split,
                            "image": rel,
                            "class_ids": [cid],
                        }));
                        match split {
                            "train" => train_cnt += 1,
                            "val" => val_cnt += 1,
                            _ => test_cnt += 1,
                        }
                    }
                }
            }
            train_index_to_class_id = std::iter::once(0)
                .chain(label_classes.iter().map(|c| c.id))
                .collect();
        }
        _ => {}
    }

    if patches.is_empty() {
        return Err(CatalogError::InvalidInput(format!(
            "未在压缩包中找到有效的「{task_type}」切片样本，请检查目录是否包含 train/ 或 val/ 子目录且影像与标签同名配对"
        )));
    }

    let channel_mode = if matches!(image_ext.as_str(), "tif" | "tiff") {
        "multiband_16bit".to_string()
    } else {
        "rgb_8bit".to_string()
    };
    let patch_size = first_image_path
        .as_deref()
        .and_then(|p| image::image_dimensions(p).ok())
        .map(|(w, _)| (w as i32).clamp(32, 8192))
        .unwrap_or(512);
    let band_count = 3i32;
    let band_names = vec!["R".to_string(), "G".to_string(), "B".to_string()];
    let patch_count = patches.len() as i32;
    let split_counts = json!({
        "train": train_cnt,
        "val": val_cnt,
        "test": test_cnt,
        "total": patch_count,
    });
    let class_stats = json!({});

    let manifest = json!({
        "schema": "imagebot.sample_set.v1",
        "code": code,
        "version": version,
        "task_type": task_type,
        "channel_mode": channel_mode,
        "band_count": band_count,
        "band_names": band_names,
        "patch_size": patch_size,
        "overlap": 0,
        "target_gsd_m": requested_gsd_m,
        "ignore_index": 255,
        "image_ext": image_ext,
        "remap_contiguous": true,
        "label_classes": label_classes,
        "train_index_to_class_id": train_index_to_class_id,
        "split_counts": split_counts,
        "class_stats": class_stats,
        "generated_at": Utc::now().to_rfc3339(),
        "patches": patches,
    });

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| CatalogError::Internal(format!("序列化 manifest 失败: {e}")))?;
    let manifest_sha256 = hex_encode(&Sha256::digest(&manifest_bytes));
    std::fs::write(&manifest_path, &manifest_bytes)
        .map_err(|e| CatalogError::Internal(format!("写入 sample_set_manifest.json 失败: {e}")))?;

    Ok(ImportedSampleSetSummary {
        task_type,
        channel_mode,
        band_count,
        band_names,
        patch_size,
        overlap: 0,
        target_gsd_m: requested_gsd_m,
        label_classes,
        patch_count,
        total_size_bytes,
        split_counts,
        class_stats,
        manifest_json: manifest,
        manifest_sha256,
        generated_manifest: true,
    })
}

async fn api_import_sample_set_zip(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<impl IntoResponse, ApiError> {
    let principal = verify_authenticated_write_user(&headers, &state).await?;
    let repo = require_repo(&state)?;

    let mut name_raw = String::new();
    let mut code_raw = String::new();
    let mut desc_raw = String::new();
    let mut task_type_raw = "auto".to_string();
    let mut gsd_raw = String::new();
    let mut is_public = false;
    let mut uploaded_filename = String::new();

    let tmp_dir = state.ai_shared_dir.join("sample-sets");
    tokio::fs::create_dir_all(&tmp_dir)
        .await
        .map_err(|e| CatalogError::Internal(format!("创建样本集根目录失败: {e}")))?;
    let tmp_zip_path = tmp_dir.join(format!(".tmp_import_{}.zip", Uuid::new_v4()));
    let mut has_file = false;

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| CatalogError::InvalidInput(format!("解析上传表单失败: {e}")))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        match field_name.as_str() {
            "name" => name_raw = field.text().await.unwrap_or_default().trim().to_string(),
            "code" => code_raw = field.text().await.unwrap_or_default().trim().to_string(),
            "description" => desc_raw = field.text().await.unwrap_or_default().trim().to_string(),
            "task_type" => {
                let t = field.text().await.unwrap_or_default().trim().to_lowercase();
                if !t.is_empty() {
                    task_type_raw = t;
                }
            }
            "target_gsd_m" => gsd_raw = field.text().await.unwrap_or_default().trim().to_string(),
            "is_public" => {
                let v = field.text().await.unwrap_or_default().trim().to_lowercase();
                is_public = matches!(v.as_str(), "1" | "true" | "yes" | "on");
            }
            "file" => {
                uploaded_filename = field
                    .file_name()
                    .unwrap_or("external-samples.zip")
                    .to_string();
                let mut f = tokio::fs::File::create(&tmp_zip_path)
                    .await
                    .map_err(|e| CatalogError::Internal(format!("创建临时上传文件失败: {e}")))?;
                use tokio::io::AsyncWriteExt as _;
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(|e| CatalogError::InvalidInput(format!("读取上传文件分块失败: {e}")))?
                {
                    f.write_all(&chunk)
                        .await
                        .map_err(|e| CatalogError::Internal(format!("写入临时文件失败: {e}")))?;
                }
                f.flush()
                    .await
                    .map_err(|e| CatalogError::Internal(format!("落盘临时文件失败: {e}")))?;
                has_file = true;
            }
            _ => {}
        }
    }

    if !has_file {
        let _ = tokio::fs::remove_file(&tmp_zip_path).await;
        return Err(CatalogError::InvalidInput("请先选择要导入的样本集 ZIP 压缩包".into()).into());
    }

    let file_stem = Path::new(&uploaded_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("external-samples")
        .trim()
        .to_string();
    let final_name = if name_raw.is_empty() {
        file_stem.clone()
    } else {
        name_raw
    };
    let code_seed = if !code_raw.is_empty() {
        code_raw
    } else if !file_stem.is_empty() {
        file_stem
    } else {
        "ext-sampleset".to_string()
    };
    let ss_code = normalize_resource_code(&code_seed, "ext-ss")?;
    let next_ver = repo.next_sample_set_version(&ss_code).await?;
    let rel_storage = format!("sample-sets/{ss_code}_v{next_ver}");
    let dest_dir = state.ai_shared_dir.join(&rel_storage);
    let requested_gsd_m = gsd_raw.parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0);

    let zip_clone = tmp_zip_path.clone();
    let dest_clone = dest_dir.clone();
    let code_clone = ss_code.clone();
    let task_clone = task_type_raw.clone();

    let summary_res = tokio::task::spawn_blocking(move || {
        unpack_and_analyze_imported_sample_set(
            &zip_clone,
            &dest_clone,
            &code_clone,
            next_ver,
            &task_clone,
            requested_gsd_m,
        )
    })
    .await
    .map_err(|e| CatalogError::Internal(format!("解压样本集任务异常: {e}")))?;

    let _ = tokio::fs::remove_file(&tmp_zip_path).await;

    let summary = match summary_res {
        Ok(s) => s,
        Err(err) => {
            let _ = tokio::fs::remove_dir_all(&dest_dir).await;
            return Err(err.into());
        }
    };

    let created = repo
        .create_sample_set_record(&CreateSampleSetRecordInput {
            code: ss_code.clone(),
            version: Some(next_ver),
            name: final_name,
            description: if desc_raw.is_empty() {
                Some(format!("外部 ZIP 导入（{}）", uploaded_filename))
            } else {
                Some(desc_raw)
            },
            source_project_id: None,
            source_project_code: None,
            source_project_name: Some("外部样本导入".to_string()),
            task_type: summary.task_type.clone(),
            channel_mode: summary.channel_mode.clone(),
            band_count: summary.band_count,
            band_names: summary.band_names.clone(),
            patch_size: summary.patch_size,
            overlap: summary.overlap,
            target_gsd_m: summary.target_gsd_m,
            label_classes: summary.label_classes.clone(),
            storage_path: rel_storage.clone(),
            is_public,
            created_by: principal.username.clone(),
        })
        .await?;

    // 将生成的 sample_set_id 回写进 manifest
    let mut final_manifest = summary.manifest_json;
    if let Some(obj) = final_manifest.as_object_mut() {
        obj.insert("sample_set_id".into(), json!(created.sample_set_id));
    }
    let manifest_bytes = serde_json::to_vec_pretty(&final_manifest).unwrap_or_default();
    let final_sha = if manifest_bytes.is_empty() {
        summary.manifest_sha256
    } else {
        let _ = tokio::fs::write(dest_dir.join("sample_set_manifest.json"), &manifest_bytes).await;
        hex_encode(&Sha256::digest(&manifest_bytes))
    };

    repo.complete_sample_set_record(
        created.sample_set_id,
        summary.patch_count,
        summary.total_size_bytes,
        None,
        &final_sha,
        &summary.split_counts,
        &summary.class_stats,
        summary.band_count,
        &summary.band_names,
    )
    .await?;

    let ready_ss = repo
        .get_sample_set(
            &created.sample_set_id.to_string(),
            Some(&principal.username),
            principal.is_admin(),
        )
        .await?
        .unwrap_or(created);

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "sample_set": ready_ss,
            "import_summary": {
                "detected_task_type": summary.task_type,
                "patch_count": summary.patch_count,
                "split_counts": summary.split_counts,
                "patch_size": summary.patch_size,
                "channel_mode": summary.channel_mode,
                "generated_manifest": summary.generated_manifest,
            }
        })),
    ))
}
