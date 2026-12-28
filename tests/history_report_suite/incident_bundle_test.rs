//! 故障复现包 MVP 守护（差异化执行计划 A3/A4，Phase 1 核心闭环）。
//!
//! 契约：失败运行 `rupost test --incident-out <不存在目录>` 产出三文件工件
//! （manifest.json / report.json / snapshot.json），强制脱敏（无原始凭据）、
//! snapshot 可被既有 `rupost replay` 直接消费；成功运行不建目录；
//! 目标路径已存在或为 symlink 时拒绝（exit 2）且不改动既有内容。
//!
//! 反假守护说明：实现落地后，删除"目标必须不存在"检查会使守护 3/4 变红
//! （目录被工件覆盖）；删除强制脱敏会使守护 1 的无泄漏断言变红。

use std::process::{Command, Output};
use tempfile::tempdir;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// 失败套件 fixture：携带 Bearer 凭据的请求，断言 status == 200 必然失败
const SECRET_TOKEN: &str = "sekrit-payment-token-abc123";

fn write_failing_fixture(dir: &std::path::Path, base: &str) {
    let suite = format!(
        r#"### charge payment
# @assert status == 200
POST {base}/charge
Authorization: Bearer {SECRET_TOKEN}
Content-Type: application/json

{{"amount":100,"currency":"USD"}}
"#
    );
    std::fs::write(dir.join("payments.http"), suite).unwrap();
}

fn write_green_fixture(dir: &std::path::Path, base: &str) {
    let suite = format!(
        r#"### health check
# @assert status == 200
GET {base}/ok
"#
    );
    std::fs::write(dir.join("ok.http"), suite).unwrap();
}

/// 挂载失败链路：精确 Bearer 匹配的 500（body 打标 declined-with-token，
/// 证明 token 确实随请求发出，使无泄漏断言非空转）+ 兜底 500
async fn mount_failing_charge(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/charge"))
        .and(header(
            "Authorization",
            format!("Bearer {SECRET_TOKEN}").as_str(),
        ))
        .respond_with(
            ResponseTemplate::new(500).set_body_string("payment-gateway: declined-with-token"),
        )
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/charge"))
        .respond_with(ResponseTemplate::new(500).set_body_string("unauthorized-request"))
        .mount(server)
        .await;
}

fn run_rupost(cwd: &std::path::Path, history: &std::path::Path, args: &[String]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rupost"));
    cmd.env("RUPOST_HISTORY_DIR", history)
        .current_dir(cwd)
        .args(args);
    cmd.output().expect("spawn rupost subprocess")
}

/// 主契约（A3/A4）：失败运行产出三文件复现包——退出 1、manifest 契约字段精确、
/// 任一文件无原始凭据（且请求确实携带过凭据）、snapshot 可被 replay 直接消费。
#[tokio::test]
async fn test_failed_run_emits_redacted_replayable_incident_bundle() {
    let server = MockServer::start().await;
    mount_failing_charge(&server).await;

    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let artifact_root = tempdir().unwrap();
    write_failing_fixture(workdir.path(), &server.uri());

    let incident_path = artifact_root.path().join("payment-failure");
    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "payments.http".into(),
            "--incident-out".into(),
            incident_path.to_string_lossy().into_owned(),
            "--mask-secret-value".into(),
            SECRET_TOKEN.into(),
        ],
    );

    assert_eq!(
        out.status.code(),
        Some(1),
        "failing suite must exit 1, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // 核心三文件 + M2 repro.http 齐全
    assert!(
        incident_path.is_dir(),
        "incident bundle dir must be created"
    );
    let manifest_path = incident_path.join("manifest.json");
    let report_path = incident_path.join("report.json");
    let snapshot_path = incident_path.join("snapshot.json");
    let repro_path = incident_path.join("repro.http");
    for f in [&manifest_path, &report_path, &snapshot_path, &repro_path] {
        assert!(f.is_file(), "incident artifact missing: {}", f.display());
    }

    // manifest 契约字段精确匹配（Incident schema 1.0；不写绝对工作目录）
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest_path).unwrap()).unwrap();
    assert_eq!(manifest["schema_version"], "1.0", "manifest: {manifest}");
    assert_eq!(manifest["masking"], "secrets", "manifest: {manifest}");
    assert_eq!(
        manifest["artifacts"],
        serde_json::json!(["manifest.json", "report.json", "snapshot.json"]),
        "manifest: {manifest}"
    );
    assert_eq!(manifest["repro_file"], "repro.http", "manifest: {manifest}");
    assert_eq!(manifest["total"], 1, "manifest: {manifest}");
    assert_eq!(manifest["failed"], 1, "manifest: {manifest}");
    assert_eq!(manifest["skipped"], 0, "manifest: {manifest}");
    assert!(manifest["environment"].is_null(), "manifest: {manifest}");
    assert!(manifest["created_at"].is_string(), "manifest: {manifest}");
    assert_eq!(
        manifest["source_paths"],
        serde_json::json!(["payments.http"]),
        "manifest source_paths must be relative, no absolute workdir: {manifest}"
    );
    assert!(
        manifest["max_snapshot_body_bytes"].is_u64(),
        "manifest: {manifest}"
    );

    // WP-R6 / M2：digests 含 report.json、snapshot.json 与 repro.http（manifest 不自表）、独立哈希一致
    let digests = manifest["artifact_digests"].as_array().unwrap();
    assert_eq!(digests.len(), 3, "manifest: {manifest}");
    assert!(
        digests.iter().all(|d| d["file"] != "manifest.json"),
        "manifest 不入表: {manifest}"
    );
    // 每个工件独立哈希比对（审查修正：report.json 与 repro.http 均独立验证）
    for (file, path) in [
        ("snapshot.json", &snapshot_path),
        ("report.json", &report_path),
        ("repro.http", &repro_path),
    ] {
        let entry = digests
            .iter()
            .find(|d| d["file"] == file)
            .unwrap_or_else(|| panic!("{file} digest 必在"));
        let raw = std::fs::read(path).unwrap();
        use sha2::{Digest, Sha256};
        let expect: String = Sha256::digest(&raw)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(entry["sha256"], expect, "{file} 独立哈希必须一致");
        assert_eq!(entry["bytes"], raw.len() as u64, "{file} bytes 必须一致");
    }

    // 非空转前提：响应片段证明请求确实携带过 token（精确 Bearer mock 命中标记）
    let report_bytes = std::fs::read(&report_path).unwrap();
    let report_str = String::from_utf8_lossy(&report_bytes);
    assert!(
        report_str.contains("declined-with-token"),
        "report must prove the request carried the token (exact-Bearer mock hit): {report_str}"
    );

    // A3：任一工件文件（含 repro.http）都不得含原始凭据
    for f in [&manifest_path, &report_path, &snapshot_path, &repro_path] {
        let content = std::fs::read(f).unwrap();
        let content = String::from_utf8_lossy(&content);
        assert!(
            !content.contains(SECRET_TOKEN),
            "raw secret leaked into {}: {content}",
            f.display()
        );
    }

    // A4（N16/AF-3c fail-closed）：无回填线索的掩码快照 → 重放发送前拦截（exit 2），
    // 字面 [REDACTED] 绝不发往靶场——旧语义透传掩码值"复现同类失败"，实为把掩码
    // 字面量发给服务端的脏写路径；错误必须指明重录路径而非 --var 死路
    let replay = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "r".into(),
            snapshot_path.to_string_lossy().into_owned(),
            "--target".into(),
            server.uri(),
        ],
    );
    let replay_stdout = String::from_utf8_lossy(&replay.stdout);
    let replay_stderr = String::from_utf8_lossy(&replay.stderr);
    assert!(
        replay_stdout.contains("Loaded snapshot containing"),
        "replay must consume the incident snapshot directly: {replay_stdout}"
    );
    assert_eq!(
        replay.status.code(),
        Some(2),
        "hint-less redacted snapshot must be blocked pre-send: stdout {replay_stdout} stderr {replay_stderr}"
    );
    assert!(
        replay_stderr.contains("快照无回填线索"),
        "错误必须给出重录路径: {replay_stderr}"
    );
}

/// 成功对照：全绿运行即使给了 --incident-out 也不创建目标目录（exit 0）。
#[tokio::test]
async fn test_green_run_creates_no_incident_directory() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ok"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let artifact_root = tempdir().unwrap();
    write_green_fixture(workdir.path(), &server.uri());

    let incident_path = artifact_root.path().join("should-not-exist");
    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "ok.http".into(),
            "--incident-out".into(),
            incident_path.to_string_lossy().into_owned(),
        ],
    );

    assert!(
        out.status.success(),
        "green suite must exit 0, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !incident_path.exists(),
        "green run must not create the incident directory"
    );
}

/// 路径保护：目标目录已存在时命令必须失败（exit 2），且既有内容一个字节都不能动。
#[tokio::test]
async fn test_incident_out_refuses_existing_directory_and_preserves_content() {
    let server = MockServer::start().await;
    mount_failing_charge(&server).await;

    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let artifact_root = tempdir().unwrap();
    write_failing_fixture(workdir.path(), &server.uri());

    let incident_path = artifact_root.path().join("existing");
    std::fs::create_dir(&incident_path).unwrap();
    let sentinel = incident_path.join("sentinel.txt");
    std::fs::write(&sentinel, "do-not-touch").unwrap();

    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "payments.http".into(),
            "--incident-out".into(),
            incident_path.to_string_lossy().into_owned(),
            "--mask-secret-value".into(),
            SECRET_TOKEN.into(),
        ],
    );

    assert_eq!(
        out.status.code(),
        Some(2),
        "refusal to overwrite an existing incident dir must exit 2 (artifact contract), stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&sentinel).unwrap(),
        "do-not-touch",
        "existing dir content must be preserved byte-for-byte"
    );
    for f in ["manifest.json", "report.json", "snapshot.json"] {
        assert!(
            !incident_path.join(f).exists(),
            "no artifact may be written into the refused target"
        );
    }
}

/// 路径保护（Unix）：目标为符号链接时必须拒绝，链接背后的真实目录不得被改动。
#[cfg(unix)]
#[tokio::test]
async fn test_incident_out_refuses_symlink_target() {
    let server = MockServer::start().await;
    mount_failing_charge(&server).await;

    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let artifact_root = tempdir().unwrap();
    write_failing_fixture(workdir.path(), &server.uri());

    let real_dir = artifact_root.path().join("real-dir");
    std::fs::create_dir(&real_dir).unwrap();
    let sentinel = real_dir.join("sentinel.txt");
    std::fs::write(&sentinel, "do-not-touch").unwrap();

    let link_path = artifact_root.path().join("incident-link");
    std::os::unix::fs::symlink(&real_dir, &link_path).unwrap();

    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "payments.http".into(),
            "--incident-out".into(),
            link_path.to_string_lossy().into_owned(),
            "--mask-secret-value".into(),
            SECRET_TOKEN.into(),
        ],
    );

    assert_eq!(
        out.status.code(),
        Some(2),
        "symlink target must be refused with exit 2, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&sentinel).unwrap(),
        "do-not-touch",
        "symlinked real dir content must be preserved"
    );
    for f in ["manifest.json", "report.json", "snapshot.json"] {
        assert!(
            !real_dir.join(f).exists(),
            "no artifact may be written through the symlink"
        );
    }
}

/// 回归（问题 1）：当失败响应体的非敏感键、错误信息或断言实际值中回显了
/// `--mask-secret-value` 指定的凭据时，manifest/report/snapshot 三文件均不得泄漏原文。
#[tokio::test]
async fn test_incident_bundle_redacts_explicit_secret_value_in_report_body_and_assertions() {
    let server = MockServer::start().await;
    let echoed_secret = "custom-opaque-secret-998877";
    Mock::given(method("POST"))
        .and(path("/echo-fail"))
        .respond_with(
            ResponseTemplate::new(500)
                .set_body_string(format!(r#"{{"gateway_echo":"{echoed_secret}"}}"#)),
        )
        .mount(&server)
        .await;

    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let artifact_root = tempdir().unwrap();
    let suite = format!(
        r#"### echo failure
# @assert status == 200
# @assert body.gateway_echo == "ok"
POST {}/echo-fail
Content-Type: application/json

{{"payload":"{echoed_secret}"}}
"#,
        server.uri()
    );
    std::fs::write(workdir.path().join("echo.http"), suite).unwrap();

    let incident_path = artifact_root.path().join("echo-failure");
    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "echo.http".into(),
            "--incident-out".into(),
            incident_path.to_string_lossy().into_owned(),
            "--mask-secret-value".into(),
            echoed_secret.into(),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "failing suite must exit 1, stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    for name in ["manifest.json", "report.json", "snapshot.json"] {
        let content = std::fs::read_to_string(incident_path.join(name)).unwrap();
        assert!(
            !content.contains(echoed_secret),
            "explicit secret value leaked into {name}: {content}"
        );
    }
}

/// WP-R3（缺口 3）：--env 必须贯通到 manifest.environment 与 snapshot.environment。
/// 反假守护：把 src/cli/suite_presenter.rs 中传给 create_incident_bundle 的
/// options.env.as_deref() 临时改为 None，本测试必须稳定变红；验证后恢复。
#[tokio::test]
async fn test_incident_manifest_carries_env_from_cli_flag() {
    let server = MockServer::start().await;
    mount_failing_charge(&server).await;

    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let artifact_root = tempdir().unwrap();
    write_failing_fixture(workdir.path(), &server.uri());
    // --env 需要可解析的环境名：最小 rupost.toml 声明 staging
    std::fs::write(
        workdir.path().join("rupost.toml"),
        format!("[environments.staging]\nbase_url = \"{}\"\n", server.uri()),
    )
    .unwrap();

    let incident_path = artifact_root.path().join("with-env");
    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "payments.http".into(),
            "--env".into(),
            "staging".into(),
            "--incident-out".into(),
            incident_path.to_string_lossy().into_owned(),
            "--mask-secret-value".into(),
            SECRET_TOKEN.into(),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let manifest_bytes = std::fs::read(incident_path.join("manifest.json")).unwrap();
    let manifest: serde_json::Value = serde_json::from_slice(&manifest_bytes).unwrap();
    assert_eq!(manifest["environment"], "staging", "manifest: {manifest}");

    let snap_bytes = std::fs::read(incident_path.join("snapshot.json")).unwrap();
    let snap: serde_json::Value = serde_json::from_slice(&snap_bytes).unwrap();
    assert_eq!(snap["environment"], "staging");
}

/// #45：repro.http 保留原始断言；服务端未修复时重跑必须失败。
#[tokio::test]
async fn test_repro_http_keeps_original_assertions() {
    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/a"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"name":"one"}"#))
        .mount(&server)
        .await;
    std::fs::write(
        workdir.path().join("a.http"),
        format!(
            "GET {}/a\n@assert body.name == \"expected\"\n",
            server.uri()
        ),
    )
    .unwrap();

    let incident = workdir.path().join("inc");
    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "a.http".into(),
            "--incident-out".into(),
            incident.to_string_lossy().into_owned(),
            "--no-history".into(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let repro = std::fs::read_to_string(incident.join("repro.http")).unwrap();
    assert!(
        repro.contains("body.name == \"expected\""),
        "repro.http must keep original assertion: {repro}"
    );

    let rerun = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            incident.join("repro.http").to_string_lossy().into_owned(),
            "--no-history".into(),
            "--strict-vars".into(),
        ],
    );
    assert_eq!(
        rerun.status.code(),
        Some(1),
        "unfixed service must still fail: stdout {} stderr {}",
        String::from_utf8_lossy(&rerun.stdout),
        String::from_utf8_lossy(&rerun.stderr)
    );
}

/// replay 回填名与 repro 捕获名对齐到原始占位符 `tok`。
#[tokio::test]
async fn test_repro_and_replay_share_original_placeholder_name() {
    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/login"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"token":"tok-live-abc"}"#))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/profile"))
        .and(header("Authorization", "Bearer tok-live-abc"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"name":"lee"}"#))
        .mount(&server)
        .await;
    std::fs::write(
        workdir.path().join("auth.http"),
        format!(
            "### login\n# @capture token from body.token\nPOST {}/login\n\n### profile\n# @assert body.name == \"expected\"\nGET {}/profile\nAuthorization: Bearer {{{{tok}}}}\n",
            server.uri(),
            server.uri()
        ),
    )
    .unwrap();

    let incident = workdir.path().join("inc-tok");
    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "auth.http".into(),
            "--var".into(),
            "tok=tok-live-abc".into(),
            "--incident-out".into(),
            incident.to_string_lossy().into_owned(),
            "--no-history".into(),
        ],
    );
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let repro = std::fs::read_to_string(incident.join("repro.http")).unwrap();
    assert!(
        repro.contains("@capture tok from body.token") && repro.contains("{{tok}}"),
        "repro must keep original placeholder tok: {repro}"
    );

    let replay = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "replay".into(),
            incident.to_string_lossy().into_owned(),
            "--target".into(),
            server.uri(),
        ],
    );
    let replay_err = String::from_utf8_lossy(&replay.stderr);
    assert!(
        replay_err.contains("tok"),
        "replay must ask for tok: {replay_err}"
    );
}

/// 未回填 `{{repro_*}}` 时不得按字面量外发并假通过。
#[tokio::test]
async fn test_unfilled_repro_vars_cannot_false_pass() {
    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/login"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"ok":true}"#))
        .mount(&server)
        .await;
    std::fs::write(
        workdir.path().join("pay.http"),
        format!(
            "POST {}/login\nAuthorization: Bearer demo-secret-token-xyz\nContent-Type: application/json\n\n{{\"amount\":1}}\n@assert status == 200\n@assert body.ok == false\n",
            server.uri()
        ),
    )
    .unwrap();

    let incident = workdir.path().join("inc-repro-var");
    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "pay.http".into(),
            "--incident-out".into(),
            incident.to_string_lossy().into_owned(),
            "--no-history".into(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let repro = std::fs::read_to_string(incident.join("repro.http")).unwrap();
    assert!(
        repro.contains("{{repro_authorization}}"),
        "repro should templatize Authorization: {repro}"
    );

    let rerun = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            incident.join("repro.http").to_string_lossy().into_owned(),
            "--var".into(),
            format!("base_url={}", server.uri()),
            "--no-history".into(),
        ],
    );
    let stdout = String::from_utf8_lossy(&rerun.stdout);
    assert_ne!(
        rerun.status.code(),
        Some(0),
        "unfilled repro vars must not pass: {stdout}"
    );
    assert!(
        stdout.contains("复现包变量未回填") && stdout.contains("repro_authorization"),
        "must name the missing repro var: {stdout}"
    );
}

/// 插值进非敏感字段断言的凭据不得以明文进入 repro.http。
#[tokio::test]
async fn test_repro_http_does_not_leak_interpolated_assertion_secret() {
    let workdir = tempdir().unwrap();
    let history = tempdir().unwrap();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/a"))
        .respond_with(ResponseTemplate::new(200).set_body_string(r#"{"msg":"nope"}"#))
        .mount(&server)
        .await;
    let secret = "live-secret-token-xyz";
    std::fs::write(
        workdir.path().join("a.http"),
        format!(
            "GET {}/a\nAuthorization: Bearer {secret}\n\n@assert status == 500\n@assert body.msg == \"{{{{tok}}}}\"\n",
            server.uri()
        ),
    )
    .unwrap();

    let incident = workdir.path().join("inc-assert-secret");
    let out = run_rupost(
        workdir.path(),
        history.path(),
        &[
            "t".into(),
            "a.http".into(),
            "--var".into(),
            format!("tok={secret}"),
            "--incident-out".into(),
            incident.to_string_lossy().into_owned(),
            "--no-history".into(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let repro = std::fs::read_to_string(incident.join("repro.http")).unwrap();
    assert!(
        !repro.contains(secret),
        "interpolated assertion secret leaked into repro.http: {repro}"
    );
    assert!(
        repro.contains("body.msg == \"{{tok}}\""),
        "repro.http must keep the original assertion placeholder: {repro}"
    );
}
