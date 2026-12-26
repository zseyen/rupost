//! 进程终止信号（`SIGINT` / `SIGTERM`）监听与中断提示契约（N10 / #31）。
//!
//! 保持 ADR-006 三值业务退出码（`0 / 1 / 2`）不变；信号中断沿用 POSIX
//! `128 + signum` 惯例（`SIGINT` = 130，`SIGTERM` = 143），与
//! `install_broken_pipe_guard`（`SIGPIPE` = 141）同源。

/// `SIGINT` 标准退出码（`128 + 2`）。
pub const SIGINT_EXIT_CODE: i32 = 130;

/// `SIGTERM` 标准退出码（`128 + 15`）。
pub const SIGTERM_EXIT_CODE: i32 = 143;

/// 捕获到的进程终止信号语义描述。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminationSignal {
    pub name: &'static str,
    pub exit_code: i32,
}

impl TerminationSignal {
    pub const SIGINT: Self = Self {
        name: "SIGINT",
        exit_code: SIGINT_EXIT_CODE,
    };

    pub const SIGTERM: Self = Self {
        name: "SIGTERM",
        exit_code: SIGTERM_EXIT_CODE,
    };
}

/// 格式化信号中断单行提示文案（供入口层输出到 `stderr`）。
pub fn format_interrupted_notice(signal: TerminationSignal) -> String {
    format!(
        "[INTERRUPTED] Received {}; aborting without writing partial artifacts.",
        signal.name
    )
}

/// 等待进程级终止信号（Unix 同时监听 `SIGTERM` 与 `SIGINT`，非 Unix 监听 `ctrl_c`）。
///
/// 若系统信号处理器注册失败或信号流提前结束，则优雅回退或挂起，绝不 panic。
pub async fn wait_for_termination_signal() -> TerminationSignal {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        let term_res = signal(SignalKind::terminate());
        let int_res = signal(SignalKind::interrupt());

        match (term_res, int_res) {
            (Ok(mut term), Ok(mut int)) => {
                tokio::select! {
                    opt = term.recv() => {
                        if opt.is_some() {
                            TerminationSignal::SIGTERM
                        } else {
                            std::future::pending().await
                        }
                    }
                    opt = int.recv() => {
                        if opt.is_some() {
                            TerminationSignal::SIGINT
                        } else {
                            std::future::pending().await
                        }
                    }
                }
            }
            (Ok(mut term), Err(_)) => {
                if term.recv().await.is_some() {
                    TerminationSignal::SIGTERM
                } else {
                    std::future::pending().await
                }
            }
            (Err(_), Ok(mut int)) => {
                if int.recv().await.is_some() {
                    TerminationSignal::SIGINT
                } else {
                    std::future::pending().await
                }
            }
            (Err(_), Err(_)) => {
                if tokio::signal::ctrl_c().await.is_ok() {
                    TerminationSignal::SIGINT
                } else {
                    std::future::pending().await
                }
            }
        }
    }

    #[cfg(not(unix))]
    {
        if tokio::signal::ctrl_c().await.is_ok() {
            TerminationSignal::SIGINT
        } else {
            std::future::pending().await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_signal_exit_codes_match_posix_convention() {
        assert_eq!(SIGINT_EXIT_CODE, 130);
        assert_eq!(SIGTERM_EXIT_CODE, 143);
        assert_eq!(TerminationSignal::SIGINT.exit_code, 130);
        assert_eq!(TerminationSignal::SIGTERM.exit_code, 143);
    }

    #[test]
    fn test_format_interrupted_notice_contract() {
        assert_eq!(
            format_interrupted_notice(TerminationSignal::SIGTERM),
            "[INTERRUPTED] Received SIGTERM; aborting without writing partial artifacts."
        );
        assert_eq!(
            format_interrupted_notice(TerminationSignal::SIGINT),
            "[INTERRUPTED] Received SIGINT; aborting without writing partial artifacts."
        );
    }
}
