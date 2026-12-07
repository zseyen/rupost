//! Headers 臂内容构造（经 HTTP 缓存管线，rebuild 分发调用）。

use crate::http::{Response, collect_header_values};
use crate::tui::state::AppState;
use ratatui::{
    style::{Modifier, Style},
    text::{Line, Span},
};

/// Headers Tab 的原始行构造（请求头 + 响应头）
pub(crate) fn build_headers_lines(state: &AppState, resp: &Response) -> Vec<Line<'static>> {
    let t = state.palette();
    let mut raw_lines = Vec::new();
    raw_lines.push(Line::from(Span::styled(
        "--- Request Headers ---",
        Style::default().fg(t.info).add_modifier(Modifier::BOLD),
    )));
    if let Some(ref req) = state.current_request {
        for (k, v) in &req.headers {
            raw_lines.push(Line::from(format!("  {}: {}", k, v)));
        }
    } else {
        raw_lines.push(Line::from("  (No request headers)"));
    }
    raw_lines.push(Line::from(""));
    raw_lines.push(Line::from(Span::styled(
        "--- Response Headers ---",
        Style::default().fg(t.ok).add_modifier(Modifier::BOLD),
    )));
    let mut resp_keys: Vec<String> = resp
        .headers
        .keys()
        .map(|k| k.as_str().to_string())
        .collect();
    resp_keys.sort();
    for k in resp_keys {
        for val_str in collect_header_values(&resp.headers, &k) {
            raw_lines.push(Line::from(format!("  {}: {}", k, val_str)));
        }
    }
    raw_lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::types::Status;
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
    use std::time::Duration;

    #[test]
    fn test_build_headers_lines_renders_all_multi_value_response_headers() {
        let state = AppState::new();
        let mut headers = HeaderMap::new();
        headers.append(
            HeaderName::from_static("access-control-allow-origin"),
            HeaderValue::from_static("https://a.com"),
        );
        headers.append(
            HeaderName::from_static("access-control-allow-origin"),
            HeaderValue::from_static("https://b.com"),
        );
        headers.append(
            HeaderName::from_static("set-cookie"),
            HeaderValue::from_static("sid=abc; Path=/"),
        );
        headers.append(
            HeaderName::from_static("set-cookie"),
            HeaderValue::from_static("theme=dark; HttpOnly"),
        );
        headers.append(
            HeaderName::from_static("x-note"),
            HeaderValue::from_bytes("中文备注".as_bytes()).unwrap(),
        );

        let resp = Response {
            status: Status::new(200).unwrap(),
            headers,
            body: String::new(),
            duration: Duration::from_millis(5),
            ttfb: Duration::from_millis(0),
            transfer: Duration::from_millis(0),
            diagnose_report: None,
        };

        let rendered: Vec<String> = build_headers_lines(&state, &resp)
            .into_iter()
            .map(|l| l.to_string())
            .collect();

        assert!(
            rendered.contains(&"  access-control-allow-origin: https://a.com".to_string()),
            "missing first ACAO in {rendered:?}"
        );
        assert!(
            rendered.contains(&"  access-control-allow-origin: https://b.com".to_string()),
            "missing second ACAO in {rendered:?}"
        );
        assert!(
            rendered.contains(&"  set-cookie: sid=abc; Path=/".to_string()),
            "missing first Set-Cookie in {rendered:?}"
        );
        assert!(
            rendered.contains(&"  set-cookie: theme=dark; HttpOnly".to_string()),
            "missing second Set-Cookie in {rendered:?}"
        );
        assert!(
            rendered.contains(&"  x-note: 中文备注".to_string()),
            "missing non-ASCII header in {rendered:?}"
        );
    }
}
