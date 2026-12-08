//! 快照重放领域结果模型（R6）。

use serde::{Deserialize, Serialize};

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

#[cfg(test)]
mod tests {
    use super::*;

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
