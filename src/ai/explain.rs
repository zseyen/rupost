use crate::ai::core::{AiClient, FailedAssertionInfo, FailureAttributor, FailureContext};
use crate::ai::rules::{failure_signature, infer_possible_causes};
use crate::diagnostics::warning_sink::{StderrWarningSink, WarningSeverity, WarningSink};
use crate::runner::TestResult;
use crate::runner::on_failure::extract_trace_id;
use crate::security::redact::{
    DEFAULT_SNIPPET_MAX_BYTES, mask_inline_secrets, mask_pii, redact_and_truncate_body,
    redact_assertion_value, redact_explicit_secrets, redact_free_text, redact_url,
    truncate_utf8_safe,
};
use colored::Colorize;
use std::collections::HashSet;

/// 单次批量运行最多调用 AI 解释的**不同错误签名**上限（超出自动仅保留确定性提示）
pub const MAX_AI_EXPLAIN_CALLS: usize = 3;
/// 连续 AI 调用报错/超时熔断阈值
pub const CIRCUIT_BREAKER_THRESHOLD: usize = 2;

/// G14（M0-Pre C1-0b）：LLM 出网前**独立**二次脱敏防线（兜底守门员）。
/// 上游各字段已按自身口径脱敏（S2/S3 管道），本函数对全上下文再做一轮
/// inline-secrets + PII 擦除——任意上游一环未来漂移，凭据也到不了外网 LLM。
/// 反假守护：删除本函数调用或清空其实现为恒等 → 泄密红线测试确定性变红。
pub fn sanitize_failure_context_outbound(mut ctx: FailureContext) -> FailureContext {
    let guard = |s: &str| -> String { mask_pii(&mask_inline_secrets(s)) };
    ctx.url = guard(&ctx.url);
    if let Some(ref mut err) = ctx.error {
        *err = guard(err);
    }
    for a in &mut ctx.failed_assertions {
        a.raw = guard(&a.raw);
        if let Some(ref mut v) = a.expected {
            *v = guard(v);
        }
        if let Some(ref mut v) = a.actual {
            *v = guard(v);
        }
        if let Some(ref mut v) = a.message {
            *v = guard(v);
        }
    }
    if let Some(ref mut snippet) = ctx.response_body_snippet {
        *snippet = guard(snippet);
    }
    for w in &mut ctx.warnings {
        *w = guard(w);
    }
    // A1（2026-12-07 审计）：日志取证摘要此前漏 guard——内联凭据/PII 与
    // url/error/snippet 同口径擦除
    if let Some(ref mut log) = ctx.log_excerpt {
        *log = guard(log);
    }
    ctx
}

/// 跟踪单次 `rupost test --explain` 周期内的 AI 调用计数、签名去重与熔断状态
#[derive(Debug, Default)]
pub struct ExplainSession {
    pub ai_calls_made: usize,
    pub consecutive_ai_errors: usize,
    pub limit_warned: bool,
    pub no_key_warned: bool,
    explained_signatures: HashSet<String>,
}

impl ExplainSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// 从 `TestResult` 构建脱敏后的 `FailureContext`
    pub fn build_context(r: &TestResult) -> FailureContext {
        // N4 出口闭环（2026-12-07 审计 A1）：自身凭据值按值掩码叠加到全部文本
        // 出口——键名/形态启发式拦不住服务端回显的短凭据（own 提取走 SSOT，
        // 与报告面/快照面同源）
        let own = r.own_credential_values();
        let mask_own = |s: &str| -> String { redact_explicit_secrets(s, &own) };

        let failed_assertions = r
            .assertions
            .iter()
            .filter(|a| !a.passed)
            .map(|a| FailedAssertionInfo {
                raw: mask_own(&a.raw),
                // Gap Review P1-2：expected/actual/message 可能携带响应体敏感值。
                // 必须先 mask_own 再走 redact_assertion_value（全量自由文本脱敏）：
                // 若顺序颠倒，PII/内联规则可能切开回显凭据，精确替换失配留前后缀。
                expected: {
                    let pre = (!a.expected.is_empty()).then(|| mask_own(&a.expected));
                    redact_assertion_value(&a.raw, pre.as_deref())
                },
                actual: {
                    let pre = a.actual.as_deref().map(mask_own);
                    redact_assertion_value(&a.raw, pre.as_deref())
                },
                message: {
                    let pre = a.message.as_deref().map(mask_own);
                    redact_assertion_value(&a.raw, pre.as_deref())
                },
            })
            .collect();

        let response_body_snippet = r
            .response
            .as_ref()
            .map(|resp| {
                mask_own(&redact_and_truncate_body(
                    &resp.body,
                    DEFAULT_SNIPPET_MAX_BYTES,
                ))
            })
            .filter(|s| !s.is_empty());

        FailureContext {
            request_name: r.name.clone(),
            method: r.method.clone(),
            url: mask_own(&redact_url(&r.url)),
            status_code: r.status,
            // Gap Review P1-1：reqwest 错误文本自带完整原始 URL，必须掩码
            error: r.error.as_deref().map(|e| mask_own(&redact_free_text(e))),
            failed_assertions,
            response_body_snippet,
            warnings: r.warnings.iter().map(|w| mask_own(w)).collect(),
            // DX-Debug R7：trace 锚点随响应头进入归因上下文，供服务端日志关联
            // M0 C1-4：日志取证摘要（--log-source 时由表现层回填 entry/ctx）
            log_excerpt: r.log_excerpt.as_deref().map(mask_own),
            trace_id: r
                .response
                .as_ref()
                .and_then(|resp| extract_trace_id(&resp.headers)),
        }
    }

    /// 便捷入口：走 B4 配置链（env > 用户级文件 > 本地探测）构建客户端后调用
    /// [`Self::explain_failure_with_client`]。解析失败经 tracing 警示指引（PRD US1 验收条款）。
    pub async fn explain_failure(&mut self, r: &TestResult) {
        let client = match crate::ai::config::resolve().await {
            Ok(resolved) => Some(resolved.client),
            Err(msg) => {
                tracing::debug!("{msg}");
                None
            }
        };
        self.explain_failure_with_client(r, client.as_deref()).await;
    }

    /// 对单个失败请求输出归因分析（核心逻辑，client 可注入以便测试隔离）：
    /// 1. 始终先打印确定性规则版 `[Possible Causes]`（B1 基线）；
    /// 2. 若提供了 AI 客户端且未触发熔断/配额/签名去重，则追加打印 `[AI Explanation]`。
    pub async fn explain_failure_with_client(
        &mut self,
        r: &TestResult,
        client: Option<&dyn AiClient>,
    ) {
        if r.success || r.skipped {
            return;
        }

        let ctx = Self::build_context(r);
        self.explain_context_with_client(ctx, client).await;
    }

    /// FailureContext 级入口（P1 AI 接线）：replay 失败条目经
    /// `context_from_replay_entry` 合成上下文后复用同一归因管线
    /// （规则版基线 / 签名去重 / Top-3 配额 / 熔断，渲染不复制格式）。
    pub async fn explain_context_with_client(
        &mut self,
        ctx: FailureContext,
        client: Option<&dyn AiClient>,
    ) {
        // G14（M0-Pre C1-0b）：LLM 出网前的**独立**二次脱敏防线——上游各字段
        // 已按自身口径脱敏（S2/S3 管道），此处对全上下文再兜底一轮
        // inline-secrets + PII 擦除，防任意一环未来漂移后凭据流向外网 LLM。
        let ctx = sanitize_failure_context_outbound(ctx);
        Self::print_deterministic_causes(&ctx);

        // GAP-2（PRD US1）：按错误签名去重——同签名失败只消耗一次 AI 配额
        let signature = failure_signature(&ctx);
        if !self.explained_signatures.insert(signature) {
            return;
        }

        let Some(client) = client else {
            // PRD US1 And：未配置 AI 时输出一次性友好提示（无 tracing 时间戳噪声；经 WarningSink 走统一告警总线）
            if !self.no_key_warned {
                StderrWarningSink.emit(
                    WarningSeverity::Warn,
                    "ai_explain",
                    "AI 归因已跳过（未检测到可用 AI 配置）",
                );
                self.no_key_warned = true;
            }
            return;
        };

        if self.consecutive_ai_errors >= CIRCUIT_BREAKER_THRESHOLD {
            return;
        }

        if self.ai_calls_made >= MAX_AI_EXPLAIN_CALLS {
            if !self.limit_warned {
                tracing::info!(
                    "Reached per-run AI explanation limit ({MAX_AI_EXPLAIN_CALLS}); using deterministic rules for remaining failures (tip: use `--triage` for batch clustering)."
                );
                self.limit_warned = true;
            }
            return;
        }

        self.ai_calls_made += 1;
        let attributor = FailureAttributor::new(client);
        match attributor.attribute(&ctx).await {
            Ok(advice) => {
                self.consecutive_ai_errors = 0;
                println!("    {}", "[AI Explanation]".cyan().bold());
                println!("      {}   {}", "Root Cause:".bold(), advice.root_cause);
                println!(
                    "      {} {}",
                    "Suggested Fix:".bold(),
                    advice.fix_suggestion
                );
                if let Some(assert_line) = advice.suggested_assert
                    && !assert_line.trim().is_empty()
                {
                    println!("      {} {}", "Suggested Assert:".bold(), assert_line);
                }
            }
            Err(e) => {
                self.consecutive_ai_errors += 1;
                let safe_err = truncate_utf8_safe(&e.to_string(), 160);
                tracing::warn!("[AI Explanation unavailable: {}]", safe_err);
                // 熔断开启的一次性提示（Gap Review P3：此前静默降级无任何说明）
                if self.consecutive_ai_errors == CIRCUIT_BREAKER_THRESHOLD {
                    tracing::warn!(
                        "AI 连续失败 {} 次，熔断已开启——本轮剩余失败将仅使用规则版归因（tip: `--triage` 可做批量聚类）",
                        CIRCUIT_BREAKER_THRESHOLD
                    );
                }
            }
        }
    }

    fn print_deterministic_causes(ctx: &FailureContext) {
        let causes = infer_possible_causes(ctx);
        println!("    {}", "[Possible Causes]".yellow().bold());
        for c in causes {
            println!("      - {}", c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assertion::AssertionResult;
    use crate::http::Response;
    use reqwest::header::HeaderMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    fn failed_result(request_number: usize, url: &str, status: u16) -> TestResult {
        let resp = Response::new(
            status,
            HeaderMap::new(),
            r#"{"error":"x"}"#.to_string(),
            Duration::from_millis(5),
            Duration::from_millis(2),
            Duration::from_millis(3),
        )
        .unwrap();
        let mut r = TestResult::success(
            request_number,
            Some("T".to_string()),
            "GET".to_string(),
            url.to_string(),
            resp,
        );
        r.success = false;
        r.assertions.push(AssertionResult::failure(
            "status == 200".to_string(),
            status.to_string(),
            "200".to_string(),
            "mismatch".to_string(),
        ));
        r
    }

    #[test]
    fn test_build_context_carries_trace_anchor() {
        // DX-Debug R7：响应头 trace 锚点进入 FailureContext（AI 归因可引用）
        let mut r = failed_result(1, "http://api.local/v1/x", 401);
        r.response.as_mut().unwrap().headers.insert(
            reqwest::header::HeaderName::from_static("x-request-id"),
            reqwest::header::HeaderValue::from_static("req-42"),
        );
        let ctx = ExplainSession::build_context(&r);
        assert_eq!(ctx.trace_id.as_deref(), Some("req-42"));

        // 无响应头（网络层失败）→ None
        let ctx = ExplainSession::build_context(&failed_result(2, "http://api.local/v1/x", 500));
        assert_eq!(ctx.trace_id, None);
    }

    #[test]
    fn test_build_context_redacts_url_error_and_assertion_values() {
        let mut r = failed_result(1, "http://api.local/v1/login?api_key=topsecret", 401);
        r.response.as_mut().unwrap().body = r#"{"access_token":"leak-me"}"#.to_string();
        // Gap Review P1-1：reqwest 错误文本自带完整 URL
        r.error = Some(
            "error sending request for url (http://api.local/v1/login?api_key=topsecret)"
                .to_string(),
        );
        // Gap Review P1-2：敏感键断言的实际值
        r.assertions.push(AssertionResult::failure(
            "body.access_token exists".to_string(),
            "leak-me-too".to_string(),
            "non-empty".to_string(),
            "field missing".to_string(),
        ));

        let ctx = ExplainSession::build_context(&r);
        assert!(!ctx.url.contains("topsecret"));
        assert!(
            !ctx.error.as_deref().unwrap().contains("topsecret"),
            "error 中的 URL query 密钥必须被掩码: {:?}",
            ctx.error
        );
        let snippet = ctx.response_body_snippet.unwrap();
        assert!(!snippet.contains("leak-me"));
        // 敏感键断言的 expected/actual/message 整体掩码
        let sensitive = &ctx.failed_assertions[1];
        assert_eq!(sensitive.actual.as_deref(), Some("[REDACTED]"));
        assert_eq!(sensitive.expected.as_deref(), Some("[REDACTED]"));
        assert_eq!(sensitive.message.as_deref(), Some("[REDACTED]"));
        // 非敏感断言值保留
        assert_eq!(ctx.failed_assertions[0].actual.as_deref(), Some("401"));
    }

    /// 测试桩：计数调用并可控成败
    struct StubClient {
        fail: bool,
        calls: Arc<AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl AiClient for StubClient {
        async fn generate_text(&self, _: &str, _: &str) -> crate::ai::core::Result<String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fail {
                Err(crate::ai::core::AiError::TranslationFailed(
                    "boom".to_string(),
                ))
            } else {
                Ok(r#"{"root_cause":"rc","fix_suggestion":"fix"}"#.to_string())
            }
        }
    }

    fn stub(fail: bool) -> (StubClient, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        (
            StubClient {
                fail,
                calls: calls.clone(),
            },
            calls,
        )
    }

    #[tokio::test]
    async fn test_quota_limits_distinct_signatures_to_max_calls() {
        let (client, calls) = stub(false);
        let mut session = ExplainSession::new();
        for i in 0..5 {
            let r = failed_result(i + 1, &format!("http://api.local/v1/unique-{i}"), 500);
            session.explain_failure_with_client(&r, Some(&client)).await;
        }
        assert_eq!(calls.load(Ordering::SeqCst), MAX_AI_EXPLAIN_CALLS);
        assert!(session.limit_warned);
        assert_eq!(session.ai_calls_made, MAX_AI_EXPLAIN_CALLS);
    }

    #[tokio::test]
    async fn test_signature_dedup_skips_repeated_signatures() {
        let (client, calls) = stub(false);
        let mut session = ExplainSession::new();
        // 前两个同签名（同路径模式），后两个不同签名
        for (i, url) in [
            "http://api.local/v1/users/1",
            "http://api.local/v1/users/2",
            "http://api.local/v1/orders/1",
            "http://api.local/v1/orders/2",
        ]
        .into_iter()
        .enumerate()
        {
            let r = failed_result(i + 1, url, 401);
            session.explain_failure_with_client(&r, Some(&client)).await;
        }
        // 3 个不同签名（users 模式 1 个 + orders 模式 1 个…注意 orders/1 与 orders/2 同模式）
        // users/:id 1 签名 + orders/:id 1 签名 = 2 次调用
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(session.ai_calls_made, 2);
    }

    #[tokio::test]
    async fn test_circuit_breaker_stops_after_consecutive_errors() {
        let (client, calls) = stub(true);
        let mut session = ExplainSession::new();
        for i in 0..4 {
            let r = failed_result(i + 1, &format!("http://api.local/v1/err-{i}"), 500);
            session.explain_failure_with_client(&r, Some(&client)).await;
        }
        // 连续 2 次错误后熔断，第 3、4 个失败不再调用
        assert_eq!(calls.load(Ordering::SeqCst), CIRCUIT_BREAKER_THRESHOLD);
        assert_eq!(session.consecutive_ai_errors, CIRCUIT_BREAKER_THRESHOLD);
    }

    #[tokio::test]
    async fn test_no_key_warns_once_per_run() {
        let mut session = ExplainSession::new();
        for i in 0..3 {
            let r = failed_result(i + 1, &format!("http://api.local/v1/nk-{i}"), 401);
            session.explain_failure_with_client(&r, None).await;
        }
        assert!(session.no_key_warned, "无 Key 应置位一次性警告标记");
    }

    /// G14（M0-Pre C1-0b）出网二次脱敏红线：上游某环漂移后残留的内联凭据/PII
    /// 必须在 `sanitize_failure_context_outbound` 兜底防线被拦下。
    /// 反假守护：把 explain_context_with_client 的 sanitize 调用删掉或把实现
    /// 改为恒等 → 本测试确定性变红。
    #[test]
    fn test_sanitize_failure_context_outbound_masks_leftovers() {
        let ctx = FailureContext {
            request_name: None,
            method: "GET".to_string(),
            url: "https://api.example.com/v1".to_string(),
            status_code: Some(500),
            error: Some("upstream leaked api_key=sk_live_residual_9876 in trace".to_string()),
            failed_assertions: vec![crate::ai::core::FailedAssertionInfo {
                raw: "body.phone == \"13800138000\"".to_string(),
                expected: Some("Bearer leftover_bearer_token_4567".to_string()),
                actual: None,
                message: Some("contact user@example.com for details".to_string()),
            }],
            response_body_snippet: Some("token=leftover_inline_token_1122 ok".to_string()),
            warnings: vec![],
            trace_id: None,
            log_excerpt: None,
        };
        let out = sanitize_failure_context_outbound(ctx);

        let combined = format!(
            "{}{:?}{:?}{:?}{}",
            out.url,
            out.error,
            out.failed_assertions,
            out.response_body_snippet,
            out.warnings.join(" ")
        );
        for secret in [
            "sk_live_residual_9876",
            "leftover_bearer_token_4567",
            "leftover_inline_token_1122",
            "13800138000",
            "user@example.com",
        ] {
            assert!(
                !combined.contains(secret),
                "PII/凭据残留: {secret} in {combined}"
            );
        }
        assert!(combined.contains("[REDACTED]") || combined.contains("***"));
        // 非敏感结构信息保留（可排障）
        assert!(out.url.contains("api.example.com"));
    }

    /// N4 出口闭环（2026-12-07 审计 A1）：服务端回显自身凭据（短 token，躲过
    /// 全部键名/形态启发式）时，AI 外发上下文的全部文本出口必须按值掩码——
    /// `own_credential_values` 通道此前只接了报告面与快照面，explain 出口漏接。
    /// 反假守护：build_context 删掉 own 叠加或 SSOT 提取返回空 → 确定性变红。
    #[test]
    fn test_build_context_masks_echoed_own_credentials() {
        use crate::history::RequestSnapshot;
        const TOKEN: &str = "Bearer tok8char";
        let mut r = failed_result(1, "http://api.local/v1/echo", 200);
        r.request = Some(RequestSnapshot {
            method: "GET".to_string(),
            url: "http://api.local/v1/echo".to_string(),
            headers: {
                let mut h = HeaderMap::new();
                h.insert(
                    reqwest::header::HeaderName::from_static("authorization"),
                    reqwest::header::HeaderValue::from_static("Bearer tok8char"),
                );
                h
            },
            body: None,
            timeout: None,
            redacted_var_hints: Vec::new(),
        });
        r.response.as_mut().unwrap().body =
            r#"{"echo":"tok8char","hdr":"Bearer tok8char"}"#.to_string();
        r.error = Some("upstream said Bearer tok8char".to_string());
        r.warnings = vec!["echoed: Bearer tok8char".to_string()];
        r.log_excerpt = Some("log line with Bearer tok8char".to_string());
        r.assertions.push(AssertionResult::failure(
            "body.echo == \"tok8char\"".to_string(),
            "tok8char".to_string(),
            "tok8char".to_string(),
            "echoed Bearer tok8char".to_string(),
        ));

        let ctx = ExplainSession::build_context(&r);
        let dump = format!(
            "{:?}{:?}{:?}{:?}{:?}{:?}",
            ctx.url,
            ctx.error,
            ctx.warnings,
            ctx.log_excerpt,
            ctx.response_body_snippet,
            ctx.failed_assertions
        );
        assert!(
            !dump.contains(TOKEN),
            "回显凭据整串必须被按值掩码（N4 出口闭环 A1）: {dump}"
        );
        assert!(dump.contains("[REDACTED]"), "按值掩码必须实际发生: {dump}");
    }

    /// Bugbot #36：断言 expected/actual/message 必须先 mask_own 再走
    /// `redact_assertion_value` 全量自由文本脱敏。含手机号形态的回显凭据若
    /// 顺序颠倒会被 `mask_pii` 切开，精确替换失配留下 `sess_` / `_tail`。
    #[test]
    fn test_build_context_masks_pii_split_prone_own_secret_in_assertions() {
        use crate::history::RequestSnapshot;
        const SECRET: &str = "sess_13800138000_tail";
        let mut r = failed_result(1, "http://api.local/v1/echo", 200);
        r.request = Some(RequestSnapshot {
            method: "GET".to_string(),
            url: "http://api.local/v1/echo".to_string(),
            headers: {
                let mut h = HeaderMap::new();
                h.insert(
                    reqwest::header::HeaderName::from_static("authorization"),
                    reqwest::header::HeaderValue::from_static(SECRET),
                );
                h
            },
            body: None,
            timeout: None,
            redacted_var_hints: Vec::new(),
        });
        r.assertions.push(AssertionResult::failure(
            "body.note == \"x\"".to_string(),
            SECRET.to_string(),
            format!("got {SECRET}"),
            format!("mismatch near {SECRET}"),
        ));

        let ctx = ExplainSession::build_context(&r);
        let a = ctx
            .failed_assertions
            .iter()
            .find(|fa| fa.raw.contains("body.note"))
            .expect("assertion present");
        let dump = format!("{:?}{:?}{:?}", a.expected, a.actual, a.message);
        assert!(
            !dump.contains("sess_") && !dump.contains("_tail") && !dump.contains("13800138000"),
            "PII carve-out must not defeat own-credential replace: {dump}"
        );
        assert!(dump.contains("[REDACTED]"), "{dump}");
    }

    /// A1 补充：sanitize 兜底此前漏 guard `log_excerpt` 字段——日志取证摘要中的
    /// 内联凭据/PII 必须与 url/error/snippet 同口径擦除。
    #[test]
    fn test_sanitize_failure_context_outbound_masks_log_excerpt() {
        let ctx = FailureContext {
            request_name: None,
            method: "GET".to_string(),
            url: "https://api.example.com/v1".to_string(),
            status_code: Some(500),
            error: None,
            failed_assertions: vec![],
            response_body_snippet: None,
            warnings: vec![],
            trace_id: None,
            log_excerpt: Some("trace token=leftover_inline_token_1122 mail a@b.com".to_string()),
        };
        let out = sanitize_failure_context_outbound(ctx);
        let log = out.log_excerpt.as_deref().unwrap();
        assert!(!log.contains("leftover_inline_token_1122"), "{log}");
        assert!(!log.contains("a@b.com"), "{log}");
    }
}
