use super::diagnose::DiagnosticsReport;
use colored::Colorize;

/// 极致美学格式化输出诊断报告
pub fn print_diagnose_report(report: &DiagnosticsReport) {
    println!(
        "\n{}",
        "=========================================".cyan().bold()
    );
    println!("      {}", "RuPost Network Diagnostics".cyan().bold());
    println!(
        "{}\n",
        "=========================================".cyan().bold()
    );

    println!("{:<14}: {}", "Target URL", report.url);

    let scheme_str = if report.is_websocket {
        if report.is_https {
            "WSS".magenta().bold()
        } else {
            "WS".cyan().bold()
        }
    } else if report.is_https {
        "HTTPS".green().bold()
    } else {
        "HTTP".yellow().bold()
    };
    println!("{:<14}: {}", "Scheme", scheme_str);

    println!(
        "{:<14}: [{}]",
        "Resolved IPs",
        report.resolved_ips.join(", ").blue()
    );

    // 连接阶段失败分类（部分诊断报告特有；完整报告恒为 None 不打印）
    if let Some(ref err) = report.connection_error {
        println!("{:<14}: {}", "Connection", err.red().bold());
    }
    println!();

    println!("{}", "Latency Breakdown (Waterfall)".bold());
    println!("{}", "-----------------------------------------".cyan());

    let dns_ms = report.dns_lookup_duration.as_secs_f64() * 1000.0;
    let tcp_ms = report.tcp_connect_duration.as_secs_f64() * 1000.0;
    let tls_ms = report
        .tls_handshake_duration
        .map(|d| d.as_secs_f64() * 1000.0);
    let ttfb_ms = report.ttfb.map(|d| d.as_secs_f64() * 1000.0);
    let total_ms = report.total_duration.as_secs_f64() * 1000.0;

    fn get_bar(ms: f64, max_ms: f64) -> String {
        let width = 20;
        let filled = if max_ms > 0.0 {
            ((ms / max_ms) * width as f64).round() as usize
        } else {
            0
        };
        let filled = filled.clamp(1, width);
        let mut bar = "█".repeat(filled);
        if filled < width {
            bar.push_str(&"░".repeat(width - filled));
        }
        bar
    }

    let max_ms = total_ms;

    println!(
        "{:<14} : {} {:>6.1} ms",
        "DNS Lookup",
        get_bar(dns_ms, max_ms).blue(),
        dns_ms
    );
    println!(
        "{:<14} : {} {:>6.1} ms",
        "TCP Connect",
        get_bar(tcp_ms, max_ms).green(),
        tcp_ms
    );
    if let Some(tls) = tls_ms {
        println!(
            "{:<14} : {} {:>6.1} ms",
            "TLS Handshake",
            get_bar(tls, max_ms).magenta(),
            tls
        );
    }
    if let Some(ttfb) = ttfb_ms {
        println!(
            "{:<14} : {} {:>6.1} ms",
            "HTTP TTFB",
            get_bar(ttfb, max_ms).yellow(),
            ttfb
        );
    }
    println!("{:<14} : {:>6.1} ms", "Total Latency", total_ms);
    println!();

    if report.is_https {
        println!("{}", "TLS Certificate Info".bold());
        println!("{}", "-----------------------------------------".cyan());
        if let Some(cert) = &report.cert_info {
            println!("{:<14}: {}", "Subject (SAN)", cert.subject.blue());
            println!("{:<14}: {}", "Issuer", cert.issuer);
            println!("{:<14}: {}", "Valid Until", cert.validity_not_after);

            let days = cert.days_remaining;
            let days_str = format!("{} days", days);
            let (status_str, days_colored) = if days <= 0 {
                ("[EXPIRED]".red().bold(), days_str.red().bold())
            } else if days <= 30 {
                ("[WARNING]".yellow().bold(), days_str.yellow().bold())
            } else {
                ("[VALID]".green().bold(), days_str.green().bold())
            };
            println!("{:<14}: {} ({})", "Status", status_str, days_colored);
        } else {
            println!("{}", "Failed to extract certificate information.".red());
        }
        println!();
    }

    if report.is_websocket {
        println!("{}", "WebSocket Handshake Info".bold());
        println!("{}", "-----------------------------------------".cyan());
        match report.ws_upgrade_success {
            Some(true) => {
                println!(
                    "{} {}",
                    "[WS UPGRADE SUCCESS]".green().bold(),
                    "WebSocket Upgrade completed successfully (101 Switching Protocols)".white()
                );
            }
            Some(false) | None => {
                println!(
                    "{} {}",
                    "[WS UPGRADE FAILED]".red().bold(),
                    "WebSocket Upgrade handshake failed!".red()
                );
                println!(
                    "{}",
                    "Hint: Did not return 101 Switching Protocols. Check if your Nginx/Gateway\n   is missing 'Upgrade' and 'Connection' headers configuration!"
                        .yellow()
                );
            }
        }
        println!();
    } else {
        println!("{}", "HTTP Protocol Info".bold());
        println!("{}", "-----------------------------------------".cyan());
        if let Some(status) = report.http_status {
            let status_colored = if status >= 400 {
                status.to_string().red().bold()
            } else {
                status.to_string().green().bold()
            };
            println!("{:<14}: {}", "Status Code", status_colored);
        } else {
            println!("{:<14}: {}", "Status Code", "Failed to get response".red());
        }
        if let Some(version) = &report.http_version {
            println!("{:<14}: {}", "HTTP Version", version);
        }
    }
    println!(
        "{}",
        "=========================================\n".cyan().bold()
    );
}
