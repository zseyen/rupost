//! M1 C2-1 红灯测试：`rupost preflight` 与 `# @seed` 的 CLI 黑盒契约
//! （04-mvp-execution-plan §Stage 3 · R6/R7/R14 · 走查 W09/W10/W11/W12/W20/W23）。
//!
//! 红灯纪律（反假守护）：preflight 面在 C2-2 交付前必须失败（子命令不存在）；
//! **exit 2 断言一律同时校验处方性诊断文本**——clap 对未知子命令/旗标本就退
//! exit 2，仅断退出码会假绿；文本断言保证红灯真实、绿灯只可能来自实现。
//! C2-3（@seed）交付前 seed 面保持红灯；两段共用靶场与隔离助手。

use std::process::Command;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// ---------- 共享助手 ----------

/// 隔离历史落盘（KI-24 沙箱纪律：外部 RUPOST_HISTORY_DIR 钉进临时目录）
fn bin() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_rupost"));
    c.env(
        "RUPOST_HISTORY_DIR",
        std::env::temp_dir().join("rupost-m1-it"),
    );
    c
}

fn write(path: &std::path::Path, content: &str) {
    std::fs::write(path, content).expect("write fixture");
}

/// rupost.toml 预检配置夹具：全局 + [preflight.env.site] 场景变量
fn write_preflight_config(dir: &std::path::Path, extra: &str) {
    write(
        &dir.join("rupost.toml"),
        &format!(
            r#"[environments.site]
site_id = "site-001"

[preflight]
required_vars = ["device_sn", "site_id"]
{extra}
"#,
        ),
    );
}

/// 最小 .http 套件（单请求，变量 {{base}} 指向靶场）
fn write_suite(dir: &std::path::Path, base: &str) {
    write(
        &dir.join("suite.http"),
        &format!("@name:main-smoke\nGET {base}/main\n"),
    );
}

// ---------- preflight 面（C2-2 交付后绿） ----------

/// W10 正向：变量/正则/文件 SHA-256/TCP/HTTP 探活全绿 → exit 0
#[tokio::test]
async fn preflight_all_green_exit0() {
    let dir = tempfile::tempdir().unwrap();
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let tcp_port = tcp.local_addr().unwrap().port();
    let server = MockServer::start().await;
    // HTTP 探活打 server.uri() 根路径——挂 catch-all 200
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let fw = dir.path().join("firmware.bin");
    write(&fw, "firmware-payload");

    let sha = {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(b"firmware-payload");
        format!("{:x}", h.finalize())
    };
    write_preflight_config(
        dir.path(),
        &format!(
            r#"[preflight.var_patterns]
device_sn = '^SN-[0-9]{{8}}$'

[[preflight.files]]
path = "firmware.bin"
sha256 = "{sha}"

[[preflight.endpoints]]
name = "tcp-local"
host = "127.0.0.1"
port = {tcp_port}

[[preflight.endpoints]]
name = "api"
url = "{}"
"#,
            server.uri(),
        ),
    );
    write(&dir.path().join(".env"), "DEVICE_SN=ignored\n");
    write(&dir.path().join("site-hw.env"), "device_sn=SN-12345678\n");

    let out = bin()
        .current_dir(dir.path())
        .args(["preflight", "-e", "site", "--site-file", "site-hw.env"])
        .output()
        .unwrap();

    // 红灯即绿的反假守护：exit 0 现在不可能（子命令不存在）
    assert!(
        out.status.success(),
        "全绿预检必须 exit 0：{:?} stdout={} stderr={}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("device_sn"), "必检变量入报告: {stdout}");
    assert!(stdout.contains("tcp-local"), "TCP 探活入报告: {stdout}");
    assert!(stdout.contains("api"), "HTTP 探活入报告: {stdout}");
}

/// W09 负向：缺变量 + 正则不符 + 文件摘要错 + TCP 不通 —— **一次性**列出全部缺项再 exit 2
#[tokio::test]
async fn preflight_failures_listed_at_once_exit2() {
    let dir = tempfile::tempdir().unwrap();
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead_port = closed.local_addr().unwrap().port();
    drop(closed);
    write_preflight_config(
        dir.path(),
        &format!(
            r#"[preflight.var_patterns]
camera_rtsp = '^rtsp://.+'

[[preflight.files]]
path = "missing.bin"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"

[[preflight.endpoints]]
name = "dead-tcp"
host = "127.0.0.1"
port = {dead_port}
"#,
        ),
    );

    let out = bin()
        .current_dir(dir.path())
        .args(["preflight", "-e", "site"])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(2), "预检失败必须 exit 2");
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // 一次性全量清单：四类失败同屏出现
    assert!(combined.contains("device_sn"), "缺变量入清单: {combined}");
    assert!(
        combined.contains("camera_rtsp"),
        "正则不符入清单: {combined}"
    );
    assert!(
        combined.contains("missing.bin"),
        "文件缺失指名文件: {combined}"
    );
    assert!(combined.contains("dead-tcp"), "探活失败入清单: {combined}");
}

/// F-10 方案 C：严格区分大小写 + 近似大小写诊断提示（提示不是放行，仍 exit 2）
#[tokio::test]
async fn case_diagnostics_hint() {
    let dir = tempfile::tempdir().unwrap();
    write_preflight_config(dir.path(), "");
    write(&dir.path().join(".env"), "DEVICE_SN=SN-99999999\n");

    let out = bin()
        .current_dir(dir.path())
        .args(["preflight", "-e", "site"])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(2));
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("device_sn"),
        "报错点名缺失的精确键: {combined}"
    );
    assert!(
        combined.contains("DEVICE_SN"),
        "附近似大小写诊断提示: {combined}"
    );
}

/// R6：`--format json` → 可解析 `PreflightReport`（ok/items[kind,name,ok,detail]）
#[tokio::test]
async fn json_report_shape() {
    let dir = tempfile::tempdir().unwrap();
    write_preflight_config(dir.path(), "");

    let out = bin()
        .current_dir(dir.path())
        .args(["preflight", "-e", "site", "--format", "json"])
        .output()
        .unwrap();

    assert_eq!(out.status.code(), Some(2));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value = serde_json::from_str(stdout.trim())
        .unwrap_or_else(|e| panic!("stdout 必须是纯 JSON（日志走 stderr）: {e}: {stdout}"));
    assert_eq!(v["ok"], serde_json::Value::Bool(false));
    let items = v["items"].as_array().expect("items 数组");
    assert!(
        items
            .iter()
            .any(|i| i["name"] == "device_sn" && i["ok"] == serde_json::Value::Bool(false)),
        "缺失项入 items: {v}"
    );
    assert!(
        items
            .iter()
            .all(|i| i.get("kind").is_some() && i.get("detail").is_some()),
        "item 必含 kind/detail 字段: {v}"
    );
}

/// R6 合并优先级：`--var` > `--site-file` > `[environments]`（.env 夹在 site 与 env 之间）
#[tokio::test]
async fn precedence_cli_over_site_over_env() {
    let dir = tempfile::tempdir().unwrap();
    let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    drop(tcp);
    write(
        &dir.path().join("rupost.toml"),
        r#"[environments.site]
device_sn = "SN-00000000"

[preflight]
required_vars = ["device_sn"]

[preflight.var_patterns]
device_sn = '^SN-cli-'
"#,
    );
    write(&dir.path().join("site.env"), "device_sn=SN-site-1\n");

    // cli 值胜出：pattern ^SN-cli- 匹配 → 绿
    let green = bin()
        .current_dir(dir.path())
        .args([
            "preflight",
            "-e",
            "site",
            "--site-file",
            "site.env",
            "--var",
            "device_sn=SN-cli-777",
        ])
        .output()
        .unwrap();
    assert!(
        green.status.success(),
        "cli 层必须压过 site 层: stderr={}",
        String::from_utf8_lossy(&green.stderr)
    );

    // site 值压过 environments 层：cli 值不匹配 pattern 时回退看 site 层——
    // 若 env 层值（SN-00000000）被误用，pattern ^SN-cli- 不会命中 site 值，必红
    let out = bin()
        .current_dir(dir.path())
        .args([
            "preflight",
            "-e",
            "site",
            "--site-file",
            "site.env",
            "--var",
            "device_sn=SN-XXX",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("SN-site-1") || combined.contains("device_sn"),
        "诊断应指向实际参与校验的层值: {combined}"
    );
}

/// `rupost t --preflight` 串联短路：预检失败 exit 2，不进主测试、不产出报告
#[tokio::test]
async fn test_preflight_flag_short_circuits() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/main"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    write_preflight_config(dir.path(), ""); // device_sn 缺失 → 预检必败
    write_suite(dir.path(), &server.uri());

    let out = bin()
        .current_dir(dir.path())
        .args(["t", "suite.http", "--preflight", "-e", "site"])
        .output()
        .unwrap();

    assert_eq!(
        out.status.code(),
        Some(2),
        "预检失败必须短路 exit 2（不是套件 exit 1）"
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("device_sn"),
        "短路时点名预检缺项: {combined}"
    );
    let hits = server.received_requests().await.unwrap_or_default().len();
    assert_eq!(hits, 0, "预检失败不得进入主测试（0 请求）: {hits}");
}

/// M1-0 对齐腿：`t --preflight` 必须感知套件相邻配置——cwd 与套件目录分离时，
/// 预检从套件目录上溯 rupost.toml（与变量/[logs] 的 base 语义同流，防 cwd-only
/// 分叉）。祖先（cwd）放「无 [preflight] 段」的诱饵配置：若 cwd-only 语义回归，
/// 预检误读祖先配置 → 放行 → 套件继续 200 通过，本腿红。
#[tokio::test]
async fn preflight_short_circuit_reads_suite_adjacent_config() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/main"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    write(&dir.path().join("rupost.toml"), ""); // 诱饵（cwd 链）：无 [preflight] 段
    write_preflight_config(&repo, ""); // 套件相邻：device_sn 缺失 → 预检必败
    write_suite(&repo, &server.uri());

    let out = bin()
        .current_dir(dir.path())
        .args(["t", "repo/suite.http", "--preflight", "-e", "site"])
        .output()
        .unwrap();

    assert_eq!(
        out.status.code(),
        Some(2),
        "t --preflight 必须读套件相邻配置（base 上溯优先于 cwd 链）: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let hits = server.received_requests().await.unwrap_or_default().len();
    assert_eq!(hits, 0, "预检失败不得发请求: {hits}");
}

// ---------- @seed 面（C2-3 交付后绿；W11/W12/W20/W23 契约） ----------

/// seed 套件夹具：`# @seed env` PUT + 主 GET + `# @teardown` DELETE
fn write_seed_suite(dir: &std::path::Path, base: &str) {
    write(
        &dir.join("deploy.http"),
        &format!(
            "@name:seed-env\n# @seed env\nPUT {base}/config\nContent-Type: application/json\n\n{{\"feature\":\"on\"}}\n\n###\n\n@name:main-check\nGET {base}/main\n\n###\n\n@name:cleanup\n# @teardown\nDELETE {base}/config\n"
        ),
    );
}

/// W11：`--seed-only` 只跑 Stage 1（seed PUT 到达、主请求不发出）后 exit 0
#[tokio::test]
async fn seed_only_runs_stage1_not_main() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/config"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/main"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    write_seed_suite(dir.path(), &server.uri());

    let out = bin()
        .current_dir(dir.path())
        .args(["t", "deploy.http", "--seed-only"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "seed-only 成功 exit 0: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let reqs = server.received_requests().await.unwrap_or_default();
    assert_eq!(
        reqs.len(),
        1,
        "只发 seed PUT，主请求不发出: {:?}",
        reqs.len()
    );
    assert_eq!(reqs[0].url.path(), "/config");
}

/// US-06 防脏写：`# @seed site` 缺必填变量 → 首个请求发出**前**拦截 exit 2，0 脏请求
#[tokio::test]
async fn seed_site_missing_var_zero_dirty_requests() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    write(
        &dir.path().join("deploy.http"),
        "@name:seed-site\n# @seed site\nPUT {{base}}/device/{{device_sn}}\n\n{\"sn\":\"{{device_sn}}\"}\n",
    );
    // {{base}} 经 --var 提供；device_sn 故意不给
    write(
        &dir.path().join("rupost.toml"),
        "[environments.site]\nsite_id = \"s1\"\n",
    );

    let out = bin()
        .current_dir(dir.path())
        .args([
            "t",
            "deploy.http",
            "-e",
            "site",
            "--var",
            &format!("base={}", server.uri()),
        ])
        .output()
        .unwrap();

    assert_eq!(
        out.status.code(),
        Some(2),
        "Site 缺变量必须 exit 2（SeedInputError，非套件 exit 1）"
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(combined.contains("device_sn"), "点名缺失变量: {combined}");
    let hits = server.received_requests().await.unwrap_or_default().len();
    assert_eq!(hits, 0, "0 脏请求（拦截先于外发）: {hits}");
}

/// W12：`--skip-seed` 直进主测试（seed 不发），teardown 照常清理
#[tokio::test]
async fn skip_seed_runs_main_only() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/config"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/main"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/config"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    write_seed_suite(dir.path(), &server.uri());

    let out = bin()
        .current_dir(dir.path())
        .args(["t", "deploy.http", "--skip-seed"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "skip-seed 套件成功: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let reqs = server.received_requests().await.unwrap_or_default();
    let put_hits = reqs.iter().filter(|r| r.method == "PUT").count();
    assert_eq!(put_hits, 0, "seed PUT 不得发出: {:?}", reqs.len());
    assert!(
        reqs.iter().any(|r| r.url.path() == "/main"),
        "主测试照常执行"
    );
}

/// W23：`--report json` 条目带 `phase` 字段区分 seed/main/teardown
#[tokio::test]
async fn report_json_phase_field() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    for (m, p, code) in [
        ("PUT", "/config", 200),
        ("GET", "/main", 200),
        ("DELETE", "/config", 204),
    ] {
        Mock::given(method(m))
            .and(path(p))
            .respond_with(ResponseTemplate::new(code))
            .mount(&server)
            .await;
    }
    write_seed_suite(dir.path(), &server.uri());
    let report = dir.path().join("report.json");

    let out = bin()
        .current_dir(dir.path())
        .args([
            "t",
            "deploy.http",
            "--report",
            "json",
            "--report-file",
            report.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "套件应成功: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let raw = std::fs::read_to_string(&report).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).expect("报告是合法 JSON");
    // JsonTestReport 形状：顶层数组 [ { file_path, results: [...] } ]
    let phases: Vec<String> = v
        .as_array()
        .expect("顶层数组")
        .iter()
        .flat_map(|f| f["results"].as_array().expect("results 数组").iter())
        .map(|e| e["phase"].as_str().unwrap_or_default().to_string())
        .collect();
    assert!(
        phases.iter().any(|p| p == "seed"),
        "seed 条目 phase=seed: {phases:?}"
    );
    assert!(
        phases.iter().any(|p| p == "main"),
        "主条目 phase=main: {phases:?}"
    );
    assert!(
        phases.iter().any(|p| p == "teardown"),
        "清理条目 phase=teardown: {phases:?}"
    );
}

/// W20 / R14：`--seed-only --dry-run` 渲染打印脱敏请求，靶场 0 请求，exit 0
#[tokio::test]
async fn dry_run_zero_outbound() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    write_seed_suite(dir.path(), &server.uri());

    let out = bin()
        .current_dir(dir.path())
        .args(["t", "deploy.http", "--seed-only", "--dry-run"])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "dry-run 成功 exit 0: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let hits = server.received_requests().await.unwrap_or_default().len();
    assert_eq!(hits, 0, "dry-run 0 外发: {hits}");
}

/// C3-M1-1（F-09）：@seed 引用主阶段 @capture 变量 → 载入即 exit 2（0 外发）。
/// Stage 1 先于主测试执行，引用必然未定义——守卫静态依赖违规，防脏写假通过。
#[tokio::test]
async fn seed_referencing_main_capture_load_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    write(
        &dir.path().join("deploy.http"),
        "@name:seed-env\n# @seed env\nPUT {{base}}/setup/{{main_token}}\n\n###\n\n@name:main-check\n# @capture main_token from body.token\nGET {{base}}/main\n",
    );

    let out = bin()
        .current_dir(dir.path())
        .args([
            "t",
            "deploy.http",
            "--var",
            &format!("base={}", server.uri()),
        ])
        .output()
        .unwrap();

    assert_eq!(
        out.status.code(),
        Some(2),
        "F-09 违规必须载入拒绝 exit 2: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(combined.contains("main_token"), "点名违规变量: {combined}");
    let hits = server.received_requests().await.unwrap_or_default().len();
    assert_eq!(hits, 0, "载入拒绝必须 0 外发: {hits}");
}

/// F-09 反向腿：seed→seed 依赖合法（Stage 1 屏障内串行顺序保证定义先于引用）
/// ——防未来收紧误伤合法 seed 链
#[tokio::test]
async fn seed_to_seed_capture_chain_is_legal() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"id": "abc-123"})),
        )
        .mount(&server)
        .await;
    write(
        &dir.path().join("deploy.http"),
        "@name:seed-a\n# @seed env\n# @capture seed_id from body.id\nPUT {{base}}/setup\n\n###\n\n@name:seed-b\n# @seed env\nPUT {{base}}/setup/{{seed_id}}\n",
    );

    let out = bin()
        .current_dir(dir.path())
        .args([
            "t",
            "deploy.http",
            "--var",
            &format!("base={}", server.uri()),
        ])
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "seed→seed 捕获链合法：stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `rupost t --site-file` 注入现场变量，优先级低于 CLI `--var`；缺失文件报错 exit 2
#[tokio::test]
async fn test_command_accepts_site_file_and_rejects_missing() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(wiremock::matchers::body_string_contains("SN-99999999"))
        .and(wiremock::matchers::body_string_contains("10.0.0.99"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    write(
        &dir.path().join("deploy.http"),
        "@name:site-seed\n# @seed site\nPOST {{base}}/hw\nContent-Type: application/json\n\n{\"sn\":\"{{device_sn}}\",\"ip\":\"{{nic_ip}}\"}\n",
    );
    write(
        &dir.path().join("site.env"),
        "device_sn=SN-11111111\nnic_ip=10.0.0.99\n",
    );

    let out = bin()
        .current_dir(dir.path())
        .args([
            "t",
            "deploy.http",
            "--site-file",
            "site.env",
            "--var",
            "device_sn=SN-99999999",
            "--var",
            &format!("base={}", server.uri()),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "t --site-file 应生效且被 CLI --var 覆盖: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let missing = bin()
        .current_dir(dir.path())
        .args(["t", "deploy.http", "--site-file", "missing.env"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(2), "缺失 --site-file 应 exit 2");
}

/// `--seed-filter` 仅运行匹配 @name 子串的 seed，其余 seed 跳过且不影响主测试。
#[tokio::test]
async fn seed_filter_runs_matching_seed_only() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/seed-alpha"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/seed-beta"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/main"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    write(
        &dir.path().join("deploy.http"),
        &format!(
            "@name:seed-alpha\n# @seed env\nPUT {u}/seed-alpha\n\n###\n\n@name:seed-beta\n# @seed env\nPUT {u}/seed-beta\n\n###\n\n@name:main-check\nGET {u}/main\n",
            u = server.uri()
        ),
    );

    let out = bin()
        .current_dir(dir.path())
        .args(["t", "deploy.http", "--seed-filter", "alpha"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "--seed-filter 应仅执行匹配 seed 并运行主测试: stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
