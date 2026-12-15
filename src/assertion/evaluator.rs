#![allow(clippy::items_after_test_module)]
use crate::assertion::extractor::extract_value;
use crate::assertion::types::{
    AssertError, AssertExpr, AssertTarget, AssertValue, AssertionResult, CompareOp,
};
use crate::utils::text::truncate_chars;
use std::fmt::Display;

/// 执行断言求值
pub fn evaluate_assertion(assertion: &AssertExpr, target: &dyn AssertTarget) -> AssertionResult {
    let raw = format_assertion(assertion);

    match assertion {
        AssertExpr::Compare { left, op, right } => {
            // 提取实际值
            let actual_value = match extract_value(target, left) {
                Ok(v) => v,
                Err(e) => {
                    if let AssertError::PathNotFound(_) = e {
                        // NEG-1（C2-CS-1）：`!contains` / `not contains` 在路径缺失时按空满足通过
                        // （absent -> pass）；`!=` 等其余比较运算符在路径缺失时仍必须报错（除非右值为 None/null）。
                        if *op == CompareOp::NotContains
                            && !matches!(right, AssertValue::None | AssertValue::Null)
                        {
                            return AssertionResult::success(
                                raw,
                                "not found".to_string(),
                                format!("{} {}", op, right),
                            );
                        } else if right == &AssertValue::None || right == &AssertValue::Null {
                            AssertValue::None
                        } else {
                            return AssertionResult::error(raw, e);
                        }
                    } else {
                        return AssertionResult::error(raw, e);
                    }
                }
            };

            // 比较值
            match actual_value.compare(*op, right) {
                Ok(passed) => {
                    let actual_str = actual_value.to_string();
                    let expected_str = format!("{} {}", op, right);

                    if passed {
                        AssertionResult::success(raw, actual_str, expected_str)
                    } else {
                        let message =
                            format_compare_failure(left, *op, right, &actual_value, &actual_str);
                        AssertionResult::failure(raw, actual_str, expected_str, message)
                    }
                }
                Err(e) => AssertionResult::error(raw, e),
            }
        }

        AssertExpr::Exists { path } => {
            // 检查路径是否存在
            match extract_value(target, path) {
                Ok(value) => {
                    let actual_str = value.to_string();
                    let expected_str = "exists".to_string();
                    AssertionResult::success(raw, actual_str, expected_str)
                }
                Err(_) => {
                    let message = format!("Expected {} to exist, but it was not found", path);
                    AssertionResult::failure(
                        raw,
                        "not found".to_string(),
                        "exists".to_string(),
                        message,
                    )
                }
            }
        }

        AssertExpr::NotExists { path } => {
            // C-F1-2（F2）：反向存在性——在→红、缺失→绿。提取成功即「在场」
            // （含显式 null 值），与 `!= None` 的泛化空值语义刻意不同。
            match extract_value(target, path) {
                Ok(value) => {
                    let actual_str = value.to_string();
                    let expected_str = "not exists".to_string();
                    let message = format!(
                        "Expected {} to NOT exist, but it was found (value: {})",
                        path, actual_str
                    );
                    AssertionResult::failure(raw, actual_str, expected_str, message)
                }
                Err(_) => {
                    AssertionResult::success(raw, "not found".to_string(), "not exists".to_string())
                }
            }
        }
    }
}

/// 格式化断言表达式为字符串
fn format_assertion(assertion: &AssertExpr) -> String {
    match assertion {
        AssertExpr::Compare { left, op, right } => {
            format!("{} {} {}", left, op, right)
        }
        AssertExpr::Exists { path } => {
            format!("{} exists", path)
        }
        AssertExpr::NotExists { path } => {
            format!("{} not exists", path)
        }
    }
}

use crate::assertion::parser::parse_assertion;

/// 评估常规的非流式断言
pub fn evaluate_assertions(
    resolved_assertions: &[String],
    target: &dyn AssertTarget,
) -> Vec<AssertionResult> {
    let mut assertion_results = Vec::new();
    for assertion_str in resolved_assertions {
        match parse_assertion(assertion_str) {
            Ok(assertion_expr) => {
                let result = evaluate_assertion(&assertion_expr, target);
                assertion_results.push(result);
            }
            Err(e) => {
                assertion_results.push(AssertionResult::error(assertion_str.clone(), e));
            }
        }
    }
    assertion_results
}

/// SSE 断言按左值路径前缀分类。此前用整串 `contains("stream.")` 判断，
/// `headers.x-stream-id == "x"` 或 `body.data.stream.x == 1` 会被误归入流事件断言。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SseAssertionKind {
    /// 对握手响应求值（左值不以 stream. 开头）
    Handshake,
    /// 对每个流事件求值（stream.* 但非 stream.llm.content）
    Event,
    /// 对流结束后累计的 LLM 内容求值
    LlmContent,
}

fn classify_sse_assertion(assertion_str: &str) -> SseAssertionKind {
    let lhs = assertion_str.trim_start();
    if lhs.starts_with("stream.llm.content") {
        SseAssertionKind::LlmContent
    } else if lhs.starts_with("stream.") {
        SseAssertionKind::Event
    } else {
        SseAssertionKind::Handshake
    }
}

/// 评估 SSE 握手断言 (左值不以 "stream." 开头的断言)
pub fn evaluate_sse_handshake_assertions(
    resolved_assertions: &[String],
    handshake_target: &dyn AssertTarget,
) -> Vec<AssertionResult> {
    let mut assertion_results = Vec::new();
    for assertion_str in resolved_assertions {
        if classify_sse_assertion(assertion_str) == SseAssertionKind::Handshake {
            match parse_assertion(assertion_str) {
                Ok(assertion_expr) => {
                    let result = evaluate_assertion(&assertion_expr, handshake_target);
                    assertion_results.push(result);
                }
                Err(e) => {
                    assertion_results.push(AssertionResult::error(assertion_str.clone(), e));
                }
            }
        }
    }
    assertion_results
}

/// 评估实时流事件断言 (左值以 "stream." 开头但非 "stream.llm.content")
pub fn evaluate_sse_event_assertions(
    resolved_assertions: &[String],
    virtual_target: &dyn AssertTarget,
    event_count: usize,
) -> Vec<AssertionResult> {
    let mut assertion_results = Vec::new();
    for assertion_str in resolved_assertions {
        if classify_sse_assertion(assertion_str) == SseAssertionKind::Event {
            match parse_assertion(assertion_str) {
                Ok(assertion_expr) => {
                    let result = evaluate_assertion(&assertion_expr, virtual_target);
                    assertion_results.push(result.with_stream_index(event_count));
                }
                Err(e) => {
                    assertion_results.push(
                        AssertionResult::error(assertion_str.clone(), e)
                            .with_stream_index(event_count),
                    );
                }
            }
        }
    }
    assertion_results
}

/// 评估左值为 "stream.llm.content" 的断言
pub fn evaluate_sse_llm_content_assertions(
    resolved_assertions: &[String],
    final_target: &dyn AssertTarget,
) -> Vec<AssertionResult> {
    let mut assertion_results = Vec::new();
    for assertion_str in resolved_assertions {
        if classify_sse_assertion(assertion_str) == SseAssertionKind::LlmContent {
            match parse_assertion(assertion_str) {
                Ok(assertion_expr) => {
                    let result = evaluate_assertion(&assertion_expr, final_target);
                    assertion_results.push(result);
                }
                Err(e) => {
                    assertion_results.push(AssertionResult::error(assertion_str.clone(), e));
                }
            }
        }
    }
    assertion_results
}

/// F6-c：格式化数组实际值的简洁预览（最多展示前 5 项且截断超长文本，防刷屏）
fn format_array_preview(items: &[AssertValue]) -> String {
    const MAX_PREVIEW_ITEMS: usize = 5;
    const MAX_PREVIEW_CHARS: usize = 100;
    let shown: Vec<String> = items
        .iter()
        .take(MAX_PREVIEW_ITEMS)
        .map(ToString::to_string)
        .collect();
    let suffix = if items.len() > MAX_PREVIEW_ITEMS {
        format!(", ... (+{} more)", items.len() - MAX_PREVIEW_ITEMS)
    } else {
        String::new()
    };
    let preview = format!("[{}{}]", shown.join(", "), suffix);
    truncate_chars(&preview, MAX_PREVIEW_CHARS, "...]")
}

/// F6-c：生成比较断言失败的自然语言描述（修复 `to be contains` 语病并附带数组实际值预览）
fn format_compare_failure(
    left: &impl Display,
    op: CompareOp,
    right: &AssertValue,
    actual_value: &AssertValue,
    actual_str: &str,
) -> String {
    let actual_display = match actual_value {
        AssertValue::Array(items) => format_array_preview(items),
        _ => actual_str.to_string(),
    };
    match op {
        CompareOp::Contains => {
            format!("Expected {left} to contain {right}, but got {actual_display}")
        }
        CompareOp::NotContains => {
            format!("Expected {left} not to contain {right}, but got {actual_display}")
        }
        _ => format!("Expected {left} to be {op} {right}, but got {actual_display}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assertion::parser::parse_assertion;
    use crate::http::Response;

    #[test]
    fn test_sse_assertion_classification_uses_lhs_prefix() {
        // 回归：此前整串 contains("stream.") 把 header 名/body 路径里含 "stream." 的
        // 握手断言误归入流事件断言，导致在错误目标上求值。
        assert_eq!(
            classify_sse_assertion(r#"headers.x-stream-id == "abc""#),
            SseAssertionKind::Handshake
        );
        assert_eq!(
            classify_sse_assertion("body.data.stream.x == 1"),
            SseAssertionKind::Handshake
        );
        assert_eq!(
            classify_sse_assertion("status == 200"),
            SseAssertionKind::Handshake
        );
        assert_eq!(
            classify_sse_assertion(r#"stream.event == "message""#),
            SseAssertionKind::Event
        );
        assert_eq!(
            classify_sse_assertion("stream.body.delta exists"),
            SseAssertionKind::Event
        );
        assert_eq!(
            classify_sse_assertion(r#"stream.llm.content contains "hi""#),
            SseAssertionKind::LlmContent
        );
        // 前导空白容忍
        assert_eq!(
            classify_sse_assertion("  stream.event exists"),
            SseAssertionKind::Event
        );
    }
    use crate::http::types::Status;
    use reqwest::header::HeaderMap;
    use std::time::Duration;

    fn create_test_response(status: u16, body: &str, duration_ms: u64) -> Response {
        let mut headers = HeaderMap::new();
        headers.insert("content-type", "application/json".parse().unwrap());

        Response {
            status: Status::new(status).unwrap(),
            headers,
            body: body.to_string(),
            duration: Duration::from_millis(duration_ms),
            ttfb: Duration::from_millis(0),
            transfer: Duration::from_millis(0),
            diagnose_report: None,
        }
    }

    #[test]
    fn test_evaluate_status_success() {
        let assertion = parse_assertion("status == 200").unwrap();
        let response = create_test_response(200, "{}", 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(result.passed);
        assert_eq!(result.actual, Some("200".to_string()));
    }

    #[test]
    fn test_evaluate_status_failure() {
        let assertion = parse_assertion("status == 200").unwrap();
        let response = create_test_response(404, "{}", 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(!result.passed);
        assert_eq!(result.actual, Some("404".to_string()));
        assert!(result.message.is_some());
    }

    #[test]
    fn test_evaluate_header_contains() {
        let assertion = parse_assertion("headers.content-type contains \"json\"").unwrap();
        let response = create_test_response(200, "{}", 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(result.passed);
    }

    #[test]
    fn test_evaluate_body_number() {
        let assertion = parse_assertion("body.id > 0").unwrap();
        let response = create_test_response(200, r#"{"id": 42}"#, 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(result.passed);
        assert_eq!(result.actual, Some("42".to_string()));
    }

    #[test]
    fn test_evaluate_body_string() {
        let assertion = parse_assertion("body.name == \"test\"").unwrap();
        let response = create_test_response(200, r#"{"name": "test"}"#, 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(result.passed);
    }

    #[test]
    fn test_evaluate_response_time() {
        let assertion = parse_assertion("response.time < 200").unwrap();
        let response = create_test_response(200, "{}", 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(result.passed);
        assert_eq!(result.actual, Some("100".to_string()));
    }

    #[test]
    fn test_evaluate_exists_success() {
        let assertion = parse_assertion("body.token exists").unwrap();
        let response = create_test_response(200, r#"{"token": "abc123"}"#, 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(result.passed);
    }

    #[test]
    fn test_evaluate_exists_failure() {
        let assertion = parse_assertion("body.token exists").unwrap();
        let response = create_test_response(200, r#"{}"#, 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(!result.passed);
        assert!(result.message.is_some());
    }

    #[test]
    fn test_evaluate_exists_object_and_array_success() {
        let response = create_test_response(200, r#"{"user": {"id": 123}, "items": [1, 2]}"#, 100);

        let assertion_obj = parse_assertion("body.user exists").unwrap();
        let result_obj = evaluate_assertion(&assertion_obj, &response);
        assert!(result_obj.passed);
        assert_eq!(result_obj.actual, Some("object".to_string()));

        let assertion_arr = parse_assertion("body.items exists").unwrap();
        let result_arr = evaluate_assertion(&assertion_arr, &response);
        assert!(result_arr.passed);
        assert_eq!(result_arr.actual, Some("array".to_string()));
    }

    /// C-F1-2（F2）`not exists` 决策表：缺失→绿 / 在场→红 / **显式 null→红**
    /// （结构性在场），并锁定与 `!= None` 的语义分界——同一 null 字段对
    /// `== None` 绿、对 `not exists` 红。（反假守护：把 NotExists 求值臂的
    /// Ok 分支改成 success → 在场臂红；Err 分支改成 failure → 缺失臂红。）
    #[test]
    fn test_evaluate_not_exists_decision_table() {
        let response_missing = create_test_response(200, r#"{}"#, 100);
        let response_present = create_test_response(200, r#"{"name": "user-7"}"#, 100);
        let response_null = create_test_response(200, r#"{"legacy": null}"#, 100);

        // 缺失 → 绿
        let expr = parse_assertion("body.missing_field not exists").unwrap();
        let result = evaluate_assertion(&expr, &response_missing);
        assert!(result.passed);
        assert_eq!(result.expected, "not exists");

        // 在场 → 红（含消息）
        let expr = parse_assertion("body.name not exists").unwrap();
        let result = evaluate_assertion(&expr, &response_present);
        assert!(!result.passed);
        assert!(result.message.unwrap_or_default().contains("NOT exist"));

        // 显式 null → 红（结构性在场：not exists ≠ 泛化空值）
        let expr = parse_assertion("body.legacy not exists").unwrap();
        let result = evaluate_assertion(&expr, &response_null);
        assert!(!result.passed, "显式 null 对 not exists 必须红（在场）");

        // 语义分界写死：同一 null 字段对 == None 是绿的
        let expr = parse_assertion("body.legacy == None").unwrap();
        let result = evaluate_assertion(&expr, &response_null);
        assert!(result.passed, "== None 对显式 null 必须绿（泛化空值语义）");

        // !exists 短写与全拼求值等价
        let a = parse_assertion("body.missing_field not exists").unwrap();
        let b = parse_assertion("body.missing_field !exists").unwrap();
        assert_eq!(
            evaluate_assertion(&a, &response_missing).passed,
            evaluate_assertion(&b, &response_missing).passed
        );
    }

    /// NEG-1（C2-CS-1）`!contains` / `not contains` 决策表：
    /// (a) 在场且命中子串 → 失败；
    /// (b) 在场但不命中 → 通过；
    /// (c) 路径缺失（PathNotFound）→ 通过（缺失空满足 absent → pass）；
    /// (d) 回归边界：`body.msg != "err"` 在路径缺失时仍必须失败（不得漂移为通过）；
    /// (e) 非法 JSON / 显式 null / 数字类型不得走空满足假绿。
    #[test]
    fn test_evaluate_not_contains_decision_table() {
        let response_match = create_test_response(200, r#"{"msg": "fatal err occurred"}"#, 100);
        let response_clean = create_test_response(200, r#"{"msg": "all good"}"#, 100);
        let response_missing = create_test_response(200, r#"{}"#, 100);
        let response_null = create_test_response(200, r#"{"msg": null}"#, 100);
        let response_number = create_test_response(200, r#"{"msg": 123}"#, 100);
        let response_invalid_json = create_test_response(200, "not-json", 100);

        for assertion_str in [
            r#"body.msg !contains "err""#,
            r#"body.msg not contains "err""#,
        ] {
            let expr = parse_assertion(assertion_str).unwrap();

            // (a) 在场且命中 → 失败
            let res_match = evaluate_assertion(&expr, &response_match);
            assert!(
                !res_match.passed,
                "{assertion_str} should fail when matched"
            );
            assert!(res_match.message.is_some());

            // (b) 在场但不命中 → 通过
            let res_clean = evaluate_assertion(&expr, &response_clean);
            assert!(
                res_clean.passed,
                "{assertion_str} should pass when not matched"
            );

            // (c) 路径缺失（PathNotFound）→ 通过（absent -> pass）
            let res_missing = evaluate_assertion(&expr, &response_missing);
            assert!(
                res_missing.passed,
                "{assertion_str} should pass on PathNotFound (absent -> pass), got {:?}",
                res_missing.message
            );
            assert_eq!(res_missing.actual.as_deref(), Some("not found"));

            // (e) 显式 null / 数字 / 非法 JSON → 仍失败（仅 PathNotFound 走空满足）
            assert!(
                !evaluate_assertion(&expr, &response_null).passed,
                "{assertion_str} must fail on explicit null"
            );
            assert!(
                !evaluate_assertion(&expr, &response_number).passed,
                "{assertion_str} must fail on number type mismatch"
            );
            assert!(
                !evaluate_assertion(&expr, &response_invalid_json).passed,
                "{assertion_str} must fail on invalid JSON"
            );
        }

        // Header 缺失同样适用空满足
        let header_expr = parse_assertion(r#"headers.x-error !contains "fail""#).unwrap();
        assert!(evaluate_assertion(&header_expr, &response_missing).passed);

        // (d) 回归边界：`!=` 面对路径缺失必须仍然失败！
        let ne_expr = parse_assertion(r#"body.msg != "err""#).unwrap();
        let ne_missing = evaluate_assertion(&ne_expr, &response_missing);
        assert!(
            !ne_missing.passed,
            "body.msg != \"err\" MUST still fail when path is missing"
        );
    }

    /// Issue #29：`contains` / `!contains` JSON 数组精确元素成员判断决策表
    #[test]
    fn test_evaluate_array_contains_and_not_contains_decision_table() {
        let resp = create_test_response(
            200,
            r#"{"tags": ["vip", "beta"], "nums": [1, 2, 3], "flags": [true], "empty": [], "obj": {"a": 1}}"#,
            50,
        );
        let resp_missing = create_test_response(200, r#"{}"#, 50);

        // 字符串数组：精确元素命中，不做子串模糊匹配
        assert!(
            evaluate_assertion(
                &parse_assertion(r#"body.tags contains "vip""#).unwrap(),
                &resp
            )
            .passed
        );
        assert!(
            !evaluate_assertion(
                &parse_assertion(r#"body.tags contains "vi""#).unwrap(),
                &resp
            )
            .passed
        );
        assert!(
            evaluate_assertion(
                &parse_assertion(r#"body.tags !contains "vi""#).unwrap(),
                &resp
            )
            .passed
        );
        assert!(
            !evaluate_assertion(
                &parse_assertion(r#"body.tags !contains "vip""#).unwrap(),
                &resp
            )
            .passed
        );

        // 数字与布尔数组：严格标量类型相等（2 != "2"）
        assert!(
            evaluate_assertion(&parse_assertion("body.nums contains 2").unwrap(), &resp).passed
        );
        assert!(
            !evaluate_assertion(
                &parse_assertion(r#"body.nums contains "2""#).unwrap(),
                &resp
            )
            .passed
        );
        assert!(
            evaluate_assertion(
                &parse_assertion(r#"body.nums !contains "2""#).unwrap(),
                &resp
            )
            .passed
        );
        assert!(
            evaluate_assertion(&parse_assertion("body.flags contains true").unwrap(), &resp).passed
        );
        assert!(
            !evaluate_assertion(
                &parse_assertion(r#"body.flags contains "true""#).unwrap(),
                &resp
            )
            .passed
        );

        // 空数组与缺席字段
        assert!(
            !evaluate_assertion(
                &parse_assertion(r#"body.empty contains "a""#).unwrap(),
                &resp
            )
            .passed
        );
        assert!(
            evaluate_assertion(
                &parse_assertion(r#"body.empty !contains "a""#).unwrap(),
                &resp
            )
            .passed
        );
        assert!(
            evaluate_assertion(
                &parse_assertion(r#"body.tags !contains "vip""#).unwrap(),
                &resp_missing
            )
            .passed
        );
        assert!(
            !evaluate_assertion(
                &parse_assertion(r#"body.tags contains "vip""#).unwrap(),
                &resp_missing
            )
            .passed
        );

        // Object 左值报 TypeMismatch 且提示仅支持 string / array
        let obj_res =
            evaluate_assertion(&parse_assertion(r#"body.obj contains "a""#).unwrap(), &resp);
        assert!(!obj_res.passed);
        let msg = obj_res.message.unwrap_or_default();
        assert!(
            msg.contains("Type mismatch") && msg.contains("string or array"),
            "unexpected msg: {msg}"
        );
    }

    #[test]
    fn test_evaluate_nested_body() {
        let assertion = parse_assertion("body.user.id == 123").unwrap();
        let response = create_test_response(200, r#"{"user": {"id": 123}}"#, 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(result.passed);
    }

    #[test]
    fn test_evaluate_path_not_found() {
        let assertion = parse_assertion("body.missing == 123").unwrap();
        let response = create_test_response(200, r#"{}"#, 100);
        let result = evaluate_assertion(&assertion, &response);

        assert!(!result.passed);
        assert!(result.message.is_some());
    }

    #[test]
    fn test_evaluate_none_and_null_semantics() {
        let response_empty = create_test_response(200, r#"{}"#, 100);
        let response_null = create_test_response(200, r#"{"token": null}"#, 100);
        let response_value = create_test_response(200, r#"{"token": "abc"}"#, 100);

        // 1. 验证缺失字段 == None
        let assertion_missing_none = parse_assertion("body.token == None").unwrap();
        let result = evaluate_assertion(&assertion_missing_none, &response_empty);
        assert!(result.passed);

        // 2. 验证缺失字段 == null (泛化语义)
        let assertion_missing_null = parse_assertion("body.token == null").unwrap();
        let result = evaluate_assertion(&assertion_missing_null, &response_empty);
        assert!(result.passed);

        // 3. 验证显式 null 字段 == None
        let result = evaluate_assertion(&assertion_missing_none, &response_null);
        assert!(result.passed);

        // 4. 验证显式 null 字段 == null
        let result = evaluate_assertion(&assertion_missing_null, &response_null);
        assert!(result.passed);

        // 5. 验证非空字段 == None 应该失败
        let result = evaluate_assertion(&assertion_missing_none, &response_value);
        assert!(!result.passed);

        // 6. 验证非空字段 != None 应该成功
        let assertion_not_none = parse_assertion("body.token != None").unwrap();
        let result = evaluate_assertion(&assertion_not_none, &response_value);
        assert!(result.passed);

        // 7. 验证缺失字段 != None 应该失败
        let result = evaluate_assertion(&assertion_not_none, &response_empty);
        assert!(!result.passed);

        // 8. 验证带双引号的 "None" 仅作普通字符串校验
        let assertion_quoted_none = parse_assertion("body.token == \"None\"").unwrap();
        let response_str_none = create_test_response(200, r#"{"token": "None"}"#, 100);

        let result = evaluate_assertion(&assertion_quoted_none, &response_str_none);
        assert!(result.passed);

        let result = evaluate_assertion(&assertion_quoted_none, &response_empty);
        assert!(!result.passed);
    }

    #[test]
    fn test_evaluate_assertions_batch() {
        let response = create_test_response(200, r#"{"id": 42}"#, 100);
        let resolved = vec!["status == 200".to_string(), "body.id > 0".to_string()];
        let results = evaluate_assertions(&resolved, &response);
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.passed));
    }

    #[test]
    fn test_evaluate_sse_handshake_assertions() {
        let response = create_test_response(200, "{}", 100);
        let resolved = vec![
            "status == 200".to_string(),
            "stream.event == \"message\"".to_string(),
        ];
        let results = evaluate_sse_handshake_assertions(&resolved, &response);
        assert_eq!(results.len(), 1); // 应该过滤掉包含 stream. 的断言
        assert!(results[0].passed);
    }

    #[test]
    fn test_evaluate_sse_event_assertions() {
        let response = create_test_response(200, r#"{"data": "stream-delta"}"#, 100);
        let resolved = vec![
            "status == 200".to_string(), // 不包含 stream. 不应该在此处理
            "stream.body.data == \"stream-delta\"".to_string(),
            "stream.llm.content == \"hello\"".to_string(), // 包含 llm.content 不应该在此处理
        ];
        let results = evaluate_sse_event_assertions(&resolved, &response, 5);
        assert_eq!(results.len(), 1);
        assert!(results[0].passed);
        assert_eq!(results[0].stream_event_index, Some(5));
    }

    #[test]
    fn test_evaluate_sse_llm_content_assertions() {
        let response = create_test_response(200, r#"{"reply": "hello"}"#, 100);
        let resolved = vec![
            "status == 200".to_string(),
            "stream.llm.content == \"hello\"".to_string(), // 应该匹配
        ];
        let results = evaluate_sse_llm_content_assertions(&resolved, &response);
        assert_eq!(results.len(), 1);
        // 因为我们只是匹配断言字符串包含 "stream.llm.content"，实际评估时它会在 response (比如虚拟响应) 上求值
        // 这里的测试只是为了验证断言过滤
    }

    /// F6-c：数组 contains / !contains 失败提示自然语言化且展示截断后的实际数组预览
    #[test]
    fn test_array_contains_failure_message_shows_preview_without_grammar_bug() {
        let response = create_test_response(200, r#"{"tags": ["alpha", "beta", "gamma"]}"#, 50);
        let expr = parse_assertion(r#"body.tags contains "z""#).unwrap();
        let res = evaluate_assertion(&expr, &response);
        assert!(!res.passed);
        assert_eq!(res.actual.as_deref(), Some("array"));
        let msg = res.message.as_deref().unwrap_or("");
        assert!(
            msg.contains(
                r#"Expected body.tags to contain "z", but got ["alpha", "beta", "gamma"]"#
            ),
            "unexpected failure message: {msg}"
        );
        assert!(
            !msg.contains("to be contains"),
            "grammar bug remains: {msg}"
        );

        let neg_expr = parse_assertion(r#"body.tags !contains "beta""#).unwrap();
        let neg_res = evaluate_assertion(&neg_expr, &response);
        assert!(!neg_res.passed);
        let neg_msg = neg_res.message.as_deref().unwrap_or("");
        assert!(
            neg_msg.contains(r#"Expected body.tags not to contain "beta""#),
            "unexpected !contains failure message: {neg_msg}"
        );
    }
}
