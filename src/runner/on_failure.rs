//! DX-Debug R7：失败钩子与 trace 锚点协议（B0 确定性领域，零 AI 参与）。
//!
//! rupost 只负责给锚点：失败请求的 `trace-id`（按 Traceparent > X-Request-Id >
//! X-Trace-Id 优先级提取）经 `RUPOST_FAILED_*` 环境变量交给用户命令，服务端日志
//! 聚合展示委托用户管道（stern/k9s logs/...）——本模块绝不内建日志平台聚合。
//!
//! 钩子语义（DX-Debug PRD US-R7）：
//! - 每个失败请求触发一次，stderr/stdout 透传；
//! - 超时/非零退出/未检出 trace 头均不影响测试退出码（不阻塞 Fail-Fast），
//!   且均向 `TestResult.warnings` 追加可见提示（随报告/快照落盘可审计）。

use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

use crate::runner::types::TestResult;

/// trace 头候选，按 PRD US-R7 优先级排序（取首个命中；HeaderMap 键恒为小写）
pub const TRACE_HEADER_CANDIDATES: [&str; 3] = ["traceparent", "x-request-id", "x-trace-id"];

/// 钩子进程默认超时（挂起命令不得阻塞批次收尾；无 CLI 配置面，YAGNI）
pub const HOOK_TIMEOUT: Duration = Duration::from_secs(10);

/// 钩子执行结果（仅诊断提示用，不参与测试退出码）
pub struct HookOutcome {
    pub timed_out: bool,
    pub exit_success: bool,
    /// 钩子进程 stderr（由调用方透传，保持"rupost 不加_prefix"的原样语义）
    pub stderr: String,
    pub stdout: String,
}

/// B4（M0-Pre C1-0b）：失败钩子触发门控决策表——非交互（非 TTY，CI/Agent/管道）
/// 环境默认**不执行**外部命令，显式 `--allow-exec` 放行；交互终端行为不变。
/// （黑盒验收：哨兵文件门控 + 放行对照，见 tests_e2e/walkthrough `--phase m0-pre`。）
pub fn should_fire_on_failure(is_tty: bool, allow_exec: bool) -> bool {
    is_tty || allow_exec
}

/// 按优先级从响应头提取 trace 锚点；非可见 ASCII 值（如二进制帧）跳过继续找下一个候选
pub fn extract_trace_id(headers: &reqwest::header::HeaderMap) -> Option<String> {
    TRACE_HEADER_CANDIDATES.iter().find_map(|h| {
        headers
            .get(*h)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    })
}

/// 执行一次失败钩子：`sh -c <cmd>`（Windows 为 `cmd /C`），注入锚点环境变量。
/// 超时强制终结：unix 下钩子独占进程组，超时对**整组** SIGKILL——`sh -c 'tail -f x | grep y'`
/// 这类管道钩子的子孙进程一并清理（审查轮 P2：kill_on_drop 仅杀直接子 sh，孙进程成孤儿）。
pub async fn run_hook(
    cmd: &str,
    url: &str,
    status: Option<u16>,
    trace_id: Option<&str>,
    timeout: Duration,
) -> HookOutcome {
    let mut command = Command::new(shell());
    configure_shell_command(&mut command, cmd);
    // G13（M0-Pre C1-0b）：子进程环境白名单 SSOT（与插件 driver 同源）——钩子脚本
    // 不得继承父进程完整环境（防 RUPOST_AI_API_KEY / 云凭证等密钥面外泄），
    // 锚点变量经显式覆盖注入（shell 拼接策略与插件 argv 策略边界不混，仅共享环境白名单）
    let hook_env: Vec<(String, String)> = vec![
        ("RUPOST_FAILED_URL".to_string(), url.to_string()),
        (
            "RUPOST_FAILED_STATUS".to_string(),
            status.map(|s| s.to_string()).unwrap_or_default(),
        ),
        (
            "RUPOST_FAILED_TRACE_ID".to_string(),
            trace_id.unwrap_or_default().to_string(),
        ),
    ];
    crate::plugin::driver::apply_plugin_env(&mut command, &hook_env);
    command.kill_on_drop(true);
    command.stdin(Stdio::null());
    crate::platform::configure_process_group(command.as_std_mut());

    let spawned = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(child) = spawned else {
        return HookOutcome {
            timed_out: false,
            exit_success: false,
            stderr: String::new(),
            stdout: String::new(),
        };
    };
    // wait_with_output 会消费 child，先用 ProcessGroupGuard 托管 pid（超时或 Drop 自动组级强杀）
    let mut pg_guard = crate::platform::ProcessGroupGuard::new(child.id());

    match crate::platform::wait_with_timeout_and_cancel(child.wait_with_output(), timeout, None)
        .await
    {
        crate::platform::WaitOutcome::Completed(Ok(out)) => {
            pg_guard.disarm();
            HookOutcome {
                timed_out: false,
                exit_success: out.status.success(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            }
        }
        // 超时或取消：组级 SIGKILL 清理子孙进程
        crate::platform::WaitOutcome::TimedOut | crate::platform::WaitOutcome::Cancelled => {
            pg_guard.kill_now();
            HookOutcome {
                timed_out: true,
                exit_success: false,
                stderr: String::new(),
                stdout: String::new(),
            }
        }
        // 等待期 IO 错误（如管道早闭）：非超时，按失败处理
        crate::platform::WaitOutcome::Completed(Err(_)) => {
            pg_guard.disarm();
            HookOutcome {
                timed_out: false,
                exit_success: false,
                stderr: String::new(),
                stdout: String::new(),
            }
        }
    }
}

/// 对整个批次执行失败钩子环节（渲染前调用，使"无 trace 头"警告进入报告与 explain 上下文）。
/// 逐条串行触发保证输出确定性；钩子的任何失败只产生 stderr 提示，绝不改变退出码。
pub async fn fire_failure_hooks(
    batch_results: &mut [(std::path::PathBuf, Vec<TestResult>)],
    cmd: &str,
) {
    for (_, results) in batch_results.iter_mut() {
        for r in results.iter_mut() {
            if r.success || r.skipped {
                continue;
            }
            let trace_id = r
                .response
                .as_ref()
                .and_then(|resp| extract_trace_id(&resp.headers));
            // url 与报告/LLM 同一脱敏纪律（敏感 query 掩码，路径仍可用于日志定位）
            let safe_url = crate::security::redact::redact_url(&r.url);
            let outcome =
                run_hook(cmd, &safe_url, r.status, trace_id.as_deref(), HOOK_TIMEOUT).await;

            if trace_id.is_none() {
                r.warnings.push(
                    "未检测到 trace 头（Traceparent/X-Request-Id/X-Trace-Id），钩子仅暴露 url/status"
                        .to_string(),
                );
            }
            // stderr/stdout 一律并入 rupost 的 stderr 透传（PRD US-R7）：
            // --report json 的 stdout 是机器可读契约（保持纯净），钩子输出混入即毁
            eprint!("{}", outcome.stderr);
            eprint!("{}", outcome.stdout);
            // 钩子异常事实进 warnings（随报告/快照落盘可审计）——stderr 只有钩子
            // 自身输出的透传，rupost 自身判断不再裸 eprintln（#13 尾巴）
            if outcome.timed_out {
                r.warnings.push(format!(
                    "on-failure hook 超时（>{HOOK_TIMEOUT:?}，进程已杀）——清理动作可能未完成"
                ));
            } else if !outcome.exit_success {
                r.warnings
                    .push("on-failure hook 非零退出（测试退出码不受影响）".to_string());
            }
        }
    }
}

/// B4（M0-Pre C1-0b）决策表：非交互默认不执行；--allow-exec 或交互放行。
/// 反假守护：回退为恒真（删除门控）→ 非交互臂断言变红。
#[test]
fn test_should_fire_on_failure_decision_table() {
    // 非 TTY（CI / Agent / 管道）默认拒绝
    assert!(!should_fire_on_failure(false, false));
    // 显式放行不受交互性限制
    assert!(should_fire_on_failure(false, true));
    // 交互终端行为不变
    assert!(should_fire_on_failure(true, false));
    assert!(should_fire_on_failure(true, true));
}

/// G13（M0-Pre C1-0b）：钩子子进程环境白名单——`RUPOST_AI_API_KEY` 等父进程
/// 敏感变量不得继承；锚点变量（RUPOST_FAILED_*）与系统 allowlist（PATH）必须在场。
/// 反假守护：回退 run_hook 的 env_clear 白名单装配（改回继承全环境）→ 泄密断言变红。
#[tokio::test]
async fn test_run_hook_env_is_sanitized_and_anchors_present() {
    // SAFETY：单线程测试内进程级 env 突变（edition 2024）；泄漏探针变量
    unsafe {
        std::env::set_var("RUPOST_AI_API_KEY", "sk_leaky_probe_123");
    }
    let dir = tempfile::tempdir().unwrap();
    let out_path = dir.path().join("env.txt");
    let cmd = if cfg!(windows) {
        format!("set > \"{}\"", out_path.display())
    } else {
        format!("env > '{}'", out_path.display())
    };
    let outcome = run_hook(
        &cmd,
        "https://api.example.com/x",
        Some(500),
        Some("trace-42"),
        Duration::from_secs(5),
    )
    .await;
    assert!(outcome.exit_success, "hook must run: {}", outcome.stderr);

    let text = std::fs::read_to_string(&out_path).unwrap();
    assert!(
        !text.contains("sk_leaky_probe_123"),
        "AI key must not leak into hook env: {text}"
    );
    assert!(
        text.contains("RUPOST_FAILED_URL=https://api.example.com/x"),
        "anchor URL must be present: {text}"
    );
    assert!(text.contains("RUPOST_FAILED_STATUS=500"), "{text}");
    assert!(text.contains("RUPOST_FAILED_TRACE_ID=trace-42"), "{text}");
    assert!(
        text.lines()
            .any(|l| l.to_ascii_uppercase().starts_with("PATH=")),
        "system allowlist (PATH) retained: {text}"
    );
    // SAFETY：恢复探针变量
    unsafe {
        std::env::remove_var("RUPOST_AI_API_KEY");
    }
}

fn shell() -> &'static str {
    if cfg!(windows) { "cmd" } else { "sh" }
}

/// 为子进程注入 shell 执行参数：
/// - Unix：`sh -c <cmd>`（`-c` 后参数由 `execve` 原样透传给 `sh`）；
/// - Windows：`cmd /S /C "<cmd>"` 经 `raw_arg` 绕过 Rust CRT 的 `\"` 转义，
///   避免内部双引号（如重定向路径 `"C:\...\env.txt"`）被 `cmd.exe` 误判为非法字符。
#[cfg(windows)]
fn configure_shell_command(command: &mut Command, cmd: &str) {
    use std::os::windows::process::CommandExt;
    command.as_std_mut().raw_arg(format!("/S /C \"{cmd}\""));
}

#[cfg(not(windows))]
fn configure_shell_command(command: &mut Command, cmd: &str) {
    command.arg("-c").arg(cmd);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> reqwest::header::HeaderMap {
        let mut map = reqwest::header::HeaderMap::new();
        for (k, v) in pairs {
            map.insert(
                reqwest::header::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                reqwest::header::HeaderValue::from_str(v).unwrap(),
            );
        }
        map
    }

    #[test]
    fn test_extract_trace_id_empty_map_returns_none() {
        assert_eq!(extract_trace_id(&headers(&[])), None);
    }

    #[test]
    fn test_extract_trace_id_single_candidates() {
        let map = headers(&[("X-Request-Id", "req-42")]);
        assert_eq!(extract_trace_id(&map).as_deref(), Some("req-42"));

        let map = headers(&[("X-Trace-Id", "tr-7")]);
        assert_eq!(extract_trace_id(&map).as_deref(), Some("tr-7"));

        let map = headers(&[("Traceparent", "00-abc-def-01")]);
        assert_eq!(extract_trace_id(&map).as_deref(), Some("00-abc-def-01"));
    }

    #[test]
    fn test_extract_trace_id_priority_table() {
        // 决策表：三候选并存 → Traceparent 最优先；仅后两者 → X-Request-Id 先于 X-Trace-Id
        let map = headers(&[
            ("X-Trace-Id", "low"),
            ("X-Request-Id", "mid"),
            ("Traceparent", "high"),
        ]);
        assert_eq!(extract_trace_id(&map).as_deref(), Some("high"));

        let map = headers(&[("X-Trace-Id", "low"), ("X-Request-Id", "mid")]);
        assert_eq!(extract_trace_id(&map).as_deref(), Some("mid"));
    }

    #[test]
    fn test_extract_trace_id_skips_non_utf8_and_blank_values() {
        let mut map = reqwest::header::HeaderMap::new();
        map.insert(
            reqwest::header::HeaderName::from_static("traceparent"),
            reqwest::header::HeaderValue::from_bytes(&[0xFF, 0xFE]).unwrap(),
        );
        map.insert(
            reqwest::header::HeaderName::from_static("x-request-id"),
            reqwest::header::HeaderValue::from_static("   "),
        );
        map.insert(
            reqwest::header::HeaderName::from_static("x-trace-id"),
            reqwest::header::HeaderValue::from_static("fallback"),
        );
        assert_eq!(extract_trace_id(&map).as_deref(), Some("fallback"));
    }

    // 进程派生用例依赖 POSIX shell（sh -c）；windows CI 仅跑 extract 决策表
    #[cfg(unix)]
    #[tokio::test]
    async fn test_run_hook_injects_anchor_env_vars() {
        // 锚点经环境变量注入，由脚本自身回显验证（无网络、无文件）
        let out = run_hook(
            "printf 'url=%s status=%s trace=[%s]' \"$RUPOST_FAILED_URL\" \"$RUPOST_FAILED_STATUS\" \"$RUPOST_FAILED_TRACE_ID\"",
            "http://h/?token=x",
            Some(401),
            Some("00-abc-def-01"),
            Duration::from_secs(5),
        )
        .await;
        assert!(out.exit_success);
        assert!(out.stdout.contains("url=http://h/?token=x"));
        assert!(out.stdout.contains("status=401"));
        assert!(out.stdout.contains("trace=[00-abc-def-01]"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_run_hook_empty_trace_and_status() {
        let out = run_hook(
            "printf 'trace=[%s] status=[%s]' \"$RUPOST_FAILED_TRACE_ID\" \"$RUPOST_FAILED_STATUS\"",
            "http://h/",
            None,
            None,
            Duration::from_secs(5),
        )
        .await;
        assert!(out.stdout.contains("trace=[] status=[]"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_run_hook_captures_stderr_and_nonzero_exit() {
        let out = run_hook(
            "echo boom-from-hook >&2; exit 7",
            "http://h/",
            Some(500),
            None,
            Duration::from_secs(5),
        )
        .await;
        assert!(!out.exit_success);
        assert_eq!(out.stderr.trim(), "boom-from-hook");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_run_hook_times_out_and_kills() {
        let out = run_hook(
            "sleep 5",
            "http://h/",
            None,
            None,
            Duration::from_millis(150),
        )
        .await;
        // 超时必须如实上报（审查轮修复：timed_out 曾是永假的死分支）
        assert!(out.timed_out);
        assert!(!out.exit_success);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn test_run_hook_spawn_failure_is_not_a_crash() {
        // 不存在的 shell 不可能发生，但无效命令经 sh 返回非零即可；这里验证空命令不 panic
        let out = run_hook("", "http://h/", None, None, Duration::from_secs(2)).await;
        // sh -c "" 正常退出
        assert!(out.exit_success);
    }

    /// 审查轮 P2：超时必须终结整个进程组，而非只杀直接子 sh。
    /// `sleep N; true` 迫使 sh fork+wait（而非 exec 优化），sleep 是孙进程——
    /// 修复前它在 sh 被杀后成为 PPID=1 的孤儿继续存活。
    #[cfg(unix)]
    #[tokio::test]
    async fn test_run_hook_timeout_kills_grandchildren() {
        // 孙进程标记 = 唯一 sleep 时长（argv 精确 pgrep 命中）。不能用 `sleep 30 <marker>`
        // 附加参数形式——macOS BSD sleep 拒绝额外参数会立即报错退出，导致 fork 不发生
        let marker = "sleep 30.000123";
        let cmd = "sleep 30.000123; true";
        let out = run_hook(cmd, "http://h/", None, None, Duration::from_millis(200)).await;
        assert!(out.timed_out);

        // SIGKILL 投递与内核回收是异步的，留一点时间
        tokio::time::sleep(Duration::from_millis(300)).await;

        let survivors = std::process::Command::new("pgrep")
            .args(["-f", marker])
            .output()
            .expect("pgrep available on unix");
        let pids = String::from_utf8_lossy(&survivors.stdout);
        // pgrep 退出码 1 = 无匹配（期望）；0 = 仍有存活的孙进程
        assert!(
            pids.trim().is_empty(),
            "grandchild sleep leaked after timeout, surviving pids: {}",
            pids.trim()
        );
    }
}
