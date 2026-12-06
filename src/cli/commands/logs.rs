//! `rupost logs` 命令面（M0 C1-4 切片 1）：日志取证查询的用户入口。
//!
//! 三值退出码契约：命中（Matched）exit 0；未命中（NoMatch）exit 1；
//! 配置/来源错误（LogSourceError 等）exit 2。

use clap::{Args, Subcommand};

/// `logs query` 参数面（结构化——C1-4 切片 2 的 LogCollectArgs 复用面）
#[derive(Debug, Clone, Args)]
pub struct LogsQueryArgs {
    /// 日志源（位置式）：含 `://` 的显式 URI 或 [logs.sources.*] 命名源
    #[arg(value_name = "SOURCE")]
    pub source: Option<String>,

    /// 日志源（旗标式，与位置式二选一）：`--source file:///var/log/app.log`
    #[arg(long = "source", value_name = "SOURCE")]
    pub source_flag: Option<String>,

    /// 关联请求 ID（级 1 精确锚点）
    #[arg(long)]
    pub request_id: Option<String>,

    /// 关联 trace ID（级 1 精确锚点）
    #[arg(long)]
    pub trace_id: Option<String>,

    /// 窗口起点（RFC3339；缺省 now-60s）
    #[arg(long, value_name = "RFC3339")]
    pub from: Option<String>,

    /// 窗口终点（RFC3339；缺省 now）
    #[arg(long, value_name = "RFC3339")]
    pub to: Option<String>,

    /// 相对窗口（`5m`/`30s`/`1h`/`2d`；与 --from/--to 二选一，缺省 60s）
    #[arg(long, value_name = "DURATION")]
    pub since: Option<String>,

    /// 关联请求方法（占位符/过滤上下文）
    #[arg(long, default_value = "GET")]
    pub method: String,

    /// 关联请求 URL path（级 2 证据之一；严禁携带 query 参数）。
    /// 缺省为空——空值或旧默认 "/" 均不构成内容证据（04/AF-4a：防全匹配
    /// 通配挤占预算丢弃尾部 ERROR），级 2 退化为「时间窗 + 错误标记」
    #[arg(long, default_value = "")]
    pub path: String,

    /// 关联请求状态码
    #[arg(long)]
    pub status: Option<u16>,

    /// 允许使用项目 rupost.toml [logs.sources.*]（仓库配置默认拒绝）
    #[arg(long)]
    pub allow_project_log_sources: bool,

    /// 放行工作区本地 ./.rupost/plugins（plugin:// 发现；默认隔离防恶意仓库 RCE）
    #[arg(long)]
    pub allow_project_plugins: bool,
}

#[derive(Subcommand)]
pub enum LogsCommands {
    /// 按日志源查询取证事件（显式 URI 或命名源）
    Query(LogsQueryArgs),
}

/// `logs query` 执行体（库内高阶控制下沉——AGENTS.md §6）
pub fn run_logs_query(args: &LogsQueryArgs) -> rupost::Result<i32> {
    let args = args.clone();
    let LogsQueryArgs {
        source,
        source_flag,
        request_id,
        trace_id,
        from,
        to,
        since,
        method,
        path,
        status,
        allow_project_log_sources,
        allow_project_plugins,
    } = args;
    let source = source
        .or(source_flag)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            rupost::RupostError::LogSourceError(
                "缺少日志源：位置参数 SOURCE 或 --source <SOURCE> 二选一".to_string(),
            )
        })?;

    // 时间窗：RFC3339 显式 或 [now-60s, now] 缺省
    let now = chrono::Utc::now();
    if let Some(dur) = since.as_deref() {
        // --since 相对窗口（W19 契约）：5m/30s/1h/2d
        let secs = parse_human_duration(dur).ok_or_else(|| {
            rupost::RupostError::ParseError(format!(
                "--since 不是合法时长（示例 30s / 5m / 1h / 2d）: {dur}"
            ))
        })?;
        if let (Some(_), Some(_)) = (&from, &to) {
            return Err(rupost::RupostError::ParseError(
                "--since 与 --from/--to 二选一".to_string(),
            ));
        }
        return run_window(
            &source,
            request_id,
            trace_id,
            now - chrono::Duration::seconds(secs),
            now,
            method,
            path,
            status,
            allow_project_log_sources,
            allow_project_plugins,
        );
    }
    let start = match from.as_deref() {
        Some(s) => chrono::DateTime::parse_from_rfc3339(s)
            .map_err(|e| rupost::RupostError::ParseError(format!("--from 不是合法 RFC3339: {e}")))?
            .with_timezone(&chrono::Utc),
        None => now - chrono::Duration::seconds(60),
    };
    let end = match to.as_deref() {
        Some(s) => chrono::DateTime::parse_from_rfc3339(s)
            .map_err(|e| rupost::RupostError::ParseError(format!("--to 不是合法 RFC3339: {e}")))?
            .with_timezone(&chrono::Utc),
        None => now,
    };

    run_window(
        &source,
        request_id,
        trace_id,
        start,
        end,
        method,
        path,
        status,
        allow_project_log_sources,
        allow_project_plugins,
    )
}

/// 人类可读时长解析（30s/5m/1h/2d；组合不支持——单段纪律）
fn parse_human_duration(s: &str) -> Option<i64> {
    let (num, unit) = s.split_at(s.len().saturating_sub(1));
    let n: i64 = num.parse().ok()?;
    let secs = match unit {
        "s" => n,
        "m" => n * 60,
        "h" => n * 3600,
        "d" => n * 86400,
        _ => return None,
    };
    Some(secs)
}

/// 窗口已就绪的执行体（三值退出码裁决）
#[allow(clippy::too_many_arguments)]
fn run_window(
    source: &str,
    request_id: Option<String>,
    trace_id: Option<String>,
    start: chrono::DateTime<chrono::Utc>,
    end: chrono::DateTime<chrono::Utc>,
    method: String,
    path: String,
    status: Option<u16>,
    allow_project_log_sources: bool,
    allow_project_plugins: bool,
) -> rupost::Result<i32> {
    // M0 C1-4 DRY：路由/装配/管道 SSOT = logs::collect（本命令面不再平行实现；
    // trust 裁决/配置加载均由 collect_result 内部同源执行）
    let opts = rupost::logs::collect::LogCollectOptions::from_arg(
        Some(source.to_string()),
        5,
        allow_project_log_sources,
        allow_project_plugins,
    );
    let query = rupost::logs::types::LogQuery {
        request_id: request_id.filter(|s| !s.is_empty()),
        trace_id: trace_id.filter(|s| !s.is_empty()),
        start_ts: start,
        end_ts: end,
        method: method.clone(),
        path: path.clone(),
        status,
        max_lines: rupost::logs::types::DEFAULT_MAX_LINES,
        max_bytes: rupost::logs::types::DEFAULT_MAX_BYTES,
    };
    let result = rupost::logs::collect::collect_result(&opts, &query)?;

    // 打印（stdout 纯文本行；SourceError 详情走 stderr）
    if result.status == rupost::logs::types::LogFetchStatus::SourceError {
        if let Some(w) = &result.warning {
            eprintln!("[!] 来源查询失败: {w}");
        }
        return Ok(2);
    }
    if result.events.is_empty() {
        eprintln!(
            "[i] 未命中（窗口 {} ~ {}，源 {}）",
            start.format("%Y-%m-%dT%H:%M:%SZ"),
            end.format("%Y-%m-%dT%H:%M:%SZ"),
            result.source_name
        );
        return Ok(1);
    }
    if let Some(mm) = result.match_mode {
        eprintln!("[i] 命中模式: {mm:?}（{} 条事件）", result.events.len());
    }
    for event in &result.events {
        match event.timestamp {
            Some(ts) => println!("[{}] {}", ts.format("%Y-%m-%dT%H:%M:%S%z"), event.text),
            None => println!("{}", event.text),
        }
    }
    if result.truncated {
        eprintln!("[i] 输出已截断（max_lines/max_bytes 预算）");
        if let Some(n) = result.dropped_error_events.filter(|&c| c > 0) {
            eprintln!(
                "[!] 丢弃的事件中有 {n} 条含错误标记——证据可能被预算挤掉，建议加窄条件（--path/--request-id）后重查"
            );
        }
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 三值退出码：非法时间窗 → ParseError（exit 2 类）
    #[test]
    fn invalid_rfc3339_is_parse_error() {
        let args = LogsQueryArgs {
            source: Some("file:///nonexistent.log".to_string()),
            source_flag: None,
            request_id: None,
            trace_id: None,
            from: Some("not-a-time".to_string()),
            to: None,
            since: None,
            method: "GET".to_string(),
            path: "/".to_string(),
            status: None,
            allow_project_log_sources: false,
            allow_project_plugins: false,
        };
        let err = run_logs_query(&args).unwrap_err();
        assert!(matches!(err, rupost::RupostError::ParseError(_)));
    }

    /// 未知命名源 → LogSourceError（处方性文案）
    #[test]
    fn unknown_named_source_is_source_error() {
        let args = LogsQueryArgs {
            source: Some("ghost-source".to_string()),
            source_flag: None,
            request_id: None,
            trace_id: None,
            from: None,
            to: None,
            since: None,
            method: "GET".to_string(),
            path: "/".to_string(),
            status: None,
            allow_project_log_sources: false,
            allow_project_plugins: false,
        };
        let err = run_logs_query(&args).unwrap_err();
        assert!(matches!(err, rupost::RupostError::LogSourceError(_)));
        assert!(err.to_string().contains("ghost-source"));
    }
}
