//! 协议 / 日志集成套件（PR 核心门禁）。
//!
//! TUI/Web 工作台用例已拆至 `tui_web_suite`（需 `--features tui,web` 或 `full`）。
//! 套件文件名保留 `protocol_tui_web_suite` 以免打断既有路径引用；语义上本二进制
//! 只覆盖协议与取证链路。

#![allow(clippy::collapsible_if, clippy::result_large_err)]
#[allow(dead_code)]
mod common;

#[path = "protocol_tui_web_suite/adversarial_regression_test.rs"]
mod adversarial_regression_test;
#[path = "protocol_tui_web_suite/byte_fidelity_test.rs"]
mod byte_fidelity_test;
#[path = "protocol_tui_web_suite/failure_echo_secret_redaction_test.rs"]
mod failure_echo_secret_redaction_test;
#[path = "protocol_tui_web_suite/log_correlator_test.rs"]
mod log_correlator_test;
#[path = "protocol_tui_web_suite/log_sources_adapter_test.rs"]
mod log_sources_adapter_test;
#[path = "protocol_tui_web_suite/logger_integration_test.rs"]
mod logger_integration_test;
#[path = "protocol_tui_web_suite/m7_reqwest_probe_test.rs"]
mod m7_reqwest_probe_test;
#[path = "protocol_tui_web_suite/project_log_source_gating_test.rs"]
mod project_log_source_gating_test;
#[path = "protocol_tui_web_suite/resource_lifecycle_test.rs"]
mod resource_lifecycle_test;
#[path = "protocol_tui_web_suite/sse_assertion_test.rs"]
mod sse_assertion_test;
#[path = "protocol_tui_web_suite/sse_stream_resilience_test.rs"]
mod sse_stream_resilience_test;
#[path = "protocol_tui_web_suite/websocket_integration_test.rs"]
mod websocket_integration_test;
