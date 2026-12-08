# RuPost TUI 键位手册 (Keybindings)

> **单一事实来源**：本文件由 `src/tui/keys.rs` 的 `REGISTRY` 生成并对齐——
> 守护测试 `tui::keys::tests::test_doc_syncs_with_registry` 双向锁定（文档漂移或
> 注册漏记都会变红）。新增按键：先改注册表，再同步本文件对应行。
> 帮助面板（`?`）与状态栏提示消费同一注册表。

## Global
| Key | Action |
| --- | ------ |
| `,` | Toggle dark/light theme |
| `?` | Toggle this help panel |
| `z` | Toggle zoom for active panel |
| `w` | Toggle line wrap in preview/results |
| `q` | Safe quit (unsaved-changes gate) |
| `Tab` | Switch active panels (Files -> Editor -> Response) |
| `BackTab` | Cycle panels in reverse |
| `Esc` | Close popup / return to Files panel |
| `A` | Quick auth: set Authorization header |
| `E` | Open current file in external editor |

## Files sidebar
| Key | Action |
| --- | ------ |
| `h/l (←/→)` | Switch sub-tab (Files <-> History) / fold directory |
| `j/k` | Move selection (mouse click supported) |
| `Enter` | Open file in editor |
| `p / P` | Toggle full file path display |
| `n` | New file (quick create) |
| `/` | Filter files (live, Esc clears) |
| `r / R` | Run selected file |

## History tab
| Key | Action |
| --- | ------ |
| `Enter` | Restore request to editor |
| `G` | Generate .http from history entry |

## Editor
| Key | Action |
| --- | ------ |
| `Ctrl+Enter / Ctrl+R` | Send current HTTP request |
| `Ctrl+S` | Save execution snapshot (masked) |
| `W` | Open WebSocket interactive session |
| `S` | Compose WebSocket send frame |
| `D` | Close WebSocket session |
| `#` | Single-request selector (#3 or @name) |
| `X / Shift+X` | Export curl (Shift+X keeps credentials verbatim) |
| `V` | Replay latest snapshot |
| `M` | Toggle local mock server |
| `I` | AI translate to assertions |
| `j/k · PgUp/PgDn` | Scroll editor |

## Response / debug
| Key | Action |
| --- | ------ |
| `j/k` | Scroll response |
| `h/l (←/→)` | Switch detail tabs |
| `/` | Search response (Enter submits, n/N jump) |
| `Up/Down` | Scroll line |

## Modals & confirm
| Key | Action |
| --- | ------ |
| `Enter` | Submit input |
| `Esc` | Cancel input / close popup |
| `y / Y` | Confirm discard (unsaved dialog) |
| `n / N` | Cancel (unsaved dialog) |

---
*输入模态（QuickCreate / Filter / AiAssert / Selector / WsSend / Search / Auth）激活时，
字符输入进入 textarea，上表模态键提交/取消。*
