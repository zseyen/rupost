# Wedge-First 战略聚焦与开发重心调整方案 (Wedge-First Refocus & Community Handoff)

> **状态**: Accepted（用户裁决 2026-11-25：「承认自己是 wedge 工具」为唯一核心路径，调整开发重心，其他功能由社区提供）
> **日期**: 2026-11-25
> **来源**: 最强反对者对抗审查（五项攻击：市场存在性 / 活文档自反性 / 保真成熟度 / 生态空转 / 治理过度）+ 功能走查 + 登记簿核对；竞品数据（Bruno ~37-44K stars / Hurl ~19.3K stars，均活跃维护）见对抗审查记录
> **事实源分工**: 本文件是**现行战略与开发重心**的唯一事实源；进度归 [progress_summary.md](progress_summary.md)，待办归 [future_backlog.md](future_backlog.md)（其 G 节档位以本文件 §4 重分档表为准），历史结论归 [executed_plans_digest.md](../architecture/executed_plans_digest.md)

---

## 1. 核心命题：Wedge 定义

**一句话定位**（承差异化报告定稿，收窄为可防守的楔子）：

> 面向代码库的、本地优先的 **API 活文档验证与失败复现**工具——交付物是**文档**与**失败工件**，不是客户端。

### 1.1 Wedge 三件（全部开发与叙事投入集中于此）

| # | 能力 | 已有地基 | 证明义务（当前缺失） |
|---|---|---|---|
| W1 | **活文档验收**：`.md` 即测试；PR 同时审文案与断言；`--contract-baseline` 契约漂移门禁拦截"改实现不改文档" | parser 双格式 / 漂移基线 / 26 Web 路由 / ast 桥 | **零真实世界证据**——无 showcase、无自托管门禁、无第三方实践 |
| W2 | **失败可移交**：`--incident-out` 复现包（脱敏/可重放/可归因/digest 验真）+ exit code 契约 + `--report json` | incident.rs / replay 链 / triage | **保真反例未清**：history 链丢同名多值 Header、6 文件非 ASCII 丢值——digest 正在对残缺数据盖章 |
| W3 | **（支撑能力，不进叙事）** 本地诊断 / mock / replay / 脱敏 | 全部已交付且经守护 | 维持绿即可 |

### 1.2 反定义（新特性准入判据）

不是 GUI 客户端（Bruno 已占）、不是通用 CLI（xh/Hurl 已占）、不是平台（Postman 形态）、不是压测、不是云服务。
**任何新特性立项前必须回答：它让 W1 或 W2 变强多少？** 答不出量化贡献 → 一律 §4 表划入社区承接或不做。面扩张路线就此关闭。

### 1.3 对"最强反对者"三条主攻击的正面回答方式

- **A1 市场**：不用功能清单回答，用交集回答——契约漂移门禁 + 复现包是 Hurl/Bruno 双双没有的交集；wedge 之外全面让位。
- **A2 活文档自反性**：自家文档五次失实（keybindings.md 交付后丢失、帮助面板 10/28 键、artifact_digests 勘误、键位图失实、进度台账失实）——用 P1（键位注册表 SSOT）+ P2（dogfood 自证）兑现"先自证再外推"。
- **A3 保真成熟度**：保真修复升格为**发布硬前置**（P0），三条保真 e2e 入 CI 常态化。

---

## 2. 开发重心调整：开发面四档

| 档 | 投入规则 | 覆盖模块 |
|---|---|---|
| **C1 核心投入** | 可加特性（须 §13 威胁模型三问 PRD）；保真/守护优先 | `parser/`（md/http/metadata）、`runner/` 保真链（executor/protocol/http_runner/byte fidelity/header fidelity）、`history/`（recorder/snapshot/incident）、`report/`（json/contract/junit）、`security/`（redact/fs）、`generator/`（history→活文档回写）、发布基建（CI/release/install） |
| **C2 契约守护（为社区而守）** | 契约只增不改；守护测试保持绿；安全裁决项随登记簿复核 | `plugin/` 全部（Stdio IPC / manifest / TOFU / ast 桥 v1.0）、`exporter/` |
| **C3 维持区（caretaker）** | **只修正确性缺陷与守护回归，零新特性**；文档不扩写 | `tui/` 全部、`web/` 全部、`mock/` 全部、`ws/`+SSE、`diagnose`、`importer/`（curl/httpie/raw）、`ai/` 现有四命令（assert/triage/explain/resolve/bootstrap） |
| **C4 社区承接** | 核心零代码投入；一律命令插件形态（含 ast 桥消费）；收录走 community-plugins.md PR | §4 重分档表全部 C4 项 |

**C3 的纪律含义**：维持区不是弃养——1375 测试与守护继续全量跑，正确性缺陷（如本会话发现的两类）照修；停止的是**特性生长**。TUI/Web/mock 的能力叙事从 README 主体退位为"支撑能力"章节。

**社区承接的诚实边界**：承接是**姿态**（核心不再投入）而非**预期**（社区未必来）。readiness assessment 的"过早平台化"警告继续有效——wedge 不因社区缺席而阻塞；插件契约（ast v1.0 / manifest / Stdio IPC）已就绪，是低成本的"门开着"。

---

## 3. Backlog G 节重分档表（档位权威，覆盖 future_backlog 原档位）

| # | 设想 | 原档 | 新档 | 理由 |
|---|---|---|---|---|
| 1 | `$body` 注入 + URL→Body→Headers 求值序 | G 最高价值 | **C4 社区** | Sign 阶段插件已可表达加签（stdin 含完整 body）——宏层是便利性非 wedge；降级裁决推翻 2026-11-23"最高价值单项"评级 |
| 2 | M2 残卷（递归扫描 / `\{{` 转义 / 时钟冻结） | G | C4 社区 | 同上；现语义已被守护测试锁定，无正确性风险 |
| 3 | HarImporter / PostmanImporter | G | **C4 社区** | openapi2md/k6gen 先例的同类；ImportFormat 枚举与嗅探位留作插件参考 |
| 4 | Faker 宏扩展（random_string/email/phone/md5） | G | C4 社区 | 便利性 |
| 5 | Web 保存冲突保护（mtime/409） | G | C4 社区 | C3 零新特性纪律；有真实用户请求时再议 |
| 6 | multipart `@file` / HTML 断言 / Web DAG / TS SDK | G | C4 社区 | 全部离 wedge |
| 7 | RunEvent SSE 实时视图 | G | C3 defer（倾向销案） | 同步 REST + /ws/bridge 已满足；用户请求再议 |
| 8 | Mock 原生 WebSocket 服务端 | G | C4 社区 | "测试资产不牵引内核扩面"纪律维持 |
| 9 | 插件输出统一脱敏出口 | G | **C2 安全评审** | 安全相关；随安全登记簿复核裁决（禁用或销案，不悬置） |
| 10 | `--readonly` 是否禁插件调用 | G | **C2 安全评审** | 同上；下次登记簿巡检必须出裁决 |
| 11 | Web AI 辅助 / 导入拖拽 | G | 不做 | 离 wedge 且零需求信号 |

H 节销案四项维持。**后果**：future_backlog 不再有"核心排期"意义上的 G 节——待办池收敛为 C2 安全评审两项 + C3 defer 一项 + 本方案 §5 执行路线。

---

## 4. 执行路线（P0→P3，~5.5 天；P0/P1/P2 为发布硬前置）

### P0 保真门禁（~1 天）——对 A3 的正面回答

| 任务 | 内容 | 验收 |
|---|---|---|
| T1 多值 Header 保留 | `history/serialization.rs` 改 `Vec<(String,String)>` 保序中间表示 + `HeaderMap::append` 回填；**双格式兼容**（旧 map 记录可读）；语义基准 = snapshot_io 的 `header_map_to_pairs`（该路径本就无损） | e2e：双 Set-Cookie 贯穿 `record → history show → export → replay` 两条全存活 + 旧格式向后兼容对照；变异实证（还原 insert 语义必红） |
| T2 非 ASCII 收口 | 6 文件 8 处 `to_str()` 统一 `from_utf8_lossy`（mock 匹配 ×2 / replay 还原 / trace 证据 ×3 / TUI 展示 ×2）；`unwrap_or("")` 形态单独处理（空串参与逻辑 ≠ 跳过） | e2e：一条非 ASCII 头贯穿 `test → history → generate → replay → mock 条件变体` 五出口不丢 |
| T3 run_all 入 CI | nightly cron + `continue-on-error`（nextest-pilot 先例）；作为唯一真实 TLS 探针的常态化 | job 首跑留档；红时人工归因不阻塞 |

### P1 键位注册表 SSOT（~1 天）——对 A2 的正面回答

- `src/tui/keys.rs`：单一 const 注册表（键 / 作用域 / 描述 / 关联守护测试名）
- 三个消费点改为**同源消费**：帮助面板（popups.rs）、状态栏提示（status_bar.rs）、`doc/tui/keybindings.md`（从表生成或表驱动测试断言文档同步）
- 棘轮守护：注册表键集 ⊇ handlers 实际处理的键（一次性人工比对 + 表驱动测试锁内容）；新增键不进表 = 测试红

### P2 Dogfood 自证（~1.5 天）——支柱一的第一份真实证据

- `examples/showcase/`：httpbingo 活文档套件（含**故意失败的演示文档** + 对应 incident 复现包工件样例）+ GitHub API 只读套件
- CI 自托管 job：rupost 跑 showcase（nightly，与 T3 同窗；GitHub API 走 token + 低频）
- README 首页改叙事：定位一句话 + wedge 三件 + showcase 实况链接，功能清单降为支撑章节
- 验收：CI 出现"rupost 用自己的文档测真实 API"的绿标——W1 证据链闭合

### P3 窄口径发布（~2 天，WP-R1~R5 收缩）

- v0.5.0 切版（CHANGELOG 收口后）；release.yml：linux-musl x64/arm64 + macOS arm64，Windows experimental（88 处 unix 门控是诚实依据）+ SHA256SUMS
- 安装面：install.sh（校验失败拒绝安装）+ `cargo install --locked` 双轨；**首版不做 Homebrew tap**（单人维护成本 > 收益——A5 吸收）
- 发布叙事**只打 wedge**（W1+W2），不按 13 子命令全景发；SECURITY.md 落盘（§13 威胁模型边界 + 超界告知）；issue 模板（带 `--version` / `--report json` 附件指引）
- 发布仪式：run_all 17/17 + verify 15 步 + install.sh 真机自装冒烟

### P4 治理降频（随 P0-P3 顺带落地）

- 登记簿巡检：每批 → **季度**（A5 吸收）；C2 两项安全裁决（§3 表 #9/#10）列入下次巡检必答
- 文档治理：不再全库批次化，只保留"删除前萃取入存档"单条纪律
- 棘轮保留：eprintln 7 / 契约引用守护 / fitness / §13 纪律——不减

---

## 5. 风险与反悔条款（wedge-first 的证伪条件）

| 条件 | 动作 |
|---|---|
| 发布后 3 个月，showcase 未吸引第一个外部 issue/贡献者 | 复核 wedge 叙事：回撤"活文档"表述，收缩为"契约漂移门禁 + 复现包"单点工具 |
| P2 自托管门禁在 CI 连续两周跑不绿（外网不稳） | 支柱一降级为"本地活文档"，CI 自托管改 optional-only |
| C3 维持区出现高频正确性缺陷（季度 ≥3 起） | 复核 C3 边界：涉事模块是否其实属于 wedge 依赖（升级 C1）或负资产（评估下线） |
| 出现真实用户强请求某 C4 项 ≥2 次 | 该项升 C3 评审，走 §13 三问 PRD——社区信号优先于本表档位 |

由季度登记簿巡检承载以上复核，结论进 progress_summary。

## 6. 台账联动（本方案落地时同步）

- [x] 本文件落盘 `doc/plans/`，plans/README §1 增补指针
- [x] checkpoint.md「下一步工作入口」① 改指本方案
- [x] progress_summary 登记战略裁决行
- [x] future_backlog G 节头部加"档位以本方案 §3 为准"指针
