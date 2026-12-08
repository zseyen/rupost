# 08 - M1 Bot 查漏补缺 Flash 执行手册（PR #24）

> **状态**：`Archived / Done`（2026-12-08 第四批文档治理：PR #24 的 S1/B1–B5 修复已全部合入 `main`，核心结论已萃取至 [`executed_plans_digest.md` §11](../../architecture/executed_plans_digest.md)；后续未执行工作见 [`2026-12-08-unexecuted-work-master-inventory.md`](../2026-12-08-unexecuted-work-master-inventory.md)）
- **适用读者**：flash / 小上下文模型、并行子 Agent、人类接手者
- **来源**：GitHub [PR #24](https://github.com/zseyen/rupost/pull/24) — Cursor Security Reviewer（1）+ Bugbot（5）
- **契约 SSOT**：本手册管「怎么改」；业务/接口冲突以 [`02`](./02-architecture-and-tech-choices.md) §3.1–3.2（含本次补丁条款）为准
- **禁止**：扩大范围到 M2 / repro.http；重写并行调度；发明第四退出码；失败 detail 旁路 Secrets Masker；相对路径依赖进程 cwd

---

## 0. 30 秒搞懂

M1 的 `preflight` + `@seed` 主路径已绿，但 **失败出口 / 并行 Cookie / ensure 探活身份 / fail-fast 报告形状 / 文件路径基点** 与 `02` 不变量未对齐。本手册把每条拆成：现状锚点 → 冻结决策 → 红灯测试 → 最小改法 → 验收命令。

**成功一句话**：5 条剩余 finding 全部有反假单测；`cargo test --lib preflight:: runner::engine::` 绿；不引入新的明文 detail 出口。

---

## 1. 开工前必读（不可跳）

| 顺序 | 读什么 | 目的 |
| :---: | :--- | :--- |
| 1 | **本文件全文** | 任务边界与决策表 |
| 2 | [`02` §3.1–3.2](./02-architecture-and-tech-choices.md) | 已补丁的不变量（脱敏 / ensure 继承 / Cookie 快照 / fail-fast 形状 / 文件基点） |
| 3 | 下方 §3 代码锚点 | 用符号名定位，勿死盯行号 |

权威冲突：**接口 → 02；本手册 → 执行切分与测试名。**

---

## 2. Finding 总表（按优先级）

| ID | 来源 | 严重度 | 状态 | 一句话 | 主文件 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **S1** | Security | MEDIUM | **已修** | 失败 detail 过 Secrets Masker | `src/preflight/mod.rs` |
| **B1** | Bugbot | High | **已修** | ensure 探活继承 headers/plugins/timeout | `src/runner/engine/batch.rs` |
| **B2** | Bugbot | High | **已修** | seed Cookie 冻结快照灌入并行 worker | `batch.rs` + `parallel.rs` |
| **B3** | Bugbot | Medium | **已修** | fail-fast 补插合成完整报告形状；started ≠ results 全键 | `batch.rs` |
| **B4** | Bugbot | Medium | **已修** | `[preflight].files` 相对路径相对 toml 目录 | `src/preflight/mod.rs` |
| **B5** | Bugbot | Low | **已修** | SHA mismatch 切片用 trim 后长度 | `src/preflight/mod.rs` |

**推荐提交切分（原子，一批一事）**：`B5` → `B4` → `S1`（若未提交）→ `B1` → `B2` → `B3`。  
低风险先落地；B2/B3 动执行机，单独测。

---

## 3. 代码现状锚点（符号名）

> 行号会漂；以符号为准。2026-12-08 PR #24 / 本地 dirty `preflight/mod.rs`。

| 主题 | 符号 | 现状问题 |
| :--- | :--- | :--- |
| ensure 探活 | `BatchExecutor::run_seed_barrier` 内 `SeedKind::Ensure` 分支 | `ParsedRequest { headers: vec![], metadata: default(), … }` 裸 GET |
| 并行 Cookie | `ParallelScheduler::new` / `run` / `build_executor_with_state` | worker 只吃**依赖边** `cookie_state`；无 `initial_cookie`；seed 跑在 suite `self.executor` |
| seed 导出 | `TestExecutor::export_cookie_state` | 已有 API，barrier 后未接到 ParallelScheduler |
| fail-fast 补插 | `batch.rs` 主阶段后 `for ((path, n), result) in seed_results` | `else { results.push((path, vec![result])) }` 短向量 |
| teardown started | `parallel_started_files.unwrap_or_else(\|\| results 全键)` | 串行 fail-fast 时短向量路径被当成 started |
| 文件 SHA | `check_file` / `run_preflight` 调点 | `std::fs::read(item_path)` 无 base；注释仍写 cwd |
| 配置基点 | `PreflightOptions.config_base` / `load_section_with_base` | 只用于找 toml / 变量，未传入 `check_file` |
| 脱敏出口 | `mask_var_pattern_actual` / `mask_preflight_detail` / `collect_context_secrets` | S1 已加；勿删、勿旁路 |

---

## 4. 铁律（违反即返工）

1. **TDD**：每条 finding 先写/改红灯测试，再改生产代码。
2. **最小 diff**：只动本 finding 相关符号；不「顺手重构」parallel 合并策略。
3. **复用 SSOT**：脱敏 → `RedactionPolicy` / `redact_url` / `redact_explicit_secrets`；Cookie 导入导出 → 既有 `export_cookie_state` / `import_cookie_state` / `build_ephemeral_clone_with_cookies`。
4. **串行路径回归**：修并行时跑一遍串行 seed（同 executor 本就共享 jar，勿破坏）。
5. **反假守护**：每条新测删掉/反转生产修补后必须确定性变红。

---

## 5. 逐条执行卡（Flash 照抄）

### S1 — Preflight 失败 detail 脱敏（已修，接手时先核对）

**冻结决策**

- `var_patterns` 不符：`RedactionPolicy::builtin().redact_assertion_value(name, Some(v))` + 上下文敏感值按值擦除；敏感键整体 `[REDACTED]`。
- 探活未解析 / HTTP 失败：`redact_url` + `mask_free_text_and_secrets` + `redact_explicit_secrets`。
- 成功路径保持「已就绪」「格式匹配」，不回显原值。

**验收**

```bash
cargo test --lib preflight::tests::failure_detail_never_echoes_secrets_table
```

若测试不存在或失败 → 视为未修，按当前 `src/preflight/mod.rs` 内 helper 对齐补齐。

---

### B5 — SHA mismatch 切片 panic（先做，最小）

**冻结决策**

```text
let expected = expected.trim();
let exp_prefix = &expected[..16.min(expected.len())];
let act_prefix = &actual[..16.min(actual.len())];
```

**红灯测试**（`preflight::tests`）

- 输入 `expected = "   abc   "`（trim 后 3 字符）、实际哈希不匹配 → **不 panic**，`detail` 含「SHA-256 不匹配」。

**改点**：仅 `check_file` 失败分支。

**验收**：`cargo test --lib preflight::tests::file_check_table`（扩展用例）。

---

### B4 — 文件路径相对 toml 目录

**冻结决策**

1. `load_section_with_base` 已定位 `rupost.toml` 路径时，记下 `toml_dir = path.parent()`。
2. `run_preflight` 把 `toml_dir` 传给 `check_file`。
3. `check_file(base, item_path, expected)`：
   - `Path::new(item_path).is_absolute()` → 原样读；
   - 否则 → `base.join(item_path)`（`base` 缺省时退化为 cwd，仅无 toml 空段早退场景）。
4. **禁止**改变 `[preflight]` 段缺失 → 空报告就绪 的语义。

**红灯测试**

- 临时目录 A：写 `rupost.toml` + `[preflight].files = [{ path = "fw.bin", sha256 = <正确> }]`，旁置 `fw.bin`。
- 进程 `cwd` 设为无关目录 B；`PreflightOptions.config_base = Some(A)`（或能发现 A 的基点）。
- 期望：该 file 项 `ok == true`。反假：改回 `fs::read(item_path)` 必红。

**验收**：`cargo test --lib preflight::`

---

### B1 — ensure 探活继承身份

**冻结决策**（写进 02 的 F-06 补丁）

构造探活请求时：

| 字段 | 值 |
| :--- | :--- |
| `method` | `"GET"` |
| `url` | `probe_url.clone().unwrap_or_else(\|\| req.url.clone())` |
| `headers` | `req.headers.clone()` |
| `body` | `None` |
| `metadata.timeout` | `req.metadata.timeout` |
| `metadata.plugins` | `req.metadata.plugins.clone()` |
| `metadata.seed` | `None`（探活不是 seed） |
| `metadata.captures` | 空 |
| `base_path` | `req.base_path.clone()` |
| `redacted_var_hints` | `req.redacted_var_hints.clone()` |
| `line_number` | `req.line_number` |

**红灯测试**（优先集成 / `tests/preflight_and_seed_test.rs` 或 `runner` 单测）

- Mock：资源 GET 无 `Authorization` → 401；有正确 Bearer → 200。
- seed：`# @seed ensure` + `PUT` 同 URL + `Authorization: Bearer {{token}}`。
- 期望：探活带上 Authorization → 200 → **跳过写入**（warning 含「已就绪」）；若仍裸 GET → 401 → seed 失败（今日 bug）。

**改点**：`run_seed_barrier` 内构造 `probe` 的那一处，勿改状态码分支语义（2xx / 404 / 其它）。

**验收**：相关 seed ensure 测例 + 既有 ensure 契约不回退。

---

### B2 — 并行 seed Cookie 广播

**冻结决策**

1. `run_seed_barrier` 成功路径结束后（即将派发并行主阶段前）：
   ```text
   seed_cookie = self.executor.export_cookie_state()?  // Option<Value>
   ```
2. 扩展 `ParallelScheduler::new`（或等价）增加参数：
   ```text
   initial_cookie_state: Option<serde_json::Value>
   ```
3. worker 取 cookie 时：
   ```text
   dep_cookie.or_else(|| initial_cookie_state.clone())
   ```
   - 根文件无依赖 → 必须拿到 seed 快照；
   - 有依赖 → 仍用父 worker 导出的 cookie（父从 seed 起步则闭包含 seed）。
4. **串行模式**：不改（同 `self.executor` 已含 seed cookie）。
5. **禁止**把 seed cookie 写入依赖图假节点；禁止合并多 jar（沿用现有「多父取末位 + warn」）。

**红灯测试**

- seed 请求：服务端 `Set-Cookie: session=...`。
- 主请求（另一文件或同文件非 seed，`--parallel`）：断言发出的 Cookie 含 `session`。
- 反假：去掉 `initial_cookie_state` 传递 → 主请求无 session → 红。

**接线提示**：`batch.rs` Parallel 分支 `ParallelScheduler::new(..., seed_cookie)`；`parallel.rs` `build_executor_with_state` 调用点用 `dep.or(initial)`。

**验收**：

```bash
cargo test --lib runner::engine::
# 若有并行 seed 集成测，一并跑
```

---

### B3 — fail-fast 报告形状 + started

**冻结决策**

1. `seed_results` 补插遇到 `results` 中无该 `path` 时：
   - **禁止** `push((path, vec![seed_only]))`；
   - 按 `files_map[path].requests` 合成完整 `Vec<TestResult>`：seed 编号用实值，其余 `TestResult::skipped` + warning「主阶段未启动（fail-fast）」；`phase` 用 `ExecutionPhase::of`。
2. **串行 fail-fast**：在 `'outer` 循环内维护 `serial_started: Vec<PathBuf>`（每次真正 `execute_all` 前 push）；teardown 的 `started` =
   ```text
   parallel_started_files.unwrap_or(serial_started)
   ```
   禁止默认 `results.iter().map(|(p,_)|)` 在串行路径冒充（并行仍用 `started_files`）。
3. `--seed-only` / `seed_failed` / `dry_run` 的「合成完整形状」分支已正确，可作参照，勿重复发明。

**红灯测试**

- 两文件 A（先失败）、B（含 1 seed + 1 main）；`--fail-fast` 串行。
- 断言：B 的结果列表长度 = 2；main 槽为 skipped；teardown 若只标在 B 且 B 未启动 → **不**执行 B 的 teardown（或按你们 teardown 契约显式断言「未 started」）。
- 反假：恢复短向量 push → 长度 1 或误跑 teardown → 红。

**验收**：针对 batch fail-fast 的单测 / 集成测。

---

## 6. 验证命令（每条提交前）

```bash
# 窄
cargo test --lib preflight::
cargo test --lib runner::engine::

# 相关集成（存在则跑）
cargo test --test preflight_and_seed_test

# 提交前至少
cargo test --lib preflight:: runner::engine::
cargo clippy --lib -p rupost -- -D warnings
```

全量 `cargo test` / `examples/run_all.sh` 在 B2/B3 合并前建议跑一次（执行机热路径）。

---

## 7. 禁止清单（Flash 常见跑偏）

| 不要做 | 原因 |
| :--- | :--- |
| 探活改成复用整个 `req.clone()` 再改 method | 会带上 `metadata.seed` / captures，污染 phase 与捕获 |
| 并行时让所有 worker 共享同一个 `Arc` Cookie jar | 与现有「每 worker 独立 jar + 导出合并」模型冲突，且有数据竞争 |
| 文件路径相对「套件目录」而不是「toml 父目录」 | `config_base` 是发现基点；真实 toml 可能在祖先；以 `find_config_path_with_base` 返回路径的 parent 为准 |
| 失败 detail 只 `replace(secret, "***")` 手写 | 旁路 SSOT；必须走 `RedactionPolicy` |
| 为修 B3 删除 seed 结果补插 | 报告会丢 seed 阶段证据；要合成完整形状，不是省略 |
| 改 F-06 状态码表（2xx/404/其它） | 不在本手册范围 |

---

## 8. 给 Flash 的单条 Prompt 模板

```text
你只修 PR #24 finding <ID>（见 doc/plans/.../08-m1-bot-findings-flash-handbook.md §5）。
先读 02 §3.1–3.2 对应不变量与本手册该节「冻结决策」。
TDD：先写红灯测试，再最小改生产代码。
禁止改其它 finding / 禁止重构无关模块。
验证：手册 §6 对应命令。
完成后用 jj/git 按项目纪律原子提交（仅在用户要求时提交）。
```

---

## 9. 文档同步（本批已做 / 接手勿漏）

| 文件 | 动作 |
| :--- | :--- |
| `02-architecture-and-tech-choices.md` §3.1–3.2 | **已补**：失败脱敏、文件基点、SHA 切片、ensure 继承、Cookie `initial_cookie_state`、fail-fast 形状 |
| 本手册 `08` | 执行 SSOT |
| `README.md` 权威域矩阵 | 增加 `08` 行 |
| `progress_summary.md` | 各 finding 合入后由执行者追加一行（本手册不代写进度） |

---

## 10. 完成定义（DoD）

- [x] B5/B4/B1/B2/B3 各有反假测试且绿（已合入 `main`）
- [x] S1 测试仍绿（回归）
- [x] `02` 条款与代码一致（无「文档说了代码无」新缝）
- [x] clippy `-D warnings` 通过
- [ ] PR #24 上对应 bot 评论可回复「fixed by \<sha\>」
