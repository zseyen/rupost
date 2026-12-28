mod cli;

use rupost::platform::{format_interrupted_notice, wait_for_termination_signal};
use rupost::{Result, RupostError};
use std::io::{self, Write};

#[tokio::main]
async fn main() -> Result<()> {
    // 初始化 Rustls 默认 CryptoProvider 解决 wss:// 协议协商崩溃问题
    let _ = rustls::crypto::ring::default_provider().install_default();

    // 初始化日志系统
    rupost::logger::init_logger();

    // KI-4：stdout 被下游提前关闭（| head）时静默退出（141），不 panic(101)
    rupost::install_broken_pipe_guard();

    // 先同步解析命令行（clap 参数错误维持自身 exit 2，避免提前挂起信号任务）。
    let parsed_cli = cli::parse_cli();

    // 全部命令派发下沉 cli.rs（本文件保持无业务逻辑，< 80 行）。
    // 退出码三值契约归位（01 §2.1，M6-5）：AST 语法解析错误 exit 2；
    // WP-4 复现包工件创建失败同样 exit 2（工件 I/O 故障不得掩盖测试结果，
    // 也区别于测试失败的 exit 1）；M0 C1-1 日志源配置期错误同流 exit 2
    // （02-architecture-and-tech-choices.md §错误变体冻结）；其余执行错误维持 exit 1；
    // 信号中断（N10）在独立块内 drop 掉 dispatch future 后输出清晰提示并按 130/143 退出。
    let exit_code = {
        tokio::select! {
            res = cli::dispatch(parsed_cli) => match res {
                Ok(()) => None,
                Err(e) => {
                    let code = if matches!(
                        e,
                        RupostError::ParseError(_)
                            | RupostError::InvalidConfig(_)
                            | RupostError::IncidentBundleError(_)
                            | RupostError::ContractBaselineError(_)
                            | RupostError::LogSourceError(_)
                            | RupostError::PreflightFailed(_)
                            | RupostError::SeedInputError(_)
                            | RupostError::FeatureRequired(_)
                            | RupostError::NotFound(_)
                    ) {
                        2
                    } else {
                        1
                    };
                    eprintln!("[ERROR] {}", e.to_user_friendly_string());
                    Some(code)
                }
            },
            sig = wait_for_termination_signal() => {
                eprintln!("{}", format_interrupted_notice(sig));
                Some(sig.exit_code)
            }
        }
    };

    if let Some(code) = exit_code {
        let _ = io::stderr().flush();
        std::process::exit(code);
    }
    Ok(())
}
