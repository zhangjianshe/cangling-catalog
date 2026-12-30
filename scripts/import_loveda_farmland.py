#!/usr/bin/env python3
"""Download LoveDA Rural Chinese farmland tiles from HuggingFace (chloechia/loveda),
resample 1024x1024 @ 0.3m -> 512x512 @ 0.60m (matching GF-7 0.65m scale),
build a standard cangling-catalog segmentation Sample Set (images/masks/boundaries/manifest),
and register it into cc_sample_sets.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import datetime as dt
import hashlib
import json
import subprocess
import sys
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

import cv2
import numpy as np

HF_REPO = "chloechia/loveda"
HF_API_URL = f"https://huggingface.co/api/datasets/{HF_REPO}"
HF_RESOLVE_BASE = f"https://huggingface.co/datasets/{HF_REPO}/resolve/main"

LABEL_CLASSES = [
    {
        "id": 12,
        "key": "dry_farmland",
        "name": "旱地耕地",
        "color": "#22c55e",
        "icon": "\U000f0073",
        "category_group": "agri_forest",
    }
]


def _http_get_bytes(url: str, timeout: int = 25) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": "cangling-catalog-loveda-importer/1.0"})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read()


def _encode_hf_path(rel_path: str) -> str:
    return "/".join(urllib.parse.quote(part, safe="") for part in rel_path.split("/"))


def list_loveda_candidates() -> tuple[list[str], list[str]]:
    raw = _http_get_bytes(HF_API_URL, timeout=20).decode("utf-8")
    data = json.loads(raw)
    train_ids: list[str] = []
    val_ids: list[str] = []
    for s in data.get("siblings", []):
        rf = s.get("rfilename", "")
        if rf.startswith("urban:rural train masks/") and rf.endswith(".png"):
            train_ids.append(rf.split("/", 1)[1])
        elif rf.startswith("urban:rural val masks/") and rf.endswith(".png"):
            val_ids.append(rf.split("/", 1)[1])
    # Sort numerically so sampling is deterministic and covers Rural IDs nicely
    def _num_key(name: str) -> int:
        stem = name.rsplit(".", 1)[0]
        return int(stem) if stem.isdigit() else 999999

    train_ids.sort(key=_num_key)
    val_ids.sort(key=_num_key)
    return train_ids, val_ids


def inspect_mask_for_farmland(split_folder: str, fname: str, min_ratio: float, max_ratio: float) -> dict[str, Any] | None:
    mask_rel = f"urban:rural {split_folder} masks/{fname}"
    url = f"{HF_RESOLVE_BASE}/{_encode_hf_path(mask_rel)}"
    try:
        raw = _http_get_bytes(url, timeout=20)
    except Exception:
        return None
    arr = np.frombuffer(raw, dtype=np.uint8)
    mask = cv2.imdecode(arr, cv2.IMREAD_UNCHANGED)
    if mask is None or mask.ndim != 2:
        return None
    valid = mask != 0  # LoveDA 0 = Ignore
    valid_cnt = int(valid.sum())
    if valid_cnt < mask.size * 0.75:
        return None
    agri = mask == 7  # LoveDA 7 = Agricultural
    agri_ratio = float(agri.sum()) / float(valid_cnt)
    if agri_ratio < min_ratio or agri_ratio > max_ratio:
        return None
    return {
        "fname": fname,
        "split_folder": split_folder,
        "mask": mask,
        "agri_ratio": agri_ratio,
    }


def download_and_save_tile(
    item: dict[str, Any],
    out_split: str,
    out_root: Path,
    patch_size: int,
) -> dict[str, Any] | None:
    fname = item["fname"]
    split_folder = item["split_folder"]
    img_rel = f"urban:rural {split_folder} images/{fname}"
    url = f"{HF_RESOLVE_BASE}/{_encode_hf_path(img_rel)}"
    try:
        raw = _http_get_bytes(url, timeout=30)
    except Exception:
        return None
    arr = np.frombuffer(raw, dtype=np.uint8)
    img_bgr = cv2.imdecode(arr, cv2.IMREAD_COLOR)
    if img_bgr is None:
        return None

    # Resample 1024x1024 @ 0.30m -> 512x512 @ 0.60m (matching GF-7 0.65m)
    img_512 = cv2.resize(img_bgr, (patch_size, patch_size), interpolation=cv2.INTER_AREA)
    mask_raw = cv2.resize(item["mask"], (patch_size, patch_size), interpolation=cv2.INTER_NEAREST)

    # Remap LoveDA mask: 0(Ignore)->255, 7(Agricultural)->1, others->0
    bin_mask = np.zeros((patch_size, patch_size), dtype=np.uint8)
    bin_mask[mask_raw == 7] = 1
    bin_mask[mask_raw == 0] = 255

    # Extract parcel boundary mask (3x3 morphological gradient on foreground == 1)
    fg_u8 = (bin_mask == 1).astype(np.uint8)
    kernel = np.ones((3, 3), dtype=np.uint8)
    grad = cv2.morphologyEx(fg_u8, cv2.MORPH_GRADIENT, kernel)
    bnd_mask = np.where(bin_mask == 255, 255, (grad > 0).astype(np.uint8)).astype(np.uint8)

    # Count connected farmland parcel components for stats
    num_labels, _ = cv2.connectedComponents(fg_u8, connectivity=4)
    parcel_cnt = max(1, int(num_labels) - 1)

    stem = fname.rsplit(".", 1)[0]
    patch_id = f"loveda_{split_folder}_{stem}"
    img_path = out_root / "images" / out_split / f"{patch_id}.png"
    mask_path = out_root / "masks" / out_split / f"{patch_id}.png"
    bnd_path = out_root / "boundaries" / out_split / f"{patch_id}.png"
    img_path.parent.mkdir(parents=True, exist_ok=True)
    mask_path.parent.mkdir(parents=True, exist_ok=True)
    bnd_path.parent.mkdir(parents=True, exist_ok=True)

    cv2.imwrite(str(img_path), img_512)
    cv2.imwrite(str(mask_path), bin_mask)
    cv2.imwrite(str(bnd_path), bnd_mask)

    return {
        "patch_id": patch_id,
        "split": out_split,
        "image": f"images/{out_split}/{patch_id}.png",
        "mask": f"masks/{out_split}/{patch_id}.png",
        "boundary_mask": f"boundaries/{out_split}/{patch_id}.png",
        "gsd_m": 0.60,
        "foreground_features_in_window": parcel_cnt,
        "source_dataset": "LoveDA-Rural-China",
        "agri_ratio": round(item["agri_ratio"], 3),
    }


def collect_split(
    split_folder: str,
    out_split: str,
    candidate_fnames: list[str],
    target_count: int,
    out_root: Path,
    patch_size: int,
    workers: int,
) -> list[dict[str, Any]]:
    # Sample evenly across the list so we get diverse scenes (Nanjing / Changzhou / Wuhan rural)
    step = max(1, len(candidate_fnames) // max(target_count * 4, 1))
    ordered = candidate_fnames[::step] + [f for f in candidate_fnames if f not in set(candidate_fnames[::step])]

    matched: list[dict[str, Any]] = []
    batch_size = workers * 3
    idx = 0
    print(f"[loveda] Scanning '{split_folder}' masks for {target_count} high-farmland tiles...", flush=True)
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        while len(matched) < target_count and idx < len(ordered):
            chunk = ordered[idx : idx + batch_size]
            idx += batch_size
            futs = [pool.submit(inspect_mask_for_farmland, split_folder, fn, 0.18, 0.90) for fn in chunk]
            for f in concurrent.futures.as_completed(futs):
                res = f.result()
                if res is not None and len(matched) < target_count:
                    matched.append(res)
            print(
                f"  scanned={idx}/{len(ordered)} matched={len(matched)}/{target_count}",
                flush=True,
            )

    print(f"[loveda] Downloading {len(matched)} RGB images for '{out_split}'...", flush=True)
    saved: list[dict[str, Any]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        futs = [pool.submit(download_and_save_tile, item, out_split, out_root, patch_size) for item in matched]
        for i, f in enumerate(concurrent.futures.as_completed(futs), 1):
            rec = f.result()
            if rec is not None:
                saved.append(rec)
            if i % 25 == 0 or i == len(matched):
                print(f"  saved={len(saved)}/{len(matched)}", flush=True)
    saved.sort(key=lambda r: r["patch_id"])
    return saved


def dir_size_bytes(path: Path) -> int:
    return sum(p.stat().st_size for p in path.rglob("*") if p.is_file())


def register_in_postgres(
    docker_container: str,
    code: str,
    version: int,
    name: str,
    description: str,
    storage_rel: str,
    patch_size: int,
    target_gsd_m: float,
    patch_count: int,
    split_counts: dict[str, int],
    class_stats: dict[str, int],
    total_size_bytes: int,
    manifest_sha256: str,
) -> None:
    label_classes_sql = json.dumps(LABEL_CLASSES, ensure_ascii=False).replace("'", "''")
    split_counts_sql = json.dumps(split_counts, ensure_ascii=False).replace("'", "''")
    class_stats_sql = json.dumps(class_stats, ensure_ascii=False).replace("'", "''")
    band_names_sql = json.dumps(["R", "G", "B"])
    name_sql = name.replace("'", "''")
    desc_sql = description.replace("'", "''")

    sql = f"""
INSERT INTO cc_sample_sets (
    code, version, name, description,
    source_project_id, source_project_code, source_project_name,
    task_type, channel_mode, band_count, band_names,
    patch_size, overlap, target_gsd_m, label_classes,
    storage_path, manifest_sha256,
    patch_count, split_counts, class_stats, total_size_bytes,
    status, progress_pct, is_public, created_by
) VALUES (
    '{code}', {version}, '{name_sql}', '{desc_sql}',
    NULL, 'openrs-loveda-farmland', 'LoveDA 中国农村亚米级耕地地块开源集',
    'segmentation', 'rgb_8bit', 3, '{band_names_sql}'::jsonb,
    {patch_size}, 64, {target_gsd_m}, '{label_classes_sql}'::jsonb,
    '{storage_rel}', '{manifest_sha256}',
    {patch_count}, '{split_counts_sql}'::jsonb, '{class_stats_sql}'::jsonb, {total_size_bytes},
    'READY', 100.0, TRUE, 'admin'
)
ON CONFLICT (code, version) DO UPDATE SET
    name = EXCLUDED.name,
    description = EXCLUDED.description,
    target_gsd_m = EXCLUDED.target_gsd_m,
    label_classes = EXCLUDED.label_classes,
    storage_path = EXCLUDED.storage_path,
    manifest_sha256 = EXCLUDED.manifest_sha256,
    patch_count = EXCLUDED.patch_count,
    split_counts = EXCLUDED.split_counts,
    class_stats = EXCLUDED.class_stats,
    total_size_bytes = EXCLUDED.total_size_bytes,
    status = 'READY',
    progress_pct = 100.0,
    is_public = TRUE,
    updated_at = NOW();
"""
    proc = subprocess.run(
        ["docker", "exec", "-i", docker_container, "psql", "-U", "cangling", "-d", "cangling_catalog_test"],
        input=sql,
        text=True,
        capture_output=True,
        check=True,
    )
    print("[loveda] Postgres registration:", proc.stdout.strip(), flush=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--shared-dir", default="/zjs/satway/dev/cangling-catalog/test/runtime-data/ai-shared")
    ap.add_argument("--code", default="openrs-loveda-farmland")
    ap.add_argument("--version", type=int, default=1)
    ap.add_argument("--train-count", type=int, default=160)
    ap.add_argument("--val-count", type=int, default=40)
    ap.add_argument("--patch-size", type=int, default=512)
    ap.add_argument("--workers", type=int, default=12)
    ap.add_argument("--pg-container", default="cangling-catalog-test-postgis-1")
    args = ap.parse_args()

    storage_rel = f"sample-sets/{args.code}_v{args.version}"
    out_root = Path(args.shared_dir) / storage_rel
    out_root.mkdir(parents=True, exist_ok=True)

    train_ids, val_ids = list_loveda_candidates()
    print(f"[loveda] Found {len(train_ids)} train candidates, {len(val_ids)} val candidates on HuggingFace", flush=True)

    train_patches = collect_split("train", "train", train_ids, args.train_count, out_root, args.patch_size, args.workers)
    val_patches = collect_split("val", "val", val_ids, args.val_count, out_root, args.patch_size, args.workers)
    all_patches = train_patches + val_patches
    if not all_patches:
        print("[loveda] ERROR: no tiles downloaded", file=sys.stderr)
        return 1

    total_parcels = sum(int(p.get("foreground_features_in_window", 1)) for p in all_patches)
    split_counts = {
        "train": len(train_patches),
        "val": len(val_patches),
        "test": 0,
        "total": len(all_patches),
    }
    class_stats = {"dry_farmland": total_parcels}

    manifest = {
        "code": args.code,
        "version": args.version,
        "task_type": "segmentation",
        "channel_mode": "rgb_8bit",
        "band_count": 3,
        "band_names": ["R", "G", "B"],
        "patch_size": args.patch_size,
        "overlap": 64,
        "target_gsd_m": 0.60,
        "ignore_index": 255,
        "image_ext": "png",
        "label_classes": LABEL_CLASSES,
        "train_index_to_class_id": [0, 12],
        "split_counts": split_counts,
        "class_stats": class_stats,
        "generated_at": dt.datetime.now(dt.timezone.utc).isoformat(),
        "patches": all_patches,
    }
    manifest_path = out_root / "sample_set_manifest.json"
    manifest_bytes = json.dumps(manifest, ensure_ascii=False, indent=2).encode("utf-8")
    manifest_path.write_bytes(manifest_bytes)
    manifest_sha = hashlib.sha256(manifest_bytes).hexdigest()
    total_bytes = dir_size_bytes(out_root)

    register_in_postgres(
        docker_container=args.pg_container,
        code=args.code,
        version=args.version,
        name="LoveDA 中国农田 0.6m 耕地地块分割样本集",
        description=(
            "基于武汉大学 LoveDA 中国农村亚米级遥感影像筛选高占比耕地切片，"
            "由 1024×1024 (0.3m) 重采样至 512×512 (0.60m) 以 1:1 贴合 GF-7 (0.65m) 尺度，"
            "附带自动提取的地块边界监督掩膜，可直接用于 SegFormer / UNet++ / UPerNet 耕地分割预训练与解译。"
        ),
        storage_rel=storage_rel,
        patch_size=args.patch_size,
        target_gsd_m=0.60,
        patch_count=len(all_patches),
        split_counts=split_counts,
        class_stats=class_stats,
        total_size_bytes=total_bytes,
        manifest_sha256=manifest_sha,
    )
    print(
        f"[loveda] DONE! {args.code} v{args.version}: {len(train_patches)} train + {len(val_patches)} val = "
        f"{len(all_patches)} patches ({total_bytes / 1024 / 1024:.1f} MB) -> {out_root}",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
