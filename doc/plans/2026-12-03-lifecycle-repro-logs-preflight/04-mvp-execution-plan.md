# 04 - MVP 具体执行计划与验收门禁

- **状态**：`In Progress`（Phase 0 / F0 / M0-Pre / F1 / M0 已完成并随 `v0.6.0` 合入 `main`；**Stage 3 / M1 全量完成——C2-1→C2-3 + 审计修复 + `--phase m1` 走查执行（3 断点已修 `45b77a08`）+ 收口笔（`d8c8388d`）+ TUI 批，全链已入本地 `main`；当前焦点：远端推送 + PR 合并 → M2**）
- **日期**：2026-12-03（2026-12-06 M1 同步基线至 `v0.6.0`）
- **总周期估算**：**约 3.5–4 周（22–23 个工作日，单人开发；含安全前置加固与 06 号走查新增项）**，切分为 **Phase 0（测试先行）→ Stage 1（M0-Pre 安全加固）→ Stage 2（M0 发布取证）→ Stage 3（M1 部署预检与初始化）→ Stage 4（M2 复现包与 Cookie/CSRF 闭环）** 五段可独立交付与止损的里程碑，另附 **Stage 5（P1 浏览器态与录制加速包）**。
- **关联文档**：[总纲](./README.md) · [产品 PRD](./01-prd-and-user-stories.md) · [技术选型与架构](./02-architecture-and-tech-choices.md) · [测试方案](./03-test-plan-and-walkthrough.md) · [难点与疑惑点](./05-risks-open-questions-and-gaps.md) · **[07 统一执行手册](./07-m0-flash-execution-handbook.md)**（F0/F1 + lifecycle 编码逐步说明书） · [外部审计账本](../2026-12-03-external-audit-synthesis-and-fix-plan.md)

> **执行提示**：编码只跟 [`07`](./07-m0-flash-execution-handbook.md) 统一流水线（**F0 补丁 → Phase 0 → M0-Pre(+Wave B) → F1 断言 → M0**）。本文件保留 lifecycle 里程碑切分与 H1–H3 DoD；KI/N 账本见外部审计汇总。冲突时契约以 **01/02/03/05** 为准并回写 07。

---

## 〇、前置批次 F0 / F1（不在本文件展开步骤）

进入下方 **Phase 0** 之前，须按 07 完成 **F0**（KI-19..24 / N1 / N7 → 可发 v0.5.2）。**F1**（`matches` / `not exists`）插在 **M0-Pre 之后、M0 之前**。步骤、验收与 jj 切分一律以 07 §5 / §8 为准。

---

## 一、关键假设与止损验证指标（每阶段验真，防止盲目投入）

| 里程碑 | 验证的核心假设 | 量化成功标准 | 止损 / 转向信号 |
| :--- | :--- | :--- | :--- |
| **M0（第 1–2 周）** | **H1（最高风险）**：开发机 `replay --target` + 自动取日志能否以关联 ID/时间窗高命中率还原发布报错栈？ | 1 个真实业务项目实测 TTFD **< 2 分钟**；ID 精确或时间窗命中真实错误栈 **≥ 80%** | 若 3 个真实项目普遍无 TraceID 且并发噪音致命中率 < 50%，停止深化日志解析，降级为纯时间窗截取 |
| **M1（第 2–3 周）** | **H2**：团队是否愿意用 `preflight` + HTTP `@seed` 替代散落 `setup.sh` 与手工现场配置？ | 环境/硬件缺项拦截率 **100%**（固定 exit 2）；真实部署流水线 0 外围 shell 预检脚本跑通 | 若用户普遍更倾向纯 shell 脚本，冻结 `preflight` DSL 不再扩展 |
| **M2（第 3 周）** | **H3**：带前置状态链的脱敏复现包（`repro.http`）能否在干净开发机一步复现同类故障？ | 5 次真实故障抽样，新环境复现率 **≥ 85%（≥4/5）**；全工件 0 明文凭据 | 若因数据库隐式状态致复现率 < 40%，转向外部数据快照插件而非深化 HTTP 生成 |

---

## 二、分阶段原子提交切分与验收标准（DoD）

### Phase 0：测试先行与云电脑走查包基建（Day 1–3，0 行生产功能代码）

| 提交 | 内容 | 验证方式 |
| :--- | :--- | :--- |
| **C0-1** | 搭建 L4 Agent 通用云电脑走查包骨架：`tests_e2e/walkthrough/{AGENT_PROMPT.md, WALKTHROUGH_GUIDE.md, run_walkthrough.py, mock_target_server.py}`（支持 `--port 0 --ready-file`）与 `data/` 全量 A–H 数据集 | 人工/Agent 照 `AGENT_PROMPT.md`（或 `python3 run_walkthrough.py --bin ...`）在隔离目录对当前 `v0.5.1` 跑通 **W01–W08** 并产出带证据报告；W09–W23 标记 `PENDING` |
| **C0-2** | 接入 CI 防腐烂：`tests_e2e/` 增加轻量 `pytest` 用例复用同一套 `mock_target_server.py` 与 `data/` 验证 W01–W08 | 本地 `RUPOST_BIN=target/debug/rupost pytest tests_e2e -q` 绿 |
| **C0-3** | 先行编写 M0-Pre 安全加固红灯测试（S2–S5/G13/G14）与 M0 日志管道红灯测试（`tests/log_correlator_test.rs` + `tests/log_sources_adapter_test.rs`）及 `architecture_fitness_test.rs` 依赖边预登记 | 确认断言清晰、覆盖全部 R1–R4 与 §13 安全红线 |

**Phase 0 DoD**：走查包在脱离仓库源码的 `/tmp` 目录独立跑通 W01–W08；`architecture_fitness_test` 登记清晰。

---

### Stage 1 / M0-Pre：安全与脱敏底座加固（Day 4–5，先堵漏再建新楼）

| 提交 | 内容 | 对应审计项 | 验证方式 |
| :--- | :--- | :---: | :--- |
| **C1-0a** | 修复脱敏漏口与标识补齐：① `report/json.rs` 接入项目 `RedactionPolicy` + `@sensitive`，补齐 `url`/`error`/`warnings` 的 `mask_pii`/`mask_inline_secrets` 并新增 `masking` 标识；② `redact_url_audited` 遇非标准/模板 URL 解析失败降级 `mask_inline_secrets`；③ `mask_snapshot_entry` 遇敏感非 UTF-8 Header 强制替换为 `[REDACTED]` | S2–S5 | `cargo test --lib security:: report:: history::snapshot_mask` 全绿；反假守护变异必红 |
| **C1-0b** | 进程与出网安全防线：① 抽离共享子进程环境变量白名单隔离原语（`env_clear()` + 最小系统白名单 + `RUPOST_*` + 显式 `pass_env`）；② `rupost-ai` 出网前强制统一过脱敏 + `mask_pii` 兜底；③ `history.jsonl` 增补 `masking` 标识、`[history] mode`（**出厂默认 `session_plaintext`，Q13-A**；`redacted` 路径可测）与 `.gitignore` 未忽略 `.rupost/` 安全告警；Linux/mac `0600`、Windows owner-only 尽力而为（场景见 `05 §6.1`） | S1/Q12/Q13, G13, G14 | 子进程读父进程无关密钥失败断言绿；Mock LLM 收到 0 明文凭据/PII；`.gitignore` 告警单测绿；默认 mode 与 redacted 双路径单测绿 |

**M0-Pre DoD**：安全审计 S2–S5 与 G13/G14 全部清零，全量回归 `cargo test --workspace` 零退化。

---

### Stage 2 / M0：全日志源三层架构 + 关联键 + Replay 自动取证（Day 6–11，攻发布阶段 · 验 H1）

| 提交 | 内容 | 对应需求 | 验证方式 |
| :--- | :--- | :---: | :--- |
| **C1-1** | 新增 `src/logs/{mod,types,correlate,trust}.rs`（`LogQuery` 无派生 `since_secs`、`LogFetchStatus` 三态、`LogEvent`、多行/CRI 归组、两级过滤+并行提示、`RedactionPolicy` + `mask_pii`、ANSI/截断、全仓库源默认禁入与优先级）+ **`[logs] time_window_slack_secs` 配置解析（默认 2，Q14；过滤逻辑禁散落魔法数）** + `RupostError::LogSourceError` | R2, R4, Q14 | `cargo test --lib logs::` 全绿；`test_time_window_slack_secs_config_priority` 绿；反假守护变异（删脱敏/PII/白名单/CRI 归组/忽略 slack 配置）均确定性变红 |
| **C1-2** | Tier 1 适配器：`src/logs/sources/{file,http}.rs`（大文件逆向 Seek + 轮转 + lossy UTF-8；通用 HTTP 模板 + Loki/ES 预设 + `wait_ms` 退避 + 拒绝明文 token） | R3 | `cargo test --test log_correlator_test` 全绿；`wiremock` Loki/ES/退避测试全绿 |
| **C1-3** | Tier 2 & Tier 3 适配器：`src/logs/sources/{cli_preset,cmd,plugin}.rs`（`docker`/`compose`/`k8s` 纯 `argv` 动态计算时间窗、`cmd://` 跨平台 `{placeholder}` + `ProcessGroupGuard` + 环境白名单、`plugin://` `capabilities` 隔离 + 三态响应）；保持 `on_failure::extract_trace_id` 原契约并复用组杀原语 | R3, R4 | `cargo test --test log_sources_adapter_test` 全绿（含注入拒绝、10s 强杀、2MB 洪泛、哨兵文件未授权 0 执行） |
| **C1-4** | 关联键**按需**注入（Q1-A 门控）与独立回读 + 公共 `LogCollectArgs`（`test` 与 `replay` 共用）+ `run_replay` 下沉至 `runner` + `open_incident_bundle` 目录/digest 校验 + `replay -e/--var` 优先按 `redacted_var_hints` 回填 `[REDACTED]`（缺失 exit 2 且前置依赖条目引导改用 `repro.http`）+ `rupost-ai` `FailureContext`（4KB/40 行预算，**ai crate 不依赖 logs**）+ `rupost logs query` 自检 | R1, R5a–c, R13 | `cargo test --bin rupost` + `cargo test --test snapshot_replay_test` 零回归；`test_trace_inject_gating_q1a` 绿；云电脑走查 **W15–W19, W21–W22 全绿** |

**M0 DoD**：L1–L3 全绿 + 云电脑走查 **W01–W08 & W15–W19, W21–W22** 全绿 + Q1-A 门控实证（无旗标零改头）+ **1 个真实业务项目实测 H1 闭环**。

---

### Stage 3 / M1：部署阶段 Preflight + A–H 数据 HTTP `@seed` 分层（Day 12–17，攻部署阶段 · 验 H2）

| 提交 | 内容 | 对应需求 | 验证方式 |
| :--- | :--- | :---: | :--- |
| **C2-1** | ✅ **已完成**（`a96cff5d`）：先行编写 M1 自动化测试（`tests/preflight_and_seed_test.rs`，11 个场景覆盖 preflight 与 A–G 七类数据正向/拦截/重跑幂等/并行广播/清理、大小写诊断提示与 `--dry-run`） | R6, R7, R14 | 11 用例落盘；6 项 preflight 契约随 C2-2 转绿，5 项 `@seed`/`--dry-run` 用例保留红灯待 C2-3 |
| **C2-2** | ✅ **已完成**（`ef775206`）：实现 `src/preflight/` + `rupost preflight` 子命令（合并变量严格区分大小写 + 近似大小写诊断提示、`[preflight.env.*]`、正则、文件 SHA-256、证书有效期、HTTP/TCP 探活、`--site-file`、`--format json` `PreflightReport` → 失败 exit 2）+ `RupostError::PreflightFailed` + `t --preflight` 短路 | R6 | `cargo test --lib preflight`（7/7 绿）+ `tests/preflight_and_seed_test` 6 项 preflight 契约全绿；`rupost t --preflight` 失败短路 exit 2 |
| **C2-3** | ✅ **代码面已完成**（`60a1020d` parser/阶段模型 + `01ee4abc` 执行机/CLI；前置 M1-0 `b5ab9cfb` rebase 对齐含 preflight `config_base` 贯穿）：四型 SeedKind 解析（装配点校验互斥与 ensure 方法规则）、`ExecutionPhase` 三态、Seed Barrier 串行 + 冻结广播、`Site` 预渲染 `SeedInputError` exit 2、`Secret` 捕获产物入脱敏集、`--seed-only`/`--skip-seed`/`--seed-filter`/`--dry-run`、F-09 静态依赖载入拒绝、契约基线按 `phase != Main` 排除 | R7, R14 | 契约套件 **14/14 全绿**（含 M1-0 邻腿 + F-09 两守护腿）；三变异探针确定性红；`verify_features.sh` PASS；**`--phase m1` 走查已执行**（W09–W12/W20/W23，3 断点修复 `45b77a08`）；收口笔归组 `tests/runner_suite/` 后 **125/0**、fitness **7/0**；**待办：远端推送 + PR 合并** |

**M1 DoD**：A–G 数据全矩阵测试绿 + 反假守护变异实证（删 `site` `SeedInputError` 必红、删并行广播必红）+ 云电脑走查 **W01–W12 & W15–W23** 全绿。  
**顺路消债锚点**（详见 [`architecture_review_2026-11.md` §10.1](../../architecture/architecture_review_2026-11.md#101-中长期技术债嵌入功能迭代排期2026-12-07-补录)）：M1 新增配置加载禁止再扩 `ConfigLoader` 独立入口（#17），新增错误一律用结构化变体（N1）；若本阶段修改 `Runner::run` 签名，同步触发 G2（`__default_scheme` 显式化）。

---

### Stage 4 / M2：调试复现包闭环 + Cookie/CSRF 刷新联动（Day 18–21，攻调试阶段 · 验 H3）

| 提交 | 内容 | 对应需求 | 验证方式 |
| :--- | :--- | :---: | :--- |
| **C3-1** | 先行编写 `tests/e2e_debug_deploy_release_loop_test.rs`（含 H 类三步状态机闭环 + `Set-Cookie`/`XSRF-TOKEN` 隔天刷新单测）与 `tests_e2e/` Python 异构 digest/零明文/PII 扫描用例 | R8, R9 | 确认红灯覆盖全部工件与安全红线 |
| **C3-2** | ① 升级 `--incident-out`（经 `suite_presenter` 内存原值适配生成脱敏 `repro.http` 含文件前缀闭包 + 既有 `# Variables:` 头，连同 `logs/<file_seq>-<req_seq>-<src>.log` 与 `LogArtifact` 封装进 `IncidentExtras` 注入 `create_incident_bundle`，零新增循环依赖边；全量写入 `artifact_digests`）；② 增强 `generator/trace.rs`（上游 `Set-Cookie` 自动剥离下游写死旧 Cookie 改走 Cookie Jar + `XSRF-TOKEN` → `X-CSRF-Token` 捕获联动，落地 Q12 消费层与 G15） | R8, G15 | `cargo test --test incident_bundle_test --test e2e_debug_deploy_release_loop_test` 全绿；Python 异构复算所有 SHA-256 与 0 明文/PII 扫描通过 |
| **C3-3** | 同步文档（`README.md`、`doc/guides/`、`CHANGELOG.md`、`checkpoint.md`、`progress_summary.md`）+ `examples/run_all.sh` 接入新场景 + 全量门禁 | R9 | 全套收尾门禁（见第三节）+ **云电脑走查 W01–W23 100% 全绿** |

**M2 顺路消债锚点**（详见 [`architecture_review_2026-11.md` §10.1](../../architecture/architecture_review_2026-11.md#101-中长期技术债嵌入功能迭代排期2026-12-07-补录)）：若 M1 未触碰 `Runner::run` 签名，则在本阶段引入执行上下文时顺路完成 G2（`__default_scheme` 显式化），并按童子军规则顺手收敛触及文件内的 `RupostError::Other(String)`（N1）。

---

### Stage 5 / P1（MVP 验真后紧随 · 约 6–8 天）：浏览器态对接与录制加速包
1. **P1-1 (`--storage-state <auth.json>`, G12)**：直接兼容 Playwright `storageState` 格式导入浏览器 `HttpOnly` Cookie 与 `localStorage`（强制 RFC 6265 域/路径/过期检查与过期告警，~1.5 天）；
2. **P1-2 (`rupost import har`, G12)**：落地 `src/importer/` 预留的 `HarImporter`（普通 HAR 全量深度清洗 + Cookie/CSRF 溯源；Chrome 已脱敏 HAR 自动生成 `{{auth_token}}` 占位符，~2–3 天）；
3. **P1-3 (`rupost logs capture`)**：试跑验真 + 自动泛化 `{request_id}`/`{since_secs}` + `grep` 管道提纯建议 + 脱敏体检落 `~/.rupost/logs.toml`（~1–2 天）；
4. **P1-4 (`--session <name>` + `history prune`)**：`history.jsonl` 会话划界与 `generate --session`，以及 `rupost history prune --older-than <Nd>` 本地凭据 TTL 清理（~1 天）；
5. **P1-5 (`replay --pre-exec` + `--debug` 脱敏 + XML/GraphQL 正则)**：允许 `replay` 前置执行登录 `.http` 注入动态 Token/Cookie，默认脱敏 `--debug` 输出（提供 `--debug-raw`），并补齐 XML/GraphQL 敏感键正则（~1.5 天）。
6. **P1-6（`--log-window-slack-secs`，Q14 第二期）**：将 M0 已落地的 `[logs] time_window_slack_secs` 暴露为 `LogCollectArgs` CLI 覆盖（优先级 CLI > 用户 logs.toml > 项目 toml > 默认 2）；补帮助文案与一条走查/单测（~0.5 天）。

---

## 三、每里程碑强制收尾门禁（不可跳步）

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test --bin rupost
cargo test --test architecture_fitness_test
tests/verify_features.sh
examples/run_all.sh
RUPOST_BIN=target/release/rupost pytest tests_e2e -q
# 云电脑（或任意 AI Agent）按 tests_e2e/walkthrough/AGENT_PROMPT.md 完成 W01-W23 + E01-E04 验收并归档报告
```
