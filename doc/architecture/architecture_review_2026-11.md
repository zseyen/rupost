# RuPost 技术架构审查与改进项跟踪 (Architecture Review & Improvement Tracking)

> **审查快照**: 2026-11-17 初评 → 同日复核 → **2026-11-19 对抗性复审**（假定全部处方错误，寻找推翻证据后重定级）
> **方法**: 以 [directory_structure.md](directory_structure.md) 宣称的 Clean Architecture 三层为基准，模块依赖矩阵实测（grep `crate::` 引用边）+ 抽象使用核查 + 错误体系盘点；改进项跟踪以 file:line 证据逐项销案或确认
> **总体评级**: **B+** —— 抽象真实、测试扎实、并发正确；债务集中在模块粒度与错误体系稀释，无架构性腐烂。**评级仅覆盖分层维度**：插件隔离边界 / Web 攻击面 / 资源生命周期未审，见 §11
> **文档定位**: 本文档是架构审查发现的**单一事实来源（SSOT）跟踪文档**：初评结论、复核状态、决策登记簿随演进滚动更新，销案项保留证据链

---

## 1. 依赖矩阵实测（初评快照）

各顶层模块的 `crate::` 引用边（不含测试代码）：

```
parser      -> runner ✗   variable
parser      -> assertion（F1 C-F1-1：@assert 载入期经 assertion SSOT 校验 matches 静态模式——非法正则解析期 exit 2；校验与求值共用 find_operator 切分，fitness ALLOWED_EDGES 同源登记）
logs        -> security   variable platform（M0 C1-1/3：安全出口复用 redaction SSOT；[logs] 配置经 ConfigLoader；cmd:// 执行复用 ProcessGroupGuard，fitness ALLOWED_EDGES 同源登记）
runner      -> logs（M0 C1-4/W15：replay 失败条目经 logs::collect::extract_anchors 从响应头取 request/trace 锚点注入取证摘要；fitness ALLOWED_EDGES 同源登记）
preflight   -> variable security（M1 C2-2/C2-3：预检变量合并复用 ConfigLoader（load_context_with_var_specs_base / find_config_path_with_base，M1-0 config_base 贯穿）；@seed Site 严检同源；PR #24 S1 失败 detail 复用 Secrets Masker；fitness ALLOWED_EDGES 同源登记）
assertion   -> http ✗     utils
variable    -> parser
http        -> parser     variable
middleware  -> http       variable
ws          -> assertion  parser  utils  variable
mock        -> history    parser  runner ✗  utils  variable
history     -> http       parser  runner ✗
generator   -> history
tui         -> assertion  history  http  parser  runner  variable   （表现层，方向正确）
reporter    -> http       runner  security  utils                （表现层，方向正确；security 为 AF-3b/N4：终端失败详情按本次请求自身凭据值掩码——`redact_explicit_secrets`，与报告管线同语义；fitness ALLOWED_EDGES 同源登记）
report      -> security   variable（M0-Pre C1-0a：报告出口加载项目 RedactionPolicy，fitness ALLOWED_EDGES 同源登记）
utils       -> http ✗
runner      -> assertion  history  http  middleware  parser  reporter ✗  variable  ws
```

标注 ✗ 的为违规边。**总体判断**：无底层倒挂（如 http 依赖 runner 类），违规边全部是"工具函数放错层 / 重导出 shim"级别，无架构性腐烂。

### 违规边逐条处置状态（2026-11-17 复核）

| 边 | 初评位置 | 复核状态 |
|---|---|---|
| parser → runner | `scanner.rs` 引 `runner::path::is_supported_file` | ✅ **已解决**：scanner 改委托 `crate::utils::path_guard::is_live_doc`（parser/scanner.rs:4），字面量数组收敛至 `path_guard.rs:17` 的 `LIVE_DOC_EXTENSIONS` 单一定义点，SSOT 达成（符合 AGENTS.md §9）。`runner/utils/path.rs:15` 留有纯委托包装 `is_supported_file`，无平行字面量，无害 |
| history → runner | `storage.rs` 的 `save_batch_snapshot` 吃 `TestResult` | ❌ **仍在且耦合面扩大**：函数迁至 `history/snapshot_io.rs:40`，签名仍为 `&[(PathBuf, Vec<crate::runner::types::TestResult>)]`；新增 `history/incident.rs:13` 也建立引用 |
| runner → reporter | `runner/mod.rs` 重导出 shim | ✅ **已销案**（2026-11-17 第二审查）：`runner/mod.rs` 四条跨模块桶装行（history::gc / http::url / parser::scanner::DirectoryScanner / reporter::TestReporter）整批删除，5 个调用点直呼其名（commit `2c46af77`） |
| assertion → http | `extractor.rs:2` 生产代码引 `Response`（`impl AssertTarget for Response` 写在 Core 侧） | 未复核（初评 🟡 低-中：trait 抽象本身真实，建议 impl 移到 http 侧） |
| variable → parser | `resolver.rs:53,80` 操作 `&ParsedRequest` | 未复核（初评 ⚪ 可接受：变量渲染器认识请求 AST 有内在合理性） |
| utils → http | formatter 等引 http 类型 | 未复核（初评 🟡 低） |

## 2. 抽象质量

### 2.1 真实复用的活抽象（保持，初评结论）

- **`AssertTarget` trait**：断言求值器全程 `&dyn AssertTarget`，HTTP `Response` 与 `WsFrameTarget` 双实现使同一断言引擎服务双协议——Phase 2 运算符修复一次落地两个协议即其直接红利
- **`FrameMatcher` 组合**（ws/matcher.rs）：`JsonPathMatcher` / `TextContainsMatcher` / `CompositeMatcher` 组合模式，新增匹配策略零侵入
- **并行调度 watch 通道**：依赖等待发生在信号量获取之前（等待者不占并发槽位）、`TaskOutput` 单向广播、级联失败传播
- **`PayloadDecoder` trait** → ⚠️ **2026-11-17 已塌缩**：唯一实现（MsgPackDecoder），按 YAGNI 收敛为固有方法（commit 同上批）；第二个解码器（如 protobuf）出现时从 git 历史重建 trait。§2.1 其余三条（AssertTarget 双协议、FrameMatcher 组合、并行 watch 通道）经第二审查确认均为真实活抽象，保持

### 2.2 半成品 / 空转抽象（复核更新）

| 抽象 | 初评 | 复核状态 |
|---|---|---|
| `Middleware::after_response` | 空转钩子（两个实现均 `Ok(())`），但被闭枚举 `ExecutorMiddleware` 拖住 | ❌ **钩子仍在**：`middleware/cookie.rs:234`、`middleware/routing.rs:66` 均为空操作；`sse_runner.rs:205-216` 仍构造假 `handshake_response_tmp` 调用 `run_after_response`，`http_runner.rs:176-181` 每响应仍遍历 |
| 中间件闭枚举 OCP | `ExecutorMiddleware` enum 反开闭原则 | ✅ **已解决**：重构为 `middleware/mod.rs` 的 `MiddlewarePipeline`（`Arc<dyn Middleware>` + `push`/`push_arc`，BoxFuture dyn 兼容），executor.rs 全线改用（executor.rs:27,76,133,231），带顺序/短路/克隆单元测试。新增一层不再需要改 enum |
| `Runner` enum 静态分发 | 合理技术选择，但是协议扩展的硬天花板 | 仍在（executor.rs:15）。可接受，Phase 6 `RunParams` 议程不变 |
| 孤儿 crate `rupost-ai` | workspace 声明但主 crate 零依赖、零引用 | ✅ **已解决**：现为 workspace 依赖（Cargo.toml:27），由新增的 `src/ai/` 模块（bootstrap/config/explain/resolve）真实消费 |

## 3. 内聚热点（复核更新）

| 热点 | 初评 | 复核状态 |
|---|---|---|
| `tui/state.rs` 上帝对象（1033 行，文件 IO 在 Core 层 ViewModel） | P3 待办 | ✅ **已解决**：state.rs 已不存在，TUI 重构为 `state/`、`handlers/`、`ui/` 子目录 + `ports.rs`/`theme.rs`/`files.rs`/`integrations.rs`/`ws_interactive.rs` 组件化拆分 |
| `runner/` 大杂烩 | engine/protocol/utils 二级化已缓解，executor 三合一 | 未复核（Phase 6 `RunParams` 议程不变） |
| `RequestMetadata` 字段袋 | 每加协议往通用元数据塞字段 | 未复核；注意 `src/ai/`、`src/plugin/` 等新模块可能延续该模式 |
| `__default_scheme` 魔法键 | 变量存储当隐式参数通道 | ❌ **仍在且扩散**：引用点从初评 4 处增至 13 处——应改为显式 `ExecutionContext` 参数 |
| `TestResult` 万能结果 | timing/diagnose/request/warnings 逐战役累加 | 未复核 |

## 4. 错误处理架构（复核更新）

三套体系并存：`RupostError`（thiserror 主力，`suggestion()` 是好设计）、`Result<_, String>`（ws 域为主）、`anyhow`（cookie.rs 等）。

**复核数据（恶化）**：`RupostError::Other(String)` 从初评 14 处增至 **59 处**，`Result<_, String>` 从 14 处增至 **42 处**——增量主要来自新模块（plugin、web、importer、runner/selector 等）采用快捷模式。`Other(String)` 实质是 stringly-typed 错误，调用方无法编程式分支。**建议**：为高频场景定义结构化变体（如 `InvalidEnvName`、`DependencyOutsideRoots`），并在新模块准入时把关；存量逐步收敛。

## 5. 并发模型（初评结论，本项目最强部分）

- WS 会话：actor + broadcast + 有界队列（发送 128 / 广播 1024 / 历史 1000 / 待发 100）+ 指数退避；所有 `std::sync::Mutex` 不跨 `.await`
- 并行调度：`JoinSet` + `Semaphore` + 每节点 `watch` 通道；fail-fast 用 `AtomicBool`
- Cookie：跨进程文件锁 + mutex 获取顺序恒定（file → mutex），无死锁环
- 唯一提醒：`std::sync::Mutex` 在 async 上下文的安全性靠"临界区不跨 await"约定保证，无编译期保障——建议 CI 加 `clippy::await_holding_lock` 守护

## 6. 可测试性

- 网络测试全部 wiremock（符合 AGENTS.md Mock 隔离要求），断流场景以裸 TcpListener 补 wiremock 能力缺口
- 分层测试纪律真实存在：修复与回归测试同提交
- 缺口：`Client` 是具体类型非 trait，执行路径测试必须走真实网络栈（wiremock 缓解，代价是集成测试 4–8s）；测试规模从战役起点 318 增至当前约 1299 个测试属性

## 7. 构建与分发

- **无 feature flags**：axum（Mock）、ratatui（TUI）、tokio-tungstenite（WS）、新 web 模块全部无条件编译；release 二进制 14.8 MB（2026-11-17 构建）。建议 `tui`/`mock`/`ws`/`web` feature（默认全开），投入产出比最高的架构改进之一
- **依赖风险**：reqwest 默认拉 aws-lc-rs，其 C 构建在 macOS 27 SDK 下实测失败（本机以 `SDKROOT` 规避）——发布前必须确认或切 ring
- **workspace**：rupost-ai 已真实接入，孤儿问题销案

## 8. 可扩展性实测（初评结论）

| 场景 | 改动面 | 评价 |
|---|---|---|
| 加一个断言运算符 | 2–3 处，协议无关（WS 免费获得） | ✅ 优秀 |
| 加一个 capture 源 | 枚举 + 一个 match 臂 | ✅ 良好 |
| 加一种协议（gRPC） | 6+ 处，含 Runner 闭分发 | 🟠 天花板所在 |

## 9. 期间演进记录（初评 → 复核之间）

初评后代码库经历大规模演进，以下为复核时确认的新事实：

1. **新增 9 个顶层模块**：`ai`（rupost-ai 接入与引导）、`plugin`（插件系统，含秘密环境变量隔离）、`web`（Web 工作台，server/store）、`importer`（curl 导入）、`exporter`、`diagnostics`、`report`、`security`、`platform`
2. **TUI 全面重构**：上帝对象拆解为组件化目录结构（见 §3）
3. **中间件 dyn 化**：`MiddlewarePipeline` 替代闭枚举（见 §2.2）
4. **路径 SSOT 收敛**：`path_guard` 成为文档后缀与路径规范的唯一权威定义点（见 §1）
5. **高价值安全修复**：插件子进程的 `RUPOST_*` 秘密透传豁免、重放 body 掩码、history `tail()` 预分配上限（P1 系列）
6. **事件级级联基建**：`incident.rs`（事件包）、`snapshot_io.rs`（快照 IO 独立）、`suite_presenter.rs`（表现层从 cli 主分支拆出）
7. **机械清理批（2026-11-17 第二审查）**：跨模块桶装 re-export 删除（§1 runner→reporter 销案）、redact 双路径垫片删除（`exporter/redact.rs` + `ai/redactor.rs` → 12 文件 import 收敛至 `security/redact.rs`，15 项独有测试随迁）、死抽象删除（`with_observer` 空转 builder、MockCompiler lenient 生产不可达分支、`ReportGenerator`/`PayloadDecoder` 单实现 trait 塌缩）、replay `--verbose` 响应体补脱敏

## 10. 行动清单（复核后修正版，按投入产出排序）

| # | 行动 | 状态 | 修正后工作量 |
|---|---|---|---|
| 1 | 删 runner→reporter 孤儿 shim（runner/mod.rs:36，零消费者） | ✅ 销案（随桶装行整批删除，commit `2c46af77`） | — |
| 2 | ~~删 `after_response` 空钩子 + sse_runner 假 Response 仪式~~ | ✅ **销案（2026-11-20，D1 执行完毕）**：trait 方法 + `run_after_response` + Cookie/Routing 空实现 + http_runner 调用点 + sse_runner 假 Response 仪式与死参数全部移除（`grep after_response src/` 仅登记簿注释零代码残留）；pipeline 单测改写为 before_request 语义；cookie_test 两用例迁移至 `save()` 显式语义。行为回归：mock 路由重写（before_request）与 cookie per-file 持久化全绿 | — |
| 3 | `save_batch_snapshot` DTO 化 | 🟣 **触发门控 G1**（对抗复审**推翻**初评"优先级上调"）：incident.rs 组合 TestResult 是产品功能（事件包），持久化模块认识其持久化对象不构成伤害——初评用违规计数替代了伤害证明；DTO 化反而制造与 TestResult 的平行事实来源（违反 SSOT，与本档 §1 path_guard 判例自相矛盾）。触发条件：history 拆独立 crate / TestResult 序列化格式需独立演进 / 第三个跨模块持久化消费者出现 | — |
| 4 | feature flags（tui/mock/ws/web） | 🟣 **触发门控 G3**（对抗复审推翻初评）：CLI 二进制 14.8MB 无分发压力、default-off 构建产生组合测试盲区、构建耗时大头在 reqwest/tokio 而非 axum/ratatui——对二进制 crate 开 library 的药。触发条件：最小 CI 镜像需求或库消费者出现 | — |
| 5 | CI 加 `clippy::await_holding_lock` | ✅ 销案（对抗复审实测推翻初评）：/tmp 探针证实该 lint **默认告警**（`on by default`），当前 clippy 全绿即"锁不跨 await"约定已被编译期守护——初评"无编译期保障"说法有误，更正 | — |
| 6 | `__default_scheme` 改显式 ExecutionContext 参数 | 🟣 **触发门控 G2**（对抗复审）：单独手术 = 在 9 参数 Runner::run 上做两遍。触发条件：下一次修改 Runner::run 签名时并入 RunParams 一次性收敛（当前 13 处引用） | — |
| 7 | `RupostError::Other` 结构化 + 新模块错误体系把关 | 🟣 **触发门控（N1 棘轮守护）**：`architecture_fitness_test` 锁死只减不增；新模块一律定义结构化变体，触碰旧代码时按童子军规则顺手替换（见 §10.1） | 持续 |
| 8 | assertion → http 边治理（`impl AssertTarget for Response` 移到 http 侧） | 🟣 **触发门控 G4**（对抗复审）：同 crate 内 impl 位置无编译期效应，纯组织学。触发条件：crate 拆分（Core 需独立编译时） | — |
| 9 | rupost-ai 孤儿 | ✅ 销案 | — |
| 10 | TUI state.rs 拆分 | ✅ 销案 | — |
| 11 | is_supported_file 归位 / SSOT | ✅ 销案（2026-12-05：仅余的纯委托包装 `runner/utils/path.rs:is_supported_file` 已删除，唯一调用点 `resolver.rs` 改直调 `parser::is_supported_doc`） | — |
| 12 | 中间件闭枚举 OCP | ✅ 销案 | — |
| 13 | warning 四通道收敛（`TestResult.warnings` 唯一事实 / WarningSink 仅实时渲染 / 业务路径 66 处裸 `eprintln!` 清零——与 warning_sink.rs 自我声明矛盾） | 🟡 **收口（批E，2026-11-19）**：批A/B 主体（batch→SuiteNotice、ai/* 20 处→tracing）+ 批E 尾巴（on_failure 2 处→warnings 实证修复、app var-state→SuiteNotice、generator/mod+report/contract→tracing）；棘轮 34→7。剩余 7 处为**裁决豁免**（理由写入 ci.yml）：warning_sink 本体 2、exporter 3（唯一调用方 CLI，Web 接入时随加 sink）、generator/http 1（随签名扩展再迁）、web --dev 横幅 1（刻意直出）——豁免项触发条件出现时再迁，本项不再跟踪 | —（销案） |
| 14 | report 双管线合并（`from_file_results` 在线直渲与 `from_json_file_reports` 离线逐字段平行——JUnit 已走 JsonFileReport 单路径，照抄即可） | ✅ **销案（2026-12-05 考古核实）**：`report/types.rs:198` 的 `from_file_results` 已统一转为 `JsonFileReport` 后委托 `from_json_file_reports` 单点维护 | — |
| 16 | 新代码函数族收敛：`parse_plugin_env_spec/_specs/_with_warnings` 三函数族（batch 内联复制未委托、Option 版生产已死）；诊断域 6 入口 + strict/lenient 双体（`connect_tcp_with_timeout` 仅剩 1 生产调用者） | 🟡 **部分收敛（2026-12-05 考古核实）**：`plugin/pipeline.rs` 函数族已收敛为 `parse_plugin_env_spec_outcome` + `_with_warnings` + 纯委托 `parse_plugin_env_specs`；`http/diagnose.rs` 仍待收敛 | ~半天 |
| 17 | ConfigLoader 膨胀（现 20 `pub fn`）：同一 rupost.toml 多条加载路径损坏策略不统一（redaction→builtin / plugins→default / variables→None+warning），新人无从选择 | 🟣 **触发门控（嵌入 M1）**：新增 `[preflight]` / `@seed` 配置读取时禁止再加独立入口，顺路统一 `load_toml_document` 缺失/损坏/非法三态骨架（证据：`src/variable/config.rs`） | 顺路收口 |
| 18 | mock 插件测试 DSL 协议零文档：未知指令静默跳过（`_ => {}`）、stdin 单次消耗、分段数不一（split_once/splitn(4)/splitn(3)）——8 个测试文件共用，新测试已三踩 | 🟣 **触发门控**：下次新增/修改 `mock_plugin.rs` 指令时一并补 fail-loud 与指令表（证据：`tests/common/mock_plugin.rs:172` 起） | ~2h |
| 15 | mock 生命周期三写归口（`web/mock_manager.rs` 548 行 × `tui/integrations.rs` 336 行各自实现启停/端口/流量环 → 抽宿主无关 `mock/session.rs`） | 🟣 **触发门控（C3 维持区）**：Web 与 TUI 现处于零新特性维持区，不单独拆；触发条件 = 后续需求需同时改动 Web 与 TUI 的 Mock 启停或流量记录时先抽 `mock/session.rs` | ~1 天 |
| 19 | §11 审计·插件面：S1c interpreter 裸名限定（修复带测试）；S2 manifest 语义行为锁（name=路由键/未知字段忽略/exe 文件名契约）；S3 exe swap 指纹缺位 → **RR-1**；S4 stdin 脱敏不做 + 首用告警落地 → **RR-2** | ✅ 销案 + 🟣 RR-1/RR-2（复核条件：共享插件目录 / 多用户需求出现） | `0aea1476`/`d3a64c64`/`d9f9d5a3`/`241a3c60` |
| 20 | §11 审计·Web 面：S5 Host 守卫覆盖全部 26 路由无缺口（含 upgrade/静态资产）；S6 Host 白名单联动 + CORS 双模态；S7 沙箱 21 探针（旁路变异实证红条件）；S8 CRLF 构建期零发出 / 绝对 URL 反向锁 / PluginOverrides 前提不成立 | ✅ 销案（全部带测试 + 变异实证） | `cc24d9da`/`4f5ae787`/`f7602c10`/`e96f8b4e` |
| 21 | §11 审计·资源面：S9 mock 实例上限(8)与 runner Semaphore **已存在**（取证修正手册预判，免建）；ws bridge 无上限 → 64 上限修复（429 + 升级前闸门 + 回调内计数零泄漏）；RR-3 真实 64 连接洪泛无集成测试 | ✅ 销案（修复带测试）+ RR-3（复核条件：CI 资源允许） | `850a509e` |

> **维护约定（v2，对抗复审后）**：本登记簿只允许三种状态流转——✅ 销案（带证据）/ 🔵 立即决策（证据充分、直接执行）/ 🟣 触发门控（写明触发条件，无触发不动）。**"待办"不是合法的停留状态**：新发现要么直接归入三类之一，要么先补齐证据再入表。细粒度处方的半衰期在快速演进的代码库上不足两天（本表实证：初评 12 项中 4 项 48 小时内被代码库自身演化解决），因此长期项目一律门控而非排队。
> **交叉引用**：2026-11-17 第二次接手成本审查（命名/上手路径/性能三路）的完整报告在会话交付中；其架构级发现已按本约定并入 §10（#13–#15），性能类（TUI 合帧/插件 spawn 串行/CI 平台期望表）与文档治理类不在本表范围，见各自台账。

### 10.1 中长期技术债嵌入功能迭代排期（2026-12-07 补录）

不单独停线做纯重构大工程，所有已登记门控债务一律绑定到触碰同一模块的功能迭代窗口，**每功能 PR 最多顺手捎带 1 项**，并由 `architecture_fitness_test` 与 CI 棘轮防止回潮：

| 嵌入迭代窗口 | 绑定消债项 | 触发条件与顺路做法 |
| :--- | :--- | :--- |
| **M1（C2-3 `@seed`）& `v0.6.x` / `v0.7.0` 窗口** | • #17 `ConfigLoader` 策略统一<br>• 过时兼容清理（`logs/types.rs` `source_type` 别名、`ai triage-snapshot` 隐藏子命令）<br>• `logs/sources/cmd.rs` 环境白名单评估 | M1 若新增配置段直接复用统一三态骨架、禁止再加独立 `pub fn`；`source_type` 随下一版本窗口尽早摘除；修改 `cmd.rs` 时评估对齐 `apply_plugin_env`。 |
| **M2（C3-2 复现包 / `Runner` 阶段演进）** | • **G2**：`__default_scheme` 魔法键消除（#6）<br>• **N1**：`RupostError::Other(String)` 渐进收敛（#7） | 当 M1/M2 因引入 `ExecutionPhase` / 上下文参数必须调整 `Runner::run` 签名时，同步引入 `ExecutionContext`/`RunParams` 并将 `DEFAULT_SCHEME_KEY` 转为显式字段（只改一次签名）；新增错误一律用结构化变体，触碰旧代码时按童子军规则顺手替换 1–2 处 `Other(String)`。 |
| **条件触发（当前不动）** | • **#15**：`mock/session.rs` 生命周期归口<br>• **#18**：`mock_plugin.rs` DSL 文档与 fail-loud | 遵循 `wedge-first` C3 维持区约束：仅当后续需求需**同时**改动 Web 与 TUI 的 Mock 能力时再抽 `mock/session.rs`；仅当新增 Mock 插件测试指令时再收口 #18。 |

### 对抗复审误判复盘（保留供方法论迭代）

| 初评处方 | 被推翻的证据 | 教训 |
|---|---|---|
| DTO 化"优先级上调" | 用违规计数替代伤害证明——问"今天什么会坏"答案是"什么都不坏"；DTO 化反而制造与 TestResult 的平行事实来源（自相矛盾于 §1 的 SSOT 判例） | 方向违规 ≠ 实际伤害；单 crate 内"层"是组织学不是编译事实 |
| "await_holding_lock 无编译期保障，需 CI 显式配置" | /tmp 探针实测：该 lint 默认告警 | 处方前先验证平台默认行为，别凭记忆开药 |
| feature flags 列入行动清单 | 对二进制 crate 开 library 的药；default-off 组合测试盲区成本 > 收益 | 先问制品形态（二进制 vs 库），再套通用最佳实践 |
| 细粒度处方排队执行 | 12 项中 4 项 48 小时内被代码库自身演化解决，2 项实测冗余/过时 | 高演进速率下"跟踪 + 门控"优于"排队"，与 #13 的豁免-触发式销案同构 |

## 11. 未审查面声明（方法论边界）

> **2026-11-23 状态变更：本节从"未审查面"升级为"已审查结论"**。S1–S10 专项审计执行完毕（执行清单与手册原文已归档，方法论结论见 [executed_plans_digest §8](executed_plans_digest.md)，提交链 0aea1476→850a509e），威胁模型：**本地单用户 + 浏览器网页攻击者（localhost CSRF / DNS rebinding / 恶意仓库克隆）**；多用户/远程部署明确超出边界。

### 11.1 审计结论总表（S1–S10 三态归位）

| S 项 | 结论 | 证据/提交 |
|---|---|---|
| S1 插件信任链 | ✅ 修复（S1c interpreter 裸名限定）+ 已有防线引用 | `0aea1476`；gate 双向/symlink/属主/权限/指纹既有覆盖（plugin_registry_test 19 用例引用不重复） |
| S2 manifest 注入面 | 行为锁（name=路由键不进路径、未知字段忽略、exe 由文件名契约） | `d3a64c64` + `03ec4b66` |
| S3 缓存 TOCTOU | manifest swap 已有指纹重校验（既有用例锁定）；exe swap 接受 RR-1 | `d9f9d5a3` 模块注释 |
| S4 插件 stdin 凭据面 | 首用告警落地 + 契约文档双落盘；脱敏选项**接受不做**（RR-2） | `241a3c60` |
| S5 鉴权矩阵 | host_guard 外层覆盖全部 26 路由（含 upgrade 与静态资产），无缺口 | `cc24d9da` |
| S6 三层复验 | Host 白名单联动 / CORS 双模态四锁全绿；默认绑定与 --dev 回环引用既有测试 | `4f5ae787` |
| S7 沙箱接线 | 21 探针（3 handler × 7 变体）全 4xx；旁路变异实证红条件 | `f7602c10` |
| S8 执行面注入 | CRLF 构建期拒绝零发出；绝对 URL 变量合法（反向锁）；8.3 销案（前提不成立） | `e96f8b4e` |
| S9 资源上限 | ws bridge 64 上限落地（429）；mock 上限(8)与 runner Semaphore **已存在**（取证修正手册预判） | `850a509e` |
| S10 归档 | 本节 + 登记簿 + progress_summary 勘误 | 本提交 |

### 11.2 Web 鉴权矩阵（26 路由 × 风险列，2026-11-23 实测）

host_guard 在外层合并 router（server.rs `.layer`）统一覆盖下表全部路由：缺失 Host→400 / 畸形→400 / 白名单外→403；`DefaultBodyLimit 10MB` 同层覆盖全部 POST。会话层（WebSessionStore）只承担 cookie 桥与捕获变量，**不承担鉴权**——Host 层 + 127.0.0.1 默认绑定是唯一门。

| # | 路由 | 方法 | 类别 | 会话相关 | 资源上限 |
|---|---|---|---|---|---|
| 1 | /api/v1/files | GET | 读 | 否 | — |
| 2 | /api/v1/file | GET | 读（沙箱） | 否 | — |
| 3 | /api/v1/file/create | POST | 写（沙箱） | 否 | BodyLimit |
| 4 | /api/v1/http/parse | POST | 读 | 否 | BodyLimit |
| 5 | /api/v1/envs | GET | 读 | 否 | — |
| 6 | /api/v1/meta | GET | 读 | 否 | — |
| 7 | /api/v1/save | POST | 写（沙箱） | 否 | BodyLimit |
| 8 | /api/v1/export | POST | 读 | 否 | BodyLimit |
| 9 | /api/v1/run/block | POST | 触发执行 | **是** | runner Semaphore |
| 10 | /api/v1/run/suite | POST | 触发执行 | **是** | runner Semaphore |
| 11 | /api/v1/mock/simulate | POST | 触发执行（本地） | 否 | BodyLimit |
| 12–14 | /api/v1/mock/{routes,servers,traffic} | GET | 读 | 否 | — |
| 15 | /api/v1/mock/start | POST | 写+触发执行 | 否 | **上限 8** |
| 16 | /api/v1/mock/reload | POST | 写 | 否 | — |
| 17 | /api/v1/mock/stop | POST | 写 | 否 | — |
| 18–19 | /api/v1/import{,/curl} | POST | 读 | 否 | BodyLimit |
| 20 | /api/v1/markdown/render | POST | 读 | 否 | BodyLimit |
| 21 | /api/v1/session | GET | 读 | **是** | — |
| 22–23 | /api/v1/history{,/{id}} | GET | 读 | 否 | — |
| 24 | /api/v1/diagnose | POST | 触发执行（外连） | 否 | BodyLimit |
| 25 | /api/v1/ws/bridge | GET | 触发执行（长连接外连） | 否 | **上限 64（S9）** |
| 26 | / 与 /{*path} | GET | 读（静态资产） | 否 | — |

### 11.3 residual risk 清单（接受带理由 + 复核条件）

- **RR-1 插件 exe 本体无指纹校验**（S3）：spawn 每次读现文件，不存在"缓存旧 exe"；攻击前提 = discover 与 invoke 之间获本地写权限（信任模型内），目录级信任校验在缓存加载时复核覆盖更强威胁。复核条件：引入远程/共享插件目录时重开。
- **RR-2 插件 stdin 不做脱敏选项**（S4）：请求态是 hook 插件的输入本身，脱敏等于禁用功能；首用告警 + 契约文档为边界。复核条件：共享机器/多用户需求出现时重开。
- **RR-3 ws 桥上限的真实 64 连接洪泛无集成测试**（S9）：接线由满载 429 锁定测试覆盖（构造 AppState 计数器至上限），真实 64 连接并发未测（flake 成本 > 收益）。复核条件：CI 资源允许时补真实连接矩阵。
- **手动指引**：is_trusted_dir "非 euid 属主"分支无法单 uid 测试进程构造（真机 `sudo -u nobody` 探针）；默认绑定 `lsof -iTCP -sTCP:LISTEN` 确认仅 127.0.0.1。

### 11.4 新增守护套件（并入 §12 索引）

`tests/plugin_security_test.rs`（6：is_trusted_dir 边界表 / interpreter 双入口 / toml 通道 / stdin 契约锁）、`tests/web_security_test.rs` 扩至 13（Host 覆盖面 ws+静态 / Host 白名单联动 / CORS 双模态 / 21 沙箱探针 / ws 满载 429）、`tests/web_api_integration_test.rs` 扩至 30（CRLF 零发出 / 绝对 URL 反向锁）、`src/web/handlers/ws.rs` 单测（admission 判定表）。全部经反假守护变异实证（§0.1 六步），SIG9 偶发两例按既有记录处置（单套件重跑绿）。

### 11.5 原声明存档

初评的依赖矩阵覆盖**分层方向**，对以下风险面零覆盖（2026-11-20 立项专项审查，2026-11-23 完成）：**插件隔离边界 / Web 工作台攻击面 / 资源生命周期 / 矩阵时效**（四项逐一处置见 11.1）。七条防线纪律已固化进 [development_standards.md §13](../dev/development_standards.md)。

## 12. 守护手段索引（每个问题 → 自动化守护 + 手动指引 + 变红成因与处置）

> 2026-11-19 落地。原则（AGENTS.md §7/§9）：每个登记项必须有可执行的守护手段；
> 每条守护测试都经过**反假守护检验**——反转或绕过生产逻辑必须确定性变红。
> 守护套件：`tests/architecture_fitness_test.rs`（4）、
> `tests/resource_lifecycle_test.rs`（2）、`tests/web_security_test.rs`（13，2026-11-23 扩容）、
> `tests/plugin_security_test.rs`（6，2026-11-23 新建）。
> 手动指引中的命令均已对照当前 CLI（`rupost --help`）核验。

| 问题（登记项） | 自动化守护 | 手动测试指引 | 变红时成因与处置 |
|---|---|---|---|
| **D1** after_response 钩子（✅ 已删除 2026-11-20） | 编译器守护（trait 方法移除后任何重建调用点编译失败）+ 全量回归 | 手动：`rupost mock <doc> --port 9000` 起服务 + `rupost t` 打请求——路由重写（before_request 保留路径）与 cookie per-file 持久化均应正常；`grep -rn after_response src/` 仅登记簿注释零代码残留 | 复发成因与处置同前：唯一消费者消失后未收缩接口 + 假 Response 仪式掩盖空转；若未来插件需要响应钩子，以 Middleware 实现重新引入（重新登记，勿静默加回） |
| **G1** DTO 化（门控） | fitness `gated_edges_stay_within_registered_files`——history→runner 出现在 {incident, recorder, snapshot_io} 之外即变红 | 测试变红后：读失败消息中的文件路径，人工判定是否"第三个跨模块持久化消费者"，按 §10 流程升级为立即决策——**禁止直接加 allowlist 消音** | 变红 = 触发条件成立（快照域有了新的事实消费者）。成因：incident.rs 在功能交付压力下直接组合 TestResult，持久化域缺自有 DTO 约定，后续消费者沿最短依赖链跟随 |
| **G2/G3/G4/G5**（门控项） | G4 由 fitness 文件级锁守护；G2/G3/G5 为结构触发，无独立测试 | 各自触发条件出现时（改 Runner::run 签名 / 最小镜像需求 / crate 拆分 / 第四协议立项），**门开启的前置条件是先写对应测试**（RunParams 收敛回归 / per-feature `cargo check` 矩阵 / 断言套件跨 crate 迁移 / 协议分发全量回归） | 成因：均为"需求未至"的预留项，初评误把预留当待办 |
| **N1** 错误体系棘轮 | fitness `error_ratchet_only_decreases`（Other ≤ 59 / `Result<_,String>` ≤ 42，2026-11-19 基线） | `cargo test --test architecture_fitness_test`。变红 = 新增了 Other(String) / String 错误通道 | 处置：定义结构化变体或映射为 `RupostError`，**禁止上调基线**（上调 = 棘轮失效，如需豁免必须像 #13 那样在 CI/登记簿写明理由）。成因：MVP 期"先跑通"姿态 + 新模块复用最省事错误通道 |
| **N2** 魔法键 SSOT | fitness `dunder_keys_have_single_source_of_truth`——任一 `__` 键字面量多点定义即变红 | ① `cargo test --test architecture_fitness_test`；② 手动验证通道活性：`rupost t <file> --var __default_scheme=https` 观察协议切换（当前已知行为，G2 收敛的参照） | 变红 = 同一键字面量出现在第二个文件（或新增键未走 const 单点）。成因：VariableContext 被当万能运行时参数袋，`__` 前缀是补丁式命名空间 |
| **§11 插件隔离** | `plugin_driver_test` 10 用例：超时杀进程组 / env 白名单 / drop guard / stdin 上限 / stdout 10MB 不 SigPipe / stderr 防死锁 | 真机抽查：构造恶意插件（慢退出 / 巨型输出 / 尝试读传入 secrets），经 `rupost plugin`/`ast` 管道运行，`ps` + `lsof` 确认无孤儿进程、env 无 `RUPOST_*` 秘密 | 手动发现异常 = P1 系列回归。成因：插件能力先于威胁模型落地，隔离靠事故驱动修补（P1-1）——专项安全审查仍排期中 |
| **§11 Web 攻击面** | `web_security_test` 3 探针：未知路由 404 无泄漏 / 畸形 JSON 4xx 非 5xx / `../../` 穿越拒绝且响应无 `root:` | `rupost web` 启动后：`curl -i --path-as-is 'http://127.0.0.1:<port>/api/v1/file?path=../../etc/passwd'`；`curl -i -X POST .../api/v1/save -H 'content-type: application/json' -d '{bad'`——预期 4xx、无构建路径/panic 泄漏 | 变红（或手动 curl 得 2xx）= **沙箱被绕过的真实漏洞**，立即降级为安全事件而非技术债。成因：回环绑定 + `--dev` 才开 CORS 是已知设计，但输入校验底线此前无守护 |
| **§11 资源生命周期** | `resource_lifecycle_test` 2 用例：mock 停止后端口 2 秒内释放 + 同端口可重启；GC 年龄边界（过期清理 / 新鲜幸存 / 幂等 / 缺目录空操作） | Web UI 反复启停 mock 后 `lsof -i :<port>` 确认无残留监听；手工往 `.rupost/logs/` 放旧文件跑一次 GC 观察边界 | 端口变红 = 关停信号丢失或泄漏（注意：shutdown 是异步信号，测试轮询是让出式等待，单线程 runtime 直接阻塞 bind 会误报——测试注释已说明）。成因：mock 生命周期 web/tui 双写（#15），GC 后挂 TUI——多前端共享服务层缺位 |
| **§11 矩阵时效** | fitness `no_dependency_edges_outside_allowed_set`——**矩阵即代码**，新边未入登记簿即变红 | 测试变红后按消息指引先入登记簿 §10（分类为销案/立即决策/门控），再决定是否允许该边 | 变红 = 新依赖边未评审。成因（已消亡）：文档矩阵是快照、代码在动——测试化后此问题结构性消失 |
| **§11 审计守护（2026-11-23 扩容）** | plugin_security_test 6 用例（is_trusted_dir 边界表 / interpreter 双入口 / toml 通道 / stdin 契约锁）+ web_security_test 扩至 13（Host 覆盖面 / 白名单联动 / CORS 双模态 / 21 沙箱探针 / ws 满载 429）+ ws.rs admission 判定表 + web_api 2（CRLF 零发出 / 绝对 URL 反向锁） | interpreter 校验删除 → 3 用例红；host allowlist 短路 → 2 用例红；CORS 无条件化 → 1 用例红；store 旁路 → 21 探针红；admission 禁用 → 429 探针红（全部变异实证） | 变红 = 对应防线被移动/删除；处置按 §11.1 三态表回溯，禁止直接改测试迁就 |

### 落地验证记录（2026-11-19）

- 9 个守护测试全绿；反假守护实测：向 `src/parser/scanner.rs` 注入 `parser→runner` 边、向 `src/history/model.rs` 注入未注册的 `history→runner` 边 → 两条规则确定性变红且错误消息指向登记簿处置流程，回滚后恢复全绿
- mock 端口测试首跑失败为测试设计问题（shutdown 是异步信号 + 默认单线程 runtime 阻塞饿死关停分支），修正为让出式轮询并注明——非产品泄漏
- 路径穿越探针实测结果为拒绝（4xx），未发现沙箱绕过
