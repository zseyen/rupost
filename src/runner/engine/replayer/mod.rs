#![allow(clippy::collapsible_if)]
mod diff;

use self::diff::{DEFAULT_IGNORE_FIELDS, compare_bodies};
use crate::Result;
use crate::history::SnapshotEntry;
use crate::http::{Client, Request};
use colored::Colorize;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

pub struct ReplayExecutor {
    client: Client,
    target_url: Option<String>,
    /// 构造期一次性解析的 target（审查 P0-B：target 非法在 new 即 Err 快失败，
    /// 杜绝 per-entry `if let Ok` 静默跳过覆写——流量会打向快照原始主机）
    parsed_target: Option<url::Url>,
    verbose: bool,
    /// T4 追加排除的叶子键名（默认列表之外，大小写敏感精确匹配）
    ignore_fields: Vec<String>,
    /// T4 逃生舱：true 时停用 body 比对，恢复 R6 仅状态码语义
    status_only: bool,
    /// M0 C1-4（W22）：[REDACTED] 头回填变量（--var KEY=VALUE）
    refill_vars: std::collections::HashMap<String, String>,
}

/// 单条快照重放的结构化结果（R6）：失败可定位到条，serde 双向供未来报告/triage 消费。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayEntryResult {
    /// 快照内 1-based 序号（对齐终端 `#N` 打印）
    pub request_number: usize,
    pub method: String,
    /// `--target` 覆写后实际请求的 URL（无覆写时为原始录制 URL）
    pub url: String,
    pub expected_status: u16,
    /// 传输层失败（网络/超时/请求还原失败）时为 None
    #[serde(default)]
    pub actual_status: Option<u16>,
    pub matched: bool,
    pub duration_ms: u64,
    /// 传输层失败原因（首行）；状态码 mismatch 不置 error（expected/actual 由字段承载）
    #[serde(default)]
    pub error: Option<String>,
    /// body 比对结论：None=未参与比对（占位 body/超限/--status-only/状态码不等短路）
    #[serde(default)]
    pub body_matched: Option<bool>,
    /// body 差异脱敏摘要（前 3 处 `path: expected → actual`，512B 截断）；仅 body 失败时非空
    #[serde(default)]
    pub body_diff: Option<String>,
    /// 实际响应片段（采集点经 redact_and_truncate_body 脱敏）；仅失败条目采集，供 AI 桥
    #[serde(default)]
    pub response_body_snippet: Option<String>,
    /// 响应侧 X-Request-Id（M0 C1-4：日志取证级 1 锚点，Q1-A 独立提取）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    /// 响应侧 Traceparent trace-id 段
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    /// 日志取证摘要（--log-source + 失败条目时由表现层回填；随 context 进 AI 面）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_excerpt: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ReplayReport {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    #[serde(default)]
    pub entries: Vec<ReplayEntryResult>,
}

/// Issue #26：若重放的快照同目录存在 `repro.http`（复现包 v2），返回验修路径分流指引。
pub fn format_repro_hint(snapshot_path: &Path) -> Option<String> {
    let repro = snapshot_path.parent()?.join("repro.http");
    repro.is_file().then(|| {
        format!(
            "提示：rupost replay 按快照响应做基线 Diff；若要验证 Bug 已修复，请运行 `rupost t {}`",
            repro.display()
        )
    })
}

/// W22 纯函数：脱敏头回填/拦截裁决（N16/AF-3c 起 legacy 与 strict **同轨 fail-closed**）。
fn resolve_redacted_headers_str(
    headers: &[(String, String)],
    hints: &[(String, String)],
    refill: &std::collections::HashMap<String, String>,
) -> std::result::Result<Vec<(String, String)>, Vec<String>> {
    let mut ctx = crate::variable::VariableContext::new();
    for (k, v) in refill {
        ctx.insert(k, v.clone());
    }
    let mut missing: Vec<String> = Vec::new();
    let mut out = Vec::with_capacity(headers.len());
    for (name, value) in headers {
        if !value.contains("[REDACTED]") {
            out.push((name.clone(), value.clone()));
            continue;
        }
        let template = hints
            .iter()
            .find(|(hk, _)| hk.eq_ignore_ascii_case(name))
            .map(|(_, t)| t.clone());
        match template {
            Some(t) => {
                let resolved = crate::variable::VariableResolver::resolve(&t, &ctx);
                if resolved.contains("{{") {
                    let inner = resolved
                        .split("{{")
                        .skip(1)
                        .filter_map(|seg| seg.split("}}").next())
                        .map(|v| v.to_string())
                        .collect::<Vec<_>>();
                    missing.extend(inner);
                    out.push((name.clone(), resolved));
                } else if resolved.contains("[REDACTED]") {
                    missing.push(format!("{name}(模板无回填变量)"));
                    out.push((name.clone(), resolved));
                } else {
                    out.push((name.clone(), resolved));
                }
            }
            None => {
                missing.push(format!("{name}(无模板线索)"));
            }
        }
    }
    if missing.is_empty() {
        Ok(out)
    } else {
        Err(missing)
    }
}

impl ReplayExecutor {
    pub fn new(target_url: Option<String>, verbose: bool) -> crate::Result<Self> {
        let parsed_target = match target_url.as_deref() {
            Some(t) => Some(url::Url::parse(t).map_err(|e| {
                crate::error::RupostError::ParseError(format!(
                    "--target '{t}' 不是合法 URL（需含 scheme，如 http://host:port）: {e}"
                ))
            })?),
            None => None,
        };
        Ok(Self {
            client: Client::new(None),
            target_url,
            parsed_target,
            verbose,
            refill_vars: std::collections::HashMap::new(),
            ignore_fields: Vec::new(),
            status_only: false,
        })
    }

    /// 追加排除键（`--ignore-fields`，逗号分隔）
    pub fn with_ignore_fields(mut self, keys: Vec<String>) -> Self {
        self.ignore_fields.extend(keys);
        self
    }

    /// W22：--var 回填面（[REDACTED] 头凭 hints 模板重解析）
    pub fn with_variables(mut self, vars: std::collections::HashMap<String, String>) -> Self {
        self.refill_vars = vars;
        self
    }

    /// 停用 body 比对（`--status-only`，恢复 R6 仅状态码语义）
    pub fn status_only(mut self) -> Self {
        self.status_only = true;
        self
    }

    /// 执行快照重放并输出对比结果
    pub async fn replay_file<P: AsRef<Path>>(&self, path: P) -> Result<ReplayReport> {
        let path_ref = path.as_ref();
        let suite = crate::history::read_snapshot_suite_compat(path_ref)?;
        println!(
            "{} Loaded snapshot containing {} requests.",
            "[*]".bold().blue(),
            suite.entries.len()
        );
        for entry in &suite.entries {
            let strict = !entry.request.redacted_var_hints.is_empty();
            let pairs: Vec<(String, String)> = entry
                .request
                .headers
                .iter()
                .map(|(n, v)| {
                    (
                        n.as_str().to_string(),
                        String::from_utf8_lossy(v.as_bytes()).into_owned(),
                    )
                })
                .collect();
            if let Err(missing) = resolve_redacted_headers_str(
                &pairs,
                &entry.request.redacted_var_hints,
                &self.refill_vars,
            ) {
                let hint = if strict {
                    "请用 --var KEY=VALUE 提供".to_string()
                } else {
                    "快照无回填线索（redacted_var_hints 为空），--var 无法解析——请用当前版本带 --var-state 重录，或手工修正快照中的 [REDACTED] 头".to_string()
                };
                return Err(crate::RupostError::ParseError(format!(
                    "脱敏头无法回填：{}——{hint}（发送前拦截，0 外发）",
                    missing.join(", ")
                )));
            }
        }
        if suite.masking.as_deref() == Some("secrets") {
            println!(
                "{} 该快照为脱敏形态（masking=secrets）：敏感值已替换为 [REDACTED]，body 比对与验签类结论按数据不完整降级",
                "[!]".bold().yellow()
            );
        }
        if let Some(target) = &self.target_url {
            println!(
                "{} Overriding target URL base to: {}",
                "[*]".bold().blue(),
                target.green()
            );
        }

        let mut entries: Vec<ReplayEntryResult> = Vec::with_capacity(suite.entries.len());
        let mut passed = 0;
        let mut failed = 0;
        let start_time = Instant::now();

        for (idx, entry) in suite.entries.iter().enumerate() {
            let request_number = idx + 1;
            println!(
                "\n{} Replaying request #{} [{} {}]...",
                "[*]".bold().blue(),
                request_number,
                entry.request.method.bold().magenta(),
                entry.request.url
            );

            let result = self.replay_entry(entry, request_number).await;
            if result.matched {
                passed += 1;
            } else {
                failed += 1;
            }
            entries.push(result);
        }

        let duration = start_time.elapsed();
        println!("\n{}", "─".repeat(50));
        println!(
            "{} Replay finished in {:.2?}",
            "[*]".bold().blue(),
            duration
        );
        println!(
            "  Total: {}, Passed: {}, Failed: {}",
            suite.entries.len(),
            passed.to_string().green(),
            if failed > 0 {
                failed.to_string().red()
            } else {
                failed.to_string().normal()
            }
        );

        if failed > 0 {
            println!("  {}", "Failed entries:".bold().red());
            for e in entries.iter().filter(|e| !e.matched) {
                match (&e.error, e.actual_status) {
                    (Some(err), _) => {
                        println!(
                            "   - #{} {} {} (error: {})",
                            e.request_number, e.method, e.url, err
                        );
                    }
                    (None, Some(_actual)) if e.body_diff.is_some() => {
                        println!(
                            "   - #{} {} {} (body: {})",
                            e.request_number,
                            e.method,
                            e.url,
                            e.body_diff.as_deref().unwrap_or_default()
                        );
                    }
                    (None, Some(actual)) => {
                        println!(
                            "   - #{} {} {} (snapshot expected {}, got {})",
                            e.request_number, e.method, e.url, e.expected_status, actual
                        );
                    }
                    (None, None) => {
                        println!(
                            "   - #{} {} {} (snapshot expected {}, got <no response>)",
                            e.request_number, e.method, e.url, e.expected_status
                        );
                    }
                }
            }
            if let Some(hint) = format_repro_hint(path_ref) {
                println!("  {} {hint}", "[i]".yellow());
            }
        }

        Ok(ReplayReport {
            total: suite.entries.len(),
            passed,
            failed,
            entries,
        })
    }

    async fn replay_entry(
        &self,
        entry: &SnapshotEntry,
        request_number: usize,
    ) -> ReplayEntryResult {
        let mut target_url = entry.request.url.clone();
        if let Some(parsed_target) = &self.parsed_target
            && let Ok(mut parsed_url) = url::Url::parse(&entry.request.url)
        {
            parsed_url.set_scheme(parsed_target.scheme()).ok();
            parsed_url.set_host(parsed_target.host_str()).ok();
            parsed_url.set_port(parsed_target.port()).ok();

            let target_path = parsed_target.path().trim_end_matches('/');
            if !target_path.is_empty() {
                let original_path = parsed_url.path();
                let combined_path = crate::http::url::join_paths(&[target_path, original_path]);
                parsed_url.set_path(&combined_path);
            }

            target_url = parsed_url.to_string();
        }

        let start = Instant::now();

        let req = match Self::restore_request(entry, &target_url, &self.refill_vars) {
            Ok(req) => req,
            Err(e) => {
                return Self::transport_error_entry(
                    entry,
                    request_number,
                    target_url,
                    start.elapsed(),
                    &e,
                    false,
                );
            }
        };

        let res = match self.client.execute(req).await {
            Ok(res) => res,
            Err(e) => {
                let is_expected_failure = entry.response.is_none();
                return Self::transport_error_entry(
                    entry,
                    request_number,
                    target_url,
                    start.elapsed(),
                    &e,
                    is_expected_failure,
                );
            }
        };
        let elapsed = start.elapsed();

        let Some(ref recorded_resp) = entry.response else {
            let err_desc = entry
                .error
                .as_ref()
                .map(|e| e.message.as_str())
                .unwrap_or("transport failure");
            let mismatch_msg = format!(
                "Snapshot recorded transport error ({err_desc}), but replay received HTTP {}",
                res.status.code()
            );
            println!(
                "  {} [✗] Unexpected response: {}",
                "[✗]".bold().red(),
                mismatch_msg
            );
            let (request_id, trace_id) = crate::logs::collect::extract_anchors(&res.headers);
            return ReplayEntryResult {
                request_number,
                method: entry.request.method.clone(),
                url: target_url,
                expected_status: 0,
                actual_status: Some(res.status.code()),
                matched: false,
                duration_ms: elapsed.as_millis() as u64,
                error: Some(mismatch_msg),
                body_matched: Some(false),
                body_diff: None,
                request_id,
                trace_id,
                log_excerpt: None,
                response_body_snippet: Some(crate::security::redact::redact_and_truncate_body(
                    &res.body,
                    crate::security::redact::DEFAULT_SNIPPET_MAX_BYTES,
                )),
            };
        };

        let expected_status = recorded_resp.status;
        let actual_status = res.status.code();
        let status_matched = expected_status == actual_status;

        let truncated = recorded_resp.body_truncated == Some(true);
        let (body_matched, body_diff) = if status_matched && !self.status_only && !truncated {
            let mut keys: Vec<String> = DEFAULT_IGNORE_FIELDS
                .iter()
                .map(|s| s.to_string())
                .collect();
            keys.extend(self.ignore_fields.iter().cloned());
            compare_bodies(&recorded_resp.body, &res.body, &keys)
        } else {
            (None, None)
        };
        if truncated && status_matched {
            println!(
                "  {} Body 因录制时截断（body_truncated）不参与比对，仅锁定 status/headers",
                "[i]".yellow()
            );
        }
        let matched = status_matched && body_matched.unwrap_or(true);

        if status_matched {
            println!(
                "  {} Status matched snapshot baseline: {} (in {:.2?})",
                "[✓]".bold().green(),
                actual_status.to_string().green(),
                elapsed
            );
        } else {
            println!(
                "  {} Status diff vs snapshot baseline: snapshot={}, target={}",
                "[✗]".bold().red(),
                expected_status.to_string().green(),
                actual_status.to_string().red()
            );
            if actual_status == 401 {
                println!(
                    "  {} 疑似会话过期：录制的登录态/token 已失效——可先重放登录条目，或更新 cookie 文件（--cookie-file）/捕获变量（--var-state）后重录",
                    "[i]".yellow()
                );
            }
        }
        if let Some(diff) = &body_diff {
            println!("  {} Body mismatch: {}", "[✗]".bold().red(), diff);
        }

        let redacted_body = || {
            crate::security::redact::redact_and_truncate_body(
                &res.body,
                crate::security::redact::DEFAULT_SNIPPET_MAX_BYTES,
            )
        };

        if self.verbose {
            println!("  ┌─ Replayed Response Body ──────────────────────────");
            println!("  │ {}", redacted_body());
            println!("  └──────────────────────────────────────────────────");
        }

        let response_body_snippet = if matched { None } else { Some(redacted_body()) };

        let (request_id, trace_id) = crate::logs::collect::extract_anchors(&res.headers);
        ReplayEntryResult {
            request_number,
            method: entry.request.method.clone(),
            url: target_url,
            expected_status,
            actual_status: Some(actual_status),
            matched,
            duration_ms: elapsed.as_millis() as u64,
            error: None,
            body_matched,
            body_diff,
            response_body_snippet,
            request_id,
            trace_id,
            log_excerpt: None,
        }
    }

    fn restore_request(
        entry: &SnapshotEntry,
        target_url: &str,
        refill_vars: &std::collections::HashMap<String, String>,
    ) -> Result<Request> {
        let mut req = Request::new(&entry.request.method, target_url)?;
        let pairs: Vec<(String, String)> = entry
            .request
            .headers
            .iter()
            .map(|(n, v)| {
                (
                    n.as_str().to_string(),
                    String::from_utf8_lossy(v.as_bytes()).into_owned(),
                )
            })
            .collect();
        let strict = !entry.request.redacted_var_hints.is_empty();
        let resolved_pairs =
            resolve_redacted_headers_str(&pairs, &entry.request.redacted_var_hints, refill_vars)
                .map_err(|missing| {
                    let hint = if strict {
                        "请用 --var KEY=VALUE 提供".to_string()
                    } else {
                        "快照无回填线索（redacted_var_hints 为空）——请用当前版本带 --var-state 重录，或手工修正快照中的 [REDACTED] 头".to_string()
                    };
                    crate::RupostError::ParseError(format!(
                        "脱敏头无法回填：{}——{hint}（W22/N16：发送前拦截，0 外发）",
                        missing.join(", ")
                    ))
                })?;
        for (name, val_str) in resolved_pairs {
            req = req.with_header(name.as_str(), &val_str)?;
        }
        if let Some(body_str) = &entry.request.body {
            req = req.with_body(body_str);
        }
        req = req.with_timeout(entry.request.timeout);
        Ok(req)
    }

    fn transport_error_entry(
        entry: &SnapshotEntry,
        request_number: usize,
        url: String,
        elapsed: Duration,
        error: &impl std::fmt::Display,
        matched_expected_failure: bool,
    ) -> ReplayEntryResult {
        let message = error
            .to_string()
            .lines()
            .next()
            .unwrap_or_default()
            .to_string();
        if matched_expected_failure {
            println!(
                "  {} [✓] Transport failure matched snapshot ({})",
                "[✓]".bold().green(),
                message
            );
        } else {
            println!("  {} Replay error: {}", "[✗]".bold().red(), message);
        }
        ReplayEntryResult {
            request_number,
            method: entry.request.method.clone(),
            url,
            expected_status: entry.response.as_ref().map(|r| r.status).unwrap_or(0),
            actual_status: None,
            matched: matched_expected_failure,
            duration_ms: elapsed.as_millis() as u64,
            error: if matched_expected_failure {
                None
            } else {
                Some(message)
            },
            body_matched: None,
            body_diff: None,
            response_body_snippet: None,
            request_id: None,
            trace_id: None,
            log_excerpt: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_repro_hint_detects_sibling_repro_http() {
        let dir = tempfile::tempdir().unwrap();
        let snap = dir.path().join("snapshot.json");
        std::fs::write(&snap, "{}").unwrap();
        assert!(format_repro_hint(&snap).is_none());

        let repro = dir.path().join("repro.http");
        std::fs::write(&repro, "GET http://example.com\n").unwrap();
        let hint = format_repro_hint(&snap).expect("should emit hint when repro.http exists");
        assert!(hint.contains("rupost t") && hint.contains("repro.http"), "{hint}");
    }

    #[test]
    fn test_restore_request_preserves_non_ascii_header() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            "x-note",
            reqwest::header::HeaderValue::from_bytes("中文备注".as_bytes()).unwrap(),
        );
        let entry = SnapshotEntry::new_success(
            "e1".to_string(),
            crate::history::model::RequestSnapshot {
                timeout: None,
                method: "GET".to_string(),
                url: "http://origin/x".to_string(),
                headers,
                body: None,
                redacted_var_hints: Vec::new(),
            },
            crate::history::model::ResponseSnapshot {
                status: 200,
                headers: reqwest::header::HeaderMap::new(),
                body: "ok".to_string(),
                body_truncated: Some(false),
            },
        );
        let req = ReplayExecutor::restore_request(
            &entry,
            "http://127.0.0.1:1/x",
            &std::collections::HashMap::new(),
        )
        .expect("restore must succeed");
        let restored = req.headers.get("x-note").expect("header must survive");
        assert_eq!(
            String::from_utf8_lossy(restored.as_bytes()),
            "中文备注",
            "non-ASCII header value must be lossy-preserved"
        );
    }

    fn sample_entry(request_number: usize) -> ReplayEntryResult {
        ReplayEntryResult {
            request_number,
            method: "GET".to_string(),
            url: "http://127.0.0.1:1/path?token=secret".to_string(),
            expected_status: 200,
            actual_status: Some(404),
            matched: false,
            duration_ms: 42,
            error: None,
            body_matched: None,
            body_diff: None,
            response_body_snippet: None,
            request_id: None,
            trace_id: None,
            log_excerpt: None,
        }
    }

    #[test]
    fn test_replay_entry_result_serde_round_trip() {
        let entry = sample_entry(2);
        let json = serde_json::to_string(&entry).unwrap();
        let back: ReplayEntryResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back.request_number, 2);
        assert_eq!(back.expected_status, 200);
        assert_eq!(back.actual_status, Some(404));
        assert!(!back.matched);
        assert_eq!(back.duration_ms, 42);
        assert!(back.error.is_none());
    }

    #[test]
    fn test_replay_entry_result_transport_error_round_trip() {
        let mut entry = sample_entry(3);
        entry.actual_status = None;
        entry.error = Some("error sending request".to_string());
        let json = serde_json::to_string(&entry).unwrap();
        let back: ReplayEntryResult = serde_json::from_str(&json).unwrap();
        assert_eq!(back.actual_status, None);
        assert_eq!(back.error.as_deref(), Some("error sending request"));
    }

    #[test]
    fn test_replay_entry_result_missing_optional_fields_backfill() {
        let back: ReplayEntryResult = serde_json::from_str(
            r#"{"request_number":1,"method":"GET","url":"http://x/","expected_status":200,"matched":true,"duration_ms":5}"#,
        )
        .unwrap();
        assert_eq!(back.actual_status, None);
        assert_eq!(back.error, None);
        assert_eq!(back.body_matched, None);
        assert_eq!(back.body_diff, None);
        assert_eq!(back.response_body_snippet, None);
    }
}

#[cfg(test)]
mod w22_refill_tests {
    use super::*;
    use std::collections::HashMap;

    fn vars(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn resolve_redacted_headers_decision_table() {
        let headers = vec![
            ("content-type".to_string(), "application/json".to_string()),
            ("authorization".to_string(), "Bearer [REDACTED]".to_string()),
        ];
        let hints = vec![(
            "Authorization".to_string(),
            "Bearer {{auth_token}}".to_string(),
        )];

        let out = resolve_redacted_headers_str(
            &headers,
            &hints,
            &vars(&[("auth_token", "tok-refill-123")]),
        )
        .unwrap();
        assert_eq!(
            out[0],
            ("content-type".to_string(), "application/json".to_string())
        );
        assert_eq!(
            out[1],
            (
                "authorization".to_string(),
                "Bearer tok-refill-123".to_string()
            )
        );

        let err = resolve_redacted_headers_str(&headers, &hints, &vars(&[])).unwrap_err();
        assert!(err.iter().any(|m| m.contains("auth_token")), "{err:?}");

        let literal_headers = vec![
            ("authorization".to_string(), "Bearer [REDACTED]".to_string()),
            ("x-legacy".to_string(), "[REDACTED]".to_string()),
        ];
        let literal_hints = vec![("x-legacy".to_string(), "X [REDACTED]".to_string())];
        let err = resolve_redacted_headers_str(
            &literal_headers,
            &literal_hints,
            &vars(&[("auth_token", "tok-x")]),
        )
        .unwrap_err();
        assert!(err.iter().any(|m| m.contains("x-legacy")), "{err:?}");

        let legacy_headers = vec![("authorization".to_string(), "Bearer [REDACTED]".to_string())];
        let err = resolve_redacted_headers_str(&legacy_headers, &[], &vars(&[])).unwrap_err();
        assert!(err.iter().any(|m| m.contains("authorization")), "{err:?}");
    }
}
