//! TUI / Web 工作台集成套件（可选门禁）。
//!
//! 默认 `cargo test --workspace` **不编译**本二进制（见 `Cargo.toml`
//! `required-features = ["tui", "web"]`）。跑法：
//!
//! ```bash
//! cargo test --features full --test tui_web_suite
//! # 或
//! cargo test --features tui,web --test tui_web_suite
//! ```
//!
//! 协议核心（SSE/WS/日志）仍在 PR 必跑的 `protocol_tui_web_suite`。

#![allow(clippy::collapsible_if, clippy::result_large_err)]
#[allow(dead_code)]
mod common;

#[path = "tui_web_suite/tui_features_full_test.rs"]
mod tui_features_full_test;
#[path = "tui_web_suite/tui_key_actions_test.rs"]
mod tui_key_actions_test;
#[path = "tui_web_suite/tui_smoke_test.rs"]
mod tui_smoke_test;
#[path = "tui_web_suite/tui_ws_session_test.rs"]
mod tui_ws_session_test;
#[path = "tui_web_suite/web_api_integration_test.rs"]
mod web_api_integration_test;
#[path = "tui_web_suite/web_security_test.rs"]
mod web_security_test;
