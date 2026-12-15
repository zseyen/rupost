//! 子命令参数定义（解耦提案 v2 Phase 4）：每个变体一个文件，Args 结构体承载参数。
//! CLI 表面契约由 cli/mod.rs 的表驱动测试与表面契约测试锁定，迁移不得漂移。

#[cfg(feature = "ai")]
mod ai;
mod diagnose;
mod export;
mod generate;
mod history;
mod import;
mod init;
pub(crate) mod logs;
mod mock;
pub(crate) mod preflight;
mod replay;
mod test;
#[cfg(feature = "tui")]
mod tui;
#[cfg(feature = "web")]
mod web;

#[cfg(feature = "ai")]
pub use ai::AiCommands;
pub use diagnose::DiagnoseArgs;
pub use export::ExportArgs;

/// `rupost ast`：文档 AST JSON 导出（AstDocument v1.0，插件生态桥）
#[derive(Parser, Debug)]
pub struct AstArgs {
    /// Path to the .http/.md document
    #[arg(value_name = "FILE")]
    pub file: String,
}
pub use generate::GenerateArgs;
pub use history::HistoryCommands;
pub use import::ImportCommands;
pub use init::InitArgs;
pub use logs::LogsCommands;
pub use mock::MockArgs;
pub use preflight::PreflightArgs;
pub use replay::ReplayArgs;
pub use test::TestArgs;
#[cfg(feature = "tui")]
pub use tui::TuiArgs;
#[cfg(feature = "web")]
pub use web::WebArgs;

use clap::{Parser, Subcommand};

#[derive(Subcommand)]
// TestArgs 聚合全部测试旗标（批 1-5 免重填/安全线持续扩充），与轻量 variant 的
// 尺寸差属 CLI 枚举固有形态——Box 化会破坏 dispatch 的解构可读性，登记豁免
#[allow(clippy::large_enum_variant)]
pub enum Commands {
    /// Run requests from a file
    #[command(alias = "t")]
    Test(TestArgs),

    /// Manage request history
    #[command(alias = "h")]
    History {
        #[command(subcommand)]
        command: HistoryCommands,
    },

    /// Log forensics query (M0 C1-4)
    #[command(alias = "lg")]
    Logs {
        #[command(subcommand)]
        command: LogsCommands,
    },

    /// 部署预检（M1 C2-2：变量/正则/文件 SHA-256/探活——失败 exit 2）
    Preflight(PreflightArgs),

    /// Generate test file from history
    #[command(alias = "g")]
    Generate(GenerateArgs),

    /// Diagnose network connectivity and TLS status for a URL
    #[command(alias = "d")]
    Diagnose(DiagnoseArgs),

    /// Start a local Mock server based on a snapshot/config file
    #[command(alias = "m")]
    Mock(MockArgs),

    /// Initialize configuration or template files in the current directory (aliases: template)
    #[command(alias = "i", alias = "template")]
    Init(InitArgs),

    /// Replay HTTP requests from a snapshot file
    #[command(alias = "r")]
    Replay(ReplayArgs),

    /// Export requests from .http/.md files to external CLI commands (e.g. curl, httpie, wget)
    #[command(alias = "exp")]
    Export(ExportArgs),

    /// Dump the parsed document AST as stable JSON (AstDocument v1.0; plugin ecosystem bridge)
    Ast(AstArgs),

    /// [optional] Start the live-doc Web workbench
    #[cfg(feature = "web")]
    #[command(alias = "w")]
    Web(WebArgs),

    /// [optional] AI assisted authoring (degrades without API key)
    #[cfg(feature = "ai")]
    Ai {
        #[command(subcommand)]
        command: AiCommands,
    },

    /// Import external request formats into rupost files (curl → .http)
    Import {
        #[command(subcommand)]
        command: ImportCommands,
    },

    /// Manage rupost plugins (registry inspection & IntelliSense schema export)
    Plugin {
        /// Allow discovering plugins from workspace ./.rupost/plugins
        #[arg(long, global = true)]
        allow_project_plugins: bool,

        #[command(subcommand)]
        command: PluginCommands,
    },

    /// [optional] Start interactive terminal UI (TUI) mode
    #[cfg(feature = "tui")]
    Tui(TuiArgs),
}

/// 插件管理子命令（03-plugin-spi-and-degradation.md §2.3 / 06 M5；`plugin sync` 已裁撤——静态 manifest 的
/// stat 新鲜度闭环使缓存自动重建，无需手动同步）
#[derive(Debug, clap::Subcommand)]
pub enum PluginCommands {
    /// List installed plugin commands and lifecycle hooks
    List,

    /// Statically validate a plugin manifest (author tool; never executes the plugin)
    Validate {
        /// Path to the manifest JSON file (rupost-plugin-<name>.json)
        #[arg(value_name = "MANIFEST")]
        path: String,
    },

    /// Export aggregated JSON Schema of all hook parameters (IDE IntelliSense)
    Schema,
}
