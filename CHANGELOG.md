# Changelog

All notable changes to RuPost are documented in this file.

Format based on [Keep a Changelog](https://keepachangelog.com/); versioning follows [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- **README 终端演示 GIF**：在 `README.md` 与 `README.zh-CN.md` 顶部嵌入 `doc/assets/rupost-demo.gif`，便于在 GitHub 与外部渲染器中直接看到 CLI 工作流。该资源从 crate 打包中排除。
- **英文 README 与 `llms.txt`**：`README.md` 改为完整英文项目说明，原中文 README 保留为 `README.zh-CN.md`，两份文件顶部提供 `English | 简体中文` 切换。仓库根目录与 GitHub Pages 同步提供 `llms.txt`，便于国际用户与文档索引器读取安装、工作流与限制说明。
- **Cargo.toml 发布元数据**：补充 `homepage` 指向 `https://zseyen.github.io/rupost/`，并从 crate 打包中排除 `.zcode/`、`.vscode/` 与 `.config/` 等本地/开发产物。

### Changed

- **安装文档补齐 Docker 与 Windows**：README 与快速上手指南写明 `ghcr.io/zseyen/rupost` 的拉取、挂载与访问宿主机方式，以及 Windows 需手动下载 `rupost-x86_64-pc-windows-msvc.zip` 并校验 `.sha256`（`install.sh` 不覆盖 Windows）。
- **README 顶部徽章改为 GitHub Release**：当前未发布 crates.io，顶部徽章改为 GitHub Release 版本并链到 Releases，避免继续指向返回 404 的 `crates.io/crates/rupost`。
- **插件 TOFU CI 预信任步骤**：插件架构文档 §3.2 与调试指南 §12 写明 `~/.rupost/tofu-commands.txt` 行格式（`<插件可执行文件 canonical 绝对路径> <SHA-256 十六进制>`），并注明 Unix 上该文件须为 `0600`。

### Fixed

- **`init sse` / `init llm` Markdown 模板本机链接**：生成物交叉引用改为 `rupost init llm` / `rupost init sse` 指引，不再写入开发者本机 `file://` 路径。守护测试见 `tests/template_test.rs`。

## [0.6.4] - 2026-12-28

### Fixed

- **GitHub Action 复现包上传安全**：仅当本次运行新建了完整复现包时才设置 `incident-dir`；拒绝已存在路径、符号链接及复现包清单之外的文件。回归测试见 `tests/github_action_smoke.sh`。
- **安装脚本版本解析限流**：根目录 `install.sh` 与 GitHub Action 安装脚本优先通过 GitHub Web 重定向解析最新版本，失败后回退到支持可选 token 的 REST API，并为 curl 请求增加重试，保留强制 SHA-256 校验。
- **GitHub Action 布尔输入校验（#48）**：`strict-vars` / `fail-fast` / `contract-strict` 接受大小写不敏感的 `true`/`false`；无法识别的值在发请求前 exit 2。
- **GitHub Action 独立报告文件（#46）**：每次调用写入独立 JSON 报告；本次未生成报告时不再引用上一次结果。
- **测试路径不存在改为 exit 2（#49）**：`路径不存在` 归入输入错误，避免 CI 把它当成断言失败。
- **`repro.http` 保留原始断言（#45）**：未修复的失败用例重跑不再因为只剩状态码断言而假通过。断言写回源文件中的原文，避免把插值后的凭据写进复现包。
- **未回填 `{{repro_*}}` 不再假通过**：复现包占位变量未提供时拒绝按字面量外发。
- **replay 回填名与 repro 捕获名对齐**：原始请求占位符（如 `tok`）不再被改写成另一套捕获名（如 `token`）。混合字面凭据的请求头提示不会原样写入导出文件；多个下游占位符不一致时保持单一 `@capture` 名。
- **`--strict-vars` 拒绝外发文案**：错误不再写「已按字面量发送」。
- **`diagnose --report` 校验**：仅接受 `terminal|json`，非法值 exit 2。
- **diagnose TTFB 失败不再重复「网络错误:」前缀**。
- **`file.http#Name` 片段**：文件存在时按 `@name` 选择请求。

### Added

- **信号中断契约收口（N10 / #31）**：明确 `SIGINT` / `SIGTERM` 交由 OS 原生信号语义终止（POSIX Shell 惯例 `130` / `143`，保持 Shell 协作退出），并以原子落盘与集成测试锁死不留半截复现包或快照工件。README 与调试指南同步写明：`130` / `143` 是中断惯例，业务成败仍只看 `0 / 1 / 2`。
- **官方 GitHub Action（C2）**：新增仓库根目录 `action.yml`，按 runner 架构下载并校验 Release 产物（或使用已有 `binary`），映射现有 `rupost t` 旗标，把 `--report json` 渲染进 Step Summary，并在失败且产出 `--incident-out` 时上传复现包。
- **GitHub Action 上传控制（#47）**：新增 `retention-days`（默认 14）与 `upload-incident`（`bundle` / `report` / `false`）。`upload-incident` 大小写不敏感，无法识别的值在发请求前 exit 2，避免 `False` / `Report` 回落到整包上传。

### Changed

- **`init smoke` 首跑指引与模板注释（#34）**：`TemplateStrategy` 新增 `next_step_hint`，`rupost init smoke` 完成后明确提示 `rupost.toml` 默认目标 `http://127.0.0.1:8080/health` 与 `--var base_url=` 覆盖口令；模板头部补明 `!contains` / `!exists` 的 `absent -> pass` 语义。
- **`--fail-fast` 粒度说明与 v0.6.x 迁移指南收口（#34）**：统一 `rupost test --help`、`cli_test_flags.md`、`batch_testing.md` 对 `--fail-fast` 文件粒度早停（保留失败文件内完整诊断）的表述；`debug_guide.md` §12 版本标题对齐 `v0.6.3` 并补全 N10、`--strict-vars` 与 `--fail-fast` 契约说明。
- **`--only` 依赖工作流说明（#34）**：`debug_guide.md` §1.3 明确单跑依赖请求需配合 `--with-deps` 或 `--var-state`，避免前序 Login 被 skip 后误判 401。
- **文档与帮助对齐当前契约（#50–#55、#34、#52）**：默认源码构建需 `--features full` 才含 TUI/Web/AI；调试指南、手动测试指引与 README 可选工作台已注明该差异。复现包错误前缀、文件清单、重放比对、入门示例、测试命令、SSE/LLM/插件/WS 示例与 `SECURITY.md` 支持版本已按当前实现修正。`manifest.artifacts` 继续表示 schema 1.0 核心三文件，完整清单以 `artifact_digests` 为准。

## [0.6.3] - 2026-12-15

### Added

- **复现包 `repro.http` 作用域占位变量（N2b / 方案 Y）**：新增 `HttpGenerator::generate_for_repro` 与 `ReproSecretAllocator`，将复现包 Header、URL Query/Fragment、JSON Body 与 `application/x-www-form-urlencoded` 表单体中未命中 T2 `@capture` 的凭据敏感字段统一模板化为 `{{repro_<slug>}}`（跨请求同值复用、同键异值递增、预占 `base_url` 与上游捕获名防止与本地 `.env` 撞车）；PII 字段保持 `***` 掩码且包内 0 明文凭据。
- **URL Path 段 T2 链式溯源（F1 / W14 闭环）**：`src/generator/trace.rs` 与 `http.rs` 支持对 URL Path 整段执行精确匹配（兼容 `{{base_url}}/...` 与 `https://host:port/...`，支持订单号及 UUID 资源 ID 路径自动生成 `@capture` 与 `{{var}}`，同时以熵阈值避免 `/v1/items` 等短段误伤）。
- **零构建双语产品官网（`website/` + GitHub Pages）**：新增静默零构建官网（中英切换、深浅主题、真实可运行示例与 CI 部署模板）、`.github/workflows/pages.yml` 与 `tests/website/landing_test.mjs` 契约门禁测试。

### Changed

- **残留非上游 Cookie 注释化（F2 / 方案 B）**：上游 `Set-Cookie` 接管会话后，若下游 `Cookie:` 头仍有非上游 Cookie 残留，对其中的敏感键值先掩码为 `[REDACTED]` 并将整行注释化（附明确说明），避免生成误导性的 `cookie: {{cookie}}` 并在回填后覆盖 Cookie Jar 导致 403。
- **统一配置期错误变体 `RupostError::InvalidConfig`（F3）**：新增 `InvalidConfig` 并注册为 **exit 2**；`Client::try_new` / `try_with_cookie_store`、`TestExecutor::try_*`、`parallel`、`replay` 与 `diagnose` 共用 `validate_ssl_cert_file_env()` SSOT 预检，在 `SSL_CERT_FILE` 缺失或无有效 PEM 证书块时统一返回可读错误与 exit 2，彻底消除 panic（SIGABRT）。
- **产品叙事收口（楔子优先）**：README / quickstart 首屏强调 `init smoke`、`test`、`--incident-out`、`replay`；TUI / Web / AI / Plugin 降为可选工作台与扩展。CLI `tui` / `web` / `ai` 帮助文案标注 `[optional]`（未 `hide`，避免脚本破坏）。
- **插件 SPI 广度冻结**：`doc/community-plugins.md` 诚实标注「仅官方样板」；ADR-004 追加不新增协议字段/管线阶段的冻结条款。
- **Cargo features 切分默认二进制（P0-1 / ADR-013 修订）**：`default = ["cli-core"]`；可选 `tui` / `web` / `ai`；meta-feature `full` 启用全部可选面。默认构建不再链接 `ratatui`/`crossterm`/`tower-http`；GitHub Release、`install.sh` 与 musl 体积门禁继续产出 `full` 单二进制。安装示例：`cargo install rupost`（slim CI 面）或 `cargo install rupost --features full`（全能）。未编译的 `tui`/`web`/`ai` 子命令从 `--help` 省略；`--explain`/`--triage` 在无 `ai` feature 时 exit 2 并提示重建。
- **脱敏出口 SSOT 收口（P0-4）**：history 快照掩码、replay Smart Diff 路径键掩码、预检 detail 出口统一强制经 `RedactionPolicy`（`mask_header_map` / `mask_value_by_key_path` / `mask_assertion_expression` / `mask_free_text_with_explicit_secrets`）；删除 `replayer/diff` 平行 `mask_by_key` 与 `snapshot_mask` 内平行 Header/断言表达式实现，自由函数 `redact_assertion_value` 改为委托内置策略全量自由文本脱敏。
- **显式密钥按值擦除优先于自由文本启发式**：`mask_free_text_with_explicit_secrets`、explain 断言面与 snapshot 出口统一「先精确替换、再 PII/内联形态掩码」，避免手机号等规则切开回显凭据后精确替换失配残留前后缀。
- **贡献者门禁分层（P1-8 / P1-9 / P1-10）**：新产品特性默认只进 CLI 核心（ADR-015）；`report/` = 工件、`reporter`/`suite_presenter` = 终端呈现；TUI/Web/AI 集成套件经 Cargo features `cli-core`/`tui`/`web`/`ai`/`full` 从默认 `cargo test` 拆出，由 CI `test-ui-ai`、nightly 与 `tests/release_preflight.sh` 覆盖（协议/SSE/WS 仍在 PR 核心门禁）。
- **`rupost test` 旗标帮助分层（P1-6）**：常用 `--env`/`--var`/`--report`/`--fail-fast`/`--strict-vars`/`--incident-out`/`--contract-*` 保持默认 Options 靠前；日志取证、seed/preflight、插件严格、快照脱敏覆盖、会话钩子归入 `Advanced:*` clap `help_heading`（不改名、不删除）。指南见 [`doc/guides/cli_test_flags.md`](doc/guides/cli_test_flags.md)。
- **Examples 金路径收敛（P1-7）**：默认维护面收至 `examples/showcase/` + `post_deploy_gate/` + `run_all.sh` 最小自证集（TLS / 变量 / DAG / SSE / 插件 / incident / 部署后门禁）；其余场景标进阶见 [`examples/ADVANCED.md`](examples/ADVANCED.md) 与可选 `run_advanced.sh`。nightly `showcase-dogfood` + `run_all` 自证面不塌缩。

### Fixed

- **跳过静态/低熵响应头的 T2 误捕获（F4）**：`trace.rs` 过滤 `Content-Type`、`Cache-Control`、`Server`、`Access-Control-Allow-*` 等低熵传输响应头，避免生成无意义的 `@capture content_type`（保留 `Set-Cookie` 提取 `cookie.<name>` 与动态高熵头）。
- **跨平台路径归一化与复现包 `manifest.json` 可移植相对路径（F5-a）**：在 `src/utils/path_guard.rs` 统一 `strip_base_prefix`（懒加载 `canonicalize`）、`to_portable_relative_path` 与 `display_relative_to_cwd` SSOT，同时识别 Unix `/` 与 Windows 盘符路径并收敛 `report/contract.rs`、`runner/utils/path.rs`、`history/incident.rs` 与 `snapshot_io.rs`；`IncidentBundleError` 文案改为中性 `"故障复现包错误: {0}"`。
- **修复测试插件硬链接并发权限竞态（`B-SIG9`）**：`tests/common/mock_plugin.rs` 将 `0o755` 权限设置前移至模板二进制原子发布之前，消除高并发 `execve` 期间偶发 `SIG9` 假红。
- **诊断与断言体验清理（F6-a/b/c/d）**：消除 `diagnose` 内部多层 `"网络错误:"` 重复前缀；移除内联请求失败时的冗余 tracing `ERROR` 日志；修复数组 `contains` / `!contains` 失败提示语病并附带截断后的实际数组预览；`DiagnosticsProber::connect_tcp_staged` 支持遍历全部解析 IP 自动回退（解决双栈 `localhost` 仅连 `::1` 不回退 `127.0.0.1` 的问题）。

## [0.6.2] - 2026-12-09

### Added

- **复现包 `repro.http` v2 与 1-based `logs/` 归档（`#32`、Q15-A）**：`--incident-out` 经 `suite_presenter` 基于内存原值生成脱敏 `repro.http`（含文件前缀闭包、`@depends-on` 上游非 teardown 请求与 `# Variables:` 契约头），连同 1-based `logs/<file_seq>-<req_seq>-<src>.log` 通过 `IncidentExtras` 依赖反转注入 `create_incident_bundle_with_extras`，并全量写入 `artifact_digests` 由 `open_incident_bundle` 校验。
- **`contains` / `!contains` 支持 JSON 数组精确元素成员匹配（`#29`）**：覆盖 HTTP `@assert` 与 WebSocket `EXPECT`，对 `Value::Array` 执行严格标量类型相等的元素成员判断（不做子串模糊匹配，维持 `!contains` 缺字段通过语义）。
- **`--save-snapshot` 对齐 `[history] mode` 并新增 `--no-mask-secrets`（`#30`）**：常规快照落盘默认跟随 `[history] mode` 脱敏策略，支持 `--mask-secrets` / `--no-mask-secrets` 双向覆盖，统一 `0600` 权限并在明文落盘时向 `stderr` 输出告警；`--incident-out` 维持强制脱敏不可关闭。

### Changed

- **生成器 `Set-Cookie` 剥离与 `XSRF-TOKEN` → `X-CSRF-Token` 自动联动（`#32`、G15/Q16-A）**：`src/generator/trace.rs` 与 `http.rs` 在上游存在 `Set-Cookie` 时自动剥离下游写死的旧 `Cookie:` 头改走 Cookie Jar，并识别 `XSRF-TOKEN` 等 CSRF Cookie 自动生成 `cookie.XSRF-TOKEN` 捕获与 `X-CSRF-Token` 引用联动。
- **`rupost replay` 快照基线 Diff 语义澄清（`#26`）**：状态码与响应对比显式标注 `snapshot baseline` vs `target`；当重放含 `repro.http` 的复现包时，末尾输出 `rupost t <dir>/repro.http` 验修引导。
- **模块拆解与架构消债（C2 / `#16` / `G2` / P1-3 / P1-4）**：
  - 将 `src/runner/engine/replayer.rs` 拆分为 `replayer/{mod,types,request,render,executor,diff}.rs` 六模块，并将 `src/report/html.rs` 样式拆至 `src/report/html_style.rs`，两者均移出生产行数棘轮豁免名单；
  - 将 `src/http/diagnose.rs` 控制台渲染拆至 `src/http/diagnose_render.rs` 并合并 HTTPS/HTTP TTFB 探测逻辑；
  - 将 `__default_scheme` 魔法键（`G2`）替换为 `VariableContext` 显式字段；
  - 清理 `tests/architecture_fitness_test.rs` 失效 `crates/` 扫描与历史编号文案，去除 `src/runner/app.rs` 用户报错中的内部代号 `F-09`。

### Fixed

- **`replay` `body_diff` 摘要内联脱敏**：`replayer/diff.rs` 在 40 字符截断前先执行自由文本与密钥掩码，防止截断后的 JWT 或 `sk_live_` 等令牌绕过规则泄漏至 `stdout` 与 `ReplayEntryResult.body_diff`。
- **JSON 字符串叶子脱敏补漏（PR `#25`）**：`RedactionPolicy::mask_json_pii_in_place` 在字符串叶子节点统一复用 `mask_free_text_and_secrets`，修复非敏感键下厂商 token（如 `sk_live_*`）及内嵌 URL 凭据泄漏到失败报告片段的问题。
- **断言解析期拦截 `===`/`!==` 等连续等号运算符（`#28`）**：`find_operator_span` 拒收比较运算符后紧跟 `=` 的形态，确保 `@assert status === 200` 在载入期直接 exit 2 拒收且 0 请求外发。
- **`rupost diagnose` 对齐 `SSL_CERT_FILE` 自签 CA 信任路径（`#27`）**：构建诊断用 TLS `RootCertStore` 时自动读取环境变量 `SSL_CERT_FILE` 中的 PEM 证书，并在文件不可读或无有效证书时明确报错。
- **认知与 UX 摩擦收口（`#34` ③④）及 CI 稳定性**：`--explain` 未配置 AI 时迁移至 `WarningSink` 并去重（消除带时间戳 `WARN` tracing 噪声）；`rupost tui` 在非 TTY 启动前给出明确可读指引，避免底层 `raw_mode` 报 `ENXIO`；稳定 Windows `cmd://` 超时测试。

## [0.6.1] - 2026-12-07

### Added

- **`rupost preflight` 子命令与 `rupost t --preflight` 短路门控（M1 C2-2，R6）**：支持基于 `[preflight.env.*]`、`--site-file` 叠加的变量严格区分大小写校验（含近似大小写诊断提示）、正则格式校验、文件存在性与 SHA-256 校验、TLS 证书有效期检查及 HTTP/TCP 探活；支持 `--format json` 输出结构化 `PreflightReport`，预检失败统一返回 `PreflightFailed`（exit 2，零业务请求外发）。
- **`# @seed` 三阶段执行机（M1 C2-3，W11/W12/W20/W23）**：`# @seed [env | site | secret | ensure [<probe-url>]]` 四型解析（裸 `@seed` 缺省 env；与 `@teardown` 互斥、POST ensure 必须显式 probe-url——载入期 exit 2）；Stage 1 串行屏障先于主测试（Site 缺变量执行前拦截 exit 2、0 脏请求；secret 捕获产物进脱敏集；ensure 2xx 跳写/404 写入）；seed 产物与 Cookie 会话冻结广播给主测试；任一 seed 失败熔断主测试、teardown 清理权保留；`--seed-only`/`--skip-seed`/`--seed-filter`/`--dry-run`（0 外发 exit 0）；JSON 报告与快照条目新增 `phase` 三态字段（恒序列化、旧文件缺省 main 向后兼容）；契约基线按 `phase != Main` 排除；静态依赖校验（@seed 引用主阶段 @capture 变量即载入拒绝）。
- **否定包含断言 `!contains` / `not contains`（Wave 2 C2-CS-1 / NEG-1）**：
  - 新增 `CompareOp::NotContains`，同时支持 `!contains` 与 `not contains`（大小写不敏感、容忍 `not` 与 `contains` 间任意空白、词边界与引号感知），覆盖 `@assert` 与 WebSocket `EXPECT` 条件匹配。
  - **缺失空满足语义（`absent -> pass`）**：当提取路径触发 `AssertError::PathNotFound` 时返回通过（如正常响应省略 `body.err` 字段时 `body.err !contains "fatal"` 直接通过）；在场字符串命中子串失败、未命中通过；显式 `null`/数字类型/非法 JSON 仍严格失败。
  - **回归边界锁定**：`!=` 在 `PathNotFound` 时仍严格报错失败（`test_evaluate_not_contains_decision_table` 锁定）。
  - **DSL 治理上限固化**：在 `src/assertion/mod.rs` 与 `doc/dev/development_standards.md` §17 明确否定族封顶于 `exists` / `contains`，永久拒绝通用 `not(...)`，后续新运算符须同时满足「不可表达性证明」与「缺失语义显式定义」双门槛。
- **空满足可观测化与 `PathNotFound-on-Compare` 分诊签名（Wave 2 C2-CS-2）**：
  - **终端汇总与 JSON 报告可观测**：当存在否定断言（`not exists` / `!exists` / `not contains` / `!contains`）因路径缺失（`absent -> pass`）通过时，终端摘要（`TestReporter::print_summary` / `print_batch_summary`）显式输出 `N/M 条否定断言为空满足（absent → pass）`；`JsonTestReport` 新增增量可选字段 `absent_satisfied_count`（`#[serde(default, skip_serializing_if = "Option::is_none")]`，为 0 时省略以保持既有 JSON Schema 键集合 100% 向后兼容）。
  - **AI 分诊与 `--explain` 新签名**：`src/ai/rules.rs` 识别因 `Path not found:` / `not found` 失败的比较断言（覆盖 `body.*` 与 `headers.*`），输出 `PathNotFound-on-Compare` 失败签名、归入 `SchemaDrift` 根因簇，并在 `!=` 失败时提示改用 `!contains` 或 `not exists`。
- **多通道分发最后一公里（Wave 2 C2-CS-3）**：
  - **Linux ARM64 静态构建与多架构 Docker 镜像**：`.github/workflows/release.yml` 新增 `aarch64-unknown-linux-musl` 交叉编译产物（`taiki-e/setup-cross-toolchain-action@v1`）与 `packages: write` 权限；新增 `publish-docker` job 复用双架构 `musl` 产物基于 `alpine:3.20`（安装 `ca-certificates` 系统根证书，保障 `reqwest` HTTPS 链路）构建并推送 `ghcr.io/zseyen/rupost`（`:<version>` 与非预发布 `:latest`）。
  - **`cargo-binstall` Windows 产物适配**：`Cargo.toml` 在 `[package.metadata.binstall]` 基础上增补 `x86_64-pc-windows-msvc` `.zip` 覆盖项。
- **冷启动模板、脚手架与 CI 部署后门禁套装（Wave 2 C2-CS-4）**：
  - **`rupost init smoke` 最小门禁模板**：`src/template/` 新增 `SmokeTemplate`（`templates/smoke/`），一键生成包含 `==` / `!contains` / `!exists` 断言的最小 `.http`（及 `.md` 扩展名支持）与合法 `rupost.toml`，全目标共享覆盖保护（冲突时拒绝生成且不留半截文件）。
  - **部署后门禁冷启动套装**：新增 [`examples/post_deploy_gate/`](examples/post_deploy_gate/) 与 [`doc/guides/post_deploy_gate.md`](doc/guides/post_deploy_gate.md)，提供三探针成对矩阵（健康+无泄漏 / 鉴权 Fail-Closed / CORS 隔离）、`--strict-vars` 变量防线、连续 2 次失败迟滞（区分 exit 1 与 exit 2）、`advisory`/`assured` 分级标注，以及公开仓库 `upload-artifact` 脱敏警示（`retention-days: 14`）；接入 `examples/run_all.sh` 本地闭环验证。
  - **README 首屏刷新**：补充 `rupost init smoke` + `!contains` 门禁 30 秒首屏上手路径。

### Changed

- **`install.sh` 版本与平台支持扩展（Wave 2 C2-CS-3）**：支持 `RUPOST_INSTALL_VERSION` 环境变量（命令行 `-v` 优先覆盖）、自动剥离版本号可选前导 `v`（避免 `v$VERSION` 拼接为 `vv...`），并新增 `Linux/aarch64`（含 `Linux/arm64`）→ `aarch64-unknown-linux-musl` 平台探测分支。

- **多值响应 Header 合并提取与三端对齐（G26，行为变更）**：`@assert header.<name>`、`@capture ... header.<name>` 与 TUI `[2] Headers` 此前均调用 `HeaderMap::get()`，面对重复 `Access-Control-Allow-Origin` 或多条 `Set-Cookie` 等同名多值响应头时静默丢失第二条及后续值，且断言端使用 `.to_str()` 对非 ASCII 头报错。现收敛至 SSOT（`http::extract_header_joined` / `http::collect_header_values`）：提取与捕获按 RFC 7230 §3.2.2 保持原序以 `", "` 合并并统一 UTF-8 lossy 解码，TUI 按原序逐条多行展示全部值。**迁移提示**：若原有精确相等断言 `header.X == "..."` 针对多值头且依赖旧的“仅取首值”行为，需更新期望值或改用 `contains`；`Set-Cookie` 等含日期逗号的头值合并后亦含外层 `", "` 分隔。
- **响应体内存上限（外部走查 N6，行为变更）**：响应体此前 `text()` 无上限整读（64MB 响应峰值 RSS 134–153MB）；现默认 **1MiB** 有界读取——满后继续读到 EOF **边读边丢弃**（连接正常收尾、内存有界），超限 body 保留截断前缀 + 结果注入显式警告 `response body truncated at …`（禁止静默截断）；状态码断言不受影响（用户裁决 2026-12-07：1MB 默认 + 截断警告语义）。配置：rupost.toml `[http].max_response_body_bytes`（省略或 0 = 默认；进程内首读冻结，与全库 rupost.toml 启动期一次性读取语义一致）。套件执行与 replay（`client.execute`）两链路同源覆盖（SSOT `read_body_capped`，边界单测含恰等上限对照）；replay 链路截断由与快照的比较差异显式暴露。SSE/WS 流式路径不在此限（独立面）。
- **diagnose JSON 耗时字段毫秒整数化（外部走查 N11，值形态变更）**：`diagnose --report json` 与 JSON 测试报告内嵌 `diagnose_report` 的五个耗时字段（`dns_lookup_duration`/`tcp_connect_duration`/`tls_handshake_duration`/`ttfb`/`total_duration`）从 `{"secs":…,"nanos":…}` 对象改为**整数毫秒**（u64；`Option` 缺省仍为 `null`）——旧形态对 JSON 消费者不可读，与快照侧 `TimingWaterfallUs` 整数微秒口径对齐；**字段名不变**（diagnose 14 键 schema 集合稳定，`report_schema_test` 语义锁随批翻转）。本类型无反序列化消费者（grep 证），离线旧 JSON 需按旧形态读取。

### Fixed

- **脱敏完整性专项（外部审计 N14/N4/N16/特征化 A，AF-3 批次）**：
  - **N14**：`mask_inline_secrets` 原先只认键名锚定——裸厂商 token（`sk_live_*`/`sk-*`/`ghp_*`/`github_pat_*`/`AKIA*`，确定性前缀保留）、裸三段 JWT、带引号敏感键值（`secret="…"`）全部原样泄漏；现值形态规则进默认掩码链（守卫类排除 `-`/`_` 防标识符内嵌误伤），logs query 输出即修。
  - **N4**：服务端回显 `Authorization` 的场景下，短 token（<10 字符）躲过一切形态规则直通全部失败出口——新增**按自身凭据值掩码**通道（`TestResult::own_credential_values`，敏感请求头原值），应用于断言 raw/message/expected/actual、失败 body 片段、error 与终端失败详情；`@no-redact` 放行、`@sensitive` 纳入；junit/html 经单一管线继承（首批原称含 incident，但快照面当时未覆盖，见下条 N4-partial 补修）。
  - **N4-partial（外部走查 2026-12-07 回流）**：AF-3b 首批只修了报告面——incident 复现包/常规快照（`save_batch_snapshot`）的响应体镜像仍含回显凭据；现自身凭据值并入快照按值掩码清单（与报告面同源同通道），`snapshot.json` 的响应体/断言 actual 同样按值精确拦截（红灯 `incident_bundle_snapshot_never_leaks_echoed_authorization`）。
  - **N4 出口闭环 A1（2026-12-07 全库审计）**：按值掩码通道此前只覆盖报告面与快照面——**AI `--explain` 外发上下文**（`build_context` 全文本出口叠加 + `sanitize_failure_context_outbound` 补 `log_excerpt` guard）、**`rupost ai --last` 上下文**（`entry_to_context`）、**`[history] mode = "redacted"` 落盘**、**TUI Ctrl+S 快照**（body/error.message）四个漏网出口现统一接自身凭据值通道（SSOT `collect_sensitive_header_values`，提取口径与报告面单点定义，`own_credential_values` 改为委托）；已知边界：8 字符级**裸值**（无 `Bearer ` 前缀的独立形态）不在按值通道覆盖内（与既有决策表契约 100% 一致），登记 future_backlog M 节。
- **TUI 裸字节切片 panic 清零 A2（2026-12-07 全库审计）**：WS/SSE 流式视图 `raw_str[15..]` 魔法偏移在窄窗格（宽度 <13 列）折行或字节 15 落入多字节字符内部时确定性崩溃；编辑器标题 `&entry.id[..8]` 在多字节 id 下同源崩溃——分别改为前缀剥离（`strip_prefix`，零魔法偏移）与 SSOT `truncate_chars`（`TestBackend` 离屏红灯锁定）。
- **DRY/UTF-8 保真收口 A3（2026-12-07 全库审计）**：`logs::collect` 日志源 URI 改为大小写无关匹配，大写 `HTTP://`/`HTTPS://` 不再被误拒为未支持 scheme；`ai::context` 请求头改按 UTF-8 保真读取（合法中文头不再被退化为 `(binary)`，仅非 UTF-8 原始字节回落）；`cli::plugin_route::is_url_token` 复用 `has_http_scheme` 并消除 `.to_ascii_lowercase()` 堆分配。
  - **N16（行为变更）**：脱敏快照中无回填线索（`redacted_var_hints` 为空）的 `[REDACTED]` 头，重放原先**字面发送**给服务端（exit 0 + 误导性「遗留快照」警告）；现 fail-closed——发送前拦截 exit 2、0 外发，错误按「有无 hints」分流（有 → `--var KEY=VALUE` 回填；无 → `--var-state` 重录，`--var` 对无模板快照不可行）。
  - **特征化 A**：`open_incident_bundle` 完整性校验原先只验 `snapshot.json`——现扩展到 manifest 登记的**全部**产物（`report.json` 篡改同样指名拦截）。
  - patch 语义判据：本批全部是「修错误行为（泄漏/字面外发/校验缺口）」，patch 合法（v0.5.2 F0 先例：挂死/错误退出码修复同批）。
- **logs 证据保真（外部审计 04/N13，AF-4）**：
  - **N13（行为变更）**：`file://` 日志源主路径缺件/不可读从「未命中 exit 1」改「来源错误 exit 2 并指名路径」——Agent 不再混淆「路径写错」与「没有事件」；轮转候选缺失保持静默补读。
  - **04（行为变更）**：`logs query --path` 缺省由 `/` 改为空——空值或 `/` 均不再当全匹配通配（旧默认使级 2 几乎全命中、200 行预算按时间正序耗尽，尾部 ERROR 必被截断）；超预算窗口**错误事件优先保留**（选中子集按时间序回排）；截断时新增丢弃计数提示（含错误标记条数），`LogFetchResult` 增 additive 字段 `dropped_error_events`。
- **校验先行（外部审计 N2，AF-5）**：全部 `@assert` 运算符语法在套件载入期严检——语法错误 exit 2、0 请求（此前请求已发出后才在求值期失败）；`rupost ast` 同步输出诊断并对非法断言 exit 2（原静默 exit 0）；错误信息指名断言所在真实行号（原误报 line 0）。
- **无子命令退出码契约归位（外部走查 N8，行为变更）**：`rupost` 不带子命令从「tracing 诊断行（带时间戳/模块路径）+ exit 1」改为干净 stderr 文案 + **exit 2**——与用法错误家族对齐（`--concurrency 0`→2、缺 file 源→2、非法 `@assert`→2）；执行失败仍 exit 1（`test_execution_failure_still_exits_1` 对照组守护保持绿）。外部 e2e `test_no_args_is_error_exit1` 锁旧行为，需重基线。


- **`cmd://` 日志源 stdout 超过 64KiB 管道缓冲死锁（外部审计 N15）**：`StdCommandRunner` 的 stdout/stderr 改为读线程与 `try_wait` 轮询**并发**——修复前「先 wait 后读」会让写满 64KiB 缓冲的子进程阻塞在 `write()` 永不退出，只能等 10s 超时组杀（`kubectl logs`/`docker logs` 等大输出场景必现）；读侧超 2MiB 上限后继续 drain 丢弃（子进程可自然退出、退出码真实，截断语义不变）；超时错误信息附带已读取字节数（区分「没输出」与「读不动」）；预设源（docker/k8s/journalctl…）超时（`code: None`）不再静默按空结果处理，统一按退出码 -1 报来源错误。

## [0.6.0] - 2026-12-04

### Added（M0 日志取证 · C1-1…4）

- **`[REDACTED]` 凭据回填与发送前拦截**（C1-4，W22）：快照记录敏感头的解析前模板（`redacted_var_hints`，如 `Bearer {{auth_token}}`）；`replay --var KEY=VALUE` 回填真实值（保留 `Bearer ` 前缀，大小写不敏感命中）；**缺回填发送前整批拦截 exit 2（0 外发，字面量 `[REDACTED]` 绝不出网）**；遗留无 hints 快照透传 + 一次性警示（不破坏旧包回放语义）。
- **`test` / `replay` 日志取证接线**（C1-4）：`--log-source`（显式 URI 或 `[logs.sources.*]` 命名源）+ `--max-log-fetches`（抓取预算，缺省前 5 个失败条目，超出注记 `omitted log fetches`）+ `--allow-project-log-sources`/`--allow-project-plugins` 双门控；失败条目抓取经统一安全出口（ANSI 剥离→RedactionPolicy→mask_pii→40 行/4KiB 截断）注入 stdout 与 `FailureContext.log_excerpt`（AI 归因面）；replay 取证先行——不随回放匹配结果起落；`replay <目录>` 打开 incident 复现包，缺件/篡改（snapshot.json sha256 对 manifest 摘要）即 exit 2 指名文件（W21 完整性门）；`logs query --source <URI> --since 5m` 相对窗口形态。
- **安全门控（本轮审计修复）**：`plugin://` 项目目录发现须 `--allow-project-plugins` 显式放行（恶意仓植入插件封堵，用户 `~/.rupost/plugins` 免门控）；命名源 `type` 字段规范拼写（`source_type` 兼容别名）。
- **日志取证核心管道 `src/logs/`**（C1-1，02 §2.2 接口冻结 v1.0）：`LogQuery`（**无派生 `since_secs`**——执行时刻动态计算，F-12）/三态 `LogFetchStatus`/三模式 `LogMatchMode`/`LogFetchResult`/`LogSourceSpec`（`deny_unknown_fields`——明文 `token` 字段配置即拒）；多行归组（Docker/CRI 前缀剥离、栈帧续行、120 行上限）、两级过滤（级 1 精确关联 ID 命中则窗口噪声不混入；级 2 `[start-slack, end+slack]`+path/错误标记）、安全出口流水线（ANSI 剥离→RedactionPolicy→mask_pii→截断）；`[logs]` 配置（`~/.rupost/logs.toml` 优先于项目 rupost.toml，`time_window_slack_secs` 缺省 2、越界 0..=300 配置期拒绝）；`LogSourceError` → exit 2。
- **Tier 1/2/3 日志源**（C1-2/C1-3）：`file://`（64KB 块逆向读、2MB 上限、lossy UTF-8、轮转补读、时区）；`http(s)://`（loki/es/custom 预设、`token_env` 仅 env 名、`wait_ms` 首查退避一次）；`docker://|compose://|k8s://`（纯 argv 冻结模板+目标白名单）；`cmd://`（跨平台占位符、无 shell、10s 超时+进程组组杀+2MB 截断）；`plugin://`（manifest 须显式 `capabilities=["log_source"]`——F-24，Stdio IPC 无派生字段，输出强制二次脱敏）。
- **`rupost logs query` 子命令**（C1-4 切片 1）：显式 URI 或命名源查询，命中 exit 0 / 未命中 exit 1 / 配置或来源错误 exit 2；`--allow-project-log-sources` 门控与插件同型（仓库配置默认拒绝）。

### Added（F1 断言短尾 · C-F1-1…3）

- **`matches` 正则断言**（C-F1-1，KI-15 承诺兑现）：`body.x matches "^user-[0-9]+$"`——右值为正则模式，regex 线性时间引擎（无灾难性回溯，ReDoS 复杂度护栏天然成立）+ 模式长度上限 512 + 空模式拒绝（防「永远绿」假守护）。**非法/空/超长模式在套件解析期即拒绝（exit 2）**，不等运行期才红；`{{var}}` 模板占位运行期展开，展开后非法按断言失败呈现。`matches` 与 `contains` 同为独立词运算符（`body.matches_flag` 路径名不误切）。
- **`not exists` / `!exists` 反向存在性断言**（C-F1-2）：字段在→红、缺失→绿，两种拼写等价。与 `!=` 的语义分界写死：`not exists` 是结构性判定（显式 `null` 算在场→红），`!= None` 是泛化空值判定（null 与缺失同视→绿）。
- **断言短尾 CI 黑盒守护**（C-F1-3）：`tests_e2e/test_f1_assertions.py` 三态退出码契约（正向 0 / 反向控制组 1 / 非法正则 2）进 `e2e-pytest` CI job，靶场用 rupost 自身 `mock` 子命令自举；quickstart 与 `batch_and_workflow` 架构档案恢复正式语法示例（KI-15 勘误闭合）。

### Changed（M0-Pre 安全底座 · C1-0a/C1-0b）

- **报告管道策略感知升级**（C1-0a，S2/S3）：`@sensitive` / `@no-redact` 请求级标注与项目 `[export.redaction]` 自定义键全线生效于 JSON/JUnit/HTML 三格式报告出口与 stdout JSON；`url`/`error`/`warnings`/`diagnose_report.url` 升级为全量脱敏链（URL 凭据 → 内联键值 → PII）；`redact_url_audited` 遇模板/非标准 URL 解析失败不再原样返回明文（降级键值掩码，S4）；快照敏感 Header 含非 UTF-8 字节强制 `[REDACTED]`（S5）；`JsonTestReport` 新增 `masking` 标识（`builtin`/`custom:<n>`/`snapshot`，旧消费方按未知键忽略即可）。
- **`--var-state` 默认不落盘 CLI `--var`**（C1-0b，B1/KI-14 行为变更）：CLI 注入键值默认排除（防密钥面随文件漂移），**按值**过滤——运行期 `@capture` 覆盖出的新值照常持久化；需旧行为请显式加 `--var-state-include-cli`。
- **非 TTY 环境默认不执行 `--on-failure`**（C1-0b，B4 行为变更）：CI/Agent/管道下外部命令默认跳过并给出 stderr 提示，确认脚本可信请加 `--allow-exec`；交互终端行为不变。
- **失败钩子子进程环境白名单**（C1-0b，G13 行为变更）：钩子脚本不再继承父进程完整环境（防 `RUPOST_AI_API_KEY`/云凭证外泄），仅保留系统 allowlist（PATH/HOME 等）+ `RUPOST_*`（除 AI 密钥）+ `RUPOST_FAILED_*` 锚点——依赖自定义环境变量的钩子请改为在命令内显式取值（如 `printenv` 前置于自身脚本）或经包装脚本注入。
- **`[history] mode` 配置**（C1-0b，Q13）：`session_plaintext`（出厂默认，0600 本地私有）| `redacted`（落盘前对凭据/PII 不可逆打码）；未知取值显式报错（防静默假绿）；git 仓库 `.gitignore` 未声明 `.rupost/` 时一次性安全提示。
- **AI 出网二次脱敏**（C1-0b，G14）：`--explain`/AI 归因出网前对全上下文再兜底一轮 inline-secrets + PII 擦除（独立防线，任一上游环节漂移也不外泄）。

### Fixed（v0.5.2 候选 · 外部审计 Wave A / F0 补丁批）

- **mock 变体级弱网延迟 `@mock-delay`**（KI-19）：文档承诺的延迟模拟能力此前完全没有实现入口；现变体头部区支持 `@mock-delay: <毫秒>`（亦兼容 `@mock-delay 2000` 与 `//` / `#` 注释前缀形态），命中变体后服务端真实等待再返回。上限 60000ms 超限截断并告警；非法取值（`@mock-delay: abc`）启动/重载即报错拒绝，绝不静默无延迟。实测：2000ms → 2.0025s，未配置 → 毫秒级。守护：解析三形态/非法 deny/编译穿透与截断/matcher 透传/真实 HTTP 120ms elapsed 六层测试；`doc/guides/mock_server.md` 与架构档案同步为真实语法（替换从未实现的 `@mock-variant` JSON 虚构写法）。
- **`# @name:Fourth`（冒号无空格）解析**（KI-21）：KI-1c 残余缺口——冒号紧贴名字时整行落入未知指令静默无名（`--only @Fourth` / `export -n Fourth` 全部落空）；现 `:` 与 `=` 同为无空格分隔符回退。实测 `export curl -n Fourth` 命中。
- **空 `@name` 报真实行号**（KI-22）：空名语法错误行号此前恒为 0；现 `parse_metadata_at` 为主线穿入真实行号，报错如 `Invalid metadata at line 1`。
- **`default_env` 回退告警写明来源**（KI-23）：环境两层落空告警此前一律写 `--env <name>`，把配置回退误写成用户传参；现区分来源——回退场景报 `default_env <name>（来自 rupost.toml）…可显式传 --env 覆盖`，显式 `--env` 文案不变。
- **`--explain` 路径缺失归因**（KI-20）：断言引用的响应路径不存在（actual=None）时，归因文本从此前零信息量的「期望 None，实际 None」改为指名断言、提示 Schema Drift/字段层级写错并引导对照响应片段兄弟字段。
- **`--concurrency 0` 拒收**（N1，高危挂死）：并行模式下 `--concurrency 0` 使 `Semaphore(0)` 永久挂起；现 CLI 语法错误 exit 2 快速返回，并行执行器内单点 `effective_concurrency` 兜底钳制（0→1、上限 256，覆盖 TUI/Web 入口）。守护：挂死先实证（8s 仍存活）后修复 + 子进程 e2e 断言 15s 内返回。
- **`import curl` 垃圾输入拒绝**（N7 前半）：裸词兜底此前把任意非旗标 token 当 URL（`notcurl` → rc=0 产出垃圾 `.http`）；现仅容忍真 URL 形态（`scheme://` 或 `host:port`），其余 exit 2 指名示例。合法裸 URL 与显式 curl 前缀不受影响。
- **`ai triage` 非法 `--format` 拒绝**（N7 后半）：`--format yaml` 等未知值此前静默回退 markdown（rc=0）；现白名单 `markdown|json`（大小写不敏感），未知值 exit 2，`report` 与 `snapshot` 两条路径同源校验。
- **单测隔离外部 `RUPOST_HISTORY_DIR`**（KI-24）：workspace 沙箱回退断言此前吃外部环境变量（设了必红，外部回归实证 `left /tmp/x/logs`）；现测试期间移除注入、退出恢复原值，持进程级锁防并行竞态（edition 2024 unsafe 契约）。

## [0.5.1] - 2026-12-02

### Fixed

- **`@name` 解析归一**（外部实测 KI-1/KI-1c）：文档示例写法 `# @name = GetUser` 此前把 `= GetUser` 整段当作名字（`--only @GetUser` / `export -n GetUser` 全部落空、契约基线 id 带 `=`）；`# @name: Other` 与 `# @name=Third` 落入未知指令静默得到 `name: null`。现解析器归一 `= X` / `: X` / `=X` / `@name=X` 四形态并剥掉分隔符，空名显式报语法错误不再静默。守护：五形态 + 空名报错表驱动单测。
- **`rupost.toml` 顶层 `default_env` 全线生效**（KI-2）：README/quickstart 承诺的写法此前只有 Web 工作台读取（且 `VariableConfig` 根本没有该字段，serde 静默丢弃）——CLI `test`/内联/`export`/TUI 均忽略。现字段落地 `VariableConfig`，`build_context` 未显式指定环境时回退 `default_env`（显式 `-e` 永远优先，回落行为与显式 `-e` 一致）。守护：fallback/覆盖/旧 toml 零破坏三态单测。
- **stdout 管道关闭不再 panic**（KI-4）：`rupost t suite.http | head -2` 此前以 `failed printing to stdout: Broken pipe` panic（exit 101）；现终端路径经 panic 钩子按 SIGPIPE 惯例静默 exit 141（`install_broken_pipe_guard`），JSON 报告路径本就走 `Result` 错误链（单行 `[ERROR] IO 错误` + exit 1），两路均无 panic 噪音。实测：1500 请求大输出管道 `head -c 5`，rupost 保留自身测试退出码、stderr 零 panic 文案。
- **内联请求非 2xx 不再丢弃响应**（KI-5）：`rupost GET <url>` 遇 4xx/5xx 此前只向 stderr 输出 `Request execution failed`，stdout 无状态行与响应体（与 `test` 文件模式不一致，curl/httpie 习惯属功能缺口）；现失败同样打印状态与响应体，「非 2xx 视为失败」仅体现在退出码。
- **`install.sh` `fetch()` 补拼 Release 基地址**（KI-17，P0）：真正下载时 `curl -fsSL "$1"` 把裸文件名当 URL（curl 500），即使用户绕过仓库引用问题也会失败；现远程模式统一 `$BASE/v$VERSION/$1`（与 HEAD 探测同源）。
- **User-Agent 跟随发布版本**（KI-11）：默认 UA 此前写死 `rupost/1.0.0`，与 0.5.0 二进制不符；现 `concat!("rupost/", env!("CARGO_PKG_VERSION"))`，守护测试同步改动态断言。
- **「目标已存在」错误提示不再误挂沙箱文案**（KI-12）：`--incident-out` 目录已存在时，`SecurityViolation` 的通用处方（目录穿越/隐藏文件/扩展名白名单）与实际原因无关、误导排障；现 `suggestion()` 按消息上下文给出「请更换目标路径，或先删除既有文件/目录」。
- **系统插件目录不可信告警静默**（KI-13）：合并 /usr 的发行版（Debian 13 等）里 `/bin` 是 `/usr/bin` 的符号链接，`is_trusted_dir` 必判不可信——每个新 HOME 首次运行都在 stderr 打 `跳过不可信插件目录 /bin`；现按字面路径 + 符号链接解析后真实路径双重判定系统目录（`/bin`、`/usr/bin` 等六个），静默跳过告警，其余目录维持告警不降级。

### Changed

- **退出码契约补全（防 CI 假绿）**（KI-6/7/8/9）：`test` 空扫描（路径存在但无 `.http`/`.md`、目录为空）由 exit 0 改为 **exit 2**（输入/工具错误；`--report-file` 不落盘副作用不变，`run_exit_code_test` 同步更新）；`--report`/`--mode` 非法值由静默回退默认改为显式拒绝 exit 2（与 `--timing` 同流）；`history show` 未命中（空库/越界/短 ID 无匹配）与 `export -n` 过滤未命中改以新 `NotFound` 变体非 0 退出。结构化变体同时满足 `RupostError::Other` 棘轮（登记簿 N1），新增 `NotFound`/`FileExists` 两变体零 Other 净增。
- **`generate` / `history export` 默认拒绝覆盖**（KI-10）：两者此前静默覆写目标文件，与 `import`/`export -o`/`init` 的拒绝契约不一致；现补 `--force` 旗标，目标已存在时报 `File already exists: … Use --force to overwrite.`（新 `FileExists` 变体，exit 1）。守护：`history_cli_test` 多次导出补 `--force`，`verify_features.sh` mktemp 占位路径同步。
- **内联 `--debug` 输出网络诊断**（KI-3）：`rupost --debug GET <url>` 此前与不加完全相同（深度诊断报告已生成但内联路径从未渲染）；现与 `test` 文件模式共用裁决序（`diagnose_report` 优先、否则 `print_timing_waterfall` 瀑布，自 `reporter.rs` 抽出为公共函数）。

### Docs

- **用户文档对齐与第三批文档治理**：quickstart 写明 `--var-state` 落盘范围（KI-14）；架构文档断言运算符与实现对齐（删未实现的 `matches`，KI-15）；README 一键安装命令改为先下载再执行（KI-16）；归档 4 份已完成/被取代一次性方案件与 9 份停用/断链 stub，技术裁决沉淀至 `doc/architecture/executed_plans_digest.md` §10，发布/契约/CLI 边界实战教训固化至 `doc/dev/development_standards.md` §14，清零全仓文档间历史断链。

## [0.5.0] - 2026-11-30

### Added

- **发布基建（wedge P3）**：`install.sh`（平台探测 + **SHA256 强校验失败拒装** + `RUPOST_INSTALL_LOCAL` 离线/自证模式，正反双测真机实证）；release.yml 增补 `x86_64-unknown-linux-musl` 静态目标（musl-tools，Docker scratch 场景）；`SECURITY.md`（§11 威胁模型对外窗口：本地单用户 + 网页攻击者边界、数据面纪律、Windows experimental 已知限制、Security Advisory 报告通道）；issue 模板两件（bug 强制 `--version`/复现命令/`--report json` 附件；feature 首问楔子判据并分流命令插件形态，blank issues 关闭）。
- **Dogfood 自证 showcase（wedge P2）**：`examples/showcase/` 四件套——①`httpbingo.md` 真实公共 API 活文档（6 请求：回显/头透传/JSON 往返/非标准状态码契约/捕获链，含 httpbingo 头值数组形态的 JSONPath 索引写法示范）；②`httpbingo_failure_demo.md` **故意漂移文档**（断言 418）演示第二支柱——`--incident-out` 产出 manifest/report/snapshot 三工件、exit 1 由断言决定；③`github_api.md` 公共契约面哨兵（rust-lang/rust 元数据，未鉴权低频）；④`run_showcase.sh` 一键自证脚本（本地双跑全绿）。nightly.yml 新增 `showcase-dogfood` 自托管 job（continue-on-error）——"RuPost 用自己的活文档测真实 API"常态化，W1 活文档验收支柱首份真实证据链闭合。README 首页改 wedge 叙事（定位一句话 + 两件核心能力 + showcase 实况链接，三模形态降为支撑章节）。

- **契约漂移门禁 `--contract-strict`**（gate-closure PRD R2）：漂移（缺失/由通过转为失败）非零 → 整体判失败 exit 1，**红时基线保留不吸收漂移**；clap `requires --contract-baseline`（漏传旗标自身 exit 2）；本次摘要为空（宕机全错运行）不误伤、基线不侵蚀。守护：strict 矩阵（拦截/放行/误伤三场景）+ 摘除门禁变异实证。
- **Web 套件逐条断言明细**（gate-closure PRD R3，走查 F3）：`SuiteItemResult.assertions` 复用 CLI 报告脱敏 DTO——web 批量排障免跳 history 详情即可定位失败断言；空数组不序列化，web API 为内部接口（无跨版本 DTO 兼容承诺）。

### Changed

- **契约基线 id 优先 `@name`**（gate-closure PRD R1，走查 F1）：条目 id 由 `路径#L行号` 改为 `路径@名称`——文档加行/挪动不再产生全量 id 漂移噪音（strict 门禁的硬前置）；无 name 退化行号、再退化序号。**升级注意**：已提交的旧基线一次性全量漂移，升级后首跑重生成基线即可。

### Fixed

- **Web 单块运行响应头保真**（wedge P0 同类查漏）：`/api/v1/run/block` 的 `response_headers` 此前经 `HashMap` 构建——同名多值 Header（如双 `Set-Cookie`）折叠只剩末值，且 `to_str().unwrap_or("")` 使非 ASCII 值静默变空串；现改 `Vec<HttpHeaderDto>` pairs 保序 + `from_utf8_lossy` 读回（与 HistoryDetailDto 同构，前端 `renderHeadersTab` 双形态归一兼容）。守护：多值 + 非 ASCII 表驱动单测；fitness 棘轮新增头值保真四层（丢值两形态硬零 + `.to_str().ok()` 逐文件清单锁 + 折叠类锁存量），扫描域含 workspace 子仓。
- **WebSocket 握手头非 ASCII 不再静默跳过**（wedge P0 同类查漏）：`ws_runner` 此前以 `if let Ok(to_str)` 过滤握手请求头——含非 ASCII 值的头整行丢失，握手请求与文档定义不一致；现统一 `from_utf8_lossy`（提取 `collect_ws_handshake_headers` 纯函数）。守护：lossy + 多值保序单测。

- **非 ASCII 头值 6 文件 8 处消费点 lossy 收口**（wedge P0 T2）：`HeaderValue::to_str()` 仅接受可见 ASCII——过滤使中文等非 ASCII 头值在 8 个消费点静默丢失：mock 条件变体匹配输入（带非 ASCII 头值的变体永不命中、静默落默认）、快照重放请求还原（重放与录制不一致 → 假失败）、generate 溯源证据（值不被模板化、原样硬编码）与 mock 快照变体响应头（回放与定义分叉）、TUI 历史还原（丢行）。现全部统一 `from_utf8_lossy`（与序列化层/importer 先例同语义）。守护：axum 求值上下文 / mock 变体响应头 / restore_request / trace 证据 / TUI 还原 5 处单测，`restore_request` 丢弃臂变异实证必红。
- **同名多值 Header 全链保真**（wedge P0 T1，复现包/历史链正确性）：`history.jsonl` 序列化此前经 `HashMap::insert` 折叠、反序列化经 `HeaderMap::insert` 替换——服务端返回两条 `Set-Cookie`（session_id + csrf_token）落盘/回读后只剩末值，污染 history show / generate / ai triage 消费面与快照重放的响应头比对；现序列化改保序 `Vec<(String,String)>` pairs、反序列化 `append` 回填，**旧 map 形态文件向后兼容**（untagged 双格式）。守护：多值往返 + 旧格式兼容单测 + wiremock 双 Set-Cookie 贯穿 `record → 落盘 → 回读` e2e（`tests/history_fidelity_test.rs`），折叠变异实证必红。
- **WebSocket 桥并发上限**（§11 专项审计 S9）：`/ws/bridge` 此前无连接数上限——恶意网页可向本机端口发起连接洪泛（CSRF/DNS 重绑定场景）；现升级前并发闸门 64 上限（超限 429 + 明确错误文案，升级成功回调内计数增减零泄漏）。取证同时确认 mock 实例上限（8）与 runner 并发 Semaphore 已存在，无需补建。守护：`ws_bridge_admission` 纯函数判定表单测 + 满载 429 接线锁定测试（变异实证）。
- **插件 stdin 凭据面首次披露告警**（§11 专项审计 S4/N-A 收口）：hook 插件的 IPC stdin 全量携带请求态（含 Authorization 头与 `@capture` 捕获变量）——信任模型内是改写请求的功能前提（契约，裁决不提供脱敏选项），但凭据离开进程边界此前零提示；现插件**首次真实 spawn** 时告警一行（每进程每插件一次，`emit_disclosure_notice_once`），隐私边界写入作者指南（plugin_and_extensibility.md §3.3）与协议档案（03 §5.3），行为锁定测试 `test_plugin_stdin_receives_full_request_state` 防契约静默变更。
- **manifest `runtime.interpreter` 裸名限定**（§11 专项审计 S1c）：manifest 此前可声明含路径分隔符或 `..` 的解释器——经 `explicit_interpreter_candidates` 按声明原样定位可执行文件，把代码执行权扩大到 `allow_project_plugins` 同意的 `./.rupost/plugins` 目录之外；现注册期与缓存命中复核**双入口**拒绝（裸名如 `python3` 经 PATH 解析保持放行，空串与 `preflight_runtime` 一致视为未声明；守护套件 `tests/plugin_security_test.rs` 5 用例，反假守护经"校验缺失→2 用例确定性变红"实证）。
- **on-failure 钩子异常事实报告可审计**（#13 尾巴·实证缺口）：钩子超时/非零退出此前仅裸 `eprintln!` 到 stderr——存活产物（`--report json`）零痕迹，CI 消费报告无法审计钩子健康度（同 run 对照：trace 头缺失走 warnings 有痕迹、钩子失败走 eprintln 无痕迹）；现两事实均进 `TestResult.warnings` 随报告/快照落盘（守护测试 `test_json_report_carries_on_failure_hook_warning`）。
- **走查 #6c 契约补齐 + 死测试复活**：批三-6 提交将 `#[test]` 属性错位（`test_corrupt_toml_warns_consistently_across_three_paths` 重复悬挂、`test_try_load_config_file_classifies_missing_vs_corrupt` 丢失属性成死代码）——复活后暴露 `try_load_config_file` 解析失败臂只报根因不带后果；现与 schema 失配臂同口径补齐"环境变量配置未加载，请修复 rupost.toml 后重试"（clippy 双警告清零）。
- **插件子进程密钥透传豁免**（P1-1）：`apply_plugin_env` 此前无条件转发全部 `RUPOST_*` 变量——含 `RUPOST_AI_API_KEY`（真实 AI 密钥）送进任意插件子进程；现 `PLUGIN_ENV_SECRET_DENYLIST` 豁免密钥命名空间（良性前缀透传契约保留，双面守护测试锁定）。
- **replay 双出口脱敏**（P1-3 + verbose 补齐）：传输错误→重放恢复的 mismatch 分支 snippet 此前 `chars().take(200)` 明文；`--verbose` 的 Replayed Response Body 打印同函数内直出明文——两出口现均走 `redact_and_truncate_body` 同源脱敏（e2e 守护：凭据不出 stdout）。
- **`history list --limit` 无界预分配崩溃回归**（P1-5）：O(N) tail 优化把用户可控 n 直通 `Vec::with_capacity`——`--limit usize::MAX` capacity overflow abort；预分配上限 4096 与收集语义解耦（bin 级守护）。
- **插件 params 内核解析**（P1-2，03 §321 契约兑现）：IPC payload 此前原样透传 `directive.params`——照文档写 `secret=env.SECRET` 的插件收到字面量且零告警；现裸 `env.*` 与 `{{var}}` 经内核 SSOT 解析，未解析透传 + WarningSink 告警；缓存键随解析值变化（动态参数正确禁用请求级缓存）。
- **generate OAuth implicit fragment 残口**（P1-4）：`variabilize_url` 仅处理 SPA 形态（`#path?k=v`）——`#access_token=SECRET`（无 `?`）明文落盘而 export 侧同形态已掩码；补齐裸键值 fragment 臂（场景 G 红线）。
- **`--env`/`--plugin-env`/`@plugin` 参数静默失败告警化**（走查缺口 #6 收尾 + 审查扩展）：显式 `--env-file` 缺失/目录/损坏、`rupost.toml` 存在但损坏、SSE/WS 流式日志写失败（once 闸门）、`--var`/`--plugin-env` 非法格式、toml `${VAR}` 未设置、`--env` 两层同时落空——全部告警化（`EnvFileOutcome`/`CliVarOutcome` 决策表 SSOT 封装，四入口各自渲染）。

- **插件域静默失败清偿 + 豁免审计**（批二审查收口）：①`--plugin-env` 空键/缺失 KEY 与 `@plugin` 裸 token（漏写 `=`）从静默丢弃改为告警/ParseError（决策表锁定，合法形态零告警）；②export 脚注新增豁免审计行——`@no-redact` 声明且基础策略本会命中的键，值保留原样但 footer 如实记录 `Exempted by @no-redact (N): k1, k2`（杜绝静默免脱敏；豁免按实际头名精确匹配）。
- **ignore_keys 子串包含豁免**（doc-code 漂移裁决）：doc 承诺"豁免 SUBSTRINGS 模糊匹配"但实现仅精确匹配——现裁决为子串包含语义（精确相等或包含豁免键均豁免模糊层，`next_page_token_v2` 可被 `next_page_token` 豁免；硬键护栏前置不可豁免；`@no-redact` 与 toml 双入口同语义自动升级；粒度自负已在字段 doc 声明）。
- **插件 exit code 透传 e2e + suite 降级自愈守护**：M4 提交信息宣称的 exit-7 透传补上真实 e2e（命令插件 `EXIT_CODE=7` → rupost 透传 7）；D6 自愈语义从注释升格为直接守护（`?optional` + suite 缓存：降级不写槽 → 依赖恢复后自愈成功写槽 → 第三请求命中缓存恰一次真实 spawn，`WAIT_FILE` 门控 + 计数器断言）。
- **TUI 快照目录私有化**：`create_dir_all`（0755）→ `ensure_private_dir`（0700 + 拒绝符号链接）——目录泄露快照文件名清单，文件体此前已 0600。
- **内置子命令集从 clap 派生**：手写 14 正名清单的 alias 盲区根除（t/h/g/d/m/i/template/r/exp/w 此前不在清单——插件注册同名被 clap alias 永久遮蔽：validate 放行、运行不可达、零警告）；现从 `Cli::command()` 派生含全部 alias，validate 对遮蔽点名警告（e2e 锁定）。
- **web simulate 契约注释锁死**：`file_path` 仅作解析器分派从不读盘的边界写入源码——未来升级为服务端读文档必须先接 PathSandbox。

### Refactoring

- **#13 尾巴收口 + 契约引用锚定（批E）**：`runner/on_failure` 2 处、`runner/app` var-state 提示 1 处、`generator/mod` 与 `report/contract` 各 1 处迁移（on_failure 的 `Colorize` 孤儿 import 清理）——非表现层 eprintln 棘轮 12→7（剩余全部为裁决豁免并写入 ci.yml 注释：warning_sink 本体/exporter 待 Web 接入/generator 待签名扩展/--dev 横幅刻意直出）；02/03 契约引用 33 文件统一扩为文档 stem 锚点（`02 §2:135` 行号引用剥除）并新增 CI 守护（裸短引用 + 行号引用 src+tests 全扫，防回潮）。
- **eprintln 四通道收敛主体（架构审查 #13 批A/B）**：`runner/engine/batch.rs` 两处 teardown 通知 → `TestSuiteOutcome.notices`（`SuiteNotice` 结构化出口，app.rs 装配侧派生、`files_map` 移动前计数，终端输出字节级不变，守护测试 `test_suite_notices_carry_skip_marked_and_failed_teardown` 锁定）；`src/ai/*` 20 处 → `tracing`（logger stderr writer 保 stdout 机器可读管道纯净，彩色 glyph 移除）；CI 棘轮基线 34→12（实测值，剩余 12 处存量逐条裁决）。
- **redact SSOT 收口**：删除 `exporter/redact.rs`（2 行垫片）与 `ai/redactor.rs`（18 项 re-export + 15 项独有测试随迁入 `security/redact.rs`），12 个调用文件 import 收敛单一出口。
- **死抽象清理**：`with_observer`（零调用 builder）、MockCompiler lenient `compile()`（生产不可达，17 处测试迁移 `try_compile`）、`ReportGenerator`/`PayloadDecoder` 单实现 trait 塌缩为固有方法；裁决保留：`AssertTarget`（双协议双实现）、`DocumentStore`（web 明示扩展点）。
- **runner/mod.rs 跨模块桶装 re-export 删除**（history::gc / http::url / parser::scanner / reporter 四条边，5 调用点直呼其名）。

### Fixed

- **解析器选择边界修复（WP-P2c）**：`GET url --verbose` 等旗标混入形态此前误切 curl 解析器（方法 token 被当 URL 吞掉）——现按"方法前置"判定（首 token 为标准 HTTP 方法 → httpie 解析器，未知旗标容忍），旗标前置仍走根路由裁决 exit 2（`fix(parser,cli)` 5a290e05）。

### Added

- **TUI 键位注册表 SSOT**（wedge P1）：键位知识此前散落三处且各自漂移（帮助面板仅 10 键、缺全部 18+ 增量键；状态栏提示不全；`doc/tui/keybindings.md` 曾整份丢失且 `tui_architecture.md` 键位图失实宣称 `[Space]` 运行）——现 `src/tui/keys.rs` 单一注册表（36 项，含 scope/action/tone）供三处同源消费：帮助面板（`?`，高度随内容自适应）、状态栏面板提示（Files/History 补 New/Filter/Run/Generate 缺失键）、键位手册（重建并注册表对齐）。三重守护：状态栏引用键必须在册 / 手册与注册表双向同步（`test_doc_syncs_with_registry`）/ **handlers 路由键字面量扫描棘轮**（新增键不注册即红，`test_ratchet_every_routed_key_is_registered`）；摘除一条注册行 → 三守护全红变异实证。
- **统一基础服务、配置体系与凭据安全（Wave 0–3）**：
  - `WarningSink` 诊断告警总线（`StderrWarningSink` / `BufferedWarningSink`），收敛 `executor_factory`、`suite_setup`、`variable/config`、`security/redact`、`executor_plugin` 裸 `eprintln!`，`TestExecutor` 正式挂载 `Arc<dyn WarningSink>`（Web/TUI 通过 `build_interactive_executor_with_options_and_arc_sink` 接入缓冲告警）；
  - `ProcessGroupGuard` 跨平台进程组强杀与取消原语（合并 `plugin/driver.rs` 与 `runner/on_failure.rs`）；
  - `WorkspaceConfig::load` 与 `WorkspacePathsConfig`（严格锚定 `project_root`、`[paths]` 沙箱防逃逸，`history_file`/`logs_dir`/`snapshots_dir` 全链路生效），移除 `HistoryStorage::get_storage()` 全局单例，统一 `AtomicFileWriter`（含 `ai/resolve`）；
  - `PrescriptionFormatter` 统一插件三选一处方文案（`plugin/pipeline.rs` 与 `cli/plugin_route.rs` 共享 SSOT），并抽离 `runner::interactive_session` 公共会话原语（Web/TUI 共享变量回灌、增量收割与 Cookie 桥导入/导出）；
  - AI 多 Profile 与自定义 `api_key_env` 支持，新增 `$HOME/.rupost/credentials.toml`（`0o600` + `O_NOFOLLOW` + 属主门禁 + 脱敏 `Debug` + 动态密钥掩码）；移除 `Cargo.toml` 闲置 `semver`/`trycmd` 依赖并补齐 Windows `#[cfg(unix)]` 编译门控。
- **测试基建与 CI 扩展**：`tests/binary_contract_test.rs`（assert_cmd 形态二进制契约 9 例）、`tests/binary_output_golden_test.rs`（ast/validate 黄金精确断言）、`.config/nextest.toml`（optional 试点）、`ci.yml` 新增 `smoke-bash` / `e2e-pytest` / `nextest-pilot` 三个 job（`--contract-baseline` 契约漂移基线已于 `[0.4.0]` 登记，此处去重）。

## [0.4.0] - 2026-11-15

### Added

- **TUI/Web 插件与门禁选项面透传（replay-reuse B3/B4，WP-2026-11-14-01）**：`rupost.toml [plugins]` 段（`allow_missing_plugins`/`strict_plugins`/`plugin_timeout_secs`/`plugin_env`/`allow_project_plugins`/`strict_vars`）——TUI/Web 交互入口经 `ConfigLoader::find_and_load_plugin_config`（缺失/损坏决策表）+ `build_interactive_executor_with_options` 消费（映射 + zero-diff 逐字段守护 + env 豁免）；优先级：Web 请求覆盖（`PluginOverrides`）> toml 段 > 默认；strict 门禁——TUI 转发任务降级判失败 / Web run_block 响应与 run_suite 聚合计入失败（与 CLI `--strict-plugins` 一致）。CLI 套件路径不受影响；旧 toml 无段零破坏。

- **快照 error 语义扩展至断言失败（replay-reuse B-6 解除 deferred，契约评审裁决）**：`ExecutionSnapshotEntry.error` 取值域三形态——网络错（维持既有传输层分类）/ 有响应但断言失败（**kind=AssertionFailed** + 失败断言摘要 `raw (expected X, got Y)`，response 镜像保留）/ 成功（恒 null）；消费端"网络异常"判据是 `response == null`（replay 既有实现）不依赖 error 字段——语义扩展零破坏，"error != null ⇔ 网络异常"旧假设作废（02 附录二为唯一权威口径）；三形态守护测试 `test_error_detail_covers_assertion_failures_three_forms`——504 现场的失败类别/耗时/时间戳可追溯。

- **差异化 Phase 0+1：Web 会话隔离（P0）与故障复现包 MVP（incident bundle）**：①Web Workbench 按浏览器会话隔离执行态——`src/web/session.rs` 新建 `WebSessionStore`（`Cookie: rupost_session=<opaque UUID>` 划界，`Path=/api/v1; HttpOnly; SameSite=Strict; Max-Age=1800`，TTL 30 分钟按 `Instant` 计、上限 128 会话 LRU 淘汰、无 Cookie/非法/过期一律等价新会话），`AppState` 全局 `cookie_bridge`/`run_variables` 合并为按会话存储（修复局域网多客户端共享认证态与捕获变量的 P0 泄漏），run_block/run_suite 四段逐字重复逻辑提炼为三个共享 helper，API body schema 不变（Cookie 为唯一新增 transport 契约）；②`tests/verify_features.sh` 全面可信化——删 `killall rupost`、`mktemp -d` 隔离工作区（仓库根 toml/.env 零触碰、历史收进工作区）、`trap` 幂等清理仅杀本脚本 PID、端口 `RUPOST_TEST_PORT_BASE` 可平移 + 有限重试健康探针、DAG 断言改 mock 变体语义判别 + 严格 exit 0（token 捕获与 .env 优先级任一失守即非零）；CI 增独立 `web-assets` job（`node --test`）；③**故障复现包**——`rupost test --incident-out <DIR>`：仅失败时创建 `manifest.json`（Incident schema 1.0）+ `report.json` + `snapshot.json`（强制 masking=secrets，键名+显式值双重掩码，无关闭开关）三文件工件，`security::fs` 新增"私有 staging 目录 + rename 原子发布"原语（目标必须不存在、拒 symlink、失败无残留、0700/0600），可被既有 `rupost replay`/`ai triage --snapshot` 直接消费；退出码契约扩展：工件创建失败 exit 2（专用 `IncidentBundleError`），不掩盖测试失败的 exit 1；守护测试 `tests/incident_bundle_test.rs` 四用例（主契约/绿跑对照/已存在目录保护/symlink 保护）+ Web 双会话隔离守护（均经反假守护变红验证）；新增 `examples/incident_bundle/` 本地 loopback 闭环示例并接入 `examples/run_all.sh`。


- **免重填收尾（replay-reuse R-4 + review P2 项）**：①Web 轨道会话延续（R-4 落地）——`AppState` 增 `cookie_bridge`/`run_variables` 内存会话资产，run_block/run_suite 双 handler 回灌（只补缺、extra_variables 恒优先）+ cookie 导入导出 + 捕获增量合并（跳过 `__` 保留前缀）；三用例 e2e（跨块复用 / 无会话诚实失败 / 显式覆盖防假守护）；②`--strict-vars` 错误形态一致性——base_url/baseUrl 特判交由 BaseUrlNotConfigured 专用处方；错误消息注明合法 `{{ }}` 字面量拦截语义；③终端插件耗时 `div_ceil` 渲染（<1ms 显示 +1ms）；④manifest description ≤80 注册校验落地（与 plugin schema manifestSchema / 03 §6.4 对齐）+ 拒绝测试；⑤`test_json_timing_subkeys_and_skipped_form_key_parity`（timing 子键锁定 + skipped 形态键集一致）；⑥S-3 e2e masking 断言收紧为精确解析断言。

- **免重填主线批 7（replay-reuse E-1/E-2，生态文档）**：①插件权威档案 `plugin_and_extensibility.md` 全面重写——废弃 Wasm/plugin.toml 旧设计（此前宣称"核心尚未接入运行时"与现实断裂），对齐 Stdio IPC 现架构 + 作者五步指南；②`plugin schema` 升级为四段统一 schema（pluginDirectives 参数+阶段序、directiveSyntax 枚举、builtinMacros 内置宏表、manifestSchema manifest 校验）——场景 A"键入 @ 弹出候选与参数模板"的 IDE 原料齐备。

- **TLS 后端统一切换 rustls（replay-reuse C-1，容器叙事工程事实化；P1-7/P1-8 review 修正声明与边界）**：reqwest `default-tls`(openssl-sys)→`rustls` feature——**后端为 aws-lc-rs（C/汇编实现，musl 构建需 cmake）**，消除 openssl-sys 依赖；tokio-tungstenite `rustls-tls-native-roots`→`rustls-tls-webpki-roots`——WSS 在无 `/etc/ssl/certs` 环境可用；CI `musl-static` job 安装 `musl-tools + cmake`（静态链接断言 + ≤20MB 体积预算 DoD）。**边界登记（P1-8）**：reqwest HTTPS 走 `rustls-platform-verifier`（系统证书 store）——scratch 镜像内 HTTPS 需自带 CA bundle 或 `SSL_CERT_FILE`；Alpine（有 ca-certificates 包）不受影响。rustls 后端下全量 70 套件 + examples/run_all.sh 外网用例全绿验证。

- **免重填主线批 5（replay-reuse E-3/E-4/E-5，开发者体验）**：①`--keep-credentials`（generate/ai bootstrap）——T2 链式溯源不命中时保留字面凭据，免"翻 history 抄 token 填 .env"；②`--strict-vars`——未解析 `{{var}}` 拒绝外发（可读错误指名变量），默认语义（警告+字面量发送）不回退防假守护对照；③JSON 报告 `timing` 分段（恒序列化键集稳定）+ 终端 `plugin +Xms` 渲染——插件冷启动占比可见、离线 HTML 复渲染不退化。

- **免重填主线批 4（replay-reuse S-1/S-2/S-3，安全对齐）**：①history.jsonl 权限对齐快照防线（首建 0600 + 宽松旧文件 append 前收紧）——共享账号堡垒机的最大凭据明文外带面收窄；②掩码后重算 `body_sha256`（摘要对掩码后记录形态，掩码快照离线可验真）；③`--mask-secret-value <VAL>` 按值掩码（可多次、独立于 `--mask-secrets` 生效、全表面替换 [REDACTED]、masking 标记联动）——词表外自定义 header 密钥不再明文落盘。

- **免重填主线批 3（replay-reuse B-2/B-3/B-4/B-5/B-6◐，replay 消费契约收口）**：①`SnapshotSuite.masking`/`ResponseSnapshot.body_truncated`/`SnapshotRequest.timeout_ms` 三字段透传（追加式演进）；②replay 两级消费收口——masked 快照警告"数据不完整"（02 §4 裁决，验签/Diff 结论降级）、`body_truncated` 条目跳过 body diff（消灭截断 JSON 前缀的系统性假失败，注明原因）；③输入防线——64MB 体积上限（与 triage 对齐）+ schema 主版本门（2.0+ 显式拒绝，"1.x 均可消费"的另一半）+ legacy version≤2 门；④JUnit 报告 degraded→`<skipped>`（断言通过非 failure）+ JSON 报告 `degraded` 字段——CI 看板与 `--strict-plugins` 红 job 不再互相矛盾；⑤未安装插件阻断文案补三选一处方；⑥`@timeout` 快照往返（重放复现原超时语义）。B-6 error-Detail 部分 deferred（契约语义裁决，见底账）。

- **免重填主线批 2（replay-reuse R-2/R-3/R-5，变量持久化 + 会话过期引导）**：①`--var-state [FILE]`（默认 `.rupost/vars.json`）——捕获变量（@capture/插件 set_variables）跨运行持久化：结束 0600 原子落盘、启动回灌**最低优先级层**（只补缺，显式 `--var`/.env/toml 恒优先；缺失静默、损坏指名告警）；e2e 锁定"删登录文件后凭回灌免重填成功"与优先级防假守护；②TUI 捕获合并移出 Ok 分支——断言红/失败不影响变量承接（登录 200 但断言写错时 token 仍可复用）；③会话过期引导两级提示——replay 401 mismatch 与套件汇总（401 失败集中）均输出"疑似会话过期——重放登录/更新 cookie/变量文件"。

- **免重填主线批 1（replay-reuse R-1/B-1，`--with-deps` 依赖闭包 + 交互执行器工厂）**：①`--only --with-deps` 按拓扑序先执行目标文件的 `@depends-on` 依赖闭包（`WorkflowGraph::closure_execution_order` 祖先闭包 + 子图边过滤，传递依赖跨两级；opt-in 保护既有 `--only` 仅目标文件契约，防假守护对照锁定 401 语义）——调试下游接口不再手动先跑登录文件、手工搬运 token；②`src/runner/executor_factory.rs` 交互执行器共享工厂：注册表发现拆层 `discover_plugin_registry`（与套件路径 DRY 单点）+ `build_interactive_executor[_with]`，TUI/Web 三构建点收口——消灭"本机已装插件在 TUI/Web 假性未安装阻断"（`tests/interactive_executor_test.rs` 防假守护：mock 依赖插件注入 header）。

- **插件体系审查收口：M7 契约诚实性 + 管线健壮性 + 示例覆盖（plugin-closeout 工作区，P1~P4 全项）**：①`--timing off` 旗标兑现（02 §2:135 契约承诺）——快照 `timing_waterfall=null`、`timing_source=none`（显式记录"未采集"），未知模式按语法错误 exit 2；②并行池竞争时序归属诚实化——`reconcile_timing_metadata` 后置收敛（决策表锁定五形态：off×3 / 并行 connector→approximate / 串行 exact 不回退 / probe 独立连接 exact / 代理 approximate 保持），`ttfb`/`transfer` 永远精确语义不变；③插件管线健壮性三收口（审查 D1/D4/D5）——request 作用域降级哨兵（同请求内失败指令不重试、不重复告警）、阻断时已成功插件的 `patch.warnings` 并入现场（绝不静默丢弃）、suite 作用域跨请求自愈重试语义裁决注释；④`cache_scope` 适用边界裁决文档化——缓存键不含请求态维度，body 敏感签名类插件应声明 `none`（types.rs 注释 + 03 §8.3 裁决行）；⑤M6-6 时延不变量对齐 06 §5 计划字面（sleep 3s / ttfb<100ms / plugin>3s，替换审查期放宽口径）；⑥`examples/run_all.sh` 补插件一键场景（echo-sign Python 插件 Stdio IPC 管线必选形态防假守护 + 缺失自愈降级，python3 缺席自动跳过）+ 新示例 `examples/plugins/{mock.json,plugin_pipeline.http,plugin_degrade.http}`；⑦verify_features.sh 步骤 c 注释与命令对齐；⑧文档完成态对账——interface-freeze-m1.md 七处缺口标记修订（#4/#6/#7/#8/#10/#10.5/#11）、06 §4.5 M6 行 ✅ 与 M7 段落地记录、p0-p1 追加 M7 对账小节 + Step 1~5 闭环记录 + M6-6 阈值裁决。

- **插件体系差距收口（plugin-m6 工作区，M6-4/M6-5 + 代码-设计偏差三项）**：①`--max-snapshot-body-bytes <BYTES>` 旗标接线（冻结清单缺口 #4，M6-4）——单响应体录入上限参数化（缺省 256KB 不变），截断 + 截断前完整 Body 的 SHA-256 验真守护测试；②AST 语法错误退出码归位 exit 2（M6-5，P1-5 残尾）——main 入口对 `ParseError` 统一归位（01 §2.1 三值契约：2 = 参数/语法错误），其余执行错误维持 exit 1，二进制级守护含防假守护对照；③`cache_scope=request` 请求内复用实现——此前枚举有定义无分支、实际退化为 none，现 `PluginPipeline` 请求局部备忘录同指令去重（跨请求绝不复用，与 suite 语义对照锁定）；④registry 保留字阶段拒绝注册——`post_response`/`on_failure`/`harvest`（interface-freeze-m1 §1 P2 保留字）此前被静默注册为永不调用的死钩子，现 manifest 声明即跳过 + 含"保留字"可见告警；⑤manifest `ttl` P2 保留值告警归位——此前 serde 静默忽略与 `HookCapability` 注释裁决（"解析到即按 none + 告警"）不符，现顶层 `ttl` 键与 `cache_scope` 内嵌对象两种形态均告警 + 按 none 处理且不解析失败；⑥`verify_features.sh` 补插件体系冒烟步骤 15（真实 sh 子进程 Stdio IPC 注入防假守护 + 工作区闸门 + 缺失阻断/`?optional` 降级 DegradedPass 三态 + 保留字告警 + 新旗标 + exit 2）。

- **`--var` 非法格式告警 + toml `${VAR}` 未设置告警 + 变量装配 DRY 收口（走查缺口 #6 家族收尾，walkthrough-gaps 合流 Step 5A）**：①`--var no_equals`（缺 `=` / 空键）此前经 `filter_map(parse_cli_var)` 静默丢弃——用户显式传参落空必须告警（与 `--env-file` 同语义；stderr 出站，`--report json` stdout 机器可读纯净不破坏，E2E 锁定退出码 0）；②toml 环境值引用的未设置 `${VAR}` 此前静默按字面量外发（`{{var}}` 残留检查覆盖不到 `${}` 形态）——现指名告警 + 同变量多键引用去重（`resolve_env_vars_with_warnings`；热路径 `resolve_env_vars` 签名不变，小写 `${x}` 不展开不告警既有语义锁定，防 `${path}` 类误展开）；③流式日志截断 marker 补 `flush()`——防下一次 metadata 采样滞后重复写。**DRY 收口（AGENTS §9）**：5 处重复的 5 层变量装配模板（runner/suite_setup、exporter、tui、web 单块/整套）收敛为 `ConfigLoader::parse_cli_vars_with_warnings` / `load_context` / `load_context_with_var_specs` 三入口（I/O 加载与告警渲染分离，渲染权归各适配层：CLI stderr / TUI 状态栏 / Web tracing）。

- **配置/env 静默失败告警化（走查缺口 #6，DRY 封装）**：四处"用户已表达意图却静默吞错"的加载点全部告警化——①`--env <name>` 两层同时落空才告警——toml 存在其他环境段但不含目标名 **且** `.env.<name>` 也未找到（审查精度修正：toml 无任何环境段时不告警，`--env` 可能仅用于 cookie 隔离/env 文件模式，防告警疲劳）；②显式 `--env-file` 缺失/目录/解析失败（原契约测试锁定的静默行为反转，反向守护保持默认 `.env` 缺失静默——防告警过宽）；③`rupost.toml` 存在但损坏（原 `.ok()` 把解析失败与"没有配置"混同、环境变量层被静默清空且继续向父目录回退——现携带根因停止搜索）；④SSE/WS 流式日志写入失败（原 `let _ =` 吞掉每事件落盘错误，现 once 闸门首次失败告警进 warnings 随结果出站；审查补漏：WS 脚本模式 Send/EXPECT 两处同款静默点——守护测试先红后绿暴露）。封装：`env_file::load_env_file(path, explicit) → EnvFileOutcome` 为三个 env 加载点唯一决策点（决策表测试锁定）；`find_and_load`/`build_context` 返回 `(值, warnings)`，各入口自行渲染（CLI stderr / TUI 状态栏 / Web tracing）。语义裁决：存在即意图——文件损坏恒告警，缺失是否告警取决于显式与否；`.env.<env>` 为可选覆盖文件（缺失静默，防告警疲劳）。
- `--report junit` 报告新增 `@timestamp`（RFC3339 聚合时间）与 `@hostname`（`RUPOST_RUN_HOST` > `HOSTNAME` env > 空串兜底，零新依赖）锚点（走查缺口 #3）——CI 平台按此归档与跨构建比对，此前仅相对 `time`。
- `rupost --no-history`（走查缺口 #1）：**运行级历史落盘停用开关**——CI/共享环境防凭据明文落盘（此前每次 `rupost t` 都把完整 headers/body 写入 `.rupost/history.jsonl`，与报告出口的强制脱敏在同一进程内不一致）；全局旗标（子命令前后双序 + 内联模式，位置契约测试锁定）；派发层在任何请求执行前关停记录器（进程级不可逆，与测试进程静音同一原语）；停用提示走 stderr，`--report json` stdout 机器可读纯净不破坏。
- **连接层诊断瀑布补齐（走查缺口 #5，DX-Debug D2 拆分）**：传输层失败（DNS/TCP/TLS）此前产出零诊断——恰在最需要诊断的场景断裂。`DiagnosticsProber::connect_tcp_staged` 分阶段探测（失败不早退，保留已测 DNS 阶段与已解析 IP，携带阶段分类失败信息；严格版 `connect_tcp_with_timeout` 委托之、错误文案不变）；`DiagnosticsReport` 新增 `connection_error` 字段（始终序列化 None→null，成功/失败形态键集合一致，schema 锁定 13→14 键）；`diagnose_url_lenient` 任一阶段失败均产出部分诊断报告（DNS/TCP/TLS/HTTP 全阶段降级——审查扩展把 TLS 阶段一并收口；严格版 `diagnose_url` 与 diagnose 命令的 Err 契约不变）；`http_runner` 传输错误路径换用宽容诊断——`--debug-on-failure` 在连接拒绝/证书损坏时也能给出 `Connection: TCP connection failed: ...` / `TLS handshake failed: ...` 分类瀑布（DNS 成功时 resolved_ips 非空可区分阶段）。
- **HTML 报告失败片段同源脱敏（走查缺口 #2，审查扩展至全字段）**：在线直渲路径此前整体弱于 JSON 出口——body_snippet 仅 512 字符截断（`redact_and_truncate_body` 对齐），url/error/warnings/断言 expected-actual-message 裸奔（审查发现后补齐 `redact_url`/`redact_free_text`/`redact_assertion_value` 同一原语）——CI 归档的 `rupost-report.html` 可能携带失败响应中的 token/api_key 回显与 query 凭据。
- **HTTP 请求体原样保真与零分配语法嗅探 (Raw Body Verbatim & Zero-Alloc Sniffing)**：
  - `Request` 模型引入 `raw_body: Option<String>` 与 `with_verbatim_body`；
  - `add_body` 采用 `serde_json::from_str::<serde::de::IgnoredAny>` 进行零堆分配合法性嗅探；
  - 发包底层原样保真发送原始文本，彻底根除键字典序洗牌、空白折叠与浮点精度变形，确保 API 加签校验 100% 保真。

- **快照全量黑匣子录制与 Schema v2 演进 (Full Snapshot Recording & Schema v2)**：
  - 引入强类型 `ExecutionErrorDetail`，`SnapshotEntry` 演进为 `response: Option<ResponseSnapshot>` 与 `error: Option<ExecutionErrorDetail>`；
  - 解除快照落盘时的 `r.response.is_some()` 过滤守卫，超时、断网与连接被拒等网络异常 100% 录入黑匣子快照；
  - `SnapshotSuite` 支持 Schema `version: 2`，借助 `#[serde(default)]` 保证与 Schema v1 双向平滑兼容；
  - `mask_snapshot_entry` 联动 `redact_free_text`，对 `error.message` 中潜伏的 URL Query / Basic Auth 凭据进行安全脱敏。

- **全链路测试基建补强与守护套件 (Full Testing Baseline & Guard Suites)**：
  - **格式化器直测**：`ResponseFormatter` 扩充 `with_color`、`with_body`、`with_headers`、`with_timing` Fluent Builder 接口，补齐全量表驱动单测；
  - **TUI 关键动作与守卫直测**：新增 `tests/tui_key_actions_test.rs`，覆盖 `start_ws_session` 互斥防线与 `replay_latest_snapshot` 错误流，并通过 `TestBackend` 离屏验证；
  - **Web 前端原生测试基建**：微调 `app.js` 环境安全守卫，基于 Node.js 原生 `node --test` 与 Micro-DOM 打桩建立 `tests/web/app_test.mjs`（零 npm 依赖），`Makefile` 接入 `make test-web`。

- **凭据脱敏扩展性与合规治理 (Redaction Extensibility & Compliance Guard)**：
  - 核心策略控制中心 `RedactionPolicy`：表驱动三层过滤（`EXACT_KEYS` 硬键 $\to$ `ignore_keys` 豁免 $\to$ `SUBSTRINGS` 模糊匹配），二分查找与静态切片常量化；
  - R3 硬键安全护栏：`Authorization`、`Cookie` 等 8 项 RFC 认证硬键绝对不可豁免，配置尝试豁免时启动即阻断防呆并输出黄色告警；
  - 配置文件级联驱动：支持在 `rupost.toml` 中配置 `[export.redaction]` 的 `extra_keys` 与 `ignore_keys`；
  - 请求级双向微调：支持在 `.http` 文件中通过 `# @sensitive <keys>`（追加脱敏）与 `# @no-redact <keys>`（局部豁免），支持逗号与空白分隔多值解析及大小写规范化；
  - 导出审计清单 Footer：`rupost export` 导出脱敏命令时，在 stderr 输出格式化脱敏清单摘要（凭据键名、认证类型、字符数与来源维度），stdout 纯净命令管道不被破坏，支持 `--quiet` 静音；
  - 模板变量清洗：`HttpGenerator` 自动将 Header/Query 键名规范化清洗为紧凑合法的变量名（去除首尾及连续下划线，空值回退为 `secret`）。

- `@teardown` 确定性生命周期（M3）：请求块标记为清理步骤——常规阶段占位跳过（原序号保留），批处理 Finally 阶段按已执行文件逆拓扑序执行；变量防呆（渲染副本检残留，未解析 → skipped + 警告，杜绝脏请求外发）；`TestResult.is_teardown` 标记 + 快照导出默认排除（防 replay 重放 DELETE）；失败继续全部清理、最终聚合失败；parallel + fail_fast 中断路径修复（JoinError::is_cancelled 容忍，变量合并与 Finally 不再被跳过）。
- `rupost mock` 智能 CORS（M3，默认开启）：预检 OPTIONS 秒回 204 + 动态回显 Origin + Credentials: true + Allow-Headers 回显预检请求头（非 `*`——credentialed 请求合规）；`--no-cors` 停用；无 Origin 时 `*` 形态；`Vary: Origin`。
- `rupost t --report junit / --report-file <PATH>.xml`（M1/T8）：**工业级 JUnit XML 测试报告**——100% 符合 Jenkins/GitLab/GitHub Actions 消费规格；基于 build_json_reports 统一脱敏结果生成（SSOT 复用，敏感值不外泄）；终端 ANSI 控制符构造期彻底剥离（防 XML 解析异常）；`<failure>`（断言失败）与 `<error>`（请求异常）节点区分（Jenkins 红绿语义）；`--report junit` 无文件默认落盘 rupost-junit.xml；junit_schema_test E2E + verify_features 步骤 14。
- `rupost web --dev`：**开发者跨域模式**——挂载宽松 CORS 供独立前端（Vite/Webpack）跨域联调；安全姿态三层：非回环 `--host` fail-fast 拒绝（bind 之前）、启动横幅明示浏览器侧威胁（任意网页可跨域读写本地文档）、Host 守卫与回环绑定叠加；非 dev 模式零 CORS 头（默认拒）。
- **快照脱敏（opt-in）**：`rupost t --save-snapshot` 与 `rupost history export` 新增 `--mask-secrets`——headers 走凭据掩码（Bearer 前缀保留）、body 走敏感键 `[REDACTED]` + PII 三正则（手机号/银行卡/邮箱，无截断）；schema 不变，掩码产物仍可 `replay` 加载；默认关（重放 body 比对保真度优先）。
- **Breaking 候选**：`replay` 升级为状态码+body（默认 14 键动态排除后）双比对——body 失败计 failed 并 exit 1（逃生舱 `--status-only`；`--ignore-fields` 追加排除键）；同批解冻 AI 接线：`replay --explain` 失败条目就地归因（规则版基线 + AI 增强，无 Key 降级）。生成语义线：T1 动态值反向模板化（`{{""}}`/`{{"$timestamp"}}`/`{{"$timestamp_iso"}}`/`{{"$timestamp_ms"}}`，敏感键凭据模板化优先）；T2 链式值溯源（上游 `` + 下游 `Bearer {{"{{token}}"}}`，Cookie 链删头靠罐，生成文件直接重跑跑通）。
- `rupost replay` 失败定位到条（DX-Debug R6）：重放结果升级为结构化 `ReplayEntryResult`（1-based 序号/期望与实际状态码/耗时/传输层错误首行，serde 双向），终端汇总后输出 `Failed entries` 失败清单块（0 失败零噪音）；任一条目失败进程 exit 1（CI 门禁语义，与 `test` 同款）。聚合 Total/Passed/Failed 语义不变。AI 预留桥 `context_from_replay_entry`（URL/错误文本防御性脱敏）使 replay 失败可直接流入既有 `--explain`/`ai triage` 归因管线（v1 建桥未接 CLI，fast-follow 解冻）。
- `rupost history export --last <N> -o <FILE>`（T5，随 R6 同批）：**历史 → 可重放快照**桩转实——最近 N 条历史条目经既有快照转换导出（`body=None` 旧条目占位导出，条目可追溯）；空历史不写文件 exit 0；产物可直接 `rupost replay`。
< Breaking 候选：`replay` 升级为状态码+body（排除动态键后）双比对，body 失败计 failed 并 exit 1（逃生舱 `--status-only`）+ `--ignore-fields` 追加排除；`replay --explain` 失败条目就地归因（规则版基线 + AI 增强，B1 降级）。新增 `history export`→重放供给链与生成语义两线：T1 动态值反向模板化（{{$uuid}}/{{$timestamp}}/{{$timestamp_iso}}/{{$timestamp_ms}}，敏感键跳过）；T2 链式值溯源（上游 `@capture` + 下游 `Bearer {{token}}`，Cookie 链删头靠罐，生成文件直接重跑）。
- `rupost test --on-failure <CMD>`（DX-Debug R7）：**失败钩子与 trace 锚点协议**——每个失败请求触发一次用户 shell 命令（`sh -c`），注入 `RUPOST_FAILED_URL`（脱敏）/`RUPOST_FAILED_STATUS`/`RUPOST_FAILED_TRACE_ID`（按 `Traceparent > X-Request-Id > X-Trace-Id` 优先级提取）锚点环境变量；钩子 stderr/stdout 一律透传至 rupost 的 stderr（保 `--report json` stdout 机器可读纯净）；10s kill-on-drop 超时（如实上报）；钩子超时/非零退出/未检出 trace 头（空串 + warnings 可见）均不改写测试退出码。rupost 只给锚点，服务端日志聚合委托用户管道（stern/k9s）。`FailureContext` 同步携带 `trace_id` 供 `--explain` AI 归因引用。
- TUI 接入剩余 CLI 功能：`V` 重放最新快照（Results tab 呈现对比报告）、`M` 开关当前文件 mock 服务器（自动空闲端口 + 状态栏指示）、`I` AI 断言翻译（自然语言 → `# @assert` 行追加编辑器）、`--cookie-file` 磁盘持久化（启动加载 + 触发末尾写回）；mock/server.rs 拆分 build/serve 以供编程接入。
- TUI 接入 CLI 已实现能力（执行模型对齐 + 调试增强 + 快照/生成）：①整文件多请求顺序执行（变量级联、@skip），Results 详情 tab 逐条显示；②单请求选择器（`#` 模态，`#3`/`@name`/裸序号，复用 runner selector 纯函数）；③cookie 会话延续（触发间经 cookie_bridge 保持，不再每次重置）；④响应面板四段耗时行（DNS/TCP/TTFB/Transfer）；⑤失败自动诊断（debug-on-failure 语义）+ Diagnose tab 原生渲染；⑥`X`/`Shift+X` 导出 curl（[REDACTED]/原样）；⑦`Ctrl+S` 快照保存（默认脱敏）；⑧History `G` 一键生成语义化命名 `.http`。executor 新增 `execute_all_streaming`（逐请求回调），`execute_all` 委托之。
- TUI 流式调试深化：①启动加载变量上下文（rupost.toml 环境 + .env + 系统变量，`--env/--var/--env-file` 透传，与 CLI 同源）——`Authorization: Bearer {{token}}` 等授权变量在 TUI 真正解析；②`A` 快速授权（输入 header 值即注入，显式声明优先）；③Response 面板 `/` 消息搜索（HTTP/SSE/WS 三视图实时高亮 + n/N 环绕跳转，顺带修正滚动总行数与视觉行不一致）；④WS 交互会话（`W` 对 `@websocket` 请求建立常驻会话、`S` 发送消息实时回显、`D` 关闭，断线自动重连沿用 session 逻辑，与剧本执行互斥）。
- TUI Response 面板现在渲染 `TestResult.warnings`（`Warnings: N` 摘要 + `⚠` 逐条明细，含 SSE/WS 流式完成态视图首行摘要）：`@capture` 失败、未定义变量、畸形 JSON 降级等非致命告警此前在 TUI 中被静默丢弃（`RequestFinished` 事件未携带），存在"断言全过但实际带伤"的假通过盲区（D1 遗留项关闭）。顺带修复 HTTP 缓存渲染管线扁平化导致的样式丢失——未超宽行保留 Span 主题取色。
- `rupost ai bootstrap --from history --last N -o FILE [--filter] [--no-ai] [--templatize-host]`（F8）：**调试历史 → 语义增强回归文件**——五阶段管线（采集 → `HttpGenerator` 机械基线 → `TestSynthesizer` AI 语义增强〔分块批量 + 连续 2 错熔断〕→ 引擎裁决〔断言 parser lint + capture 语法校验 + 每块 ≤8 条〕→ 防覆盖落盘）；AI 缺失/故障降级为机械基线 + 黄色警告 + exit 0（B1）；素材发送前脱敏 4KB 截断。
- `rupost ai resolve <FILE> [--dry-run]`（F7）：文件内 `# @ai-assert <自然语言>` 指令**原地展开**为标准 `@assert` 行（B2：AI 全局失败文件原样 + exit 1；部分失败保留原指令 + 行内警告；dry-run 预览；Top-20 配额 + 熔断；展开断言经 parser 本地预检，非法丢弃）。
- `rupost import curl "<curl>" [-o FILE] [--templatize-host]`：**curl → 可执行 `.http` 请求块**（通用导入器，与 `export` 互逆）。POSIX 子集分词（单/双引号/反斜杠；`$'..'`、`-F`、`--data-urlencode`、`-u` 显式报错）；发射复用 `HttpGenerator`（Header/URL query 凭据模板化为 `{{变量}}`；请求体暂不模板化，含敏感键时落盘前黄色警告、`@name` 语义命名、JSON 美化、status 断言）；`-o/--output` 与 `--templatize-host` 可置于任意位置（trailing_var_arg 拦截；CURL 序列内的 `-o` 覆盖 curl 自身文件输出语义——devtools 复制场景不含 `-o`）；输出文件防覆盖。
- **B4 配置链**：AI 端点解析升级为 `环境变量 > ~/.rupost/ai.toml > 本地探测` 三级——文件含 `api_key` 字段即拒绝（密钥永不入盘）；本地回环端点允许占位 Key（Ollama 不校验鉴权）；零配置时自动探测本地 Ollama（`GET /v1/models`，2s 超时，`RUPOST_AI_PROBE_URL` 为测试钩子）并打印一次性提示；全部失败时输出三选一可执行指引。
- `rupost ai assert --last <N> / --response <FILE>`：**上下文感知断言**——取最近 N 条历史（或指定响应文件）经脱敏截断（4KB/条）后作为实际响应上下文，AI 依据真实 JSON 结构生成精确到实际路径的断言；`--no-mask` 显式关闭上下文脱敏（输出一次性醒目风险提示）。
- `rupost test --explain`（别名 `--ai-explain`，支持 `RUPOST_AI_EXPLAIN=1`）：断言失败**就地归因**（E2）——恒输出确定性规则版 `[Possible Causes]` 基线，配置 AI 后按**不同错误签名**追加 `[AI Explanation]` 根因诊断（Top-3 配额 + 连续 2 错熔断）；退出码严格由测试本身决定。
- `rupost ai triage <report.json> [--json|--format]` 与 `rupost test --triage`：CI 失败**根因聚类分诊**（E5）——确定性签名分桶（数字/UUID 折叠 `:id`，上限 20 桶）→ AI 语义归并 → **分桶 ID 守恒回填**（计数 100% 守恒、零幻觉 ID）；无 Key 时降级确定性分组并输出黄色警告，exit 0。
- `rupost test --report-file <FILE>`：JSON 报告落盘（不干扰终端输出）；报告升级为强类型 `JsonFileReport` 契约，失败项附带脱敏（复用 exporter 脱敏器 + JSON 敏感键掩码 + 512B UTF-8 安全截断）的响应体片段与断言 expected/actual。
- `rupost ai assert "<自然语言>"`：AI 创作辅助命令，将自然语言期望翻译为标准 `@assert` 断言行（支持任意 OpenAI 兼容后端与本地 Ollama；密钥仅从 `RUPOST_AI_API_KEY`/`OPENAI_API_KEY` 环境变量读取，不落盘不入日志）。`--raw` 输出纯断言行供脚本追加。休眠的 `rupost-ai` crate 正式接线激活；通过 `rupost mock` 充当 OpenAI 兼容后端实现零 Key 离线 dogfooding 闭环（`tests/ai_assert_test.rs` + `tests/verify_features.sh` 步骤 7）。

- **差异化主线批一：Web 工作台故障复现包**——套件运行请求带 `incident: true` 且失败时，在服务端管辖目录（`<工作区>/.rupost/incidents/<时间戳>-<uuid8>/`）产出三文件工件（manifest/report/snapshot，强制 masking=secrets、客户端零路径输入、目标必须不存在、fail-closed exit 2 镜像）；后端契约就绪、前端开关留用户自定义（`feat(web)` 1147b159）。
- **`rupost ast` AST 桥（插件生态使能）**：AstDocument JSON v1.0 只读命令（顶层 4 键精确契约，`.http`/`.md` 双路径方法行号）+ 插件环境注入 `RUPOST_BIN`——命令插件复用核心解析器，解析语义零分叉；OpenAPI 导入 / k6 导出移交社区以命令插件承载，样板 `cmd-hello` 与作者指南（双形态矩阵/AST 桥/版本协调）就绪（`feat(parser,cli)` a757fec7、`docs(plugins)` 83736008）。
- **`rupost plugin validate`**：作者分发前静态体检——复用发现期校验（保留字/超长/可执行缺失/路径囚禁）+ 警告级（命名契约/内置名冲突/空清单）；不执行插件、不触发 TOFU、不写缓存（`feat(plugin)` 6f13d55c）。
- **复现包完整性摘要**：manifest 新增 `artifact_digests`（report/snapshot 的 sha256+bytes；digest 只防损坏，密钥签名登记不做）（`feat(history)` 280abb5b）。
- **`--contract-baseline` 契约漂移基线（Phase 2 核心）**：首跑建基线（`{id, assertion, passed}` 确定性字段——id 为 `path#L<行号>` 相对可移植、无响应值），复跑报三态漂移（newly_broken/fixed/new）并更新基线；漂移不改退出码；teardown 排除；断言原文改变视同新增（`feat(report,cli)` e0b29834）。
- **Web 复现包保留上限**：`.rupost/incidents/` 服务端命名目录（`YYYYMMDDTHHMMSS-8hex`）创建前裁最旧至 32，非命名目录/symlink 不触碰（磁盘 DoS 残余收口）；CLI 显式路径不适用（`refactor(security)` d2565596）。
- **测试隔离三件套（CI flake 根因修复）**：mock 插件编译产物共享缓存（原 9 个集成测试二进制各自 rustc 现编抢 CPU）、template_test cwd 突变互斥锁+RAII 恢复、插件 IPC 测试超时对负载倍增 5s→30s（`test(isolation)` ed546526）。
- **脱敏原语归位**：ai/redactor 四个通用原语（mask_urls/redact_assertion_value/truncate_chars/redact_json_value）下沉 `security::redact`，report 层切换直连——消除 report→ai 层级错位（`refactor(security)` d2565596）。
- **集成冒烟扩展**：verify_features.sh 增 Web 会话隔离+延续步（双 Cookie 划界，A 延续/B 诚实 401）+ web 就绪探针 `-m 2` 超时（mock 探针的 `-m 2` 已在 PR #15 probe hardening 落地）；插件指南补 schema 挂接编辑器示例（C8）；musl CI 首跑确认全绿（D9 闭环）（`test(verify)` e102f69f）。
- **测试与文档收尾**：exit 2 三来源鉴别表（debug_guide §7.3 + 示例 README）；`--env`→manifest/snapshot 贯通 e2e；directory_structure 补 generator/history/plugin/security/web 五模块条目（`docs` 81fc20e3、`fix(exporter)` c52db271）。

### Changed

- **报告文件输出上移表现层 + 格式判定显式优先**（分支收尾批次）：`run_test_suite` 返回 `TestSuiteOutcome { has_failure, batch_results }`（**破坏性 API 变更**：不再返回 bool，UseCase 不再隐式写报告文件）；渲染+落盘收敛为 `rupost::report::write_report_files` 门面。格式判定改为**显式 `--report` 永远优先**（忽略大小写，统一此前 stdout 精确匹配与文件判定忽略大小写的口径不一致）：`--report json --report-file x.html` 现在写 JSON（旧行为：扩展名压过显式格式静默写 HTML）；默认 terminal 按扩展名推断不变。报告文件已存在时 stderr 提示 `[!] 报告文件已存在，将覆盖`（允许覆盖不阻断，CI 友好；CLI 安全评估 P1-1 闭环）。空扫描提示 `No test files found.` 改 stderr（`--report json` stdout 纯净）。
- **双角色 mock 语义登记**（既有行为，随批次正式入档）：`rupost mock` / `build_mock_matcher` 按**含 `@mock-when`/`@mock-default` 变体的契约块**编译路由，与 `@test` 标记无关——纯契约块（无 @test 有变体）会被服务，纯 `@test` 无变体块不再注册 mock 路由；`MockCompiler` 不可达兜底分支删除。
- `rupost g` (history → .http generation) now **templates credentials as
  variables** instead of writing them verbatim: `Authorization: Bearer eyJ...`
  becomes `Authorization: Bearer {{authorization}}` (scheme prefix preserved,
  variable carries only the credential body), sensitive URL query values become
  `api_key={{api_key}}`, and a header comment lists all referenced variables
  (provide values via `--var` / `.env` / `rupost.toml`). Previously generated
  files contained plaintext credentials — a security fix first shipped as
  `[REDACTED]` placeholders, now upgraded to runnable variable references.
  `rupost export` keeps `[REDACTED]` (its output targets humans/pasting).
- `rupost g` now emits **semantic names**: `### GET /users` and
  `# @name get_users` (derived from method + path, ordinal suffix on
  collision) instead of opaque `### Request <id8>` / `req_<timestamp>_<n>`.
- `rupost g --templatize-host` rewrites the absolute origin of each request to
  `{{base_url}}/path` so one generated file runs across environments via the
  standard variable cascade (naming follows the `rupost.toml` template
  convention). Default behavior is unchanged (absolute URLs).

### Fixed

- scenario/html_report 集成测试基建去 flake：7 处固定端口（19188-19194/19198）+ `let _ =` 吞 bind 错误 + sleep 启动竞态，统一改为 `bind("127.0.0.1:0")` + `serve_matcher`（已绑定 listener 直传，无 re-bind TOCTOU），端口占用从静默误导失败变为确定性 panic；同批清偿 `mock_integration_test.rs` 存量 6 处同款（19090-19095，含单测试三实例并存场景）——in-process 测试面"固定端口 + 吞错 + sleep"坏模式清零（`ai_assert_test` 子进程形态的固定端口 + `wait_for_port` 轮询豁免；实测占用端口时旧代码报误导性 `Failed to connect`，新代码 bind 处立即 `AddrInUse` 精准 panic）。
- `rupost t` 失败判定语义新增子进程 e2e 锁定（失败 exit 1 / 全绿 exit 0）。
- 空扫描（目录内无 .http/.md）恢复旧语义：不产生任何报告文件（迁移期曾短暂改为写空报告，经首轮代码审查捕获）；`--report json` 的 stdout 判定与 `--report-file` 扩展名推断补齐大小写不敏感（`--report JSON`、`OUT.HTML` 不再静默走错分支）。
- **Security**: `rupost g` no longer writes `Authorization` / `Cookie` /
  `X-Api-Key` header values or sensitive URL query values (e.g. `?api_key=`)
  verbatim into generated `.http` files. Redaction semantics are shared with
  `rupost export` (`exporter/redact.rs`).

- TUI: file creation I/O is routed through a `FileRepository` port (atomic
  `create_new`, Fs/InMemory implementations) — the ViewModel no longer touches the
  filesystem directly on the write path.
- TUI: free-form input (CLI arguments and TUI quick input) now shares one URL
  normalization predicate (`http::url::normalize_input_url`); `:3000/x` localhost
  shorthand and explicit ports in derived filenames work in both.
- TUI: quick input uses `ratatui-textarea` behind an exclusive `InputMode` state
  (correct multibyte/IME editing, real terminal cursor instead of a fake block glyph).
- TUI: handlers split into component modules behind a pure navigation layer
  (`nav.rs`); state split into `state/{tree,layout,stream,history,wrap,retention}`.

- **MSRV raised to Rust 1.89** — the codebase now uses std file-locking APIs (`File::lock` / `File::lock_shared` / `File::unlock`) stabilized in 1.89; the `fs2` dependency has been removed.
- `@timeout` is now enforced per-request on non-streaming HTTP requests (previously parsed but never applied; the client-wide 30s cap still applies as fallback). Requests declaring `@sse`, `@websocket`, or `Accept: text/event-stream` are exempt — reqwest's per-request timeout is a total-duration cap that would otherwise kill long-lived streams mid-flight.
- Failed `@capture` directives and unresolved `{{variable}}` placeholders are now surfaced as visible per-request warnings instead of being silently dropped / sent as literals.
- Cookie files are now written with `0600` permissions (they hold session credentials; previously `0644` via umask) and saved with a lock-safe sequence: truncation happens under the file lock and buffered data is flushed before unlock, eliminating a window where a concurrent reader could see an empty or half-written file.
- Cookie persistence granularity moved from per-response to per-test-file completion in serial batch runs — crash-loss window widens from one request to one file. `after_response` no longer writes; parallel mode has never persisted `--cookie-file` state (workers use ephemeral stores). Every response no longer triggers a synchronous full-file rewrite.
- Inline (curl/httpie-style) requests now resolve `--cookie-file` through `--env` (`cookies_dev.json`), matching the test-suite path; a new global `--env` flag was added.
- **Breaking**: SSE events with no `data:` line are no longer dispatched (WHATWG conformance). Previously `event: ping` heartbeats produced empty events and counted toward `sse_max_events`. On such frames the event type resets; the id (lastEventId) persists and travels with the next dispatched event.
- `Content-Type: application/json` bodies that are not valid JSON are now sent as-is with a visible warning instead of being rejected locally — a test tool must be able to deliver malformed payloads to verify a server's 400/422 handling. The user-declared Content-Type is preserved.
- HTTP snapshots now record `@timeout` and replay honors it (previously replays silently fell back to the client-wide 30s cap); the `.http` generator re-emits the directive. Old snapshots without the field replay as before.
- Assertions are now evaluated against the leftmost operator with quote awareness, so `contains "<b>x</b>"` style assertions parse exactly as written (shared implementation with WS `EXPECT`).
- `--env` names containing path separators or `..` are rejected — they would write cookie files outside the expected directory.

### Fixed

- **TUI quick-input file creation no longer escapes the workspace**: paths with `../`,
  absolute paths or backslashes are rejected with a visible status-bar error (previously
  written outside the workspace and failures were silently swallowed via `let _ =`).
- Quick-input write failures (permissions, disk full) surface as a red status-bar message
  instead of being dropped; already-existing files keep the not-overwrite behavior.
- URL-derived test filenames are bounded (≤80 chars + short hash) instead of overflowing
  filesystem name limits; plain filename input gets the same bound.

- Non-standard HTTP status codes (600–999) are accepted and reported as failed test results instead of panicking.
- Assertions whose expected value is a lone quote character (e.g. `@assert body contains "<"`) no longer panic.
- Invalid HTTP header names (e.g. containing spaces) produce a failed test result instead of panicking.
- Relative URLs whose query string contains `://` (e.g. OAuth callback params) are joined against `base_url` again instead of being treated as absolute.
- Explicitly passed test files outside the current working directory run instead of being rejected as "safety violation"; uppercase `.MD` files route to the Markdown parser.
- Request timeouts produce a clear "请求超时 (request timed out)" error instead of a generic send failure.
- SSE streams that error mid-flight now flush and process the pending tail event (e.g. a `data: tail` line followed by an abrupt disconnect) instead of silently dropping it.
- The SSE parser's line buffer and per-event data accumulation are capped at 1 MB each (warn + truncate, reset at event boundaries) — hostile streams could previously grow both without bound.
- Markdown code fences with info strings like ```` ```http title="demo" ```` are recognized (language matched by first token).
- The JSON report (`--report json`) now includes the per-request `warnings` field — CI consumers previously lost all capture/unresolved-variable warnings.
- The `BaseUrlNotConfigured` suggestion now points to `--var` instead of the non-existent `-v` variable flag.

- **Web 会话 Cookie 滑动续期**：活跃会话随每次执行响应重发 `Set-Cookie`（同 ID、`Max-Age` 重新起算），不再因固定倒计时 30 分钟硬过期；执行前失败（只读/解析错误）仍不触碰 Cookie（`fix(web)` 2c7f05e9）。
- **请求来源行号稳定定位**：`.http`（### 分隔行不进块内容，追加首行记账）与 `.md`（pulldown-cmark 原生 offsets 换算围栏行）双路径回填方法行 1-based 行号——终端失败输出 `path:line`、JSON 报告 `source_line` 字段、SSE/WS 路径同源贯通、导出注释 `source_location` 对齐方法行（`feat(parser,report)` d75dd6a1、`fix(runner)` ec830932、`fix(exporter)` c52db271）。
- **示例与验证脚本可信度**：`examples/run_all.sh` 端口 `RUPOST_EXAMPLE_PORT_BASE` 可平移（LLM/SSE=+0、plugin=+10）+ 健康探针替代固定 sleep；`sse_demo.md` 测试块模板化 `{{base_url}}`（原硬编码 8080 使偏移端口必败）（`test(examples)` d4e826ce）。

### Docs

- **插件生态文档**：权威档案补命令插件节（双形态矩阵/五步指南/AST 桥/版本协调）、03/06 设计文档 `RUPOST_ENV` 未实现声明勘误、`export --list` 措辞澄清为内置 targets、`doc/community-plugins.md` 社区插件索引上线（`docs(plugins)` 83736008、b98940e3）。
- **范围裁决归档**：Phase 3（OpenAPI 导入 / k6 导出）移交社区——核心不实施，插件承载基座（AST 桥 + 样板 + validate）就绪；设计骨架与现场核验保留于执行计划暂缓节（`docs(plans)` 39b6f245）。

### Removed

- Dead code: the never-invoked `run_security_lint` utility and an orphaned `metadata_types.rs` module.
