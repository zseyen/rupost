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

/// §11 专项安全审计（S5，2026-11-23）：Host 守卫覆盖面锁定。
/// 取证（手册 F7）：host_guard_middleware 挂在外层合并 router 的 `.layer` 上，
/// 覆盖 /api/v1 全部 24 条嵌套路由（含 /ws/bridge 的 upgrade 请求）与静态资产。
/// 本组测试锁"覆盖无缺口"——守卫一旦被移到内层 router，两用例同时变红。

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
