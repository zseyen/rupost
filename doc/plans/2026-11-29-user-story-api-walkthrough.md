# User Story 全场景走查：画像 → 故事 → 数据结构/API 映射（走查记录）

> **状态**：走查完成（2026-11-29）；问题清单见 §4，修改建议已按档位标注
> **方法**：画像事实源合并 → 按画像写完整 GWT 故事 → 逐故事对现有数据结构与 API 走查（file:line 实证）→ 覆盖度自检 → 问题与建议
> **事实源分工**：本文件是**走查记录**（点检性质，非长青规划）——结论中的行为变更裁决入 PRD/backlog，进度归 [progress_summary.md](progress_summary.md)
> **关联**：[wedge-first 方案](2026-11-25-wedge-first-refocus.md)（W1/W2 定义）· [contract-strict PRD](2026-11-29-contract-strict-prd.md)（F2 承接）· [debug_guide §9](../guides/debug_guide.md)（画像源）· cross-scenario 06（插件画像源）

---

## 1. 画像盘点（三源合并口径）

| 源 | 画像 | 走查采用 |
| :--- | :--- | :--- |
| [debug_guide §9.1](../guides/debug_guide.md) | 小李·后端开发 / 小赵·QA-CI / 小张·前端联调 / 评估者 / 小王·流式 | 全部采用（调试侧） |
| cross-scenario 06 §1 | 张晨·API 开发 / 李浩·DevOps / 王建国·SRE / 赵梓涵·插件作者 | 张晨并入小李，李浩并入小赵，王建国并入小张（W2 复现包消费），赵梓涵保留（插件/AST 消费者） |
| wedge 叙事隐含角色 | **活文档作者与 PR 审阅者**（W1）· **AI 智能体**（工件消费方） | 补为显式画像（wedge 两件的第一消费者，原画像集未单列） |

合并后 7 个走查画像：**作者**（=小李/张晨）、**PR 审阅者**、**小赵**（=QA/DevOps/CI）、**小张**（=联调/SRE）、**AI 智能体**、**评估者**、**小王**（流式）、**赵梓涵**（插件作者）。

---

## 2. User Story 全集（GWT）

> 格式遵循 development_workflow Stage 0 模板；每条故事 §3 有结构/API 走查映射。

### 2.1 W1 活文档验收

* **US-W1-1 · 作者：活文档即测试，本地闭环**（小李）
  **As a** 后端开发者 **I want to** 把 `.md` 接口文档里的 ```` ```http ```` 块直接跑起来 **So that** 文档与实现从第一天起不漂移。
  **Given** 含请求块、`@assert`、`@capture` 的 `api.md` 与 `rupost.toml` dev 环境
  **When** `rupost t api.md -e dev --var-state`
  **Then** 全绿输出各断言结果；捕获变量持久化 `.rupost/vars.json` 供下次复用；断言失败时该请求 exit 1。

* **US-W1-2 · 作者：契约基线建立与自查**（小李）
  **As a** 后端开发者 **I want to** 把响应断言固化为可提交的基线 **So that** 后续任何行为变化自动可见。
  **Given** 首次运行
  **When** `rupost t api.http --contract-baseline baseline.json`
  **Then** 生成基线 JSON（`schema_version` + `contracts[{id, assertion, passed}]`）；复跑在 stderr 报漂移四态（缺失/转失败/修复/新增）并写回。

* **US-W1-3 · PR 审阅者：文案与断言同审，漂移可机器阻断**
  **As a** PR 审阅者 **I want to** CI 对"改实现没改文档"给出红灯 **So that** 我不用人工比对响应结构。
  **Given** PR 同时改服务端实现与活文档，基线已提交
  **When** CI `rupost t api.md --contract-baseline baseline.json`
  **Then** 【现状】漂移仅 stderr 四态告警，退出码仍由断言决定；【缺口→F1/F2】无 strict 退出码、无机器可读漂移字段，纯结构漂移绿灯穿过。

* **US-W1-4 · PR 审阅者：活文档只读分享与非终端审阅**
  **As a** PR 审阅者（非终端用户）**I want to** 在浏览器里浏览活文档并单块试跑 **So that** 审阅不依赖本地环境。
  **Given** `rupost web --port 8080`
  **When** 打开文档、单块 Run Block
  **Then** `RunBlockResponse` 返回 pairs 形态响应头（同名多值保序、非 ASCII lossy）与断言明细；`HttpCardDto` 渲染请求卡。

* **US-W1-5 · 插件作者：文档结构第三方消费**（赵梓涵）
  **As a** 工具作者 **I want to** 以稳定 JSON 读取活文档 AST **So that** 我的工具不必复刻解析器。
  **When** `rupost ast api.md`（或插件经 ast 桥）
  **Then** AstDocument v1.0（只增不改契约）：requests 含保序 headers pairs / assertions 原文 / source_line；doc 级 dependencies。

### 2.2 W2 失败可移交

* **US-W2-1 · 小李：失败就地归因与定点重跑**
  **Given** `api.http` 第 3 请求断言失败
  **When** `rupost t api.http#3 --explain`（AI 缺席自动降级规则版，退出码不变）
  **Then** stderr 就地归因（确定性基线 + AI 增强）；`#3` 只跑该条不重跑全文件。

* **US-W2-2 · 小李：失败即复现包**
  **Given** 套件运行失败
  **When** `rupost t suite/ --incident-out ./inc-01`
  **Then** 仅失败时产出三工件（manifest/report/snapshot）+ `manifest.json`（计数口径 `!success && !skipped`、environment、masking 恒 `secrets`、artifact_digests 验真）+ exit 1；全绿不建目录、绝不覆盖已有目录。

* **US-W2-3 · 小赵：CI 50 红分诊**
  **Given** `--report json --report-file report.json` 产出失败报告
  **When** `rupost ai triage report.json`
  **Then** 确定性签名分桶 + AI 语义归并（桶 ID 守恒、零幻觉 ID）；无 Key 降级为确定性分组 exit 0。

* **US-W2-4 · 小李浩（CI 工程）：退出码可编程判读**
  **When** 套件含失败 / 工件 I/O 故障 / 参数误用
  **Then** exit 分别为 1 / 2 / 2（clap 层），stderr 前缀鉴别三来源——CI 只看 0/1。

* **US-W2-5 · 小张：录制交互跨环境复现比对**
  **Given** 昨天的失败历史
  **When** `rupost history export --last 5 -o snap.json && rupost replay snap.json --target http://staging --explain`
  **Then** 目标地址自动改写、逐条定位响应差异、失败 exit 1；旧格式快照向后兼容。

* **US-W2-6 · AI 智能体：代理消费复现包完成归因**
  **Given** 他人移交的复现包目录
  **When** AI 读取 manifest → 校验 digests → 读 report/snapshot
  **Then** 隐私契约成立（manifest 不含变量值/Cookie/插件参数/绝对路径；masking 强制无关闭开关）；report.json 可直接喂 `ai triage`。

* **US-W2-7 · 小李：失败沉淀为回归资产**
  **When** `rupost generate --last 5 -o regression.http` 或 `rupost ai bootstrap --from history --last 5`
  **Then** 历史 → 活文档（凭据模板化 `{{var}}`、`--templatize-host`）；AI 缺席降级为机械基线。

### 2.3 W3 支撑能力

* **US-W3-1 · 评估者：零配置离线闭环**：`init` → `mock` → `t` → `diagnose` 全链不触外网（verify_features.sh 15 步即此故事的机械化）。
* **US-W3-2 · 小王：SSE/WS 流式调试**：`@websocket` 剧本与 SSE 断言；**显式边界：快照重放不含流式帧**（replay 走 HTTP 执行器）。
* **US-W3-3 · 小李：多环境变量与 Cookie 隔离**：`--var` > 环境变量 > `.env` > toml 级联；`--cookie-file -e dev` 按环境隔离落盘。
* **US-W3-4 · 赵梓涵：插件全生命周期**：`plugin validate`/`schema` 静态预检；env 白名单三件套；stdin 载荷含请求态（首用告警，§13.3 契约）。

---

## 3. 走查映射与结论（故事 × 结构/API）

| 故事 | 消费的数据结构 / API | 走查锚点 | 结论 |
| :--- | :--- | :--- | :--- |
| US-W1-1 | md 解析双格式 / `TestResult` / `@capture`→vars.json | `markdown_integration_test` / capture_integration_test | ✅ 通过 |
| US-W1-2 | `ContractSummary`/`ContractEntry{id=路径#L行, assertion, passed}` / `ContractDrift` 四计数 | [report/contract.rs:59-95](../src/report/contract.rs) | ⚠️ id 稳定性缺陷 → F1 |
| US-W1-3 | CLI `contract_baseline` 旗标（唯一）/ stderr 四态 | [suite_presenter.rs:145-194](../src/cli/suite_presenter.rs) | ❌ 门禁半边缺失 → F2（strict PRD 已落盘） |
| US-W1-4 | `RunBlockResponse{response_headers: Vec<HttpHeaderDto>}` / `HttpCardDto` | [web/types.rs:81-93](../src/web/types.rs) / app.js renderHeadersTab 双形态归一 | ✅ 通过（本批修复 pairs+lossy） |
| US-W1-5 | `AstDocument` v1.0（只增不改） | [ast_json.rs:15-50](../src/parser/ast_json.rs) | ✅ 通过 |
| US-W2-1 | `t #3`/`--only` 选择器 + `--explain` B1 降级 | single_request_test / debug_on_failure_test | ✅ 通过 |
| US-W2-2 | `IncidentManifest` v1.0 + `ArtifactDigest`（report/snapshot 双摘要，staging 字节=发布字节） | [incident.rs:25-76,147-176](../src/history/incident.rs) | ✅ 通过（**勘误发现 → F4**：11-23 勘误行称 digests 无实现，与代码不符） |
| US-W2-3 | `ReportRequestItem{assertions[raw/passed/expected/actual], warnings, timing, body_snippet}`（无 headers，脱敏最小化设计） | [report/types.rs:71-107](../src/report/types.rs) | ✅ 通过（headers 缺席为有意设计） |
| US-W2-4 | exit 三值契约 + clap 自身 exit 2 | main.rs:17-27 注释锚 / binary_contract_test | ✅ 通过 |
| US-W2-5 | `ExecutionSnapshotFile` v1.0 / `RequestSnapshot.headers` pairs 保序（P0-T1）/ `timeout` serde default 向后兼容 / display_path 剥 cwd 跨机稳定 | [history/model.rs:37-58,190-200](../src/history/model.rs) / [contract.rs display_path](../src/report/contract.rs) | ✅ 通过（⚠️ 版本叙事 → F5） |
| US-W2-6 | manifest 隐私契约（不写变量值/Cookie/绝对路径）+ digests 消费语义 | [incident.rs:55-76](../src/history/incident.rs) 注释锚 / incident_bundle_test | ✅ 通过 |
| US-W2-7 | `HttpGenerator` 凭据模板化 / ai bootstrap 机械降级 | generate_integration_test / ai_bootstrap_test | ✅ 通过 |
| US-W3-1 | init 防覆盖 / mock Trie+变体 / diagnose 证书分级 | verify_features.sh 15 步 | ✅ 通过 |
| US-W3-2 | `@websocket`/SSE 剧本；快照无流式帧（model.rs 无帧模型） | debug_guide §9.1 边界声明 | ✅ 显式边界（F6 记录） |
| US-W3-3 | 四层级联 / cookie 按环境隔离落盘 | variable_integration_test / cookie_persistence_test | ✅ 通过 |
| US-W3-4 | manifest 静态预检 / env 三件套 / stdin 首用告警 | plugin_validate_test / §11 审计 S4 | ✅ 通过 |
| （跨切）web 批量失败视图 | `SuiteItemResult{name,method,url,status,success,error,source_line}`——**无断言明细** | [web/types.rs:142-153](../src/web/types.rs) | ⚠️ → F3 |
| （跨切）web 复现包/漂移入口 | 后端 `RunSuiteRequest.incident` 契约就绪、前端无开关；TUI/Web 无漂移入口 | D 节 scope-out | ⚠️ 显式不做（F6 记录） |

---

## 4. 发现的问题与修改建议

### F1（P1·W1）契约基线 id 以行号优先，文档编辑即全量噪音
**实证**：[contract.rs:59-65](../src/report/contract.rs) `entry_id` 优先 `source_line`（`路径#L行号`），`@name` 不参与。在请求上方加一行注释/说明文字 → 该请求所有断言 id 变化 → 基线 diff 呈现"全量 removed + 全量 new"，真实契约未变。**strict 门禁上线后该噪音会直接放大为红灯**。
**建议**：`entry_id` 改为**优先 `@name`**（文档内人定语义标识，移动/加行不漂移），无 name 退化现行为；属 strict PRD 的前置裁决，建议并入该 PRD 评审（新增 R 项）。

### F2（P1·W1）漂移信号机器不可读、不可阻断
**实证**：漂移仅 stderr（suite_presenter.rs:145 注释锚）；CLI 仅 `contract_baseline` 一旗标；JSON 报告无 contract 字段。
**建议**：已由 [contract-strict PRD](2026-11-29-contract-strict-prd.md) 承接（strict 退出码）。本次走查补充建议：PRD 评审时将「JSON 报告 `contract_drift` 摘要字段」从非目标升级为 R6 可选项——`ai triage`/CI 已消费 report.json，同链路复用零新增通道。

### F3（P2·W2）Web 批量失败视图缺断言明细
**实证**：[web/types.rs:142-153](../src/web/types.rs) `SuiteItemResult` 无 assertions/expected/actual——小赵画像在 web 上看一夜 50 红只能看到 error 字符串（断言失败通常 error=None），定位须跳 `GET /api/v1/history/{id}`。
**建议**：`SuiteItemResult` 增 `assertions: Vec<ReportAssertionItem>` 摘要（复用既有脱敏 DTO，零新增通道）；触碰 C3 维持区，按 wedge 纪律以"批量排障可用性缺陷"路径小改，建议与 F2 的 web incident 开关（WP-R8）同批裁决。

### F4（P2·台账）artifact_digests 的 11-23 勘误本身失实
**实证**：progress_summary 11-13 行的〔2026-11-23 勘误〕称"manifest `artifact_digests` 经 §11 审计实测在当前 src/ 无对应实现"；代码实证 WP-R6 已实现（[incident.rs:75](../src/history/incident.rs) 字段 + :147-176 写入 + :295 测试锚 + incident_bundle_test digest 契约）。
**建议**：对该勘误行做二次勘误（digests 已实现，勘误失实）；§11 审计取证若另有所指（如某消费面未接 digests 校验），应改写为具体指认而非全称否定。

### F5（P2·台账）快照 Schema 版本叙事与代码不一致
**实证**：progress 11-10 行写"Schema v2 兼容演进"；代码 [model.rs:198](../src/history/model.rs) `SNAPSHOT_SCHEMA_VERSION = "1.0"`（演进策略=只追加字段、破坏性变更才递增）。
**建议**：勘误 11-10 行表述为"v1.0 只追加演进"；"v2"若指计划中的破坏性升级，应表述为**计划**而非现状。

### F6（P3·边界记录，不做）
三条显式边界经走查确认自洽，维持登记不改：①流式帧不入快照（小王重放缺口为声明边界）；②TUI/Web 复现包与漂移入口（D 节 scope-out；web incident 后端就绪前端待需）；③`--no-history` 与 web 详情链互斥（web 无该旗标入口，理论边缘）。

### 走查通过项（无需动作）
exit 三值契约与 stderr 前缀鉴别；复现包 digest 验真闭环（staging 字节=发布字节）；`replay` 直接消费 bundle；`history export → replay` 闭环；`@capture` 逐条降级不污染；web 会话隔离（A1）；manifest 脱敏强制无开关；AstDocument v1.0 稳定契约；快照 `timeout` serde default 向后兼容；契约 id 的 cwd 剥离相对化 + 绝对路径显式 warn；web run block 响应头 pairs+lossy（本批修复）。

---

## 5. 覆盖度自检

画像 × W 柱矩阵：作者(W1✓/W2✓)、审阅者(W1✓/W2✓)、小赵(W2✓)、小张(W2✓)、AI 智能体(W2✓)、评估者(W3✓)、小王(W3✓边界声明)、插件作者(W1✓/W3✓)。**环境维度**：dev/test/CI 靶场均有故事；staging/灰度经 US-W2-5；生产平台日志聚合为显式不做（backlog #8）。**入口维度**：CLI 全覆盖、Web 覆盖（F3/F6 缺口已记）、TUI 的复现包/漂移入口为显式不做。无未声明的画像-场景空档。

---

## 6. 台账动作（本走查触发）

1. F1 已并入 [contract-gate-closure PRD](2026-11-29-contract-gate-closure-prd.md)（R1，id 稳定性为 strict 硬前置）。
2. F4/F5 两条台账勘误在 progress_summary 对应行补二次勘误标注（已完成）。
3. F3 已并入同 PRD R3（web 断言明细）；F2 的 JSON 字段建议列为同 PRD P2 延后项。
