# 07 - M0 Flash 执行手册（含 v0.5.1 补丁 + 基础功能 + 日志取证）

- **状态**：`Ready`（统一串行流水线；契约以 01/02/03/05 为准，外部审计账本见 [`../2026-12-03-external-audit-synthesis-and-fix-plan.md`](../2026-12-03-external-audit-synthesis-and-fix-plan.md)）
- **日期**：2026-12-03
- **适用读者**：flash / 小上下文模型、人类接手者、并行子 Agent
- **基线**：RuPost `main` @ `747f467b`（= v0.5.1）；计划包 bookmark `docs/lifecycle-repro-logs-preflight`
- **禁止**：跳过 **F0 补丁** / Phase 0 / M0-Pre 直接写 `src/logs/`；发明第四退出码；默认全量注入 `X-Request-Id`；让 `rupost-ai` 依赖 `logs`；实现厚 Agent 平台（plan/apply、策略引擎、Landlock、MCP×10）

---

## 0. 30 秒搞懂你要交付什么

**两条用户痛点**：

1. **信任洞**：v0.5.1 仍有 KI-19..24 / N1 等「文档说了但没做真 / 会挂死」——必须先补。
2. **取证断点**：发布测挂后，开发机要能 `replay` + 自动捞服务端堆栈。

**本流水线交付物（按顺序）**：

| 阶段 | 交付 | 对应外部 Wave |
| :--- | :--- | :--- |
| **F0** 基础补丁 | KI-19/20/21/22/23/24 + N1 + N7 窄修 → 可发 v0.5.2 | Wave A |
| **Phase 0** | 走查包 + M0/M0-Pre 红灯测试 | （lifecycle） |
| **M0-Pre** | 脱敏/子进程/history + var-state/报告脱敏/非 TTY 钩子 | Wave B + C1-0a/b |
| **F1** 基础功能 | `matches` / `not exists` + 文档示例进 CI | Wave C |
| **M0** | `src/logs/` + Q1-A 注入 + replay/test 取证 + `logs query` | Wave E |
| **（可选）R0** | Agent 薄 JSON 契约 | Wave D，**有信号再开，不阻塞 M0 DoD** |

**不是本流水线**：`preflight`、`@seed`、完整 `repro.http`、Cookie/CSRF（M1/M2）；数据驱动/Action/Schema（0.6 信号驱动）。

**成功一句话**：补丁批全绿之后，`rupost replay ./inc --target http://127.0.0.1:8080 -e dev --log-source file:///tmp/app.log --explain` 能按 ID/时间窗捞到脱敏堆栈，且普通 `rupost t` **不改**请求头。

---

## 1. 开工前必读顺序（不可跳）

| 顺序 | 文件 | 读什么 |
| :---: | :--- | :--- |
| 1 | **本文件全文** | 统一流水线与禁令 |
| 2 | [`../2026-12-03-external-audit-synthesis-and-fix-plan.md`](../2026-12-03-external-audit-synthesis-and-fix-plan.md) §2–§3 | KI/N/F 账本与砍掉清单 |
| 3 | [`01` R1–R5c, R13 + §六非目标 + §八术语](./01-prd-and-user-stories.md) | lifecycle 需求边界 |
| 4 | [`02` ADR-3 + §2 + §5](./02-architecture-and-tech-choices.md) | 日志接口冻结 |
| 5 | [`03` L1 + 日志专项 #1–#9](./03-test-plan-and-walkthrough.md) | 测试名即验收 |
| 6 | [`05` Q1/Q4/Q13/Q14 + S1–S5](./05-risks-open-questions-and-gaps.md) | 已拍板决策 |
| 7 | [`04` Phase 0 → Stage 2](./04-mvp-execution-plan.md) | lifecycle 提交切分（字母号） |

**权威冲突时**：业务 → `01`；接口 → `02`；测试名 → `03`；拍板 → `05`；**KI/N 修复清单 → 外部汇总文档**。本手册管「顺序怎么跑」。

---

## 2. 铁律（违反即返工）

1. **TDD**：每个原子提交先写/改红灯测试，再写生产代码。
2. **jj 原子提交**：一批一事；`jj st` 干净再开工；`jj diff -r @- --stat` 复核。
3. **先 F0 再 lifecycle 功能码**：禁止在 KI-19/N1 仍红时开始 `src/logs/` 大改。
4. **退出码**：只允许 `0/1/2`。配置/用法错 → **exit 2**；运行期日志抓取失败 → **不改**原 exit 1。
5. **Q1-A 按需注入**：仅 `replay` 或 `--log-source` / `--incident-out` 时注入；普通 `rupost t` 零改头。
6. **禁止 `("ai", "logs")`**：AI 只吃预脱敏 `String`。
7. **仓库日志源默认禁**：须 `--allow-project-log-sources`。
8. **时间窗**：`[logs] time_window_slack_secs` 默认 2；禁止散落魔法数；M0 不做 CLI（P1-6）。
9. **history 默认** `session_plaintext`（Q13）。
10. **不碰 M1/M2**：无 `@seed` / `preflight` / 完整 `repro.http` 生成器。
11. **不碰厚 Agent**：无 plan/apply、策略文件、Landlock、半 sysexits、`--profile agent` 当安全开关。
12. **主入口瘦身**：`dispatch` 只映射；`run_replay` 下沉 runner。

---

## 3. 代码现状锚点（动手前用 rg 复核）

> 行号会漂移；以符号名为准。2026-12-03 `main` 实证。

### 3.1 F0 / F1 补丁与基础功能

| 主题 | 路径 | 要改什么 |
| :--- | :--- | :--- |
| mock 延迟 | `src/mock/`（`MockVariant`） | 增加 `delay_ms`，匹配后 `tokio::time::sleep`（KI-19） |
| `@name` 解析 | `src/parser/metadata.rs` | `# @name:Fourth`；空名**真实行号**（KI-21/22） |
| default_env 警告 | variable/CLI 警告路径 | 文案写 `default_env` 来源，不写假 `--env`（KI-23） |
| explain 文案 | AI/explain 分支 | 路径缺失勿「期望 None，实际 None」（KI-20） |
| 并发钳制 | `src/runner/engine/parallel.rs` + clap | `concurrency == 0` → exit 2；设上限（如 256）（N1） |
| 单测隔离 | workspace sandbox 测试 | 清除/固定 `RUPOST_HISTORY_DIR`（KI-24） |
| import / triage | `importer` / `ai triage` | 垃圾输入、非法 `--format` → exit 2（N7） |
| var-state | `src/variable/` | 默认不持久化 CLI `--var`；危险开关显式（KI-14） |
| 断言 | `src/assertion/` | `matches`、`not exists`（KI-15 / F1/F2） |

### 3.2 M0 / M0-Pre 取证

| 主题 | 路径 | 要改什么 |
| :--- | :--- | :--- |
| 退出码白名单 | `src/main.rs` | 追加 `LogSourceError` 等 → exit 2 |
| `RupostError` | `src/error.rs` | `LogSourceError`；`Other` 零净增 |
| Replay/Test CLI | `replay.rs` / `test.rs` | flatten `LogCollectArgs`；replay 加 `-e/--var` |
| dispatch Replay | `dispatch.rs` | → `runner::run_replay` |
| on_failure | `on_failure.rs` | **保留**旧 `extract_trace_id`；新提取器另写 |
| ProcessGroupGuard | `platform/process.rs` | 复用 |
| JSON 报告 | `report/json.rs` | `masking` + 项目 `RedactionPolicy`（S2/S4/N3） |
| URL/快照脱敏 | `redact/policy.rs` / `snapshot_mask.rs` | S3/S5 |
| AI | `FailureContext` | 加 `log_excerpt`；不依赖 logs |
| fitness | `architecture_fitness_test.rs` | `logs` 边；禁 `ai→logs` |
| 走查包 | `tests_e2e/walkthrough/` | **尚不存在** → Phase 0 |
| lib | `src/lib.rs` | `pub mod logs;` |

---

## 4. 统一执行顺序（严格串行）

```text
F0  基础补丁（C-F0-1 … C-F0-8）     ← 可发 v0.5.2
    ↓
Phase 0（C0-1 → C0-2 → C0-3）      ← 0 行生产功能（除占位）
    ↓
M0-Pre（C1-0a → C1-0b）            ← 含 Wave B：var-state / 报告脱敏 / 非 TTY 钩子
    ↓
F1  基础功能（C-F1-1 … C-F1-3）     ← matches / not exists / 文档 CI
    ↓
M0（C1-1 → C1-2 → C1-3 → C1-4）    ← 日志源 + 取证接线
    ↓
里程碑门禁 + H1 抽样
    ↓
（可选）Agent R0 — 见 §9；不计入 M0 必达 DoD
```

每个 `C-*` = **一次 jj commit**。不要把 F0 与 C1-1 揉进同一提交。

---

## 5. F0 — 基础补丁批（v0.5.2 · 先于一切大功能）

> 出处：外部审计 Wave A。目标：文档承诺做真 + 消灭挂死。

| 提交 | 内容 | 验收（红→绿） |
| :--- | :--- | :--- |
| **C-F0-1** | mock `delay_ms`（KI-19） | 配置 2000 → 实测 ≈2s；未配置仍毫秒级；超上限告警/截断 |
| **C-F0-2** | `# @name:Fourth` + 空名真实行号（KI-21/22） | JSON name；错误含真实 line |
| **C-F0-3** | `default_env` 警告文案（KI-23） | 含「来自 rupost.toml default_env」，无假 `--env` |
| **C-F0-4** | `--explain` 路径缺失（KI-20） | 无「期望 None，实际 None」；提示路径不存在/兄弟字段 |
| **C-F0-5** | `--concurrency 0` 拒收 + 上限（N1） | exit 2，15s 内必返回；不挂起 |
| **C-F0-6** | 单测隔离 `RUPOST_HISTORY_DIR`（KI-24） | 外部 env 下该用例仍绿 |
| **C-F0-7** | `import curl` 垃圾输入 exit 2（N7 半） | `curl notcurl` 类不得 rc=0 出垃圾 |
| **C-F0-8** | `ai triage` 非法 `--format` exit 2（N7 半） | 非法值不得 rc=0 静默回退 |

**F0 DoD**：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# 手工/脚本：KI-19/20/21 + concurrency 0 探针
```

**F0 不做**：`matches`、var-state 行为变更、`src/logs/`、MCP、JSON 信封大改。

---

## 6. Phase 0：测试先行（0 行生产功能）

### C0-1 走查包骨架

```text
tests_e2e/walkthrough/
  AGENT_PROMPT.md
  WALKTHROUGH_GUIDE.md
  run_walkthrough.py
  mock_target_server.py          # --port 0 --ready-file
  data/                          # 最小 W01–W08；其余 PENDING
```

- 隔离临时目录；W01–W08 对当前二进制可绿；W09–W23 标 `PENDING`
- **建议**：在 GUIDE 中增加 **F0 回归探针**小节（delay_ms / name:Fourth / concurrency 0），防止补丁回潮

```bash
cargo build
python3 tests_e2e/walkthrough/run_walkthrough.py --bin target/debug/rupost --only W01-W08
```

### C0-2 CI 防腐烂

- `tests_e2e/` pytest 复用靶场；`RUPOST_BIN=… pytest tests_e2e -q` 绿

### C0-3 红灯测试 + 依赖边预登记

| 文件 | 覆盖 |
| :--- | :--- |
| `tests/log_correlator_test.rs` | 日志专项骨架 |
| `tests/log_sources_adapter_test.rs` | 适配器/安全哨兵骨架 |
| `architecture_fitness_test.rs` | `logs` 出边 + `runner→logs`；**禁** `ai→logs` |
| 既有/新单测 | M0-Pre：S2–S5、G13、G14、Q13；F1：`matches`/`not exists` 可先红灯占位 |

可用空 `src/logs/mod.rs` 占位让 fitness 绿、功能测试红。

---

## 7. M0-Pre：安全底座 + 信任卫生（= 原 C1-0 + Wave B）

### C1-0a 脱敏漏口（S2–S5 + N3 主路径）

1. `JsonTestReport`/`JsonFileReport` 增加 `masking`
2. 注入项目 `RedactionPolicy` + `@sensitive`
3. `url`/`error`/`warnings` 补 `mask_pii` + `mask_inline_secrets`
4. `redact_url_audited` 解析失败 → `mask_inline_secrets`
5. 敏感 Header 非 UTF-8 → `[REDACTED]`
6. **（Wave B2）** junit/html 主路径与 json **同级脱敏**（至少密钥键；CHANGELOG 写明）

```bash
cargo test --lib security:: report:: history::snapshot_mask
```

### C1-0b 进程 / AI / history + Wave B 其余

1. 子进程环境白名单原语 → 接到 `on_failure` 与后续 logs cmd/plugin（G13）
2. `rupost-ai` 出网前二次脱敏（G14）
3. `history`：`masking` + `[history] mode` 默认 `session_plaintext`（Q13）；gitignore 告警；Unix `0600`
4. **（B1）** `--var-state` **默认不持久化** CLI `--var`；`--var-state-include-cli` 显式危险开关；capture 仍落盘
5. **（B3）** 回显型 Bearer：强化 `--mask-secret-value` / 显式值清单路径；文档写清键名驱动局限（N4）
6. **（B4）** 非 TTY 默认不执行 `--on-failure` shell，除非 `--allow-exec`

**DoD**：`cargo test --workspace` 零退化；KI-14 新行为有单测 + CHANGELOG。

---

## 8. F1 — 基础功能完善（断言短尾 · Wave C）

> 放在 M0-Pre 之后、大日志模块之前：加强 W1，且不与 `src/logs/` 抢同一文件面。

| 提交 | 内容 | 验收 |
| :--- | :--- | :--- |
| **C-F1-1** | `matches` 正则（KI-15 / F1） | `body.x matches "^…"` 绿/红正确；非法正则 exit 2；防 ReDoS（长度/复杂度） |
| **C-F1-2** | `not exists` / `!exists`（F2） | 字段在→红，删除后→绿；与 `!=` 语义写死 |
| **C-F1-3** | 文档示例 + 最小 CI 守护 | quickstart/`batch_and_workflow` 改正式语法；至少 1 条 e2e/示例进 CI，防再漂 |

**F1 不做**：JSON Schema（F3）、`--data-file`（F4）、`@skip-if`（F5）——信号驱动另立。

---

## 9. M0 实现切分（C1-1 … C1-4）

### C1-1 核心管道

新建 `src/logs/{mod,types,correlate,trust}.rs` + `sources/mod.rs`；`lib.rs` 导出。  
实现 `02 §2.2` 类型；**禁止** `LogQuery.since_secs`。  
`time_window_slack_secs` 默认 2；`LogSourceError` → exit 2。

```bash
cargo test --lib logs::
cargo test test_time_window_slack_secs_config_priority
```

### C1-2 Tier 1：`file://` + `http(s)://`

逆向 Seek、轮转、lossy UTF-8；Loki/ES/`token_env`；明文 token 拒；`wait_ms` 退避。

```bash
cargo test --test log_correlator_test
```

### C1-3 Tier 2/3：docker/compose/k8s/cmd/plugin

纯 argv；`ProcessGroupGuard`；白名单 env；plugin `log_source` 能力 + 二次脱敏。

```bash
cargo test --test log_sources_adapter_test
```

### C1-4 接线

`LogCollectArgs`；Q1-A 门控；独立 trace/request 提取（不改旧 `extract_trace_id`）；`run_replay`；`open_incident_bundle`；`redacted_var_hints` 回填；抓取预算 5；`FailureContext.log_excerpt`；`rupost logs query`。

```bash
cargo test --bin rupost
cargo test --test snapshot_replay_test
cargo test test_trace_inject_gating_q1a
```

---

## 10. （可选）Agent R0 — 不阻塞 M0 DoD

仅当存在真实 Agent/CI 机器消费痛点时开。范围见外部汇总 Wave D：紧凑 JSON 首行摘要、`validate` 先于发送（N2）、deadline/响应上限、JSON 内 `error.code`（进程仍 0/1/2）。

**禁止**借机实现方案 B 全量。

---

## 11. 对抗性查漏（动手前消化）

| ID | 发现 | 指令 |
| :---: | :--- | :--- |
| **H-01** | S2 行号已漂，缺口是 masking + 项目策略 | 以行为测试为准 |
| **H-02** | `walkthrough/` 不存在 | 必须先 C0-1 |
| **H-03** | 无 `log_excerpt` | C1-4 加字段并改 sample |
| **H-04** | incident 落盘 logs/repro 偏 M2 | M0 保同屏+#5/#6/#9；落盘可标 TODO |
| **H-05** | on_failure ≠ LogPipeline | 并存；勿删钩子、勿双套归组 |
| **H-06** | 钩子仍 shell，日志 cmd 必须 argv | 环境白名单可复用，shell 策略勿混 |
| **H-07** | Q15/Q16 | `file_seq` 1-based；Cookie 不进本流水线 |
| **H-08** | Windows `file://` | L1 必须覆盖 |
| **H-09** | 体积 ≤+1.5MB | 禁云 SDK |
| **H-10** | generator↔history 环 | history 不调 generator |
| **H-11** | clap 位置契约 | 跑 global args 表测 |
| **H-12** | 抓取预算 | `AtomicUsize` |
| **H-13** | F0 未完成就开 logs | **禁止**；先 F0 DoD |
| **H-14** | Wave B 与 C1-0a 改同一 `json.rs` | **合并进 M0-Pre**，勿平行两 PR |
| **H-15** | 厚 Agent 混进 M0 | 砍；R0 可选且后置 |

---

## 12. Flash 易错清单

| 错误做法 | 正确做法 |
| :--- | :--- |
| 先写 `src/logs/` 再修 KI-19/N1 | 先 F0 |
| 默认注入 `X-Request-Id` | Q1-A |
| `ai` 依赖 `logs` | 只传 `String` |
| 仓库 `file://` 默认可读 | 要 allow 旗标 |
| 时间窗魔法数 2 | 读配置 |
| M0 做 `@seed`/preflight | M1 |
| 一个 commit 含 F0+logs+matches | 按 C-* 切开 |
| `concurrency 0` 当「不限」 | exit 2 |
| var-state 继续默认可写 CLI 密钥 | B1 默认不写 |
| 实现 plan/apply 当「安全」 | 砍 |

---

## 13. 每提交自检与总 DoD

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# 按阶段选用：
cargo test --workspace                                    # F0 / M0-Pre / F1 末尾
cargo test --lib logs::
cargo test --lib security:: report:: history::snapshot_mask assertion::
cargo test --test architecture_fitness_test
cargo test --test log_correlator_test
cargo test --test log_sources_adapter_test
cargo test --bin rupost
cargo test --test snapshot_replay_test
tests/verify_features.sh
```

**流水线 DoD 勾选**：

**F0**

- [ ] KI-19/20/21/22/23/24 与 N1/N7 探针绿
- [ ] `cargo test --workspace` 绿

**Phase 0 / M0-Pre / F1 / M0**

- [ ] 走查包 W01–W08 独立可跑；F0 探针写入 GUIDE
- [ ] S2–S5 / G13 / G14 / Q13 / var-state 新契约绿
- [ ] `matches` / `not exists` 绿 + 文档不再写「暂未实现」
- [ ] `logs` L1+L2 绿；无 `ai→logs`
- [ ] `test_trace_inject_gating_q1a` + slack 配置测绿
- [ ] 日志失败不掩盖 exit 1；配置错 exit 2
- [ ] W15–W19、W21–W22 可绿或 progress 标明阻塞
- [ ] （目标）真实项目 H1：TTFD < 2min

---

## 14. 子 Agent Prompt 模板

**通用**：

```text
你在 rupost 实现 07 手册流水线。只做提交 <C-F0-x | C0-x | C1-0x | C-F1-x | C1-x>，禁止越界。
文档：doc/plans/2026-12-03-lifecycle-repro-logs-preflight/07-m0-flash-execution-handbook.md
审计账本：doc/plans/2026-12-03-external-audit-synthesis-and-fix-plan.md
TDD + jj 原子提交。禁止默认 X-Request-Id 注入、ai→logs、第四退出码、厚 Agent 平台。
完成后贴：jj diff -r @- --stat、验证摘要、未决问题。
```

**F0 专用追加**：`当前阶段 F0；禁止创建 src/logs/；禁止改 assertion matches。`

**M0 专用追加**：`F0 与 F1 必须已绿；Q1-A；time_window_slack_secs 默认 2；仓库日志源默认禁用。`

---

## 15. 进度回写

- 每完成一个 `C-*`：更新 [`progress_summary.md`](../progress_summary.md)
- F0 整批结束：CHANGELOG `[Unreleased]` 记 v0.5.2 候选
- M0 整批结束：再同步 README / guides（lifecycle 大文档同步仍可跟 04 的 C3-3）

---

## 16. 开放假设

| 项 | 假设 |
| :--- | :--- |
| Q15 `file_seq` | 1-based |
| Q16 Cookie/CSRF | 不在本流水线 |
| Agent R0 | 默认不排进 M0 必达；有信号再开 §10 |
| H-04 落盘 logs/ | 优先同屏；落盘可与 M2 收口并在 progress 标明 |
| 并发上限 | 默认钳制 **256**（可在实现单测中锁定） |
