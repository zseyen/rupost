//! `rupost replay` 子命令派发（快照/复现包重放、日志取证与 `--explain` 归因）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process;

#[cfg(feature = "ai")]
use colored::Colorize;
use rupost::Result;
#[cfg(feature = "ai")]
use rupost::ai::config as ai_config;
#[cfg(feature = "ai")]
use rupost::ai::explain::ExplainSession;
#[cfg(feature = "ai")]
use rupost::ai::rules::context_from_replay_entry;
use rupost::history::incident::open_incident_bundle;
#[cfg(not(feature = "ai"))]
use rupost::RupostError;
use rupost::logs::collect::{LogCollectOptions, build_query, render_excerpt};
use rupost::runner::ReplayExecutor;
use rupost::variable::parse_var_specs;

use super::collect_result_blocking;
use crate::cli::commands::ReplayArgs;

pub(super) async fn run_replay_cmd(args: ReplayArgs) -> Result<()> {
    #[cfg(not(feature = "ai"))]
    if args.explain {
        return Err(RupostError::FeatureRequired(
            "replay --explain 需要 cargo feature `ai`（或 `full`）。重装示例：cargo install rupost --features full"
                .into(),
        ));
    }
    let mut replayer = ReplayExecutor::new(args.target, args.verbose)?;
    if let Some(keys) = args.ignore_fields {
        let parsed: Vec<String> = keys
            .split(',')
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();
        replayer = replayer.with_ignore_fields(parsed);
    }
    if args.status_only {
        replayer = replayer.status_only();
    }
    // W22：--var → [REDACTED] 头回填面（解析 SSOT：variable::parse_var_specs，与 test 同源）
    if !args.var.is_empty() {
        replayer = replayer.with_variables(parse_var_specs(&args.var));
    }
    // M0 C1-4（W21 完整性门）：目录形态 = incident 复现包（缺件/篡改 exit 2 指名文件）
    let snapshot_path = if Path::new(&args.file).is_dir() {
        open_incident_bundle(Path::new(&args.file))?
    } else {
        PathBuf::from(&args.file)
    };
    let report = replayer.replay_file(&snapshot_path).await?;

    // M0 C1-4：日志取证先行——--log-source 在场即对复现条目按预算抓取
    // （W15 契约：rc 0/1 皆须注入摘要；取证对象是原始失败，不随 replay 匹配结果起落）
    // N-1/W18：replay 同样受益于套件相邻配置发现（基点 = snapshot/incident 文件父目录）
    let replay_base = snapshot_path.parent().map(|p| p.to_path_buf());
    let collect_opts = LogCollectOptions::from_arg(
        args.log_source.clone(),
        args.max_log_fetches,
        args.allow_project_log_sources,
        args.allow_project_plugins,
    )
    .with_config_base(replay_base);

    let mut log_ctx_map: HashMap<usize, String> = HashMap::new();
    if collect_opts.is_enabled() {
        let mut fetch_budget = collect_opts.max_log_fetches;
        for entry in &report.entries {
            if fetch_budget == 0 {
                println!(
                    "[logs] omitted log fetches for remaining entries（预算 {}）",
                    collect_opts.max_log_fetches
                );
                break;
            }
            let query = build_query(
                entry.request_id.clone(),
                entry.trace_id.clone(),
                &entry.method,
                &entry.url,
                entry.actual_status,
                entry.duration_ms,
            );
            match collect_result_blocking(collect_opts.clone(), query).await {
                Ok(lr) => {
                    let excerpt = render_excerpt(&lr);
                    println!("{}", excerpt.trim_end());
                    log_ctx_map.insert(entry.request_number, excerpt);
                    fetch_budget -= 1;
                }
                Err(e) => {
                    eprintln!("[logs] 抓取失败（三态上浮不打断批次）: {e}");
                }
            }
        }
    }

    // P1 AI 接线：失败条目就地归因（规则版基线 + AI 增强；B1 降级语义同 t --explain）
    #[cfg(feature = "ai")]
    if args.explain && report.failed > 0 {
        let mut session = ExplainSession::new();
        let client = match ai_config::resolve().await {
            Ok(resolved) => Some(resolved.client),
            Err(msg) => {
                eprintln!("    {} {}", "⚠".yellow(), msg);
                None
            }
        };
        for entry in report.entries.iter().filter(|e| !e.matched) {
            let mut ctx = context_from_replay_entry(entry);
            // M0 C1-4：取证摘要随 ctx 进 AI 面（跨 crate FailureContext.log_excerpt）
            if let Some(excerpt) = log_ctx_map.get(&entry.request_number) {
                ctx.log_excerpt = Some(excerpt.clone());
            }
            session
                .explain_context_with_client(ctx, client.as_deref())
                .await;
        }
    }
    if report.failed > 0 {
        process::exit(1);
    }
    Ok(())
}
