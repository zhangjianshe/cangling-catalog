#!/usr/bin/env python3
"""HMAC-SHA256 verified auto-deploy webhook receiver for cangling-catalog on 10.0.0.150.

Listens on internal HTTP port (default 0.0.0.0:9605, proxied via Nginx /_deploy/webhook)
and accepts signed GitHub `release` / `push` (refs/tags/vX.Y.Z) / `ping` events as well as
signed internal deploy requests. Pulls the immutable semver tag from Harbor and performs
an atomic, serialized `docker compose up -d cangling-catalog` rollout with health verification.
"""
from __future__ import annotations

import datetime as dt
import hashlib
import hmac
import http.server
import json
import os
import pathlib
import queue
import re
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
from typing import Any

SEMVER_RE = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")
TAG_REF_RE = re.compile(r"^refs/tags/v?(\d+\.\d+\.\d+)$")
MAX_BODY_BYTES = 256 * 1024

STACK_DIR = pathlib.Path(os.environ.get("CATALOG_STACK_DIR", "/data/cangling-stack"))
SECRET_FILE = pathlib.Path(
    os.environ.get("CATALOG_WEBHOOK_SECRET_FILE", "/etc/cangling-catalog-webhook/webhook.secret")
)
LOG_DIR = pathlib.Path(
    os.environ.get("CATALOG_WEBHOOK_LOG_DIR", "/var/log/cangling-catalog-webhook")
)
HARBOR_REPO = os.environ.get(
    "CATALOG_HARBOR_REPO", "harbor.cangling.cn:22002/cangling/cangling-catalog"
)
HEALTH_URL = os.environ.get("CATALOG_LOCAL_HEALTH_URL", "http://10.0.0.150:7600/health")
LISTEN_HOST = os.environ.get("CATALOG_WEBHOOK_HOST", "0.0.0.0")
LISTEN_PORT = int(os.environ.get("CATALOG_WEBHOOK_PORT", "9605"))

JOB_QUEUE: queue.Queue[dict[str, Any]] = queue.Queue()
STATE_LOCK = threading.Lock()
LAST_JOB_STATUS: dict[str, Any] = {"status": "idle"}


def utc_now_iso() -> str:
    return dt.datetime.now(dt.timezone.utc).isoformat()


def log(msg: str) -> None:
    print(f"[{utc_now_iso()}] {msg}", flush=True)


def parse_semver(ver: str) -> tuple[int, int, int] | None:
    m = SEMVER_RE.fullmatch(ver.strip())
    if not m:
        return None
    return (int(m.group(1)), int(m.group(2)), int(m.group(3)))


def read_secret() -> bytes:
    raw = SECRET_FILE.read_text(encoding="utf-8").strip()
    if len(raw) < 16:
        raise RuntimeError(f"Webhook secret in {SECRET_FILE} is empty or too short")
    return raw.encode("utf-8")


def read_current_env_version(env_path: pathlib.Path) -> str | None:
    if not env_path.exists():
        return None
    for line in env_path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if s.startswith("CATALOG_IMAGE_TAG="):
            return s.split("=", 1)[1].strip().strip('"').strip("'")
    return None


def atomic_write_preserving_mode(target: pathlib.Path, content: str, default_mode: int = 0o644) -> None:
    mode = (target.stat().st_mode & 0o777) if target.exists() else default_mode
    fd, tmp_name = tempfile.mkstemp(prefix=f".{target.name}.", dir=str(target.parent))
    tmp_path = pathlib.Path(tmp_name)
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(content)
            f.flush()
            os.fsync(f.fileno())
        os.chmod(tmp_path, mode)
        os.replace(tmp_path, target)
    finally:
        if tmp_path.exists():
            tmp_path.unlink(missing_ok=True)


def update_stack_version_files(version: str) -> None:
    env_path = STACK_DIR / ".env"
    if env_path.exists():
        lines = env_path.read_text(encoding="utf-8").splitlines()
        replaced = False
        out_lines = []
        for line in lines:
            if line.startswith("CATALOG_IMAGE_TAG="):
                out_lines.append(f"CATALOG_IMAGE_TAG={version}")
                replaced = True
            else:
                out_lines.append(line)
        if not replaced:
            out_lines.append(f"CATALOG_IMAGE_TAG={version}")
        atomic_write_preserving_mode(env_path, "\n".join(out_lines) + "\n", default_mode=0o600)
    else:
        atomic_write_preserving_mode(env_path, f"CATALOG_IMAGE_TAG={version}\n", default_mode=0o600)

    compose_path = STACK_DIR / "docker-compose.yaml"
    if compose_path.exists():
        raw_compose = compose_path.read_text(encoding="utf-8")
        updated_compose = re.sub(
            r"(\$\{CATALOG_IMAGE_TAG:-)\d+\.\d+\.\d+(\})",
            rf"\g<1>{version}\2",
            raw_compose,
        )
        if updated_compose != raw_compose:
            atomic_write_preserving_mode(compose_path, updated_compose, default_mode=0o644)


def run_cmd(args: list[str], timeout: int = 120) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        args,
        cwd=str(STACK_DIR),
        text=True,
        capture_output=True,
        timeout=timeout,
        check=False,
    )


def inspect_image_id(ref: str) -> str | None:
    res = run_cmd(["docker", "image", "inspect", "-f", "{{.Id}}", ref], timeout=15)
    return res.stdout.strip() if res.returncode == 0 and res.stdout.strip() else None


def inspect_running_container() -> tuple[str | None, str | None]:
    res = run_cmd(
        ["docker", "inspect", "-f", "{{.Image}}|{{if .State.Health}}{{.State.Health.Status}}{{else}}{{.State.Status}}{{end}}", "cangling-catalog"],
        timeout=15,
    )
    if res.returncode != 0 or "|" not in res.stdout:
        return (None, None)
    img_id, health = res.stdout.strip().split("|", 1)
    return (img_id.strip(), health.strip())


def pull_harbor_image_with_retry(image_ref: str, max_attempts: int = 30, interval_sec: int = 6) -> str:
    last_err = ""
    for attempt in range(1, max_attempts + 1):
        res = run_cmd(["docker", "pull", image_ref], timeout=180)
        if res.returncode == 0:
            img_id = inspect_image_id(image_ref)
            if img_id:
                log(f"Pulled {image_ref} -> {img_id} (attempt {attempt}/{max_attempts})")
                return img_id
        last_err = (res.stderr or res.stdout or "").strip()
        log(
            f"Waiting for {image_ref} in Harbor (attempt {attempt}/{max_attempts}): "
            f"{last_err.splitlines()[-1] if last_err else 'pull failed'}"
        )
        if attempt < max_attempts:
            time.sleep(interval_sec)
    raise RuntimeError(f"Failed to pull {image_ref} after {max_attempts} attempts: {last_err}")


def wait_for_healthy_version(expected_version: str, timeout_sec: int = 45) -> dict[str, Any]:
    deadline = time.monotonic() + timeout_sec
    last_detail = ""
    while time.monotonic() < deadline:
        _, health = inspect_running_container()
        if health == "healthy":
            try:
                with urllib.request.urlopen(HEALTH_URL, timeout=5) as resp:
                    data = json.loads(resp.read().decode("utf-8"))
                if data.get("status") == "ok" and data.get("version") == expected_version:
                    return data
                last_detail = f"health endpoint returned version={data.get('version')}"
            except Exception as exc:
                last_detail = f"health probe error: {exc}"
        else:
            last_detail = f"container health={health}"
        time.sleep(1.5)
    raise RuntimeError(f"Timed out waiting for cangling-catalog {expected_version} healthy ({last_detail})")


def append_audit_log(record: dict[str, Any]) -> None:
    try:
        LOG_DIR.mkdir(parents=True, exist_ok=True)
        audit_file = LOG_DIR / "deployments.jsonl"
        with audit_file.open("a", encoding="utf-8") as f:
            f.write(json.dumps(record, ensure_ascii=False) + "\n")
    except Exception as exc:
        log(f"WARN: failed to write deployment audit log: {exc}")


def execute_deploy_job(job: dict[str, Any]) -> None:
    version = job["version"]
    allow_downgrade = bool(job.get("allow_downgrade", False))
    target_tuple = parse_semver(version)
    if not target_tuple:
        raise ValueError(f"Invalid semantic version: {version}")

    current_ver = read_current_env_version(STACK_DIR / ".env")
    current_tuple = parse_semver(current_ver) if current_ver else None
    if current_tuple and target_tuple < current_tuple and not allow_downgrade:
        msg = f"Skipped downgrade from {current_ver} to {version}"
        log(msg)
        update_job_state(job, "skipped", msg)
        return

    image_ref = f"{HARBOR_REPO}:{version}"
    pulled_image_id = pull_harbor_image_with_retry(image_ref)
    running_image_id, running_health = inspect_running_container()

    if (
        current_ver == version
        and running_image_id == pulled_image_id
        and running_health == "healthy"
    ):
        msg = f"cangling-catalog {version} ({pulled_image_id[:19]}) is already running and healthy"
        log(msg)
        update_job_state(job, "already_up_to_date", msg, image_id=pulled_image_id)
        return

    update_stack_version_files(version)
    up_res = run_cmd(["docker", "compose", "up", "-d", "cangling-catalog"], timeout=120)
    if up_res.returncode != 0:
        raise RuntimeError(f"docker compose up failed: {(up_res.stderr or up_res.stdout).strip()}")

    health_data = wait_for_healthy_version(version)
    msg = f"Deployed cangling-catalog {version} ({pulled_image_id[:19]}) cleanly"
    log(msg)
    update_job_state(
        job,
        "succeeded",
        msg,
        image_id=pulled_image_id,
        previous_version=current_ver,
        health=health_data,
    )


def update_job_state(job: dict[str, Any], status: str, message: str, **extra: Any) -> None:
    record = {
        "job_id": job["job_id"],
        "version": job["version"],
        "trigger": job["trigger"],
        "delivery_id": job.get("delivery_id"),
        "queued_at": job["queued_at"],
        "finished_at": utc_now_iso(),
        "status": status,
        "message": message,
        **extra,
    }
    with STATE_LOCK:
        LAST_JOB_STATUS.clear()
        LAST_JOB_STATUS.update(record)
    append_audit_log(record)


def worker_loop() -> None:
    while True:
        job = JOB_QUEUE.get()
        try:
            with STATE_LOCK:
                LAST_JOB_STATUS.clear()
                LAST_JOB_STATUS.update({**job, "status": "running", "started_at": utc_now_iso()})
            log(f"Starting deploy job {job['job_id']} -> version {job['version']} (trigger={job['trigger']})")
            execute_deploy_job(job)
        except Exception as exc:
            err_msg = f"{type(exc).__name__}: {exc}"
            log(f"ERROR in deploy job {job['job_id']}: {err_msg}")
            update_job_state(job, "failed", err_msg)
        finally:
            JOB_QUEUE.task_done()


class WebhookHandler(http.server.BaseHTTPRequestHandler):
    server_version = "CanglingDeployWebhook/1.0"

    def log_message(self, fmt: str, *args: Any) -> None:
        log(f"{self.address_string()} - {fmt % args}")

    def send_json(self, code: int, body: dict[str, Any]) -> None:
        raw = json.dumps(body, ensure_ascii=False).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self) -> None:
        if self.path == "/health":
            current_ver = read_current_env_version(STACK_DIR / ".env")
            with STATE_LOCK:
                last_job = dict(LAST_JOB_STATUS)
            self.send_json(
                200,
                {
                    "status": "ok",
                    "service": "cangling-catalog-webhook",
                    "current_version": current_ver,
                    "queue_depth": JOB_QUEUE.qsize(),
                    "last_job": last_job,
                },
            )
            return
        self.send_json(404, {"error": "not found"})

    def do_POST(self) -> None:
        if self.path not in ("/webhook", "/_deploy/webhook"):
            self.send_json(404, {"error": "not found"})
            return

        try:
            length = int(self.headers.get("Content-Length", "0"))
        except ValueError:
            self.send_json(400, {"error": "invalid Content-Length"})
            return
        if length <= 0 or length > MAX_BODY_BYTES:
            self.send_json(413, {"error": "payload empty or exceeds 256 KiB"})
            return

        raw_body = self.rfile.read(length)
        sig_header = (self.headers.get("X-Hub-Signature-256") or "").strip()
        try:
            secret = read_secret()
        except Exception as exc:
            log(f"CRITICAL: cannot read webhook secret: {exc}")
            self.send_json(500, {"error": "webhook secret unavailable"})
            return

        expected_sig = "sha256=" + hmac.new(secret, raw_body, hashlib.sha256).hexdigest()
        if not sig_header or not hmac.compare_digest(sig_header, expected_sig):
            log(f"Rejected request with invalid X-Hub-Signature-256 from {self.client_address[0]}")
            self.send_json(401, {"error": "invalid signature"})
            return

        try:
            payload = json.loads(raw_body.decode("utf-8"))
        except Exception:
            self.send_json(400, {"error": "invalid JSON payload"})
            return

        gh_event = (self.headers.get("X-GitHub-Event") or "").strip()
        delivery_id = (self.headers.get("X-GitHub-Delivery") or "").strip() or None

        if gh_event == "ping":
            log(f"Verified GitHub ping (hook_id={payload.get('hook_id')}, delivery={delivery_id})")
            self.send_json(
                200,
                {
                    "ok": True,
                    "event": "ping",
                    "hook_id": payload.get("hook_id"),
                    "current_version": read_current_env_version(STACK_DIR / ".env"),
                },
            )
            return

        version: str | None = None
        trigger = gh_event or "manual"
        allow_downgrade = False

        if gh_event == "release":
            action = payload.get("action")
            rel = payload.get("release") or {}
            if action not in ("published", "released") or rel.get("draft"):
                self.send_json(200, {"ok": True, "ignored": True, "reason": f"release action={action}"})
                return
            tag_name = str(rel.get("tag_name") or "").strip().lstrip("v")
            if not parse_semver(tag_name):
                self.send_json(200, {"ok": True, "ignored": True, "reason": f"non-semver tag {tag_name}"})
                return
            version = tag_name
            trigger = f"github_release:{action}"

        elif gh_event == "push":
            if payload.get("deleted"):
                self.send_json(200, {"ok": True, "ignored": True, "reason": "deleted ref"})
                return
            ref = str(payload.get("ref") or "").strip()
            m = TAG_REF_RE.fullmatch(ref)
            if not m:
                self.send_json(200, {"ok": True, "ignored": True, "reason": f"non-release ref {ref}"})
                return
            version = m.group(1)
            trigger = "github_push_tag"

        elif not gh_event:
            if payload.get("project") not in (None, "cangling-catalog"):
                self.send_json(400, {"error": "unsupported project"})
                return
            ts = payload.get("timestamp")
            if not isinstance(ts, (int, float)) or abs(time.time() - float(ts)) > 300:
                self.send_json(400, {"error": "missing or expired timestamp"})
                return
            ver_candidate = str(payload.get("version") or "").strip().lstrip("v")
            if not parse_semver(ver_candidate):
                self.send_json(400, {"error": "invalid semver version"})
                return
            version = ver_candidate
            allow_downgrade = bool(payload.get("allow_downgrade", False))
            trigger = "direct_signed_api"

        else:
            self.send_json(200, {"ok": True, "ignored": True, "reason": f"unhandled event {gh_event}"})
            return

        job_id = hashlib.sha256(f"{version}:{trigger}:{time.time_ns()}".encode()).hexdigest()[:12]
        job = {
            "job_id": job_id,
            "version": version,
            "trigger": trigger,
            "delivery_id": delivery_id,
            "allow_downgrade": allow_downgrade,
            "queued_at": utc_now_iso(),
        }
        JOB_QUEUE.put(job)
        log(f"Queued deploy job {job_id} for cangling-catalog:{version} (trigger={trigger})")
        self.send_json(
            202,
            {
                "ok": True,
                "queued": True,
                "job_id": job_id,
                "version": version,
                "trigger": trigger,
            },
        )


def main() -> int:
    if not SECRET_FILE.exists():
        print(f"ERROR: secret file {SECRET_FILE} not found", file=sys.stderr)
        return 1
    _ = read_secret()
    worker = threading.Thread(target=worker_loop, name="catalog-deploy-worker", daemon=True)
    worker.start()
    httpd = http.server.ThreadingHTTPServer((LISTEN_HOST, LISTEN_PORT), WebhookHandler)
    log(
        f"cangling-catalog deploy webhook listening on {LISTEN_HOST}:{LISTEN_PORT} "
        f"(stack={STACK_DIR}, harbor={HARBOR_REPO})"
    )
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        log("Shutting down webhook server")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
