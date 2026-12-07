use crate::tui::state::{AppState, Panel};
use crate::utils::text::truncate_chars;
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    widgets::{Block, Borders, Paragraph},
};

pub fn render(frame: &mut Frame, area: Rect, state: &AppState) {
    let t = state.palette();
    let focus = state.active_panel == Panel::Editor;
    let border_color = if focus { t.info } else { t.dim };

    // 计算总行数并渲染当前滚动行号
    let total_lines = state.editor_text.lines().count();
    let title = if state.active_sidebar_tab == crate::tui::state::SidebarTab::History
        && !state.history_list.is_empty()
    {
        let idx = state.history_state.selected_index;
        if idx < state.history_list.len() {
            let entry = &state.history_list[idx];
            // A2（2026-12-07 审计）：`&entry.id[..8]` 裸字节切片在字节 8 落入
            // 多字节码点内部时 panic（§10.1 同源事故）——SSOT 字符截断替代
            let short_id = truncate_chars(&entry.id, 8, "");
            format!(
                " Request Preview [History ID: {}] (Read-Only) | Run [Ctrl+Enter] ",
                short_id
            )
        } else {
            " Request Preview [History] (Read-Only) | Run [Ctrl+Enter] ".to_string()
        }
    } else if total_lines > 0 {
        format!(
            " Request Preview [Line {}/{}] (Read-Only) | Run [Ctrl+Enter] ",
            state.editor_scroll + 1,
            total_lines
        )
    } else {
        " Request Preview [Line 0/0] (Read-Only) | Run [Ctrl+Enter] ".to_string()
    };

    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color));

    let paragraph = Paragraph::new(state.editor_text.as_str())
        .block(block)
        .scroll((state.editor_scroll as u16, 0));

    frame.render_widget(paragraph, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::model::{HistoryEntry, RequestSnapshot, ResponseMeta};
    use crate::tui::state::SidebarTab;
    use ratatui::backend::TestBackend;
    use ratatui::{Terminal, layout::Rect};

    /// A2（2026-12-07 审计）：历史条目 id 含多字节字符且第 8 字节落在码点
    /// 内部时，标题渲染不得 panic——此前 `&entry.id[..8]` 裸字节切片
    /// （与 standards §10.1 记录的 history/printer.rs 事故同源）。
    /// 反假守护：恢复 `&entry.id[..8]` → 本测试 panic 变红。
    #[test]
    fn render_history_title_multibyte_id_does_not_panic() {
        let mut state = AppState::new();
        state.active_sidebar_tab = SidebarTab::History;
        state.history_list.push(HistoryEntry {
            id: "测试世界12345".to_string(), // [..8] 切点位于 '世' 码点内部（panic 触发形态）
            timestamp: chrono::Utc::now(),
            duration_ms: 1,
            request: RequestSnapshot {
                method: "GET".to_string(),
                url: "http://api.local/v1".to_string(),
                redacted_var_hints: Vec::new(),
                headers: reqwest::header::HeaderMap::new(),
                body: None,
                timeout: None,
            },
            source: Some("test".to_string()),
            response: ResponseMeta {
                status: 200,
                headers: reqwest::header::HeaderMap::new(),
                body: None,
            },
        });
        let mut terminal = Terminal::new(TestBackend::new(60, 6)).unwrap();
        terminal
            .draw(|frame| {
                render(frame, Rect::new(0, 0, 60, 6), &state);
            })
            .unwrap();
    }
}
