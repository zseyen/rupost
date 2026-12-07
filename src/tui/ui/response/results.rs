//! Results 臂（R3）：多请求执行结果摘要渲染。

use crate::tui::state::AppState;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Paragraph, Wrap},
};

pub(crate) fn render(frame: &mut Frame, area: Rect, block: Block<'static>, state: &AppState) {
    let t = state.palette();
    let mut lines: Vec<Line> = Vec::new();
    if state.run_total == 0 {
        lines.push(Line::from(Span::styled(
            "No run in this session. Trigger execution to collect results.",
            Style::default().fg(t.dim),
        )));
    } else {
        lines.push(Line::from(Span::styled(
            format!(
                "Run progress: {}/{} (selector: {})",
                state.run_results.len(),
                state.run_total,
                state.run_selector.as_deref().unwrap_or("-")
            ),
            Style::default().fg(t.info),
        )));
        lines.push(Line::from(""));
        for r in &state.run_results {
            let name = r
                .name
                .clone()
                .unwrap_or_else(|| format!("request #{}", r.request_number));
            let (status_text, color) = if r.skipped {
                ("SKIP".to_string(), t.dim)
            } else if r.success {
                (
                    format!(
                        "PASS {}",
                        r.status.map(|s| s.to_string()).unwrap_or_default()
                    ),
                    t.ok,
                )
            } else {
                (
                    format!("FAIL {}", r.error.clone().unwrap_or_default()),
                    t.err,
                )
            };
            let passed = r.assertions.iter().filter(|a| a.passed).count();
            lines.push(Line::from(vec![
                Span::styled(
                    format!("#{:<3} ", r.request_number),
                    Style::default().fg(t.dim),
                ),
                Span::styled(format!("{name} "), Style::default().fg(t.text)),
                Span::styled(
                    format!("{status_text} "),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("{}ms ", r.duration.as_millis()),
                    Style::default().fg(t.dim),
                ),
                Span::styled(
                    format!("[{}/{}]", passed, r.assertions.len()),
                    Style::default().fg(if passed == r.assertions.len() {
                        t.ok
                    } else {
                        t.err
                    }),
                ),
            ]));
            lines.push(Line::from(Span::styled(
                format!("     {}", r.url),
                Style::default().fg(t.dim),
            )));
        }
        if state.run_results.len() < state.run_total {
            lines.push(Line::from(Span::styled(
                format!("… running {}/{}", state.run_results.len(), state.run_total),
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            )));
        }
    }
    let mut paragraph = Paragraph::new(lines).block(block);
    if state.wrap_lines {
        paragraph = paragraph.wrap(Wrap { trim: false });
    }
    frame.render_widget(paragraph, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assertion::AssertionResult;
    use crate::runner::types::{ExecutionPhase, TestResult};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::widgets::Borders;
    use std::time::Duration;

    #[test]
    fn results_compact_assertions_and_wrap_renders_full_url() {
        let mut state = AppState::new();
        state.wrap_lines = true;
        state.run_total = 1;
        state.run_results.push(TestResult {
            source_line: None,
            request_number: 1,
            name: Some("capture-origin".to_string()),
            method: "GET".to_string(),
            url: "https://httpbingo.org/anything/very/long/endpoint/path".to_string(),
            status: Some(200),
            duration: Duration::from_millis(123),
            success: true,
            error: None,
            response: None,
            skipped: false,
            assertions: vec![AssertionResult {
                raw: "status == 200".to_string(),
                passed: true,
                message: None,
                expected: "200".to_string(),
                actual: Some("200".to_string()),
                stream_event_index: None,
            }],
            timing: None,
            diagnose_report: None,
            request: None,
            warnings: vec![],
            is_teardown: false,
            phase: ExecutionPhase::Main,
            degraded: false,
            plugin_duration_us: None,
            connect_span: None,
            timing_source: None,
            timing_attribution: None,
            sensitive_keys: vec![],
            no_redact_keys: vec![],
            log_excerpt: None,
        });

        let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
        terminal
            .draw(|f| {
                render(
                    f,
                    Rect::new(0, 0, 40, 12),
                    Block::default().borders(Borders::ALL),
                    &state,
                );
            })
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("[1/1]"), "应显示紧凑断言计数 [1/1]: {text}");
        assert!(
            text.contains("endpoint/path"),
            "wrap_lines=true 时应折行显示完整长 URL: {text}"
        );
    }
}
