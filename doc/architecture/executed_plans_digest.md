# 已执行方案结论存档（Executed Plans Digest）

> **定位**：本文件是文档治理的**萃取存档**——被删除的已完成执行文档（PRD/实施计划/评估报告/化石层规划件）中仍具长期价值的**架构决策、需求要点、规范纪律、经验教训与未落地设想**在此沉淀；原文一律以 git 历史为准（本文撰写前的任意提交均可找回）。
> **批次**：2026-11-19 首批约 130 份（plans 根/archive/dev/architecture 化石层）；2026-11-23 第二批 12 份（§11 安全审计清单+手册 2 份、active/ 复审 10 份，见 §8/§9）；2026-12-02 第三批 4 份（契约门禁闭环 PRD×2、User Story 走查、KI-1~KI-18 批修方案，见 §10）；2026-12-08 第四批 6 份（v0.5.0 发布收尾、v0.5.1/v0.6.0 外部审计方案×2、M1 实施纪要、lifecycle `07`/`08` 执行手册，见 §11）。
> **不承载**：进度（→ [progress_summary.md](../plans/progress_summary.md)）、未排期待办（→ [future_backlog.md](../plans/future_backlog.md)）、现行架构事实（→ [directory_structure.md](directory_structure.md) 与 [features/](features/)）、审查跟踪（→ [architecture_review_2026-11.md](architecture_review_2026-11.md)）。

---

## 1. 产品定位演进链（战略结论）

```
原始大纲（todo.md 9 条）→ Phase 1-4 计划（project_plan.md）
  → 产品战略 2026-05（"AI 增强的 API 测试平台"，@ai_assert/@bench 愿景——超前宣称无代码对应）
  → 实际演进偏离：WS/SSE/Mock/快照/TUI 先行（2026-06~07）
  → 质量加固 + 测试治理（2026-10）
  → 定位收敛 2026-10（竞争复审）：终端回归引擎
  → 定位定稿 2026-11-13（差异化报告）：
     「面向代码库的、本地优先的 API 活文档验证与故障复现工具」
```

**差异化报告核心结论**（2026-11-13，最高价值战略文档）：
- 不做"又一个 Postman"，不做"Rust 版 Hurl"；文档是契约，失败是可移交的工件
- 三支柱：①活文档验收（PRD 同时审文案与断言）②复现包（失败 → 脱敏/可重放/可归因工件）③本地诊断（无云依赖，AI 仅是受脱敏/配额/确定性基线约束的增强层）
- Phase 0 会话隔离 ✓ / Phase 1 复现包 ✓ / Phase 2 契约漂移门禁 ✓（WP-P2b/P2c）/ Phase 3 互操作 → **移交社区**（OpenAPI 导入、k6 桥接——设计骨架见 git 历史 `doc/plans/2026-11-13-phase01-remediation-plan.md` WP-P3a/P3b）
- **明确不做**（纪律清单）：账号/云同步/监控 SaaS、GUI collection 对等、核心链 AI 决策、自建压测引擎、无用户需求的协议/插件面扩张
- 成功指标基线：失败→首次可重放 <2min、复现包干净环境成功率 ≥90%、工件敏感信息泄漏 0、无 AI 配置核心工作流可用性 100%

**优先级战略遗产**（feature_prioritization 2026-05，已被上表取代但方法论可复用）：Cookie=生死线 P0 / AI=爆点 P1 / TUI=体验承载 P1.5 / 生产调试=利器 P2 / 脚本=护城河 P2.5 / 插件=最后（"过早平台化陷阱：没有用户量没人写插件"）。实际演进验证了其中 Cookie 先行与插件延后两条。

## 2. 领域设计结论（仍有效的决策与规范）

### 2.1 脱敏判定引擎（redaction，2026-11-10 PRD+实施方案，已落地）
- **判定优先级终态（SSOT）**：`@sensitive` > 配置 `extra_keys` > 内置硬键 EXACT（authorization/cookie 等 8 键，**永远不可豁免**）> 豁免检查（`@no-redact`/`ignore_keys` 只作用于 SUBSTRINGS 模糊层）> 内置 SUBSTRINGS > 不敏感
- **规范化纪律**：装配期与查询期统一 `trim().to_ascii_lowercase()`（RFC 7230 大小写不敏感）
- **五盲区经验**：①脱敏面必须 Header/URL Query/Body JSON 三出口同策略 ②审计收集与纯计算解耦（并行安全）③硬键护栏防穿透（对硬键的 ignore 声明 → 告警 + 强制敏感）④多值标注解析（逗号/空白混合切分、去重）⑤模板化变量名卫生清洗（`-`/`.` → `_`）
- **零分配热点**：内置词表编译期预排序切片 + 二分查找；自定义词表预分配 HashSet
- **工业界标杆吸收**：Sentry 的 EXACT+SUBSTRING 二元组与 safe_fields 豁免哲学、Bruno 的活文档就地声明、GH Actions 的"过度脱敏事故"反面教训（坚持键形态优先）
- **二期登记（未实施）**：R7 Sensitivity 枚举分级 / R8 `--redact safe|typed|shape` 档位（typed 携带键类、shape 保长——须文档化前缀泄露与同值关联风险）/ R9 值形态识别（JWT/hex-32 形状正则，generate 侧禁用）

### 2.2 重放与免重填（replay-reuse 底账 2026-11-12，22 项中 21 落地）
- **主题命题**：重放 = 信息重放，比对只是副产品；用户要的是"登录态/捕获 token/参数直接复用"
- **四轨道模型**：cookie 文件（跨运行✓）/ capture 变量（进程内）/ history 字节（免登录重放）/ 快照字节——`--with-deps` 闭包执行 + `--var-state` 落盘补齐了跨运行断点
- **未落地**：E-6 captured_keys 入快照（deferred：键名本身可能敏感 + 四层透传侵入；重启条件 = "断言自动生成"类功能立项）；方向性登记：统一"会话资产"抽象（token/cookie/变量单一 session store，R 系落地前不做）、重放 `--target` 同源警告、黄金样本变更检测实践规约

### 2.3 插件生态与 AST 桥（readiness assessment 2026-11-13）
- **基座满足度矩阵**：运行时基座（协议稳定/manifest schema/命令通道/TOFU）≈80% 满足；生态基座缺口 C4（import/export 管线无扩展点）/C6（无安装命令）/C7（命令型示例缺，后补 cmd-hello）/C8（作者契约测试工具缺）
- **形态裁决**：OpenAPI 导入/k6 导出**移交社区插件形态**（2026-11-13 范围裁决，核心不实施）；k6 不适合纯第三方插件承载（解析语义分叉损害"文档即契约"）——AST 桥解除该障碍
- **AST 桥契约要点**（`rupost ast` → AstDocument v1.0，已落地）：三版本轴互不相干（manifest_version / hook protocol_version / AstDocument schema_version）；命令通道无协议版本是设计而非缺陷（`RUPOST_BIN` 注入 = 单一二进制真相源，零版本漂移）；核心承诺 1.x 字段只增不改/不删/语义稳定；**作者六守则**：永远用 RUPOST_BIN、首步校验 schema 前缀、白名单取用容忍未知字段、缺席即降级、README 登记兼容声明、不缓存 AST 跨版本
- **路径 B（import/export 管线插件扩展点）裁决不做**：等出现多个真实第三方格式需求再立项

### 2.4 Web/TUI 工程纪律（mock workbench alignment 2026-11-16，已落地）
- **axum 0.8 陷阱**：动态路径段必须 `"/history/{id}"`，旧 `:id` 语法会运行时 panic
- **DTO 兼容铁律**：web types 新增字段必须 `#[serde(default)]`；改 DTO 后必须 `cargo check --bins --tests`（结构体字面量在 tests/ 同步）
- **只读守卫**：变更类 handler 首行 `state.readonly` 检查 403
- **防任务泄漏**：事件通道 sender 只能移入服务任务、严禁留存于管理结构——Drop 后 recv() 返回 None 让消费协程干净退出
- **词法路径提取**：Mock 路由禁止 `url::Url::parse`（会把 `{id}` 编码为 `%7Bid%7D`）

### 2.5 统一基础服务五准则（unified-services 2026-11-16，已落地）
①领域层零感知（依赖倒置：存储/注册表只收注入的 PathBuf/配置，禁 `std::env::var` 与硬编码 `.rupost`）②serde 向后兼容 ③CLI/TUI/Web 三端同源（WorkspaceConfig 单点快照）④安全边界（[paths] 沙箱囚禁 project_root；AI 凭据仅 `api_key_env` 或 0600 credentials.toml，动态解析的 key 自动注册脱敏词表）⑤Simplicity First（不建上帝对象/单用工厂/多余依赖）

### 2.6 二进制级测试纪律（binary-testing 2026-11-16，T1-T4 已落地）
- **五条军规（测试侧）**：`Command::cargo_bin` 统一定位；路径断言走 posix 归一；TOFU 一律指纹预置禁交互等待；动态内容（端口/时间戳/绝对路径）禁入黄金文件；统一注入 `NO_COLOR=1`
- **pytest 异构三不可替代**：①异构交叉验证（Python hashlib 独立复算 sha256，防"实现自证"）②手动指南 1:1 参数化（文档腐烂由 CI 报警）③独立断言生态（jsonschema/参数化）
- **exit 2 三来源鉴别**：clap 参数错误 `error: ` / 解析错误 `[ERROR] 解析错误: ` / 契约基线 I/O `[ERROR] 契约基线工件错误: `
- **trycmd→assert_cmd 决策记录**：trycmd 1.2 沙箱不自动携带 fixture 文件——改 assert_cmd 精确输出断言形态，零沙箱斗争
- **nextest 纪律**：改变执行拓扑（每用例独立进程），先 optional job 试点再转正

## 3. 安全评估结论（2026-11-07 CLI 安全评估）

**四攻击面结论**：输入面 1 项 P2（import/generate 生成物结构污染——三类走私全被既有防线阻断，无可执行注入，登记"告警不改写"设计任务）；执行面无缺陷；写入面 P1（`--report-file` 静默覆盖+跟随 symlink——**已修复**：suite_presenter 覆盖提示已落地）；泄露面无新发现。

**防御已验证充分面清单**（复用价值：安全审计基线）：`@depends-on` 沙箱多根 allowlist、Web PathSandbox（穿越/隐藏/扩展名/悬空软链）、Host 门禁 RFC 9112 Default-Deny、readonly 三端点 403、静态资产扩展名白名单、`--on-failure` 钩子（env 传递无 shell 拼接/10s kill_on_drop/URL 脱敏）、JSON 报告 body_snippet 脱敏 512B 截断、Mock 仅绑 127.0.0.1、Cookie 0600+TOCTOU 原子创建、历史明文凭据=有意设计（本机存储，外分享走 export --redact/generate 模板化）。

**流程建议（部分未落地）**：`cargo audit` 未纳入 make gate——建议增设 `make audit` 目标（发版前仪式）。

## 4. 测试完备性审计结论（2026-11-09 全域走查）

- 总体：无 P0；抽查 5 组关键守护全部真红（反假守护纪律成立）；生产 unwrap 卫生良好（cookie 25 个/metadata 33 个全在 tests）
- 结构性缺口三项——**后均闭环**：Web 前端 JS 测试基建（现 `tests/web/app_test.mjs` + CI job ✓）、TUI 三文件直测（现 tui_key_actions/features_full/ws_session ✓）、formatter 零直测（后续批次补齐）
- 永久有效的方法论：机械盘点（`#[test]` 计数 + to_str 残留 + unwrap 热点全量扫描）+ 定点读码甄别 + 守卫删实现必红抽验

## 5. 文档治理经验（2026-10-26 全库普查，本次治理的直接依据）

- **化石层教训**：dev/ 旧快照（QUICK_REFERENCE 含幽灵路径与相反结论、progress_summary 三重自相矛盾）证明"归档不清理 = 误导源"；本次治理是其终局执行
- **知识治理四制度**（本次起生效）：①现行核心集之外默认"历史"，入核心集需 progress_summary 登记 ②设想文档生命周期：立项挂"设想中"横幅，取代/搁置更新横幅而非静默；超两季度未启动 → future_backlog 一行条目 + 原文归 git ③PRD 交付物路径写"模块域"不写逐文件路径（防腐最高频矛盾）④单一进度源：同名双 progress_summary 是误读源，必须消除
- **审计方法论**：分区审计 + 争议结论二次实证（grep 代码 + 真实二进制运行）——子代理审计 2 处误报被实证推翻（`--debug` 全局参数存在性、cookie 环境隔离双接线）
- **自我降级横幅**（doc/competition 底稿首创）：被取代文档头部显式声明取代关系——本存档即该制度的延续
- **定位演进链**见 §1；悬空设想 27 份的沉没投资教训：WASM 插件 7 篇/AI 三方案/Rhai 脚本/OpenAPI 文档生成/离线知识库均零落地——设想≠承诺，落地前不进核心集

## 6. archive 历史方案里程碑结论（85 份，2026-11-19 删除）

- **2026-q2（11 份）**：Stage/Sprint 时代设计——多文件 DAG（Sprint 2）、Markdown 生命周期、Mock 服务器、URL 拼接、网络诊断、WebSocket（Sprint 5）、启发式拆分全部落地；未落地：Sprint 3 Rhai 脚本（与 script/ 三胞胎同案，零落地）、离线知识库
- **2026-q3（6 份）**：快照重放 roadmap（掩码/智能 diff/错误脱敏落地；虚拟响应/加密重放未做）、历史存储优化（tail O(N) 已落地，HistoryConfig 未做）、生产调试（阶段 1/2/7 落地；4/5/6/8 未做）、TUI 迭代 v2（落地）
- **2026-q4（34 份）**：质量加固 25 项、TUI v3、测试方案 19 域矩阵、AI 全族（assert/context/zero-config/triage/attributioin/bootstrap/resolve）、生成语义 T1/T2、会话隔离、复现包、契约漂移、流式调试——**全部落地**；未落地：AI OpenAPI-gen P2（`rupost ai gen`）、AI 蒸馏、能力云接入
- **legacy_research（34 份）**：2026-02 设想层（普查定性"悬空设想"）：插件 WASM 7 篇（被 Stdio IPC 体系取代）、AI 方案 A/B/C（被第四条路取代）、Rhai 脚本、OpenAPI 文档生成、TUI 早期方案（被 tui/ 现行档取代）——决策过程记录，结论已吸收进各自现行档案
- 原文找回：`git log --diff-filter=D --name-only -- 'doc/plans/archive/*'` 或任意 2026-11-19 之前的提交

## 7. 未落地设想登记索引（已并入 future_backlog 者）

变量加密（SOPS-like `ENC[...]`）、`rupost doc export`（.http → OpenAPI 3.1 + Redoc 托管，"RuPost 扮演 Converter"路线）、Phase 3 社区移交双项（OpenAPI 导入/k6 场景导出）、AI OpenAPI-gen（`rupost ai gen`）、快照虚拟响应/加密重放、C7 VSCode 扩展独立立项、E-6 captured_keys（隐私评审后）、统一会话资产抽象、黄金样本变更检测实践——明细与裁决见 [future_backlog.md](../plans/future_backlog.md)。第二批回收项见 future_backlog「2026-11-23 文档治理回收登记」节。

## 8. §11 专项安全审计批次结论（S1–S10，2026-11-20~23；原文已删除：执行清单 + 执行手册 2 份）

- **威胁模型定稿**：本地单用户 + 浏览器网页攻击者（localhost CSRF / DNS rebinding / 恶意仓库克隆）；多用户/远程部署明确超界。新防线设计只对齐此模型——超界需求先改威胁模型再改代码。
- **权威指针**：三态结论总表 / 26 路由鉴权矩阵 / RR-1~3 触发门控 → [architecture_review §11](architecture_review_2026-11.md)（唯一权威）；七条防线纪律 → [development_standards §13](../dev/development_standards.md)；插件隐私边界 → [plugin_and_extensibility §3.3](features/plugin_and_extensibility.md)。本节只存未入上述档案的裁决与教训。
- **防线强度实证（验证型结论）**：`allow_project_plugins` 三通道默认关、`is_trusted_dir` 三重校验、插件 env 三件套、Web 三层防御栈、mock 实例上限(8)与 runner Semaphore 均已存在——取证阶段 3 项预判被现场推翻（清单曾以为缺门），执行期 S9 又推翻手册 2 处预判。**教训：安全审计的第一动作是盘点既有防线，不是按通用清单开药。**
- **真缺口三件（建设型，均已修复/收口）**：插件 stdin 全量请求态无首用提示（S4：去重告警 + 隐私边界文档）；interpreter 显式路径逃逸 plugins_dir 同意范围（S1c：裸名限定）；ws bridge 无连接上限（S9：64 cap + 429）。
- **方法论沉淀**：
  - **S7 纵深防御实证形态**：单层拆除仍绿 ≠ 假守护，是真防御冗余（host_guard 外层覆盖 26 路由）；真红条件 = 接线旁路。反假守护的"必红"判定必须对准该测试守护的具体层，逐层验证。
  - **TOCTOU 裁决先例（S3）**：manifest 指纹重校验 = 缓存正确性功能（缓存可能服务过期数据）；exe 本体不做指纹（spawn 读现文件、无"缓存旧 exe"问题、目录级信任覆盖更强威胁）→ 登记触发门控 RR-1 而非修复。缓存一致性校验按"该缓存是否可能服务过期数据"判定，不套"必须重校验"公式。
  - **零判断执行边界**：预裁决决策树 + 实测事实表可把执行者带到机械执行位，但预判仍会被现场推翻（本批 2 处）——判定不可完全委托，执行前现场取证不能省。
- 原文找回：git 历史（提交链 `0aea1476→850a509e` 之前任意提交，`doc/plans/2026-11-20-security-audit-plugin-web.md` 与 `doc/plans/2026-11-23-security-audit-execution-handbook.md`）。

## 9. Web 工作台与里程碑方案批次结论（active/ 10 份，2026-11-23 复审删除；未落地项已回收 future_backlog「2026-11-23」G 节）

- **Web 工作台演进链**（technical-proposal → customization-architecture → hardening plan → md-editor-prd，Stage 3-5 交付）。奠基裁决：**Web = 执行引擎的结果消费与协作面**（非网页版 API 客户端）；**编辑对象 = 文档源文件文本层**（非请求对象——化解与"不做网页版 Postman"红线的冲突）；**磁盘上的文档永远可执行**（`/save` AST 门禁拒存不可执行文档）；**四层可插拔**（自定义前端 / dyn `AssetProvider` / dyn `DocumentStore` / 核心无感知）+ `create_web_router` 纯函数 = Headless Crate 嵌入分发形态；"Web 是又一个 Adapter，handler 内不出现业务规则"判据；K1 事件语义（长连接协议流 ≠ 执行生命周期，不混用 StreamEvent）。**姿态反转记录**：md-editor PRD 原案 `--write` 默认关 + 远程 token 必选 → 现行**默认可写 + `--readonly` 反向保护**（防线由 HostGuard/PathSandbox/readonly 承担，经 §11 S5 复验）。
- **解耦提案 v2（四靶点全部达成，2026-11-23 实测）**：`state/mod.rs` 670→337（creation/lifecycle/tests 拆出）；`editor.rs` 1088→97 纯键位路由（`actions/` 五动作文件）；`response.rs` 854→`response/` 七文件（门面 242）；`cli.rs` 1359 解体为 `cli/` 目录（mod 646 + dispatch + parser + `commands/` 13 文件）。存档决策：四法则（mod.rs 只做门面 / 状态与动作分离 / **渲染期副作用显式前置收敛到唯一入口** / 公共 API 零破坏迁移）；工程教训：**cli.rs 属 bin crate，`cargo test --lib` 覆盖不到其单测，必须 `--bin rupost`**；量化诊断方法论（实测行数+职责+坏味道 → 目标数字，双子代理交叉校准）。
- **Milestones 1-3（M1/M3 完整交付；M2 残卷登记 backlog）**：M1 JUnit（strip_ansi 单点出口 / 脱敏复用 build_json_reports）；M3 `@teardown`（@skip/--only 豁免抽取、原序号保留、快照默认排除）+ Mock 智能 CORS（Origin 回显 + `--no-cors`）。M2 已落地宏通道（hmac_sha256/sha256/random_int）；**残卷核心：`$body` 注入 + URL→Body→Headers 求值序——移动端加签 `{{$hmac_sha256(secret, ts+body)}}` 实质不可表达，M2 业务目标未闭合**（另有递归扫描 / `\{{` 转义 / 时钟冻结 / Faker 扩展）。方法论存档：其 §5 评审修订记录 = "对抗审查可执行度 6/10 → 修订后才可执行"完整案例（9 条照抄必错点：parallel+fail_fast 下 Finally 不可达、partition 破坏 request_number 契约、`context.insert("$body", &mut String)` 编译不过等）。
- **全场景架构审查与路线图（部分落地）**：Phase 1/2 交付；Phase 3（multipart `@file` 上传 / HTML 断言 / Web DAG 执行 / TS SDK）未落地 → backlog G 节；六形态适配矩阵（SPA/SSR/App/微服务/Serverless/传统 Web）与全链路六环节诊断 = 产品 gap 分析方法论；`@teardown` 不变量设计论证（不作为常规依赖节点、挂在 BatchExecutor finally 阶段确定性执行）。
- **插件架构 v2（被 cross-scenario 契约系列取代）**：阶段模型演进 pack/sign/unpack → **Prepare/Transform/Sign/PostResponse/OnFailure 五阶段**；被 03 作废的旧口径（`$PATH` 无条件信任 → 属主/权限校验；项目级 registry.json → 废除防恶意仓库 RCE，改目录 + 静态 manifest + TOFU）；独有决策去向：import 插件协议被 features §131 **显式否决**（命令插件形态承接）、插件输出统一脱敏出口与 readonly 禁插件两项**悬置**（→ backlog G 节，后者建议随安全登记簿复核裁决）；仍最清晰的原文论证：**时延纯净度铁律**（插件进程耗时严禁计入 duration/ttfb，计时器紧邻 execute_raw）与 Stdio IPC v1.0 纪律（stdout 唯一合法 JSON / stderr 排水 / headers 二维数组保序）。
- **场景 C 测试规划（已交付）**：`examples/scenarios/scenario_c_ai_collaboration/` + `tests/scenarios_integration_test.rs` 双守护（含 §4.2 设计的 Axum Test Double WS 服务）；方法论：四大调试模式支持度矩阵；**"测试资产不牵引内核扩面"**（Mock 不支持 WS 时用本地 Test Double 隔离验证，不为测试扩生产 Mock 面）；未落地：Mock 原生 WebSocket 服务端。
- 原文找回：git 历史（2026-11-23 第二批治理之前任意提交，`doc/plans/active/*.md`）。

## 10. 契约门禁闭环、User Story 走查与 v0.5.0 外部实测批修结论（4 份，2026-12-02 第三批治理删除）

- **契约门禁闭环批次**（`2026-11-29-contract-gate-closure-prd.md` Done + 被其全量吸收的 `2026-11-29-contract-strict-prd.md` Superseded，已随 v0.5.0 交付）：
  - **四项核心技术裁决**：①`entry_id` 优先 `@name`（`路径@name`，无 name 退化 `路径#L行号` → `路径#序号`）作为 `--contract-strict` 的硬前置，防止文档上方加行引发全量 id 漂移红灯噪音（已知边界：同名同断言文本折叠为同一键，可接受退化）；②`new` 漂移不计入门禁（前向兼容新增照常写回基线），仅 `summary 非空 && (removed>0 || newly_broken>0)` 触发门禁拦截，空 summary 全错运行不误伤；③**strict 红时跳过基线写回**（防止被拦截的漂移在下一次运行被静默吸收）；④退出码复用 `1`（不扩第四退出码），缺少 `--contract-baseline` 误用由 clap `requires` 直接 exit `2`。
  - **执行链不变量**：`suite_presenter` 返回 strict 拦截标志与 `outcome.has_failure` 在 `dispatch` 合流，**绝不跳过后续报告落盘与复现包生成**；Web `SuiteItemResult` 复用脱敏 DTO `ReportAssertionItem` 补齐批量断言明细。
  - **P2 延后项**：JSON 报告 `contract_drift` 摘要字段（因 JSON 顶层数组形态与 `report_schema_test` 精确键锁，留待 CI 消费者真实信号，已登记 `future_backlog.md` 第三批）。
- **User Story 全场景走查**（`2026-11-29-user-story-api-walkthrough.md`，点检完成）：
  - **方法论**：三源画像合并（debug_guide §9 五画像 + cross-scenario 06 四画像 + wedge 隐含的 PR 审阅者 / AI 智能体 → 7 类画像）× W1/W2/W3 × 16 条 GWT 故事逐条 file:line 实证走查，覆盖画像 × 支柱 × 环境 × 入口四维无空档，发现 F1–F5 全部在 v0.5.0 闭环。
  - **显式维持的三条系统边界（F6）**：①流式帧不入快照（replay 走 HTTP 执行器）；②TUI / Web 不设契约漂移入口（D 节 scope-out；web incident 后端就绪、前端待需）；③`--no-history` 与 Web 详情链互斥。
  - **台账勘误教训（F4/F5）**：11-23 勘误曾误称 `artifact_digests` 无实现、11-10 台账曾误写快照为 `Schema v2`（代码实为 `1.0` 只追加演进）——任何台账否定性声明必须代码实证，禁止凭记忆下全称结论。
- **v0.5.0 外部实测问题批修（KI-1~KI-18）**（`2026-12-02-ki-batch-fix.md`，Done，全量门禁 84 套件 1397/0 绿）：
  - **五簇技术裁决**：①**安装链（P0）**：`install.sh` 提 `BASE` 为全局、远程 `fetch()` 补拼 `$BASE/v$VERSION/$1`，README 一键命令改「先下载后执行」防进程替换吞 404（KI-16/17/18）；②**文档-实现漂移**：`@name` 解析归一四形态 + 空名显式报错（KI-1/1c）、`rupost.toml` 顶层 `default_env` 落 `VariableConfig` 并在 `build_context` 单点回退（显式 `-e` 优先，全入口 SSOT，KI-2）、`print_timing_waterfall` 自 `TestReporter` 抽为公共自由函数供内联 `--debug` 与批量报告复用（KI-3）；③**退出码与管道**：`install_broken_pipe_guard` 在 panic 钩子截获 EPIPE 静默 exit 141（JSON 路径保留 `Result` 错误链，KI-4）、内联失败照常渲染状态行与响应体（KI-5）、空扫描 exit 2 裁决落 CLI dispatch 层不污染 `run_test_suite` 领域语义（KI-6）、`--mode`/`--report` 非法值显式拒绝 exit 2（KI-7）、`history show`/`export` 未命中改新 `NotFound` 变体非 0（KI-8/9）；④**覆盖契约统一**：`generate`/`history export` 补 `--force` 默认以新 `FileExists` 变体拒绝覆盖（KI-10，同时守住 `RupostError::Other` 基线 59 与 `generator` 无直接 `error` 依赖边）；⑤**体验与文档收尾**：UA 绑定 `CARGO_PKG_VERSION`（KI-11）、`suggestion()` 按上下文分流（KI-12）、六系统目录按字面 + usrmerge symlink 双重判定静默不可信告警噪声（KI-13）、quickstart 写明 `--var-state` 落盘范围、架构文档断言运算符对齐实现（删未实现 `matches`，KI-14/15）。
  - **规律提炼**：发布脚本双路径、文档示例契约、CLI 边界契约与错误变体治理四条纪律已固化入 [development_standards §14](../dev/development_standards.md)。
  - **遗留与观察项**：`plugin_pipeline_test` 全量并发下偶发 SIG9（265µs 击杀、对照未复现，疑似进程组击杀与结果判定竞态）与文档示例契约化进 CI / `install.sh` 发布自证已转登记 [future_backlog.md](../plans/future_backlog.md) 第三批；v0.5.0 sidecar 补传与在线冒烟后续由 v0.6.1 多通道发布替代（见 §11）。
- 原文找回：git 历史（2026-12-02 第三批治理之前任意提交，`doc/plans/2026-11-29-*.md` 与 `doc/plans/2026-12-02-ki-batch-fix.md`）。

## 11. v0.6.0–v0.6.1 外部审计修复、M0/M1 交付与发布收尾结论（6 份，2026-12-08 第四批治理归档）

本批归档文档：`2026-11-30-release-followup.md`、`2026-12-03-external-audit-synthesis-and-fix-plan.md`、`2026-12-05-external-test-audit-bugfix-plan.md`、`2026-12-07-m1-implementation-log-and-pending.md`、`lifecycle/07-m0-flash-execution-handbook.md`（因 `src/logs/{mod,collect}.rs` 注释引用保留路径锚点）、`lifecycle/08-m1-bot-findings-flash-handbook.md`。全部未执行尾项已统一收敛至 [`2026-12-08-unexecuted-work-master-inventory.md`](../plans/2026-12-08-unexecuted-work-master-inventory.md)。

- **v0.5.0 发布收尾（`2026-11-30-release-followup.md`）**：
  - 实测暴露并修复了发布链三处失实（taiki-e action 无 checksum 参数需独立 upload-checksums job、`install.sh` 产物名双形态探测、仓库引用硬编码 `zsyzzx`→`zseyen`）；现版本已迭代至 `v0.6.1`（`release-plz` 联动自动发版），原 v0.5.0 补传动作由 `v0.6.1` 三通道实证替代，中期巡检 7 项均已转入 `future_backlog.md` 与总纲 CAT-4。
- **v0.5.1 / v0.6.0 外部审计与红队裁决（`2026-12-03-external-audit-synthesis-and-fix-plan.md` + `2026-12-05-external-test-audit-bugfix-plan.md`）**：
  - **红队方案 C（R0 薄 CLI 契约）**：明确否决厚 Agent 平台（plan/apply、通用策略文件、Landlock、半 sysexits、MCP×10），严格维持 `0/1/2` 退出码；剩余 R0-D1/D3/D4/D5 仅在出现真实 Agent 消费信号时解锁。
  - **AF-1 走查包定位裁决**：`tests_e2e/walkthrough/` 定位为里程碑验收仪器而非 CI 必跑内容（实测隔离 phase 在含全量 bug 的 v0.6.0 上仍全绿，真回归门禁由 `cargo test --workspace` + `verify_features.sh` 承担）。
  - **AF-2…AF-6 全部落地**：并发读消除 `cmd://` 64KiB 管道死锁（N15）；`mask_inline_secrets` 分档引入高特异值形态规则（N14）、断言失败路径统一接入 `RedactionPolicy` 与自身凭据值通道（N4）、无 hints `[REDACTED]` 重放 fail-closed exit 2（N16）、`open_incident_bundle` 校验全部 `artifact_digests`；`logs query` 去默认 `/` 通配且超预算错误优先（04/N13）；全 `@assert` 运算符载入期预检（N2）；走查包隔离 `data/` 拷贝防仓库根 `rupost.toml` 遮蔽。
- **M0 / M1 交付与 PR #24 审查收口（`2026-12-07-m1-implementation-log-and-pending.md` + `07` + `08`）**：
  - **M0 流水线全闭环**：F0 → Phase 0 → M0-Pre → F1（`matches`/`!exists`）→ M0（三层日志源 + Q1-A 按需注入 + `logs query`）全部合入 `main`。
  - **M1 核心不变量与 PR #24（S1/B1–B5）**：`preflight` 失败 detail 统一经 `mask_preflight_detail` 脱敏、相对文件路径以 `rupost.toml` 父目录为基点、SHA mismatch 切片先 `trim()`；`@seed` 三阶段执行机严守「预检用渲染副本、执行用原始克隆」防双渲染，`ensure` 探活继承原请求 headers/plugins/timeout，并行调度器接收 seed 导出的 `initial_cookie_state` 冻结快照，串行 fail-fast 补插完整报告形状并独立追踪 `serial_started` 防误触发 `@teardown`。
  - **工程教训沉淀**：①报告/快照新增 additive 字段必须加 `#[serde(default)]` 保旧 JSON 向后兼容；②含反引号或 glob 元字符的 `jj` 提交描述须用 heredoc + `--stdin` 防 shell 展开；③G26 多值 Header 收敛至 `src/http/` SSOT（`variable→http` 边预登记 `ALLOWED_EDGES`），全链路统一 `from_utf8_lossy`。
