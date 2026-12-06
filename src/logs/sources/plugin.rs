//! M0 C1-3（02-architecture-and-tech-choices.md §2.3 Tier 3 · `plugin://`）：插件日志源 Stdio IPC 桥接。
//!
//! 安全纪律（F-24）：插件 manifest 必须显式声明 `capabilities` 含 `log_source`
//! ——缺省视为请求插件，`plugin://` 拒绝调用无能力插件；IPC 协议为纯 JSON
//!（stdin `{"schema_version":"1.0","query":...}`，**不含派生 since_secs**），
//! stdout 三态 JSON 读回后**强制**过 `correlate_and_filter` + RedactionPolicy +
//! mask_pii 二次脱敏（不信任插件输出面）。

use crate::RupostError;
use crate::logs::correlate::correlate_and_filter;
use crate::logs::sources::LogSource;
use crate::logs::types::{LogEvent, LogFetchResult, LogFetchStatus, LogMatchMode, LogQuery};
use crate::security::redact::RedactionPolicy;
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// IPC 请求信封（冻结：无派生 since_secs——插件按 query 时间窗自算）
#[derive(Debug, Serialize)]
pub struct IpcRequest<'a> {
    pub schema_version: &'a str,
    pub query: &'a LogQuery,
}

/// IPC 响应三态（冻结）
#[derive(Debug, Clone, Deserialize)]
pub struct IpcResponse {
    pub ok: bool,
    #[serde(default)]
    pub events: Vec<LogEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 插件进程调用注入面（真实实现由 C1-4 接线层经 plugin/driver 管道提供；
/// 单测用 fake 锁协议契约）
pub trait PluginInvoker: Sync {
    /// 写 IPC 请求 → 读 IPC 响应；传输故障返回 Err（映射 SourceError）
    fn invoke(&self, spec_name: &str, request_json: &str) -> Result<String, RupostError>;
}

/// 能力门（F-24）：manifest `capabilities` 必须显式含 `log_source`
pub fn require_log_source_capability(
    plugin_name: &str,
    capabilities: &[String],
) -> Result<(), RupostError> {
    if capabilities.iter().any(|c| c == "log_source") {
        Ok(())
    } else {
        Err(RupostError::LogSourceError(format!(
            "插件 {plugin_name:?} 未声明 capabilities=[\"log_source\"]——plugin:// 拒绝调用无该能力插件（缺省视为请求插件）"
        )))
    }
}

/// Tier 3 插件日志源
pub struct PluginLogSource<I: PluginInvoker> {
    spec_name: String,
    invoker: I,
}

impl<I: PluginInvoker> PluginLogSource<I> {
    pub fn new(spec_name: impl Into<String>, invoker: I) -> Self {
        Self {
            spec_name: spec_name.into(),
            invoker,
        }
    }

    fn invoke_ipc(&self, query: &LogQuery) -> Result<Vec<LogEvent>, RupostError> {
        let request = IpcRequest {
            schema_version: "1.0",
            query,
        };
        let json = serde_json::to_string(&request)
            .map_err(|e| RupostError::LogSourceError(format!("IPC 请求序列化失败: {e}")))?;
        let raw = self.invoker.invoke(&self.spec_name, &json)?;
        let resp: IpcResponse = serde_json::from_str(raw.trim()).map_err(|e| {
            RupostError::LogSourceError(format!("插件 IPC 响应不是合法三态 JSON: {e}"))
        })?;
        if !resp.ok {
            // 插件侧错误：走脱敏后以 SourceError 呈现
            let detail = resp
                .error
                .map(|e| {
                    crate::security::redact::mask_pii(
                        &crate::security::redact::mask_inline_secrets(&e),
                    )
                })
                .unwrap_or_else(|| "插件报告失败（无 error 详情）".to_string());
            return Err(RupostError::LogSourceError(format!(
                "插件 {plugin}: {detail}",
                plugin = self.spec_name
            )));
        }
        Ok(resp.events)
    }
}

impl<I: PluginInvoker> LogSource for PluginLogSource<I> {
    fn name(&self) -> &str {
        &self.spec_name
    }

    fn fetch(&self, query: &LogQuery) -> LogFetchResult {
        let t0 = Instant::now();
        let raw_events = match self.invoke_ipc(query) {
            Ok(e) => e,
            Err(e) => {
                return LogFetchResult {
                    source_name: self.spec_name.clone(),
                    dropped_error_events: None,
                    status: LogFetchStatus::SourceError,
                    match_mode: None,
                    events: Vec::new(),
                    truncated: false,
                    elapsed_ms: u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
                    concurrent_requests_in_window: None,
                    warning: Some(crate::security::redact::mask_pii(
                        &crate::security::redact::mask_inline_secrets(&e.to_string()),
                    )),
                };
            }
        };
        // 二次脱敏强制关：插件输出不可信任面 → 统一安全出口
        let policy = RedactionPolicy::builtin();
        let slack = crate::logs::resolve_logs_config()
            .map(|c| c.time_window_slack_secs)
            .unwrap_or(crate::logs::types::DEFAULT_TIME_WINDOW_SLACK_SECS);
        let outcome = correlate_and_filter(&raw_events, query, slack, &policy, 0);
        let (match_mode, filtered, truncated) =
            (outcome.match_mode, outcome.events, outcome.truncated);
        let dropped_error_events =
            crate::logs::types::dropped_error_count(outcome.dropped_error_events);
        LogFetchResult {
            source_name: self.spec_name.clone(),
            status: if match_mode.is_some() {
                LogFetchStatus::Matched
            } else {
                LogFetchStatus::NoMatch
            },
            match_mode: Some(match_mode.unwrap_or(LogMatchMode::RawWindow)),
            events: filtered,
            truncated,
            elapsed_ms: u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
            concurrent_requests_in_window: None,
            warning: None,
            dropped_error_events,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeInvoker {
        response: String,
    }
    impl PluginInvoker for FakeInvoker {
        fn invoke(&self, _spec: &str, request_json: &str) -> Result<String, RupostError> {
            // 协议锁：请求不含派生 since_secs
            assert!(
                !request_json.contains("since_secs"),
                "IPC 请求禁带 since_secs"
            );
            assert!(request_json.contains("schema_version"));
            Ok(self.response.clone())
        }
    }

    fn query() -> LogQuery {
        let now = chrono::Utc::now();
        LogQuery {
            request_id: Some("rid-plug-1".to_string()),
            trace_id: None,
            start_ts: now - chrono::Duration::seconds(100),
            end_ts: now - chrono::Duration::seconds(50),
            method: "GET".to_string(),
            path: "/api/x".to_string(),
            status: Some(500),
            max_lines: 200,
            max_bytes: 65_536,
        }
    }

    /// 能力门（F-24）：无声明拒绝 / 声明放行（反假守护：删 contains 臂 → 拒绝臂红）
    #[test]
    fn capability_gate_table() {
        assert!(require_log_source_capability("p", &[]).is_err());
        assert!(require_log_source_capability("p", &["other".to_string()]).is_err());
        assert!(require_log_source_capability("p", &["log_source".to_string()]).is_ok(),);
        let err = require_log_source_capability("ghost", &[]).unwrap_err();
        assert!(err.to_string().contains("log_source"), "{err}");
    }

    /// IPC 契约：ok=true 带命中 → Matched + 二次脱敏（插件输出不可信）
    #[test]
    fn ipc_hit_masked_and_matched() {
        let resp = r#"{"ok":true,"events":[{"text":"rid-plug-1 boom api_key=sk-plugin-leak phone=13612345678"}]}"#;
        let src = PluginLogSource::new(
            "log_plug",
            FakeInvoker {
                response: resp.to_string(),
            },
        );
        let out = src.fetch(&query());
        assert_eq!(out.status, LogFetchStatus::Matched);
        let text = &out.events[0].text;
        assert!(text.contains("rid-plug-1"), "证据保留: {text:?}");
        assert!(!text.contains("sk-plugin-leak"), "策略脱敏: {text:?}");
        assert!(!text.contains("13612345678"), "PII 掩码: {text:?}");
    }

    /// IPC 三态：ok=false / 非法 JSON → SourceError（脱敏 warning）
    #[test]
    fn ipc_error_states() {
        let src = PluginLogSource::new(
            "p",
            FakeInvoker {
                response: r#"{"ok":false,"error":"db down token=leaky-token-1"}"#.to_string(),
            },
        );
        let out = src.fetch(&query());
        assert_eq!(out.status, LogFetchStatus::SourceError);
        assert!(!out.warning.as_ref().unwrap().contains("leaky-token-1"));

        let src = PluginLogSource::new(
            "p",
            FakeInvoker {
                response: "not json at all".to_string(),
            },
        );
        let out = src.fetch(&query());
        assert_eq!(out.status, LogFetchStatus::SourceError);
    }

    /// ok=true 空事件 → NoMatch（match_mode 缺省 RawWindow 语义仅在 Matched 时有意义）
    #[test]
    fn ipc_empty_is_no_match() {
        let src = PluginLogSource::new(
            "p",
            FakeInvoker {
                response: r#"{"ok":true,"events":[]}"#.to_string(),
            },
        );
        let out = src.fetch(&query());
        assert_eq!(out.status, LogFetchStatus::NoMatch);
        assert!(out.events.is_empty());
    }
}
