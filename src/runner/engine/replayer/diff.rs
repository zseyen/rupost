//! 快照重放响应体深比较（T4 Smart Diff：抖动键排除、敏感值掩码、前 3 处差异截断）。

/// body 比对参与上限：任一侧超过即跳过（body_matched=None），防 MB 级全量 parse
pub(super) const BODY_COMPARE_MAX_BYTES: usize = 256 * 1024;

/// 默认排除列表（14 键，叶子键名精确匹配、大小写敏感；剔除裸 date/time 高业务误伤键）
pub(super) const DEFAULT_IGNORE_FIELDS: [&str; 14] = [
    "timestamp",
    "created_at",
    "updated_at",
    "uuid",
    "request_id",
    "requestId",
    "trace_id",
    "traceId",
    "span_id",
    "token",
    "session_id",
    "sessionId",
    "access_token",
    "refresh_token",
];

/// T4 body 比对：返回 (结论, 差异摘要)。
/// - 快照 body 为占位标记文本或空 → 未参与比对（None, None）——旧导出条目无 body 可言
/// - 双侧任一超过 256KB → 未参与比对
/// - 双侧均可 JSON 解析 → 深比较（排除键双侧剔除）
/// - 解析能力不对等 → body 失败（内容类型漂移）
/// - 双侧均不可解析 → 原文相等比较（不等报 `body changed (non-JSON)`，关 200→200 换页盲区）
pub(super) fn compare_bodies(
    expected_body: &str,
    actual_body: &str,
    ignore_fields: &[String],
) -> (Option<bool>, Option<String>) {
    const PLACEHOLDER: &str = "Old snapshot: body not recorded";
    if expected_body.is_empty() || expected_body == PLACEHOLDER {
        return (None, None);
    }
    if expected_body.len() > BODY_COMPARE_MAX_BYTES || actual_body.len() > BODY_COMPARE_MAX_BYTES {
        return (None, None);
    }

    let expected_json = serde_json::from_str::<serde_json::Value>(expected_body).ok();
    let actual_json = serde_json::from_str::<serde_json::Value>(actual_body).ok();
    match (expected_json, actual_json) {
        (Some(exp), Some(act)) => {
            let mut diffs: Vec<String> = Vec::new();
            let equal = diff_values(&exp, &act, "", ignore_fields, &mut diffs);
            if equal {
                (Some(true), None)
            } else {
                let summary = if diffs.is_empty() {
                    "body differs".to_string()
                } else {
                    diffs.join("; ")
                };
                // 键名掩码之后再走自由文本 SSOT：非敏感键下的 sk_live_ / JWT 等值形态
                // 不得进入 stdout 与 ReplayEntryResult.body_diff。
                let summary = crate::security::redact::RedactionPolicy::builtin()
                    .mask_free_text_and_secrets(&summary);
                let summary = crate::security::redact::truncate_utf8_safe(&summary, 512);
                (Some(false), Some(summary))
            }
        }
        (Some(_), None) | (None, Some(_)) => {
            // 解析能力不对等：一侧 JSON 一侧非 JSON（内容类型漂移）
            (
                Some(false),
                Some("body changed (JSON parse mismatch)".to_string()),
            )
        }
        (None, None) => {
            // 双侧均非 JSON：原文比较（关 200→200 HTML 换 JSON 盲区）
            if expected_body == actual_body {
                (Some(true), None)
            } else {
                (Some(false), Some("body changed (non-JSON)".to_string()))
            }
        }
    }
}

/// T4 深比较：递归比较两个 JSON 值，跳过排除键（双侧剔除、大小写敏感精确匹配），
/// 收集前 3 处差异（`path: expected → actual`，path 记法 `users[2].id`）。
/// 语义定案（PRD R5）：数组序敏感；int/float 判不等；顶层标量/标量数组/数组长度变化
/// 无键上下文 = 不可排除 = 真实差异。
fn diff_values(
    expected: &serde_json::Value,
    actual: &serde_json::Value,
    path: &str,
    ignore: &[String],
    diffs: &mut Vec<String>,
) -> bool {
    match (expected, actual) {
        (serde_json::Value::Object(exp), serde_json::Value::Object(act)) => {
            let mut equal = true;
            for (key, exp_val) in exp {
                if ignore.iter().any(|k| k == key) {
                    continue;
                }
                let child = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                match act.get(key) {
                    None => {
                        let v = mask_by_key(&child, &short_value(exp_val));
                        push_diff(diffs, &mut equal, &child, &v, "<missing>");
                    }
                    Some(act_val) => {
                        if !diff_values(exp_val, act_val, &child, ignore, diffs) {
                            equal = false;
                        }
                    }
                }
                if diffs.len() >= 3 {
                    return false;
                }
            }
            for key in act.keys() {
                if ignore.iter().any(|k| k == key) {
                    continue;
                }
                if !exp.contains_key(key) {
                    let child = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    let v = mask_by_key(&child, &short_value(&act[key]));
                    push_diff(diffs, &mut equal, &child, "<missing>", &v);
                    if diffs.len() >= 3 {
                        return false;
                    }
                }
            }
            equal
        }
        (serde_json::Value::Array(exp), serde_json::Value::Array(act)) => {
            if exp.len() != act.len() {
                push_diff(
                    diffs,
                    &mut false,
                    &format!("{path}(len)"),
                    &exp.len().to_string(),
                    &act.len().to_string(),
                );
                return false;
            }
            let mut equal = true;
            for (i, (exp_val, act_val)) in exp.iter().zip(act.iter()).enumerate() {
                let child = format!("{path}[{i}]");
                if !diff_values(exp_val, act_val, &child, ignore, diffs) {
                    equal = false;
                }
                if diffs.len() >= 3 {
                    return false;
                }
            }
            equal
        }
        _ => {
            // 标量（或双侧类型不同）：直接相等比较（序敏感/大小写敏感/int≠float 均为 serde_json 原生语义）
            if expected == actual {
                true
            } else {
                let label = if path.is_empty() { "(root)" } else { path };
                // 敏感键上的值差异整体 [REDACTED]（对齐 redact_assertion_value 约定，值不外泄）
                let exp_disp = mask_by_key(label, &short_value(expected));
                let act_disp = mask_by_key(label, &short_value(actual));
                push_diff(diffs, &mut false, label, &exp_disp, &act_disp);
                false
            }
        }
    }
}

/// 按叶子键名掩码差异值：路径命中敏感键（token/authorization 等）→ 值整体 `[REDACTED]`。
/// 复用 `assertion_targets_sensitive_key`（分词匹配，`orders[0].access_token` 命中）。
fn mask_by_key(path: &str, value: &str) -> String {
    if crate::security::redact::assertion_targets_sensitive_key(path) {
        "[REDACTED]".to_string()
    } else {
        value.to_string()
    }
}

/// 记录一处差异并置不等旗标
fn push_diff(
    diffs: &mut Vec<String>,
    equal_flag: &mut bool,
    path: &str,
    expected: &str,
    actual: &str,
) {
    diffs.push(format!("{path}: {expected} → {actual}"));
    *equal_flag = false;
}

/// 标量差异的单侧展示：先按值形态脱敏再截断到 40 字符。
/// 截断必须发生在 `mask_inline_secrets` 之后，否则超长 JWT 被切碎后正则失配，前两段会漏进摘要。
fn short_value(v: &serde_json::Value) -> String {
    let masked = crate::security::redact::RedactionPolicy::builtin()
        .mask_free_text_and_secrets(&v.to_string());
    crate::utils::text::truncate_chars(&masked, 40, "…")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn diff_of(exp: &str, act: &str, ignore: &[&str]) -> (Option<bool>, Option<String>) {
        let keys: Vec<String> = ignore.iter().map(|s| s.to_string()).collect();
        compare_bodies(exp, act, &keys)
    }

    #[test]
    fn test_compare_bodies_jitter_and_real_diff() {
        let (m, d) = diff_of(r#"{"v":1,"ts":"a"}"#, r#"{"v":1,"ts":"b"}"#, &["ts"]);
        assert_eq!(m, Some(true));
        assert_eq!(d, None);
        let (m, d) = diff_of(r#"{"quota":100}"#, r#"{"quota":200}"#, &[]);
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(diff.contains("quota"), "diff names the path: {diff}");
        assert!(
            diff.contains("100") && diff.contains("200"),
            "diff shows both: {diff}"
        );
        let (m, d) = diff_of(r#"{"user":{"id":7}}"#, r#"{"user":{"id":8}}"#, &[]);
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(diff.contains("user.id"), "nested path notation: {diff}");
        let (m, d) = diff_of(r#"{"orders":[{"id":1}]}"#, r#"{"orders":[{"id":9}]}"#, &[]);
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(
            diff.contains("orders[0].id"),
            "array index notation: {diff}"
        );
    }

    #[test]
    fn test_compare_bodies_keyless_forms() {
        let (m, _) = diff_of(r#""abc""#, r#""xyz""#, &["abc", "xyz"]);
        assert_eq!(m, Some(false), "top-level scalar has no key context");
        let (m, _) = diff_of("[1,2,3]", "[1,2,4]", &["4"]);
        assert_eq!(m, Some(false), "scalar arrays are order/value sensitive");
        let (m, d) = diff_of(r#"{"l":[1]}"#, r#"{"l":[1,2]}"#, &[]);
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(diff.contains("len"), "length change reported: {diff}");
    }

    #[test]
    fn test_compare_bodies_order_and_number_semantics() {
        let (m, _) = diff_of(r#"{"a":[1,2]}"#, r#"{"a":[2,1]}"#, &[]);
        assert_eq!(m, Some(false), "array order sensitive by design");
        let (m, _) = diff_of(r#"{"v":1}"#, r#"{"v":1.0}"#, &[]);
        assert_eq!(m, Some(false), "int vs float unequal by design");
    }

    #[test]
    fn test_compare_bodies_three_cap_and_truncation() {
        let exp = r#"{"a":1,"b":2,"c":3,"d":4}"#;
        let act = r#"{"a":9,"b":9,"c":9,"d":9}"#;
        let (m, d) = diff_of(exp, act, &[]);
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(diff.contains("a: 1"), "first diff present: {diff}");
        assert!(diff.contains("c: 3"), "third diff present: {diff}");
        assert!(
            !diff.contains("d: 4"),
            "fourth diff capped by 3-limit: {diff}"
        );
        let key = "K".repeat(180);
        let long_exp = format!(r#"{{"{key}":1,"{key}2":2,"{key}3":3}}"#);
        let long_act = format!(r#"{{"{key}":9,"{key}2":9,"{key}3":9}}"#);
        let (m, d) = diff_of(&long_exp, &long_act, &[]);
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(
            diff.contains("...[truncated]"),
            "512B truncation must fire: len={} {diff}",
            diff.len()
        );
    }

    #[test]
    fn test_default_ignore_fields_all_guarded() {
        for key in DEFAULT_IGNORE_FIELDS {
            let exp = format!(r#"{{"{}":"a"}}"#, key);
            let act = format!(r#"{{"{}":"b"}}"#, key);
            let (m, d) = diff_of(&exp, &act, &DEFAULT_IGNORE_FIELDS);
            assert_eq!(
                m,
                Some(true),
                "default key {key:?} must be excluded (jitter tolerated)"
            );
            assert!(d.is_none(), "excluded key {key:?} leaves no diff");
        }
    }

    #[test]
    fn test_compare_bodies_skip_and_non_json() {
        let (m, d) = diff_of("Old snapshot: body not recorded", "anything", &[]);
        assert_eq!((m, d), (None, None));
        let (m, d) = diff_of("", "anything", &[]);
        assert_eq!((m, d), (None, None));
        let big = "x".repeat(BODY_COMPARE_MAX_BYTES + 1);
        let (m, d) = diff_of(&big, "small", &[]);
        assert_eq!((m, d), (None, None));
        let (m, d) = diff_of(r#"{"a":1}"#, "plain text", &[]);
        assert_eq!(m, Some(false));
        assert!(d.unwrap().contains("JSON parse mismatch"));
        let (m, _) = diff_of("hello", "hello", &[]);
        assert_eq!(m, Some(true));
        let (m, d) = diff_of("<html>old</html>", "<html>new</html>", &[]);
        assert_eq!(m, Some(false));
        assert!(d.unwrap().contains("body changed (non-JSON)"));
    }

    /// 非敏感键下的厂商 token / JWT 必须按值形态打码。反假：删掉 short_value
    /// 里的 mask_free_text_and_secrets，或把它挪到 40 字符截断之后，本测试变红。
    #[test]
    fn test_compare_bodies_masks_inline_secrets_on_nonsensitive_keys() {
        let (m, d) = diff_of(
            r#"{"note":"ok sk_live_abcdefghijklmnop"}"#,
            r#"{"note":"changed sk_live_ZZZZZZZZZZZZZZZZ"}"#,
            &[],
        );
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(
            !diff.contains("sk_live_abcdefghijklmnop")
                && !diff.contains("sk_live_ZZZZZZZZZZZZZZZZ"),
            "vendor token must not leak: {diff}"
        );
        assert!(
            diff.contains("sk_live_[REDACTED]"),
            "prefix kept for forensics: {diff}"
        );

        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJVadQssw5c";
        let (m, d) = diff_of(
            &format!(r#"{{"detail":"{jwt}"}}"#),
            r#"{"detail":"other"}"#,
            &[],
        );
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(
            !diff.contains("eyJhbGci") && !diff.contains("SflKxw"),
            "JWT segments must not leak after pre-truncation mask: {diff}"
        );
        assert!(diff.contains("[REDACTED]"), "JWT replaced: {diff}");
    }

    #[test]
    fn test_compare_bodies_diff_redacted_and_capped() {
        let (m, d) = diff_of(
            r#"{"token":"super-secret-val","k":"aaa"}"#,
            r#"{"token":"leaked-other","k":"bbb"}"#,
            &[],
        );
        assert_eq!(m, Some(false));
        let diff = d.unwrap();
        assert!(
            !diff.contains("super-secret-val") && !diff.contains("leaked-other"),
            "diff values must be redacted: {diff}"
        );
        assert!(
            diff.len() <= 512 + "...[truncated]".len(),
            "capped at 512B: {}",
            diff.len()
        );
    }
}
