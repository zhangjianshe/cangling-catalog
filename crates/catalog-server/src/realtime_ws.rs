use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash as _, Hasher as _},
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, UNIX_EPOCH},
};

use axum::{
    body::Bytes,
    extract::{
        State,
        ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade},
    },
    http::HeaderMap,
    response::IntoResponse,
};
use catalog_core::AiWorkerHeartbeatInput;
use chrono::Utc;
use serde_json::{Value, json};
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::{AppState, Principal, try_resolve_request_principal};

#[derive(Debug, Clone)]
pub(crate) enum RealtimeVisibility {
    /// 对所有 WebSocket 连接可见（含未登录访客的数据入库进度摘要）
    Public,
    /// 仅对已登录账号可见（算力节点状态、模型架构扩展、样本集状态、已发布 AI 模型）
    AuthenticatedAny,
    /// 仅对目标资源归属用户或系统管理员可见（个人隔离的训练项目实验进度）
    OwnerOrAdmin { owner: String },
}

impl RealtimeVisibility {
    fn allows(&self, principal: Option<&Principal>) -> bool {
        match self {
            Self::Public => true,
            Self::AuthenticatedAny => principal.is_some(),
            Self::OwnerOrAdmin { owner } => principal
                .is_some_and(|p| p.is_admin() || p.username.eq_ignore_ascii_case(owner)),
        }
    }
}

#[derive(Debug, Clone)]
struct RealtimeEnvelope {
    visibility: RealtimeVisibility,
    json_text: Arc<str>,
}

#[derive(Debug, Clone)]
struct TrackedAiWorker {
    is_online: bool,
    active_run_id: Option<Uuid>,
    archs_hash: u64,
    vram_free_mb: Option<i32>,
    last_pushed: Instant,
}

#[derive(Clone)]
pub struct RealtimeEventHub {
    tx: broadcast::Sender<RealtimeEnvelope>,
    seq: Arc<AtomicU64>,
    ai_workers: Arc<Mutex<HashMap<String, TrackedAiWorker>>>,
    last_ingest_push: Arc<Mutex<Instant>>,
}

impl Default for RealtimeEventHub {
    fn default() -> Self {
        Self::new()
    }
}

impl RealtimeEventHub {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(512);
        Self {
            tx,
            seq: Arc::new(AtomicU64::new(1)),
            ai_workers: Arc::new(Mutex::new(HashMap::new())),
            last_ingest_push: Arc::new(Mutex::new(
                Instant::now().checked_sub(Duration::from_secs(10)).unwrap_or_else(Instant::now),
            )),
        }
    }

    fn emit(&self, visibility: RealtimeVisibility, topic: &str, payload: Value) {
        if self.tx.receiver_count() == 0 {
            return;
        }
        let eid = self.seq.fetch_add(1, Ordering::Relaxed);
        let msg = json!({
            "event_id": eid,
            "topic": topic,
            "ts": Utc::now().to_rfc3339(),
            "payload": payload,
        });
        let text: Arc<str> = Arc::from(msg.to_string());
        let _ = self.tx.send(RealtimeEnvelope {
            visibility,
            json_text: text,
        });
    }

    pub fn emit_public(&self, topic: &str, payload: Value) {
        self.emit(RealtimeVisibility::Public, topic, payload);
    }

    pub fn emit_authenticated(&self, topic: &str, payload: Value) {
        self.emit(RealtimeVisibility::AuthenticatedAny, topic, payload);
    }

    pub fn emit_owner_or_admin(&self, topic: &str, owner: &str, payload: Value) {
        self.emit(
            RealtimeVisibility::OwnerOrAdmin {
                owner: owner.to_string(),
            },
            topic,
            payload,
        );
    }

    /// 针对高分入库进度的高频回调做 400ms 轻量合并（节点上线/任务完成则 force=true 零延迟推送）
    pub fn notify_ingest_pipeline(&self, reason: &str, force: bool) {
        if !force
            && let Ok(mut guard) = self.last_ingest_push.lock()
        {
            if guard.elapsed() < Duration::from_millis(400) {
                return;
            }
            *guard = Instant::now();
        } else if let Ok(mut guard) = self.last_ingest_push.lock() {
            *guard = Instant::now();
        }
        self.emit_public(
            "ingest.pipeline_updated",
            json!({
                "reason": reason,
            }),
        );
    }

    /// 处理 ib-modules Worker 心跳或认领请求：上线、任务切换、架构列表变化时 0ms 广播；常规显存心跳每 10s 同步一次
    pub fn notify_ai_worker_heartbeat(
        &self,
        req: &AiWorkerHeartbeatInput,
        effective_active_run_id: Option<Uuid>,
    ) {
        let wid = req.worker_id.trim();
        if wid.is_empty() {
            return;
        }
        let archs = req.supported_archs.clone().unwrap_or_default();
        let mut hasher = DefaultHasher::new();
        archs.hash(&mut hasher);
        let archs_hash = hasher.finish();

        let now = Instant::now();
        let mut became_online = false;
        let mut run_changed = false;
        let mut archs_changed = false;
        let mut should_push_worker = false;

        if let Ok(mut map) = self.ai_workers.lock() {
            match map.get_mut(wid) {
                None => {
                    became_online = true;
                    should_push_worker = true;
                    map.insert(
                        wid.to_string(),
                        TrackedAiWorker {
                            is_online: true,
                            active_run_id: effective_active_run_id,
                            archs_hash,
                            vram_free_mb: req.vram_free_mb,
                            last_pushed: now,
                        },
                    );
                }
                Some(entry) => {
                    if !entry.is_online {
                        became_online = true;
                        should_push_worker = true;
                    }
                    if entry.active_run_id != effective_active_run_id {
                        run_changed = true;
                        should_push_worker = true;
                    }
                    if entry.archs_hash != archs_hash {
                        archs_changed = true;
                        should_push_worker = true;
                    }
                    let vram_delta = match (entry.vram_free_mb, req.vram_free_mb) {
                        (Some(a), Some(b)) => (a - b).abs() >= 256,
                        (None, Some(_)) | (Some(_), None) => true,
                        _ => false,
                    };
                    if vram_delta || entry.last_pushed.elapsed() >= Duration::from_secs(10) {
                        should_push_worker = true;
                    }
                    entry.is_online = true;
                    entry.active_run_id = effective_active_run_id;
                    entry.archs_hash = archs_hash;
                    entry.vram_free_mb = req.vram_free_mb;
                    if should_push_worker {
                        entry.last_pushed = now;
                    }
                }
            }
        }

        if should_push_worker {
            let transition = if became_online {
                "ONLINE"
            } else if run_changed {
                "RUN_STATE"
            } else {
                "HEARTBEAT"
            };
            self.emit_authenticated(
                "training.worker_status",
                json!({
                    "worker_id": wid,
                    "hostname": req.hostname,
                    "capabilities": req.capabilities.clone().unwrap_or_else(|| vec!["train".into(), "infer".into()]),
                    "device_kind": req.device_kind.as_deref().unwrap_or("CUDA"),
                    "gpu_name": req.gpu_name,
                    "vram_total_mb": req.vram_total_mb,
                    "vram_free_mb": req.vram_free_mb,
                    "supported_archs": archs,
                    "active_run_id": effective_active_run_id,
                    "status": "ONLINE",
                    "version": req.version,
                    "is_online": true,
                    "last_heartbeat_at": Utc::now().to_rfc3339(),
                    "transition": transition,
                }),
            );
        }

        if archs_changed
            || (became_online
                && req
                    .architecture_specs
                    .as_ref()
                    .is_some_and(|s| !s.is_empty()))
        {
            self.emit_authenticated(
                "training.architectures_updated",
                json!({
                    "worker_id": wid,
                    "reason": if archs_changed { "worker_archs_changed" } else { "worker_online" },
                }),
            );
        }
    }

    pub fn notify_ai_worker_offline(&self, worker_id: &str) {
        let wid = worker_id.trim();
        if wid.is_empty() {
            return;
        }
        if let Ok(mut map) = self.ai_workers.lock()
            && let Some(entry) = map.get_mut(wid)
        {
            entry.is_online = false;
            entry.active_run_id = None;
            entry.last_pushed = Instant::now();
        }
        self.emit_authenticated(
            "training.worker_status",
            json!({
                "worker_id": wid,
                "active_run_id": Value::Null,
                "status": "OFFLINE",
                "is_online": false,
                "transition": "OFFLINE",
            }),
        );
    }
}

fn compute_plugin_dir_fingerprint(shared_ai_dir: &Path) -> u64 {
    let dir = shared_ai_dir.join("model-plugins");
    let mut items: Vec<(String, u64, u64)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(ToString::to_string) else {
                continue;
            };
            if name.starts_with('_') || name.contains(".example") || name.ends_with(".tmp") {
                continue;
            }
            let low = name.to_ascii_lowercase();
            if !(low.ends_with(".yaml")
                || low.ends_with(".yml")
                || low.ends_with(".json")
                || low.ends_with(".py"))
            {
                continue;
            }
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                let mtime_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                items.push((name, mtime_ms, meta.len()));
            }
        }
    }
    items.sort();
    let mut hasher = DefaultHasher::new();
    items.hash(&mut hasher);
    hasher.finish()
}

/// 后台 4 秒轻量巡检协程：
/// 1. 自动检测心跳超时 (>45s) 下线的 `ib-modules` 节点并主动推送 `OFFLINE` 事件；
/// 2. 自动检测 `model-plugins/` 插件目录文件新增/修改/删除并主动推送 `training.architectures_updated`。
pub(crate) fn spawn_realtime_watchdog(state: AppState) {
    tokio::spawn(async move {
        let mut last_plugin_fp = compute_plugin_dir_fingerprint(&state.ai_shared_dir);

        // 启动时先从数据库预热当前已在线的 AI Worker 状态快照
        if let Some(ref repo) = state.repo
            && let Ok(workers) = repo.list_ai_workers().await
            && let Ok(mut map) = state.realtime.ai_workers.lock()
        {
            for w in workers {
                let mut h = DefaultHasher::new();
                w.supported_archs.hash(&mut h);
                map.insert(
                    w.worker_id,
                    TrackedAiWorker {
                        is_online: w.is_online,
                        active_run_id: w.active_run_id,
                        archs_hash: h.finish(),
                        vram_free_mb: w.vram_free_mb,
                        last_pushed: Instant::now(),
                    },
                );
            }
        }

        loop {
            tokio::time::sleep(Duration::from_secs(4)).await;

            // 1. 检测 model-plugins/ 目录热变更
            let next_fp = compute_plugin_dir_fingerprint(&state.ai_shared_dir);
            if next_fp != last_plugin_fp {
                last_plugin_fp = next_fp;
                state.realtime.emit_authenticated(
                    "training.architectures_updated",
                    json!({ "reason": "plugin_dir_changed" }),
                );
            }

            // 2. 自动回收租约超时的僵尸训练任务与异步解译任务并通过 WebSocket 即时推送给前端
            if let Some(ref repo) = state.repo {
                if let Ok(reclaimed) = repo.reclaim_expired_training_runs().await {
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
                }
                if let Ok(reclaimed_inf) = repo.reclaim_expired_ai_inference_jobs().await {
                    for (jid, did, dcode, owner) in reclaimed_inf {
                        state.realtime.emit_owner_or_admin(
                            "dataset.ai_inference_updated",
                            &owner,
                            json!({
                                "job_id": jid,
                                "dataset_id": did,
                                "dataset_code": dcode,
                                "status": "FAILED",
                                "action": "reclaimed",
                            }),
                        );
                    }
                }
            }

            // 3. 检测 ib-modules 节点心跳超时离线状态翻转 (ONLINE -> OFFLINE)
            if let Some(ref repo) = state.repo
                && let Ok(workers) = repo.list_ai_workers().await
            {
                let mut went_offline = Vec::new();
                let mut became_online = Vec::new();
                if let Ok(mut map) = state.realtime.ai_workers.lock() {
                    for w in workers {
                        let mut h = DefaultHasher::new();
                        w.supported_archs.hash(&mut h);
                        let archs_hash = h.finish();
                        match map.get_mut(&w.worker_id) {
                            Some(tracked) => {
                                if tracked.is_online && !w.is_online {
                                    tracked.is_online = false;
                                    tracked.active_run_id = None;
                                    tracked.last_pushed = Instant::now();
                                    went_offline.push(w);
                                } else if !tracked.is_online && w.is_online {
                                    tracked.is_online = true;
                                    tracked.active_run_id = w.active_run_id;
                                    tracked.archs_hash = archs_hash;
                                    tracked.last_pushed = Instant::now();
                                    became_online.push(w);
                                }
                            }
                            None => {
                                let online = w.is_online;
                                map.insert(
                                    w.worker_id.clone(),
                                    TrackedAiWorker {
                                        is_online: online,
                                        active_run_id: w.active_run_id,
                                        archs_hash,
                                        vram_free_mb: w.vram_free_mb,
                                        last_pushed: Instant::now(),
                                    },
                                );
                                if online {
                                    became_online.push(w);
                                }
                            }
                        }
                    }
                }
                for w in went_offline {
                    state.realtime.emit_authenticated(
                        "training.worker_status",
                        json!({
                            "worker_id": w.worker_id,
                            "hostname": w.hostname,
                            "capabilities": w.capabilities,
                            "device_kind": w.device_kind,
                            "gpu_name": w.gpu_name,
                            "vram_total_mb": w.vram_total_mb,
                            "vram_free_mb": w.vram_free_mb,
                            "supported_archs": w.supported_archs,
                            "active_run_id": Value::Null,
                            "status": "OFFLINE",
                            "version": w.version,
                            "is_online": false,
                            "last_heartbeat_at": w.last_heartbeat_at.to_rfc3339(),
                            "transition": "OFFLINE",
                        }),
                    );
                }
                for w in became_online {
                    state.realtime.emit_authenticated(
                        "training.worker_status",
                        json!({
                            "worker_id": w.worker_id,
                            "hostname": w.hostname,
                            "capabilities": w.capabilities,
                            "device_kind": w.device_kind,
                            "gpu_name": w.gpu_name,
                            "vram_total_mb": w.vram_total_mb,
                            "vram_free_mb": w.vram_free_mb,
                            "supported_archs": w.supported_archs,
                            "active_run_id": w.active_run_id,
                            "status": "ONLINE",
                            "version": w.version,
                            "is_online": true,
                            "last_heartbeat_at": w.last_heartbeat_at.to_rfc3339(),
                            "transition": "ONLINE",
                        }),
                    );
                }
            }
        }
    });
}

pub(crate) async fn api_ws_events(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let principal = try_resolve_request_principal(&headers, &state)
        .await
        .ok()
        .flatten();
    ws.on_upgrade(move |socket| handle_ws_client(socket, state, principal))
}

async fn handle_ws_client(mut socket: WebSocket, state: AppState, principal: Option<Principal>) {
    let mut rx = state.realtime.tx.subscribe();

    let online_ai_workers = if principal.is_some()
        && let Some(ref repo) = state.repo
        && let Ok(ws) = repo.list_ai_workers().await
    {
        ws.iter().filter(|w| w.is_online).count()
    } else {
        0
    };
    let hello = json!({
        "event_id": 0,
        "topic": "system.connected",
        "ts": Utc::now().to_rfc3339(),
        "payload": {
            "authenticated": principal.is_some(),
            "username": principal.as_ref().map(|p| p.username.as_str()),
            "role": principal.as_ref().map(|p| p.role.as_str()),
            "online_ai_workers": online_ai_workers,
            "online_gf_workers": state.gf_workers.external_online_count(),
        },
    });
    if socket
        .send(Message::Text(Utf8Bytes::from(hello.to_string())))
        .await
        .is_err()
    {
        return;
    }

    let mut ping_ticker = tokio::time::interval(Duration::from_secs(25));
    ping_ticker.tick().await; // skip immediate tick

    loop {
        tokio::select! {
            recv_res = rx.recv() => {
                match recv_res {
                    Ok(env) => {
                        if !env.visibility.allows(principal.as_ref()) {
                            continue;
                        }
                        if socket
                            .send(Message::Text(Utf8Bytes::from(env.json_text.as_ref().to_owned())))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(skipped)) => {
                        let resync = json!({
                            "event_id": 0,
                            "topic": "system.resync",
                            "ts": Utc::now().to_rfc3339(),
                            "payload": { "skipped": skipped },
                        });
                        if socket
                            .send(Message::Text(Utf8Bytes::from(resync.to_string())))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
            _ = ping_ticker.tick() => {
                if socket.send(Message::Ping(Bytes::new())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                }
            }
        }
    }
}
