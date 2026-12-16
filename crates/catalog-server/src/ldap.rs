use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use catalog_core::CatalogError;
use rustls::{
    ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
};
use rustls_pki_types::{CertificateDer, ServerName, UnixTime};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};
use tokio_rustls::TlsConnector;

const LDAP_IO_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_LDAP_FRAME_BYTES: usize = 1024 * 1024;
pub const DEFAULT_SEARCH_PATTERN: &str = "(&(objectClass=inetOrgPerson)(|(uid={0})(mail={0})))";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LdapAuthConfig {
    #[serde(default)]
    pub enabled: bool,
    /// 如 `ldaps://ldap.cangling.cn:636` 或 `ldap://ldap.cangling.cn:389`
    #[serde(default)]
    pub url: String,
    /// 如 `dc=cangling,dc=cn`
    #[serde(default)]
    pub base_dn: String,
    /// 如 `(&(objectClass=inetOrgPerson)(|(uid={0})(mail={0})))`
    #[serde(default = "default_search_pattern")]
    pub search_pattern: String,
    /// 可选管理绑定 DN，如 `cn=admin,dc=cangling,dc=cn`；留空则使用匿名子树检索
    #[serde(default)]
    pub manager_dn: String,
    /// 可选管理绑定密码（仅持久化于 catalog_system_settings / 环境变量，对外 GET 接口始终脱敏）
    #[serde(default)]
    pub manager_password: String,
    /// 首次通过 LDAP 登录自动建号时的默认角色：`user`（默认）或 `admin`
    #[serde(default = "default_ldap_role")]
    pub default_role: String,
    /// LDAPS 自签名证书（如内网 Step-CA）时是否跳过服务端证书链校验
    #[serde(default)]
    pub skip_tls_verify: bool,
}

fn default_search_pattern() -> String {
    DEFAULT_SEARCH_PATTERN.to_string()
}

fn default_ldap_role() -> String {
    "user".to_string()
}

impl Default for LdapAuthConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            url: String::new(),
            base_dn: String::new(),
            search_pattern: default_search_pattern(),
            manager_dn: String::new(),
            manager_password: String::new(),
            default_role: default_ldap_role(),
            skip_tls_verify: false,
        }
    }
}

impl LdapAuthConfig {
    pub fn from_env_if_present() -> Option<Self> {
        let url = std::env::var("CATALOG_LDAP_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())?;
        let base_dn = std::env::var("CATALOG_LDAP_BASE_DN")
            .unwrap_or_default()
            .trim()
            .to_string();
        let search_pattern = std::env::var("CATALOG_LDAP_SEARCH_PATTERN")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(default_search_pattern);
        let manager_dn = std::env::var("CATALOG_LDAP_MANAGER_DN")
            .unwrap_or_default()
            .trim()
            .to_string();
        let manager_password = std::env::var("CATALOG_LDAP_MANAGER_PASSWORD").unwrap_or_default();
        let default_role = std::env::var("CATALOG_LDAP_DEFAULT_ROLE")
            .ok()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|r| r == "admin" || r == "user")
            .unwrap_or_else(default_ldap_role);
        let enabled = std::env::var("CATALOG_LDAP_ENABLED")
            .map(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no"))
            .unwrap_or(true);
        let skip_tls_verify = std::env::var("CATALOG_LDAP_SKIP_TLS_VERIFY")
            .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(false);
        Some(Self {
            enabled,
            url,
            base_dn,
            search_pattern,
            manager_dn,
            manager_password,
            default_role,
            skip_tls_verify,
        })
    }

    pub fn validate(&self) -> Result<(), CatalogError> {
        if self.default_role != "user" && self.default_role != "admin" {
            return Err(CatalogError::InvalidInput(
                "LDAP 默认角色仅支持 user 或 admin".into(),
            ));
        }
        if !self.enabled && self.url.trim().is_empty() {
            return Ok(());
        }
        let parsed = parse_ldap_endpoint(&self.url)?;
        if parsed.host.is_empty() {
            return Err(CatalogError::InvalidInput("LDAP 服务主机名不能为空".into()));
        }
        if self.enabled && self.base_dn.trim().is_empty() {
            return Err(CatalogError::InvalidInput(
                "启用 LDAP 时必须填写基础 DN (Base DN)，例如 dc=cangling,dc=cn".into(),
            ));
        }
        let pat = if self.search_pattern.trim().is_empty() {
            DEFAULT_SEARCH_PATTERN
        } else {
            self.search_pattern.trim()
        };
        if !pat.contains("{0}") {
            return Err(CatalogError::InvalidInput(
                "过滤用户规则必须包含 {0} 占位符（如 (&(objectClass=inetOrgPerson)(|(uid={0})(mail={0})))）"
                    .into(),
            ));
        }
        let probe_filter = pat.replace("{0}", "probe_user");
        compile_ldap_filter(&probe_filter)?;
        Ok(())
    }

    pub fn server_host_hint(&self) -> Option<String> {
        parse_ldap_endpoint(&self.url).ok().map(|ep| ep.host)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LdapAuthPublicView {
    pub enabled: bool,
    pub url: String,
    pub base_dn: String,
    pub search_pattern: String,
    pub manager_dn: String,
    pub has_manager_password: bool,
    pub default_role: String,
    pub skip_tls_verify: bool,
}

impl From<&LdapAuthConfig> for LdapAuthPublicView {
    fn from(cfg: &LdapAuthConfig) -> Self {
        Self {
            enabled: cfg.enabled,
            url: cfg.url.clone(),
            base_dn: cfg.base_dn.clone(),
            search_pattern: if cfg.search_pattern.trim().is_empty() {
                default_search_pattern()
            } else {
                cfg.search_pattern.clone()
            },
            manager_dn: cfg.manager_dn.clone(),
            has_manager_password: !cfg.manager_password.is_empty(),
            default_role: cfg.default_role.clone(),
            skip_tls_verify: cfg.skip_tls_verify,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LdapTestResult {
    pub ok: bool,
    pub latency_ms: u64,
    pub endpoint: String,
    pub tls: bool,
    pub naming_contexts: Vec<String>,
    pub ldap_versions: Vec<String>,
    pub vendor_name: Option<String>,
    pub manager_bind_ok: Option<bool>,
    pub matched_user_dn: Option<String>,
    pub matched_uid: Option<String>,
    pub matched_display_name: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct LdapAuthenticatedUser {
    pub username: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub dn: String,
}

#[derive(Debug, Clone)]
struct LdapEndpoint {
    use_tls: bool,
    host: String,
    port: u16,
}

fn parse_ldap_endpoint(raw_url: &str) -> Result<LdapEndpoint, CatalogError> {
    let trimmed = raw_url.trim();
    let (use_tls, rest, default_port) = if let Some(r) = trimmed.strip_prefix("ldaps://") {
        (true, r, 636_u16)
    } else if let Some(r) = trimmed.strip_prefix("ldap://") {
        (false, r, 389_u16)
    } else {
        return Err(CatalogError::InvalidInput(
            "LDAP URL 须以 ldap:// 或 ldaps:// 开头（如 ldaps://ldap.cangling.cn:636）".into(),
        ));
    };
    let authority = rest.split('/').next().unwrap_or("").trim();
    if authority.is_empty() {
        return Err(CatalogError::InvalidInput("LDAP URL 缺少主机地址".into()));
    }
    let (host, port) = if let Some(bracket_end) = authority.find(']') {
        let ipv6_host = authority
            .get(1..bracket_end)
            .unwrap_or("")
            .trim()
            .to_string();
        let after = authority.get(bracket_end + 1..).unwrap_or("");
        let p = if let Some(p_str) = after.strip_prefix(':') {
            p_str
                .parse::<u16>()
                .map_err(|_| CatalogError::InvalidInput("LDAP 端口号不合法".into()))?
        } else {
            default_port
        };
        (ipv6_host, p)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        let p = p_str
            .parse::<u16>()
            .map_err(|_| CatalogError::InvalidInput("LDAP 端口号不合法".into()))?;
        (h.trim().to_string(), p)
    } else {
        (authority.to_string(), default_port)
    };
    if host.is_empty() || port == 0 {
        return Err(CatalogError::InvalidInput("LDAP 主机名或端口不合法".into()));
    }
    Ok(LdapEndpoint {
        use_tls,
        host,
        port,
    })
}

#[derive(Debug)]
struct NoCertVerifier;

impl ServerCertVerifier for NoCertVerifier {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::RSA_PKCS1_SHA256,
            SignatureScheme::RSA_PKCS1_SHA384,
            SignatureScheme::RSA_PKCS1_SHA512,
            SignatureScheme::ECDSA_NISTP256_SHA256,
            SignatureScheme::ECDSA_NISTP384_SHA384,
            SignatureScheme::ECDSA_NISTP521_SHA512,
            SignatureScheme::RSA_PSS_SHA256,
            SignatureScheme::RSA_PSS_SHA384,
            SignatureScheme::RSA_PSS_SHA512,
            SignatureScheme::ED25519,
        ]
    }
}

trait AsyncReadWrite: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncReadWrite for T {}

struct LdapClient {
    stream: Box<dyn AsyncReadWrite>,
    next_msg_id: i32,
}

impl LdapClient {
    async fn connect(ep: &LdapEndpoint, skip_tls_verify: bool) -> Result<Self, CatalogError> {
        let addr = format!("{}:{}", ep.host, ep.port);
        let tcp = timeout(LDAP_IO_TIMEOUT, TcpStream::connect(&addr))
            .await
            .map_err(|_| CatalogError::Internal(format!("连接 LDAP 服务器 {addr} 超时 (5s)")))?
            .map_err(|e| CatalogError::Internal(format!("无法连接 LDAP 服务器 {addr}: {e}")))?;
        let _ = tcp.set_nodelay(true);

        if !ep.use_tls {
            return Ok(Self {
                stream: Box::new(tcp),
                next_msg_id: 1,
            });
        }

        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let tls_cfg = if skip_tls_verify {
            ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|e| CatalogError::Internal(format!("初始化 LDAPS TLS 配置失败: {e}")))?
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(NoCertVerifier))
                .with_no_client_auth()
        } else {
            let mut roots = RootCertStore::empty();
            roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|e| CatalogError::Internal(format!("初始化 LDAPS TLS 配置失败: {e}")))?
                .with_root_certificates(roots)
                .with_no_client_auth()
        };

        let server_name = ServerName::try_from(ep.host.clone())
            .map_err(|_| CatalogError::InvalidInput(format!("无效的 LDAPS 主机名: {}", ep.host)))?;
        let connector = TlsConnector::from(Arc::new(tls_cfg));
        let tls_stream = timeout(LDAP_IO_TIMEOUT, connector.connect(server_name, tcp))
            .await
            .map_err(|_| CatalogError::Internal(format!("LDAPS TLS 握手超时 ({addr})")))?
            .map_err(|e| {
                CatalogError::Internal(format!(
                    "LDAPS TLS 证书握手失败 ({addr}): {e}（若使用自签名证书可勾选跳过证书校验）"
                ))
            })?;

        Ok(Self {
            stream: Box::new(tls_stream),
            next_msg_id: 1,
        })
    }

    fn alloc_msg_id(&mut self) -> i32 {
        let id = self.next_msg_id;
        self.next_msg_id = self.next_msg_id.wrapping_add(1).max(1);
        id
    }

    async fn send_op(&mut self, msg_id: i32, protocol_op: Vec<u8>) -> Result<(), CatalogError> {
        let mut body = encode_ber_int(msg_id);
        body.extend_from_slice(&protocol_op);
        let frame = encode_ber_tlv(0x30, &body);
        timeout(LDAP_IO_TIMEOUT, self.stream.write_all(&frame))
            .await
            .map_err(|_| CatalogError::Internal("发送 LDAP 请求超时".into()))?
            .map_err(|e| CatalogError::Internal(format!("发送 LDAP 请求失败: {e}")))?;
        timeout(LDAP_IO_TIMEOUT, self.stream.flush())
            .await
            .map_err(|_| CatalogError::Internal("刷新 LDAP 请求超时".into()))?
            .map_err(|e| CatalogError::Internal(format!("刷新 LDAP 请求失败: {e}")))?;
        Ok(())
    }

    async fn recv_message(&mut self) -> Result<(i32, u8, Vec<u8>), CatalogError> {
        let mut tag_buf = [0_u8; 1];
        timeout(LDAP_IO_TIMEOUT, self.stream.read_exact(&mut tag_buf))
            .await
            .map_err(|_| CatalogError::Internal("读取 LDAP 响应超时 (5s)".into()))?
            .map_err(|e| CatalogError::Internal(format!("读取 LDAP 响应失败: {e}")))?;
        if tag_buf[0] != 0x30 {
            return Err(CatalogError::Internal(format!(
                "收到非法的 LDAP ASN.1 帧头: 0x{:02x}",
                tag_buf[0]
            )));
        }

        let len = self.read_ber_length().await?;
        if len > MAX_LDAP_FRAME_BYTES {
            return Err(CatalogError::Internal(format!(
                "LDAP 响应帧超过上限 ({len} bytes)"
            )));
        }
        let mut payload = vec![0_u8; len];
        timeout(LDAP_IO_TIMEOUT, self.stream.read_exact(&mut payload))
            .await
            .map_err(|_| CatalogError::Internal("读取 LDAP 响应负载超时".into()))?
            .map_err(|e| CatalogError::Internal(format!("读取 LDAP 响应负载失败: {e}")))?;

        let (msg_id_tag, msg_id_bytes, rest) = parse_ber_tlv(&payload)?;
        if msg_id_tag != 0x02 {
            return Err(CatalogError::Internal("LDAP MessageID 类型错误".into()));
        }
        let msg_id = decode_ber_int(msg_id_bytes)?;
        let (op_tag, op_bytes, _) = parse_ber_tlv(rest)?;
        Ok((msg_id, op_tag, op_bytes.to_vec()))
    }

    async fn read_ber_length(&mut self) -> Result<usize, CatalogError> {
        let mut first = [0_u8; 1];
        timeout(LDAP_IO_TIMEOUT, self.stream.read_exact(&mut first))
            .await
            .map_err(|_| CatalogError::Internal("读取 LDAP 长度字段超时".into()))?
            .map_err(|e| CatalogError::Internal(format!("读取 LDAP 长度字段失败: {e}")))?;
        let b = first[0];
        if (b & 0x80) == 0 {
            return Ok(usize::from(b));
        }
        let num_bytes = usize::from(b & 0x7f);
        if num_bytes == 0 || num_bytes > 4 {
            return Err(CatalogError::Internal(format!(
                "不支持的 LDAP BER 长度字节数: {num_bytes}"
            )));
        }
        let mut buf = [0_u8; 4];
        timeout(
            LDAP_IO_TIMEOUT,
            self.stream.read_exact(&mut buf[..num_bytes]),
        )
        .await
        .map_err(|_| CatalogError::Internal("读取 LDAP 扩展长度超时".into()))?
        .map_err(|e| CatalogError::Internal(format!("读取 LDAP 扩展长度失败: {e}")))?;
        let mut len = 0_usize;
        for &byte in &buf[..num_bytes] {
            len = (len << 8) | usize::from(byte);
        }
        Ok(len)
    }

    async fn simple_bind(&mut self, bind_dn: &str, password: &str) -> Result<i32, CatalogError> {
        let msg_id = self.alloc_msg_id();
        let mut req = encode_ber_int(3);
        req.extend_from_slice(&encode_ber_octet_str(bind_dn.as_bytes()));
        req.extend_from_slice(&encode_ber_tlv(0x80, password.as_bytes()));
        let bind_op = encode_ber_tlv(0x60, &req);
        self.send_op(msg_id, bind_op).await?;

        loop {
            let (rid, op_tag, op_bytes) = self.recv_message().await?;
            if rid != msg_id {
                continue;
            }
            if op_tag != 0x61 {
                return Err(CatalogError::Internal(format!(
                    "预期 LDAP BindResponse (0x61)，实际收到 0x{op_tag:02x}"
                )));
            }
            let (result_code, _diag) = parse_ldap_result(&op_bytes)?;
            return Ok(result_code);
        }
    }

    async fn search(
        &mut self,
        base_dn: &str,
        scope: i32,
        size_limit: i32,
        filter_ber: &[u8],
        attributes: &[&str],
    ) -> Result<Vec<LdapSearchEntry>, CatalogError> {
        let msg_id = self.alloc_msg_id();
        let mut req = Vec::new();
        req.extend_from_slice(&encode_ber_octet_str(base_dn.as_bytes()));
        req.extend_from_slice(&encode_ber_enum(scope));
        req.extend_from_slice(&encode_ber_enum(0)); // neverDerefAliases
        req.extend_from_slice(&encode_ber_int(size_limit));
        req.extend_from_slice(&encode_ber_int(5)); // timeLimit = 5s
        req.extend_from_slice(&encode_ber_bool(false)); // typesOnly = FALSE
        req.extend_from_slice(filter_ber);
        let mut attr_seq = Vec::new();
        for attr in attributes {
            attr_seq.extend_from_slice(&encode_ber_octet_str(attr.as_bytes()));
        }
        req.extend_from_slice(&encode_ber_tlv(0x30, &attr_seq));

        let search_op = encode_ber_tlv(0x63, &req);
        self.send_op(msg_id, search_op).await?;

        let mut entries = Vec::new();
        loop {
            let (rid, op_tag, op_bytes) = self.recv_message().await?;
            if rid != msg_id {
                continue;
            }
            match op_tag {
                0x64 => {
                    entries.push(parse_search_entry(&op_bytes)?);
                }
                0x73 => {
                    // SearchResultReference: ignore referrals
                }
                0x65 => {
                    // SearchResultDone
                    let (code, diag) = parse_ldap_result(&op_bytes)?;
                    // 0 = success, 4 = sizeLimitExceeded (acceptable when sizeLimit=2)
                    if code != 0 && code != 4 {
                        return Err(CatalogError::Internal(format!(
                            "LDAP 检索失败 (code={code}): {diag}"
                        )));
                    }
                    break;
                }
                other => {
                    return Err(CatalogError::Internal(format!(
                        "未知的 LDAP 检索响应类型: 0x{other:02x}"
                    )));
                }
            }
        }
        Ok(entries)
    }

    /// RFC 3062 LDAP Password Modify Extended Operation (`OID 1.3.6.1.4.1.1466.20037`)
    async fn password_modify_ext(
        &mut self,
        user_dn: &str,
        old_pw: Option<&str>,
        new_pw: &str,
    ) -> Result<(i32, String), CatalogError> {
        let msg_id = self.alloc_msg_id();
        let mut val_seq_inner = Vec::new();
        if !user_dn.is_empty() {
            val_seq_inner.extend_from_slice(&encode_ber_tlv(0x80, user_dn.as_bytes()));
        }
        if let Some(old) = old_pw {
            val_seq_inner.extend_from_slice(&encode_ber_tlv(0x81, old.as_bytes()));
        }
        val_seq_inner.extend_from_slice(&encode_ber_tlv(0x82, new_pw.as_bytes()));
        let val_seq = encode_ber_tlv(0x30, &val_seq_inner);

        let mut ext_body = encode_ber_tlv(0x80, b"1.3.6.1.4.1.1466.20037");
        ext_body.extend_from_slice(&encode_ber_tlv(0x81, &val_seq));
        let ext_req = encode_ber_tlv(0x77, &ext_body);

        self.send_op(msg_id, ext_req).await?;
        let (resp_id, op_tag, op_bytes) = self.recv_message().await?;
        if resp_id != msg_id || op_tag != 0x78 {
            return Err(CatalogError::Internal(format!(
                "LDAP PasswordModify 响应异常 (msg_id={resp_id}, tag=0x{op_tag:02x})"
            )));
        }
        parse_ldap_result(&op_bytes)
    }

    async fn unbind(mut self) {
        let msg_id = self.alloc_msg_id();
        let unbind_op = encode_ber_tlv(0x42, &[]);
        let _ = self.send_op(msg_id, unbind_op).await;
    }
}

#[derive(Debug, Clone)]
struct LdapSearchEntry {
    dn: String,
    attrs: HashMap<String, Vec<String>>,
}

impl LdapSearchEntry {
    fn first_attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .get(&key.to_ascii_lowercase())
            .and_then(|vals| vals.first())
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

pub async fn test_ldap_connection(
    cfg: &LdapAuthConfig,
    test_username: Option<&str>,
) -> Result<LdapTestResult, CatalogError> {
    let ep = parse_ldap_endpoint(&cfg.url)?;
    let pat = if cfg.search_pattern.trim().is_empty() {
        DEFAULT_SEARCH_PATTERN
    } else {
        cfg.search_pattern.trim()
    };
    if !pat.contains("{0}") {
        return Err(CatalogError::InvalidInput(
            "过滤用户规则必须包含 {0} 占位符".into(),
        ));
    }

    let started = Instant::now();
    let mut client = LdapClient::connect(&ep, cfg.skip_tls_verify).await?;

    let root_filter = compile_ldap_filter("(objectClass=*)")?;
    let root_entries = client
        .search(
            "",
            0,
            1,
            &root_filter,
            &["namingContexts", "supportedLDAPVersion", "vendorName"],
        )
        .await
        .unwrap_or_default();

    let mut naming_contexts = Vec::new();
    let mut ldap_versions = Vec::new();
    let mut vendor_name = None;
    if let Some(root) = root_entries.first() {
        if let Some(ncs) = root.attrs.get("namingcontexts") {
            naming_contexts = ncs.clone();
        }
        if let Some(vers) = root.attrs.get("supportedldapversion") {
            ldap_versions = vers.clone();
        }
        vendor_name = root.first_attr("vendorName").map(str::to_string);
    }

    let manager_bind_ok = if !cfg.manager_dn.trim().is_empty() {
        let code = client
            .simple_bind(cfg.manager_dn.trim(), &cfg.manager_password)
            .await?;
        if code != 0 {
            client.unbind().await;
            return Err(CatalogError::Unauthorized(format!(
                "管理 DN ({}) 绑定认证失败 (LDAP code={code})",
                cfg.manager_dn.trim()
            )));
        }
        Some(true)
    } else {
        None
    };

    let mut matched_user_dn = None;
    let mut matched_uid = None;
    let mut matched_display_name = None;

    let effective_base = if !cfg.base_dn.trim().is_empty() {
        cfg.base_dn.trim().to_string()
    } else {
        naming_contexts.first().cloned().unwrap_or_default()
    };

    if let Some(probe_user) = test_username.map(str::trim).filter(|s| !s.is_empty()) {
        if effective_base.is_empty() {
            client.unbind().await;
            return Err(CatalogError::InvalidInput(
                "测试检索用户前请填写基础 DN (Base DN)".into(),
            ));
        }
        let escaped = escape_ldap_filter_value(probe_user);
        let filter_str = pat.replace("{0}", &escaped);
        let filter_ber = compile_ldap_filter(&filter_str)?;
        let hits = client
            .search(
                &effective_base,
                2,
                2,
                &filter_ber,
                &["uid", "cn", "displayName", "mail"],
            )
            .await?;
        if let Some(hit) = hits.first() {
            matched_user_dn = Some(hit.dn.clone());
            matched_uid = hit.first_attr("uid").map(str::to_string);
            matched_display_name = hit
                .first_attr("displayName")
                .or_else(|| hit.first_attr("cn"))
                .map(str::to_string);
        }
    }

    let latency_ms = started.elapsed().as_millis() as u64;
    client.unbind().await;

    let scheme = if ep.use_tls { "LDAPS" } else { "LDAP" };
    let nc_summary = if naming_contexts.is_empty() {
        "未公开 RootDSE namingContexts".to_string()
    } else {
        format!("目录根: {}", naming_contexts.join(" / "))
    };
    let user_summary =
        if let Some(probe_user) = test_username.map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(ref dn) = matched_user_dn {
                format!(" · 命中账号 DN: {dn}")
            } else {
                format!(" · 未在 {effective_base} 下检索到账号 '{probe_user}'")
            }
        } else {
            String::new()
        };

    Ok(LdapTestResult {
        ok: true,
        latency_ms,
        endpoint: format!("{}://{}:{}", scheme.to_ascii_lowercase(), ep.host, ep.port),
        tls: ep.use_tls,
        naming_contexts,
        ldap_versions,
        vendor_name,
        manager_bind_ok,
        matched_user_dn,
        matched_uid,
        matched_display_name,
        message: format!("{scheme} 连接成功 ({latency_ms} ms) · {nc_summary}{user_summary}"),
    })
}

pub async fn authenticate_ldap_user(
    cfg: &LdapAuthConfig,
    login_input: &str,
    password: &str,
) -> Result<Option<LdapAuthenticatedUser>, CatalogError> {
    let clean_login = login_input.trim();
    // RFC 4513 §5.1.2: 严禁使用空密码发起用户 Simple Bind，防止 Unauthenticated Bind 绕过
    if clean_login.is_empty() || password.is_empty() || !cfg.enabled || cfg.url.trim().is_empty() {
        return Ok(None);
    }
    let ep = parse_ldap_endpoint(&cfg.url)?;
    let base_dn = cfg.base_dn.trim();
    if base_dn.is_empty() {
        return Err(CatalogError::InvalidInput("LDAP Base DN 未配置".into()));
    }
    let pat = if cfg.search_pattern.trim().is_empty() {
        DEFAULT_SEARCH_PATTERN
    } else {
        cfg.search_pattern.trim()
    };

    let mut search_client = LdapClient::connect(&ep, cfg.skip_tls_verify).await?;
    if !cfg.manager_dn.trim().is_empty() {
        let code = search_client
            .simple_bind(cfg.manager_dn.trim(), &cfg.manager_password)
            .await?;
        if code != 0 {
            search_client.unbind().await;
            return Err(CatalogError::Internal(format!(
                "LDAP 管理账号 ({}) 绑定失败 (code={code})",
                cfg.manager_dn.trim()
            )));
        }
    }

    let escaped = escape_ldap_filter_value(clean_login);
    let filter_str = pat.replace("{0}", &escaped);
    let filter_ber = compile_ldap_filter(&filter_str)?;
    let hits = search_client
        .search(
            base_dn,
            2,
            2,
            &filter_ber,
            &["uid", "cn", "displayName", "sn", "mail"],
        )
        .await?;
    search_client.unbind().await;

    let Some(entry) = hits.first() else {
        return Ok(None);
    };
    if entry.dn.trim().is_empty() {
        return Ok(None);
    }

    // 使用独立连接对该用户真实 DN 执行 Simple Bind 口令核验
    let mut bind_client = LdapClient::connect(&ep, cfg.skip_tls_verify).await?;
    let bind_code = bind_client.simple_bind(&entry.dn, password).await?;
    bind_client.unbind().await;
    if bind_code != 0 {
        return Ok(None);
    }

    let raw_uid = entry
        .first_attr("uid")
        .or_else(|| {
            clean_login
                .split('@')
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or(clean_login);
    let username = sanitize_ldap_username(raw_uid)?;
    let display_name = entry
        .first_attr("displayName")
        .or_else(|| entry.first_attr("cn"))
        .or_else(|| entry.first_attr("sn"))
        .map(|s| s.chars().take(64).collect::<String>());
    let email = entry
        .first_attr("mail")
        .map(|s| s.chars().take(128).collect::<String>());

    Ok(Some(LdapAuthenticatedUser {
        username,
        display_name,
        email,
        dn: entry.dn.clone(),
    }))
}

/// 自助修改 LDAP 用户口令：先使用当前密码执行用户 DN Simple Bind 核验本人身份，
/// 随后发送 RFC 3062 Password Modify 扩展操作（`1.3.6.1.4.1.1466.20037`）更新目录口令。
/// 返回 `Ok(false)` 表示当前密码校验不通过；`Ok(true)` 表示修改成功。
pub async fn change_ldap_user_password(
    cfg: &LdapAuthConfig,
    username: &str,
    known_dn: Option<&str>,
    current_password: &str,
    new_password: &str,
) -> Result<bool, CatalogError> {
    let clean_user = username.trim();
    if clean_user.is_empty() || current_password.is_empty() || new_password.is_empty() {
        return Ok(false);
    }
    if !cfg.enabled || cfg.url.trim().is_empty() {
        return Err(CatalogError::Conflict(
            "当前系统未启用 LDAP 目录服务，无法修改 LDAP 账号密码".into(),
        ));
    }
    let ep = parse_ldap_endpoint(&cfg.url)?;

    let user_dn = if let Some(dn) = known_dn.map(str::trim).filter(|s| !s.is_empty()) {
        dn.to_string()
    } else {
        let base_dn = cfg.base_dn.trim();
        if base_dn.is_empty() {
            return Err(CatalogError::InvalidInput("LDAP Base DN 未配置".into()));
        }
        let pat = if cfg.search_pattern.trim().is_empty() {
            DEFAULT_SEARCH_PATTERN
        } else {
            cfg.search_pattern.trim()
        };
        let mut search_client = LdapClient::connect(&ep, cfg.skip_tls_verify).await?;
        if !cfg.manager_dn.trim().is_empty() {
            let code = search_client
                .simple_bind(cfg.manager_dn.trim(), &cfg.manager_password)
                .await?;
            if code != 0 {
                search_client.unbind().await;
                return Err(CatalogError::Internal(format!(
                    "LDAP 管理账号 ({}) 绑定失败 (code={code})",
                    cfg.manager_dn.trim()
                )));
            }
        }
        let escaped = escape_ldap_filter_value(clean_user);
        let filter_str = pat.replace("{0}", &escaped);
        let filter_ber = compile_ldap_filter(&filter_str)?;
        let hits = search_client
            .search(base_dn, 2, 2, &filter_ber, &["uid", "cn"])
            .await?;
        search_client.unbind().await;
        let Some(entry) = hits.first() else {
            return Ok(false);
        };
        if entry.dn.trim().is_empty() {
            return Ok(false);
        }
        entry.dn.clone()
    };

    // 1. 使用用户本人 DN + 当前密码执行 Simple Bind 强校验
    let mut user_client = LdapClient::connect(&ep, cfg.skip_tls_verify).await?;
    let bind_code = user_client.simple_bind(&user_dn, current_password).await?;
    if bind_code != 0 {
        user_client.unbind().await;
        return Ok(false);
    }

    // 2. 在已认证连接上发起 RFC 3062 Password Modify
    let (ext_code, ext_diag) = user_client
        .password_modify_ext(&user_dn, Some(current_password), new_password)
        .await?;
    user_client.unbind().await;
    if ext_code == 0 {
        return Ok(true);
    }
    if ext_code == 49 {
        return Ok(false);
    }

    // 3. 若目录 ACL 限制普通用户自改 userPassword（code=50 insufficientAccessRights），且配置了管理 DN，则在已核验旧密码前提下由管理 DN 代执更新
    if (ext_code == 50 || ext_code == 8) && !cfg.manager_dn.trim().is_empty() {
        let mut mgr_client = LdapClient::connect(&ep, cfg.skip_tls_verify).await?;
        let mgr_bind = mgr_client
            .simple_bind(cfg.manager_dn.trim(), &cfg.manager_password)
            .await?;
        if mgr_bind == 0 {
            let (m_code, m_diag) = mgr_client
                .password_modify_ext(&user_dn, None, new_password)
                .await?;
            mgr_client.unbind().await;
            if m_code == 0 {
                return Ok(true);
            }
            return Err(CatalogError::Conflict(format!(
                "LDAP 目录拒绝修改密码 (code={m_code}){}",
                if m_diag.is_empty() {
                    String::new()
                } else {
                    format!(": {m_diag}")
                }
            )));
        }
        mgr_client.unbind().await;
    }

    Err(CatalogError::Conflict(format!(
        "LDAP 目录拒绝修改密码 (code={ext_code}){}",
        if ext_diag.is_empty() {
            String::new()
        } else {
            format!(": {ext_diag}")
        }
    )))
}

fn sanitize_ldap_username(raw: &str) -> Result<String, CatalogError> {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    if cleaned.len() < 2 {
        return Err(CatalogError::InvalidInput(
            "LDAP 账号标识 (uid) 长度不足 2 个字符".into(),
        ));
    }
    Ok(cleaned)
}

/// RFC 4515 §3: 转义用户输入中的 `*`、`(`、`)`、`\`、NUL，彻底阻断 LDAP 过滤器注入。
pub fn escape_ldap_filter_value(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '*' => out.push_str("\\2a"),
            '(' => out.push_str("\\28"),
            ')' => out.push_str("\\29"),
            '\\' => out.push_str("\\5c"),
            '\0' => out.push_str("\\00"),
            other => out.push(other),
        }
    }
    out
}

// ============================================================================
// RFC 4515 LDAP Search Filter -> RFC 4511 BER Compiler
// ============================================================================

pub fn compile_ldap_filter(filter: &str) -> Result<Vec<u8>, CatalogError> {
    let trimmed = filter.trim();
    if trimmed.is_empty() {
        return Err(CatalogError::InvalidInput("LDAP 过滤表达式不能为空".into()));
    }
    let (ber, rest) = parse_filter_expr(trimmed)?;
    if !rest.trim().is_empty() {
        return Err(CatalogError::InvalidInput(format!(
            "LDAP 过滤表达式存在多余尾部内容: '{rest}'"
        )));
    }
    Ok(ber)
}

fn parse_filter_expr(s: &str) -> Result<(Vec<u8>, &str), CatalogError> {
    let s = s.trim_start();
    let Some(inner_start) = s.strip_prefix('(') else {
        return Err(CatalogError::InvalidInput(format!(
            "LDAP 过滤表达式须以 '(' 开头: '{s}'"
        )));
    };
    let inner_trim = inner_start.trim_start();
    if let Some(after_amp) = inner_trim.strip_prefix('&') {
        let (children, rest) = parse_filter_list(after_amp)?;
        return Ok((encode_ber_tlv(0xa0, &children), rest));
    }
    if let Some(after_bar) = inner_trim.strip_prefix('|') {
        let (children, rest) = parse_filter_list(after_bar)?;
        return Ok((encode_ber_tlv(0xa1, &children), rest));
    }
    if let Some(after_not) = inner_trim.strip_prefix('!') {
        let (child, after_child) = parse_filter_expr(after_not)?;
        let after_child = after_child.trim_start();
        let Some(rest) = after_child.strip_prefix(')') else {
            return Err(CatalogError::InvalidInput(
                "LDAP '!' 过滤表达式缺少闭合 ')'".into(),
            ));
        };
        return Ok((encode_ber_tlv(0xa2, &child), rest));
    }

    // Simple item up to next unescaped ')'
    let close_idx = inner_start
        .find(')')
        .ok_or_else(|| CatalogError::InvalidInput("LDAP 过滤条件缺少闭合 ')'".into()))?;
    let item_str = &inner_start[..close_idx];
    let rest = &inner_start[close_idx + 1..];
    let (attr, raw_val) = item_str.split_once('=').ok_or_else(|| {
        CatalogError::InvalidInput(format!("LDAP 过滤项缺少 '=': '({item_str})'"))
    })?;
    let attr = attr.trim();
    if attr.is_empty() {
        return Err(CatalogError::InvalidInput("LDAP 过滤属性名不能为空".into()));
    }

    if raw_val == "*" {
        // present [7] AttributeDescription
        return Ok((encode_ber_tlv(0x87, attr.as_bytes()), rest));
    }

    if raw_val.contains('*') {
        // substrings [4] SEQUENCE { type OCTET STRING, substrings SEQUENCE OF CHOICE }
        let parts: Vec<&str> = raw_val.split('*').collect();
        let mut sub_seq = Vec::new();
        for (idx, part) in parts.iter().enumerate() {
            if part.is_empty() {
                continue;
            }
            let decoded = unescape_ldap_filter_bytes(part)?;
            let choice_tag = if idx == 0 {
                0x80 // initial [0]
            } else if idx + 1 == parts.len() {
                0x82 // final [2]
            } else {
                0x81 // any [1]
            };
            sub_seq.extend_from_slice(&encode_ber_tlv(choice_tag, &decoded));
        }
        let mut body = encode_ber_octet_str(attr.as_bytes());
        body.extend_from_slice(&encode_ber_tlv(0x30, &sub_seq));
        return Ok((encode_ber_tlv(0xa4, &body), rest));
    }

    // equalityMatch [3] AttributeValueAssertion { attributeDesc, assertionValue }
    let val_bytes = unescape_ldap_filter_bytes(raw_val)?;
    let mut body = encode_ber_octet_str(attr.as_bytes());
    body.extend_from_slice(&encode_ber_octet_str(&val_bytes));
    Ok((encode_ber_tlv(0xa3, &body), rest))
}

fn parse_filter_list(mut s: &str) -> Result<(Vec<u8>, &str), CatalogError> {
    let mut out = Vec::new();
    let mut count = 0_usize;
    loop {
        s = s.trim_start();
        if let Some(rest) = s.strip_prefix(')') {
            if count == 0 {
                return Err(CatalogError::InvalidInput(
                    "LDAP 复合过滤表达式 (&/|) 内至少需要一个子条件".into(),
                ));
            }
            return Ok((out, rest));
        }
        let (child, next) = parse_filter_expr(s)?;
        out.extend_from_slice(&child);
        count += 1;
        s = next;
    }
}

fn unescape_ldap_filter_bytes(raw: &str) -> Result<Vec<u8>, CatalogError> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            if i + 2 >= bytes.len() {
                return Err(CatalogError::InvalidInput(
                    "LDAP 过滤器转义序列不完整（须为 \\XX 两位十六进制）".into(),
                ));
            }
            let hex_str = std::str::from_utf8(&bytes[i + 1..i + 3]).map_err(|_| {
                CatalogError::InvalidInput("LDAP 过滤器转义字符不是有效十六进制".into())
            })?;
            let val = u8::from_str_radix(hex_str, 16).map_err(|_| {
                CatalogError::InvalidInput(format!("无效的 LDAP 十六进制转义: \\{hex_str}"))
            })?;
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Ok(out)
}

// ============================================================================
// Minimal Safe ASN.1 BER Primitives (RFC 4511)
// ============================================================================

fn encode_ber_len(len: usize) -> Vec<u8> {
    if len < 128 {
        vec![len as u8]
    } else if len <= 0xff {
        vec![0x81, len as u8]
    } else if len <= 0xffff {
        vec![0x82, (len >> 8) as u8, (len & 0xff) as u8]
    } else {
        vec![
            0x84,
            ((len >> 24) & 0xff) as u8,
            ((len >> 16) & 0xff) as u8,
            ((len >> 8) & 0xff) as u8,
            (len & 0xff) as u8,
        ]
    }
}

fn encode_ber_tlv(tag: u8, value: &[u8]) -> Vec<u8> {
    let len_bytes = encode_ber_len(value.len());
    let mut out = Vec::with_capacity(1 + len_bytes.len() + value.len());
    out.push(tag);
    out.extend_from_slice(&len_bytes);
    out.extend_from_slice(value);
    out
}

fn encode_ber_octet_str(bytes: &[u8]) -> Vec<u8> {
    encode_ber_tlv(0x04, bytes)
}

fn encode_ber_bool(v: bool) -> Vec<u8> {
    encode_ber_tlv(0x01, &[if v { 0xff } else { 0x00 }])
}

fn encode_ber_int(v: i32) -> Vec<u8> {
    encode_ber_signed(0x02, v)
}

fn encode_ber_enum(v: i32) -> Vec<u8> {
    encode_ber_signed(0x0a, v)
}

fn encode_ber_signed(tag: u8, v: i32) -> Vec<u8> {
    let be = v.to_be_bytes();
    let mut start = 0;
    while start < 3 {
        if (be[start] == 0x00 && (be[start + 1] & 0x80) == 0)
            || (be[start] == 0xff && (be[start + 1] & 0x80) != 0)
        {
            start += 1;
        } else {
            break;
        }
    }
    encode_ber_tlv(tag, &be[start..])
}

fn parse_ber_tlv(input: &[u8]) -> Result<(u8, &[u8], &[u8]), CatalogError> {
    if input.len() < 2 {
        return Err(CatalogError::Internal("ASN.1 BER 数据长度不足".into()));
    }
    let tag = input[0];
    let b = input[1];
    let (len, header_len) = if (b & 0x80) == 0 {
        (usize::from(b), 2_usize)
    } else {
        let n = usize::from(b & 0x7f);
        if n == 0 || n > 4 || input.len() < 2 + n {
            return Err(CatalogError::Internal("ASN.1 BER 长度头越界".into()));
        }
        let mut l = 0_usize;
        for &byte in &input[2..2 + n] {
            l = (l << 8) | usize::from(byte);
        }
        (l, 2 + n)
    };
    if input.len() < header_len + len {
        return Err(CatalogError::Internal("ASN.1 BER 内容长度越界".into()));
    }
    Ok((
        tag,
        &input[header_len..header_len + len],
        &input[header_len + len..],
    ))
}

fn decode_ber_int(bytes: &[u8]) -> Result<i32, CatalogError> {
    if bytes.is_empty() || bytes.len() > 4 {
        return Err(CatalogError::Internal("ASN.1 整数长度非法".into()));
    }
    let mut acc = if (bytes[0] & 0x80) != 0 {
        -1_i32
    } else {
        0_i32
    };
    for &b in bytes {
        acc = (acc << 8) | i32::from(b);
    }
    Ok(acc)
}

fn parse_ldap_result(bytes: &[u8]) -> Result<(i32, String), CatalogError> {
    let (code_tag, code_bytes, rest) = parse_ber_tlv(bytes)?;
    if code_tag != 0x0a {
        return Err(CatalogError::Internal("LDAPResult 缺少 resultCode".into()));
    }
    let code = decode_ber_int(code_bytes)?;
    let (_matched_tag, _matched_dn, rest) = parse_ber_tlv(rest)?;
    let (_diag_tag, diag_bytes, _) = parse_ber_tlv(rest)?;
    let diag = String::from_utf8_lossy(diag_bytes).trim().to_string();
    Ok((code, diag))
}

fn parse_search_entry(bytes: &[u8]) -> Result<LdapSearchEntry, CatalogError> {
    let (dn_tag, dn_bytes, rest) = parse_ber_tlv(bytes)?;
    if dn_tag != 0x04 {
        return Err(CatalogError::Internal(
            "SearchResultEntry objectName 类型非法".into(),
        ));
    }
    let dn = String::from_utf8_lossy(dn_bytes).to_string();
    let (attrs_tag, mut attrs_bytes, _) = parse_ber_tlv(rest)?;
    if attrs_tag != 0x30 {
        return Err(CatalogError::Internal(
            "SearchResultEntry PartialAttributeList 类型非法".into(),
        ));
    }
    let mut attrs: HashMap<String, Vec<String>> = HashMap::new();
    while !attrs_bytes.is_empty() {
        let (seq_tag, seq_body, next_attrs) = parse_ber_tlv(attrs_bytes)?;
        attrs_bytes = next_attrs;
        if seq_tag != 0x30 {
            continue;
        }
        let (type_tag, type_bytes, vals_rest) = parse_ber_tlv(seq_body)?;
        if type_tag != 0x04 {
            continue;
        }
        let attr_name = String::from_utf8_lossy(type_bytes).to_ascii_lowercase();
        let (set_tag, mut set_bytes, _) = parse_ber_tlv(vals_rest)?;
        if set_tag != 0x31 {
            continue;
        }
        let mut values = Vec::new();
        while !set_bytes.is_empty() {
            let (val_tag, val_bytes, next_vals) = parse_ber_tlv(set_bytes)?;
            set_bytes = next_vals;
            if val_tag == 0x04
                && let Ok(s) = std::str::from_utf8(val_bytes)
            {
                values.push(s.to_string());
            }
        }
        attrs.insert(attr_name, values);
    }
    Ok(LdapSearchEntry { dn, attrs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[test]
    fn escapes_rfc4515_injection_characters_and_compiles_gwt_filter() {
        let malicious = "admin*)(|(uid=*";
        let escaped = escape_ldap_filter_value(malicious);
        assert_eq!(escaped, "admin\\2a\\29\\28|\\28uid=\\2a");
        let filter = DEFAULT_SEARCH_PATTERN.replace("{0}", &escaped);
        let ber = compile_ldap_filter(&filter).expect("compiled RFC 4515 filter");
        assert_eq!(ber[0], 0xa0); // outer AND
    }

    #[tokio::test]
    async fn authenticates_against_mock_ldapv3_server_and_blocks_empty_password() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock ldap");
        let port = listener.local_addr().expect("local addr").port();

        tokio::spawn(async move {
            // Connection 1: Search request + Unbind
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 512];
                let _ = sock.read(&mut buf).await;
                // Reply SearchResultEntry (msgId=1, dn="cn=张三,ou=users,dc=cangling,dc=cn", uid="zhangsan", displayName="张三", mail="zs@cangling.cn")
                let attr_uid = encode_ber_tlv(
                    0x30,
                    &[
                        encode_ber_octet_str(b"uid"),
                        encode_ber_tlv(0x31, &encode_ber_octet_str(b"zhangsan")),
                    ]
                    .concat(),
                );
                let attr_disp = encode_ber_tlv(
                    0x30,
                    &[
                        encode_ber_octet_str(b"displayName"),
                        encode_ber_tlv(0x31, &encode_ber_octet_str("张三".as_bytes())),
                    ]
                    .concat(),
                );
                let attr_mail = encode_ber_tlv(
                    0x30,
                    &[
                        encode_ber_octet_str(b"mail"),
                        encode_ber_tlv(0x31, &encode_ber_octet_str(b"zs@cangling.cn")),
                    ]
                    .concat(),
                );
                let entry_op = encode_ber_tlv(
                    0x64,
                    &[
                        encode_ber_octet_str("cn=张三,ou=users,dc=cangling,dc=cn".as_bytes()),
                        encode_ber_tlv(0x30, &[attr_uid, attr_disp, attr_mail].concat()),
                    ]
                    .concat(),
                );
                let entry_msg = encode_ber_tlv(0x30, &[encode_ber_int(1), entry_op].concat());
                let done_op = encode_ber_tlv(
                    0x65,
                    &[
                        encode_ber_enum(0),
                        encode_ber_octet_str(b""),
                        encode_ber_octet_str(b""),
                    ]
                    .concat(),
                );
                let done_msg = encode_ber_tlv(0x30, &[encode_ber_int(1), done_op].concat());
                let _ = sock.write_all(&entry_msg).await;
                let _ = sock.write_all(&done_msg).await;
            }

            // Connection 2: User Simple Bind (accept "Secret2026!")
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 512];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let ok = buf[..n]
                    .windows(b"Secret2026!".len())
                    .any(|w| w == b"Secret2026!");
                let bind_resp = encode_ber_tlv(
                    0x61,
                    &[
                        encode_ber_enum(if ok { 0 } else { 49 }),
                        encode_ber_octet_str(b""),
                        encode_ber_octet_str(b""),
                    ]
                    .concat(),
                );
                let msg = encode_ber_tlv(0x30, &[encode_ber_int(1), bind_resp].concat());
                let _ = sock.write_all(&msg).await;
            }
        });

        let cfg = LdapAuthConfig {
            enabled: true,
            url: format!("ldap://127.0.0.1:{port}"),
            base_dn: "dc=cangling,dc=cn".into(),
            search_pattern: DEFAULT_SEARCH_PATTERN.into(),
            manager_dn: String::new(),
            manager_password: String::new(),
            default_role: "user".into(),
            skip_tls_verify: false,
        };

        // Empty password must be rejected locally without sending Unauthenticated Bind
        assert!(
            authenticate_ldap_user(&cfg, "zs@cangling.cn", "")
                .await
                .unwrap()
                .is_none()
        );

        let user = authenticate_ldap_user(&cfg, "zs@cangling.cn", "Secret2026!")
            .await
            .expect("ldap auth result")
            .expect("authenticated user");
        assert_eq!(user.username, "zhangsan");
        assert_eq!(user.display_name.as_deref(), Some("张三"));
        assert_eq!(user.email.as_deref(), Some("zs@cangling.cn"));
        assert_eq!(user.dn, "cn=张三,ou=users,dc=cangling,dc=cn");
    }

    #[tokio::test]
    async fn changes_ldap_password_via_rfc3062_extended_operation() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock rfc3062 ldap");
        let port = listener.local_addr().expect("local addr").port();

        tokio::spawn(async move {
            // Connection 1: wrong password bind -> 49
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 512];
                let _ = sock.read(&mut buf).await;
                let bind_resp = encode_ber_tlv(
                    0x61,
                    &[
                        encode_ber_enum(49),
                        encode_ber_octet_str(b""),
                        encode_ber_octet_str(b"invalid credentials"),
                    ]
                    .concat(),
                );
                let msg = encode_ber_tlv(0x30, &[encode_ber_int(1), bind_resp].concat());
                let _ = sock.write_all(&msg).await;
            }

            // Connection 2: valid bind (msgId=1) + RFC 3062 ExtendedRequest 0x77 (msgId=2)
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0_u8; 512];
                let _ = sock.read(&mut buf).await;
                let bind_resp = encode_ber_tlv(
                    0x61,
                    &[
                        encode_ber_enum(0),
                        encode_ber_octet_str(b""),
                        encode_ber_octet_str(b""),
                    ]
                    .concat(),
                );
                let msg1 = encode_ber_tlv(0x30, &[encode_ber_int(1), bind_resp].concat());
                let _ = sock.write_all(&msg1).await;

                let n = sock.read(&mut buf).await.unwrap_or(0);
                let has_oid = buf[..n]
                    .windows(b"1.3.6.1.4.1.1466.20037".len())
                    .any(|w| w == b"1.3.6.1.4.1.1466.20037");
                let has_new_pw = buf[..n]
                    .windows(b"NewSecret2027!".len())
                    .any(|w| w == b"NewSecret2027!");
                let ext_resp = encode_ber_tlv(
                    0x78,
                    &[
                        encode_ber_enum(if has_oid && has_new_pw { 0 } else { 53 }),
                        encode_ber_octet_str(b""),
                        encode_ber_octet_str(b""),
                    ]
                    .concat(),
                );
                let msg2 = encode_ber_tlv(0x30, &[encode_ber_int(2), ext_resp].concat());
                let _ = sock.write_all(&msg2).await;
            }
        });

        let cfg = LdapAuthConfig {
            enabled: true,
            url: format!("ldap://127.0.0.1:{port}"),
            base_dn: "dc=cangling,dc=cn".into(),
            search_pattern: DEFAULT_SEARCH_PATTERN.into(),
            manager_dn: String::new(),
            manager_password: String::new(),
            default_role: "user".into(),
            skip_tls_verify: false,
        };

        let bad = change_ldap_user_password(
            &cfg,
            "zhangsan",
            Some("cn=张三,ou=users,dc=cangling,dc=cn"),
            "WrongOldPwd",
            "NewSecret2027!",
        )
        .await
        .expect("wrong password check");
        assert!(!bad);

        let ok = change_ldap_user_password(
            &cfg,
            "zhangsan",
            Some("cn=张三,ou=users,dc=cangling,dc=cn"),
            "Secret2026!",
            "NewSecret2027!",
        )
        .await
        .expect("rfc3062 password modify");
        assert!(ok);
    }
}
