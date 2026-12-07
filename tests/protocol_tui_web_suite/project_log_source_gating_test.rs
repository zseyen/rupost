//! N-1 验收回修回归（W18 主干修复）：
//! ① 命名源自动接线——`rupost t` 无显式 `--log-source` 时，配置内命名源按序自动
//!    接线到失败条目（预算共享）；② 套件相邻配置发现——cwd 与套件目录分离时，
//!    套件目录上溯 rupost.toml 仍可发现；③ 项目源门控——无
//!    `--allow-project-log-sources` 时项目 [logs.sources.*] 不可见（默认拒执）。
//! 正反两腿均为黑盒（进程级），镜像走查 W18 的 deny/allow 断言。

use std::process::Command;
use std::time::Duration;

fn bin() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_rupost"));
    c.env(
        "RUPOST_HISTORY_DIR",
        std::env::temp_dir().join("rupost-w18-it"),
    );
    c
}

/// 夹具：base/repo/{suite.http, rupost.toml}；suite 必失败（连不上的端口）；
/// 命名源 = cmd:// touch 哨兵（cwd 继承 rupost 进程 → 哨兵落 base/）
fn fixture(base: &std::path::Path) -> std::path::PathBuf {
    let repo = base.join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    // 占住一个端口再释放 → 死端口
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = l.local_addr().unwrap().port();
    drop(l);
    std::fs::write(
        repo.join("suite.http"),
        format!("@name:boom\nGET http://127.0.0.1:{dead}/api/boom\n"),
    )
    .unwrap();
    std::fs::write(
        repo.join("rupost.toml"),
        "[logs.sources.sentinel]\nsource_type = \"cmd\"\nargv = [\"touch\", \"pwned.txt\"]\n",
    )
    .unwrap();
    repo
}

/// 正腿（W18 allow）：cwd=base（无 rupost.toml），套件在 repo/ 子目录——
/// 自动接线 + 套件相邻发现 → 哨兵创建；套件失败 rc 1
#[test]
fn allow_flag_auto_engages_named_sources_via_suite_adjacent_config() {
    let dir = tempfile::tempdir().unwrap();
    let repo = fixture(dir.path());

    let out = bin()
        .current_dir(dir.path())
        .args([
            "t",
            repo.join("suite.http").to_str().unwrap(),
            "--allow-project-log-sources",
        ])
        .output()
        .expect("run");
    assert_eq!(
        out.status.code(),
        Some(1),
        "套件失败 rc 1；stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let base_sentinel = dir.path().join("pwned.txt");
    let repo_sentinel = repo.join("pwned.txt");
    assert!(
        base_sentinel.exists() || repo_sentinel.exists(),
        "放行后命名源必须自动接线（哨兵创建）；stdout={}",
        String::from_utf8_lossy(&out.stdout)
    );
}

/// 反腿（W18 deny）：无旗标 → 项目源不可见（默认拒执），哨兵绝不创建
#[test]
fn without_flag_project_sources_are_invisible() {
    let dir = tempfile::tempdir().unwrap();
    let repo = fixture(dir.path());

    let out = bin()
        .current_dir(dir.path())
        .args(["t", repo.join("suite.http").to_str().unwrap()])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(1));
    assert!(
        !dir.path().join("pwned.txt").exists() && !repo.join("pwned.txt").exists(),
        "默认拒执：哨兵不得创建"
    );
}

/// 配置缺失不破坏取证关闭语义：无旗标 + 无 [logs] → 无抓取、rc 仍 1
#[test]
fn auto_engage_is_noop_without_configured_sources() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("plain");
    std::fs::create_dir_all(&repo).unwrap();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = l.local_addr().unwrap().port();
    drop(l);
    std::fs::write(
        repo.join("suite.http"),
        format!("@name:boom\nGET http://127.0.0.1:{dead}/x\n"),
    )
    .unwrap();

    let out = bin()
        .current_dir(dir.path())
        .args(["t", repo.join("suite.http").to_str().unwrap()])
        .output()
        .expect("run");
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("[logs]"),
        "无配置源时不得注入取证块: {stdout}"
    );
}

/// N-1 复跑定性腿：变量面同语义——套件相邻 rupost.toml 的 [environments] 必须
/// 压过祖先目录同名配置（复跑实证：cwd 链先行的间接祖先遮蔽套件自身配置，
/// base_url 解析到祖先端口 → 正向对照不可达）。基点目录放「诱饵」配置模拟祖先。
#[test]
fn suite_adjacent_config_shadows_ancestor_for_variables() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();

    // 诱饵（祖先）：dev base_url 指向死端口——若被误用，套件必失败
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = l.local_addr().unwrap().port();
    drop(l);
    std::fs::write(
        dir.path().join("rupost.toml"),
        format!("[environments.dev]\nbase_url = \"http://127.0.0.1:{dead}\"\n"),
    )
    .unwrap();

    // 微型 HTTP 靶场（std 线程，单响应 200）
    let srv = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let live = srv.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        if let Ok((mut sock, _)) = srv.accept() {
            let mut buf = [0u8; 1024];
            let _ = std::io::Read::read(&mut sock, &mut buf);
            let _ = std::io::Write::write_all(
                &mut sock,
                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
            );
        }
    });

    // 套件相邻（正确）：base_url 指向活端口
    std::fs::write(
        repo.join("rupost.toml"),
        format!("[environments.dev]\nbase_url = \"http://127.0.0.1:{live}\"\n"),
    )
    .unwrap();
    std::fs::write(
        repo.join("suite.http"),
        "@name:hit\n# @assert status == 200\nGET {{base_url}}/hit\n",
    )
    .unwrap();

    // cwd = base（祖先链可达）——套件必须用 repo/ 的配置命中活端口
    let out = bin()
        .current_dir(dir.path())
        .args(["t", repo.join("suite.http").to_str().unwrap(), "-e", "dev"])
        .output()
        .expect("run");
    assert!(
        out.status.success(),
        "套件相邻 [environments] 必须压过祖先配置：stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = server.join();
}

/// 防挂起护栏：本套件全部用例走进程级 + 死端口/单响应本地靶，无外网外发
#[allow(dead_code)]
fn timeout_hint() -> Duration {
    Duration::from_secs(30)
}
