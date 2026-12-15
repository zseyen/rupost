//! AI 创作期增强集成套件（可选门禁）。
//!
//! 默认 `cargo test --workspace` **不编译**本二进制（`required-features = ["ai"]`）。
//! 跑法：
//!
//! ```bash
//! cargo test --features full --test ai_suite
//! # 或
//! cargo test --features ai --test ai_suite
//! ```

#[allow(dead_code)]
mod common;

#[path = "ai_suite/ai_assert_test.rs"]
mod ai_assert_test;
#[path = "ai_suite/ai_bootstrap_test.rs"]
mod ai_bootstrap_test;
#[path = "ai_suite/ai_resolve_test.rs"]
mod ai_resolve_test;
#[path = "ai_suite/ai_triage_test.rs"]
mod ai_triage_test;
#[path = "ai_suite/artifact_mining_test.rs"]
mod artifact_mining_test;
#[path = "ai_suite/llm_mvp_test.rs"]
mod llm_mvp_test;
