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
#[path = "protocol_tui_web_suite/tui_features_full_test.rs"]
mod tui_features_full_test;
#[path = "protocol_tui_web_suite/tui_key_actions_test.rs"]
mod tui_key_actions_test;
#[path = "protocol_tui_web_suite/tui_smoke_test.rs"]
mod tui_smoke_test;
#[path = "protocol_tui_web_suite/tui_ws_session_test.rs"]
mod tui_ws_session_test;
#[path = "protocol_tui_web_suite/web_api_integration_test.rs"]
mod web_api_integration_test;
#[path = "protocol_tui_web_suite/web_security_test.rs"]
mod web_security_test;
#[path = "protocol_tui_web_suite/websocket_integration_test.rs"]
mod websocket_integration_test;
