//! `rupost logs` 命令面（M0 C1-4 切片 1）：日志取证查询的用户入口。
//!
//! 三值退出码契约：命中（Matched）exit 0；未命中（NoMatch）exit 1；
//! 配置/来源错误（LogSourceError 等）exit 2。

use clap::{Args, Subcommand};

/// `logs query` 参数面（结构化——C1-4 切片 2 的 LogCollectArgs 复用面）
#[derive(Debug, Clone, Args)]
pub struct LogsQueryArgs {
    /// 日志源：含 `://` 的显式 URI（file:///var/log/app.log、docker://app），
    /// 或 [logs.sources.*] 命名源（~/.rupost/logs.toml > 项目 rupost.toml）
    #[arg(value_name = "SOURCE")]
    pub source: String,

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

    /// 关联请求方法（占位符/过滤上下文）
    #[arg(long, default_value = "GET")]
    pub method: String,

    /// 关联请求 URL path（级 2 证据之一；严禁携带 query 参数）
    #[arg(long, default_value = "/")]
    pub path: String,

    /// 关联请求状态码
    #[arg(long)]
    pub status: Option<u16>,

    /// 允许使用项目 rupost.toml [logs.sources.*]（仓库配置默认拒绝）
    #[arg(long)]
    pub allow_project_log_sources: bool,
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
        request_id,
        trace_id,
        from,
        to,
        method,
        path,
        status,
        allow_project_log_sources,
    } = args;
    use rupost::logs::trust::{ResolvedSource, resolve_log_source};
    use rupost::logs::types::LogQuery;

    // 时间窗：RFC3339 显式 或 [now-60s, now] 缺省
    let now = chrono::Utc::now();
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

    // 源解析（F-20 优先级 + 项目门控）
    let config = rupost::logs::resolve_logs_config()?;
    let resolved = resolve_log_source(
        &source,
        &config.sources,
        &config.sources,
        allow_project_log_sources,
    )?;

    let query = LogQuery {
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

    // 来源适配器装配（显式 URI 按 scheme 路由；命名源按 source_type/URI 路由）
    let result = match resolved {
        ResolvedSource::Uri(uri) => fetch_by_uri(&uri, &query)?,
        ResolvedSource::Named(spec, _origin) => {
            let uri = spec.uri.clone().or_else(|| spec.url.clone());
            if let Some(u) = uri
                && u.contains("://")
                && !u.starts_with("http")
            {
                fetch_by_uri(&u, &query)?
            } else {
                fetch_by_spec(*spec, &query)?
            }
        }
    };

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
    }
    Ok(0)
}

/// 显式 URI 按 scheme 路由（file/docker/compose/k8s/cmd）
fn fetch_by_uri(
    uri: &str,
    query: &rupost::logs::types::LogQuery,
) -> crate::Result<rupost::logs::types::LogFetchResult> {
    use rupost::logs::sources::{LogSource, cli_preset::CliPresetSource, file::FileLogSource};
    use rupost::logs::types::LogSourceSpec;

    if uri.starts_with("file://") {
        let mut spec = LogSourceSpec::named("cli-uri");
        spec.path = Some(
            rupost::logs::trust::file_uri_to_path(uri)?
                .to_string_lossy()
                .into_owned(),
        );
        spec.timezone = Some("utc".to_string());
        return Ok(FileLogSource::from_spec(spec)?.fetch(query));
    }
    let (scheme, _target) = uri
        .split_once("://")
        .ok_or_else(|| rupost::RupostError::LogSourceError(format!("URI 缺少 scheme: {uri:?}")))?;
    if matches!(scheme, "docker" | "compose" | "k8s") {
        let mut spec = LogSourceSpec::named("cli-uri");
        spec.uri = Some(uri.to_string());
        return Ok(CliPresetSource::from_spec(spec)?.fetch(query));
    }
    if uri.starts_with("cmd://") {
        // cmd:// 速写：替换 scheme 前缀后按空白切分
        let line = rupost::logs::sources::cmd::substitute_placeholders(
            uri.strip_prefix("cmd://").unwrap_or(uri),
            &[],
        );
        let mut spec = LogSourceSpec::named("cli-uri");
        spec.argv = Some(rupost::logs::sources::cmd::split_command_line(&line));
        return fetch_by_spec(spec, query);
    }
    Err(rupost::RupostError::LogSourceError(format!(
        "logs query 暂不支持 scheme {scheme:?}（file/docker/compose/k8s/cmd/http 命名源可用）"
    )))
}

/// 命名源按 source_type 路由（file/http/cli_preset/cmd/plugin）
fn fetch_by_spec(
    spec: rupost::logs::types::LogSourceSpec,
    query: &rupost::logs::types::LogQuery,
) -> crate::Result<rupost::logs::types::LogFetchResult> {
    use rupost::logs::sources::{
        LogSource, cli_preset::CliPresetSource, file::FileLogSource, http::HttpLogSource,
    };
    let st = spec.source_type.as_str();
    match st {
        "file" => Ok(FileLogSource::from_spec(spec)?.fetch(query)),
        "http" | "https" => Ok(HttpLogSource::from_spec(spec)?.fetch(query)),
        "docker" | "compose" | "k8s" => Ok(CliPresetSource::from_spec(spec)?.fetch(query)),
        other => Err(rupost::RupostError::LogSourceError(format!(
            "命名源 source_type={other:?} 暂不可用（file|http|docker|compose|k8s 可用；cmd/plugin 随 C1-4 切片 2 接线）"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 三值退出码：非法时间窗 → ParseError（exit 2 类）
    #[test]
    fn invalid_rfc3339_is_parse_error() {
        let args = LogsQueryArgs {
            source: "file:///nonexistent.log".to_string(),
            request_id: None,
            trace_id: None,
            from: Some("not-a-time".to_string()),
            to: None,
            method: "GET".to_string(),
            path: "/".to_string(),
            status: None,
            allow_project_log_sources: false,
        };
        let err = run_logs_query(&args).unwrap_err();
        assert!(matches!(err, rupost::RupostError::ParseError(_)));
    }

    /// 未知命名源 → LogSourceError（处方性文案）
    #[test]
    fn unknown_named_source_is_source_error() {
        let args = LogsQueryArgs {
            source: "ghost-source".to_string(),
            request_id: None,
            trace_id: None,
            from: None,
            to: None,
            method: "GET".to_string(),
            path: "/".to_string(),
            status: None,
            allow_project_log_sources: false,
        };
        let err = run_logs_query(&args).unwrap_err();
        assert!(matches!(err, rupost::RupostError::LogSourceError(_)));
        assert!(err.to_string().contains("ghost-source"));
    }
}
