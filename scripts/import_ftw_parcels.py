#!/usr/bin/env python3
"""Download gold-standard Fields of The World (FTW) semantic_3class parcel boundary tiles
from Source Cooperative (https://data.source.coop/kerner-lab/fields-of-the-world/),
assemble into a standard cangling-catalog dual-head segmentation Sample Set
(images/ + masks/ + true cadastral boundaries/ + sample_set_manifest.json),
and register into cc_sample_sets.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import datetime as dt
import hashlib
import json
import subprocess
import sys
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

import cv2
import numpy as np
import rasterio

S3_BASE = "https://data.source.coop/kerner-lab"
S3_LIST_URL = f"{S3_BASE}/fields-of-the-world/"
NS = {"s3": "http://s3.amazonaws.com/doc/2006-03-01/"}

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


def _http_get(url: str, timeout: int = 25) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": "cangling-catalog-ftw-importer/1.0"})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.read()


def list_country_mask_keys(country: str, max_keys: int = 220) -> list[str]:
    url = f"{S3_LIST_URL}?prefix={country}/label_masks/semantic_3class/&max-keys={max_keys}"
    xml_bytes = _http_get(url, timeout=20)
    root = ET.fromstring(xml_bytes)
    keys = [
        k.text
        for k in root.findall(".//s3:Contents/s3:Key", NS)
        if k.text and k.text.endswith(".tif")
    ]
    return keys


def inspect_ftw_mask(mask_key: str) -> dict[str, Any] | None:
    try:
        raw = _http_get(f"{S3_BASE}/{mask_key}", timeout=20)
        with rasterio.MemoryFile(raw) as mf, mf.open() as ds:
            m = ds.read(1)
            b = ds.bounds
            bbox = [float(b.left), float(b.bottom), float(b.right), float(b.top)]
    except Exception:
        return None
    if m.ndim != 2 or m.size == 0:
        return None
    interior_ratio = float((m == 1).sum()) / float(m.size)
    boundary_ratio = float((m == 2).sum()) / float(m.size)
    # Filter specifically for rich multi-parcel tiles with crisp cadastral boundaries
    if interior_ratio < 0.18 or interior_ratio > 0.88 or boundary_ratio < 0.025:
        return None
    return {
        "mask_key": mask_key,
        "mask": m,
        "bbox": bbox,
        "interior_ratio": interior_ratio,
        "boundary_ratio": boundary_ratio,
    }


def _stretch_rgbn_to_rgb_u8(img_chw: np.ndarray) -> np.ndarray:
    """Convert 4-band uint16 (R,G,B,NIR) Sentinel-2 FTW tile to crisp 2%-98% stretched RGB uint8."""
    # FTW s2_images bands are [Red, Green, Blue, NIR]
    rgb = img_chw[:3].astype(np.float32)
    out = np.zeros((3, rgb.shape[1], rgb.shape[2]), dtype=np.uint8)
    for ch in range(3):
        band = rgb[ch]
        pos = band[band > 0]
        if pos.size >= 32:
            lo = float(np.percentile(pos, 2.0))
            hi = float(np.percentile(pos, 98.0))
            span = max(hi - lo, 200.0)
            norm = np.clip((band - lo) / span, 0.0, 1.0)
        else:
            norm = np.clip(band / 3000.0, 0.0, 1.0)
        out[ch] = np.round(norm * 255.0).astype(np.uint8)
    # Return BGR for cv2.imwrite
    return np.transpose(out[::-1], (1, 2, 0))


def download_and_save_ftw_tile(
    item: dict[str, Any],
    country: str,
    out_split: str,
    out_root: Path,
    patch_size: int,
) -> dict[str, Any] | None:
    mask_key = item["mask_key"]
    img_key = mask_key.replace("/label_masks/semantic_3class/", "/s2_images/window_a/")
    try:
        raw = _http_get(f"{S3_BASE}/{img_key}", timeout=25)
        with rasterio.MemoryFile(raw) as mf, mf.open() as ds:
            img_chw = ds.read()
    except Exception:
        return None
    if img_chw.ndim != 3 or img_chw.shape[0] < 3:
        return None

    bgr_u8 = _stretch_rgbn_to_rgb_u8(img_chw)
    img_resized = cv2.resize(bgr_u8, (patch_size, patch_size), interpolation=cv2.INTER_CUBIC)
    m_resized = cv2.resize(item["mask"], (patch_size, patch_size), interpolation=cv2.INTER_NEAREST)

    # Semantic mask: 1 = parcel interior (leaving cadastral boundary class 2 as 0 gap so adjacent parcels stay separated!)
    sem_mask = (m_resized == 1).astype(np.uint8)
    # True cadastral boundary supervision mask for dual-head models (SAM2-UNet LoRA & UNet++ ConvNeXt Dual)
    bnd_mask = (m_resized == 2).astype(np.uint8)

    num_labels, _ = cv2.connectedComponents(sem_mask, connectivity=4)
    parcel_cnt = max(1, int(num_labels) - 1)

    stem = Path(mask_key).stem
    patch_id = f"ftw_{country}_{stem}"
    img_path = out_root / "images" / out_split / f"{patch_id}.png"
    mask_path = out_root / "masks" / out_split / f"{patch_id}.png"
    bnd_path = out_root / "boundaries" / out_split / f"{patch_id}.png"
    img_path.parent.mkdir(parents=True, exist_ok=True)
    mask_path.parent.mkdir(parents=True, exist_ok=True)
    bnd_path.parent.mkdir(parents=True, exist_ok=True)

    cv2.imwrite(str(img_path), img_resized)
    cv2.imwrite(str(mask_path), sem_mask)
    cv2.imwrite(str(bnd_path), bnd_mask)

    return {
        "patch_id": patch_id,
        "split": out_split,
        "image": f"images/{out_split}/{patch_id}.png",
        "mask": f"masks/{out_split}/{patch_id}.png",
        "boundary_mask": f"boundaries/{out_split}/{patch_id}.png",
        "bbox_epsg4326": item["bbox"],
        "gsd_m": 3.0,
        "foreground_features_in_window": parcel_cnt,
        "source_dataset": f"FTW-{country}",
        "boundary_ratio": round(item["boundary_ratio"], 3),
    }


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
    NULL, 'openrs-ftw-parcels', 'Fields of The World (FTW) 独立地块边界基准集',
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
    print("[ftw] Postgres registration:", proc.stdout.strip(), flush=True)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--shared-dir", default="/zjs/satway/dev/cangling-catalog/test/runtime-data/ai-shared")
    ap.add_argument("--code", default="openrs-ftw-parcels")
    ap.add_argument("--version", type=int, default=1)
    ap.add_argument("--countries", default="netherlands,denmark,france,austria")
    ap.add_argument("--per-country", type=int, default=60)
    ap.add_argument("--patch-size", type=int, default=512)
    ap.add_argument("--workers", type=int, default=16)
    ap.add_argument("--pg-container", default="cangling-catalog-test-postgis-1")
    args = ap.parse_args()

    storage_rel = f"sample-sets/{args.code}_v{args.version}"
    out_root = Path(args.shared_dir) / storage_rel
    out_root.mkdir(parents=True, exist_ok=True)

    countries = [c.strip() for c in args.countries.split(",") if c.strip()]
    train_patches: list[dict[str, Any]] = []
    val_patches: list[dict[str, Any]] = []

    for country in countries:
        keys = list_country_mask_keys(country, max_keys=args.per_country * 4)
        print(f"[ftw] {country}: found {len(keys)} candidate semantic_3class masks", flush=True)
        matched: list[dict[str, Any]] = []
        with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
            idx = 0
            while len(matched) < args.per_country and idx < len(keys):
                chunk = keys[idx : idx + args.workers * 2]
                idx += args.workers * 2
                for res in pool.map(inspect_ftw_mask, chunk):
                    if res is not None and len(matched) < args.per_country:
                        matched.append(res)
        print(f"[ftw] {country}: matched {len(matched)} high-boundary parcel tiles, downloading images...", flush=True)
        n_val = max(1, len(matched) // 5)
        with concurrent.futures.ThreadPoolExecutor(max_workers=args.workers) as pool:
            futs = []
            for i, item in enumerate(matched):
                split = "val" if i < n_val else "train"
                futs.append(
                    (split, pool.submit(download_and_save_ftw_tile, item, country, split, out_root, args.patch_size))
                )
            c_ok = 0
            for split, f in futs:
                rec = f.result()
                if rec is not None:
                    c_ok += 1
                    if split == "val":
                        val_patches.append(rec)
                    else:
                        train_patches.append(rec)
        print(f"[ftw] {country}: saved {c_ok} tiles (total train={len(train_patches)}, val={len(val_patches)})", flush=True)

    train_patches.sort(key=lambda r: r["patch_id"])
    val_patches.sort(key=lambda r: r["patch_id"])
    all_patches = train_patches + val_patches
    if not all_patches:
        print("[ftw] ERROR: no tiles downloaded", file=sys.stderr)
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
        "target_gsd_m": 3.0,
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
        name="FTW 高标准独立耕地地块边界样本集（多国平原）",
        description=(
            "源自国际 Fields of The World (FTW) 官方地籍级 semantic_3class 独立地块基准，"
            "精选荷兰/丹麦/法国/奥地利规整平原农田切片，原生保留真实田埂边界间隙（masks 仅含独立地块内部，"
            "boundaries 为真实地籍田埂边界），专用于 SAM2.1-UNet LoRA 与 UNet++ 防粘连双头模型训练。"
        ),
        storage_rel=storage_rel,
        patch_size=args.patch_size,
        target_gsd_m=3.0,
        patch_count=len(all_patches),
        split_counts=split_counts,
        class_stats=class_stats,
        total_size_bytes=total_bytes,
        manifest_sha256=manifest_sha,
    )
    print(
        f"[ftw] DONE! {args.code} v{args.version}: {len(train_patches)} train + {len(val_patches)} val = "
        f"{len(all_patches)} patches ({total_parcels} distinct parcels, {total_bytes / 1024 / 1024:.1f} MB) -> {out_root}",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
