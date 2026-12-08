# RuPost 文档治理、ADR 沉淀与清理归档记录（2026-12-08）

> **基线**：`main` @ `1b6f1e92`（`v0.6.1`）  
> **目标**：消除文档与最新实现的状态漂移，将分散在一次性计划、竞品分析与早期草案中的长期工程/架构知识沉淀为统一 ADR，仅保留单一事实来源（SSOT）、活跃规划与受代码/CI 硬引用的锚点文档。  
> **原文追溯**：所有被删除文档的完整历史原文均保存在 `git` / `jj` 提交历史中，可随时通过 `git log --diff-filter=D -- <path>` 找回。

---

## 一、本次执行的全部治理与落地内容

本次文档整理分为**基线对齐、GitHub 同步、知识沉淀（ADR）、迁移边界补齐、导航去死链**五个部分，全部改动均已直接落盘：

| 执行项 | 落地文档 | 具体执行内容 |
| :--- | :--- | :--- |
| **1. 建立统一 ADR 总库** | [`doc/adr/README.md`](./README.md) | 提炼并冻结 **ADR-001 ~ ADR-014**（涵盖产品定位、Clean Micro-Kernel、`.http`/`.md` 契约、Stdio IPC 插件与 AST 桥、复现包与脱敏优先级、`0/1/2` 退出码、威胁模型、零 SDK 日志取证、`preflight` 与 `@seed`、创作期 AI、断言封顶、薄 Agent R0、单包多值 Header、Web 工作台），并登记 11 个不可删代码/CI 硬引用锚点。 |
| **2. 补齐 `v0.6.1` 迁移与已知边界（D-15 / `#34`）** | [`doc/guides/debug_guide.md`](../guides/debug_guide.md) §12 | 集中补写 N8（`exit 1→2`）、G26（多值头合并与 lossy UTF-8）、N6（1 MiB 截断）、`--only` 搭配 `--with-deps`/`--var-state`、插件 TOFU 非交互信任、H1 祖先 `rupost.toml` 发现机制，并核实全仓无失效 `rupost validate` 引用。 |
| **3. 同步 GitHub 开放 PR/Issue & 修复 `#33`** | [`doc/plans/2026-12-08-unexecuted-work-master-inventory.md`](../plans/2026-12-08-unexecuted-work-master-inventory.md)<br>[`CHANGELOG.md`](../../CHANGELOG.md) | 整合开放 PR #25 与 Issues #26–#34 至主清单 §0.2 与对应分类（CAT-1 ~ CAT-3）；将 `CHANGELOG.md` 中原滞留在 `[Unreleased]` 的 M1（含 PR #24 修复）归位至 `## [0.6.1]`，闭环 `#33`。 |
| **4. 刷新状态栏与历史萃取（D-1 ~ D-13）** | [`checkpoint.md`](../../checkpoint.md)<br>[`doc/architecture/executed_plans_digest.md`](../architecture/executed_plans_digest.md) §11<br>[`doc/plans/2026-12-05-unified-roadmap-coldstart-m1-m2.md`](../plans/2026-12-05-unified-roadmap-coldstart-m1-m2.md)<br>`doc/plans/2026-12-03-lifecycle-repro-logs-preflight/{README,04}*.md`<br>`doc/guides/{debug_guide,quickstart,batch_testing}.md` | 将项目游标统一推进至 `v0.6.1` 已发版 / M1 已合入 / **当前进入 Wave 4 (M2)**；将 6 份已完成执行计划核心结论萃取入 `executed_plans_digest.md` §11；补充 `RUST_LOG=warn` 降噪与 `--mode parallel` 文件级粒度澄清。 |
| **5. 导航总纲去死链与竞品浓缩** | [`doc/README.md`](../README.md)<br>[`doc/plans/README.md`](../plans/README.md)<br>[`doc/competition/README.md`](../competition/README.md) | 接入 `doc/adr/README.md` 作为架构决策主入口；将 9 份重叠竞品文档浓缩为单一 [`doc/competition/README.md`](../competition/README.md)（保留竞品清单与简略功能说明），移除 `doc/plans/rupost_product_strategy.md` 死链。 |

---

## 二、待删除清单、删除原因与知识落地映射（共 30 项）

以下 29 份文档与 1 份临时文件均已完成知识萃取与解耦引用，可直接物理删除。每一类文件的**删除原因**与**对应落地文档**如下：

### 2.1 竞品分析目录与早期产品战略（10 份）

| 待删除文件 | 为什么要删除 | 知识落地文档（SSOT） |
| :--- | :--- | :--- |
| `doc/competition/*`（9 份旧分析文档，已浓缩保留 [`doc/competition/README.md`](../competition/README.md)） | 9 份竞品分析时间跨度大（2026-10 至 2026-12），存在大量重复对照与过时版本能力表述，长期保留容易误导定位判断；按用户要求将竞品清单与简略功能说明浓缩保留至 [`doc/competition/README.md`](../competition/README.md)，其余 9 份原文归档于 git 历史。 | [`doc/competition/README.md`](../competition/README.md)（竞品清单与简略功能说明）<br>[`doc/adr/README.md`](./README.md) **ADR-001**（产品定位、差异化壁垒、Scope-Out 红线）<br>[`doc/plans/2026-11-25-wedge-first-refocus.md`](../plans/2026-11-25-wedge-first-refocus.md) |
| `doc/plans/rupost_product_strategy.md` | 2026-05 早期愿景文档，包含已被明确否决或无代码对应的特性（运行期 `@ai_assert`、`@ai_fix`、`@bench` 云端压测、SaaS 商业化阶梯），与现行 `wedge-first` 战略冲突。 | [`doc/adr/README.md`](./README.md) **ADR-001 / ADR-010**<br>[`doc/architecture/executed_plans_digest.md`](../architecture/executed_plans_digest.md) §1 |

### 2.2 已完成的一次性执行/审计/发版计划（4 份）

| 待删除文件 | 为什么要删除 | 知识落地文档（SSOT） |
| :--- | :--- | :--- |
| `doc/plans/2026-11-30-release-followup.md` | 面向 `v0.5.0` 的历史发版补传清单，当前版本已迭代至 `v0.6.1`（`release-plz` 自动发版），原补传动作全部失效，有效中期巡检项已转移。 | [`doc/architecture/executed_plans_digest.md`](../architecture/executed_plans_digest.md) §11<br>[`doc/plans/2026-12-08-unexecuted-work-master-inventory.md`](../plans/2026-12-08-unexecuted-work-master-inventory.md) CAT-3/CAT-4 |
| `doc/plans/2026-12-03-external-audit-synthesis-and-fix-plan.md` | 外部审计汇总与修复方案；Wave A/B/C/E 已全部合入 `main`，残余的 Wave D（R0 薄契约）与 Wave F 已统一归口至主清单，原过程稿不再需要维护。 | [`doc/adr/README.md`](./README.md) **ADR-012**（薄 Agent R0 裁决）<br>[`doc/architecture/executed_plans_digest.md`](../architecture/executed_plans_digest.md) §11<br>[`doc/plans/2026-12-08-unexecuted-work-master-inventory.md`](../plans/2026-12-08-unexecuted-work-master-inventory.md) §3.4 |
| `doc/plans/2026-12-05-external-test-audit-bugfix-plan.md` | `v0.6.0` 外部测试审计缺陷修复计划（AF-1 ~ AF-6），所有主修项均已 `Executed` 并合入 `v0.6.1`，残留边界观察项已并入总纲。 | [`doc/architecture/executed_plans_digest.md`](../architecture/executed_plans_digest.md) §11<br>[`doc/plans/2026-12-08-unexecuted-work-master-inventory.md`](../plans/2026-12-08-unexecuted-work-master-inventory.md) CAT-3 |
| `doc/plans/2026-12-07-m1-implementation-log-and-pending.md` | M1（`preflight` + `@seed`）与 G26（多值头）实施过程流水账；代码已合入 `main` 且发布于 `v0.6.1`，继续保留会与主干状态脱节。 | [`doc/adr/README.md`](./README.md) **ADR-009 / ADR-013**<br>[`doc/architecture/executed_plans_digest.md`](../architecture/executed_plans_digest.md) §11 |

### 2.3 跨场景引擎与插件旧执行/评审稿（9 份，严格保留 `02` / `03`）

| 待删除文件 | 为什么要删除 | 知识落地文档（SSOT） |
| :--- | :--- | :--- |
| `doc/plans/2026-11-10-cross-scenario-engine-and-plugins/README.md`<br>`.../01-core-capabilities-and-api.md`<br>`.../04-testing-strategy-and-scenarios.md`<br>`.../05-comprehensive-architecture-and-requirements-summary.md`<br>`.../06-mvp-implementation-plan-personas-and-scenarios.md`<br>`.../interface-freeze-m1.md`<br>`.../m7-timing-connector-design.md`<br>`.../p0-p1-remediation-plan.md`<br>`.../review-adversarial.md` | 2026-11 插件与跨场景执行引擎建设期的历史方案、对抗评审与阶段补救文档，主体均已交付落地（部分含过时表述如快照 `Schema v2`，实为 `1.0`）。仅 `02`、`03` 两份被源码及 `.github/workflows/ci.yml` 硬引用，其余 9 份均为无引用的历史过程件。 | [`doc/adr/README.md`](./README.md) **ADR-004 / ADR-005**<br>[`doc/architecture/features/plugin_and_extensibility.md`](../architecture/features/plugin_and_extensibility.md)<br>保留契约锚点：`02-artifact-contract-for-plugins.md`、`03-plugin-spi-and-degradation.md` |

### 2.4 `lifecycle` 已归档走查与已完成手册（2 份）

| 待删除文件 | 为什么要删除 | 知识落地文档（SSOT） |
| :--- | :--- | :--- |
| `doc/plans/2026-12-03-lifecycle-repro-logs-preflight/06-user-story-walkthrough.md` | 40KB 的拍板前多轮用户故事走查底稿，原文头部已标注「拍板后存档」，全部拍板结论（Q1–Q16）均已冻结进 `02-architecture-and-tech-choices.md` 与 `05-risks-open-questions-and-gaps.md`。 | [`doc/plans/2026-12-03-lifecycle-repro-logs-preflight/02-architecture-and-tech-choices.md`](../plans/2026-12-03-lifecycle-repro-logs-preflight/02-architecture-and-tech-choices.md)<br>[`doc/adr/README.md`](./README.md) **ADR-008 / ADR-009** |
| `doc/plans/2026-12-03-lifecycle-repro-logs-preflight/08-m1-bot-findings-flash-handbook.md` | PR #24 Bot 发现（S1/B1–B5）的一次性修复执行手册，已全部实现合并并归档，不具备长期维护价值。 | [`doc/architecture/executed_plans_digest.md`](../architecture/executed_plans_digest.md) §11<br>[`CHANGELOG.md`](../../CHANGELOG.md) `[0.6.1]` 节 |

### 2.5 已废弃的 2026-10 早期架构蓝图与重复走查稿（4 份）

| 待删除文件 | 为什么要删除 | 知识落地文档（SSOT） |
| :--- | :--- | :--- |
| `doc/architecture/file_lifecycle_and_embedded_spec_blueprint.md`<br>`doc/architecture/user_story_and_compliance_walkthrough.md` | 2026-10 早期草案，设想通过 `@extends-spec`、`# @spec-route` 内联快照与 `MockGeneratorPlugin` 实现契约裁剪分发；该路线已被现行 `.http`/`.md` 双载体直接执行 + `--contract-baseline` 门禁完全取代，继续留在 `doc/architecture/` 会被误认为现行架构。 | [`doc/adr/README.md`](./README.md) **ADR-003**（明确记录废弃该蓝图）<br>[`doc/architecture/http_md_role_contract.md`](../architecture/http_md_role_contract.md) |
| `doc/architecture/url_resolution_and_cli_parsing.md` | 早期将 `src/cli/parser.rs` 与 `src/runner/url.rs` 抽离为无状态纯函数组件的重构说明；重构早已完成，零散单点说明沉淀进 ADR 与目录映射即可。 | [`doc/adr/README.md`](./README.md) **ADR-002**<br>[`doc/architecture/directory_structure.md`](../architecture/directory_structure.md) |
| `doc/guides/user_story_walkthrough.md` | 误放在用户指南目录 `doc/guides/` 中的 2026-10 规划走查报告，含大量未实现/已否决概念（`@stream_to`、MQTT、JS/WASM 插件、`ConnectionHandle`），极易误导真实用户。 | [`doc/adr/README.md`](./README.md) **ADR-001 / ADR-004**<br>[`doc/guides/debug_guide.md`](../guides/debug_guide.md) §9（现行用户画像与实战指南） |

### 2.6 临时同步文件（1 份）

| 待删除文件 | 为什么要删除 | 知识落地文档（SSOT） |
| :--- | :--- | :--- |
| `.gh_sync_tmp.txt` | 本次从 GitHub 导出 PR #25 与 Issues #26–#34 时产生的临时中转文本，不应提交进仓库。 | [`doc/plans/2026-12-08-unexecuted-work-master-inventory.md`](../plans/2026-12-08-unexecuted-work-master-inventory.md) §0.2 |

---

## 三、为什么没有删除这些文件（受保护清单）

以下文档虽然也位于 `doc/` 下，但因**硬引用依赖**或**仍在活跃使用**而必须保留：

1. **代码 / 测试 / CI / Makefile 硬引用锚点（11 份，删则编译或 CI 必红）**：完整映射见 [`doc/adr/README.md`](./README.md) 末尾附表（含 `doc/tui/keybindings.md`、`doc/dev/development_standards.md`、`doc/architecture/architecture_review_2026-11.md`、`doc/plans/future_backlog.md`、`doc/templates/prd-template.md`、`doc/guides/quickstart.md`、`doc/architecture/features/plugin_and_extensibility.md`、`cross-scenario/{02,03}`、`lifecycle/{02,07}`）。
2. **活跃开发与长青事实源**：
   - `doc/adr/`（ADR 唯一总库）
   - `doc/architecture/{directory_structure,http_md_role_contract,executed_plans_digest}.md` 及 `features/`（7 大领域档案）
   - `doc/guides/`（面向用户的实战手册，除已删除的 `user_story_walkthrough.md`）
   - `doc/dev/`（研发工作流、工程规范与 CI 说明）
   - `doc/plans/{README,progress_summary,future_backlog,2026-11-25-wedge-first-refocus,2026-12-05-unified-roadmap-coldstart-m1-m2,2026-12-08-unexecuted-work-master-inventory}.md` 与 `lifecycle/{README,01,03,04,05}`（Wave 4 / M2 与 Wave 5 / P1 开发依据）
   - `doc/competition/README.md`（浓缩后的竞品清单 SSOT；只删同目录 9 份旧分析，保留该文件与目录）

---

## 四、本地物理清理与门禁验证命令

在仓库根目录执行以下命令完成物理删除并校验零断链：

```bash
rm -f \
  doc/competition/2026-10-25-competitive-landscape-review.md \
  doc/competition/2026-10-27-terminal-api-clients-ain-atac-slumber-deep-dive.md \
  doc/competition/2026-11-06-competitor-feature-matrix.md \
  doc/competition/2026-12-03-lifecycle-competitor-differentiation.md \
  doc/competition/competitive_analysis.md \
  doc/competition/competitor-analysis-and-differentiation.md \
  doc/competition/hurl_comparison.md \
  doc/competition/reqable_analysis.md \
  doc/competition/traffic_replay_analysis.md \
  doc/plans/rupost_product_strategy.md

rm -f \
  doc/plans/2026-11-30-release-followup.md \
  doc/plans/2026-12-03-external-audit-synthesis-and-fix-plan.md \
  doc/plans/2026-12-05-external-test-audit-bugfix-plan.md \
  doc/plans/2026-12-07-m1-implementation-log-and-pending.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/README.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/01-core-capabilities-and-api.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/04-testing-strategy-and-scenarios.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/05-comprehensive-architecture-and-requirements-summary.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/06-mvp-implementation-plan-personas-and-scenarios.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/interface-freeze-m1.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/m7-timing-connector-design.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/p0-p1-remediation-plan.md \
  doc/plans/2026-11-10-cross-scenario-engine-and-plugins/review-adversarial.md \
  doc/plans/2026-12-03-lifecycle-repro-logs-preflight/06-user-story-walkthrough.md \
  doc/plans/2026-12-03-lifecycle-repro-logs-preflight/08-m1-bot-findings-flash-handbook.md \
  doc/architecture/user_story_and_compliance_walkthrough.md \
  doc/architecture/file_lifecycle_and_embedded_spec_blueprint.md \
  doc/architecture/url_resolution_and_cli_parsing.md \
  doc/guides/user_story_walkthrough.md \
  .gh_sync_tmp.txt

# 验证全部代码/架构文档锚点零破损
cargo test --test architecture_fitness_test
```
