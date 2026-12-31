//! N10 (#31): 进程收到 SIGTERM / SIGINT 时由 OS 原生终止，不写入半截复现包或快照工件。

#[cfg(unix)]
fn assert_interrupt_contract(kill_flag: &str, signal_name: &str, expected_signal: i32) {
    use std::fs;
    use std::net::TcpListener;
    use std::os::unix::process::ExitStatusExt;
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
        .expect("server must receive request before sending signal");

    let started = Instant::now();
    let kill_status = Command::new("kill")
        .args([kill_flag, &pid.to_string()])
        .status()
        .expect("invoke kill");
    assert!(kill_status.success(), "kill {kill_flag} should succeed");

    let output = child.wait_with_output().expect("wait for rupost output");
    let elapsed = started.elapsed();

    assert!(
        !output.status.success(),
        "{signal_name} must terminate process with non-success status"
    );
    assert_eq!(
        output.status.signal(),
        Some(expected_signal),
        "{signal_name} must terminate natively via signal {expected_signal}, got {:?}",
        output.status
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
fn test_sigterm_terminates_natively_without_partial_artifacts() {
    assert_interrupt_contract("-TERM", "SIGTERM", 15);
}

#[cfg(unix)]
#[test]
fn test_sigint_terminates_natively_without_partial_artifacts() {
    assert_interrupt_contract("-INT", "SIGINT", 2);
}
