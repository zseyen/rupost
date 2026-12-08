#![allow(clippy::collapsible_if)]
use crate::Result;
use crate::error::RupostError;
use crate::http::extract_header_joined;
use reqwest::header::HeaderMap;
use serde_json::Value;
use std::collections::HashMap;

/// 变量捕获来源
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CaptureSource {
    /// 从响应 Body 提取（使用 JSONPath）
    /// 示例: body.token, body.user.id
    Body(String),

    /// 从响应 Header 提取
    /// 示例: header.X-Token, header.Content-Type
    Header(String),

    /// 从响应 Set-Cookie 头提取指定 Cookie 值
    /// 示例: cookie.XSRF-TOKEN, cookie.session_id
    Cookie(String),

    /// 使用正则表达式提取
    Regex(String),
}

/// 变量捕获配置
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VariableCapture {
    /// 变量名称
    pub name: String,

    /// 捕获来源
    pub source: CaptureSource,
}

impl VariableCapture {
    /// 从 Body 提取变量
    pub fn from_body(name: impl Into<String>, path: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            source: CaptureSource::Body(path.into()),
        }
    }

    /// 从 Header 提取变量
    pub fn from_header(name: impl Into<String>, header_name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            source: CaptureSource::Header(header_name.into()),
        }
    }

    /// 从响应 Set-Cookie 提取指定 Cookie 变量
    pub fn from_cookie(name: impl Into<String>, cookie_name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            source: CaptureSource::Cookie(cookie_name.into()),
        }
    }
}

impl From<&crate::parser::ParsedVariableCapture> for VariableCapture {
    fn from(parsed: &crate::parser::ParsedVariableCapture) -> Self {
        Self::parse(&parsed.name, &parsed.source)
    }
}

impl From<crate::parser::ParsedVariableCapture> for VariableCapture {
    fn from(parsed: crate::parser::ParsedVariableCapture) -> Self {
        Self::from(&parsed)
    }
}

impl VariableCapture {
    /// 解析捕获源字符串
    ///
    /// 语法:
    /// - `body.token` → CaptureSource::Body("token")
    /// - `body.user.id` → CaptureSource::Body("user.id")
    /// - `header.X-Token` → CaptureSource::Header("X-Token")
    /// - `cookie.XSRF-TOKEN` → CaptureSource::Cookie("XSRF-TOKEN")
    pub fn parse(var_name: &str, source_str: &str) -> Self {
        let source = if let Some(path) = source_str.strip_prefix("body.") {
            CaptureSource::Body(path.to_string())
        } else if let Some(header_name) = source_str.strip_prefix("header.") {
            CaptureSource::Header(header_name.to_string())
        } else if let Some(cookie_name) = source_str.strip_prefix("cookie.") {
            CaptureSource::Cookie(cookie_name.to_string())
        } else if let Some(regex_pattern) = source_str.strip_prefix("regex ") {
            let mut pattern = regex_pattern.trim();
            if pattern.starts_with('"') && pattern.ends_with('"') && pattern.len() >= 2 {
                pattern = &pattern[1..pattern.len() - 1];
            }
            CaptureSource::Regex(pattern.to_string())
        } else {
            // 默认从 body 提取（向后兼容）
            CaptureSource::Body(source_str.to_string())
        };

        Self {
            name: var_name.to_string(),
            source,
        }
    }

    /// 提取常规响应的变量，如果存在捕获配置，则将其存入 `VariableContext`。
    /// 返回失败项的警告信息：单条捕获失败只影响自身，不影响其余捕获。
    pub fn capture_normal(
        captures: &[VariableCapture],
        body: &str,
        headers: &HeaderMap,
        context: &mut crate::variable::VariableContext,
    ) -> Vec<String> {
        if captures.is_empty() {
            return Vec::new();
        }
        let outcome = capture_from_response(body, headers, captures);
        for (key, value) in &outcome.captured {
            tracing::debug!("Captured variable: {} = '{}'", key, value);
        }
        context.extend(outcome.captured);
        outcome.failures
    }

    /// 提取 SSE 单帧事件实时捕获，并在 `VariableContext` 中生效；返回失败项警告
    pub fn capture_sse_frame(
        captures: &[VariableCapture],
        virtual_body: &str,
        virtual_headers: &HeaderMap,
        context: &mut crate::variable::VariableContext,
    ) -> Vec<String> {
        let mut stream_captures = Vec::new();
        for cap in captures {
            if let CaptureSource::Body(ref path) = cap.source {
                if let Some(rest) = path.strip_prefix("stream.body.") {
                    let mut new_cap = cap.clone();
                    new_cap.source = CaptureSource::Body(rest.to_string());
                    stream_captures.push(new_cap);
                } else if path == "stream.event" {
                    let mut new_cap = cap.clone();
                    new_cap.source = CaptureSource::Header("x-sse-event".to_string());
                    stream_captures.push(new_cap);
                } else if path == "stream.id" {
                    let mut new_cap = cap.clone();
                    new_cap.source = CaptureSource::Header("x-sse-id".to_string());
                    stream_captures.push(new_cap);
                }
            } else if let CaptureSource::Header(ref name) = cap.source {
                if name == "stream.event" {
                    let mut new_cap = cap.clone();
                    new_cap.source = CaptureSource::Header("x-sse-event".to_string());
                    stream_captures.push(new_cap);
                } else if name == "stream.id" {
                    let mut new_cap = cap.clone();
                    new_cap.source = CaptureSource::Header("x-sse-id".to_string());
                    stream_captures.push(new_cap);
                }
            }
        }

        if !stream_captures.is_empty() {
            let outcome = capture_from_response(virtual_body, virtual_headers, &stream_captures);
            context.extend(outcome.captured);
            outcome.failures
        } else {
            Vec::new()
        }
    }

    /// 提取流结束后针对完整 LLM 内容的捕获 (针对 `stream.llm.content`)；返回失败项警告
    pub fn capture_sse_llm_content(
        captures: &[VariableCapture],
        final_body: &str,
        final_headers: &HeaderMap,
        context: &mut crate::variable::VariableContext,
    ) -> Vec<String> {
        let mut final_captures = Vec::new();
        for cap in captures {
            if matches!(&cap.source, CaptureSource::Body(path) if path == "stream.llm.content") {
                let mut new_cap = cap.clone();
                new_cap.source = CaptureSource::Header("x-sse-llm-content".to_string());
                final_captures.push(new_cap);
            }
        }
        if !final_captures.is_empty() {
            let outcome = capture_from_response(final_body, final_headers, &final_captures);
            context.extend(outcome.captured);
            outcome.failures
        } else {
            Vec::new()
        }
    }
}

/// 逐条捕获的结果：成功提取的变量与失败项的警告信息。
/// 单条失败不再让整批捕获失效（此前循环内 `?` 导致 all-or-nothing 且错误被吞）。
pub struct CaptureOutcome {
    pub captured: HashMap<String, String>,
    pub failures: Vec<String>,
}

/// 从响应中逐条提取变量
pub fn capture_from_response(
    response_body: &str,
    response_headers: &HeaderMap,
    captures: &[VariableCapture],
) -> CaptureOutcome {
    let mut outcome = CaptureOutcome {
        captured: HashMap::new(),
        failures: Vec::new(),
    };

    if captures.is_empty() {
        return outcome;
    }

    // 只有当需要从 Body 提取时才解析 JSON
    let body_value: Option<Value> = if captures
        .iter()
        .any(|c| matches!(c.source, CaptureSource::Body(_)))
    {
        serde_json::from_str(response_body).ok()
    } else {
        None
    };

    for capture in captures {
        let value = match &capture.source {
            CaptureSource::Body(path) => {
                let Some(json) = &body_value else {
                    outcome.failures.push(format!(
                        "@capture {}: response body is not valid JSON",
                        capture.name
                    ));
                    continue;
                };
                match extract_from_json_path(json, path) {
                    Ok(v) => v,
                    Err(e) => {
                        outcome
                            .failures
                            .push(format!("@capture {}: {}", capture.name, e));
                        continue;
                    }
                }
            }
            CaptureSource::Header(name) => {
                let Some(raw_val) = extract_header_joined(response_headers, name) else {
                    outcome.failures.push(format!(
                        "@capture {}: header '{}' not found",
                        capture.name, name
                    ));
                    continue;
                };
                if name == "x-sse-llm-content" {
                    url::form_urlencoded::parse(raw_val.as_bytes())
                        .map(|(key, _)| key)
                        .collect::<String>()
                } else {
                    raw_val
                }
            }
            CaptureSource::Cookie(cookie_name) => {
                let Some(val) = extract_set_cookie_value(response_headers, cookie_name) else {
                    outcome.failures.push(format!(
                        "@capture {}: cookie '{}' not found in Set-Cookie headers",
                        capture.name, cookie_name
                    ));
                    continue;
                };
                val
            }
            CaptureSource::Regex(pattern) => {
                let Ok(re) = regex::Regex::new(pattern) else {
                    outcome.failures.push(format!(
                        "@capture {}: invalid regex pattern '{}'",
                        capture.name, pattern
                    ));
                    continue;
                };

                if let Some(caps) = re.captures(response_body) {
                    // 如果有捕获组，提取第一个捕获组 (索引1)
                    // 否则提取整个匹配的内容 (索引0)
                    match caps.get(1).or_else(|| caps.get(0)) {
                        Some(matched) => matched.as_str().to_string(),
                        None => {
                            outcome.failures.push(format!(
                                "@capture {}: regex '{}' matched but captured nothing",
                                capture.name, pattern
                            ));
                            continue;
                        }
                    }
                } else {
                    outcome.failures.push(format!(
                        "@capture {}: regex '{}' matched nothing in response body",
                        capture.name, pattern
                    ));
                    continue;
                }
            }
        };

        outcome.captured.insert(capture.name.clone(), value);
    }

    outcome
}

/// 从所有 `Set-Cookie` 响应头中提取指定 Cookie 名的值（忽略属性段，同名后者覆盖）。
fn extract_set_cookie_value(headers: &HeaderMap, cookie_name: &str) -> Option<String> {
    let mut found = None;
    for value in headers.get_all(reqwest::header::SET_COOKIE) {
        let raw = String::from_utf8_lossy(value.as_bytes());
        let pair = raw.split(';').next().unwrap_or("");
        if let Some((name, val)) = pair.split_once('=')
            && name.trim().eq_ignore_ascii_case(cookie_name)
        {
            found = Some(val.trim().to_string());
        }
    }
    found
}

/// 简单的 JSON Path 提取 (支持 . 和 [] 符号)
fn extract_from_json_path(json: &Value, path: &str) -> Result<String> {
    // 允许 items[0] 语法，转换为 items.0
    let normalized_path = path.replace('[', ".").replace(']', "");
    let parts: Vec<&str> = normalized_path
        .split('.')
        .filter(|s| !s.is_empty())
        .collect();

    let mut current = json;

    for part in parts {
        match current {
            Value::Object(map) => {
                if let Some(val) = map.get(part) {
                    current = val;
                } else {
                    return Err(RupostError::Other(format!(
                        "Key '{}' not found in path '{}'",
                        part, path
                    )));
                }
            }
            Value::Array(arr) => {
                if let Ok(idx) = part.parse::<usize>() {
                    if let Some(val) = arr.get(idx) {
                        current = val;
                    } else {
                        return Err(RupostError::Other(format!(
                            "Index '{}' out of bounds in path '{}'",
                            idx, path
                        )));
                    }
                } else {
                    return Err(RupostError::Other(format!(
                        "Cannot use non-numeric key '{}' on an array in path '{}'",
                        part, path
                    )));
                }
            }
            _ => {
                return Err(RupostError::Other(format!(
                    "Cannot navigate path '{}' on non-object/array value",
                    path
                )));
            }
        }
    }

    match current {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        Value::Null => Ok("null".to_string()),
        _ => Ok(current.to_string()), // Object/Array 转为 JSON 字符串
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variable::VariableContext;
    use reqwest::header::{HeaderName, HeaderValue};

    #[test]
    fn test_from_body() {
        let capture = VariableCapture::from_body("token", "user.token");
        assert_eq!(capture.name, "token");
        assert_eq!(
            capture.source,
            CaptureSource::Body("user.token".to_string())
        );
    }

    #[test]
    fn test_from_header() {
        let capture = VariableCapture::from_header("trace_id", "X-Trace-Id");
        assert_eq!(capture.name, "trace_id");
        assert_eq!(
            capture.source,
            CaptureSource::Header("X-Trace-Id".to_string())
        );
    }

    #[test]
    fn test_parse_body() {
        let capture = VariableCapture::parse("token", "body.token");
        assert_eq!(capture.source, CaptureSource::Body("token".to_string()));

        let capture = VariableCapture::parse("user_id", "body.user.id");
        assert_eq!(capture.source, CaptureSource::Body("user.id".to_string()));
    }

    #[test]
    fn test_parse_header() {
        let capture = VariableCapture::parse("trace_id", "header.X-Trace-Id");
        assert_eq!(
            capture.source,
            CaptureSource::Header("X-Trace-Id".to_string())
        );
    }

    #[test]
    fn test_parse_default_to_body() {
        let capture = VariableCapture::parse("token", "token");
        assert_eq!(capture.source, CaptureSource::Body("token".to_string()));
    }

    #[test]
    fn test_capture_from_json_body() {
        let body = r#"{"user": {"id": 123, "name": "test"}, "token": "abc-123"}"#;
        let headers = HeaderMap::new();
        let captures = vec![
            VariableCapture::from_body("user_id", "user.id"),
            VariableCapture::from_body("token", "token"),
        ];

        let vars = capture_from_response(body, &headers, &captures).captured;
        assert_eq!(vars.get("user_id").unwrap(), "123");
        assert_eq!(vars.get("token").unwrap(), "abc-123");
    }

    #[test]
    fn test_capture_from_header() {
        let body = "{}";
        let mut headers = HeaderMap::new();
        headers.insert("X-Token", "header-token-123".parse().unwrap());

        let captures = vec![VariableCapture::from_header("auth_token", "X-Token")];

        let vars = capture_from_response(body, &headers, &captures).captured;
        assert_eq!(vars.get("auth_token").unwrap(), "header-token-123");
    }

    #[test]
    fn test_capture_from_set_cookie_xsrf_token() {
        let mut headers = HeaderMap::new();
        headers.append(
            reqwest::header::SET_COOKIE,
            HeaderValue::from_static("sid=sess-001; HttpOnly; Path=/"),
        );
        headers.append(
            reqwest::header::SET_COOKIE,
            HeaderValue::from_static("XSRF-TOKEN=csrf-day2-9988; Path=/; SameSite=Lax"),
        );

        let cap = VariableCapture::parse("xsrf_token", "cookie.XSRF-TOKEN");
        assert_eq!(cap.source, CaptureSource::Cookie("XSRF-TOKEN".to_string()));

        let outcome = capture_from_response("{}", &headers, &[cap]);
        assert!(outcome.failures.is_empty());
        assert_eq!(
            outcome.captured.get("xsrf_token").map(String::as_str),
            Some("csrf-day2-9988")
        );

        let missing = VariableCapture::from_cookie("nope", "MISSING-COOKIE");
        let miss_out = capture_from_response("{}", &headers, &[missing]);
        assert!(miss_out.captured.is_empty());
        assert_eq!(miss_out.failures.len(), 1);
    }

    #[test]
    fn test_capture_from_header_multi_value_and_utf8_table() {
        struct Case {
            name: &'static str,
            pairs: Vec<(&'static str, &'static [u8])>,
            header_query: &'static str,
            expected: Option<&'static str>,
        }

        let cases = [
            Case {
                name: "single value",
                pairs: vec![("x-token", b"single-1")],
                header_query: "x-token",
                expected: Some("single-1"),
            },
            Case {
                name: "duplicate Access-Control-Allow-Origin",
                pairs: vec![
                    ("access-control-allow-origin", b"https://a.com"),
                    ("access-control-allow-origin", b"https://b.com"),
                ],
                header_query: "Access-Control-Allow-Origin",
                expected: Some("https://a.com, https://b.com"),
            },
            Case {
                name: "multiple Set-Cookie containing commas inside Expires",
                pairs: vec![
                    (
                        "set-cookie",
                        b"sid=abc; Expires=Wed, 21 Oct 2026 07:28:00 GMT; Path=/",
                    ),
                    (
                        "set-cookie",
                        b"theme=dark; Expires=Thu, 22 Oct 2026 07:28:00 GMT; HttpOnly",
                    ),
                ],
                header_query: "Set-Cookie",
                expected: Some(
                    "sid=abc; Expires=Wed, 21 Oct 2026 07:28:00 GMT; Path=/, theme=dark; Expires=Thu, 22 Oct 2026 07:28:00 GMT; HttpOnly",
                ),
            },
            Case {
                name: "missing header produces failure",
                pairs: vec![("x-other", b"v")],
                header_query: "X-Missing",
                expected: None,
            },
            Case {
                name: "non-ASCII UTF-8 header",
                pairs: vec![("x-note", "中文备注".as_bytes())],
                header_query: "X-Note",
                expected: Some("中文备注"),
            },
        ];

        for case in cases {
            let mut headers = HeaderMap::new();
            for (k, v) in case.pairs {
                let name = HeaderName::from_bytes(k.as_bytes()).unwrap();
                let val = HeaderValue::from_bytes(v).unwrap();
                headers.append(name, val);
            }
            let captures = vec![VariableCapture::from_header("out", case.header_query)];
            let outcome = capture_from_response("{}", &headers, &captures);
            match case.expected {
                Some(exp) => {
                    assert!(
                        outcome.failures.is_empty(),
                        "case: {} unexpected failures: {:?}",
                        case.name,
                        outcome.failures
                    );
                    assert_eq!(
                        outcome.captured.get("out").map(String::as_str),
                        Some(exp),
                        "case: {}",
                        case.name
                    );
                }
                None => {
                    assert!(
                        !outcome.captured.contains_key("out"),
                        "case: {} should not capture missing header",
                        case.name
                    );
                    assert_eq!(
                        outcome.failures.len(),
                        1,
                        "case: {} expected 1 failure",
                        case.name
                    );
                }
            }
        }
    }

    #[test]
    fn test_capture_nested_json() {
        let body = r#"{"data": {"items": {"first": "item1"}}}"#;
        let headers = HeaderMap::new();
        let captures = vec![VariableCapture::from_body("item", "data.items.first")];

        let vars = capture_from_response(body, &headers, &captures).captured;
        assert_eq!(vars.get("item").unwrap(), "item1");
    }

    #[test]
    fn test_capture_missing_key() {
        let body = r#"{"data": {}}"#;
        let headers = HeaderMap::new();
        let captures = vec![VariableCapture::from_body("item", "data.missing")];

        let outcome = capture_from_response(body, &headers, &captures);
        assert!(outcome.captured.is_empty());
        assert_eq!(outcome.failures.len(), 1);
        assert!(outcome.failures[0].contains("item"));
    }

    #[test]
    fn test_capture_failures_are_isolated_per_item() {
        // 回归：此前循环内 `?` 使单条失败丢弃整批捕获（all-or-nothing）且错误仅
        // 进 tracing 不可见。现在失败逐条收集，成功的照常生效。
        let body = r#"{"good": "value"}"#;
        let headers = HeaderMap::new();
        let captures = vec![
            VariableCapture::from_body("bad", "missing.path"),
            VariableCapture::from_body("good", "good"),
            VariableCapture::parse("nope", "regex [0-9]+"),
        ];

        let outcome = capture_from_response(body, &headers, &captures);
        assert_eq!(outcome.captured.get("good").unwrap(), "value");
        assert!(!outcome.captured.contains_key("bad"));
        assert!(!outcome.captured.contains_key("nope"));
        assert_eq!(outcome.failures.len(), 2);
        assert!(outcome.failures.iter().any(|f| f.contains("bad")));
        assert!(outcome.failures.iter().any(|f| f.contains("nope")));
    }

    #[test]
    fn test_capture_json_array_dot_index() {
        let body = r#"{"data": {"items": [{"id": 1}, {"id": 2}]}}"#;
        let headers = HeaderMap::new();
        let captures = vec![VariableCapture::from_body("second_id", "data.items.1.id")];

        let vars = capture_from_response(body, &headers, &captures).captured;
        assert_eq!(vars.get("second_id").unwrap(), "2");
    }

    #[test]
    fn test_capture_json_array_bracket() {
        let body = r#"{"data": {"items": [{"id": 1}, {"id": 2}]}}"#;
        let headers = HeaderMap::new();
        let captures = vec![VariableCapture::from_body("first_id", "data.items[0].id")];

        let vars = capture_from_response(body, &headers, &captures).captured;
        assert_eq!(vars.get("first_id").unwrap(), "1");
    }

    #[test]
    fn test_capture_regex_from_html() {
        let body = r#"
            <html>
                <body>
                    <input type="hidden" name="csrf_token" value="abc123xyz">
                </body>
            </html>
        "#;
        let headers = HeaderMap::new();

        // 测试有捕获组
        let capture1 = VariableCapture::parse(
            "token1",
            r#"regex <input type="hidden" name="csrf_token" value="([^"]+)">"#,
        );
        // 测试无捕获组
        let capture2 = VariableCapture::parse("token2", r#"regex name="csrf_token""#);

        let vars = capture_from_response(body, &headers, &[capture1, capture2]).captured;
        assert_eq!(vars.get("token1").unwrap(), "abc123xyz");
        assert_eq!(vars.get("token2").unwrap(), r#"name="csrf_token""#);
    }

    #[test]
    fn test_capture_regex_no_match() {
        let body = "Plain text body";
        let headers = HeaderMap::new();
        let captures = vec![VariableCapture::parse("token", "regex [0-9]+")];

        let outcome = capture_from_response(body, &headers, &captures);
        assert!(outcome.captured.is_empty());
        assert_eq!(outcome.failures.len(), 1);
    }

    #[test]
    fn test_capture_normal() {
        let mut ctx = VariableContext::new();
        let body = r#"{"data": "normal"}"#;
        let headers = HeaderMap::new();
        let captures = vec![VariableCapture::from_body("my_var", "data")];

        VariableCapture::capture_normal(&captures, body, &headers, &mut ctx);
        assert_eq!(ctx.get("my_var").unwrap(), "normal");
    }

    #[test]
    fn test_capture_sse_frame() {
        let mut ctx = VariableContext::new();
        let virtual_body = r#"{"data": "stream-delta"}"#;
        let mut virtual_headers = HeaderMap::new();
        virtual_headers.insert("x-sse-event", "message".parse().unwrap());
        virtual_headers.insert("x-sse-id", "123".parse().unwrap());

        let captures = vec![
            VariableCapture::from_body("event_name", "stream.event"),
            VariableCapture::from_body("id", "stream.id"),
            VariableCapture::from_body("delta", "stream.body.data"),
        ];

        VariableCapture::capture_sse_frame(&captures, virtual_body, &virtual_headers, &mut ctx);
        assert_eq!(ctx.get("event_name").unwrap(), "message");
        assert_eq!(ctx.get("id").unwrap(), "123");
        assert_eq!(ctx.get("delta").unwrap(), "stream-delta");
    }

    #[test]
    fn test_capture_sse_llm_content() {
        let mut ctx = VariableContext::new();
        let final_body = "accumulated body";
        let mut final_headers = HeaderMap::new();
        let encoded = url::form_urlencoded::byte_serialize(b"full content").collect::<String>();
        final_headers.insert("x-sse-llm-content", encoded.parse().unwrap());

        let captures = vec![VariableCapture::from_body("reply", "stream.llm.content")];

        VariableCapture::capture_sse_llm_content(&captures, final_body, &final_headers, &mut ctx);
        assert_eq!(ctx.get("reply").unwrap(), "full content");
    }
}
