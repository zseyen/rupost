//! HTTP 头值提取单一事实来源（G26：多值 Header RFC 7230 合并与保真）。

use reqwest::header::HeaderMap;

/// 按插入顺序收集指定头名（大小写无关）的全部值，统一做 UTF-8 lossy 解码。
pub fn collect_header_values(headers: &HeaderMap, name: &str) -> Vec<String> {
    headers
        .get_all(name)
        .iter()
        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
        .collect()
}

/// 按 RFC 7230 §3.2.2 将同名多值头按原序用 `", "` 合并为单串；缺失返回 `None`。
pub fn extract_header_joined(headers: &HeaderMap, name: &str) -> Option<String> {
    let values = collect_header_values(headers, name);
    if values.is_empty() {
        None
    } else {
        Some(values.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderName, HeaderValue};

    #[test]
    fn test_extract_header_joined_and_collect_table() {
        struct Case {
            name: &'static str,
            pairs: Vec<(&'static str, &'static [u8])>,
            query: &'static str,
            expected_joined: Option<&'static str>,
            expected_values: Vec<&'static str>,
        }

        let cases = [
            Case {
                name: "single value",
                pairs: vec![("content-type", b"application/json")],
                query: "Content-Type",
                expected_joined: Some("application/json"),
                expected_values: vec!["application/json"],
            },
            Case {
                name: "duplicate Access-Control-Allow-Origin",
                pairs: vec![
                    ("access-control-allow-origin", b"https://a.com"),
                    ("access-control-allow-origin", b"https://b.com"),
                ],
                query: "Access-Control-Allow-Origin",
                expected_joined: Some("https://a.com, https://b.com"),
                expected_values: vec!["https://a.com", "https://b.com"],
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
                query: "Set-Cookie",
                expected_joined: Some(
                    "sid=abc; Expires=Wed, 21 Oct 2026 07:28:00 GMT; Path=/, theme=dark; Expires=Thu, 22 Oct 2026 07:28:00 GMT; HttpOnly",
                ),
                expected_values: vec![
                    "sid=abc; Expires=Wed, 21 Oct 2026 07:28:00 GMT; Path=/",
                    "theme=dark; Expires=Thu, 22 Oct 2026 07:28:00 GMT; HttpOnly",
                ],
            },
            Case {
                name: "missing header returns None",
                pairs: vec![("x-present", b"1")],
                query: "x-missing",
                expected_joined: None,
                expected_values: vec![],
            },
            Case {
                name: "non-ASCII UTF-8 header",
                pairs: vec![("x-note", "中文备注".as_bytes())],
                query: "X-Note",
                expected_joined: Some("中文备注"),
                expected_values: vec!["中文备注"],
            },
        ];

        for case in cases {
            let mut headers = HeaderMap::new();
            for (k, v) in case.pairs {
                let name = HeaderName::from_bytes(k.as_bytes()).unwrap();
                let val = HeaderValue::from_bytes(v).unwrap();
                headers.append(name, val);
            }

            assert_eq!(
                extract_header_joined(&headers, case.query).as_deref(),
                case.expected_joined,
                "joined mismatch for case: {}",
                case.name
            );
            let expected_vec: Vec<String> = case
                .expected_values
                .into_iter()
                .map(str::to_string)
                .collect();
            assert_eq!(
                collect_header_values(&headers, case.query),
                expected_vec,
                "values mismatch for case: {}",
                case.name
            );
        }
    }

    #[test]
    fn test_extract_header_joined_lossy_non_utf8_bytes() {
        let mut headers = HeaderMap::new();
        headers.append(
            HeaderName::from_static("x-raw"),
            HeaderValue::from_bytes(&[b'a', 0xff, b'b']).unwrap(),
        );
        let got = extract_header_joined(&headers, "x-raw").unwrap();
        assert_eq!(got, "a\u{FFFD}b");
    }
}
