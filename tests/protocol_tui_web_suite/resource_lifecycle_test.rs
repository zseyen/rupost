//! 资源生命周期守护（登记簿 §11"资源生命周期"项）
//!
//! 覆盖两类可机械验证的资源边界：
//! 1. Mock 服务器启停后端口必须真正释放（web/mock_manager 与 tui/integrations
//!    双前端的共享前提，登记簿 #15 归口前的事实行为）
//! 2. 日志 GC 的年龄边界：过期文件被清理、新鲜文件必须幸存
//!    （history::gc::perform_prune / tui::state::retention::cleanup_old_logs_dir 委托链）
//!
//! 反假守护检验：把 stop_server 的 shutdown 调用删掉 → 端口占用断言变红；
//! 把 perform_prune 的年龄比较反转 → 幸存断言变红。

#[cfg(feature = "web")]
use std::net::TcpListener;
use std::path::Path;
use std::time::Duration;

/// 最小 mock 文档：一个带条件变体 + 默认分支的 ```http 卡片
/// （格式与 tests/web_api_integration_test.rs 的 mock 用例同源）
#[cfg(feature = "web")]
const MOCK_DOC: &str = r#"# Mock Doc

```http
GET /api/v1/profile
Accept: application/json

@mock-when header.X-Role == admin
HTTP/1.1 200 OK
Content-Type: application/json

{"role": "admin"}

@mock-default
HTTP/1.1 403 Forbidden
Content-Type: application/json

{"role": "guest"}
```
"#;

/// Mock 启停的端口生命周期：占用 → 停止即释放 → 同端口可重启 → 登记簿清空。
#[cfg(feature = "web")]
#[tokio::test]
async fn mock_server_stop_frees_port_and_allows_restart() {
    use rupost::web::mock_manager::WebMockManager;

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("mock_doc.md"), MOCK_DOC).unwrap();

    let manager = WebMockManager::default();
    let info = manager
        .start_server(dir.path(), "mock_doc.md", None, false)
        .await
        .expect("mock 文档应能启动 mock 服务");
    assert_ne!(info.port, 0, "自动分配端口必须非 0");
    assert!(info.route_count >= 1, "mock 卡片应解析出路由");

    // 占用证明：运行中的端口不允许第二次绑定
    assert!(
        TcpListener::bind(("127.0.0.1", info.port)).is_err(),
        "运行中的 mock 端口 {} 应处于监听状态",
        info.port
    );

    // 停止即释放：shutdown 发送的是异步信号（服务任务在 tokio::spawn 中处理后才
    // 释放端口），且默认测试 runtime 为单线程——阻塞式 bind 不让出执行权会饿死
    // 关停分支。因此用让出式轮询等待释放；2 秒内未释放即为真实泄漏。
    let stopped = manager.stop_server(None, Some(info.port)).unwrap();
    assert_eq!(stopped.port, info.port);
    let mut freed = false;
    for _ in 0..40 {
        match TcpListener::bind(("127.0.0.1", info.port)) {
            Ok(listener) => {
                drop(listener);
                freed = true;
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
    assert!(
        freed,
        "stop 后 2 秒内端口 {} 未释放——疑似泄漏或关停信号未被处理",
        info.port
    );

    // 同端口可重启（前端"重启 mock"操作依赖此语义）
    let restarted = manager
        .start_server(dir.path(), "mock_doc.md", Some(info.port), false)
        .await
        .expect("停止后同端口必须可重启");
    assert_eq!(restarted.port, info.port);
    manager.stop_server(None, Some(info.port)).unwrap();

    assert!(
        manager.list_servers().is_empty(),
        "全部停止后登记簿必须清空"
    );
}

/// GC 年龄边界：只有超过 days 阈值的文件被清理，新鲜文件必须幸存。
#[test]
fn gc_prune_respects_age_boundary() {
    use filetime::{FileTime, set_file_mtime};

    let dir = tempfile::tempdir().unwrap();
    let log_dir = dir.path().join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();

    let old = log_dir.join("old.log");
    let fresh = log_dir.join("fresh.log");
    std::fs::write(&old, "stale content").unwrap();
    std::fs::write(&fresh, "live content").unwrap();

    // old.log 划回 30 天前；fresh.log 保持当前时间
    let thirty_days_ago = FileTime::from_unix_time(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
            - 30 * 86_400,
        0,
    );
    set_file_mtime(&old, thirty_days_ago).unwrap();
    set_file_mtime(&fresh, FileTime::now()).unwrap();
    std::thread::sleep(Duration::from_millis(10));

    let (removed, _bytes) =
        rupost::history::gc::perform_prune(&log_dir, 7, 999_999).expect("GC 不应报错");

    assert_eq!(removed, 1, "恰好应清理 1 个过期文件");
    assert!(!Path::new(&old).exists(), "过期文件必须被清理");
    assert!(fresh.exists(), "新鲜文件必须幸存");

    // 幂等边界：再次执行不误删、不报错
    let (removed2, _) = rupost::history::gc::perform_prune(&log_dir, 7, 999_999).unwrap();
    assert_eq!(removed2, 0, "第二次执行不应有新清理对象");
    assert!(fresh.exists(), "幸存文件在幂等执行后仍在");

    // 目录不存在 → 空操作而非报错
    let missing = dir.path().join("nope");
    let (removed3, _) = rupost::history::gc::perform_prune(&missing, 7, 999_999).unwrap();
    assert_eq!(removed3, 0);
}
