use crate::runner::types::{TestResult, TestSummary};
use crate::utils::{ResponseFormat, ResponseFormatter};
use colored::Colorize;

/// 终端渲染器：测试结果/摘要/批量汇总的彩色打印（JSON 契约见 `crate::report::json`）
pub struct TestReporter {
    verbose: bool,
    debug: bool,
    debug_on_failure: bool,
    formatter: ResponseFormatter,
}

impl TestReporter {
    pub fn new(verbose: bool) -> Self {
        let format = if verbose {
            ResponseFormat::Verbose
        } else {
            ResponseFormat::Compact
        };

        Self {
            verbose,
            debug: false,
            debug_on_failure: false,
            formatter: ResponseFormatter::new(format),
        }
    }

    pub fn with_debug(mut self, debug: bool, debug_on_failure: bool) -> Self {
        self.debug = debug;
        self.debug_on_failure = debug_on_failure;
        self
    }

    /// 打印单个测试结果
    pub fn print_result(&self, result: &TestResult) {
        // 跳过的测试
        if result.skipped {
            let name_part = if let Some(ref name) = result.name {
                format!(" {} -", name)
            } else {
                String::new()
            };
            println!(
                " {} [{}]{} {} {} {}",
                "⊘".dimmed(),
                result.request_number,
                name_part,
                result.method.cyan(),
                result.url,
                "(skipped)".dimmed()
            );
            return;
        }

        // 成功或失败的测试
        let symbol = if result.success { "✓" } else { "✗" };
        let color = if result.success { "green" } else { "red" };

        let name_part = if let Some(ref name) = result.name {
            format!(" {} -", name)
        } else {
            String::new()
        };

        // E-5：插件耗时可见性——时延隔离口径（duration 含插件耗时）下，
        // 单独呈现 plugin_duration 供开发者核对插件冷启动占比
        let plugin_part = match result.plugin_duration_us {
            Some(us) if us > 0 => format!(" (plugin +{}ms)", us.div_ceil(1000)),
            _ => String::new(),
        };
        println!(
            " {} [{}]{} {} {} ({}ms){}",
            symbol.color(color),
            result.request_number,
            name_part,
            result.method.cyan(),
            result.url,
            result.duration.as_millis(),
            plugin_part
        );

        // N4（AF-3b）：终端失败详情按本次请求自身凭据值掩码——服务端回显场景
        // （Authorization 原样回写 body）下，原始响应体不走报告管线的掩码链。
        // 每 result 计算一次（response/错误/断言消息三处复用，审查 R2）
        let own_values = result.own_credential_values();
        let own_ordered = crate::security::redact::order_secret_values(&own_values);
        // 如果是 verbose 模式，或者失败了，显示详细信息
        if (self.verbose || !result.success)
            && let Some(response) = &result.response
        {
            // 复用 ResponseFormatter 格式化响应
            match self.formatter.format(response) {
                Ok(formatted) => {
                    let masked = crate::security::redact::redact_explicit_secrets_ordered(
                        &formatted,
                        &own_ordered,
                    );
                    // 缩进显示
                    for line in masked.lines() {
                        println!("   {}", line);
                    }
                }
                Err(e) => {
                    println!(
                        "   {}: Failed to format response: {}",
                        "Warning".yellow(),
                        e
                    );
                }
            }
            println!(); // 空行分隔
        }

        // 如果有错误消息（转换或网络错误），显示错误
        if let Some(error) = &result.error {
            let masked =
                crate::security::redact::redact_explicit_secrets_ordered(error, &own_ordered);
            println!("   {}: {}", "Error".red().bold(), masked);
            println!();
        }

        // 显示断言结果
        if !result.assertions.is_empty() {
            println!("   Assertions:");
            for assertion in &result.assertions {
                if assertion.passed {
                    println!("     {} {}", "✓".green(), assertion.raw);
                } else {
                    println!("     {} {}", "✗".red(), assertion.raw);
                    if let Some(msg) = &assertion.message {
                        let masked = crate::security::redact::redact_explicit_secrets_ordered(
                            msg,
                            &own_ordered,
                        );
                        println!("       {}", masked.red());
                    }
                }
            }
            println!();
        }

        // 显示非致命告警（capture 失败、未定义变量等）——必须可见，避免静默假通过
        if !result.warnings.is_empty() {
            println!("   {}:", "Warnings".yellow().bold());
            for warning in &result.warnings {
                println!("     {} {}", "!".yellow(), warning.yellow());
            }
            println!();
        }

        // 显示网络时序与诊断报告（M7-A 始终采集 timing 供快照使用，但终端仅在 --debug 或失败时 --debug-on-failure 渲染）
        if let Some(ref report) = result.diagnose_report {
            crate::http::print_diagnose_report(report);
        } else if (self.debug || (self.debug_on_failure && !result.success))
            && let Some(ref timing) = result.timing
        {
            print_timing_waterfall(timing);
        }
    }
}

/// 网络分阶段耗时瀑布渲染（批量测试终端 `--debug` 与内联请求 `--debug` 共用；KI-3）
pub fn print_timing_waterfall(timing: &crate::http::timing::RequestTiming) {
    use std::cmp::max;

    let dns_ms = timing.dns_lookup.as_millis();
    let tcp_ms = timing.tcp_connect.as_millis();
    let ttfb_ms = timing.ttfb.as_millis();
    let transfer_ms = timing.transfer.as_millis();

    let total_ms = dns_ms + tcp_ms + ttfb_ms + transfer_ms;
    if total_ms == 0 {
        return;
    }

    println!("   Network Diagnostics (Total: {}ms):", total_ms);

    let render_bar = |name: &str, ms: u128, color: &str| {
        let percentage = (ms as f64 / total_ms as f64) * 100.0;
        // 设定进度条最大字符长度为 30
        let bar_len = ((ms as f64 / total_ms as f64) * 30.0).round() as usize;
        let bar_len = max(bar_len, if ms > 0 { 1 } else { 0 });

        let bar = "■".repeat(bar_len);
        let empty = " ".repeat(30 - bar_len);

        let colored_bar = match color {
            "blue" => bar.blue(),
            "yellow" => bar.yellow(),
            "green" => bar.green(),
            "cyan" => bar.cyan(),
            _ => bar.white(),
        };

        println!(
            "     {:12} : {}{} ({:3}ms, {:.1}%)",
            name.dimmed(),
            colored_bar,
            empty.dimmed(),
            ms,
            percentage
        );
    };

    render_bar("DNS Lookup", dns_ms, "blue");
    render_bar("TCP Connect", tcp_ms, "yellow");
    render_bar("Server Wait", ttfb_ms, "green");
    render_bar("Transfer", transfer_ms, "cyan");
    println!();
}

impl TestReporter {
    /// 打印测试开始
    pub fn print_header(&self, file_path: &str, total: usize) {
        println!(
            "\nRunning {} requests from {}...\n",
            total,
            file_path.bold()
        );
    }

    /// 打印测试摘要
    pub fn print_summary(&self, summary: &TestSummary) {
        println!("\n{}", "━".repeat(50));
        println!("{}", "Summary".bold());
        println!("{}", "━".repeat(50));

        if summary.skipped > 0 {
            println!(
                "  {}: {} passed, {} failed, {} skipped, {} total",
                "Tests".bold(),
                summary.passed.to_string().green(),
                summary.failed.to_string().red(),
                summary.skipped.to_string().dimmed(),
                summary.total
            );
        } else if summary.failed == 0 {
            println!(
                "  {}: {} passed, {} total",
                "Tests".bold(),
                summary.passed.to_string().green(),
                summary.total
            );
        } else {
            println!(
                "  {}: {} passed, {} failed, {} total",
                "Tests".bold(),
                summary.passed.to_string().green(),
                summary.failed.to_string().red(),
                summary.total
            );
        }

        // 显示断言统计
        if summary.total_assertions > 0 {
            if summary.failed_assertions == 0 {
                println!(
                    "  {}: {} passed, {} total",
                    "Assertions".bold(),
                    summary.passed_assertions.to_string().green(),
                    summary.total_assertions
                );
            } else {
                println!(
                    "  {}: {} passed, {} failed, {} total",
                    "Assertions".bold(),
                    summary.passed_assertions.to_string().green(),
                    summary.failed_assertions.to_string().red(),
                    summary.total_assertions
                );
            }
        }

        println!(
            "  {}: {:.3}s",
            "Duration".bold(),
            summary.total_duration.as_secs_f64()
        );
        println!();
    }

    /// 打印批量测试汇总
    pub fn print_batch_summary(
        results: &[(std::path::PathBuf, Vec<TestResult>)],
        duration: std::time::Duration,
    ) {
        let total_files = results.len();
        let mut passed_files = 0;
        let mut failed_files = 0;

        let mut total_tests = 0;
        let mut passed_tests = 0;
        let mut failed_tests = 0;

        for (_, file_results) in results {
            let file_failed = file_results.iter().any(|r| !r.success);
            if file_failed {
                failed_files += 1;
            } else {
                passed_files += 1;
            }

            for r in file_results {
                total_tests += 1;
                if r.success {
                    passed_tests += 1;
                } else {
                    failed_tests += 1;
                }
            }
        }

        println!("\n{}", "━".repeat(50).bold());
        println!("{}", "Batch Test Summary".bold());
        println!("{}", "━".repeat(50).bold());

        println!(
            "  Files Ran: {} total ({} passed, {} failed)",
            total_files,
            passed_files.to_string().green(),
            failed_files.to_string().red()
        );
        println!(
            "  Tests:     {} passed, {} failed, {} total",
            passed_tests.to_string().green(),
            failed_tests.to_string().red(),
            total_tests
        );
        println!("  Duration:  {:.3}s", duration.as_secs_f64());
        println!();
    }
}

impl Default for TestReporter {
    fn default() -> Self {
        Self::new(false)
    }
}
