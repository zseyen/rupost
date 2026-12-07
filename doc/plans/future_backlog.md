# RuPost 文件夹/多文件测试高级控制流 Future Backlog

本文件记录了在 Sprint 2.5 阶段为保障产品核心功能发布而临时裁剪的高级特性。这些特性将在后续版本中依据优先级统一排期实现。

---

## 📋 裁剪特性清单

### 1. 条件执行 (`@skip-if`)
*   **状态**：已完成语法预研，延期实现。
*   **需求描述**：在 CI/CD 中能够根据环境变量、用例执行状态等条件动态跳过特定请求或文件（如生产环境跳过危险请求）。
*   **示例语法**：
    ```http
    ### @skip-if {{env.STAGE}} == "prod"
    DELETE https://api.example.com/dangerous-cleanup
    ```
*   **技术架构要点**：
    *   在解析层定义并解析 `skip_if: Option<String>`。
    *   在执行时，复用 `VariableResolver` 对该表达式进行环境插值。
    *   在 `src/runner/executor.rs` 外部提供独立的表达式求值纯函数，将条件求值与 HTTP 执行逻辑彻底解耦。

### 2. 循环执行 (`@loop`)
*   **状态**：已完成语法预研，延期实现。
*   **需求描述**：对特定写接口进行重复压测，或重复触发以制造测试数据。
*   **示例语法**：
    ```http
    ### @loop 5
    POST https://api.example.com/data/generate
    ```
*   **技术架构要点**：
    *   不修改单次执行的 `execute_one` 接口，在其外部通过平铺循环或并发池调用，最终汇总产生多个测试结果项。

### 3. 可视化 HTML 报告与表现层模板 (Sprint 4)
*   **状态**：延期实现。
*   **需求描述**：提供美观、直观的单页 HTML 测试汇总报告，供 Jenkins / GitHub Pages / 团队内部展示。
*   **技术架构要点**：基于 `handlebars-rust` 或 `tera` 对 `BatchExecutor` 产生的 JSON 进行静态渲染。

---

## 📌 2026-10 竞争格局复审登记（来源：[竞争格局复审](file:///Users/zsyzzx/project/rust/rupost/doc/competition/2026-10-25-competitive-landscape-review.md)）

### 4. gRPC / GraphQL 专用支持 — **Won't do（当前）**
*   **状态**：显式取舍，非遗忘。Posting / Bruno / Hoppscotch / Resterm 已将其做成通用客户端标配，RuPost 定位"终端回归引擎"而非通用客户端，跟进无差异化收益。
*   **重开条件**：若做，优先与流式叙事一致的方向（gRPC-Web / server streaming 场景的剧本断言），复用现有 `AssertTarget` 统一断言体系。

### 5. HTTP/3 支持
*   **状态**：登记观察。xh 与 curl 已支持；RuPost 经 reqwest 的能力边界待确认后再排期。

### 6. `generate` 命令的 AI 延伸（历史 → 测试建议）
*   **状态**：**已正式设计**（2026-10-26，从"远期构想"升级为待实施方案）——演进为 `rupost ai bootstrap` 自举测试方案（原文 git 历史） Phase 1（历史→语义增强测试文件，含脱敏/引擎 lint/降级语义）。前置依赖：AI 激活 Phase 0（AI 激活 PRD（原文 git 历史））。

---

## 📌 2026-10-27 对抗审查裁决登记（来源：生成语义与调试取证执行计划（原文 git 历史））

> 背景：云调试/自动日志/录制需求经 7 个对抗性子代理审查后降级收敛，以下为显式取舍（比照 gRPC Won't do 先例，防止摇摆）。

### 7. 代理抓包（`rupost record --port`）— **Won't do（当前）**
*   HTTPS MITM 需 CA 信任链，是 Reqable/Charles/mitmproxy 的重战场；`reqable_analysis` 自身结论即"互补而非竞争"。
*   **翻案条件**：出现"无 GUI 环境批量捕获且用户拒绝装 mitmproxy"的真实需求证据；或反向代理模式（base_url 指向 rupost，复用 axum_adapter）被独立验证有需求。

### 8. 生产环境平台日志 adapter（Loki/SLS/CLS/ES）— **Won't do（当前）**
*   依赖"组织已有集中日志平台 + 愿意签发只读凭据"两个外部前提；0 收入阶段无付费钩子形态。
*   **翻案条件**：对齐产品策略变现阶梯二（团队 SaaS）的付费钩子形态。

### 9. kubectl 委托多服务日志聚合 — **推迟（探路先行）**
*   内建唯一保留项为通用 `--on-failure` 钩子（见执行计划 Phase 2d），kubectl 聚合让用户经钩子自行接 stern 管道验证需求。
*   **前置实验**（编码前必须）：CRI 多行日志时间戳形态（已证伪"续行无时间戳"假设）、目标服务 trace 回传现状、`kubectl logs -l --all-containers --prefix --timestamps` 组合行为。

### 10. `history export` 桩转实（T2 事后补录）— **推迟（搭车项）**
*   与 `generate` 功能重叠；前提（history 缺 body）已被代码推翻。随 replay per-entry 结果（Phase 2a）同批搭车，约 20 行。
*   **前置决策**：旧历史条目 body=None 的导出语义（跳过 or 占位）。

### 11. 生成语义批次（Phase 1）
*   语义化命名 / Host 模板化 / 动态值反向识别 / 链式值溯源（复制型）——设计与量级见执行计划 §3-§4（原文 git 历史）；其中动态值识别即 ai bootstrap 机械降级路径，与 A1 激活存在复利关系。
*   `rupost g --failed` 失败选择器、`--emit-env`、`--format md`：backlog 观察，有真实抱怨再排。

### 12. TUI 历史反向还原路径审计 — **已完成（2026-10-28，T10）**
*   **审计结论**：`format_request_snapshot_to_http`（`src/tui/state/history.rs`）原样写入全部 Header/URL/Body，调用点仅 `sync.rs`/`confirm.rs` 两处、产物只进**内存编辑器**（`editor_file_path = None`、`is_dirty = false`），TUI 全目录无剪贴板/文件导出路径——**无新暴露面**（凭据的持久化明文本就是 history 本身，属本机存储）。
*   **显式裁决**：TUI 还原**有意保留凭据真值**——供未来内联编辑重发（模板化会破坏重发语义）；对外分享走 `export --redact`（脱敏）或 `generate`（模板化），三者分工明确互不越界。
*   **契约锁定**：`test_history_restore_keeps_credentials_verbatim_by_design`（`src/tui/state/history.rs`）——若未来有人给还原路径加模板化/脱敏，此测试先行失败提醒重新裁决。

---

## 📌 2026-11-08 解耦提案审查登记（来源：解耦提案 §6 范围外清单——原文 2026-11-23 归档至 git 历史，结论见 [executed_plans_digest §9](../architecture/executed_plans_digest.md)）

### 同体量巨石文件（本期解耦四靶点之外，按需立项）

| 文件 | 行数 | 潜在拆分方向 |
| :--- | :--- | :--- |
| `src/report/html.rs` | 897 | 内嵌 CSS/JS 拆独立模板文件，渲染管线分段 |
| `src/runner/engine/replayer.rs` | 773 | 重放执行器：条目比较（Smart Diff）/ 终端渲染 / 编排分离 |
| `src/parser/http_file.rs` | 729 | 词法扫描 / 请求块解析 / 元数据关联分层 |
| `src/ai/rules.rs` | 726 | 签名分桶 / 规则推导 / 测试样例构造分离 |
| `src/runner/protocol/ws_runner.rs` | 709 | 剧本执行 / 帧匹配 / 会话编排分离 |

*触发条件：任一文件因新功能开发需要结构性改动时，顺手按解耦提案的四法则（§2）立项，不单独排期。*

### 首轮主干审查 P2 登记（2026-11-09）

*   **Web 前端 FOUC 三小项**（Studio Paper 主题批次遗留）：①`applyTheme` 将自动探测结果也写入 localStorage，首次访问即固化主题、OS 偏好变化失效——若"持久化"仅指显式切换，自动分支应跳过 setItem；②`app.js` body 末尾加载且无 defer + `data-theme="dark"` 硬编码，浅色用户首帧闪暗——head 内联脚本提前设置；③部分中文 UI 文案被英化（如"只读模式下不可用"→"Disabled in read-only mode"），超出主题支持范围，宜回译或登记。
*   ~~**importer curl 非 ASCII header 值静默空串**~~ **已修复**（2026-11-28 勘误）：`src/importer/curl.rs` 已改 `String::from_utf8_lossy` lossy 读回（"旧 to_str() 使非 ASCII 值静默变空串"注释锚）。

*   ~~**同类 `to_str()` 丢值点盘点**~~ **已全部收口**（2026-11-28 勘误）：原列 6 文件（trace.rs×2 / replayer.rs / mock server.rs / axum_adapter.rs / tui history.rs / ws_session.rs）已于 wedge P0-T2（2026-11-25）统一 lossy；2026-11-28 查漏补缺再补 2 处同源漏网——`src/web/handlers/run.rs`（单块运行响应头，连带 HashMap 折叠改 pairs）与 `src/runner/protocol/ws_runner.rs`（WS 握手头 `if let Ok` 跳过臂，提取 `collect_ws_handshake_headers`）。**现存余点均为显式登记不修**：cookie/session/trace 提取（RFC 6265 / W3C traceparent 值域 spec-ASCII，跳过 = 跳过续找语义）、`http_runner` Content-Type 嗅探（非保真面）、`assertion/extractor` 报错拒绝形态（非静默，行为变更需三件套另立项）。

*   **header_map 序列化同名多值覆盖**（2026-11-09 审查登记，既有行为）：`src/history/serialization.rs` 以 `HashMap<String,_>` 收集，`HeaderMap` 同名多值（如多条 Set-Cookie）仅存末值；deserialize 侧 `HeaderMap::insert` 亦为替换语义。修复方向：`append` + `Vec<(String,String)>` 中间表示（需同步 JSON schema 消费方 ai triage/history show）。

---

## 📌 2026-11-16 盘点汇总：未执行内容全量归档

> 本节汇总截至 2026-11-16 全部规划文档中的未执行项，区分「流程收尾」「已定稿基础架构」「功能链路小项」「生态/边缘尾项」与「显式裁决不做」，作为后续排期唯一入口。

### A. 流程与 CI 待确认项
*   **CI 三新 Job 首跑确认**（`feature/contract-drift-and-hygiene` @ `ce633224` 已推送，`CHANGELOG.md` 已于同提交去重补齐）：因 [ci.yml](file:///Users/zsyzzx/project/rust/rupost/.github/workflows/ci.yml#L3-L8) 仅对 `main` 的 `push`/`pull_request` 及管理员 `workflow_dispatch` 触发，需建 PR（`feature/contract-drift-and-hygiene -> main`）后确认 `smoke-bash`（须绿）、`e2e-pytest`（须绿）、`nextest-pilot`（`continue-on-error` 试点，若红需归因）首跑结果。

### B. 已定稿待实施：统一基础服务与配置体系（Wave 0–3 ✅ 已全量完成）
详见原执行方案（2026-11-19 治理已归 git 历史，结论存档 §2.5）：
*   ~~Wave 0 / Wave 1 / Wave 2~~：✅ 已于 2026-11-16 完成交付（编译卫生、`WarningSink`、`ProcessGroupGuard`、`WorkspaceConfig` 沙箱、移除 `get_storage()`、`AtomicFileWriter`、AI `api_key_env` / 多 Profile / `credentials.toml` `0o600` 门禁）。
*   ~~Wave 3（P2 交互会话同构，WP-S1~S3）~~：✅ 已于 2026-11-16 完成交付（`history_file`/`logs_dir`/`snapshots_dir` 全链路配置化、`ai/resolve` 收口 `AtomicFileWriter`、`TestExecutor` 挂载 `Arc<dyn WarningSink>`、`PrescriptionFormatter` 处方文案收口、抽取 `runner::interactive_session` Web/TUI 共享原语）。

### C. 既有功能链路小项与生态延伸
*   ~~**流式 Runner 行号回填**~~ **已交付**（2026-11-28 勘误）：`sse_runner.rs` 与 `ws_runner.rs` 的 `TestResult.source_line` 均已回填（ws 侧带 "WP-P2a 补全：与 HTTP/SSE 同源" 注释锚）。
*   **Web 前端 `incident` 开关（`WP-R8`）**：后端 `RunSuiteRequest.incident` / `incident_dir` 契约已就绪，前端 `src/web/assets/app.js` 复选框暂缓（2026-11-14 裁决交用户按需补齐）。
*   **社区插件承载项（`WP-P3a` / `WP-P3b`）**：OpenAPI (JSON) 导入（`openapi2md`）与 k6 场景草稿导出（`k6gen`），2026-11-13 裁决核心不实施，基于 `rupost ast` 桥交由社区以命令插件形态承载。
*   **头值收集 helper SSOT 收口（候选重构，2026-11-29 登记）**：`collect_eval_headers` / `snapshot_response_headers` / `collect_ws_handshake_headers` / `response_headers_to_pairs` 四个同构 lossy 收集函数分散四模块（standards §11.1 坏味道 #3 形态）。fitness 棘轮已锁行为（P3/P4 逐文件清单），收口可安全进行，但触碰 C3 区（mock）——独立批次立项，不顺手做。
*   **生态与低优尾项**：VSCode 扩展本体（`C7`，独立立项）；Windows 原生 exe 插件实机冒烟（`D10`）；缓存一致性子项（`C2` 遗留）；`captured_keys`（`A2/E-6`，deferred）；Web `--var-state` 落盘（`B5`，维持内存态）；`@skip-if` / `@loop` / `history export` 桩转实（~~上述 6 处非 ASCII `to_str()` 丢值点~~已随 wedge P0-T2 + 2026-11-28 查漏补缺全部修复）。

### D. 显式裁决不做（Scope Out，防范围蔓延）
*   **安全/校验**：manifest `artifact_digests` 密钥级签名防篡改；`replay`/`ai triage` 强制校验 `--verify-digests`；CLI `--incident-out` 保留上限裁剪。
*   **定位/契约**：Markdown `heading-slug` 锚点定位；快照 Schema v1.0 新增 `source_line`；扩充第四个退出码。
*   **扩展缝/交互**：`import`/`export` 管线插件化扩展点、`stdin` AST 注入协议、Rust 库 SDK 承诺、TUI 复现包/契约漂移入口。

---

## 📌 2026-11-19 文档治理回收登记（来源：已完成执行文档萃取，结论存档见 [executed_plans_digest.md](../architecture/executed_plans_digest.md)，原文见 git 历史）

以下为本次删除的执行文档中**新发现**的未落地项（与 2026-11-16 汇总不重复部分）：

### E. 功能设想（有完整设计存档，排期时取回 git 原文）
*   **变量加密存储**（Pending_Features P3-8）：SOPS-like `ENC[...]` 语法，敏感配置值加密解析。
*   **`rupost doc export`（.http → OpenAPI 3.1 + Redoc 托管）**（local_doc_gen_proposal）：裁决过"自研 UI 否、Converter 路线是"——与 P3a 社区 OpenAPI 主题同域，一起评估。
*   **`rupost ai gen`（AI OpenAPI-gen P2）**与 **AI 蒸馏**（q4 存档 PRD）：AI 族未做的两个分支。
*   **快照重放增强**（2026-07-01 roadmap 残留）：虚拟响应注入、加密重放。
*   **历史存储 HistoryConfig**（2026-07-11 设计）：20MB/10000 条硬编码阈值配置化（tail O(N) 已落地）。
*   **脱敏二期三项**（R7 Sensitivity 枚举 / R8 `--redact safe|typed|shape` 档位 / R9 值形态正则——设计要点见存档 §2.1）。
*   **生成物结构污染告警**（安全评估 P2-1 设计任务）：`format_entry` 对 body 行首 `###`/`# @` 内容行告警（"告警不改写"倾向）。

### F. 流程与方向性（低频触发）
*   **`make audit`**（cargo audit 发版前仪式，安全评估流程建议）。
*   **统一"会话资产"抽象**（token/cookie/变量单一 session store）与**黄金样本变更检测实践**（replay-reuse 方向性登记）——R 系与 B-2/B-5 前提已满足，真实需求出现再立项。

---

## 📌 2026-11-23 文档治理回收登记（第二批：来源 active/ 10 篇复审萃取，结论存档见 [executed_plans_digest §9](../architecture/executed_plans_digest.md)，原文见 git 历史）

### G. 功能设想（有完整设计存档，排期时取回 git 原文）

> **⚠️ 档位权威变更（2026-11-25）**：本节全部条目的"核心排期"意义已废止——逐项档位裁决（C2 安全评审 / C3 维持区 defer / C4 社区承接）以 [2026-11-25-wedge-first-refocus.md](2026-11-25-wedge-first-refocus.md) §3 重分档表为准。核心只做该方案 §4 的 P0-P3。
*   **`$body` 上下文注入 + URL→Body→Headers 求值序**（Milestones 1-3 M2 核心，全场景 roadmap 画像 4 同源）：现行求值序 URL→Headers→Body 且无 `$body` 注入，**移动端加签场景 `{{$hmac_sha256(secret, ts + body)}}` 在 Header 中实质不可表达**——M2 带体加签业务目标未闭合，本批最高价值单项。
*   **变量解析器 M2 残卷**（同文档）：递归平衡词法扫描器 `substitute_balanced`（嵌套 `{{a{{b}}}}`、深度 10 上限）、`\{{` 转义、单请求时钟冻结（同请求多次 `{{$timestamp_ms}}` 应相等）。
*   **HarImporter / PostmanImporter 真实解析器**（Web 工作台两份文档重复承诺）：`src/importer/mod.rs` 已留 ImportFormat 枚举与嗅探位，现落入 Raw 回退警告分支；原文含强类型 HAR 模型、伪头过滤、Postman 递归 max_depth=32 防爆栈设计。
*   **Faker 宏扩展**：`$random_string` / `$random_email` / `$random_phone` / `$md5`（resolver 分发表现仅 hmac_sha256/sha256/random_int）。
*   **Web 保存冲突保护**（md-editor PRD R6）：mtime/内容哈希校验 + 409 拒绝——现 `/save` 后写覆盖无冲突检测。
*   **multipart/form-data 文件上传**（`FormPart`/`@file:` 语法）、**HTML/DOM 标签断言**（extractor 现 JSON-only）、**Web 工作台 DAG 拓扑执行**、**TS Fetch/Axios SDK 脚手架**（全场景 roadmap Phase 3/画像缺口，均首次登记）。
*   **RunEvent 广播事件通道 + SSE 实时执行视图**（`/api/v1/events/stream`）：现行同步 REST `run/suite` + `/ws/bridge` 形态；若裁决同步 REST 已满足需求则销案。
*   **Mock 服务器原生 WebSocket 服务端**（场景 C 以 Axum Test Double 过渡，测试资产不牵引内核扩面纪律维持）。
*   **插件输出统一脱敏出口**（插件架构 v2 §0.2.3：extra_headers/warnings/error 统一经 redactor）——现行由 stdin 凭据面告警 + 快照层掩码分散承担，立项前先与 §11 审计结论对表。
*   **`rupost web --readonly` 是否禁用插件调用**（插件架构 v2 §0.2.2 悬置决策）：现行 readonly 仅拦写路径，`run/block` 仍接受 PluginOverrides——需一笔显式裁决（禁用 or 销案），建议随下次安全登记簿复核处理。
*   **Web 端 AI 编辑辅助**（R8）与**导入弹窗文件拖拽**（低优先级）。

### H. 显式裁决记录（销案，不立项）
*   `rupost report` 独立子命令（`--report` 旗标已覆盖）、CodeMirror 6 编辑器升级（textarea 为 PRD 允许兜底形态）、Web `--write`/`--token` 写开关姿态（已反转为默认可写 + `--readonly` 反向保护，防线由 HostGuard/PathSandbox/readonly 承担，经 §11 S5 复验）、import/export 管线插件扩展点（features §131 显式否决，命令插件形态承接）。

---

## 📌 2026-12-02 文档治理回收登记（第三批：来源契约门禁 PRD / User Story 走查 / KI-1~KI-18 批修萃取，结论存档见 [executed_plans_digest §10](../architecture/executed_plans_digest.md)）

### I. 延后特性与防复发工程化（信号驱动，核心暂不排期）
*   **JSON 报告 `contract_drift` 摘要字段**（契约门禁闭环 PRD P2 延后项 / 走查 F2b）：JSON 报告顶层当前为数组形态且 `report_schema_test` 锁精确键集合，需独立小批做 schema 演进；触发条件 = 出现真实 CI 消费者需求（当前 strict exit 1 + stderr 已提供程序化信号）。
*   **文档示例契约化进 CI + `install.sh` 发布自证**（KI-1~KI-18 批修防复发方向）：针对 8 项 `[doc]` 文档-实现漂移问题，将 README / quickstart 核心示例与配置片段纳入自动化回归；在 release job 增加 `RUPOST_INSTALL_LOCAL` 与远程 URL 组装双路径自证，根治发布前仅测本地分支的盲区。
*   **`plugin_pipeline_test` 并发 SIG9 假红观察**（2026-12-02 批修登记观察项）：全量并发下偶发 2 例插件子进程 265µs 即被 SIG9 击杀（用例显式 30s 超时排除超时击杀，干净树与修改树复跑 15/15 均绿；假设：进程组击杀与结果判定竞态）。暂不改代码，CI 侧观察；若复现频率上升，按「击杀前确认结果未产出」修竞态本体，禁止加容忍性假守护。
    **2026-12-06 频率观测（AF-3 批验证期间，触发「频率上升」条款）**：单机高负载（并行 cargo 构建同机运行）下全量套件约半数轮次触发，且**跨用例漂移**——先后轮及 `pipeline/blocking_preserves_patch_warnings`、`driver/exit_non_zero_and_failure_envelope`、`driver/timeout_kills_process_group`、`pipeline/dependency_missing_prescription` 四个不同用例（互不重叠、轮流转绿）；`plugin_driver_test` 单套件连跑 4 次挂 1；`--test-threads=1` 串行 3/3 全绿；`src/plugin/` 与两个测试文件自 AF-3 前基准逐字节一致（`jj diff` 证伪本批回归）。建议按已登记处方立项：击杀前确认结果未产出（进程组 SIGKILL 与输出/reap 的时序裁决）。

## 📌 2026-12-06 code review 跟进登记（来源：AF 批次尾部四笔提交 review + walkthrough KISS 走查；T1/T2/T3a/T3b 已全部执行并归档至 git 历史）

### J. 低频/纯风格项（登记不修，触发再立项）
*   **`file://` 目录/TOCTOU 边缘**（P3）：`src/logs/sources/file.rs` 读循环 `let Ok(lines) = … else { continue; }`——主路径是**目录**时 `metadata()` 通过、读取静默 continue → exit 1（未命中），与 N13「路径写错 → exit 2」意图边缘不一致；metadata 与读取之间的竞态同理。低频（主流错误是路径不存在，已被 N13 覆盖）；触发条件 = 出现「指向目录却报未命中」的真实误用反馈。
*   **walkthrough W17 cmd 臂全量 readlines**（P4）：`run_walkthrough.py` W17 的 cmd 臂 `readlines()` 全量加载后取尾 50，宜改 `collections.deque(f, maxlen=50)` 内存有界；harness 规模日志（MB 级）下现状可接受，触发条件 = 走查日志体积进入百 MB 量级。
*   **walkthrough 启动自检 while 祖先链**（P4）：手写 `while` 上溯可换 `Path(workdir).resolve().parents` 省约 5 行；纯风格，零行为差，随下次触碰该文件时顺带。

---

## 📌 2026-12-07 外部全功能走查复核登记（来源：v0.6.0→`2e7118a` 走查报告回流——官方 CI debug 包与本机 release 双包交叉验证，cargo 1506/0、e2e 235/0/2、`--phase all` 17/8/1 三连一致，**0 真实回归**；[审计修复计划 §四](2026-12-05-external-test-audit-bugfix-plan.md) 移交测试侧复测项结论回流）

### K. 待处理 Bug（按优先级；均不阻塞 v0.6.1 发版，N4-partial 建议随发版批修）

*   ~~**N4-partial：incident 快照响应体回显凭据（中，安全，唯一安全类残留）**~~ **已修复（2026-12-07，本节登记当批）**：`own_credential_values` 通道并入快照按值掩码清单（`save_batch_snapshot` 一点修复，incident 复现包与常规快照两链路同源覆盖）；红灯 `incident_bundle_snapshot_never_leaks_echoed_authorization`（`tests/failure_echo_secret_redaction_test.rs`）锁守护；CHANGELOG AF-3b 行「incident 经单一管线继承」的失实表述已随批勘误。
*   ~~**N6：响应体整体缓冲无上限（低-中，资源）**~~ **已修复（2026-12-07，用户裁决：1MB 默认 + 截断警告）**：SSOT `read_body_capped`（`src/http/client.rs`）——满后边读边丢弃至 EOF（连接正常收尾、内存有界）+ 显式警告；`[http].max_response_body_bytes` 配置入口（省略/0 = 默认，进程内首读冻结）；套件与 replay 两链路同源覆盖；集成红灯 `tests/response_body_cap_test.rs`（含恰等上限边界对照防 off-by-one）。审计计划 §四「转 backlog P2」裁决就此关闭。
*   **N8/N10/N11（低，契约/UX）**：2026-12-07 复测结论回流后分头处置——**N8 已修复**（无子命令归位 exit 2 + 干净 stderr 文案；红灯 `test_no_subcommand_is_usage_error_exit2`，外部 e2e `test_no_args_is_error_exit1` 需重基线）；**N11 已修复**（diagnose JSON 耗时字段毫秒整数化，`report_schema_test` 语义锁随批翻转，字段名不变）；**N10 特征化已完成**（2026-12-07 实测 macOS arm64 debug · mock 3s 延迟中途 kill：SIGTERM 中途杀 = exit 143 直杀无提示，**无半截工件**——history/快照/incident/report 全部在运行完成后经 `AtomicFileWriter` 原子写入，数据完整性无风险；SIGINT 在非交互 shell 下继承 `SIG_IGN` 不可测；缺口仅 UX 面，是否立项优雅退出待用户裁决）。

### L. 优化与流程观察项（登记不阻塞发版）

*   **debug 构建日志语义（非缺陷，文档指引）**：debug 包 stderr 默认多 DEBUG 行（`cfg!(debug_assertions)` → 缺省 `warn,rupost=debug`）；`RUST_LOG=off` 连 WARN/ERROR 一并吞掉（3 条依赖日志文案的 e2e 失败，release 同样）——文档应给「降噪用 `RUST_LOG=warn`」指引；`RUPOST_LOG` 环境变量不生效，如文档有宣传需澄清。
*   **SIGPIPE exit 141 竞态（非缺陷，防误报）**：`| head` 管道竞态 debug 34/40、release 24/40 均现；登记防止未来走查误判为回归。
*   **`--mode parallel` 按文件并行（预期管理/潜在改进）**：并行粒度是文件而非请求，单文件场景无加速（44ms/req 为本地 mock 延迟）；如对外宣传过请求级并行需澄清文档，或登记为产品改进项。
*   **v0.6.1 发版前置清单（流程）**：① 版本 bump 一次性同步 Cargo.toml / `CHANGELOG.md` / e2e `RUPOST_EXPECT_VERSION` 锚点与 UA；② release workflow 须产出 musl 全平台资产（本轮 PR run 仅三平台 debug artifact）；③ musl 包到手后复验 N2/N13–N16 关键行为与 2 个 xfail（debug↔release↔musl 日志级别差异已证实存在，musl 未复验）；④ macOS/Windows 官方包至今仅做 sha256/`file` 校验未执行；⑤ 合入 `m1-preflight-seed` 前完成 `--phase m1` 云电脑走查。

### M. 查漏补缺登记（2026-12-07：审计计划 §四「转 backlog」裁决的落位补全 + 覆盖盲区）

> 以下条目在 [审计修复计划 §四](2026-12-05-external-test-audit-bugfix-plan.md) 已有裁决但长期未真正落位于本文件，此处补齐——防「裁决过、账没记」。

*   **特征化 B：完整性 ≠ 真实性（manifest 签名需外部信任根）**：incident manifest 的 sha256 只防损坏不防伪造（可改快照后重算 digest）；防真实性需签名 + 外部信任根，当前威胁模型显式只防损坏。重开条件 = 出现「复现包来源不可信」的真实分发场景。
*   **配置遮蔽 UX 提示（草稿 01 建议 4 / H1 产品侧）**：workdir 祖先链上的 `rupost.toml` 静默遮蔽用户预期配置——走查 harness 已用「仓外运行 + 启动自检 ABORT」缓解，产品侧上溯发现配置的行为仍在；修复方向 = 配置解析发现「非 cwd 祖先配置生效」时 stderr 一次性提示。触发条件 = 真实误用反馈。
*   **外部 e2e-v060 对抗用例（70 条）整包回收入库**：AF-2…5 已为每项修复落红灯测试进 `cargo test`；整包回收属独立决策（维护成本 vs 覆盖收益），需要时自测试侧仓库取回。
*   **AF-3c 范围收敛残留：body 内嵌 `[REDACTED]` 字面量**：N16 fail-closed 只拦 header 面——快照请求体/响应体内嵌的字面 `[REDACTED]`（如服务端本身回显掩码值）重放时仍透传。触发条件 = 真实重放误用反馈；修复方向与 N16 header 面同型（发送前扫描 + 有无 hints 分流文案）。
*   **真实日志环境未测面（覆盖盲区登记，非缺陷）**：`http(s)://` loki/es 预设与 `docker://|compose://|k8s://` 源仅单测/占位靶场覆盖，未对真实 Loki/ES/docker 环境集成验证（外部走查 §8 局限）；usersim S02e/S02f/S08a 公网子用例在离线环境恒跳过。

### N. 审计批延后组件化拆解（C1/C2 错峰队列，2026-12-07 审计批收口转入）

*   **C1：`src/cli/dispatch.rs`（586 行，`fn dispatch` 559 行）目录模块化拆解（错峰至 `Wave 3` 合入 `rupost-m1` 之后）**：按域拆分为 `src/cli/dispatch/{mod.rs, test_cmd.rs, replay_cmd.rs, ai_cmd.rs, web_cmd.rs, inline_mode.rs}`（纯机械搬移、零语义变更、`mod.rs <= 120` 行）；因 `rupost-m1` 工作区亦改了 `dispatch.rs`（~18 行），延后至 `Wave 3` 合入后再拆可实现零冲突（T3b 重复阻塞包装已由 `collect_result_blocking` 合并，无需再做）。
*   **C2：6 个存量超限生产文件正交拆解（受 `production_file_lines_ratchet` 保护只降不升，每拆完一项即从豁免表移除）**：
    *   `src/report/html.rs`（780 行）：剥离 289 行纯静态 `embedded_css()` 至 `src/report/html_style.rs`（零逻辑风险，可在 `v0.6.1` 前随时顺手拆）。
    *   `src/runner/engine/replayer.rs`（818 行）：拆为 `replayer/diff.rs` + `replayer/mod.rs`（错峰至 `Wave 4` M2 重放改造期间或收口后）。
    *   `src/plugin/registry.rs`（904 行）：Manifest Schema 校验与文件系统发现缓存拆为 `registry/manifest.rs` + `registry/discovery.rs`（`Wave 5`）。
    *   `src/plugin/driver.rs`（692 行）：缺失依赖诊断提示（`DepPattern`）独立为 `driver/dep_hint.rs`（`Wave 5`）。
    *   `src/runner/protocol/ws_runner.rs`（670 行）：`execute_action` 帧动作状态机拆至 `ws_runner/actions.rs`（`Wave 5`）。
    *   `src/plugin/pipeline.rs`（659 行）：Stdin/Env 载荷组装与脱敏分类独立为 `pipeline/payload.rs`（`Wave 5`）。
*   **N4 按值掩码裸值边界（2026-12-07 A1 出口闭环遗留登记）**：自身凭据值通道按既有决策表契约只产出**整串头值**（如 `Bearer tok8char`）——服务端响应体若以**裸值**形态独立回显（`{"echo":"tok8char"}`，无前缀上下文），按值替换不命中（值形态规则 `<10` 字符也不命中）。修复方向 = `collect_sensitive_header_values` 增产剥离 scheme 前缀的第二形态（需同步翻转 `test_own_credential_values_decision_table` 的 `len` 断言，属契约变更非补漏）。触发条件 = 真实泄漏反馈或下一轮审计升级。
