#!/usr/bin/env python3
"""
Cangling Keeper <-> Cangling Catalog 零依赖桥接客户端（仅使用 Python 3 标准库）。

支持三大核心桌面端工作流：
1. upload       — 流式 SHA-256 秒传去重 + HMAC Lease 分片断点续传导入本地 GeoTIFF，触发服务端自动转 COG 与 WebP 快视图；
2. stage-earth  — 下载 EPSG:4326 北向上透明贴图与精确边界 GeoJSON 至 Keeper 项目目录，输出 earth_* 工具可直接调用的标准参数；
3. export-asset — 从编目中心下载受管 COG 原图或无损 PNG 解译掩膜并在本地完成 SHA-256 完整性校验。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path


def _http_json(
    method: str,
    url: str,
    payload: dict | None = None,
    headers: dict[str, str] | None = None,
    timeout: int = 60,
) -> tuple[int, dict]:
    hdrs = {"Accept": "application/json"}
    if headers:
        hdrs.update(headers)
    data = None
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        hdrs["Content-Type"] = "application/json"

    req = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            raw = resp.read()
            body = json.loads(raw.decode("utf-8")) if raw else {}
            return resp.status, body
    except urllib.error.HTTPError as err:
        raw = err.read()
        msg = raw.decode("utf-8", errors="replace")
        raise RuntimeError(f"HTTP {err.code} ({method} {url}): {msg}") from err


def _compute_sha256(path: Path) -> tuple[int, str]:
    h = hashlib.sha256()
    total = 0
    with path.open("rb") as f:
        while True:
            chunk = f.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
            total += len(chunk)
    return total, h.hexdigest()


def _safe_filename_stem(raw: str) -> str:
    cleaned = re.sub(r"[^A-Za-z0-9._-]+", "_", raw.strip())
    return cleaned[:120] or "catalog_item"


def cmd_upload(args: argparse.Namespace) -> int:
    base = args.base_url.rstrip("/")
    token = args.token or os.environ.get("CATALOG_AUTH_TOKEN", "")
    file_path = Path(args.file).expanduser().resolve()
    if not file_path.is_file():
        raise FileNotFoundError(f"未找到待上传影像文件: {file_path}")

    file_size, file_sha256 = _compute_sha256(file_path)
    auth_headers = {"Authorization": f"Bearer {token}"} if token else {}

    status, session = _http_json(
        "POST",
        f"{base}/api/v1/ingest/sessions",
        payload={
            "file_name": file_path.name,
            "expected_bytes": file_size,
            "expected_sha256": file_sha256,
        },
        headers=auth_headers,
    )

    if session.get("deduplicated") is True:
        print(
            json.dumps(
                {
                    "status": "DEDUPLICATED",
                    "itemId": session["item_id"],
                    "checksumSha256": file_sha256,
                    "fileSizeBytes": file_size,
                },
                ensure_ascii=False,
                indent=2,
            )
        )
        return 0

    if status not in (200, 201):
        raise RuntimeError(f"创建分片上传会话异常: {session}")

    job_id = session["job_id"]
    lease = session["upload_lease"]
    offset = int(session.get("received_offset", 0))
    chunk_bytes = max(256 * 1024, int(args.chunk_mb * 1024 * 1024))

    with file_path.open("rb") as f:
        f.seek(offset)
        while offset < file_size:
            buf = f.read(chunk_bytes)
            if not buf:
                break
            req = urllib.request.Request(
                f"{base}/api/v1/ingest/sessions/{job_id}",
                data=buf,
                headers={
                    "Content-Type": "application/octet-stream",
                    "X-Upload-Lease": lease,
                    "X-Upload-Offset": str(offset),
                },
                method="PATCH",
            )
            with urllib.request.urlopen(req, timeout=120) as resp:
                new_off = resp.headers.get("x-upload-offset")
                offset = int(new_off) if new_off is not None else (offset + len(buf))

    opts: dict[str, object] = {}
    if args.satellite_id:
        opts["satellite_id"] = args.satellite_id
    if args.constellation:
        opts["constellation"] = args.constellation
    if args.acquisition_time:
        opts["acquisition_time"] = args.acquisition_time
    if args.cloud_cover is not None:
        opts["cloud_cover"] = args.cloud_cover

    _, completed = _http_json(
        "POST",
        f"{base}/api/v1/ingest/sessions/{job_id}/complete",
        payload=opts,
        headers={"X-Upload-Lease": lease},
        timeout=180,
    )
    print(json.dumps(completed, ensure_ascii=False, indent=2))
    return 0


def cmd_stage_earth(args: argparse.Namespace) -> int:
    base = args.base_url.rstrip("/")
    item_enc = urllib.parse.quote(args.item_id, safe="")
    _, meta = _http_json("GET", f"{base}/api/v1/items/{item_enc}/earth-overlay")

    project_dir = Path(args.project_dir).expanduser().resolve()
    vec_dir = project_dir / "resources" / "vectors"
    img_dir = project_dir / "resources" / "images" / "previews"
    vec_dir.mkdir(parents=True, exist_ok=True)
    img_dir.mkdir(parents=True, exist_ok=True)

    stem = _safe_filename_stem(meta.get("stacId") or args.item_id)
    vec_rel = f"resources/vectors/{stem}.geojson"
    vec_abs = project_dir / vec_rel

    with urllib.request.urlopen(meta["footprintGeojsonUrl"], timeout=30) as resp:
        raw_geojson = resp.read()
    parsed_fc = json.loads(raw_geojson.decode("utf-8"))
    if parsed_fc.get("type") != "FeatureCollection":
        raise RuntimeError("下载的边界文件不是合法 GeoJSON FeatureCollection")
    vec_abs.write_bytes(raw_geojson)

    out: dict[str, object] = {
        "itemId": meta["itemId"],
        "stacId": meta["stacId"],
        "crossesAntimeridian": meta["crossesAntimeridian"],
        "supportsImageOverlay": meta["supportsImageOverlay"],
        "footprintPath": vec_rel,
        "earthAddGeojsonArgs": {
            "path": vec_rel,
            "style": {
                "fillColor": "#10b981",
                "fillOpacity": 0.18,
                "strokeColor": "#38bdf8",
            },
        },
        "earthFlyToArgs": meta["recommendedCamera"],
    }

    if meta.get("supportsImageOverlay") and meta.get("overlayPngUrl"):
        png_url = f"{meta['overlayPngUrl']}?max_side={int(args.max_side)}"
        img_rel = f"resources/images/previews/{stem}.png"
        img_abs = project_dir / img_rel
        with urllib.request.urlopen(png_url, timeout=60) as resp:
            png_bytes = resp.read()
        if png_bytes[:8] != b"\x89PNG\r\n\x1a\n":
            raise RuntimeError("下载的地球贴图不是合法 PNG 文件")
        img_abs.write_bytes(png_bytes)
        out["overlayImagePath"] = img_rel
        out["overlayImageBytes"] = len(png_bytes)
        out["earthAddImageArgs"] = {
            "path": img_rel,
            "polygon": meta["earthImagePolygon"],
        }

    print(json.dumps(out, ensure_ascii=False, indent=2))
    return 0


def cmd_export_asset(args: argparse.Namespace) -> int:
    base = args.base_url.rstrip("/")
    item_enc = urllib.parse.quote(args.item_id, safe="")
    key_enc = urllib.parse.quote(args.asset_key, safe="")

    _, detail = _http_json("GET", f"{base}/api/v1/items/{item_enc}")
    assets = detail.get("assets") or []
    target_asset = next((a for a in assets if a.get("asset_key") == args.asset_key), None)
    if target_asset is None:
        raise RuntimeError(f"影像 {args.item_id} 不存在资产 '{args.asset_key}'")

    expected_sha = target_asset.get("checksum_sha256")
    out_path = Path(args.output).expanduser().resolve()
    out_path.parent.mkdir(parents=True, exist_ok=True)
    part_path = out_path.with_suffix(out_path.suffix + ".part")

    dl_url = (
        f"{base}/api/v1/items/{item_enc}/assets/{key_enc}"
        if target_asset.get("storage_backend") == "POSIX_SHARED"
        else target_asset["href"]
    )

    h = hashlib.sha256()
    total = 0
    with urllib.request.urlopen(dl_url, timeout=180) as resp, part_path.open("wb") as out_f:
        while True:
            chunk = resp.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
            total += len(chunk)
            out_f.write(chunk)

    actual_sha = h.hexdigest()
    if expected_sha and actual_sha.lower() != expected_sha.lower():
        part_path.unlink(missing_ok=True)
        raise RuntimeError(
            f"导出资产 SHA-256 校验失败: 期望 {expected_sha}, 实际 {actual_sha}"
        )

    part_path.replace(out_path)
    print(
        json.dumps(
            {
                "itemId": detail["item"]["id"],
                "assetKey": args.asset_key,
                "outputPath": str(out_path),
                "fileSizeBytes": total,
                "checksumSha256": actual_sha,
                "verified": bool(expected_sha),
            },
            ensure_ascii=False,
            indent=2,
        )
    )
    return 0


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Cangling Keeper <-> Cangling Catalog 桥接 CLI")
    p.add_argument(
        "--base-url",
        default=os.environ.get("CATALOG_BASE_URL", "http://127.0.0.1:7605"),
        help="cangling-catalog 服务根地址 (默认 http://127.0.0.1:7605)",
    )
    sub = p.add_subparsers(dest="cmd", required=True)

    up = sub.add_parser("upload", help="断点续传分片上传本地 GeoTIFF 并转码归档为 COG")
    up.add_argument("file", help="本地 GeoTIFF 文件路径")
    up.add_argument("--token", default="", help="机器写入 Bearer Token (或读 CATALOG_AUTH_TOKEN)")
    up.add_argument("--chunk-mb", type=float, default=8.0, help="单分片大小 MiB (默认 8)")
    up.add_argument("--satellite-id", default=None)
    up.add_argument("--constellation", default=None)
    up.add_argument("--acquisition-time", default=None, help="RFC3339 UTC 采集时间")
    up.add_argument("--cloud-cover", type=float, default=None)
    up.set_defaults(func=cmd_upload)

    st = sub.add_parser("stage-earth", help="暂存 Keeper 三维地球北向上贴图与边界矢量")
    st.add_argument("item_id", help="影像 UUID 或 STAC ID")
    st.add_argument("--project-dir", default=".", help="Keeper 项目工作区根目录")
    st.add_argument("--max-side", type=int, default=1024, help="最大贴图边长 (128..2048)")
    st.set_defaults(func=cmd_stage_earth)

    ex = sub.add_parser("export-asset", help="下载并校验受管 COG 原图或无损解译掩膜")
    ex.add_argument("item_id", help="影像 UUID 或 STAC ID")
    ex.add_argument("--asset-key", default="visual_cog", help="如 visual_cog 或 derived_mask")
    ex.add_argument("-o", "--output", required=True, help="本地保存路径")
    ex.set_defaults(func=cmd_export_asset)

    return p


def main() -> int:
    parser = build_parser()
    args = parser.parse_args()
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
