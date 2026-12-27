#!/usr/bin/env python3
"""
本地 S3 (RustFS 4 盘纠删码) 遥感影像存储与 GDAL /vsis3/ 直读体验脚本
零第三方依赖（使用 Python 标准库实现 AWS Signature V4 签名与预签名直链）。

默认通过环境变量读取连接信息（与 test/docker-compose.yml 对齐）：
  S3_ENDPOINT   = http://127.0.0.1:9000
  S3_REGION     = cn-north-1
  S3_ACCESS_KEY = cangling_s3_test
  S3_SECRET_KEY = cangling_s3_test_pwd
"""

import datetime
import hashlib
import hmac
import json
import os
import shutil
import subprocess
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent.parent
ENDPOINT = os.environ.get("S3_ENDPOINT", "http://127.0.0.1:9000").rstrip("/")
REGION = os.environ.get("S3_REGION", "cn-north-1")
ACCESS_KEY = os.environ.get("S3_ACCESS_KEY", "cangling_s3_test")
SECRET_KEY = os.environ.get("S3_SECRET_KEY", "cangling_s3_test_pwd")
CATALOG_URL = os.environ.get("CATALOG_URL", "http://127.0.0.1:7605").rstrip("/")


def _sign(key: bytes, msg: str) -> bytes:
    return hmac.new(key, msg.encode("utf-8"), hashlib.sha256).digest()


def _signing_key(secret: str, date_stamp: str, region: str, service: str = "s3") -> bytes:
    k_date = _sign(("AWS4" + secret).encode("utf-8"), date_stamp)
    k_region = _sign(k_date, region)
    k_service = _sign(k_region, service)
    return _sign(k_service, "aws4_request")


def s3_request(
    method: str,
    path: str,
    query: dict | None = None,
    body: bytes = b"",
    content_type: str | None = None,
) -> tuple[int, bytes, dict]:
    parsed = urllib.parse.urlparse(ENDPOINT)
    host = parsed.netloc
    now = datetime.datetime.now(datetime.timezone.utc)
    amz_date = now.strftime("%Y%m%dT%H%M%SZ")
    date_stamp = now.strftime("%Y%m%d")

    payload_hash = hashlib.sha256(body).hexdigest()
    canonical_uri = urllib.parse.quote(path, safe="/~")
    qs_items = sorted((k, str(v)) for k, v in (query or {}).items())
    canonical_qs = "&".join(
        f"{urllib.parse.quote(k, safe='~')}={urllib.parse.quote(v, safe='~')}"
        for k, v in qs_items
    )

    headers_to_sign = {
        "host": host,
        "x-amz-content-sha256": payload_hash,
        "x-amz-date": amz_date,
    }
    if content_type:
        headers_to_sign["content-type"] = content_type

    signed_header_names = ";".join(sorted(headers_to_sign.keys()))
    canonical_headers = "".join(f"{k}:{headers_to_sign[k]}\n" for k in sorted(headers_to_sign.keys()))

    canonical_req = "\n".join(
        [method, canonical_uri, canonical_qs, canonical_headers, signed_header_names, payload_hash]
    )
    cred_scope = f"{date_stamp}/{REGION}/s3/aws4_request"
    string_to_sign = "\n".join(
        [
            "AWS4-HMAC-SHA256",
            amz_date,
            cred_scope,
            hashlib.sha256(canonical_req.encode("utf-8")).hexdigest(),
        ]
    )
    sig = hmac.new(
        _signing_key(SECRET_KEY, date_stamp, REGION),
        string_to_sign.encode("utf-8"),
        hashlib.sha256,
    ).hexdigest()

    auth_header = (
        f"AWS4-HMAC-SHA256 Credential={ACCESS_KEY}/{cred_scope}, "
        f"SignedHeaders={signed_header_names}, Signature={sig}"
    )

    url = f"{ENDPOINT}{canonical_uri}" + (f"?{canonical_qs}" if canonical_qs else "")
    req = urllib.request.Request(url, data=body if method in ("PUT", "POST") else None, method=method)
    for k, v in headers_to_sign.items():
        if k != "host":
            req.add_header(k, v)
    req.add_header("Authorization", auth_header)

    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            return resp.status, resp.read(), dict(resp.headers)
    except urllib.error.HTTPError as e:
        return e.code, e.read(), dict(e.headers)


def s3_presign_get(bucket: str, key: str, expires_sec: int = 900) -> str:
    parsed = urllib.parse.urlparse(ENDPOINT)
    host = parsed.netloc
    now = datetime.datetime.now(datetime.timezone.utc)
    amz_date = now.strftime("%Y%m%dT%H%M%SZ")
    date_stamp = now.strftime("%Y%m%d")
    cred_scope = f"{date_stamp}/{REGION}/s3/aws4_request"

    canonical_uri = urllib.parse.quote(f"/{bucket}/{key}", safe="/~")
    params = {
        "X-Amz-Algorithm": "AWS4-HMAC-SHA256",
        "X-Amz-Credential": f"{ACCESS_KEY}/{cred_scope}",
        "X-Amz-Date": amz_date,
        "X-Amz-Expires": str(expires_sec),
        "X-Amz-SignedHeaders": "host",
    }
    canonical_qs = "&".join(
        f"{urllib.parse.quote(k, safe='~')}={urllib.parse.quote(v, safe='~')}"
        for k, v in sorted(params.items())
    )
    canonical_req = "\n".join(
        ["GET", canonical_uri, canonical_qs, f"host:{host}\n", "host", "UNSIGNED-PAYLOAD"]
    )
    string_to_sign = "\n".join(
        [
            "AWS4-HMAC-SHA256",
            amz_date,
            cred_scope,
            hashlib.sha256(canonical_req.encode("utf-8")).hexdigest(),
        ]
    )
    sig = hmac.new(
        _signing_key(SECRET_KEY, date_stamp, REGION),
        string_to_sign.encode("utf-8"),
        hashlib.sha256,
    ).hexdigest()
    return f"{ENDPOINT}{canonical_uri}?{canonical_qs}&X-Amz-Signature={sig}"


def ensure_bucket(bucket: str) -> None:
    code, body, _ = s3_request("PUT", f"/{bucket}")
    if code in (200, 204, 409):
        print(f"  [OK] 存储桶 '{bucket}' 就绪 (HTTP {code})")
    else:
        raise RuntimeError(f"创建桶 {bucket} 失败: HTTP {code} {body.decode('utf-8', 'ignore')}")


def main() -> None:
    print("=================================================================")
    print("  ImageBot 空间编目 — 本地 S3 (RustFS 4 盘纠删码) 完整体验与验证")
    print("=================================================================")
    print(f"  S3 API 地址     : {ENDPOINT}")
    print(f"  S3 网页管理后台 : http://127.0.0.1:9001")
    print(f"  Access Key      : {ACCESS_KEY}")

    print("\n==> 1. 创建卫星影像桶与数据库备份桶...")
    bucket = "cangling-imagery"
    ensure_bucket(bucket)
    ensure_bucket("cangling-db-backups")

    print("\n==> 2. 上传真实 16-bit 4 波段哨兵 2 号 COG + 快视图 + .stac.json 自描述身份证...")
    scenes = [
        ("5d2bd37a-3519-4578-83a4-bfe27da22d60", "S2A_50SKD_20261129_1_L2A"),
        ("eb16ad84-fb90-4a94-a978-7bb14d6d7704", "S2A_49SGU_20261129_0_L2A"),
    ]

    uploaded_cog_key = None
    for item_id, stac_id in scenes:
        cog_file = ROOT_DIR / f"test/runtime-data/cog/2026/11/{item_id}.tif"
        ql_file = ROOT_DIR / f"test/runtime-data/quicklooks/2026/11/{item_id}.webp"
        if not cog_file.exists():
            continue

        cog_key = f"cog/SENTINEL-2/2026/11/{stac_id}.tif"
        stac_key = f"cog/SENTINEL-2/2026/11/{stac_id}.stac.json"
        ql_key = f"quicklooks/SENTINEL-2/2026/11/{stac_id}.webp"

        data = cog_file.read_bytes()
        code, _, _ = s3_request(
            "PUT",
            f"/{bucket}/{cog_key}",
            body=data,
            content_type="image/tiff; application=geotiff; profile=cloud-optimized",
        )
        assert code in (200, 201), f"上传 COG 失败: HTTP {code}"
        uploaded_cog_key = cog_key
        print(f"  [PUT] s3://{bucket}/{cog_key} ({len(data)/1024/1024:.2f} MB)")

        if ql_file.exists():
            qdata = ql_file.read_bytes()
            code, _, _ = s3_request("PUT", f"/{bucket}/{ql_key}", body=qdata, content_type="image/webp")
            assert code in (200, 201)
            print(f"  [PUT] s3://{bucket}/{ql_key} ({len(qdata)/1024:.1f} KB)")

        # 尝试从本地运行中的 cangling-catalog 获取完整 STAC Item JSON 作为伴随身份证
        stac_doc = None
        try:
            search_req = urllib.request.Request(
                f"{CATALOG_URL}/api/v1/items/search",
                data=json.dumps({"limit": 50}).encode("utf-8"),
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            with urllib.request.urlopen(search_req, timeout=4) as sr:
                hits = json.loads(sr.read())
                matched = next((h["item"]["id"] for h in hits if h.get("item", {}).get("stac_id") == stac_id), item_id)
            with urllib.request.urlopen(f"{CATALOG_URL}/stac/v1/items/{matched}", timeout=4) as r:
                stac_doc = json.loads(r.read())
        except Exception:
            stac_doc = None
        if not stac_doc or "geometry" not in stac_doc:
            stac_doc = {"type": "Feature", "id": stac_id, "item_id": item_id}
        stac_doc["s3_self_describing_backup"] = {
            "bucket": bucket,
            "cog_key": cog_key,
            "quicklook_key": ql_key,
            "archived_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        }
        sbytes = json.dumps(stac_doc, ensure_ascii=False, indent=2).encode("utf-8")
        code, _, _ = s3_request("PUT", f"/{bucket}/{stac_key}", body=sbytes, content_type="application/geo+json")
        assert code in (200, 201)
        print(f"  [PUT] s3://{bucket}/{stac_key} ({len(sbytes)} bytes 自描述元数据身份证)")

    if not uploaded_cog_key:
        # 兜底：若 11 月真实数据不存在，上传任意一份现有测试 COG
        any_tif = sorted((ROOT_DIR / "test/runtime-data/cog").rglob("*.tif"))[0]
        uploaded_cog_key = f"cog/DEMO/{any_tif.name}"
        s3_request("PUT", f"/{bucket}/{uploaded_cog_key}", body=any_tif.read_bytes(), content_type="image/tiff")

    print("\n==> 3. 调用 S3 ListObjectsV2 接口列出桶内全部对象...")
    code, xml_bytes, _ = s3_request("GET", f"/{bucket}", query={"list-type": "2"})
    assert code == 200
    root = ET.fromstring(xml_bytes)
    ns = {"s3": root.tag.split("}")[0].strip("{")} if "}" in root.tag else {}
    contents = root.findall("s3:Contents", ns) if ns else root.findall("Contents")
    for c in contents:
        k = (c.find("s3:Key", ns) if ns else c.find("Key")).text
        sz = int((c.find("s3:Size", ns) if ns else c.find("Size")).text)
        print(f"  - {k:<62} {sz:>10,} bytes")

    print("\n==> 4. 生成 15 分钟有效预签名直链 (Presigned URL) 并测试 HTTP Range 按字节块读取...")
    presigned = s3_presign_get(bucket, uploaded_cog_key, expires_sec=900)
    req = urllib.request.Request(presigned, headers={"Range": "bytes=0-15"})
    with urllib.request.urlopen(req, timeout=10) as r:
        magic = r.read()
        print(f"  [OK] 预签名免密 Range 读取前 16 字节成功 (HTTP {r.status}, TIFF 魔数={magic[:4]!r})")
        print(f"  临时下载直链示例: {presigned[:96]}...")

    print("\n==> 5. 测试 GDAL /vsis3/ 免下载远程读取 S3 中的 COG 元数据与局部 128x128 切片...")
    parsed_ep = urllib.parse.urlparse(ENDPOINT)
    gdal_env = os.environ.copy()
    gdal_env.update(
        {
            "AWS_S3_ENDPOINT": parsed_ep.netloc,
            "AWS_HTTPS": "YES" if parsed_ep.scheme == "https" else "NO",
            "AWS_VIRTUAL_HOSTING": "FALSE",
            "AWS_REGION": REGION,
            "AWS_ACCESS_KEY_ID": ACCESS_KEY,
            "AWS_SECRET_ACCESS_KEY": SECRET_KEY,
            "GDAL_DISABLE_READDIR_ON_OPEN": "EMPTY_DIR",
        }
    )
    vsi_path = f"/vsis3/{bucket}/{uploaded_cog_key}"
    p = subprocess.run(["gdalinfo", "-json", vsi_path], env=gdal_env, capture_output=True, text=True, check=True)
    ginfo = json.loads(p.stdout)
    print(
        f"  [OK] GDAL /vsis3/ 直读成功! 尺寸={ginfo['size']}, 波段数={len(ginfo['bands'])}, "
        f"布局={ginfo.get('metadata', {}).get('IMAGE_STRUCTURE', {}).get('LAYOUT', 'COG')}"
    )

    print("\n==> 6. 查看底层 4 块虚拟磁盘 (test/s3-disks/disk1..disk4) 的纠删码分片与坏盘容灾实测...")
    disks_dir = ROOT_DIR / "test/s3-disks"
    disk_shards = []
    for idx in range(1, 5):
        target = disks_dir / f"disk{idx}" / bucket / uploaded_cog_key
        files = sorted(p.name for p in target.rglob("*") if p.is_file()) if target.exists() else []
        print(f"  disk{idx}: {target.relative_to(ROOT_DIR)} -> {files}")
        for fp in (target.rglob("*") if target.exists() else []):
            if fp.is_file():
                disk_shards.append((idx, fp))

    # 模拟 disk2 上该影像的分片损坏/丢失，验证纠删码实时无感还原！
    d2_files = [fp for (idx, fp) in disk_shards if idx == 2]
    if d2_files:
        backup_dir = disks_dir / "_sim_fault_backup"
        backup_dir.mkdir(exist_ok=True)
        moved = []
        for fp in d2_files:
            dst = backup_dir / fp.name
            shutil.move(str(fp), str(dst))
            moved.append((fp, dst))
        try:
            p2 = subprocess.run(
                ["gdalinfo", "-checksum", vsi_path],
                env=gdal_env,
                capture_output=True,
                text=True,
                check=True,
            )
            cs_lines = [ln.strip() for ln in p2.stdout.splitlines() if "Checksum=" in ln]
            print(f"  [OK] 模拟拔除 disk2 分片后，GDAL /vsis3/ 依然零报错完整还原像素! ({', '.join(cs_lines)})")
        finally:
            for orig, bak in moved:
                orig.parent.mkdir(parents=True, exist_ok=True)
                shutil.move(str(bak), str(orig))
            shutil.rmtree(backup_dir, ignore_errors=True)

    print("\n✅ 本地 S3 全部体验环节验证通过！")


if __name__ == "__main__":
    main()
