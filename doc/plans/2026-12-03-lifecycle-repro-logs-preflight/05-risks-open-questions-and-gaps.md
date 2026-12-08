# 05 - 核心难点、待拍板疑惑点与查漏补缺底账

- **状态**：`Accepted`（Q1–Q16 已全部冻结进入编码；2026-12-08 已冻结 Q15-A / Q16-A，详见 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](../2026-12-08-issue-26-29-30-32-dev-spec.md)）
- **日期**：2026-12-03
- **关联文档**：[总纲](./README.md) · [产品 PRD](./01-prd-and-user-stories.md) · [技术选型与架构](./02-architecture-and-tech-choices.md) · [测试方案](./03-test-plan-and-walkthrough.md) · [执行计划](./04-mvp-execution-plan.md) · [用户故事走查](./06-user-story-walkthrough.md)

---

## 一、10 大核心工程难点与应对方案

| # | 难点 | 为什么棘手 | 工程对策 |
| :--- | :--- | :--- | :--- |
| **D1** | **多行堆栈归组与 CRI 逐行时间戳** | Java/Python/Rust 堆栈无时间戳，而 K8s CRI 会给每一行续行强行加时间戳；正则太松会粘连不同请求，太严会截断堆栈 | 先剥离可选 CRI/Docker 前缀时间戳，再按「缩进 / `at ` / `Caused by:` / `Traceback` / `stack backtrace:`」归组；单事件硬上限 120 行；提供 `line_start_regex` 逃生舱 |
| **D2** | **跨主机时钟偏移与异步刷盘延迟** | 本机与容器/K8s/日志集群存在 NTP 偏差；Filebeat/Logback → Loki/ES 索引延迟 2–15 秒，HTTP 500 瞬间立刻查必 0 命中 | `docker`/`k8s` 用相对时间 `--since {N}s` 避时钟偏移；`http(s)://` 源支持 0ms 首查 + `wait_ms` 1 次退避重试；`file://` 支持 `timezone = "local" \| "utc"` 双试 |
| **D3** | **多条失败触发远程日志抓取雪崩** | 一次批量运行 50 条接口全挂（如服务宕机），若逐条查 Loki/Docker（每条 10s 超时），命令行会卡死 500 秒 | 设置全局抓取预算（默认单次运行最多抓取前 5 条失败条目，`--max-log-fetches` 可调），超限输出明确省略计数 |
| **D4** | **供应链安全与仓库 RCE 风险（§13）** | 支持“所有日志源”涉及外部命令，恶意仓库在 `rupost.toml` 埋 `cmd://` 即可在用户 `clone + rupost t` 时触发 RCE | 仓库配置内的可执行日志源**默认拒执**，必须显式 `--allow-project-log-sources`；Tier 2 预设零 shell 拼接 + 字符白名单；HTTP 源拒收明文 token |
| **D5** | **Windows / Linux / macOS 跨平台分叉** | Windows 无 `sh -c`/`journalctl`，环境变量 `$VAR` vs `%VAR%` 不通用；日志文件可能有 CRLF、BOM、GBK 非 UTF-8 字节与轮转瞬间共享锁报错 | `cmd://` 支持数组 `argv` + Rust 侧 `{placeholder}` 替换；`file://` 用 `from_utf8_lossy` 逐行解码 + 轮转失败降级 warning；`journald`/`ssh` 不硬编码为一级核心协议 |
| **D6** | **HTTP 现场/硬件初始化无事务（半成功脏态）** | 连续配置 5 个现场硬件接口，第 4 个失败时前 3 个已落库；若脚本非幂等，修复后重跑会 409 或产生重复硬件 | 将幂等契约前置：`preflight` + C 类自动 `strict_vars` 把 90% 错误拦截在第一个写请求之前；A/B/C 统一以 `ensure`/PUT Upsert 编写并强制「连跑 2 次全绿」测试 |
| **D7** | **`BatchExecutor` 组合语义爆炸** | 现有已含 DAG、并行 Cookie 隔离、`--only`/`--with-deps`、`--fail-fast`、`@teardown`、契约门禁；叠加 `@seed` 极易产生隐蔽交互 Bug | 编码前在 [`02-architecture-and-tech-choices.md §3.2`](./02-architecture-and-tech-choices.md) 冻结全部组合矩阵（`@seed` 不入契约基线、`--only` 需 `--with-deps` 才带 `@seed`、Seed 产物冻结广播），全用表驱动测试锁定 |
| **D8** | **`repro.http` 强脱敏与一键复现的张力** | 隐私红线禁止落明文 Token/硬件 SN，但全模板化后在空目录裸跑会 401/缺变量 | 坚持不降级脱敏红线：`repro.http` 顶部复用既有 `# Variables:` 契约头（SSOT，禁止另造 `# Required Vars`）+ 保留 H 类前置登录/状态推进链，接收方配合本地 `-e dev` 或 `--var-state` 一键补齐 |
| **D9** | **复用与模块依赖边防成环** | `history` 生成 `repro.http` 若直接依赖 `generator`，而 `generator` 又依赖 `history`（见 `ALLOWED_EDGES`），会形成模块环导致 `architecture_fitness_test` 变红 | **依赖反转**：由外层 `cli/suite_presenter` 调用 `generator` 生成脱敏文本，再作为 `Option<&str>` 传入 `history::create_incident_bundle`，保持零循环依赖 |
| **D10** | **云电脑走查包随版本腐烂** | 脱离 CI 的人工测试指引两三个版本后必然与最新 CLI 参数漂移（历史 KI-1~KI-18 根因） | 将 `tests_e2e/walkthrough/run_walkthrough.py` 直接接入 `ci.yml` `e2e-pytest` 每次 PR 必跑，同时保留脱离源码独立打包上传云电脑的能力 |

---

## 二、已裁决决策点清单（Q1–Q12，已冻结）

以下决策点已完成评审拍板，全部按**最终裁决**冻结进入 Phase 0（Q13–Q16 全部冻结结果见 §六）：

| # | 疑惑点 | 备选方案 | 最终裁决 | 翻案条件 |
| :--- | :--- | :--- | :--- | :--- |
| **Q1** | **默认是否自动注入 `X-Request-Id`？** | A) 仅在传 `--log-source` 或 `replay` 时注入<br>B) 所有 `test`/`replay` 请求默认注入（`--no-trace-inject` 关闭） | **选 A（按需注入）**——零惊奇，不改变无日志需求用户的存量请求头与签名计算；`replay` 或开启 `--log-source`/`--incident-out` 时自动注入 | 若团队希望全部流量天然带 RuPost 追踪头，可切为 B |
| **Q2** | **现场硬件清单文件 `--site-file` 的首选格式？** | A) 复用 `.env`（`KEY=VALUE`，零学习成本，现成 `env_file.rs` 解析）<br>B) 独立 TOML（支持嵌套与类型）<br>C) 按扩展名同时支持 `.env` 与 `.toml` | **选 C（优先 `.env`，`.toml` 兼容扁平 `[site]` 表）**——现场运维写 `.env` 最省事，复杂硬件清单也可用 `.toml` | 若现场已有统一 YAML/JSON 资产清单，后期由导入脚本转 `.env` |
| **Q3** | **`@seed` 阶段失败时的退出码？** | A) 统一 exit 1<br>B) 未外发输入错（如 C 类缺 `strict_vars`）exit 2，已外发服务端报错 exit 1 | **选 B**——与既有三值契约完全同源（工具/输入错=2，服务端/断言错=1） | 若流水线希望任何 seed 失败都与业务失败区分，可另议 |
| **Q4** | **项目内 `rupost.toml` 配置了纯只读 `file://` 或 `http://` 日志源时，是否需要 `--allow-project-log-sources`？** | A) 全部仓库日志源一刀切需显式同意<br>B) 仅可执行类（`cmd`/`docker`/`compose`/`k8s`/`plugin`）需同意；`file://` 受 PathSandbox 约束可默认读 | **选 A（默认全需同意，或仅本机显式 CLI `--log-source` 放行）**——防止恶意仓库通过 `file:///etc/passwd` 或 `http://169.254.169.254`（SSRF）把敏感内容拉进复现包！ | 若团队内部受控仓觉繁琐，可通过用户全局 `~/.rupost/logs.toml` 配置（属 trusted 无需每次加旗标） |
| **Q5** | **公司/团队当前最常用的第一批真实日志源是哪种？** | 本地文件 / Docker / K8s / Loki / Elasticsearch / 阿里云 SLS / 腾讯云 CLS / 自研 HTTP 接口 | **默认 M0 全三层覆盖，样板优先 `file://` + `http://`(Loki/ES) + `docker://`/`k8s://`** | 告知具体第一目标平台（及 1 段脱敏样例日志），M0 优先针对性调优解析器 |
| **Q6** | **`repro.http` 在复现包里是否默认开启生成？** | A) `--incident-out` 默认一并生成 `repro.http`<br>B) 需额外传 `--emit-repro` | **选 A（默认生成）**——复现包核心价值就是“拿到即调试”，且强制走脱敏模板化无泄露风险，同时纳入 `artifact_digests` | 若现有外部消费者强断言 `manifest.artifacts` 严格只有 3 个元素，则需同步更新消费端或走 B |
| **Q7** | **云电脑走查包里的 Docker / K8s 场景如何处理环境差异？** | A) 自动探测本机是否装了 `docker`/`kubectl`：已装跑真实容器，未装标 `SKIP (env)` 并改跑替身脚本校验<br>B) 强制要求云电脑预装 Docker | **选 A**——保证任何一台裸 Linux/macOS/Windows 云电脑都能开箱即跑，不因缺 Docker 阻塞发布验收 | 若专门维护一台带 Docker 的固定验收云电脑，可传 `--require-docker` 强制执行 |
| **Q8** | **F-01：`replay` 如何处理复现包内已脱敏的 `[REDACTED]` 凭据（静态 vs 前置接口动态获取）？** | A) 静态凭据用 `replay -e/--var`（优先按 `redacted_var_hints` 回填，缺失 exit 2 且对前置依赖条目引导改用 `t repro.http`）；动态/前置接口获取走 `t ./inc/repro.http -e dev`；`replay --pre-exec` 留待 P1<br>B) 照常发 `[REDACTED]` | **选 A（已拍板，详例见 [`02 §4.4`](./02-architecture-and-tech-choices.md)）**——兼顾静态手写与动态登录两种场景，零破坏且绝不外发 `[REDACTED]` | P1 阶段落地 `replay --pre-exec` 合并“前置登录 + 快照 Diff” |
| **Q9** | **F-05：`repro.http` 前置状态推进链的抽取策略？** | A) MVP 采用「文件前缀闭包」（失败文件第 1 条至失败条目的非 teardown 请求 + `@depends-on` 上游非 teardown 请求），最小化剪枝放 P1<br>B) M2 直接实现跨请求变量图剪枝 | **选 A**——确定性强、不丢失“支付”等纯副作用中间状态，且实现成本可控 | 若单文件普遍 > 50 条且含大量无关请求，可在 P1 优先补全剪枝 |
| **Q10** | **F-25 / F-26：`rupost logs query` 与 `--dry-run` 是否进入 MVP？** | A) 都进：`logs query` 进 M0（~0.5 天），`--dry-run` 进 M1（~0.5–1 天）<br>B) 均推迟至 P1 | **选 A**——分别是 SRE（独立验证日志源配置）与现场工程师（生产写入前预览）的首次信任门槛，总成本 ≤1.5 天 | 若严格压工期保 19 天，可将 `--dry-run` 挪至 P1 |
| **Q11** | **F-10：预检与 `--site-file` 变量命名大小写策略？** | A) 严格区分大小写<br>B) `--site-file` 自动转小写<br>C) **严格区分大小写 + 近似大小写诊断提示** | **选 C（已拍板）**——零隐式魔法，与现有 `resolver.rs`/`env_file.rs` 100% 一致，同时彻底消除大小写写错的排障盲区 | — |

---

## 三、查漏补缺底账（G1–G17 历史项 + G18+ 续补）

| 编号 | 审查发现的漏项 | 已反哺落点 |
| :---: | :--- | :--- |
| **G1** | 跨主机 NTP 时钟偏移 + 异步日志刷盘/索引延迟（2–15s） | `02 §2.3`（相对时间窗 `--since` + `wait_ms` 退避重试）、`03 §3` 测试 |
| **G2** | A–G 七类遗漏 **H 类（时效与业务状态机敏感数据）** | `01 §3` 升级为 A–H 八类矩阵、`03 §3` 增加 H 类三步状态机复现测试 |
| **G3** | 并行模式下 `@seed` 捕获变量与 Cookie 无法传播给并行 worker | `02 §3.2`（Seed 串行屏障 + 产物冻结广播）、`03 §3` E 类测试 |
| **G4** | `repro.http` 强制脱敏与“零配置一键复现”张力 | `02 §4`（`# Variables:` 契约头 SSOT + 诚实边界）、`01 §4` US-14 |
| **G5** | `cmd://` 环境变量写法（`$VAR` vs `%VAR%`）在 Windows/Unix 不兼容 | `02 §2.3`（`argv` 数组 + Rust 侧 `{placeholder}` 跨平台替换） |
| **G6** | 新日志管道与既有 `src/runner/on_failure.rs` 双机制分裂风险 | `02 §1 ADR-3`（统一 `extract_trace_id`、`ProcessGroupGuard` 与超集 env） |
| **G7** | `history` 调用 `generator` 生成 `repro.http` 会与既有 `generator → history` 成环 | `02 §5.2`（依赖反转，由 `cli/suite_presenter` 生成文本后注入 `create_incident_bundle`） |
| **G8** | `rupost t --preflight` 失败时与报告/复现包/退出码的短路契约未明 | `02 §3.1`（预检失败立即 exit 2 短路，不写报告/复现包、不执行 seed） |
| **G9** | 多条失败重放共用 TraceID 导致日志串扰 + 大面积失败引发日志查询雪崩 | `01 R1`/`02 §2.4`（每条独立 `X-Request-Id` + 单次运行默认前 5 条抓取预算） |
| **G10** | Windows 日志文件 CRLF / 非 UTF-8（GBK）字节 / 轮转共享读瞬间报错 | `02 §2.3`（`from_utf8_lossy` 逐行解码 + 轮转失败降级 warning 不 panic） |
| **G11** | 仓库内 `file://`（任意文件读）与 `http://`（内网 SSRF）同样属于安全暴露面 | `05 Q4`（默认仓库内**所有**日志源均需显式同意，防止恶意仓库借复现包外泄本机文件或内网元数据） |
| **G12** | 浏览器 `storageState.json` 导入可能混入过期/跨域 Cookie，Chrome 原生脱敏 HAR 会漏掉 Query/自定义头/Body 凭据 | `02 §5.1`（RFC 6265 域/路径/过期强检 + `HarImporter` 全量二次清洗）、`04 P1-1/P1-2` |
| **G13** | 子进程（`cmd://`/`plugin://`/`--on-failure`）默认继承父进程全部环境变量，易泄露无关云密钥 | `02 §5.1`（`env_clear()` + 最小系统白名单 + `RUPOST_*` + 显式 `pass_env`）、`04 C1-0b` |
| **G14** | 外部 LLM 推理（`--explain`/`ai triage`）出网前缺少统一脱敏兜底出口 | `02 §5.1`（`rupost-ai` 出网前强制二次脱敏 + `mask_pii`）、`04 C1-0b` |
| **G15** | 现代 Web `HttpOnly Cookie` + `X-CSRF-Token` 双凭据联动与隔天旧 Cookie 剥离未入排期 | `04 C3-2`（增强 `generator/trace.rs`：剥离下游旧 Cookie + `XSRF-TOKEN` 捕获联动） |
| **G16** | 安全审计发现的 S2–S5 + G13/G14 未在 `04` 分配独立原子提交槽位，存在开发遗漏风险 | `04 Stage 1 (M0-Pre: C1-0a / C1-0b)` 独立前置加固阶段 |
| **G17** | `04` 中 M0/M1 DoD 走查编号残留旧版 W15–W18，未与 03 号 W19–W23 对齐 | `04` 全文 DoD 已统一对齐至 W01–W23 |
| **G18** | README/SSOT 矩阵仍写 R1–R12、W01–W18、G1–G11，与正文 R14/W23/G17 漂移；06 仍标 `Review` 而 01–05 已 `Accepted` | README 权威域表 + 06 状态已改为存档口径 |
| **G19** | R1 文案读起来像“默认全量注入”，与 Q1-A「按需注入」矛盾，实现时极易做错零惊奇契约 | `01 R1` / `02 ADR-3` / `03` 增补 `test_trace_inject_gating_q1a` / `04 C1-4 DoD` |
| **G20** | `02 §4.3` 仍写「暂行方案待 Q9 确认」，而 `05 Q9` 已冻结；D8/G4 残留 `# Required Vars` 违反 F-05 SSOT | 02/05 已统一为 Q9-A + `# Variables:` |
| **G21** | `("ai", "logs")` 依赖边会污染 Clean Architecture：AI crate 不应感知日志源 | `02 §5.2` 改为禁止该边；摘录由 runner/cli 预加工为 `String` |
| **G22** | `--incident-out` 全绿不落盘、无 `--log-source` 时仍须有 `repro.http` 等行为未写入 R8 验收 | `01 R8` + `01` 非目标 §10 + `03` 测试 #11/#12 |
| **G23** | `run_walkthrough.py` 在 US-20/D10 被引用，但 03 物理结构未列出 → Phase 0 易漏交付 | `03 §4.1` + `04 C0-1` 已补齐 |
| **G24** | 组合语义 `--only`/`--with-deps`/`--skip-seed` 仅在 02 冻结，03 无对应反假守护 | `03` 增补 `test_only_with_deps_runs_seed_barrier` |
| **G25** | `file_seq` 编号规则、TCP 探活形态、体积净增门槛未冻结，实现期易各写各的 | `02 §4.3`/`§5.2` + `01 §7` NFR；残余产品选择见下方 Q13–Q16 |

---

## 四、安全审计底账与脱敏标识现状（2026-12-03 源码实证）

### 4.1 脱敏标识 4 维度现状
- **值级标识**：凭据替换 `[REDACTED]`（URL 为 `%5BREDACTED%5D`，Header 保留 `Bearer [REDACTED]` 等前缀）；PII 替换 `***`；AI 签名 URL 替换 `<url>`。
- **文件级标识**：`ExecutionSnapshotFile` / `SnapshotSuite` / `IncidentManifest` 携带 `masking: MaskingMode`（`"none"` / `"secrets"`）；`JsonTestReport`（`--report json`）与 `history.jsonl` **缺失** `masking` 标识。
- **字段/条目级标识**：缺少 `redacted_fields` 位置元数据（将在 M0 `ExecutionSnapshotEntry` 中增补 `redacted_var_hints`）。
- **审计脚注**：`exporter` 输出 `[i] Redacted N credential(s)` 与 `[i] Exempted by @no-redact` 到 `stderr`；快照与报告未输出脱敏统计。

### 4.2 安全审计 5 处盲区（S1–S5）与收敛落点

| 编号 | 风险等级 | 实证位置 | 问题描述 | 收敛落点 |
| :---: | :---: | :--- | :--- | :--- |
| **S1** | 🔴 高危 | `src/history/recorder.rs:32-57` | `history.jsonl`（虽已 0600 落盘）默认全量记录明文请求/响应，无脱敏策略，易因误分享/本机恶意进程读取导致长期明文堆积 | 见 §5（Q12 场景化分层处理） |
| **S2** | 🔴 高危 | `src/report/json.rs:134` | 写死调用 `RedactionPolicy::builtin()`，忽略项目 `[export.redaction]` 与 `.http` `# @sensitive` 标注 | M0 前置加固：注入定制 `RedactionPolicy` + 增补 `masking` 标识 |
| **S3** | 🟡 中危 | `src/security/redact/policy.rs:263-265` | `redact_url_audited` 遇含 `{{var}}` 或畸形字符的 URL 解析失败时直接原样返回，跳过 `?api_key=` 与 `userinfo` 脱敏 | M0 前置加固：解析失败降级走 `mask_inline_secrets` |
| **S4** | 🟡 中危 | `src/report/json.rs:148-177` | `url` / `error` / `warnings` 漏调 `mask_pii` 与 `mask_inline_secrets`，报错或 URL 夹带的手机号/邮箱/内联 token 会进报告 | M0 前置加固：补全与 body 一致的脱敏链路 |
| **S5** | 🟡 中危 | `src/history/snapshot_mask.rs:119-121` | `mask_snapshot_entry` 遇敏感键非 UTF-8 Header 直接原样 `append` 放行 | M0 前置加固：命中敏感键强制替换为 `[REDACTED]` |

---

## 五、History 脱敏策略与全场景敏感信息边界（Q12 已裁决）

| # | 议题 | 推荐方案（基于三大调试场景） | 状态 |
| :---: | :--- | :--- | :---: |
| **Q12** | **`history.jsonl` 在“当天直接复用 vs 隔天失效刷新 vs 切换环境”下的存储与生成策略** | ① **本地落盘分层（Stage 1 `C1-0b`）**：`history.jsonl` 保持 `0600` 本地私有记录并增补 `masking` 标记；支持 `rupost.toml [history] mode = "session_plaintext" \| "redacted"`（**出厂默认见 Q13-A = `session_plaintext`**，+ `.gitignore` 强检告警；跨 OS/CI/prod 场景矩阵见 §6.1）；<br>② **隔天失效 & Cookie/CSRF 刷新（Stage 4 `C3-2`）**：强化 `generator/trace.rs` 现有「T2 值溯源 + `upstream_cookie_names`」——剥离下游写死的旧 `Cookie:` 改走 Cookie Jar，并识别 `XSRF-TOKEN` → `X-CSRF-Token` 联动；<br>③ **换环境与浏览器态（Stage 5 `P1-1`/`P1-2`）**：`-e`/`--var` 覆盖静态配置，并支持 Playwright `--storage-state` 与 `HarImporter` 严格清洗导入 | `Accepted` |

---

## 六、对抗性审查决策（Q13–Q16 已全部冻结）

### 6.1 Q13 · `[history] mode` 出厂默认 = `session_plaintext`（已冻结）

**裁决**：默认 **`session_plaintext`**（当日本机会话可直接复用明文落盘值）；安全靠「文件权限 + `.gitignore` 告警 + 环境分级推荐」组合，而不是把开发机默认打成 `redacted`。

**两种模式白话**：

| mode | 像什么 | 当天本机再跑 | 适合谁 |
| :--- | :--- | :--- | :--- |
| `session_plaintext`（默认） | 今天的实验笔记本，字迹清楚 | 可直接回放 / 复制 token 继续调 | 个人开发机、短生命周期容器 |
| `redacted` | 给外人看的会议纪要，敏感处打码 | 必须再 `-e` / `--var` 回填才能发请求 | 共享 runner、CI、准生产取证机 |

#### 场景矩阵（跨 OS × 运行形态 × 业务环境）

| # | 场景 | 推荐 mode | 为什么 | 落地约束（实现必须遵守） |
| :---: | :--- | :---: | :--- | :--- |
| S1 | **Linux/macOS 开发机**（本机 `~/.rupost/history.jsonl`） | `session_plaintext` | 开发者当天要反复 `generate`/`replay`；明文只在本机私有目录 | 文件权限 **`0600`**（owner rw）；若检测到 `.rupost/` 未被 gitignore，启动时 **告警**（不阻断） |
| S2 | **Windows 开发机**（`%USERPROFILE%\.rupost\`） | `session_plaintext` | 与 Unix 同主路径；Windows 无 POSIX 0600 | 尽量设 **owner-only ACL**（实现尽力而为）；gitignore 告警与 Unix 同；文档明确「Windows ACL 失败时仍依赖 gitignore + 用户目录私有约定」 |
| S3 | **本机 Docker Desktop 开发容器**（bind-mount 源码，history 写在容器内 `~/.rupost` 或挂载卷） | `session_plaintext` | 容器生命周期短、通常单人占用 | 卷若挂到宿主机共享目录 → 文档要求改 `redacted` 或不要挂载 history；容器镜像 **不得**把 history 打进 image layer |
| S4 | **CI / 测试环境**（GitHub Actions、自建 runner、无人值守） | **`redacted`** | 日志/artifact 可能被多人下载；明文会话无「当天个人调试」价值 | 项目或 runner 级 `rupost.toml` / 环境覆盖显式 `mode = "redacted"`；CI 产物扫描仍按 0 明文策略验 `incident`/`report`，与 history mode 解耦 |
| S5 | **共享调试跳板机 / 多人登录的 Linux 堡垒** | **`redacted`** | `0600` 挡不住同 UID/sudo 误读；会话目录可能被复用 | 出厂默认仍是 plaintext（个人机优先），但 **运维手册与走查 W 场景**必须演示如何改 `redacted`；可选后续 P1：检测到非 owner-only 目录发强告警 |
| S6 | **staging / 预发联调机**（可连准生产数据） | 默认跟随机器角色：个人临时 → plaintext；团队共享 → **`redacted`** | 预发常有近真实凭据 | **禁止**把 staging 的 `.rupost/history.jsonl` 拷回仓库或贴到工单；外发一律走脱敏 `incident` 包 |
| S7 | **正式/生产取证机**（只读生产、拉故障包） | **`redacted`**（强制推荐） | 生产凭据与 PII 暴露面最大；「当天调试」应在开发机用 `-e dev` 回填完成 | 生产机配置样例默认 `redacted`；`session_plaintext` 仅允许在有书面例外的隔离取证箱；复现包路径仍强制脱敏（与 history mode 无关的硬红线） |
| S8 | **只读复现 / 审计抽查**（安全同学打开别人给的包） | 不依赖 history；用 `incident` + `repro.http` | history 是本地会话账本，不是跨人交接格式 | 文档与 US 明确：**跨人/跨环境交接只认 incident 包**，不认 `history.jsonl` |

**配置优先级（与 Q12 一致）**：CLI 显式覆盖（若后续加）> 用户 `~/.rupost/config` / 等价用户配置 > 项目 `rupost.toml [history]` > **出厂默认 `session_plaintext`**。

**翻案条件**：若默认安全审计要求「未配置即脱敏」，可切默认 `redacted`，但必须同步改 C1-0b、US-16 与上表 S1/S2 主路径文案。

---

### 6.2 Q14 · 时间窗松弛：先配置项（默认 2s），后接 CLI（已冻结）

**裁决（分期，不是「永远写死常量」）**：

| 阶段 | 交付 | 说明 |
| :--- | :--- | :--- |
| **M0** | 配置项 `time_window_slack_secs`，**默认值 `2`** | 写入 `[logs]`（项目 `rupost.toml` 与用户 `~/.rupost/logs.toml` 均可）；核心过滤读解析后的 `u64`/`u32`，**禁止**业务代码散落魔法数 `2`（常量只作默认值 SSOT） |
| **P1** | CLI `--log-window-slack-secs <N>` | 覆盖配置；并入既有 `LogCollectArgs`；帮助文案与走查补一条 |

**解析优先级**：`CLI（P1）` > `~/.rupost/logs.toml [logs]` > 项目 `rupost.toml [logs]` > **默认 2**。

**配置样例**：

```toml
[logs]
# 无 X-Request-Id 时，时间窗回退使用的两侧松弛秒数；默认 2
time_window_slack_secs = 2
```

**为何不 M0 直接上 CLI**：先让真实项目用配置调参验证命中率（H1），避免 CLI 旋钮过早膨胀；配置项已足够「可调且可测」。

**翻案**：若 M0 联调证明几乎人人要改，可将 CLI 提前进 M0 收尾（仍默认 2）。

---

### 6.3 Q15–Q16（已冻结 · 2026-12-08）

> 2026-12-08 已正式拍板冻结，开发验收契约见 [`2026-12-08-issue-26-29-30-32-dev-spec.md`](../2026-12-08-issue-26-29-30-32-dev-spec.md)。

| # | 议题 | 备选方案 | 最终裁决（2026-12-08 冻结） | 翻案影响 |
| :---: | :--- | :--- | :---: | :--- |
| **Q15** | **`file_seq` 使用 0-based 还是 1-based？** | **A)** **1-based**（与现有报告 `request_number`/人类可读一致）<br>**B)** 0-based（程序员习惯） | **选 A（1-based，已冻结）** | 仅影响日志文件名与 `LogArtifact` 字段；必须在 L1 契约测试锁死，禁止中途改 |
| **Q16** | **M2 的 Cookie/CSRF 刷新（G15 / C3-2）是否仍留在 MVP 关键路径？** | **A)** 保留在 M2（与 `repro.http` 可用性强相关）<br>**B)** 整段挪到 P1，M2 只交付 `repro.http`+`logs/`+digest | **选 A（保留在 M2，已冻结）** | 选 B 可缩短 M2 ~1 天，但 H3 抽样需显式排除“隔天 Cookie”场景 |

### 已冻结落点
- **Q13-A（已冻结）** → `02` history 场景段 + `04 C1-0b` + 本文件 §6.1 场景矩阵
- **Q14（已冻结 · 配置先于 CLI）** → `02 §2.4` / `01` US-13 / `04 C1-1`：M0 读 `time_window_slack_secs`（默认 2）；P1 再挂 CLI
- **Q15-A（已冻结）** → `02 §4.3` + `2026-12-08-issue-26-29-30-32-dev-spec.md` §4：单测锁死 1-based
- **Q16-A（已冻结）** → `04 C3-2` + `2026-12-08-issue-26-29-30-32-dev-spec.md` §4：G15 保留在 M2

### M0 开工前续补缺口（H-01–H-12）

编码侧逐步消化清单见 [`07 §8`](./07-m0-flash-execution-handbook.md)（含：S2 行号漂移、walkthrough 目录尚缺、`FailureContext` 无 `log_excerpt`、incident 落盘与 M2 边界、`on_failure` 与 LogPipeline 并存等）。**不要在本文件重复展开**，以免双头维护。