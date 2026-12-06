//! JSON 报告契约模型与序列化输出（从 reporter.rs 迁入，统一 report 词根）
//!
//! 本文件是 JSON 测试报告的唯一契约来源：类型定义、内存结果 → 报告模型
//! 的脱敏转换（`build_json_reports`）、序列化输出（`report_json`）。
//! 消费方：`ai triage`（反序列化磁盘报告）、`--report json`（stdout/文件）、
//! HTML 报告离线二次渲染（`ReportContext::from_json_file_reports`）。

use crate::runner::types::TestResult;
use crate::security::redact as redactor;
use crate::security::redact::RedactionPolicy;
use crate::utils::path_guard::normalize_posix_path;
use serde::{Deserialize, Serialize};

/// 单个文件的 JSON 测试报告（强类型序列化与反序列化契约，供 `ai triage` 消费）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonFileReport {
    pub file_path: String,
    pub results: Vec<JsonTestReport>,
}

/// E-5：网络时序分段（毫秒粒度，供离线 HTML 复渲染瀑布）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonTiming {
    pub dns_ms: u64,
    pub tcp_ms: u64,
    pub ttfb_ms: u64,
    pub transfer_ms: u64,
}

/// 单个请求的 JSON 测试报告
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonTestReport {
    pub request_number: usize,
    pub name: Option<String>,
    pub method: String,
    pub url: String,
    pub status: Option<u16>,
    pub duration_ms: u64,
    pub success: bool,
    pub error: Option<String>,
    pub skipped: bool,
    /// B-3：插件降级形态的成功（DegradedPass）——CI 看板可见性对齐 --strict-plugins
    #[serde(default)]
    pub degraded: bool,
    /// E-5：网络时序分段（毫秒；DNS/TCP/TTFB/Transfer）——JSON 报告离线渲染不退化。
    /// 恒序列化（None→null）保持键集合稳定（与 diagnose_report 同形态；失败条目
    /// 无时序数据时为 null，键集合不随形态漂移）
    #[serde(default)]
    pub timing: Option<JsonTiming>,
    pub assertions: Vec<JsonAssertionReport>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub diagnose_report: Option<crate::http::DiagnosticsReport>,
    /// 仅在失败请求 (!success) 且存在响应体时记录脱敏 + 512B 截断后的响应片段
    #[serde(default)]
    pub response_body_snippet: Option<String>,
    /// WP-P2a：请求方法行的 1-based 行号（稳定定位 `<path>#L<行号>`；缺席为 null）
    #[serde(default)]
    pub source_line: Option<usize>,
    /// S2（M0-Pre C1-0a）：脱敏标识——`builtin`（内置策略）或 `custom:<extra_keys 数>`
    /// （项目 [export.redaction] / @sensitive 生效）；旧文件缺字段反序列化为 null
    #[serde(default)]
    pub masking: Option<String>,
    /// C2-CS-2：通过缺失空满足（`absent -> pass`）通过的否定断言计数（仅 > 0 时序列化，保持既有报告 schema 稳定）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absent_satisfied_count: Option<usize>,
    /// M1 C2-3（F-08/W23）：执行阶段三态 seed/main/teardown（恒序列化——键集合
    /// 稳定，W23 契约锁死；CI 按 phase 分面统计）。反序列化缺省 main——
    /// M0 前的旧报告仍可被 `ai triage` / 离线渲染消费（向后兼容红线）
    #[serde(default = "default_json_phase")]
    pub phase: String,
}

/// M1 C2-3：旧 JSON 报告 phase 缺省归主测试
fn default_json_phase() -> String {
    "main".to_string()
}

/// 单条断言的 JSON 报告（保留 expected/actual/stream_event_index 供 E2/E5 分诊）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonAssertionReport {
    pub raw: String,
    pub passed: bool,
    pub message: Option<String>,
    #[serde(default)]
    pub expected: Option<String>,
    #[serde(default)]
    pub actual: Option<String>,
    #[serde(default)]
    pub stream_event_index: Option<usize>,
}

/// 将内存测试结果转换为强类型报告（对失败请求的响应片段与 URL 脱敏并 512B 截断）
pub fn build_json_reports(
    results: &[(std::path::PathBuf, Vec<TestResult>)],
) -> Vec<JsonFileReport> {
    build_json_reports_with_secrets(results, &[])
}

/// 将内存测试结果转换为强类型报告，并在全部展示字段上应用显式密钥值清单（`--mask-secret-value`）。
pub fn build_json_reports_with_secrets(
    results: &[(std::path::PathBuf, Vec<TestResult>)],
    secret_values: &[String],
) -> Vec<JsonFileReport> {
    build_json_reports_full(results, secret_values, &RedactionPolicy::builtin())
}

/// S2（M0-Pre C1-0a）：策略注入形态——`@sensitive` / `@no-redact` 请求级元数据 +
/// 项目 `[export.redaction]` 自定义键全部生效；每份报告附带 `masking` 标识。
pub fn build_json_reports_full(
    results: &[(std::path::PathBuf, Vec<TestResult>)],
    secret_values: &[String],
    base_policy: &RedactionPolicy,
) -> Vec<JsonFileReport> {
    let ordered = redactor::order_secret_values(secret_values);
    let mask_explicit =
        |s: String| -> String { redactor::redact_explicit_secrets_ordered(&s, &ordered) };

    results
        .iter()
        .map(|(path, file_results)| JsonFileReport {
            file_path: normalize_posix_path(path),
            results: file_results
                .iter()
                .map(|r| {
                    // S2：请求级 @sensitive/@no-redact 派生定制策略（硬键护栏同源）
                    let policy =
                        base_policy.with_key_overrides(&r.sensitive_keys, &r.no_redact_keys);
                    // N4（AF-3b）：本次请求自身凭据值通道——服务端回显场景（如 Authorization
                    // 原样回写 body）下短 token 躲过全部形态规则，只有按值掩码能精确拦截
                    let own_values = r.own_credential_values();
                    let own_ordered = redactor::order_secret_values(&own_values);
                    let mask_own = |s: String| -> String {
                        redactor::redact_explicit_secrets_ordered(&s, &own_ordered)
                    };
                    let masking_label = {
                        let n = policy.extra_key_count();
                        if n > 0 {
                            format!("custom:{n}")
                        } else {
                            "builtin".to_string()
                        }
                    };

                    let assertions = r
                        .assertions
                        .iter()
                        .map(|a| {
                            // Gap Review P1-2：expected/actual/message 可能携带响应体敏感值
                            // （如 body.access_token 的实际取值），与 snippet 同级脱敏
                            JsonAssertionReport {
                                raw: mask_own(mask_explicit(a.raw.clone())),
                                passed: a.passed,
                                message: policy
                                    .redact_assertion_value(&a.raw, a.message.as_deref())
                                    .map(mask_explicit)
                                    .map(mask_own),
                                expected: policy
                                    .redact_assertion_value(
                                        &a.raw,
                                        (!a.expected.is_empty()).then_some(a.expected.as_str()),
                                    )
                                    .map(mask_explicit)
                                    .map(mask_own),
                                actual: policy
                                    .redact_assertion_value(&a.raw, a.actual.as_deref())
                                    .map(mask_explicit)
                                    .map(mask_own),
                                stream_event_index: a.stream_event_index,
                            }
                        })
                        .collect();

                    let response_body_snippet = if !r.success {
                        r.response
                            .as_ref()
                            .map(|resp| {
                                // 先按显式值脱敏再做结构化键名脱敏与 512B 截断，避免截断边界露出半截密钥
                                let pre_masked = mask_explicit(resp.body.clone());
                                policy.redact_and_truncate_body(
                                    &pre_masked,
                                    redactor::DEFAULT_SNIPPET_MAX_BYTES,
                                )
                            })
                            .map(mask_own)
                            .filter(|s| !s.is_empty())
                    } else {
                        None
                    };

                    JsonTestReport {
                        request_number: r.request_number,
                        name: r.name.clone(),
                        method: r.method.clone(),
                        phase: r.phase.as_str().to_string(),
                        url: mask_explicit(policy.redact_url_with_pii(&r.url)),
                        // WP-P2a：稳定定位行号（构造器缺省 None 的字段显式透传）
                        source_line: r.source_line,
                        status: r.status,
                        duration_ms: r.duration.as_millis() as u64,
                        success: r.success,
                        degraded: r.degraded,
                        timing: r.timing.as_ref().map(|t| JsonTiming {
                            dns_ms: t.dns_lookup.as_millis() as u64,
                            tcp_ms: t.tcp_connect.as_millis() as u64,
                            ttfb_ms: t.ttfb.as_millis() as u64,
                            transfer_ms: t.transfer.as_millis() as u64,
                        }),
                        // Gap Review P1-1：reqwest 错误文本自带完整原始 URL，必须掩码
                        error: r
                            .error
                            .as_deref()
                            .map(|text| policy.mask_free_text_and_secrets(text))
                            .map(mask_explicit)
                            .map(mask_own),
                        skipped: r.skipped,
                        assertions,
                        // 报告级红线：warnings 值源（未定义变量名/位置错误上下文）统一脱敏
                        // S3：warn 路径升级为策略感知全量脱敏（URL→inline→PII 链）
                        warnings: r
                            .warnings
                            .iter()
                            .map(|w| mask_explicit(policy.mask_free_text_and_secrets(w)))
                            .collect(),
                        // diagnose 的 URL 来自 --debug 实测原始地址，出站前与顶层 url 同口径脱敏
                        diagnose_report: r.diagnose_report.clone().map(|mut diag| {
                            diag.url = mask_explicit(policy.redact_url_with_pii(&diag.url));
                            diag
                        }),
                        response_body_snippet,
                        masking: Some(masking_label),
                        absent_satisfied_count: {
                            let count = r
                                .assertions
                                .iter()
                                .filter(|a| a.is_absent_satisfied())
                                .count();
                            (count > 0).then_some(count)
                        },
                    }
                })
                .collect(),
        })
        .collect()
}

/// 导出为 JSON 报告（writer 注入形态：stdout、文件与测试缓冲区共用同一实现）
pub fn report_json(
    results: &[(std::path::PathBuf, Vec<TestResult>)],
    writer: &mut impl std::io::Write,
) -> crate::Result<()> {
    report_json_with_secrets(results, &[], writer)
}

/// 导出为 JSON 报告（同时应用显式 `--mask-secret-value` 脱敏清单）
pub fn report_json_with_secrets(
    results: &[(std::path::PathBuf, Vec<TestResult>)],
    secret_values: &[String],
    writer: &mut impl std::io::Write,
) -> crate::Result<()> {
    let json_list = build_json_reports_with_secrets(results, secret_values);
    let json_str = serde_json::to_string_pretty(&json_list)?;
    writer.write_all(json_str.as_bytes())?;
    Ok(())
}

/// S2（M0-Pre C1-0a）：stdout/文件报告同源入口——显式密钥清单 + 项目 `RedactionPolicy`
/// （`[export.redaction] extra_keys` + `@sensitive` 请求级标注）全部生效
pub fn report_json_with_policy(
    results: &[(std::path::PathBuf, Vec<TestResult>)],
    secret_values: &[String],
    policy: &RedactionPolicy,
    writer: &mut impl std::io::Write,
) -> crate::Result<()> {
    let json_list = build_json_reports_full(results, secret_values, policy);
    let json_str = serde_json::to_string_pretty(&json_list)?;
    writer.write_all(json_str.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::TestResult;
    use std::time::Duration;

    #[test]
    fn test_json_report_includes_warnings() {
        // 回归：JSON 报告此前手写字段清单漏掉 warnings——CI 用户（jq 解析）
        // 拿不到任何捕获失败/未定义变量警告
        let mut result = TestResult::error(
            1,
            Some("t".to_string()),
            "GET".to_string(),
            "http://example.com".to_string(),
            "boom".to_string(),
            Duration::from_millis(1),
        );
        result
            .warnings
            .push("变量 {{x}} 未定义，已按字面量发送".to_string());

        let results = vec![(std::path::PathBuf::from("a.http"), vec![result])];
        let mut out = Vec::new();
        report_json(&results, &mut out).unwrap();

        let text = String::from_utf8(out).unwrap();
        assert!(
            text.contains("\"warnings\""),
            "JSON 报告应包含 warnings 字段"
        );
        assert!(text.contains("未定义"), "警告内容应完整输出: {text}");
    }

    #[test]
    fn test_json_report_round_trip_with_assertions_and_redacted_snippet() {
        use crate::assertion::AssertionResult;
        use crate::http::Response;
        use reqwest::header::HeaderMap;

        let resp = Response::new(
            401,
            HeaderMap::new(),
            r#"{"error":"invalid_token","access_token":"secret-xyz"}"#.to_string(),
            Duration::from_millis(12),
            Duration::from_millis(5),
            Duration::from_millis(7),
        )
        .unwrap();

        let mut result = TestResult::success(
            1,
            Some("AuthCheck".to_string()),
            "POST".to_string(),
            "https://api.example.com/login?api_key=12345".to_string(),
            resp,
        );
        result.success = false;
        // 注意 AssertionResult::failure 参数顺序：(raw, actual, expected, message)
        result.assertions.push(AssertionResult::failure(
            "status == 200".to_string(),
            "401".to_string(),
            "200".to_string(),
            "Status code mismatch".to_string(),
        ));

        let batch = vec![(std::path::PathBuf::from("auth.http"), vec![result])];
        let mut buf = Vec::new();
        report_json(&batch, &mut buf).unwrap();

        let parsed: Vec<JsonFileReport> = serde_json::from_slice(&buf).unwrap();
        assert_eq!(parsed.len(), 1);
        let req = &parsed[0].results[0];
        assert!(
            req.url.contains("api_key=%5BREDACTED%5D") || req.url.contains("api_key=[REDACTED]")
        );
        assert_eq!(req.assertions[0].expected.as_deref(), Some("200"));
        assert_eq!(req.assertions[0].actual.as_deref(), Some("401"));
        assert_eq!(
            req.assertions[0].message.as_deref(),
            Some("Status code mismatch")
        );
        let snippet = req.response_body_snippet.as_deref().unwrap();
        assert!(snippet.contains(r#""access_token":"[REDACTED]""#));
        assert!(!snippet.contains("secret-xyz"));
    }

    #[test]
    fn test_deserialize_legacy_report_with_required_fields_only() {
        // serde(default) 反向兼容：旧版本落盘的最小报告（缺 warnings/diagnose_report/
        // response_body_snippet 与断言的 expected/actual/stream_event_index）必须可反序列化
        let legacy = r#"[
            {
                "file_path": "legacy.http",
                "results": [
                    {
                        "request_number": 1,
                        "name": null,
                        "method": "GET",
                        "url": "http://example.com",
                        "status": 200,
                        "duration_ms": 12,
                        "success": true,
                        "error": null,
                        "skipped": false,
                        "assertions": [
                            { "raw": "status == 200", "passed": true, "message": null }
                        ]
                    }
                ]
            }
        ]"#;

        let parsed: Vec<JsonFileReport> = serde_json::from_str(legacy).unwrap();
        let req = &parsed[0].results[0];
        assert!(req.warnings.is_empty());
        assert!(req.diagnose_report.is_none());
        assert!(req.response_body_snippet.is_none());
        assert!(req.absent_satisfied_count.is_none());
        assert!(req.assertions[0].expected.is_none());
        assert!(req.assertions[0].stream_event_index.is_none());
    }

    #[test]
    fn test_build_json_reports_normalizes_windows_path_to_posix() {
        let windows_path = std::path::PathBuf::from("tests\\sub\\test.http");
        let result =
            TestResult::skipped(1, None, "GET".to_string(), "http://example.com".to_string());
        let results = vec![(windows_path, vec![result])];
        let reports = build_json_reports(&results);
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].file_path, "tests/sub/test.http");
    }

    /// S2（M0-Pre C1-0a）决策表：@sensitive / @no-redact / masking 标识。
    /// 反假守护：回退 `redactor::redact_assertion_value`（无策略）或删
    /// `with_key_overrides` 派生 → 项目键 `x_custom_key` 泄露，测试确定性变红。
    #[test]
    fn test_request_level_sensitive_and_no_redact_policy_table() {
        use crate::assertion::AssertionResult;
        use crate::http::Response;
        use reqwest::header::HeaderMap;
        use std::time::Duration;

        let mk = |sensitive: &[&str], no_redact: &[&str]| TestResult {
            request_number: 1,
            name: Some("probe".into()),
            method: "GET".into(),
            url: "https://api.example.com/v1?token=leaky_token_123&page=2".into(),
            status: Some(401),
            duration: Duration::from_millis(1),
            success: false,
            error: None,
            response: Some(
                Response::new(
                    401,
                    HeaderMap::new(),
                    r#"{"x_custom_key":"custom_secret_value","memo":"ok"}"#.into(),
                    Duration::from_millis(1),
                    Duration::from_millis(1),
                    Duration::from_millis(1),
                )
                .unwrap(),
            ),
            skipped: false,
            assertions: vec![AssertionResult::failure(
                "body.x_custom_key == \"custom_secret_value\"".to_string(),
                "custom_secret_value".to_string(),
                "null".to_string(),
                "mismatch".to_string(),
            )],
            timing: None,
            diagnose_report: None,
            request: None,
            warnings: vec!["token=leaky_token_123 appeared in warning".to_string()],
            source_line: Some(3),
            is_teardown: false,
            phase: crate::runner::types::ExecutionPhase::Main,
            degraded: false,
            plugin_duration_us: None,
            connect_span: None,
            timing_source: None,
            timing_attribution: None,
            sensitive_keys: sensitive.iter().map(|s| s.to_string()).collect(),
            no_redact_keys: no_redact.iter().map(|s| s.to_string()).collect(),
            log_excerpt: None,
        };

        // ① 默认：token 键值 URL 掩码； masking=builtin
        let rep = build_json_reports(&[(std::path::PathBuf::from("a.http"), vec![mk(&[], &[])])]);
        let r = &rep[0].results[0];
        assert_eq!(r.masking.as_deref(), Some("builtin"));
        assert!(
            !r.url.contains("leaky_token_123"),
            "token query must be masked by default: {}",
            r.url
        );

        // ② @sensitive x_custom_key → body 断言值与响应片段中的项目键整体 [REDACTED]
        let rep = build_json_reports(&[(
            std::path::PathBuf::from("a.http"),
            vec![mk(&["x_custom_key"], &[])],
        )]);
        let r = &rep[0].results[0];
        assert_eq!(r.masking.as_deref(), Some("custom:1"));
        assert!(
            !r.response_body_snippet
                .as_deref()
                .unwrap()
                .contains("custom_secret_value"),
            "@sensitive project key must redact body snippet: {:?}",
            r.response_body_snippet
        );
        let a = &r.assertions[0];
        assert_eq!(a.actual.as_deref(), Some("[REDACTED]"));
        assert_eq!(a.expected.as_deref(), Some("[REDACTED]"));

        // ③ @no-redact memo 类似豁免不误伤（token 硬键仍不可穿透）
        let rep = build_json_reports(&[(
            std::path::PathBuf::from("a.http"),
            vec![mk(&[], &["next_page_token"])],
        )]);
        let r = &rep[0].results[0];
        assert!(
            !r.url.contains("leaky_token_123"),
            "hard key `token` cannot be bypassed via @no-redact"
        );
    }

    /// C2-CS-2：JSON 报告增量字段 `absent_satisfied_count`——仅空满足 > 0 时序列化，
    /// 0 条时省略以保持既有 schema 契约稳定；旧报告缺字段反序列化为 None。
    #[test]
    fn test_json_report_absent_satisfied_count_incremental_field() {
        use crate::assertion::AssertionResult;
        use crate::http::Response;
        use reqwest::header::HeaderMap;

        let mk_ok = |assertions: Vec<AssertionResult>| {
            let mut r = TestResult::success(
                1,
                Some("NegCheck".to_string()),
                "GET".to_string(),
                "https://api.example.com/ok".to_string(),
                Response::new(
                    200,
                    HeaderMap::new(),
                    "{}".to_string(),
                    Duration::from_millis(5),
                    Duration::from_millis(2),
                    Duration::from_millis(3),
                )
                .unwrap(),
            );
            r.assertions = assertions;
            r
        };

        // 1. 有 2 条空满足 + 1 条在场否定断言 → Some(2) 且显式序列化
        let with_absent = mk_ok(vec![
            AssertionResult::success(
                "body.err not exists".into(),
                "not found".into(),
                "not exists".into(),
            ),
            AssertionResult::success(
                r#"body.msg !contains "fatal""#.into(),
                "not found".into(),
                r#"!contains "fatal""#.into(),
            ),
            AssertionResult::success(
                r#"body.warn !contains "fatal""#.into(),
                r#""minor""#.into(),
                r#"!contains "fatal""#.into(),
            ),
        ]);
        let mut buf_hit = Vec::new();
        report_json(
            &[(std::path::PathBuf::from("a.http"), vec![with_absent])],
            &mut buf_hit,
        )
        .unwrap();
        let text_hit = String::from_utf8(buf_hit.clone()).unwrap();
        assert!(
            text_hit.contains("\"absent_satisfied_count\": 2"),
            "missing absent_satisfied_count=2: {text_hit}"
        );
        let parsed: Vec<JsonFileReport> = serde_json::from_slice(&buf_hit).unwrap();
        assert_eq!(parsed[0].results[0].absent_satisfied_count, Some(2));

        // 2. 0 条空满足 → None 且跳过序列化（不破坏既有 schema 精确键集合）
        let without_absent = mk_ok(vec![AssertionResult::success(
            "status == 200".into(),
            "200".into(),
            "== 200".into(),
        )]);
        let mut buf_zero = Vec::new();
        report_json(
            &[(std::path::PathBuf::from("a.http"), vec![without_absent])],
            &mut buf_zero,
        )
        .unwrap();
        let text_zero = String::from_utf8(buf_zero).unwrap();
        assert!(
            !text_zero.contains("absent_satisfied_count"),
            "0 条空满足时应省略字段: {text_zero}"
        );
    }
}
