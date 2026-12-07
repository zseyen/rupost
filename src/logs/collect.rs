//! M0 C1-4（[07 §9](file:///Users/zsyzzx/project/rust/rupost/doc/plans/2026-12-03-lifecycle-repro-logs-preflight/07-m0-flash-execution-handbook.md)）：
//! 日志取证接线层——`test` / `replay` 失败条目 → 日志抓取 → 脱敏摘要注入。
//!
//! 职责：`LogCollectOptions`（CLI 面）、查询构建（Q1-A 独立提取：request/
//! trace 锚点**不复用** `on_failure::extract_trace_id`——取证口径独立演进）、
//! 源路由（file/http/docker/compose/k8s/cmd/plugin）、全局抓取预算（默认
//! 前 5 个失败条目）、摘要渲染（模式标记 + 40 行 / 4KiB 上限）。
//!
//! 安全纪律：项目仓库源默认拒绝（trust 层）；`plugin://` 走 F-24 能力门 +
//! Stdio IPC（无派生 since_secs）+ 输出强制二次脱敏；一切输出经安全出口。

use crate::RupostError;
use crate::logs::correlate::{correlate_and_filter, group_multiline};
use crate::logs::sources::{
    CommandRunner, LogSource, cli_preset::CliPresetSource, cmd::StdCommandRunner,
    file::FileLogSource, http::HttpLogSource,
};
use crate::logs::trust::{ResolvedSource, resolve_log_source};
use crate::logs::types::{
    DEFAULT_MAX_LINES, LogEvent, LogFetchResult, LogFetchStatus, LogMatchMode, LogQuery,
    LogSourceSpec,
};
use crate::security::redact::{RedactionPolicy, mask_inline_secrets, mask_pii};
use chrono::Utc;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// CLI `--log-source` + 配套面（test / replay 共用，F-04）
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogCollectOptions {
    /// 显式 URI 或命名源（None = 取证关闭）
    pub log_source: Option<String>,
    /// 全局抓取预算：最多对前 N 个失败条目触发远程抓取（缺省 5）
    pub max_log_fetches: usize,
    /// 项目仓库 [logs.sources.*] 门控放行
    pub allow_project_log_sources: bool,
    /// 项目仓 ./.rupost/plugins 插件放行（§13：仓库可执行配置默认拒绝）
    pub allow_project_plugins: bool,
    /// N-1/W18：套件相邻配置发现基点（cwd 链未命中时上溯回退）
    pub config_base: Option<std::path::PathBuf>,
}

impl LogCollectOptions {
    pub fn from_arg(
        log_source: Option<String>,
        max_log_fetches: usize,
        allow_project_log_sources: bool,
        allow_project_plugins: bool,
    ) -> Self {
        Self {
            log_source,
            max_log_fetches: max_log_fetches.max(1),
            allow_project_log_sources,
            allow_project_plugins,
            config_base: None,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.log_source.as_deref().is_some_and(|s| !s.is_empty())
    }

    /// N-1/W18：套件相邻配置发现基点（套件文件/目录；None = 仅 cwd 链）
    pub fn with_config_base(mut self, base: Option<std::path::PathBuf>) -> Self {
        self.config_base = base;
        self
    }
}

/// 摘要渲染上限（02 ADR-4：AI 喂入硬上限对齐）
pub const EXCERPT_MAX_LINES: usize = 40;
pub const EXCERPT_MAX_BYTES: usize = 4 * 1024;

/// 从失败请求上下文构建 [`LogQuery`]（Q1-A：锚点独立提取，取响应侧
/// Traceparent/X-Request-Id/X-Trace-Id 候选——与 on_failure 钩子口径互不依赖）。
///
/// 时间窗 = `[now - duration - slack - 60s, now + 60s]`（抓取发生在失败之后，
/// 服务器时间戳落在请求持续期附近）。
pub fn build_query(
    request_id: Option<String>,
    trace_id: Option<String>,
    method: &str,
    url: &str,
    status: Option<u16>,
    duration_ms: u64,
) -> LogQuery {
    let now = Utc::now();
    let path = url::Url::parse(url)
        .map(|u| u.path().to_string())
        .unwrap_or_else(|_| "/".to_string());
    let start = now
        - chrono::Duration::milliseconds(i64::try_from(duration_ms).unwrap_or(0))
        - chrono::Duration::seconds(60);
    LogQuery {
        request_id: request_id.filter(|s| !s.is_empty()),
        trace_id: trace_id.filter(|s| !s.is_empty()),
        start_ts: start,
        end_ts: now + chrono::Duration::seconds(60),
        method: method.to_string(),
        path,
        status,
        max_lines: DEFAULT_MAX_LINES,
        max_bytes: 65_536,
    }
}

/// Q1-A 独立锚点提取（取证口径独立演进，**不复用** `on_failure::extract_trace_id`——
/// 该函数返回单一合并值供钩子 env；此处 request/trace 分列供日志源查询模板）。
/// `traceparent`（`00-<trace_id>-<span_id>-<flags>`）取第 2 段为 trace_id。
pub fn extract_anchors(headers: &reqwest::header::HeaderMap) -> (Option<String>, Option<String>) {
    let get = |name: &str| -> Option<String> {
        // lossy 还原（头值保真棘轮 P3）：非 UTF-8 值以 U+FFFD 呈现而非静默缺席——
        // 锚点 ID 为 spec-ASCII，lossy 改写不影响命中语义
        headers
            .get(name)
            .map(|v| String::from_utf8_lossy(v.as_bytes()).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let request_id = get("x-request-id");
    let trace_id = get("traceparent").and_then(|tp| {
        tp.split('-')
            .nth(1)
            .filter(|s| s.len() >= 16)
            .map(|s| s.to_string())
    });
    (request_id, trace_id)
}

/// 源路由 + 抓取（统一管道；三态上浮不打断批次——调用方决定呈现）
pub fn collect_result(
    opts: &LogCollectOptions,
    query: &LogQuery,
) -> Result<LogFetchResult, RupostError> {
    let source_arg = opts
        .log_source
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RupostError::LogSourceError("--log-source 未提供".to_string()))?;
    let config = crate::logs::resolve_logs_config_with_base(opts.config_base.as_deref())?;
    let resolved = resolve_log_source(
        source_arg,
        &config.sources,
        &config.project_sources,
        opts.allow_project_log_sources,
    )?;
    let result = match resolved {
        ResolvedSource::Uri(uri) => fetch_uri(&uri, query, opts)?,
        ResolvedSource::Named(spec, _origin) => fetch_named(*spec, query, opts)?,
    };
    Ok(result)
}

/// 显式 URI 路由（file/docker/compose/k8s/cmd/http/plugin）
fn fetch_uri(
    uri: &str,
    query: &LogQuery,
    opts: &LogCollectOptions,
) -> Result<LogFetchResult, RupostError> {
    if uri.starts_with("file://") {
        let mut spec = LogSourceSpec::named("cli");
        spec.path = Some(
            crate::logs::trust::file_uri_to_path(uri)?
                .to_string_lossy()
                .into_owned(),
        );
        spec.timezone = Some("utc".to_string());
        return Ok(FileLogSource::from_spec(spec)?.fetch(query));
    }
    if let Some(name) = uri.strip_prefix("plugin://").filter(|s| !s.is_empty()) {
        return invoke_plugin_by_name(name, query, opts.allow_project_plugins);
    }
    let (scheme, _rest) = uri
        .split_once("://")
        .ok_or_else(|| RupostError::LogSourceError(format!("URI 缺少 scheme: {uri:?}")))?;
    if matches!(scheme, "docker" | "compose" | "k8s") {
        let mut spec = LogSourceSpec::named("cli");
        spec.uri = Some(uri.to_string());
        return Ok(CliPresetSource::from_spec(spec)?.fetch(query));
    }
    if uri.starts_with("cmd://") {
        let line = crate::logs::sources::cmd::substitute_placeholders(
            uri.strip_prefix("cmd://").unwrap_or(uri),
            &[
                (
                    "request_id".to_string(),
                    query.request_id.clone().unwrap_or_default(),
                ),
                ("path".to_string(), query.path.clone()),
            ],
        );
        let mut spec = LogSourceSpec::named("cli");
        spec.source_type = "cmd".to_string();
        spec.argv = Some(crate::logs::sources::cmd::split_command_line(&line));
        return fetch_named(spec, query, opts);
    }
    if uri
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || uri
            .get(..8)
            .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
    {
        let mut spec = LogSourceSpec::named("cli");
        spec.url = Some(uri.to_string());
        return Ok(HttpLogSource::from_spec(spec)?.fetch(query));
    }
    Err(RupostError::LogSourceError(format!(
        "未支持的日志源 scheme {scheme:?}（file|http|docker|compose|k8s|cmd|plugin 可用）"
    )))
}

/// 命名源路由（source_type="type" 字段驱动）
fn fetch_named(
    spec: LogSourceSpec,
    query: &LogQuery,
    opts: &LogCollectOptions,
) -> Result<LogFetchResult, RupostError> {
    match spec.source_type.as_str() {
        "file" => Ok(FileLogSource::from_spec(spec)?.fetch(query)),
        "http" | "https" => Ok(HttpLogSource::from_spec(spec)?.fetch(query)),
        "docker" | "compose" | "k8s" => Ok(CliPresetSource::from_spec(spec)?.fetch(query)),
        "cmd" => {
            let argv = spec.argv.clone().ok_or_else(|| {
                RupostError::LogSourceError(format!("cmd 源 {:?} 缺少 argv", spec.name))
            })?;
            run_cmd_source(&spec.name, argv, query)
        }
        "plugin" => {
            let name = spec.plugin.clone().unwrap_or_else(|| spec.name.clone());
            invoke_plugin_by_name(&name, query, opts.allow_project_plugins)
        }
        other => Err(RupostError::LogSourceError(format!(
            "未知 source_type: {other:?}（file|http|docker|compose|k8s|cmd|plugin）"
        ))),
    }
}

/// cmd:// 源执行（StdCommandRunner：10s 超时 + 组杀 + 2MB 截断）
fn run_cmd_source(
    name: &str,
    argv: Vec<String>,
    query: &LogQuery,
) -> Result<LogFetchResult, RupostError> {
    let vars = [
        (
            "request_id".to_string(),
            query.request_id.clone().unwrap_or_default(),
        ),
        (
            "trace_id".to_string(),
            query.trace_id.clone().unwrap_or_default(),
        ),
        ("path".to_string(), query.path.clone()),
    ];
    let argv: Vec<String> = argv
        .into_iter()
        .map(|a| crate::logs::sources::cmd::substitute_placeholders(&a, &vars))
        .collect();
    let out = StdCommandRunner.run(&argv, &[], crate::logs::sources::cmd::CMD_TIMEOUT_MS)?;
    let code = out.code.unwrap_or(-1);
    if code != 0 {
        let stderr = mask_pii(&mask_inline_secrets(&String::from_utf8_lossy(&out.stderr)));
        return Err(RupostError::LogSourceError(format!(
            "cmd:// 退出码 {code}: {}",
            stderr.trim()
        )));
    }
    let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.to_string())
        .collect();
    Ok(finish_pipeline(name, &lines, query))
}

/// 统一安全出口收尾（归组 + 两级过滤 + 脱敏 + 截断 → 冻结结果面）
fn finish_pipeline(source_name: &str, lines: &[String], query: &LogQuery) -> LogFetchResult {
    let events = group_multiline(lines);
    let policy = RedactionPolicy::builtin();
    let slack = crate::logs::resolve_logs_config()
        .map(|c| c.time_window_slack_secs)
        .unwrap_or(crate::logs::types::DEFAULT_TIME_WINDOW_SLACK_SECS);
    let outcome = correlate_and_filter(&events, query, slack, &policy, 0);
    LogFetchResult {
        source_name: source_name.to_string(),
        status: if outcome.match_mode.is_some() {
            LogFetchStatus::Matched
        } else {
            LogFetchStatus::NoMatch
        },
        match_mode: outcome.match_mode,
        events: outcome.events,
        truncated: outcome.truncated,
        elapsed_ms: 0,
        concurrent_requests_in_window: None,
        warning: None,
        dropped_error_events: crate::logs::types::dropped_error_count(outcome.dropped_error_events),
    }
}

/// 脱敏摘要渲染（W16 契约：输出携带 `time_window` 等模式标记）+
/// 40 行 / 4KiB 上限 + 单事件续行保留（堆栈形态）
pub fn render_excerpt(result: &LogFetchResult) -> String {
    let mut out = String::new();
    match result.status {
        LogFetchStatus::SourceError => {
            let w = result
                .warning
                .as_deref()
                .unwrap_or("来源查询失败（无详情）");
            out.push_str(&format!(
                "[logs] source={} 状态=error: {w}\n",
                result.source_name
            ));
            return out;
        }
        LogFetchStatus::NoMatch => {
            out.push_str(&format!(
                "[logs] source={} 状态=no_match（无命中事件）\n",
                result.source_name
            ));
            return out;
        }
        LogFetchStatus::Matched => {}
    }
    let mode = match result.match_mode {
        Some(LogMatchMode::ExactCorrelationId) => "exact_correlation_id",
        Some(LogMatchMode::TimeWindowPath) => "time_window",
        Some(LogMatchMode::RawWindow) => "raw_window",
        None => "unknown",
    };
    out.push_str(&format!(
        "[logs] source={} match_mode={mode}（{} 条事件）\n",
        result.source_name,
        result.events.len()
    ));
    let mut lines = 0usize;
    let mut bytes = 0usize;
    for event in &result.events {
        for line in event.text.lines() {
            if lines >= EXCERPT_MAX_LINES || bytes + line.len() > EXCERPT_MAX_BYTES {
                out.push_str("…[truncated]\n");
                return out;
            }
            out.push_str(line);
            out.push('\n');
            lines += 1;
            bytes += line.len() + 1;
        }
    }
    if result.truncated {
        out.push_str("…[source truncated]\n");
    }
    if let Some(n) = result.dropped_error_events.filter(|&c| c > 0) {
        out.push_str(&format!(
            "…[dropped {n} error-marked events by budget -- narrow the query]\n"
        ));
    }
    out
}

// ---- plugin:// Stdio IPC（F-24）----

/// 候选插件发现：用户目录（`~/.rupost/plugins`，免门控）恒扫；项目仓
/// `./.rupost/plugins` **须 `allow_project_plugins` 显式放行**（§13 供应链
/// 姿态——仓库可执行配置默认拒绝，与既有插件执行门控同型）。
fn plugin_candidates(name: &str, allow_project_plugins: bool) -> Vec<PathBuf> {
    let mut dirs: Vec<(PathBuf, bool)> = vec![(
        PathBuf::from(".rupost").join("plugins"),
        allow_project_plugins,
    )];
    if let Some(home) = crate::platform::home_dir() {
        dirs.push((home.join(".rupost").join("plugins"), true));
    }
    plugin_candidates_in(&dirs, name)
}

/// 纯核（可注入目录表——门控决策表驱动锁定）
fn plugin_candidates_in(dirs: &[(PathBuf, bool)], name: &str) -> Vec<PathBuf> {
    let forms = [
        format!("rupost-plugin-{name}"),
        name.replace('-', "_"),
        name.to_string(),
    ];
    let mut out = Vec::new();
    for (dir, allowed) in dirs {
        if !allowed {
            continue;
        }
        for form in &forms {
            let exe = dir.join(form);
            if exe.exists() && !out.contains(&exe) {
                out.push(exe);
            }
        }
    }
    out
}

/// `plugin://<name>`：发现 → manifest 能力门 → Stdio IPC（无派生 since_secs）→
/// 输出（不可信面）交统一安全出口
fn invoke_plugin_by_name(
    name: &str,
    query: &LogQuery,
    allow_project_plugins: bool,
) -> Result<LogFetchResult, RupostError> {
    let exe = plugin_candidates(name, allow_project_plugins)
        .into_iter()
        .next()
        .ok_or_else(|| {
            RupostError::LogSourceError(format!(
                "plugin://{name} 未找到已安装插件（用户 ~/.rupost/plugins 或放行后的项目 .rupost/plugins；名字变体 rupost-plugin-{name} 皆尝试）"
            ))
        })?;
    // manifest：与可执行文件同名的 .json（rupost-plugin-x.json / x.json）
    let manifest_path = exe.with_extension("json");
    let manifest_raw = std::fs::read_to_string(&manifest_path).map_err(|_| {
        RupostError::LogSourceError(format!("插件 manifest 缺失: {}", manifest_path.display()))
    })?;
    let manifest: serde_json::Value = serde_json::from_str(&manifest_raw).map_err(|e| {
        RupostError::LogSourceError(format!(
            "插件 manifest 损坏（{}）: {e}",
            manifest_path.display()
        ))
    })?;
    let caps = manifest
        .get("capabilities")
        .and_then(|c| c.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect::<Vec<String>>()
        })
        .unwrap_or_default();
    let manifest_name = manifest
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(name)
        .to_string();
    crate::logs::sources::plugin::require_log_source_capability(&manifest_name, &caps)?;

    // IPC 请求信封（冻结：schema_version + query，无派生 since_secs）
    let request = serde_json::json!({
        "schema_version": "1.0",
        "query": query,
    });
    let request_json = serde_json::to_string(&request)
        .map_err(|e| RupostError::LogSourceError(format!("IPC 序列化失败: {e}")))?;

    // 执行：.py 经 python3；其余按可执行直调（10s 超时 + 组杀 + 2MB 截断）
    let is_script =
        exe.extension().and_then(|e| e.to_str()) == Some("py") || is_python_script(&exe);
    let mut argv: Vec<String> = Vec::new();
    if is_script {
        argv.push("python3".to_string());
    }
    argv.push(exe.to_string_lossy().into_owned());

    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]);
    command.stdin(Stdio::piped());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    crate::platform::configure_process_group(&mut command);
    let mut child = command.spawn().map_err(|e| {
        RupostError::LogSourceError(format!("插件进程启动失败（{}）: {e}", argv[0]))
    })?;
    let pg_guard = crate::platform::ProcessGroupGuard::new(Some(child.id()));
    {
        let mut stdin = child.stdin.take().expect("stdin piped");
        let _ = stdin.write_all(request_json.as_bytes());
    }
    // 同步轮询超时（fetch 为同步口径；CLI 场景阻塞可接受）
    let deadline = Instant::now() + std::time::Duration::from_millis(10_000);
    let mut status = None;
    while Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(s)) => {
                status = Some(s);
                break;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(25)),
            Err(e) => {
                let _ = pg_guard;
                return Err(RupostError::LogSourceError(format!(
                    "插件执行等待失败: {e}"
                )));
            }
        }
    }
    let Some(status) = status else {
        let _ = pg_guard; // Drop 组杀
        return Err(RupostError::LogSourceError(
            "插件执行超时（10s，进程组已终止）".to_string(),
        ));
    };
    let mut stdout_bytes = Vec::new();
    if let Some(mut o) = child.stdout.take() {
        use std::io::Read;
        let mut chunk = [0u8; 8192];
        loop {
            match o.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let take = n.min(2 * 1024 * 1024 - stdout_bytes.len());
                    stdout_bytes.extend_from_slice(&chunk[..take]);
                    if stdout_bytes.len() >= 2 * 1024 * 1024 {
                        break;
                    }
                }
            }
        }
    }
    if !status.success() {
        return Err(RupostError::LogSourceError(format!(
            "插件退出码 {:?}",
            status.code()
        )));
    }
    let raw = String::from_utf8_lossy(&stdout_bytes).into_owned();
    let resp: crate::logs::sources::plugin::IpcResponse = serde_json::from_str(raw.trim())
        .map_err(|e| RupostError::LogSourceError(format!("插件 IPC 响应不是合法三态 JSON: {e}")))?;
    if !resp.ok {
        let detail = resp
            .error
            .map(|e| mask_pii(&mask_inline_secrets(&e)))
            .unwrap_or_else(|| "插件报告失败（无 error 详情）".to_string());
        return Err(RupostError::LogSourceError(format!(
            "插件 {manifest_name}: {detail}"
        )));
    }
    // 插件输出不可信：事件文本过统一安全出口
    let lines: Vec<String> = resp
        .events
        .iter()
        .flat_map(|e: &LogEvent| e.text.lines().map(|l| l.to_string()).collect::<Vec<_>>())
        .collect();
    Ok(finish_pipeline(
        &format!("plugin://{manifest_name}"),
        &lines,
        query,
    ))
}

/// 嗅探 Python 脚本（无扩展名 shebang 形态）
fn is_python_script(path: &Path) -> bool {
    use std::io::Read;
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut head = [0u8; 2];
    f.read_exact(&mut head).is_ok() && &head == b"#!"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 查询构建：rid/trace 过空串、URL→path 提取、窗口含 duration 余量
    #[test]
    fn build_query_contract() {
        let q = build_query(
            Some("rid-1".to_string()),
            Some(String::new()),
            "GET",
            "http://h/api/orders/9",
            Some(500),
            250,
        );
        assert_eq!(q.request_id.as_deref(), Some("rid-1"));
        assert!(q.trace_id.is_none(), "空串锚点过滤");
        assert_eq!(q.path, "/api/orders/9");
        assert_eq!(q.status, Some(500));
        let span = (q.end_ts - q.start_ts).num_milliseconds();
        assert!(span >= 60_000, "窗口至少含 60s 余量: {span}");
    }

    /// 摘要渲染：模式标记（W16 契约 time_window）+ 40 行上限
    #[test]
    fn render_excerpt_modes_and_cap() {
        let mut r = finish_pipeline(
            "s",
            &["2026-12-04T10:00:00Z ERROR boom".to_string()],
            &build_query(None, None, "GET", "http://h/x", None, 0),
        );
        r.status = LogFetchStatus::Matched;
        r.match_mode = Some(LogMatchMode::TimeWindowPath);
        let text = render_excerpt(&r);
        assert!(text.contains("match_mode=time_window"), "{text}");

        // 41 行事件 → 40 行 + truncated 标记（近实时时间戳保证级 2 命中）
        let long_line = "x".repeat(10);
        let base = Utc::now() - chrono::Duration::seconds(30);
        let lines: Vec<String> = (0..50)
            .map(|i| {
                format!(
                    "{} ERROR {long_line} line{i}",
                    (base + chrono::Duration::seconds(i64::from(i)))
                        .format("%Y-%m-%dT%H:%M:%S%.9fZ")
                )
            })
            .collect();
        let mut r = finish_pipeline(
            "s",
            &lines,
            &build_query(None, None, "GET", "http://h/x", None, 0),
        );
        r.status = LogFetchStatus::Matched;
        r.match_mode = Some(LogMatchMode::ExactCorrelationId);
        let text = render_excerpt(&r);
        let count = text.lines().count();
        assert!(count <= EXCERPT_MAX_LINES + 3, "行数 {count} 超预算");
        assert!(text.contains("truncated"));
    }

    /// 预算面：LogCollectOptions 缺省与下限
    #[test]
    fn collect_options_contract() {
        assert!(!LogCollectOptions::default().is_enabled());
        assert!(
            LogCollectOptions::from_arg(Some("file:///x".to_string()), 5, false, false)
                .is_enabled()
        );
        assert_eq!(
            LogCollectOptions::from_arg(None, 0, false, false).max_log_fetches,
            1,
            "预算下限 1"
        );
    }

    /// Q1-A 独立锚点提取决策表：x-request-id / traceparent 第 2 段 / 空串过滤 /
    /// 无头 None。（反假守护：traceparent 改取第 1 段或全串 → 第 2/3 臂红）
    #[test]
    fn extract_anchors_decision_table() {
        use reqwest::header::HeaderMap;
        let mut h = HeaderMap::new();
        h.insert("x-request-id", "rid-42".parse().unwrap());
        h.insert(
            "traceparent",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"
                .parse()
                .unwrap(),
        );
        let (rid, trace) = extract_anchors(&h);
        assert_eq!(rid.as_deref(), Some("rid-42"));
        assert_eq!(trace.as_deref(), Some("4bf92f3577b34da6a3ce929d0e0e4736"));
        // 空串 rid 过滤
        let mut h = HeaderMap::new();
        h.insert("x-request-id", "  ".parse().unwrap());
        let (rid, _) = extract_anchors(&h);
        assert!(rid.is_none(), "空白锚点过滤");
        // 无头
        let (rid, trace) = extract_anchors(&HeaderMap::new());
        assert!(rid.is_none() && trace.is_none());
    }

    /// 插件发现门控决策表（S-高修复守护）：项目目录须旗标、用户目录免门控、
    /// 名字三形态皆可命中。（反假守护：删 allowed 臂 → 拒绝臂红）
    #[test]
    fn plugin_candidates_gating_table() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("proj");
        let user = dir.path().join("user");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&user).unwrap();
        std::fs::write(proj.join("rupost-plugin-demo"), "#!/bin/sh").unwrap();
        std::fs::write(user.join("demo"), "#!/bin/sh").unwrap();
        let dirs = vec![(proj.clone(), false), (user.clone(), true)];
        // 项目未放行 → 只命中用户形态（demo 原名）
        let hits = plugin_candidates_in(&dirs, "demo");
        assert_eq!(hits.len(), 1);
        assert!(hits[0].starts_with(&user), "未放行时项目插件不得被发现");
        // 项目放行 → 命中 rupost-plugin-demo + demo 两形态
        let dirs = vec![(proj.clone(), true), (user.clone(), true)];
        let hits = plugin_candidates_in(&dirs, "demo");
        assert_eq!(hits.len(), 2, "名字变体皆可命中: {hits:?}");
        // 下划线变体（"fake-logs" → "fake_logs"）
        std::fs::write(proj.join("fake_logs"), "x").unwrap();
        let hits = plugin_candidates_in(&dirs, "fake-logs");
        assert!(hits.iter().any(|p| p.ends_with("fake_logs")), "{hits:?}");
    }

    /// plugin:// 缺失 → 处方性错误（exit 2 类）
    #[test]
    fn plugin_missing_is_source_error() {
        let opts = LogCollectOptions::from_arg(
            Some("plugin://definitely-missing".to_string()),
            5,
            false,
            false,
        );
        let q = build_query(Some("rid".to_string()), None, "GET", "http://h/x", None, 0);
        let err = collect_result(&opts, &q).unwrap_err();
        assert!(matches!(err, RupostError::LogSourceError(_)));
    }

    /// A3（2026-12-07 审计）：大写 `HTTP://` / `HTTPS://` scheme 不得被拒为未支持 scheme，
    /// 须大小写无关路由至 HttpLogSource（反假守护：恢复大小写敏感 starts_with → 报未支持 scheme 变红）。
    #[test]
    fn uppercase_http_scheme_routes_to_http_source() {
        let opts = LogCollectOptions::from_arg(
            Some("HTTP://127.0.0.1:1/loki".to_string()),
            5,
            false,
            false,
        );
        let q = build_query(Some("rid".to_string()), None, "GET", "http://h/x", None, 0);
        let res = collect_result(&opts, &q).expect("HTTP:// 应路由至 HttpLogSource 并返回取证结果");
        assert_ne!(res.status, LogFetchStatus::Matched);
    }
}
