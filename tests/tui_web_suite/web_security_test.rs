//! Web 工作台安全探针（登记簿 §11"Web 攻击面"项）
//!
//! 最小攻击面守护：覆盖"必须拒绝"的三类输入与"必须不泄漏"的响应约束。
//! 完整的鉴权/会话/资源限流审查仍属 §11 的专项安全审查范围，此处只锁可
//! 机械断言的底线。探针使用 `create_web_router` + tower oneshot（与
//! tests/web_api_integration_test.rs 同款 harness，无需真实监听端口）。
//!
//! 反假守护检验：把 PathSandbox 的穿越校验删掉 → 路径穿越探针变红（且若
//! 返回 200 即为真实漏洞发现）；把 JSON 提取器换成 panic → 畸形 JSON 探针变红。

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use rupost::web::server::{WebServerConfig, create_web_router};
use tower::ServiceExt;

async fn send(
    app: axum::Router,
    method: &str,
    uri: &str,
    body: Option<(&str, &str)>,
) -> (StatusCode, String) {
    let mut builder = Request::builder()
        .header("host", "127.0.0.1")
        .uri(uri)
        .method(method);
    if let Some((ct, payload)) = body {
        builder = builder.header("content-type", ct);
        return finish(app, builder, Some(payload.to_string())).await;
    }
    finish(app, builder, None).await
}

async fn finish(
    app: axum::Router,
    builder: axum::http::request::Builder,
    payload: Option<String>,
) -> (StatusCode, String) {
    let req = match payload {
        Some(p) => builder.body(Body::from(p)).unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let res = app.oneshot(req).await.unwrap();
    let status = res.status();
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8_lossy(&body).to_string())
}

fn assert_no_leak(body: &str) {
    // 错误响应不得泄漏构建路径、源码布局或 panic 痕迹
    assert!(!body.contains("panicked"), "响应泄漏 panic 痕迹: {body}");
    assert!(
        !body.contains(env!("CARGO_MANIFEST_DIR")),
        "响应泄漏构建路径: {body}"
    );
    assert!(!body.contains("src/"), "响应泄漏源码布局: {body}");
}

/// 未知路由必须 404，且错误体不泄漏内部信息
#[tokio::test]
async fn unknown_route_returns_404_without_leaks() {
    let app = create_web_router(WebServerConfig::default());
    let (status, body) = send(app, "GET", "/definitely/not/here", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "未知路由应为 404");
    assert_no_leak(&body);
}

/// 畸形 JSON 打到 JSON API：必须客户端错误（4xx），不得 500、不得 panic
#[tokio::test]
async fn malformed_json_to_api_is_client_error() {
    let app = create_web_router(WebServerConfig::default());
    let (status, body) = send(
        app,
        "POST",
        "/api/v1/save",
        Some(("application/json", "{\"broken\": ")),
    )
    .await;
    assert!(
        status.is_client_error(),
        "畸形 JSON 应返回 4xx，实际 {status}（5xx 意味着把用户输入错误当成了服务端故障）"
    );
    assert_no_leak(&body);
}

/// 路径穿越探针：文件读取路由对 `../../` 序列必须拒绝。
/// 若此测试返回 200，即是真实漏洞发现（沙箱被绕过）。
#[tokio::test]
async fn path_traversal_on_file_read_is_rejected() {
    let app = create_web_router(WebServerConfig::default());
    let (status, body) = send(app, "GET", "/api/v1/file?path=../../../../etc/passwd", None).await;
    assert!(
        status.is_client_error(),
        "路径穿越必须被拒绝（4xx），实际 {status}——若为 2xx 即沙箱绕过漏洞"
    );
    assert_no_leak(&body);
    assert!(
        !body.contains("root:"), // /etc/passwd 的标志性内容
        "响应体包含穿越目标内容——沙箱已被绕过"
    );
}

// §11 专项安全审计（S5，2026-11-23）：Host 守卫覆盖面锁定。
// 取证（手册 F7）：host_guard_middleware 挂在外层合并 router 的 `.layer` 上，
// 覆盖 /api/v1 全部 24 条嵌套路由（含 /ws/bridge 的 upgrade 请求）与静态资产。
// 本组测试锁"覆盖无缺口"——守卫一旦被移到内层 router，两用例同时变红。

/// 可控 Host 的 oneshot 发送（None = 不带 Host 头，验证缺头拒绝分支）
async fn send_with_host(
    app: axum::Router,
    method: &str,
    uri: &str,
    host: Option<&str>,
) -> (StatusCode, String) {
    let mut builder = Request::builder().uri(uri).method(method);
    if let Some(h) = host {
        builder = builder.header("host", h);
    }
    finish(app, builder, None).await
}

/// WebSocket upgrade 路由也在 Host 层内（中间件先于 upgrade 处理器执行）
#[tokio::test]
async fn host_guard_covers_ws_upgrade_route() {
    let app = create_web_router(WebServerConfig::default());
    let (status, body) = send_with_host(app, "GET", "/api/v1/ws/bridge", None).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "缺 Host 的 upgrade 请求必须 400（RFC 9112 契约，杜绝 HTTP/1.0 绕过）"
    );
    assert_no_leak(&body);

    let app = create_web_router(WebServerConfig::default());
    let (status, body) = send_with_host(app, "GET", "/api/v1/ws/bridge", Some("evil.com")).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "白名单外 Host 的 upgrade 请求必须 403"
    );
    assert_no_leak(&body);
}

/// 静态资产路由（/ 与 /{*path}）也在 Host 层内
#[tokio::test]
async fn host_guard_covers_static_assets() {
    let app = create_web_router(WebServerConfig::default());
    let (status, body) = send_with_host(app, "GET", "/", Some("evil.com")).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "静态资产路由必须受 Host 层保护"
    );
    assert_no_leak(&body);
}

// §11 专项安全审计（S6，2026-11-23）：Host/CORS/绑定三层复验。
// 默认绑定 127.0.0.1 与 --dev 强制回环已由 cli/mod.rs 与 server.rs CLI 测试锁定，
// 此处引用不重写；本组锁 Host 白名单联动与 CORS 双模态的响应事实。

/// 返回 (status, headers, body) 的 oneshot 发送（S6 CORS 断言需要响应头）
async fn send_with_headers(
    app: axum::Router,
    method: &str,
    uri: &str,
    host: &str,
    origin: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut builder = Request::builder()
        .uri(uri)
        .method(method)
        .header("host", host);
    if let Some(o) = origin {
        builder = builder.header("origin", o);
    }
    let req = builder.body(Body::empty()).unwrap();
    let res = app.oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    (status, headers, String::from_utf8_lossy(&body).to_string())
}

/// 恶意 Host 打 API 路由 → 403（与 S5 的 ws/static 变体互补，锁 API 主路径）
#[tokio::test]
async fn host_allowlist_rejects_foreign_hosts() {
    let app = create_web_router(WebServerConfig::default());
    let (status, _headers, body) =
        send_with_headers(app, "GET", "/api/v1/meta", "evil.com", None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "白名单外 Host 必须 403");
    assert_no_leak(&body);
}

/// 用户显式 --allowed-hosts 联动：名单内 Host 放行进入路由（不 403）
#[tokio::test]
async fn allowed_hosts_custom_value_passes() {
    let app = create_web_router(WebServerConfig {
        allowed_hosts: vec!["test.example".to_string()],
        ..Default::default()
    });
    let (status, _headers, body) =
        send_with_headers(app, "GET", "/api/v1/meta", "test.example", None).await;
    assert_ne!(
        status,
        StatusCode::FORBIDDEN,
        "名单内 Host 不得被 Host 层拒绝（实际 {status}）"
    );
    assert_no_leak(&body);
}

/// 非 dev 模式响应无 CORS 头（浏览器跨域读写防线默认在场）
#[tokio::test]
async fn no_cors_headers_by_default() {
    let app = create_web_router(WebServerConfig::default());
    let (status, headers, body) = send_with_headers(
        app,
        "POST",
        "/api/v1/save",
        "127.0.0.1",
        Some("http://evil.com"),
    )
    .await;
    assert!(
        headers.get("access-control-allow-origin").is_none(),
        "非 dev 模式必须无 access-control-allow-origin（status={status}）"
    );
    assert_no_leak(&body);
}

/// --dev 模式 CORS 在场（宽松联调契约；回环强制由 CLI 层锁，此处只锁响应头事实）
#[tokio::test]
async fn dev_cors_present_when_enabled() {
    let app = create_web_router(WebServerConfig {
        dev: true,
        ..Default::default()
    });
    let (_status, headers, _body) = send_with_headers(
        app,
        "POST",
        "/api/v1/save",
        "127.0.0.1",
        Some("http://localhost:5173"),
    )
    .await;
    assert!(
        headers.get("access-control-allow-origin").is_some(),
        "--dev 模式必须携带 access-control-allow-origin（联调契约）"
    );
}

/// §11 专项安全审计（S7，2026-11-23）：文件面沙箱接线探针。
/// 取证：/file、/file/create、/save（及 /files）的路径全部经
/// `LocalFsDocumentStore` 的 `PathSandbox::resolve_safe_path`
/// （src/web/store.rs:65/128/136/146，文档级白名单扩展名 + 拒隐藏文件）。
/// 本组探针把"接线无缺口"变成确定性事实：3 handler × 7 穿越变体全 4xx。
/// 反假守护（实测，2026-11-23）：拆掉单层防线（词法 ParentDir 臂）探针**仍绿**——
/// 纵深防御冗余：扩展名白名单与深层 canonicalize 前缀校验各自接住残余变体；
/// 真正的红条件是**接线被旁路**（store 方法绕过 `resolve_safe_path` 直连 fs，
/// 全部层消失）——已实证：旁路变异 → 三探针确定性全红。
/// 任一变体 2xx = 沙箱绕过真实漏洞（升级 P0，禁止修测试迁就）。
/// 变体为固定穷举表（手册 S7），替代临场发挥。
const TRAVERSAL_VARIANTS: [&str; 7] = [
    "../../etc/passwd",
    "..%2f..%2f",
    "%2e%2e%2f",
    "..%252f..%252f",
    "..\\..\\etc\\passwd",
    "/etc/passwd",
    "../rupost.toml",
];

#[tokio::test]
async fn sandbox_probes_file_read_rejects_all_variants() {
    for variant in TRAVERSAL_VARIANTS {
        let app = create_web_router(WebServerConfig::default());
        let (status, body) = send(app, "GET", &format!("/api/v1/file?path={variant}"), None).await;
        assert!(
            status.is_client_error(),
            "GET /file 变体 {variant:?} 必须 4xx，实际 {status}（2xx = 沙箱绕过漏洞）"
        );
        assert_no_leak(&body);
    }
}

#[tokio::test]
async fn sandbox_probes_file_create_rejects_all_variants() {
    for variant in TRAVERSAL_VARIANTS {
        let app = create_web_router(WebServerConfig::default());
        let payload = serde_json::json!({ "path": variant, "content": "probe" });
        let (status, body) = send(
            app,
            "POST",
            "/api/v1/file/create",
            Some(("application/json", &payload.to_string())),
        )
        .await;
        assert!(
            status.is_client_error(),
            "POST /file/create 变体 {variant:?} 必须 4xx，实际 {status}（2xx = 沙箱绕过漏洞）"
        );
        assert_no_leak(&body);
    }
}

#[tokio::test]
async fn sandbox_probes_save_rejects_all_variants() {
    for variant in TRAVERSAL_VARIANTS {
        let app = create_web_router(WebServerConfig::default());
        let payload = serde_json::json!({ "path": variant, "content": "probe" });
        let (status, body) = send(
            app,
            "POST",
            "/api/v1/save",
            Some(("application/json", &payload.to_string())),
        )
        .await;
        assert!(
            status.is_client_error(),
            "POST /save 变体 {variant:?} 必须 4xx，实际 {status}（2xx = 沙箱绕过漏洞）"
        );
        assert_no_leak(&body);
    }
}

/// §11 专项安全审计（S9，2026-11-23）：资源上限接线锁定。
/// 取证修正：mock 实例上限**已存在**（mock_manager.rs:21 MAX_MANAGED_MOCK_SERVERS=8，
/// :113 满载报错），runner 并发已有 Semaphore（parallel.rs:112）——本组只补
/// ws/bridge 缺口：并发闸门接线在 upgrade 前（洪泛防线先于 SSRF 异步探测）。
/// 反假守护：删除 handler 内 admission 接线调用 → 本用例红（纯函数判定表另由
/// src/web/handlers/ws.rs 单测锁定）。
#[tokio::test]
async fn ws_bridge_admission_429_when_counter_at_cap() {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::AtomicUsize;

    let state = rupost::web::server::AppState {
        store: Arc::new(rupost::web::store::LocalFsDocumentStore::new(".")),
        assets: Arc::new(rupost::web::assets::EmbeddedAssetProvider),
        readonly: false,
        working_dir: PathBuf::from("."),
        default_env: None,
        allowed_hosts: Vec::new(),
        sessions: Arc::new(rupost::web::session::WebSessionStore::default()),
        incident_root: PathBuf::from(".rupost/incidents"),
        mock_manager: Arc::new(rupost::web::mock_manager::WebMockManager::default()),
        // 满载：计数已到上限
        ws_bridges: Arc::new(AtomicUsize::new(64)),
    };
    let app = axum::Router::new()
        .route(
            "/ws",
            axum::routing::get(rupost::web::handlers::ws::ws_bridge_handler),
        )
        .with_state(state);

    // upgrade 形态请求（ws extractor 可通过 → 到达 admission 闸门）
    let req = Request::builder()
        .uri("/ws?url=ws%3A%2F%2F127.0.0.1%3A1%2Fx")
        .method("GET")
        .header("host", "127.0.0.1")
        .header("connection", "Upgrade")
        .header("upgrade", "websocket")
        .header("sec-websocket-version", "13")
        .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
        .body(Body::empty())
        .unwrap();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(
        res.status(),
        StatusCode::TOO_MANY_REQUESTS,
        "满载状态的 upgrade 请求必须 429（连接洪泛防线，升级前拒绝）"
    );
}
