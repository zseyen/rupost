# RuPost 项目态势与技术决策检查点 (Project Checkpoint)

> **文档定位**: 记录 RuPost 当前工程基线、系统运行态势与核心技术选型决策（SSOT）。  
> **具体事项台账**: 历史交付流水与功能台账统一收敛至 [`doc/plans/progress_summary.md`](doc/plans/progress_summary.md)；核心领域设计见 [`doc/architecture/features/`](doc/architecture/features/)。

---

## 1. 当前工程态势与质量基线 (Project Posture & Quality Baseline)

* **项目定位**: 基于文档（`.http` 与 `.md`）驱动的极简高性能 API 测试、回归与排障引擎。
* **分支与代码基线**:
  * **主干分支**: `main` @ `1053c84a`（PR #22 已合入：外部审计批修 AF-2/3/4/5/6 + review P2/P3 收口——脱敏完整性/logs 证据保真/校验先行/cmd:// 死锁/契约漂移防假红；发行准备文档批次 5 笔已整合为单提交 rebase 合入：LICENSE / crate 元数据 / README badges / 竞争格局分析 / 里程碑技术债归位 / checkpoint 基线回填）；当前版本 `0.6.0`，`v0.6.1` 发版待 bump（Cargo.toml 未动，bump 时一次性同步 CHANGELOG 与 e2e 版本锚点，`binstall` 元数据随 Wave 2 `C2-CS-3` 补齐）；统一演进计划见 [2026-12-05-unified-roadmap-coldstart-m1-m2.md](doc/plans/2026-12-05-unified-roadmap-coldstart-m1-m2.md)（Wave 0 清尾已毕：doc-lifecyle 竞品文档提取 + bookmark 删除 + test_scratch/af4-bisect 工作区清理；2026-12-07 外部走查回流批 N4-partial/N6/N8/N11 与全库审计规则加固批 R1/R2/A1/A2/A3/S1 均已合入本地工作链）。
  * **并行工作区**: `rupost-m1`（`m1-preflight-seed`，已 rebase 至 PR #22 后的 main）M1 代码面全部完成：C2-1 红灯 / C2-2 `preflight`（含 M1-0 `config_base` 贯穿——`t --preflight` 与套件同语义读套件相邻配置）/ **C2-3 `@seed` 三阶段执行机**（四型解析 + Seed Barrier 串行屏障 + `--seed-only`/`--skip-seed`/`--seed-filter`/`--dry-run` + JSON `phase` 三态 + F-09 静态依赖），`preflight_and_seed_test` 12/12 全绿 + 双变异探针；待 `--phase m1` 云电脑走查后合入 main。
  * **质量基线**: `cargo test --workspace` **1523 测试 0 失败**（89 套件，2026-12-07 全库审计批收口实测；含外部走查回流 N4-partial/N6/N8/N11、全库审计 A1–A3、650 行生产行数棘轮 `production_file_lines_ratchet`、M0 日志取证 + F1 断言 + KI 批修守护）；clippy/fmt 零漂移；fitness 头值保真棘轮四层 + 依赖边登记簿（runner→logs、preflight→variable 等）+ `Other` 变体棘轮（59）；Windows CI 全绿（`display_posix` 归一修复后首绿）。
  * **最新交付（2026-12-02 v0.5.1 外部实测问题批修与第三批文档治理）**: 外部用户 18 项问题清单（KI-1~KI-18）全量修复——安装链 `fetch()` 补拼 Release 基地址（P0）、`@name` 解析归一四形态、`rupost.toml` `default_env` 全线生效、内联 `--debug` 瀑布/失败响应体可见性、退出码契约补全（空扫描 exit 2 / 枚举校验 / 未命中非 0）、`generate`/`history export` 覆盖保护（`--force`）、UA 版本化、Broken pipe 静默退出；决策结论沉淀入 [executed_plans_digest §10](doc/architecture/executed_plans_digest.md)，实战教训固化至 [development_standards §14](doc/dev/development_standards.md)，明细见 [progress_summary](doc/plans/progress_summary.md) 与 CHANGELOG `[0.5.1]`。（2026-11-30 发布批遗留清单见 [release-followup](doc/plans/2026-11-30-release-followup.md)）
  * **下一步工作入口**: ①**[release-followup 清单](doc/plans/2026-11-30-release-followup.md)**——五项待写权限收尾（补 v0.5.0 sidecar → 在线正向冒烟 → nightly 首跑），完成后安装路径闭环；②架构登记簿 [architecture_review §10/§11](doc/architecture/architecture_review_2026-11.md) 三态台账（**巡检已季度化**，C2 两项安全裁决必答 + 棘轮白名单重审）；③[future_backlog.md](doc/plans/future_backlog.md)（G 节档位以 wedge 方案 §3 为准，I 节承载第三批回收项，**2026-12-07 外部走查移交 Bug 见 K 节、优化/流程项见 L 节**）；④**反悔条款时钟已启动**（发布日 2026-11-30，~2027-02-28 复核 wedge 叙事）——期间核心进入"等信号"状态，治理工件冻结。
* **质量保障金字塔**:
  * **全量回归**: `cargo test --workspace` **1523 测试 0 失败**（2026-12-07 门禁；89 套件，含审计批修 + M0 日志取证 + 25+ 安全守护与契约/KI 守护用例；`plugin_pipeline_test` 并发 SIG9 flake 已登记 backlog，干净窗口复跑全绿）。
  * **集成冒烟测试**: `tests/verify_features.sh` 15 步核心特性全通过（含插件体系 Stdio IPC 冒烟）。
  * **真实端到端回归**: `examples/run_all.sh` 19 套真实复杂场景（变量级联、SSE 流式、WebSocket 握手、插件管线、复现包）全绿（唯一 TLS 探针，发版前必跑）。
  * **Web 前端单元测试**: `tests/web/app_test.mjs` 基于原生 `node --test` + Micro-DOM 打桩（零 npm 依赖）全绿。
  * **代码质量与工具链**: Rust MSRV 1.89，`cargo clippy --workspace --all-targets -- -D warnings` 零告警，`cargo fmt` 零格式漂移，CI eprintln 棘轮基线 7。
  * **近期重大交付流水**: → [progress_summary.md](doc/plans/progress_summary.md) 进度表（唯一台账，本文件不再重复罗列）。

---

## 2. 核心技术选型与架构决策 (Technical Choices & Architecture SSOT)

### 2.1 架构分层与领域模型 (Clean Architecture & Rich Domain Model)
* **微内核架构 (Micro-Kernel + Adapters)**:
  Request/Response 执行生命周期高度内聚于核心层；CLI、TUI、Web 与命令导入/导出严格作为外层接口适配器 (Interface Adapters)，主入口 `main.rs` 严格限制在 150 行以内，禁止命令行分支内嵌业务逻辑。
* **充血领域模型 (Rich Domain Model)**:
  以 `ParsedRequest` 实体为核心，内聚请求头查询、流式判定（`is_sse_stream`）、内容协商（`is_json_content`）等业务语义方法，严禁外部闭包解构内部字段。

### 2.2 异步并发与调度引擎 (Async Runtime & Scheduling)
* **Tokio 异步底座**: 统一调度并发网络 I/O、连接池复用、长连接状态机及异步文件限额写盘（`write_log_with_limit`）。
* **DAG 拓扑调度**: 基于 Kahn 算法实现多用例依赖解析，支持顺序与并行双模执行；依赖链状态单向克隆传递，独立分支自动实施沙箱并发会话隔离。
* **单请求精确选择器**: 原生支持 `#3` 与 `--only` 选择器语法，实现指定请求的原位重跑与断裂回路修复。

### 2.3 业务知识单一事实来源 (DRY SSOT)
系统核心知识在全库有且仅保留一个权威定义点，杜绝重复字面量与离散判定：
* **跨平台 POSIX 路径归一化**: 业务层暴露至外部（Web API、TUI、Report、快照）的所有相对路径必须经由 `src/utils/path_guard::normalize_posix_path` 纯函数收敛，拒绝反斜杠逃逸，彻底消灭 Windows/Unix 斜杠断裂。
* **协议与标准解析零堆分配**:
  * HTTP 方法通过 `Method::is_standard` 进行纯 ASCII 比较，消除堆内存分配；
  * RFC 3986 URL Scheme 前缀统一由 `has_scheme_prefix` / `has_http_scheme` 嗅探；
  * RFC 6761 本地环回地址通过 `is_loopback_host` 支持 IPv4/IPv6 与尾随点解析；
  * 多字节安全截断统一收敛至 `utils::text::{truncate_chars, truncate_utf8_bytes}`。

### 2.4 三模交互形态与工程美学 (Tri-Modal Interfaces)
* **CLI (命令行模式)**: Clap v4 传参契约严格锁定（区分子命令与内联模式位置契约），提供机器可读纯净 JSON 与高雅 ANSI 彩色终端输出。
* **TUI (终端交互模式)**: 基于 Ratatui 的 M-V-VM 架构；严格遵循**纯 ASCII 工程美学（无 Emoji）**；采用流式 Word-Wrap 预折行与向心回弹光标定位；离屏 `TestBackend` 全方位无头验证。
* **Web (活文档工作台)**: 基于 Axum 0.8 的轻量级嵌入式驱动；**Studio Pro 纯 ASCII** 专业工程符号系统；CSS 变量驱动深浅双主题（Dark / Light）自适应热切换。

### 2.5 Agent 智能体协作体系
* **规则双镜像 100% 对齐**: 根目录 `AGENTS.md` 与 `.agents/AGENTS.md` 实现零 diff 字节级一致，作为平台与智能体协作的唯一权威契约。
* **技能单一事实来源**: 全仓 8 大核心技能（AI 集成、头脑风暴、CLI 美学、前端设计、微内核架构、异步模式、编排调度、TUI 设计）全部收敛于 `.agent/skills/`。
* **TDD 驱动重构法则**: 遵循 Red-Green-Refactor 三阶段闭环；守护测试必须经受反转生产代码必然变红的验证，杜绝假守护。

---

## 3. 全场景架构与微内核插件体系规划 (Cross-Scenario & Plugin Ecosystem)
* **最新决策白皮书**: [`doc/plans/2026-11-10-cross-scenario-engine-and-plugins/05-comprehensive-architecture-and-requirements-summary.md`](doc/plans/2026-11-10-cross-scenario-engine-and-plugins/05-comprehensive-architecture-and-requirements-summary.md)
* **核心架构裁决**:
  1. **三异构场景适配**: 开发环境（插件最全）、发布环境（单二进制确定性门禁）、调试环境（单二进制即拷即走，离线数据黑匣子保真）。
  2. **插件技术选型**: 确定采用 **方案 D (Unix Stdio IPC 管道协议)**。零外部 Crate 依赖，二进制不膨胀，语言绝对自由（Python/Node/Go/Shell/Rust）。
  3. **产物契约与离线深层挖掘**: 现场录制全量失败/超时/网络时序快照（Snapshot v1.0），拷回开发机由富插件离线二次挖掘。
  4. **阻断性风险防护**: 锁定 Phase 0 决策 A（请求体零拷贝保真与 `raw_body` 保护，防止签名篡改）；锁定快照模型升级（`response: Option<...>` + `error` + `waterfall`）。
  5. **统一注册表机制 (DeepSeek Harness 模式)**: 引入 `PluginRegistry` 统一管理 CLI 自定义命令、生命周期钩子与离线挖掘器，提供 `<5ms` 的 Manifest 轻量缓存。
  6. **生命周期顺序控制与友好语法**: 废除生硬底阶语法，确立 `@auth` / `@transform` / `@sign` / `@pipeline` 语义注解，绑定 `Prepare -> Transform -> Sign` 不可逆阶段流与不可变 Patch 链；通过 JSON Schema 驱动 IDE 智能补全。
  7. **CLI 自定义命令动态路由**: 采用规范命名与双模路由，直通 TTY（支持交互终端与密码输入），100% 穿透退出码，并在 `rupost --help` 优雅聚合 EXTENSIONS 清单。
  8. **AI 预留接口体系 (AI Integration SPI)**: 严守 `ai-master-roadmap.md` B0~B4 不变量（运行期零 AI），预留脱敏上下文 (`AiContextSPI`)、离线快照分诊 (`AiMinerSPI`)、引擎语法裁决 (`EngineArbiter`) 与 MCP 双向桥梁 (`McpToolBridge`)。

