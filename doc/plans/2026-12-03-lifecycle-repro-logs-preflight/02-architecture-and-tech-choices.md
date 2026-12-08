# 02 - 技术选型、架构设计与接口冻结

- **状态**：`Accepted`（Q1–Q10 与变量大小写策略已拍板冻结，作为 M0–M2 编码唯一契约）
- **日期**：2026-12-03
- **关联文档**：[总纲](./README.md) · [产品 PRD](./01-prd-and-user-stories.md) · [测试方案](./03-test-plan-and-walkthrough.md) · [用户故事走查](./06-user-story-walkthrough.md) · [architecture_review_2026-11.md](../../architecture/architecture_review_2026-11.md) · [architecture_fitness_test.rs](../../../tests/architecture_fitness_test.rs)
- **事实源分工**：本文件为**技术选型裁决（ADR）、模块拓扑、数据契约、依赖边登记与安全架构的唯一事实来源**。

---

## 一、核心技术选型裁决（ADR）

### ADR-1：三套架构路线比选 → 选定「方案 B：分层微内核派」

| 维度 | 方案 A（极简原语：`file://` + `cmd://`） | **方案 B（分层微内核：原生 + 安全预设 + 插件）✅ 选定** | 方案 C（独立 Workflow DSL + UI 平台） |
| :--- | :--- | :--- | :--- |
| 日志源开箱体验 | 偏弱（Loki/ES/Docker 均需手写脚本） | **高**（文件/Loki/ES/Docker/K8s 开箱即用；私有源走插件） | 极高（含多服务时间轴） |
| 跨平台一致性 | 中（shell 语法差异易踩 Windows 坑） | **高**（纯 `argv` + 占位符 + 原生 `reqwest`） | 高 |
| A–H 数据防呆 | 靠文件名约定 | **类型级强制**（C 类自动 `strict_vars`、D 类强脱敏） | 极高 |
| 二进制体积与依赖 | 0 新 Crate | **0 新 Crate**（复用 `reqwest`/`serde_json`/`sha2`/`regex`） | 重依赖 + 巨幅扩面 |
| 工期与试错成本 | ~1.5 周 | **~2.5–3 周（分 Phase 0 + M0/M1/M2）** | 6–8 周+（违背 `wedge-first`） |

**裁决理由**：方案 B 以零新增三方 Crate 兼顾“80% 高频日志源开箱即用”与“100% 任意日志源可扩展”，同时把安全防呆（防硬件脏写、防命令注入、防凭据泄露）内建为类型与管道不变量。

### ADR-2：零新外部 Crate 依赖策略
复核 `Cargo.toml` 现有依赖，全部新功能可 100% 复用既有底座，不新增任何依赖：
- HTTP 日志源 & 预检探活 → `reqwest`（rustls）+ `tokio::net::TcpStream` + `src/http/diagnose.rs`
- 模板渲染与正则校验 → `src/variable/resolver.rs` + `regex`
- 脱敏与文件哈希 → `src/security/redact.rs`（`RedactionPolicy`）+ `sha2`
- 子进程与强杀回收 → `tokio::process::Command` + `src/platform/process.rs`（`ProcessGroupGuard`）
- 插件扩展 → `src/plugin/{registry,driver}.rs`（Stdio IPC + TOFU）

### ADR-3：与既有 `src/runner/on_failure.rs` 的收敛关系（SSOT）
不维护两套平行的失败子进程执行器：
- `on_failure::extract_trace_id` 原契约（`traceparent > x-request-id > x-trace-id`）保持不动；关联键结构化提取器独立提供两路：`trace_id` 优先提取 `traceparent` 32 位 hex trace-id 段 > `x-trace-id`；`request_id` 优先提取响应 `x-request-id` > 客户端注入值（F-19）；
- **按需注入门控（Q1-A）**：仅 `replay` 或本次运行开启了 `--log-source` / `--incident-out` 时注入；可用 `--no-trace-inject` 强制关闭。注入发生在**插件管线（`@sign` 等）之前**，保证签名覆盖注入头；若 `.http` 已显式声明 `X-Request-Id` 则尊重用户值；`replay` 时将快照录制的旧 `X-Request-Id` 替换为新生成值，原值记入结果 `original_request_id`（F-18）；
- 将 `on_failure.rs` 的有界输出读取 + `ProcessGroupGuard` 复用到 `src/logs/sources/cmd.rs`；
- CLI `--on-failure` 保持向后兼容，环境变量保留 `RUPOST_FAILED_URL/STATUS/TRACE_ID`，超集补充 `RUPOST_REQUEST_ID`、`RUPOST_START_TS`、`RUPOST_END_TS`、`RUPOST_SINCE_SECS`。
- **与日志管道的边界**：`--on-failure` 仍是用户自定义钩子；`LogPipeline` 是一等公民取证。二者可并存，但失败钩子**不得**再平行实现一套多行归组/脱敏（DRY：钩子只消费已暴露的 `RUPOST_*` 锚点）。

### ADR-4：跨 Crate 归因接口与 CLI 高阶控制下沉（F-17 / F-21）
- `FailureContext` 位于独立工作区 crate `crates/rupost-ai/src/attribution.rs`：追加可选字段 `#[serde(default, skip_serializing_if = "Option::is_none")] pub log_excerpt: Option<String>`；AI 喂入硬上限 **4 KiB / 40 行**（优先保留异常首行与 `Caused by:`），规则版 `infer_possible_causes` 增加常见服务端堆栈特征臂；
- CLI 入口遵守 `AGENTS.md §6`：定义共享 `LogCollectArgs`（clap `#[command(flatten)]`）供 `test` 与 `replay` 共用（F-04）；`Commands::Replay` 现有内联编排逻辑下沉为库内 `rupost::runner::run_replay(ReplayOptions)`，`dispatch.rs` 仅做参数映射。

---

## 二、全日志源三层架构详细设计（`src/logs/`）

### 2.1 模块物理划分
```text
src/logs/
├── mod.rs            # 公开门面：LogPipeline、配置解析与 URI 路由
├── types.rs          # 接口冻结：LogQuery、LogFetchResult、LogMatchMode、LogSourceSpec
├── correlate.rs      # 纯函数后处理：多行归组、两级过滤、时区归一、脱敏、ANSI 剥离、截断
├── trust.rs          # §13 信任边界：URI 字符白名单、仓库配置门控、明文凭据拒收
└── sources/
    ├── mod.rs        # LogSource trait + CommandRunner 依赖注入 trait（便于 L1/L2 单测）
    ├── file.rs       # Tier 1：本地/轮转文件逆向 Seek 扫描（lossy UTF-8 + 共享读容错）
    ├── http.rs       # Tier 1：通用 HTTP 查询器 + Loki / ES 内置模板 + 异步延迟退避
    ├── cli_preset.rs # Tier 2：docker:// / compose:// / k8s:// 纯 argv 安全构造 + 相对时间窗
    ├── cmd.rs        # Tier 2：cmd:// 跨平台 {placeholder} 参数化 + ProcessGroupGuard
    └── plugin.rs     # Tier 3：plugin:// Stdio IPC 桥接（强制二次脱敏）
```

### 2.2 核心接口冻结（v1.0）

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogQuery {
    pub request_id: Option<String>,
    pub trace_id: Option<String>,
    pub start_ts: DateTime<Utc>,
    pub end_ts: DateTime<Utc>,
    // 注：不存派生 since_secs（F-12），由 cli_preset/cmd 适配器在执行时刻按 now - start_ts + 余量动态计算
    pub method: String,
    /// 仅 URL path，严禁包含 query 参数（防凭据泄露到日志查询命令）
    pub path: String,
    pub status: Option<u16>,
    pub max_lines: usize, // 默认 200
    pub max_bytes: usize, // 默认 65_536 (64 KiB)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogFetchStatus {
    Matched,
    NoMatch,
    SourceError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogMatchMode {
    ExactCorrelationId,
    TimeWindowPath,
    RawWindow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<DateTime<Utc>>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogFetchResult {
    pub source_name: String,
    pub status: LogFetchStatus,
    /// 仅 status == Matched 时为 Some(...)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_mode: Option<LogMatchMode>,
    pub events: Vec<LogEvent>,
    pub truncated: bool,
    pub elapsed_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concurrent_requests_in_window: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}
```
* **多来源解析与优先级（F-20）**：`--log-source <ARG>` 含 `://` 视为显式 URI，否则按源名查找；优先级为 `CLI 显式 URI > --log-source <name> 引用 ~/.rupost/logs.toml > 项目 rupost.toml [logs.sources.*]`（项目源默认禁用，须 `--allow-project-log-sources`）。

### 2.3 三层适配器规格

1. **Tier 1 · `file://`**
   - URI：`file:///var/log/app.log` 或配置 `path = "./logs/app.log"` + `timezone = "local" | "utc"` + `rotate_fallback = true`。
   - 算法：按 64KB 块从尾部逆向读取（硬上限 2MB），逐行 `String::from_utf8_lossy` 解码（免疫 GBK/二进制乱码崩盘）；若最旧时间戳仍晚于 `start_ts - 5s`，尝试探测同目录最新轮转文件（`<name>.1` 或按 mtime 最近的 `<name>.*`）补读。
2. **Tier 1 · `http(s)://`**
   - 配置形态（`rupost.toml` 或 `~/.rupost/logs.toml`）：
     ```toml
     [logs.sources.prod_loki]
     type = "http"
     preset = "loki"                       # 可选：loki | es | custom
     url = "http://127.0.0.1:3100"
     query = '{app="order-svc"}'
     token_env = "LOKI_TOKEN"              # 仅允许 env 名；出现明文 token 字段即配置报错
     wait_ms = 1500                        # 首查 0 命中时退避一次，对抗异步索引延迟
     ```
   - `custom` 形态支持 `method`、`url_template`、`body_template`、`headers_env` 与点路径 `extract_path`（例如 `hits.hits[*]._source.message`）。
3. **Tier 2 · `docker://` / `compose://` / `k8s://` / `cmd://`**
   - `docker://<container>` → `["docker", "logs", "--since", "{since_secs}s", "--timestamps", "<container>"]`
   - `compose://<service>` → `["docker", "compose", "logs", "--no-color", "--since", "{since_secs}s", "--timestamps", "<service>"]`
   - `k8s://<namespace>/<label-selector>` → `["kubectl", "logs", "-n", "<ns>", "-l", "<sel>", "--since={since_secs}s", "--all-containers=true", "--prefix=true", "--timestamps=true", "--tail=1000"]`
   - `cmd://` 推荐数组配置 `argv = ["...", "{request_id}"]`（跨平台无 shell）；单字符串 CLI 速写经受控占位符替换与 `ProcessGroupGuard`（10s 超时 + 2MB 流截断）。
4. **Tier 3 · `plugin://`**
   - URI：`plugin://<name>`；插件 manifest 须显式声明 `capabilities = ["log_source"]`（缺省视为请求插件，`plugin://` 拒绝调用无该能力插件，F-24）；
   - 向插件 stdin 写入 `{"schema_version":"1.0","query":...}`（不含派生 `since_secs`），stdout 读回三态 JSON：`{"ok":true,"events":[...]}` / `{"ok":true,"events":[]}` / `{"ok":false,"error":"..."}`，再强制过核心 `correlate_and_filter`、`RedactionPolicy` 与 `mask_pii`。

### 2.4 多行归组、脱敏与两级过滤算法（`correlate.rs`）
1. **多行事件归组**：
   - 先识别并剥离可选的 CRI / Docker 前缀时间戳（保存为 `LogEvent.timestamp`）；
   - 判定“续行”规则（满足任一则并入上一条事件）：
     - 无新时间戳且以空白/制表符/`at `/`Caused by:`/`Traceback`/`File "`/`... N more`/`stack backtrace:` 开头；
     - 带 CRI 前缀时间戳但正文部分以缩进或上述栈帧标记开头（解决 `future_backlog §9` 已实证的 CRI 续行自带时间戳问题）；
   - 单条事件最大行数上限 120 行（防畸形无时间戳大段文本把整文件粘成 1 条）。
2. **两级过滤与脱敏**：
   - 级 1（`ExactCorrelationId`）：事件文本包含 `request_id` 或 `trace_id`；
   - 级 2（`TimeWindowPath`，仅级 1 为 0 命中时触发）：事件时间落入 `[start_ts - slack, end_ts + slack]`，其中 **`slack = time_window_slack_secs`（默认 2，见下）**（无时间戳则走 `RawWindow` 尾部窗口），且包含 `query.path` 或错误级标记（`ERROR`/`FATAL`/`PANIC`/`Exception`/`Traceback`/`500`）；**并行模式下若存在并发请求**，附加 `concurrent_requests_in_window` 计数与混杂提示（F-28）；
   - **安全出口流水线**：ANSI 剥离 → `RedactionPolicy`（含 D 类 secret）→ `mask_pii`（手机号/邮箱/身份证等 PII，F-27）→ 200 行/64KiB 截断。
3. **全局抓取预算（防雪崩）**：
   - 单次 `test` / `replay` 批量运行默认最多对**前 5 个失败条目**触发远程日志抓取（可通过 `--max-log-fetches N` 覆盖），并在末尾明确标注 `omitted log fetches for K remaining failures`。
4. **时间窗松弛配置（Q14 已冻结 · 配置先于 CLI）**：
   ```toml
   [logs]
   # 无精确关联 ID 时，TimeWindowPath 两侧松弛秒数；缺省 2
   time_window_slack_secs = 2
   ```
   - **M0**：从 `~/.rupost/logs.toml` / 项目 `rupost.toml` 的 `[logs]` 读取；代码内仅保留默认值常量 `DEFAULT_TIME_WINDOW_SLACK_SECS = 2`，过滤逻辑一律吃解析后的配置值。
   - **P1**：再暴露 `--log-window-slack-secs`，并入 `LogCollectArgs`；优先级 **CLI > 用户 logs.toml > 项目 rupost.toml > 默认 2**。
   - 合法范围建议：`0..=300`（越界配置期 **exit 2**）；`0` 表示不加松弛（仅精确落在 `[start,end]`）。

---

### 2.5 本地 History 落盘模式（Q12 / Q13）

```toml
[history]
# 出厂默认 session_plaintext（Q13-A）；CI/共享机/生产取证机请显式改为 redacted
mode = "session_plaintext"   # 或 "redacted"
```

* **`session_plaintext`**：`history.jsonl` 保留当次会话可用的明文捕获值，服务「当天本机快速复用」；文件权限 Linux/macOS **`0600`**，Windows 尽力 owner-only ACL；检测到仓库未忽略 `.rupost/` 时告警。
* **`redacted`**：写入前按 `RedactionPolicy` 落盘，适合 CI、共享跳板、staging/生产取证机（场景矩阵见 [`05 §6.1`](./05-risks-open-questions-and-gaps.md)）。
* **跨人交接不走 history**：始终使用脱敏 `incident` 包；history 仅是本机会话账本。

---

## 三、部署预检（`src/preflight/`）与 `@seed` 分层设计

### 3.1 `src/preflight/` 配置、变量命名空间与退出码契约（F-10 / F-11）

```toml
[preflight]
required_vars = ["base_url", "callback_url"]

[preflight.var_patterns]
device_sn = "^SN-[A-Z0-9]{8,16}$"
nic_ip = "^(?:[0-9]{1,3}\\.){3}[0-9]{1,3}$"

# 环境级差异追加覆盖（避免侵入 [environments.*] 的 flatten HashMap）
[preflight.env.prod]
required_vars = ["base_url", "callback_url", "device_sn", "api_secret"]

[[preflight.files]]
path = "./firmware.bin"
sha256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"

[[preflight.endpoints]]
name = "order-health"
url = "{{base_url}}/healthz"
expect_status = 200
timeout_ms = 3000
min_tls_days = 14 # 可选：HTTPS 证书剩余有效期门禁（复用 diagnose）
```

* **变量作用域与大小写（F-10 · 方案 C）**：`required_vars` 与 `var_patterns` 校验的是**合并后的 RuPost 变量上下文**（优先级：`--var` > `--site-file` > `.env` > `[environments.<env>]`），**严格区分大小写**（与 `EnvFileParser` / `VariableResolver` 现行契约 100% 一致）。当 `preflight` 缺失或 `SeedKind::Site` 拦截未解析变量（如 `device_sn`）且上下文中存在**仅大小写不同的同名键**（如 `DEVICE_SN`）时，在报错信息中附带近似大小写诊断提示：`未找到 'device_sn'，但检测到同名变量 'DEVICE_SN'，请统一大小写`。
* **结构化输出（`--format json`, F-11）**：冻结 `PreflightReport { schema_version: "1.0", environment: Option<String>, passed: bool, checks: Vec<PreflightCheck> }`，每条 `PreflightCheck { category: Var|Pattern|File|Cert|Endpoint, target: String, outcome: Pass|Fail|Skip, message: String, hint: Option<String> }`，**成功与失败路径均**经 `RedactionPolicy` / Secrets Masker 脱敏（D 类绝不回显明文值；含 `var_patterns` 不符的「实际值」、探活未解析 URL、reqwest 错误串内嵌 URL）。terminal / JSON / `PreflightFailed` 拼接共用同一 `detail` 出口，禁止旁路。
* **文件 SHA 路径基点（与 M1-0 `config_base` 同流）**：`[preflight].files[].path` 若为相对路径，必须相对**发现到的 `rupost.toml` 所在目录**解析（`t --preflight` 传套件基点；独立 `rupost preflight` 走 cwd 发现链的 toml 父目录）。禁止对相对路径直接 `std::fs::read(path)` 依赖进程 cwd。绝对路径保持原样。
* **SHA 不匹配 detail 切片**：对 `expected.trim()` 取前缀时，上限必须用**trim 后**长度（`16.min(trimmed.len())`），禁止用未 trim 的 `expected.len()` 切片（防空白短串 panic）。
* 命令行：`rupost preflight [-e <env>] [--site-file <FILE>] [--var K=V] [--format terminal|json]`
* 退出码契约：**全部就绪 → `0`；任意项不满足或配置文件错误 → `2`**；`rupost t --preflight` 串联时若预检失败立即 `exit 2` 短路，不进入 `@seed` / 主测试，不产出业务报告或复现包。

### 3.2 `# @seed` 解析与 `BatchExecutor` 三阶段调度

* **解析层（`src/parser/metadata.rs` & `types.rs`）**：
  - `RequestMetadata` 新增 `pub seed: Option<SeedKind>`（`Ensure { probe_url: Option<String> } | Env | Site | Secret`，裸 `# @seed` 默认 `Env`）；
  - **`# @seed ensure [<probe-url>]` 规则（F-06）**：`PUT`/`PATCH` 省略时默认对同 URL 发 `GET` 探测；`POST` 集合接口**必须**显式给出 `<probe-url>`，否则报 `ParseError` exit 2；探测 2xx 跳过写请求，404 执行写请求，其余状态码判 seed 失败；
  - **ensure 探活请求继承（F-06 补丁，PR #24 Bugbot）**：探活 `ParsedRequest` **不是**裸 GET。必须继承 seed 本体的 `headers`、`metadata.timeout`、`metadata.plugins`（`@auth`/`@sign`/`@plugin`）、`base_path`、`redacted_var_hints`；仅强制改写 `method=GET`、`url=probe_url.unwrap_or(seed.url)`、`body=None`，且 **不**继承 `metadata.seed` / `captures`（探活不是二次 seed，不产出 capture）。否则受保护资源会 401，屏障误判 seed 失败。
  - 与 `is_teardown` 互斥（同一请求同时标 `@seed` 与 `@teardown` 报 `ParseError` exit 2）；
  - **静态依赖校验（F-09）**：收集非 seed 请求 `@capture` 变量集，若任一 `@seed` 请求引用其中变量，解析阶段直接报 `ParseError` exit 2 并指出行号。
* **阶段标识（F-08）**：`TestResult`、`JsonTestReport` 条目与 `ExecutionSnapshotEntry` 追加 `phase: ExecutionPhase`（`Seed(SeedKind) | Main | Teardown`）；保留 `is_teardown: bool` 由 `phase` 派生向后兼容。
* **执行层（`src/runner/engine/batch.rs`）**：
  - 参照现有 `@teardown` 切分模式，在派发主阶段之前执行 **Stage 1（Seed Barrier）**：
    1. 抽取全部非 skip 的 `@seed` 请求（受 `--seed-filter` 控制；`--skip-seed` 跳过）；
    2. 按文件拓扑顺序与文件内顺序**串行执行**；
    3. 遇 `SeedKind::Site` 时在**执行前预渲染检查**未解析变量，命中直接 `return Err(RupostError::SeedInputError(..))` 向上冒泡为 **exit 2**（不经 `TestResult::error` 吞成 exit 1，F-07）；遇 `SeedKind::Secret` 时不仅将该请求所有变量键标记为敏感，其 **`@capture` 产出的新密钥值也同步追加至 `secret_values` 与 `RedactionPolicy`**（F-22）；
    4. 任一 `@seed` 失败立即熔断主测试（但保留 F 类 `@teardown` 清理权）；
    5. Seed 全部成功后，将 Seed 阶段产出的所有 `@capture` 变量与 Cookie Store **冻结为初始快照**分发给后续串行/并行主测试 worker——**并行接线硬约束**：`run_seed_barrier` 后对 suite `TestExecutor` 调用 `export_cookie_state()`，作为 `ParallelScheduler` 的 **`initial_cookie_state`**；无依赖的根文件 worker 必须 `import` 该快照；有依赖的 worker 仍按依赖边继承父 cookie（父已从 seed 快照起步，传递闭包自然含 seed 会话）。禁止只广播变量、不广播 Cookie。
  - **fail-fast 报告形状（PR #24 Bugbot）**：主阶段因 fail-fast 未启动的文件**不得**以「仅含 seed 条目的短向量」插入 `results`。补插时必须按该文件请求表合成完整形状：seed 槽用实值，其余槽 `skipped` + 明确 warning（如「主阶段未启动（fail-fast）」）。**teardown `started` 集合**只含实际进入主阶段执行的文件（并行已有 `started_files`；串行 fail-fast 须显式记录，禁止 `results` 全键冒充 started）。
  - **组合语义冻结**：
    - `--seed-only`：仅跑 Stage 1 后退出；
    - `--only`：默认不跑 `@seed`，传 `--with-deps` 时连带前置执行 `@seed`；
    - `--contract-baseline`：按 `phase != Main` 排除（`@seed` 与 `@teardown` 均不污染业务 API 契约基线，F-08）。

---

## 四、复现包、消费验真与模型增量契约（100% 向后兼容）

### 4.1 快照与结果模型增量（F-16 / F-18）
- **`ExecutionSnapshotEntry` & `ReplayEntryResult`**（全部 `#[serde(default, skip_serializing_if = "Option::is_none")]` / `Vec::is_empty` 追加，不改旧版 `SnapshotEntry`）与 **`TestResult`**（普通字段）：
  - `request_id: Option<String>`、`original_request_id: Option<String>`（仅 `ReplayEntryResult`）、`trace_id: Option<String>`
  - `started_at: Option<DateTime<Utc>>`、`ended_at: Option<DateTime<Utc>>`
  - `correlated_logs: Vec<LogFetchResult>`（仅失败条目且开启日志源时填充）
  - `redacted_var_hints: BTreeMap<String, String>`（仅 `ExecutionSnapshotEntry`，可选；记录「被脱敏位置 → 原始变量名」映射，如 `header:authorization -> my_jwt`，**绝不记录任何明文值**，供 `replay` 精准回填）
  - `has_upstream_deps: bool`（仅 `ExecutionSnapshotEntry`，`#[serde(default)]`；标记该条目在录制时依赖过同文件前置请求或 `@depends-on`，供 `replay` 缺凭据时引导改用 `repro.http`）
  - `ExecutionSnapshotFile::to_replay_suite()` 同步透传上述关联、时间窗口与回填提示字段。

### 4.2 复现包生成、参数对象与消费端校验（F-03 / F-14 / F-15）
- **`IncidentManifest`（维持 `schema_version = "1.0"` 只追加可选字段）**：
  - `artifacts` 维持三件套核心契约 `["manifest.json", "report.json", "snapshot.json"]`；
  - `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub log_artifacts: Vec<LogArtifact>`，其中 `LogArtifact { file, file_path, request_number, source_name, status, match_mode, truncated }` 精确绑定到来源文件与请求序号；日志文件命名 `logs/<file_seq>-<req_seq>-<sanitized_src>.log`（源名仅留 `[A-Za-z0-9_-]`）；
  - `#[serde(default, skip_serializing_if = "Option::is_none")] pub repro_file: Option<String>`；
  - **参数对象（F-15）**：新增 `IncidentExtras { repro_http: Option<String>, logs: Vec<(LogArtifact, String)> }` 传入 `create_incident_bundle`，全部文件经 `write_private_file_atomic` 落盘并写入 `artifact_digests`。
- **消费端完整性门禁（F-03）**：新增 `history::incident::open_incident_bundle(path: &Path) -> Result<VerifiedBundle>`。当 `replay <DIR>` 传入目录时，先读 `manifest.json` 逐件核验 `artifact_digests`，**缺失或 SHA-256 不匹配一律返回 `IncidentBundleError`（exit 2）拒跑**。

### 4.3 `repro.http` 生成铁律（F-05 / Q9 已裁决）
- **绝不复制原始 `.http`/`.md` 原文**（守住 `src/history/incident.rs:5` 隐私防线）；
- **前置推进链抽取（Q9-A 冻结）**：MVP 采用**「文件前缀闭包」**——失败请求所在文件中从第 1 条至失败条目的全部非 `@teardown` 请求 + `@depends-on` 上游文件的全部非 `@teardown` 请求，避免漏掉“支付”等纯副作用中间态；最小化剪枝属 P1；
- **生成路径**：由 `cli/suite_presenter` 在内存中将未脱敏 `TestResult` 适配为 `HistoryEntry` 后调用 `HttpGenerator::generate_with_policy` 统一模板化脱敏，**复用既有 `# Variables:` 契约头**（SSOT，禁止另造 `# Required Vars`），再通过 `IncidentExtras` 注入 `create_incident_bundle`；
- **`file_seq` 编号规则（默认假设 Q15-A）**：按本次运行 `resolved_paths` 的稳定排序序（与批报告文件序一致），**1-based**；请求序为文件内原始 `request_number`；L1 契约测试锁死，禁止中途改基数；
- **C 类硬件标识分级（F-23）**：在 `repro.http` 与日志中模板化为 `{{device_sn}}`，在 `report`/`snapshot` 中保留现场值以利现场排障。

### 4.4 `replay` 脱敏回填、前置接口获取与双场景契约（Q8 已裁决）

复现包 `snapshot.json` 恒为 `masking = secrets`。围绕「静态凭据手写配置」与「动态凭据前置接口获取」两类场景，冻结如下双路径契约与用法示例：

1. **回填优先级与硬门禁（`rupost replay`）**：
   - `replay` 新增 `-e/--env` 与 `--var K=V`；发送请求前扫描请求头 / URL / Body 中的 `[REDACTED]`。
   - **变量名匹配顺序**：① 优先查 `ExecutionSnapshotEntry.redacted_var_hints` 记录的原始变量名（如 `@capture my_jwt` 注入的头优先按 `my_jwt` 回填，解决默认命名不一致盲区）；② 未记录 hint 时按 `HttpGenerator` 同名规则（如 `Authorization: Bearer [REDACTED]` → `auth_token`、`X-Api-Key: [REDACTED]` → `api_key`）从 `-e` / `.env` / `--var` 回填。
   - **未回填报错引导（Blind Spot #1）**：任一 `[REDACTED]` 未能回填，在发请求前直接 `return Err(RupostError::SeedInputError(..))`（**exit 2**，绝不外发 `[REDACTED]`）；若检测到该条目 `has_upstream_deps == true` 且包内存在 `repro.http`，报错信息必须显式给出可复制引导命令：
     ```text
     [ERROR] 快照第 #2 条请求含未回填的脱敏凭据（变量: my_jwt / auth_token），已拒绝外发。
     提示：该请求依赖前置接口（如登录/状态推进）获取动态凭据，请改用：
       rupost t ./inc/repro.http -e dev --log-source ...
     若需强制对照快照 Diff 重放，请手写传入静态凭据：
       rupost replay ./inc --target http://127.0.0.1:8080 --var my_jwt=<TOKEN>
     ```

2. **场景 A · 静态凭据手写配置（适用 `rupost replay`）**：
   - **适用**：固定测试 API Key、Basic Auth、签名私钥，或开发者临时传入一个有效 Token 对照生产快照做 `body_diff`。
   - **配置（`rupost.toml`）与命令示例**：
     ```toml
     [environments.dev]
     api_key = "dev-local-key-123"
     ```
     ```bash
     # 1) 从本地 dev 环境自动回填 [REDACTED] 后重放并抓取本地日志
     rupost replay ./inc --target http://127.0.0.1:8080 -e dev --log-source file:///tmp/app.log --explain

     # 2) 临时覆盖某个特定凭据（--var 优先级高于 -e）
     rupost replay ./inc --target http://127.0.0.1:8080 --var my_jwt="eyJhbG..."
     ```

3. **场景 B · 动态凭据 / 前置接口获取（适用 `rupost t ./inc/repro.http`）**：
   - **适用**：凭据依赖前置 `/auth/login`、`POST /oauth/token` 动态签发（JWT / CSRF / Cookie），或故障依赖 `建单 → 支付 → 发货(500)` 状态机推进。
   - **包内产物示例（`./inc/repro.http` 自动生成）**：
     ```http
     # Variables: base_url, login_user, login_password

     ### 1. 前置登录获取动态凭据
     POST {{base_url}}/api/auth/login
     Content-Type: application/json

     {"username": "{{login_user}}", "password": "{{login_password}}"}
     # @capture my_jwt = jsonpath "$.data.token"

     ### 2. 触发 500 的目标接口
     GET {{base_url}}/api/orders/ship
     Authorization: Bearer {{my_jwt}}
     ```
   - **运行示例**（只需在 `dev` 环境配好静态账号密码，动态 `my_jwt` 由第 1 条自动签发注入）：
     ```bash
     rupost t ./inc/repro.http -e dev --log-source docker://order-svc --explain
     ```

4. **P1 预留增强**：若后续需要同时保留「前置登录获取动态 Token」与「`replay` 逐条 `body_diff` 比对」，在 P1 阶段评估为 `replay` 增加 `--pre-exec <http_file>` 先执行登录脚本并注入上下文。

---

## 五、安全架构与 `architecture_fitness_test` 预登记

### 5.1 安全红线清单（§13 对齐）
| 威胁 | 硬防线 | 对应测试 |
| :--- | :--- | :--- |
| 恶意仓库 `rupost.toml` 埋 `cmd://` / `file:///etc/passwd` / 内网 SSRF（F-20） | 仓库配置内**全部**日志源默认禁用，必须 CLI `--allow-project-log-sources`（`~/.rupost/logs.toml` 属 trusted） | 哨兵文件未创建 + 未授权拒绝读本地文件/HTTP |
| 容器名 / K8s selector 注入 | 纯 `argv` 传参 + 字符白名单 `[A-Za-z0-9._:/=,-]`（拒绝 `;\|&$()\`..` 与换行） | 注入样本表驱动拒绝 |
| 外部日志洪泛 / 卡死进程 | 10s `ProcessGroupGuard` 强杀 + 2MB 流读取硬停 + 64KB/200 行输出截断 | sleep 30 超时回收 + 5MB 洪泛截断 |
| 日志/复现包泄漏凭据或 PII | 全量过 `RedactionPolicy` + `mask_pii` + ANSI 剥离 + HTTP 源拒绝明文 token + `Secret` `@capture` 入脱敏集 | 异构 Python 全目录 0 明文扫描 |
| 硬件配置字面量脏写现场 | `SeedKind::Site` 预渲染强检 **exit 2** + `preflight` 正则强检 | Mock 收到 0 请求断言 + exit 2 |
| 现存脱敏漏口与标识补齐（S2–S5） | ① `report/json.rs` 接入项目 `RedactionPolicy` + `@sensitive`，补 `mask_pii`/`mask_inline_secrets` 与 `masking` 标识；② `redact_url_audited` 解析失败降级 `mask_inline_secrets`；③ `mask_snapshot_entry` 敏感非 UTF-8 Header 强制 `[REDACTED]` | 模板 URL 脱敏、非 UTF-8 敏感 Header、JSON 报告 `@sensitive` 单测必红 |
| 子进程环境变量泄露（G13） | `cmd://`、`plugin://`、`--on-failure` 子进程默认 `env_clear()`，仅透传最小系统白名单（`PATH`/`HOME`/`USERPROFILE`/`LANG`/`TERM`/`TMPDIR`/`KUBECONFIG`/`DOCKER_HOST`）+ `RUPOST_*` + 配置显式 `pass_env` | 子进程无法读取父进程 `AWS_SECRET_ACCESS_KEY` 断言 |
| 外部 AI 推理数据出境（G14） | `rupost-ai` 出网前统一强制过 `RedactionPolicy` + `mask_pii` + `explicit_secrets` 兜底，绝不依赖调用方自觉 | 发送给 Mock LLM 的 Payload 0 明文凭据/PII 扫描 |
| 浏览器 `storageState` / HAR 越权与过期（G12, P1） | 导入 `storageState.json` 严格按 RFC 6265 `domain`/`path`/`secure` 过滤，跳过过期 Cookie 并告警；`HarImporter` 强制二次清洗 Query/自定义头/Body（补齐 Chrome 原生导出盲区） | 跨域 Cookie 不发送、过期告警、HAR Query Token 脱敏单测 |

### 5.2 `tests/architecture_fitness_test.rs` 依赖边与退出码预登记（F-21）
* 新增模块 `logs` 允许出边：`("logs", "diagnostics")`, `("logs", "error")`, `("logs", "http")`, `("logs", "platform")`, `("logs", "plugin")`, `("logs", "security")`, `("logs", "utils")`, `("logs", "variable")`（**不依赖 `cli`/`web`/`tui`/`runner`**）。
* 新增模块 `preflight` 允许出边：`("preflight", "error")`, `("preflight", "http")`, `("preflight", "security")`, `("preflight", "utils")`, `("preflight", "variable")`（**不依赖 `cli`/`runner`**）。
* 既有模块新增入边：`("runner", "logs")`, `("runner", "preflight")`, `("history", "logs")`（`LogArtifact` 类型若放在 `history` 侧则可去掉此边——**优先把 `LogArtifact` 定义在 `history/incident` 旁路 DTO，避免 `history → logs`；仅当必须复用 `logs::types` 时才登记该边**）。
* **禁止** `("ai", "logs")`：`rupost-ai::FailureContext.log_excerpt` 仅为 `Option<String>`，由 `runner`/`cli` 在调用前完成抓取、脱敏与 4KiB/40 行截断后再传入，保持 AI crate 不感知日志源实现（Clean Architecture）。
* `repro.http` 由外层 `cli/suite_presenter` 经 `IncidentExtras` 注入 `history::create_incident_bundle`，保持 DAG 零环。
* 错误变体遵守 N1 棘轮：新增 `RupostError::PreflightFailed(String)`、`RupostError::SeedInputError(String)`、`RupostError::LogSourceError(String)`，三者（其中 `LogSourceError` 仅配置期错误）在 `main.rs` 注册为 **exit 2**；**`RupostError::Other` 零净增（维持基线 59）**。
* **TCP 探活**：`[[preflight.endpoints]]` 支持 `url = "tcp://host:port"`（或独立 `scheme = "tcp"` 字段，实现时二选一并锁单测）；HTTP(S) 探活复用 `reqwest`，证书剩余天数门禁复用 `diagnose`。
