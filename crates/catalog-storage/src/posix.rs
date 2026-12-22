use std::path::{Component, Path, PathBuf};

use catalog_core::{CatalogError, ImageryAsset, ImageryItem, StorageBackendKind, hex_encode};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::{
    fs::{self, OpenOptions},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom},
};
use uuid::Uuid;

use crate::s3::{S3Storage, parse_s3_href};

/// 统一受管物理存储引擎：
/// - 始终使用本地 `root` 目录下的 `staging/` 作为断点续传分片接收与 GDAL COG 转码高速暂存区；
/// - 未挂载 `S3Storage` 时（默认），归档资产写入本地 / NFS / Samba 共享目录（`POSIX_SHARED` -> `posix://...`）；
/// - 挂载 `S3Storage` 后，新入库归档资产自动流式推入 S3 对象存储（`S3_INTERNAL` -> `s3://<bucket>/...`）并伴随生成 `.stac.json` 自描述元数据快照；
/// - 读取侧根据资产 `href` 前缀（`posix://` vs `s3://`）自动路由，天然支持同一数据库内历史本地目录资产与新 S3 资产无缝混合读取。
#[derive(Debug, Clone)]
pub struct PosixStorage {
    root: PathBuf,
    s3: Option<S3Storage>,
}

impl PosixStorage {
    pub async fn init(root: impl Into<PathBuf>) -> Result<Self, CatalogError> {
        let root = root.into();
        for sub in ["raw", "cog", "quicklooks", "datasets", "derived", "staging"] {
            fs::create_dir_all(root.join(sub))
                .await
                .map_err(|e| CatalogError::Internal(format!("创建存储子目录 {sub} 失败: {e}")))?;
        }
        Ok(Self { root, s3: None })
    }

    pub fn with_s3(mut self, s3: S3Storage) -> Self {
        self.s3 = Some(s3);
        self
    }

    pub fn s3(&self) -> Option<&S3Storage> {
        self.s3.as_ref()
    }

    /// 当前新入库资产默认使用的存储后端类型。
    pub fn active_backend_kind(&self) -> StorageBackendKind {
        if self.s3.is_some() {
            StorageBackendKind::S3Internal
        } else {
            StorageBackendKind::PosixShared
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 解析 `posix://...` 或受管相对路径为安全宿主机绝对路径，拒绝任何 `..` 路径穿越。
    pub fn resolve_href(&self, href: &str) -> Result<PathBuf, CatalogError> {
        if href.trim().starts_with("s3://") {
            return self.resolve_gdal_dataset_path(href);
        }
        let rel = href.strip_prefix("posix://").unwrap_or(href);
        let clean = sanitize_relative_path(rel)?;
        Ok(self.root.join(clean))
    }

    /// 删除受管存储中的单个物理文件（支持 `s3://` 与 `posix://`，忽略外部只读 URL）。
    pub async fn delete_managed_href(&self, href: &str) -> Result<bool, CatalogError> {
        let trimmed = href.trim();
        if trimmed.starts_with("s3://") {
            if let Some(ref s3) = self.s3 {
                return s3.delete_href(trimmed).await;
            }
            return Ok(false);
        }
        if trimmed.starts_with("posix://") {
            let path = self.resolve_href(trimmed)?;
            match fs::remove_file(&path).await {
                Ok(()) => return Ok(true),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(e) => {
                    return Err(CatalogError::Internal(format!(
                        "删除受管本地文件 {} 失败: {e}",
                        path.display()
                    )));
                }
            }
        }
        Ok(false)
    }

    /// 将受管资产 `href`（`posix://...` 或 `s3://<bucket>/<key>`）解析为 GDAL 可直接按块读取的数据源路径：
    /// - `posix://cog/...` -> `/abs/data_dir/cog/...`
    /// - `s3://cangling-imagery/cog/...` -> `/vsis3/cangling-imagery/cog/...`（免整景下载，按需 Range 读取）
    pub fn resolve_gdal_dataset_path(&self, href: &str) -> Result<PathBuf, CatalogError> {
        if href.trim().starts_with("s3://") {
            let (bucket, clean_key) = parse_s3_href(href)?;
            return Ok(PathBuf::from(format!("/vsis3/{bucket}/{clean_key}")));
        }
        let rel = href.strip_prefix("posix://").unwrap_or(href);
        let clean = sanitize_relative_path(rel)?;
        Ok(self.root.join(clean))
    }

    pub fn staging_path(&self, job_id: Uuid) -> PathBuf {
        self.root.join("staging").join(format!("{job_id}.part"))
    }

    /// 按精确偏移量写入断点续传分块（对接 cangling-keeper 大文件上传）。
    pub async fn write_staging_chunk(
        &self,
        job_id: Uuid,
        expected_offset: u64,
        chunk: &[u8],
    ) -> Result<u64, CatalogError> {
        let path = self.staging_path(job_id);
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .await
            .map_err(|e| CatalogError::Internal(format!("打开临时分片文件失败: {e}")))?;

        let current_len = file
            .metadata()
            .await
            .map_err(|e| CatalogError::Internal(format!("读取临时文件元数据失败: {e}")))?
            .len();

        if current_len != expected_offset {
            return Err(CatalogError::Conflict(format!(
                "分片偏移不匹配：服务端当前 offset={current_len}，请求 offset={expected_offset}"
            )));
        }

        file.seek(SeekFrom::Start(expected_offset))
            .await
            .map_err(|e| CatalogError::Internal(format!("定位分片偏移失败: {e}")))?;
        file.write_all(chunk)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入分片数据失败: {e}")))?;
        file.flush()
            .await
            .map_err(|e| CatalogError::Internal(format!("刷新分片缓冲失败: {e}")))?;

        Ok(expected_offset + chunk.len() as u64)
    }

    /// 流式校验临时文件完整 SHA-256 并在校验通过后提升至目标受管路径（本地目录或 S3）。
    pub async fn finalize_staging(
        &self,
        job_id: Uuid,
        expected_sha256: Option<&str>,
        target_rel_path: &str,
    ) -> Result<(String, u64, String), CatalogError> {
        let staging = self.staging_path(job_id);
        let (size, actual_sha256) = compute_file_sha256(&staging).await?;

        if let Some(exp) = expected_sha256
            && !exp.trim().is_empty()
            && !actual_sha256.eq_ignore_ascii_case(exp.trim())
        {
            return Err(CatalogError::InvalidInput(format!(
                "文件 SHA-256 校验失败：期望 {exp}，实际 {actual_sha256}"
            )));
        }

        let clean_rel = sanitize_relative_path(target_rel_path)?;
        let rel_str = clean_rel.to_string_lossy().replace('\\', "/");

        if let Some(ref s3) = self.s3 {
            let mime = infer_mime_type(&rel_str);
            let (s3_href, _, _) = s3.put_file_streaming(&staging, &rel_str, &mime).await?;
            let _ = fs::remove_file(&staging).await;
            return Ok((s3_href, size, actual_sha256));
        }

        let final_path = self.root.join(&clean_rel);
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| CatalogError::Internal(format!("创建目标归档目录失败: {e}")))?;
        }
        fs::rename(&staging, &final_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("原子切换归档文件失败: {e}")))?;

        let href = format!("posix://{rel_str}");
        Ok((href, size, actual_sha256))
    }

    /// 将本地 `staging/` 中已生成的临时文件（如转码完成的 COG）提升为正式受管资产（本地原子重命名或流式上传 S3 后清理暂存文件）。
    pub async fn promote_local_file_to_managed(
        &self,
        local_temp_path: &Path,
        target_rel_path: &str,
        content_type: &str,
    ) -> Result<(String, u64, String), CatalogError> {
        self.promote_local_file_to_managed_with_progress(
            local_temp_path,
            target_rel_path,
            content_type,
            |_, _| {},
        )
        .await
    }

    pub async fn promote_local_file_to_managed_with_progress<F>(
        &self,
        local_temp_path: &Path,
        target_rel_path: &str,
        content_type: &str,
        mut on_progress: F,
    ) -> Result<(String, u64, String), CatalogError>
    where
        F: FnMut(u64, u64),
    {
        let clean_rel = sanitize_relative_path(target_rel_path)?;
        let rel_str = clean_rel.to_string_lossy().replace('\\', "/");

        if let Some(ref s3) = self.s3 {
            let res = s3
                .put_file_streaming_with_progress(
                    local_temp_path,
                    &rel_str,
                    content_type,
                    &mut on_progress,
                )
                .await?;
            let _ = fs::remove_file(local_temp_path).await;
            return Ok(res);
        }

        let (size, sha256) = compute_file_sha256(local_temp_path).await?;
        let final_path = self.root.join(&clean_rel);
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| CatalogError::Internal(format!("创建 COG 归档目录失败: {e}")))?;
        }
        fs::rename(local_temp_path, &final_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("原子切换归档文件失败: {e}")))?;
        on_progress(size, size);
        Ok((format!("posix://{rel_str}"), size, sha256))
    }

    /// 写入派生受管文件（如自动生成的 `quicklook.webp`、推理掩膜或 `.stac.json`），返回 `(posix://...|s3://..., size, sha256)`。
    pub async fn write_managed_bytes(
        &self,
        target_rel_path: &str,
        bytes: &[u8],
    ) -> Result<(String, u64, String), CatalogError> {
        let clean_rel = sanitize_relative_path(target_rel_path)?;
        let rel_str = clean_rel.to_string_lossy().replace('\\', "/");

        if let Some(ref s3) = self.s3 {
            let mime = infer_mime_type(&rel_str);
            return s3.put_bytes(&rel_str, bytes, &mime).await;
        }

        let final_path = self.root.join(&clean_rel);
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| CatalogError::Internal(format!("创建派生资产目录失败: {e}")))?;
        }
        let tmp_path = self
            .root
            .join("staging")
            .join(format!("{}.tmp", Uuid::new_v4()));
        fs::write(&tmp_path, bytes)
            .await
            .map_err(|e| CatalogError::Internal(format!("写入临时派生文件失败: {e}")))?;
        fs::rename(&tmp_path, &final_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("原子切换派生文件失败: {e}")))?;

        let sha256 = hex_encode(&Sha256::digest(bytes));
        let href = format!("posix://{rel_str}");
        Ok((href, bytes.len() as u64, sha256))
    }

    /// 将外部共享目录中的存量文件流式拷贝并校验 SHA-256 后归入受管存储（本地目录或 S3），不破坏原目录文件。
    pub async fn copy_external_file_to_managed(
        &self,
        external_path: &Path,
        target_rel_path: &str,
    ) -> Result<(String, u64, String), CatalogError> {
        let clean_rel = sanitize_relative_path(target_rel_path)?;
        let rel_str = clean_rel.to_string_lossy().replace('\\', "/");

        if let Some(ref s3) = self.s3 {
            let mime = infer_mime_type(&rel_str);
            return s3.put_file_streaming(external_path, &rel_str, &mime).await;
        }

        let final_path = self.root.join(&clean_rel);
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| CatalogError::Internal(format!("创建受管归档目录失败: {e}")))?;
        }

        let tmp_path = self
            .root
            .join("staging")
            .join(format!("{}.copy.tmp", Uuid::new_v4()));
        let mut src = fs::File::open(external_path).await.map_err(|e| {
            CatalogError::NotFound(format!(
                "打开外部源文件失败 {}: {e}",
                external_path.display()
            ))
        })?;
        let mut dst = fs::File::create(&tmp_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("创建临时拷贝文件失败: {e}")))?;

        let mut hasher = Sha256::new();
        let mut total: u64 = 0;
        let mut buf = vec![0_u8; 128 * 1024];
        loop {
            let n = src
                .read(&mut buf)
                .await
                .map_err(|e| CatalogError::Internal(format!("读取外部源文件失败: {e}")))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            dst.write_all(&buf[..n])
                .await
                .map_err(|e| CatalogError::Internal(format!("写入临时拷贝文件失败: {e}")))?;
            total += n as u64;
        }
        dst.flush()
            .await
            .map_err(|e| CatalogError::Internal(format!("刷新临时拷贝缓冲失败: {e}")))?;
        drop(dst);

        fs::rename(&tmp_path, &final_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("原子切换拷贝归档文件失败: {e}")))?;

        let sha256 = hex_encode(&hasher.finalize());
        let href = format!("posix://{rel_str}");
        Ok((href, total, sha256))
    }

    /// 当启用 S3 存储时，在 COG 同路径下伴随写入自描述 `.stac.json` 元数据身份证（极端灾备下可脱离数据库 100% 反向重建编目库）。
    pub async fn write_s3_stac_sidecar_if_enabled(
        &self,
        target_rel_path: &str,
        item: &ImageryItem,
        assets: &[ImageryAsset],
    ) -> Result<Option<String>, CatalogError> {
        let Some(ref s3) = self.s3 else {
            return Ok(None);
        };
        let mut assets_obj = serde_json::Map::new();
        for a in assets {
            assets_obj.insert(
                a.asset_key.clone(),
                json!({
                    "href": a.href,
                    "type": a.mime_type,
                    "roles": [a.asset_role],
                    "storage_backend": a.storage_backend.as_db_str(),
                    "file:size": a.file_size_bytes,
                    "file:checksum_sha256": a.checksum_sha256,
                    "raster_meta": a.raster_meta,
                }),
            );
        }
        let sidecar = json!({
            "stac_version": "1.0.0",
            "type": "Feature",
            "id": item.stac_id,
            "cangling_item_uuid": item.id,
            "canonical_hash": item.canonical_hash,
            "geometry": item.footprint_geojson,
            "bbox": item.bbox,
            "properties": {
                "datetime": item.acquisition_time.to_rfc3339(),
                "platform": item.satellite_id,
                "constellation": item.constellation,
                "cangling:sensor_type": item.sensor_type.as_db_str(),
                "cangling:product_level": item.product_level,
                "cangling:area_km2": item.area_km2,
                "gsd": item.gsd,
                "eo:cloud_cover": item.cloud_cover,
                "view:off_nadir": item.off_nadir,
                "cangling:availability_status": item.availability_status.as_db_str(),
                "cangling:extra_properties": item.properties,
            },
            "assets": assets_obj,
        });
        let payload = serde_json::to_vec_pretty(&sidecar)
            .map_err(|e| CatalogError::Internal(format!("序列化伴随 STAC JSON 失败: {e}")))?;
        let (href, _, _) = s3
            .put_bytes(target_rel_path, &payload, "application/geo+json")
            .await?;
        Ok(Some(href))
    }

    /// 读取受管资产完整字节（自动路由 `posix://` 本地文件与 `s3://` 对象存储）。
    pub async fn read_all(&self, href: &str) -> Result<Vec<u8>, CatalogError> {
        if href.trim().starts_with("s3://") {
            let s3 = self.require_s3_for_href(href)?;
            let (bucket, key) = parse_s3_href(href)?;
            return s3.get_bytes(bucket, &key).await;
        }
        let path = self.resolve_href(href)?;
        fs::read(&path)
            .await
            .map_err(|_| CatalogError::NotFound(format!("物理资产文件不存在: {href}")))
    }

    /// 读取指定字节区间（自动路由 `posix://` 本地文件与 `s3://` HTTP Range 对象读取）。
    pub async fn read_range(
        &self,
        href: &str,
        start: u64,
        max_len: usize,
    ) -> Result<(Vec<u8>, u64), CatalogError> {
        if href.trim().starts_with("s3://") {
            let s3 = self.require_s3_for_href(href)?;
            let (bucket, key) = parse_s3_href(href)?;
            return s3.get_range(bucket, &key, start, max_len).await;
        }
        let path = self.resolve_href(href)?;
        let mut file = fs::File::open(&path)
            .await
            .map_err(|_| CatalogError::NotFound(format!("物理资产文件不存在: {href}")))?;
        let total = file
            .metadata()
            .await
            .map_err(|e| CatalogError::Internal(format!("读取资产文件大小失败: {e}")))?
            .len();
        if start >= total {
            return Err(CatalogError::InvalidInput(format!(
                "请求起始偏移 {start} 超出文件总长 {total}"
            )));
        }
        let to_read = ((total - start) as usize).min(max_len);
        file.seek(SeekFrom::Start(start))
            .await
            .map_err(|e| CatalogError::Internal(format!("文件寻址失败: {e}")))?;
        let mut buf = vec![0_u8; to_read];
        file.read_exact(&mut buf)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取资产字节块失败: {e}")))?;
        Ok((buf, total))
    }

    fn require_s3_for_href(&self, href: &str) -> Result<&S3Storage, CatalogError> {
        self.s3.as_ref().ok_or_else(|| {
            CatalogError::Internal(format!(
                "当前服务未配置 CATALOG_S3_ENDPOINT，无法读取 S3 资产: {href}"
            ))
        })
    }
}

fn infer_mime_type(rel_path: &str) -> String {
    let lower = rel_path.to_ascii_lowercase();
    if lower.ends_with(".webp") {
        "image/webp".into()
    } else if lower.ends_with(".stac.json") || lower.ends_with(".geojson") {
        "application/geo+json".into()
    } else if lower.ends_with(".tif") || lower.ends_with(".tiff") {
        "image/tiff; application=geotiff".into()
    } else {
        mime_guess::from_path(rel_path)
            .first_or_octet_stream()
            .essence_str()
            .to_string()
    }
}

pub fn sanitize_relative_path(rel: &str) -> Result<PathBuf, CatalogError> {
    let candidate = Path::new(rel.trim());
    let mut clean = PathBuf::new();
    for comp in candidate.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => {
                return Err(CatalogError::InvalidInput(format!(
                    "拒绝非法的非相对存储路径: {rel}"
                )));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(CatalogError::InvalidInput("存储相对路径不能为空".into()));
    }
    Ok(clean)
}

pub async fn compute_file_sha256(path: &Path) -> Result<(u64, String), CatalogError> {
    let mut file = fs::File::open(path)
        .await
        .map_err(|e| CatalogError::NotFound(format!("待校验文件不存在 {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    let mut buf = vec![0_u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .await
            .map_err(|e| CatalogError::Internal(format!("读取文件计算哈希失败: {e}")))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, hex_encode(&hasher.finalize())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn resumable_staging_and_sha256_promotion_work() {
        let tmp = tempfile::tempdir().unwrap();
        let store = PosixStorage::init(tmp.path()).await.unwrap();
        let job_id = Uuid::new_v4();

        let off1 = store
            .write_staging_chunk(job_id, 0, b"hello ")
            .await
            .unwrap();
        assert_eq!(off1, 6);
        assert!(store.write_staging_chunk(job_id, 0, b"dup").await.is_err());

        let off2 = store
            .write_staging_chunk(job_id, 6, b"cangling")
            .await
            .unwrap();
        assert_eq!(off2, 14);

        let expected = hex_encode(&Sha256::digest(b"hello cangling"));
        let (href, size, actual) = store
            .finalize_staging(job_id, Some(&expected), "raw/2026/scene01.tif")
            .await
            .unwrap();

        assert_eq!(href, "posix://raw/2026/scene01.tif");
        assert_eq!(size, 14);
        assert_eq!(actual, expected);

        let (slice, total) = store.read_range(&href, 6, 8).await.unwrap();
        assert_eq!(total, 14);
        assert_eq!(&slice, b"cangling");
    }

    #[tokio::test]
    async fn resolves_s3_href_to_gdal_vsis3_virtual_path() {
        let tmp = tempfile::tempdir().unwrap();
        let store = PosixStorage::init(tmp.path()).await.unwrap();
        let p = store
            .resolve_gdal_dataset_path("s3://cangling-imagery/cog/2026/12/scene.tif")
            .unwrap();
        assert_eq!(
            p,
            PathBuf::from("/vsis3/cangling-imagery/cog/2026/12/scene.tif")
        );
    }

    #[test]
    fn blocks_path_traversal() {
        assert!(sanitize_relative_path("../etc/passwd").is_err());
        assert!(sanitize_relative_path("/etc/passwd").is_err());
        assert!(sanitize_relative_path("cog/2026/item.tif").is_ok());
    }
}
