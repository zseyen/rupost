//! 命令派发总入口（自 main.rs 下沉后于解耦提案 v2 Phase 4 归位本模块；
//! main.rs 保持无业务逻辑）。

use super::Cli;
use super::commands::{AiCommands, Commands, HistoryCommands, ImportCommands};
use super::runner::{self, RunParams};
use rupost::Result;

/// http.rs:55 处方的单一接线点：reqwest::blocking 严禁 async 上下文直调——
/// 日志源抓取统一经 spawn_blocking；join 失败映射 LogSourceError
/// （外部审计验证期实证：loki wait_ms 重试窗内 runtime drop → shutdown.rs:51
/// panic，rc=101。2026-12-06 review P3-3 收敛为单一包装）
async fn collect_result_blocking(
    opts: rupost::logs::collect::LogCollectOptions,
    query: rupost::logs::types::LogQuery,
) -> Result<rupost::logs::types::LogFetchResult> {
    tokio::task::spawn_blocking(move || rupost::logs::collect::collect_result(&opts, &query))
        .await
        .unwrap_or_else(|e| {
            Err(rupost::RupostError::LogSourceError(format!(
                "日志抓取任务 join 失败: {e}"
            )))
        })
}

/// 命令派发总入口
pub async fn dispatch(cli: Cli) -> Result<()> {
    use colored::Colorize;

    // --no-history 必须在任何命令执行前关停记录器（进程级不可逆全局开关，
    // CI/共享环境防凭据明文落盘；统一覆盖 Test、Tui、Web、Replay 与内联模式；提示走 stderr）
    if cli.no_history {
        rupost::history::recorder::disable_history_recording();
        eprintln!("[i] 历史记录已停用 (--no-history)：本次运行不写入 history.jsonl");
    }

    match cli.command {
        Some(Commands::Logs { command }) => {
            let crate::cli::commands::LogsCommands::Query(args) = command;
            // 三值退出码：命中 0 / 未命中 1 / 配置或来源错误 2（run_logs_query 内裁决）
            let code = crate::cli::commands::logs::run_logs_query(&args)?;
            if code != 0 {
                std::process::exit(code);
            }
        }
        Some(Commands::Preflight(args)) => {
            // M1 C2-2：预检裁决全部下沉库内（run_cli 内 0/2 裁决 + 配置错上浮）；
            // 经 spawn_blocking 隔离阻塞 I/O（固件 SHA-256 / TCP / reqwest::blocking）
            let code = tokio::task::spawn_blocking(move || {
                crate::cli::commands::preflight::run_preflight_command(&args)
            })
            .await
            .unwrap_or_else(|e| {
                Err(rupost::RupostError::PreflightFailed(format!(
                    "预检任务 join 失败: {e}"
                )))
            })?;
            if code != 0 {
                std::process::exit(code);
            }
        }
        Some(Commands::Test(args)) => {
            // N-1/W18：套件相邻配置发现基点（paths 首项父目录；在 args 移动前取）。
            // M1-0：--preflight 短路与套件本体共用同一基点（单次计算，DRY）
            let suite_base = args
                .paths
                .first()
                .and_then(|p| std::path::Path::new(p).parent().map(|d| d.to_path_buf()));
            // M1 C2-2（R6）：--preflight 短路——失败即 PreflightFailed（exit 2），
            // 不进入套件、不产出业务报告/复现包（02-architecture-and-tech-choices.md §3.1 串联语义）
            if args.preflight {
                let preflight_opts = rupost::preflight::PreflightOptions {
                    env: args.env.clone(),
                    site_file: args.site_file.clone(),
                    var_specs: args.var.clone(),
                    env_file: args.env_file.clone(),
                    format: "terminal".to_string(),
                    config_base: suite_base.clone(),
                };
                let report = tokio::task::spawn_blocking(move || {
                    rupost::preflight::run_preflight(&preflight_opts)
                })
                .await
                .unwrap_or_else(|e| {
                    Err(rupost::RupostError::PreflightFailed(format!(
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
                    return Err(rupost::RupostError::PreflightFailed(failed.join("; ")));
                }
            }
            let crate::cli::TestArgs {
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
            let explain_enabled =
                explain || rupost::security::fs::env_flag_enabled("RUPOST_AI_EXPLAIN");
            // --timing 仅支持 off（02-artifact-contract-for-plugins.md §2 契约：none = 未采集）；未知模式按语法错误 exit 2
            let timing_off = match timing.as_deref() {
                None => false,
                Some("off") => true,
                Some(other) => {
                    return Err(rupost::RupostError::ParseError(format!(
                        "无效的 --timing 模式 '{other}'（当前仅支持: off）"
                    )));
                }
            };
            // KI-7：--mode/--report 非法值显式拒绝（此前静默回退默认值，用户误以为已生效）；与 --timing 同走语法错误 exit 2
            if !matches!(mode.as_str(), "sequential" | "parallel") {
                return Err(rupost::RupostError::ParseError(format!(
                    "无效的 --mode '{mode}'（合法取值: sequential|parallel）"
                )));
            }
            // N1：--concurrency 0 会使并行 Semaphore 永久挂起——语法错误 exit 2；
            // 上限钳制在并行执行器内单点生效（MAX_CONCURRENCY=256）
            if concurrency == 0 {
                return Err(rupost::RupostError::ParseError(
                    "无效的 --concurrency '0'（并发度必须 ≥ 1）".to_string(),
                ));
            }
            match report.to_ascii_lowercase().as_str() {
                "terminal" | "json" | "html" | "junit" | "xml" => {}
                other => {
                    return Err(rupost::RupostError::ParseError(format!(
                        "无效的 --report '{other}'（合法取值: terminal|json|html|junit/xml）"
                    )));
                }
            }
            let options = rupost::runner::TestSuiteOptions {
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
                debug: cli.debug,
                debug_on_failure: cli.debug_on_failure,
                default_scheme: cli.default_scheme,
                save_snapshot,
                incident_out,
                contract_baseline,
                contract_strict,
                mask_snapshot: mask_secrets,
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
            let mut outcome = rupost::runner::execute_test_suite(&options).await?;

            // M0 C1-4：失败条目日志取证（预算内逐条抓取 → 摘要回填 + stdout 注入）
            // N-1/W18：套件相邻配置发现——cwd 链未命中时自套件目录上溯 rupost.toml
            let collect_opts = rupost::logs::collect::LogCollectOptions::from_arg(
                log_source.clone(),
                max_log_fetches,
                allow_project_log_sources,
                allow_project_plugins,
            )
            .with_config_base(suite_base);
            // N-1/W18 命名源自动接线：无显式 --log-source 时，配置内命名源按配置序
            // 自动接线到失败条目；项目仓库源仍受 --allow-project-log-sources 门控
            // （门控在 collect_result→resolve_log_source 内逐源裁决，无放行即不可见）
            let auto_sources: Vec<String> = if log_source.is_none() {
                match rupost::logs::resolve_logs_config_with_base(
                    collect_opts.config_base.as_deref(),
                ) {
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
            if (collect_opts.is_enabled() || !auto_sources.is_empty()) && outcome.has_failure {
                for (_path, results) in &mut outcome.batch_results {
                    for result in results.iter_mut().filter(|r| !r.success && !r.skipped) {
                        if fetch_budget == 0 {
                            println!(
                                "[logs] omitted log fetches for remaining failures（预算 {}）",
                                collect_opts.max_log_fetches
                            );
                            break;
                        }
                        let (rid, trace) = result
                            .response
                            .as_ref()
                            .map(|resp| rupost::logs::collect::extract_anchors(&resp.headers))
                            .unwrap_or((None, None));
                        let query = rupost::logs::collect::build_query(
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
                            let entry_opts = rupost::logs::collect::LogCollectOptions {
                                log_source: Some(src.clone()),
                                ..collect_opts.clone()
                            };
                            let fetch_res =
                                collect_result_blocking(entry_opts.clone(), query.clone()).await;
                            match fetch_res {
                                Ok(lr) => {
                                    let excerpt = rupost::logs::collect::render_excerpt(&lr);
                                    println!("{}", excerpt.trim_end());
                                    combined.push_str(excerpt.trim_end());
                                    combined.push('\n');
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
                    if fetch_budget == 0 {
                        break;
                    }
                }
            }

            let strict_blocked =
                super::suite_presenter::present_suite_outcome(&options, &outcome).await?;

            // 契约漂移门禁（gate-closure PRD R2）：strict 拦截与测试失败同流 exit 1
            if outcome.has_failure || strict_blocked {
                std::process::exit(1);
            }
            // KI-6：无可执行用例（路径存在但无 .http/.md、目录为空）属于输入错误，
            // 非 0 退出防 CI 假绿（与「路径不存在 exit 1」区分，归工具/输入错误 exit 2）
            if outcome.batch_results.is_empty() {
                std::process::exit(2);
            }
        }
        Some(Commands::History { command }) => match command {
            HistoryCommands::List { limit, reverse } => {
                rupost::history::printer::list_history(limit, reverse)?;
            }
            HistoryCommands::Show { target } => {
                rupost::history::printer::show_history(&target)?;
            }
            HistoryCommands::Prune { days, max_size } => {
                rupost::history::printer::prune_history(days, max_size)?;
            }
            HistoryCommands::Clear { yes, all } => {
                rupost::history::printer::clear_history(yes, all)?;
            }
            HistoryCommands::Export {
                last,
                output,
                mask_secrets,
                force,
            } => {
                rupost::history::export_history_snapshot(last, &output, mask_secrets, force)?;
            }
        },
        Some(Commands::Diagnose(args)) => {
            rupost::http::run_diagnose(&args.url, &args.report).await?;
        }
        Some(Commands::Generate(args)) => {
            let opts = rupost::generator::GenerateOptions {
                output_file: args.output_file,
                last: args.last,
                interactive: args.interactive,
                templatize_host: args.templatize_host,
                keep_credentials: args.keep_credentials,
                force: args.force,
            };
            rupost::generator::run_generate(opts)?;
        }
        Some(Commands::Mock(args)) => {
            rupost::mock::run_server_from_file(&args.file, args.port, !args.no_cors).await?;
        }
        Some(Commands::Init(args)) => {
            rupost::template::run_template(
                &args.r#type,
                args.output.as_deref(),
                args.force,
                args.list,
            )?;
        }
        Some(Commands::Replay(args)) => {
            let mut replayer = rupost::runner::ReplayExecutor::new(args.target, args.verbose)?;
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
                replayer = replayer.with_variables(rupost::variable::parse_var_specs(&args.var));
            }
            // M0 C1-4（W21 完整性门）：目录形态 = incident 复现包（缺件/篡改 exit 2 指名文件）
            let snapshot_path = if std::path::Path::new(&args.file).is_dir() {
                rupost::history::incident::open_incident_bundle(std::path::Path::new(&args.file))?
            } else {
                std::path::PathBuf::from(&args.file)
            };
            let report = replayer.replay_file(&snapshot_path).await?;
            // M0 C1-4：日志取证先行——--log-source 在场即对复现条目按预算抓取
            // （W15 契约：rc 0/1 皆须注入摘要；取证对象是原始失败，不随 replay
            // 匹配结果起落）
            // N-1/W18：replay 同样受益于套件相邻配置发现（基点 = snapshot/incident 文件父目录）
            let replay_base = std::path::Path::new(&snapshot_path)
                .parent()
                .map(|p| p.to_path_buf());
            let collect_opts = rupost::logs::collect::LogCollectOptions::from_arg(
                args.log_source.clone(),
                args.max_log_fetches,
                args.allow_project_log_sources,
                args.allow_project_plugins,
            )
            .with_config_base(replay_base);
            let mut log_ctx_map: std::collections::HashMap<usize, String> =
                std::collections::HashMap::new();
            if collect_opts.is_enabled() {
                let mut fetch_budget = collect_opts.max_log_fetches;
                for entry in report.entries.iter() {
                    if fetch_budget == 0 {
                        println!(
                            "[logs] omitted log fetches for remaining entries（预算 {}）",
                            collect_opts.max_log_fetches
                        );
                        break;
                    }
                    let query = rupost::logs::collect::build_query(
                        entry.request_id.clone(),
                        entry.trace_id.clone(),
                        &entry.method,
                        &entry.url,
                        entry.actual_status,
                        entry.duration_ms,
                    );
                    let fetch_res =
                        collect_result_blocking(collect_opts.clone(), query.clone()).await;
                    match fetch_res {
                        Ok(lr) => {
                            let excerpt = rupost::logs::collect::render_excerpt(&lr);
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
            if args.explain && report.failed > 0 {
                let mut session = rupost::ai::explain::ExplainSession::new();
                let client = match rupost::ai::config::resolve().await {
                    Ok(resolved) => Some(resolved.client),
                    Err(msg) => {
                        eprintln!("    {} {}", "⚠".yellow(), msg);
                        None
                    }
                };
                for entry in report.entries.iter().filter(|e| !e.matched) {
                    let mut ctx = rupost::ai::rules::context_from_replay_entry(entry);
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
                std::process::exit(1);
            }
        }
        Some(Commands::Export(args)) => {
            let opts = args.into_run_options(cli.env, cli.cookie_file, cli.default_scheme);
            rupost::exporter::run_export(opts)?;
        }
        Some(Commands::Ai { command }) => match command {
            AiCommands::Assert {
                text,
                last,
                response,
                no_mask,
                raw,
            } => {
                let params = rupost::ai::AiAssertParams {
                    raw,
                    last,
                    response,
                    no_mask,
                };
                if let Err(e) = rupost::ai::run_ai_assert(&params, &text).await {
                    eprintln!("{} {}", "[ERROR]".red().bold(), e.to_user_friendly_string());
                    std::process::exit(1);
                }
            }
            AiCommands::Triage {
                report_file,
                snapshot,
                json,
                format,
            } => {
                if let Some(snapshot_path) = snapshot {
                    rupost::ai::triage::run_snapshot_triage(&snapshot_path, json, &format).await?;
                } else if let Some(report_path) = report_file {
                    rupost::ai::triage::run_ai_triage_from_file(&report_path, json, &format)
                        .await?;
                }
            }
            AiCommands::TriageSnapshot {
                snapshot,
                json,
                format,
            } => {
                rupost::ai::triage::run_snapshot_triage(&snapshot, json, &format).await?;
            }
            AiCommands::Resolve { file, dry_run } => {
                rupost::ai::resolve::run_resolve(&file, dry_run).await?;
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
                let params = rupost::ai::bootstrap::BootstrapParams {
                    from,
                    last,
                    filter,
                    output,
                    no_ai,
                    templatize_host,
                    keep_credentials,
                };
                rupost::ai::bootstrap::run_bootstrap(&params).await?;
            }
        },
        Some(Commands::Import { command }) => match command {
            ImportCommands::Curl(args) => rupost::importer::run_curl_import(&args.into_request())?,
        },
        Some(Commands::Plugin {
            allow_project_plugins,
            command,
        }) => {
            super::plugin_route::handle_plugin_command(command, allow_project_plugins)?;
        }
        Some(Commands::Tui(args)) => {
            rupost::tui::run(
                args.file,
                rupost::tui::TuiOptions {
                    env: args.env,
                    vars: args.var,
                    env_file: args.env_file,
                    cookie_file: args.cookie_file,
                },
            )
            .await?;
        }
        Some(Commands::Ast(args)) => {
            // WP-AST：AstDocument v1.0 只读导出——stdout 仅 JSON（日志走 stderr），
            // 缺失文件/解析错误走既有错误链（非零退出）
            let content = std::fs::read_to_string(&args.file)?;
            let parsed = rupost::parser::parse_document_by_path(&args.file, &content)?;
            let doc = rupost::parser::to_ast_document(&parsed, &args.file);
            let json = serde_json::to_vec_pretty(&doc)?;
            use std::io::Write as _;
            std::io::stdout().write_all(&json)?;
            println!();
        }
        Some(Commands::Web(args)) => {
            let store: std::sync::Arc<dyn rupost::web::DocumentStore> =
                std::sync::Arc::new(rupost::web::LocalFsDocumentStore::new(&args.dir));

            let assets: std::sync::Arc<dyn rupost::web::AssetProvider> = match args.static_dir {
                Some(d) => std::sync::Arc::new(rupost::web::LocalDirAssetProvider::new(d)),
                None => std::sync::Arc::new(rupost::web::EmbeddedAssetProvider),
            };

            let config = rupost::web::WebServerConfig {
                store,
                assets,
                readonly: args.readonly,
                working_dir: std::path::PathBuf::from(&args.dir),
                default_env: cli.env.clone(),
                allowed_hosts: args.allowed_hosts,
                dev: args.dev,
            };

            rupost::web::run_web_server(config, &args.host, args.port).await?;
        }
        None => {
            if cli.args.is_empty() {
                // N8（外部走查 2026-12-07 回流）：无子命令 = 用法错误——契约家族
                // 归位 exit 2（N1/N13/N2 同型），干净 stderr 文案替代 tracing 诊断行
                eprintln!("error: 未提供子命令；请运行 rupost --help 查看可用命令");
                std::process::exit(2);
            } else {
                // 03-plugin-spi-and-degradation.md §6.1 双模路由裁决序：内置 > 插件 > HTTP 方法 > 未知 exit 2。
                // 先从 cli.args 剥离 rupost 路由旗标再查表，确保前置/后置均可达插件命令。
                let parsed = super::plugin_route::parse_routing_args(&cli.args)?;
                let builtins = super::plugin_route::builtin_subcommand_names();
                let registry =
                    super::plugin_route::discover_for_routing(parsed.allow_project_plugins);
                match super::plugin_route::route(&parsed.passthrough, &builtins, &registry) {
                    super::plugin_route::RoutingDecision::PluginCommand(exe_path, name, rest) => {
                        let code = super::plugin_exec::launch_plugin_command(
                            &registry,
                            &name,
                            &exe_path,
                            &rest,
                            &parsed.allow_env,
                        )
                        .await;
                        std::process::exit(code);
                    }
                    super::plugin_route::RoutingDecision::Unknown(command) => {
                        eprintln!(
                            "error: 未知命令 '{command}'（内置子命令见 --help；插件命令需先安装 rupost-plugin-<name> 静态 manifest）"
                        );
                        if !registry.commands.is_empty() {
                            eprintln!("可用插件命令：");
                            for line in super::plugin_route::render_extensions(&registry) {
                                eprintln!("{line}");
                            }
                        }
                        std::process::exit(2);
                    }
                    super::plugin_route::RoutingDecision::Inline => {
                        let mut params = RunParams::from_cli(&cli);
                        params.args = parsed.passthrough;
                        runner::run(params).await?;
                    }
                }
            }
        }
    }
    Ok(())
}
