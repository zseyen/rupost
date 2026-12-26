//! N10 (#31): 进程收到 SIGTERM / SIGINT 时的中断提示、退出码与原子无半截工件契约。

#[cfg(unix)]
fn assert_interrupt_contract(signal_flag: &str, signal_name: &str, expected_code: i32) {
    use std::fs;
    use std::net::TcpListener;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};
    use tempfile::TempDir;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind local listener");
    let port = listener.local_addr().expect("local addr").port();
    let (connected_tx, connected_rx) = mpsc::channel();

    let server_handle = thread::spawn(move || {
        if let Ok((_stream, _addr)) = listener.accept() {
            let _ = connected_tx.send(());
            thread::sleep(Duration::from_secs(5));
        }
    });

    let dir = TempDir::new().expect("temp dir");
    let http_path = dir.path().join("slow.http");
    let inc_dir = dir.path().join("incident_out");
    let snap_file = dir.path().join("snapshot.json");
    fs::write(
        &http_path,
        format!("### Slow request\nGET http://127.0.0.1:{port}/slow\n\n@assert status == 200\n"),
    )
    .expect("write slow.http");

    let child = Command::new(env!("CARGO_BIN_EXE_rupost"))
        .args([
            "test",
            http_path.to_str().unwrap(),
            "--incident-out",
            inc_dir.to_str().unwrap(),
            "--save-snapshot",
            snap_file.to_str().unwrap(),
            "--no-history",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn rupost");

    let pid = child.id();
    connected_rx
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|_| panic!("server must receive request before sending {signal_name}"));

    let started = Instant::now();
    let kill_status = Command::new("kill")
        .args([signal_flag, &pid.to_string()])
        .status()
        .unwrap_or_else(|_| panic!("invoke kill {signal_flag}"));
    assert!(kill_status.success(), "kill {signal_flag} should succeed");

    let output = child.wait_with_output().expect("wait for rupost output");
    let elapsed = started.elapsed();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(
        output.status.code(),
        Some(expected_code),
        "{signal_name} must exit with {expected_code}, got {:?}; stderr={stderr}",
        output.status
    );
    assert!(
        stderr.contains("[INTERRUPTED]") && stderr.contains(signal_name),
        "stderr must contain [INTERRUPTED] and {signal_name}, got: {stderr}"
    );
    assert!(
        !inc_dir.exists(),
        "incident output dir must not be partially created"
    );
    assert!(
        !snap_file.exists(),
        "snapshot file must not be partially created"
    );
    assert!(
        elapsed < Duration::from_secs(3),
        "process should exit promptly after {signal_name}, took {elapsed:?}"
    );

    drop(server_handle);
}

#[cfg(unix)]
#[test]
fn test_sigterm_prints_interrupted_notice_exits_143_without_partial_artifacts() {
    assert_interrupt_contract("-TERM", "SIGTERM", 143);
}

#[cfg(unix)]
#[test]
fn test_sigint_prints_interrupted_notice_exits_130_without_partial_artifacts() {
    assert_interrupt_contract("-INT", "SIGINT", 130);
}
