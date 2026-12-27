#!/usr/bin/env python3
"""
cangling-catalog 开源遥感 AI 模型端到端实测脚本
=================================================
通过 cangling-catalog 标准 HTTP 接口拉取切片 / S3 预签名 Range 流式窗口，在本机 GPU 上运行三类代表性开源遥感预训练模型：
  1. obb      — Ultralytics YOLO11m-OBB (DOTA-v1.0 预训练，15 类遥感旋转框目标检测)
  2. sam2     — Meta SAM 2.1 Base (sam2.1_b.pt，亚米级卫片零样本地块/大棚/建筑全要素分割)
  3. farmland — Microsoft Fields of The World (FTW v3.1 CC-BY，4 波段 R+G+B+NIR 16-bit 耕地与田埂边界提取)

可选传入 `--write-back`，将解译生成的无损 PNG 掩膜与 WGS84 (EPSG:4326) GeoJSON 矢量自动回写挂载至编目中心 (`POST /api/v1/items/{id}/derived-assets`)。
"""

from __future__ import annotations

import argparse
import base64
import io
import json
import math
import os
import time
from pathlib import Path
from typing import Any

import cv2
import numpy as np
import rasterio
import rasterio.features
import rasterio.warp
import requests
import segmentation_models_pytorch as smp
import torch
from PIL import Image, ImageDraw
from rasterio.windows import Window
from shapely.geometry import Polygon, mapping, shape

SCRIPT_DIR = Path(__file__).resolve().parent
WEIGHTS_DIR = SCRIPT_DIR / "weights"
OUTPUTS_DIR = SCRIPT_DIR / "outputs"

FTW_CKPT_NAME = "prue_efnetb3_ccby_checkpoint.ckpt"
FTW_CKPT_URL = (
    "https://github.com/fieldsoftheworld/ftw-baselines/releases/download/v3.1/"
    "prue_efnetb3_ccby_checkpoint.ckpt"
)


class CatalogClient:
    def __init__(
        self,
        base_url: str,
        token: str | None = None,
        admin_password: str | None = None,
    ) -> None:
        self.base_url = base_url.rstrip("/")
        self.session = requests.Session()
        if admin_password:
            lr = self.session.post(
                f"{self.base_url}/api/v1/auth/login",
                json={"username": "admin", "password": admin_password},
                timeout=10,
            )
            lr.raise_for_status()
        elif token:
            self.session.headers["Authorization"] = f"Bearer {token}"

    def get_dataset_detail(self, code_or_id: str) -> dict[str, Any]:
        r = self.session.get(
            f"{self.base_url}/api/v1/model/datasets/{code_or_id}", timeout=15
        )
        r.raise_for_status()
        return r.json()

    def register_dataset_inference_asset(
        self,
        code_or_id: str,
        asset_key: str,
        title: str,
        data_format: str,
        model_name: str,
        source_item_id: str | None = None,
        geojson_obj: dict[str, Any] | None = None,
        raw_bytes: bytes | None = None,
        file_name: str | None = None,
        bbox: list[float] | None = None,
        extra_metadata: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        payload: dict[str, Any] = {
            "asset_category": "INFERENCE",
            "asset_key": asset_key,
            "title": title,
            "data_format": data_format,
            "model_name": model_name,
            "source_item_id": source_item_id,
            "bbox": bbox,
            "file_name": file_name,
            "extra_metadata": extra_metadata or {},
        }
        if geojson_obj is not None:
            payload["geojson"] = geojson_obj
        elif raw_bytes is not None:
            payload["data_base64"] = base64.b64encode(raw_bytes).decode("ascii")
        r = self.session.post(
            f"{self.base_url}/api/v1/model/datasets/{code_or_id}/assets",
            json=payload,
            timeout=30,
        )
        r.raise_for_status()
        return r.json()

    def search_local_items(self, limit: int = 50) -> list[dict[str, Any]]:
        r = self.session.post(
            f"{self.base_url}/api/v1/items/search",
            json={"availability_status": "LOCAL_ARCHIVE", "limit": limit},
            timeout=15,
        )
        r.raise_for_status()
        data = r.json()
        hits = data if isinstance(data, list) else data.get("hits", [])
        return [h["item"] for h in hits]

    def get_item_detail(self, item_id: str) -> dict[str, Any]:
        r = self.session.get(f"{self.base_url}/api/v1/items/{item_id}", timeout=15)
        r.raise_for_status()
        return r.json()

    def fetch_rgb_patch(
        self,
        item_id: str,
        bbox: list[float],
        width: int = 1024,
        height: int = 1024,
    ) -> Image.Image:
        bbox_str = ",".join(f"{v:.7f}" for v in bbox)
        r = self.session.get(
            f"{self.base_url}/api/v1/model/items/{item_id}/patch",
            params={
                "bbox": bbox_str,
                "crs": "EPSG:4326",
                "width": width,
                "height": height,
                "format": "png",
            },
            timeout=30,
        )
        r.raise_for_status()
        return Image.open(io.BytesIO(r.content)).convert("RGB")

    def presign_asset(self, item_id: str, asset_key: str) -> str:
        r = self.session.get(
            f"{self.base_url}/api/v1/items/{item_id}/assets/{asset_key}/presign",
            params={"expires_secs": 900},
            timeout=15,
        )
        r.raise_for_status()
        return r.json()["url"]

    def register_derived_asset(
        self,
        item_id: str,
        asset_key: str,
        mime_type: str,
        raw_bytes: bytes,
        extra_metadata: dict[str, Any],
    ) -> dict[str, Any]:
        payload = {
            "asset_key": asset_key,
            "asset_role": "labels",
            "mime_type": mime_type,
            "data_base64": base64.b64encode(raw_bytes).decode("ascii"),
            "extra_metadata": extra_metadata,
        }
        r = self.session.post(
            f"{self.base_url}/api/v1/items/{item_id}/derived-assets",
            json=payload,
            timeout=30,
        )
        r.raise_for_status()
        return r.json()


def compute_interior_crop_bbox(
    item: dict[str, Any], target_span_m: float
) -> list[float]:
    """在影像真实有效多边形重心附近裁剪指定地面跨度（米）的窗口，规避倾斜景框四角黑边。"""
    fp = item.get("footprint_geojson")
    bbox = item["bbox"]
    cx = 0.5 * (bbox[0] + bbox[2])
    cy = 0.5 * (bbox[1] + bbox[3])
    if fp:
        try:
            geom = shape(fp)
            pt = geom.representative_point()
            if not geom.centroid.is_empty and geom.contains(geom.centroid):
                pt = geom.centroid
            cx, cy = pt.x, pt.y
        except Exception:
            pass

    meters_per_deg_lat = 111_132.0
    meters_per_deg_lon = max(1e-3, 111_320.0 * math.cos(math.radians(cy)))
    half_lat = 0.5 * target_span_m / meters_per_deg_lat
    half_lon = 0.5 * target_span_m / meters_per_deg_lon

    max_half_lon = 0.42 * (bbox[2] - bbox[0])
    max_half_lat = 0.42 * (bbox[3] - bbox[1])
    half_lon = min(half_lon, max_half_lon)
    half_lat = min(half_lat, max_half_lat)
    return [cx - half_lon, cy - half_lat, cx + half_lon, cy + half_lat]


def pixel_to_lonlat(
    px: float, py: float, bbox: list[float], width: int, height: int
) -> list[float]:
    w, s, e, n = bbox
    lon = w + (px / max(1, width)) * (e - w)
    lat = n - (py / max(1, height)) * (n - s)
    return [round(lon, 7), round(lat, 7)]


def approx_polygon_area_m2(coords_lonlat: list[list[float]]) -> float:
    if len(coords_lonlat) < 3:
        return 0.0
    mean_lat = sum(p[1] for p in coords_lonlat) / len(coords_lonlat)
    kx = 111_320.0 * math.cos(math.radians(mean_lat))
    ky = 111_132.0
    pts_m = [(p[0] * kx, p[1] * ky) for p in coords_lonlat]
    return round(Polygon(pts_m).area, 2)


def ensure_download(url: str, dest: Path) -> Path:
    if dest.is_file() and dest.stat().st_size > 1_000_000:
        return dest
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_suffix(".part")
    print(f"[download] 正在下载开源预训练权重 {dest.name} ...")
    with requests.get(url, stream=True, timeout=120) as r:
        r.raise_for_status()
        with open(tmp, "wb") as f:
            for chunk in r.iter_content(chunk_size=1024 * 512):
                if chunk:
                    f.write(chunk)
    tmp.replace(dest)
    return dest


# ==============================================================================
# 模型 1：YOLO11m-OBB（DOTA-v1.0 遥感 15 类旋转框目标检测）
# ==============================================================================
def run_obb_detection(
    client: CatalogClient,
    item: dict[str, Any],
    device: str,
    write_back: bool,
) -> dict[str, Any]:
    from ultralytics import YOLO

    item_id = item["id"]
    gsd = float(item.get("gsd") or 1.0)
    # 自适应按 1024px 的原生地面跨度采样（高分 0.65m 取 ~750m，10m 港口卫星取整幅或 ~8km）
    span_m = max(650.0, min(9000.0, gsd * 1024.0))
    crop_bbox = compute_interior_crop_bbox(item, span_m)

    print(
        f"\n[1/3 YOLO11m-OBB] 拉取切片 item={item_id} ({item['satellite_id']}, GSD={gsd:.2f}m) bbox={[round(x, 5) for x in crop_bbox]}"
    )
    patch_img = client.fetch_rgb_patch(item_id, crop_bbox, width=1024, height=1024)
    w_px, h_px = patch_img.size

    weight_path = WEIGHTS_DIR / "yolo11m-obb.pt"
    model = YOLO(str(weight_path))

    # GPU 预热 + 正式计时推理
    t0 = time.perf_counter()
    results = model.predict(
        source=patch_img,
        imgsz=1024,
        conf=0.22,
        iou=0.45,
        device=device,
        verbose=False,
    )
    infer_ms = (time.perf_counter() - t0) * 1000.0
    res = results[0]

    features: list[dict[str, Any]] = []
    annot_img = patch_img.copy()
    draw = ImageDraw.Draw(annot_img)
    palette = [
        "#00e5ff",
        "#ffea00",
        "#ff3d71",
        "#00e676",
        "#d500f9",
        "#ff9100",
    ]

    if res.obb is not None and len(res.obb) > 0:
        xyxyxyxy = res.obb.xyxyxyxy.cpu().numpy()  # (N, 4, 2)
        clss = res.obb.cls.cpu().numpy().astype(int)
        confs = res.obb.conf.cpu().numpy()
        for idx, (corners, cls_id, conf) in enumerate(zip(xyxyxyxy, clss, confs)):
            cls_name = res.names.get(int(cls_id), f"class_{cls_id}")
            color = palette[int(cls_id) % len(palette)]
            pts_px = [(float(x), float(y)) for x, y in corners]
            draw.polygon(pts_px, outline=color, width=2)
            draw.text(
                (pts_px[0][0] + 3, max(2.0, pts_px[0][1] - 13)),
                f"{cls_name} {conf:.2f}",
                fill=color,
            )
            ring_lonlat = [
                pixel_to_lonlat(x, y, crop_bbox, w_px, h_px) for x, y in pts_px
            ]
            ring_lonlat.append(ring_lonlat[0])
            features.append(
                {
                    "type": "Feature",
                    "geometry": {"type": "Polygon", "coordinates": [ring_lonlat]},
                    "properties": {
                        "id": idx + 1,
                        "class": cls_name,
                        "confidence": round(float(conf), 4),
                        "area_m2": approx_polygon_area_m2(ring_lonlat),
                        "model": "yolo11m-obb (DOTA-v1.0)",
                    },
                }
            )

    compare = Image.new("RGB", (w_px * 2 + 12, h_px), (22, 24, 28))
    compare.paste(patch_img, (0, 0))
    compare.paste(annot_img, (w_px + 12, 0))

    OUTPUTS_DIR.mkdir(parents=True, exist_ok=True)
    stem = f"obb_{item['satellite_id']}_{item_id[:8]}"
    compare_path = OUTPUTS_DIR / f"{stem}_compare.png"
    geojson_path = OUTPUTS_DIR / f"{stem}_detections.geojson"
    compare.save(compare_path)

    fc = {
        "type": "FeatureCollection",
        "properties": {
            "item_id": item_id,
            "satellite_id": item["satellite_id"],
            "bbox_epsg4326": crop_bbox,
            "model": "yolo11m-obb",
            "inference_ms": round(infer_ms, 2),
            "target_count": len(features),
        },
        "features": features,
    }
    geojson_bytes = json.dumps(fc, ensure_ascii=False, indent=2).encode("utf-8")
    geojson_path.write_bytes(geojson_bytes)

    if write_back and features:
        client.register_derived_asset(
            item_id=item_id,
            asset_key="label_obb_targets",
            mime_type="application/geo+json",
            raw_bytes=geojson_bytes,
            extra_metadata={
                "model": "yolo11m-obb",
                "bbox": crop_bbox,
                "target_count": len(features),
            },
        )

    cls_counts: dict[str, int] = {}
    for f in features:
        c = f["properties"]["class"]
        cls_counts[c] = cls_counts.get(c, 0) + 1

    print(
        f"    -> 推理耗时: {infer_ms:.1f} ms | 检出旋转目标: {len(features)} 个 {cls_counts} | 输出: {compare_path.name}"
    )
    return {
        "task": "obb",
        "item_id": item_id,
        "satellite_id": item["satellite_id"],
        "bbox_epsg4326": crop_bbox,
        "inference_ms": round(infer_ms, 1),
        "detections": len(features),
        "class_breakdown": cls_counts,
        "compare_png": str(compare_path),
        "geojson": str(geojson_path),
    }


# ==============================================================================
# 模型 2：SAM 2.1 Base（亚米级卫片零样本地块/大棚/建筑全要素分割）
# ==============================================================================
def run_sam2_zero_shot_segmentation(
    client: CatalogClient,
    item: dict[str, Any],
    device: str,
    write_back: bool,
) -> dict[str, Any]:
    from ultralytics import SAM

    item_id = item["id"]
    gsd = float(item.get("gsd") or 0.65)
    # 取 512m 亚米级精细视窗（对应 768x768 像素，大棚、农田条块、房屋院落清晰可辨）
    span_m = max(360.0, min(1500.0, gsd * 768.0))
    crop_bbox = compute_interior_crop_bbox(item, span_m)

    print(
        f"\n[2/3 SAM 2.1] 拉取高分切片 item={item_id} ({item['satellite_id']}, GSD={gsd:.2f}m) bbox={[round(x, 5) for x in crop_bbox]}"
    )
    patch_img = client.fetch_rgb_patch(item_id, crop_bbox, width=768, height=768)
    w_px, h_px = patch_img.size

    weight_path = WEIGHTS_DIR / "sam2.1_b.pt"
    model = SAM(str(weight_path))

    # 构造均匀网格提示点（12x12 = 144 个空间锚点），实现可控显存与亚秒级全图地物实例提取
    xs = np.linspace(32, w_px - 32, 12)
    ys = np.linspace(32, h_px - 32, 12)
    grid_pts = [[[float(x), float(y)]] for y in ys for x in xs]
    grid_labels = [[1] for _ in grid_pts]

    t0 = time.perf_counter()
    results = model.predict(
        source=patch_img,
        points=grid_pts,
        labels=grid_labels,
        imgsz=768,
        device=device,
        verbose=False,
    )
    infer_ms = (time.perf_counter() - t0) * 1000.0
    res = results[0]

    base_np = np.array(patch_img, dtype=np.uint8)
    overlay_np = base_np.copy()
    pure_mask_rgba = np.zeros((h_px, w_px, 4), dtype=np.uint8)
    occupied = np.zeros((h_px, w_px), dtype=bool)
    features: list[dict[str, Any]] = []

    rng = np.random.default_rng(42)
    if res.masks is not None and res.masks.data is not None:
        raw_masks = res.masks.data.cpu().numpy()  # (M, H, W)
        # 按面积从小到大排序，优先保留独立大棚/房屋/精细地块，避免背景大块吞并前景
        areas = raw_masks.reshape(raw_masks.shape[0], -1).sum(axis=1)
        order = np.argsort(areas)
        min_px = 120
        max_px = int(w_px * h_px * 0.30)

        for idx in order:
            area_px = float(areas[idx])
            if area_px < min_px or area_px > max_px:
                continue
            m = raw_masks[idx] > 0.5
            if m.shape != (h_px, w_px):
                m = (
                    cv2.resize(
                        m.astype(np.uint8),
                        (w_px, h_px),
                        interpolation=cv2.INTER_NEAREST,
                    )
                    > 0
                )
            overlap_ratio = float(np.logical_and(m, occupied).sum()) / max(
                1.0, float(m.sum())
            )
            if overlap_ratio > 0.45:
                continue
            clean_m = np.logical_and(m, ~occupied)
            if clean_m.sum() < min_px:
                continue
            occupied |= clean_m

            color = rng.integers(55, 245, size=3, dtype=np.uint8)
            overlay_np[clean_m] = (
                0.52 * overlay_np[clean_m] + 0.48 * color
            ).astype(np.uint8)
            contours, _ = cv2.findContours(
                clean_m.astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE
            )
            cv2.drawContours(
                overlay_np,
                contours,
                -1,
                (int(color[0]), int(color[1]), int(color[2])),
                1,
            )
            pure_mask_rgba[clean_m, :3] = color
            pure_mask_rgba[clean_m, 3] = 220

            # 提取最大外环矢量化为 WGS84 多边形
            if contours:
                cnt = max(contours, key=cv2.contourArea)
                eps = max(1.5, 0.008 * cv2.arcLength(cnt, True))
                approx = cv2.approxPolyDP(cnt, eps, True)
                if len(approx) >= 3:
                    ring = [
                        pixel_to_lonlat(float(pt[0][0]), float(pt[0][1]), crop_bbox, w_px, h_px)
                        for pt in approx
                    ]
                    ring.append(ring[0])
                    area_m2 = approx_polygon_area_m2(ring)
                    if area_m2 >= 15.0:
                        features.append(
                            {
                                "type": "Feature",
                                "geometry": {"type": "Polygon", "coordinates": [ring]},
                                "properties": {
                                    "segment_id": len(features) + 1,
                                    "area_m2": area_m2,
                                    "model": "sam2.1_b",
                                },
                            }
                        )

    compare = Image.new("RGB", (w_px * 3 + 24, h_px), (22, 24, 28))
    compare.paste(patch_img, (0, 0))
    compare.paste(Image.fromarray(overlay_np), (w_px + 12, 0))
    mask_bg = Image.new("RGB", (w_px, h_px), (18, 20, 24))
    mask_rgba_img = Image.fromarray(pure_mask_rgba, mode="RGBA")
    mask_bg.paste(mask_rgba_img, (0, 0), mask_rgba_img)
    compare.paste(mask_bg, (w_px * 2 + 24, 0))

    OUTPUTS_DIR.mkdir(parents=True, exist_ok=True)
    stem = f"sam2_{item['satellite_id']}_{item_id[:8]}"
    compare_path = OUTPUTS_DIR / f"{stem}_compare.png"
    mask_png_path = OUTPUTS_DIR / f"{stem}_mask.png"
    geojson_path = OUTPUTS_DIR / f"{stem}_parcels.geojson"

    compare.save(compare_path)
    mask_rgba_img.save(mask_png_path)
    geojson_bytes = json.dumps(
        {
            "type": "FeatureCollection",
            "properties": {
                "item_id": item_id,
                "satellite_id": item["satellite_id"],
                "bbox_epsg4326": crop_bbox,
                "model": "sam2.1_b",
                "inference_ms": round(infer_ms, 2),
                "segment_count": len(features),
            },
            "features": features,
        },
        ensure_ascii=False,
        indent=2,
    ).encode("utf-8")
    geojson_path.write_bytes(geojson_bytes)

    if write_back and features:
        client.register_derived_asset(
            item_id=item_id,
            asset_key="label_sam2_segments",
            mime_type="image/png",
            raw_bytes=mask_png_path.read_bytes(),
            extra_metadata={
                "model": "sam2.1_b",
                "bbox": crop_bbox,
                "segment_count": len(features),
            },
        )

    cov_pct = 100.0 * float(occupied.sum()) / float(w_px * h_px)
    print(
        f"    -> 推理耗时: {infer_ms:.1f} ms | 提取地物斑块: {len(features)} 个 (覆盖率 {cov_pct:.1f}%) | 输出: {compare_path.name}"
    )
    return {
        "task": "sam2",
        "item_id": item_id,
        "satellite_id": item["satellite_id"],
        "bbox_epsg4326": crop_bbox,
        "inference_ms": round(infer_ms, 1),
        "segments": len(features),
        "coverage_pct": round(cov_pct, 1),
        "compare_png": str(compare_path),
        "mask_png": str(mask_png_path),
        "geojson": str(geojson_path),
    }


# ==============================================================================
# 模型 3：FTW (Fields of The World, 4波段 16-bit R+G+B+NIR 耕地与地块边界提取)
# ==============================================================================
def load_ftw_segmentation_model(ckpt_path: Path, device: str) -> tuple[torch.nn.Module, int]:
    ckpt = torch.load(ckpt_path, map_location="cpu", weights_only=False)
    hparams = ckpt.get("hyper_parameters", {})
    arch = str(hparams.get("model", "unet")).lower()
    backbone = str(hparams.get("backbone", "efficientnet-b3"))
    in_channels = int(hparams.get("in_channels", 8))
    num_classes = int(hparams.get("num_classes", 3))

    if "deeplab" in arch:
        net = smp.DeepLabV3Plus(
            encoder_name=backbone,
            encoder_weights=None,
            in_channels=in_channels,
            classes=num_classes,
        )
    else:
        net = smp.Unet(
            encoder_name=backbone,
            encoder_weights=None,
            in_channels=in_channels,
            classes=num_classes,
        )

    raw_sd = ckpt["state_dict"]
    clean_sd = {}
    for k, v in raw_sd.items():
        if k.startswith("model."):
            clean_sd[k[len("model.") :]] = v
        elif not k.startswith("loss"):
            clean_sd[k] = v
    net.load_state_dict(clean_sd, strict=True)
    net.to(device).eval()
    return net, in_channels


def resolve_rgbn_band_indices(ds: rasterio.DatasetReader) -> list[int]:
    """根据 COG 波段描述或 CANGLING_COMMON_NAME 元数据自动识别 [Red, Green, Blue, NIR] 1-based 波段号。"""
    found: dict[str, int] = {}
    for b_idx in range(1, ds.count + 1):
        tags = ds.tags(b_idx)
        cn = str(tags.get("CANGLING_COMMON_NAME", "")).strip().lower()
        desc = str(ds.descriptions[b_idx - 1] or "").strip().lower()
        token = f"{cn} {desc}"
        if "red" in token or "b04" in token or "b3" in token:
            found.setdefault("red", b_idx)
        elif "green" in token or "b03" in token or "b2" in token:
            found.setdefault("green", b_idx)
        elif "blue" in token or "b02" in token or "b1" in token:
            found.setdefault("blue", b_idx)
        elif "nir" in token or "b08" in token or "b4" in token:
            found.setdefault("nir", b_idx)

    if all(k in found for k in ("red", "green", "blue", "nir")):
        return [found["red"], found["green"], found["blue"], found["nir"]]
    # 高分 L1 正射标准顺序为 [Blue(1), Green(2), Red(3), NIR(4)]；哨兵合成为 [Red(1), Green(2), Blue(3), NIR(4)]
    ds_tags = ds.tags()
    sat = str(ds_tags.get("CANGLING_SATELLITE", "")).upper()
    if sat.startswith(("GF", "JL", "ZY")):
        return [3, 2, 1, 4]
    return [1, 2, 3, 4]


def run_ftw_farmland_segmentation(
    client: CatalogClient,
    item: dict[str, Any],
    device: str,
    write_back: bool,
) -> dict[str, Any]:
    item_id = item["id"]
    detail = client.get_item_detail(item_id)
    assets = detail.get("assets", [])
    cog_asset = next(
        (a for a in assets if a["asset_key"] == "analytic_cog"),
        None,
    ) or next(
        (
            a
            for a in assets
            if a["asset_key"] == "visual_cog"
            and (a.get("raster_meta") or {}).get("bands", 0) >= 4
        ),
        None,
    )
    if cog_asset is None:
        raise RuntimeError(f"影像 {item_id} 不含 4 波段多光谱 COG 资产")

    presigned_url = client.presign_asset(item_id, cog_asset["asset_key"])
    ckpt_path = ensure_download(FTW_CKPT_URL, WEIGHTS_DIR / FTW_CKPT_NAME)
    net, expected_in_ch = load_ftw_segmentation_model(ckpt_path, device)

    print(
        f"\n[3/3 FTW 4波段农田提取] 通过预签名 HTTP Range 流式读取 16-bit COG item={item_id} ({item['satellite_id']})"
    )
    with rasterio.open(presigned_url) as ds:
        if ds.count < 4:
            raise RuntimeError(f"analytic_cog 波段数不足 4 ({ds.count})")
        rgbn_indices = resolve_rgbn_band_indices(ds)
        win_size = min(512, ds.width, ds.height)
        col_off = max(0, (ds.width - win_size) // 2)
        row_off = max(0, (ds.height - win_size) // 2)
        win = Window(col_off, row_off, win_size, win_size)
        win_transform = ds.window_transform(win)
        rgbn = ds.read(rgbn_indices, window=win).astype(np.float32)  # (4, H, W)
        src_crs = ds.crs

    # FTW 标准辐射归一化：Sentinel-2 L2A 反射率除以 3000 并截断至 [0, 1]；高分 DN 自适应按 P99 对齐量纲
    p99 = float(np.percentile(rgbn[rgbn > 0], 99)) if np.any(rgbn > 0) else 3000.0
    norm_div = 3000.0 if 1200.0 <= p99 <= 9500.0 else max(255.0, p99 * 1.15)
    x_4ch = np.clip(rgbn / norm_div, 0.0, 1.0)
    if expected_in_ch == 8:
        # 双时相架构输入单期影像时复制 [WinA, WinB] = [x, x]（FTW 官方单期推理兼容方式）
        x_in = np.concatenate([x_4ch, x_4ch], axis=0)
    else:
        x_in = x_4ch

    tensor_in = torch.from_numpy(x_in).unsqueeze(0).to(device)
    if device.startswith("cuda"):
        torch.cuda.synchronize()
    t0 = time.perf_counter()
    with torch.no_grad():
        logits = net(tensor_in)
        probs = torch.softmax(logits, dim=1)[0].cpu().numpy()  # (3, H, W): 0=bg, 1=field, 2=boundary
    if device.startswith("cuda"):
        torch.cuda.synchronize()
    infer_ms = (time.perf_counter() - t0) * 1000.0

    pred_cls = np.argmax(probs, axis=0).astype(np.uint8)
    h_px, w_px = pred_cls.shape

    # 生成真彩色拉伸底图
    rgb = np.stack([rgbn[0], rgbn[1], rgbn[2]], axis=-1)
    valid = rgb[rgb > 0]
    lo = float(np.percentile(valid, 2)) if valid.size else 0.0
    hi = float(np.percentile(valid, 98)) if valid.size else 3000.0
    rgb_u8 = (np.clip((rgb - lo) / max(1.0, hi - lo), 0.0, 1.0) * 255.0).astype(np.uint8)

    overlay = rgb_u8.copy()
    field_mask = pred_cls == 1
    if probs.shape[0] >= 3 and np.any(pred_cls == 2):
        bound_mask = pred_cls == 2
    else:
        # 针对 FTW v3.1 二分类权重 (0=非耕地, 1=耕地)，通过形态学梯度提取斑块外轮廓用于边界高亮
        grad = cv2.morphologyEx(
            field_mask.astype(np.uint8), cv2.MORPH_GRADIENT, np.ones((3, 3), np.uint8)
        )
        bound_mask = grad > 0
    overlay[field_mask] = (
        0.55 * overlay[field_mask] + 0.45 * np.array([46, 204, 113])
    ).astype(np.uint8)
    overlay[bound_mask] = (
        0.25 * overlay[bound_mask] + 0.75 * np.array([255, 214, 10])
    ).astype(np.uint8)

    cls_vis = np.zeros((h_px, w_px, 3), dtype=np.uint8)
    cls_vis[:, :] = [20, 24, 30]
    cls_vis[field_mask] = [46, 204, 113]
    cls_vis[bound_mask] = [255, 214, 10]

    compare = Image.new("RGB", (w_px * 3 + 24, h_px), (22, 24, 28))
    compare.paste(Image.fromarray(rgb_u8), (0, 0))
    compare.paste(Image.fromarray(overlay), (w_px + 12, 0))
    compare.paste(Image.fromarray(cls_vis), (w_px * 2 + 24, 0))

    # 矢量化农田内部斑块并重投影至 WGS84 (EPSG:4326)
    features: list[dict[str, Any]] = []
    for geom_dict, val in rasterio.features.shapes(
        pred_cls, mask=field_mask, transform=win_transform
    ):
        if int(val) != 1:
            continue
        geom_wgs84 = (
            rasterio.warp.transform_geom(src_crs, "EPSG:4326", geom_dict, precision=7)
            if src_crs
            else geom_dict
        )
        poly = shape(geom_wgs84)
        if poly.is_empty:
            continue
        ext_coords = list(poly.exterior.coords) if poly.geom_type == "Polygon" else []
        area_m2 = approx_polygon_area_m2([[c[0], c[1]] for c in ext_coords])
        if area_m2 >= 400.0:
            features.append(
                {
                    "type": "Feature",
                    "geometry": mapping(poly),
                    "properties": {
                        "class": "farmland_parcel",
                        "area_m2": area_m2,
                        "area_mu": round(area_m2 / 666.67, 2),
                        "model": "FTW-v3.1-efnetb3",
                    },
                }
            )

    OUTPUTS_DIR.mkdir(parents=True, exist_ok=True)
    stem = f"ftw_{item['satellite_id']}_{item_id[:8]}"
    compare_path = OUTPUTS_DIR / f"{stem}_compare.png"
    label_png_path = OUTPUTS_DIR / f"{stem}_labels.png"
    geojson_path = OUTPUTS_DIR / f"{stem}_farmland.geojson"

    compare.save(compare_path)
    Image.fromarray(pred_cls, mode="L").save(label_png_path)
    geojson_bytes = json.dumps(
        {
            "type": "FeatureCollection",
            "properties": {
                "item_id": item_id,
                "satellite_id": item["satellite_id"],
                "band_indices_rgbn": rgbn_indices,
                "model": "FTW-v3.1-efnetb3",
                "inference_ms": round(infer_ms, 2),
                "parcel_count": len(features),
            },
            "features": features,
        },
        ensure_ascii=False,
        indent=2,
    ).encode("utf-8")
    geojson_path.write_bytes(geojson_bytes)

    if write_back:
        client.register_derived_asset(
            item_id=item_id,
            asset_key="label_ftw_farmland",
            mime_type="image/png",
            raw_bytes=label_png_path.read_bytes(),
            extra_metadata={
                "model": "FTW-v3.1-efnetb3",
                "classes": {"0": "background", "1": "farmland", "2": "field_boundary"},
                "parcel_count": len(features),
            },
        )

    field_pct = 100.0 * float(field_mask.sum()) / float(h_px * w_px)
    bound_pct = 100.0 * float(bound_mask.sum()) / float(h_px * w_px)
    print(
        f"    -> 推理耗时: {infer_ms:.1f} ms | 农田占比: {field_pct:.1f}% (田埂边界 {bound_pct:.1f}%) | 矢量化地块: {len(features)} 块 | 输出: {compare_path.name}"
    )
    return {
        "task": "farmland",
        "item_id": item_id,
        "satellite_id": item["satellite_id"],
        "band_indices_rgbn": rgbn_indices,
        "inference_ms": round(infer_ms, 1),
        "farmland_pct": round(field_pct, 1),
        "boundary_pct": round(bound_pct, 1),
        "parcels": len(features),
        "compare_png": str(compare_path),
        "label_png": str(label_png_path),
        "geojson": str(geojson_path),
    }


def pick_best_scenes(
    client: CatalogClient, items: list[dict[str, Any]]
) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any]]:
    """自动从本地归档库挑选最匹配三类模型的数据：港口/城市影像、亚米级高分影像、4波段16-bit多光谱哨兵/高分影像。"""
    port_or_hr = next(
        (it for it in items if "LOS-ANGELES-PORT" in it["stac_id"].upper()),
        None,
    )
    submeter_gf = next(
        (
            it
            for it in items
            if it["satellite_id"].startswith("GF7") and float(it["gsd"]) <= 1.0
        ),
        None,
    ) or next((it for it in items if float(it["gsd"]) <= 2.5), items[0])

    if port_or_hr is None:
        port_or_hr = submeter_gf

    # 为 FTW 农田提取优先挑选具有 analytic_cog 资产的真实 Sentinel-2 10m~36m 或 GF1/GF7 四波段农业区影像
    ftw_item = None
    candidates = sorted(
        items,
        key=lambda it: (
            0
            if (
                it["satellite_id"].startswith("S2")
                and ("50SNG" in it["stac_id"] or "50SKD" in it["stac_id"] or "49SGU" in it["stac_id"])
            )
            else (1 if it["satellite_id"].startswith(("GF1", "GF7")) else 2),
            abs(float(it.get("gsd") or 10.0) - 10.0),
        ),
    )
    for cand in candidates:
        det = client.get_item_detail(cand["id"])
        if any(a["asset_key"] == "analytic_cog" for a in det.get("assets", [])):
            ftw_item = cand
            break
    if ftw_item is None:
        ftw_item = submeter_gf

    return port_or_hr, submeter_gf, ftw_item


def main() -> None:
    parser = argparse.ArgumentParser(description="cangling-catalog 开源遥感 AI 模型端到端测试")
    parser.add_argument(
        "--catalog-url",
        default=os.environ.get("CATALOG_URL", "http://127.0.0.1:7605"),
        help="cangling-catalog 服务地址",
    )
    parser.add_argument(
        "--token",
        default=os.environ.get("CATALOG_AUTH_TOKEN", "catalog-test-write-token"),
        help="用于 --write-back 写回衍生资产的 Bearer Token",
    )
    parser.add_argument(
        "--task",
        choices=["all", "obb", "sam2", "farmland"],
        default="all",
        help="选择执行的模型测试任务",
    )
    parser.add_argument("--item-id", default=None, help="指定单景影像 UUID（缺省自动按任务优选）")
    parser.add_argument(
        "--dataset",
        default=None,
        help="指定目标数据集 code 或 UUID：自动选取数据集内优先影像推理，并在 --write-back 时回写至数据集「解译」资产列表",
    )
    parser.add_argument(
        "--admin-password",
        default=os.environ.get("CATALOG_ADMIN_PASSWORD"),
        help="可选管理员密码（用于访问私有数据集并将解译结果回写至 cc_dataset_assets）",
    )
    parser.add_argument(
        "--write-back",
        action="store_true",
        help="将解译掩膜/矢量回写注册至编目中心（指定 --dataset 时写入数据集解译资产，否则写入单景 derived-assets）",
    )
    args = parser.parse_args()

    device = "cuda:0" if torch.cuda.is_available() else "cpu"
    gpu_name = torch.cuda.get_device_name(0) if torch.cuda.is_available() else "CPU"
    print(f"=== ImageBot 编目中心 AI 遥感解译实测 | 计算设备: {device} ({gpu_name}) ===")

    client = CatalogClient(
        args.catalog_url,
        token=args.token,
        admin_password=args.admin_password if args.dataset else None,
    )
    item_write_back = args.write_back and not args.dataset

    if args.item_id:
        it = client.get_item_detail(args.item_id)["item"]
        obb_item = sam_item = ftw_item = it
    elif args.dataset:
        ds_det = client.get_dataset_detail(args.dataset)
        ds_scenes = [s for s in ds_det.get("scenes", []) if s.get("has_local_cog")]
        if not ds_scenes:
            raise SystemExit(f"数据集 {args.dataset} 中暂无已归档本地高清 COG 原图。")
        primary_id = ds_scenes[0]["id"]
        it = client.get_item_detail(primary_id)["item"]
        obb_item = sam_item = ftw_item = it
        print(
            f"=== 已绑定数据集 [{ds_det['dataset']['name']}] ({ds_det['dataset']['code']}) -> 选取首景 {it['stac_id']} ==="
        )
    else:
        items = client.search_local_items(limit=60)
        if not items:
            raise SystemExit("当前编目库暂无 LOCAL_ARCHIVE 本地原图，请先入库至少一景影像。")
        obb_item, sam_item, ftw_item = pick_best_scenes(client, items)

    summary = []
    if args.task in ("all", "obb"):
        res = run_obb_detection(client, obb_item, device, item_write_back)
        if args.dataset and args.write_back:
            gj_obj = json.loads(Path(res["geojson"]).read_text(encoding="utf-8"))
            saved = client.register_dataset_inference_asset(
                code_or_id=args.dataset,
                asset_key=f"yolo11_obb_{res['item_id'][:8]}",
                title=f"旋转框目标检测 ({res['detections']} 目标)",
                data_format="VECTOR",
                model_name="YOLO11m-OBB",
                source_item_id=res["item_id"],
                geojson_obj=gj_obj,
                bbox=res.get("bbox_epsg4326"),
                extra_metadata={"inference_ms": res["inference_ms"], "classes": res["class_breakdown"]},
            )
            res["dataset_asset_id"] = saved["asset_id"]
        summary.append(res)

    if args.task in ("all", "sam2"):
        res = run_sam2_zero_shot_segmentation(client, sam_item, device, item_write_back)
        if args.dataset and args.write_back:
            gj_obj = json.loads(Path(res["geojson"]).read_text(encoding="utf-8"))
            saved_vec = client.register_dataset_inference_asset(
                code_or_id=args.dataset,
                asset_key=f"sam2_parcels_{res['item_id'][:8]}",
                title=f"全要素地块分割图斑 ({res['segments']} 斑块)",
                data_format="VECTOR",
                model_name="SAM-2.1-Base",
                source_item_id=res["item_id"],
                geojson_obj=gj_obj,
                bbox=res.get("bbox_epsg4326"),
                extra_metadata={"inference_ms": res["inference_ms"], "coverage_pct": res["coverage_pct"]},
            )
            saved_mask = client.register_dataset_inference_asset(
                code_or_id=args.dataset,
                asset_key=f"sam2_mask_{res['item_id'][:8]}",
                title="全要素分割彩色无损掩膜",
                data_format="RASTER_MASK",
                model_name="SAM-2.1-Base",
                source_item_id=res["item_id"],
                raw_bytes=Path(res["mask_png"]).read_bytes(),
                file_name="sam2_mask.png",
                bbox=res.get("bbox_epsg4326"),
                extra_metadata={"inference_ms": res["inference_ms"]},
            )
            res["dataset_vector_asset_id"] = saved_vec["asset_id"]
            res["dataset_mask_asset_id"] = saved_mask["asset_id"]
        summary.append(res)

    if args.task in ("all", "farmland"):
        res = run_ftw_farmland_segmentation(client, ftw_item, device, item_write_back)
        if args.dataset and args.write_back:
            gj_obj = json.loads(Path(res["geojson"]).read_text(encoding="utf-8"))
            saved = client.register_dataset_inference_asset(
                code_or_id=args.dataset,
                asset_key=f"ftw_farmland_{res['item_id'][:8]}",
                title=f"耕地与田埂提取 ({res['parcels']} 地块)",
                data_format="VECTOR",
                model_name="FTW-v3.1",
                source_item_id=res["item_id"],
                geojson_obj=gj_obj,
                extra_metadata={"inference_ms": res["inference_ms"], "farmland_pct": res["farmland_pct"]},
            )
            res["dataset_asset_id"] = saved["asset_id"]
        summary.append(res)

    report_path = OUTPUTS_DIR / "benchmark_summary.json"
    report_path.write_text(
        json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(f"\n=== 全部测试完成，结果与可视化对比图已输出至: {OUTPUTS_DIR} ===")
    print(json.dumps(summary, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
