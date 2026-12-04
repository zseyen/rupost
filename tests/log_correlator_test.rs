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
    let (mode, selected, _) = correlate_and_filter(&events, &q, 2, &policy, 0);
    assert_eq!(mode, Some(LogMatchMode::ExactCorrelationId));
    assert_eq!(selected.len(), 1, "级 1 命中时窗口噪声不混入");
    assert!(selected[0].text.contains("rid-e2e-7"));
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
    let (mode, selected, truncated) = correlate_and_filter(&events, &q, 2, &policy, 0);
    assert_eq!(mode, Some(LogMatchMode::TimeWindowPath));
    assert_eq!(selected.len(), 2);
    assert!(truncated, "max_lines=2 必须标 truncated");
    // PII 在安全出口被掩码
    let pii_events = vec![LogEvent {
        timestamp: Some(now - Duration::seconds(96)),
        text: "contact 13912345678 about /api/orders/9".to_string(),
    }];
    let (_, selected, _) = correlate_and_filter(&pii_events, &q, 2, &policy, 0);
    assert!(
        !selected[0].text.contains("13912345678"),
        "PII 必须被掩码: {:?}",
        selected[0].text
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
