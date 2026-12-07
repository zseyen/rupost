# RuPost 审计执行批（R/A/C/S 卡）进度快照与剩余交接（面向 Flash 级模型）

> **日期**：2026-12-07
> **上游手册**：[2026-12-07-flash-handoff-code-review-audit-and-rules.md](2026-12-07-flash-handoff-code-review-audit-and-rules.md)（执行顺序 R1→R2→A1→A2→A3→C1→S1 与全部护栏以它为准，本文不复制其正文，只登记**进度状态、实测勘误与剩余步骤**）。
> **日落条款**：S1 与最终门禁闭合后，本文归档至 git 历史。

---

## 0. 当前状态快照（开工前 30 秒必读）

### 0.1 提交链（`jj log -r 'main::@'` 自下而上，全部**未 push**）

| change_id | commit | 内容 | 状态 |
| :--- | :--- | :--- | :--- |
| syuonqtx | 1053c84a | （main bookmark 所在）发行准备文档整合 | 此前批次 |
| … | 395ffd34 | 复盘沉淀五件套 | 此前批次 |
| nrmppsqm | 52546ce5 | docs(plans): 审计手册封存 | ✅ |
| uovsuzyl | 8a65cb6d | docs(standards): **R1** — standards §16 + rust-dev 第 8 条 | ✅ |
| lmyspvww | 7b210989 | fix(variable): N6 假依赖边修复（注释 `crate::http` 字面） | ✅ |
| ouyqqmuk | 7d879021 | test(fitness): **R2** — 650 行生产行数棘轮 + 豁免表 | ✅ |
| tzsytmlu | b03ee80a | fix(security): **A1** — N4 四出口闭环 + SSOT | ✅ |
| @（工作副本，实时 change_id/commit 以 `jj log -r 'main::@'` 为准——@ 指针随每次父提交重写漂移，不钉死） | — | **A2 修复 + 红灯测试（已实测转绿，未提交）** | 🔶 见 §1 收尾 |

> 提交链哈希以 2026-12-07 历史手术（勘误 #7）后为准；手术仅重排拓扑，树状态零变化（fitness 7 passed 复验）。

- **main bookmark 停在 1053c84a**，工作链领先 15 个提交——是否快进（`jj bookmark set main -r <rev>`）**由用户裁决，交接模型不动 bookmark**。
- **严禁 `jj git push`**（红线，上游手册 §0.1）。

### 0.2 工作副本（@）当前内容 = A2 的全部变更

```
M src/tui/ui/response/streaming.rs   # raw_str[15..] → strip_prefix 前缀剥离（含注释）
M src/tui/ui/editor.rs               # &entry.id[..8] → truncate_chars SSOT（含注释 + 顶部 use）
+ 两文件尾部各新增 #[cfg(test)] mod tests（红灯测试留档）
```

红灯已实测：两测试在修复前**精确 panic 于 streaming.rs:64:42 / editor.rs:23:26**（手册指认的两行）；修复后 `cargo test --lib -- does_not_panic` → 3 passed（2026-12-07 实测）。

---

## 1. Card A2 收尾（剩余 4 步，照抄执行）

1. **反假守护**：把 `src/tui/ui/response/streaming.rs` 第一分支的 `Span::raw(rest.to_string())` 临时改回 `Span::raw(raw_str[15..].to_string())` → `cargo test --lib -- does_not_panic` → **实测 2 条 panic 变红** → 还原 → 转绿。（editor.rs 同理可反转 `truncate_chars` 调用为 `&entry.id[..8]`，一条即可。）
2. **CHANGELOG**：`[Unreleased]` Fixed 段追加一条（措辞参考）：
   `- **TUI 裸字节切片 panic 清零（2026-12-07 全库审计）**：WS/SSE 流式视图 `raw_str[15..]` 魔法偏移在窄窗格（宽度 <13 列）折行或字节 15 落入多字节字符内部时确定性崩溃；编辑器标题 `&entry.id[..8]` 在多字节 id 下同源崩溃——分别改为前缀剥离（strip_prefix，零魔法偏移）与 SSOT `truncate_chars`（TestBackend 离屏红灯锁定）。`
3. **门禁**：`cargo fmt --check` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo test --lib -- tui::` 全绿。
4. **提交**：`jj describe -m "fix(tui): 消除 WS 流视图与编辑器标题栏裸字节切片越界/UTF-8 Panic（A2）" && jj new -m "WIP"`

---

## 2. Card A3 执行卡（预审计点已全部二次取证确认）

> 上游手册 §4（Wave 2 A3）为基准，以下为本次会话**复核后的精确锚点与补充暗礁**。

1. **`src/cli/plugin_route.rs:66-76` `is_url_token`**：http/https 分支改调 `crate::http::url::has_http_scheme(token)`（已核实存在于 `src/http/url.rs:19`，大小写无关有既有测试）；其余前缀（`ws://`/`wss://`/`localhost`/`127.`/`0.0.0.0`/`[::1]`）用零分配 helper：
   ```rust
   fn starts_with_ignore_ascii_case(s: &str, prefix: &str) -> bool {
       s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
   }
   ```
   语义保持：`localhost`/`127.` 等同样大小写无关（现实现经 `to_ascii_lowercase()` 已是无关，迁移不得变严/变松）。
2. **`src/logs/collect.rs:196`**：**禁止引 `crate::http`**（`("logs","http")` 不在 ALLOWED_EDGES，fitness 守护会红）。就地改：
   ```rust
   if uri.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://"))
       || uri.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://"))
   ```
   行为变更 = 大写 `HTTP://` 从「未支持 scheme 报错」变为命中 Http 路由（这是修复目标）。**补单测**锁 `HTTP://127.0.0.1:...` 路由命中（collect.rs 已有 `#[cfg(test)]`，找同构路由测试跟随）。
3. **`src/ai/context.rs` 头值行（现约 L44 区域，A1 改动后行号有漂移，grep `unwrap_or("(binary)")` 定位）**：`v.to_str().unwrap_or("(binary)")` → `std::str::from_utf8(v.as_bytes())` Ok 保真（含合法中文头）、Err 才回落 `"(binary)"`。补两条单测：中文头保真 + `0xFF` 非法字节回落。**注意**：A1 已在本函数加了 `own` 提取（mask 分支），两改动正交、不要互相覆盖。
4. **Clean Imports（rust-dev 第 7 条）**：`src/tui/handlers/editor.rs`（`crate::tui::event::TuiEvent` 函数签名内全路径 + `crossterm::event::KeyModifiers::SHIFT`）→ 顶部 use；`src/exporter/mod.rs` ~L71、`src/report/mod.rs` ~L104 的函数体内 `std::path::PathBuf::from(...)` → 顶部 use（先查文件头是否已有同名导入，冲突时保留限定路径并注释）。
5. **CHANGELOG**：logs 大写 scheme 行为变更 + AI 上下文 UTF-8 头保真各一条。**提交**：`refactor(dry): 收敛大小写无关 URL 前缀匹配、修复 AI 上下文 UTF-8 头保真并清理内联全路径导入（A3）`。门禁同 A2 第 3 步 + `cargo test --lib -- logs:: ai::`。

---

## 3. Card C1 执行卡（拆解方案已设计完毕，照做即可）

**实测现状（2026-12-07）**：`src/cli/dispatch.rs` 全文 586 行、零单测；`pub async fn dispatch` 横跨 L27–L585。分支分布：Test **L46–271（226 行，头号巨石）**、Replay L319–417（99）、Ai L422–484（63）、None/内联 L538–582（45）、Web L517–537（21）、其余小臂各 ≤22。

**勘误**：上游手册 C1 第 2 步「T3b 两段重复 spawn_blocking 闭包顺带合并」——**已经不存在**：`collect_result_blocking`（L13–24）已是单一 helper，L234/L378 两处调用。此项无需做。

**拆解方案（机械搬移，standards §2.3 等价性铁律：禁止顺手改逻辑/文案/退出码）**：
1. `src/cli/dispatch.rs` → 目录模块 `src/cli/dispatch/`：
   - `mod.rs`（目标 ≤120 行）：顶部 use + `collect_result_blocking`（`pub(super)`）+ `dispatch` 薄 match——保留小臂（Logs/History/Diagnose/Generate/Mock/Init/Export/Import/Plugin/Tui/Ast，它们本身就是薄路由委托），Test/Replay/Ai/Web/None 五臂各改为一行委托调用；
   - `test_cmd.rs`：`async fn handle_test_cmd(args: TestArgs, cli: &Cli) -> Result<()>`（用 `cli.debug/debug_on_failure/default_scheme`）；
   - `replay_cmd.rs`：`async fn handle_replay_cmd(args: ReplayArgs) -> Result<()>`（不用 cli）；
   - `ai_cmd.rs`：`async fn handle_ai_cmd(command: AiCommands) -> Result<()>`；
   - `web_cmd.rs`：`async fn handle_web_cmd(args: WebArgs, cli: &Cli) -> Result<()>`（用 `cli.env`）；
   - `inline_mode.rs`：`async fn handle_inline_or_plugin(cli: &Cli) -> Result<()>`（None 臂整体，含 N8 exit 2 逻辑——**一段都不许动**）。
2. 搬移手法：整段剪切 → 粘贴到新文件 fn 体 → 只去一层缩进 → `cargo check` 逐文件过编译 → `jj diff -r @` 人工比对无语义 diff。
3. 验证：`cargo test --bin rupost && cargo test --workspace && bash tests/verify_features.sh`；**行为锁**：N8 的 `test_no_subcommand_is_usage_error_exit2`、AST exit 测试必须保持绿。
4. **提交**：`refactor(cli): 拆解 586 行 dispatch 巨石函数为按域子处理器（C1，纯搬移零语义变更）`。
5. 棘轮联动：拆完后 `mod.rs` 若 >650 生产行数棘轮会红（不会——预计 ~120 行）；各新文件均在 650 内。

---

## 4. Card S1 收尾（上游手册 §5 四条扫描 + 对账）

- 扫描命令照抄手册 §5（rg 裸切片 / tests 轮询 timeout / 手写 http 前缀与反斜杠替换 / `make reconcile`）。
- **本次会话已建立的存量基线**（修复后对照用）：
  - 裸切片 20 处（A2 消掉 3 处后余 17）：`mock/trie.rs` 5 处（segments 尾切片，安全）；`plugin/driver.rs:598`、`http/url.rs:240`、`logs/trust.rs:104`、`importer/curl.rs:147`、`variable/resolver.rs:514 &output[6..]`、`web/handlers/run.rs:46-47 b[..8]/b[9..15]` **需逐条人工核边界**；`web/mock_manager.rs:154`（Uuid hex，ASCII 安全）；`cli/parser.rs`、`plugin_route.rs:104`（Vec 尾切片，安全）。
  - 手写 http 前缀 9 处：A3 消 2 处后，剩 `http/url.rs:211/213`（SSOT 内部，合法）、`importer/mod.rs:72-74`（`"http "` HTTPie **方法**嗅探，非 scheme，合法）、`logs/sources/http.rs:522`（测试断言，合法）。
  - 反斜杠替换 2 处（`display_posix`/`path_guard`，均为路径归一化合法点）。
- 处置规则照手册 §5：合法模式（Test Server 后台 spawn）不改动；中大型设计问题**禁止临场发挥**，登记 future_backlog 附 `文件:行号`。

---

## 5. 最终四重门禁 + checkpoint 回填（S1 之后必做）

1. 上游手册 §6 四条：`cargo fmt --all -- --check` / `cargo clippy --workspace --all-targets --all-features -- -D warnings` / `cargo test --workspace` / `bash tests/verify_features.sh`。
2. **背景**：本批此前唯一的终门禁在构建期被主动终止（原因：避免红灯代码被编进门禁造成假红），**已提交链（1053c84a 之后 7 笔）从未跑过完整全量**——本次最终门禁就是它们的首次全量验证，红了必须修 forward，不许绕。
3. `checkpoint.md` §1 两处测试计数（现写 1506/88）刷新为本次 `cargo test --workspace` **真实输出数字**；`doc/plans/progress_summary.md` 若有基线引用同步。
4. `jj log -r 'main::@' --stat` 复核每笔职责单一；确认无 push。

---

## 6. 实测勘误表（上游手册 vs 实际，防下一个模型重踩）

| # | 手册说法 | 实测 | 处置 |
| :--- | :--- | :--- | :--- |
| 1 | R2：`Result<_,String>` 当前实测 35（基线 42 可下调） | **实测 42 = 基线，无债可还**（rg `-o` 与 `count_pattern` 同口径复核） | 棘轮保持 42 不动（已登记在 33125e52 提交消息） |
| 2 | A1 测试形态 body `{"echo":"tok8char",…}` | 裸值 `tok8char`（无 `Bearer ` 前缀）**不**被按值通道掩（整串口径与既有决策表 100% 一致是手册自己的要求） | 断言只锁整串；裸值缺口登记 future_backlog M 节 ✅ |
| 3 | A2 示例 id `"测试记录123"`（15 字节）会 panic | **不会**——`[..8]` 切点恰在 `记` 完整边界；红灯须用 `"测试世界12345"`（`世` 占字节 6–8，`[..8]` 切进码点内部才 panic） | 红灯测试已用正确形态 ✅ |
| 4 | （手册未写）快照类型 | `SnapshotEntry.response: Option<ResponseSnapshot>`（headers 是 **HeaderMap**）；**别与 `SnapshotResponse`（headers 是 `Vec<(String,String)>`）混淆**——后者属 ExecutionSnapshotEntry 面 | A1 已按正确类型实现 ✅ |
| 5 | C1「若 T3b 重复闭包仍在顺带合并」 | 已不存在（`collect_result_blocking` 单一 helper） | 跳过 ✅ |
| 6 | （暗礁补充）fitness 依赖边扫描 `collect_edges` **不剔注释行** | doc 注释里的 `` `crate::<模块>::` `` 字面会被计为假依赖边（variable/types.rs 事故；且修复注释本身再写字面会二次自咬——自指教训） | 注释措辞已留规约 ✅；A3/C1 写注释时同样禁写跨模块全路径字面 |
| 7 | （流程暗礁）跨卡编辑序列：R2 测试文件先于 fix(variable) 落盘，`describe` 把两文件吸入同笔提交、R2 描述落在空提交（`jj log` 的 `(empty)` 标记当时被漏看） | `jj split -r <rev> <fileset>` + `jj abandon` 手术重排恢复一卡一笔（后代自动 rebase，树状态零变化） | **同一工作副本混有下批改动时，先封存已验证批再开下一卡**；describe/new 后必看 `(empty)` 标记 ✅ |

---

## 7. 铁律速查（详情见上游手册 §0 与 jj-workflow skill）

- jj 写描述命令一律带 `-m`；`jj --no-pager`；分支操作用 `jj bookmark set`。
- TDD：红灯实测留档 → 最小实现 → 反假守护（反转核心修复行确定性变红）→ 还原。
- 一卡一原子提交；CHANGELOG/台账同批落位（§15.2：断言必须指向真实锚点）。
- **未经用户明确确认禁止 `jj git push`**。
- 并行工作区 `rupost-m1`（`../rupost-m1`）不触碰、不 rebase。
