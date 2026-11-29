# PRD：契约门禁闭环批次（strict 旗标 + 基线 id 稳定性 + web 断言明细）

> **状态**：**Done（2026-11-30 随 v0.5.0 发布交付）**——R1/R2/R3 已实施（strict 矩阵 + 双变异实证守护、web 断言明细集成断言），R4 文档随 CHANGELOG 0.5.0 收口；P2 延后项（JSON contract_drift 字段）留档待信号
> **日期**：2026-11-29
> **承接**：[User Story 走查记录](2026-11-29-user-story-api-walkthrough.md) F1/F2/F3 · ~~[2026-11-29-contract-strict-prd.md](2026-11-29-contract-strict-prd.md)~~（**Superseded——本 PRD 全量吸收其 R1-R4 与决策点，见文末勘误**）
> **事实源分工**：本文件承载需求与规格，不记进度——完成后在 progress_summary 登记批次行
> **楔子准入**：W1 量化贡献 = 漂移从"可见"到"可阻断 + id 稳定可评审"，W1 门禁语义闭环；C1 档（report/cli）+ F3 按走查 F3 裁决（web 批量排障可用性缺陷路径小改）

---

## 一、背景与痛点（实证）

1. **漂移不可阻断**：[suite_presenter.rs:145](../../src/cli/suite_presenter.rs) 注释锚——漂移仅 stderr 四态，退出码由断言决定；纯结构漂移绿灯穿 CI。
2. **基线 id 不稳定**：[contract.rs:59-65](../../src/report/contract.rs) `entry_id` 优先行号（`路径#L行号`），`@name` 不参与——文档上方加行 → 全量 id 漂移（removed+new 噪音）；strict 上线会放大为红灯噪音，**故 F1 是 strict 的硬前置**。
3. **web 批量排障缺断言明细**：[web/types.rs:142-153](../../src/web/types.rs) `SuiteItemResult` 无 assertions——断言失败通常 error=None，web 上看批量红无法定位失败断言，须跳 `GET /history/{id}`。

**§13.1 威胁模型三问**（承 strict PRD，输入面不变）：新增输入为 CLI 布尔旗标（trusted，仅格式校验）；无新 IPC/端口/落盘路径/协议；不离开进程边界 → 不触发强制安全设计段。

---

## 二、需求清单

| # | 需求 | 优先级 | 验收标准 |
| :--- | :--- | :--- | :--- |
| R1 | **entry_id 优先 `@name`**（`路径@name`；无 name 退化 `路径#L行号`；再退化 `路径#序号`）。已知边界：同名同断言文本折叠为同一契约键（可接受退化，报告于文档注释） | P0 | 表驱动守护（name 优先/退化行号/退化序号三臂）；行为变更进 CHANGELOG Changed（旧基线一次性重生成） |
| R2 | **`--contract-strict`**：clap `requires = "contract_baseline"`；判定 `summary 非空 && (removed>0 \|\| newly_broken>0)` → 判失败；**红时跳过基线写回**；退出码复用 1（present 返回 strict 拦截标志 → dispatch 与 `outcome.has_failure` 合流 exit 1）；不跳过报告/复现包块（承 P2 修正先例） | P0 | strict 矩阵：removed→1 / newly_broken→1 / 仅 new+fixed→0 且基线已写回 / 空 summary 不误伤 / 红后基线字节不变 / presenter 直调返回 true；变异实证摘门禁必红 |
| R3 | **`SuiteItemResult.assertions: Vec<ReportAssertionItem>`**（serde default + skip_serializing_if 空，复用脱敏 DTO） | P1 | 组装接线 + 集成断言；web API 内部接口裁决已落（README/CHANGELOG 11-28 批） |
| R4 | 文档同步：README §三 W1 段（"漂移即门禁"口径 + strict 用法）、testing_guide §2.1/§2.3、CHANGELOG [Unreleased] | P1 | grep 三处核对 |

**P2 延后项（不进本批）**：JSON 报告 `contract_drift` 字段（走查 F2b 建议）——JSON 顶层为数组形态且 `report_schema_test` 锁精确键集合，需独立小批做形态核与 schema 演进；strict exit 1 + stderr 已给 CI 程序化信号。

## 三、非目标

不扩第四退出码；drift→incident 不做（无失败请求语义未决）；Mode B（new 计入门禁）不做；TUI/Web 漂移入口不做（D 节 scope-out）；HTML 报告不加 drift（本批只动 CLI 链路）。

## 四、执行计划（原子提交切分）

1. **C1 R1**：`entry_id` 改造 + contract.rs 表驱动测试 → `cargo test --lib report::contract`
2. **C2 R2**：旗标（test.rs/dispatch ×2/app.rs）+ presenter 门禁与写回控制 + 返回值合流 → `cargo test --test contract_drift_test`（strict 矩阵 + 变异实证）
3. **C3 R3**：SuiteItemResult + run_suite 组装 + 集成断言 → `cargo test --test web_api_integration_test`（或既有 suite 覆盖面）
4. **C4 R4 + 台账**：README/testing_guide/CHANGELOG；旧 strict PRD 标 Superseded、plans/README §1 指针、walkthrough §6 引用更新、progress 行
5. **收尾门禁**：fmt / clippy / `cargo test --workspace`（记录总数）/ `make reconcile`

---

## 附：旧 contract-strict PRD 并入勘误

[2026-11-29-contract-strict-prd.md](2026-11-29-contract-strict-prd.md) 的 R1-R4（旗标/判定/红不写回/stderr 指引）、§13.1 三问、四个决策点（new 不计门禁 / 红不写回 / exit 复用 1 / F1 前置）**全量吸收进本 PRD R1-R4**；其 US1-US4 与成功指标继续有效。原文件状态改为 Superseded，保留作决策记录。
