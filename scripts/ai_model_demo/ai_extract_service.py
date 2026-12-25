#!/usr/bin/env python3
"""
Decoupled GPU AI Responsibility-Cell Extraction Microservice for cangling-catalog
=================================================================================
Listens on 127.0.0.1:7609 (configured via CATALOG_AI_EXTRACT_URL in cangling-catalog).
Keeps pretrained remote sensing models warm on GPU (CUDA if available, else CPU):
  - SAM 2.1 Base (`weights/sam2.1_b.pt`): zero-shot parcel / building / pond segmentation
  - FTW v3.1 (`weights/prue_efnetb3_ccby_checkpoint.ckpt`): 4-band 16-bit farmland extraction
  - YOLO11m-OBB (`weights/yolo11m-obb.pt`): DOTA-v1.0 15-class oriented target detection
  - Bi-temporal Radiometric-Normalized Change Detection (`CVA + NDVI/NDWI + SAM 2.1` refinement)
"""
from __future__ import annotations

import base64
import http.server
import io
import json
import math
import os
import threading
import time
from pathlib import Path
from typing import Any

import cv2
import numpy as np
import rasterio
import rasterio.features
import rasterio.warp
import segmentation_models_pytorch as smp
import torch
from PIL import Image
from rasterio.transform import from_bounds
from shapely.geometry import Polygon, box, mapping, shape
from shapely.ops import unary_union

SCRIPT_DIR = Path(__file__).resolve().parent
WEIGHTS_DIR = SCRIPT_DIR / "weights"

SAM2_WEIGHT = WEIGHTS_DIR / "sam2.1_b.pt"
YOLO_OBB_WEIGHT = WEIGHTS_DIR / "yolo11m-obb.pt"
FTW_WEIGHT = WEIGHTS_DIR / "prue_efnetb3_ccby_checkpoint.ckpt"

DEVICE = "cuda:0" if torch.cuda.is_available() else "cpu"
MODEL_LOCK = threading.Lock()
MODELS: dict[str, Any] = {}

DOTA_CLASS_KEYWORDS: dict[str, list[str]] = {
    "ship": ["船", "舰", "船舶", "ship", "vessel", "boat"],
    "harbor": ["港", "码头", "泊位", "harbor", "port", "dock"],
    "plane": ["飞机", "航空", "客机", "plane", "aircraft"],
    "helicopter": ["直升机", "helicopter"],
    "large-vehicle": ["大型车", "卡车", "货车", "客车", "公交", "truck", "bus", "vehicle", "车"],
    "small-vehicle": ["小型车", "轿车", "汽车", "car", "vehicle", "车"],
    "storage-tank": ["储罐", "油罐", "气罐", "tank"],
    "bridge": ["桥", "桥梁", "bridge"],
    "roundabout": ["环岛", "立交", "roundabout"],
    "baseball-diamond": ["棒球", "体育", "球场", "运动", "stadium", "court"],
    "tennis-court": ["网球", "球场", "体育", "运动", "court"],
    "basketball-court": ["篮球", "球场", "体育", "运动", "court"],
    "soccer-ball-field": ["足球", "体育", "运动", "球场", "soccer", "stadium"],
    "ground-track-field": ["田径", "操场", "体育", "运动", "track", "stadium"],
    "swimming-pool": ["泳池", "游泳", "水池", "pool"],
}


def get_sam2():
    if "sam2" not in MODELS:
        from ultralytics import SAM
        if not SAM2_WEIGHT.exists():
            raise FileNotFoundError(f"SAM2 weight missing: {SAM2_WEIGHT}")
        MODELS["sam2"] = SAM(str(SAM2_WEIGHT))
    return MODELS["sam2"]


def get_yolo_obb():
    if "yolo_obb" not in MODELS:
        from ultralytics import YOLO
        if not YOLO_OBB_WEIGHT.exists():
            raise FileNotFoundError(f"YOLO-OBB weight missing: {YOLO_OBB_WEIGHT}")
        MODELS["yolo_obb"] = YOLO(str(YOLO_OBB_WEIGHT))
    return MODELS["yolo_obb"]


def get_ftw():
    if "ftw" not in MODELS:
        if not FTW_WEIGHT.exists():
            raise FileNotFoundError(f"FTW weight missing: {FTW_WEIGHT}")
        ckpt = torch.load(FTW_WEIGHT, map_location="cpu", weights_only=False)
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
        net.to(DEVICE).eval()
        MODELS["ftw"] = (net, in_channels)
    return MODELS["ftw"]


def decode_rgba_png(b64_str: str) -> np.ndarray:
    raw = base64.b64decode(b64_str)
    img = Image.open(io.BytesIO(raw)).convert("RGBA")
    return np.array(img, dtype=np.uint8)


def pixel_to_lonlat(px: float, py: float, bbox: list[float], w_px: int, h_px: int) -> list[float]:
    w, s, e, n = bbox
    lon = w + (px / max(1.0, float(w_px))) * (e - w)
    lat = n - (py / max(1.0, float(h_px))) * (n - s)
    return [round(lon, 7), round(lat, 7)]


def approx_area_m2(poly: Polygon) -> float:
    if poly.is_empty:
        return 0.0
    coords = list(poly.exterior.coords)
    if len(coords) < 4:
        return 0.0
    mid_lat = sum(c[1] for c in coords[:-1]) / max(1, len(coords) - 1)
    cos_lat = max(0.15, math.cos(math.radians(mid_lat)))
    pts_m = [(c[0] * 111320.0 * cos_lat, c[1] * 110540.0) for c in coords]
    area2 = 0.0
    for i in range(len(pts_m) - 1):
        area2 += pts_m[i][0] * pts_m[i + 1][1] - pts_m[i + 1][0] * pts_m[i][1]
    return abs(area2) * 0.5


def resolve_rgbn_band_indices(ds: rasterio.DatasetReader) -> list[int] | None:
    if ds.count < 4:
        return None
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
    sat = str(ds.tags().get("CANGLING_SATELLITE", "")).upper()
    if sat.startswith(("GF", "JL", "ZY")):
        return [3, 2, 1, 4]
    return [1, 2, 3, 4]


def warp_mosaic_rgbn(cog_paths: list[str], bbox: list[float], out_w: int, out_h: int) -> np.ndarray | None:
    """Warp 4-band [R, G, B, NIR] mosaic over EPSG:4326 bbox (first valid scene on top)."""
    if not cog_paths:
        return None
    dst_transform = from_bounds(bbox[0], bbox[1], bbox[2], bbox[3], out_w, out_h)
    acc = np.zeros((4, out_h, out_w), dtype=np.float32)
    filled = np.zeros((out_h, out_w), dtype=bool)
    any_4band = False
    for p in cog_paths:
        try:
            with rasterio.open(p) as ds:
                idxs = resolve_rgbn_band_indices(ds)
                if not idxs:
                    continue
                any_4band = True
                buf = np.zeros((4, out_h, out_w), dtype=np.float32)
                for ch, b_idx in enumerate(idxs):
                    rasterio.warp.reproject(
                        source=rasterio.band(ds, b_idx),
                        destination=buf[ch],
                        src_transform=ds.transform,
                        src_crs=ds.crs,
                        dst_transform=dst_transform,
                        dst_crs="EPSG:4326",
                        resampling=rasterio.warp.Resampling.bilinear,
                    )
                valid = np.any(buf > 0, axis=0) & (~filled)
                if np.any(valid):
                    acc[:, valid] = buf[:, valid]
                    filled |= valid
                if np.all(filled):
                    break
        except Exception:
            continue
    return acc if any_4band and np.any(filled) else None


def mask_to_clean_polygons(
    binary_mask: np.ndarray,
    bbox: list[float],
    min_area_m2: float,
    simplify_px: float = 1.3,
) -> list[Polygon]:
    h_px, w_px = binary_mask.shape
    transform = from_bounds(bbox[0], bbox[1], bbox[2], bbox[3], w_px, h_px)
    cell_box = box(bbox[0], bbox[1], bbox[2], bbox[3])
    deg_per_px = max((bbox[2] - bbox[0]) / max(1, w_px), (bbox[3] - bbox[1]) / max(1, h_px))
    tol_deg = deg_per_px * simplify_px
    polys: list[Polygon] = []
    u8 = (binary_mask > 0).astype(np.uint8)
    for geom_dict, val in rasterio.features.shapes(u8, mask=u8 > 0, transform=transform):
        if int(val) != 1:
            continue
        g = shape(geom_dict)
        if not g.is_valid:
            g = g.buffer(0)
        g = g.intersection(cell_box)
        if tol_deg > 0:
            g = g.simplify(tol_deg, preserve_topology=True)
        if not g.is_valid:
            g = g.buffer(0)
        sub_polys = [g] if g.geom_type == "Polygon" else (list(g.geoms) if hasattr(g, "geoms") else [])
        for sp in sub_polys:
            if sp.geom_type == "Polygon" and not sp.is_empty and approx_area_m2(sp) >= min_area_m2:
                polys.append(sp)
    return polys


def is_farmland_class(class_id: int, class_name: str) -> bool:
    if 10 <= class_id <= 29:
        return True
    kw = ("耕地", "水田", "旱地", "农田", "大棚", "菜地", "果园", "茶园", "作物", "farmland", "crop", "field", "agri")
    low = class_name.lower()
    return any(k in low for k in kw)


def extract_ftw_farmland(
    cog_paths: list[str],
    bbox: list[float],
    gsd_m: float,
    sensitivity: float,
    active_class_id: int,
) -> tuple[list[dict[str, Any]], str]:
    out_dim = 512
    rgbn = warp_mosaic_rgbn(cog_paths, bbox, out_dim, out_dim)
    if rgbn is None:
        return ([], "ftw_unavailable")
    net, expected_in_ch = get_ftw()
    pos = rgbn[rgbn > 0]
    p99 = float(np.percentile(pos, 99)) if pos.size else 3000.0
    norm_div = 3000.0 if 1200.0 <= p99 <= 9500.0 else max(255.0, p99 * 1.15)
    x_4ch = np.clip(rgbn / norm_div, 0.0, 1.0)
    x_in = np.concatenate([x_4ch, x_4ch], axis=0) if expected_in_ch == 8 else x_4ch
    tensor_in = torch.from_numpy(x_in).unsqueeze(0).to(DEVICE)
    with torch.no_grad():
        logits = net(tensor_in)
        probs = torch.softmax(logits, dim=1)[0].cpu().numpy()
    field_thresh = max(0.28, 0.58 - 0.35 * sensitivity)
    if probs.shape[0] >= 3:
        # Subtract boundary probability to prevent adjacent parcels from fusing
        field_mask = (probs[1] >= field_thresh) & (probs[2] < 0.42)
    else:
        field_mask = probs[1] >= field_thresh
    field_u8 = cv2.morphologyEx(field_mask.astype(np.uint8), cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
    min_area = max(36.0, (gsd_m * gsd_m) * 18.0)
    polys = mask_to_clean_polygons(field_u8, bbox, min_area_m2=min_area, simplify_px=1.2)
    feats = [
        {
            "type": "Feature",
            "geometry": mapping(p),
            "properties": {
                "class_id": active_class_id,
                "ai_extracted": True,
                "model": "FTW-v3.1-efnetb3",
            },
        }
        for p in polys[:180]
    ]
    return (feats, "FTW-v3.1 (4-Band R+G+B+NIR)")


def extract_sam2_instances(
    rgba: np.ndarray,
    bbox: list[float],
    gsd_m: float,
    sensitivity: float,
    active_class_id: int,
) -> tuple[list[dict[str, Any]], str]:
    h_px, w_px = rgba.shape[:2]
    rgb_pil = Image.fromarray(rgba[:, :, :3], mode="RGB")
    valid_alpha = rgba[:, :, 3] > 20
    model = get_sam2()

    grid_n = int(round(9 + 6 * max(0.0, min(1.0, sensitivity))))  # 9x9 .. 15x15
    margin_x = max(16.0, w_px * 0.04)
    margin_y = max(16.0, h_px * 0.04)
    xs = np.linspace(margin_x, w_px - margin_x, grid_n)
    ys = np.linspace(margin_y, h_px - margin_y, grid_n)
    pts = []
    for y in ys:
        for x in xs:
            iy, ix = min(h_px - 1, int(round(y))), min(w_px - 1, int(round(x)))
            if valid_alpha[iy, ix]:
                pts.append([[float(x), float(y)]])
    if not pts:
        return ([], "SAM-2.1-Base")

    results = model.predict(
        source=rgb_pil,
        points=pts,
        labels=[[1] for _ in pts],
        imgsz=min(1024, max(512, max(h_px, w_px))),
        device=DEVICE,
        verbose=False,
    )
    res = results[0]
    occupied = np.zeros((h_px, w_px), dtype=bool)
    cell_box = box(bbox[0], bbox[1], bbox[2], bbox[3])
    deg_per_px = max((bbox[2] - bbox[0]) / max(1, w_px), (bbox[3] - bbox[1]) / max(1, h_px))
    min_px = max(48, int(round(120 * (1.15 - 0.5 * sensitivity))))
    max_px = int(w_px * h_px * 0.36)
    min_area_m2 = max(12.0, (gsd_m * gsd_m) * float(min_px) * 0.45)

    accepted_polys: list[Polygon] = []
    if res.masks is not None and res.masks.data is not None:
        raw_masks = res.masks.data.cpu().numpy()
        areas = raw_masks.reshape(raw_masks.shape[0], -1).sum(axis=1)
        for idx in np.argsort(areas):
            m = raw_masks[idx] > 0.5
            if m.shape != (h_px, w_px):
                m = cv2.resize(m.astype(np.uint8), (w_px, h_px), interpolation=cv2.INTER_NEAREST) > 0
            m = m & valid_alpha
            area_px = int(m.sum())
            if area_px < min_px or area_px > max_px:
                continue
            ov_ratio = float(np.logical_and(m, occupied).sum()) / max(1.0, float(area_px))
            if ov_ratio > 0.42:
                continue
            clean_m = np.logical_and(m, ~occupied)
            if int(clean_m.sum()) < min_px:
                continue
            polys = mask_to_clean_polygons(clean_m, bbox, min_area_m2=min_area_m2, simplify_px=1.35)
            if not polys:
                continue
            best_p = max(polys, key=approx_area_m2)
            if accepted_polys:
                diff_g = best_p.difference(unary_union(accepted_polys)).intersection(cell_box)
                if diff_g.is_empty:
                    continue
                if diff_g.geom_type == "MultiPolygon":
                    best_p = max(diff_g.geoms, key=approx_area_m2)
                elif diff_g.geom_type == "Polygon":
                    best_p = diff_g
                else:
                    continue
                if approx_area_m2(best_p) < min_area_m2:
                    continue
            occupied |= clean_m
            accepted_polys.append(best_p)
            if len(accepted_polys) >= 140:
                break

    feats = [
        {
            "type": "Feature",
            "geometry": mapping(p),
            "properties": {
                "class_id": active_class_id,
                "ai_extracted": True,
                "model": "SAM-2.1-Base",
            },
        }
        for p in accepted_polys
    ]
    return (feats, "SAM-2.1-Base")


def match_dota_to_project_class(dota_name: str, label_classes: list[dict[str, Any]], fallback_id: int) -> int:
    kws = DOTA_CLASS_KEYWORDS.get(dota_name.lower(), [dota_name.lower()])
    for cls in label_classes:
        cid = int(cls.get("id", 0))
        if cid <= 0:
            continue
        blob = f"{cls.get('name', '')} {cls.get('key', '')}".lower()
        if any(k in blob for k in kws):
            return cid
    return fallback_id


def extract_obb_detections(
    rgba: np.ndarray,
    bbox: list[float],
    gsd_m: float,
    sensitivity: float,
    active_class_id: int,
    label_classes: list[dict[str, Any]],
    model_pref: str,
) -> tuple[list[dict[str, Any]], str]:
    h_px, w_px = rgba.shape[:2]
    rgb_pil = Image.fromarray(rgba[:, :, :3], mode="RGB")
    conf_th = max(0.16, 0.52 - 0.34 * sensitivity)
    yolo = get_yolo_obb()
    results = yolo.predict(
        source=rgb_pil,
        imgsz=min(1024, max(640, max(h_px, w_px))),
        conf=conf_th,
        iou=0.45,
        device=DEVICE,
        verbose=False,
    )
    res = results[0]
    names = res.names or {}
    feats: list[dict[str, Any]] = []
    if res.obb is not None and len(res.obb) > 0:
        polys_px = res.obb.xyxyxyxy.cpu().numpy()  # (N, 4, 2)
        xywhr = res.obb.xywhr.cpu().numpy()        # (N, 5)
        confs = res.obb.conf.cpu().numpy()
        clss = res.obb.cls.cpu().numpy().astype(int)
        for i in range(min(len(polys_px), 200)):
            ring = [pixel_to_lonlat(float(pt[0]), float(pt[1]), bbox, w_px, h_px) for pt in polys_px[i]]
            ring.append(ring[0])
            poly = Polygon(ring)
            if not poly.is_valid or poly.is_empty:
                continue
            dota_cls = str(names.get(int(clss[i]), "target"))
            cid = match_dota_to_project_class(dota_cls, label_classes, active_class_id)
            cx_ll = pixel_to_lonlat(float(xywhr[i][0]), float(xywhr[i][1]), bbox, w_px, h_px)
            feats.append(
                {
                    "type": "Feature",
                    "geometry": mapping(poly),
                    "properties": {
                        "class_id": cid,
                        "ai_extracted": True,
                        "model": "YOLO11m-OBB",
                        "dota_class": dota_cls,
                        "confidence": round(float(confs[i]), 3),
                        "obb": {
                            "cx": cx_ll[0],
                            "cy": cx_ll[1],
                            "angle_deg": round(math.degrees(float(xywhr[i][4])), 2),
                        },
                    },
                }
            )
    if feats or model_pref == "yolo_obb":
        return (feats, "YOLO11m-OBB")

    # Zero-shot SAM 2.1 -> minAreaRect fallback for custom non-DOTA objects (e.g. greenhouses, buildings)
    sam_feats, _ = extract_sam2_instances(rgba, bbox, gsd_m, sensitivity, active_class_id)
    obb_feats: list[dict[str, Any]] = []
    for sf in sam_feats:
        g = shape(sf["geometry"])
        mrr = g.minimum_rotated_rectangle
        if mrr.geom_type == "Polygon" and not mrr.is_empty:
            c = mrr.centroid
            obb_feats.append(
                {
                    "type": "Feature",
                    "geometry": mapping(mrr),
                    "properties": {
                        "class_id": active_class_id,
                        "ai_extracted": True,
                        "model": "SAM-2.1-OBB",
                        "obb": {"cx": round(c.x, 7), "cy": round(c.y, 7), "angle_deg": 0.0},
                    },
                }
            )
    return (obb_feats, "SAM-2.1-OBB")


def extract_bitemporal_change(
    rgba_t1: np.ndarray,
    rgba_t2: np.ndarray,
    cog_t1: list[str],
    cog_t2: list[str],
    bbox: list[float],
    gsd_m: float,
    sensitivity: float,
    active_class_id: int,
    use_sam2_refine: bool = True,
) -> tuple[list[dict[str, Any]], str]:
    h_px, w_px = rgba_t2.shape[:2]
    if rgba_t1.shape[:2] != (h_px, w_px):
        rgba_t1 = cv2.resize(rgba_t1, (w_px, h_px), interpolation=cv2.INTER_LINEAR)

    valid = (rgba_t1[:, :, 3] > 24) & (rgba_t2[:, :, 3] > 24)
    # Erode valid mask slightly to avoid swath boundary artifacts
    valid_u8 = cv2.erode(valid.astype(np.uint8), np.ones((5, 5), np.uint8)) > 0
    if int(valid_u8.sum()) < 64:
        return ([], "BiTemporal-CVA")

    # 1. Multi-spectral 4-band [R, G, B, NIR] CVA + dNDVI + dNDWI when both 4-band COGs exist
    rgbn1 = warp_mosaic_rgbn(cog_t1, bbox, w_px, h_px)
    rgbn2 = warp_mosaic_rgbn(cog_t2, bbox, w_px, h_px)
    used_multispectral = False

    if rgbn1 is not None and rgbn2 is not None:
        v4 = valid_u8 & np.any(rgbn1 > 0, axis=0) & np.any(rgbn2 > 0, axis=0)
        if int(v4.sum()) >= 64:
            used_multispectral = True
            valid_u8 = v4
            norm1 = np.zeros_like(rgbn1, dtype=np.float32)
            for c in range(4):
                b1 = rgbn1[c][v4]
                b2 = rgbn2[c][v4]
                med1, iqr1 = float(np.median(b1)), max(1.0, float(np.percentile(b1, 85) - np.percentile(b1, 15)))
                med2, iqr2 = float(np.median(b2)), max(1.0, float(np.percentile(b2, 85) - np.percentile(b2, 15)))
                norm1[c] = (rgbn1[c] - med1) * (iqr2 / iqr1) + med2
            scale = max(255.0, float(np.percentile(rgbn2[:, v4], 98)))
            s1 = cv2.GaussianBlur(np.transpose(norm1 / scale, (1, 2, 0)), (5, 5), 1.1)
            s2 = cv2.GaussianBlur(np.transpose(rgbn2 / scale, (1, 2, 0)), (5, 5), 1.1)
            cva = np.linalg.norm(s2 - s1, axis=2)

            eps = 1e-4
            ndvi1 = (s1[:, :, 3] - s1[:, :, 0]) / (s1[:, :, 3] + s1[:, :, 0] + eps)
            ndvi2 = (s2[:, :, 3] - s2[:, :, 0]) / (s2[:, :, 3] + s2[:, :, 0] + eps)
            ndwi1 = (s1[:, :, 1] - s1[:, :, 3]) / (s1[:, :, 1] + s1[:, :, 3] + eps)
            ndwi2 = (s2[:, :, 1] - s2[:, :, 3]) / (s2[:, :, 1] + s2[:, :, 3] + eps)
            score = cva + 0.55 * np.abs(ndvi2 - ndvi1) + 0.45 * np.abs(ndwi2 - ndwi1)

    if not used_multispectral:
        # Perceptual CIE-Lab radiometric median/IQR normalization on RGB
        lab1 = cv2.cvtColor(rgba_t1[:, :, :3], cv2.COLOR_RGB2LAB).astype(np.float32)
        lab2 = cv2.cvtColor(rgba_t2[:, :, :3], cv2.COLOR_RGB2LAB).astype(np.float32)
        for c in range(3):
            b1 = lab1[:, :, c][valid_u8]
            b2 = lab2[:, :, c][valid_u8]
            med1, iqr1 = float(np.median(b1)), max(1.0, float(np.percentile(b1, 85) - np.percentile(b1, 15)))
            med2, iqr2 = float(np.median(b2)), max(1.0, float(np.percentile(b2, 85) - np.percentile(b2, 15)))
            lab1[:, :, c] = (lab1[:, :, c] - med1) * (iqr2 / iqr1) + med2
        lab1 = cv2.GaussianBlur(lab1, (5, 5), 1.1)
        lab2 = cv2.GaussianBlur(lab2, (5, 5), 1.1)
        score = np.linalg.norm(lab2 - lab1, axis=2) / 100.0

    vals = score[valid_u8]
    med = float(np.median(vals))
    mad = max(1e-4, float(np.median(np.abs(vals - med))) * 1.4826)
    # k ranges from ~3.8 (strict, sensitivity=0.1) down to ~1.85 (sensitive, sensitivity=0.9)
    k_sigma = max(1.75, 4.05 - 2.45 * max(0.0, min(1.0, sensitivity)))
    abs_floor = 0.09 if used_multispectral else 0.11
    thresh = max(med + k_sigma * mad, abs_floor * (1.25 - 0.5 * sensitivity))

    chg = (score >= thresh) & valid_u8
    chg_u8 = chg.astype(np.uint8)
    chg_u8 = cv2.morphologyEx(chg_u8, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
    chg_u8 = cv2.morphologyEx(chg_u8, cv2.MORPH_CLOSE, np.ones((5, 5), np.uint8))

    min_px = max(18, int(round(36 * (1.15 - 0.45 * sensitivity))))
    num_lbl, labels, stats, centroids = cv2.connectedComponentsWithStats(chg_u8, connectivity=8)
    filtered_u8 = np.zeros_like(chg_u8)
    prompt_pts: list[list[list[float]]] = []
    comp_masks: list[np.ndarray] = []
    for lbl in range(1, num_lbl):
        area_px = int(stats[lbl, cv2.CC_STAT_AREA])
        if area_px < min_px or area_px > int(w_px * h_px * 0.40):
            continue
        cm = labels == lbl
        filtered_u8[cm] = 1
        cx, cy = float(centroids[lbl][0]), float(centroids[lbl][1])
        prompt_pts.append([[cx, cy]])
        comp_masks.append(cm)

    engine_label = "BiTemporal-4Band-CVA" if used_multispectral else "BiTemporal-Lab-CVA"
    if use_sam2_refine and prompt_pts and SAM2_WEIGHT.exists() and len(prompt_pts) <= 64:
        try:
            sam = get_sam2()
            res = sam.predict(
                source=Image.fromarray(rgba_t2[:, :, :3], mode="RGB"),
                points=prompt_pts,
                labels=[[1] for _ in prompt_pts],
                imgsz=min(1024, max(512, max(h_px, w_px))),
                device=DEVICE,
                verbose=False,
            )[0]
            if res.masks is not None and res.masks.data is not None:
                refined = np.zeros_like(filtered_u8)
                sam_masks = res.masks.data.cpu().numpy()
                snapped_any = False
                for idx, cm in enumerate(comp_masks):
                    if idx < sam_masks.shape[0]:
                        sm = sam_masks[idx] > 0.5
                        if sm.shape != (h_px, w_px):
                            sm = cv2.resize(sm.astype(np.uint8), (w_px, h_px), interpolation=cv2.INTER_NEAREST) > 0
                        sm = sm & valid_u8
                        inter = float(np.logical_and(cm, sm).sum())
                        union = float(np.logical_or(cm, sm).sum())
                        if union > 0 and (inter / union) >= 0.28 and int(sm.sum()) <= int(cm.sum()) * 3:
                            refined[sm] = 1
                            snapped_any = True
                            continue
                    refined[cm] = 1
                if snapped_any:
                    filtered_u8 = refined
                    engine_label += "+SAM2.1"
        except Exception:
            pass

    min_area_m2 = max(16.0, (gsd_m * gsd_m) * float(min_px) * 0.6)
    polys = mask_to_clean_polygons(filtered_u8, bbox, min_area_m2=min_area_m2, simplify_px=1.15)
    feats = [
        {
            "type": "Feature",
            "geometry": mapping(p),
            "properties": {
                "class_id": active_class_id,
                "ai_extracted": True,
                "model": engine_label,
            },
        }
        for p in polys[:160]
    ]
    return (feats, engine_label)


def classify_scene_cell(
    rgba: np.ndarray,
    cog_paths: list[str],
    bbox: list[float],
    label_classes: list[dict[str, Any]],
    fallback_id: int,
) -> tuple[list[int], str]:
    rgbn = warp_mosaic_rgbn(cog_paths, bbox, 256, 256)
    if rgbn is not None:
        valid = np.any(rgbn > 0, axis=0)
        if np.any(valid):
            r, g, b, n = rgbn[0][valid], rgbn[1][valid], rgbn[2][valid], rgbn[3][valid]
            ndvi = float(np.mean((n - r) / (n + r + 1e-4)))
            ndwi = float(np.mean((g - n) / (g + n + 1e-4)))
            if ndwi > 0.12:
                kws = ["水", "河", "湖", "海", "塘", "water", "river", "lake"]
            elif ndvi > 0.32:
                kws = ["耕地", "林", "草", "植被", "农", "crop", "forest", "veg"]
            else:
                kws = ["建筑", "居民", "城", "工", "路", "urban", "build", "road"]
            for cls in label_classes:
                cid = int(cls.get("id", 0))
                blob = f"{cls.get('name', '')} {cls.get('key', '')}".lower()
                if cid > 0 and any(k in blob for k in kws):
                    return ([cid], "MultiSpectral-SceneCls")
    return ([fallback_id], "MultiSpectral-SceneCls")


class AiExtractHandler(http.server.BaseHTTPRequestHandler):
    server_version = "CanglingAiExtract/1.0"

    def send_json(self, code: int, obj: dict[str, Any]) -> None:
        raw = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self) -> None:
        if self.path == "/health":
            self.send_json(
                200,
                {
                    "status": "ok",
                    "service": "cangling-ai-extract",
                    "device": DEVICE,
                    "gpu_name": torch.cuda.get_device_name(0) if torch.cuda.is_available() else None,
                    "models_available": {
                        "sam2": SAM2_WEIGHT.exists(),
                        "ftw": FTW_WEIGHT.exists(),
                        "yolo_obb": YOLO_OBB_WEIGHT.exists(),
                    },
                },
            )
            return
        self.send_json(404, {"error": "not found"})

    def do_POST(self) -> None:
        if self.path != "/v1/extract":
            self.send_json(404, {"error": "not found"})
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            body = json.loads(self.rfile.read(length).decode("utf-8"))
        except Exception as exc:
            self.send_json(400, {"error": f"invalid JSON: {exc}"})
            return

        t0 = time.perf_counter()
        try:
            task_type = str(body.get("task_type") or "segmentation").lower()
            model_pref = str(body.get("model") or "auto").lower()
            bbox = [float(x) for x in body["bbox"]]
            gsd_m = float(body.get("gsd_m") or 0.65)
            sensitivity = float(body.get("sensitivity") if body.get("sensitivity") is not None else 0.5)
            active_cid = int(body.get("active_class_id") or 1)
            active_cname = str(body.get("active_class_name") or "")
            label_classes = body.get("label_classes") or []
            cog_t1 = [str(p) for p in (body.get("t1_cog_paths") or [])]
            cog_t2 = [str(p) for p in (body.get("t2_cog_paths") or [])]
            rgba_t1 = decode_rgba_png(body["image_t1_png_b64"])

            with MODEL_LOCK:
                if task_type == "classification":
                    cls_ids, model_used = classify_scene_cell(
                        rgba_t1, cog_t1, bbox, label_classes, active_cid
                    )
                    elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 1)
                    self.send_json(
                        200,
                        {
                            "ok": True,
                            "engine": f"gpu_sidecar ({DEVICE})",
                            "model_used": model_used,
                            "inference_ms": elapsed_ms,
                            "class_ids": cls_ids,
                            "features": [],
                        },
                    )
                    return

                if task_type == "change_detection":
                    b64_t2 = body.get("image_t2_png_b64")
                    if not b64_t2:
                        self.send_json(400, {"error": "image_t2_png_b64 required for change_detection"})
                        return
                    rgba_t2 = decode_rgba_png(b64_t2)
                    feats, model_used = extract_bitemporal_change(
                        rgba_t1,
                        rgba_t2,
                        cog_t1,
                        cog_t2,
                        bbox,
                        gsd_m,
                        sensitivity,
                        active_cid,
                        use_sam2_refine=(model_pref != "spectral"),
                    )
                elif task_type == "detection":
                    feats, model_used = extract_obb_detections(
                        rgba_t1,
                        bbox,
                        gsd_m,
                        sensitivity,
                        active_cid,
                        label_classes,
                        model_pref,
                    )
                else:
                    # segmentation
                    feats = []
                    model_used = "SAM-2.1-Base"
                    try_ftw = model_pref == "ftw" or (
                        model_pref == "auto"
                        and FTW_WEIGHT.exists()
                        and bool(cog_t1)
                        and (gsd_m >= 2.0 or is_farmland_class(active_cid, active_cname))
                    )
                    if try_ftw:
                        feats, model_used = extract_ftw_farmland(
                            cog_t1, bbox, gsd_m, sensitivity, active_cid
                        )
                    if not feats and model_pref != "ftw":
                        feats, model_used = extract_sam2_instances(
                            rgba_t1, bbox, gsd_m, sensitivity, active_cid
                        )

            elapsed_ms = round((time.perf_counter() - t0) * 1000.0, 1)
            self.send_json(
                200,
                {
                    "ok": True,
                    "engine": f"gpu_sidecar ({DEVICE})",
                    "model_used": model_used,
                    "inference_ms": elapsed_ms,
                    "features": feats,
                },
            )
        except Exception as exc:
            self.send_json(500, {"error": f"{type(exc).__name__}: {exc}"})


def main() -> None:
    host = os.environ.get("AI_EXTRACT_HOST", "127.0.0.1")
    port = int(os.environ.get("AI_EXTRACT_PORT", "7609"))
    httpd = http.server.ThreadingHTTPServer((host, port), AiExtractHandler)
    print(f"[cangling-ai-extract] listening on http://{host}:{port} (device={DEVICE})", flush=True)
    httpd.serve_forever()


if __name__ == "__main__":
    main()
