# Contributing to RuPost

> 10 分钟新人上手地图：主执行链路、核心验证命令、架构守护速查与权威文档入口。

---

## 1. 核心执行主链路（10 秒看懂代码流向）

```text
src/main.rs
  └─▶ src/cli/dispatch/ (CLI 解析与命令路由)
        ├─ 内联单请求 ──▶ src/cli/runner.rs ──▶ src/http/client.rs
        └─ 套件批执行 ──▶ src/runner/app.rs (TestSuiteOptions 编排)
                             └─▶ src/runner/engine/batch.rs (DAG 拓扑调度)
                                   └─▶ src/runner/executor.rs (单请求生命周期 + 插件管道)
                                         ├─ HTTP ──▶ src/runner/protocol/http_runner.rs
                                         ├─ SSE  ──▶ src/runner/protocol/sse_runner.rs
                                         └─ WS   ──▶ src/runner/protocol/ws_runner.rs
```

---

## 2. 三条核心验证命令

```bash
# 1. PR 核心门禁：单元 + 核心集成（不含 TUI/Web/AI 可选套件）
cargo test --workspace            # 或 make gate-nextest

# 2. 端到端核心特性冒烟（15 步，含插件 Stdio IPC 与 AST 退出码）
bash tests/verify_features.sh

# 3. 架构适应度守护（依赖边界 / 生产行数棘轮 / 编码保真）
cargo test --test architecture_fitness_test
```

### 2.1 可选 UI / AI 集成套件（非默认 PR 门禁）

Cargo features（与 RUP-4 对齐）：`default = ["cli-core"]`；可选 `tui` / `web` / `ai`；meta `full = ["cli-core","tui","web","ai"]`。

| 套件 | Feature | 本地跑法 |
| :--- | :--- | :--- |
| `tui_web_suite`（TUI + Web API） | `tui` + `web` | `cargo test --features tui,web --test tui_web_suite` |
| `ai_suite` | `ai` | `cargo test --features ai --test ai_suite` |
| `web_session_reuse_test` | `web` | `cargo test --features web --test web_session_reuse_test` |
| 以上全部 | `full` | `cargo test --features full --test tui_web_suite --test ai_suite --test web_session_reuse_test` |

也可 `make test-ui-ai`。CI 在独立 job `test-ui-ai` 与 nightly（`--features full`）覆盖；协议/SSE/WS/日志仍在 PR 必跑的 `protocol_tui_web_suite`。

### 2.2 新产品特性落点（UI 停增）

- **默认只进 CLI 核心链**（`runner` / `parser` / `assertion` / `cli` 等）；TUI / Web **仅**复用已有 lib 端口或修正确性缺陷，**不**并行扩张宿主特性面。
- 架构依据见 [ADR-015](doc/adr/README.md#adr-015-新产品特性默认落-cli-核心与-tuiweb-停增)。
- 报告命名：`src/report/` = 工件；`src/reporter.rs` + `cli/suite_presenter` = 终端呈现——勿再拆第三套 HTML/JSON 栈。

---

## 3. 撞到 `architecture_fitness_test` 5 类棘轮的 1 分钟修法

| 报错关键词 | 原因 | 最小修法 |
| :--- | :--- | :--- |
| `no_dependency_edges_outside_allowed_set` / `gated_edges` | 新增了未登记的 `crate::<模块>` 跨桶引用 | 优先复用目标层已有门面或下沉至允许依赖的共享模块；确需新增依赖边时，同步登记 `tests/architecture_fitness_test.rs` 的 `ALLOWED_EDGES` |
| `production_file_lines_ratchet` | 单文件 `#[cfg(test)]` 之前的生产代码超过 `650` 行 | 按「领域模型 / 纯策略计算 / I/O 适配」正交拆分为子模块 |
| `header_value_to_str_silent_loss_patterns_ratchet` | 使用了 `.to_str().unwrap_or("")`、`if let Ok` 跳过或新增 `.to_str().ok()` | 改用 `String::from_utf8_lossy(v.as_bytes())`；多值头用 `src/http/headers.rs` 的 `extract_header_joined` / `collect_header_values` |
| `error_ratchet_only_decreases` | 新增了 `RupostError::Other(...)` 或 `Result<_, String>` | 在 `src/error.rs` 定义结构化 `RupostError` 变体并用 `?` / `.map_err` 转换 |
| `reqwest_blocking_confined_to_wrapped_log_source` | 在允许清单之外引入了 `reqwest::blocking` | 改用异步 `reqwest`；确需阻塞语义时必须经 `tokio::task::spawn_blocking` 接线并同步登记 |

---

## 4. 两个核心文档入口（最小必读）

- **架构决策总库（ADR-001 ~ ADR-014）**：[`doc/adr/README.md`](doc/adr/README.md)
- **开发规范与工程红线（事故锚定）**：[`doc/dev/development_standards.md`](doc/dev/development_standards.md)
