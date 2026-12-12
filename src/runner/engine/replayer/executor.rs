//! 快照基线重放执行编排器：协调请求还原（`request`）、响应 Diff（`diff`）与终端呈现（`render`）。

#![allow(clippy::collapsible_if)]

use super::diff::{DEFAULT_IGNORE_FIELDS, compare_bodies};
use super::render;
use super::request::{restore_request, rewrite_target_url, validate_suite_redacted_headers};
use super::types::{ReplayEntryResult, ReplayReport};
use crate::Result;
use crate::history::SnapshotEntry;
use crate::http::Client;
use std::collections::HashMap;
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
    refill_vars: HashMap<String, String>,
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
            client: Client::try_new(None)?,
            target_url,
            parsed_target,
            verbose,
            refill_vars: HashMap::new(),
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
    pub fn with_variables(mut self, vars: HashMap<String, String>) -> Self {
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
        render::print_suite_loaded(suite.entries.len());
        validate_suite_redacted_headers(&suite.entries, &self.refill_vars)?;
        render::print_suite_banner(suite.masking.as_deref(), self.target_url.as_deref());

        let mut entries = Vec::with_capacity(suite.entries.len());
        let mut passed = 0;
        let mut failed = 0;
        let start_time = Instant::now();

        for (idx, entry) in suite.entries.iter().enumerate() {
            let request_number = idx + 1;
            render::print_entry_start(request_number, &entry.request.method, &entry.request.url);

            let result = self.replay_entry(entry, request_number).await;
            if result.matched {
                passed += 1;
            } else {
                failed += 1;
            }
            entries.push(result);
        }

        render::print_summary(
            suite.entries.len(),
            passed,
            failed,
            start_time.elapsed(),
            &entries,
            path_ref,
        );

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
        let target_url = rewrite_target_url(&entry.request.url, self.parsed_target.as_ref());
        let start = Instant::now();

        let req = match restore_request(entry, &target_url, &self.refill_vars) {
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
            render::print_unexpected_response(&mismatch_msg);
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
        let matched = status_matched && body_matched.unwrap_or(true);

        render::print_entry_outcome(
            expected_status,
            actual_status,
            status_matched,
            truncated,
            body_diff.as_deref(),
            elapsed,
        );

        let redacted_body = || {
            crate::security::redact::redact_and_truncate_body(
                &res.body,
                crate::security::redact::DEFAULT_SNIPPET_MAX_BYTES,
            )
        };
        if self.verbose {
            render::print_verbose_body(&redacted_body());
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
        render::print_transport_error(&message, matched_expected_failure);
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
