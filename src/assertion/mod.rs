//! 断言模块 - 提供 API 响应断言能力
//!
//! ## 断言 DSL 演进与治理上限（NEG-1 / C2-CS-1）
//!
//! - **否定族封顶于 `exists` / `contains`**：即仅允许 `not exists` / `!exists` 与
//!   `not contains` / `!contains` 两对语义锚点；**永久拒绝通用 `not(...)` 前缀/包裹否定**，
//!   避免在路径缺失（`PathNotFound`）、显式 `null` 与类型不匹配上陷入 SQL 式三值逻辑泥潭，
//!   防止字段缺失或 JSONPath 拼错时静默变绿（假守护）。
//! - **新运算符准入双门槛**（详见 `doc/dev/development_standards.md` §17）：
//!   1. 给出既有运算符组合不可表达的真实 API 失败场景；
//!   2. 显式裁定路径缺失（`PathNotFound`）、显式 `null` 与 `None` 下的三态真值表。

mod evaluator;
mod extractor;
mod parser;
mod types;

pub use evaluator::{
    evaluate_assertion, evaluate_assertions, evaluate_sse_event_assertions,
    evaluate_sse_handshake_assertions, evaluate_sse_llm_content_assertions,
};
pub use extractor::{extract_value, json_value_to_assert_value};
pub use parser::{
    find_operator, find_operator_span, parse_assert_value, parse_assertion,
    validate_matches_pattern,
};
pub use types::{
    AssertError, AssertExpr, AssertTarget, AssertValue, AssertionResult, CompareOp, ValuePath,
};
