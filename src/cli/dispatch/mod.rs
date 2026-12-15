//! 命令派发总入口（自 main.rs 下沉后于解耦提案 v2 Phase 4 归位，
//! 并于 C1 拆分为按域子模块；main.rs 保持无业务逻辑）。

#[cfg(feature = "ai")]
mod ai_cmd;
mod inline_mode;
mod replay_cmd;
mod test_cmd;
#[cfg(feature = "web")]
mod web_cmd;

use std::io::{self, Write as _};
use std::{fs, process};

use rupost::exporter::run_export;
use rupost::generator::{GenerateOptions, run_generate};
use rupost::history::{export_history_snapshot, printer as history_printer, recorder};
use rupost::http::run_diagnose;
use rupost::importer::run_curl_import;
use rupost::logs::collect::{LogCollectOptions, collect_result};
use rupost::logs::types::{LogFetchResult, LogQuery};
use rupost::mock::run_server_from_file;
use rupost::parser::{parse_document_by_path, to_ast_document};
use rupost::template::run_template;
#[cfg(feature = "tui")]
use rupost::tui::{TuiOptions, run as run_tui};
use rupost::{Result, RupostError};
use tokio::task;

use super::Cli;
use super::commands::{
    Commands, HistoryCommands, ImportCommands, LogsCommands, logs as logs_cmd,
    preflight as preflight_cmd,
};
use super::plugin_route::handle_plugin_command;

/// http.rs:55 处方的单一接线点：reqwest::blocking 严禁 async 上下文直调
pub(super) async fn collect_result_blocking(
    opts: LogCollectOptions,
    query: LogQuery,
) -> Result<LogFetchResult> {
    task::spawn_blocking(move || collect_result(&opts, &query))
        .await
        .unwrap_or_else(|e| {
            Err(RupostError::LogSourceError(format!(
                "日志抓取任务 join 失败: {e}"
            )))
        })
}

/// 命令派发总入口
pub async fn dispatch(cli: Cli) -> Result<()> {
    // --no-history 必须在任何命令执行前关停记录器（进程级不可逆全局开关）
    if cli.no_history {
        recorder::disable_history_recording();
        eprintln!("[i] 历史记录已停用 (--no-history)：本次运行不写入 history.jsonl");
    }

    match cli.command {
        Some(Commands::Logs { command }) => {
            let LogsCommands::Query(args) = command;
            let code = logs_cmd::run_logs_query(&args)?;
            if code != 0 {
                process::exit(code);
            }
        }
        Some(Commands::Preflight(args)) => {
            let code = task::spawn_blocking(move || preflight_cmd::run_preflight_command(&args))
                .await
                .unwrap_or_else(|e| {
                    Err(RupostError::PreflightFailed(format!(
                        "预检任务 join 失败: {e}"
                    )))
                })?;
            if code != 0 {
                process::exit(code);
            }
        }
        Some(Commands::Test(args)) => {
            test_cmd::run_test_cmd(args, cli.debug, cli.debug_on_failure, cli.default_scheme)
                .await?
        }
        Some(Commands::History { command }) => dispatch_history(command)?,
        Some(Commands::Diagnose(args)) => run_diagnose(&args.url, &args.report).await?,
        Some(Commands::Generate(args)) => run_generate(GenerateOptions {
            output_file: args.output_file,
            last: args.last,
            interactive: args.interactive,
            templatize_host: args.templatize_host,
            keep_credentials: args.keep_credentials,
            force: args.force,
        })?,
        Some(Commands::Mock(args)) => {
            run_server_from_file(&args.file, args.port, !args.no_cors).await?;
        }
        Some(Commands::Init(args)) => {
            run_template(&args.r#type, args.output.as_deref(), args.force, args.list)?;
        }
        Some(Commands::Replay(args)) => replay_cmd::run_replay_cmd(args).await?,
        Some(Commands::Export(args)) => {
            run_export(args.into_run_options(cli.env, cli.cookie_file, cli.default_scheme))?;
        }
        #[cfg(feature = "ai")]
        Some(Commands::Ai { command }) => ai_cmd::run_ai_cmd(command).await?,
        Some(Commands::Import { command }) => match command {
            ImportCommands::Curl(args) => run_curl_import(&args.into_request())?,
        },
        Some(Commands::Plugin {
            allow_project_plugins,
            command,
        }) => handle_plugin_command(command, allow_project_plugins)?,
        #[cfg(feature = "tui")]
        Some(Commands::Tui(args)) => {
            run_tui(
                args.file,
                TuiOptions {
                    env: args.env,
                    vars: args.var,
                    env_file: args.env_file,
                    cookie_file: args.cookie_file,
                },
            )
            .await?;
        }
        Some(Commands::Ast(args)) => {
            let content = fs::read_to_string(&args.file)?;
            let parsed = parse_document_by_path(&args.file, &content)?;
            let json = serde_json::to_vec_pretty(&to_ast_document(&parsed, &args.file))?;
            io::stdout().write_all(&json)?;
            println!();
        }
        #[cfg(feature = "web")]
        Some(Commands::Web(args)) => web_cmd::run_web_cmd(args, cli.env).await?,
        None => inline_mode::run_inline_mode(cli).await?,
    }
    Ok(())
}

fn dispatch_history(command: HistoryCommands) -> Result<()> {
    match command {
        HistoryCommands::List { limit, reverse } => history_printer::list_history(limit, reverse),
        HistoryCommands::Show { target } => history_printer::show_history(&target),
        HistoryCommands::Prune { days, max_size } => history_printer::prune_history(days, max_size),
        HistoryCommands::Clear { yes, all } => history_printer::clear_history(yes, all),
        HistoryCommands::Export {
            last,
            output,
            mask_secrets,
            force,
        } => export_history_snapshot(last, &output, mask_secrets, force),
    }
}
