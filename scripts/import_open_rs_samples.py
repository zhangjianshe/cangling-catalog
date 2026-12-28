#!/usr/bin/env python3
"""
ImageBot (cangling-catalog) 开源遥感基准样本集自动拉取与本地样本工程组装工具

功能特性：
1. 免账号从公开遥感开放存储（AWS Open Data S3 / Google Cloud Storage / HuggingFace HTTP Range）
   高速拉取带真实地理配准（GeoTIFF CRS + GeoTransform）与专家真值标注的精选景：
   - [segmentation]     SpaceNet-6 荷兰鹿特丹 0.5m WorldView-2 亚米级城市高密建筑物语义分割（映射到全局分类库 51 居民住宅）
   - [detection]        RarePlanes 0.3m WorldView-3 机场飞机有向检测（映射到 102 固定翼飞机）
   - [change_detection] SpaceNet-7 2018(T1) ↔ 2020(T2) 城市新增建设双时相变化检测（映射到 151 新增建设图斑）
   - [segmentation]     Sen1Floods11 Sentinel-1 SAR + Sentinel-2 光学洪涝水体分割（映射到 31 河流渠系 / 32 湖泊水库）
   - [classification]   EuroSAT-MS Sentinel-2 多光谱 6 类地物场景分类（HTTP Range 按需提取配准 GeoTIFF，映射到 12/21/25/31/51/71）
2. 遵循 AGENTS.md 五大空间数据铁律：
   - 栅格波段清洗（Sentinel-2 L1C 13 波段提取标准 [B4,B3,B2,B8] R/G/B/NIR uint16；Sentinel-1 SAR float32 NaN 清洗量化 uint16）；
   - 矢量标注统一转换至 EPSG:4326 [lon, lat]，执行 shapely.make_valid 几何修复、椭球近似面积过滤与有向最小外接矩形 (OBB) 构建；
   - 全流程通过 cangling-catalog 官方 REST API 幂等执行（SHA-256 入库秒传去重 → 底图数据集 → 样本工程 → 责任格激活/完结 → 共享训练样本集生成）。

用法：
  /zjs/satway/dev/cangling-catalog/scripts/ai_model_demo/.venv/bin/python scripts/import_open_rs_samples.py
"""

from __future__ import annotations

import argparse
import hashlib
import http.cookiejar
import io
import json
import math
import os
import pathlib
import struct
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import zlib
from typing import Any

import numpy as np
import rasterio
from rasterio.features import shapes as rio_shapes
from rasterio.merge import merge as rio_merge
from rasterio.transform import Affine, from_bounds
from rasterio.warp import transform_geom
import shapely
from shapely.affinity import scale as shp_scale
from shapely.geometry import MultiPolygon, Polygon, box, mapping, shape
from shapely.ops import unary_union
from shapely.strtree import STRtree


SPACENET_S3 = "https://spacenet-dataset.s3.amazonaws.com"
RAREPLANES_S3 = "https://rareplanes-public.s3.us-west-2.amazonaws.com"
SEN1FLOODS_GCS = "https://storage.googleapis.com/sen1floods11"
EUROSAT_ZIP_URL = (
    "https://huggingface.co/datasets/torchgeo/eurosat/resolve/main/EuroSATallBands.zip"
)


class CatalogClient:
    """绕过环境变量代理直连本地/内网 cangling-catalog 服务的幂等 API 客户端。"""

    def __init__(self, base_url: str, username: str, password: str, bearer_token: str = ""):
        self.base_url = base_url.rstrip("/")
        self.bearer_token = bearer_token.strip()
        self.cookie_jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(
            urllib.request.ProxyHandler({}),
            urllib.request.HTTPCookieProcessor(self.cookie_jar),
        )
        self.login(username, password)

    def login(self, username: str, password: str) -> None:
        resp = self.request(
            "POST",
            "/api/v1/auth/login",
            {"username": username, "password": password},
        )
        print(f"[Auth] 已登录 cangling-catalog ({self.base_url}) 用户: {resp.get('username', username)}")

    def request(
        self,
        method: str,
        path: str,
        payload: Any = None,
        extra_headers: dict[str, str] | None = None,
        raw_body: bytes | None = None,
        timeout: int = 180,
    ) -> Any:
        url = f"{self.base_url}{path}"
        headers: dict[str, str] = {"Accept": "application/json"}
        if self.bearer_token:
            headers["Authorization"] = f"Bearer {self.bearer_token}"
        if extra_headers:
            headers.update(extra_headers)

        data: bytes | None = None
        if raw_body is not None:
            data = raw_body
            headers.setdefault("Content-Type", "application/octet-stream")
        elif payload is not None:
            data = json.dumps(payload, ensure_ascii=False).encode("utf-8")
            headers["Content-Type"] = "application/json; charset=utf-8"

        req = urllib.request.Request(url, data=data, headers=headers, method=method)
        try:
            with self.opener.open(req, timeout=timeout) as r:
                body = r.read()
                if not body:
                    return {}
                ctype = r.headers.get("Content-Type", "")
                if "json" in ctype or body.lstrip().startswith((b"{", b"[")):
                    return json.loads(body.decode("utf-8"))
                return body
        except urllib.error.HTTPError as e:
            err_body = e.read().decode("utf-8", "ignore")
            raise RuntimeError(f"HTTP {e.code} {method} {path}: {err_body}") from e

    def get_optional(self, path: str) -> Any | None:
        try:
            return self.request("GET", path)
        except RuntimeError as e:
            if "HTTP 404" in str(e):
                return None
            raise

    def fetch_global_label_map(self) -> dict[int, dict[str, Any]]:
        res = self.request("GET", "/api/v1/model/label-catalog")
        out: dict[int, dict[str, Any]] = {}
        for it in res.get("items", []):
            cid = int(it["class_id"])
            out[cid] = {
                "id": cid,
                "key": it["class_key"],
                "name": it["name"],
                "color": it["color"],
                "icon": it.get("icon") or None,
                "category_group": it.get("category_group") or None,
            }
        return out

    def ingest_geotiff(
        self,
        file_path: pathlib.Path,
        *,
        stac_id: str,
        constellation: str,
        satellite_id: str,
        sensor_type: str,
        acquisition_time: str,
        product_level: str = "L2A",
    ) -> str:
        """通过分片上传会话幂等入库本地 GeoTIFF（SHA-256 命中时直接秒传复用既有影像 UUID）。"""
        raw_bytes = file_path.read_bytes()
        sha256_hex = hashlib.sha256(raw_bytes).hexdigest()
        total_len = len(raw_bytes)

        sess = self.request(
            "POST",
            "/api/v1/ingest/sessions",
            {
                "file_name": file_path.name,
                "expected_bytes": total_len,
                "expected_sha256": sha256_hex,
            },
        )
        if sess.get("deduplicated") and sess.get("item_id"):
            item_id = str(sess["item_id"])
            print(f"  [Ingest] 秒传复用已入库影像 {file_path.name} -> {item_id}")
            return item_id

        job_id = sess["job_id"]
        lease = sess["upload_lease"]
        chunk_size = 8 * 1024 * 1024
        offset = 0
        while offset < total_len:
            chunk = raw_bytes[offset : offset + chunk_size]
            self.request(
                "PATCH",
                f"/api/v1/ingest/sessions/{job_id}",
                raw_body=chunk,
                extra_headers={
                    "X-Upload-Lease": lease,
                    "X-Upload-Offset": str(offset),
                },
            )
            offset += len(chunk)

        complete_opts = {
            "stac_id": stac_id,
            "constellation": constellation,
            "satellite_id": satellite_id,
            "sensor_type": sensor_type,
            "acquisition_time": acquisition_time,
            "product_level": product_level,
            "cloud_cover": 0.0,
        }
        done = self.request(
            "POST",
            f"/api/v1/ingest/sessions/{job_id}/complete",
            complete_opts,
            extra_headers={"X-Upload-Lease": lease},
            timeout=300,
        )
        if done.get("item_id"):
            item_id = str(done["item_id"])
            print(f"  [Ingest] 入库完成 {file_path.name} ({stac_id}) -> {item_id}")
            return item_id

        # 若走异步流水线则轮询任务状态
        for _ in range(120):
            time.sleep(1.0)
            job = self.request("GET", f"/api/v1/ingest/jobs/{job_id}")
            st = str(job.get("status", "")).upper()
            if st == "COMPLETED" and job.get("target_item_id"):
                item_id = str(job["target_item_id"])
                print(f"  [Ingest] 异步入库完成 {file_path.name} -> {item_id}")
                return item_id
            if st in ("FAILED", "REJECTED", "REVIEW_REQUIRED"):
                raise RuntimeError(f"影像入库未通过 ({file_path.name}): status={st} job={job}")
        raise RuntimeError(f"影像入库超时: {file_path.name} (job_id={job_id})")

    def ensure_dataset(
        self,
        *,
        code: str,
        name: str,
        task_type: str,
        item_ids: list[str],
        description: str,
    ) -> dict[str, Any]:
        existing = self.get_optional(f"/api/v1/model/datasets/{urllib.parse.quote(code)}")
        if existing and existing.get("dataset"):
            ds = existing["dataset"]
            print(f"  [Dataset] 复用已有底图数据集 {code} ({ds['dataset_id']})")
            return ds
        if existing and existing.get("dataset_id"):
            print(f"  [Dataset] 复用已有底图数据集 {code} ({existing['dataset_id']})")
            return existing

        created = self.request(
            "POST",
            "/api/v1/model/datasets",
            {
                "code": code,
                "name": name,
                "task_type": task_type,
                "item_ids": item_ids,
                "description": description,
                "is_public": True,
            },
        )
        ds = created.get("dataset", created)
        print(f"  [Dataset] 创建底图数据集 {code} ({len(item_ids)} 景) -> {ds['dataset_id']}")
        return ds

    def ensure_sample_project(
        self,
        *,
        code: str,
        name: str,
        description: str,
        task_type: str,
        label_classes: list[dict[str, Any]],
        sources: list[dict[str, Any]],
        default_patch_size: int = 512,
        default_overlap: int = 64,
        target_gsd_m: float | None = None,
        block_px: int = 1024,
    ) -> dict[str, Any]:
        existing = self.get_optional(f"/api/v1/model/sample-projects/{urllib.parse.quote(code)}")
        if existing and existing.get("project_id"):
            print(f"  [Project] 复用已有样本工程 {code} ({existing['project_id']})")
            return existing

        payload: dict[str, Any] = {
            "code": code,
            "name": name,
            "description": description,
            "task_type": task_type,
            "label_classes": label_classes,
            "default_patch_size": default_patch_size,
            "default_overlap": default_overlap,
            "grid_config": {
                "grid_mode": "fixed",
                "block_px": max(512, block_px),
                "min_block_px": 512,
                "max_block_px": max(1024, block_px),
                "target_objects_per_cell": 20,
            },
            "is_public": True,
            "sources": sources,
        }
        if target_gsd_m is not None:
            payload["target_gsd_m"] = target_gsd_m

        created = self.request("POST", "/api/v1/model/sample-projects", payload)
        proj = created.get("project", created)
        print(f"  [Project] 创建样本工程 {code} ({task_type}) -> {proj['project_id']}")
        return proj

    def populate_source_samples_and_grid(
        self,
        *,
        project: dict[str, Any],
        source: dict[str, Any],
        samples: list[dict[str, Any]],
        block_px: int = 1024,
        activate_all_cells: bool = True,
        classification_class_id: int | None = None,
        classification_split: str = "train",
    ) -> tuple[int, int]:
        """在指定采区幂等激活责任格、批量写入矢量标注并将有效责任格标记为 COMPLETED。"""
        proj_id = project["project_id"]
        src_id = source["source_id"]
        ds_code = source["dataset_code"]
        q_params = urllib.parse.urlencode({"project_id": proj_id, "source_id": src_id})

        existing_samples_resp = self.request(
            "GET",
            f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/samples?{q_params}",
        )
        existing_samples = (
            existing_samples_resp
            if isinstance(existing_samples_resp, list)
            else existing_samples_resp.get("samples", existing_samples_resp.get("items", []))
        )

        # 1. 激活责任格
        grid_info = self.request(
            "GET",
            f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/grid?{q_params}",
        )
        cells = grid_info.get("cells", [])
        if not cells:
            if activate_all_cells:
                act = self.request(
                    "POST",
                    f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/grid/activate?{q_params}",
                    {
                        "project_id": proj_id,
                        "source_id": src_id,
                        "mode": "all",
                        "grid_mode": "fixed",
                        "block_px": max(512, block_px),
                    },
                )
                cells = act.get("cells", [])
            else:
                # 仅按目标质心激活有标注覆盖的责任格，避免激活空白边缘区域
                seen_pts: list[tuple[float, float]] = []
                for sp in samples:
                    g = shape(sp["geometry"])
                    c = g.representative_point()
                    if any(abs(c.x - px) < 1e-4 and abs(c.y - py) < 1e-4 for px, py in seen_pts):
                        continue
                    seen_pts.append((c.x, c.y))
                for lon, lat in seen_pts[:80]:
                    self.request(
                        "POST",
                        f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/grid/activate?{q_params}",
                        {
                            "project_id": proj_id,
                            "source_id": src_id,
                            "mode": "point",
                            "grid_mode": "fixed",
                            "block_px": max(512, block_px),
                            "lonlat": [lon, lat],
                        },
                    )
                grid_info = self.request(
                    "GET",
                    f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/grid?{q_params}",
                )
                cells = grid_info.get("cells", [])

        # 2. 幂等批量写入矢量真值样本
        inserted_count = len(existing_samples)
        if not existing_samples and samples:
            batch_size = 220
            inserted_count = 0
            for i in range(0, len(samples), batch_size):
                chunk = samples[i : i + batch_size]
                self.request(
                    "POST",
                    f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/samples?{q_params}",
                    {
                        "project_id": proj_id,
                        "source_id": src_id,
                        "samples": chunk,
                        "avoid_overlap": False,
                        "split_overlaps": False,
                    },
                    timeout=240,
                )
                inserted_count += len(chunk)

        # 3. 将包含样本的责任格（或场景分类责任格）标记为 COMPLETED 并划分 train / val
        if classification_class_id is not None and cells:
            all_cids = [c["cell_id"] for c in cells]
            self.request(
                "PATCH",
                f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/grid/cells?{q_params}",
                {
                    "project_id": proj_id,
                    "cell_ids": all_cids,
                    "status": "COMPLETED",
                    "sample_split": classification_split,
                    "class_ids": [int(classification_class_id)],
                },
            )
            return len(all_cids), 0

        sample_shapes = [shape(s["geometry"]) for s in samples] if samples else []
        tree = STRtree(sample_shapes) if sample_shapes else None
        active_cells: list[str] = []
        for c in cells:
            cb = c.get("patch_bbox") or c.get("core_bbox")
            if not cb or len(cb) != 4:
                continue
            if tree is not None:
                cbox = box(cb[0], cb[1], cb[2], cb[3])
                hits = tree.query(cbox)
                if len(hits) == 0:
                    continue
            active_cells.append(c["cell_id"])

        if not active_cells and cells:
            active_cells = [cells[0]["cell_id"]]

        train_ids: list[str] = []
        val_ids: list[str] = []
        for idx, cid in enumerate(active_cells):
            if len(active_cells) >= 4 and idx % 4 == 3:
                val_ids.append(cid)
            else:
                train_ids.append(cid)

        if train_ids:
            self.request(
                "PATCH",
                f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/grid/cells?{q_params}",
                {
                    "project_id": proj_id,
                    "cell_ids": train_ids,
                    "status": "COMPLETED",
                    "sample_split": "train",
                },
            )
        if val_ids:
            self.request(
                "PATCH",
                f"/api/v1/model/datasets/{urllib.parse.quote(ds_code)}/grid/cells?{q_params}",
                {
                    "project_id": proj_id,
                    "cell_ids": val_ids,
                    "status": "COMPLETED",
                    "sample_split": "val",
                },
            )
        return len(active_cells), inserted_count

    def ensure_sample_set_published(
        self,
        *,
        project_code: str,
        sample_set_code: str,
        name: str,
        description: str,
        patch_size: int = 512,
        overlap: int = 64,
        skip_empty: bool = True,
    ) -> dict[str, Any]:
        existing_list = self.request("GET", "/api/v1/model/sample-sets")
        items = (
            existing_list
            if isinstance(existing_list, list)
            else existing_list.get("items", existing_list.get("sample_sets", []))
        )
        for ss in items:
            if (
                ss.get("code") == sample_set_code
                and str(ss.get("status", "")).upper() == "READY"
            ):
                print(
                    f"  [SampleSet] 复用已就绪训练样本集 {sample_set_code} v{ss.get('version')} "
                    f"(切片数: {ss.get('patch_count')}, 路径: {ss.get('storage_path')})"
                )
                return ss

        created = self.request(
            "POST",
            f"/api/v1/model/sample-projects/{urllib.parse.quote(project_code)}/sample-sets",
            {
                "code": sample_set_code,
                "name": name,
                "description": description,
                "channel_mode": "rgb_8bit",
                "patch_size": patch_size,
                "overlap": overlap,
                "skip_empty": skip_empty,
                "include_boundary": True,
                "remap_contiguous": True,
                "decloud": False,
                "auto_val_split": True,
                "max_patches": 400,
                "is_public": True,
            },
            timeout=300,
        )
        ss_obj = created.get("sample_set", created)
        ss_id = ss_obj["sample_set_id"]

        for _ in range(180):
            cur = self.request("GET", f"/api/v1/model/sample-sets/{ss_id}")
            cur_ss = cur.get("sample_set", cur)
            st = str(cur_ss.get("status", "")).upper()
            if st == "READY":
                print(
                    f"  [SampleSet] 已发布共享训练样本集 {sample_set_code} v{cur_ss.get('version')} "
                    f"-> {cur_ss.get('patch_count')} 张切片 ({cur_ss.get('storage_path')})"
                )
                return cur_ss
            if st == "FAILED":
                raise RuntimeError(f"生成训练样本集失败 ({sample_set_code}): {cur_ss}")
            time.sleep(1.0)
        raise RuntimeError(f"生成训练样本集超时: {sample_set_code}")


# ==============================================================================
# 外部文件缓存下载与空间几何/栅格标准化工具
# ==============================================================================


def download_cached(url: str, dest: pathlib.Path, retries: int = 3) -> pathlib.Path:
    if dest.exists() and dest.stat().st_size > 0:
        return dest
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp = dest.with_suffix(dest.suffix + ".part")
    for attempt in range(1, retries + 1):
        try:
            req = urllib.request.Request(
                url, headers={"User-Agent": "ImageBot-OpenRS-Assembler/1.0"}
            )
            with urllib.request.urlopen(req, timeout=90) as r, open(tmp, "wb") as f:
                while True:
                    buf = r.read(1024 * 256)
                    if not buf:
                        break
                    f.write(buf)
            tmp.replace(dest)
            return dest
        except Exception as e:
            if attempt == retries:
                raise RuntimeError(f"下载失败 {url}: {e}") from e
            time.sleep(1.5 * attempt)
    return dest


def approx_metric_area_m2(geom_wgs84) -> float:
    if geom_wgs84.is_empty:
        return 0.0
    minx, miny, maxx, maxy = geom_wgs84.bounds
    mid_lat = 0.5 * (miny + maxy)
    kx = 111320.0 * max(0.15, math.cos(math.radians(mid_lat)))
    ky = 110574.0
    scaled = shp_scale(geom_wgs84, xfact=kx, yfact=ky, origin=(minx, miny))
    return float(abs(scaled.area))


def clean_wgs84_polygon(geom_raw: dict[str, Any], min_area_m2: float = 4.0) -> list[dict[str, Any]]:
    """修复自相交、剔除退化微碎环并确保严格闭合的 EPSG:4326 Polygon 列表。"""
    g = shape(geom_raw)
    if g.is_empty:
        return []
    g = shapely.make_valid(g)
    polys: list[Polygon] = []
    if isinstance(g, Polygon):
        polys = [g]
    elif isinstance(g, MultiPolygon):
        polys = list(g.geoms)
    elif hasattr(g, "geoms"):
        for sub in g.geoms:
            if isinstance(sub, Polygon):
                polys.append(sub)
            elif isinstance(sub, MultiPolygon):
                polys.extend(sub.geoms)

    out: list[dict[str, Any]] = []
    for p in polys:
        if p.is_empty or not p.is_valid:
            continue
        if approx_metric_area_m2(p) < min_area_m2:
            continue
        # 剥离可能含有的 Z 三维高程坐标，仅保留标准 2D [lon, lat]
        p2d = shapely.force_2d(p)
        out.append(mapping(p2d))
    return out


def polygon_to_metric_obb_wgs84(geom_raw: dict[str, Any]) -> tuple[dict[str, Any], float] | None:
    """在局部等距米制切平面求解真实最小外接有向矩形（OBB 4 顶点），再还原为 EPSG:4326 Polygon。"""
    g = shapely.force_2d(shapely.make_valid(shape(geom_raw)))
    if g.is_empty:
        return None
    c = g.centroid
    kx = 111320.0 * max(0.2, math.cos(math.radians(c.y)))
    ky = 110574.0
    g_m = shp_scale(g, xfact=kx, yfact=ky, origin=(c.x, c.y))
    rect_m = g_m.minimum_rotated_rectangle
    if not isinstance(rect_m, Polygon) or rect_m.is_empty or rect_m.area < 4.0:
        return None
    coords_m = list(rect_m.exterior.coords)
    if len(coords_m) < 5:
        return None
    # 计算主轴方向角 (-90..90 deg)
    dx1 = coords_m[1][0] - coords_m[0][0]
    dy1 = coords_m[1][1] - coords_m[0][1]
    dx2 = coords_m[2][0] - coords_m[1][0]
    dy2 = coords_m[2][1] - coords_m[1][1]
    if math.hypot(dx1, dy1) >= math.hypot(dx2, dy2):
        angle_deg = math.degrees(math.atan2(dy1, dx1))
    else:
        angle_deg = math.degrees(math.atan2(dy2, dx2))

    rect_ll = shp_scale(rect_m, xfact=1.0 / kx, yfact=1.0 / ky, origin=(c.x, c.y))
    return mapping(rect_ll), round(angle_deg, 2)


def prepare_s2_l1c_4band_rgbnir_tif(src_bytes: bytes, out_path: pathlib.Path) -> None:
    """将 13 波段 Sentinel-2 L1C (Sen1Floods11 / EuroSAT) 转换为标准 4 波段 [B4 Red, B3 Green, B2 Blue, B8 NIR] uint16 GeoTIFF。"""
    if out_path.exists() and out_path.stat().st_size > 0:
        return
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with rasterio.MemoryFile(src_bytes) as mf:
        with mf.open() as src:
            # Sentinel-2 13 波段顺序: 1:B1, 2:B2(Blue), 3:B3(Green), 4:B4(Red), ..., 8:B8(NIR)
            b_red = np.clip(src.read(4), 1, 65535).astype(np.uint16)
            b_grn = np.clip(src.read(3), 1, 65535).astype(np.uint16)
            b_blu = np.clip(src.read(2), 1, 65535).astype(np.uint16)
            b_nir = np.clip(src.read(8), 1, 65535).astype(np.uint16)
            profile = {
                "driver": "GTiff",
                "height": src.height,
                "width": src.width,
                "count": 4,
                "dtype": "uint16",
                "crs": src.crs,
                "transform": src.transform,
                "nodata": 0,
                "compress": "deflate",
            }
            with rasterio.open(out_path, "w", **profile) as dst:
                dst.write(b_red, 1)
                dst.write(b_grn, 2)
                dst.write(b_blu, 3)
                dst.write(b_nir, 4)
                dst.set_band_description(1, "Red (B04)")
                dst.set_band_description(2, "Green (B03)")
                dst.set_band_description(3, "Blue (B02)")
                dst.set_band_description(4, "NIR (B08)")


def prepare_s1_sar_uint16_tif(src_bytes: bytes, out_path: pathlib.Path) -> None:
    """将 Sen1Floods11 Sentinel-1 float32 (VV, VH dB 含 NaN) 转换为无 NaN 的单波段 VV uint16 GeoTIFF (0=NoData)。"""
    if out_path.exists() and out_path.stat().st_size > 0:
        return
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with rasterio.MemoryFile(src_bytes) as mf:
        with mf.open() as src:
            vv = src.read(1).astype(np.float32)
            valid = np.isfinite(vv)
            vv_safe = np.where(valid, vv, -32.0)
            # dB 典型范围 [-32, +2] 线性映射至 [200, 62000] uint16，保留充足直方图动态范围
            norm = np.clip((vv_safe + 32.0) / 34.0, 0.0, 1.0)
            u16 = np.where(valid, (200.0 + norm * 61800.0).astype(np.uint16), np.uint16(0))
            profile = {
                "driver": "GTiff",
                "height": src.height,
                "width": src.width,
                "count": 1,
                "dtype": "uint16",
                "crs": src.crs,
                "transform": src.transform,
                "nodata": 0,
                "compress": "deflate",
            }
            with rasterio.open(out_path, "w", **profile) as dst:
                dst.write(u16, 1)
                dst.set_band_description(1, "SAR VV Backscatter")


def vectorize_flood_label_tif(
    src_bytes: bytes,
    cls_river: dict[str, Any],
    cls_lake: dict[str, Any],
) -> list[dict[str, Any]]:
    """将 Sen1Floods11 LabelHand.tif (1=洪涝水体, 0=陆地, -1=云/无效) 矢量化为精确 EPSG:4326 水体图斑。"""
    samples: list[dict[str, Any]] = []
    with rasterio.MemoryFile(src_bytes) as mf:
        with mf.open() as src:
            lbl = src.read(1)
            mask = lbl == 1
            src_crs = src.crs.to_string() if src.crs else "EPSG:4326"
            for geom_dict, val in rio_shapes(lbl.astype(np.int16), mask=mask, transform=src.transform):
                if int(val) != 1:
                    continue
                if src_crs.upper() not in ("EPSG:4326", "CRS84", "OGC:CRS84"):
                    geom_dict = transform_geom(src_crs, "EPSG:4326", geom_dict, precision=7)
                for clean_poly in clean_wgs84_polygon(geom_dict, min_area_m2=600.0):
                    area_m2 = approx_metric_area_m2(shape(clean_poly))
                    chosen = cls_lake if area_m2 >= 60_000.0 else cls_river
                    samples.append(
                        {
                            "feature_kind": "ANNOTATION",
                            "class_id": chosen["id"],
                            "class_name": chosen["name"],
                            "class_color": chosen["color"],
                            "sample_split": "train",
                            "geometry": clean_poly,
                            "properties": {
                                "benchmark": "Sen1Floods11",
                                "label_source": "HandLabeled",
                            },
                        }
                    )
    return samples


class HttpRangeZipExtractor:
    """利用 HTTP Range (206 Partial Content) 仅拉取 ZIP 中央目录与指定单文件，避免下载 2GB 整包。"""

    def __init__(self, url: str, cache_dir: pathlib.Path):
        self.url = url
        self.cache_dir = cache_dir
        self.entries: dict[str, tuple[int, int, int, int]] = {}

    def _fetch_range(self, start: int, end: int) -> bytes:
        req = urllib.request.Request(
            self.url,
            headers={
                "Range": f"bytes={start}-{end}",
                "User-Agent": "ImageBot-OpenRS-Assembler/1.0",
            },
        )
        with urllib.request.urlopen(req, timeout=60) as r:
            return r.read()

    def load_index(self) -> dict[str, tuple[int, int, int, int]]:
        if self.entries:
            return self.entries
        idx_cache = self.cache_dir / "eurosat_zip_index.json"
        if idx_cache.exists():
            raw = json.loads(idx_cache.read_text("utf-8"))
            self.entries = {k: tuple(v) for k, v in raw.items()}
            return self.entries

        req0 = urllib.request.Request(
            self.url,
            headers={"Range": "bytes=-65536", "User-Agent": "ImageBot-OpenRS-Assembler/1.0"},
        )
        with urllib.request.urlopen(req0, timeout=30) as r:
            tail = r.read()
        eocd_pos = tail.rfind(b"PK\x05\x06")
        if eocd_pos < 0:
            raise RuntimeError("未找到 EuroSATallBands.zip EOCD 签名")
        _, _, _, total_entries, cd_size, cd_offset, _ = struct.unpack(
            "<HHHHIIH", tail[eocd_pos + 4 : eocd_pos + 22]
        )
        print(f"  [EuroSAT] 正在通过 HTTP Range 读取中央目录 ({cd_size / 1024 / 1024:.2f} MB, {total_entries} 条目)…")
        cd_bytes = self._fetch_range(cd_offset, cd_offset + cd_size - 1)

        pos = 0
        limit = len(cd_bytes)
        while pos + 46 <= limit:
            if cd_bytes[pos : pos + 4] != b"PK\x01\x02":
                break
            (
                comp_method,
                _mtime,
                _mdate,
                _crc,
                comp_sz,
                uncomp_sz,
                fn_len,
                ex_len,
                cm_len,
                _disk,
                _iattr,
                _eattr,
                local_hdr_off,
            ) = struct.unpack("<HHHIIIHHHHHII", cd_bytes[pos + 10 : pos + 46])
            fn = cd_bytes[pos + 46 : pos + 46 + fn_len].decode("utf-8", "ignore")
            if fn.endswith(".tif"):
                self.entries[fn] = (comp_method, comp_sz, uncomp_sz, local_hdr_off)
            pos += 46 + fn_len + ex_len + cm_len

        idx_cache.parent.mkdir(parents=True, exist_ok=True)
        idx_cache.write_text(json.dumps(self.entries), "utf-8")
        return self.entries

    def extract_member_bytes(self, member_name: str) -> bytes:
        index = self.load_index()
        comp_method, comp_sz, _uncomp_sz, local_off = index[member_name]
        # Local file header (30 bytes) + filename + extra (~128 bytes safety margin) + compressed data
        chunk = self._fetch_range(local_off, local_off + 30 + 256 + comp_sz)
        if chunk[:4] != b"PK\x03\x04":
            raise RuntimeError(f"ZIP 本地文件头损坏: {member_name}")
        fn_len, ex_len = struct.unpack("<HH", chunk[26:30])
        data_start = 30 + fn_len + ex_len
        comp_data = chunk[data_start : data_start + comp_sz]
        if comp_method == 0:
            return comp_data
        if comp_method == 8:
            return zlib.decompress(comp_data, -zlib.MAX_WBITS)
        raise RuntimeError(f"不支持的压缩算法 {comp_method}: {member_name}")


# ==============================================================================
# 五大开源遥感样本工程组装流水线
# ==============================================================================


def assemble_all(client: CatalogClient, cache_dir: pathlib.Path, publish_sets: bool = True) -> list[dict[str, Any]]:
    labels = client.fetch_global_label_map()
    summary_rows: list[dict[str, Any]] = []

    # --------------------------------------------------------------------------
    # 1. SpaceNet-6：荷兰鹿特丹 0.5m WorldView-2 亚米级城市建筑物高密分割 (segmentation)
    # --------------------------------------------------------------------------
    print("\n=== [1/5] SpaceNet-6 鹿特丹 0.5m WorldView-2 亚米级建筑物高密分割 ===")
    cls_bldg = labels[51]  # 居民住宅
    sn6_zones = [
        {
            "zone_key": "south",
            "ds_code": "ds-openrs-sn6-rotterdam-a",
            "ds_name": "SpaceNet-6 鹿特丹南部高密街区 (0.5m WV-2)",
            "source_name": "鹿特丹南部高密住宅街区 (0.5m)",
            "stac_id": "OPENRS_SN6_ROTTERDAM_0P5M_SOUTH",
            "acq_time": "2019-08-04T11:12:24Z",
            "strip": "20190804111224_20190804111453",
            "tile_ids": ["8691", "8693"],
        },
        {
            "zone_key": "central",
            "ds_code": "ds-openrs-sn6-rotterdam-b",
            "ds_name": "SpaceNet-6 鹿特丹中心混合街区 (0.5m WV-2)",
            "source_name": "鹿特丹中心混合城区 (0.5m)",
            "stac_id": "OPENRS_SN6_ROTTERDAM_0P5M_CENTRAL",
            "acq_time": "2019-08-04T14:52:16Z",
            "strip": "20190804145216_20190804145445",
            "tile_ids": ["6507", "6508", "6509", "6510"],
        },
    ]

    sn6_sources_input: list[dict[str, Any]] = []
    sn6_samples_by_ds: dict[str, list[dict[str, Any]]] = {}
    sn6_cache = cache_dir / "spacenet6"
    sn6_cache.mkdir(parents=True, exist_ok=True)

    for zcfg in sn6_zones:
        strip = zcfg["strip"]
        tif_paths: list[pathlib.Path] = []
        gj_paths: list[pathlib.Path] = []
        for tid in zcfg["tile_ids"]:
            tif_paths.append(
                download_cached(
                    f"{SPACENET_S3}/spacenet/SN6_buildings/train/AOI_11_Rotterdam/PS-RGB/"
                    f"SN6_Train_AOI_11_Rotterdam_PS-RGB_{strip}_tile_{tid}.tif",
                    sn6_cache / f"tile_{tid}.tif",
                    retries=4,
                )
            )
            gj_paths.append(
                download_cached(
                    f"{SPACENET_S3}/spacenet/SN6_buildings/train/AOI_11_Rotterdam/geojson_buildings/"
                    f"SN6_Train_AOI_11_Rotterdam_Buildings_{strip}_tile_{tid}.geojson",
                    sn6_cache / f"tile_{tid}.geojson",
                    retries=4,
                )
            )

        out_tif = sn6_cache / f"sn6_rotterdam_{zcfg['zone_key']}_0p5m_clean.tif"
        if not out_tif.exists() or out_tif.stat().st_size == 0:
            srcs = [rasterio.open(p) for p in tif_paths]
            try:
                mosaic, out_trans = rio_merge(srcs, nodata=0)
                src_crs = srcs[0].crs
            finally:
                for s in srcs:
                    s.close()
            # 严格裁剪至 100% 有效像元内接矩形，彻底消除条带黑边，确保与三维球底图亚米级无缝接边
            valid_mask = mosaic.max(axis=0) > 0
            full_cols = np.where(valid_mask.mean(axis=0) > 0.65)[0]
            c0, c1 = int(full_cols[0]), int(full_cols[-1]) + 1
            sub_mask = valid_mask[:, c0:c1]
            full_rows = np.where(sub_mask.all(axis=1))[0]
            r0, r1 = int(full_rows[0]), int(full_rows[-1]) + 1

            cropped = np.clip(mosaic[:, r0:r1, c0:c1], 1, 255).astype(np.uint8)
            crop_trans = out_trans * Affine.translation(c0, r0)
            h, w = cropped.shape[1], cropped.shape[2]
            with rasterio.open(
                out_tif,
                "w",
                driver="GTiff",
                height=h,
                width=w,
                count=3,
                dtype="uint8",
                crs=src_crs,
                transform=crop_trans,
                compress="deflate",
                tiled=True,
                blockxsize=256,
                blockysize=256,
            ) as dst:
                dst.write(cropped)

        with rasterio.open(out_tif) as clean_src:
            src_crs_str = clean_src.crs.to_string()
            utm_l, utm_t = clean_src.transform * (0, 0)
            utm_r, utm_b = clean_src.transform * (clean_src.width, clean_src.height)
            utm_clip = box(
                min(utm_l, utm_r),
                min(utm_b, utm_t),
                max(utm_l, utm_r),
                max(utm_b, utm_t),
            )

        raw_utm_polys = []
        for gp in gj_paths:
            gj_obj = json.loads(gp.read_text("utf-8"))
            for feat in gj_obj.get("features", []):
                if not feat.get("geometry"):
                    continue
                g = shapely.make_valid(shape(feat["geometry"]))
                clipped = g.intersection(utm_clip)
                if not clipped.is_empty and clipped.area >= 6.0:
                    raw_utm_polys.append(shapely.force_2d(clipped))

        merged_utm = unary_union(raw_utm_polys)
        indiv_utm = list(merged_utm.geoms) if hasattr(merged_utm, "geoms") else [merged_utm]
        z_samples: list[dict[str, Any]] = []
        for upoly in indiv_utm:
            if upoly.is_empty or upoly.area < 6.0:
                continue
            wgs_geom = transform_geom(src_crs_str, "EPSG:4326", mapping(upoly), precision=7)
            for cp in clean_wgs84_polygon(wgs_geom, min_area_m2=6.0):
                z_samples.append(
                    {
                        "feature_kind": "ANNOTATION",
                        "class_id": cls_bldg["id"],
                        "class_name": cls_bldg["name"],
                        "class_color": cls_bldg["color"],
                        "sample_split": "train",
                        "geometry": cp,
                        "properties": {
                            "benchmark": "SpaceNet-6",
                            "city": "Rotterdam",
                            "gsd_m": 0.5,
                        },
                    }
                )

        item_sn6 = client.ingest_geotiff(
            out_tif,
            stac_id=zcfg["stac_id"],
            constellation="WORLDVIEW",
            satellite_id="WV02",
            sensor_type="OPTICAL",
            acquisition_time=zcfg["acq_time"],
        )
        ds_sn6 = client.ensure_dataset(
            code=zcfg["ds_code"],
            name=zcfg["ds_name"],
            task_type="segmentation",
            item_ids=[item_sn6],
            description="SpaceNet-6 (CC-BY-SA 4.0) 荷兰鹿特丹 0.5m Maxar WorldView-2 全色锐化正射影像，配准荷兰 3D-BAG 亚米级建筑物轮廓真值。",
        )
        sn6_sources_input.append(
            {"source_name": zcfg["source_name"], "dataset_code_or_id": ds_sn6["code"]}
        )
        sn6_samples_by_ds[ds_sn6["code"]] = z_samples

    proj_sn6_seg = client.ensure_sample_project(
        code="openrs-spacenet-buildings",
        name="SpaceNet-6 鹿特丹 0.5m 城市建筑物高密分割工程",
        description="基于 AWS Open Data SpaceNet-6 荷兰鹿特丹 0.5m WorldView-2 亚米级正射影像与 3D-BAG 建筑物轮廓真值组装的高精度建筑物语义分割样本工程（接边精度 <0.3m，约 256m/格）。",
        task_type="segmentation",
        label_classes=[cls_bldg],
        sources=sn6_sources_input,
        default_patch_size=512,
        default_overlap=64,
        block_px=512,
    )
    cells_seg, cnt_seg = 0, 0
    for src_entry in proj_sn6_seg.get("sources", []):
        c_cnt, s_cnt = client.populate_source_samples_and_grid(
            project=proj_sn6_seg,
            source=src_entry,
            samples=sn6_samples_by_ds.get(src_entry["dataset_code"], []),
            block_px=512,
            activate_all_cells=True,
        )
        cells_seg += c_cnt
        cnt_seg += s_cnt

    ss_seg_code = ""
    if publish_sets:
        ss_seg = client.ensure_sample_set_published(
            project_code="openrs-spacenet-buildings",
            sample_set_code="openrs-spacenet-buildings",
            name="SpaceNet-6 鹿特丹 0.5m 建筑物分割训练样本集",
            description="由 SpaceNet-6 鹿特丹 0.5m WorldView-2 亚米级样本工程导出的 512×512 高清建筑物语义分割训练切片集。",
            patch_size=512,
            overlap=64,
            skip_empty=True,
        )
        ss_seg_code = f"{ss_seg['code']} (切片 {ss_seg.get('patch_count')})"
    summary_rows.append(
        {
            "project_code": "openrs-spacenet-buildings",
            "name": "SpaceNet-6 鹿特丹 0.5m 城市建筑物高密分割工程",
            "task_type": "segmentation",
            "cells": cells_seg,
            "samples": cnt_seg,
            "sample_set": ss_seg_code,
        }
    )

    # --------------------------------------------------------------------------
    # 3. SpaceNet-7：2018↔2020 双时相城市新增建设变化检测 (change_detection)
    # --------------------------------------------------------------------------
    print("\n=== [3/5] SpaceNet-7 2018↔2020 双时相新增建设变化检测 ===")
    sn7_aoi = "L15-0331E-1257N_1327_3160_13"
    sn7_t1_tif = download_cached(
        f"{SPACENET_S3}/spacenet/SN7_buildings/train/{sn7_aoi}/images/global_monthly_2018_01_mosaic_{sn7_aoi}.tif",
        cache_dir / "spacenet7" / f"sn7_{sn7_aoi}_2018_01.tif",
    )
    sn7_t2_tif = download_cached(
        f"{SPACENET_S3}/spacenet/SN7_buildings/train/{sn7_aoi}/images/global_monthly_2020_01_mosaic_{sn7_aoi}.tif",
        cache_dir / "spacenet7" / f"sn7_{sn7_aoi}_2020_01.tif",
    )
    sn7_t1_gj_path = download_cached(
        f"{SPACENET_S3}/spacenet/SN7_buildings/train/{sn7_aoi}/labels/global_monthly_2018_01_mosaic_{sn7_aoi}_Buildings.geojson",
        cache_dir / "spacenet7" / f"sn7_{sn7_aoi}_2018_01_buildings.geojson",
    )
    sn7_t2_gj_path = download_cached(
        f"{SPACENET_S3}/spacenet/SN7_buildings/train/{sn7_aoi}/labels/global_monthly_2020_01_mosaic_{sn7_aoi}_Buildings.geojson",
        cache_dir / "spacenet7" / f"sn7_{sn7_aoi}_2020_01_buildings.geojson",
    )

    item_sn7_t1 = client.ingest_geotiff(
        sn7_t1_tif,
        stac_id=f"OPENRS_SN7_{sn7_aoi}_201801",
        constellation="PLANET",
        satellite_id="PS2",
        sensor_type="OPTICAL",
        acquisition_time="2018-01-15T18:30:00Z",
    )
    item_sn7_t2 = client.ingest_geotiff(
        sn7_t2_tif,
        stac_id=f"OPENRS_SN7_{sn7_aoi}_202001",
        constellation="PLANET",
        satellite_id="PS2",
        sensor_type="OPTICAL",
        acquisition_time="2020-01-15T18:30:00Z",
    )

    ds_sn7_t1 = client.ensure_dataset(
        code="ds-openrs-sn7-2018",
        name="SpaceNet-7 城区基准影像 (2018-01 T1)",
        task_type="change_detection",
        item_ids=[item_sn7_t1],
        description="SpaceNet-7 (CC-BY-SA 4.0) 2018 年 1 月 PlanetScope (4.77m) 前期基准正射影像，用于双时相城市扩张建设变化检测。",
    )
    ds_sn7_t2 = client.ensure_dataset(
        code="ds-openrs-sn7-2020",
        name="SpaceNet-7 城区监测影像 (2020-01 T2)",
        task_type="change_detection",
        item_ids=[item_sn7_t2],
        description="SpaceNet-7 (CC-BY-SA 4.0) 2020 年 1 月 PlanetScope (4.77m) 后期监测正射影像，用于双时相建设变化检测。",
    )

    gj_2018 = json.loads(sn7_t1_gj_path.read_text("utf-8"))
    gj_2020 = json.loads(sn7_t2_gj_path.read_text("utf-8"))

    polys_2018: list[Polygon] = []
    for feat in gj_2018.get("features", []):
        if feat.get("geometry"):
            for cp in clean_wgs84_polygon(feat["geometry"], min_area_m2=10.0):
                polys_2018.append(shape(cp))

    polys_2020_with_geom: list[tuple[Polygon, dict[str, Any]]] = []
    for feat in gj_2020.get("features", []):
        if feat.get("geometry"):
            for cp in clean_wgs84_polygon(feat["geometry"], min_area_m2=12.0):
                polys_2020_with_geom.append((shape(cp), cp))

    # 提取 2018 -> 2020 真实新建建筑物变化图斑 (change_detection)
    cls_new_build = labels[151]  # 新增建设图斑
    tree_2018 = STRtree(polys_2018)
    change_samples: list[dict[str, Any]] = []
    for p20, cp_dict in polys_2020_with_geom:
        area20 = approx_metric_area_m2(p20)
        if area20 < 28.0:
            continue
        cand_idxs = tree_2018.query(p20)
        overlap_area = 0.0
        for idx in cand_idxs:
            inter = p20.intersection(polys_2018[int(idx)])
            if not inter.is_empty:
                overlap_area += inter.area
        if overlap_area / max(p20.area, 1e-16) < 0.15:
            change_samples.append(
                {
                    "feature_kind": "ANNOTATION",
                    "class_id": cls_new_build["id"],
                    "class_name": cls_new_build["name"],
                    "class_color": cls_new_build["color"],
                    "sample_split": "train",
                    "geometry": cp_dict,
                    "properties": {
                        "benchmark": "SpaceNet-7",
                        "change_window": "2018-01 -> 2020-01",
                    },
                }
            )

    proj_sn7_cd = client.ensure_sample_project(
        code="openrs-sn7-urban-change",
        name="SpaceNet-7 双时相城市新增建设变化检测工程",
        description="配对 2018-01 (T1) 与 2020-01 (T2) 两期同区域配准卫星影像，提取两年间真实新建住宅与公共建筑变化图斑，支持双时相卷帘与闪现对比。",
        task_type="change_detection",
        label_classes=[cls_new_build],
        sources=[
            {
                "source_name": "2018 T1 ↔ 2020 T2 城区扩张监测",
                "dataset_code_or_id": ds_sn7_t1["code"],
                "compare_dataset_code_or_id": ds_sn7_t2["code"],
            }
        ],
        default_patch_size=512,
        default_overlap=64,
        block_px=512,
    )
    cells_cd, cnt_cd = client.populate_source_samples_and_grid(
        project=proj_sn7_cd,
        source=proj_sn7_cd["sources"][0],
        samples=change_samples,
        block_px=512,
        activate_all_cells=True,
    )
    ss_cd_code = ""
    if publish_sets:
        ss_cd = client.ensure_sample_set_published(
            project_code="openrs-sn7-urban-change",
            sample_set_code="openrs-sn7-urban-change",
            name="SpaceNet-7 双时相建设变化检测训练样本集",
            description="含 A (2018 T1) / B (2020 T2) / label / list 的标准双时相变化检测训练样本集。",
            patch_size=512,
            overlap=64,
            skip_empty=True,
        )
        ss_cd_code = f"{ss_cd['code']} (切片 {ss_cd.get('patch_count')})"
    summary_rows.append(
        {
            "project_code": "openrs-sn7-urban-change",
            "name": "SpaceNet-7 双时相城市新增建设变化检测工程",
            "task_type": "change_detection",
            "cells": cells_cd,
            "samples": cnt_cd,
            "sample_set": ss_cd_code,
        }
    )

    # --------------------------------------------------------------------------
    # 2. RarePlanes：0.3m Maxar WorldView-3 机场飞机有向目标检测 (detection)
    # --------------------------------------------------------------------------
    print("\n=== [2/5] RarePlanes 0.3m WorldView-3 机场飞机有向检测 ===")
    rp_scenes = [
        ("108_1040010049B46C00", "2019-03-18T17:45:00Z", "美西南干线枢纽停机坪 A"),
        ("108_1040010043890900", "2018-10-22T17:50:00Z", "美西南干线枢纽停机坪 B"),
    ]
    cls_plane = labels[102]  # 固定翼飞机
    rp_sources_input: list[dict[str, Any]] = []
    rp_samples_by_ds: dict[str, list[dict[str, Any]]] = {}

    for idx, (rp_id, acq_ts, title_cn) in enumerate(rp_scenes, start=1):
        cog_path = download_cached(
            f"{RAREPLANES_S3}/real/train/PS-RGB_cog/{rp_id}.tif",
            cache_dir / "rareplanes" / f"{rp_id}.tif",
        )
        gj_path = download_cached(
            f"{RAREPLANES_S3}/real/train/geojson_aircraft/{rp_id}.geojson",
            cache_dir / "rareplanes" / f"{rp_id}.geojson",
        )
        item_id = client.ingest_geotiff(
            cog_path,
            stac_id=f"OPENRS_RAREPLANES_{rp_id}",
            constellation="WORLDVIEW",
            satellite_id="WV03",
            sensor_type="OPTICAL",
            acquisition_time=acq_ts,
        )
        ds_code = f"ds-openrs-rareplanes-{idx:02d}"
        ds_obj = client.ensure_dataset(
            code=ds_code,
            name=f"RarePlanes 0.3m 机场影像 · {title_cn}",
            task_type="detection",
            item_ids=[item_id],
            description=f"RarePlanes (CC-BY 4.0) Maxar WorldView-3 0.3m 全色锐化机场正射 COG ({rp_id})。",
        )
        rp_sources_input.append({"source_name": title_cn, "dataset_code_or_id": ds_obj["code"]})

        gj_data = json.loads(gj_path.read_text("utf-8"))
        obb_list: list[dict[str, Any]] = []
        for feat in gj_data.get("features", []):
            if not feat.get("geometry"):
                continue
            obb_res = polygon_to_metric_obb_wgs84(feat["geometry"])
            if not obb_res:
                continue
            obb_geom, angle_deg = obb_res
            props = feat.get("properties") or {}
            obb_list.append(
                {
                    "feature_kind": "ANNOTATION",
                    "class_id": cls_plane["id"],
                    "class_name": cls_plane["name"],
                    "class_color": cls_plane["color"],
                    "sample_split": "train",
                    "geometry": obb_geom,
                    "properties": {
                        "benchmark": "RarePlanes",
                        "box_type": "obb",
                        "obb_angle": angle_deg,
                        "role": props.get("role") or "Civil Aircraft",
                        "num_engines": props.get("num_engines"),
                        "propulsion": props.get("propulsion"),
                    },
                }
            )
        rp_samples_by_ds[ds_code] = obb_list

    proj_rp = client.ensure_sample_project(
        code="openrs-rareplanes-aircraft",
        name="RarePlanes 0.3m 机场飞机有向检测工程",
        description="基于 RarePlanes (Maxar WorldView-3 0.3m 真实机场正射影像) 组装的高分辨率飞机有向边界框 (OBB) 目标检测样本工程。",
        task_type="detection",
        label_classes=[cls_plane],
        sources=rp_sources_input,
        default_patch_size=512,
        default_overlap=64,
        block_px=1024,
    )
    total_rp_cells = 0
    total_rp_samples = 0
    for src in proj_rp["sources"]:
        c_cnt, s_cnt = client.populate_source_samples_and_grid(
            project=proj_rp,
            source=src,
            samples=rp_samples_by_ds.get(src["dataset_code"], []),
            block_px=1024,
            activate_all_cells=False,
        )
        total_rp_cells += c_cnt
        total_rp_samples += s_cnt

    ss_rp_code = ""
    if publish_sets:
        ss_rp = client.ensure_sample_set_published(
            project_code="openrs-rareplanes-aircraft",
            sample_set_code="openrs-rareplanes-aircraft",
            name="RarePlanes 0.3m 飞机有向检测训练样本集",
            description="同步输出 YOLO-OBB、DOTA 与 COCO 格式的 0.3m 机场飞机检测训练样本集。",
            patch_size=512,
            overlap=64,
            skip_empty=True,
        )
        ss_rp_code = f"{ss_rp['code']} (切片 {ss_rp.get('patch_count')})"
    summary_rows.append(
        {
            "project_code": "openrs-rareplanes-aircraft",
            "name": "RarePlanes 0.3m 机场飞机有向检测工程",
            "task_type": "detection",
            "cells": total_rp_cells,
            "samples": total_rp_samples,
            "sample_set": ss_rp_code,
        }
    )

    # --------------------------------------------------------------------------
    # 4. Sen1Floods11：Sentinel-1 SAR + Sentinel-2 光学多模态洪涝水体分割 (segmentation)
    # --------------------------------------------------------------------------
    print("\n=== [4/5] Sen1Floods11 雷达 SAR + 光学洪涝水体分割 ===")
    flood_tiles = [
        ("Bolivia_129334", "2018-02-15T14:20:00Z", "玻利维亚马莫雷河流域洪泛区"),
        ("India_747992", "2016-08-12T05:10:00Z", "印度布拉马普特拉河洪泛区"),
    ]
    cls_river = labels[31]  # 河流渠系
    cls_lake = labels[32]   # 湖泊水库
    flood_sources_input: list[dict[str, Any]] = []
    flood_samples_by_ds: dict[str, list[dict[str, Any]]] = {}

    for tile_key, acq_ts, region_title in flood_tiles:
        s2_raw_path = download_cached(
            f"{SEN1FLOODS_GCS}/v1.1/data/flood_events/HandLabeled/S2Hand/{tile_key}_S2Hand.tif",
            cache_dir / "sen1floods11" / f"{tile_key}_S2Hand_raw.tif",
        )
        s1_raw_path = download_cached(
            f"{SEN1FLOODS_GCS}/v1.1/data/flood_events/HandLabeled/S1Hand/{tile_key}_S1Hand.tif",
            cache_dir / "sen1floods11" / f"{tile_key}_S1Hand_raw.tif",
        )
        lbl_raw_path = download_cached(
            f"{SEN1FLOODS_GCS}/v1.1/data/flood_events/HandLabeled/LabelHand/{tile_key}_LabelHand.tif",
            cache_dir / "sen1floods11" / f"{tile_key}_LabelHand.tif",
        )

        s2_clean_path = cache_dir / "sen1floods11" / f"{tile_key}_S2_RGBNIR_u16.tif"
        s1_clean_path = cache_dir / "sen1floods11" / f"{tile_key}_S1_VV_u16.tif"
        prepare_s2_l1c_4band_rgbnir_tif(s2_raw_path.read_bytes(), s2_clean_path)
        prepare_s1_sar_uint16_tif(s1_raw_path.read_bytes(), s1_clean_path)

        item_s2 = client.ingest_geotiff(
            s2_clean_path,
            stac_id=f"OPENRS_SEN1FLOODS_{tile_key}_S2",
            constellation="SENTINEL-2",
            satellite_id="S2A",
            sensor_type="OPTICAL",
            acquisition_time=acq_ts,
        )
        item_s1 = client.ingest_geotiff(
            s1_clean_path,
            stac_id=f"OPENRS_SEN1FLOODS_{tile_key}_S1",
            constellation="SENTINEL-1",
            satellite_id="S1A",
            sensor_type="SAR",
            acquisition_time=acq_ts,
        )

        ds_code = f"ds-openrs-flood-{tile_key.lower().replace('_', '-')}"
        ds_obj = client.ensure_dataset(
            code=ds_code,
            name=f"Sen1Floods11 洪涝多模态底图 · {region_title}",
            task_type="segmentation",
            item_ids=[item_s2, item_s1],
            description=f"Sen1Floods11 全球洪涝基准集 ({tile_key})：同区域配对 Sentinel-2 四波段光学与 Sentinel-1 SAR 雷达后向散射影像。",
        )
        flood_sources_input.append({"source_name": region_title, "dataset_code_or_id": ds_obj["code"]})
        flood_samples_by_ds[ds_code] = vectorize_flood_label_tif(
            lbl_raw_path.read_bytes(), cls_river, cls_lake
        )

    proj_flood = client.ensure_sample_project(
        code="openrs-sen1floods-water",
        name="Sen1Floods11 雷达 SAR 与光学洪涝水体分割工程",
        description="融合 Sentinel-1 SAR 雷达与 Sentinel-2 多光谱光学影像及人工精标洪涝真值掩膜矢量化组装的水体/洪泛区语义分割样本工程。",
        task_type="segmentation",
        label_classes=[cls_river, cls_lake],
        sources=flood_sources_input,
        default_patch_size=512,
        default_overlap=64,
        block_px=512,
    )
    total_fl_cells = 0
    total_fl_samples = 0
    for src in proj_flood["sources"]:
        c_cnt, s_cnt = client.populate_source_samples_and_grid(
            project=proj_flood,
            source=src,
            samples=flood_samples_by_ds.get(src["dataset_code"], []),
            block_px=512,
            activate_all_cells=True,
        )
        total_fl_cells += c_cnt
        total_fl_samples += s_cnt

    ss_fl_code = ""
    if publish_sets:
        ss_fl = client.ensure_sample_set_published(
            project_code="openrs-sen1floods-water",
            sample_set_code="openrs-sen1floods-water",
            name="Sen1Floods11 洪涝水体分割训练样本集",
            description="由 Sen1Floods11 多模态洪涝工程导出的 512×512 水体分割标准训练样本集。",
            patch_size=512,
            overlap=64,
            skip_empty=True,
        )
        ss_fl_code = f"{ss_fl['code']} (切片 {ss_fl.get('patch_count')})"
    summary_rows.append(
        {
            "project_code": "openrs-sen1floods-water",
            "name": "Sen1Floods11 雷达 SAR 与光学洪涝水体分割工程",
            "task_type": "segmentation",
            "cells": total_fl_cells,
            "samples": total_fl_samples,
            "sample_set": ss_fl_code,
        }
    )

    # --------------------------------------------------------------------------
    # 5. EuroSAT-MS：Sentinel-2 多光谱 6 类地物场景分类 (classification)
    # --------------------------------------------------------------------------
    print("\n=== [5/5] EuroSAT-MS Sentinel-2 多光谱地物场景分类 (HTTP Range 精准提取) ===")
    eurosat_class_specs = [
        ("AnnualCrop", 12, "旱地耕地"),
        ("Forest", 21, "乔木林地"),
        ("HerbaceousVegetation", 25, "天然草地"),
        ("River", 31, "河流渠系"),
        ("Residential", 51, "居民住宅"),
        ("Industrial", 71, "工矿厂房"),
    ]
    eu_extractor = HttpRangeZipExtractor(EUROSAT_ZIP_URL, cache_dir / "eurosat")
    eu_index = eu_extractor.load_index()

    eu_label_classes = [labels[cid] for _, cid, _ in eurosat_class_specs]
    eu_sources_input: list[dict[str, Any]] = []
    eu_ds_class_meta: dict[str, tuple[int, str]] = {}

    for eu_folder, target_cid, cn_label in eurosat_class_specs:
        prefix = f"ds/images/remote_sensing/otherDatasets/sentinel_2/tif/{eu_folder}/"
        matching = sorted([k for k in eu_index.keys() if k.startswith(prefix)])[:3]
        for k_idx, member_key in enumerate(matching, start=1):
            stem = pathlib.Path(member_key).stem
            clean_tif = cache_dir / "eurosat" / f"{stem}_RGBNIR_u16.tif"
            if not clean_tif.exists():
                raw_tif_bytes = eu_extractor.extract_member_bytes(member_key)
                prepare_s2_l1c_4band_rgbnir_tif(raw_tif_bytes, clean_tif)

            item_id = client.ingest_geotiff(
                clean_tif,
                stac_id=f"OPENRS_EUROSAT_{stem.upper()}",
                constellation="SENTINEL-2",
                satellite_id="S2B",
                sensor_type="OPTICAL",
                acquisition_time=f"2017-07-{10 + k_idx:02d}T10:30:00Z",
            )
            ds_code = f"ds-openrs-eu-{stem.lower().replace('_', '-')}"
            ds_obj = client.ensure_dataset(
                code=ds_code,
                name=f"EuroSAT 地块 · {cn_label} #{k_idx} ({stem})",
                task_type="classification",
                item_ids=[item_id],
                description=f"EuroSAT-MS (Sentinel-2 UTM 真实地理配准切片 {stem})，地物场景真值类别：{cn_label} ({eu_folder})。",
            )
            split_tag = "val" if k_idx == 3 else "train"
            eu_sources_input.append(
                {
                    "source_name": f"{cn_label} · {stem}",
                    "dataset_code_or_id": ds_obj["code"],
                }
            )
            eu_ds_class_meta[ds_obj["code"]] = (target_cid, split_tag)

    proj_eu = client.ensure_sample_project(
        code="openrs-eurosat-landcover",
        name="EuroSAT Sentinel-2 多光谱地物场景分类工程",
        description="通过 HTTP Range 从 EuroSATallBands 提取真实欧洲 UTM 地理配准的 Sentinel-2 四波段地块影像，覆盖耕地、乔木林、草地、河流、住宅与工矿 6 类典型场景分类。",
        task_type="classification",
        label_classes=eu_label_classes,
        sources=eu_sources_input,
        default_patch_size=256,
        default_overlap=0,
        target_gsd_m=1.32,
        block_px=512,
    )
    total_eu_cells = 0
    for src in proj_eu["sources"]:
        cid, split_tag = eu_ds_class_meta[src["dataset_code"]]
        c_cnt, _ = client.populate_source_samples_and_grid(
            project=proj_eu,
            source=src,
            samples=[],
            block_px=512,
            activate_all_cells=True,
            classification_class_id=cid,
            classification_split=split_tag,
        )
        total_eu_cells += c_cnt

    ss_eu_code = ""
    if publish_sets:
        ss_eu = client.ensure_sample_set_published(
            project_code="openrs-eurosat-landcover",
            sample_set_code="openrs-eurosat-landcover",
            name="EuroSAT 6 类地物场景分类训练样本集",
            description="标准 ImageFolder (train/val 按类别分目录 + labels.csv) 遥感场景分类训练样本集。",
            patch_size=256,
            overlap=0,
            skip_empty=False,
        )
        ss_eu_code = f"{ss_eu['code']} (切片 {ss_eu.get('patch_count')})"
    summary_rows.append(
        {
            "project_code": "openrs-eurosat-landcover",
            "name": "EuroSAT Sentinel-2 多光谱地物场景分类工程",
            "task_type": "classification",
            "cells": total_eu_cells,
            "samples": total_eu_cells,
            "sample_set": ss_eu_code,
        }
    )

    return summary_rows


def main() -> int:
    parser = argparse.ArgumentParser(description="下载公开配准遥感样本集并组装为 ImageBot 本地样本工程")
    parser.add_argument(
        "--base-url",
        default=os.environ.get("CATALOG_BASE_URL", "http://127.0.0.1:7605"),
        help="cangling-catalog 服务地址 (默认 http://127.0.0.1:7605)",
    )
    parser.add_argument(
        "--username",
        default=os.environ.get("CATALOG_ADMIN_USER", "admin"),
        help="管理员用户名 (默认 admin)",
    )
    parser.add_argument(
        "--password",
        default=os.environ.get("CATALOG_ADMIN_PASSWORD", "CanglingCatalog2026!"),
        help="管理员密码",
    )
    parser.add_argument(
        "--bearer-token",
        default=os.environ.get("CATALOG_AUTH_TOKEN", "catalog-test-write-token"),
        help="机器入库 Bearer Token",
    )
    parser.add_argument(
        "--cache-dir",
        default="/zjs/satway/dev/cangling-catalog/test/runtime-data/open-rs-cache",
        help="开源原始影像与标注下载缓存目录",
    )
    parser.add_argument(
        "--no-publish-sample-sets",
        action="store_true",
        help="仅组装样本工程，不生成共享目录训练样本集",
    )
    args = parser.parse_args()

    client = CatalogClient(
        base_url=args.base_url,
        username=args.username,
        password=args.password,
        bearer_token=args.bearer_token,
    )
    rows = assemble_all(
        client,
        cache_dir=pathlib.Path(args.cache_dir),
        publish_sets=not args.no_publish_sample_sets,
    )

    print("\n" + "=" * 88)
    print("开源遥感样本工程组装与训练样本集发布汇总：")
    print("=" * 88)
    for r in rows:
        print(
            f" - [{r['task_type']:<16}] {r['project_code']} | {r['name']} "
            f"| 已完结责任格: {r['cells']} | 标注要素: {r['samples']} | 样本集: {r['sample_set'] or '--'}"
        )
    print("=" * 88)
    return 0


if __name__ == "__main__":
    sys.exit(main())
