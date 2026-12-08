//! TUI 键位注册表——键位知识的单一事实来源（wedge P1 SSOT）。
//!
//! 此前键位知识散落三处且各自漂移：帮助面板（popups.rs，仅 10 键）、状态栏提示
//! （status_bar.rs，缺增量键）、键位手册（doc/tui/keybindings.md，曾整份丢失）。
//! 现三者同源消费本注册表，并由三个守护测试锁死回潮：
//! - `test_status_hints_reference_registered_keys`：状态栏引用的键必须在册
//! - `test_doc_syncs_with_registry`：keybindings.md 与注册表双向一致
//! - `test_ratchet_every_routed_key_is_registered`：handlers 实际路由的键
//!   （字面量扫描）必须在册——新增键不注册即红
//!
//! 新增按键的操作顺序：①本表加行 ②状态栏按需挑入 status_hints ③重新生成
//! doc/tui/keybindings.md 对应行（格式见该文件头注）。

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Global,
    Files,
    History,
    Editor,
    Response,
    Modal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Accent,
    Info,
    Ok,
}

pub struct KeyBinding {
    /// 展示形态（如 "Ctrl+Enter / Ctrl+R"、"h/l (←/→)"、"#"）
    pub key: &'static str,
    pub scope: Scope,
    /// 帮助面板与手册中的动作描述
    pub action: &'static str,
    pub tone: Tone,
}

/// 全量键位注册表（帮助面板与手册的唯一数据源）
pub const REGISTRY: &[KeyBinding] = &[
    // ---- Global ----
    KeyBinding {
        key: ",",
        scope: Scope::Global,
        action: "Toggle dark/light theme",
        tone: Tone::Accent,
    },
    KeyBinding {
        key: "?",
        scope: Scope::Global,
        action: "Toggle this help panel",
        tone: Tone::Accent,
    },
    KeyBinding {
        key: "z",
        scope: Scope::Global,
        action: "Toggle zoom for active panel",
        tone: Tone::Accent,
    },
    KeyBinding {
        key: "w",
        scope: Scope::Global,
        action: "Toggle line wrap in preview/results",
        tone: Tone::Accent,
    },
    KeyBinding {
        key: "q",
        scope: Scope::Global,
        action: "Safe quit (unsaved-changes gate)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "Tab",
        scope: Scope::Global,
        action: "Switch active panels (Files -> Editor -> Response)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "BackTab",
        scope: Scope::Global,
        action: "Cycle panels in reverse",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "Esc",
        scope: Scope::Global,
        action: "Close popup / return to Files panel",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "A",
        scope: Scope::Global,
        action: "Quick auth: set Authorization header",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "E",
        scope: Scope::Global,
        action: "Open current file in external editor",
        tone: Tone::Info,
    },
    // ---- Files sidebar ----
    KeyBinding {
        key: "h/l (←/→)",
        scope: Scope::Files,
        action: "Switch sub-tab (Files <-> History) / fold directory",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "j/k",
        scope: Scope::Files,
        action: "Move selection (mouse click supported)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "Enter",
        scope: Scope::Files,
        action: "Open file in editor",
        tone: Tone::Ok,
    },
    KeyBinding {
        key: "n",
        scope: Scope::Files,
        action: "New file (quick create)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "p / P",
        scope: Scope::Files,
        action: "Toggle full file path display",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "/",
        scope: Scope::Files,
        action: "Filter files (live, Esc clears)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "r / R",
        scope: Scope::Files,
        action: "Run selected file",
        tone: Tone::Ok,
    },
    // ---- History tab ----
    KeyBinding {
        key: "Enter",
        scope: Scope::History,
        action: "Restore request to editor",
        tone: Tone::Ok,
    },
    KeyBinding {
        key: "G",
        scope: Scope::History,
        action: "Generate .http from history entry",
        tone: Tone::Info,
    },
    // ---- Editor ----
    KeyBinding {
        key: "Ctrl+Enter / Ctrl+R",
        scope: Scope::Editor,
        action: "Send current HTTP request",
        tone: Tone::Ok,
    },
    KeyBinding {
        key: "Ctrl+S",
        scope: Scope::Editor,
        action: "Save execution snapshot (masked)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "W",
        scope: Scope::Editor,
        action: "Open WebSocket interactive session",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "S",
        scope: Scope::Editor,
        action: "Compose WebSocket send frame",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "D",
        scope: Scope::Editor,
        action: "Close WebSocket session",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "#",
        scope: Scope::Editor,
        action: "Single-request selector (#3 or @name)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "X / Shift+X",
        scope: Scope::Editor,
        action: "Export curl (Shift+X keeps credentials verbatim)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "V",
        scope: Scope::Editor,
        action: "Replay latest snapshot",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "M",
        scope: Scope::Editor,
        action: "Toggle local mock server",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "I",
        scope: Scope::Editor,
        action: "AI translate to assertions",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "j/k · PgUp/PgDn",
        scope: Scope::Editor,
        action: "Scroll editor",
        tone: Tone::Info,
    },
    // ---- Response / debug ----
    KeyBinding {
        key: "j/k",
        scope: Scope::Response,
        action: "Scroll response",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "h/l (←/→)",
        scope: Scope::Response,
        action: "Switch detail tabs",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "/",
        scope: Scope::Response,
        action: "Search response (Enter submits, n/N jump)",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "Up/Down",
        scope: Scope::Response,
        action: "Scroll line",
        tone: Tone::Info,
    },
    // ---- Modals & confirm ----
    KeyBinding {
        key: "Enter",
        scope: Scope::Modal,
        action: "Submit input",
        tone: Tone::Ok,
    },
    KeyBinding {
        key: "Esc",
        scope: Scope::Modal,
        action: "Cancel input / close popup",
        tone: Tone::Info,
    },
    KeyBinding {
        key: "y / Y",
        scope: Scope::Modal,
        action: "Confirm discard (unsaved dialog)",
        tone: Tone::Ok,
    },
    KeyBinding {
        key: "n / N",
        scope: Scope::Modal,
        action: "Cancel (unsaved dialog)",
        tone: Tone::Info,
    },
];

pub fn find(key: &str) -> Option<&'static KeyBinding> {
    REGISTRY.iter().find(|b| b.key == key)
}

/// 帮助面板按分组的遍历顺序
pub const HELP_SCOPES: &[(Scope, &str)] = &[
    (Scope::Global, "Global"),
    (Scope::Files, "Files sidebar"),
    (Scope::History, "History tab"),
    (Scope::Editor, "Editor"),
    (Scope::Response, "Response / debug"),
    (Scope::Modal, "Modals & confirm"),
];

// ---------------------------------------------------------------------------
// 状态栏提示子集（label 随面板语境变化，故与 action 分离；key 必须在册）
// ---------------------------------------------------------------------------

pub enum StatusPanel {
    Files,
    History,
    Editor,
    Response,
}

pub struct StatusHint {
    pub key: &'static str,
    pub label: &'static str,
    pub tone: Tone,
}

pub fn status_hints(panel: StatusPanel) -> &'static [StatusHint] {
    match panel {
        StatusPanel::Files => &[
            StatusHint {
                key: "q",
                label: "Quit",
                tone: Tone::Accent,
            },
            StatusHint {
                key: "?",
                label: "Help",
                tone: Tone::Accent,
            },
            StatusHint {
                key: "Tab",
                label: "Focus Editor",
                tone: Tone::Info,
            },
            StatusHint {
                key: "h/l (←/→)",
                label: "Switch Tab",
                tone: Tone::Info,
            },
            StatusHint {
                key: "j/k",
                label: "Select",
                tone: Tone::Info,
            },
            StatusHint {
                key: "Enter",
                label: "Edit File",
                tone: Tone::Ok,
            },
            StatusHint {
                key: "p / P",
                label: "Toggle Path",
                tone: Tone::Info,
            },
            StatusHint {
                key: "n",
                label: "New File",
                tone: Tone::Info,
            },
            StatusHint {
                key: "/",
                label: "Filter",
                tone: Tone::Info,
            },
            StatusHint {
                key: "r / R",
                label: "Run",
                tone: Tone::Ok,
            },
        ],
        StatusPanel::History => &[
            StatusHint {
                key: "q",
                label: "Quit",
                tone: Tone::Accent,
            },
            StatusHint {
                key: "?",
                label: "Help",
                tone: Tone::Accent,
            },
            StatusHint {
                key: "Tab",
                label: "Focus Editor",
                tone: Tone::Info,
            },
            StatusHint {
                key: "h/l (←/→)",
                label: "Switch Tab",
                tone: Tone::Info,
            },
            StatusHint {
                key: "j/k",
                label: "Select",
                tone: Tone::Info,
            },
            StatusHint {
                key: "Enter",
                label: "Load History",
                tone: Tone::Ok,
            },
            StatusHint {
                key: "G",
                label: "Generate .http",
                tone: Tone::Info,
            },
        ],
        StatusPanel::Editor => &[
            StatusHint {
                key: "q",
                label: "Quit",
                tone: Tone::Accent,
            },
            StatusHint {
                key: "?",
                label: "Help",
                tone: Tone::Accent,
            },
            StatusHint {
                key: "Tab",
                label: "Focus Response",
                tone: Tone::Info,
            },
            StatusHint {
                key: "Ctrl+Enter / Ctrl+R",
                label: "Run Request",
                tone: Tone::Ok,
            },
            StatusHint {
                key: "Ctrl+S",
                label: "Save",
                tone: Tone::Info,
            },
        ],
        StatusPanel::Response => &[
            StatusHint {
                key: "q",
                label: "Quit",
                tone: Tone::Accent,
            },
            StatusHint {
                key: "?",
                label: "Help",
                tone: Tone::Accent,
            },
            StatusHint {
                key: "Tab",
                label: "Focus Sidebar",
                tone: Tone::Info,
            },
            StatusHint {
                key: "j/k",
                label: "Scroll Response",
                tone: Tone::Info,
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// 状态栏引用的键必须全部在册（防 hint 表漂移出注册表）
    #[test]
    fn test_status_hints_reference_registered_keys() {
        for (key, _) in status_hints(StatusPanel::Files)
            .iter()
            .map(|h| (h.key, h.label))
            .chain(
                status_hints(StatusPanel::History)
                    .iter()
                    .map(|h| (h.key, h.label)),
            )
            .chain(
                status_hints(StatusPanel::Editor)
                    .iter()
                    .map(|h| (h.key, h.label)),
            )
            .chain(
                status_hints(StatusPanel::Response)
                    .iter()
                    .map(|h| (h.key, h.label)),
            )
        {
            assert!(
                find(key).is_some(),
                "status hint key '{key}' is not in REGISTRY"
            );
        }
    }

    /// 把注册表 key 展示形态归一为原子键集合（与 handlers 扫描同词汇）
    fn registry_atoms() -> BTreeSet<String> {
        let named = [
            ("Esc", "Esc"),
            ("Enter", "Enter"),
            ("Tab", "Tab"),
            ("BackTab", "BackTab"),
            ("Up", "Up"),
            ("Down", "Down"),
            ("Left", "Left"),
            ("Right", "Right"),
            ("PgUp", "PageUp"),
            ("PgDn", "PageDown"),
            ("←", "Left"),
            ("→", "Right"),
        ];
        let mut atoms = BTreeSet::new();
        for b in REGISTRY {
            // "/" 既是键位又是分隔符：单键特判
            if b.key == "/" {
                atoms.insert("/".to_string());
                continue;
            }
            let normalized = b
                .key
                .replace("Ctrl+", "")
                .replace("Shift+", "")
                .replace("Alt+", "");
            for token in normalized.split([' ', '/', '·', '(', ')']) {
                let token = token.trim();
                if token.is_empty() {
                    continue;
                }
                if let Some((_, canon)) = named.iter().find(|(k, _)| *k == token) {
                    atoms.insert(canon.to_string());
                } else if token.len() == 1 && token.is_ascii() {
                    // Ctrl 组合在 crossterm 中为小写 Char + CONTROL（如 Ctrl+S ->
                    // Char('s')）；注册表用展示大写——双形态都入集
                    atoms.insert(token.to_string());
                    atoms.insert(token.to_ascii_lowercase());
                }
                // 其余（多字节装饰箭头等）跳过
            }
        }
        atoms
    }

    /// 棘轮：handlers 实际路由的字面量键必须在册。扫描 handlers/*.rs（截断
    /// tests 模块）中的 `KeyCode::Char('x')` 与 `KeyCode::<Named>` 出现。
    #[test]
    fn test_ratchet_every_routed_key_is_registered() {
        const FILES: &[&str] = &[
            "mod.rs",
            "editor.rs",
            "sidebar.rs",
            "response.rs",
            "confirm.rs",
            "modal.rs",
            "nav.rs",
        ];
        const NAMED: &[&str] = &[
            "Esc", "Enter", "Tab", "BackTab", "Up", "Down", "Left", "Right", "PageUp", "PageDown",
        ];
        let mut scanned = BTreeSet::new();
        for &file in FILES {
            // include_str! 需要字面量路径，逐文件分支展开
            let src = match file {
                "mod.rs" => include_str!("handlers/mod.rs"),
                "editor.rs" => include_str!("handlers/editor.rs"),
                "sidebar.rs" => include_str!("handlers/sidebar.rs"),
                "response.rs" => include_str!("handlers/response.rs"),
                "confirm.rs" => include_str!("handlers/confirm.rs"),
                "modal.rs" => include_str!("handlers/modal.rs"),
                "nav.rs" => include_str!("handlers/nav.rs"),
                _ => unreachable!(),
            };
            // 截断 tests 模块：测试代码会构造任意键，不属路由面
            let body = src
                .split("#[cfg(test)]")
                .next()
                .expect("split always yields first part");
            let body = body.split("\nmod tests").next().unwrap_or(body);

            let mut rest = body;
            while let Some(pos) = rest.find("KeyCode::Char('") {
                let after = &rest[pos + "KeyCode::Char('".len()..];
                if let Some(ch) = after.chars().next().filter(|c| c.is_ascii()) {
                    scanned.insert(ch.to_string());
                }
                rest = &rest[pos + "KeyCode::Char('".len()..];
            }
            for name in NAMED {
                let pat = format!("KeyCode::{name}");
                if body.contains(&pat) {
                    scanned.insert(name.to_string());
                }
            }
        }

        let registered = registry_atoms();
        let missing: Vec<&String> = scanned.difference(&registered).collect();
        assert!(
            missing.is_empty(),
            "routed keys missing from keys::REGISTRY (register them): {missing:?}"
        );
    }

    /// keybindings.md 与注册表双向一致（文档不许漂移、注册不许漏文档）
    #[test]
    fn test_doc_syncs_with_registry() {
        let doc = include_str!("../../doc/tui/keybindings.md");
        let mut scope = String::new();
        let mut doc_rows: BTreeSet<(String, String, String)> = BTreeSet::new();
        for line in doc.lines() {
            if let Some(h) = line.strip_prefix("## ") {
                scope = h.trim().to_string();
            } else if line.starts_with("| ") {
                let cells: Vec<&str> = line.split('|').map(str::trim).collect();
                // "| `key` | action |" → ["", "`key`", "action", ""]；键列剥反引号
                if cells.len() >= 4 && cells[1] != "Key" && !cells[1].starts_with('-') {
                    let key = cells[1].trim_matches('`');
                    doc_rows.insert((scope.clone(), key.to_string(), cells[2].to_string()));
                }
            }
        }
        let scope_name = |s: &Scope| match s {
            Scope::Global => "Global",
            Scope::Files => "Files sidebar",
            Scope::History => "History tab",
            Scope::Editor => "Editor",
            Scope::Response => "Response / debug",
            Scope::Modal => "Modals & confirm",
        };
        let reg_rows: BTreeSet<(String, String, String)> = REGISTRY
            .iter()
            .map(|b| {
                (
                    scope_name(&b.scope).to_string(),
                    b.key.to_string(),
                    b.action.to_string(),
                )
            })
            .collect();

        let in_doc_not_reg: Vec<_> = doc_rows.difference(&reg_rows).collect();
        let in_reg_not_doc: Vec<_> = reg_rows.difference(&doc_rows).collect();
        assert!(
            in_doc_not_reg.is_empty() && in_reg_not_doc.is_empty(),
            "keybindings.md drifted from REGISTRY.\nin doc only: {in_doc_not_reg:?}\nin registry only: {in_reg_not_doc:?}"
        );
    }
}
