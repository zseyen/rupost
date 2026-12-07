//! M0 C0-3/C1-1 日志相关器守护（crate 外黑盒：走 `rupost::logs` 公共面）。
//!
//! 锁定契约（02-architecture-and-tech-choices.md §2.4）：多行归组续行规则、两级过滤（级 1 精确关联 ID 优先、
//! 级 2 时间窗+路径/错误标记、slack 松弛）、安全出口流水线（ANSI→策略→PII→截断）。

use chrono::{Duration, Utc};
use rupost::logs::correlate::{correlate_and_filter, group_multiline};
use rupost::logs::types::{LogEvent, LogFetchStatus, LogMatchMode, LogQuery};
use rupost::security::redact::RedactionPolicy;

fn query_with_ids(start: chrono::DateTime<Utc>, end: chrono::DateTime<Utc>) -> LogQuery {
    LogQuery {
        request_id: Some("rid-e2e-7".to_string()),
        trace_id: None,
        start_ts: start,
        end_ts: end,
        method: "GET".to_string(),
        path: "/api/orders/9".to_string(),
        status: Some(500),
        max_lines: 200,
        max_bytes: 65_536,
    }
}

#[test]
fn multiline_grouping_merges_stack_continuations() {
    let lines = vec![
        "2026-12-04T10:00:00Z ERROR order svc boom".to_string(),
        "    at com.order.Repo.find(Repo.java:77)".to_string(),
        "Caused by: java.net.SocketTimeoutException".to_string(),
        "2026-12-04T10:00:02Z unrelated info".to_string(),
    ];
    let events = group_multiline(&lines);
    assert_eq!(events.len(), 2, "栈帧续行并入首条: {events:?}");
    assert!(events[0].text.contains("at com.order.Repo"));
    assert!(events[0].text.contains("Caused by:"));
}

#[test]
fn exact_correlation_id_wins_over_time_window() {
    let now = Utc::now();
    let q = query_with_ids(now - Duration::seconds(100), now - Duration::seconds(95));
    let events = vec![
        LogEvent {
            timestamp: Some(now - Duration::seconds(2000)),
            text: "rid-e2e-7 remote ancestor".to_string(),
        },
        LogEvent {
            timestamp: Some(now - Duration::seconds(97)),
            text: "/api/orders/9 window noise".to_string(),
        },
    ];
    let policy = RedactionPolicy::builtin();
    let out = correlate_and_filter(&events, &q, 2, &policy, 0);
    assert_eq!(out.match_mode, Some(LogMatchMode::ExactCorrelationId));
    assert_eq!(out.events.len(), 1, "级 1 命中时窗口噪声不混入");
    assert!(out.events[0].text.contains("rid-e2e-7"));
}

#[test]
fn level2_time_window_uses_slack_and_marks_truncation() {
    let now = Utc::now();
    let mut q = query_with_ids(now - Duration::seconds(100), now - Duration::seconds(95));
    q.request_id = None; // 级 1 全局 0 命中 → 级 2 启用
    q.max_lines = 2;
    let events = vec![
        LogEvent {
            timestamp: Some(now - Duration::seconds(96)),
            text: "GET /api/orders/9 handler entry".to_string(),
        },
        LogEvent {
            timestamp: Some(now - Duration::seconds(96)),
            text: "ERROR db locked\nstack L2\nstack L3\nstack L4".to_string(),
        },
    ];
    let policy = RedactionPolicy::builtin();
    let out = correlate_and_filter(&events, &q, 2, &policy, 0);
    assert_eq!(out.match_mode, Some(LogMatchMode::TimeWindowPath));
    // 04/AF-4a 新契约：超预算时错误事件优先于 path-only 事件（旧锁「输入正序
    // 消费」正是尾部 ERROR 被丢的根因）
    assert_eq!(out.events.len(), 1);
    assert!(out.events[0].text.contains("ERROR db locked"));
    assert!(out.truncated, "max_lines=2 必须标 truncated");
    // PII 在安全出口被掩码
    let pii_events = vec![LogEvent {
        timestamp: Some(now - Duration::seconds(96)),
        text: "contact 13912345678 about /api/orders/9".to_string(),
    }];
    let pii_out = correlate_and_filter(&pii_events, &q, 2, &policy, 0);
    assert!(
        !pii_out.events[0].text.contains("13912345678"),
        "PII 必须被掩码: {:?}",
        pii_out.events[0].text
    );
}

#[test]
fn no_match_helper_builds_frozen_shape() {
    let r = rupost::logs::correlate::no_match("app", 12);
    assert_eq!(r.source_name, "app");
    assert_eq!(r.status, LogFetchStatus::NoMatch);
    assert!(r.events.is_empty());
    assert_eq!(r.elapsed_ms, 12);
}

/// 04（AF-4a）回归锁（外部 repro logs_query_default_path_truncation 场景原样）：
/// 1500 条 INFO + 末尾 ERROR、旧默认 path="/"、预算 200 行——旧实现按输入正序
/// 耗尽预算丢弃尾部 ERROR；修复后错误事件优先保留
#[test]
fn trailing_error_survives_line_budget_with_default_path() {
    let now = Utc::now();
    let mut q = query_with_ids(now - Duration::seconds(100), now - Duration::seconds(95));
    q.request_id = None;
    // 真实 path：INFO 行入选且与 ERROR 竞争预算（path="/" 缺省场景见 empty_path 测试）
    q.path = "/api/large".to_string();
    let mut events = Vec::new();
    for i in 0..1500 {
        events.push(LogEvent {
            timestamp: Some(now - Duration::seconds(99)),
            text: format!("INFO GET /api/large -> 200 seq={i}"),
        });
    }
    events.push(LogEvent {
        timestamp: Some(now - Duration::seconds(96)),
        text: "ERROR panic: db connection lost\nstack frame 1\nstack frame 2".to_string(),
    });
    let policy = RedactionPolicy::builtin();
    let out = correlate_and_filter(&events, &q, 2, &policy, 0);
    assert_eq!(out.match_mode, Some(LogMatchMode::TimeWindowPath));
    assert!(
        out.events.iter().any(|e| e.text.contains("ERROR panic")),
        "尾部 ERROR 必须优先于预算保留（旧实现按正序耗尽 200 行）: events={}",
        out.events.len()
    );
    assert!(out.truncated);
    assert_eq!(out.dropped_error_events, 0, "ERROR 已保留");
    assert!(out.dropped_events > 0);
    // 输出仍按时间序（稳定分区不打乱时序证据）
    let ts = |i: usize| out.events[i].timestamp;
    assert!(
        (1..out.events.len()).all(|i| ts(i - 1) <= ts(i)),
        "稳定分区必须保持时间序"
    );
}

/// 04（AF-4a）：path 缺省（"" 或旧值 "/"）→ 级 2 退化为「时间窗 + 错误标记」，
/// 访问日志行不再因 contains("/") 全量命中
#[test]
fn empty_path_is_no_evidence_only_error_markers_match() {
    let now = Utc::now();
    let mut q = query_with_ids(now - Duration::seconds(100), now - Duration::seconds(95));
    q.request_id = None;
    q.path = String::new();
    let events = vec![
        LogEvent {
            timestamp: Some(now - Duration::seconds(99)),
            text: "INFO GET /api/large -> 200".to_string(),
        },
        LogEvent {
            timestamp: Some(now - Duration::seconds(98)),
            text: "ERROR boom happened".to_string(),
        },
    ];
    let policy = RedactionPolicy::builtin();
    let out = correlate_and_filter(&events, &q, 2, &policy, 0);
    assert_eq!(out.match_mode, Some(LogMatchMode::TimeWindowPath));
    assert_eq!(out.events.len(), 1, "仅错误事件入选: {:?}", out.events);
    assert!(out.events[0].text.contains("ERROR boom"));
    assert_eq!(out.dropped_error_events, 0);
}

/// 04（AF-4a）：错误事件因预算被丢时必须如实计数（证据灭失提示面的数据源）
#[test]
fn dropped_error_count_reported_when_budget_excludes_errors() {
    let now = Utc::now();
    let mut q = query_with_ids(now - Duration::seconds(100), now - Duration::seconds(95));
    q.request_id = None;
    q.max_lines = 1;
    let events = vec![
        LogEvent {
            timestamp: Some(now - Duration::seconds(99)),
            text: "ERROR first boom".to_string(),
        },
        LogEvent {
            timestamp: Some(now - Duration::seconds(98)),
            text: "ERROR second boom".to_string(),
        },
    ];
    let policy = RedactionPolicy::builtin();
    let out = correlate_and_filter(&events, &q, 2, &policy, 0);
    assert_eq!(out.events.len(), 1, "预算 1 行只保留首条");
    assert!(out.truncated);
    assert_eq!(out.dropped_events, 1);
    assert_eq!(out.dropped_error_events, 1, "被丢事件中的错误必须计数");
}
