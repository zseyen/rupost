use crate::assertion::types::{AssertError, AssertExpr, AssertValue, CompareOp, ValuePath};

/// 支持的比较运算符。按长度降序排列，使同一位置命中时最长者优先（`>=` 胜 `>`）。
/// 注：`!contains` / `not contains` 需大小写无关与多空白容忍，在 [`find_operator_span`] 中前置匹配。
const OPERATORS: [&str; 8] = ["contains", "matches", ">=", "<=", "==", "!=", ">", "<"];

fn has_word_boundary(rest: &str, prev: Option<char>, op_len: usize) -> bool {
    let before_ok = prev.is_none_or(|p| p.is_whitespace());
    let after_ok = rest[op_len..]
        .chars()
        .next()
        .is_none_or(|n| n.is_whitespace());
    before_ok && after_ok
}

fn starts_with_ascii_ignore_case(s: &str, ascii_prefix: &str) -> bool {
    s.as_bytes()
        .get(..ascii_prefix.len())
        .is_some_and(|b| b.eq_ignore_ascii_case(ascii_prefix.as_bytes()))
}

fn match_not_contains(rest: &str, prev: Option<char>) -> Option<usize> {
    if !prev.is_none_or(|p| p.is_whitespace()) {
        return None;
    }
    if starts_with_ascii_ignore_case(rest, "!contains")
        && rest["!contains".len()..]
            .chars()
            .next()
            .is_none_or(|n| n.is_whitespace())
    {
        return Some("!contains".len());
    }
    if starts_with_ascii_ignore_case(rest, "not") {
        let after_not = &rest["not".len()..];
        let ws_len = after_not
            .char_indices()
            .find(|&(_, ch)| !ch.is_whitespace())
            .map(|(idx, _)| idx)
            .unwrap_or(after_not.len());
        if ws_len > 0 {
            let after_ws = &after_not[ws_len..];
            if starts_with_ascii_ignore_case(after_ws, "contains")
                && after_ws["contains".len()..]
                    .chars()
                    .next()
                    .is_none_or(|n| n.is_whitespace())
            {
                return Some("not".len() + ws_len + "contains".len());
            }
        }
    }
    None
}

/// 在断言/匹配表达式中定位**最左侧**的运算符，返回 `(起始字节, 结束字节, 规范运算符名)`。
///
/// 规则：
/// - 从左到右逐字符扫描，引号（`"` / `'`）内的内容整体跳过——否则
///   `body contains "<html>"` 会先命中引号内的 `<`，`contains "a==b"` 会命中 `==`；
/// - 同一位置多个运算符可命中时取最长（`a >= b` 不会被切成 `a > "= b"`）；
/// - `contains` / `matches` / `!contains` / `not contains` 必须独立成词，避免路径名被误切；
/// - `!contains` 与 `not contains` 大小写无关且容忍 `not` 与 `contains` 间任意空白，
///   同时返回真实字节跨度 `[start..end]`，防止多空白切错右值。
pub fn find_operator_span(input: &str) -> Option<(usize, usize, &'static str)> {
    let mut quote: Option<char> = None;
    let mut prev: Option<char> = None;

    for (i, c) in input.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            prev = Some(c);
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            prev = Some(c);
            continue;
        }

        let rest = &input[i..];
        if let Some(end_offset) = match_not_contains(rest, prev) {
            return Some((i, i + end_offset, "!contains"));
        }
        for op in OPERATORS {
            if !rest.starts_with(op) {
                continue;
            }
            if (op == "contains" || op == "matches") && !has_word_boundary(rest, prev, op.len()) {
                continue;
            }
            if matches!(op, "==" | "!=" | ">=" | "<=" | ">" | "<")
                && rest[op.len()..].starts_with('=')
            {
                return None;
            }
            return Some((i, i + op.len(), op));
        }
        prev = Some(c);
    }
    None
}

/// 在断言/匹配表达式中定位**最左侧**的运算符，返回 (字节位置, 运算符)。
pub fn find_operator(input: &str) -> Option<(usize, &'static str)> {
    find_operator_span(input).map(|(pos, _end, op)| (pos, op))
}

/// 解析断言表达式
///
/// 支持的格式：
/// - `status == 200`
/// - `headers.content-type contains "json"`
/// - `body.user.id > 0`
/// - `response.time < 1000`
/// - `body.token exists`
/// - `body.token not exists` / `body.token !exists`（C-F1-2：在→红，缺失→绿）
pub fn parse_assertion(input: &str) -> Result<AssertExpr, AssertError> {
    let input = input.trim();

    // C-F1-2（F2）：反向存在性——`not exists` / `!exists`。判定顺序必须在
    // 裸 `exists` 之前（两者都以 "exists" 结尾）；在→红、缺失→绿。
    if let Some(rest) = input.strip_suffix("not exists") {
        let path = parse_value_path(rest.trim())?;
        return Ok(AssertExpr::NotExists { path });
    }
    if let Some(rest) = input.strip_suffix("!exists") {
        let path = parse_value_path(rest.trim())?;
        return Ok(AssertExpr::NotExists { path });
    }

    // 检查是否是 exists 断言
    if let Some(path_str) = input.strip_suffix("exists") {
        let path = parse_value_path(path_str.trim())?;
        return Ok(AssertExpr::Exists { path });
    }

    // 查找最左侧运算符（引号感知）
    let (op_pos, op_end, op_str) = find_operator_span(input).ok_or_else(|| {
        AssertError::InvalidSyntax(format!("No valid operator found in assertion: {}", input))
    })?;

    let op = CompareOp::parse(op_str)
        .ok_or_else(|| AssertError::InvalidOperator(format!("Invalid operator: {}", op_str)))?;

    // 分割左值和右值
    let left_str = input[..op_pos].trim();
    let right_str = input[op_end..].trim();

    if left_str.is_empty() {
        return Err(AssertError::InvalidSyntax(
            "Left side of assertion is empty".to_string(),
        ));
    }

    if right_str.is_empty() {
        return Err(AssertError::InvalidSyntax(
            "Right side of assertion is empty".to_string(),
        ));
    }

    let left = parse_value_path(left_str)?;
    let right = parse_assert_value(right_str)?;

    Ok(AssertExpr::Compare { left, op, right })
}

/// 解析值路径
fn parse_value_path(input: &str) -> Result<ValuePath, AssertError> {
    let input = input.trim();

    if input == "status" {
        return Ok(ValuePath::Status);
    }

    if input == "response.time" {
        return Ok(ValuePath::ResponseTime);
    }

    if input == "stream.event" {
        return Ok(ValuePath::StreamEvent);
    }

    if input == "stream.id" {
        return Ok(ValuePath::StreamId);
    }

    if input == "stream.llm.content" {
        return Ok(ValuePath::StreamLlmContent);
    }

    if input == "timing.dns" {
        return Ok(ValuePath::TimingDns);
    }

    if input == "timing.tcp" {
        return Ok(ValuePath::TimingTcp);
    }

    if input == "timing.tls" {
        return Ok(ValuePath::TimingTls);
    }

    if input == "timing.ttfb" {
        return Ok(ValuePath::TimingTtfb);
    }

    if input == "cert.days_remaining" {
        return Ok(ValuePath::CertDays);
    }

    if input == "cert.issuer" {
        return Ok(ValuePath::CertIssuer);
    }

    if input == "cert.subject" {
        return Ok(ValuePath::CertSubject);
    }

    if let Some(rest) = input.strip_prefix("headers.") {
        return Ok(ValuePath::Header(rest.to_string()));
    }

    if let Some(rest) = input.strip_prefix("body.") {
        let segments = crate::utils::jsonpath::parse_jsonpath_to_segments(rest);
        if segments.is_empty() {
            return Err(AssertError::InvalidSyntax(
                "Body path cannot be empty".to_string(),
            ));
        }
        return Ok(ValuePath::Body(segments));
    }

    if let Some(rest) = input.strip_prefix("stream.body.") {
        let segments: Vec<String> = rest.split('.').map(|s| s.to_string()).collect();
        if segments.is_empty() {
            return Err(AssertError::InvalidSyntax(
                "Stream body path cannot be empty".to_string(),
            ));
        }
        return Ok(ValuePath::StreamBody(segments));
    }

    Err(AssertError::InvalidSyntax(format!(
        "Invalid value path: {}. Must start with 'status', 'headers.', 'body.', 'response.time', 'timing.', 'cert.', or 'stream.'",
        input
    )))
}

/// 解析断言值（右值）
pub fn parse_assert_value(input: &str) -> Result<AssertValue, AssertError> {
    let input = input.trim();

    // Null
    if input == "null" {
        return Ok(AssertValue::Null);
    }

    // 统一空值语义（未包裹引号）
    let none_variants = ["None", "undefined", "nil", "NULL"];
    if none_variants.contains(&input) {
        return Ok(AssertValue::None);
    }

    // 布尔值
    if input == "true" {
        return Ok(AssertValue::Bool(true));
    }
    if input == "false" {
        return Ok(AssertValue::Bool(false));
    }

    // 字符串（带引号）
    // len() >= 2 守卫：单字符 "\"" 同时满足 starts_with/ends_with，
    // 直接切片会 panic（byte range starts at 1 but ends at 0）
    if ((input.starts_with('"') && input.ends_with('"'))
        || (input.starts_with('\'') && input.ends_with('\'')))
        && input.len() >= 2
    {
        let s = &input[1..input.len() - 1];
        return Ok(AssertValue::String(s.to_string()));
    }

    // 数字
    if let Ok(n) = input.parse::<f64>() {
        return Ok(AssertValue::Number(n));
    }

    // 未带引号的字符串（用于 contains 等）
    Ok(AssertValue::String(input.to_string()))
}

/// C-F1-1（KI-15/F1）：`matches` 断言静态模式的解析期校验——非法正则/空模式/
/// 超长模式属配置错误（suite 解析即报错 → exit 2），不等运行期才红。
///
/// 契约：
/// - 仅校验 `matches` 断言的右值模式；其余断言返回 `Ok`（语法错误由求值期
///   `parse_assertion` 以断言失败呈现，职责不在此）；
/// - 含 `{{var}}` 模板占位返回 `Ok`——解析期是未展开文本，展开后非法由求值期
///   捕获（AssertError::InvalidValue → 断言红）；
/// - 与求值期共用同一切分（[`find_operator`] + [`parse_assert_value`]），同一
///   表达式不会「解析期过关、求值期另案」。
pub fn validate_matches_pattern(assertion: &str) -> Result<(), AssertError> {
    let Some((_op_pos, op_end, op_str)) = find_operator_span(assertion) else {
        return Ok(());
    };
    if op_str != "matches" {
        return Ok(());
    }
    let right = assertion[op_end..].trim();
    let pattern = match parse_assert_value(right) {
        Ok(AssertValue::String(p)) => p,
        // 数字/字面右值不是正则模式（求值期按类型不匹配报错）；切分失败同理由跳过
        _ => return Ok(()),
    };
    if pattern.contains("{{") {
        return Ok(());
    }
    if pattern.is_empty() {
        return Err(AssertError::InvalidValue(format!(
            "Assertion uses empty regex pattern (would match everything): {assertion}"
        )));
    }
    if pattern.len() > crate::assertion::types::MAX_MATCHES_PATTERN_LEN {
        return Err(AssertError::InvalidValue(format!(
            "Regex pattern too long: {} bytes > {} limit in: {assertion}",
            pattern.len(),
            crate::assertion::types::MAX_MATCHES_PATTERN_LEN
        )));
    }
    if let Err(e) = regex::Regex::new(&pattern) {
        return Err(AssertError::InvalidValue(format!(
            "Invalid regex in assertion: {assertion} ({e})"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lone_quote_value_does_not_panic() {
        // 回归：期望值为单个引号字符时（如 `@assert body.path contains "<"`），
        // 此前在 parse_assert_value 的引号剥离切片处 panic（range 1..0）。
        // 注意：运算符被引号内字符误切属 2.1 范畴，此处只锁定"不 panic"。
        let expr = parse_assertion(r#"body.path contains "<""#).unwrap();
        assert!(matches!(expr, AssertExpr::Compare { .. }));

        let expr2 = parse_assertion(r#"body.x == "'""#).unwrap();
        assert!(matches!(expr2, AssertExpr::Compare { .. }));

        // 直接守卫验证：单字符引号按未包裹字符串处理
        let v = parse_assert_value("\"").unwrap();
        assert_eq!(v, AssertValue::String("\"".to_string()));
    }

    #[test]
    fn test_find_operator_leftmost_and_quote_aware() {
        // 引号内的运算符字符不参与匹配（原实测误切用例）
        assert_eq!(
            find_operator(r#"body.path contains "<""#),
            Some((10, "contains"))
        );
        assert_eq!(
            find_operator(r#"body.path contains "a==b""#),
            Some((10, "contains"))
        );
        assert_eq!(
            find_operator(r#"body.html contains "<b>x</b>""#),
            Some((10, "contains"))
        );
        // 同位置平局取最长：>= 不会被切成 > 和 "= 10"
        assert_eq!(find_operator("body.a >= 10"), Some((7, ">=")));
        assert_eq!(find_operator("body.a <= 10"), Some((7, "<=")));
        // contains 必须独立成词：路径名里的 contains 不算运算符
        assert_eq!(
            find_operator("body.contains_flag == true"),
            Some((19, "=="))
        );
        // 单引号 JSONPath 键内的内容跳过
        assert_eq!(
            find_operator(r#"body['first name'] == "x""#),
            Some((19, "=="))
        );
        // 无运算符
        assert_eq!(find_operator("this is not valid"), None);
        // 非 ASCII 内容不 panic 且正确定位
        assert_eq!(find_operator(r#"body.msg == "中文""#), Some((9, "==")));
    }

    #[test]
    fn test_parse_assertion_with_operator_chars_in_quoted_value() {
        // 端到端：引号值含运算符字符时，解析出的表达式必须与用户所写一致
        let expr = parse_assertion(r#"body.path contains "a==b""#).unwrap();
        match expr {
            AssertExpr::Compare { op, right, .. } => {
                assert_eq!(op, CompareOp::Contains);
                assert_eq!(right, AssertValue::String("a==b".to_string()));
            }
            _ => panic!("Expected Compare"),
        }

        let expr = parse_assertion(r#"body.html contains "<b>x</b>""#).unwrap();
        match expr {
            AssertExpr::Compare { op, right, .. } => {
                assert_eq!(op, CompareOp::Contains);
                assert_eq!(right, AssertValue::String("<b>x</b>".to_string()));
            }
            _ => panic!("Expected Compare"),
        }

        let expr = parse_assertion(r#"body.path contains "<""#).unwrap();
        match expr {
            AssertExpr::Compare { op, right, .. } => {
                assert_eq!(op, CompareOp::Contains);
                assert_eq!(right, AssertValue::String("<".to_string()));
            }
            _ => panic!("Expected Compare"),
        }

        let expr = parse_assertion("body.a >= 10").unwrap();
        match expr {
            AssertExpr::Compare { op, right, .. } => {
                assert_eq!(op, CompareOp::GreaterOrEqual);
                assert_eq!(right, AssertValue::Number(10.0));
            }
            _ => panic!("Expected Compare"),
        }
    }

    #[test]
    fn test_parse_status_assertion() {
        let expr = parse_assertion("status == 200").unwrap();
        match expr {
            AssertExpr::Compare { left, op, right } => {
                assert_eq!(left, ValuePath::Status);
                assert_eq!(op, CompareOp::Equal);
                assert_eq!(right, AssertValue::Number(200.0));
            }
            _ => panic!("Expected Compare assertion"),
        }
    }

    #[test]
    fn test_parse_header_assertion() {
        let expr = parse_assertion("headers.content-type contains \"json\"").unwrap();
        match expr {
            AssertExpr::Compare { left, op, right } => {
                assert_eq!(left, ValuePath::Header("content-type".to_string()));
                assert_eq!(op, CompareOp::Contains);
                assert_eq!(right, AssertValue::String("json".to_string()));
            }
            _ => panic!("Expected Compare assertion"),
        }
    }

    #[test]
    fn test_parse_body_assertion() {
        let expr = parse_assertion("body.user.id > 0").unwrap();
        match expr {
            AssertExpr::Compare { left, op, right } => {
                assert_eq!(
                    left,
                    ValuePath::Body(vec!["user".to_string(), "id".to_string()])
                );
                assert_eq!(op, CompareOp::Greater);
                assert_eq!(right, AssertValue::Number(0.0));
            }
            _ => panic!("Expected Compare assertion"),
        }
    }

    #[test]
    fn test_parse_response_time_assertion() {
        let expr = parse_assertion("response.time < 1000").unwrap();
        match expr {
            AssertExpr::Compare { left, op, right } => {
                assert_eq!(left, ValuePath::ResponseTime);
                assert_eq!(op, CompareOp::Less);
                assert_eq!(right, AssertValue::Number(1000.0));
            }
            _ => panic!("Expected Compare assertion"),
        }
    }

    #[test]
    fn test_parse_exists_assertion() {
        let expr = parse_assertion("body.token exists").unwrap();
        match expr {
            AssertExpr::Exists { path } => {
                assert_eq!(path, ValuePath::Body(vec!["token".to_string()]));
            }
            _ => panic!("Expected Exists assertion"),
        }
    }

    /// C-F1-2（F2）：`not exists` / `!exists` 两种拼写等价、非流左值路径、
    /// 裸 exists 不受影响。（反假守护：删任一 strip_suffix 臂 → 对应用例红；
    /// 调换判定顺序 → not exists 被 `exists` 臂吃成坏路径红。）
    #[test]
    fn test_parse_not_exists_assertion() {
        // 全拼
        let expr = parse_assertion("body.missing_field not exists").unwrap();
        match expr {
            AssertExpr::NotExists { path } => {
                assert_eq!(path, ValuePath::Body(vec!["missing_field".to_string()]));
            }
            _ => panic!("Expected NotExists assertion"),
        }
        // 短写（W-F1 fixture 同款）
        let expr = parse_assertion("body.missing_field !exists").unwrap();
        assert!(matches!(expr, AssertExpr::NotExists { .. }));
        // 非流左值：headers / status 同样可用
        let expr = parse_assertion("headers.x-legacy not exists").unwrap();
        assert!(matches!(expr, AssertExpr::NotExists { .. }));
        // 裸 exists 不受影响
        let expr = parse_assertion("body.token exists").unwrap();
        assert!(matches!(expr, AssertExpr::Exists { .. }));
    }

    /// NEG-1（C2-CS-1）：`!contains` / `not contains` 两种拼写等价、大小写不敏感、
    /// 多空白容忍、引号感知与词边界锁定（`body.not contains`、`body.not_flag contains`
    /// 与 `body.x !contains_flag` 不得误切）。
    #[test]
    fn test_parse_not_contains_assertion_table() {
        let valid_cases = [
            r#"body.msg !contains "err""#,
            r#"body.msg not contains "err""#,
            r#"body.msg NOT CONTAINS "err""#,
            r#"body.msg Not   Contains "err""#,
            "body.msg not\tcontains \"err\"",
            r#"body.msg !CONTAINS "err""#,
        ];
        for raw in valid_cases {
            let expr = parse_assertion(raw).unwrap_or_else(|e| panic!("failed on {raw}: {e}"));
            match expr {
                AssertExpr::Compare { left, op, right } => {
                    assert_eq!(left, ValuePath::Body(vec!["msg".to_string()]), "{raw}");
                    assert_eq!(op, CompareOp::NotContains, "{raw}");
                    assert_eq!(right, AssertValue::String("err".to_string()), "{raw}");
                }
                other => panic!("expected Compare for {raw}, got {other:?}"),
            }
        }

        // 引号内含运算符字符不被撕裂
        let expr = parse_assertion(r#"body.msg !contains "a==b""#).unwrap();
        assert!(matches!(
            expr,
            AssertExpr::Compare {
                op: CompareOp::NotContains,
                right: AssertValue::String(ref s),
                ..
            } if s == "a==b"
        ));

        let expr = parse_assertion(r#"body.msg not   contains "a==b""#).unwrap();
        assert!(matches!(
            expr,
            AssertExpr::Compare {
                op: CompareOp::NotContains,
                right: AssertValue::String(ref s),
                ..
            } if s == "a==b"
        ));

        // 词边界：路径中的 `not` / `not_flag` 不被误切为 `not contains`
        let expr = parse_assertion(r#"body.not contains "err""#).unwrap();
        assert!(matches!(
            expr,
            AssertExpr::Compare {
                left: ValuePath::Body(ref segs),
                op: CompareOp::Contains,
                ..
            } if segs == &["not"]
        ));
        let expr = parse_assertion(r#"body.not_flag contains "err""#).unwrap();
        assert!(matches!(
            expr,
            AssertExpr::Compare {
                left: ValuePath::Body(ref segs),
                op: CompareOp::Contains,
                ..
            } if segs == &["not_flag"]
        ));
        assert_eq!(
            find_operator(r#"body.x !contains_flag == "1""#),
            Some((22, "=="))
        );

        // 缺左值/右值/空格拆开 `! contains` 均不解析为 NotContains
        assert!(parse_assertion(r#"!contains "err""#).is_err());
        assert!(parse_assertion("body.msg !contains").is_err());
        assert!(parse_assertion("body.msg not contains").is_err());
        assert!(parse_assertion(r#"status ! contains "err""#).is_err());
        assert!(!matches!(
            parse_assertion(r#"body.msg ! contains "err""#),
            Ok(AssertExpr::Compare {
                op: CompareOp::NotContains,
                ..
            })
        ));
    }

    /// C-F1-1（KI-15/F1）：`matches` 解析端到端 + 词边界（反假守护：把
    /// `OPERATORS` 里的 "matches" 删掉 → find_operator 返回 None 或误切，
    /// 两个解析用例确定性变红；删词边界条件 → `body.matches_flag` 用例变红）。
    #[test]
    fn test_parse_matches_assertion() {
        // 引号模式（正规格式，quickstart 示例同款）
        let expr = parse_assertion(r#"body.name matches "^user-[0-9]+$""#).unwrap();
        match expr {
            AssertExpr::Compare { left, op, right } => {
                assert_eq!(left, ValuePath::Body(vec!["name".to_string()]));
                assert_eq!(op, CompareOp::Matches);
                assert_eq!(right, AssertValue::String("^user-[0-9]+$".to_string()));
            }
            _ => panic!("Expected Compare assertion"),
        }

        // 引号模式内嵌运算符字符不被撕裂（引号感知）
        let expr = parse_assertion(r#"body.name matches "a==b|c""#).unwrap();
        match expr {
            AssertExpr::Compare { op, right, .. } => {
                assert_eq!(op, CompareOp::Matches);
                assert_eq!(right, AssertValue::String("a==b|c".to_string()));
            }
            _ => panic!("Expected Compare assertion"),
        }

        // 非 ASCII 值不 panic
        let expr = parse_assertion(r#"body.msg matches "^中文""#).unwrap();
        assert!(matches!(expr, AssertExpr::Compare { .. }));
    }

    /// `matches` 必须独立成词：路径名里的 matches 不算运算符
    #[test]
    fn test_matches_operator_word_boundary() {
        // 路径名含 matches → 真运算符是 ==（"body.matches_flag " 长 18 字节）
        assert_eq!(find_operator("body.matches_flag == true"), Some((18, "==")));
        // 真运算符命中（"body.name " 长 10 字节）
        assert_eq!(
            find_operator(r#"body.name matches "x""#),
            Some((10, "matches"))
        );
    }

    /// C-F1-1 静态校验决策表：非法正则 Err / 合法 Ok / 空模式 Err / 超长 Err /
    /// {{var}} 占位跳过 / 非本运算符职责跳过。（反假守护：删 Regex::new 校验
    /// 分支 → 非法正则臂变红；删空模式臂 → 空模式臂变红。）
    #[test]
    fn test_validate_matches_pattern_table() {
        // 非法正则 → Err（W-F1 bad_regex 契约：解析期 exit 2）
        assert!(validate_matches_pattern(r#"body.name matches "^user-[unclosed""#).is_err());
        // 合法正则 → Ok
        assert!(validate_matches_pattern(r#"body.name matches "^user-[0-9]+$""#).is_ok());
        // 空模式 → Err（防永远绿假守护）
        assert!(validate_matches_pattern(r#"body.name matches """#).is_err());
        // 超长 → Err
        let long = format!(r#"body.name matches "{}""#, "a".repeat(513));
        assert!(validate_matches_pattern(&long).is_err());
        // {{var}} 模板占位 → Ok（运行期展开，展开后非法由求值期捕获）
        assert!(validate_matches_pattern(r#"body.name matches "{{pattern}}""#).is_ok());
        // 非 matches 断言 → Ok（职责外）
        assert!(validate_matches_pattern("status == 200").is_ok());
        // 未带引号的合法模式 → Ok
        assert!(validate_matches_pattern(r"body.name matches ^user-[0-9]+$").is_ok());
    }

    #[test]
    fn test_parse_operators() {
        assert!(parse_assertion("status == 200").is_ok());
        assert!(parse_assertion("status != 404").is_ok());
        assert!(parse_assertion("status > 199").is_ok());
        assert!(parse_assertion("status < 300").is_ok());
        assert!(parse_assertion("status >= 200").is_ok());
        assert!(parse_assertion("status <= 299").is_ok());
    }

    #[test]
    fn test_parse_values() {
        // Numbers
        let expr = parse_assertion("body.count == 42").unwrap();
        match expr {
            AssertExpr::Compare { right, .. } => {
                assert_eq!(right, AssertValue::Number(42.0));
            }
            _ => panic!(),
        }

        // Strings with quotes
        let expr = parse_assertion("body.name == \"test\"").unwrap();
        match expr {
            AssertExpr::Compare { right, .. } => {
                assert_eq!(right, AssertValue::String("test".to_string()));
            }
            _ => panic!(),
        }

        // Boolean
        let expr = parse_assertion("body.active == true").unwrap();
        match expr {
            AssertExpr::Compare { right, .. } => {
                assert_eq!(right, AssertValue::Bool(true));
            }
            _ => panic!(),
        }

        // Null
        let expr = parse_assertion("body.data == null").unwrap();
        match expr {
            AssertExpr::Compare { right, .. } => {
                assert_eq!(right, AssertValue::Null);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn test_parse_invalid_syntax() {
        assert!(parse_assertion("invalid").is_err());
        assert!(parse_assertion("status").is_err());
        assert!(parse_assertion("== 200").is_err());
        assert!(parse_assertion("status ==").is_err());
    }

    #[test]
    fn test_parse_nested_body_path() {
        let expr = parse_assertion("body.user.profile.email == \"test@example.com\"").unwrap();
        match expr {
            AssertExpr::Compare { left, .. } => {
                assert_eq!(
                    left,
                    ValuePath::Body(vec![
                        "user".to_string(),
                        "profile".to_string(),
                        "email".to_string()
                    ])
                );
            }
            _ => panic!(),
        }
    }

    #[test]
    fn test_parse_stream_assertions() {
        let expr = parse_assertion("stream.event == \"chat\"").unwrap();
        match expr {
            AssertExpr::Compare { left, op, right } => {
                assert_eq!(left, ValuePath::StreamEvent);
                assert_eq!(op, CompareOp::Equal);
                assert_eq!(right, AssertValue::String("chat".to_string()));
            }
            _ => panic!(),
        }

        let expr = parse_assertion("stream.id exists").unwrap();
        match expr {
            AssertExpr::Exists { path } => {
                assert_eq!(path, ValuePath::StreamId);
            }
            _ => panic!(),
        }

        let expr = parse_assertion("stream.body.choices.0.delta.content == \"Hello\"").unwrap();
        match expr {
            AssertExpr::Compare { left, op, right } => {
                assert_eq!(
                    left,
                    ValuePath::StreamBody(vec![
                        "choices".to_string(),
                        "0".to_string(),
                        "delta".to_string(),
                        "content".to_string()
                    ])
                );
                assert_eq!(op, CompareOp::Equal);
                assert_eq!(right, AssertValue::String("Hello".to_string()));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn test_reject_triple_equals_and_chained_eq_operators() {
        for bad in [
            "status === 200",
            "status !== 404",
            "body.a >== 1",
            "body.a <== 1",
            "body.msg === \"ok\"",
        ] {
            assert!(
                find_operator_span(bad).is_none(),
                "find_operator_span should reject chained '=' operator in: {bad}"
            );
            assert!(
                parse_assertion(bad).is_err(),
                "parse_assertion should reject invalid operator in: {bad}"
            );
        }

        // 引号内的 === 不应误伤
        assert!(parse_assertion(r#"body.msg == "a===b""#).is_ok());
        assert!(parse_assertion(r#"body.msg contains "===""#).is_ok());
    }
}
