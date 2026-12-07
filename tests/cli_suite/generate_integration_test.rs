use chrono::Utc;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use rupost::generator::http::HttpGenerator;
use rupost::history::model::{HistoryEntry, RequestSnapshot, ResponseMeta};
use rupost::parser::HttpFileParser;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Duration;
use tempfile::tempdir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn create_test_entry(
    id: &str,
    method_str: &str,
    url: &str,
    headers: Vec<(&str, &str)>,
    body: Option<&str>,
    timeout: Option<Duration>,
    status: u16,
) -> HistoryEntry {
    let mut header_map = HeaderMap::new();
    for (k, v) in headers {
        if let (Ok(key), Ok(val)) = (k.parse::<HeaderName>(), v.parse::<HeaderValue>()) {
            header_map.insert(key, val);
        }
    }

    HistoryEntry {
        id: id.to_string(),
        timestamp: Utc::now(),
        duration_ms: 120,
        request: RequestSnapshot {
            timeout,
            method: method_str.to_string(),
            url: url.to_string(),
            headers: header_map,
            body: body.map(str::to_string),
            redacted_var_hints: Vec::new(),
        },
        source: None,
        response: ResponseMeta {
            status,
            headers: HeaderMap::new(),
            body: Some("{\"ok\":true}".to_string()),
        },
    }
}

fn rupost_bin() -> &'static str {
    env!("CARGO_BIN_EXE_rupost")
}

fn run_rupost_cmd(history_dir: &Path, working_dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(rupost_bin())
        .current_dir(working_dir)
        .env("RUPOST_HISTORY_DIR", history_dir)
        .args(args)
        .output()
        .expect("Failed to execute rupost binary")
}

#[test]
fn test_generate_formats_single_entry_roundtrip_parsable() {
    let entry = create_test_entry(
        "abc12345extra",
        "POST",
        "http://api.example.com/users",
        vec![
            ("Content-Type", "application/json"),
            ("User-Agent", "rupost/1.0.0"),
            ("Authorization", "Bearer my_secret_token"),
        ],
        Some("{\"name\":\"alice\",\"roles\":[\"a\",\"b\"]}"),
        Some(Duration::from_millis(500)),
        201,
    );

    let generated = HttpGenerator::generate(&[entry]).expect("generate failed");

    // 1. 验证生成的文本内容（语义化命名：method + path）
    assert!(generated.contains("### POST /users"));
    assert!(generated.contains("# @name post_users"));
    assert!(generated.contains("# @timeout 500ms"));
    assert!(generated.contains("POST http://api.example.com/users"));
    assert!(
        generated
            .to_lowercase()
            .contains("content-type: application/json")
    );
    // 敏感凭据模板化为变量引用，原始 token 严禁出现
    let lowered = generated.to_lowercase();
    assert!(
        lowered.contains("authorization: bearer {{authorization}}"),
        "Authorization should be templated, got: {generated}"
    );
    assert!(!generated.contains("my_secret_token"));
    assert!(generated.contains("# @assert status == 201"));

    // 2. 验证 User-Agent 等自计算 Header 已被剥离
    assert!(!generated.to_lowercase().contains("user-agent:"));

    // 3. 验证 JSON 格式被美化格式化
    assert!(generated.contains("\"name\": \"alice\""));
    assert!(generated.contains("[\n    \"a\",\n    \"b\"\n  ]"));

    // 4. 往返解析验证：生成出的 .http 文本必须能被标准 HttpFileParser 准确无误解析
    let parsed_file =
        HttpFileParser::parse_content(&generated).expect("parse generated http failed");
    assert_eq!(parsed_file.requests.len(), 1);

    let req = &parsed_file.requests[0];
    assert_eq!(req.method_or_default(), "POST");
    assert_eq!(req.url, "http://api.example.com/users");
    assert_eq!(req.metadata.timeout, Some(Duration::from_millis(500)));

    let has_status_assert = req
        .metadata
        .assertions
        .iter()
        .any(|a| a.to_string().contains("status == 201"));
    assert!(has_status_assert, "Missing status == 201 assertion");
}

#[test]
fn test_generate_templates_sensitive_credentials() {
    let entry = create_test_entry(
        "redact00001",
        "GET",
        "https://api.example.com/users?api_key=secret999&page=2",
        vec![
            ("Content-Type", "application/json"),
            ("X-Api-Key", "sk-1234567890"),
            ("Cookie", "session_id=abc123xyz"),
        ],
        None,
        None,
        200,
    );

    let generated = HttpGenerator::generate(&[entry]).expect("generate failed");

    // Header 凭据模板化为变量引用，原始值严禁出现
    let lowered = generated.to_lowercase();
    assert!(lowered.contains("x-api-key: {{x_api_key}}"));
    assert!(lowered.contains("cookie: {{cookie}}"));
    assert!(!generated.contains("sk-1234567890"));
    assert!(!generated.contains("session_id=abc123xyz"));

    // URL Query 中的敏感键值模板化，普通参数保留
    assert!(!generated.contains("secret999"));
    assert!(lowered.contains("api_key={{api_key}}"));
    assert!(generated.contains("page=2"));

    // 非敏感 Header 原样保留
    assert!(
        lowered.contains("content-type: application/json"),
        "non-sensitive header must survive templating"
    );

    // 顶部注释列出全部引用变量，指引用户配置渠道
    assert!(generated.contains("# Credentials are templated"));
    assert!(generated.contains("# Variables: api_key, cookie, x_api_key"));

    // 生成文本仍可被解析器往返
    let parsed_file =
        HttpFileParser::parse_content(&generated).expect("parse templated http failed");
    assert_eq!(parsed_file.requests.len(), 1);
}

#[test]
fn test_generate_semantic_names_with_collision_suffix() {
    let entries = vec![
        create_test_entry(
            "id11111111",
            "POST",
            "https://api.example.com/users",
            vec![],
            None,
            None,
            201,
        ),
        create_test_entry(
            "id22222222",
            "POST",
            "https://api.example.com/users",
            vec![],
            None,
            None,
            201,
        ),
    ];

    let generated = HttpGenerator::generate(&entries).expect("generate failed");

    // 同路径同名请求：标题相同，@name 追加序号去重
    assert_eq!(generated.matches("### POST /users").count(), 2);
    assert!(generated.contains("# @name post_users\n"));
    assert!(generated.contains("# @name post_users_2\n"));

    // 命名不携带 query（避免敏感参数混入名称）
    let query_entry = create_test_entry(
        "id33333333",
        "GET",
        "https://api.example.com/users?api_key=secret999",
        vec![],
        None,
        None,
        200,
    );
    let generated = HttpGenerator::generate(&[query_entry]).expect("generate failed");
    assert!(generated.contains("### GET /users\n"));
    assert!(!generated.contains("users_api_key"));

    // 往返解析
    let parsed_file =
        HttpFileParser::parse_content(&generated).expect("parse semantic names failed");
    assert_eq!(parsed_file.requests.len(), 1);
}

#[test]
fn test_generate_templatize_host_flag() {
    let entry = create_test_entry(
        "host000001",
        "GET",
        "http://127.0.0.1:8081/users?page=2",
        vec![],
        None,
        None,
        200,
    );

    // 默认行为不变：绝对 URL 原样
    let plain =
        HttpGenerator::generate(std::slice::from_ref(&entry)).expect("generate plain failed");
    assert!(plain.contains("GET http://127.0.0.1:8081/users?page=2"));

    // --templatize-host：origin → {{base_url}}，path/query 保留，变量清单登记
    let (templated, vars) =
        HttpGenerator::generate_with_variables(&[entry], true).expect("generate templated failed");
    assert!(templated.contains("GET {{base_url}}/users?page=2"));
    assert!(vars.contains(&"base_url".to_string()));
    assert!(templated.contains("# Variables: base_url"));

    // 模板化产物仍可被解析器往返
    let parsed_file =
        HttpFileParser::parse_content(&templated).expect("parse templated http failed");
    assert_eq!(parsed_file.requests.len(), 1);
    assert_eq!(parsed_file.requests[0].method_or_default(), "GET");
}

#[test]
fn test_generate_multiple_entries_join_separator() {
    let entries = vec![
        create_test_entry(
            "id111111",
            "GET",
            "https://api.example.com/a",
            vec![],
            None,
            None,
            200,
        ),
        create_test_entry(
            "id222222",
            "POST",
            "https://api.example.com/b",
            vec![("Content-Type", "text/plain")],
            Some("hello"),
            None,
            201,
        ),
        create_test_entry(
            "id333333",
            "DELETE",
            "https://api.example.com/c",
            vec![],
            None,
            None,
            204,
        ),
    ];

    let generated = HttpGenerator::generate(&entries).expect("generate multiple entries failed");

    // 验证由三个请求块组成，且能被整体无歧义切分解析
    let parsed_file =
        HttpFileParser::parse_content(&generated).expect("parse multiple entries failed");
    assert_eq!(parsed_file.requests.len(), 3);
    assert_eq!(parsed_file.requests[0].method_or_default(), "GET");
    assert_eq!(parsed_file.requests[1].method_or_default(), "POST");
    assert_eq!(parsed_file.requests[2].method_or_default(), "DELETE");
}

#[tokio::test]
async fn test_generate_cli_from_history_end_to_end() {
    let mock_server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/orders"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .mount(&mock_server)
        .await;

    let dir = tempdir().unwrap();
    let history_dir = dir.path().join("history_dir");
    fs::create_dir_all(&history_dir).unwrap();

    let initial_http = dir.path().join("case.http");
    fs::write(&initial_http, format!("GET {}/orders\n", mock_server.uri())).unwrap();

    // 步骤 1: 真实执行请求，触发历史记录写入
    let out_test1 = run_rupost_cmd(&history_dir, dir.path(), &["t", "case.http"]);
    assert!(
        out_test1.status.success(),
        "Step 1 rupost t failed: {:?}",
        String::from_utf8_lossy(&out_test1.stderr)
    );

    // 步骤 2: 从历史中生成新的测试文件
    let out_gen = run_rupost_cmd(&history_dir, dir.path(), &["g", "out.http", "--last", "1"]);
    let stdout_gen = String::from_utf8_lossy(&out_gen.stdout);
    assert!(
        out_gen.status.success(),
        "Step 2 rupost g failed: {:?}",
        String::from_utf8_lossy(&out_gen.stderr)
    );
    assert!(stdout_gen.contains("Generated test file: out.http (1 requests)"));

    let out_http_path = dir.path().join("out.http");
    assert!(out_http_path.exists());
    let out_content = fs::read_to_string(&out_http_path).unwrap();
    assert!(out_content.contains("/orders"));
    assert!(out_content.contains("# @assert status == 200"));

    // 步骤 3: 真实执行生成出的测试文件，验证闭环成立
    let out_test2 = run_rupost_cmd(&history_dir, dir.path(), &["t", "out.http"]);
    assert!(
        out_test2.status.success(),
        "Step 3 rupost t generated out.http failed: {:?}",
        String::from_utf8_lossy(&out_test2.stderr)
    );
}

#[tokio::test]
async fn test_generate_cli_templatize_host_end_to_end() {
    let mock_server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/items"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
        .mount(&mock_server)
        .await;

    let dir = tempdir().unwrap();
    let history_dir = dir.path().join("history_dir");
    fs::create_dir_all(&history_dir).unwrap();

    let initial_http = dir.path().join("case.http");
    fs::write(&initial_http, format!("GET {}/items\n", mock_server.uri())).unwrap();

    // 步骤 1: 真实执行请求，触发历史记录写入
    let out_test1 = run_rupost_cmd(&history_dir, dir.path(), &["t", "case.http"]);
    assert!(
        out_test1.status.success(),
        "Step 1 rupost t failed: {:?}",
        String::from_utf8_lossy(&out_test1.stderr)
    );

    // 步骤 2: --templatize-host 生成，origin 模板化为 {{base_url}}
    let out_gen = run_rupost_cmd(
        &history_dir,
        dir.path(),
        &["g", "out.http", "--last", "1", "--templatize-host"],
    );
    assert!(
        out_gen.status.success(),
        "Step 2 rupost g failed: {:?}",
        String::from_utf8_lossy(&out_gen.stderr)
    );
    let stdout_gen = String::from_utf8_lossy(&out_gen.stdout);
    assert!(
        stdout_gen.contains("Variables referenced: base_url"),
        "CLI hint missing: {stdout_gen}"
    );

    let out_content = fs::read_to_string(dir.path().join("out.http")).unwrap();
    assert!(out_content.contains("GET {{base_url}}/items"));

    // 步骤 3: 经 --var 级联提供真值后，模板化文件可直接跑通（跨环境闭环）
    let var = format!("base_url={}", mock_server.uri());
    let out_test2 = run_rupost_cmd(&history_dir, dir.path(), &["t", "out.http", "--var", &var]);
    assert!(
        out_test2.status.success(),
        "Step 3 rupost t templated out.http failed: {:?}",
        String::from_utf8_lossy(&out_test2.stderr)
    );
}

#[test]
fn test_generate_cli_empty_history_friendly_exit() {
    let dir = tempdir().unwrap();
    let empty_history_dir = dir.path().join("empty_history");
    fs::create_dir_all(&empty_history_dir).unwrap();

    let out_http = dir.path().join("out.http");

    // 当历史为空时，rupost g 应当友好输出警告并以退出码 0 退出，绝不创建无效空文件
    let output = run_rupost_cmd(
        &empty_history_dir,
        dir.path(),
        &["g", "out.http", "--last", "3"],
    );
    assert!(output.status.success());
    assert!(
        !out_http.exists(),
        "out.http should not be created on empty history"
    );
}

/// T1：历史中的动态值（UUID/ISO8601/epoch）生成时反向模板化为 `{{$...}}`，
/// 敏感键值凭据模板化优先（token 形态 UUID 不被形状扫描覆盖）
#[test]
fn test_generate_templatizes_dynamic_shapes_skips_sensitive_keys() {
    let entries = vec![rupost::history::model::HistoryEntry {
        id: "t1".to_string(),
        timestamp: chrono::Utc::now(),
        duration_ms: 10,
        request: rupost::history::model::RequestSnapshot {
            method: "POST".to_string(),
            url: "http://api.example.com/thing?ts=1772505600&version=12".to_string(),
            headers: {
                let mut h = reqwest::header::HeaderMap::new();
                h.insert("X-Request-Id", "8f9c2d55-1a2b-4c3d-9e4f-5a6b7c8d9e0f".parse().unwrap());
                h.insert("Authorization", "Bearer sk-live-secret".parse().unwrap());
                h
            },
            body: Some(r#"{"created":"2026-11-04T00:00:00Z","user_token":"8f9c2d55-1a2b-4c3d-9e4f-5a6b7c8d9e0f","memo":"pro"}"#.to_string()),
            timeout: None,
            redacted_var_hints: Vec::new(),
        },
        source: Some("t".to_string()),
        response: rupost::history::model::ResponseMeta {
            status: 200,
            headers: reqwest::header::HeaderMap::new(),
            body: Some("{}".to_string()),
        },
    }];

    let (content, _) =
        rupost::generator::HttpGenerator::generate_with_variables(&entries, false).unwrap();

    // 命中形状 → 模板化
    assert!(
        content.contains("{{$timestamp}}"),
        "epoch secs query templated: {content}"
    );
    assert!(content.contains("{{$uuid}}"), "uuid header templated");
    assert!(
        content.contains("{{$timestamp_iso}}"),
        "iso8601 body leaf templated"
    );
    // 普通值不误伤
    assert!(content.contains("version=12"), "plain query preserved");
    assert!(
        content.contains("\"memo\": \"pro\""),
        "plain body leaf preserved"
    );
    // 敏感键凭据模板化优先（Header/Query 有管线）；body 敏感键无凭据模板化
    // 管线（既有行为=黄色警告+原样）：T1 跳过后值保留字面量
    assert!(
        content.contains("\"user_token\": \"8f9c2d55"),
        "body sensitive key value skipped by T1 (literal kept, warning path owns it)"
    );
    assert!(
        content.contains("{{authorization}}"),
        "sensitive header keeps credential templating"
    );
    // 值不再明文（Header 凭据管线）；body 敏感键 UUID 属有意保留（见上）
    assert!(!content.contains("sk-live-secret"));
    assert!(
        content.contains("x-request-id: {{$uuid}}"),
        "non-sensitive header uuid templated in place"
    );
}

/// T2 链式闭环（PRD 验收）：历史含 login→profile 链，生成文件直接 `rupost t` 跑通——
/// 上游 `@capture` + 下游 `{{token}}`（Bearer scheme 保留），数据流重建
#[tokio::test]
async fn test_generate_chain_tracing_closed_loop_reruns() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/login"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"token":"live-tok-42"})),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/profile"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let entries = vec![
        rupost::history::model::HistoryEntry {
            id: "l".into(),
            timestamp: chrono::Utc::now(),
            duration_ms: 5,
            request: rupost::history::model::RequestSnapshot {
                method: "POST".into(),
                url: format!("{}/login", server.uri()),
                headers: reqwest::header::HeaderMap::new(),
                body: Some(r#"{"u":"lee"}"#.into()),
                timeout: None,
                redacted_var_hints: Vec::new(),
            },
            source: Some("t".into()),
            response: rupost::history::model::ResponseMeta {
                status: 200,
                headers: reqwest::header::HeaderMap::new(),
                body: Some(r#"{"token":"live-tok-42"}"#.into()),
            },
        },
        rupost::history::model::HistoryEntry {
            id: "p".into(),
            timestamp: chrono::Utc::now(),
            duration_ms: 5,
            request: rupost::history::model::RequestSnapshot {
                method: "GET".into(),
                url: format!("{}/profile", server.uri()),
                headers: {
                    let mut h = reqwest::header::HeaderMap::new();
                    h.insert("Authorization", "Bearer live-tok-42".parse().unwrap());
                    h
                },
                body: None,
                timeout: None,
                redacted_var_hints: Vec::new(),
            },
            source: Some("t".into()),
            response: rupost::history::model::ResponseMeta {
                status: 200,
                headers: reqwest::header::HeaderMap::new(),
                body: Some("{}".into()),
            },
        },
    ];

    let (content, _) =
        rupost::generator::HttpGenerator::generate_with_variables(&entries, false).unwrap();
    // 数据流重建：上游 capture + 下游 Bearer {{token}}（非字面量、非 {{authorization}}）
    assert!(
        content.contains("# @capture token from body.token"),
        "capture emitted: {content}"
    );
    assert!(
        content.contains("Bearer {{token}}"),
        "downstream Bearer uses traced var: {content}"
    );
    assert!(
        !content.contains("live-tok-42"),
        "token value never literal: {content}"
    );

    // 生成文件落盘直接跑通（零 --var——数据流由 @capture 自举）
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("chain.http");
    std::fs::write(&file, &content).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rupost"))
        .args(["t", file.to_str().unwrap()])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "chain reruns green: {stdout}");
    assert!(stdout.contains("2 passed"), "both requests pass: {stdout}");
}

/// T1 验收闭环（PRD §七）：模板产物经 resolver 求值——两次求值产生不同值（重跑语义正确）
#[test]
fn test_templated_builtins_produce_fresh_values_per_run() {
    use rupost::variable::resolver::VariableResolver;
    use rupost::variable::types::VariableContext;

    let ctx = VariableContext::default();
    // $uuid：两次求值必不同（无分辨率限制）
    let (u1, u2) = (
        VariableResolver::substitute("{{$uuid}}", &ctx),
        VariableResolver::substitute("{{$uuid}}", &ctx),
    );
    assert_ne!(u1, u2, "uuid fresh per substitution");
    assert!(!u1.contains("{{"), "fully resolved: {u1}");
    // $timestamp_iso：P2-1 定案 Z 形态 + 毫秒精度——同毫秒内两次可能相同
    // （跨进程重跑必异，端到端由 test_t1_generated_file_reruns_with_fresh_values 守护）
    let iso = VariableResolver::substitute("{{$timestamp_iso}}", &ctx);
    assert!(iso.ends_with('Z'), "Z suffix (P2-1): {iso}");
    assert!(iso.contains('T'), "ISO shape: {iso}");
    // $timestamp_ms：13 位毫秒形态
    let ms = VariableResolver::substitute("{{$timestamp_ms}}", &ctx);
    assert_eq!(ms.len(), 13, "epoch millis shape: {ms}");
    assert!(
        ms.chars().all(|c| c.is_ascii_digit()),
        "numeric millis: {ms}"
    );
}

/// 红队清单 4：T2 Cookie 删头集成闭环——上游 Set-Cookie + 下游 Cookie 头 →
/// 生成内容省略 Cookie 头（罐接续），`rupost t` 仍 2 passed
#[tokio::test]
async fn test_generate_cookie_chain_header_omission_closed_loop() {
    use wiremock::matchers::{method, path};
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/login"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string("{}")
                .append_header("Set-Cookie", "sid=abc123def456; Path=/"),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/profile"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let entries = vec![
        rupost::history::model::HistoryEntry {
            id: "l".into(),
            timestamp: chrono::Utc::now(),
            duration_ms: 5,
            request: rupost::history::model::RequestSnapshot {
                method: "POST".into(),
                url: format!("{}/login", server.uri()),
                headers: reqwest::header::HeaderMap::new(),
                body: None,
                timeout: None,
                redacted_var_hints: Vec::new(),
            },
            source: Some("t".into()),
            response: rupost::history::model::ResponseMeta {
                status: 200,
                headers: {
                    let mut h = reqwest::header::HeaderMap::new();
                    h.insert("set-cookie", "sid=abc123def456; Path=/".parse().unwrap());
                    h
                },
                body: Some("{}".into()),
            },
        },
        rupost::history::model::HistoryEntry {
            id: "p".into(),
            timestamp: chrono::Utc::now(),
            duration_ms: 5,
            request: rupost::history::model::RequestSnapshot {
                method: "GET".into(),
                url: format!("{}/profile", server.uri()),
                headers: {
                    let mut h = reqwest::header::HeaderMap::new();
                    h.insert("cookie", "sid=abc123def456".parse().unwrap());
                    h
                },
                body: None,
                timeout: None,
                redacted_var_hints: Vec::new(),
            },
            source: Some("t".into()),
            response: rupost::history::model::ResponseMeta {
                status: 200,
                headers: reqwest::header::HeaderMap::new(),
                body: Some("{}".into()),
            },
        },
    ];

    let (content, _) =
        rupost::generator::HttpGenerator::generate_with_variables(&entries, false).unwrap();
    assert!(
        !content.contains("Cookie: sid="),
        "cookie header omitted via plan: {content}"
    );
    assert!(
        !content.contains("abc123def456"),
        "cookie value never literal: {content}"
    );

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cookie_chain.http");
    std::fs::write(&file, &content).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_rupost"))
        .args(["t", file.to_str().unwrap()])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "cookie chain reruns green: {stdout}"
    );
    assert!(
        stdout.contains("2 passed"),
        "both pass via jar continuation: {stdout}"
    );
}
