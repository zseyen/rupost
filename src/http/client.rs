use std::sync::Arc;
use std::time::Duration;

use crate::http::diagnose::validate_ssl_cert_file_env;
use crate::http::request::Request;
use crate::http::response::Response;
use crate::http::timing_connector::{
    ACTIVE_TIMING_SLOT, ConnectSpan, RequestTimingSlot, TimingConnectorLayer, TimingDnsResolver,
};
use crate::http::types::Method;
use crate::{Result, RupostError};
use reqwest_cookie_store::CookieStoreMutex;

/// 构造轻量基础 `reqwest::Client`（统一 Rustls TLS 与超时策略，供探测与辅助模块复用）。
pub fn build_plain_http_client(
    timeout: Duration,
) -> std::result::Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder().timeout(timeout).build()
}

/// N6（外部走查 2026-12-07 回流）：响应体内存上限默认值。
/// 此前 `response.text().await` 无上限整读（64MB 响应峰值 RSS 134–153MB）。
/// 用户裁决（2026-12-07）：默认 **1MiB**，超限行为 = 截断 + 显式警告。
pub const DEFAULT_MAX_RESPONSE_BODY_BYTES: usize = 1024 * 1024;

/// 解析生效上限：rupost.toml `[http] max_response_body_bytes`（省略或 0 = 默认值）。
/// 进程内 OnceLock 首读冻结——与全库 rupost.toml 启动期一次性读取语义一致
/// （ConfigLoader 各消费点均为按需 find_and_load，无热重载先例）。
pub fn resolve_max_response_body_bytes() -> usize {
    static CAP: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *CAP.get_or_init(|| {
        let (cfg, _) = crate::variable::ConfigLoader::find_and_load();
        cfg.and_then(|c| c.http)
            .and_then(|h| h.max_response_body_bytes)
            .filter(|v| *v > 0)
            .unwrap_or(DEFAULT_MAX_RESPONSE_BODY_BYTES)
    })
}

/// N6 SSOT：读响应体至 `cap` 上限——满后继续读到 EOF **边读边丢弃**
/// （连接正常收尾、内存有界）；返回 `(截断前缀, 是否截断)`。
/// UTF-8 处理与 `reqwest::Response::text()` 对齐（lossy）。
/// 调用方在截断时必须产生显式警告（禁止静默截断）。
pub(crate) async fn read_body_capped(
    mut response: reqwest::Response,
    cap: usize,
) -> reqwest::Result<(String, bool)> {
    let mut buf: Vec<u8> = Vec::with_capacity(8 * 1024);
    let mut truncated = false;
    while let Some(chunk) = response.chunk().await? {
        if truncated {
            continue; // 已满：消费剩余字节至 EOF，不再入缓冲
        }
        if buf.len() + chunk.len() <= cap {
            buf.extend_from_slice(&chunk);
        } else {
            let remaining = cap - buf.len();
            buf.extend_from_slice(&chunk[..remaining]);
            truncated = true;
        }
    }
    Ok((String::from_utf8_lossy(&buf).into_owned(), truncated))
}

#[derive(Clone)]
pub struct Client {
    inner: reqwest::Client,
}

impl Default for Client {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Client {
    fn base_builder(ua: &str) -> reqwest::ClientBuilder {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .user_agent(ua)
            .dns_resolver(Arc::new(TimingDnsResolver))
            .connector_layer(TimingConnectorLayer)
    }

    /// Create a new client without cookie support, returning an error instead of panicking
    /// on invalid TLS/environment configuration (e.g. broken `SSL_CERT_FILE`).
    pub fn try_new(user_agent: Option<&str>) -> Result<Self> {
        validate_ssl_cert_file_env()?;
        let ua = user_agent.unwrap_or(concat!("rupost/", env!("CARGO_PKG_VERSION")));
        let inner = Self::base_builder(ua)
            .build()
            .map_err(|e| RupostError::InvalidConfig(format!("Failed to build HTTP client: {e}")))?;
        Ok(Self { inner })
    }

    /// Create a new client without cookie support.
    pub fn new(user_agent: Option<&str>) -> Self {
        Self::try_new(user_agent).expect("Failed to build HTTP client")
    }

    /// Create a new client with cookie store support, returning an error instead of panicking
    /// on invalid TLS/environment configuration (e.g. broken `SSL_CERT_FILE`).
    pub fn try_with_cookie_store(
        cookie_store: Arc<CookieStoreMutex>,
        user_agent: Option<&str>,
    ) -> Result<Self> {
        validate_ssl_cert_file_env()?;
        let ua = user_agent.unwrap_or(concat!("rupost/", env!("CARGO_PKG_VERSION")));
        let inner = Self::base_builder(ua)
            .cookie_store(true)
            .cookie_provider(cookie_store)
            .build()
            .map_err(|e| {
                RupostError::InvalidConfig(format!(
                    "Failed to build HTTP client with cookie store: {e}"
                ))
            })?;
        Ok(Self { inner })
    }

    /// Create a new client with cookie store support.
    ///
    /// # Arguments
    /// * `cookie_store` - The cookie store to use for automatic cookie handling.
    pub fn with_cookie_store(
        cookie_store: Arc<CookieStoreMutex>,
        user_agent: Option<&str>,
    ) -> Self {
        Self::try_with_cookie_store(cookie_store, user_agent)
            .expect("Failed to build HTTP client with cookie store")
    }

    fn build_reqwest(&self, request: Request) -> Result<reqwest::RequestBuilder> {
        let url = if request.query_params.is_empty() {
            reqwest::Url::parse(&request.url.to_string())?
        } else {
            reqwest::Url::parse_with_params(&request.url.to_string(), &request.query_params)?
        };
        let method = match request.method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
            Method::Put => reqwest::Method::PUT,
            Method::Delete => reqwest::Method::DELETE,
            Method::Patch => reqwest::Method::PATCH,
            Method::Head => reqwest::Method::HEAD,
            Method::Options => reqwest::Method::OPTIONS,
        };
        let mut req = self.inner.request(method, url).headers(request.headers);

        if let Some(timeout) = request.timeout {
            req = req.timeout(timeout);
        }

        if let Some(body) = request.body {
            req = req.body(body);
        }

        Ok(req)
    }

    /// 执行请求并捕获单连接时序观测区间（`ConnectSpan`）。
    /// 连接池复用时 `ConnectSpan` 为 `None`。
    pub async fn execute_raw_with_timing(
        &self,
        request: Request,
    ) -> Result<(reqwest::Response, Duration, Option<ConnectSpan>)> {
        let req = self.build_reqwest(request)?;
        let slot = Arc::new(RequestTimingSlot::default());
        let start = std::time::Instant::now();
        let response = ACTIVE_TIMING_SLOT
            .scope(slot.clone(), async { req.send().await })
            .await?;
        let ttfb = start.elapsed();
        let span = slot.take_span();
        Ok((response, ttfb, span))
    }

    pub async fn execute_raw(&self, request: Request) -> Result<(reqwest::Response, Duration)> {
        let (response, ttfb, _) = self.execute_raw_with_timing(request).await?;
        Ok((response, ttfb))
    }

    pub async fn execute(&self, request: Request) -> Result<Response> {
        let start = std::time::Instant::now();
        let (response, ttfb) = self.execute_raw(request).await?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        // N6：响应体有界读取（replay 链路）——截断由与快照的比较差异显式暴露
        //（复现包快照侧本有 256KB 工件截断，二级语义并存）
        let (body, _truncated) =
            read_body_capped(response, resolve_max_response_body_bytes()).await?;
        let total_duration = start.elapsed();
        let transfer = total_duration.saturating_sub(ttfb);

        Response::new(status, headers, body, total_duration, ttfb, transfer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 裸 TCP 服务：两段写出发给定 body 字节后关闭连接（可中途让出，制造多 chunk）。
    async fn spawn_raw_body_server(
        body_part1: &[u8],
        body_part2: &[u8],
    ) -> (String, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let p1 = body_part1.to_vec();
        let p2 = body_part2.to_vec();
        let total = p1.len() + p2.len();
        let handle = tokio::spawn(async move {
            let Ok((mut sock, _)) = listener.accept().await else {
                return;
            };
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut buf = vec![0u8; 4096];
            let _ = sock.read(&mut buf).await; // 读掉请求头即可
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(head.as_bytes()).await;
            let _ = sock.write_all(&p1).await;
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            let _ = sock.write_all(&p2).await;
        });
        (format!("http://{addr}"), handle)
    }

    async fn fetch_body_capped(url: &str, cap: usize) -> reqwest::Result<(String, bool)> {
        let resp = reqwest::Client::new().get(url).send().await?;
        read_body_capped(resp, cap).await
    }

    /// N6 SSOT 语义：恰等于上限 → 不截断；超限 → 前缀恰为 cap 且 truncated=true。
    #[tokio::test]
    async fn test_read_body_capped_boundary_and_truncation() {
        // 恰好等于 cap
        let body = vec![b'a'; 100];
        let (url, srv) = spawn_raw_body_server(&body, &[]).await;
        let (out, truncated) = fetch_body_capped(&url, 100).await.unwrap();
        srv.abort();
        assert!(!truncated);
        assert_eq!(out.len(), 100);

        // 超限：分两段写，第二段跨界
        let p1 = vec![b'b'; 60];
        let p2 = vec![b'c'; 60];
        let (url, srv) = spawn_raw_body_server(&p1, &p2).await;
        let (out, truncated) = fetch_body_capped(&url, 100).await.unwrap();
        srv.abort();
        assert!(truncated);
        assert_eq!(out.len(), 100, "截断前缀必须恰为 cap 字节");
        assert!(out.starts_with(&"b".repeat(60)));
        assert!(out.ends_with(&"c".repeat(40)));
    }

    /// 短于上限 + lossy UTF-8：非 UTF-8 字节按 text() 同型 lossy 保留可读部分。
    #[tokio::test]
    async fn test_read_body_capped_lossy_utf8_under_cap() {
        let mut raw = vec![0xFF, b'o', b'k', 0xFE];
        raw.extend_from_slice(b"tail");
        let (url, srv) = spawn_raw_body_server(&raw, &[]).await;
        let (out, truncated) = fetch_body_capped(&url, 1024).await.unwrap();
        srv.abort();
        assert!(!truncated);
        assert!(out.contains("ok") && out.contains("tail"), "lossy: {out}");
    }

    /// F3：validate_ssl_cert_file_path 对缺失或空 PEM 文件返回 InvalidConfig 而非 panic。
    #[test]
    fn test_validate_ssl_cert_file_path_rejects_missing_and_empty() {
        use crate::http::validate_ssl_cert_file_path;
        use std::fs;

        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope.pem");
        let err = validate_ssl_cert_file_path(&missing).unwrap_err();
        assert!(
            matches!(err, RupostError::InvalidConfig(ref m) if m.contains("Failed to read SSL_CERT_FILE")),
            "expected InvalidConfig for missing file, got: {err:?}"
        );

        let empty = dir.path().join("empty.pem");
        fs::write(&empty, "").unwrap();
        let err = validate_ssl_cert_file_path(&empty).unwrap_err();
        assert!(
            matches!(err, RupostError::InvalidConfig(ref m) if m.contains("Failed to load SSL_CERT_FILE")),
            "expected InvalidConfig for empty file, got: {err:?}"
        );
    }
}
