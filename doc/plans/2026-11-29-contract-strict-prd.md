# PRD：`--contract-strict` 契约漂移门禁旗标（W1 门禁语义闭环）

> 由 PRD 流程手工建档（`doc/templates/prd-template.md` 格式）。

- **状态**：**Superseded（2026-11-29）——全量并入 [2026-11-29-contract-gate-closure-prd.md](2026-11-29-contract-gate-closure-prd.md)（契约门禁闭环批次，Accepted）；本文件保留作决策记录，R1-R4 与四决策点以新 PRD 为准**。原状态：Proposed（待评审）
- **日期**：2026-11-29
- **执行队列**：独立批次（估 0.5–1 天，wedge P0-T3 同量级）
- **关联文档**：[wedge-first 重心方案 §1.1 W1](2026-11-25-wedge-first-refocus.md) · [development_standards §13.1](../dev/development_standards.md) · [debug_guide §7.3 exit-2 鉴别表](../guides/debug_guide.md) · [testing_guide §2](../guides/testing_guide.md) · [User Story 走查记录](2026-11-29-user-story-api-walkthrough.md)（F1/F2 来源）
- **事实源分工**：本文件只承载需求与规格，**不记进度**——进度唯一事实源是
  `doc/plans/progress_summary.md`，完成后在其中登记批次行。

---

## 一、背景与痛点

**痛点（代码实证）**：W1「活文档验收」宣称契约漂移是 CI 门禁，但当前实现**漂移只可见、不阻断**：

1. [suite_presenter.rs:145](../../src/cli/suite_presenter.rs) 注释明确「漂移不改变退出码」——`diff_contracts` 结果仅四态 stderr 告警（removed / newly_broken / fixed / new），进程退出码完全由断言决定；
2. CLI 仅有 `contract_baseline` 旗标（[cli/commands/test.rs:75](../../src/cli/commands/test.rs)），无任何 strict 语义；
3. 后果：**纯结构漂移**（字段被删/类型变更但文档内断言仍通过）绿灯穿过 CI——「改了实现没改文档」恰是 W1 要拦截的核心威胁，门禁语义不闭环；
4. 附带缺陷：漂移告警后**基线仍被写回**（suite_presenter.rs:172「N 条新增契约已写入基线」路径无条件落盘）——红灯信息被下一次绿灯静默吸收，仅空基线侵蚀守卫覆盖 summary 为空的特例。

**楔子准入判据（wedge 方案 §1.2）**：本特性对 W1 的量化贡献 = 把「漂移可见」升级为「漂移阻断」，W1 门禁从叙事变成可执行的 CI 契约。属 C1 核心档（`cli/` + `report/` + 发布叙事均为 C1 模块）。

---

## 二、§13.1 威胁模型三问（PRD 强制段）

| 问 | 答 |
| :--- | :--- |
| 新增输入是什么 | `--contract-strict` 布尔旗标（用户亲手书写的 CLI 参数） |
| 来自哪个信任通道 | CLI = **trusted**（仅格式校验）；基线文件读取沿用既有通道（仓库内容 = untrusted → serde 格式校验，无新增解析面） |
| 是否离开进程边界 | **否**——无新 IPC / 监听端口 / 落盘路径 / 协议；仅改变既有 `diff_contracts` 结果的解释方式与退出码 |

三问均不命中新 IPC 通道 → 不强制附带安全设计段，无新攻击面登记项（§13.7）。

---

## 三、用户故事（Stage 0 合规）

* **US1 · CI 门禁拦截**（核心）
  **Given** 契约基线已提交进仓库；PR 改动了服务端实现（删除字段 / 类型变更），活文档内断言仍通过。
  **When** CI 执行 `rupost t api.http --contract-baseline baseline.json --contract-strict`。
  **Then** 进程 **exit 1**，stderr 指名漂移类别与条数、附可执行处置指引；PR 门禁红灯，阻断合并。

* **US2 · 有意变更可收敛**
  **Given** 开发者有意新增响应字段（前向兼容变更）。
  **When** strict 下复跑，`new` 仅 informational 提示并照常写回基线，exit 0；提交更新后的基线文件，门禁复绿。

* **US3 · 误用防护**
  **Given** 只传 `--contract-strict` 未传 `--contract-baseline`。
  **When** 执行。
  **Then** clap `requires` 关系自身拒绝（exit 2 + usage 指引）——与既有「clap 参数错误已由 clap 自身 exit 2」来源一致（main.rs:19 注释锚），不新增 exit-2 鉴别表条目。

* **US4 · 宕机不误伤**
  **Given** 服务端宕机导致全错运行（本次 summary 无任何已求值契约）。
  **When** strict 复跑。
  **Then** `removed` 不计入门禁（与既有空基线侵蚀守卫 suite_presenter.rs:188-194 语义一致），退出码由测试失败本身决定；基线同样不被侵蚀。

---

## 四、需求清单

| # | 需求 | 优先级 | 验收标准 | 确定性兜底 |
| :--- | :--- | :--- | :--- | :--- |
| R1 | `--contract-strict` 布尔旗标，clap 层 `requires = "contract_baseline"` | P0 | US3：缺 baseline 时 clap exit 2 + usage 指引 | 是 |
| R2 | 门禁判定：`removed（summary 非空时）+ newly_broken > 0 → 运行判失败 → exit 1` | P0 | US1 / US4：strict 矩阵测试 + 变异实证摘除判定必红 | 是 |
| R3 | **红时不写回基线**（防漂移吸收）；绿时（含 only new/fixed）写回照旧 | P0 | US2：green 写回断言；strict 红后基线文件内容与提交版逐字节一致 | 是 |
| R4 | stderr 处置指引：指名漂移条数 + 「修复实现或更新文档后重跑；基线保留未吸收漂移」；输出时序在全部汇总之后（standards §6.2） | P1 | 手工冒烟 + 文本断言 | 是 |
| R5 | 文档同步：README W1 段一句话改「漂移即门禁」口径、testing_guide §2.1/§2.3 补 strict 用法、CHANGELOG [Unreleased] Added 条目 | P1 | grep 核对三处 | — |

**语义边界（评审决策点，已给推荐）**：
1. **`new` 不计入门禁**（推荐）：前向兼容新增通常是有意变更，baseline 写回即记录；若未来要「任何漂移都需显式重生成基线」的 Mode B，另行立项（见非目标）。
2. **strict 红时跳过基线写回**（推荐）：被门禁拦截的漂移必须留在基线里等人工收敛，否则红灯只亮一次。此点改变既有无条件写回行为，属用户可感知变更——CHANGELOG 必须声明。
3. **退出码复用 1**：「扩充第四个退出码」在 future_backlog D 节已显式 scope-out；漂移失败 = 测试失败语义，CI 侧无需区分。
4. **F1 前置（[User Story 走查](2026-11-29-user-story-api-walkthrough.md) §4）**：契约基线 id 当前以行号优先（`contract.rs:59-65`，`路径#L行号`）——文档上方加行即全量 id 漂移（removed+new 噪音），strict 上线会放大为红灯噪音。建议本 PRD 增补 R6：`entry_id` 优先 `@name`（无 name 退化行号），作为 strict 的前置裁决项。

---

## 五、非目标

* 不新增第四个退出码（D 节 scope-out 维持；漂移失败复用 exit 1）。
* 不做 drift → incident 复现包（漂移但断言全过时无「失败请求」语义未决；backlog 登记观察）。
* 不做 JSON 报告 contract 字段扩展（批量报告当前无 contract 节；schema 变更需另批 + schema 测试同步）。
* 不做 Mode B（`new` 也计入门禁）与逐条豁免注解（`@contract-allow`）——YAGNI，出现真实需求再立项。
* 不做 Web 工作台 / TUI 入口（C3 维持区零新特性纪律）。
* 基线 JSON schema 不变（复用 `report/contract.rs` 现有 `ContractSummary` / `ContractDrift`）。

---

## 六、执行计划（原子提交切分）

1. **C1 实现**：`cli/commands/test.rs` + `cli/dispatch.rs` 加旗标（clap `requires`）；`cli/suite_presenter.rs` 门禁判定（复用既有 `contract_err` 管道，沿 P2 修正先例：**不得跳过其后的复现包块与报告落盘**）+ 红时跳过基线写回。
   → 验证：`cargo test --bin rupost` + `cargo test --test contract_drift_test` 既有用例零回归。
2. **C2 守护测试**：`tests/contract_drift_test.rs` 增 strict 矩阵——①removed→exit 1；②newly_broken→exit 1；③仅 new/fixed→exit 0 且基线已写回；④空 summary 全错运行→removed 不误伤；⑤strict 红后基线文件未被改写；⑥无 baseline 误用→clap exit 2。**反假守护**：临时摘除门禁判定 → ①② 必红；还原后 diff 零残留。
   → 验证：`cargo test --test contract_drift_test` 全绿 + 变异实证留档。
3. **C3 文档**：R5 三处 + plans/README §1 登记。
   → 验证：人工核对 + 相关 grep。
4. **收尾门禁**：`cargo fmt` / `clippy --workspace -D warnings` / `cargo test --workspace` / `tests/verify_features.sh`；progress_summary 登记批次行。

---

## 七、成功指标

* strict 矩阵测试全绿且变异实证必红（无假守护）；
* 既有非 strict 行为零变化（drift 仍 stderr 四态、退出码仍由断言决定、基线写回照旧）；
* W1 叙事与实现一致：README / testing_guide 中「门禁」表述在 strict 用法下成立；
* CHANGELOG 与 testing_guide §2.1 的表述强度不超过事实（standards §5.1）。
