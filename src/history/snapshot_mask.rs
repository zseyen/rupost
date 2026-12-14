//! 黑匣子契约快照与重放快照脱敏（history 类型适配器）。
//!
//! 脱敏规则一律委托 `security::redact::RedactionPolicy` / 原语 SSOT——本文件只做
//! History/Snapshot 结构面的编排（提取自身凭据 → 逐字段套用策略）。

use crate::security::redact::{
    RedactionPolicy, collect_sensitive_header_values, mask_header_map, order_secret_values,
    redact_explicit_secrets, redact_explicit_secrets_ordered,
};

/// Q13（M0-Pre C1-0b）：`[history] mode = "redacted"` 的就地掩码——
/// url/headers/body/响应体全部过 Secrets Masker SSOT（与快照同一组 redactor），
/// 凭据/PII 不可逆打码后落盘（0600 本地私有文件）。
pub fn mask_history_entry(entry: &mut crate::history::model::HistoryEntry) {
    let policy = RedactionPolicy::builtin();
    // N4 出口闭环：在键名掩码覆写头值**之前**提取自身凭据原值
    let own = collect_sensitive_header_values(
        entry
            .request
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_bytes())),
        &[],
        &[],
    );
    let mask_own = |s: &str| -> String { redact_explicit_secrets(s, &own) };
    entry.request.url = mask_own(&policy.redact_url(&entry.request.url));
    let mut headers = std::mem::take(&mut entry.request.headers);
    mask_header_map(&mut headers);
    entry.request.headers = headers;
    entry.request.body = entry
        .request
        .body
        .as_ref()
        .map(|b| mask_own(&policy.mask_body_secrets(b)));
    entry.response.body = entry
        .response
        .body
        .as_ref()
        .map(|b| mask_own(&policy.mask_body_secrets(b)));
    let mut resp_headers = std::mem::take(&mut entry.response.headers);
    mask_header_map(&mut resp_headers);
    entry.response.headers = resp_headers;
}

fn mask_snapshot_assertion(
    policy: &RedactionPolicy,
    a: &mut crate::history::model::SnapshotAssertion,
) {
    let sensitive = policy.expression_references_sensitive_field(&a.expression);
    a.expression = policy.mask_assertion_expression(&a.expression);
    if sensitive {
        if a.actual.is_some() {
            a.actual = Some("[REDACTED]".to_string());
        }
        if a.expected.is_some() {
            a.expected = Some("[REDACTED]".to_string());
        }
    } else {
        a.actual = a
            .actual
            .as_deref()
            .map(|v| policy.mask_body_secrets(v));
        a.expected = a
            .expected
            .as_deref()
            .map(|v| policy.mask_body_secrets(v));
    }
    a.message = a
        .message
        .as_deref()
        .map(|m| policy.mask_free_text_and_secrets(m));
}

/// Secrets Masker（重放格式 SnapshotEntry）：全表面委托 `RedactionPolicy`。
pub fn mask_snapshot_entry(entry: &mut crate::history::model::SnapshotEntry) {
    let policy = RedactionPolicy::builtin();
    let own = collect_sensitive_header_values(
        entry
            .request
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_bytes())),
        &[],
        &[],
    );
    let mask_own = |s: &str| -> String { redact_explicit_secrets(s, &own) };
    entry.request.url = mask_own(&policy.redact_url(&entry.request.url));
    mask_header_map(&mut entry.request.headers);
    if let Some(ref mut resp) = entry.response {
        mask_header_map(&mut resp.headers);
        resp.body = mask_own(&policy.mask_body_secrets(resp.body.as_str()));
    }
    entry.request.body = entry
        .request
        .body
        .as_ref()
        .map(|b| mask_own(&policy.mask_body_secrets(b)));
    if let Some(ref mut err) = entry.error {
        err.message = mask_own(&policy.mask_free_text_and_secrets(&err.message));
    }
}

/// 黑匣子契约快照 (ExecutionSnapshotEntry) 的 Secrets Masker：
/// 与 [`mask_snapshot_entry`] 共享同一组 redactor SSOT。
pub fn mask_execution_snapshot_entry(
    entry: &mut crate::history::model::ExecutionSnapshotEntry,
    secret_values: &[String],
) {
    let policy = RedactionPolicy::builtin();
    let ordered = order_secret_values(secret_values);
    let redact_values = |text: &str| -> String { redact_explicit_secrets_ordered(text, &ordered) };
    let mask_pairs = |headers: &mut Vec<(String, String)>| {
        for (name, value) in headers.iter_mut() {
            *value = redact_values(&policy.redact_header_value(name, value));
        }
    };
    entry.request.url = redact_values(&policy.redact_url(&entry.request.url));
    mask_pairs(&mut entry.request.headers);
    if let Some(ref mut resp) = entry.response {
        mask_pairs(&mut resp.headers);
        resp.body = redact_values(&policy.mask_body_secrets(resp.body.as_str()));
        // S-2：掩码后重算 body_sha256——摘要对文件内记录的掩码后形态
        resp.body_sha256 = Some({
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(resp.body.as_bytes());
            h.finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        });
    }
    entry.request.body = entry
        .request
        .body
        .as_ref()
        .map(|b| redact_values(&policy.mask_body_secrets(b)));
    if let Some(ref mut err) = entry.error {
        err.message = redact_values(&policy.mask_free_text_and_secrets(&err.message));
    }
    for assertion in &mut entry.assertions {
        mask_snapshot_assertion(&policy, assertion);
        // P1-2：assertion 四字段值掩码
        assertion.expression = redact_values(&assertion.expression);
        assertion.actual = assertion.actual.take().map(|v| redact_values(&v));
        assertion.expected = assertion.expected.take().map(|v| redact_values(&v));
        if let Some(msg) = assertion.message.take() {
            assertion.message = Some(redact_values(&msg));
        }
    }
    for warning in &mut entry.warnings {
        *warning = redact_values(&policy.mask_free_text_and_secrets(warning));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::model::{
        ExecutionErrorDetail, ExecutionOutcome, ExecutionSnapshotEntry, RequestSnapshot,
        SnapshotAssertion, SnapshotEntry, SnapshotRequest,
    };
    use reqwest::header::HeaderMap;

    fn sample_entry() -> ExecutionSnapshotEntry {
        ExecutionSnapshotEntry {
            phase: "main".to_string(),
            request_number: 1,
            name: None,
            file_path: "t.http".to_string(),
            success: false,
            outcome: ExecutionOutcome::Fail,
            status: Some(401),
            duration_us: 1_000,
            plugin_duration_us: None,
            request: SnapshotRequest {
                method: "GET".to_string(),
                redacted_var_hints: Vec::new(),
                url: "https://alice:toppass@api.example.com/x?access_token=leaky_tok&page=2"
                    .to_string(),
                headers: vec![
                    ("Authorization".to_string(), "Bearer real-token".to_string()),
                    ("Content-Type".to_string(), "application/json".to_string()),
                ],
                body: Some(r#"{"password": "hunter2", "city": "Shanghai"}"#.to_string()),
                timeout_ms: None,
            },
            response: None,
            error: Some(ExecutionErrorDetail {
                kind: "HttpTransportError".to_string(),
                message: "auth failed for Bearer err_tok_123".to_string(),
                duration_ms: 1,
                occurred_at: chrono::Utc::now(),
            }),
            timing_waterfall: None,
            timing_source: None,
            timing_attribution: None,
            socket_diagnostics: None,
            assertions: vec![SnapshotAssertion {
                expression: "body.token == \"assert_expr_secret\"".to_string(),
                passed: false,
                actual: Some("sk_live_actual_secret".to_string()),
                expected: Some("expected_secret_token".to_string()),
                message: Some("https://u:p@host/cb?token=msg_secret".to_string()),
            }],
            warnings: vec![
                "Authorization: Bearer warn_bearer_secret".to_string(),
                "redirect https://u:p@h/x?api_key=warn_query_secret".to_string(),
            ],
        }
    }

    /// Q13（M0-Pre C1-0b）：`[history] mode = "redacted"` 就地掩码红线——
    /// url query token / Authorization 头 / body 密码 / 响应体 token 全部打码。
    /// 反假守护：record_history 的 redacted 分支被删或 mask 实现清空 → 变红。
    #[test]
    fn test_mask_history_entry_redacts_all_credential_surfaces() {
        use crate::history::model::{HistoryEntry, RequestSnapshot, ResponseMeta};
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static("authorization"),
            HeaderValue::from_static("Bearer sk_live_history_secret"),
        );

        let mut entry = HistoryEntry {
            id: "q13".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 1,
            request: RequestSnapshot {
                method: "GET".to_string(),
                url: "https://api.example.com/v1?access_token=leaky_history_tok&page=2".to_string(),
                redacted_var_hints: Vec::new(),
                headers,
                body: Some(r#"{"password":"P@ssw0rd-Test-42","memo":"ok"}"#.to_string()),
                timeout: None,
            },
            source: Some("cli".to_string()),
            response: ResponseMeta {
                status: 200,
                headers: HeaderMap::new(),
                body: Some(r#"{"phone":"13800138000","ok":true}"#.to_string()),
            },
        };

        mask_history_entry(&mut entry);

        assert!(
            !entry.request.url.contains("leaky_history_tok"),
            "url query token must be masked: {}",
            entry.request.url
        );
        assert!(
            !entry
                .request
                .headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap()
                .contains("sk_live_history_secret"),
            "authorization must be masked"
        );
        let req_body = entry.request.body.as_deref().unwrap();
        assert!(
            !req_body.contains("P@ssw0rd-Test-42"),
            "body password masked: {req_body}"
        );
        let resp_body = entry.response.body.as_deref().unwrap();
        assert!(
            !resp_body.contains("13800138000"),
            "response PII masked: {resp_body}"
        );
    }

    #[test]
    fn test_secret_value_masking_hits_all_surfaces() {
        let mut entry = sample_entry();
        entry.request.url = "https://vault.example.com/x?ns=super-secret-ns".to_string();
        entry.request.headers = vec![(
            "X-Vault-Namespace".to_string(),
            "super-secret-ns".to_string(),
        )];
        entry.request.body = Some("ns=super-secret-ns".to_string());
        if let Some(resp) = entry.response.as_mut() {
            resp.body = r#"{"namespace":"super-secret-ns"}"#.to_string();
        }
        mask_execution_snapshot_entry(&mut entry, &["super-secret-ns".to_string()]);
        let combined = format!(
            "{}{:?}{:?}",
            entry.request.url, entry.request.headers, entry.request.body
        );
        assert!(
            !combined.contains("super-secret-ns"),
            "按值掩码必须覆盖 url/headers/body 全表面: {combined}"
        );
        assert!(combined.contains("[REDACTED]"));
    }

    /// S5（M0-Pre C1-0a）：`mask_snapshot_entry` 遇敏感 Header 含非 UTF-8 字节时
    /// 必须强制替换为 `[REDACTED]`，严禁透传原始敏感字节；非敏感非 UTF-8 头保持原样。
    #[test]
    fn test_mask_snapshot_entry_redacts_sensitive_non_utf8_header() {
        use crate::history::model::{RequestSnapshot, SnapshotEntry};
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

        let mut headers = HeaderMap::new();
        headers.append(
            HeaderName::from_static("authorization"),
            HeaderValue::from_bytes(b"Bearer \xff\xfe_raw_secret").unwrap(),
        );
        headers.append(
            HeaderName::from_static("x-note"),
            HeaderValue::from_bytes(b"note-\xff-keep").unwrap(),
        );

        let mut entry = SnapshotEntry {
            id: "s5".to_string(),
            request: RequestSnapshot {
                method: "GET".to_string(),
                url: "https://api.example.com/v1".to_string(),
                redacted_var_hints: Vec::new(),
                headers,
                body: None,
                timeout: None,
            },
            response: None,
            error: None,
        };

        mask_snapshot_entry(&mut entry);

        let auth = entry.request.headers.get("authorization").unwrap();
        assert_eq!(
            auth.as_bytes(),
            b"[REDACTED]",
            "sensitive non-UTF-8 header must be forced to [REDACTED]"
        );
        let note = entry.request.headers.get("x-note").unwrap();
        assert_eq!(
            note.as_bytes(),
            b"note-\xff-keep",
            "non-sensitive non-UTF-8 header should be preserved"
        );
    }

    #[test]
    fn test_masked_body_sha256_matches_masked_form() {
        use sha2::{Digest, Sha256};
        let mut entry = sample_entry();
        if let Some(resp) = entry.response.as_mut() {
            resp.body = r#"{"api_key":"sk-live-plain"}"#.to_string();
            resp.body_sha256 = Some("deadbeef".to_string());
        }
        mask_execution_snapshot_entry(&mut entry, &[]);
        if let Some(resp) = entry.response.as_ref() {
            let expected = {
                let mut h = Sha256::new();
                h.update(resp.body.as_bytes());
                h.finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            };
            assert_eq!(
                resp.body_sha256.as_deref(),
                Some(expected.as_str()),
                "S-2：掩码后 sha 必须对掩码后形态（离线可验真）"
            );
        }
    }

    #[test]
    fn test_mask_execution_snapshot_entry_full_surface() {
        let mut entry = sample_entry();
        mask_execution_snapshot_entry(&mut entry, &[]);

        // 1. Headers & Body
        assert_ne!(entry.request.headers[0].1, "Bearer real-token");
        assert!(entry.request.headers[0].1.contains("[REDACTED]"));
        assert!(!entry.request.body.as_ref().unwrap().contains("hunter2"));

        // 2. URL userinfo & sensitive query, preserving non-sensitive param
        assert!(!entry.request.url.contains("toppass"));
        assert!(!entry.request.url.contains("leaky_tok"));
        assert!(entry.request.url.contains("page=2"));

        // 3. Assertions (actual/expected/message/expression)
        let a = &entry.assertions[0];
        assert!(!a.expression.contains("assert_expr_secret"));
        assert!(
            !a.actual
                .as_deref()
                .unwrap()
                .contains("sk_live_actual_secret")
        );
        assert!(
            !a.expected
                .as_deref()
                .unwrap()
                .contains("expected_secret_token")
        );
        assert!(!a.message.as_deref().unwrap().contains("msg_secret"));
        assert!(!a.message.as_deref().unwrap().contains("u:p"));

        // 4. Warnings inline secrets + URL query
        let joined = entry.warnings.join("\n");
        assert!(!joined.contains("warn_bearer_secret"), "{joined}");
        assert!(!joined.contains("warn_query_secret"), "{joined}");
    }

    #[test]
    fn test_mask_snapshot_entry_redacts_url() {
        let mut entry = SnapshotEntry {
            id: "1".to_string(),
            request: RequestSnapshot {
                method: "GET".to_string(),
                url: "https://bob:s3cr3t@api.example.com/v1?api_key=query_secret&v=1".to_string(),
                redacted_var_hints: Vec::new(),
                headers: HeaderMap::new(),
                body: None,
                timeout: None,
            },
            response: None,
            error: None,
        };
        mask_snapshot_entry(&mut entry);
        assert!(!entry.request.url.contains("s3cr3t"));
        assert!(!entry.request.url.contains("query_secret"));
        assert!(entry.request.url.contains("v=1"));
    }
    /// P1-1（review）：截断+掩码组合形态——sha 对掩码后截断体（原完整体摘要不可恢复，
    /// 02 附录裁决登记）；P1-2：assertion actual/expected 携带密钥值必须被值掩码。
    #[test]
    fn test_masked_truncated_sha_and_assertion_values() {
        let mut entry = sample_entry();
        if let Some(resp) = entry.response.as_mut() {
            resp.body = r#"{"api_key":"ns-live-777"}"#.to_string();
            resp.body_truncated = true;
            resp.body_sha256 = Some("original-full-body-sha".to_string());
        }
        entry
            .assertions
            .push(crate::history::model::SnapshotAssertion {
                expression: "body.api_key == \"ns-live-777\"".to_string(),
                passed: false,
                actual: Some("ns-live-777".to_string()),
                expected: Some("ns-live-777".to_string()),
                message: Some("mismatch at ns-live-777".to_string()),
            });
        mask_execution_snapshot_entry(&mut entry, &["ns-live-777".to_string()]);

        if let Some(resp) = entry.response.as_ref() {
            assert!(resp.body.contains("[REDACTED]"));
            let expected = {
                use sha2::{Digest, Sha256};
                let mut h = Sha256::new();
                h.update(resp.body.as_bytes());
                h.finalize()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            };
            assert_ne!(resp.body_sha256.as_deref(), Some("original-full-body-sha"));
            assert_eq!(resp.body_sha256.as_deref(), Some(expected.as_str()));
            let a = &entry.assertions[0];
            let combined = format!(
                "{:?}{:?}{:?}{:?}",
                a.expression, a.actual, a.expected, a.message
            );
            assert!(
                !combined.contains("ns-live-777"),
                "assertion 四字段必须值掩码（P1-2）: {combined}"
            );
        }
    }

    /// N4 出口闭环（2026-12-07 审计 A1）：redacted history 链路——服务端回显
    /// 自身凭据（短 token 躲过键名/形态启发式）必须在头值被键名掩码覆写**之前**
    /// 提取原值，对 url/body/响应体按值掩码。反假守护：提取时点移到
    /// mask_header_map 之后（原值已毁）或删掉 own 叠加 → 确定性变红。
    #[test]
    fn test_mask_history_entry_masks_echoed_own_credentials() {
        use crate::history::model::{HistoryEntry, RequestSnapshot, ResponseMeta};
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static("authorization"),
            HeaderValue::from_static("Bearer tok8char"),
        );
        let mut entry = HistoryEntry {
            id: "n4a1".to_string(),
            timestamp: chrono::Utc::now(),
            duration_ms: 1,
            request: RequestSnapshot {
                method: "GET".to_string(),
                url: "http://api.local/v1/echo".to_string(),
                redacted_var_hints: Vec::new(),
                headers,
                body: Some("payload Bearer tok8char".to_string()),
                timeout: None,
            },
            source: Some("test".to_string()),
            response: ResponseMeta {
                status: 200,
                headers: HeaderMap::new(),
                body: Some(r#"{"echo":"Bearer tok8char"}"#.to_string()),
            },
        };
        mask_history_entry(&mut entry);
        let req_body = entry.request.body.as_deref().unwrap();
        let resp_body = entry.response.body.as_deref().unwrap();
        assert!(
            !req_body.contains("Bearer tok8char"),
            "请求体回显凭据必须按值掩码: {req_body}"
        );
        assert!(
            !resp_body.contains("Bearer tok8char"),
            "响应体回显凭据必须按值掩码: {resp_body}"
        );
        assert!(resp_body.contains("[REDACTED]"), "按值掩码必须实际发生");
    }

    /// N4 出口闭环（A1）：TUI Ctrl+S 快照链路——与 redacted history 同构，
    /// response.body 与 error.message 中的回显凭据按值掩码。
    #[test]
    fn test_mask_snapshot_entry_masks_echoed_own_credentials() {
        use crate::history::model::{
            ExecutionErrorDetail, RequestSnapshot, ResponseSnapshot, SnapshotEntry,
        };
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

        let mut headers = HeaderMap::new();
        headers.insert(
            HeaderName::from_static("authorization"),
            HeaderValue::from_static("Bearer tok8char"),
        );
        let mut entry = SnapshotEntry {
            id: "n4a1".to_string(),
            request: RequestSnapshot {
                method: "GET".to_string(),
                url: "http://api.local/v1/echo".to_string(),
                redacted_var_hints: Vec::new(),
                headers,
                body: Some("payload Bearer tok8char".to_string()),
                timeout: None,
            },
            response: Some(ResponseSnapshot {
                status: 200,
                headers: HeaderMap::new(),
                body: r#"{"echo":"Bearer tok8char"}"#.to_string(),
                body_truncated: None,
            }),
            error: Some(ExecutionErrorDetail {
                kind: "HttpTransportError".to_string(),
                message: "echo Bearer tok8char".to_string(),
                duration_ms: 1,
                occurred_at: chrono::Utc::now(),
            }),
        };
        mask_snapshot_entry(&mut entry);
        let resp_body = &entry.response.as_ref().unwrap().body;
        let err_msg = &entry.error.as_ref().unwrap().message;
        assert!(
            !resp_body.contains("Bearer tok8char"),
            "响应体回显凭据必须按值掩码: {resp_body}"
        );
        assert!(
            !err_msg.contains("Bearer tok8char"),
            "错误消息回显凭据必须按值掩码: {err_msg}"
        );
        assert!(resp_body.contains("[REDACTED]"), "按值掩码必须实际发生");
    }
}
