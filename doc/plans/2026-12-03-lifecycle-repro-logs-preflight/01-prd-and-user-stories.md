# 01 - 产品 PRD：全生命周期调试复现、部署初始化与发布自动取证

- **状态**：`Accepted`（已同步 06 号走查 F-01–F-28 修正与 Q1–Q14 裁决；Q15–Q16 见 05）
- **日期**：2026-12-03
- **关联文档**：[总纲](./README.md) · [技术选型与架构](./02-architecture-and-tech-choices.md) · [测试方案](./03-test-plan-and-walkthrough.md) · [执行计划](./04-mvp-execution-plan.md) · [难点与疑惑点](./05-risks-open-questions-and-gaps.md) · [用户故事走查](./06-user-story-walkthrough.md) · [wedge-first 战略](../2026-11-25-wedge-first-refocus.md) · [development_standards §13/§14](../../dev/development_standards.md)
- **事实源分工**：本文件为**业务需求、数据分类契约与范围边界的唯一事实来源**，不记录开发进度（进度见 [`progress_summary.md`](../progress_summary.md)）。

---

## 一、背景与痛点（代码与现场实证）

RuPost `v0.5.1` 已夯实活文档验收（W1）与基础故障复现包（W2），但在真实研发团队的**调试 → 部署 → 发布**三阶段闭环中，仍存在 3 处关键断点：

1. **调试阶段断点（数据与场景复现难）**：
   - 现状实证：`src/history/incident.rs:36-44` 的复现包仅含 `manifest.json` / `report.json` / `snapshot.json` 三件静态快照；当故障依赖前置状态机（如“先建单→支付→发货”）或环境变量时，开发者拿到包后仍需手工还原 `.http` 调试脚本。
2. **部署阶段断点（环境预检与现场配置混杂）**：
   - 现状实证：`src/cli/commands/test.rs` 无独立预检入口与 `@seed` 阶段；`src/runner/engine/batch.rs:59-185` 仅有常规阶段 + `@teardown` Finally 阶段。团队被迫把“检查环境/硬件变量”“写环境与硬件配置”“跑验收测试”混写进普通 `.http` 或外围 `setup.sh`：
     - 缺硬件变量（如未提供 `device_sn`/`nic_ip`——与模板/变量上下文**严格区分大小写**，见 Q11；OS 环境里的 `DEVICE_SN` 不会自动折叠）时，默认模板替换会发出字面量 `{{device_sn}}` 污染现场系统；
     - 环境未就绪失败与业务接口回归失败混用同一退出码 `1`，CI/部署人员无法快速归因。
3. **发布阶段断点（回流开发机复现与日志割裂）**：
   - 现状实证：`src/cli/commands/replay.rs:1-31` 仅有 `file`/`--target`/`--verbose`/`--ignore-fields`/`--status-only`/`--explain`，**无关联 ID 自动注入，也无 `--log-source` / `--on-failure` 日志采集能力**；而 `src/runner/on_failure.rs:57-62` 仅在 `test` 阶段透传 `RUPOST_FAILED_URL/STATUS/TRACE_ID`，既不回收日志进复现包，也不做多行堆栈归组与 `--explain` 联动。

**第一性原理收敛**：三个阶段本质都在解决同一个问题——**「代码版本」已由 Git 确定化，而「环境前提 + 现场/业务数据态 + 失败服务端日志」仍是口口相传的易失状态**。本需求围绕同一套活文档与复现包，补齐「**前置（Preflight + Seed）→ 现场（Incident Bundle）→ 回流取证（Replay + 全日志源）**」闭环。

---

## 二、§13.1 威胁模型三问（PRD 强制段）

| 强制提问 | 事实回答与安全定级 |
| :--- | :--- |
| **1. 新增输入是什么？** | ① 日志源声明（CLI `--log-source`、用户 `~/.rupost/logs.toml`、项目 `rupost.toml [logs]`）；② 外部日志源返回的原始日志文本；③ 部署预检与现场配置文件（`rupost.toml [preflight]`、`--site-file`）；④ `# @seed` 阶段指令 |
| **2. 来自哪个信任通道？** | CLI 参数与用户目录配置 = **trusted**；仓库自带 `rupost.toml` 内的**全部**日志源声明（含 `cmd://`/`docker://`/`k8s://`/`plugin://` 及 `file://`/`http(s)://`，防 RCE/任意文件读/SSRF）与 `--site-file` 模板 = **untrusted**；外部日志源返回文本与 HTTP 响应 = **hostile**（可能含凭据、PII、ANSI 注入、数十 MB 洪泛） |
| **3. 是否离开进程边界？** | **是**——日志采集触发子进程（`docker`/`kubectl`/`cmd`/`plugin`）与 HTTP 查询，并落盘 `logs/` 与 `repro.http` 进复现包 → **强制附带安全设计段**（详述于 [`02-architecture-and-tech-choices.md §5`](./02-architecture-and-tech-choices.md)） |

---

## 三、部署与联调数据完整分类契约（MECE 八类矩阵）

真实部署现场中，大量静态种子数据已随数据库迁移更新，真正容易出错的是**环境/硬件现场配置、凭据、动态拓扑与状态机数据**。本产品将 HTTP 初始化与测试数据规范为 **A–H 八类**，所有设计、实现与测试必须对齐本表：

| 类别 | 典型样例 | 来源与生命周期 | RuPost HTTP 处理策略 | 正确校验方式 | 安全与清理红线 | MVP 归属 |
| :--- | :--- | :--- | :--- | :--- | :--- | :---: |
| **A · 静态基线种子** | 系统字典、默认角色、预置权限 | 随 DB migration 预置，全环境一致 | `# @seed ensure [<probe-url>]`：先 `GET` 探测（`PUT/PATCH` 默认同 URL，`POST` 须显式指定），2xx 跳过，仅 404 时补写 | 存在性断言（绝不覆盖已有基线） | 持久化留存 | **P0** |
| **B · 环境相关配置** | 回调域名、上游网关 URL、租户配额、Feature Flag | 随 `dev/staging/prod` 变化；`rupost.toml [environments.*]` + `.env` | `# @seed env`：幂等 `PUT`/`POST`（允许 `200/201/409`） | **回读比对**（`GET` 验证写入值生效） | 持久化留存 | **P0** |
| **C · 硬件 / 现场绑定** | 设备 SN、MAC/IP、串口/端口、摄像头 RTSP、GPU 卡号、站点 ID | **一机一配，严禁入 Git**；来自 `--site-file` 或 `--var` | `preflight` 强检必填 + 正则格式；`# @seed site` **自动强制 `strict_vars`**（缺变量 **exit 2**） | 写入 + 硬件在线/自检接口回验 | 未传变量禁止外发（0 脏请求）；分级脱敏：报告/快照保留现场值，`repro.http` 与日志附件模板化为 `{{device_sn}}` | **P0** |
| **D · 凭据 / 密钥 / 证书** | API Key、OAuth Secret、Webhook 密钥、mTLS 证书、硬件 License | 严禁入 Git；仅环境变量 / `0600` 凭据文件 / KMS | `# @seed secret`；`preflight` 检变量非空与证书有效期；捕获值入脱敏集 | **禁回读明文**——只验脱敏状态字段 / 摘要 / 探活连通 | **全出口强脱敏**（日志含 PII/报告/快照/`repro.http` 零明文） | **P0** |
| **E · 拓扑与动态绑定** | 建租户 → `tenant_id` → 建应用/角色 → 注册网关路由 | 强依赖上游动态返回 ID | `@seed` 内按 `@depends-on` 串行拓扑执行 + `@capture` 冻结广播给并行 worker | 下游绑定关系断言 | 留存；`--var-state` 文件 `0600` | **P0** |
| **F · 验收临时夹具** | 冒烟用户、测试订单、探测工单 | **仅存活于本次测试** | 带显式隔离标识（如 `rupost_smoke_`）在主测试创建 | 业务主断言 | **必须经 `@teardown` 清理**，不污染真实数据 | **P0** |
| **G · 大体积二进制 / 文件** | 模型权重、固件包、标定文件、模板包 | 本地/制品库大文件 | `preflight` 校验文件存在 + SHA-256；复现包仅录元信息与摘要 | 校验文件大小 / SHA-256 | 绝不把大二进制塞进 JSON 快照 | **P0 预检；multipart 上传 P1** |
| **H · 时效 / 状态机数据** | 限时优惠券、幂等键、需处于“已支付未发货”的中间态订单 | 瞬态/易过期，不可静态写死 | 通过前置推进链 + 动态宏即时构造；`repro.http` 按文件前缀闭包完整保留推进链 | 端到端状态流转断言 | 随场景复现即时重建 | **P0** |

---

## 四、用户故事（Stage 0 合规 · GWT）

> 7 类用户画像（开发/QA/现场与 Windows 实施/SRE/安全/验收者/插件作者）与 12 阶段全旅程完整 22 条 User Story 见唯一事实来源 **[`06-user-story-walkthrough.md §2–§3`](./06-user-story-walkthrough.md)**（US-01–US-22）；下方为核心闭环摘要：

### 4.1 发布阶段：开发环境一键复现 + 全日志源自动取证（详见 US-09–US-15）
* **US-12 · 精准关联取证（同环境/无状态对比）**：**Given** 发布环境验收失败并产出 `--incident-out ./inc`；**When** 开发者在本地执行 `rupost replay ./inc --target http://127.0.0.1:8080 -e dev --log-source file:///tmp/app.log --explain`；**Then** 先校验 `artifact_digests`（篡改 exit 2），被脱敏的 `[REDACTED]` 凭据从 `-e dev` 回填（缺失则发请求前 exit 2），每条重放注入独立 `X-Request-Id`，失败时自动拉回对应完整多行异常堆栈（脱敏截断），同屏高亮输出并注入 `--explain` 给出根因建议，原失败退出码 `1` 不变。
* **US-13 · 无 ID 自动时间窗回退**：**Given** 目标老服务未打印 `X-Request-Id`，且 `[logs] time_window_slack_secs` 缺省为 **2**（可在 `rupost.toml` / `~/.rupost/logs.toml` 覆盖；P1 起可用 CLI 覆盖）；**When** 触发自动取日志；**Then** 0 命中时自动回退至 `[start-slack, end+slack]` + path/ERROR 过滤，并显式标注 `MatchMode: TimeWindowPath`（并行下额外提示并发混杂），不伪装精确命中。
* **US-01 / US-19 · 异构日志源统一接入与自检**：**Given** 团队使用本地文件、Docker、K8s、Loki/ES 或私有云日志平台；**When** 通过 `--log-source`、配置或 `plugin://` 切换源；**Then** 无需改业务测试文件即可以同一格式拿到脱敏堆栈；插件注册表显式声明 `log_source` 能力隔离请求插件。

### 4.2 部署阶段：环境完备性门禁 + HTTP 现场/硬件初始化（详见 US-02–US-08, US-21）
* **US-03 · 环境/硬件未就绪快速阻断**：**Given** `rupost.toml` 配置了 `[preflight]`（含必选环境变量、硬件 IP/SN 正则、固件 SHA-256 与依赖健康探针）；**When** 现场缺少 `device_sn` 或 IP 格式非法并执行 `rupost preflight -e site --site-file site-hw.env`；**Then** 一次性输出全部精确缺失/不合法清单并立即 **exit 2**，不进入后续任何写入或业务测试。
* **US-06 · 现场配置幂等写入与防脏写**：**Given** 部署目录含 `@seed ensure/env/site/secret` 与业务验收用例；**When** 执行 `rupost t deploy/ --site-file site-hw.env --seed-only` 连跑两次；**Then** 首次按序完成配置与回读校验，二次重跑幂等全绿；若省略 `--site-file` 直接跑 `@seed site`，在发出第一个 HTTP 请求前即因未解析变量被拦截（**0 脏请求，exit 2**）。
* **US-07 · 种子产物跨并行传播与临时数据零残留**：**Given** `--mode parallel` 多文件部署验收；**When** `@seed` 创建租户捕获 `tenant_id`、主测试创建 F 类冒烟订单（即使主测试失败）；**Then** 所有并行主测试均可读到 `tenant_id`，且结束时 `@teardown` 清理 F 类订单无残留。

### 4.3 调试与验收阶段：跨环境状态复现与云电脑走查（详见 US-14, US-16–US-18, US-20, US-22）
* **US-14 · 跨环境复现包自包含调试脚本**：**Given** 30 条请求的套件第 18 条（依赖前面 H 类状态推进）触发 500；**When** 运行 `--incident-out ./inc`；**Then** 自动生成脱敏 `repro.http`（文件前缀闭包 + `@depends-on` 上游非 teardown 请求 + 顶部 `# Variables:` 契约头）与 `logs/` 附件，全部写入 `artifact_digests`；在全新环境运行 `rupost t ./inc/repro.http -e dev` 重新建单推进并复现 500；全目录扫描 D 类密钥（含 seed 捕获新密钥）与日志 PII **0 命中**。
* **US-20 · 云电脑发布包零源码验收**：**Given** 一台无 Rust/源码的干净云电脑，仅下载 Release 二进制与独立走查包；**When** 运行 `python3 run_walkthrough.py --bin /path/to/rupost`；**Then** 自动跑完安装、历史 KI 回归、部署、调试、发布取证与安全边界全量场景，输出结构化 Markdown + JSON 验收报告。

---

## 五、需求清单（R1–R14）

| # | 需求描述 | 优先级 | 里程碑 | 验收标准 | 确定性兜底 |
| :--- | :--- | :---: | :---: | :--- | :---: |
| **R1** | 关联键**按需**注入与回读（对齐 Q1-A）：仅当 `replay` **或** 开启 `--log-source` / `--incident-out` 时，在插件管线前注入独立 `X-Request-Id`（可用 `--no-trace-inject` 强制关闭）；`trace_id` 提取 `traceparent`/`x-trace-id`，`request_id` 提取 `x-request-id` > 注入值；记录 `started_at`/`ended_at` 落盘 `ExecutionSnapshotEntry` | P0 | M0 | 无上述旗标时存量请求头/签名零变化；有旗标时单测锁注入时机与提取优先级；旧快照零破坏 | 是 |
| **R2** | 核心日志管道 `src/logs/`：统一 `LogQuery`（无派生 `since_secs`）/`LogFetchResult`（含 `LogFetchStatus` 三态与 `LogEvent` 时间戳）、多行堆栈归组（含 CRI）、两级过滤（精确 ID → 时间窗回退 + 并行提示）、`RedactionPolicy` + `mask_pii` 脱敏、ANSI 剥离、200 行/64KB 截断 | P0 | M0 | `tests/log_correlator_test.rs` 全绿 + 反假守护变异必红 | 是 |
| **R3** | 全日志源三层适配器：Tier 1（`file://` 逆向 Seek + 轮转、`http(s)://` 含 Loki/ES 预设 + 延迟退避）、Tier 2（`docker://`/`compose://`/`k8s://` 纯 `argv` 相对时间窗 + 跨平台 `cmd://`）、Tier 3（`plugin://` Stdio IPC + `capabilities` 隔离 + 三态返回） | P0 | M0 | `tests/log_sources_adapter_test.rs` 全绿；字符白名单拒注入；10s `ProcessGroupGuard` 强杀；单次预算默认 5 条防雪崩 | 是 |
| **R4** | 日志源信任隔离（§13）：仓库 `rupost.toml` 内**全部**日志源默认禁用，须 `--allow-project-log-sources`；优先级 CLI > `~/.rupost/logs.toml` > 项目配置；HTTP 源仅允许 `env:` 凭据；日志抓取失败不掩盖原退出码 | P0 | M0 | 哨兵文件安全测试（未授权 0 执行，含 `file://`/`http://`）；明文密钥配置拒绝；日志失败保持 exit 1 | 是 |
| **R5a** | 公共日志采集参数 `LogCollectArgs`（`--log-source` / `--log-wait-ms` / `--max-log-fetches` / `--allow-project-log-sources` / `--no-trace-inject`）供 `test` 与 `replay` 共用 | P0 | M0 | 参数复用无重复定义；配置期源错误 exit 2 | 是 |
| **R5b** | `replay` 升级：`open_incident_bundle` 校验目录/digest、`--env`/`--var` 优先按 `redacted_var_hints` 回填 `[REDACTED]`（缺失 exit 2 且前置依赖条目引导至 `repro.http`）、自动取证、`--explain` 注入受限预算日志摘要（`rupost-ai` `FailureContext`）、写请求跨环境提示 | P0 | M0 | `tests/e2e_debug_deploy_release_loop_test.rs` 全绿；规则版/AI 版均消费日志栈 | 是 |
| **R5c** | `test` 接入 `LogCollectArgs`：失败时同屏渲染关联堆栈，并在开启 `--incident-out` 时采集写入 `logs/` | P0 | M0 | `test --log-source --incident-out` 集成测试绿 | 是 |
| **R6** | `rupost preflight` 子命令与 `[preflight]` / `[preflight.env.<name>]` 配置：检合并后变量（严格区分大小写 + 近似大小写诊断提示）、正则、文件 SHA-256、证书有效期、HTTP/TCP 探活；支持 `--site-file` 与 `--format json`（`PreflightReport`）；任一失败 **exit 2** | P0 | M1 | `tests/preflight_and_seed_test.rs` 覆盖 B/C/D/G 失败 exit 2、大小写提示与通过 exit 0；`rupost t --preflight` 串联短路 | 是 |
| **R7** | `# @seed [ensure [<probe-url>] \| env \| site \| secret]` 解析与三阶段调度：静态检“seed 不引用非 seed 捕获变量”；`ExecutionPhase` 区分阶段；Seed 串行屏障先于主测试并冻结广播产物；`Site` 预渲染缺变量直接 **exit 2**；`Secret` 捕获值入脱敏集；支持 `--seed-only`/`--skip-seed`/`--seed-filter` | P0 | M1 | A–H 八类数据集成测试全绿；并行广播测试绿；`@seed` 默认不污染 `--contract-baseline` | 是 |
| **R8** | `--incident-out` 升级（向后兼容 v1.0）：**仅运行失败时**创建目录（全绿保持现状：提示且不落盘）；`IncidentExtras` 注入脱敏 `repro.http`（默认生成，文件前缀闭包 + `# Variables:` 契约头，严禁复制原始 `.http`/`.md`）与可选 `logs/<file_seq>-<req_seq>-<src>.log`（**仅当本次运行开启了 `--log-source` 且该失败条目实际抓取时**；manifest `LogArtifact` 关联到请求）；`artifacts` 数组仍严格三件套，新文件走可选字段；全部新文件纳入 `artifact_digests` 并由 `open_incident_bundle` 消费验真 | P0 | M2 | 全绿 0 目录；失败包 digest 异构复算绿；无 `--log-source` 时仍有 `repro.http` 且无 `logs/`；篡改/缺件 exit 2；0 明文密钥/PII；空目录 `repro.http` 复现成功 | 是 |
| **R9** | 云电脑 Agent 通用走查包（`tests_e2e/walkthrough/`）：`AGENT_PROMPT.md` + `WALKTHROUGH_GUIDE.md` + 零依赖自托管离线靶场 `mock_target_server.py` + A–H 全套数据集（W01–W23 + E01–E04），供 Grok Bot/任意 AI Agent 实测并由 `tests_e2e/` pytest 复用防腐烂 | P0 | Phase 0 → M2 | 干净目录仅靠 Release 二进制 + 任意 Agent 跑通全量场景出证据报告；`pytest tests_e2e` 绿 | 是 |
| **R10** | 录制取日志配方固化：`rupost logs capture --name <n> --sample-id <id> -- <cmd>` 试跑验真 + 自动泛化占位符 + 脱敏体检落 `~/.rupost/logs.toml` | P1 | P1 | 试跑成功落盘、泛化单测绿、含明文 token 告警 | 是 |
| **R11** | 调试会话划界与 HAR 批量导入：`--session <name>` 标记 `history.jsonl` + `generate --session`；补齐 `rupost import har`；`repro.http` 最小化剪枝 | P1 | P1 | 会话过滤单测 + HAR 往返生成脱敏 `.http` 集成测试绿 | 是 |
| **R12** | G 类大文件 `multipart/form-data` 上传（`@file:` 语法 + SHA-256 摘要入快照） | P2 | Backlog | 待真实部署需求信号后独立立项 | — |
| **R13** | 日志源自检入口：`rupost logs query --source <name\|uri> [--request-id ID] [--since 5m] [--grep PAT]` | P0 | M0 | 不依赖接口失败直接验通日志源连通与解析；配置错 exit 2 | 是 |
| **R14** | 写入前预览：`--dry-run`（配合 `--seed-only` 或全量）渲染打印脱敏后请求，0 外发 exit 0 | P0 | M1 | Mock 收到 0 请求；未解析变量高亮/按契约阻断 | 是 |

---

## 六、非目标（显式裁剪，防范围蔓延）

1. **不做云厂商原生 SDK 集成**（阿里云 SLS / 腾讯云 CLS / Datadog / Splunk SDK）：一律通过 Tier 2 `cmd://` 或 Tier 3 `plugin://` 承载，保核心二进制 ≤20MB 与零外包维护债。
2. **不做 HTTPS MITM 代理抓包**（`rupost record --port`）：沿用 2026-10-27 裁决，与 Charles/Reqable/mitmproxy 互补，浏览器调试走 HAR 导入。
3. **不做交互式终端 PTY / SSH 录屏回放**：探索性命令噪音大、TTY 易挂死且有录密风险，以 R10 单条命令捕获泛化替代。
4. **不做数据库直连 SQL/Redis 灌数引擎**：部署初始化优先 HTTP 协议；极少数非 HTTP 动作由外部部署流水线或命令插件承担。
5. **不做完整 JQ 表达式引擎**：`http(s)://` 日志提取仅支持常见点路径与数组展平，复杂转换走插件。
6. **不做 TUI/Web 新可视化配置页**（MVP 阶段）：先在 CLI + 云电脑走查包验证全部假设，有真实信号再评估 UI 入口。
7. **不新增第四个进程退出码**：严格复用 `0`（成功）/ `1`（测试或请求失败）/ `2`（环境预检/输入/契约工件错误）。管道提前关闭（`| head`）仍走既有 broken-pipe 守卫（Unix 常见 141），**不计入**业务三值契约、也不引入“第四业务退出码”。
8. **不做 `@seed` 补偿/回滚 DSL**（如 `# @seed rollback`）：半成功脏态靠幂等写法（ensure/PUT upsert）+ 连跑两次验收消化；复杂补偿留在外部流水线（对齐 D6）。
9. **不做对既有非 Site `strict_vars` 失败退出码的重分类**：仅 `SeedKind::Site` 预渲染未解析与 `preflight`/`SeedInputError`/`PreflightFailed`/`配置期 LogSourceError`/`IncidentBundleError` 等走 exit 2；普通 `--strict-vars` 业务路径保持现网行为，避免无声破坏 CI。
10. **不把 `logs/` 附件当作 `--incident-out` 的硬依赖**：无 `--log-source` 时仍应产出脱敏 `repro.http` + 三件套；日志是增强取证，不是复现包成立条件。
11. **MVP 不扩展 Web/`rupost web` 复现包路径到新日志字段消费**：Web 侧继续走现有 `create_incident_bundle`；新 `IncidentExtras` 由 CLI `suite_presenter` 注入即可（Web 对齐单独立项）。

---

## 七、非功能需求与成功指标（Stage 0 补齐）

| 类别 | 指标 | 度量方式 | MVP 门槛 |
| :--- | :--- | :--- | :--- |
| 体积 | Release 单文件（默认 features） | `stat -f%z` / CI artifact size | **相对 v0.5.1 基线净增 ≤ 1.5MB**，且绝对值 ≤20MB（止损：超限则砍 Tier 2 预设字符串或推迟插件桥） |
| 时延 | 单次远程日志抓取 | 走查 W15/W17 + 单测超时 | 默认 **10s** 强杀；批量失败额外日志耗时有 `--max-log-fetches` 预算 |
| 安全 | 复现包 / 报告 / 日志附件 | Python 异构扫描 + 哨兵文件 | D 类密钥与常见 PII **0 明文**；未授权仓库日志源 **0 执行/0 读/0 请求** |
| 兼容 | Incident schema 1.0 | 旧 `manifest.json` 反序列化 + `artifacts` 仍为 3 元素 | 旧包可被新 `open_incident_bundle` 校验；新可选字段缺省为空 |
| 闭环 | H1/H2/H3（见 04） | 真实项目抽样 | TTFD < 2min；缺项拦截 100% exit 2；跨环境复现 ≥85% |

---

## 八、术语 SSOT（防跨文件漂移）

| 术语 | 权威含义 | 禁止混用 |
| :--- | :--- | :--- |
| `# Variables:` | `HttpGenerator` 既有契约头，列出复现所需变量名 | 不得另造 `# Required Vars` |
| 按需注入（Q1-A） | 仅 `replay` 或 `--log-source` / `--incident-out` 触发 `X-Request-Id` 注入 | 不得写成“所有 test 默认注入” |
| `artifacts` 三件套 | `manifest.json` / `report.json` / `snapshot.json` | `repro.http` / `logs/*` 走 `repro_file` / `log_artifacts`，不塞进 `artifacts` 数组 |
| 变量大小写（Q11-C） | 合并后的 RuPost 变量上下文，严格区分大小写；仅诊断提示近似键 | 不得对 `--site-file` 隐式 lower-case |
| 业务退出码 | `0` / `1` / `2` | 141 等信号退出仅作管道守卫说明，不作产品第四码 |
| `session_plaintext`（Q13） | 本机 `history.jsonl` 默认保留当日明文会话值；安全靠 0600/ACL + gitignore 告警 + 环境分级改 `redacted` | 不得把 history 当作跨人/跨环境交接格式（交接只认 incident） |
| `time_window_slack_secs`（Q14） | 时间窗回退两侧松弛秒数，**配置项默认 2**；M0 只读配置，P1 再挂 CLI | 不得在过滤逻辑里散落魔法数 `2`；不得 M0 就强制人人学新 CLI 旗标 |
