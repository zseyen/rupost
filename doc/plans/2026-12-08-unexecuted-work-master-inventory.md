# RuPost 未执行工作全景盘点与分类管理文档（2026-12-08）

> **状态**：`Active`（全仓库实证走查同步，作为当前唯一未执行工作总索引）
> **基线日期**：`2026-12-08`
> **代码与版本实证基线**：`main` @ `1b6f1e92`（tag **`v0.6.1`**）+ 当前工作链已提交 `4989be54`（ADR/清理 29 份文档）、`4902abe5`（PR #25）、`89a294d3`（#28）、`4b30d0c9`（#27/#16）、`afa76a59`（#34 UX ③④）、`0cc4416d`（收敛 `doc/adr/`）及当前工作区 `@` 未提交代码改动（`diagnose_render.rs`、`html_style.rs`、`P1-3`/`P1-4`）
> **事实源分工**：本文件为截至 `2026-12-08` 的**未执行事项分类管理总纲**；已完成历史记录仍归 [`progress_summary.md`](./progress_summary.md)，长期需求池归 [`future_backlog.md`](./future_backlog.md)，战略重心与四档边界归 [`2026-11-25-wedge-first-refocus.md`](./2026-11-25-wedge-first-refocus.md)。
> **显式边界**：**现有分支与书签本次暂不处理**（仅在 §五 登记状态备查，不纳入当前执行队列）。

---

## 零、基线实证与“假未执行”纠偏

通过 `jj` 提交历史与 `src/` 源码交叉核对，以下在旧文档中仍标注为“待走查 / 待合入 / 待拆解”的事项**已在当前 `main` 真实落地**，不再列入未执行队列：

| 事项 | 旧文档滞后表述 | 最新 `main` 源码 / `jj` 实证 |
| :--- | :--- | :--- |
| **Wave 1 (G26) + Wave 2 (C2-CS-1…4) + `v0.6.1`** | `unified-roadmap` 标“正在发版” | 已打 `v0.6.1` tag（`1b6f1e92`）；`!contains`、`init smoke`、多值 Header、单包合并、84→24 测试归组均已在 `main` |
| **Wave 3 / M1（`preflight` + `@seed` + PR #24 Bot S1/B1–B5）** | `checkpoint.md` / `04-mvp-execution-plan.md` 标“待走查 / 待合入 `main`” | `src/preflight/mod.rs`（含 `mask_preflight_detail`）、`src/runner/engine/{batch,parallel}.rs`（含 `with_initial_cookie`）、`src/cli/commands/test.rs`（全部 M1 旗标）均已在 `main` |
| **C1 架构拆解（`cli/dispatch.rs`）** | `future_backlog.md` 旧条目 | 已拆为 `src/cli/dispatch/{mod,test_cmd,replay_cmd,ai_cmd,web_cmd,inline_mode}.rs` 6 文件 |
| **外部走查 Bug N4-partial / N6 / N8 / N11** | `2026-12-05-external-test-audit-bugfix-plan.md` 标“待复测 / 转 backlog” | 均已在 `v0.6.1` 修复并有守护测试 |
| **源码内嵌桩代码检查** | — | 全库 `src/` 扫描 `TODO` / `FIXME` / `unimplemented!` / `todo!` 为 **0 命中** |

### 0.2 GitHub 开放 PR 与 Issue 全量映射（2026-12-08 同步，共 1 PR + 9 Issues）

> 来源：`zseyen/rupost` 开放 PR（`#25`）与开放 Issues（`#26`–`#34`），基于 `v0.6.1`（`1b6f1e9`）正式版全量走查（e2e 276/0、cargo 1583/0、用户旅程 50/1）。全部条目均已去重并归入下方对应分类：

| GitHub 编号 | 主题 | 归口分类 | 本清单编号 / 状态 |
| :---: | :--- | :---: | :--- |
| [PR #25](https://github.com/zseyen/rupost/pull/25) | JSON 响应体非敏感键下厂商 token（`sk_live_*`）泄漏至失败报告片段（红灯单测） | **CAT-3** | `B-PR25`（✅ 已修复于 `4902abe5`，待推送关单） |
| [#26](https://github.com/zseyen/rupost/issues/26) | `replay` 用 incident 包「验证修复」仍按快照响应比对，修好后反而 Status mismatch | **CAT-2** | `F-GH26`（✅ 已裁决选 A，详见 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](./2026-12-08-issue-26-29-30-32-dev-spec.md)） |
| [#27](https://github.com/zseyen/rupost/issues/27) | `diagnose` 不认 `SSL_CERT_FILE`，与 `t`/`GET` 自签 CA 信任路径不一致 | **CAT-3** | `B-GH27`（✅ 已修复于 `4b30d0c9`，待推送关单） |
| [#28](https://github.com/zseyen/rupost/issues/28) | N2 漏网：`@assert status === 200` 未在载入期拒绝，请求已发出后才 Type mismatch | **CAT-3** | `B-GH28`（✅ 已修复于 `89a294d3`，exit 2 / 0 外发） |
| [#29](https://github.com/zseyen/rupost/issues/29) | `contains` / `!contains` 不支持 JSON 数组（Type mismatch），NEG-1 继承限制 | **CAT-2** | `F-GH29`（✅ 已裁决选 A，详见 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](./2026-12-08-issue-26-29-30-32-dev-spec.md)） |
| [#30](https://github.com/zseyen/rupost/issues/30) | `--save-snapshot` 默认不脱敏（仅 `--incident-out` / `--mask-secrets` 干净） | **CAT-3** | `B-GH30`（✅ 已裁决：统一可配置机制，详见 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](./2026-12-08-issue-26-29-30-32-dev-spec.md)） |
| [#31](https://github.com/zseyen/rupost/issues/31) | N10：SIGTERM 退出约 143、无半截工件，缺可识别「被中断」提示 | **CAT-3** | `B-N10`（已登记，关联 `#31`） |
| [#32](https://github.com/zseyen/rupost/issues/32) | M2 里程碑：走查 W13/W14 仍缺 `repro.http`（0/2 红，预期未交付） | **CAT-2** | Stage B Wave 4 / M2（✅ Q15-A/Q16-A 已冻结，待开发） |
| [#33](https://github.com/zseyen/rupost/issues/33) | `CHANGELOG.md` 中 M1 仍在 `[Unreleased]`，实际已含于 `v0.6.1` | **CAT-1** | `D-6`（✅ 已将 M1 并入 `[0.6.1]` 节） |
| [#34](https://github.com/zseyen/rupost/issues/34) | `v0.6.1` 走查待办汇总（A 迁移说明 / B 7 项 UX 摩擦 / C 已知保留 / D 4 项测试覆盖债） | **CAT-1 / CAT-3** | `D-15`（✅）、`B-UX-GH34`（③④ ✅ 于 `afa76a59`，余 ①②⑤）、`B-Verify-061` |

---

## 一、分类管理模型与优先级说明

为防止“文档清理、主线开发、技术债、远期设想、分支管理”混杂导致范围蔓延，所有未执行项按 **6 个管理大类（CAT-1 ~ CAT-6）** 归口管理，并统一标注**档位（对齐 wedge-first C1–C4）**、**触发条件**与**代码/文档落点**：

| 分类代号 | 分类名称 | 管理原则 | 当前姿态 |
| :---: | :--- | :--- | :--- |
| **CAT-1** | **文档清理与台账对齐** | 消除文档-代码状态漂移；执行完的临时方案按治理制度「先萃取入 digest，再归档删除」 | **立即执行（低风险、高收益）** |
| **CAT-2** | **主线核心功能开发** | 直接强化 W1（活文档验收）与 W2（失败可移交）的核心闭环，按 `M0尾项 → M2 → P1` 串行推进 | **主线排期（下一阶段主力）** |
| **CAT-3** | **缺陷修复与质量/安全补强** | 已知稳定性 flake、安全边界残留、发版后实证；不扩面，只提保真度 | **随主线窗口穿插收口** |
| **CAT-4** | **架构消债与季度治理巡检** | 严守「不单独停线大重构」原则：绑定同模块功能迭代顺路消债；季度巡检必答安全裁决 | **触发门控 / 错峰绑定** |
| **CAT-5** | **远期池、社区承接与显式不做** | 信号驱动池未达触发条件绝不开工；C4 项核心零投入；Scope Out 防摇摆 | **冻结登记（等信号）** |
| **CAT-6** | **现有分支与书签管理** | **用户明确指令：现有分支暂时不处理**；仅留现状快照，待后续另行排期 | **暂停 / 暂不处理** |

---

## 二、CAT-1：文档清理与台账对齐（✅ D-1 ~ D-13 已于 2026-12-08 执行完毕）

> 目标：让仓库内每一份活跃文档与 `main`（`v0.6.1` + M1 已合入）100% 对齐，避免后续开发或 AI 接手时被过时状态误导。

### 2.1 状态栏与基线同步（✅ 全部完成）

| # | 目标文件 | 当前漂移问题 | 执行结果（2026-12-08） |
| :---: | :--- | :--- | :--- |
| **D-1** | `checkpoint.md` | 仍描述 `rupost-m1` 为并行工作区待走查合入、测试基线停在旧口径 | ✅ 已刷新 §1 基线为 `v0.6.1` + M1 合流，下一步入口指向本清单 |
| **D-2** | `doc/plans/2026-12-05-unified-roadmap-coldstart-m1-m2.md` | 头部仍标“正在执行 Phase A `v0.6.1` 发版、随后修 `rupost-m1`” | ✅ 已标 Wave 0/1/1.5/2/3 `Done`，当前游标推进至 **Wave 4 (M2)** |
| **D-3** | `doc/plans/2026-12-03-lifecycle-repro-logs-preflight/README.md` 与 `04-mvp-execution-plan.md` | 仍写“待推进 C2-3 / 待远端推送 + PR 合并” | ✅ 已统一标记 Stage 3 (M1) `Done`，当前阶段切为 **Stage 4 (M2)** |
| **D-4** | `doc/plans/2026-12-03-lifecycle-repro-logs-preflight/08-m1-bot-findings-flash-handbook.md` | 头部标 `Implemented`，§10 DoD 勾选框全空 | ✅ 已标记 `Archived / Done` 并勾销 §10 DoD |
| **D-5** | `doc/plans/README.md` 与 `doc/README.md` | 仍将旧计划标为活跃且未收录本清单与 `unified-roadmap` | ✅ 已更新 §1 索引、目录树与第四批文档治理记录 |
| **D-6** | `CHANGELOG.md` | `[Unreleased]` 承载 M1（实已含于 `v0.6.1`，[#33](https://github.com/zseyen/rupost/issues/33)）且缺 PR #24 摘要 | ✅ 已将 M1 并入 `## [0.6.1]` 节并补齐 PR #24（S1/B1–B5）修复摘要 |

### 2.2 已完成一次性执行文档归档清理（✅ 已完成萃取与归档标记）

遵循既定制度（`doc/README.md` 执行文档生命周期：**先萃取结论入 `doc/architecture/executed_plans_digest.md` §11**，各原文件已加挂 `Archived` 横幅；物理删除可由人工按需执行）：

| # | 待清理文档 | 状态判定 | 执行结果（2026-12-08） |
| :---: | :--- | :--- | :--- |
| **D-7** | `doc/plans/2026-11-30-release-followup.md` | `v0.5.0` 历史发布遗留（已由 `v0.6.1` 替代） | ✅ 结论已入 `digest §11`、加挂 `Archived`（可安全 `rm`） |
| **D-8** | `doc/plans/2026-12-05-external-test-audit-bugfix-plan.md` | AF-1…AF-6 全部 `Executed` | ✅ 结论已入 `digest §11`、加挂 `Archived`（可安全 `rm`） |
| **D-9** | `doc/plans/2026-12-07-m1-implementation-log-and-pending.md` | M1 实施纪要 + G26 讲解（均已落地） | ✅ 结论已入 `digest §11`、加挂 `Archived`（可安全 `rm`） |
| **D-10** | `doc/plans/2026-12-03-lifecycle-repro-logs-preflight/07-m0-flash-execution-handbook.md` 与 `08-m1-bot-findings-flash-handbook.md` | M0 与 M1 Bot 修复均已全部落地 | ✅ 结论已入 `digest §11`、均加挂 `Archived`；**`07` 因 `src/logs/{mod,collect}.rs` 源码注释引用保留路径锚点**，`08` 可安全 `rm` |
| **D-11** | `doc/plans/2026-12-03-external-audit-synthesis-and-fix-plan.md` | Wave A/B/C/E 已完成，Wave D/F 已并入本清单 | ✅ 结论已入 `digest §11`、加挂 `Archived`（可安全 `rm`） |

### 2.3 用户文档澄清与防腐补齐

| # | 内容 | 涉及文档 | 执行结果（2026-12-08） |
| :---: | :--- | :--- | :--- |
| **D-12** | **日志级别降噪指引**：写明 debug 构建默认输出 DEBUG、降噪使用 `RUST_LOG=warn`（切勿 `RUST_LOG=off`），并澄清 `RUPOST_LOG` 不生效 | `doc/guides/debug_guide.md`、`doc/guides/quickstart.md` | ✅ 已补充 |
| **D-13** | **`--mode parallel` 粒度澄清**：明示当前并行粒度为**文件级**而非单文件内请求级 | `doc/guides/batch_testing.md` | ✅ 已补充 |
| **D-14** | **文档示例契约化进 CI**（防 KI-1~KI-18 漂移复发）与 `install.sh` 远端 URL 组装双路径发布自证 | `ci.yml` / `release.yml` / `README.md` | ⏳ 属 CI/工作流工程项，待工程窗口落地 |
| **D-15** | **`v0.6.1` 迁移与已知边界文档补齐**（[#34](https://github.com/zseyen/rupost/issues/34) A/B/C 节）：集中写明 N8(`exit 1→2`)/G26(多值头合并)/N6(1MiB 截断) 迁移指南；强调 `--only @Name` 配合 `--var-state`/`--with-deps`、插件 TOFU 非交互预信任方法；核对 `rupost validate` 无失效引用，补齐 H1 祖先 `rupost.toml` 发现说明 | `doc/guides/debug_guide.md` §12 | ✅ 已补齐（2026-12-08） |
| **D-16** | **ADR 知识沉淀与无用/冗余文档清理收口**：新建统一 [`doc/adr/README.md`](../adr/README.md)（ADR-001 ~ ADR-014），萃取竞品分析（9 份）与过时草案核心裁决，清理 29 份历史文档并收敛 `doc/adr/` 仅保留方案与设计决定 | `doc/adr/README.md`、`doc/README.md`、`doc/architecture/2026-12-08-doc-cleanup-and-adr-migration-record.md` | ✅ 已完成（`4989be54`、`0cc4416d`） |

---

## 三、CAT-2：所有未执行功能开发（按阶段与优先级）

### 3.1 阶段 A：M0 细粒度 CLI 契约尾项（源码核对新发现，决策先行）

> 核对 `01-prd-and-user-stories.md`（R1 / R5a / R13）与 `src/cli/commands/{test,replay,logs}.rs` 发现以下 3 个 PRD 声明的旗标在源码中 **0 命中**。开工 M2 前需一次性拍板：**补齐实现** 或 **从 PRD 显式裁剪**。

| 编号 | 功能点 | PRD 锚点 | 源码现状 | 预估工作量 |
| :---: | :--- | :--- | :--- | :---: |
| **F-M0-1** | `--no-trace-inject` 开关（强制关闭按需 `X-Request-Id` 注入） | `01-prd` R1 / R5a | `src/` 0 命中 | ~0.2 天 |
| **F-M0-2** | `--log-wait-ms <MS>` CLI 覆盖（覆盖 `[logs]` 配置 `wait_ms`） | `01-prd` R5a | `TestArgs`/`ReplayArgs` 无该字段 | ~0.2 天 |
| **F-M0-3** | `rupost logs query --grep <PAT>` 过滤参数 | `01-prd` R13 | `src/cli/commands/logs.rs` `LogsQueryArgs` 无该字段 | ~0.3 天 |

---

### 3.1.5 GitHub v0.6.1 走查新增能力开发项（[#26](https://github.com/zseyen/rupost/issues/26) / [#29](https://github.com/zseyen/rupost/issues/29)，方案已冻结）

> 详细开发契约与验收用例见 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](./2026-12-08-issue-26-29-30-32-dev-spec.md)。

| 编号 | 来源 | 已冻结方案与实现要点 | 关联模块 |
| :---: | :---: | :--- | :--- |
| **F-GH26** | [#26](https://github.com/zseyen/rupost/issues/26) | **选 A（保持 `replay` 为快照基线 Diff 工具）**：输出显式标注 `baseline (snapshot)` vs `target`，`--help` / 文档 / `ai triage` 明确「验证修复」走 M2 `rupost t ./inc/repro.http` | `src/runner/engine/replayer.rs`、`src/cli/commands/replay.rs` |
| **F-GH29** | [#29](https://github.com/zseyen/rupost/issues/29) | **选 A（JSON 数组精确元素成员判断）**：`contains` / `!contains` 支持 JSON 数组精确元素成员匹配（严格标量类型等值，不做子串模糊匹配；`!contains` 保持缺字段通过语义），同步覆盖 HTTP 与 WebSocket | `src/assertion/evaluator.rs`、`src/ws/matcher.rs` |

---

### 3.2 阶段 B：Wave 4 / M2 — 调试复现包闭环 + Cookie/CSRF 联动 → `v0.7.0`（核心最高优，0% 开工，关联 [#32](https://github.com/zseyen/rupost/issues/32)）

> **定位**：W2 核心支柱闭环，解决跨环境 H 类状态机复现与隔天 Cookie/CSRF 失效问题（[#32](https://github.com/zseyen/rupost/issues/32) 走查 W13/W14 缺 `repro.http` 0/2 红）。
> **源码实证**：`src/` 中 `IncidentExtras`、`XSRF-TOKEN` 均 0 命中，`repro.http` 仅存于 `src/history/incident.rs:352` 的测试字面量。
> **前置决策已全部冻结**（见 [`05-risks-open-questions-and-gaps.md`](./2026-12-03-lifecycle-repro-logs-preflight/05-risks-open-questions-and-gaps.md) §6.3 与 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](./2026-12-08-issue-26-29-30-32-dev-spec.md)）：**Q15-A**（`file_seq` 冻结为 1-based）、**Q16-A**（G15 Cookie/CSRF 刷新保留在 M2）。

| 原子批次 | 开发内容 | 涉及模块 / 文件 | 验收标准（DoD） |
| :---: | :--- | :--- | :--- |
| **C4-M2-1**<br>红灯测试 | 编写 M2 集成红灯（H 类三步状态机闭环 + `Set-Cookie`/`XSRF-TOKEN` 隔天刷新）与 Python 异构 SHA-256 / 零明文 / PII 扫描用例 | `tests/e2e_debug_deploy_release_loop_test.rs`（新）、`tests_e2e/` | 红灯完整覆盖 R8 / R9 / G15 与安全红线 |
| **C4-M2-2a**<br>复现包 v2 | `--incident-out` 经 `suite_presenter` 内存原值生成脱敏 `repro.http`（文件前缀闭包 + `@depends-on` 上游非 teardown 请求 + `# Variables:` 头），连同可选 `logs/<file_seq>-<req_seq>-<src>.log` 与 `LogArtifact` 封装为 `IncidentExtras` 传入 `create_incident_bundle`（依赖反转零环）；全量入 `artifact_digests` 并由 `open_incident_bundle` 校验 | `src/cli/suite_presenter.rs`、`src/history/incident.rs`、`src/generator/` | 全绿 0 目录；无 `--log-source` 仍有 `repro.http`；篡改/缺件 exit 2；空目录 `repro.http` 复现成功；`architecture_fitness_test` 0 违规 |
| **C4-M2-2b**<br>Cookie/CSRF 联动 | 强化 `generator/trace.rs`（G15）：上游存在 `Set-Cookie` 时自动剥离下游写死的旧 `Cookie:` 改走 Cookie Jar；自动识别 `XSRF-TOKEN` 并生成 `X-CSRF-Token` 捕获联动 | `src/generator/trace.rs`、`src/generator/http.rs` | 隔天刷新集成测试绿；删除联动逻辑反假守护必红 |
| **C4-M2-3**<br>收口与 `v0.7.0` | 同步文档与 `examples/run_all.sh`；全量门禁 + 云电脑走查 **W01–W23 100% 全绿**；打 tag 发布 `v0.7.0` | `README.md`、`CHANGELOG.md`、`examples/run_all.sh` | 全量门禁 + W01–W23 全绿 |

---

### 3.3 阶段 C：Wave 5 / P1 — 浏览器态对接、录制加速与内核解耦（`v0.7.0` 后，0% 开工）

| 编号 | 功能项 | 说明与技术要点 | 源码落点 / 现状 | 估时 |
| :---: | :--- | :--- | :--- | :---: |
| **P1-1** | `--storage-state <auth.json>`（G12） | 兼容 Playwright `storageState` 导入浏览器 `HttpOnly` Cookie 与 `localStorage`，强制 RFC 6265 域/路径/过期检查与过期告警 | `src/cli/commands/test.rs`、`src/middleware/cookie.rs`（当前 0 命中） | ~1.5 天 |
| **P1-2** | `rupost import har`（G12） | 落地真实 `HarImporter`（强类型 HAR 模型、伪头过滤、全量二次清洗 + Cookie/CSRF 溯源；Chrome 已脱敏 HAR 自动生成 `{{auth_token}}`） | `src/importer/mod.rs`（当前 `ImportFormat::Har` 落入 `RawHttpImporter` 回退）；`src/cli/commands/import.rs` | ~2–3 天 |
| **P1-3** | `rupost logs capture`（R10） | 试跑验真 + 自动泛化 `{request_id}`/`{since_secs}` + `grep` 管道提纯建议 + 脱敏体检落盘 `~/.rupost/logs.toml` | `src/cli/commands/logs.rs`（当前仅 `Query`） | ~1–2 天 |
| **P1-4** | `--session <name>` + `history prune --older-than <Nd>`（R11） | `history.jsonl` 会话划界 + `generate --session` 过滤；增加本地凭据 TTL 清理（区别于现有长连接日志 prune） | `src/history/`、`src/cli/commands/{history,generate}.rs` | ~1 天 |
| **P1-5** | `replay --pre-exec` + `--debug` 默认脱敏 + XML/GraphQL 正则 | 允许 `replay` 前置执行登录 `.http` 注入动态凭据；`--debug` 默认脱敏（提供 `--debug-raw`）；补齐 XML/GraphQL 敏感键正则 | `src/cli/commands/replay.rs`、`src/runner/engine/replayer.rs`、`src/security/redact/` | ~1.5 天 |
| **P1-6** | `--log-window-slack-secs <N>`（Q14 二期） | 将 M0 已落地的 `[logs] time_window_slack_secs` 暴露给 `LogCollectArgs`（优先级 CLI > 用户 > 项目 > 默认 2） | `src/cli/commands/{test,replay,logs}.rs` | ~0.5 天 |
| **W5-AI** | AI 模块编译期可选门控 | `Cargo.toml` 增设 `[features] default = ["ai"]`、`ai = []`，对 `src/lib.rs` 及外部 3 个薄调用点加 `#[cfg(feature = "ai")]`，支持 `--no-default-features` 零 AI 内核编译 | `Cargo.toml`、`src/lib.rs`、`src/cli/dispatch/`、`src/cli/suite_presenter.rs`、`src/tui/integrations.rs` | ~0.5 天 |
| **W5-H4** | H4 部署后持续外部探针评估 | 根据 `v0.6.1` 在真实项目中的冷启动试点反馈，评估是否将持续外部探针 + `config_hash` 契约闭环升级为一等能力 | 视试点信号决策 | 待评估 |

---

### 3.4 阶段 D：Agent R0 薄契约残余项（信号驱动，非阻塞）

> 来源：`2026-12-03-external-audit-synthesis-and-fix-plan.md` Wave D（红队方案 C）。原 D2（N2）、D3 后半（N6）、D5 后半（N8）均已落地，仅剩以下 3 项：

| 编号 | 功能点 | 说明 | 触发条件 |
| :---: | :--- | :--- | :--- |
| **R0-D1/D4** | 统一紧凑 `--json` 首行摘要信封 | `test`/`validate`/`diagnose`/`replay` 输出统一紧凑 JSON 首行（含 `schema_version`/`exit_code`/`error.code`，大报告走 `--report-file`；进程退出码保持 `0/1/2`） | 出现真实 AI Agent 程序化消费信号 |
| **R0-D3** | 全局 `--deadline <DURATION>` | 整次套件/重放运行的硬截止时间上限 | 同上 |
| **R0-D5** | 非 TTY 下 stderr 去 ANSI | 管道/Agent 消费 stderr 时自动剥离颜色控制码 | 同上 |

---

### 3.5 阶段 E：Web 前端维护与小项功能（C3 维持区，按需/用户驱动）

| 编号 | 内容 | 源码现状 | 归属说明 |
| :---: | :--- | :--- | :--- |
| **W-1** | Web 前端 `incident` 复现包开关（`WP-R8`） | 后端 `RunSuiteRequest.incident` 已就绪；`src/web/assets/` 0 命中 | 暂缓，按需补齐复选框 |
| **W-2** | Web 前端 FOUC 三小项 | ① `applyTheme` 自动探测分支跳过 `localStorage.setItem`；② `head` 内联脚本消除浅色首帧闪暗；③ 局部英化文案回译/统一 | `src/web/assets/`，低优维护 |
| **W-3** | Web 保存冲突保护（`mtime`/内容哈希 + 409） | `/api/v1/save` 现为后写覆盖，无冲突检测 | C3 维持区，有真实请求再议 |

---

## 四、CAT-3 & CAT-4：缺陷修复、发版验证、架构消债与安全治理

### 4.1 已知缺陷、UX 摩擦与安全边界残留（CAT-3）

| 编号 | 严重度 | 现象与现状 | 处方 / 触发条件 |
| :---: | :---: | :--- | :--- |
| **B-PR25** | **高（安全）** | [PR #25](https://github.com/zseyen/rupost/pull/25)：`redact_and_truncate_body` 对 JSON 响应体字符串叶子漏跑 `mask_inline_secrets` | ✅ **已修复（2026-12-08）**：JSON 字符串叶子统一复用 `mask_free_text_and_secrets`，单测转绿 |
| **B-GH28** | **中高（契约/安全）** | [#28](https://github.com/zseyen/rupost/issues/28)（N2 漏网）：`@assert status === 200` 绕过载入期 N2 校验 | ✅ **已修复（2026-12-08）**：`find_operator_span` 拒收连续 `=` 运算符（`===`/`!==`/`>==`/`<==`），载入期 exit 2、0 外发 |
| **B-GH27** | **中（一致性）** | [#27](https://github.com/zseyen/rupost/issues/27)：`rupost diagnose` 不认 `SSL_CERT_FILE` | ✅ **已修复（2026-12-08）**：`build_tls_root_store` 自动加载 `SSL_CERT_FILE` PEM 证书；顺路拆出 `diagnose_render.rs` 并收敛 `probe_http_ttfb` |
| **B-GH30** | **中（安全）** | [#30](https://github.com/zseyen/rupost/issues/30)：`--save-snapshot` 默认明文落盘与 `[history] mode` 机制不统一 | ✅ **方案已冻结（待开发）**：统一对齐 `[history] mode`（配置决定默认脱敏/明文，CLI 旗标覆盖，`0600` 权限，明文落盘 stderr 告警；`--incident-out` 保持强制脱敏不可关闭），详见 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](./2026-12-08-issue-26-29-30-32-dev-spec.md) |
| **B-SIG9** | 中（稳定性） | `plugin_pipeline_test` / `plugin_driver_test` 在高负载并发下偶发 SIG9 假红（已触发“频率上升”条款，串行 3/3 绿） | 按既定处方修复进程组 SIGKILL 与输出/reap 的时序竞态：**击杀前确认结果未产出**（禁加容忍假守护） |
| **B-N10** | 低（UX） | [#31](https://github.com/zseyen/rupost/issues/31)：`SIGTERM` 中途终止直接 exit 143 无提示（已实证无半截工件，数据完整性安全） | 是否立项可识别的「被中断」提示待裁决 |
| **B-UX-GH34** | 低-中（UX） | [#34](https://github.com/zseyen/rupost/issues/34) B 节走查 UX 摩擦 5 项产品小修：① 未定义变量默认字面量外发风险（`--strict-vars` 非默认）；② `--fail-fast` 按文件停（非按请求停）直觉偏差；~~③ AI `--explain` 无配置时 stderr `WARN` tracing 噪声；④ TUI 非 TTY 启动报原始 `ENXIO`~~；⑤ `init smoke` 首跑默认 `127.0.0.1:8080` + 空满足提示对新手不直观 | **③④ 已于 2026-12-08 修复**；①②⑤ 随后续补丁/M2 窗口择优收口 |
| **B-F22** | 低-中（安全） | `@seed secret` 捕获**值**未进 run 级 `secret_values` 通道（现仅键名进 `sensitive_keys` + N14/内置键兜底） | 触发条件：实测出现“捕获密钥经后续响应回显漏掩码” |
| **B-N4-Bare** | 低（安全） | `collect_sensitive_header_values` 仅产出整串头值（如 `Bearer tok8char`），服务端以无前缀**裸短值**回显时不命中 | 触发条件：真实泄漏反馈或下一轮安全审计升级（需同步翻转决策表契约） |
| **B-AF3c** | 低（安全） | N16 fail-closed 仅拦 header 面；快照 body 内嵌字面 `[REDACTED]` 重放时仍透传 | 触发条件：真实重放误用反馈 |
| **B-Verify-061** | 高（发布闭环） | **`v0.6.1` 发版后测试覆盖债**（关联 [#34](https://github.com/zseyen/rupost/issues/34) D 节）：Docker 镜像 / `cargo binstall` 实测、macOS/Windows/aarch64 官方包实机执行（目前仅校验 file+sha256）、Web 浏览器 UI / TUI 真编辑面板、真实 AI 端点归因质量实测 | 环境具备后逐项补测闭环 |
| **B-LogEnv** | 覆盖盲区 | `http(s)://`（Loki/ES）与 `docker://\|compose://\|k8s://` 仅单测/占位靶场覆盖，缺真实集群集成验证 | 视真实环境可用性补充 |

### 4.2 架构消债清单（CAT-4，绑定功能窗口顺路推进）

#### A. C2 存量超限生产文件拆解（受 `tests/architecture_fitness_test.rs` `LEGACY_LARGE_PROD_FILES` 棘轮守护）
| 文件 | 当前上限（生产行） | 拆分方案 | 建议错峰窗口 |
| :--- | :---: | :--- | :--- |
| `src/report/html.rs` | 780 | 剥离 289 行静态 `embedded_css()` 至 `src/report/html_style.rs` | ✅ **已完成（2026-12-08）**，已从豁免名单移除 |
| `src/runner/engine/replayer.rs` | 818 | 拆为 `replayer/diff.rs` + `replayer/mod.rs` | Wave 4（M2 期间或收口后） |
| `src/plugin/registry.rs` | 904 | 拆为 `registry/manifest.rs` + `registry/discovery.rs` | Wave 5 |
| `src/plugin/driver.rs` | 692 | `DepPattern` 诊断提示独立为 `driver/dep_hint.rs` | Wave 5 |
| `src/runner/protocol/ws_runner.rs` | 670 | `execute_action` 帧动作状态机拆至 `ws_runner/actions.rs` | Wave 5 |
| `src/plugin/pipeline.rs` | 659 | Stdin/Env 载荷组装与脱敏分类独立为 `pipeline/payload.rs` | Wave 5 |

#### B. 嵌入式技术债与兼容清理（`architecture_review_2026-11.md` §10 / §10.1）
- **`#16`（已完成）**：`src/http/diagnose.rs` 拆出 `diagnose_render.rs` 并收敛 HTTPS/HTTP TTFB 探测为 `probe_http_ttfb`（2026-12-08）。
- **`#17`**：`src/variable/config.rs`（`ConfigLoader` 20 个 `pub fn`）缺失/损坏/非法三态骨架统一。
- **`G2 (#6)`**：`__default_scheme` 魔法键（13 处引用）转为显式 `ExecutionContext`/`RunParams` 字段（绑定 M2 改 `Runner::run` 签名窗口）。
- **`N1 (#7)`**：`RupostError::Other(String)`（棘轮基线 `59`）与 `Result<_, String>`（棘轮基线 `42`）按童子军规则渐进收敛并下调棘轮。
- **过时兼容清理**：① `src/logs/types.rs` 中 `alias = "source_type"`（12 处引用）；② `src/cli/commands/ai.rs` 隐藏子命令 `TriageSnapshot`；③ `src/logs/sources/cmd.rs` 环境变量白名单对齐 `apply_plugin_env` 评估。
- **纯条件触发项（无触发不动）**：`#15` 抽取 `mock/session.rs`（同时改 Web+TUI Mock 时）、`#18` `tests/common/mock_plugin.rs` DSL 文档与 fail-loud、4 个同构 lossy 头值收集 helper SSOT 收口。

#### C. 认知成本审计消债（来源：`doc/architecture/2026-12-08-cognitive-load-and-simplification-audit.md`，嵌入功能窗口顺路完成）
- **`P1-3`（✅ 已完成 2026-12-08）**：已清理 `tests/architecture_fitness_test.rs` 中失效的 `crates/` 子仓扫描逻辑，并将棘轮报错文案改写为自包含修法。
- **`P1-4`（部分完成 2026-12-08）**：已将 `src/runner/app.rs` 的 `"F-09 静态依赖违规：..."` 改为 `"@seed 静态依赖校验失败：..."`，其余模块随对应补丁顺路清理。
- **`P2-1`（4 组高混淆模块重命名/归口）**：`diagnostics/warning_sink.rs` → `utils/warnings.rs`、`reporter.rs` → `report/terminal.rs`、`logger.rs` → `tracing_init.rs`、`cli/runner.rs` → `cli/inline_exec.rs`（随触及对应模块的功能窗口顺路重命名）。
- **`P2-2`（拆解 `TestSuiteOptions`）**：剥离纯表现层参数为 `SuitePresentationOptions`，其余收敛为 `ExecutionOptions` / `VariableOptions` / `PluginOptions` / `SeedOptions` 4 个子结构（**绑定 Wave 4 M2 改 `Runner::run` / `BatchRunRequest` 签名窗口**，与 `G2` 同步推进）。
- **`P3-1`（收敛 `src/lib.rs` 与 `src/runner/` 胶水层）**：区分对外稳定领域 API 与内部适配器，合并 `suite_setup.rs` + `executor_factory.rs`（**绑定 Wave 5**）。

### 4.3 季度治理与安全巡检（CAT-4）

| 巡检项 | 具体内容 | 时间节点 / 触发 |
| :--- | :--- | :--- |
| **C2 两项安全裁决必答** | ① `rupost web --readonly` 是否禁用插件调用；② 插件输出（`extra_headers`/`warnings`/`error`）是否统一经脱敏出口 | 下次季度巡检必答（不可继续悬置） |
| **棘轮白名单重审** | 复核 `TO_STR_OK_INVENTORY` 4 处（`web/session.rs`、`runner/on_failure.rs`、`runner/protocol/http_runner.rs`、`tui/handlers/actions/execution.rs`） | 季度巡检 |
| **反悔条款复核** | 核查发布 3 个月内 `examples/showcase/` 外部 issue/贡献者信号，决定是否收缩 wedge 叙事 | **~2027-02-28** |

---

## 五、CAT-5：远期需求池、社区承接与显式不做

### 5.1 远期功能池（信号驱动，未达触发条件不排期）
- **高级控制流**：`@skip-if`、`@loop`。
- **变量与表达式增强**：`$body` 上下文注入与 `URL → Body → Headers` 求值序、`substitute_balanced` 递归嵌套变量 / `\{{` 转义 / 单请求时钟冻结、SOPS-like 变量加密 `ENC[...]`、Faker 宏扩展（`$random_string`/`$random_email`/`$random_phone`/`$md5`）。
- **协议、报告与工具链**：`multipart/form-data`（`@file:`，R12）、HTML/DOM 标签断言、HTTP/3（观察 reqwest 能力）、JSON 报告 `contract_drift` 摘要字段、脱敏二期（R7 Sensitivity 枚举 / R8 `--redact safe|typed|shape` / R9 值形态正则）、`HistoryConfig` 阈值配置化、`rupost ai gen` / AI 蒸馏、`make audit`（`cargo audit` 发版仪式）、`rupost.toml` 祖先遮蔽 UX 提示、外部 `e2e-v060` 70 条对抗用例整包回收评估。
- **低频边缘观察（`future_backlog.md` J 节）**：`file://` 指向目录的 TOCTOU 边缘、walkthrough W17 `deque(maxlen=50)` 与 `parents` 风格清理。

### 5.2 明确社区承接（C4 — 核心零代码投入，走命令插件 / `rupost ast` 桥）
- OpenAPI (JSON) 导入（`openapi2md`）与 `rupost doc export`（.http → OpenAPI 3.1）
- k6 场景草稿导出（`k6gen`）
- `PostmanImporter`（`ImportFormat::Postman` 嗅探位保留作参考）
- VSCode 扩展本体（`C7`）、TS Fetch/Axios SDK 脚手架、Web DAG 拓扑执行、Mock 原生 WebSocket 服务端

### 5.3 显式不做（Scope Out — 防范围蔓延与摇摆）
- GraphQL / gRPC 原生支持、HTTPS MITM 代理抓包（`rupost record --port`）、云厂商原生日志平台 SDK（Loki/SLS/CLS/ES/Datadog SDK）
- 通用 `not(...)` 断言运算符（否定族永久封顶于 `exists` / `contains`）
- 第四业务退出码（严格维持 `0 / 1 / 2`）、manifest 密钥级签名防伪造、`@seed rollback` 补偿 DSL、厚 Agent 平台（plan/apply、策略文件、Landlock、MCP×10）

---

## 六、CAT-6：现有分支与书签现状（📌 本次暂不处理）

> **执行约束**：按明确要求，以下所有分支、书签与游离提交**本次均不做合入、删除或 rebase 操作**，仅登记截至 `2026-12-08` 的 `jj` 现场快照供后续处理时参考：

| 书签 / 分支名 | Commit | 简述 | 现状备注 |
| :--- | :---: | :--- | :--- |
| `main` | `1b6f1e92` | `v0.6.1` 主干基准 | 当前活动主干 |
| `feat/landing-page` | `53dc6206` | 零构建产品官网 Landing Page + 中英双语 + GitHub Pages/SEO 门禁（4 笔提交） | 独立分支，未合入 `main` |
| `m1-preflight-seed` | `ac3f1ad6` | M1 预检与 `@seed` 开发书签（代码已入 `main`） | 暂保留不动 |
| `feat/wave1-2-v0.6.1-prep` | `36933569` | Wave 1–2 / `v0.6.1` 准备书签 | 暂保留不动 |
| `fix/v0.6.1-audit-and-cleanup` | `2e7118a9` | `v0.6.1` 审计清理书签 | 暂保留不动 |
| 历史游离提交链 | `xtqwnzmn`、`mturulkp` 等 | 早期文档/重构游离头 | 暂保留不动 |

---

## 七、推荐执行顺序（跳过分支处理）

1. **已完成（CAT-1 + CAT-3 高优快修批 + CAT-4 P1 认知降噪）**：
   - 文档与 ADR：`D-1 ~ D-13`、`D-15`、`D-16`（含 `#33` CHANGELOG 归位、29 份历史文档清理、`doc/adr/` 收敛为纯设计决策）已全部落地；
   - 缺陷快修：`B-PR25`（`4902abe5`）、`B-GH28`（`89a294d3`）、`B-GH27`/`#16`（`4b30d0c9` + `@`）、`B-UX-GH34` ③④（`afa76a59`）已落地；
   - 认知与架构消债：`P1-1 ~ P1-5` 与 `src/report/html.rs` 拆分（`html_style.rs`）均已落地（部分在当前 `@` 待提交）。
2. **下一批（已冻结的 `#29` / `#30` / `#26` 开发 + Wave 4 / M2 `#32` → `v0.7.0`）**：
   - 按 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](./2026-12-08-issue-26-29-30-32-dev-spec.md) 落地 `F-GH29`（数组精确元素 `contains`/`!contains`）、`B-GH30`（`--save-snapshot` 对齐 `[history] mode`）、`F-GH26`（`replay` 基准标注与分流提示）；
   - 拍板 M0 3 个 CLI 旗标（`F-M0-1~3`），按 TDD 落地 **Wave 4 / M2**（`C4-M2-1` → `C4-M2-2` → `C4-M2-3`，已冻结 Q15-A / Q16-A，闭合 [#32](https://github.com/zseyen/rupost/issues/32) W13/W14），顺路带上 `replayer.rs` 拆解、`P2-2` 与 `G2 (__default_scheme)` 消债 → 发布 **`v0.7.0`**。
3. **后续批（CAT-3 其余收口 + CAT-2 阶段 C）**：修复 `B-SIG9` 并发竞态 + 完成 `B-Verify-061` 多平台实证 → 按信号推进 **Wave 5 / P1**（`--storage-state`、`import har`、`logs capture`、`--session`/`prune`、`replay --pre-exec`、`--log-window-slack-secs`、AI feature 门控）。
4. **持续治理（CAT-4）**：季度巡检答复 C2 两项安全裁决、复核棘轮白名单，并于 `~2027-02-28` 复核反悔条款。
