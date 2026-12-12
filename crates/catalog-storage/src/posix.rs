use std::path::{Component, Path, PathBuf};

use catalog_core::{CatalogError, hex_encode};
use sha2::{Digest, Sha256};
use tokio::{
    fs::{self, OpenOptions},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom},
};
use uuid::Uuid;

/// 面向内网本地目录 / NFS / Samba 共享卷的分层物理存储实现。
/// 目录分层：`raw/`、`cog/`、`quicklooks/`、`datasets/`、`staging/`。
#[derive(Debug, Clone)]
pub struct PosixStorage {
    root: PathBuf,
}

impl PosixStorage {
    pub async fn init(root: impl Into<PathBuf>) -> Result<Self, CatalogError> {
        let root = root.into();
        for sub in ["raw", "cog", "quicklooks", "datasets", "derived", "staging"] {
            fs::create_dir_all(root.join(sub))
                .await
                .map_err(|e| CatalogError::Internal(format!("创建存储子目录 {sub} 失败: {e}")))?;
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 解析 `posix://...` 或受管相对路径为安全宿主机绝对路径，拒绝任何 `..` 路径穿越。
    pub fn resolve_href(&self, href: &str) -> Result<PathBuf, CatalogError> {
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

    /// 流式校验临时文件完整 SHA-256 并在校验通过后原子提升至目标受管相对路径。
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
        let final_path = self.root.join(&clean_rel);
        if let Some(parent) = final_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| CatalogError::Internal(format!("创建目标归档目录失败: {e}")))?;
        }
        fs::rename(&staging, &final_path)
            .await
            .map_err(|e| CatalogError::Internal(format!("原子切换归档文件失败: {e}")))?;

        let href = format!("posix://{}", clean_rel.to_string_lossy().replace('\\', "/"));
        Ok((href, size, actual_sha256))
    }

    /// 原子写入派生受管文件（如自动生成的 `quicklook.webp`），返回 `(posix://..., size, sha256)`。
    pub async fn write_managed_bytes(
        &self,
        target_rel_path: &str,
        bytes: &[u8],
    ) -> Result<(String, u64, String), CatalogError> {
        let clean_rel = sanitize_relative_path(target_rel_path)?;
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
        let href = format!("posix://{}", clean_rel.to_string_lossy().replace('\\', "/"));
        Ok((href, bytes.len() as u64, sha256))
    }

    /// 将外部共享目录中的存量文件流式拷贝并校验 SHA-256 后原子归入受管存储，不破坏原目录文件。
    pub async fn copy_external_file_to_managed(
        &self,
        external_path: &Path,
        target_rel_path: &str,
    ) -> Result<(String, u64, String), CatalogError> {
        let clean_rel = sanitize_relative_path(target_rel_path)?;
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
        let href = format!("posix://{}", clean_rel.to_string_lossy().replace('\\', "/"));
        Ok((href, total, sha256))
    }

    /// 读取受管文件完整字节（用于快视图等有界资产直出）。
    pub async fn read_all(&self, href: &str) -> Result<Vec<u8>, CatalogError> {
        let path = self.resolve_href(href)?;
        fs::read(&path)
            .await
            .map_err(|_| CatalogError::NotFound(format!("物理资产文件不存在: {href}")))
    }

    /// 读取指定字节区间（支撑 Keeper 断点续传导出与远程 Range 读取）。
    pub async fn read_range(
        &self,
        href: &str,
        start: u64,
        max_len: usize,
    ) -> Result<(Vec<u8>, u64), CatalogError> {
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
        // 错误偏移应被拒绝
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

    #[test]
    fn blocks_path_traversal() {
        assert!(sanitize_relative_path("../etc/passwd").is_err());
        assert!(sanitize_relative_path("/etc/passwd").is_err());
        assert!(sanitize_relative_path("cog/2026/item.tif").is_ok());
    }
}
