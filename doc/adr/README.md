# RuPost 架构决策记录总库（Architecture Decision Records, ADR）

> **定位**：本目录仅保存 RuPost 长期有效的**方案设计与架构决定**（Context / Decision / Consequences），**不保存**进度状态、待办台账或临时实施清单（待办统一走 GitHub Issues，工程红线见 `doc/dev/development_standards.md`）。

---

## ADR 总览索引

| 编号 | 决策主题 | 状态 | 核心结论一句话 |
| :---: | :--- | :---: | :--- |
| [ADR-001](#adr-001-产品定位差异化壁垒与-scope-out-红线) | 产品定位与 Scope-Out 红线 | `Accepted` | 面向代码库的本地优先 API 活文档验证与故障复现工具；拒绝云 SaaS / 重型 GUI / 自建压测 / 协议泛化 |
| [ADR-002](#adr-002-clean-micro-kernel-分层架构与纯函数领域边界) | Clean Micro-Kernel 分层与纯函数域 | `Accepted` | `cli`/`tui`/`web` 为纯适配器，核心引擎零感知宿主；`tests/architecture_fitness_test.rs` 静态守卫模块依赖边 |
| [ADR-003](#adr-003-http-与-md-双载体职责契约废弃内联快照蓝图) | `.http` / `.md` 双载体契约 | `Accepted` | `.md` 承载设计活文档，`.http` 承载可执行回归；废弃早期 `# @spec-route` 内联快照蓝图，改用 `--contract-baseline` 门禁 |
| [ADR-004](#adr-004-stdio-ipc-插件-spi-与-rupost-ast-桥否决-wasm-与运行时脚本) | Stdio IPC 插件 SPI 与 AST 桥 | `Accepted` | 采用 Stdio JSON IPC + TOFU 目录信任 + `rupost ast` 只读桥；明确否决 WASM 沙箱与 Rhai 运行时脚本 |
| [ADR-005](#adr-005-故障复现包-schema-v10-与-fail-closed-脱敏引擎) | 复现包 Schema v1.0 与脱敏引擎 | `Accepted` | Schema v1.0 仅允许只追加演进；脱敏优先级 `@sensitive > extra_keys > 硬键(不可豁免) > 豁免 > 子串`，三出口同策略 |
| [ADR-006](#adr-006-三值退出码契约0--1--2与错误变体棘轮) | 三值退出码与错误治理棘轮 | `Accepted` | 严格维持 `0`（成功）/ `1`（测试/比对失败）/ `2`（配置/参数/解析/工件/预检错误），永不扩第四值 |
| [ADR-007](#adr-007-本地单用户威胁模型与默认拒绝default-deny信任边界) | 威胁模型与默认拒绝信任边界 | `Accepted` | 仅对齐「本地单用户 + 浏览器页面攻击者 + 恶意仓库克隆」；仓库内插件/日志源一律默认拒执，子进程 `env_clear()` |
| [ADR-008](#adr-008-零外部-sdk-三层日志取证管道与按需追踪注入q1-a) | 三层零 SDK 日志取证与 Q1-A 注入 | `Accepted` | 原生 `file://`/`http(s)://` + 纯 `argv` CLI 预设 + `plugin://`；仅 `replay` 或开启日志/复现包时注入 `X-Request-Id` |
| [ADR-009](#adr-009-部署预检-preflight-与-seed-三阶段屏障调度) | 部署预检与 `@seed` 三阶段屏障 | `Accepted` | `preflight` 仅守 API 与现场输入前提（不做 Goss/Ansible）；`@seed` 串行屏障后冻结变量与 Cookie 广播至并行 Worker |
| [ADR-010](#adr-010-确定性基线与创作期-ai-增强否决运行期-ai-决策) | 确定性基线与创作期 AI | `Accepted` | 运行期零 AI 决策；AI 仅作用于创作/归因/分诊增强层，无 Key 自动降级为确定性规则基线且退出码不变 |
| [ADR-011](#adr-011-断言-dsl-治理封顶与-contains-缺席满足语义) | 断言 DSL 治理与否定族封顶 | `Accepted` | 否定运算符永久封顶于 `!exists` / `!contains`，不做通用 `not(...)`；所有运算符载入期预检，非法即 `exit 2` |
| [ADR-012](#adr-012-薄-agent-r0-cli-契约否决厚-agent-平台) | 薄 Agent R0 契约 | `Accepted` | 保持薄 CLI 契约（紧凑 JSON / 有界截断 / 明确错误码），否决 plan/apply、策略文件、Landlock、MCP×10 |
| [ADR-013](#adr-013-rfc-7230-多值-header-ssotlossy-utf-8-与单二进制分发) | 单包、可选 slim/full 单二进制、多值头与 UTF-8 保真 | `Accepted` | 单包 + rustls；默认 `cli-core` slim、发布 `full` 单二进制；多值 Header 收口 `src/http/` SSOT，非 UTF-8 统一 lossy 解码 |
| [ADR-014](#adr-014-web-工作台源文件文本层编辑与四层可插拔架构) | Web 工作台定位与可插拔架构 | `Accepted` | Web 定位为执行结果消费与源文件文本编辑协作面（非网页版 Postman），`/save` 强制 AST 可执行门禁 |
| [ADR-015](#adr-015-新产品特性默认落-cli-核心与-tuiweb-停增) | CLI 优先与 TUI/Web 停增 | `Accepted` | 新产品能力默认只进 CLI 核心；TUI/Web 仅复用 lib 端口或修正确性；features=`cli-core`/`tui`/`web`/`ai`/`full` 分层门禁 |

---

## 决策正文

### ADR-001：产品定位、差异化壁垒与 Scope-Out 红线
- **状态**：`Accepted`（整合自 `wedge-first-refocus` 及原 `doc/competition/` 9 份竞品分析）
- **背景**：API 工具在重型 GUI（Postman/Bruno）与纯文本脚本（Hurl）赛道已是红海，但在「文件驱动 API 测试」「可观测性取证（Tracetest/Keploy）」「私有化部署预检（Replicated Troubleshoot/Goss）」三大赛道交界处存在真空。
- **决策**：
  1. **定位**：面向代码库的、本地优先的 API 活文档验证与故障复现工具。
  2. **四大核心壁垒**：① `.md`/`.http` 活文档 + 契约漂移门禁 + 同源 Mock；② 失败移交包（SHA-256 验真 + 脱敏快照 + 关联堆栈 + 可执行 `repro.http`）；③ 无需 OTel/eBPF 的零侵入三层日志取证；④ A–H 现场部署预检与 `@seed` 防脏写机制。
  3. **明确不做（Scope-Out）**：账号/云同步/监控 SaaS、重型 GUI Collection 对等、自建压测引擎（`@bench`）、GraphQL/gRPC 原生协议、HTTPS MITM 抓包、云厂商日志 SDK、宿主机级运维巡检（不做第二个 Goss/Ansible）。OpenAPI 互操作与 k6 导出交由社区插件通过 `rupost ast` 桥承接。
- **影响**：所有新特性必须能映射到活文档验收（W1）或失败可移交（W2）主线，防止范围蔓延。

### ADR-002：Clean Micro-Kernel 分层架构与纯函数领域边界
- **状态**：`Accepted`（整合自 `architecture_review_2026-11.md`、`url_resolution_and_cli_parsing.md` 与解耦实践）
- **背景**：早期 `cli.rs`、`executor.rs` 耦合参数解析、URL 拼接与执行态状态，难以单测且易产生跨层循环依赖。
- **决策**：
  1. `cli/`、`tui/`、`web/` 严格作为外层适配器（Adapter），禁止承载核心业务规则。
  2. 领域层（`parser`、`variable`、`assertion`、`http`、`security`、`logs`、`preflight`）零感知宿主环境，禁止直接读取全局 `std::env::var` 或硬编码 `.rupost` 路径，依赖一律通过参数/配置注入。
  3. `src/cli/parser.rs`（httpie/curl 参数解析）与 `src/runner/url.rs`（分层 URL 拼接与本地快捷键展开）保持无状态纯函数组件。
  4. 所有模块间允许依赖边与生产文件行数棘轮由 `tests/architecture_fitness_test.rs` 强制守护。
- **影响**：CLI/TUI/Web 三端同源（共用 `WorkspaceConfig` 快照），单元测试无需构造重型执行器桩。

### ADR-003：`.http` 与 `.md` 双载体职责契约（废弃内联快照蓝图）
- **状态**：`Accepted`（正式废弃早期 `@extends-spec` / `# @spec-route` 内联快照蓝图）
- **背景**：早期蓝图（2026-10）曾设想通过 `@extends-spec` 与 `# @spec-route` 注释把 `.md` 契约编译内联进 `.http` 头部并裁剪分发，实现复杂度高且易引入第二套 DSL。
- **决策**：
  1. 维持 `.md`（面向评审与文档的活文档）与 `.http`（面向通用 IDE/CLI 回归的可执行用例）双载体直接执行。
  2. 契约防漂移统一采用 `--contract-baseline` + `--contract-strict` 确定性基线门禁（`entry_id` 优先 `路径@name`，仅 `removed > 0 || newly_broken > 0` 拦截，拦截时跳过基线写回防静默吸收）。
  3. 正式废弃 `@extends-spec`、`# @spec-route` 内联快照与 `MockGeneratorPlugin` 草案。
- **影响**：保持 `.http` 100% 兼容主流 IDE 插件，契约门禁与测试套件共用同一执行器。

### ADR-004：Stdio IPC 插件 SPI 与 `rupost ast` 桥（否决 WASM 与运行时脚本）
- **状态**：`Accepted`（插件架构说明见 [`doc/architecture/features/plugin_and_extensibility.md`](../architecture/features/plugin_and_extensibility.md)）
- **背景**：调研阶段曾评估 7 篇 WASM 沙箱方案与 Rhai 嵌入式脚本方案，均带来重型依赖、调试困难与语言绑定问题。社区生态仍仅有官方样板（见 [`doc/community-plugins.md`](../community-plugins.md)），继续扩协议面只会抬高维护税。
- **决策**：
  1. 插件采用 **Stdio JSON IPC v1.0**（`Prepare / Transform / Sign / PostResponse / OnFailure` 五阶段 + `log_source` 能力声明），配合静态 `manifest` 与目录级 TOFU 指纹信任；严守**时延纯净度铁律**（插件进程耗时严禁计入 HTTP `duration`/`ttfb`）。
  2. 第三方格式转换（OpenAPI、k6 等）通过只读 **`rupost ast`**（`AstDocument v1.0` + `RUPOST_BIN` 环境变量注入）以命令插件形态承接，核心不建 `import/export` 管线插件接口。
  3. 正式否决 WASM 运行时与 Rhai 脚本引擎。
  4. **SPI 广度冻结（2026-12）**：在出现明确外部用户需求前，**不新增**管线阶段、协议字段或第二套插件运行时；`plugin/` 大文件拆分仅服务于可维护性，不服务于新能力。社区索引保持诚实「仅官方样板」。
- **影响**：任意语言均可编写插件，核心二进制保持轻量且版本漂移为零；贡献者默认把精力放在活文档验收与复现包主楔子，而非扩 SPI。

### ADR-005：故障复现包 Schema v1.0 与 Fail-Closed 脱敏引擎
- **状态**：`Accepted`（整合自 `executed_plans_digest.md §2.1/§11` 与 `02-architecture-and-tech-choices.md §4`）
- **背景**：故障移交需同时满足“开发机一键复现”与“跨人/工单零凭据、零 PII 泄漏”。
- **决策**：
  1. **Schema v1.0 兼容纪律**：`ExecutionSnapshotFile`、`IncidentManifest`、`JsonTestReport` 长期维持 `schema_version = "1.0"`，新增字段一律 `#[serde(default, skip_serializing_if = ...)]` 只追加演进。
  2. **复现包防线与重放语义分工**：`--incident-out` 仅在存在失败时创建、拒绝覆盖已有目录/软链、强制 `masking = "secrets"`（不可关闭）、绝不复制原始 `.http`/`.md`；消费端 `open_incident_bundle` 逐件核验 `artifact_digests`（SHA-256 缺失/不匹配一律 `exit 2` 拒跑）；未回填 `[REDACTED]` 拒绝外发（`exit 2`）。`rupost replay` 专注快照基线 Diff（`baseline(snapshot)` vs `target`），**验证修复统一走 `rupost t ./inc/repro.http`**（#26 拍板）；`--save-snapshot` 与 `history.jsonl` 采用统一可配置落盘机制（配置项控制默认脱敏/明文，CLI 旗标可覆盖，文件权限 `0600`，#30 拍板）。
  3. **脱敏判定优先级（SSOT）**：`@sensitive` > 配置 `extra_keys` > 内置硬键 `EXACT`（`authorization`/`cookie` 等 8 键，**永不可豁免**）> 豁免层（`@no-redact`/`ignore_keys` 仅作用于模糊子串层）> 内置 `SUBSTRINGS` > 不敏感；Header / URL Query / Body / 失败片段 / 日志出口统一复用 `RedactionPolicy` + `mask_pii` + `mask_inline_secrets`。
- **影响**：实现“默认安全失败（fail-closed）”，跨团队交接复现包与本机 `history.jsonl`（默认 `session_plaintext` + `0600` 权限，支持切换 `redacted`）职责清晰分离。

### ADR-006：三值退出码契约（`0 / 1 / 2`）与错误变体棘轮
- **状态**：`Accepted`
- **背景**：CI 流水线与脚本需要明确区分“业务断言失败”与“工具/配置/解析/工件故障”。
- **决策**：
  1. 严格维持三值退出码：`0` 全部通过；`1` 测试断言/快照比对/契约严格门禁失败；`2` CLI 参数错、文件解析错、空扫描、`preflight` 不通过、`@seed site` 缺变量、配置期日志源错、复现包/基线工件 I/O 错。**明确不扩展第四业务退出码**（通过 stderr 前缀区分 `exit 2` 来源）。
  2. `RupostError::Other(String)` 与 `Result<_, String>` 受棘轮上限管控（只减不增），新领域错误必须定义强类型变体。
- **影响**：CI 判读稳定一致——`exit 2` 立即判定为配置/环境问题而非业务回归。

### ADR-007：本地单用户威胁模型与默认拒绝（Default-Deny）信任边界
- **状态**：`Accepted`（执行细则见 [`doc/dev/development_standards.md`](../dev/development_standards.md) §13）
- **背景**：克隆不可信仓库或本地开启 Web 工作台时，面临仓库 RCE、任意文件读取、内网 SSRF 与 localhost CSRF / DNS Rebinding 威胁。
- **决策**：
  1. 威胁模型边界定稿为「本地单用户 + 浏览器网页攻击者 + 恶意仓库克隆」；多用户/远程托管服务明确超界。
  2. 仓库内配置（`rupost.toml`）中的项目插件与日志源**默认全部禁用**，必须显式传 CLI 授权旗标（`--allow-project-plugins` / `--allow-project-log-sources`）；用户级 `~/.rupost/logs.toml` 属受信任配置。
  3. `cmd://`、`plugin://`、`--on-failure` 子进程默认 `env_clear()` 仅透传最小系统白名单 + `RUPOST_*` + 显式 `pass_env`，并强制受 `ProcessGroupGuard`（超时强杀进程组 + 输出字节上限）保护。
  4. Web 工作台保持 RFC 9112 Default-Deny HostGuard、PathSandbox、readonly 403 守卫、Mock 仅绑 `127.0.0.1` 与 WS 桥连接上限（64）。
- **影响**：克隆任意第三方仓库执行 `rupost t` 不会静默触发本机命令执行或内网探测。

### ADR-008：零外部 SDK 三层日志取证管道与按需追踪注入（Q1-A）
- **状态**：`Accepted`（详细接口冻结见 `02-architecture-and-tech-choices.md §2`）
- **背景**：多数中小团队与离线/私有化现场既无全链路 OTel，也无法启用 eBPF 录制，但需要在单次请求失败时快速捞取对应服务端堆栈。
- **决策**：
  1. **三层微内核（0 新增三方 Crate）**：Tier 1 原生 `file://`（尾部逆向 Seek + 轮转回退）与 `http(s)://`（Loki/ES/自定义模板 + 异步退避）；Tier 2 纯 `argv` 预设 `docker://`/`compose://`/`k8s://`/`cmd://`（字符白名单防注入）；Tier 3 `plugin://`（强制二次脱敏）。
  2. **按需注入（Q1-A）**：仅 `replay` 或开启 `--log-source`/`--incident-out` 时在插件管线前注入 `X-Request-Id`（尊重用户显式声明）；`correlate.rs` 执行 CRI 多行堆栈归组 + 两级过滤（精确关联 ID → 时间窗+路径/错误标记）+ 默认单次运行前 5 条失败预算 + 64KB/200 行硬截断。
- **影响**：以零新增依赖覆盖 80% 常见日志源开箱即用与 100% 私有源可扩展，同时防止批量失败引发日志源雪崩。

### ADR-009：部署预检 `preflight` 与 `@seed` 三阶段屏障调度
- **状态**：`Accepted`（详细接口冻结见 `02-architecture-and-tech-choices.md §3`）
- **背景**：现场部署常因硬件参数漏填、证书临期或依赖接口未初始化导致脏写与误报。
- **决策**：
  1. `preflight` 仅校验 API 契约与现场输入前提（必填变量、正则、文件 SHA-256〔相对发现的 `rupost.toml` 父目录〕、TCP/HTTP 探活、TLS 证书剩余天数），任意不满足即 `exit 2` 短路，零业务请求外发。
  2. `BatchExecutor` 实行三阶段调度：**Stage 1 Seed Barrier（串行）→ Stage 2 Main（串行/并行）→ Stage 3 Teardown（finally）**。
  3. `SeedKind::Site` 在执行前预渲染强检未解析变量（命中 `exit 2`）；`ensure` 探活完整继承原请求 headers/plugins/timeout；Seed 成功后同时冻结 `@capture` 变量与 Cookie Store 快照（`initial_cookie_state`）广播给并行 Worker。
- **影响**：杜绝未解析占位符脏写现场设备，保证并行套件稳定共享初始化会话态。

### ADR-010：确定性基线与创作期 AI 增强（否决运行期 AI 决策）
- **状态**：`Accepted`
- **背景**：早期愿景曾设想运行期 `@ai_assert`，会破坏 CI 确定性、引入延迟成本与不可复现抖动。
- **决策**：
  1. 测试成败 100% 由确定性断言决定，**运行期严禁引入 AI 判定**。
  2. AI 仅作为创作期（`ai assert`/`ai bootstrap`）与只读分析期（`--explain`/`ai triage`）增强层；所有 AI 能力均配备确定性规则基线，无 Key/故障时自动降级且退出码不变。
  3. 发送至外部 LLM 前强制经 `RedactionPolicy` + `mask_pii` 脱敏与 4KiB/40 行截断。
- **影响**：无 AI 配置下核心调试与 CI 闭环 100% 可用。

### ADR-011：断言 DSL 治理封顶与 `!contains` 缺席满足语义
- **状态**：`Accepted`
- **背景**：无节制扩展断言语法会导致 DSL 膨胀并削弱可读性；同时非法的断言运算符若推迟到运行期报错，会先发出非幂等请求。
- **决策**：
  1. 否定族运算符永久封顶于 `!exists` 与 `!contains`，明确不做通用 `not(...)` 组合语法。
  2. 全部 `@assert` 运算符必须在载入/解析期完成静态校验，非法运算符直接 `exit 2` 拒绝发包。
  3. `contains` / `!contains` 对字符串做子串匹配，对 JSON 数组做**精确元素成员匹配**（标量严格类型相等，不做子串模糊匹配，#29 拍板）；`!contains` 对缺席字段维持「缺席即不包含（满足）」语义，与 `exists` 正交。
- **影响**：断言语法长期克制可读，错误配置零外发请求。

### ADR-012：薄 Agent R0 CLI 契约（否决厚 Agent 平台）
- **状态**：`Accepted`（2026-12-03 红队裁决）
- **背景**：面对 AI Agent 调用场景，曾评估引入 plan/apply 生命周期、通用策略文件、Landlock 沙箱、sysexits 细分码与多工具 MCP 套件。
- **决策**：采纳「方案 C：薄 Agent R0 CLI 契约」——仅围绕现有 CLI 提供确定性输出、严格退出码 `0/1/2`、有界响应截断（1MiB）与可选紧凑 JSON 摘要（信号驱动），明确否决厚 Agent 平台化改造。
- **影响**：避免过度设计，让任意编码 Agent 可直接通过标准 Shell + 清晰退出码驱动 RuPost。

### ADR-013：RFC 7230 多值 Header SSOT、Lossy UTF-8 与单二进制分发
- **状态**：`Accepted`（`v0.6.1` 落地；`v0.6.3` 修订：Cargo features 切分 slim/full）
- **背景**：原双 crate 工作区（`rupost` + `rupost-ai`）增加发布与维护摩擦；多值 Header（如多个 `Set-Cookie` 或同名自定义头）与非 UTF-8 响应头在多处分散处理易引发静默丢值或 panic。随后 CI/文档回归用户不需要 TUI/Web/AI，却默认链接 `ratatui` 等依赖，编译面与「交付物是文档与失败工件」叙事不对齐。
- **决策**：
  1. 维持**单包** `Cargo.toml`（`rupost-ai` 收归 `src/ai/core`），统一基于 `rustls` 静态编译、零外部运行时。
  2. **单二进制语义修订（P0-1）**：默认 feature `cli-core` 为 slim CLI（测试/mock/history/replay/incident 等 CI 主路径）；可选 `tui` / `web` / `ai`；meta-feature `full = [cli-core, tui, web, ai]` 为 GitHub Release / `install.sh` / musl 静态产物的**一条全能单二进制**路径。不因 feature 切分拆成多 crate。
  3. **依赖例外**：`axum`/`tower` 留在默认面（同源 `mock` 服务器依赖），仅 `ratatui`/`crossterm`/`ratatui-textarea`/`unicode-width`（`tui`）与 `tower-http`（`web` CORS）为可选；`ai` 为纯代码门控（无独立 AI crate）。
  4. 多值 Header 按 RFC 7230 规范收口至 `src/http/` SSOT，全链路统一 `from_utf8_lossy` 容错解码（生产代码受 `TO_STR_OK_INVENTORY` 棘轮守护）。
- **影响**：跨平台离线交付仍极简（`full` 单二进制 ≤20MB）；`cargo install` / 本地默认构建不再强制拉 TUI 依赖；未启用 feature 时对应子命令从 clap 表面省略，`--explain`/`--triage` 给出重建指引。

### ADR-014：Web 工作台源文件文本层编辑与四层可插拔架构
- **状态**：`Accepted`（整合自 `executed_plans_digest.md §9`）
- **背景**：Web UI 若做成表单式请求管理器，会与“不做网页版 Postman”的战略红线直接冲突。
- **决策**：
  1. Web 工作台定位为「执行结果消费与协作面」，编辑对象严格限定为**磁盘上的 `.http`/`.md` 源文件文本层**。
  2. `/api/v1/save` 强制执行 AST 解析门禁，保证磁盘上的文档永远可执行；默认可写，通过 `--readonly` 提供反向保护。
  3. 通过 `AssetProvider`、`DocumentStore`、`create_web_router` 纯函数保持四层可插拔，支持无头嵌入。
- **影响**：Web 与 CLI/TUI 共享同一文件真相源，不产生独立数据库或私密集合格式。

### ADR-015：新产品特性默认落 CLI 核心与 TUI/Web 停增
- **状态**：`Accepted`（体量优化 P1-8 / P1-10）
- **背景**：TUI + Web 生产代码与核心引擎同量级，但产品楔子是「文档即测 + 失败可移交」的 CLI/CI 路径；在宿主侧继续扩特性会稀释主叙事并拉长贡献者反馈环。
- **决策**：
  1. **新产品能力默认只进入 CLI 核心链**（解析 / 执行 / 断言 / 变量 / 报告工件 / incident / replay 等）；TUI / Web **禁止**平行扩张功能面，仅允许：① 复用已有 lib 端口接线；② 正确性 / 安全 / 崩溃类修复。
  2. **报告职责命名**：`src/report/` = 可机读/落盘工件；`src/reporter.rs` 与 `cli/suite_presenter` = 终端呈现与套件编排。不新增第三套 HTML/JSON 拼装实现。
  3. **集成测试分层**：PR 默认 `cargo test --workspace`（`default = ["cli-core"]`）覆盖核心（含 `runner_suite`、协议/日志 `protocol_tui_web_suite` 等）；`tui_web_suite` / `ai_suite` / `web_session_reuse_test` 经可选 features `tui` / `web` / `ai`（及 meta `full = ["cli-core","tui","web","ai"]`）绑定，由独立 CI job 与 nightly 跑全量。feature 名与 RUP-4 / P0-1 生产依赖门控对齐，冲突时 rebase 组合。
- **影响**：贡献者默认反馈环变快；UI/AI 覆盖不砍，只从 PR 必跑集合移到显式 feature/job。


