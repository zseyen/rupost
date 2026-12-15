#[cfg(feature = "ai")]
pub mod ai;
pub mod assertion;
pub mod diagnostics;
pub mod error;
pub mod exporter;
pub mod generator;
pub mod history;
pub mod http;
pub mod importer;
pub mod logger;
pub mod logs;
pub mod middleware;
pub mod mock;
pub mod parser;
pub mod platform;
pub mod plugin;
pub mod preflight;
/// 测试工件（JSON/HTML/JUnit/契约）；终端呈现见 [`reporter`]。
pub mod report;
/// 终端彩色呈现；工件落盘见 [`report`]，CLI 套件编排见 `cli::suite_presenter`。
pub mod reporter;
pub mod runner;
pub mod security;
pub mod template;
pub mod utils;
pub mod variable;
#[cfg(feature = "web")]
pub mod web;
pub mod ws;

// Re-export commonly used types
pub use error::{Result, RupostError};

/// KI-4：stdout 被下游提前关闭（`rupost t suite.http | head -2`）时，标准库
/// `println!` 会以 `failed printing to stdout: Broken pipe` panic（exit 101）。
/// CLI 工具的常规语义是忽略 EPIPE 静默退出——这里对管道关闭类 panic 走
/// SIGPIPE 惯例退出码 141，其余 panic 维持默认钩子行为不变。
pub fn install_broken_pipe_guard() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info.to_string();
        // "Broken/broken pipe"（Unix EPIPE）与 "pipe is being closed"（Windows os error 232）
        if msg.contains("roken pipe") || msg.contains("pipe is being closed") {
            std::process::exit(141); // 128 + SIGPIPE(13)
        }
        default_hook(info);
    }));
}

#[cfg(feature = "tui")]
pub mod tui;
