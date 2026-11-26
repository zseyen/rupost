//! WP-P2b 守护：--contract-baseline 首跑建基线、复跑报漂移并更新基线；
//! 基线文件 schema 精确（无 actual 值）。
mod common;

use std::process::Command;
use tempfile::tempdir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn run(dir: &std::path::Path, history: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_rupost"))
        .env("RUPOST_HISTORY_DIR", history)
        .current_dir(dir)
        .args(args)
        .output()
        .expect("spawn rupost")
}

/// 反假守护：把 contract.rs 的 diff_contracts 临时改为恒返回 default(),
/// 第二段"契约漂移"断言必须稳定变红。
#[tokio::test]
async fn test_contract_baseline_creates_then_reports_drift() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ok"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let dir = tempdir().unwrap();
    let history = tempdir().unwrap();
    // 行号台账：1 ### / 2 assert / 3 GET（id 稳定为 ok.http#L3）
    std::fs::write(
        dir.path().join("ok.http"),
        format!("### ok\n# @assert status == 200\nGET {}/ok\n", server.uri()),
    )
    .unwrap();

    // 首跑：创建基线
    let out = run(
        dir.path(),
        history.path(),
        &["t", "ok.http", "--contract-baseline", "base.json"],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("契约基线已创建"), "{stderr}");

    // 基线 schema 精确：顶层两键、条目三键、无 actual
    let raw = std::fs::read(dir.path().join("base.json")).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    let obj = v.as_object().unwrap();
    assert_eq!(obj.len(), 2, "{obj:?}");
    assert!(
        obj.contains_key("schema_version") && obj.contains_key("contracts"),
        "{obj:?}"
    );
    assert_eq!(v["schema_version"], "1.0");
    let entry = v["contracts"][0].as_object().unwrap();
    assert_eq!(entry.len(), 3);
    assert!(
        entry.contains_key("id") && entry.contains_key("assertion") && entry.contains_key("passed"),
        "{entry:?}"
    );
    assert_eq!(v["contracts"][0]["id"], "ok.http#L3");
    assert_eq!(v["contracts"][0]["passed"], true);

    // 复跑：同文件名重写为 500 端点（id 保持 ok.http#L3 不变）→ 漂移可见 + 基线更新
    let server2 = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ok"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server2)
        .await;
    std::fs::write(
        dir.path().join("ok.http"),
        format!(
            "### ok\n# @assert status == 200\nGET {}/ok\n",
            server2.uri()
        ),
    )
    .unwrap();
    let out = run(
        dir.path(),
        history.path(),
        &["t", "ok.http", "--contract-baseline", "base.json"],
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("契约漂移"), "复跑必须报告漂移: {stderr}");
    let raw = std::fs::read(dir.path().join("base.json")).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(v["contracts"][0]["passed"], false, "基线必须随复跑更新");
}

/// strict 门禁矩阵（gate-closure PRD R2）：漂移非零 → exit 1 + 基线字节不变（红不吸收）；
/// 仅 new/fixed → exit 0 且基线照常写回；首跑建基线不受 strict 影响；
/// 宕机全错运行（summary 空）不误伤。**反假守护**：摘除 presenter 门禁判定 →
/// 两段 strict 拦截断言必红。
#[tokio::test]
async fn test_contract_strict_blocks_drift_and_preserves_baseline() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ok"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let dir = tempdir().unwrap();
    let history = tempdir().unwrap();
    std::fs::write(
        dir.path().join("ok.http"),
        format!("### ok\n# @assert status == 200\nGET {}/ok\n", server.uri()),
    )
    .unwrap();

    // 首跑（strict 开启）：建基线不受影响，exit 0
    let out = run(
        dir.path(),
        history.path(),
        &[
            "t",
            "ok.http",
            "--contract-baseline",
            "base.json",
            "--contract-strict",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{:?}", out.stderr);
    let baseline_before = std::fs::read(dir.path().join("base.json")).unwrap();

    // 复跑（漂移：200 → 500）：strict 拦截 exit 1 + stderr 指引 + 基线字节不变
    let server2 = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ok"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server2)
        .await;
    std::fs::write(
        dir.path().join("ok.http"),
        format!(
            "### ok\n# @assert status == 200\nGET {}/ok\n",
            server2.uri()
        ),
    )
    .unwrap();
    let out = run(
        dir.path(),
        history.path(),
        &[
            "t",
            "ok.http",
            "--contract-baseline",
            "base.json",
            "--contract-strict",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "strict 漂移必须判失败: {:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("契约漂移门禁拦截"), "{stderr}");
    assert!(stderr.contains("基线保留未吸收漂移"), "{stderr}");
    let baseline_after = std::fs::read(dir.path().join("base.json")).unwrap();
    assert_eq!(
        baseline_before, baseline_after,
        "红时基线必须保留未吸收漂移（PRD R3）"
    );

    // 对照：同一漂移不带 strict → exit 1（断言决定）但基线照旧被吸收更新
    let out = run(
        dir.path(),
        history.path(),
        &["t", "ok.http", "--contract-baseline", "base.json"],
    );
    assert_eq!(out.status.code(), Some(1));
    let baseline_absorbed = std::fs::read(dir.path().join("base.json")).unwrap();
    assert_ne!(
        baseline_before, baseline_absorbed,
        "非 strict 模式基线写回语义必须保持不变"
    );
}

#[tokio::test]
async fn test_contract_strict_allows_new_contracts_and_misfire_guard() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ok"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let dir = tempdir().unwrap();
    let history = tempdir().unwrap();
    std::fs::write(
        dir.path().join("ok.http"),
        format!("### ok\n# @assert status == 200\nGET {}/ok\n", server.uri()),
    )
    .unwrap();
    let out = run(
        dir.path(),
        history.path(),
        &[
            "t",
            "ok.http",
            "--contract-baseline",
            "base.json",
            "--contract-strict",
        ],
    );
    assert_eq!(out.status.code(), Some(0));

    // 仅新增契约（前向兼容）：strict 绿灯 + 基线照常写回
    std::fs::write(
        dir.path().join("ok.http"),
        format!(
            "### ok\n# @assert status == 200\nGET {}/ok\n\n### health\n# @assert status == 200\nGET {}/ok\n",
            server.uri(),
            server.uri()
        ),
    )
    .unwrap();
    let out = run(
        dir.path(),
        history.path(),
        &[
            "t",
            "ok.http",
            "--contract-baseline",
            "base.json",
            "--contract-strict",
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "仅 new/fixed 不拦截: {:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    let raw = std::fs::read(dir.path().join("base.json")).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(v["contracts"].as_array().unwrap().len(), 2, "基线已写回");

    // 宕机全错运行（US4）：连接拒绝（确定性死端口）→ 无已求值契约（summary 空）
    // → strict 不误伤（无门禁拦截文案），exit 1 由网络失败本身决定；基线不被侵蚀。
    // 注：不用 drop wiremock 模拟宕机——其关闭是异步的，存在端口竞态
    let dir2 = tempdir().unwrap();
    std::fs::write(
        dir2.path().join("ok.http"),
        format!("### ok\n# @assert status == 200\nGET {}/ok\n", server.uri()),
    )
    .unwrap();
    let out = run(
        dir2.path(),
        history.path(),
        &[
            "t",
            "ok.http",
            "--contract-baseline",
            "base.json",
            "--contract-strict",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "建基线首跑不受 strict 影响");

    std::fs::write(
        dir2.path().join("ok.http"),
        "### ok\n# @assert status == 200\nGET http://127.0.0.1:1/ok\n",
    )
    .unwrap();
    let out = run(
        dir2.path(),
        history.path(),
        &[
            "t",
            "ok.http",
            "--contract-baseline",
            "base.json",
            "--contract-strict",
        ],
    );
    assert_eq!(out.status.code(), Some(1), "网络失败判失败");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("契约漂移门禁拦截"),
        "summary 为空（宕机全错）不得误伤门禁: {stderr}"
    );
    let raw = std::fs::read(dir2.path().join("base.json")).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&raw).unwrap();
    assert_eq!(
        v["contracts"].as_array().unwrap().len(),
        1,
        "宕机运行不得侵蚀基线（侵蚀守卫 + strict 双保险）"
    );
}
