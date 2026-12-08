//! M0 C1-3（02-architecture-and-tech-choices.md §2.3 Tier 2 · `cmd://`）：跨平台 {placeholder} 参数化命令源。
//!
//! 安全纪律：**无 shell**——推荐数组配置 `argv = ["...", "{request_id}"]`；
//! 单字符串速写经受控占位符替换后按空白切分（不识别引号嵌套套件，文档写明）。
//! 执行面 [`StdCommandRunner`]：10s 超时 + 进程组托管（复用
//! `platform::ProcessGroupGuard`，超时/Drop 组级强杀防孤儿）+ 2MB 流截断；
//! stdout/stderr 读线程与 wait 并发 + 增量共享缓冲（N15：先 wait 后读会让写满
//! 管道缓冲的子进程永久阻塞，64KiB 以上输出必超时；超时/清场路径不等待 EOF，
//! 保证任何平台、任何管道持有形态下都有界返回）。

use crate::logs::sources::{CommandRunner, ProcessOutput};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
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
    /// 子进程退出后等 EOF 的宽限：EOF 本应立即到达；超过宽限说明管道被未退出的
    /// 持有方占用（`cmd &` 泄漏、包装脚本）——病理形态，快速清场而非耗尽超时预算
    const EOF_GRACE: Duration = Duration::from_millis(250);
    /// 组杀后管道关闭的沉降窗（SIGKILL → EOF 亚毫秒级；Windows 组杀为 no-op，
    /// 到期后直接快照已读字节返回，与旧版「泄漏子进程」同级且不再悬挂）
    const KILL_SETTLE: Duration = Duration::from_millis(100);

    /// 组杀 + 有限收割。Unix 上 SIGKILL 立即生效；非 Unix [`crate::platform`] 无组杀
    /// API，kill 为 no-op——因此收割必须 try_wait 有界重试，绝不无界 `wait()`
    fn kill_and_reap(
        pg_guard: &mut crate::platform::ProcessGroupGuard,
        child: &mut std::process::Child,
    ) {
        pg_guard.kill_now();
        for _ in 0..20 {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => return, // 收割失败不致命：EOF 由进程死亡触发，与 reap 无关
            }
        }
    }
}

/// 单流增量捕获：读线程持续读入共享缓冲（累积至 [`MAX_STREAM_BYTES`] 为止，
/// 超限后继续读但丢弃——读侧停摆会让写方阻塞在 write()，即 N15 的死锁面），
/// EOF 或读错误置 `done`。主线程任意时刻可**无阻塞**快照，超时/清场路径
/// 因此永远不必等待 EOF。
struct StreamCapture {
    data: Arc<Mutex<Vec<u8>>>,
    done: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
}

impl StreamCapture {
    fn spawn<R: Read + Send + 'static>(pipe: Option<R>) -> Self {
        let capture = Self {
            data: Arc::new(Mutex::new(Vec::new())),
            done: Arc::new(AtomicBool::new(false)),
            failed: Arc::new(AtomicBool::new(false)),
        };
        let Some(mut pipe) = pipe else {
            capture.done.store(true, Ordering::Relaxed);
            return capture;
        };
        let (data, done, failed) = (
            capture.data.clone(),
            capture.done.clone(),
            capture.failed.clone(),
        );
        std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => break, // EOF
                    Ok(n) => {
                        let mut buf = data.lock().unwrap_or_else(|p| p.into_inner());
                        // 截断语义：超限数据丢弃（take=0），读取继续直到 EOF
                        let take = n.min(MAX_STREAM_BYTES.saturating_sub(buf.len()));
                        buf.extend_from_slice(&chunk[..take]);
                    }
                    Err(_) => {
                        // 管道读错误（罕见）：标记失败，成功路径向上传播为 Err
                        failed.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            }
            done.store(true, Ordering::Relaxed);
        });
        capture
    }

    /// EOF 等待有预算；超预算返回 false（管道被未退出方持有——由调用方组杀清场）
    fn wait_eof(&self, budget: Duration) -> bool {
        let t0 = Instant::now();
        while !self.done.load(Ordering::Relaxed) {
            if t0.elapsed() >= budget {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    fn snapshot(&self) -> Vec<u8> {
        self.data.lock().unwrap_or_else(|p| p.into_inner()).clone()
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
        let mut pg_guard = crate::platform::ProcessGroupGuard::new(Some(child.id()));

        // N15：读线程与 wait 并发——若等子进程退出后再读，写满 64KiB 管道缓冲
        // 的子进程会阻塞在 write() 永不退出，只能靠超时组杀收场
        let stdout_pipe = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("stdout 管道缺失"))?;
        let stderr_pipe = child
            .stderr
            .take()
            .ok_or_else(|| std::io::Error::other("stderr 管道缺失"))?;
        let stdout_cap = StreamCapture::spawn(Some(stdout_pipe));
        let stderr_cap = StreamCapture::spawn(Some(stderr_pipe));

        let t0 = Instant::now();
        let deadline = Duration::from_millis(timeout_ms);
        loop {
            match child.try_wait()? {
                Some(status) => {
                    // 子进程已退出：EOF 通常立即到达；超宽限 = 管道被未退出方持有，
                    // 组杀清场（ESRCH 无害）后快照，退出码不受影响（先于 kill 已捕获）
                    for cap in [&stdout_cap, &stderr_cap] {
                        if !cap.wait_eof(Self::EOF_GRACE) {
                            Self::kill_and_reap(&mut pg_guard, &mut child);
                            cap.wait_eof(Self::KILL_SETTLE);
                        }
                    }
                    if stdout_cap.failed.load(Ordering::Relaxed)
                        || stderr_cap.failed.load(Ordering::Relaxed)
                    {
                        return Err(std::io::Error::other("cmd:// 输出流读取失败"));
                    }
                    return Ok(ProcessOutput {
                        stdout: stdout_cap.snapshot(),
                        stderr: stderr_cap.snapshot(),
                        code: status.code(),
                    });
                }
                None if t0.elapsed() >= deadline => {
                    // 超时：组杀清场，不等待 EOF 直接快照已读字节（任何平台有界返回）
                    Self::kill_and_reap(&mut pg_guard, &mut child);
                    stdout_cap.wait_eof(Self::KILL_SETTLE);
                    stderr_cap.wait_eof(Self::KILL_SETTLE);
                    let stdout = stdout_cap.snapshot();
                    let stderr = stderr_cap.snapshot();
                    let read_total = stdout.len() + stderr.len();
                    return Ok(ProcessOutput {
                        stdout,
                        stderr: format!(
                            "命令超时（{timeout_ms}ms，进程组已终止；已读取 {read_total} 字节）"
                        )
                        .into_bytes(),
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

    /// N15 回归锁（外部 repro `cmd_source_pipe_deadlock` 阈值）：stdout 超过 64KiB
    /// 管道缓冲不得死锁到超时——「先 wait 后读」下子进程阻塞在 write()，
    /// 实测 65547 字节即触发超时组杀（code=None）
    #[test]
    fn std_runner_large_stdout_no_deadlock() {
        let t0 = std::time::Instant::now();
        // 256KiB：> 64KiB 管道缓冲、< 2MiB 截断上限 → 应完整返回且退出码真实
        let out = StdCommandRunner
            .run(
                &[
                    "sh".to_string(),
                    "-c".to_string(),
                    "yes x | head -c 262144".to_string(),
                ],
                &[],
                5_000,
            )
            .unwrap();
        assert_eq!(out.code, Some(0));
        assert_eq!(out.stdout.len(), 262144);
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(4),
            "必须在远小于超时窗的时间内返回，实际 {:?}",
            t0.elapsed()
        );
    }

    /// 超时路径诊断增强：错误信息附带已读取字节数（区分「没输出」与「读不动」）
    #[test]
    fn std_runner_timeout_reports_bytes_read() {
        // Windows 下 MSYS2 sh 派生 `yes | head` 管道冷启动可能超过 300ms，
        // 给足输出窗口同时拉长 sleep，保证稳定捕获 262144 字节后再命中超时
        let timeout_ms = if cfg!(windows) { 2_000 } else { 300 };
        let out = StdCommandRunner
            .run(
                &[
                    "sh".to_string(),
                    "-c".to_string(),
                    "yes x | head -c 262144; sleep 10".to_string(),
                ],
                &[],
                timeout_ms,
            )
            .unwrap();
        assert_eq!(out.code, None);
        let msg = String::from_utf8_lossy(&out.stderr);
        assert!(msg.contains("超时"));
        assert!(msg.contains("262144"), "超时信息应附带已读取字节数: {msg}");
    }

    /// 管道持有者清场（F2 有界性回归锁）：子进程秒退但后台 sleep 继续持有 stdout——
    /// EOF 宽限到期即组杀清场、真实退出码不受影响；修复前该形态在「先 wait 后读」
    /// 与「无界 join」下都会永久悬挂（确定性红，表现为整个测试套件挂死）
    #[test]
    fn std_runner_orphan_pipe_holder_bounded() {
        let t0 = std::time::Instant::now();
        let out = StdCommandRunner
            .run(
                &[
                    "sh".to_string(),
                    "-c".to_string(),
                    "echo done; sleep 30 &".to_string(),
                ],
                &[],
                5_000,
            )
            .unwrap();
        assert_eq!(out.code, Some(0));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "done");
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(2),
            "持有者必须在 EOF 宽限后被清场，实际 {:?}",
            t0.elapsed()
        );
    }
}
