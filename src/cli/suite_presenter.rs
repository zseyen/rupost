//! CLI 套件级**终端呈现与落盘编排**（从 `runner::app` 剥离）。
//!
//! 职责边界：调用 [`rupost::reporter::TestReporter`] 做终端着色输出，调用
//! [`rupost::report`] 写 JSON/HTML/JUnit 工件与契约基线；本模块不平行实现
//! HTML/JSON 拼装。TUI/Web 宿主应复用同一 lib 门面，而非复制呈现逻辑。

use colored::Colorize;
#[cfg(feature = "ai")]
use rupost::ai::triage::run_inline_triage;
use rupost::generator::HttpGenerator;
use rupost::history::model::{DEFAULT_MAX_SNAPSHOT_BODY_BYTES, HistoryEntry, ResponseMeta};
use rupost::history::{
    IncidentExtras, LogArtifact, create_incident_bundle_with_extras, save_batch_snapshot,
};
use rupost::report::ReportFileFormat;
use rupost::report::contract::{
    build_contract_summary, diff_contracts, load_baseline, save_baseline,
};
use rupost::reporter::TestReporter;
use rupost::runner::app::SuiteNotice;
use rupost::runner::types::TestResult;
use rupost::runner::{TestSuiteOptions, TestSuiteOutcome};
use rupost::security::redact::redact_explicit_secrets;
use rupost::utils::path_guard::normalize_posix_path;
use rupost::{Result, RupostError};
use std::path::{Path, PathBuf};

/// 渲染测试套件执行结果并按需落盘快照/报告文件。
/// 呈现套件结果；返回 `true` 表示 **strict 契约门禁拦截**（`--contract-strict`
/// 且漂移缺失/转失败非零）——调用方据此与 `outcome.has_failure` 合流 exit 1。
pub async fn present_suite_outcome(
    options: &TestSuiteOptions,
    outcome: &TestSuiteOutcome,
    log_artifacts: &[(LogArtifact, String)],
) -> Result<bool> {
    let is_json = options.report.eq_ignore_ascii_case("json");
    for notice in &outcome.notices {
        match notice {
            SuiteNotice::Stderr(msg) => eprintln!("{msg}"),
            SuiteNotice::TerminalStdout(msg) if !is_json => println!("{msg}"),
            SuiteNotice::TerminalStdout(_) => {}
        }
    }

    if outcome.batch_results.is_empty() {
        return Ok(false);
    }

    if outcome.degraded_count > 0 {
        eprintln!(
            "[WARN] {} 个请求以降级形态发送{}",
            outcome.degraded_count,
            if options.strict_plugins {
                "（--strict-plugins：整体判失败，阻断假阳性流入生产）"
            } else {
                "（现场数据已完整录入快照；CI 门禁请加 --strict-plugins）"
            }
        );
    }

    #[cfg(not(feature = "ai"))]
    if options.explain || options.triage {
        return Err(RupostError::FeatureRequired(
            "--explain/--triage 需要 cargo feature `ai`（或 `full`）。重装示例：cargo install rupost --features full"
                .into(),
        ));
    }

    if is_json {
        if options.explain || options.triage {
            eprintln!(
                "{} --explain/--triage 仅在终端报告模式下渲染（--report json 输出保持纯净，已忽略）",
                "⚠".yellow()
            );
        }
        // M0-Pre (C1-0a)：stdout JSON 与文件报告同源走项目策略（[export.redaction] extra_keys）
        let policy = rupost::variable::ConfigLoader::find_and_load_redaction_policy();
        rupost::report::json::report_json_with_policy(
            &outcome.batch_results,
            &options.mask_secret_values,
            &policy,
            &mut std::io::stdout(),
        )?;
    } else {
        let reporter =
            TestReporter::new(options.verbose).with_debug(options.debug, options.debug_on_failure);
        #[cfg(feature = "ai")]
        let mut explain_session = rupost::ai::explain::ExplainSession::new();
        #[cfg(feature = "ai")]
        let ai_client = if options.explain {
            rupost::ai::config::resolve()
                .await
                .ok()
                .map(|resolved| resolved.client)
        } else {
            None
        };
        for (path, file_results) in &outcome.batch_results {
            let path_str = path.to_string_lossy().to_string();
            reporter.print_header(&path_str, file_results.len());
            for r in file_results {
                reporter.print_result(r);
                // WP-P2a：失败请求的稳定定位（json 模式走字段，终端给行号）
                if !r.success
                    && !r.skipped
                    && let Some(line) = r.source_line
                {
                    let display_path = normalize_posix_path(path);
                    println!("    {display_path}:{line}");
                }
                #[cfg(feature = "ai")]
                if options.explain {
                    explain_session
                        .explain_failure_with_client(r, ai_client.as_deref())
                        .await;
                }
            }
        }
        // R-5（免重填）：疑似会话过期汇总——401 失败集中出现时给出再获取指引
        let unauthorized_failed = outcome
            .batch_results
            .iter()
            .flat_map(|(_, results)| results.iter())
            .filter(|r| !r.success && r.status == Some(401))
            .count();
        if unauthorized_failed > 0 {
            eprintln!(
                "[i] {} 个请求以 401 失败——疑似登录态/token 过期：可重放登录请求，或更新 --cookie-file / --var-state 后重试",
                unauthorized_failed
            );
        }

        TestReporter::print_batch_summary(&outcome.batch_results, outcome.duration);
        #[cfg(feature = "ai")]
        if options.triage {
            run_inline_triage(&outcome.batch_results).await;
        }
    }

    // 保存快照（黑匣子契约 Schema v1.0，02-artifact-contract-for-plugins.md §2；--env 记入 environment 字段）
    if let Some(snapshot_path) = &options.save_snapshot {
        save_batch_snapshot(
            &outcome.batch_results,
            &outcome.resolved_paths,
            snapshot_path,
            options.mask_snapshot,
            &options.mask_secret_values,
            options.env.as_deref(),
            options
                .max_snapshot_body_bytes
                .unwrap_or(DEFAULT_MAX_SNAPSHOT_BODY_BYTES),
        )?;
        // Issue #30：明文快照落盘向 stderr 提示风险与脱敏/复现包指引（权限已由 write_private_file_atomic 锁 0600）
        if !options.mask_snapshot && options.mask_secret_values.is_empty() {
            eprintln!(
                "[!] 快照已以明文写入: {snapshot_path}（权限 0600，仅限本机调试；分享或 CI 归档请加 --mask-secrets、配置 [history] mode = \"redacted\"，或改用强制脱敏的 --incident-out）"
            );
        }
    }

    // 报告文件输出（表现层职责）
    if let Some(written) = rupost::report::write_report_files_with_secrets(
        &outcome.batch_results,
        &options.report,
        options.report_file.as_deref(),
        options.env.as_deref(),
        &options.mask_secret_values,
    )? {
        if written.overwritten {
            eprintln!("[!] 报告文件已存在，将覆盖: {}", written.path.display());
        }
        let is_html = matches!(written.format, ReportFileFormat::Html);
        let is_junit = matches!(written.format, ReportFileFormat::Junit);
        if (is_html && (options.verbose || options.report.eq_ignore_ascii_case("html")))
            || (is_junit
                && (options.verbose
                    || options.report.eq_ignore_ascii_case("junit")
                    || options.report.eq_ignore_ascii_case("xml")))
        {
            println!("  报告已生成至: {}", written.path.display());
        }
    }

    // WP-P2b：契约漂移基线（只记确定性字段；漂移不改变退出码）。
    // 审查 P2 修正：基线 I/O 错误走 ContractBaselineError（exit 2），且**不得
    // 跳过其后的复现包块**——先执行 incident 再回传基线错误。
    let mut contract_err: Option<RupostError> = None;
    let mut strict_blocked = false;
    if let Some(baseline_path) = &options.contract_baseline {
        let summary = build_contract_summary(&outcome.batch_results);
        match load_baseline(Path::new(baseline_path)) {
            Ok(baseline) => {
                match &baseline {
                    Some(base) => {
                        let drift = diff_contracts(base, &summary);
                        // 审查 P2 修正：静默消失必须可见（防空运行覆写基线侵蚀信号）
                        if drift.removed > 0 {
                            eprintln!(
                                "⚠ {} 条契约相较基线缺失（removed）——若为服务端宕机等全错运行，基线不会被本次结果侵蚀",
                                drift.removed
                            );
                        }
                        if drift.newly_broken > 0 {
                            eprintln!(
                                "⚠ 契约漂移: {} 条契约相较基线由通过转为失败",
                                drift.newly_broken
                            );
                        }
                        if drift.fixed > 0 {
                            eprintln!("[i] {} 条契约相较基线修复", drift.fixed);
                        }
                        eprintln!("[i] {} 条新增契约已写入基线", drift.new);
                        // 契约漂移门禁（gate-closure PRD R2）：缺失/转失败非零 → 判失败；
                        // summary 为空（宕机全错运行）不误伤（与侵蚀守卫同语义）
                        if options.contract_strict
                            && !summary.contracts.is_empty()
                            && (drift.removed > 0 || drift.newly_broken > 0)
                        {
                            eprintln!(
                                "✗ 契约漂移门禁拦截：{} 条缺失 / {} 条由通过转为失败——修复实现或更新文档后重跑；基线保留未吸收漂移",
                                drift.removed, drift.newly_broken
                            );
                            strict_blocked = true;
                        }
                    }
                    None => {
                        eprintln!(
                            "[i] 契约基线已创建: {baseline_path}（共 {} 条；下次运行将报告漂移）",
                            summary.contracts.len()
                        );
                    }
                }
                // 空基线侵蚀守卫：基线非空而本次摘要为空（如服务端宕机全错运行）
                // → 拒绝覆写，漂移信号不被静默摧毁
                if !baseline.as_ref().is_some_and(|b| !b.contracts.is_empty())
                    && !summary.contracts.is_empty()
                {
                    // 基线为空 + 本次非空：正常升级（首跑失败后转健康），允许覆写
                }
                if baseline
                    .as_ref()
                    .is_some_and(|b| !b.contracts.is_empty() && summary.contracts.is_empty())
                {
                    eprintln!(
                        "⚠ 本次运行无任何已求值契约（疑似服务端宕机/全错运行）——拒绝覆写非空基线，防漂移信号被侵蚀"
                    );
                } else if strict_blocked {
                    // PRD R3：红时不吸收漂移——被门禁拦截的漂移必须留在基线里等人工收敛
                    eprintln!("[i] strict 门禁拦截：基线保留未吸收漂移（修复后复跑将写回）");
                } else {
                    if let Err(e) = save_baseline(Path::new(baseline_path), &summary) {
                        contract_err = Some(RupostError::ContractBaselineError(
                            e.to_user_friendly_string(),
                        ));
                    }
                }
            }
            Err(e) => {
                contract_err = Some(RupostError::ContractBaselineError(
                    e.to_user_friendly_string(),
                ));
            }
        }
    }

    // WP-4 / M2 故障复现包 v2（在报告与普通快照呈现之后）：仅失败时创建；
    // 强制脱敏、目标必须不存在；成功全绿不写目录只说明。
    // 经 IncidentExtras 依赖倒置注入脱敏 repro.http 与 logs/*.log（零循环依赖）。
    if let Some(incident_out) = &options.incident_out {
        if outcome.has_failure {
            let repro_http = build_redacted_repro_http(
                &outcome.batch_results,
                &options.mask_secret_values,
                options.config_base.as_deref(),
            );
            let extras = IncidentExtras {
                repro_http,
                logs: log_artifacts.to_vec(),
            };
            create_incident_bundle_with_extras(
                &outcome.batch_results,
                &outcome.resolved_paths,
                options.env.as_deref(),
                &options.mask_secret_values,
                options
                    .max_snapshot_body_bytes
                    .unwrap_or(DEFAULT_MAX_SNAPSHOT_BODY_BYTES),
                Path::new(incident_out),
                Some(&extras),
            )
            .map_err(|e| RupostError::IncidentBundleError(e.to_user_friendly_string()))?;
            eprintln!(
                "[i] 故障复现包已生成: {incident_out}（强制脱敏；可用 `rupost t {incident_out}/repro.http --strict-vars -e <env> --var-state` 跨环境复现，或 `rupost replay {incident_out} --target <URL>` 对照快照 Diff）"
            );
        } else {
            eprintln!(
                "[i] --incident-out 已提供，但本次运行全绿：未创建复现包目录（仅失败时产出）"
            );
        }
    }

    // WP-P2b 审查修正：基线错误在复现包块之后回传（exit 2，不跳过任何工件产出）
    if let Some(e) = contract_err {
        return Err(e);
    }

    Ok(strict_blocked)
}

/// M2（F-05/Q9-A）：从内存中未脱敏 `TestResult` 构造文件前缀闭包 + `@depends-on` 上游非 teardown 请求，
/// 经 `HttpGenerator::generate_with_policy(..., templatize_host=true, keep_credentials=false)` 脱敏生成
/// 带 `# Variables:` 头的 `repro.http`（绝不拷贝原始 `.http`/`.md` 源码，绝不落盘明文字面凭据）。
fn build_redacted_repro_http(
    batch_results: &[(PathBuf, Vec<TestResult>)],
    explicit_secret_values: &[String],
    config_base: Option<&Path>,
) -> Option<String> {
    // 定位最后一个包含失败请求的文件（拓扑序中其前置文件均为 @depends-on 上游依赖）
    let Some(last_failed_file_idx) = batch_results
        .iter()
        .rposition(|(_, results)| results.iter().any(|r| !r.success && !r.skipped))
    else {
        tracing::debug!(
            files = batch_results.len(),
            "skipping repro.http: no failed request found"
        );
        return None;
    };

    let policy =
        rupost::variable::ConfigLoader::find_and_load_redaction_policy_with_base(config_base);
    let mut entries = Vec::new();
    let mut repro_assertions: Vec<Vec<String>> = Vec::new();
    let mut secret_values: Vec<String> = explicit_secret_values.to_vec();

    for (file_idx, (file_path, results)) in batch_results.iter().enumerate() {
        if file_idx > last_failed_file_idx {
            break;
        }
        // 文件前缀闭包：若本文件有失败，则截断到最后一个失败条目；若为纯前置依赖文件，则收录全部非 teardown 请求
        let end_idx = results
            .iter()
            .rposition(|r| !r.success && !r.skipped)
            .unwrap_or_else(|| results.len().saturating_sub(1));

        for r in results.iter().take(end_idx + 1) {
            if r.is_teardown || r.skipped {
                continue;
            }
            let Some(req) = r.request.as_ref() else {
                continue;
            };
            secret_values.extend(credential_secret_values(r));
            // N2b 方案 Y：保持原始请求体交由 HttpGenerator::generate_for_repro 按统一管线序
            // （T2 @capture > ReproScoped 敏感占位 {{repro_<slug>}} > T1 动态形状）处理，
            // 末尾仍经 redact_explicit_secrets 做 0 明文纵深兜底。
            let sanitized_req = req.clone();
            let (status, resp_headers, resp_body) = match &r.response {
                Some(resp) => (
                    resp.status.code(),
                    resp.headers.clone(),
                    Some(resp.body.clone()),
                ),
                None => (
                    r.status.unwrap_or(0),
                    reqwest::header::HeaderMap::new(),
                    None,
                ),
            };
            entries.push(HistoryEntry {
                id: format!("repro-{}", entries.len() + 1),
                timestamp: chrono::Utc::now(),
                duration_ms: r.duration.as_millis() as u64,
                request: sanitized_req,
                source: None,
                response: ResponseMeta {
                    status,
                    headers: resp_headers,
                    body: resp_body,
                },
            });
            repro_assertions.push(original_or_recorded_assertions(file_path, r));
        }
    }

    if entries.is_empty() {
        tracing::debug!(
            last_failed_file_idx,
            "skipping repro.http: no non-teardown requests with captured snapshots"
        );
        return None;
    }

    let (generated, vars) = match HttpGenerator::generate_for_repro_with_assertions(
        &entries,
        Some(&repro_assertions),
        Some(&policy),
    ) {
        Ok(res) => res,
        Err(e) => {
            tracing::debug!(
                last_failed_file_idx,
                entries = entries.len(),
                error = %e,
                "failed to generate redacted repro.http"
            );
            return None;
        }
    };

    tracing::debug!(
        last_failed_file_idx,
        entries = entries.len(),
        vars = vars.len(),
        "generated redacted repro.http"
    );

    // 纵深兜底：对显式与自身凭据值再扫一遍，确保即便 Request Body 携带明文凭据也绝不落盘
    Some(redact_explicit_secrets(&generated, &secret_values))
}

/// 复现包优先写回源文件里的原始断言（保留 `{{var}}`），避免把插值后的凭据写进 `repro.http`。
fn original_or_recorded_assertions(path: &Path, result: &TestResult) -> Vec<String> {
    if let Ok(content) = std::fs::read_to_string(path)
        && let Ok(parsed) = rupost::parser::parse_document_by_path(path, &content)
        && let Some(req) = result
            .request_number
            .checked_sub(1)
            .and_then(|idx| parsed.requests.get(idx))
        && !req.metadata.assertions.is_empty()
    {
        return req.metadata.assertions.clone();
    }
    result
        .assertions
        .iter()
        .map(|assertion| assertion.raw.clone())
        .collect()
}

/// 敏感头整值之外，再纳入 scheme 之后的裸凭据，避免断言里只出现 token 本体时漏掩。
fn credential_secret_values(result: &TestResult) -> Vec<String> {
    let mut values = result.own_credential_values();
    let cores: Vec<String> = values
        .iter()
        .filter_map(|value| {
            value
                .split_once(' ')
                .map(|(_, rest)| rest.trim().to_string())
                .filter(|core| !core.is_empty())
        })
        .collect();
    values.extend(cores);
    values
}
