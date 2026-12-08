# 全生命周期闭环（调试复现 / 部署初始化 / 发布取证）需求与执行总纲

- **任务代号**：`lifecycle-repro-logs-preflight`
- **状态**：`In Progress`（Q1–Q14 已冻结；Phase 0 / F0 / M0-Pre / F1 / M0 / **Stage 3 M1〔含 PR #24 Bot S1/B1–B5 修复〕均已合入 `main`**；**当前进入 Stage 4 / M2：调试复现包 v2 + Cookie/CSRF 联动**）
- **创建日期**：2026-12-03（2026-12-08 状态同步）
- **适用基线**：RuPost `v0.6.1`（`main` @ `1b6f1e92`）
- **事实源分工**：本目录承载需求定义、技术选型、接口冻结、全层级测试方案、执行计划与难点追踪，**不记录开发进度**——进度唯一事实源为 [`doc/plans/progress_summary.md`](../progress_summary.md)，未执行工作总纲见 [`2026-12-08-unexecuted-work-master-inventory.md`](../2026-12-08-unexecuted-work-master-inventory.md)。

---

## 0. 当前阶段入口（Stage 4 / M2）

- **当前主线**：直接按 [`04-mvp-execution-plan.md`](./04-mvp-execution-plan.md) §Stage 4（M2）推进 `C3-1 → C3-2 → C3-3`（开工前先拍板 `05` §6.3 的 **Q15/Q16**）。
- **历史已完成执行手册**（均已归档至 [`executed_plans_digest.md` §11](../../architecture/executed_plans_digest.md)）：
  - [`07-m0-flash-execution-handbook.md`](./07-m0-flash-execution-handbook.md)（`Archived / Done`，保留作为 `src/logs/` 代码注释引用锚点）
  - [`08-m1-bot-findings-flash-handbook.md`](./08-m1-bot-findings-flash-handbook.md)（`Archived / Done`，PR #24 S1/B1–B5 已合入 `main`）

---

## 1. 权威域划分（单一事实来源矩阵，防多文件漂移）

为避免多文件之间重复复述与口径漂移，本目录文件严格按职责切分，每项事实只在一个文件维护：

| 文件 | 唯一权威域（SSOT） | 读者何时查阅 |
| :--- | :--- | :--- |
| [`README.md`](./README.md) | 目录导航、权威域矩阵、整体闭环速览 | 入口总览 |
| [`01-prd-and-user-stories.md`](./01-prd-and-user-stories.md) | 业务背景实证、第一性原理拆解、§13.1 威胁模型、GWT 用户故事、**R1–R14** 需求清单、**A–H 八类数据契约**、录制能力裁决与非目标 | 产品评审 / 范围裁决 |
| [`02-architecture-and-tech-choices.md`](./02-architecture-and-tech-choices.md) | 方案 A/B/C 对比裁决（ADR）、**全日志源三层架构**、核心数据结构与接口冻结、`ALLOWED_EDGES` 依赖登记、安全防线；**含 M1 preflight/`@seed` 补丁不变量**（失败脱敏、ensure 继承、Cookie 初始快照、fail-fast 形状、文件路径基点） | 架构评审 / 编码前接口对齐 |
| [`03-test-plan-and-walkthrough.md`](./03-test-plan-and-walkthrough.md) | **L1 单元 + L2/L3 端到端 + L4 云电脑二进制走查包（W01–W23 + E01–E04）**、A–H 八类数据测试矩阵、反假守护变异点 | Phase 0 测试搭建 / QA 验收 |
| [`04-mvp-execution-plan.md`](./04-mvp-execution-plan.md) | Phase 0（测试先行）→ M0-Pre → M0 → M1 → M2 → P1 原子提交切分、每步验证命令、里程碑 DoD、关键假设验证指标与止损线 | 日常排期与逐批交付 |
| [`05-risks-open-questions-and-gaps.md`](./05-risks-open-questions-and-gaps.md) | 10 大工程难点与对策、**已裁决 Q1–Q14**（含 Q13 场景矩阵 / Q14 配置分期）+ **开放 Q15–Q16**、对抗性查漏补缺底账（G1–G25） | 评审拍板 / 风险排雷 |
| [`06-user-story-walkthrough.md`](./06-user-story-walkthrough.md) | 7 类用户画像、22 条全旅程 User Story、走查发现归档（F-01–F-28）；**拍板后存档**，需求以 01 / 接口以 02 为准 | 需求完整性评审 / 历史走查存档 |
| [`07-m0-flash-execution-handbook.md`](./07-m0-flash-execution-handbook.md) | **统一执行说明书**：F0 补丁(KI/N) + Phase0 + M0-Pre/WaveB + F1 断言 + M0 日志取证；H 查漏与 Prompt | 编码执行 / flash 接手 |
| [`08-m1-bot-findings-flash-handbook.md`](./08-m1-bot-findings-flash-handbook.md) | **PR #24 bot 查漏补缺执行卡**：S1/B1–B5 冻结决策、符号锚点、红灯测试、禁止清单、单条 Prompt | M1 收口 / flash 修 bot finding |

---

## 2. 一图看懂三阶段闭环（核心价值主线）

```text
[部署阶段 · Stage 0/1/2]
  rupost preflight -e <env> [--site-file site-hw.env]      ──▶ 缺环境/硬件格式错/文件哈希错/探活失败 ──▶ exit 2（快速阻断）
         │ (exit 0)
         ▼
  rupost t deploy/ -e <env> --site-file site-hw.env --contract-strict --incident-out ./inc-deploy
    ├─ 阶段 1：@seed [ensure|env|site|secret]（串行屏障 + 产物冻结广播给并行 worker；C 类强制 strict_vars）
    ├─ 阶段 2：主验收测试 + 契约漂移门禁（A–H 八类数据全覆盖）
    └─ 阶段 3：@teardown（确定性清理 F 类临时验收夹具）

[发布阶段出错 ──▶ 开发环境回流取证（F-01/F-02/F-03 双路分工）]
  （发布校验开启 --incident-out ./inc-release/ [--log-source ...] 产出：manifest + report + snapshot + logs/ + repro.http）
         ▼ 开发机拉取 ./inc-release/（消费前自动校验 artifact_digests，篡改或缺件 exit 2）
  ├─ 路径 A（同环境 / 无状态对比）：rupost replay ./inc-release/ --target http://127.0.0.1:8080 -e dev --log-source ... --explain
  │    ├─ 脱敏凭据 [REDACTED] 从 -e dev / --var 按生成器规则回填（缺失则发请求前 exit 2）
  │    ├─ 每条重放注入独立 X-Request-Id 并记录起止时间窗；写请求提示跨环境改走路径 B
  │    └─ 失败条目自动触发三层日志管道（ID 精确命中 → 时间窗回退 + 多行堆栈归组 + 脱敏/PII 截断）→ 喂入 --explain
  └─ 路径 B（跨环境 / H 类状态机复现）：rupost t ./inc-release/repro.http -e dev --var-state --log-source ...
       └─ 按文件前缀闭包在本地重建状态（建单 → 支付 → 发货 500），支持同屏日志 → 修复后直接沉淀进仓库回归套件
```

---

## 3. 架构原则与不可违背的红线

1. **测试先行（TDD Red-Green-Refactor）**：先立 L4 云电脑走查包与 L1/L2 自动化测试，验证确定性变红后再写生产代码（`AGENTS.md §9`、`development_standards.md §12`）。
2. **微内核零云 SDK 膨胀**：核心二进制保持单文件 ≤20MB 预算，绝不引入阿里云/腾讯云/Datadog 等云厂商 SDK；全日志源靠「原生零依赖 + 安全 CLI 预设 + Stdio IPC 插件」三层实现。
3. **安全 fail-closed（`development_standards.md §13`）**：仓库 `rupost.toml` 声明的**全部**日志源（含 `file://`/`http(s)://`/`cmd`/`docker`/`compose`/`k8s`/`plugin`）默认禁止使用（须 `--allow-project-log-sources`，防 RCE/任意文件读/SSRF）；D 类凭据全出口强制脱敏（含日志 PII）；复现包绝不复制原始 `.http`/`.md` 防字面凭据泄露。
4. **退出码三值契约**：`0` 全部通过 / `1` 业务或测试失败 / `2` 环境预检失败、参数非法、C 类缺变量或工件错误（与现有 `main.rs` 契约完全一致，不新增第四退出码）。
