#!/usr/bin/env python3
"""
从公开 Element84 Earth Search (AWS Open Data Sentinel-2 L2A COGs) 下载真实 10m 16-bit 四波段多光谱遥感影像：
- 波段顺序：Band 1 = Red (B04), Band 2 = Green (B03), Band 3 = Blue (B02), Band 4 = NIR (B08)
- 数据类型：原生 UInt16 (地表反射率量化值，NoData=0)
- 覆盖区域：河南郑州与黄河流域跨 UTM 49N (EPSG:32649) / UTM 50N (EPSG:32650) 接缝重叠区，用于实测：
  1. 16-bit 四波段自动分位数拉伸、Sentinel-2 物理反射率拉伸；
  2. 真彩色 (1,2,3)、标准近红外假彩色 (4,1,2)、NDVI 植被指数 (ndvi:4,1)、NDWI 水体指数 (ndwi:2,4)；
  3. 跨不同 UTM 投影带的模型数据集实时无缝动态镶嵌 (/tiles/dataset/{code}/{z}/{x}/{y}.webp)。
"""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
import re
import sys
import threading
import time
import urllib.parse
import urllib.request
import warnings
from pathlib import Path

# 必须在导入 osgeo.gdal 前注入环境变量，使 /vsicurl/ 全局分块参数生效
os.environ.setdefault("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR")
os.environ.setdefault("GDAL_HTTP_VERSION", "1.1")
os.environ.setdefault("GDAL_HTTP_MERGE_CONSECUTIVE_RANGES", "NO")
os.environ.setdefault("CPL_VSIL_CURL_CHUNK_SIZE", "262144")

warnings.filterwarnings("ignore")
from osgeo import gdal, osr  # noqa: E402

SEARCH_URL = "https://earth-search.aws.element84.com/v1/search"
SLICE_BYTES = 131072  # 128 KiB 单次公网 S3 Range 分片，规避跨洋长连接中途截断


def fetch_exact_range(url: str, start: int, end: int, max_retries: int = 8) -> bytes:
    """保证精确拉取 [start, end] 闭区间字节；若公网连接中途断流则从断点续传补齐。"""
    expected = end - start + 1
    buf = bytearray()
    for attempt in range(max_retries):
        cur_start = start + len(buf)
        if cur_start > end:
            break
        req = urllib.request.Request(
            url,
            headers={
                "Range": f"bytes={cur_start}-{end}",
                "User-Agent": "cangling-catalog-s2-fetcher/0.1",
                "Connection": "close",
            },
            method="GET",
        )
        try:
            with urllib.request.urlopen(req, timeout=15) as resp:
                chunk = resp.read()
                if chunk:
                    buf.extend(chunk)
        except Exception:
            if attempt + 1 == max_retries:
                raise
            time.sleep(0.35 * (attempt + 1))
    if len(buf) != expected:
        raise RuntimeError(f"Range 拉取不完整 {url} [{start}-{end}]: got {len(buf)} / {expected}")
    return bytes(buf)


def head_remote_size(url: str, cache: dict[str, int], lock: threading.Lock) -> int:
    with lock:
        if url in cache:
            return cache[url]
    for attempt in range(6):
        try:
            req = urllib.request.Request(
                url,
                headers={"Range": "bytes=0-0", "Connection": "close"},
                method="GET",
            )
            with urllib.request.urlopen(req, timeout=15) as resp:
                cr = resp.headers.get("Content-Range", "")
                m = re.search(r"/(\d+)$", cr)
                if m:
                    total = int(m.group(1))
                    with lock:
                        cache[url] = total
                    return total
        except Exception:
            if attempt == 5:
                raise
            time.sleep(0.4 * (attempt + 1))
    raise RuntimeError(f"无法探测远端 COG 文件大小: {url}")


class ResilientS3RangeProxy:
    """进程内本地 Range 代理：将 GDAL 大块 TIFF Tile Range 拆分为并发 128KB 断点续传分片。"""

    def __init__(self) -> None:
        self._sizes: dict[str, int] = {}
        self._lock = threading.Lock()
        self._pool = ThreadPoolExecutor(max_workers=6)
        outer = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, fmt: str, *args: object) -> None:
                return

            def _target_url(self) -> str:
                parsed = urllib.parse.urlparse(self.path)
                qs = urllib.parse.parse_qs(parsed.query)
                return qs["u"][0]

            def do_HEAD(self) -> None:
                try:
                    target = self._target_url()
                    total = head_remote_size(target, outer._sizes, outer._lock)
                    self.send_response(200)
                    self.send_header("Accept-Ranges", "bytes")
                    self.send_header("Content-Length", str(total))
                    self.send_header("Content-Type", "image/tiff")
                    self.end_headers()
                except Exception as exc:
                    self.send_error(502, str(exc))

            def do_GET(self) -> None:
                try:
                    target = self._target_url()
                    total = head_remote_size(target, outer._sizes, outer._lock)
                    range_hdr = self.headers.get("Range")
                    if not range_hdr:
                        start, end = 0, min(total - 1, SLICE_BYTES - 1)
                    else:
                        m = re.match(r"bytes=(\d+)-(\d*)", range_hdr.strip())
                        if not m:
                            self.send_error(416, "Invalid Range")
                            return
                        start = int(m.group(1))
                        end = int(m.group(2)) if m.group(2) else total - 1
                        end = min(end, total - 1)

                    slices: list[tuple[int, int]] = []
                    pos = start
                    while pos <= end:
                        s_end = min(pos + SLICE_BYTES - 1, end)
                        slices.append((pos, s_end))
                        pos = s_end + 1

                    futures = [
                        outer._pool.submit(fetch_exact_range, target, s0, s1)
                        for s0, s1 in slices
                    ]
                    payload = b"".join(f.result() for f in futures)

                    self.send_response(206 if range_hdr else 200)
                    self.send_header("Accept-Ranges", "bytes")
                    if range_hdr:
                        self.send_header("Content-Range", f"bytes {start}-{end}/{total}")
                    self.send_header("Content-Length", str(len(payload)))
                    self.send_header("Content-Type", "image/tiff")
                    self.end_headers()
                    self.wfile.write(payload)
                except Exception as exc:
                    self.send_error(502, str(exc))

        self._server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.port = self._server.server_address[1]
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)
        self._thread.start()

    def wrap_vsi_url(self, remote_url: str) -> str:
        quoted = urllib.parse.quote(remote_url, safe="")
        return f"/vsicurl/http://127.0.0.1:{self.port}/cog.tif?u={quoted}"

    def close(self) -> None:
        self._server.shutdown()
        self._pool.shutdown(wait=False)


def query_scene(mgrs_prefix: str) -> dict:
    payload = {
        "collections": ["sentinel-2-l2a"],
        "bbox": [113.82, 34.78, 114.18, 34.96],
        "datetime": "2026-04-01T00:00:00Z/2026-12-10T23:59:59Z",
        "limit": 30,
    }
    req = urllib.request.Request(
        SEARCH_URL,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=30) as resp:
        fc = json.loads(resp.read().decode("utf-8"))

    candidates = [
        f
        for f in fc.get("features", [])
        if mgrs_prefix in f.get("id", "")
        and (f.get("properties", {}).get("eo:cloud_cover") or 100.0) < 8.0
    ]
    if not candidates:
        raise RuntimeError(f"未找到低云量 {mgrs_prefix} Sentinel-2 L2A 影像")
    candidates.sort(key=lambda f: f["properties"].get("eo:cloud_cover", 100.0))
    return candidates[0]


def wgs84_bbox_to_native_projwin(
    sample_ds: gdal.Dataset, wgs84_bbox: tuple[float, float, float, float]
) -> tuple[float, float, float, float]:
    wgs84 = osr.SpatialReference()
    wgs84.ImportFromEPSG(4326)
    wgs84.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)

    native = osr.SpatialReference()
    native.ImportFromWkt(sample_ds.GetProjection())
    native.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)

    ct = osr.CoordinateTransformation(wgs84, native)
    w, s, e, n = wgs84_bbox
    pts = [ct.TransformPoint(lon, lat) for lon, lat in [(w, s), (e, s), (e, n), (w, n)]]
    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]

    gt = sample_ds.GetGeoTransform()
    ds_minx = gt[0]
    ds_maxy = gt[3]
    ds_maxx = ds_minx + gt[1] * sample_ds.RasterXSize
    ds_miny = ds_maxy + gt[5] * sample_ds.RasterYSize

    minx = max(min(xs), ds_minx)
    maxx = min(max(xs), ds_maxx)
    miny = max(min(ys), ds_miny)
    maxy = min(max(ys), ds_maxy)
    if minx >= maxx or miny >= maxy:
        raise RuntimeError(f"目标窗口与源影像无交集: {(minx, miny, maxx, maxy)}")
    # projWin order for gdal.Translate: [ulx, uly, lrx, lry]
    return (minx, maxy, maxx, miny)


def download_4band_16bit_crop(
    proxy: ResilientS3RangeProxy,
    feat: dict,
    wgs84_bbox: tuple[float, float, float, float],
    out_path: Path,
) -> dict:
    assets = feat["assets"]
    band_keys = [
        ("red", "Red (B04 665nm)"),
        ("green", "Green (B03 560nm)"),
        ("blue", "Blue (B02 490nm)"),
        ("nir", "NIR (B08 842nm)"),
    ]
    vsi_urls = [proxy.wrap_vsi_url(assets[k]["href"]) for k, _ in band_keys]

    first_ds = gdal.Open(vsi_urls[0])
    if first_ds is None:
        raise RuntimeError(f"无法通过 /vsicurl/ 打开远端 COG: {vsi_urls[0]}")

    projwin = wgs84_bbox_to_native_projwin(first_ds, wgs84_bbox)
    tmp_bands: list[gdal.Dataset] = []
    mem_paths: list[str] = []

    for idx, url in enumerate(vsi_urls):
        mem_tif = f"/vsimem/s2_crop_{os.getpid()}_{idx}.tif"
        mem_paths.append(mem_tif)
        sub = gdal.Translate(
            mem_tif,
            url,
            projWin=list(projwin),
            outputType=gdal.GDT_UInt16,
        )
        if sub is None:
            raise RuntimeError(f"裁切远端波段失败: {url}")
        tmp_bands.append(sub)

    w = tmp_bands[0].RasterXSize
    h = tmp_bands[0].RasterYSize
    gt = tmp_bands[0].GetGeoTransform()
    proj = tmp_bands[0].GetProjection()

    drv = gdal.GetDriverByName("GTiff")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    if out_path.exists():
        out_path.unlink()

    out_ds = drv.Create(
        str(out_path),
        w,
        h,
        4,
        gdal.GDT_UInt16,
        options=["COMPRESS=DEFLATE", "TILED=YES", "PREDICTOR=2"],
    )
    out_ds.SetGeoTransform(gt)
    out_ds.SetProjection(proj)

    for b_idx, (sub, (_, desc)) in enumerate(zip(tmp_bands, band_keys), start=1):
        raw = sub.GetRasterBand(1).ReadRaster(0, 0, w, h, buf_type=gdal.GDT_UInt16)
        ob = out_ds.GetRasterBand(b_idx)
        ob.SetDescription(desc)
        ob.SetNoDataValue(0.0)
        ob.SetColorInterpretation(gdal.GCI_Undefined)
        ob.WriteRaster(0, 0, w, h, raw, buf_type=gdal.GDT_UInt16)

    out_ds.FlushCache()
    out_ds = None
    for sub in tmp_bands:
        _ = sub
    for mp in mem_paths:
        gdal.Unlink(mp)

    return {
        "stac_id": feat["id"],
        "datetime": feat["properties"]["datetime"],
        "cloud_cover": feat["properties"].get("eo:cloud_cover", 0.0),
        "output_file": str(out_path),
        "width": w,
        "height": h,
        "file_size_bytes": out_path.stat().st_size,
    }


def main() -> int:
    out_dir = Path(sys.argv[1] if len(sys.argv) > 1 else "/tmp/cangling_real_s2")
    specs = [
        # 西景：UTM 49N (EPSG:32649)，覆盖郑州北郊黄河大桥 + 黄河主河道及滩区麦田 (原生 10m 分辨率 ~8.5km x 7.5km)
        ("49SGU", (113.91, 34.86, 114.00, 34.93), out_dir / "S2_49SGU_ZHENGZHOU_YELLOWRIVER_WEST_16BIT.tif"),
        # 东景：UTM 50N (EPSG:32650)，覆盖黄河下游河道与沿岸农田，在 113.96°E..114.00°E 与西景跨 UTM 49N/50N 分带无缝重叠
        ("50SKD", (113.96, 34.86, 114.05, 34.93), out_dir / "S2_50SKD_ZHENGZHOU_YELLOWRIVER_EAST_16BIT.tif"),
    ]

    proxy = ResilientS3RangeProxy()
    try:
        results = []
        for mgrs, bbox, path in specs:
            feat = query_scene(mgrs)
            info = download_4band_16bit_crop(proxy, feat, bbox, path)
            results.append(info)
    finally:
        proxy.close()

    print(json.dumps(results, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
