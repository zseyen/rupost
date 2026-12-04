//! wedge P0 保真门禁（T1）：同名多值 Header 贯穿录制→落盘→回读全程不折叠。
//!
//! 场景：服务端返回两条 Set-Cookie（session_id + csrf_token）——旧实现经
//! HashMap/insert 序列化与 insert 反序列化双向折叠只剩末值，污染 history show /
//! generate / ai triage 消费面与快照重放比对。

use rupost::history::model::HistoryEntry;
use rupost::parser::{FileMetadata, ParsedFile, ParsedRequest, RequestMetadata};
use rupost::runner::TestExecutor;
use rupost::variable::VariableContext;
use std::fs;
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// 真实链路 e2e：双 Set-Cookie 响应 → TestExecutor 录制 → history.jsonl 落盘
/// → HistoryEntry 回读，两条值全部存活。
#[tokio::test]
async fn test_dual_set_cookie_survives_record_and_read_chain() {
    let mock_server = MockServer::start().await;
    // wiremock append_header：同名多值响应头（真实登录端点的常见形态）
    Mock::given(method("POST"))
        .and(path("/login"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"ok": true}))
                .append_header("Set-Cookie", "session_id=abc123; HttpOnly")
                .append_header("Set-Cookie", "csrf_token=xyz789; Secure"),
        )
        .mount(&mock_server)
        .await;

    let temp_dir = TempDir::new().unwrap();
    let history_dir_path = temp_dir.path().to_str().unwrap();
    unsafe {
        std::env::set_var("RUPOST_HISTORY_DIR", history_dir_path);
    }

    let url = format!("{}/login", mock_server.uri());
    let parsed_request = ParsedRequest {
        url: url.clone(),
        method: Some("POST".to_string()),
        headers: vec![("Content-Type".to_string(), "application/json".to_string())],
        body: Some(r#"{"user":"u"}"#.to_string()),
        metadata: RequestMetadata::default(),
        line_number: 1,
        base_path: None,
        redacted_var_hints: Vec::new(),
    };
    let parsed_file = ParsedFile {
        requests: vec![parsed_request],
        source_path: None,
        dependencies: Vec::new(),
        metadata: FileMetadata::default(),
    };
    let mut context = VariableContext::new();

    let executor = TestExecutor::new();
    let results = executor
        .execute_all(parsed_file, &mut context)
        .await
        .unwrap();
    assert_eq!(results.len(), 1);
    assert!(results[0].success, "request must succeed");

    // 1) 落盘载荷（新格式 = 保序 pairs）两条都在
    let history_file = temp_dir.path().join("history.jsonl");
    let content = fs::read_to_string(&history_file).unwrap();
    assert!(
        content.contains("session_id=abc123") && content.contains("csrf_token=xyz789"),
        "history.jsonl must carry both set-cookie values"
    );

    // 2) 回读（反序列化 append 语义）同名多值不折叠
    let line = content
        .lines()
        .last()
        .expect("history file must have one record");
    let entry: HistoryEntry = serde_json::from_str(line).expect("history record must parse");
    let cookies: Vec<String> = entry
        .response
        .headers
        .get_all("set-cookie")
        .iter()
        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
        .collect();
    assert_eq!(
        cookies.len(),
        2,
        "both cookies must survive read: {cookies:?}"
    );
    assert!(cookies[0].starts_with("session_id="));
    assert!(cookies[1].starts_with("csrf_token="));
}
