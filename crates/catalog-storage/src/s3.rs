use std::{path::Path, pin::Pin, time::Duration};

use bytes::Bytes;
use catalog_core::{CatalogError, hex_encode};
use chrono::{DateTime, Utc};
use futures_util::{Stream, StreamExt as _};
use hmac::{Hmac, Mac};
use reqwest::{
    Client, Method, StatusCode,
    header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG, HeaderMap, HeaderValue, RANGE},
};
use sha2::{Digest, Sha256};
use tokio::{fs::File, io::AsyncReadExt};
use tracing::{info, warn};

use crate::posix::sanitize_relative_path;

type HmacSha256 = Hmac<Sha256>;

/// 大于 16 MiB 的资产（如大型卫星 COG 原图）自动切换为 S3 Multipart Upload 流式分片上传，避免整图常驻内存。
const MULTIPART_THRESHOLD_BYTES: u64 = 16 * 1024 * 1024;
const MULTIPART_PART_SIZE_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct S3Config {
    /// 服务端内部访问 S3 的 HTTP/HTTPS 地址（例如 `http://127.0.0.1:9000` 或 `http://s3.internal:9000`）
    pub endpoint: String,
    /// 可选：面向外部浏览器/客户端签发预签名直链的公开地址（未设置时复用 `endpoint`）
    pub public_endpoint: Option<String>,
    /// 默认归档存储桶名（例如 `cangling-imagery`）
    pub bucket: String,
    /// S3 签名区域（例如 `cn-north-1` 或 `us-east-1`）
    pub region: String,
    pub access_key: String,
    pub secret_key: String,
    /// 是否使用 Path-Style 寻址（`http://host:9000/bucket/key`），内网私有化 RustFS / MinIO 默认开启
    pub path_style: bool,
}

#[derive(Debug, Clone)]
struct ParsedEndpoint {
    scheme: String,
    host_header: String,
    base_url: String,
}

impl ParsedEndpoint {
    fn parse(raw: &str) -> Result<Self, CatalogError> {
        let trimmed = raw.trim().trim_end_matches('/');
        let (scheme, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
            ("https", r)
        } else if let Some(r) = trimmed.strip_prefix("http://") {
            ("http", r)
        } else {
            return Err(CatalogError::InvalidInput(format!(
                "S3 Endpoint 必须以 http:// 或 https:// 开头: {raw}"
            )));
        };
        let host_header = rest.split('/').next().unwrap_or("").trim();
        if host_header.is_empty() {
            return Err(CatalogError::InvalidInput(format!(
                "S3 Endpoint 缺少有效主机名: {raw}"
            )));
        }
        Ok(Self {
            scheme: scheme.to_string(),
            host_header: host_header.to_string(),
            base_url: format!("{scheme}://{host_header}"),
        })
    }
}

/// 纯安全 Rust (`unsafe_code = "deny"`) 实现的兼容 AWS S3 V4 对象存储驱动（适配 RustFS / MinIO / Ceph / 云厂商 OSS）。
#[derive(Debug, Clone)]
pub struct S3Storage {
    cfg: S3Config,
    internal_ep: ParsedEndpoint,
    public_ep: ParsedEndpoint,
    client: Client,
}

impl S3Storage {
    pub async fn init(mut cfg: S3Config) -> Result<Self, CatalogError> {
        cfg.bucket = cfg.bucket.trim().to_string();
        cfg.region = if cfg.region.trim().is_empty() {
            "cn-north-1".into()
        } else {
            cfg.region.trim().to_string()
        };
        if cfg.bucket.is_empty() {
            return Err(CatalogError::InvalidInput(
                "CATALOG_S3_BUCKET 存储桶名称不能为空".into(),
            ));
        }
        if cfg.access_key.trim().is_empty() || cfg.secret_key.trim().is_empty() {
            return Err(CatalogError::InvalidInput(
                "启用 S3 存储时必须提供 CATALOG_S3_ACCESS_KEY 与 CATALOG_S3_SECRET_KEY".into(),
            ));
        }

        let internal_ep = ParsedEndpoint::parse(&cfg.endpoint)?;
        let public_ep = match cfg
            .public_endpoint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(pub_raw) => ParsedEndpoint::parse(pub_raw)?,
            None => internal_ep.clone(),
        };

        let client = Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(600))
            .pool_max_idle_per_host(32)
            .build()
            .map_err(|e| CatalogError::Internal(format!("初始化 S3 HTTP 客户端失败: {e}")))?;

        let s3 = Self {
            cfg,
            internal_ep,
            public_ep,
            client,
        };
        s3.ensure_bucket(&s3.cfg.bucket).await?;
        info!(
            endpoint = %s3.internal_ep.base_url,
            bucket = %s3.cfg.bucket,
            region = %s3.cfg.region,
            "S3 对象存储引擎已就绪"
        );
        Ok(s3)
    }

    pub fn config(&self) -> &S3Config {
        &self.cfg
    }

    pub fn bucket(&self) -> &str {
        &self.cfg.bucket
    }

    /// 返回供 GDAL `CPLSetConfigOption` 配置 `/vsis3/` 免下载直读的键值对。
    pub fn gdal_vsis3_options(&self) -> Vec<(&'static str, String)> {
        vec![
            ("AWS_S3_ENDPOINT", self.internal_ep.host_header.clone()),
            (
                "AWS_HTTPS",
                if self.internal_ep.scheme == "https" {
                    "YES".into()
                } else {
                    "NO".into()
                },
            ),
            (
                "AWS_VIRTUAL_HOSTING",
                if self.cfg.path_style {
                    "FALSE".into()
                } else {
                    "TRUE".into()
                },
            ),
            ("AWS_REGION", self.cfg.region.clone()),
            ("AWS_ACCESS_KEY_ID", self.cfg.access_key.clone()),
            ("AWS_SECRET_ACCESS_KEY", self.cfg.secret_key.clone()),
            ("GDAL_DISABLE_READDIR_ON_OPEN", "EMPTY_DIR".into()),
        ]
    }

    /// 幂等确保目标 Bucket 存在（`200 / 204 / 409` 均视为成功）。
    pub async fn ensure_bucket(&self, bucket: &str) -> Result<(), CatalogError> {
        let (url, host, uri) = self.build_target(&self.internal_ep, bucket, "");
        let now = Utc::now();
        let empty_sha = hex_encode(&Sha256::digest(b""));
        let headers =
            self.sign_headers(&Method::PUT, &host, &uri, &[], &empty_sha, None, None, now)?;

        let resp = self
            .client
            .put(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| {
                CatalogError::Internal(format!(
                    "连接 S3 对象存储 {} 建桶失败: {e}",
                    self.internal_ep.base_url
                ))
            })?;

        let status = resp.status();
        if status.is_success() || status == StatusCode::CONFLICT {
            return Ok(());
        }
        let body = resp.text().await.unwrap_or_default();
        if body.contains("BucketAlreadyOwnedByYou") || body.contains("BucketAlreadyExists") {
            return Ok(());
        }
        Err(CatalogError::Internal(format!(
            "S3 存储桶 '{bucket}' 初始化失败 (HTTP {status}): {body}"
        )))
    }

    /// 上传内存字节块至默认 Bucket，返回 `(s3://bucket/key, size, sha256)`。
    pub async fn put_bytes(
        &self,
        rel_key: &str,
        bytes: &[u8],
        content_type: &str,
    ) -> Result<(String, u64, String), CatalogError> {
        let clean_key = normalize_object_key(rel_key)?;
        let sha256 = hex_encode(&Sha256::digest(bytes));
        self.put_raw_part(
            &self.cfg.bucket,
            &clean_key,
            &[],
            bytes,
            &sha256,
            Some(content_type),
        )
        .await?;
        let href = format!("s3://{}/{}", self.cfg.bucket, clean_key);
        Ok((href, bytes.len() as u64, sha256))
    }

    /// 将本地文件上传至默认 Bucket（小文件单次 PUT，>16 MiB 大型卫星 COG 自动启用 Multipart Upload 单遍流式哈希与分片上传）。
    pub async fn put_file_streaming(
        &self,
        local_path: &Path,
        rel_key: &str,
        content_type: &str,
    ) -> Result<(String, u64, String), CatalogError> {
        self.put_file_streaming_with_progress(local_path, rel_key, content_type, |_, _| {})
            .await
    }

    /// 将本地文件单遍计算 SHA-256 并分片流式上传至默认 Bucket，每完成一个分片回调 `on_progress(uploaded_bytes, total_bytes)`。
    pub async fn put_file_streaming_with_progress<F>(
        &self,
        local_path: &Path,
        rel_key: &str,
        content_type: &str,
        mut on_progress: F,
    ) -> Result<(String, u64, String), CatalogError>
    where
        F: FnMut(u64, u64),
    {
        let clean_key = normalize_object_key(rel_key)?;
        let meta = tokio::fs::metadata(local_path).await.map_err(|e| {
            CatalogError::Internal(format!(
                "读取本地待上传文件元数据 {} 失败: {e}",
                local_path.display()
            ))
        })?;
        let total_size = meta.len();

        let full_sha256 = if total_size <= MULTIPART_THRESHOLD_BYTES {
            let bytes = tokio::fs::read(local_path).await.map_err(|e| {
                CatalogError::Internal(format!(
                    "读取本地待上传文件 {} 失败: {e}",
                    local_path.display()
                ))
            })?;
            let sha = hex_encode(&Sha256::digest(&bytes));
            self.put_raw_part(
                &self.cfg.bucket,
                &clean_key,
                &[],
                &bytes,
                &sha,
                Some(content_type),
            )
            .await?;
            on_progress(total_size, total_size);
            sha
        } else {
            self.multipart_upload_file_with_progress(
                local_path,
                total_size,
                &self.cfg.bucket,
                &clean_key,
                content_type,
                &mut on_progress,
            )
            .await?
        };

        let href = format!("s3://{}/{}", self.cfg.bucket, clean_key);
        Ok((href, total_size, full_sha256))
    }

    /// 读取 S3 对象完整字节（适用于快视图、`.stac.json` 等中小型资产）。
    pub async fn get_bytes(&self, bucket: &str, key: &str) -> Result<Vec<u8>, CatalogError> {
        let clean_key = normalize_object_key(key)?;
        let (url, host, uri) = self.build_target(&self.internal_ep, bucket, &clean_key);
        let empty_sha = hex_encode(&Sha256::digest(b""));
        let headers = self.sign_headers(
            &Method::GET,
            &host,
            &uri,
            &[],
            &empty_sha,
            None,
            None,
            Utc::now(),
        )?;

        let resp = self
            .client
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| {
                CatalogError::Internal(format!("请求 S3 对象 s3://{bucket}/{clean_key} 失败: {e}"))
            })?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Err(CatalogError::NotFound(format!(
                "S3 对象不存在: s3://{bucket}/{clean_key}"
            )));
        }
        if !resp.status().is_success() {
            let st = resp.status();
            let msg = resp.text().await.unwrap_or_default();
            return Err(CatalogError::Internal(format!(
                "读取 S3 对象 s3://{bucket}/{clean_key} 失败 (HTTP {st}): {msg}"
            )));
        }
        let data = resp
            .bytes()
            .await
            .map_err(|e| CatalogError::Internal(format!("接收 S3 对象响应体失败: {e}")))?;
        Ok(data.to_vec())
    }

    /// 按字节范围读取 S3 对象（支撑大文件流式下载与 Keeper 断点分块导出），返回 `(slice, total_bytes)`。
    pub async fn get_range(
        &self,
        bucket: &str,
        key: &str,
        start: u64,
        max_len: usize,
    ) -> Result<(Vec<u8>, u64), CatalogError> {
        let clean_key = normalize_object_key(key)?;
        let end = start.saturating_add(max_len.saturating_sub(1) as u64);
        let range_val = format!("bytes={start}-{end}");
        let (url, host, uri) = self.build_target(&self.internal_ep, bucket, &clean_key);
        let empty_sha = hex_encode(&Sha256::digest(b""));
        let headers = self.sign_headers(
            &Method::GET,
            &host,
            &uri,
            &[],
            &empty_sha,
            None,
            Some(&range_val),
            Utc::now(),
        )?;

        let resp = self
            .client
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| CatalogError::Internal(format!("S3 Range 请求失败: {e}")))?;

        let st = resp.status();
        if st == StatusCode::NOT_FOUND {
            return Err(CatalogError::NotFound(format!(
                "S3 对象不存在: s3://{bucket}/{clean_key}"
            )));
        }
        if st == StatusCode::RANGE_NOT_SATISFIABLE {
            return Err(CatalogError::InvalidInput(format!(
                "请求偏移 {start} 超出 S3 对象长度"
            )));
        }
        if !st.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(CatalogError::Internal(format!(
                "S3 Range 读取失败 (HTTP {st}): {body}"
            )));
        }

        let content_range = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| CatalogError::Internal(format!("读取 S3 Range 数据块失败: {e}")))?;

        let total = content_range
            .as_deref()
            .and_then(parse_content_range_total)
            .unwrap_or(start + bytes.len() as u64);
        Ok((bytes.to_vec(), total))
    }

    /// 打开 S3 对象异步字节流（供 HTTP 大文件零内存膨胀流式下载转发，完整支持 HTTP 206 Range）。
    pub async fn open_byte_stream(
        &self,
        href: &str,
        range_header: Option<&str>,
    ) -> Result<
        (
            u16,
            Option<String>,
            Option<u64>,
            Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>>,
        ),
        CatalogError,
    > {
        let (bucket, key) = parse_s3_href(href)?;
        let (url, host, uri) = self.build_target(&self.internal_ep, bucket, &key);
        let empty_sha = hex_encode(&Sha256::digest(b""));
        let headers = self.sign_headers(
            &Method::GET,
            &host,
            &uri,
            &[],
            &empty_sha,
            None,
            range_header,
            Utc::now(),
        )?;
        let resp = self
            .client
            .get(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| CatalogError::Internal(format!("打开 S3 下载流失败: {e}")))?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Err(CatalogError::NotFound(format!("S3 资产不存在: {href}")));
        }
        if resp.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            return Err(CatalogError::InvalidInput(
                "请求 Range 超出 S3 资产文件大小".into(),
            ));
        }
        if !resp.status().is_success() {
            let st = resp.status();
            let msg = resp.text().await.unwrap_or_default();
            return Err(CatalogError::Internal(format!(
                "S3 下载流返回错误 (HTTP {st}): {msg}"
            )));
        }
        let status_u16 = resp.status().as_u16();
        let content_range = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        let content_len = resp
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok());
        let stream = resp
            .bytes_stream()
            .map(|r| r.map_err(std::io::Error::other));
        Ok((status_u16, content_range, content_len, Box::pin(stream)))
    }

    /// 生成标准 AWS SigV4 免密临时下载直链（Presigned GET URL），自动优先采用 `public_endpoint`。
    pub fn presign_get_href(&self, href: &str, expires_secs: u64) -> Result<String, CatalogError> {
        let (bucket, key) = parse_s3_href(href)?;
        self.presign_get_at(bucket, &key, expires_secs, Utc::now())
    }

    pub fn presign_get_at(
        &self,
        bucket: &str,
        key: &str,
        expires_secs: u64,
        now: DateTime<Utc>,
    ) -> Result<String, CatalogError> {
        let clean_key = normalize_object_key(key)?;
        let clamped_exp = expires_secs.clamp(1, 604_800);
        let (_, host, canonical_uri) = self.build_target(&self.public_ep, bucket, &clean_key);

        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();
        let cred_scope = format!("{date_stamp}/{}/s3/aws4_request", self.cfg.region);
        let credential = format!("{}/{cred_scope}", self.cfg.access_key);

        let mut q = vec![
            (
                "X-Amz-Algorithm".to_string(),
                "AWS4-HMAC-SHA256".to_string(),
            ),
            ("X-Amz-Credential".to_string(), credential),
            ("X-Amz-Date".to_string(), amz_date.clone()),
            ("X-Amz-Expires".to_string(), clamped_exp.to_string()),
            ("X-Amz-SignedHeaders".to_string(), "host".to_string()),
        ];
        q.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let canonical_qs = encode_query_pairs(&q);

        let canonical_headers = format!("host:{host}\n");
        let canonical_req = format!(
            "GET\n{canonical_uri}\n{canonical_qs}\n{canonical_headers}\nhost\nUNSIGNED-PAYLOAD"
        );
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{cred_scope}\n{}",
            hex_encode(&Sha256::digest(canonical_req.as_bytes()))
        );
        let sig = compute_sigv4_signature(
            &self.cfg.secret_key,
            &date_stamp,
            &self.cfg.region,
            "s3",
            &string_to_sign,
        )?;

        Ok(format!(
            "{}://{host}{canonical_uri}?{canonical_qs}&X-Amz-Signature={sig}",
            self.public_ep.scheme
        ))
    }

    async fn put_raw_part(
        &self,
        bucket: &str,
        clean_key: &str,
        query: &[(&str, &str)],
        bytes: &[u8],
        payload_sha256: &str,
        content_type: Option<&str>,
    ) -> Result<Option<String>, CatalogError> {
        let (base_url, host, uri) = self.build_target(&self.internal_ep, bucket, clean_key);
        let mut sorted_q: Vec<(String, String)> = query
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect();
        sorted_q.sort();
        let qs_encoded = encode_query_pairs(&sorted_q);
        let full_url = if qs_encoded.is_empty() {
            base_url
        } else {
            format!("{base_url}?{qs_encoded}")
        };

        let mut headers = self.sign_headers(
            &Method::PUT,
            &host,
            &uri,
            &sorted_q,
            payload_sha256,
            content_type,
            None,
            Utc::now(),
        )?;
        headers.insert(CONTENT_LENGTH, HeaderValue::from(bytes.len()));

        let resp = self
            .client
            .put(&full_url)
            .headers(headers)
            .body(bytes.to_vec())
            .send()
            .await
            .map_err(|e| {
                CatalogError::Internal(format!("写入 S3 对象 s3://{bucket}/{clean_key} 失败: {e}"))
            })?;

        if !resp.status().is_success() {
            let st = resp.status();
            let msg = resp.text().await.unwrap_or_default();
            return Err(CatalogError::Internal(format!(
                "写入 S3 对象 s3://{bucket}/{clean_key} 失败 (HTTP {st}): {msg}"
            )));
        }

        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        Ok(etag)
    }

    async fn multipart_upload_file_with_progress<F>(
        &self,
        local_path: &Path,
        total_size: u64,
        bucket: &str,
        clean_key: &str,
        content_type: &str,
        on_progress: &mut F,
    ) -> Result<String, CatalogError>
    where
        F: FnMut(u64, u64),
    {
        let (base_url, host, uri) = self.build_target(&self.internal_ep, bucket, clean_key);
        let init_q = vec![("uploads".to_string(), String::new())];
        let empty_sha = hex_encode(&Sha256::digest(b""));
        let init_headers = self.sign_headers(
            &Method::POST,
            &host,
            &uri,
            &init_q,
            &empty_sha,
            Some(content_type),
            None,
            Utc::now(),
        )?;

        let init_url = format!("{base_url}?{}", encode_query_pairs(&init_q));
        let init_resp = self
            .client
            .post(&init_url)
            .headers(init_headers)
            .send()
            .await
            .map_err(|e| CatalogError::Internal(format!("初始化 S3 分片上传失败: {e}")))?;
        if !init_resp.status().is_success() {
            let st = init_resp.status();
            let msg = init_resp.text().await.unwrap_or_default();
            return Err(CatalogError::Internal(format!(
                "S3 CreateMultipartUpload 失败 (HTTP {st}): {msg}"
            )));
        }
        let init_xml = init_resp.text().await.unwrap_or_default();
        let upload_id = extract_xml_tag(&init_xml, "UploadId").ok_or_else(|| {
            CatalogError::Internal(format!("S3 分片上传响应未包含 UploadId: {init_xml}"))
        })?;

        let upload_res: Result<(Vec<(usize, String)>, String), CatalogError> = async {
            let mut file = File::open(local_path)
                .await
                .map_err(|e| CatalogError::Internal(format!("打开本地待分片上传文件失败: {e}")))?;
            let mut part_num: usize = 1;
            let mut parts_etags = Vec::new();
            let mut buf = vec![0_u8; MULTIPART_PART_SIZE_BYTES];
            let mut full_hasher = Sha256::new();
            let mut uploaded_bytes: u64 = 0;

            loop {
                let mut filled = 0;
                while filled < MULTIPART_PART_SIZE_BYTES {
                    let n = file
                        .read(&mut buf[filled..])
                        .await
                        .map_err(|e| CatalogError::Internal(format!("读取本地分片失败: {e}")))?;
                    if n == 0 {
                        break;
                    }
                    filled += n;
                }
                if filled == 0 {
                    break;
                }

                let slice = &buf[..filled];
                full_hasher.update(slice);
                let part_sha = hex_encode(&Sha256::digest(slice));
                let pn_str = part_num.to_string();
                let etag = self
                    .put_raw_part(
                        bucket,
                        clean_key,
                        &[("partNumber", &pn_str), ("uploadId", &upload_id)],
                        slice,
                        &part_sha,
                        None,
                    )
                    .await?
                    .unwrap_or_else(|| format!("\"{part_sha}\""));
                parts_etags.push((part_num, etag));
                uploaded_bytes += filled as u64;
                on_progress(uploaded_bytes, total_size.max(uploaded_bytes));
                part_num += 1;
            }
            let full_sha = hex_encode(&full_hasher.finalize());
            Ok((parts_etags, full_sha))
        }
        .await;

        let (parts, full_sha) = match upload_res {
            Ok(p) => p,
            Err(err) => {
                if let Err(abort_err) = self.abort_multipart(bucket, clean_key, &upload_id).await {
                    warn!(error = %abort_err, "清理失败的 S3 Multipart 会话时告警");
                }
                return Err(err);
            }
        };

        let mut xml = String::from("<CompleteMultipartUpload>");
        for (pn, etag) in parts {
            xml.push_str(&format!(
                "<Part><PartNumber>{pn}</PartNumber><ETag>{etag}</ETag></Part>"
            ));
        }
        xml.push_str("</CompleteMultipartUpload>");
        let xml_bytes = xml.into_bytes();
        let xml_sha = hex_encode(&Sha256::digest(&xml_bytes));

        let comp_q = vec![("uploadId".to_string(), upload_id.clone())];
        let comp_headers = self.sign_headers(
            &Method::POST,
            &host,
            &uri,
            &comp_q,
            &xml_sha,
            Some("application/xml"),
            None,
            Utc::now(),
        )?;
        let comp_url = format!("{base_url}?{}", encode_query_pairs(&comp_q));
        let comp_resp = self
            .client
            .post(&comp_url)
            .headers(comp_headers)
            .body(xml_bytes)
            .send()
            .await
            .map_err(|e| {
                CatalogError::Internal(format!("提交 S3 CompleteMultipartUpload 失败: {e}"))
            })?;
        if !comp_resp.status().is_success() {
            let st = comp_resp.status();
            let msg = comp_resp.text().await.unwrap_or_default();
            let _ = self.abort_multipart(bucket, clean_key, &upload_id).await;
            return Err(CatalogError::Internal(format!(
                "完成 S3 分片合并失败 (HTTP {st}): {msg}"
            )));
        }
        Ok(full_sha)
    }

    async fn abort_multipart(
        &self,
        bucket: &str,
        clean_key: &str,
        upload_id: &str,
    ) -> Result<(), CatalogError> {
        let (base_url, host, uri) = self.build_target(&self.internal_ep, bucket, clean_key);
        let q = vec![("uploadId".to_string(), upload_id.to_string())];
        let empty_sha = hex_encode(&Sha256::digest(b""));
        let headers = self.sign_headers(
            &Method::DELETE,
            &host,
            &uri,
            &q,
            &empty_sha,
            None,
            None,
            Utc::now(),
        )?;
        let url = format!("{base_url}?{}", encode_query_pairs(&q));
        let _ = self.client.delete(&url).headers(headers).send().await;
        Ok(())
    }

    /// 删除 `s3://<bucket>/<key>` 对应的单个对象（对象不存在 `404` 视为已清理，返回 `Ok(false)`）。
    pub async fn delete_href(&self, href: &str) -> Result<bool, CatalogError> {
        let Ok((bucket, clean_key)) = parse_s3_href(href) else {
            return Ok(false);
        };
        let (url, host, uri) = self.build_target(&self.internal_ep, bucket, &clean_key);
        let empty_sha = hex_encode(&Sha256::digest(b""));
        let headers = self.sign_headers(
            &Method::DELETE,
            &host,
            &uri,
            &[],
            &empty_sha,
            None,
            None,
            Utc::now(),
        )?;
        let resp = self
            .client
            .delete(&url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| CatalogError::Internal(format!("删除 S3 对象 {href} 网络失败: {e}")))?;
        let st = resp.status();
        if st == StatusCode::NOT_FOUND {
            return Ok(false);
        }
        if !st.is_success() {
            let msg = resp.text().await.unwrap_or_default();
            return Err(CatalogError::Internal(format!(
                "删除 S3 对象 {href} 失败 (HTTP {st}): {msg}"
            )));
        }
        Ok(true)
    }

    fn build_target(
        &self,
        ep: &ParsedEndpoint,
        bucket: &str,
        clean_key: &str,
    ) -> (String, String, String) {
        let encoded_key = encode_uri_path(clean_key);
        if self.cfg.path_style {
            let uri = if encoded_key.is_empty() {
                format!("/{bucket}")
            } else {
                format!("/{bucket}/{encoded_key}")
            };
            let url = format!("{}{uri}", ep.base_url);
            (url, ep.host_header.clone(), uri)
        } else {
            let host = format!("{bucket}.{}", ep.host_header);
            let uri = if encoded_key.is_empty() {
                "/".to_string()
            } else {
                format!("/{encoded_key}")
            };
            let url = format!("{}://{host}{uri}", ep.scheme);
            (url, host, uri)
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn sign_headers(
        &self,
        method: &Method,
        host: &str,
        canonical_uri: &str,
        sorted_query: &[(String, String)],
        payload_sha256: &str,
        content_type: Option<&str>,
        range_header: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<HeaderMap, CatalogError> {
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();

        let mut hdr_pairs: Vec<(&str, String)> = vec![
            ("host", host.to_string()),
            ("x-amz-content-sha256", payload_sha256.to_string()),
            ("x-amz-date", amz_date.clone()),
        ];
        if let Some(ct) = content_type {
            hdr_pairs.push(("content-type", ct.trim().to_string()));
        }
        if let Some(rng) = range_header {
            hdr_pairs.push(("range", rng.trim().to_string()));
        }
        hdr_pairs.sort_by(|a, b| a.0.cmp(b.0));

        let canonical_headers: String = hdr_pairs
            .iter()
            .map(|(k, v)| format!("{k}:{v}\n"))
            .collect();
        let signed_headers: String = hdr_pairs
            .iter()
            .map(|(k, _)| *k)
            .collect::<Vec<_>>()
            .join(";");

        let canonical_qs = encode_query_pairs(sorted_query);
        let canonical_req = format!(
            "{}\n{canonical_uri}\n{canonical_qs}\n{canonical_headers}\n{signed_headers}\n{payload_sha256}",
            method.as_str()
        );
        let cred_scope = format!("{date_stamp}/{}/s3/aws4_request", self.cfg.region);
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{cred_scope}\n{}",
            hex_encode(&Sha256::digest(canonical_req.as_bytes()))
        );
        let sig = compute_sigv4_signature(
            &self.cfg.secret_key,
            &date_stamp,
            &self.cfg.region,
            "s3",
            &string_to_sign,
        )?;
        let auth_val = format!(
            "AWS4-HMAC-SHA256 Credential={}/{cred_scope}, SignedHeaders={signed_headers}, Signature={sig}",
            self.cfg.access_key
        );

        let mut map = HeaderMap::new();
        map.insert(
            "x-amz-content-sha256",
            HeaderValue::from_str(payload_sha256)
                .map_err(|e| CatalogError::Internal(format!("构造 S3 SHA256 头失败: {e}")))?,
        );
        map.insert(
            "x-amz-date",
            HeaderValue::from_str(&amz_date)
                .map_err(|e| CatalogError::Internal(format!("构造 S3 日期头失败: {e}")))?,
        );
        map.insert(
            reqwest::header::AUTHORIZATION,
            HeaderValue::from_str(&auth_val).map_err(|e| {
                CatalogError::Internal(format!("构造 S3 Authorization 头失败: {e}"))
            })?,
        );
        if let Some(ct) = content_type {
            map.insert(
                CONTENT_TYPE,
                HeaderValue::from_str(ct.trim())
                    .map_err(|e| CatalogError::InvalidInput(format!("非法 Content-Type: {e}")))?,
            );
        }
        if let Some(rng) = range_header {
            map.insert(
                RANGE,
                HeaderValue::from_str(rng.trim())
                    .map_err(|e| CatalogError::InvalidInput(format!("非法 Range 头: {e}")))?,
            );
        }
        Ok(map)
    }
}

/// 解析 `s3://<bucket>/<key>` 为安全 `(bucket, clean_key)`，拒绝路径穿越或空对象键。
pub fn parse_s3_href(href: &str) -> Result<(&str, String), CatalogError> {
    let rest = href.trim().strip_prefix("s3://").ok_or_else(|| {
        CatalogError::InvalidInput(format!("非法的 S3 资产 URI（须以 s3:// 开头）: {href}"))
    })?;
    let (bucket, raw_key) = rest
        .split_once('/')
        .ok_or_else(|| CatalogError::InvalidInput(format!("S3 资产 URI 缺少对象路径键: {href}")))?;
    let bucket = bucket.trim();
    if bucket.is_empty()
        || bucket.contains("..")
        || !bucket
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_')
    {
        return Err(CatalogError::InvalidInput(format!(
            "非法的 S3 Bucket 名称: {bucket}"
        )));
    }
    let clean_key = normalize_object_key(raw_key)?;
    Ok((bucket, clean_key))
}

pub fn normalize_object_key(rel_key: &str) -> Result<String, CatalogError> {
    let clean = sanitize_relative_path(rel_key)?;
    Ok(clean.to_string_lossy().replace('\\', "/"))
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Result<Vec<u8>, CatalogError> {
    let mut mac = HmacSha256::new_from_slice(key)
        .map_err(|e| CatalogError::Internal(format!("HMAC 初始化异常: {e}")))?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

fn compute_sigv4_signature(
    secret_key: &str,
    date_stamp: &str,
    region: &str,
    service: &str,
    string_to_sign: &str,
) -> Result<String, CatalogError> {
    let k_secret = format!("AWS4{secret_key}");
    let k_date = hmac_sha256(k_secret.as_bytes(), date_stamp.as_bytes())?;
    let k_region = hmac_sha256(&k_date, region.as_bytes())?;
    let k_service = hmac_sha256(&k_region, service.as_bytes())?;
    let k_signing = hmac_sha256(&k_service, b"aws4_request")?;
    let sig = hmac_sha256(&k_signing, string_to_sign.as_bytes())?;
    Ok(hex_encode(&sig))
}

/// AWS SigV4 RFC 3986 严格百分号编码（仅保留 `A-Za-z0-9-._~` 不编码）。
fn aws_uri_encode(input: &str, encode_slash: bool) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for b in input.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved || (!encode_slash && b == b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn encode_uri_path(path: &str) -> String {
    aws_uri_encode(path.trim_start_matches('/'), false)
}

fn encode_query_pairs(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", aws_uri_encode(k, true), aws_uri_encode(v, true)))
        .collect::<Vec<_>>()
        .join("&")
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim().to_string())
}

fn parse_content_range_total(hdr: &str) -> Option<u64> {
    // 形如: "bytes 0-1023/7089715"
    let (_, total_str) = hdr.rsplit_once('/')?;
    total_str.trim().parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn parses_and_sanitizes_s3_hrefs() {
        let (b, k) = parse_s3_href("s3://cangling-imagery/cog/2026/12/scene.tif").unwrap();
        assert_eq!(b, "cangling-imagery");
        assert_eq!(k, "cog/2026/12/scene.tif");

        assert!(parse_s3_href("posix://cog/2026/scene.tif").is_err());
        assert!(parse_s3_href("s3://cangling-imagery/../etc/passwd").is_err());
        assert!(parse_s3_href("s3://bad$bucket/item.tif").is_err());
    }

    #[test]
    fn generates_valid_sigv4_presigned_url_with_public_endpoint() {
        let cfg = S3Config {
            endpoint: "http://127.0.0.1:9000".into(),
            public_endpoint: Some("https://s3.cangling.cn:9443".into()),
            bucket: "cangling-imagery".into(),
            region: "cn-north-1".into(),
            access_key: "AKIDEXAMPLE".into(),
            secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
            path_style: true,
        };
        let s3 = S3Storage {
            internal_ep: ParsedEndpoint::parse(&cfg.endpoint).unwrap(),
            public_ep: ParsedEndpoint::parse(cfg.public_endpoint.as_deref().unwrap()).unwrap(),
            cfg,
            client: Client::new(),
        };
        let fixed_time = Utc.with_ymd_and_hms(2026, 12, 15, 4, 0, 0).unwrap();
        let url = s3
            .presign_get_at("cangling-imagery", "cog/2026/12/S2A.tif", 900, fixed_time)
            .unwrap();
        assert!(
            url.starts_with("https://s3.cangling.cn:9443/cangling-imagery/cog/2026/12/S2A.tif?")
        );
        assert!(url.contains("X-Amz-Algorithm=AWS4-HMAC-SHA256"));
        assert!(url.contains("X-Amz-Expires=900"));
        assert!(url.contains("X-Amz-Signature="));
    }

    #[test]
    fn extracts_multipart_upload_id_from_xml() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?><InitiateMultipartUploadResult><Bucket>cangling-imagery</Bucket><Key>cog/a.tif</Key><UploadId>upl-12345-abc</UploadId></InitiateMultipartUploadResult>"#;
        assert_eq!(
            extract_xml_tag(xml, "UploadId").as_deref(),
            Some("upl-12345-abc")
        );
        assert_eq!(
            parse_content_range_total("bytes 0-15/7089715"),
            Some(7089715)
        );
    }
}
