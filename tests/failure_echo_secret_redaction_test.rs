//! N4（AF-3b）回归锁：服务端回显 Authorization 的场景下，**短 token**（8 字符，
//! 躲过全部值形态规则与 `BARE_AUTH {10,}`）不得原样出现在任何报告工件——
//! 唯一精确拦截手段是「按本次请求自身凭据值掩码」（我们知道发了什么）。
//! 锚点：e2e-v060 xfail ×5（terminal/json/junit/html/incident-out）。

mod common;

use rupost::runner::{TestSuiteOptions, run_test_suite};
use tempfile::TempDir;

/// 回显 `Authorization` 头的靶场：200 + body 原样带回 `auth echo: <sent>`。
async fn spawn_echo_server() -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                use tokio::io::{AsyncReadExt, AsyncWriteExt};
                let mut buf = vec![0u8; 4096];
                let mut seen = Vec::new();
                while let Ok(n) = sock.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    seen.extend_from_slice(&buf[..n]);
                    if seen.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                let text = String::from_utf8_lossy(&seen);
                let auth = text
                    .split("\r\n")
                    .find(|l| l.to_ascii_lowercase().starts_with("authorization:"))
                    .and_then(|l| l.split_once(':').map(|(_, v)| v.trim().to_string()))
                    .unwrap_or_default();
                let body = format!("auth echo: {auth}");
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            });
        }
    });
    (format!("http://{addr}"), handle)
}

#[tokio::test]
async fn failure_artifacts_never_leak_echoed_authorization() {
    let temp_dir = TempDir::new().unwrap();
    const TOKEN: &str = "tok-9z8y";
    let (base, _server) = spawn_echo_server().await;

    // 断言全部失败（418 + contains 反例），触发失败路径的 snippet/断言详情输出
    let http_file = temp_dir.path().join("echo.http");
    let content = format!(
        "###\n# @assert status == 418\nGET {}/echo-auth\nAuthorization: Bearer {TOKEN}\n",
        base
    );
    std::fs::write(&http_file, content).unwrap();

    let options = TestSuiteOptions {
        paths: vec![http_file.to_string_lossy().to_string()],
        report: "terminal".to_string(),
        no_cookies: true,
        ..TestSuiteOptions::default()
    };
    let outcome = run_test_suite(options).await.unwrap();
    assert!(outcome.has_failure, "失败场景是前提（掩码挂失败路径）");

    let mut artifacts: Vec<(&str, String)> = Vec::new();
    for fmt in ["json", "junit", "html"] {
        let path = temp_dir.path().join(format!("report.{fmt}"));
        rupost::report::write_report_files(
            &outcome.batch_results,
            fmt,
            Some(path.to_string_lossy().as_ref()),
            None,
        )
        .unwrap()
        .expect("report_file specified must produce a write outcome");
        artifacts.push((fmt, std::fs::read_to_string(&path).unwrap()));
    }

    for (name, content) in &artifacts {
        assert!(
            !content.contains(TOKEN),
            "{name} 工件不得泄漏回显凭据（N4）:\n{}",
            &content[..content.len().min(600)]
        );
    }
    // 正向对照：按值掩码实际发生、非秘密内容保留
    let json = &artifacts[0].1;
    assert!(json.contains("[REDACTED]"), "按值掩码必须实际发生");
    assert!(artifacts[2].1.contains("auth echo:"), "非秘密内容保留");
}

/// N4-partial（外部走查 2026-12-07 回流）：incident 复现包 `snapshot.json` 的
/// 响应体镜像同样不得泄漏回显凭据——AF-3b 只修了报告面，快照链路
/// （`save_batch_snapshot` → `mask_execution_snapshot_entry`）未接
/// `own_credential_values` 按值通道，短 token 穿透键名启发式落盘明文。
/// 反假守护：快照掩码处删掉 own-values 合并 → 本测试确定性变红。
#[tokio::test]
async fn incident_bundle_snapshot_never_leaks_echoed_authorization() {
    let temp_dir = TempDir::new().unwrap();
    const TOKEN: &str = "tok-9z8y";
    let (base, _server) = spawn_echo_server().await;

    let http_file = temp_dir.path().join("echo.http");
    let content = format!(
        "###\n# @assert status == 418\nGET {}/echo-auth\nAuthorization: Bearer {TOKEN}\n",
        base
    );
    std::fs::write(&http_file, content).unwrap();

    let options = TestSuiteOptions {
        paths: vec![http_file.to_string_lossy().to_string()],
        report: "terminal".to_string(),
        no_cookies: true,
        ..TestSuiteOptions::default()
    };
    let outcome = run_test_suite(options).await.unwrap();
    assert!(outcome.has_failure, "失败场景是前提");

    // 镜像 CLI suite_presenter 的调用形态：secret_values 仅显式 --mask-secret-value
    // 清单（此处为空）——回显凭据只可能靠自身凭据值通道拦截
    let incident_dir = temp_dir.path().join("incident");
    rupost::history::create_incident_bundle(
        &outcome.batch_results,
        &outcome.resolved_paths,
        None,
        &[],
        rupost::history::model::DEFAULT_MAX_SNAPSHOT_BODY_BYTES,
        &incident_dir,
    )
    .unwrap();

    let snapshot = std::fs::read_to_string(incident_dir.join("snapshot.json")).unwrap();
    let report = std::fs::read_to_string(incident_dir.join("report.json")).unwrap();
    for (name, content) in [
        ("snapshot.json", snapshot.as_str()),
        ("report.json", report.as_str()),
    ] {
        assert!(
            !content.contains(TOKEN),
            "{name} 不得泄漏回显凭据（N4-partial）:\n{}",
            &content[..content.len().min(600)]
        );
    }
    assert!(
        snapshot.contains("[REDACTED]"),
        "快照按值掩码必须实际发生:\n{}",
        &snapshot[..snapshot.len().min(600)]
    );
    assert!(snapshot.contains("auth echo:"), "非秘密内容保留");
}
