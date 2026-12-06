//! M0 C1-1（02-architecture-and-tech-choices.md §2.4）：多行归组、两级过滤与安全出口流水线——**纯函数**。
//!
//! 输入原始日志行，输出脱敏后的事件集与命中模式；所有判定可表驱动锁定。
//! 安全出口固定顺序：ANSI 剥离 → RedactionPolicy（含 D 类 secret）→
//! mask_pii → 200 行 / 64 KiB 截断（顺序不可换——先剥控制符再脱敏，防
//! ANSI 转义序列撕裂掩码模式）。

use super::types::{DEFAULT_MAX_LINES, LogEvent, LogFetchStatus, LogMatchMode, LogQuery};
use crate::security::redact::RedactionPolicy;
use chrono::{DateTime, Utc};

/// 单条事件最大行数上限（02-architecture-and-tech-choices.md §2.4：防畸形无时间戳大段文本把整文件粘成 1 条）
pub const MAX_EVENT_LINES: usize = 120;

/// 续行标记：以这些前缀开头的行并入上一条事件（Java/Kotlin/Rust/PY/通用栈帧）
const CONTINUATION_PREFIXES: [&str; 8] = [
    "at ",
    "Caused by:",
    "Traceback",
    "File \"",
    "... ",
    "stack backtrace:",
    "note:",
    "required by ",
];

/// 识别并剥离行首时间戳前缀（CRI / Docker `--timestamps` 形态）。
///
/// 支持形态：
/// - Docker：`2026-12-04T10:00:00.123456789Z message`
/// - CRI：`2026-12-04T10:00:00.123456Z stdout F message`
///
/// 返回 `(时间戳, 正文)`；非时间戳前缀返回 `(None, 原行)`。
pub fn strip_log_prefix(line: &str) -> (Option<DateTime<Utc>>, &str) {
    let trimmed = line.trim_start();
    // 方括号时间戳前缀（`[RFC3339] INFO ...`——logfmt/mock 靶场常见形态，N-1/W16）：
    // 先剥一层 `[`，head 尾随 `]` 在解析前剥除；短 token 走下方 sep<20 兜底原样返回
    let (trimmed, had_bracket) = match trimmed.strip_prefix('[') {
        Some(t) => (t, true),
        None => (trimmed, false),
    };
    // RFC3339 前缀至少 20 字符（`YYYY-MM-DDTHH:MM:SSZ`）；先找空白/制表分界
    let Some(sep) = trimmed.find(char::is_whitespace) else {
        return (None, line);
    };
    if sep < 20 {
        return (None, line);
    }
    let head_raw = &trimmed[..sep];
    let head = if had_bracket {
        head_raw.strip_suffix(']').unwrap_or(head_raw)
    } else {
        head_raw
    };
    let Ok(ts) = DateTime::parse_from_rfc3339(head) else {
        return (None, line);
    };
    let mut rest = &trimmed[sep..];
    // CRI 形态：时间戳后跟 `stdout|stderr` + `F|P` 标志，一并剥离
    for _ in 0..2 {
        let t = rest.trim_start();
        let Some(sp) = t.find(char::is_whitespace) else {
            break;
        };
        let tok = &t[..sp];
        if tok == "stdout" || tok == "stderr" || tok == "F" || tok == "P" {
            rest = &t[sp..];
        } else {
            break;
        }
    }
    (Some(ts.with_timezone(&Utc)), rest.trim_start())
}

/// 行是否为续行（02-architecture-and-tech-choices.md §2.4 判定，满足任一）：
/// 无新时间戳且以空白/制表符或已知栈帧标记开头；或带前缀时间戳但正文
/// 以缩进/栈帧标记开头（CRI 续行自带时间戳问题）。
fn is_continuation(stripped_ts: Option<DateTime<Utc>>, body: &str) -> bool {
    // 空白/制表符判定看**原始** body（trim 后永远不以空白开头）；
    // 栈帧标记看 trim 后正文
    let whitespace_led = body.starts_with(|c: char| c.is_whitespace());
    let body_trim = body.trim_start();
    let stack_marked = whitespace_led
        || CONTINUATION_PREFIXES
            .iter()
            .any(|p| body_trim.starts_with(p));
    match stripped_ts {
        None => stack_marked,
        Some(_) => stack_marked, // 带时间戳但正文是栈帧 → 同样并入
    }
}

/// 多行归组：原始行序列 → 归组事件（剥前缀时间戳入 [`LogEvent::timestamp`]）。
///
/// 行数硬上限 [`MAX_EVENT_LINES`]：超限按截断处理并入当前事件尾部
/// （不计入新事件），防畸形无时间戳大段文本把整文件粘成 1 条。
pub fn group_multiline(lines: &[String]) -> Vec<LogEvent> {
    let mut events: Vec<LogEvent> = Vec::new();
    let mut current_lines = 0usize;
    for line in lines {
        let (ts, body) = strip_log_prefix(line);
        let continues = !events.is_empty() && is_continuation(ts, body);
        if continues && current_lines < MAX_EVENT_LINES {
            let last = events.last_mut().unwrap();
            last.text.push('\n');
            last.text.push_str(body);
            current_lines += 1;
        } else {
            events.push(LogEvent {
                timestamp: ts,
                text: body.to_string(),
            });
            current_lines = 1;
        }
    }
    events
}

/// 错误级标记（02-architecture-and-tech-choices.md §2.4 级 2 白名单）：命中任一即视为「错误相关」事件
fn has_error_marker(text: &str) -> bool {
    ["ERROR", "FATAL", "PANIC", "Exception", "Traceback", "500"]
        .iter()
        .any(|m| text.contains(m))
}

/// 两级过滤判定（02-architecture-and-tech-choices.md §2.4）：
/// - 级 1 [`LogMatchMode::ExactCorrelationId`]：事件文本包含 request_id 或 trace_id；
/// - 级 2 [`LogMatchMode::TimeWindowPath`]（仅级 1 全局 0 命中时启用）：
///   时间戳落入 `[start - slack, end + slack]` 且含 `query.path` 或错误级标记；
/// - 兜底 [`LogMatchMode::RawWindow`]：无时间戳事件在级 2 中的降级窗口
///   （级 1 / 级 2 均 0 命中时按窗口尾部原始行兜底——由调用方以「未命中保留
///   尾部 N 行」实现，此处判定函数只回答「该事件属于哪一级」）。
pub fn classify_event(
    event: &LogEvent,
    query: &LogQuery,
    slack_secs: u32,
    level1_hit_exists: bool,
) -> Option<LogMatchMode> {
    // 级 1：精确关联 ID（两种锚点任一命中）
    let id_hit = query
        .request_id
        .as_deref()
        .is_some_and(|rid| !rid.is_empty() && event.text.contains(rid))
        || query
            .trace_id
            .as_deref()
            .is_some_and(|tid| !tid.is_empty() && event.text.contains(tid));
    if id_hit {
        return Some(LogMatchMode::ExactCorrelationId);
    }
    // 级 1 已有命中时不再降级（全局策略由调用方统计后决定级 2 是否启用）
    if level1_hit_exists {
        return None;
    }
    // 级 2：时间窗 +（path 或错误标记）。04/AF-4a：path 证据缺省（"" 或旧默认
    // "/"）不再当全匹配通配——级 2 退化为「时间窗 + 错误标记」，访问日志行
    // 不得因 contains("/") 全量命中挤占预算
    if let Some(ts) = event.timestamp {
        let slack = chrono::Duration::seconds(i64::from(slack_secs));
        let in_window = ts >= query.start_ts - slack && ts <= query.end_ts + slack;
        if in_window
            && (path_is_evidence(&query.path) && event.text.contains(&query.path)
                || has_error_marker(&event.text))
        {
            return Some(LogMatchMode::TimeWindowPath);
        }
        return None;
    }
    // 无时间戳：级 2 候选但需内容证据（path / 错误标记）
    if path_is_evidence(&query.path) && event.text.contains(&query.path)
        || has_error_marker(&event.text)
    {
        return Some(LogMatchMode::RawWindow);
    }
    None
}

/// 04（AF-4a）：path 是否构成级 2 内容证据——空串或旧默认 "/" 均不构成
fn path_is_evidence(path: &str) -> bool {
    !path.is_empty() && path != "/"
}

/// 后处理总入口（02-architecture-and-tech-choices.md §2.4 两级过滤 + 安全出口流水线）。
///
/// 返回 `(命中模式, 脱敏事件集, 截断标记, 窗内并发数)`；
/// `match_mode` 为 `None` 对应 [`LogFetchStatus::NoMatch`]。
pub fn correlate_and_filter(
    raw_events: &[LogEvent],
    query: &LogQuery,
    slack_secs: u32,
    policy: &RedactionPolicy,
    concurrent_requests: usize,
) -> CorrelateOutcome {
    let level1_hit_exists = raw_events.iter().any(|e| {
        query
            .request_id
            .as_deref()
            .is_some_and(|rid| !rid.is_empty() && e.text.contains(rid))
            || query
                .trace_id
                .as_deref()
                .is_some_and(|tid| !tid.is_empty() && e.text.contains(tid))
    });

    let mut matched_mode: Option<LogMatchMode> = None;
    let mut selected: Vec<LogEvent> = Vec::new();
    for event in raw_events {
        if let Some(mode) = classify_event(event, query, slack_secs, level1_hit_exists) {
            if matched_mode.is_none() {
                matched_mode = Some(mode);
            }
            selected.push(event.clone());
        }
    }

    // 04（AF-4a）：预算消费前估算——超预算时错误标记事件优先保留（归并的堆栈
    // 行随事件整体），稳定分区保持时序；未超预算不重排（时序即证据）
    let total_lines: usize = selected.iter().map(|e| e.text.lines().count()).sum();
    let total_bytes: usize = selected.iter().map(|e| e.text.len()).sum();
    let need_rank = total_lines > query.max_lines.max(1) || total_bytes > query.max_bytes.max(1);
    let mut ordered = selected;
    if need_rank {
        let (errs, rest): (Vec<_>, Vec<_>) =
            ordered.into_iter().partition(|e| has_error_marker(&e.text));
        ordered = errs;
        ordered.extend(rest);
    }

    // 安全出口流水线：ANSI 剥离 → 策略脱敏 → PII 掩码 → 截断
    let mut truncated = false;
    let mut lines_budget = query.max_lines.max(1);
    let mut bytes_budget = query.max_bytes.max(1);
    let mut out: Vec<LogEvent> = Vec::new();
    let mut kept = 0usize;
    for event in &ordered {
        let clean = strip_ansi(&event.text);
        let masked = policy.mask_free_text_and_secrets(&clean);
        let masked = crate::security::redact::mask_pii(&masked);
        if lines_budget == 0 || bytes_budget == 0 {
            truncated = true;
            break;
        }
        let mut text = masked;
        // 单事件内行/字节预算
        let mut kept_lines = 0usize;
        let mut kept_bytes = 0usize;
        let mut cut = false;
        for l in text.lines() {
            let lb = l.len() + 1;
            if kept_lines >= lines_budget || kept_bytes + lb > bytes_budget {
                cut = true;
                break;
            }
            kept_lines += 1;
            kept_bytes += lb;
        }
        if cut {
            truncated = true;
        }
        lines_budget -= kept_lines;
        bytes_budget = bytes_budget.saturating_sub(kept_bytes);
        if cut {
            text.truncate(kept_bytes.saturating_sub(1));
            text.push_str("\n…[truncated]");
        }
        out.push(LogEvent {
            timestamp: event.timestamp,
            text,
        });
        kept += 1;
    }
    let dropped_events = ordered.len() - kept;
    // 前提：上方循环对 ordered 顺序推入、预算耗尽即 break——kept 即首个被丢弃
    // 事件下标；若改变循环形状（条件推入/提前 continue），此处必须同步重算
    let dropped_error_events = ordered[kept..]
        .iter()
        .filter(|e| has_error_marker(&e.text))
        .count();
    // 04（AF-4a）：排序选中的子集按时间序回排——错误优先解决「保留谁」，
    // 时序回排解决「证据以何种顺序呈现」；无时间戳事件（RawWindow）本无
    // 时序可循，保持分区相对序
    if need_rank && out.iter().all(|e| e.timestamp.is_some()) {
        out.sort_by_key(|e| e.timestamp);
    }
    let _ = concurrent_requests; // F-28 计数由 C1-4 接线层附加到 LogFetchResult
    CorrelateOutcome {
        match_mode: matched_mode,
        events: out,
        truncated,
        dropped_events,
        dropped_error_events,
    }
}

/// 相关裁决结果（04/AF-4a：附预算截断的丢弃计数——出口据此提示「丢弃 N 条
/// 其中 M 条含错误标记」，Agent 得知证据灭失应加窄条件）
pub struct CorrelateOutcome {
    pub match_mode: Option<LogMatchMode>,
    pub events: Vec<LogEvent>,
    pub truncated: bool,
    /// 预算耗尽后整体丢弃的事件数
    pub dropped_events: usize,
    /// 丢弃事件中含错误标记（ERROR/FATAL/PANIC/Exception/Traceback/500）的条数
    pub dropped_error_events: usize,
}

/// 剥离 ANSI 转义序列（CSI `ESC [ ... 终止符` 与双字符序列 `ESC X`）
pub fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('[') => {
                chars.next();
                // CSI：吃掉参数字节 0x30–0x3F 与中间字节 0x20–0x2F，直到终止符 0x40–0x7E
                while let Some(&n) = chars.peek() {
                    chars.next();
                    if ('\u{40}'..='\u{7e}').contains(&n) {
                        break;
                    }
                }
            }
            Some(_) => {
                chars.next(); // 双字符转义：ESC + 单字符
            }
            None => {}
        }
    }
    out
}

/// 空结果便捷构造（来源三态装配用）
pub fn no_match(source_name: impl Into<String>, elapsed_ms: u64) -> super::types::LogFetchResult {
    super::types::LogFetchResult {
        source_name: source_name.into(),
        status: LogFetchStatus::NoMatch,
        match_mode: None,
        events: Vec::new(),
        truncated: false,
        elapsed_ms,
        concurrent_requests_in_window: None,
        warning: None,
        dropped_error_events: None,
    }
}

/// 行数/字节截断是否触顶（report 标记 truncated 用）
pub fn is_truncation_imminent(line_count: usize, byte_count: usize, query: &LogQuery) -> bool {
    line_count >= DEFAULT_MAX_LINES || byte_count >= query.max_bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::redact::RedactionPolicy;

    fn ts(secs_ago: i64) -> DateTime<Utc> {
        Utc::now() - chrono::Duration::seconds(secs_ago)
    }

    fn query_at(start: DateTime<Utc>, end: DateTime<Utc>, path: &str) -> LogQuery {
        LogQuery {
            request_id: Some("rid-42".to_string()),
            trace_id: Some("trace-abc".to_string()),
            start_ts: start,
            end_ts: end,
            method: "GET".to_string(),
            path: path.to_string(),
            status: Some(500),
            max_lines: DEFAULT_MAX_LINES,
            max_bytes: 65_536,
        }
    }

    // ---- strip_log_prefix ----

    #[test]
    fn test_strip_log_prefix_docker_and_cri() {
        // Docker --timestamps
        let line = "2026-12-04T10:00:00.123456789Z user login failed";
        let (t, body) = strip_log_prefix(line);
        assert!(t.is_some());
        assert_eq!(body, "user login failed");
        // CRI：时间戳 + 流 + 标志
        let line = "2026-12-04T10:00:00.123456Z stdout F k8s line";
        let (t, body) = strip_log_prefix(line);
        assert!(t.is_some());
        assert_eq!(body, "k8s line");
        // 非时间戳行原样
        let (t, body) = strip_log_prefix("plain line 2026 text");
        assert!(t.is_none());
        assert_eq!(body, "plain line 2026 text");
        // 单词行不 panic
        let (t, _) = strip_log_prefix("notimestamp");
        assert!(t.is_none());
        // 方括号时间戳（N-1/W16 靶场实测形态：[RFC3339] INFO ...）——
        // mock/logfmt 常见 `[<ts>]` 前缀，此前判 None 导致时间窗回退失明（RawWindow）
        let line = "[2026-12-04T10:00:00.123Z] INFO request_id=rid-7 GET /api/boom -> 500";
        let (t, body) = strip_log_prefix(line);
        assert!(t.is_some(), "方括号时间戳必须可解析: {line}");
        assert_eq!(body, "INFO request_id=rid-7 GET /api/boom -> 500");
        // 方括号 + CRI 双前缀叠加
        let line = "[2026-12-04T10:00:00.123456Z] stdout F k8s line";
        let (t, body) = strip_log_prefix(line);
        assert!(t.is_some());
        assert_eq!(body, "k8s line");
        // 方括号但内部非时间戳 → 原样（不误剥）
        let (t, body) = strip_log_prefix("[warn] something");
        assert!(t.is_none());
        assert_eq!(body, "[warn] something");
    }

    // ---- group_multiline ----

    #[test]
    fn test_group_multiline_continuation_rules() {
        let lines = vec![
            "2026-12-04T10:00:00Z ERROR oops".to_string(),
            "    at com.example.Foo.bar(Foo.java:42)".to_string(),
            "Caused by: java.lang.IllegalStateException".to_string(),
            "2026-12-04T10:00:01Z next event".to_string(),
            "Traceback (most recent call last):".to_string(),
            "  File \"app.py\", line 9".to_string(),
            "stack backtrace:".to_string(),
        ];
        let events = group_multiline(&lines);
        // Traceback 是续行标记（02-architecture-and-tech-choices.md §2.4 逐字规范）——无新时间戳时并入前条
        assert_eq!(events.len(), 2, "归组为 2 条: {events:?}");
        assert!(events[0].text.contains("at com.example"));
        assert!(events[0].text.contains("Caused by:"));
        assert!(events[1].text.contains("next event"));
        assert!(events[1].text.contains("Traceback"));
        assert!(events[1].text.contains("app.py"));
        assert!(events[1].text.contains("stack backtrace:"));
        // 前缀时间戳被剥入 timestamp 字段
        assert!(events[0].timestamp.is_some());
    }

    /// 120 行上限：无时间戳大段文本不会把整文件粘成 1 条
    #[test]
    fn test_group_multiline_line_cap() {
        let mut lines = vec!["2026-12-04T10:00:00Z head".to_string()];
        lines.extend(std::iter::repeat_n("   indented cont".to_string(), 200));
        let events = group_multiline(&lines);
        // head + 119 续行（cap 120），其后溢出续行各自成新事件
        assert!(events.len() > 1, "超限续行必须另起事件: {}", events.len());
        assert_eq!(events[0].text.lines().count(), MAX_EVENT_LINES);
    }

    // ---- classify_event / correlate_and_filter ----

    #[test]
    fn test_two_tier_filter_decision_table() {
        let start = ts(100);
        let end = ts(95);
        let q = query_at(start, end, "/api/users/7");

        // 级 1：request_id 命中（无论时间窗）
        let far = LogEvent {
            timestamp: Some(ts(999_999)),
            text: "rid-42 handled".to_string(),
        };
        assert_eq!(
            classify_event(&far, &q, 2, false),
            Some(LogMatchMode::ExactCorrelationId)
        );
        // 级 1：trace_id 命中
        let via_trace = LogEvent {
            timestamp: None,
            text: "trace for trace-abc done".to_string(),
        };
        assert_eq!(
            classify_event(&via_trace, &q, 2, false),
            Some(LogMatchMode::ExactCorrelationId)
        );
        // 级 1 已命中 → 级 2 不再收编（防窗口噪声淹没精确证据）
        let window_noise = LogEvent {
            timestamp: Some(ts(98)),
            text: "/api/users/7 handled".to_string(),
        };
        assert_eq!(classify_event(&window_noise, &q, 2, true), None);
        // 级 2：窗内 + path
        assert_eq!(
            classify_event(&window_noise, &q, 2, false),
            Some(LogMatchMode::TimeWindowPath)
        );
        // 级 2：窗内 + 错误标记（无 path）——start 与 end 之间
        let error_marked = LogEvent {
            timestamp: Some(end - chrono::Duration::seconds(1)),
            text: "ERROR db timeout".to_string(),
        };
        assert_eq!(
            classify_event(&error_marked, &q, 2, false),
            Some(LogMatchMode::TimeWindowPath)
        );
        // slack 前边界内：start - slack（恰在边界）→ 收
        let at_slack_edge = LogEvent {
            timestamp: Some(start - chrono::Duration::seconds(2)),
            text: "ERROR db timeout".to_string(),
        };
        assert_eq!(
            classify_event(&at_slack_edge, &q, 2, false),
            Some(LogMatchMode::TimeWindowPath)
        );
        // slack 前边界外：start - slack - 1s → 不收
        let outside = LogEvent {
            timestamp: Some(start - chrono::Duration::seconds(3)),
            text: "ERROR db timeout".to_string(),
        };
        assert_eq!(classify_event(&outside, &q, 2, false), None);
        // 无时间戳 + path 证据 → RawWindow
        let raw = LogEvent {
            timestamp: None,
            text: "GET /api/users/7 slow".to_string(),
        };
        assert_eq!(
            classify_event(&raw, &q, 2, false),
            Some(LogMatchMode::RawWindow)
        );
        // 无时间戳无证据 → None
        let no_evidence = LogEvent {
            timestamp: None,
            text: "routine info".to_string(),
        };
        assert_eq!(classify_event(&no_evidence, &q, 2, false), None);
    }

    /// 安全出口流水线：ANSI 剥离 → 策略脱敏 → PII → 截断（顺序与上限锁定）
    #[test]
    fn test_safety_pipeline_order_and_caps() {
        let start = ts(100);
        let end = ts(95);
        let mut q = query_at(start, end, "/api/users/7");
        q.max_lines = 3;
        q.max_bytes = 65_536;

        let mut policy = RedactionPolicy::builtin();
        policy = policy.with_key_overrides(&["api_key".to_string()], &[]);

        let raw_events = vec![LogEvent {
            timestamp: Some(ts(98)),
            text: "\u{1b}[31mGET /api/users/7\u{1b}[0m api_key=sk-pipe-secret-1 phone=13812345678"
                .to_string(),
        }];
        let out = correlate_and_filter(&raw_events, &q, 2, &policy, 0);
        assert_eq!(out.match_mode, Some(LogMatchMode::TimeWindowPath));
        assert!(!out.truncated);
        let text = &out.events[0].text;
        assert!(!text.contains('\u{1b}'), "ANSI 必须剥离: {text:?}");
        assert!(
            !text.contains("sk-pipe-secret-1"),
            "策略键必须脱敏: {text:?}"
        );
        assert!(!text.contains("13812345678"), "PII 必须掩码: {text:?}");
        assert!(text.contains("/api/users/7"), "路径保留: {text:?}");

        // 行数截断：多事件超 max_lines=3 → truncated 标记
        let many: Vec<LogEvent> = (0..3)
            .map(|i| LogEvent {
                timestamp: Some(ts(98)),
                text: format!("2026 GET /api/users/7 ERROR line-{i}\nextra-a\nextra-b\nextra-c"),
            })
            .collect();
        let out = correlate_and_filter(&many, &q, 2, &policy, 0);
        assert!(out.truncated, "超行必须标 truncated");
    }

    /// 级 1 全局 0 命中才启用级 2（关联语义锁定：有精确证据就不收窗口噪声）
    #[test]
    fn test_level2_only_when_level1_empty() {
        let q = query_at(ts(100), ts(95), "/api/users/7");
        let events = vec![
            LogEvent {
                timestamp: Some(ts(98)),
                text: "rid-42 boom".to_string(),
            },
            LogEvent {
                timestamp: Some(ts(97)),
                text: "/api/users/7 noise".to_string(),
            },
        ];
        let policy = RedactionPolicy::builtin();
        let out = correlate_and_filter(&events, &q, 2, &policy, 0);
        assert_eq!(out.match_mode, Some(LogMatchMode::ExactCorrelationId));
        assert_eq!(out.events.len(), 1, "级 1 命中时级 2 事件不得混入");
        assert!(out.events[0].text.contains("rid-42"));
    }

    // ---- strip_ansi ----

    #[test]
    fn test_strip_ansi_variants() {
        assert_eq!(strip_ansi("\u{1b}[31mred\u{1b}[0m"), "red");
        assert_eq!(strip_ansi("\u{1b}[1;34;2mnavy\u{1b}[0m ok"), "navy ok");
        assert_eq!(strip_ansi("\u{1b}Gdouble"), "double");
        assert_eq!(strip_ansi("no escapes"), "no escapes");
        // 参数含中间字节（如私有序列）
        assert_eq!(strip_ansi("\u{1b}[?25hvisible"), "visible");
        // 裸 ESC 结尾不 panic
        assert_eq!(strip_ansi("tail\u{1b}"), "tail");
        // 中文与 ANSI 混排
        assert_eq!(strip_ansi("\u{1b}[32m成功\u{1b}[0m"), "成功");
    }
}
