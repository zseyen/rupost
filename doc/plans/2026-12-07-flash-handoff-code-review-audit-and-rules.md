# RuPost 工程规则加固与全库代码审计交接执行手册（面向 Flash 级模型）

> **日期**：2026-12-07  
> **范围**：方案三（规则沉淀 + 机械棘轮加固）+ 方案一（全库深度 Code Review 与安全/DRY/TDD/KISS/组件化审计修复）  
> **设计原则**：最大化复用既有规范与适应度测试（Fitness Functions），零重复造轮子；所有数字、行号与调用链均基于 2026-12-07 源码实测校准。

---

## 0. 开工前必读护栏（违反任一条即回滚或门禁变红）

> [!CAUTION]
> **第一步先查工作副本干净度（10 秒必跑）**：在改任何一行文件前，先执行：
> ```bash
> jj --no-pager st
> jj --no-pager log -r 'main::@'
> jj --no-pager workspace list
> ```
> 若 `jj --no-pager st` 显示非本次任务的未提交变更（例如 `release_preflight.sh`、`jj-workflow` 等并行会话改动），**立即停手询问用户是否先封存上一笔**，严禁直接编辑或 `jj describe` 把他人变更吸入你的提交！

### 0.1 环境与 `jj` 非交互铁律（源自 [SKILL.md](file:///Users/zsyzzx/project/rust/rupost/.agent/skills/jj-workflow/SKILL.md)）

| 场景 | 强制命令写法 | 违规后果 |
| :--- | :--- | :--- |
| 查看状态/日志 | 一律加 `--no-pager`：`jj --no-pager st`、`jj --no-pager diff -r @ --stat` | 非交互终端卡死在 `Press RETURN to continue` |
| 提交当前批次 | `jj --no-pager describe -m "<type>(<scope>): <中文摘要>" && jj --no-pager new` | 漏写 `-m` 会拉起 `nano` 并 `exit 1`，整笔操作回滚 |
| 按文件拆分提交 | `jj --no-pager split -m "第一笔描述" <file1> <file2>` | 共享文件（如 `CHANGELOG.md`）不可跨半拆，坚持**一卡一提交** |
| 推送与远端 | **严禁执行 `jj git push`**，本地提交后等用户验收 | 违反仓库协作红线 |

### 0.2 四大机械门禁暗礁（Flash 模型最高频踩坑点）

1. **`standards §15` 编号已被占用，新章节必须用 `§16`**：
   - [development_standards.md](file:///Users/zsyzzx/project/rust/rupost/doc/dev/development_standards.md#L326-L350) 已在同日新增 `## 15. 出口面枚举与跨文档断言纪律`（且被 [release_preflight.sh](file:///Users/zsyzzx/project/rust/rupost/tests/release_preflight.sh#L4) 与 [architecture_fitness_test.rs](file:///Users/zsyzzx/project/rust/rupost/tests/architecture_fitness_test.rs#L522) 引用）。**严禁覆盖或重排 `§15`，新增章节统一编号为 `§16`**。
2. **模块依赖边冻结（`ALLOWED_EDGES` & `GATED_EDGES`）**：
   - [architecture_fitness_test.rs](file:///Users/zsyzzx/project/rust/rupost/tests/architecture_fitness_test.rs#L26-L228) 冻结了 `src/` 下所有 `crate::<模块>` 跨桶引用。
   - **典型陷阱**：`("logs", "http")` 与 `("logs", "utils")` **不在** `ALLOWED_EDGES` 内！在 `src/logs/` 下写 `crate::http::...` 会导致 `no_dependency_edges_outside_allowed_set` 立即变红。跨桶引入前必先搜 `ALLOWED_EDGES`。
3. **生产代码行数 ≠ 文件总行数（防误伤 `#[cfg(test)]` 单测）**：
   - `AGENTS.md` 要求单元测试写在文件末尾 `#[cfg(test)] mod tests` 中。例如 [src/variable/config.rs](file:///Users/zsyzzx/project/rust/rupost/src/variable/config.rs) 总长 1,186 行，但 **679 行是单测，生产代码仅 507 行**！
   - 度量文件体积与写棘轮时，**只统计 `#[cfg(test)]` 之前的生产代码行数（`prod_lines`）**，严禁惩罚单测覆盖率高的模块。
4. **现行棘轮基线（只减不增）**：
   - `eprintln!`（非 `cli/`、`main.rs`、`suite_presenter`）：上限 `7`（见 [ci.yml](file:///Users/zsyzzx/project/rust/rupost/.github/workflows/ci.yml#L48-L66)）；
   - `RupostError::Other`：当前实测 `59`（基线 `59`）；`Result<_, String>`：当前实测 `35`（基线 `42`）；
   - `HeaderValue::to_str()` 静默丢值（`unwrap_or("")` / `if let Ok`）：硬零（`0`）；
   - `reqwest::blocking`：全仓仅允许 `src/logs/sources/http.rs` 1 处。

---

## 1. 总体串行执行顺序（一次只做一卡，严禁跨卡混改）

```mermaid
flowchart TD
    R1["Card R1: 规则沉淀<br/>standards §16 + rust-dev.md #8"] --> R2["Card R2: 适应度棘轮加固<br/>Result String 收紧 + 生产行数棘轮"]
    R2 --> A1["Card A1 (P0 安全): N4 回显凭据全出口闭环<br/>AI explain / AI context / TUI 快照 / redacted history"]
    A1 --> A2["Card A2 (P1 可靠性): TUI 裸切片 Panic 清零<br/>streaming.rs[15..] 与 editor.rs[..8]"]
    A2 --> A3["Card A3 (P1 DRY/SSOT): 协议嗅探与 Clean Imports 收口<br/>plugin_route / logs / context 头值保真"]
    A3 --> C1["Card C1 (P2 组件化): cli/dispatch.rs 559 行巨石函数瘦身"]
    C1 --> S1["Card S1: 二次查漏补缺机械扫描与审计归档"]
```

---

## 2. Wave 1（方案三）：工程规则沉淀与机械棘轮加固

### Card R1：沉淀统一 Code Review / KISS / 组件化准入规范（复用既有条款）

- **目标**：不复制既有 15 章正文，以“索引聚合 + 补齐 KISS/组件化量化阈值”形成单一审查入口。
- **改点 1**：在 [development_standards.md](file:///Users/zsyzzx/project/rust/rupost/doc/dev/development_standards.md) 末尾追加 `## 16. Code Review、KISS 与组件化准入清单`：
  1. **五维必查索引**（直接锚定既有章节）：
     - **安全与出口完整性**：新输入三分级（§13.2）、跨进程凭据三选一（§13.3）、TOCTOU 绑定（§13.4）、资源默认有界（§13.5）、脱敏/截断变更先枚举全部 8 类出口面（§15.1）。
     - **DRY 与 SSOT**：HTTP 方法（`Method`）、URL Scheme（`http::url`）、路径归一化（`normalize_posix_path`）、实时文档后缀（`is_live_doc`）、字符安全截断（`truncate_chars`/`truncate_utf8_bytes`）、敏感头提取统一走权威点（§9–§11）。
     - **TDD 与反假守护**：Red-Green-Refactor 三步闭环（§12.1）；长驻 `await` 必包 `tokio::time::timeout`（§3.3）；每条守护测试必须能回答“删/反哪一行生产代码会红”（§3.4）。
     - **编码与错误契约**：禁裸切片 `&s[..N]`（§10.1）、禁 `to_str()` 静默丢值（§4.1）、禁新增 `RupostError::Other`（§14.4）、CLI 严守 `0/1/2` 三值退出码（§14.3）、顶部统一 `use`（Clean Imports）。
  2. **KISS 量化准则（新增锚点 ⚓：`cli/dispatch.rs` 559 行单函数膨胀教训）**：
     - 单个业务函数建议 `<= 80` 行（纯声明式映射表/内嵌静态模板除外），控制流嵌套 `<= 3` 层（优先 Early Return / `?` / 子函数提炼）。
     - 函数参数 `> 5` 个时收敛为语义结构体；禁止为单一调用点预设泛型或冗余 Trait。
  3. **组件化拆分红线（新增锚点 ⚓：区分 `prod_lines` 与 `#[cfg(test)]`）**：
     - 单文件**生产代码行数**（`#[cfg(test)]` 之前）`> 650` 行进入存量棘轮名单，禁止新增超限文件；存量超限文件触碰重构时按“领域模型 / 纯策略计算 / I/O 适配”正交拆分。
     - CLI `dispatch` 与 TUI `handlers` 只做路由与委托，禁止内嵌协议拼装、文件读写或渲染细节（对齐 `AGENTS.md §6/§8`）。
- **改点 2**：在 [rust-dev.md](file:///Users/zsyzzx/project/rust/rupost/.agent/rules/rust-dev.md) 末尾追加第 8 条：
  - `8. **Code Review 与 KISS 组件化红线**：每次提交前对照 development_standards.md §16 自检并跑通 make gate-fast；单文件非测试生产代码严禁突破 650 行棘轮，CLI/TUI 分发函数保持薄路由（<= 100 行）。`
- **验收与提交**：
  - `cargo test --test architecture_fitness_test` 绿；
  - `jj --no-pager describe -m "docs(standards): 新增 §16 Code Review、KISS 与组件化准入清单并同步 rust-dev 守则" && jj --no-pager new`

---

### Card R2：[architecture_fitness_test.rs](file:///Users/zsyzzx/project/rust/rupost/tests/architecture_fitness_test.rs) 棘轮收紧与生产代码体积守护

- **目标**：把规则变成编译/测试期自动拦截，杜绝口头规范退化。
- **改点 1（收紧错误棘轮已还债水位）**：
  - 在 [architecture_fitness_test.rs](file:///Users/zsyzzx/project/rust/rupost/tests/architecture_fitness_test.rs#L232-L233) 将 `RATCHET_STRING_RESULT_MAX` 从 `42` 下调至当前实测值（先跑一次打印实测值核实，当前实测为 `35`）。
- **改点 2（新增非测试生产代码体积棘轮 `production_file_lines_ratchet`）**：
  - 统计规则：遍历 `collect_rs_files()`（`src/` 下 `.rs`），按首个行首 `#[cfg(test)]` 截断，计算 `prod_lines`。
  - 默认上限常量：`const DEFAULT_MAX_PROD_LINES: usize = 650;`
  - 存量豁免棘轮表（2026-12-07 实测仅 **6 个文件** `prod_lines > 650`，给每个存量锁死当前上限，只许降不许升）：
    ```rust
    const LEGACY_LARGE_PROD_FILES: &[(&str, usize)] = &[
        ("src/plugin/registry.rs", 904),
        ("src/runner/engine/replayer.rs", 818),
        ("src/report/html.rs", 780),
        ("src/plugin/driver.rs", 692),
        ("src/runner/protocol/ws_runner.rs", 670),
        ("src/plugin/pipeline.rs", 659),
    ];
    ```
  - **TDD 与反假守护**：
    1. 先把 `("src/plugin/pipeline.rs", 659)` 临时写成 `650` 跑 `cargo test --test architecture_fitness_test` → **实测变红**；
    2. 恢复为 `659` → **转绿**；
    3. 全量 `make gate-fast && cargo test --test architecture_fitness_test`。
- **提交**：`jj --no-pager describe -m "test(fitness): 收紧 Result<_, String> 棘轮至实测水位并新增 650 行生产代码体积棘轮" && jj --no-pager new`

---

## 3. Wave 2（方案一 P0/P1）：预审计已查实的硬缺陷修复卡（查漏补缺核心）

> [!IMPORTANT]
> 以下 A1–A3 是本次预审计对照 `standards §4.1 / §10.1 / §10.3 / §15.1` 在现行源码中**逐行取证查实的真实漏洞与 Panic 隐患**。请严格按每张卡的 Red → Green → Refactor 顺序独立提交。

### Card A1（P0 安全）：N4 家族“服务端回显短凭据”全出口闭环（AI 外发 + TUI 快照 + Redacted History）

#### 1. 预审计取证结论（根因定位）
N4（AF-3b）与 N4-partial（`a7906f6f`）为**测试报告**、**终端详情**和**批量快照/复现包**接入了 `TestResult::own_credential_values()` 按值掩码，以拦截躲过一切长度/形态规则的短凭据（如 `Authorization: Bearer shorttok`，8 字符）。但按 `standards §15.1` 枚举其余出口时，发现 **4 处漏网链路**（其中 2 处直接发往外网云端 LLM）：

| 漏网出口 | 精确代码位置 | 漏洞机理 |
| :--- | :--- | :--- |
| **出口 1：`--explain` 外发 LLM** | [src/ai/explain.rs](file:///Users/zsyzzx/project/rust/rupost/src/ai/explain.rs#L64-L105) `ExplainSession::build_context` | 入参就是 `&TestResult`，但对 `response_body_snippet` / `failed_assertions` / `error` / `warnings` 仅调了启发式脱敏，**完全未调 `redact_explicit_secrets(..., &r.own_credential_values())`**！且 `sanitize_failure_context_outbound`（L21–L46）**漏掉了 `ctx.log_excerpt` 字段**！ |
| **出口 2：`rupost ai --last N` 外发 LLM** | [src/ai/context.rs](file:///Users/zsyzzx/project/rust/rupost/src/ai/context.rs#L27-L71) `entry_to_context` | L46 把请求头里的 `Authorization` 掩码了，但 L58 对 `e.response.body` / `e.request.body` 只调了 `redact_and_truncate_body`（无按值掩码），回显的短 token 明文进入 LLM Prompt！ |
| **出口 3：`[history] mode = "redacted"`** | [src/history/snapshot_mask.rs](file:///Users/zsyzzx/project/rust/rupost/src/history/snapshot_mask.rs#L11-L21) `mask_history_entry` | L13–L15 先原地 `mask_header_map` 覆写了 `entry.request.headers`（毁掉了原始凭据值），随后 L16–L17 只跑 `mask_body_secrets`，回显短 token 明文落盘 `history.jsonl`！ |
| **出口 4：TUI `Ctrl+S` 保存快照** | [src/history/snapshot_mask.rs](file:///Users/zsyzzx/project/rust/rupost/src/history/snapshot_mask.rs#L149-L161) `mask_snapshot_entry`（由 [snapshot.rs](file:///Users/zsyzzx/project/rust/rupost/src/tui/handlers/actions/snapshot.rs#L29) 调用） | 与出口 3 完全同构：先 `mask_header_map` 后 `mask_body_secrets`，`./snapshots/snapshot_*.json` 响应体与错误消息漏掩回显短 token！ |

#### 2. DRY SSOT 修复步骤（零新增跨模块依赖边）
1. **在 `src/security/redact/` 提炼单一权威提取函数（SSOT）**：
   - 在 [primitives.rs](file:///Users/zsyzzx/project/rust/rupost/src/security/redact/primitives.rs)（并在 `src/security/redact/mod.rs` 重导出）新增零耦合纯函数：
     ```rust
     /// 提取请求头中属于敏感键的原始凭据值（供响应体回显/断言/日志按值掩码，N4 SSOT）。
     /// 同时剥离常见认证前缀（如 `Bearer xxx` 同时产出整串与 `xxx`？注意：先核对
     /// `src/runner/types.rs::test_own_credential_values_decision_table` 既有契约，保持 100% 一致！）
     pub fn collect_sensitive_header_values<'a, I>(
         headers: I,
         extra_sensitive: &[String],
         no_redact: &[String],
     ) -> Vec<String>
     where
         I: IntoIterator<Item = (&'a str, &'a [u8])>,
     ```
   - **关键核对**：动手前先完整阅读 [src/runner/types.rs](file:///Users/zsyzzx/project/rust/rupost/src/runner/types.rs#L105-L126) 及同文件 L293 的 `test_own_credential_values_decision_table`，确保提取口径逐字节一致，然后让 `TestResult::own_credential_values` 直接委托给该 SSOT 函数！
2. **闭环 4 个漏网出口**：
   - `src/ai/explain.rs`：
     - `ExplainSession::build_context`：取出 `let own = r.own_credential_values();`，对 `url`、`error`、`failed_assertions`（`raw`/`expected`/`actual`/`message`）、`response_body_snippet`、`warnings`、`log_excerpt` 统一叠加 `redact_explicit_secrets(..., &own)`；
     - `sanitize_failure_context_outbound`：补上 `if let Some(ref mut log) = ctx.log_excerpt { *log = guard(log); }`。
   - `src/ai/context.rs`：
     - `entry_to_context`：`mask == true` 时，先从 `e.request.headers` 调用 `collect_sensitive_header_values` 拿到 `own`，对 `url`、`请求体`、`响应体` 叠加 `redact_explicit_secrets(..., &own)`。
   - `src/history/snapshot_mask.rs`：
     - `mask_history_entry` 與 `mask_snapshot_entry`：**在 `mask_header_map(&mut ...request.headers)` 之前**，先调用 `collect_sensitive_header_values` 提取 `own`，随后对 `url`、`request.body`、`response.body`（以及 `mask_snapshot_entry` 的 `error.message`）叠加 `redact_explicit_secrets(..., &own)`。
3. **TDD 红灯与反假守护**：
   - 先在 [tests/failure_echo_secret_redaction_test.rs](file:///Users/zsyzzx/project/rust/rupost/tests/failure_echo_secret_redaction_test.rs)（或对应模块单测，遵循 `standards §3.2` 同构原则）新增 4 条红灯测试，使用 8 字符短凭据 `Authorization: Bearer tok8char` + 响应体 `{"echo":"tok8char","hdr":"Bearer tok8char"}`：
     1. `ExplainSession::build_context` 产出的 `response_body_snippet` / `failed_assertions` / `log_excerpt` 不含 `Bearer tok8char`（及按既有契约锁定的原值）；
     2. `ai::context::history_context(&[entry], true)` 产出的文本不含回显凭据；
     3. `mask_history_entry` 掩码后的 `response.body` 不含回显凭据；
     4. `mask_snapshot_entry` 掩码后的 `response.body` 与 `error.message` 不含回显凭据。
   - 实测 4 条全红 → 落地实现全绿 → 反转 SSOT 返回空 `Vec::new()` 确认 4 条确定性全红 → 还原。
   - 同步更新 `CHANGELOG.md`（Fixed 段注明补齐 AI 上下文、TUI 快照与 redacted history 的回显凭据按值脱敏）。
- **提交**：`jj --no-pager describe -m "fix(security): 提炼敏感头原值提取 SSOT 并闭环 AI/TUI快照/redacted历史 回显凭据脱敏" && jj --no-pager new`

---

### Card A2（P1 可靠性）：TUI 窄终端折行与非 ASCII 裸字节切片 Panic 清零

#### 1. 预审计取证结论（违反 `standards §10.1` 禁裸切片铁律）
1. **[src/tui/ui/response/streaming.rs](file:///Users/zsyzzx/project/rust/rupost/src/tui/ui/response/streaming.rs#L49-L76) 第 64、75 行确定性越界 Panic**：
   ```rust
   let arrow = if f.is_send { "[→] " } else { "[←] " }; // 注意：'→' 为 3 字节 UTF-8，"[→] " 共 6 字节（4 显示列）
   let text_line = format!("{} {} {}", arrow, f.timestamp, f.content);
   let wrapped = crate::tui::state::VisualLineProcessor::wrap_text(&text_line, max_width);
   for w_line in wrapped {
       let raw_str = w_line.to_string();
       if raw_str.starts_with("[→]") {
           ...
           Span::raw(raw_str[15..].to_string()), // 💥 BUG!
   ```
   - **触发条件 A（窄终端窗格）**：当用户缩小终端或分屏导致 `max_width < 13` 列时，`wrap_text` 会在时间戳中间折行，使首行 `raw_str` 仍以 `"[→]"` 开头但字节长度 `< 15`，执行 `raw_str[15..]` **当场越界 Panic 崩溃**！
   - **触发条件 B（时间戳长度变化 + 中文内容）**：若 `f.timestamp` 非恰好 8 字节 ASCII，第 15 字节落入 `f.content` 的多字节中文内部，**触发 UTF-8 字符边界 Panic**！
2. **[src/tui/ui/editor.rs](file:///Users/zsyzzx/project/rust/rupost/src/tui/ui/editor.rs#L22-L26) 第 23 行裸字节切片**：
   ```rust
   let short_id = if entry.id.len() >= 8 { &entry.id[..8] } else { &entry.id };
   ```
   - 与 `standards §10.1` 记录的 `history/printer.rs` 历史事故**完全同源**！`len()` 是字节数而非字符数，一旦历史文件含多字节字符且第 8 字节处于码点内部即 Panic。

#### 2. 修复步骤与 TDD
1. **红灯先行**：
   - 在 `streaming.rs`（或 TUI 离屏 `TestBackend` 测试）构造 `WsFrame`（含中文 `content: "你好世界"`），在 `Rect::new(0, 0, 10, 10)`（窄宽度 `max_width < 13`）及短 `timestamp: "12:00"` 下调用 `render_ws` → **实测触发 index out of bounds / char boundary panic**！
   - 在 `editor.rs` 测试中构造 `entry.id = "测试记录123"`（15 字节，第 8 字节位于 `'录'` 字节 6..9 中间）渲染标题 → **实测触发 char boundary panic**！
2. **极简修复（KISS + SSOT）**：
   - `src/tui/ui/response/streaming.rs`：删除硬编码 `raw_str[15..]`！用 `let prefix = format!("{arrow}{} ", f.timestamp);`：
     - 若 `let Some(rest) = raw_str.strip_prefix(&prefix)`：渲染高亮的 `arrow` Span + `timestamp` Span + `Span::raw(rest.to_string())`；
     - 若因极窄窗口折行导致 `raw_str` 未完整包含 `prefix`（但 `starts_with("[→]")` 或 `starts_with("[←]")`）：安全剥离 `[→]` / `[←]` 箭头前缀后原样渲染剩余部分，**零魔法偏移、零越界可能**！（注：保留 `[→]`/`[←]` 既有符号勿改，以免破坏锁定该字符的既有测试）。
   - `src/tui/ui/editor.rs`：直接调用 SSOT `let short_id = crate::utils::text::truncate_chars(&entry.id, 8, "");`（净减 4 行 `if/else`）。
3. **验证与提交**：
   - 红灯转绿 + 反假守护验证 + `make gate-fast && cargo test --workspace`；
   - `jj --no-pager describe -m "fix(tui): 消除 WS 流视图与编辑器标题栏的裸字节切片越界/UTF-8 Panic 隐患" && jj --no-pager new`

---

### Card A3（P1 DRY / SSOT / 保真）：URL Scheme 嗅探收敛、头值保真与 Clean Imports 清理

#### 1. 预审计查实的离散违规点
1. **[src/cli/plugin_route.rs](file:///Users/zsyzzx/project/rust/rupost/src/cli/plugin_route.rs#L66-L76) `is_url_token`**：
   - 现状：`let lower = token.to_ascii_lowercase(); lower.starts_with("http://") || lower.starts_with("https://") || ...`（每次分配堆内存且重复手写 HTTP scheme 前缀，违反 `standards §10.2 / §10.3`）。
   - 修复：HTTP/HTTPS 分支改调 `rupost::http::url::has_http_scheme(token)`；其余前缀（`ws://`、`wss://`、`localhost`、`127.`、`0.0.0.0`、`[::1]`）用一个 3 行零分配辅助函数 `starts_with_ignore_ascii_case(s, prefix)`（基于 `s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))`）判断，消除 `.to_ascii_lowercase()` 堆分配。
2. **[src/logs/collect.rs](file:///Users/zsyzzx/project/rust/rupost/src/logs/collect.rs#L196)**：
   - 现状：`if uri.starts_with("http://") || uri.starts_with("https://")` 漏判大写 `HTTP://` / `HTTPS://`。
   - **暗礁提醒**：`("logs", "http")` **不在** `ALLOWED_EDGES` 内，勿在 `logs` 中引 `crate::http`！直接用 `uri.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) || uri.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://"))`（安全切片 `get` + 零分配大小写无关匹配），补一条单测锁 `HTTP://127.0.0.1:...` 路由命中。
3. **[src/ai/context.rs](file:///Users/zsyzzx/project/rust/rupost/src/ai/context.rs#L44) 非 ASCII UTF-8 请求头静默退化**：
   - 现状：`let raw_v = v.to_str().unwrap_or("(binary)");` 把合法的中文 UTF-8 请求头（如 `X-Org: 研发部`）丢弃为 `"(binary)"`（违反 `standards §4.1` 精神）。
   - 修复：若 `std::str::from_utf8(v.as_bytes())` 为 `Ok(s)` 则无损保留 `s`（含合法中文 UTF-8），仅在真正非 UTF-8 原始字节（`Err(_)`）时回落 `"(binary)"`！补单测锁定合法中文头保真 + 非法字节 `0xFF` 回落 `"(binary)"`。
4. **Clean Imports 清理（`rust-dev.md` 第 7 条）**：
   - 将 [src/tui/handlers/editor.rs](file:///Users/zsyzzx/project/rust/rupost/src/tui/handlers/editor.rs#L14-L47)（`TuiEvent`、`KeyModifiers`）、[src/exporter/mod.rs](file:///Users/zsyzzx/project/rust/rupost/src/exporter/mod.rs#L71)（`PathBuf`）、[src/report/mod.rs](file:///Users/zsyzzx/project/rust/rupost/src/report/mod.rs#L104)（`PathBuf`）函数体内的全限定路径上移到文件顶部 `use`。
- **提交**：`jj --no-pager describe -m "refactor(dry): 收敛大小写无关 URL 前缀匹配、修复 AI 上下文 UTF-8 头保真并清理内联全路径导入" && jj --no-pager new`

---

## 4. Wave 3（方案一 P2）：KISS 与组件化拆解执行卡

### Card C1：拆解全库头号巨石函数 `src/cli/dispatch.rs::dispatch`（559 行 → `<= 120` 行）

#### 1. 现状实测数据
- [src/main.rs](file:///Users/zsyzzx/project/rust/rupost/src/main.rs) 仅 37 行，但 [src/cli/dispatch.rs](file:///Users/zsyzzx/project/rust/rupost/src/cli/dispatch.rs) 共 **585 行、0 单测**，其中单个 `pub async fn dispatch(cli: Cli)` 横跨 **L27–L585（559 行）**，把 `Test`、`Replay`、`History`、`Export`、`Import`、`Mock`、`Web`、`Ai`、`Logs`、`Ast`、`Plugin` 等十余个子命令的参数转换、阻塞日志抓取包装、退出码映射全部塞在同一函数体内，违反 `AGENTS.md §6 CLI 入口层解耦规范`。

#### 2. 零风险机械拆解步骤（严格遵守 `standards §2.3`）
1. **将 `src/cli/dispatch.rs` 重构为同级目录模块 `src/cli/dispatch/`（或子模块拆分）**：
   - `src/cli/dispatch/mod.rs`（`<= 120` 行）：仅保留公共辅助与顶层 `pub async fn dispatch(cli: Cli) -> Result<()>` 的薄 `match cli.command` 分发；
   - 按内聚域提取同包私有处理函数（例如 `handle_test_cmd`、`handle_replay_cmd`、`handle_history_cmd`、`handle_ai_cmd`、`handle_logs_cmd`、`handle_inline_or_plugin`）；
   - 若 [2026-12-06-review-followup-fix-plan.md](file:///Users/zsyzzx/project/rust/rupost/doc/plans/2026-12-06-review-followup-fix-plan.md#L25) 中登记的 T3b（`dispatch.rs` 内两段重复的 `spawn_blocking` 日志抓取闭包）仍在，顺带合并为单一私有 helper `fetch_logs_blocking(...)`（消除重复约 15 行）。
2. **等价性验证铁律**：
   - **禁止在搬移同时顺手改任何业务逻辑、文案或退出码**！
   - 每搬移一个分支，对比去缩进前后的代码行（`standards §2.3`）；
   - 跑通 bin 测试与全特性冒烟：`cargo test --bin rupost && cargo test --workspace && bash tests/verify_features.sh`。
- **提交**：`jj --no-pager describe -m "refactor(cli): 拆解 559 行 dispatch 巨石函数为按域子处理器并消除重复阻塞日志包装" && jj --no-pager new`

---

### Card C2（需先请示用户再动刀）：6 个存量超长生产文件组件化路线（登记备查）

> [!WARNING]
> 以下 6 个存量文件（即 Card R2 锁入 `LEGACY_LARGE_PROD_FILES` 的名单）属于核心引擎热路径。**Flash 模型在本批次不要擅自大拆这 6 个文件**；若用户点名要求继续拆解，按以下低风险切分点逐一立项，每拆完一个就把 `LEGACY_LARGE_PROD_FILES` 中删除对应项：

| 文件路径 | 生产行数 | 单测行数 | 零/低风险正交切分方案 |
| :--- | :---: | :---: | :--- |
| [src/report/html.rs](file:///Users/zsyzzx/project/rust/rupost/src/report/html.rs) | 780 | 116 | **最低风险首选**：L468–L756（289 行）是纯静态 `fn embedded_css()` 字符串常量，拆出 `src/report/html_style.rs` 后 `html.rs` 立降至 **491 行**，零逻辑变更！ |
| [src/plugin/registry.rs](file:///Users/zsyzzx/project/rust/rupost/src/plugin/registry.rs) | 904 | 204 | 将 Manifest Schema 校验（语义白名单/版本约束）与文件系统发现缓存拆为 `registry/manifest.rs` + `registry/discovery.rs`。 |
| [src/runner/engine/replayer.rs](file:///Users/zsyzzx/project/rust/rupost/src/runner/engine/replayer.rs) | 818 | 327 | 将重放差异比对（Diff 计算）与网络重放编排分离为 `replayer/diff.rs` + `replayer/mod.rs`。 |
| [src/plugin/driver.rs](file:///Users/zsyzzx/project/rust/rupost/src/plugin/driver.rs) | 692 | 81 | L580 以下的缺失依赖诊断提示（Python/Node 报错解析 `DepPattern`）独立为 `driver/dep_hint.rs`（约减 150 行）。 |
| [src/runner/protocol/ws_runner.rs](file:///Users/zsyzzx/project/rust/rupost/src/runner/protocol/ws_runner.rs) | 670 | 89 | L382–L620 `execute_action`（帧动作状态机）拆至 `ws_runner/actions.rs`。 |
| [src/plugin/pipeline.rs](file:///Users/zsyzzx/project/rust/rupost/src/plugin/pipeline.rs) | 659 | 100 | Stdin/Env 载荷组装与脱敏分类独立为 `pipeline/payload.rs`。 |

---

## 5. Card S1：二次查漏补缺机械扫描手册（收尾必跑）

完成上述卡片后，Flash 模型按顺序复制运行以下 **4 条只读扫描命令**，对全仓剩余角落做最后一遍机械筛查：

```bash
# 1. 复核 src/ 非测试生产代码中是否还有裸字符串切片隐患（逐条人工核对是否为已校验 ASCII 边界）
rg -n '\[(\.\.[0-9]+|[0-9]+\.\.[0-9]*)\]' src/

# 2. 复核 tests/ 中含 axum::serve 或手写轮询 loop 的集成测试是否均有 timeout / deadline 保护（standards §3.3）
rg -n 'axum::serve|loop \{' tests/

# 3. 复核全仓是否残留手写路径反斜杠替换或裸 starts_with("http")（standards §9.1 / §10.3）
rg -n "replace\('\\\\\\\\'" src/ tests/
rg -n 'starts_with\("http' src/

# 4. 台账对账（standards §8）：检查本次触碰的文件在 future_backlog.md 中是否命中 open 条目
make reconcile
```

- **处置规则**：
  - 若扫描 2 发现某条集成测试 `axum::serve` 在后台 `tokio::spawn`（正常 Test Server 模式，主测试协程调用 `reqwest` 自带超时），属**合法模式（假阳性）**，无需改动；仅当**主测试协程直接 `.await` 一个可能永不退出的流/循环且无 `tokio::time::timeout`** 时，补加 5s–10s `timeout`。
  - 若发现超出本手册范围的中大型设计问题，**禁止临场发挥改代码**，按 `standards §13.7 / §15.2` 规范登记到 `doc/plans/future_backlog.md` 并附精确 `文件:行号` 锚点。

---

## 6. 每卡收尾与总验收 Checklist（Flash 逐项打勾）

- [ ] **开工检查**：`jj --no-pager st` 干净，未混入并行会话残留文件
- [ ] **TDD 证据**：每张修复卡先跑出红灯输出，再写最小实现转绿
- [ ] **反假守护**：手动反转/注释本次核心修复行，确认新测试确定性变红后再还原
- [ ] **四重门禁全绿**：
  ```bash
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --all-features -- -D warnings
  cargo test --workspace
  bash tests/verify_features.sh
  ```
- [ ] **文档与计数同步**：涉及用户可见修复同步 `CHANGELOG.md`；全部完工后将 `checkpoint.md` §1 测试总数刷新为 `cargo test --workspace` 真实通过数
- [ ] **JJ 原子历史复核**：`jj --no-pager log -r 'main::@' --stat` 确认每笔提交职责单一、描述带 `-m`、**未执行 `jj git push`**
