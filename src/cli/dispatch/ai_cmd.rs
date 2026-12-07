//! `rupost ai` 子命令派发（assert / triage / triage-snapshot / resolve / bootstrap）。

use std::process;

use colored::Colorize;
use rupost::Result;
use rupost::ai::bootstrap::{BootstrapParams, run_bootstrap};
use rupost::ai::resolve::run_resolve;
use rupost::ai::triage::{run_ai_triage_from_file, run_snapshot_triage};
use rupost::ai::{AiAssertParams, run_ai_assert};

use crate::cli::commands::AiCommands;

pub(super) async fn run_ai_cmd(command: AiCommands) -> Result<()> {
    match command {
        AiCommands::Assert {
            text,
            last,
            response,
            no_mask,
            raw,
        } => {
            let params = AiAssertParams {
                raw,
                last,
                response,
                no_mask,
            };
            if let Err(e) = run_ai_assert(&params, &text).await {
                eprintln!("{} {}", "[ERROR]".red().bold(), e.to_user_friendly_string());
                process::exit(1);
            }
        }
        AiCommands::Triage {
            report_file,
            snapshot,
            json,
            format,
        } => {
            if let Some(snapshot_path) = snapshot {
                run_snapshot_triage(&snapshot_path, json, &format).await?;
            } else if let Some(report_path) = report_file {
                run_ai_triage_from_file(&report_path, json, &format).await?;
            }
        }
        AiCommands::TriageSnapshot {
            snapshot,
            json,
            format,
        } => {
            run_snapshot_triage(&snapshot, json, &format).await?;
        }
        AiCommands::Resolve { file, dry_run } => {
            run_resolve(&file, dry_run).await?;
        }
        AiCommands::Bootstrap {
            from,
            last,
            filter,
            output,
            no_ai,
            templatize_host,
            keep_credentials,
        } => {
            let params = BootstrapParams {
                from,
                last,
                filter,
                output,
                no_ai,
                templatize_host,
                keep_credentials,
            };
            run_bootstrap(&params).await?;
        }
    }
    Ok(())
}
