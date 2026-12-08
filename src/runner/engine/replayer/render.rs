//! 快照重放终端呈现与复现指引（与网络执行逻辑解耦）。

use super::types::ReplayEntryResult;
use colored::Colorize;
use std::path::Path;
use std::time::Duration;

/// Issue #26：若重放的快照同目录存在 `repro.http`（复现包 v2），返回验修路径分流指引。
pub fn format_repro_hint(snapshot_path: &Path) -> Option<String> {
    let repro = snapshot_path.parent()?.join("repro.http");
    repro.is_file().then(|| {
        format!(
            "提示：rupost replay 按快照响应做基线 Diff；若要验证 Bug 已修复，请运行 `rupost t {}`",
            repro.display()
        )
    })
}

pub(super) fn print_suite_loaded(count: usize) {
    println!(
        "{} Loaded snapshot containing {} requests.",
        "[*]".bold().blue(),
        count
    );
}

pub(super) fn print_suite_banner(masking: Option<&str>, target_url: Option<&str>) {
    if masking == Some("secrets") {
        println!(
            "{} 该快照为脱敏形态（masking=secrets）：敏感值已替换为 [REDACTED]，body 比对与验签类结论按数据不完整降级",
            "[!]".bold().yellow()
        );
    }
    if let Some(target) = target_url {
        println!(
            "{} Overriding target URL base to: {}",
            "[*]".bold().blue(),
            target.green()
        );
    }
}

pub(super) fn print_entry_start(request_number: usize, method: &str, url: &str) {
    println!(
        "\n{} Replaying request #{} [{} {}]...",
        "[*]".bold().blue(),
        request_number,
        method.bold().magenta(),
        url
    );
}

pub(super) fn print_unexpected_response(mismatch_msg: &str) {
    println!(
        "  {} [✗] Unexpected response: {}",
        "[✗]".bold().red(),
        mismatch_msg
    );
}

pub(super) fn print_entry_outcome(
    expected_status: u16,
    actual_status: u16,
    status_matched: bool,
    truncated: bool,
    body_diff: Option<&str>,
    elapsed: Duration,
) {
    if truncated && status_matched {
        println!(
            "  {} Body 因录制时截断（body_truncated）不参与比对，仅锁定 status/headers",
            "[i]".yellow()
        );
    }
    if status_matched {
        println!(
            "  {} Status matched snapshot baseline: {} (in {:.2?})",
            "[✓]".bold().green(),
            actual_status.to_string().green(),
            elapsed
        );
    } else {
        println!(
            "  {} Status diff vs snapshot baseline: snapshot={}, target={}",
            "[✗]".bold().red(),
            expected_status.to_string().green(),
            actual_status.to_string().red()
        );
        if actual_status == 401 {
            println!(
                "  {} 疑似会话过期：录制的登录态/token 已失效——可先重放登录条目，或更新 cookie 文件（--cookie-file）/捕获变量（--var-state）后重录",
                "[i]".yellow()
            );
        }
    }
    if let Some(diff) = body_diff {
        println!("  {} Body mismatch: {}", "[✗]".bold().red(), diff);
    }
}

pub(super) fn print_verbose_body(redacted_body: &str) {
    println!("  ┌─ Replayed Response Body ──────────────────────────");
    println!("  │ {}", redacted_body);
    println!("  └──────────────────────────────────────────────────");
}

pub(super) fn print_transport_error(message: &str, matched_expected_failure: bool) {
    if matched_expected_failure {
        println!(
            "  {} [✓] Transport failure matched snapshot ({})",
            "[✓]".bold().green(),
            message
        );
    } else {
        println!("  {} Replay error: {}", "[✗]".bold().red(), message);
    }
}

pub(super) fn print_summary(
    total: usize,
    passed: usize,
    failed: usize,
    duration: Duration,
    entries: &[ReplayEntryResult],
    snapshot_path: &Path,
) {
    println!("\n{}", "─".repeat(50));
    println!(
        "{} Replay finished in {:.2?}",
        "[*]".bold().blue(),
        duration
    );
    println!(
        "  Total: {}, Passed: {}, Failed: {}",
        total,
        passed.to_string().green(),
        if failed > 0 {
            failed.to_string().red()
        } else {
            failed.to_string().normal()
        }
    );

    if failed > 0 {
        println!("  {}", "Failed entries:".bold().red());
        for e in entries.iter().filter(|e| !e.matched) {
            match (&e.error, e.actual_status) {
                (Some(err), _) => {
                    println!(
                        "   - #{} {} {} (error: {})",
                        e.request_number, e.method, e.url, err
                    );
                }
                (None, Some(_actual)) if e.body_diff.is_some() => {
                    println!(
                        "   - #{} {} {} (body: {})",
                        e.request_number,
                        e.method,
                        e.url,
                        e.body_diff.as_deref().unwrap_or_default()
                    );
                }
                (None, Some(actual)) => {
                    println!(
                        "   - #{} {} {} (snapshot expected {}, got {})",
                        e.request_number, e.method, e.url, e.expected_status, actual
                    );
                }
                (None, None) => {
                    println!(
                        "   - #{} {} {} (snapshot expected {}, got <no response>)",
                        e.request_number, e.method, e.url, e.expected_status
                    );
                }
            }
        }
        if let Some(hint) = format_repro_hint(snapshot_path) {
            println!("  {} {hint}", "[i]".yellow());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_repro_hint_detects_sibling_repro_http() {
        let dir = tempfile::tempdir().unwrap();
        let snap = dir.path().join("snapshot.json");
        std::fs::write(&snap, "{}").unwrap();
        assert!(format_repro_hint(&snap).is_none());

        let repro = dir.path().join("repro.http");
        std::fs::write(&repro, "GET http://example.com\n").unwrap();
        let hint = format_repro_hint(&snap).expect("should emit hint when repro.http exists");
        assert!(
            hint.contains("rupost t") && hint.contains("repro.http"),
            "{hint}"
        );
    }
}
