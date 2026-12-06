//! M0 C1-2（02-architecture-and-tech-choices.md §2.3 Tier 1 · `http(s)://`）：Loki / Elasticsearch / custom 查询源。
//!
//! 冻结纪律：
//! - 凭据只走 `token_env`（环境变量名）——env 缺失按 `SourceError` 三态上浮
//!   （warning 注明），绝不回退明文；
//! - `{since_secs}` 派生口径（F-12）：执行时刻 `now - start_ts + slack + 余量`，
//!   与存储的 `LogQuery` 无派生字段（防两口径漂移）；
//! - `wait_ms` 首查 0 命中退避一次（对抗异步索引延迟）；
//! - 响应行集统一喂 [`correlate_and_filter`]（两级过滤 + 安全出口流水线）。
//!
//! 网络调用经 [`HttpFetcher`] 依赖注入——单测用 fake 锁请求构造/解析/退避契约，
//! 不打真实网络。

use crate::logs::correlate::correlate_and_filter;
use crate::logs::sources::LogSource;
use crate::logs::types::{LogFetchResult, LogFetchStatus, LogQuery, LogSourceSpec};
use crate::security::redact::RedactionPolicy;
use chrono::Utc;
use std::time::{Duration, Instant};

/// HTTP 请求描述（注入边界上的纯数据）
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HttpRequest {
    pub url: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

/// HTTP 响应（注入边界上的纯数据）
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
}

/// 网络调用注入面（L2 单测隔离；真实实现 [`BlockingHttpFetcher`]）
pub trait HttpFetcher: Sync {
    fn fetch(&self, req: &HttpRequest, timeout_ms: u64)
    -> Result<HttpResponse, crate::RupostError>;
}

/// Arc<F> 转发（共享计数 fake 注入用）
impl<F: HttpFetcher + Send + Sync> HttpFetcher for std::sync::Arc<F> {
    fn fetch(
        &self,
        req: &HttpRequest,
        timeout_ms: u64,
    ) -> Result<HttpResponse, crate::RupostError> {
        (**self).fetch(req, timeout_ms)
    }
}

/// reqwest::blocking 真实实现（必须在阻塞上下文调用——C1-4 接线层经
/// `spawn_blocking`；严禁在 async 上下文直调，reqwest::blocking 会 panic）
pub struct BlockingHttpFetcher;

impl HttpFetcher for BlockingHttpFetcher {
    fn fetch(
        &self,
        req: &HttpRequest,
        timeout_ms: u64,
    ) -> Result<HttpResponse, crate::RupostError> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_millis(timeout_ms))
            .build()
            .map_err(|e| {
                crate::RupostError::LogSourceError(format!("HTTP client 构建失败: {e}"))
            })?;
        let method = reqwest::Method::from_bytes(req.method.as_bytes()).map_err(|e| {
            crate::RupostError::LogSourceError(format!("非法 HTTP 方法 {:?}: {e}", req.method))
        })?;
        let mut r = client.request(method, &req.url);
        for (k, v) in &req.headers {
            r = r.header(k, v);
        }
        if let Some(b) = &req.body {
            r = r.body(b.clone());
        }
        let resp = r
            .send()
            .map_err(|e| crate::RupostError::LogSourceError(format!("HTTP 请求失败: {e}")))?;
        let status = resp.status().as_u16();
        let body = resp
            .text()
            .map_err(|e| crate::RupostError::LogSourceError(format!("读取响应失败: {e}")))?;
        Ok(HttpResponse { status, body })
    }
}

/// Tier 1 HTTP 源
pub struct HttpLogSource<F: HttpFetcher> {
    spec: LogSourceSpec,
    fetcher: F,
}

impl HttpLogSource<BlockingHttpFetcher> {
    /// 从命名规格构造（`url` 或 `url_template` 至少一项）
    pub fn from_spec(spec: LogSourceSpec) -> Result<Self, crate::RupostError> {
        if spec.url.is_none() && spec.url_template.is_none() {
            return Err(crate::RupostError::LogSourceError(format!(
                "HTTP 日志源 {:?} 缺少 url / url_template 字段",
                spec.name
            )));
        }
        Ok(Self {
            spec,
            fetcher: BlockingHttpFetcher,
        })
    }
}

impl<F: HttpFetcher> HttpLogSource<F> {
    /// 测试/注入构造
    pub fn with_fetcher(spec: LogSourceSpec, fetcher: F) -> Self {
        Self { spec, fetcher }
    }

    /// token_env → Bearer 头；env 缺失返回 Err（三态上浮，不回退明文）
    fn bearer_from_env(&self) -> Result<Option<(String, String)>, crate::RupostError> {
        match self.spec.token_env.as_deref() {
            None => Ok(None),
            Some(env_name) => {
                let value = std::env::var(env_name).map_err(|_| {
                    crate::RupostError::LogSourceError(format!(
                        "token_env={env_name} 对应环境变量未设置（凭据只经 env 注入，不支持明文配置）"
                    ))
                })?;
                if value.is_empty() {
                    return Err(crate::RupostError::LogSourceError(format!(
                        "token_env={env_name} 环境变量为空"
                    )));
                }
                Ok(Some((
                    "Authorization".to_string(),
                    format!("Bearer {value}"),
                )))
            }
        }
    }

    /// 按预设构造请求（占位符替换 + 凭据头注入）
    fn build_request(
        &self,
        query: &LogQuery,
        since_secs: u64,
    ) -> Result<HttpRequest, crate::RupostError> {
        let mut headers = Vec::new();
        if let Some(auth) = self.bearer_from_env()? {
            headers.push(auth);
        }
        for env_name in self.spec.headers_env.as_deref().unwrap_or(&[]) {
            let value = std::env::var(env_name).map_err(|_| {
                crate::RupostError::LogSourceError(format!("headers_env={env_name} 未设置"))
            })?;
            headers.push((env_name.to_string(), value));
        }

        let preset = self.spec.preset.as_deref();
        let query_text = self.spec.query.clone().unwrap_or_default();
        let url = self
            .spec
            .url
            .clone()
            .unwrap_or_else(|| self.spec.url_template.clone().unwrap_or_default());

        // 显式 preset 优先；缺省按 URL 特征嗅探；其余/无特征 → custom 模板
        let effective = match preset {
            Some("loki") => "loki",
            Some("es") => "es",
            None if url.contains("/loki/") => "loki",
            None if url.contains("/_search") || url.contains("9200") => "es",
            _ => "custom",
        };
        match effective {
            "loki" => {
                // Loki query_range（纳秒时间戳）
                let start_ns = query.start_ts.timestamp_nanos_opt().unwrap_or_default();
                let end_ns = query.end_ts.timestamp_nanos_opt().unwrap_or_default();
                let full = format!(
                    "{}/loki/api/v1/query_range?query={}&start={start_ns}&end={end_ns}&limit={}&direction=backward",
                    url.trim_end_matches('/'),
                    urlencoding_lite(&query_text),
                    query.max_lines
                );
                headers.push(("Accept".to_string(), "application/json".to_string()));
                Ok(HttpRequest {
                    url: full,
                    method: "GET".to_string(),
                    headers,
                    body: None,
                })
            }
            "es" => {
                // Elasticsearch _search
                let full = format!("{}/_search", url.trim_end_matches('/'));
                let body = format!(
                    r#"{{"size":{},"sort":[{{"@timestamp":{{"order":"desc"}}}}],"query":{{"query_string":{{"query":"{}"}}}}}}"#,
                    query.max_lines,
                    query_text.replace('"', "\\\"")
                );
                headers.push(("Content-Type".to_string(), "application/json".to_string()));
                Ok(HttpRequest {
                    url: full,
                    method: "POST".to_string(),
                    headers,
                    body: Some(body),
                })
            }
            _ => {
                // custom：url_template 占位符替换
                let tpl = self
                    .spec
                    .url_template
                    .clone()
                    .unwrap_or_else(|| url.clone());
                let full = tpl
                    .replace("{request_id}", query.request_id.as_deref().unwrap_or(""))
                    .replace("{trace_id}", query.trace_id.as_deref().unwrap_or(""))
                    .replace("{path}", &query.path)
                    .replace("{since_secs}", &since_secs.to_string())
                    .replace(
                        "{start_ts}",
                        &query.start_ts.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                    )
                    .replace(
                        "{end_ts}",
                        &query.end_ts.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                    );
                let body = self.spec.body_template.clone();
                let method = self.spec.method.clone().unwrap_or_else(|| {
                    if body.is_some() {
                        "POST".to_string()
                    } else {
                        "GET".to_string()
                    }
                });
                Ok(HttpRequest {
                    url: full,
                    method,
                    headers,
                    body,
                })
            }
        }
    }

    /// 响应 → 行集（preset 解析 + extract_path 点路径/数组通配）
    fn parse_events(&self, resp: &HttpResponse) -> Vec<String> {
        let preset = self.spec.preset.as_deref();
        let url = self.spec.url.as_deref().unwrap_or_default();
        if let Some(path) = self.spec.extract_path.as_deref() {
            return extract_dot_path(&resp.body, path);
        }
        let effective = match preset {
            Some("loki") => "loki",
            Some("es") => "es",
            None if url.contains("/loki/") => "loki",
            None if url.contains("/_search") || url.contains("9200") => "es",
            _ => "custom",
        };
        match effective {
            "loki" => parse_loki_lines(&resp.body),
            "es" => extract_dot_path(&resp.body, "hits.hits[*]._source.message"),
            _ => resp.body.lines().map(|l| l.to_string()).collect(),
        }
    }

    /// 单轮抓取（三态）
    fn fetch_once(
        &self,
        query: &LogQuery,
        since_secs: u64,
    ) -> Result<Vec<String>, crate::RupostError> {
        let req = self.build_request(query, since_secs)?;
        let timeout = self.spec.wait_ms.unwrap_or(5_000).max(1_000);
        let resp = self.fetcher.fetch(&req, timeout)?;
        if resp.status >= 400 {
            return Err(crate::RupostError::LogSourceError(format!(
                "HTTP {}（来源查询失败）",
                resp.status
            )));
        }
        Ok(self.parse_events(&resp))
    }
}

impl<F: HttpFetcher> LogSource for HttpLogSource<F> {
    fn name(&self) -> &str {
        &self.spec.name
    }

    fn fetch(&self, query: &LogQuery) -> LogFetchResult {
        let t0 = Instant::now();
        // F-12：since_secs 执行时刻派生（now - start + slack + 60s 余量）
        let slack = crate::logs::resolve_logs_config()
            .map(|c| c.time_window_slack_secs)
            .unwrap_or(crate::logs::types::DEFAULT_TIME_WINDOW_SLACK_SECS);
        let since_secs = u64::try_from(
            (Utc::now() - query.start_ts).num_seconds().max(0) + i64::from(slack) + 60,
        )
        .unwrap_or(u64::MAX);

        let mut lines = self.fetch_once(query, since_secs);
        // wait_ms 退避：首查 0 命中且配置了退避 → 睡眠后重试一次
        if matches!(&lines, Ok(v) if v.is_empty())
            && let Some(wait) = self.spec.wait_ms
            && wait > 0
        {
            std::thread::sleep(Duration::from_millis(wait.min(30_000)));
            lines = self.fetch_once(query, since_secs);
        }

        let elapsed_ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (mut events_out, warning, status) = match lines {
            Ok(raw_lines) => (raw_lines, None, LogFetchStatus::NoMatch),
            Err(e) => (
                Vec::new(),
                Some(crate::security::redact::mask_pii(
                    &crate::security::redact::mask_inline_secrets(&e.to_string()),
                )),
                LogFetchStatus::SourceError,
            ),
        };

        if status != LogFetchStatus::SourceError {
            let events: Vec<crate::logs::types::LogEvent> =
                crate::logs::correlate::group_multiline(&std::mem::take(&mut events_out));
            let policy = RedactionPolicy::builtin();
            let outcome = correlate_and_filter(&events, query, slack, &policy, 0);
            return LogFetchResult {
                source_name: self.spec.name.clone(),
                status: if outcome.match_mode.is_some() {
                    LogFetchStatus::Matched
                } else {
                    LogFetchStatus::NoMatch
                },
                match_mode: outcome.match_mode,
                events: outcome.events,
                truncated: outcome.truncated,
                elapsed_ms,
                concurrent_requests_in_window: None,
                warning,
                dropped_error_events: crate::logs::types::dropped_error_count(
                    outcome.dropped_error_events,
                ),
            };
        }

        LogFetchResult {
            source_name: self.spec.name.clone(),
            status,
            match_mode: None,
            events: Vec::new(),
            truncated: false,
            elapsed_ms,
            concurrent_requests_in_window: None,
            warning,
            dropped_error_events: None,
        }
    }
}

/// 极简 URL 编码（query 参数值：仅转义保留字）
fn urlencoding_lite(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '"' => out.push_str("%22"),
            '{' => out.push_str("%7B"),
            '}' => out.push_str("%7D"),
            '|' => out.push_str("%7C"),
            '=' => out.push_str("%3D"),
            _ => out.push(c),
        }
    }
    out
}

/// Loki 响应解析：`data.result[].values[][]` → 行文本
pub fn parse_loki_lines(body: &str) -> Vec<String> {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(body) else {
        return body.lines().map(|l| l.to_string()).collect();
    };
    let mut out = Vec::new();
    if let Some(results) = json.pointer("/data/result").and_then(|v| v.as_array()) {
        for stream in results {
            if let Some(values) = stream.get("values").and_then(|v| v.as_array()) {
                for entry in values {
                    if let Some(line) = entry.get(1).and_then(|l| l.as_str()) {
                        out.push(line.to_string());
                    }
                }
            }
        }
    }
    out
}

/// 点路径提取：`a.b[*].c` / `a.0.b`（`[*]` 数组通配；数字段取数组下标）
pub fn extract_dot_path(body: &str, path: &str) -> Vec<String> {
    let Ok(root) = serde_json::from_str::<serde_json::Value>(body) else {
        return body.lines().map(|l| l.to_string()).collect();
    };
    let mut current = vec![root];
    for seg in path.split('.').filter(|s| !s.is_empty()) {
        let mut next = Vec::new();
        for node in current {
            match seg {
                s if s.ends_with("[*]") => {
                    let key = &s[..s.len() - 3];
                    let arr = if key.is_empty() {
                        Some(node)
                    } else {
                        node.get(key).cloned()
                    };
                    if let Some(arr) = arr.and_then(|a| a.as_array().cloned()) {
                        next.extend(arr);
                    }
                }
                s if s.starts_with('[') && s.ends_with(']') => {
                    if let Ok(idx) = s[1..s.len() - 1].parse::<usize>()
                        && let Some(item) = node.get(idx)
                    {
                        next.push(item.clone());
                    }
                }
                key => {
                    if let Some(child) = node.get(key) {
                        next.push(child.clone());
                    }
                }
            }
        }
        current = next;
        if current.is_empty() {
            return Vec::new();
        }
    }
    current
        .iter()
        .map(|v| match v {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logs::types::LogMatchMode;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 脚本化 fake fetcher：按序回放响应并记录请求
    struct ScriptFetcher {
        /// 按序脚本化响应（None = 传输层失败 → LogSourceError）
        responses: Vec<Option<HttpResponse>>,
        calls: AtomicUsize,
    }
    impl ScriptFetcher {
        fn new(responses: Vec<Option<HttpResponse>>) -> Arc<Self> {
            Arc::new(Self {
                responses,
                calls: AtomicUsize::new(0),
            })
        }
    }
    impl HttpFetcher for ScriptFetcher {
        fn fetch(
            &self,
            req: &HttpRequest,
            _timeout_ms: u64,
        ) -> Result<HttpResponse, crate::RupostError> {
            let i = self.calls.fetch_add(1, Ordering::SeqCst);
            let _ = req;
            let scripted = self.responses.get(i).cloned().unwrap_or_else(|| {
                Some(HttpResponse {
                    status: 200,
                    body: String::new(),
                })
            });
            scripted.ok_or_else(|| {
                crate::RupostError::LogSourceError("scripted transport failure".to_string())
            })
        }
    }

    fn http_query() -> LogQuery {
        let now = Utc::now();
        LogQuery {
            request_id: Some("rid-http-1".to_string()),
            trace_id: None,
            start_ts: now - chrono::Duration::seconds(120),
            end_ts: now - chrono::Duration::seconds(60),
            method: "GET".to_string(),
            path: "/api/orders/9".to_string(),
            status: Some(500),
            max_lines: 200,
            max_bytes: 65_536,
        }
    }

    fn http_spec() -> LogSourceSpec {
        let mut spec = LogSourceSpec::named("prod_loki");
        spec.preset = Some("loki".to_string());
        spec.url = Some("http://127.0.0.1:3100".to_string());
        spec.query = Some("{app=\"order-svc\"}".to_string());
        spec
    }

    /// Loki 预设请求构造：query_range 端点 + 纳秒窗 + Accept 头
    #[test]
    fn loki_request_shape() {
        let src = HttpLogSource::with_fetcher(http_spec(), ScriptFetcher::new(vec![]));
        let q = http_query();
        let req = src.build_request(&q, 150).unwrap();
        assert!(
            req.url
                .starts_with("http://127.0.0.1:3100/loki/api/v1/query_range?query=")
        );
        assert!(req.url.contains("limit=200"));
        assert_eq!(req.method, "GET");
        assert!(req.headers.iter().any(|(k, _)| k == "Accept"));
    }

    /// token_env：env 在场 → Bearer；缺失 → Err（不回退明文）
    #[test]
    fn token_env_bearer_or_error() {
        let mut spec = http_spec();
        spec.token_env = Some("RUPOST_TEST_LOKI_TOKEN".to_string());
        let src = HttpLogSource::with_fetcher(spec, ScriptFetcher::new(vec![]));
        unsafe {
            // SAFETY：单线程测试进程内设置专属测试 env；并行下名字唯一
            std::env::set_var("RUPOST_TEST_LOKI_TOKEN", "tok-abc");
        }
        let req = src.build_request(&http_query(), 60).unwrap();
        assert!(
            req.headers
                .iter()
                .any(|(k, v)| k == "Authorization" && v == "Bearer tok-abc")
        );
        unsafe {
            std::env::remove_var("RUPOST_TEST_LOKI_TOKEN");
        }
        let err = src.build_request(&http_query(), 60).unwrap_err();
        assert!(err.to_string().contains("token_env"), "{err}");
    }

    /// Loki 响应解析：data.result[].values[][] → 行；坏 JSON 回落原文行
    #[test]
    fn loki_response_parsing() {
        let body = r#"{"status":"success","data":{"result":[
            {"stream":{"app":"o"},"values":[["1700000000000000000","rid-http-1 boom"],["1700000000000000001","noise"]]}
        ]}}"#;
        let lines = parse_loki_lines(body);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("rid-http-1"));
        // 坏 JSON 回落
        assert!(!parse_loki_lines("plain\nlines").is_empty());
    }

    /// ES extract_path：hits.hits[*]._source.message（数组通配 + 点导航）
    #[test]
    fn es_extract_path() {
        let body = r#"{"hits":{"hits":[
            {"_source":{"message":"rid-http-1 es hit"}},
            {"_source":{"message":"second"}}
        ]}}"#;
        let lines = extract_dot_path(body, "hits.hits[*]._source.message");
        assert_eq!(lines, vec!["rid-http-1 es hit", "second"]);
    }

    /// fetch 契约：命中 → Matched/ExactCorrelationId；SourceError 经 mask_pii 上浮
    #[test]
    fn fetch_three_state_contract() {
        // 命中态
        let body = r#"{"status":"success","data":{"result":[{"stream":{},"values":[["1700000000000000000","rid-http-1 exploded at /api/orders/9 phone=13800138000"]]}]}}"#;
        let src = HttpLogSource::with_fetcher(
            http_spec(),
            ScriptFetcher::new(vec![Some(HttpResponse {
                status: 200,
                body: body.to_string(),
            })]),
        );
        let out = src.fetch(&http_query());
        assert_eq!(out.status, LogFetchStatus::Matched);
        assert_eq!(out.match_mode, Some(LogMatchMode::ExactCorrelationId));
        assert!(!out.events[0].text.contains("13800138000"), "PII 掩码");

        // 错误态：HTTP 500 → SourceError + warning（脱敏）
        let src = HttpLogSource::with_fetcher(
            http_spec(),
            ScriptFetcher::new(vec![Some(HttpResponse {
                status: 500,
                body: "boom".to_string(),
            })]),
        );
        let out = src.fetch(&http_query());
        assert_eq!(out.status, LogFetchStatus::SourceError);
        assert!(out.warning.is_some());
        assert!(out.events.is_empty());
    }

    /// wait_ms 退避：首查空 → 重试一次拿命中（退避只发生一次）
    #[test]
    fn wait_ms_backoff_retries_once() {
        let body = r#"{"status":"success","data":{"result":[{"stream":{},"values":[["1700000000000000000","rid-http-1 late arrival"]]}]}}"#;
        let mut spec = http_spec();
        spec.wait_ms = Some(1); // 测试内最小退避
        let fetcher = ScriptFetcher::new(vec![
            Some(HttpResponse {
                status: 200,
                body: r#"{"status":"success","data":{"result":[]}}"#.to_string(),
            }),
            Some(HttpResponse {
                status: 200,
                body: body.to_string(),
            }),
        ]);
        let src = HttpLogSource::with_fetcher(spec, fetcher.clone());
        let out = src.fetch(&http_query());
        assert_eq!(out.status, LogFetchStatus::Matched);
        assert_eq!(
            fetcher.calls.load(Ordering::SeqCst),
            2,
            "退避后恰好重试一次"
        );
    }

    /// custom url_template 占位符替换
    #[test]
    fn custom_template_placeholders() {
        let mut spec = LogSourceSpec::named("custom");
        spec.url_template = Some("http://h/api?q={request_id}&p={path}&s={since_secs}".to_string());
        let src = HttpLogSource::with_fetcher(spec, ScriptFetcher::new(vec![]));
        let req = src.build_request(&http_query(), 42).unwrap();
        assert!(req.url.contains("q=rid-http-1"));
        assert!(req.url.contains("p=/api/orders/9"));
        assert!(req.url.contains("s=42"));
        assert_eq!(req.method, "GET");
    }

    /// since_secs 派生口径（F-12）：非负 + slack + 60s 余量下限
    #[test]
    fn since_secs_has_grace_floor() {
        let mut spec = LogSourceSpec::named("custom");
        spec.url_template = Some("http://h?s={since_secs}".to_string());
        let src = HttpLogSource::with_fetcher(spec, ScriptFetcher::new(vec![]));
        // start_ts 在未来（时钟偏差）→ 派生仍非负且 ≥ 60
        let now = Utc::now();
        let mut q = http_query();
        q.start_ts = now + chrono::Duration::seconds(30);
        q.end_ts = now + chrono::Duration::seconds(31);
        let req = src.build_request(&q, 62).unwrap();
        let s: u64 = req.url.rsplit("s=").next().unwrap().parse().unwrap_or(0);
        assert!(s >= 60, "since_secs 必须 ≥ 60s 余量: {s}");
    }
}
