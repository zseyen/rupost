//! M0 C1-3（02-architecture-and-tech-choices.md §2.3 Tier 2 · `cmd://`）：跨平台 {placeholder} 参数化命令源。
//!
//! 安全纪律：**无 shell**——推荐数组配置 `argv = ["...", "{request_id}"]`；
//! 单字符串速写经受控占位符替换后按空白切分（不识别引号嵌套套件，文档写明）。
//! 执行面 [`StdCommandRunner`]：10s 超时 + 进程组托管（复用
//! `platform::ProcessGroupGuard`，超时/Drop 组级强杀防孤儿）+ 2MB 流截断。

use crate::logs::sources::{CommandRunner, ProcessOutput};
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// 单次命令执行超时
pub const CMD_TIMEOUT_MS: u64 = 10_000;
/// stdout/stderr 流截断上限
pub const MAX_STREAM_BYTES: usize = 2 * 1024 * 1024;

/// 占位符替换（纯函数）：`{request_id}` / `{trace_id}` / `{path}` / `{since_secs}`
pub fn substitute_placeholders(template: &str, vars: &[(String, String)]) -> String {
    let mut out = template.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// 单字符串速写 → argv（受控空白切分，无 shell、无引号嵌套语义——文档写明）
pub fn split_command_line(line: &str) -> Vec<String> {
    line.split_whitespace().map(|s| s.to_string()).collect()
}

/// 真实执行器：std::process + 进程组托管 + 超时组杀 + 有界读取
pub struct StdCommandRunner;

impl StdCommandRunner {
    /// 有界读取：超过 [`MAX_STREAM_BYTES`] 即停（防日志洪泛撑爆内存）
    fn read_bounded(mut r: impl Read) -> std::io::Result<Vec<u8>> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let n = r.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            let take = n.min(MAX_STREAM_BYTES.saturating_sub(buf.len()));
            buf.extend_from_slice(&chunk[..take]);
            if buf.len() >= MAX_STREAM_BYTES {
                break;
            }
        }
        Ok(buf)
    }
}

impl CommandRunner for StdCommandRunner {
    fn run(
        &self,
        argv: &[String],
        env: &[(String, String)],
        timeout_ms: u64,
    ) -> std::io::Result<ProcessOutput> {
        let (program, args) = argv
            .split_first()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "argv 为空"))?;
        let mut command = Command::new(program);
        command.args(args).envs(env.iter().cloned());
        command.stdin(Stdio::null());
        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());
        // 进程组托管（Unix PGID；Windows 无独立进程组 API——超时路径 kill 主进程兜底）
        crate::platform::configure_process_group(&mut command);
        let mut child = command.spawn()?;
        // Guard Drop（含提前 return / panic）触发组级强杀——绑定存活至函数尾
        let _pg_guard = crate::platform::ProcessGroupGuard::new(Some(child.id()));

        let t0 = Instant::now();
        let deadline = Duration::from_millis(timeout_ms);
        loop {
            match child.try_wait()? {
                Some(status) => {
                    let mut stdout = Vec::new();
                    let mut stderr = Vec::new();
                    if let Some(mut o) = child.stdout.take() {
                        stdout = Self::read_bounded(&mut o)?;
                    }
                    if let Some(mut e) = child.stderr.take() {
                        stderr = Self::read_bounded(&mut e)?;
                    }
                    return Ok(ProcessOutput {
                        stdout,
                        stderr,
                        code: status.code(),
                    });
                }
                None if t0.elapsed() >= deadline => {
                    // 超时：Guard Drop 组级强杀；退出码 None（信号终止语义）
                    return Ok(ProcessOutput {
                        stdout: Vec::new(),
                        stderr: format!("命令超时（{timeout_ms}ms，进程组已终止）").into_bytes(),
                        code: None,
                    });
                }
                None => std::thread::sleep(Duration::from_millis(25)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 占位符替换表
    #[test]
    fn placeholder_substitution_table() {
        let vars = vec![
            ("request_id".to_string(), "rid-1".to_string()),
            ("path".to_string(), "/api/x".to_string()),
            ("since_secs".to_string(), "90".to_string()),
        ];
        assert_eq!(
            substitute_placeholders("journalctl -u app {request_id} {path} {since_secs}", &vars),
            "journalctl -u app rid-1 /api/x 90"
        );
        // 未知占位符原样保留（不静默吃掉——配置笔误可见）
        assert_eq!(
            substitute_placeholders("{unknown_key}", &vars),
            "{unknown_key}"
        );
    }

    /// 受控切分：无 shell、无引号嵌套（空白切分）
    #[test]
    fn controlled_split() {
        assert_eq!(
            split_command_line("journalctl -u app.service --since 90s"),
            vec!["journalctl", "-u", "app.service", "--since", "90s"]
        );
        assert!(split_command_line("").is_empty());
    }

    /// 真实执行器（echo/sleep）：stdout 有界、超时组杀、退出码透传
    #[test]
    fn std_runner_contract() {
        let out = StdCommandRunner
            .run(&["echo".to_string(), "rid-cmd-1".to_string()], &[], 5_000)
            .unwrap();
        assert_eq!(out.code, Some(0));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "rid-cmd-1");

        // sleep 超时 → code None + 超时注记（进程组杀）
        let out = StdCommandRunner
            .run(&["sleep".to_string(), "5".to_string()], &[], 300)
            .unwrap();
        assert_eq!(out.code, None);
        assert!(String::from_utf8_lossy(&out.stderr).contains("超时"));

        // 非零退出透传
        let out = StdCommandRunner
            .run(
                &["sh".to_string(), "-c".to_string(), "exit 3".to_string()],
                &[],
                5_000,
            )
            .unwrap();
        assert_eq!(out.code, Some(3));
    }
}
