//! `rupost test` 子命令派发（包含 `--preflight` 短路、参数校验、批量执行与 M0 日志取证）。

use std::path::{Path, PathBuf};
use std::process;

use rupost::logs::collect::{LogCollectOptions, build_query, extract_anchors, render_excerpt};
use rupost::logs::resolve_logs_config_with_base;
use rupost::preflight::{PreflightOptions, run_preflight};
use rupost::runner::{TestSuiteOptions, execute_test_suite};
use rupost::security::fs::env_flag_enabled;
use rupost::{Result, RupostError};
use tokio::task;

use super::collect_result_blocking;
use crate::cli::TestArgs;
use crate::cli::suite_presenter::present_suite_outcome;

pub(super) async fn run_test_cmd(
    args: TestArgs,
    debug: bool,
    debug_on_failure: bool,
    default_scheme: String,
) -> Result<()> {
    // N-1/W18：套件相邻配置发现基点（paths 首项父目录；在 args 移动前取）。
    // M1-0：--preflight 短路与套件本体共用同一基点（单次计算，DRY）
    let suite_base = args
        .paths
        .first()
        .and_then(|p| Path::new(p).parent().map(|d| d.to_path_buf()));

    // M1 C2-2（R6）：--preflight 短路——失败即 PreflightFailed（exit 2），
    // 不进入套件、不产出业务报告/复现包（02-architecture-and-tech-choices.md §3.1 串联语义）
    if args.preflight {
        run_preflight_short_circuit(&args, suite_base.clone()).await?;
    }

    let TestArgs {
        paths,
        mode,
        concurrency,
        report,
        report_file,
        explain,
        triage,
        fail_fast,
        env,
        var,
        env_file,
        site_file,
        verbose,
        no_cookies,
        cookie_file,
        save_snapshot,
        incident_out,
        contract_baseline,
        contract_strict,
        mask_secrets,
        no_mask_secrets,
        mask_secret_value,
        max_snapshot_body_bytes,
        timing,
        with_deps,
        var_state,
        var_state_include_cli,
        allow_exec,
        strict_vars,
        only,
        on_failure,
        allow_missing_plugins,
        strict_plugins,
        plugin_timeout,
        plugin_env,
        allow_project_plugins,
        log_source,
        max_log_fetches,
        allow_project_log_sources,
        preflight: _,
        seed_only,
        skip_seed,
        seed_filter,
        dry_run,
    } = args;

    // --explain 兼容环境变量开关（flag 未传时 RUPOST_AI_EXPLAIN=1/true/yes/on 生效）
    let explain_enabled = explain || env_flag_enabled("RUPOST_AI_EXPLAIN");
    #[cfg(not(feature = "ai"))]
    if explain_enabled || triage {
        return Err(RupostError::FeatureRequired(
            "--explain/--triage 需要 cargo feature `ai`（或 `full`）。重装示例：cargo install rupost --features full"
                .into(),
        ));
    }
    // --timing 仅支持 off（02-artifact-contract-for-plugins.md §2 契约：none = 未采集）；未知模式按语法错误 exit 2
    let timing_off = match timing.as_deref() {
        None => false,
        Some("off") => true,
        Some(other) => {
            return Err(RupostError::ParseError(format!(
                "无效的 --timing 模式 '{other}'（当前仅支持: off）"
            )));
        }
    };
    // KI-7：--mode/--report 非法值显式拒绝（此前静默回退默认值，用户误以为已生效）；与 --timing 同走语法错误 exit 2
    if !matches!(mode.as_str(), "sequential" | "parallel") {
        return Err(RupostError::ParseError(format!(
            "无效的 --mode '{mode}'（合法取值: sequential|parallel）"
        )));
    }
    // N1：--concurrency 0 会使并行 Semaphore 永久挂起——语法错误 exit 2；
    // 上限钳制在并行执行器内单点生效（MAX_CONCURRENCY=256）
    if concurrency == 0 {
        return Err(RupostError::ParseError(
            "无效的 --concurrency '0'（并发度必须 ≥ 1）".to_string(),
        ));
    }
    match report.to_ascii_lowercase().as_str() {
        "terminal" | "json" | "html" | "junit" | "xml" => {}
        other => {
            return Err(RupostError::ParseError(format!(
                "无效的 --report '{other}'（合法取值: terminal|json|html|junit/xml）"
            )));
        }
    }

    // Issue #30：--save-snapshot 与 [history] mode 统一可配置脱敏机制（CLI 显式旗标 > 配置）
    let config_history_redacted = if save_snapshot.is_some() && !mask_secrets && !no_mask_secrets {
        rupost::variable::ConfigLoader::find_history_mode_with_base(suite_base.as_deref())?
    } else {
        false
    };
    let mask_snapshot = rupost::variable::config::resolve_snapshot_masking(
        mask_secrets,
        no_mask_secrets,
        config_history_redacted,
    );
    if save_snapshot.is_some() {
        let source = if no_mask_secrets {
            "cli:--no-mask-secrets"
        } else if mask_secrets {
            "cli:--mask-secrets"
        } else if config_history_redacted {
            "config:[history].mode"
        } else {
            "default:unmasked"
        };
        tracing::debug!(mask_snapshot, source, "resolved snapshot masking mode");
    }

    let options = TestSuiteOptions {
        config_base: suite_base.clone(),
        paths,
        mode,
        concurrency,
        report,
        report_file,
        explain: explain_enabled,
        triage,
        fail_fast,
        env,
        var,
        env_file,
        site_file,
        verbose,
        no_cookies,
        cookie_file,
        debug,
        debug_on_failure,
        default_scheme,
        save_snapshot,
        incident_out,
        contract_baseline,
        contract_strict,
        mask_snapshot,
        mask_secret_values: mask_secret_value,
        max_snapshot_body_bytes,
        timing_off,
        with_deps,
        var_state,
        var_state_include_cli,
        allow_exec,
        strict_vars,
        only,
        on_failure,
        allow_missing_plugins,
        strict_plugins,
        plugin_timeout_secs: plugin_timeout,
        plugin_env,
        allow_project_plugins,
        seed_only,
        skip_seed,
        seed_filter,
        dry_run,
    };
    let mut outcome = execute_test_suite(&options).await?;

    // M0 C1-4：失败条目日志取证（预算内逐条抓取 → 摘要回填 + stdout 注入）
    // N-1/W18：套件相邻配置发现——cwd 链未命中时自套件目录上溯 rupost.toml
    let collect_opts = LogCollectOptions::from_arg(
        log_source.clone(),
        max_log_fetches,
        allow_project_log_sources,
        allow_project_plugins,
    )
    .with_config_base(suite_base);
    let log_artifacts = fetch_failure_logs(&collect_opts, &log_source, &mut outcome).await;

    let strict_blocked = present_suite_outcome(&options, &outcome, &log_artifacts).await?;

    // 契约漂移门禁（gate-closure PRD R2）：strict 拦截与测试失败同流 exit 1
    if outcome.has_failure || strict_blocked {
        process::exit(1);
    }
    // KI-6：无可执行用例（路径存在但无 .http/.md、目录为空）属于输入错误，
    // 非 0 退出防 CI 假绿。路径不存在同样是输入错误，由 ParseError 归 exit 2。
    if outcome.batch_results.is_empty() {
        process::exit(2);
    }
    Ok(())
}

async fn run_preflight_short_circuit(args: &TestArgs, suite_base: Option<PathBuf>) -> Result<()> {
    let preflight_opts = PreflightOptions {
        env: args.env.clone(),
        site_file: args.site_file.clone(),
        var_specs: args.var.clone(),
        env_file: args.env_file.clone(),
        format: "terminal".to_string(),
        config_base: suite_base,
    };
    let report = task::spawn_blocking(move || run_preflight(&preflight_opts))
        .await
        .unwrap_or_else(|e| {
            Err(RupostError::PreflightFailed(format!(
                "预检任务 join 失败: {e}"
            )))
        })?;
    if !report.ok {
        let failed: Vec<String> = report
            .items
            .iter()
            .filter(|i| !i.ok)
            .map(|i| format!("{}: {}", i.name, i.detail))
            .collect();
        return Err(RupostError::PreflightFailed(failed.join("; ")));
    }
    Ok(())
}

async fn fetch_failure_logs(
    collect_opts: &LogCollectOptions,
    log_source: &Option<String>,
    outcome: &mut rupost::runner::TestSuiteOutcome,
) -> Vec<(rupost::history::LogArtifact, String)> {
    let mut artifacts = Vec::new();
    // N-1/W18 命名源自动接线：无显式 --log-source 时，配置内命名源按配置序
    // 自动接线到失败条目；项目仓库源仍受 --allow-project-log-sources 门控
    // （门控在 collect_result→resolve_log_source 内逐源裁决，无放行即不可见）
    let auto_sources: Vec<String> = if log_source.is_none() {
        match resolve_logs_config_with_base(collect_opts.config_base.as_deref()) {
            Ok(cfg) => cfg.all_source_names(),
            Err(e) => {
                eprintln!("[logs] [logs] 配置解析失败（自动接线跳过）: {e}");
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    let mut fetch_budget = collect_opts.max_log_fetches;
    if !(collect_opts.is_enabled() || !auto_sources.is_empty()) || !outcome.has_failure {
        return artifacts;
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    for (file_idx, (path, results)) in outcome.batch_results.iter_mut().enumerate() {
        // Q15-A：1-based file_seq，与批报告及 resolved_paths 序一致
        let file_seq = file_idx + 1;
        let file_path = rupost::utils::path_guard::to_portable_relative_path(path, &cwd);
        for result in results.iter_mut().filter(|r| !r.success && !r.skipped) {
            if fetch_budget == 0 {
                println!(
                    "[logs] omitted log fetches for remaining failures（预算 {}）",
                    collect_opts.max_log_fetches
                );
                return artifacts;
            }
            let (rid, trace) = result
                .response
                .as_ref()
                .map(|resp| extract_anchors(&resp.headers))
                .unwrap_or((None, None));
            let query = build_query(
                rid,
                trace,
                &result.method,
                &result.url,
                result.status,
                result.duration.as_millis() as u64,
            );
            // 本条目的源清单：显式 --log-source 单一覆盖；否则自动接线命名源
            let sources_for_entry: Vec<String> = collect_opts
                .log_source
                .clone()
                .into_iter()
                .chain(auto_sources.iter().cloned())
                .collect();
            let mut combined = String::new();
            for src in &sources_for_entry {
                if fetch_budget == 0 {
                    break;
                }
                let entry_opts = LogCollectOptions {
                    log_source: Some(src.clone()),
                    ..collect_opts.clone()
                };
                match collect_result_blocking(entry_opts, query.clone()).await {
                    Ok(lr) => {
                        let excerpt = render_excerpt(&lr);
                        println!("{}", excerpt.trim_end());
                        combined.push_str(excerpt.trim_end());
                        combined.push('\n');
                        let status_str = match lr.status {
                            rupost::logs::types::LogFetchStatus::Matched => "matched",
                            rupost::logs::types::LogFetchStatus::NoMatch => "no_match",
                            rupost::logs::types::LogFetchStatus::SourceError => "source_error",
                        };
                        let match_mode_str = lr.match_mode.map(|m| match m {
                            rupost::logs::types::LogMatchMode::ExactCorrelationId => {
                                "exact_correlation_id".to_string()
                            }
                            rupost::logs::types::LogMatchMode::TimeWindowPath => {
                                "time_window".to_string()
                            }
                            rupost::logs::types::LogMatchMode::RawWindow => {
                                "raw_window".to_string()
                            }
                        });
                        let rel_file = rupost::history::format_log_artifact_rel_path(
                            file_seq,
                            result.request_number,
                            &lr.source_name,
                        );
                        artifacts.push((
                            rupost::history::LogArtifact {
                                file: rel_file,
                                file_path: file_path.clone(),
                                request_number: result.request_number,
                                source_name: lr.source_name.clone(),
                                status: status_str.to_string(),
                                match_mode: match_mode_str,
                                truncated: lr.truncated,
                            },
                            excerpt,
                        ));
                        fetch_budget -= 1;
                    }
                    Err(e) => {
                        eprintln!("[logs] 抓取失败（三态上浮不打断批次）: {e}");
                    }
                }
            }
            if !combined.is_empty() {
                // 结构化回填：JSON 报告/--explain 经 TestResult 消费（同 replay entry.log_excerpt）
                result.log_excerpt = Some(combined);
            }
        }
    }
    artifacts
}
