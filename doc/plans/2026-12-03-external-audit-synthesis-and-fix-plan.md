# 外部实测审计汇总与修复计划（v0.5.1 基线）

- **状态**：`Archived`（2026-12-08 第四批文档治理：Wave A/B/C/E 全部交付 `main`，红队方案 C 裁决已萃取至 [`executed_plans_digest.md` §11](../architecture/executed_plans_digest.md)，余项 Wave D Agent R0 与 Wave F 已并入 [`2026-12-08-unexecuted-work-master-inventory.md`](./2026-12-08-unexecuted-work-master-inventory.md)；本文件可按需删除，原文留 git 历史）
- **日期**：2026-12-03
- **执行入口**：日常编码只跟 **07 手册**；本文件保留账本与砍掉清单，避免双头步骤。
- **来源**（只读汇总，原文在测试机 `/Users/zsyzzx/Downloads/rupost-test/`）：
  1. `rupost-v0.5.0-issues.md` — KI-1..KI-24 问题清单
  2. `rupost-v0.5.1-regression-report.md` — v0.5.1 回归结论
  3. `rupost-feature-expansion-analysis.md` — 功能拓展 F1–F16 + 版本路线
  4. `rupost-agent-integration-spec.md` — Agent 集成 AG-SPEC + 缺陷 N1–N12
  5. `rupost-agent-cross-domain-analysis.md` — 跨领域「方案 B」厚 Agent 平台设计
  6. `rupost-agent-redteam-review.md` — 对方案 B 的红队否决 → **方案 C / R0**
- **约束 SSOT**：[`2026-11-25-wedge-first-refocus.md`](./2026-11-25-wedge-first-refocus.md)；lifecycle 执行见 [`2026-12-03-lifecycle-repro-logs-preflight/07-m0-flash-execution-handbook.md`](./2026-12-03-lifecycle-repro-logs-preflight/07-m0-flash-execution-handbook.md)
- **进度**：本文件定计划；落地进度写入 [`progress_summary.md`](./progress_summary.md)

---

## 1. 六份文档一句话

| 文档 | 说了什么 | 对本仓库的含义 |
| :--- | :--- | :--- |
| **v0.5.0 issues** | 安装/文档漂移/退出码/覆盖契约等 20+ KI | 多数已在 0.5.1 修掉；剩洞与新洞要排期 |
| **v0.5.1 regression** | 一键安装绿、S01–S16 全过、cargo 1397 绿；无功能回归 | **发布质量过关**；未修 KI-19/20；新 KI-21..24 |
| **feature expansion** | 在 wedge 下该做什么：断言短尾、delay_ms、var-state、数据驱动、Action | 产品路线图候选，**不是立刻全做** |
| **agent integration spec** | 把 rupost 做成 Agent 安全可调用工具的厚规格；实测 N1–N12 | 需求池很大；许多项与 wedge/红队冲突，**不可原样立项** |
| **cross-domain analysis** | 借 Terraform/OPA/Landlock 等设计 plan/apply、策略文件、JSONL、MCP10 | 「方向有洞见，体量与层次错了」 |
| **redteam review** | 否决厚平台；推荐 **方案 C**：先做 **R0 薄 CLI 契约**（2–3 周），MCP 按信号再做 | **Agent 方向的裁决输入** |

---

## 2. 现状总账（以 v0.5.1 = `747f467` 为准）

### 2.1 KI 账本

| 状态 | 条目 |
| :--- | :--- |
| ✅ 已修 | KI-1/1b、2、3、4、5、6、7、8、9、10、11、12、13、16、17、18（及 KI-1c 主体） |
| 🟡 文档/部分 | KI-14（仅 quickstart 说明，行为仍明文落盘 CLI `--var`）、KI-15（文档删 `matches`，功能仍无）、KI-1c 残余 → **KI-21** |
| ❌ 未修 | **KI-19** mock `delay_ms`、**KI-20** `--explain` None/None |
| 🆕 0.5.1 新发现 | **KI-21** `# @name:Fourth` 静默无名；**KI-22** 空名报错行号 0；**KI-23** `default_env` 警告写成 `--env`；**KI-24** 单测吃外部 `RUPOST_HISTORY_DIR` |

回归报告建议优先级：**KI-21 > KI-19 > KI-20 > KI-14（行为）**。

### 2.2 Agent 实测缺陷 N1–N12（integration-spec §13）

| 编号 | 严重度 | 现象 | 与 wedge 关系 |
| :---: | :---: | :--- | :--- |
| **N1** | 高 | `--mode parallel --concurrency 0` **永久挂起** | **正确性缺陷，必修** |
| **N2** | 高 | 断言语法错仍先发请求；`ast` 不报断言语法 | 强化 W1/W2 可信度；进 R0/`validate` |
| **N3** | 高 | junit/html/终端/history 明文泄密 | W2 保真；与 lifecycle M0-Pre 脱敏加固同族 |
| **N4** | 中 | 键名脱敏对「回显型」Bearer 无效 | 同 M0-Pre / F7 族 |
| **N5** | 中 | 无出站白名单 / fs 沙箱 | shell 路径上红队认为宿主沙箱才是边界；**MCP 模式才强制 allow-host** |
| **N6** | 中 | 响应体无上限，巨响应撑内存 | R0 超时/上限 |
| **N7** | 中 | `import curl` 垃圾输入 rc=0；`ai triage --format yaml` rc=0 | 正确性/退出码一致性 |
| **N8** | 中 | exit 1 混「测挂」与「工具挂」 | **保持 0/1/2**；细节进 JSON `error.code`（红队否决半 sysexits） |
| **N9–N12** | 低 | 管道码不一致、SIGTERM 无部分输出、diagnose 时间单位、Web 纯文本错误 | 择机；Web 属 C3 |

### 2.3 功能拓展（F）与红队（R0）的收敛结论

| 来源主张 | 裁决（本计划） |
| :--- | :--- |
| 厚 Agent 平台（plan/apply、策略文件、Landlock、JSONL 主契约、MCP×10、elicitation） | **不做**（红队方案 C） |
| R0 薄契约：紧凑 JSON、稳定错误码、validate 先于发送、超时/上限、脱敏出口一致 | **纳入中期批次**，强化 W2 机器面 |
| F6 delay_ms / F1 matches / F2 not exists / F7① var-state / KI-20/21 | **纳入近端补丁批** |
| F4 数据驱动 / F8 Action / F3 Schema / F9 contract_drift | **0.6.x 候选**，有信号再排 |
| F12 OpenAPI 插件 / F13 VS Code / gRPC/k6/MITM | **C4 或不做** |
| lifecycle M0（日志源 + replay 取证） | **并入 07 统一串行流水线**（F0→Phase0→M0-Pre→F1→M0）；禁止与补丁批 worktree 并行抢同一文件面 |

---

## 3. 修复计划（分批 · 可执行）

原则：

1. **先正确性与文档自洽**（用户信任），再加能力。
2. **每批可独立发版**；jj 原子提交；测试先行。
3. **不打开面扩张**；Agent 只做红队认可的 R0 薄层。
4. **与 lifecycle 合并为一条串行流水线**（见 07 §4）：F0(=Wave A) → Phase 0 → M0-Pre(=Wave B+C1-0) → F1(=Wave C) → M0(=Wave E)。禁止 worktree 并行改同一批文件。

### Wave A — v0.5.2 补丁批（= 07 **F0 / C-F0-***）

目标：关掉回归报告里「最值得再修」的洞 + 一个会挂死的高危 N1。

| ID | 项 | 出处 | 模块锚点 | 验收 |
| :---: | :--- | :--- | :--- | :--- |
| A1 | mock `delay_ms` | KI-19 / F6 | `src/mock/variant.rs` + 服务循环 | 配置 2000ms → 实测 ≈2s；未知字段告警或 deny |
| A2 | `# @name:Fourth` 解析 | KI-21 | `src/parser/metadata.rs` | JSON `name=="Fourth"`；e2e xfail 变绿 |
| A3 | 空 `@name` 真实行号 | KI-22 | 同上 | 报错含真实 line |
| A4 | `default_env` 警告文案 | KI-23 | CLI/variable 警告路径 | 文案含 `default_env` 来源，不写假 `--env` |
| A5 | `--explain` 路径缺失文案 | KI-20 / F15 | AI/explain 分支 | 不再出现「期望 None，实际 None」 |
| A6 | `--concurrency 0` 拒收 | N1 | `parallel.rs` / clap 校验 | exit 2，不挂起；上限钳制（提案上限如 256） |
| A7 | 单测隔离 `RUPOST_HISTORY_DIR` | KI-24 | 相关 `#[cfg(test)]` | 设了外部 env 仍绿 |
| A8 | `import curl` / `ai triage` 非法输入非 0 | N7（窄修） | importer / ai triage | 垃圾 curl → exit 2；非法 `--format` → exit 2 |

**DoD**：

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# 复现 KI-19/21/20/N1 探针全绿
```

**不纳入 Wave A**：matches、var-state 行为变更、lifecycle、MCP、JSON 信封大改。

---

### Wave B — 信任与脱敏卫生（= 07 **M0-Pre C1-0a/b**）

目标：W2「失败可移交」不被旁路明文打脸。步骤与验收以 **07 §7** 为准（B1–B4 已写入 C1-0a/b 清单）。

---

### Wave C — 断言短尾（= 07 **F1 / C-F1-***）

| ID | 项 | 出处 |
| :---: | :--- | :--- |
| C1 | `matches` 正则 | KI-15 / F1 |
| C2 | `not exists` / `!exists` | F2 |
| C3 | 文档示例进 CI（防再漂） | feature expansion / backlog I |

**验收**：见 07 §8。非法正则 exit 2；ReDoS 护栏；文档正式语法。

---

### Wave D — Agent R0 薄契约（= 07 §10，**有信号再开，不阻塞 M0 DoD**）

严格按红队方案 C，**禁止**带回 plan/apply、策略引擎、Landlock、半 sysexits、MCP×10。

| ID | 项 | 说明 |
| :---: | :--- | :--- |
| D1 | `test`/`validate`/`diagnose`/`replay` 统一 `--json` 或紧凑信封 | 摘要**首行**；大报告走 `--report-file`；含 `schema_version`/`exit_code`/`error.code` |
| D2 | 校验先于发送 | 修 N2；复用/扩展 `ast` 或新 `validate` |
| D3 | 整次 `--deadline` + 响应体上限 | 修 N6 类；默认开、可配 |
| D4 | 稳定错误码进 JSON（保持进程 exit 0/1/2） | 修 N8 的「可区分」而不改 CI 粗语义 |
| D5 | stderr 非 TTY 去 ANSI / 无子命令用法归 exit 2 | N10/N8 边角 |

**改判条件**（抄红队）：R0 工期翻倍 → 收缩范围；无外部 Agent 信号 → 不做 R1 MCP。

---

### Wave E — lifecycle M0（= 07 **Phase 0 + M0 C1-1…C1-4**）

已与 F0/F1/M0-Pre **串在同一手册**；不再「独立轨道并行」。

---

### Wave F — 0.6.x 候选（信号驱动，本计划不排死工期）

F4 `--data-file`、F8 官方 Action、F9 `contract_drift`+HTML、F3 Schema、F5 `@skip-if`、F10 env-matrix。  
准入问题：**让 W1/W2 强多少？** 答不出则搁置。

---

## 4. 推荐执行顺序（唯一）

以 **07 §4** 为准：

```text
F0 (Wave A) → Phase 0 → M0-Pre (Wave B) → F1 (Wave C) → M0 (Wave E)
    → （可选）Agent R0 (Wave D) → Wave F 按信号
```

**明确砍掉（写入防蔓延）**：

- plan/apply + TTL、通用策略文件、Landlock、kill 文件、journal、半 sysexits
- `--profile agent` 作为安全开关
- 内核 gRPC/GraphQL、k6、MITM、平台厂商日志 SDK
- 把 AG-SPEC 全文当实施清单

---

## 5. 编号映射（外部 → 本仓库）

| 外部 | 本仓库处置 |
| :--- | :--- |
| KI-19..24 | Wave A（24 为测试隔离） |
| KI-14 行为 | Wave B1 |
| KI-15 | Wave C1 |
| N1, N7 | Wave A |
| N2, N6, N8, N9–N11 | Wave D |
| N3, N4 | Wave B / M0-Pre |
| N5 | 仅 MCP R1；shell 不建第二沙箱 |
| N12 | C3 维持，另议 |
| F1–F8 近端 | Wave A/B/C + 0.6 候选 |
| AG-SPEC P0 厚表 | 被红队裁成 Wave D |
| 方案 B 全量 | 否决 |
| lifecycle 01–07 | Wave E |

---

## 6. 已并入 07 的默认裁决

1. **立即按 07 从 F0（Wave A）开干**，目标可发 v0.5.2。
2. **与 lifecycle 强制串行**（已写入 07 §4），不做 worktree 并行抢同一文件面。
3. **Agent R0（Wave D）默认后置**，不阻塞 M0 DoD；有真实消费信号再开 07 §10。

编码入口：[`07-m0-flash-execution-handbook.md`](./2026-12-03-lifecycle-repro-logs-preflight/07-m0-flash-execution-handbook.md)。
