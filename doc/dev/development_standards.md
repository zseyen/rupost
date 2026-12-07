# Rupost 开发规范（实战教训提炼版）

> **文档状态**: Active  
> **来源**: 2026-11-07/09 会话集群的实战教训提炼，后续章节按事故批次增补（每条规则锚定一次真实事故，标注 ⚓）  
> **定位**: [研发流程规范](development_workflow.md) 的执行层细则——流程规定"做什么"，本文件规定"怎么做才不踩坑"  
> **适用**: 全体智能体与人类开发者；与 AGENTS.md §5（CLAP 位置契约）同等级强制力

---

## 1. 提交纪律（jj 工作副本语义）

### 1.1 工作副本快照吸收防范 ⚓
***事故**：一个 `test(cli)` 提交静默吞掉了同工作副本内 1013 行未分段的重构变更（jj 会对整个工作副本做快照），事后需 `jj split` 拆三次才恢复原子性。*

- **规则**：开始任何新工作前，确认 `jj st` 显示工作副本为空或仅含本次工作内容；**多批次并行推进时，每批完成立即 `jj commit`，绝不跨批累积**。
- **规则**：`jj commit` 后用 `jj diff -r @- --stat` 复核提交内容与预期一致——jj 的快照语义会把工作副本内**一切**未提交变更（含其他会话残留）吸入提交。
- **规则**：路径拆分用 `jj split <filesets> -m "..."`，但要知道它对**当前** `@` 的 diff 生效——变更已被早期提交吸收时，需 `jj split -r <旧提交> <filesets>` 在历史内拆。

### 1.2 提交哈希引用的血统校验 ⚓
***事故**：checkpoint 把 Phase 4 交付记为前置契约测试提交的哈希（jj 重写产生同内容副本，diff 为空但非血统祖先）。*

- **规则**：文档引用提交哈希前，用 `git merge-base --is-ancestor <hash> HEAD` 校验血统；jj 重写历史后，同内容副本哈希**不是**有效引用。
- **规则**：`jj describe` 修订旧提交信息后，检查受影响的后代哈希是否已全部更新到文档。

### 1.3 提交信息与事实一致 ⚓
***事故**：提交信息声称"旧实现直接报错拒绝导入"，经临时工程实证 `http` crate 的 `from_str` ≡ `from_bytes`（该层改动是 no-op）；声称"两条断言"实为一条。*

- **规则**：提交信息中的**行为变更声明**必须有实证支撑——对第三方 crate 行为的断言（如 `HeaderValue::from_str` 是否拒绝某输入），用 /tmp 临时工程实测后再写。
- **规则**：数量词（"X 处"、"X 条"）写进信息前先 `grep -c` 实测；修完一处后 grep 全仓同类，确认没有第二处（大小写残留事故：修了 :238 漏了 :140）。

---

## 2. 重构与迁移纪律

### 2.1 编译器当迁移检查器 ⚓
***事故（正面）**：json.rs / commands/ / actions/ 三次大迁移零遗漏，靠的是"同提交改完全部引用、不加兼容 shim"——编译错误即迁移清单。*

- **规则**：类型/函数迁移**同提交改完全部引用点**（`grep -rn "旧路径" src/ tests/` 列清单后再动手），不加 `pub use` 兼容层；bin crate 内确需路径稳定但未被消费的重导出，显式 `#[allow(unused_imports)]` 并注明理由。
- **规则**：迁移提交信息中列明引用点清单（迁移后 grep 复核为零残留）。

### 2.2 glob 导入的隐性依赖显式化 ⚓
***事故**：`stream.rs` 顶部 `use super::*;` 依赖父模块私有 `use std::collections::HashMap`——父模块清理 import 时子模块立即断链。*

- **规则**：子模块经 `use super::*` 隐式获得的**非本模块声明**的名字（父模块的私有 use 绑定），在父模块整理 imports 时必须先审计：`grep -nE "\b(名字)\b" 子模块` 逐个确认来源。
- **规则**：新写的叶子子模块自带完整显式 imports，不依赖父模块的 use 泄漏。

### 2.3 机械 diff 验证等价性 ⚓
***事故（正面）**：发射层整块 dedent 后，"去缩进逐行机械 diff"证实零语义偏差；对照的目测审查曾漏判。*

- **规则**：整块搬移/dedent 后，用 `diff <(sed 's/^    //' 旧块) 新块` 或等效机械手段验证逐行等价；"看起来一样"不算验证。
- **规则**：dedent/整块替换后必跑 `cargo fmt`——机械操作会引入格式漂移（本会话三次 fmt 差异全部源于此）。

### 2.4 计划数字先实测 ⚓
***事故**：解耦提案 v1 的数字约半数失实（字段 46 实为 69、行数 537/552 实为 509/579、"TestArgs 结构体"实为内联字段、5-Tab 清单与真实枚举错位）——双子代理审查被迫全量校准。*

- **规则**：方案/提案中的每个可量化声明（行数、字段数、函数清单、测试数、枚举变体名）写之前用 `wc -l` / grep 实测；**概念性清单**（如"X 个 Tab"）必须对照真实枚举定义。
- **规则**：引用历史文档的表述（如 checkpoint 旧条目）不能直接沿用——旧条目可能已过时，以当前代码为准并勘误旧条目。

---

## 3. 测试纪律

### 3.1 守护测试映射真实调用路径 ⚓
***事故**：非 ASCII header 修复的守护测试走了 `CurlImporter::parse`，但 CLI 实际路径是 `run_curl_import → parse_curl_to_entry` 直连——测试红了也护不住生产路径；且同一 bug 在发射层（第三层）与序列化层（第四层）各有一份，只修/只测一层不闭环。*

- **规则**：写守护测试前先画调用链（生产入口 → 缺陷点），测试必须挂在**生产真实经过**的路径上；同一缺陷的多层副本（parse/读回/发射/序列化）逐层修、逐层测。
- **规则**：修复"静默丢值"类缺陷时，grep 全仓同类模式（`to_str().unwrap_or("")`、`if let Ok(to_str)`）一次列全，逐层处置或显式登记 backlog——"修一层"的提交信息不得声称"全链路"。

### 3.2 测试文件惯例先行 ⚓
***事故**：往子进程风格的测试文件里写了库 API 风格测试（`MultiFormatImporter::import`），编译失败返工。*

- **规则**：向既有测试文件追加用例前，先看文件头部 import 与既有用例形态（子进程 `Command::new(env!("CARGO_BIN_EXE_rupost"))` vs 库 API 直调），保持同构。
- **规则**：`crate::` 与 `rupost::` 的区分——src/ 内用 `crate::`，tests/ 集成测试用 `rupost::`（bin crate 的模块如 `cli` 只能从 bin 测试或子进程触达，`rupost::cli` 不存在）。

### 3.3 可能挂死的测试必须确定性失败 ⚓
***事故（审查发现）**：非回环拒绝测试在强制被移除时会 bind 成功并永驻 serve——以挂死形式变红，靠 CI 超时兜底。*

- **规则**：会 await 长驻操作（serve/循环轮询）的测试用 `tokio::time::timeout` 包裹，失败必须确定性、有时限。
- **规则**：轮询等待（poll 模式）必须有 deadline + 超时断言消息，不得裸循环。

### 3.4 红绿判定先推演 ⚓
***事故**：非回环守卫测试初版把"非法 Header 值"归因于非 ASCII（实为换行符）；覆盖分支的写入测试被审查判为假守护（删修复不红）。*

- **规则**：写测试前回答："删掉被守护的修复，这条测试会红吗？以什么机制红？"——不能回答的测试是假守护。
- **规则**：错误归因用排除法实证——报错文案指向 A 原因时，先构造排除 A 的最小用例再下结论。

### 3.5 大小写与格式口径一次修全 ⚓
***事故**：统一 `--report` 大小写口径时改了 3 处漏 1 处（app.rs:140 单请求提示门），`--report JSON --only 3` 的 stdout 仍被污染——CHANGELOG 声明先于事实。*

- **规则**："统一口径"类修复动手前：`grep -rn '比较模式' src/` 列出**全部**比较点建清单，逐个修、逐个锁测试；CHANGELOG 声明在清单清零后才成立。
- **规则**：格式/旗标语义用表驱动决策测试锁定（先例：`test_global_args_position_contract_table`、`test_determine_report_format_decision_table`）。

### 3.6 覆盖目标按 crate 区分 ⚓
***事故（审查发现）**：验证纪律只列 `cargo test --lib`，而 cli 属 bin crate——12 个单测（含位置契约表）完全裸奔。*

- **规则**：lib 侧改动验证 `cargo test --lib <filter>`；bin 侧（cli/main）改动必须 `cargo test --bin rupost`；涉及子进程集成测试时 `cargo test --workspace` 全量。

---

## 4. 字符串与编码纪律

### 4.1 `to_str()` 静默丢值点全景处置 ⚓
***事故**：非 ASCII header 值在 parse/读回/发射/序列化四层各有丢值形态（报错拒绝/空串/跳过渲染/空串），分三个批次才修全。*

- **规则**：`HeaderValue::to_str()` 只对可见 ASCII 成功——遇非 ASCII 值的**正确默认是 `String::from_utf8_lossy(v.as_bytes())`**（无损或显式可见），`unwrap_or("")` 与 `if let Ok` 跳过均为静默丢值，禁止新增（fitness 棘轮 `header_value_to_str_silent_loss_patterns_ratchet` 机械化兜底，含折叠类 P4）。
- **规则**：lossy 是**显示级保真**而非字节级保真——有效 UTF-8 的非 ASCII 值无损还原；**非 UTF-8 字节序列（如 Latin-1 遗留头）被 U+FFFD 篡改而非原样透传**，且经 `@capture` 进入变量链后污染下游模板。对头字节做签名、逐字节比对等字节级语义场景不得依赖 lossy 读回结果（2026-11-28 WS 握手头收口批登记）。
- **规则**：新增/触碰含 `to_str()` 的代码时，确认该点已在 future_backlog 的丢值点盘点中处置（修复或显式登记）。
- **规则**：`from_bytes` 允许 obs-text（0x80+）但拒绝控制字符（<0x20、0x7F）——header 注入防线依赖后者，改动构造方式时注入测试必须同行提交。

---

## 5. 行为变更与文档同步

### 5.1 行为变更三件套 ⚓
***事故**：空扫描路径下报告落盘语义漂移（短暂改为写空报告），无 CHANGELOG、无测试，被审查捕获后才恢复。*

- **规则**：任何用户可感知的行为变更（含"顺手"的隐式变更）必须同时具备：CHANGELOG 条目 + 锁定测试 + 提交信息声明。三者缺一即未完成。
- **规则**：CHANGELOG 声明的强度不超过事实——"全仓清零"类措辞先 grep 反例（"清零"被一条子进程豁免推翻过）。

### 5.2 注释与实现同步 ⚓
***事故**：catch 分支注释写"回落默认暗色"而实际回落 'light'；MockCompiler 注释"过滤非测试块"在语义变更后失真两轮。*

- **规则**：改行为必改注释——注释描述的是**当前**行为，不是编写时的行为。
- **规则**：删除代码时同步删除/更新其注释（MockCompiler 死代码的注释在删除后一段才修正）。

---

## 6. 安全姿态纪律

### 6.1 新暴露面 fail-closed ⚓
***事故（正面）**：--dev CORS 三层姿态（非回环 fail-fast 于 bind 前 + 横幅 + Host 守卫叠加）经七种 host 形态独立程序实测确认 fail-closed 无绕过。*

- **规则**：任何放宽类开关（CORS/写路径/白名单）必须：默认关闭；强制校验早于资源绑定；校验失败信息含可执行指引；威胁描述点名真实威胁（"浏览器中任意网页可跨域读写"而非模糊的"请勿用于共享环境"）。
- **规则**：白名单/匹配函数的边界输入（变体写法、编码形态）用独立程序实测——matches! 文本命中 ≠ bind 行为符合预期。

### 6.2 横幅与校验的时序 ⚓
***事故（审查发现）**：--dev 横幅在校验前打印，非回环拒绝时输出"已启用→报错"的自相矛盾序列。*

- **规则**：状态宣告类输出放在**全部校验通过之后**；拒绝路径的输出只有错误本身。

> 威胁模型先行、输入来源分级、跨进程边界检查点、TOCTOU 绑定、资源上限、安全测试化、审计触发——七条防线纪律见 §13（2026-11-20 安全审计提炼）。

---

## 7. 审查协作纪律（子代理协议）

***经验**：本会话五轮子代理审查，两轮高效（机械 diff + 实证）、一轮超时、一轮发现审查者自身的假守护。*

- **规则**：审查任务书必须给出**可机械执行的验证任务**（"逐字段对比"、"去缩进 diff"、"临时工程实证 crate 行为"），而非"看看有没有问题"。
- **规则**：审查代理任务书**禁止跑全量测试套件**（编译超时会挂死代理）——门禁由主会话跑，代理专注语义与 diff。
- **规则**：审查发现按 P0/P1/P2 分级落地，P1 以上当批修复；对审查者发现的"该修未修"（如本会话 :140 残留），修复提交本身也要过一遍同样的清单思维。
- **规则**：审查范围用显式 revset 区间（`git log <已审点>..HEAD`）界定，避免重复审或漏审。

---

## 8. 门禁清单（每批次收尾）

```bash
cargo test --workspace          # 全量（含 bin 与子进程集成）
cargo clippy --workspace --all-targets -- -D warnings   # 零警告
cargo fmt --all -- --check      # 格式（机械编辑后必跑）
```

补充项（按改动面）：
* 触及 bin crate（cli/main）→ `cargo test --bin rupost`
* 触及 web 前端资产 → 手工冒烟 + 确认 `cargo build` 嵌入成功
* 触及 TLS/依赖版本 → `examples/run_all.sh`（唯一 TLS 探针）
* 机械批量编辑（perl/python）→ `cargo fmt` 后再 `--check`
* 文档哈希引用 → 血统校验（§1.2）
* 修复类批次（同类模式收口）→ 收尾 `grep -rn '<pattern>' src/` 全仓清零，计数写进提交信息；**清单必须重新派生自 grep，不得沿用历史盘点/任务书清单**（⚓ 2026-11-28：P0-T2 按 11-09 盘点快照修复"6 文件 8 处"，漏网 `web/handlers/run.rs` 响应头与 `ws_runner.rs` 握手头两处同源形态——现由 fitness 头值保真棘轮机械化兜底）
* 任何批次收尾 → 台账对账：`make reconcile`（机械形式）或 `grep -n '<本次触碰文件名>' doc/plans/future_backlog.md`——命中 open 项即闭环勘误或显式登记（⚓ 2026-11-28：流式行号回填与 curl lossy 均为搭车完成，无批次名义交付触发台账闭环，滞留 open 两条至勘误批才发现）

---

## 9. 跨平台兼容与路径安全（POSIX 路径纪律）

### 9.1 暴露路径与断言严格 POSIX 归一化 ⚓
***事故**：Windows CI 跑 `web::store::tests::test_local_fs_document_store_basic_and_sandbox` 和 `tests/batch_testing_test.rs:test_batch_report_json` 报断言失败（`api\\spec.md != api/spec.md` 与 `\\?\C:\... != //?/C:/...`）。原因是局部手工 `.replace('\\', "/")` 存在疏漏；而沙箱 `PathSandbox::resolve_safe_path` 防逃逸严格拒绝 `\` 输入，全库暴露给外部（Web、API、TUI、JSON Report、Snapshot）的路径必须统一为 POSIX 正斜杠。*

- **规则**：禁止在业务层手写 `.replace('\\', "/")` 或 `to_str()` 拼接路径。所有对外暴露（Web API、TUI 视图、JSON Report、Snapshot、导出器）和跨平台比对的路径必须统一调用 `crate::utils::path_guard::normalize_posix_path` 单一事实来源（SSOT）。
- **规则**：集成测试与单测断言跨平台路径时，禁止裸拿 `path.to_str().unwrap()` 直接比较，必须先经 `normalize_posix_path` 规整。
- **规则**：实时文档判定必须统一由 `crate::utils::path_guard::is_live_doc` 与 `LIVE_DOC_EXTENSIONS` 判定（收敛 `.http`、`.md`、`.markdown`），消解散落的扩展名分支匹配。

---

## 10. 协议抽象与领域模型内聚（SSOT 与防 Panic 纪律）

### 10.1 字符串安全截断（防 Panic 契约） ⚓
***事故**：`history/printer.rs` 对短 ID 裸切片 `&entry.id[..8]`，在非标准短 ID 下直接越界 panic；此外多字节 UTF-8 字符（如中文）按 byte 切片会在 char boundary 内部触发 panic。*

- **规则**：字符串按字符数截断统一使用 `crate::utils::text::truncate_chars(text, max_chars, suffix)`；按字节安全截断统一使用 `crate::utils::text::truncate_utf8_bytes(text, max_bytes, suffix)`。
- **规则**：**绝对禁止使用裸切片 `&s[..N]`**，除非先经过显式 `s.is_char_boundary(N)` 或 `s.char_indices()` 保护。

### 10.2 HTTP 谓词与常量集合的 SSOT 与零分配比较 ⚓
***事故**：`cli/parser.rs` 与 `importer/httpie.rs` 分别手写 `let methods = ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];`，并通过 `to_uppercase()` 频繁申请堆内存。*

- **规则**：HTTP 方法判定与列表由领域层 `crate::http::Method` 统一持有（`Method::STANDARD_METHODS` 与 `Method::is_standard`），禁止在外部模块散落硬编码数组。
- **规则**：字符串大小写不敏感判断统一采用 `eq_ignore_ascii_case`，禁止先调用 `.to_uppercase()` 或 `.to_ascii_lowercase()` 制造额外的堆内存分配。

### 10.3 URL Scheme 识别的 RFC 3986 规范性 ⚓
***事故**：全库散落手写粗糙的 `.starts_with("http://") || .starts_with("https://")`，漏判大写 `HTTP://`、IPv6 格式，且无法区分通用 Scheme 与仅 HTTP 协议，并在相对路径含 query 时（如 `/oauth/cb?redirect=https://x`）误判。*

- **规则**：判定合法 Scheme 统一使用 `crate::http::url::has_scheme_prefix`（严格符合 RFC 3986 语法）；判定 HTTP/HTTPS 协议前缀统一使用 `crate::http::url::has_http_scheme`，禁止在业务代码中手工写 `.starts_with("http")`。
- **规则**：环回地址解析统一使用 `crate::http::url::is_loopback_host`，支持 FQDN 尾随点（如 `localhost.`）、方括号 IPv6 与裸 IPv6（如 `::1`）。

### 10.4 领域模型充血内聚（Rich Domain Model 优先于裸闭包） ⚓
***事故**：`ParsedRequest` 缺少语义查询方法，导致导出器、HTTP 运行时、Mock 模块各自手写 4-5 行的遍历闭包解析 `Accept: text/event-stream` 与 `Content-Type`。*

- **规则**：核心实体上的常见查询属性必须在实体上实现领域方法（如 `parsed.is_sse_stream()`, `parsed.content_type()`, `parsed.has_header()`），避免在外部散落嵌套遍历闭包。
- **规则**：流式事件日志与有界落盘统一由 `crate::runner::utils::file_sync::write_log_with_limit` 托管，包含父目录自动探测、上限探测、截断标记与 flush 保护。禁止在协议 Runner 内部复制底层文件 I/O 逻辑。

---

## 11. 离散逻辑治理与 DRY 规范 (Single Source of Truth)

### 11.1 业务知识的单一性（DRY 的第一性原理） ⚓
***事故**：实时文档后缀（`.http`/`.md`/`.markdown`）、HTTP 标准方法名、SSE 协议头嗅探在全库多处存在平行的局部判定，当新增需求或修复边界缺陷时，漏改率高达 60%，破坏开闭原则。*

- **规则**：**DRY 的核心是“系统知识的单一性”，而非仅仅消除重复的代码行**。任何业务规则、合法值集合、格式规范在代码库中必须有且仅有一个**权威定义点（Single Source of Truth, SSOT）**。当规则发生变更时，只需修改该权威点，全库自动同步。
- **规则（坏味道排查清单）**：
  1. **字面量数组重复**：2 处以上出现相同的字面量数组（如 `["GET", "POST", ...]`、`["http", "md", ...]`）→ 必须收敛为关联常量或枚举。
  2. **手写字符串前缀/替换**：散落的 `.replace('\\', "/")` 或 `.starts_with("http")` → 必须提升为纯函数并锁定表驱动单测。
  3. **同构私有 I/O 函数**：在多个不同模块中实现结构相似、仅提示文案微调的私有文件写入/解析代码（如 `write_ws_log_with_limit` 与 `write_sse_log_with_limit`）→ 必须下沉到底层工具层统一复用。
  4. **穿透实体字段做遍历计算**：外部调用方频繁解构 `entity.headers.iter().find(...)` → 必须为实体提供富有表达力的领域方法（Rich Domain Model）。

---

## 12. TDD 驱动重构与行为契约锁定规范 (Test-Driven Refactoring)

### 12.1 契约先行锁定（Red-Green-Refactor 纪律） ⚓
***事故**：在未编写完备表驱动测试的情况下直接修改 `is_loopback_host` 与 `has_scheme_prefix`，导致 `::1` 裸 IPv6 与 FQDN 尾随点漏判，在 CI 阶段才暴露。*

- **规则**：**在对任何既有离散逻辑进行提取、收敛或重构之前，必须先编写测试用例锁定当前行为边界与预期契约**。
- **执行协议 (三阶段闭环)**：
  1. **阶段 1 (Red 先行锁定)**：编写表驱动测试（Table-driven tests），显式包含正向合法值、逆向非法值、边界极值（空串、纯符号、截断点、多字节 Unicode、跨平台路径分隔符、大小写变体）。
  2. **阶段 2 (Green 纯粹实现)**：在唯一的 SSOT 模块中完成极简、无堆内存浪费的高性能实现，使新测试 100% 变绿。
  3. **阶段 3 (Refactor 批量替换与孤儿清理)**：将散落在全库的所有离散调用点逐一替换为调用 SSOT。每替换一处，运行相应模块测试；替换完成后，**彻底删除被取代的私有辅助代码、未使用的导入与旧有死代码（Zero Orphan Code）**。
- **规则（反假守护校验）**：编写守护测试后必须自问：“若删掉/反转核心修复逻辑，本测试能否确定性失败？”无法明确回答或删改实现后仍全绿的测试均属**假守护**，禁止提交。

---

## 13. 威胁模型与信任边界纪律（2026-11-20 安全审计提炼）

> 来源：§11 专项安全审计（2026-11-20~23，原文已归档：结论见 [executed_plans_digest §8](../architecture/executed_plans_digest.md)，审计三态总表见 [architecture_review §11](../architecture/architecture_review_2026-11.md)）的取证与根因分析。核心教训：**安全知识缺载体**——威胁模型靠直觉不靠文档、信任分级靠默认不靠规则、防线靠记忆不靠登记簿、安全行为靠 review 不靠测试。以下七条把安全约束从"事后审计发现"前移为"事前设计约束"。

### 13.1 威胁模型在 PRD 阶段落盘，不在审计阶段补写 ⚓
***事故**：本项目威胁模型（本地单用户 + 浏览器网页攻击者）直至专项审计才显式落盘；`allow_project_plugins`、Host 白名单等防线全部是事故驱动补丁——取证阶段 3 项预判被推翻（原以为缺门，实际门已存在，但无人能从代码结构推断防线全貌，须重新逐文件取证）。*

- **规则**：新功能 PRD（brainstorming 产出）必含固定三问：「新增输入是什么 / 来自哪个信任通道 / 是否离开进程边界」；任一问命中新 IPC 通道（子进程 stdin/stdout、新监听端口、新落盘路径、新协议）即强制附带安全设计段。
- **规则**：威胁模型变更（单用户 → 共享环境等）按重大变更处理，回溯存量防线是否仍成立。

### 13.2 输入按来源三分级，禁止按内容形态判定信任 ⚓
***事故（审计项 N-C/S2）**：插件 manifest 的 `name`/`interpreter` 字段按"开发者配置"心态解析（driver.rs shebang 分支直接 `Command::new(声明值)`），未按"恶意仓库 clone 场景下为攻击者可控输入"做语义安全校验。*

- **规则**：输入信任级别只由**进入通道**决定，与内容无关——**trusted**：用户亲手书写的 CLI 参数与用户目录配置（格式校验）；**untrusted**：仓库 clone 带来的一切（manifest、模板、`.rupost/` 下文件——格式 + 语义安全校验：路径穿越/字符白名单/资源声明上限，且发现须过同意旗标）；**hostile**：网络到达的一切（全量校验 + 沙箱）。
- **规则**：所有"仓库自带内容"的新类型照 `allow_project_plugins` 先例处理：默认隔离，显式同意才加载。

### 13.3 跨进程边界是硬检查点：凭据含量三选一 ⚓
***事故（审计项 N-A）**：插件 stdin payload（`plugin/pipeline.rs:534-547`）全量携带 `request.headers` 与捕获变量——Authorization 头与 @capture token 原样进入第三方子进程；同一功能的 env 通道却已实现 `env_clear` + `PLUGIN_ENV_ALLOWLIST` + `SECRET_DENYLIST` 最小暴露。两条通道两种待遇，因为两个功能在两个时间点被两个心智分别设计。*

- **规则**：数据离开进程边界的每个时刻（spawn 子进程 / 写文件 / 发网络请求）必须做凭据含量分类：含 Authorization/token/cookie/密钥的载荷三选一——**脱敏、显式提示（首用告警）、文档契约明示**，禁止静默全量透传。
- **规则**：新增 IPC 通道时以既有通道防线清单为对齐基线（如 env 通道三件套），不从零各自设计。

### 13.4 校验与使用绑定（TOCTOU） ⚓
***事故（审计项 S3）**：插件生命周期 discover（manifest 指纹 + `is_trusted_dir` 校验）→ 缓存 → invoke（spawn 可执行）三步分离，两个时刻之间文件系统可变。*

- **规则**："校验 A 然后使用 A"的模式，使用前必须重校验（指纹/mtime/权限）或持有已校验句柄；校验逻辑按**资源**集中组织，不按操作步骤分散。
- **规则**：受信任模型保护确不接受重校验成本时，必须显式登记 residual risk（写明攻击前提与上游防线），不允许默认没人想到。

### 13.5 资源上限默认存在 ⚓
***事故（审计项 S9）**：`/run/suite` 无并发 Semaphore、`/mock/start` 无实例上限、`/ws/bridge` 无连接数上限——本地单用户心智"自己打自己不会 DoS 自己"在 Web 端口打开后失效，攻击者可以是恶意网页（CSRF/DNS 重绑定打本机端口）。*

- **规则**：新开可累积资源（连接/实例/并发任务/文件大小/缓存条目）时，实现者必须当场回答"上限是多少、超限行为是什么"（429 或明确错误）；默认值可以硬编码，但必须存在。
- **规则**：DoS 防线的必要性按"恶意网页可达本机端口"威胁评估，不按"是否算传统漏洞"评估。

### 13.6 安全行为测试化 ⚓
***事故**：加固前 318 个测试全部是功能测试——默认隔离、Host 拒绝、路径拒绝、0600 权限等安全行为零覆盖，防线全貌无法从测试推断，任何重构都可能无声拆层。*

- **规则**：安全行为与功能行为同权重进 `tests/` 常驻回归套件：默认拒绝要有测试、越界尝试要有探针（`../` 与编码变体 `%2e%2e%2f`）、上限要有触发测试（超限 → 429）。先例：`tests/web_security_test.rs`、`tests/architecture_fitness_test.rs`。
- **规则**：反假守护检验（§12.1）同样适用——反转被守护的安全逻辑必须确定性变红。

### 13.7 新攻击面触发专项审计登记 ⚓
***事故**：插件隔离与 Web 攻击面在功能落地数轮后才进入审计视野（架构登记簿 §11 未审查面声明迟于功能交付）。*

- **规则**：出现新协议 / 新 IPC 通道 / 新监听端口 / 新"仓库自带内容"类型时，架构登记簿（architecture_review §10）自动产生专项审计项，按三态处置（修复带测试 / 接受带理由 / 门控带条件），禁止停留在"待办"——沿用触发门控登记簿纪律。

---

## 14. 发布、文档契约与 CLI 边界纪律（2026-11-30 ~ 2026-12-02 实测批修提炼）

> 来源：v0.5.0 发布实测修正（2026-11-30）与外部用户按 README/quickstart 全场景走查 18 项问题批修（KI-1~KI-18，2026-12-02，结论见 [executed_plans_digest §10](../architecture/executed_plans_digest.md)）。核心教训：**本地单测全绿 ≠ 真实外部用户首次安装与照文档运行成功**——发布链、文档示例与 CLI 退出码/覆盖契约的边界盲区在外部真机测试中被成簇击穿。

### 14.1 发布脚本双路径同源与一键命令失败传播 ⚓
***事故（KI-16/17/18）**：v0.5.0 发布前 `install.sh` 仅测了 `RUPOST_INSTALL_LOCAL` 离线模式，上线后远程 `fetch()` 因漏拼 `$BASE/v$VERSION/` 把裸文件名当 URL 发给 curl（全平台 500 不可用）；同时 `release.yml` 漏生 `.sha256` sidecar 致校验器一律 REFUSED；README 的 `sh <(curl ...)` 进程替换在 curl 404 时仍把空输入交给 `sh` 并返回 exit 0，伪装安装成功。*

- **规则**：发布安装脚本的远程分支与离线分支必须共享同一 URL/文件名拼装契约，禁止仅测离线分支即放行发布；CI/release 流水线产物命名、sidecar 清单与安装脚本的探测假设必须同批对账。
- **规则**：面向用户的安装/执行一键命令**禁止使用 `sh <(curl ...)` 进程替换形态**；必须「先下载校验（`curl -fsSL <url> -o <tmp>`）`&&` 再执行（`sh <tmp>`）」，确保下载失败阻断后续执行并传播非零退出码。

### 14.2 文档示例即契约，禁止「先写文档后实现」漂移 ⚓
***事故（KI-1/2/3/15）**：外部用户照 README / quickstart / 架构文档书写 `# @name = Login`、`rupost.toml` 顶层 `default_env`、内联 `--debug` 与 `matches` 运算符时连续撞墙——代码要么从未实现（`default_env` 被 serde 静默丢弃、`matches` 仅存在于架构文档），要么解析/渲染口径比文档窄（`@name` 只认空格分隔、内联路径未接入瀑布渲染）。*

- **规则**：用户手册、README 与架构档案中的每个配置键、元数据语法、CLI 选项组合与运算符，必须在写入文档的**同批次**具备对应实现与回归测试；未实现构想只允许登记于 `future_backlog.md`，严禁写进用户指南或现行架构特性表。
- **规则**：全局配置项（如 `default_env`）的默认回退必须下沉至领域构造层单一入口（如 `build_context`），禁止只挂单个子命令，确保 `test` / 内联 / `export` / TUI 全入口同源生效。

### 14.3 CLI 三值退出码、管道守护与覆盖保护全口径对齐 ⚓
***事故（KI-4~KI-10）**：大输出接 `| head` 触发 Rust `println!` Broken pipe panic（exit 101 刷回溯）；内联 4xx/5xx 吞掉状态行与响应体仅留退出码 1；空目录扫描 exit 0、`--mode`/`--report` 非法值静默回落、`history show`/`export` 过滤未命中均 exit 0；`generate`/`history export` 无保护静默覆盖已有目标文件（与 `export -o` / `init` 契约分裂）。*

- **规则**：CLI 退出码三值契约（0 成功 / 1 业务或测试失败 / 2 工具输入或契约工件错误）覆盖全部子命令——空扫描与非法枚举值（`--mode`/`--report`/`--timing`）显式拒绝 exit 2；显式查询或过滤未命中返回结构化 `RupostError::NotFound`（非 0）。
- **规则**：全部写盘类命令（`export -o` / `generate` / `history export` / `init`）默认拒绝覆盖已存在目标（结构化 `RupostError::FileExists`），统一由 `--force` 显式放行；shell 测试脚本中 `mktemp` 会预创建 0 字节占位文件，调用写盘命令时须显式传 `--force` 或改用子路径。
- **规则**：面向终端与管道的 CLI 入口必须安装 Broken pipe panic 守护（静默按 SIGPIPE 惯例 exit 141，不刷 panic 回溯）；内联请求遇 HTTP 4xx/5xx 时「失败」只体现在退出码，仍须照常渲染状态行与响应体供排障。

### 14.4 错误变体结构化与跨平台系统路径噪声隔离 ⚓
***事故（KI-12/13 与 Other 棘轮拦截）**：新增 6 处未命中/文件已存在错误初版挂到 `RupostError::Other`，被 `architecture_fitness_test` 棘轮当场拦红；错误 `suggestion()` 未按上下文分流导致「目标已存在」附带无关沙箱策略文案；Linux usrmerge 环境 `/bin -> /usr/bin` symlink 触发插件目录 `is_trusted_dir` 不可信告警刷屏。*

- **规则**：新增面向用户的稳定错误语义一律定义结构化 `RupostError` 变体（如 `NotFound`、`FileExists`），禁止堆积 `RupostError::Other`（棘轮基线只降不升）；未在模块依赖登记簿登记 `-> error` 边的模块，通过 crate 根重导出 `crate::RupostError` 引用。
- **规则**：错误处方（`suggestion()`）必须按具体语义上下文精确分流，禁止无关安全/沙箱提示串联到普通输入错误。
- **规则**：路径安全校验面对跨平台系统默认布局（如 usrmerge symlink）须同时检查字面路径与规范化真实路径，仅对系统目录静默告警噪声，绝不放松对用户/工作区不可信路径的防线。

---

## 附：本文件维护纪律

* 每条规则必须锚定至少一次真实事故（⚓ 标记）；无事故锚点的通用建议放 future_backlog。
* 新事故提炼时增补对应章节；规则与 AGENTS.md 冲突时以 AGENTS.md 为准并回改本文件。

## 15. 出口面枚举与跨文档断言纪律（2026-12-05 ~ 2026-12-07 外部审计批修提炼）

> 来源：v0.6.0→`2e7118a` 外部全功能走查复核与同日 N4-partial/N6/N8/N10/N11 批修（台账与特征化结论见 [future_backlog K/L/M 节](../plans/future_backlog.md)）。核心教训：**修复面清单靠人脑枚举必漏**——AF-3b 的 grep 枚举法只用了报告面就漏了快照链路；**文字状态断言无锚点背书必漂移**——CHANGELOG 覆盖面声明失实存活一个发布周期、审计计划「转 backlog」三项悬空数周。

### 15.1 脱敏/展示语义变更先枚举全部出口面（含非报告类工件）⚓
***事故（N4-partial，2026-12-07）**：AF-3b 按值掩码通道 `own_credential_values` 只接了报告面出口，incident 复现包 `snapshot.json` 的响应体镜像被漏——服务端回显凭据在复现包明文落盘，外部走查 xfail 维持红到下一批才修（`a7906f6f`）。*

- **规则**：任何掩码/截断/错误输出语义变更，动手前先 `grep` 枚举该数据的**全部**出口——报告四格式、终端、TUI、history、快照（`save_batch_snapshot`）、复现包（incident bundle）、日志取证、AI 上下文——清单写进提交描述；清单必须**显式包含非报告类工件**，因为它们不走报告管线（N4-partial 漏网正因枚举词典里没有「快照」）。
- **规则**：出口修复必须 SSOT 一点覆盖多链路（先例：`a7906f6f` 一点接 incident 复现包 + 常规快照两链路），禁止在每条链路平行写掩码/截断逻辑（§11.1 同源）。

### 15.2 跨文档状态断言必须同批落位且指向可验证锚点 ⚓
***事故（三例，2026-12-07 查漏）**：①CHANGELOG AF-3b 行声称「junit/html/incident 经单一管线继承」而 incident 快照面实测未覆盖，失实存活一个发布周期；②审计计划 §四 三项「转 backlog」裁决（特征化 B/配置遮蔽 UX/对抗用例整包回收）悬空数周——backlog 无对应条目，M 节查漏才补齐；③一笔提交消息声称「交接文档 §3 已标记已执行」实际未改文件，自查后 squash 修正。*

- **规则**：「已转 X」「已覆盖 Y」「已标记 Z」类跨文档断言，必须在**同一提交**内让 X/Y/Z 真实存在，断言处指向可点开的锚点（文件路径 / 测试名 / 提交哈希）；CHANGELOG 的覆盖面声明必须能指出「若声明失实会红的测试名」，指出不出的要么补测试要么改写为事实边界（§13.6 同源）。
- **规则**：§1.3（提交信息与事实一致）同样约束「本提交顺带更新了某文档」类陈述——写消息前 `jj st`/`jj diff -r @` 复核变更清单。

### 15.3 async 执行上下文禁止直调 blocking IO ⚓
***事故（360cd45c 潜伏缺陷，2026-12-06）**：replay/test 日志源 fetch 在 async 上下文直调 `reqwest::blocking`（http.rs:55 处方从未接线）——loki wait_ms 重试窗内 runtime drop → tokio shutdown panic rc=101；v0.6.0 走查绿仅因 release musl 未落竞态窗，属「潜伏到概率窗口才爆」类。*

- **规则**：async fn / async 调用链内禁止出现 `reqwest::blocking` 等阻塞调用；确需 blocking 语义一律 `tokio::task::spawn_blocking` 接线并注明调用方。守护：`architecture_fitness_test::reqwest_blocking_confined_to_wrapped_log_source`（合法点清单制——新增合法点必须同步清单并登记 spawn_blocking 接线位置）。

### 15.4 测试与样例先读领域定义，禁止按记忆猜格式 ⚓
***事故（2026-12-07 N10 实验搭建）**：为搭 SIGTERM 实验连猜 mock 配置 JSON 三次失败（`routes` 扁平 → `body` 字段名 → `response_body` + `headers` 必填），每次失败都是一次后台服务启动成本；`grep "pub struct MockVariant"` 30 秒即可锁定 `variants[].response_body` + `headers` 必填。同日 jj 环境三连坑（非交互 nano 失败 / `branch`→`bookmark` 改名 / log 时间序误当拓扑序）已沉淀 [jj-workflow skill](../../.agent/skills/jj-workflow/SKILL.md)。*

- **规则**：写任何配置/JSON/DSL 样例前，先读领域 struct 定义（`#[derive(Deserialize)]` 的字段、必填项与 `#[serde(default)]`）或其权威文档；调用外部工具子命令前先 `--help` 确认存在性与参数形态，禁止凭记忆书写。

## 16. Code Review、KISS 与组件化准入清单（2026-12-07 全库审计提炼）

> 来源：2026-12-07 全库 Code Review 交接审计（交付记录见 [progress_summary](../plans/progress_summary.md)，延后拆解队列见 [future_backlog N 节](../plans/future_backlog.md)）。本节是**审查入口索引**：五维必查项锚定既有章节正文，不复制条款；KISS 与组件化两条为本节新增的量化红线。

### 16.1 五维必查索引（审查按此逐维过，细节看锚定章节）

- **安全与出口完整性**：新输入三分级（§13.2）、跨进程凭据三选一（§13.3）、TOCTOU 绑定（§13.4）、资源默认有界（§13.5）、脱敏/截断变更先枚举全部出口面含非报告类工件（§15.1）。
- **DRY 与 SSOT**：HTTP 方法（`Method`）、URL Scheme（`http::url`）、路径归一化（`normalize_posix_path`）、实时文档后缀（`is_live_doc`）、字符安全截断（`truncate_chars`/`truncate_utf8_bytes`）、敏感头提取统一走权威点（§9–§11）。
- **TDD 与反假守护**：Red-Green-Refactor 三步闭环（§12.1）；长驻 `await` 必包 `tokio::time::timeout`（§3.3）；每条守护测试必须能回答「删/反哪一行生产代码会红」（§3.4）。
- **编码与错误契约**：禁裸切片 `&s[..N]`（§10.1）、禁 `to_str()` 静默丢值（§4.1）、禁新增 `RupostError::Other`（§14.4）、CLI 严守 `0/1/2` 三值退出码（§14.3）、顶部统一 `use`（Clean Imports，[rust-dev.md](../../.agent/rules/rust-dev.md) 第 7 条）。

### 16.2 KISS 量化准则 ⚓
***事故（2026-12-07 审计实测）**：`src/cli/dispatch.rs` 全文 585 行、零单测，单个 `dispatch` 函数横跨 L27–L585（559 行），把十余个子命令的参数转换、阻塞日志包装与退出码映射塞进同一函数体——违反 AGENTS.md §6「薄路由」规范且无法单测。*

- **规则**：单个业务函数建议 `<= 80` 行（纯声明式映射表、内嵌静态模板除外）；控制流嵌套 `<= 3` 层，超出优先 Early Return / `?` / 子函数提炼。
- **规则**：函数参数 `> 5` 个时收敛为语义结构体；禁止为单一调用点预设泛型或冗余 Trait（YAGNI）。

### 16.3 组件化拆分红线：生产行数棘轮 ⚓
***事故（2026-12-07 审计实测）**：`src/variable/config.rs` 总长 1186 行，其中 679 行是文件尾 `#[cfg(test)]` 单测，生产代码仅 507 行——按总行数度量会误伤高覆盖模块；而 `plugin/registry.rs` 生产代码 904 行才是真超限。两类文件必须区分口径。*

- **规则**：文件体积度量只统计**首个行首 `#[cfg(test)]` 之前的生产代码行数（`prod_lines`）**；单文件 `prod_lines > 650` 进入存量棘轮名单（`architecture_fitness_test::production_file_lines_ratchet`，只许降不许升），禁止新增超限文件。
- **规则**：存量超限文件触碰重构时按「领域模型 / 纯策略计算 / I/O 适配」正交拆分（切分方案登记于审计手册 Card C2）。
- **规则**：CLI `dispatch` 与 TUI `handlers` 只做路由与委托（`<= 100` 行），禁止内嵌协议拼装、文件读写或渲染细节（对齐 AGENTS.md §6/§8）。

---

## 17. 断言 DSL 演进与治理上限（2026-12-07 NEG-1 确立）

> 来源：冷启动包 Wave 2 `C2-CS-1`（NEG-1：`!contains` / `not contains`）。本节冻结 `@assert` 表达式语言（`src/assertion/`）的扩展边界，防止运算符无限膨胀与布尔否定语义漂移。

### 17.1 否定族封顶与通用 `not(...)` 永久禁止 ⚓
***风险锚定（NEG-1 语义分界与 SQL 三值逻辑陷阱）**：API 响应断言天然存在「路径缺失（`PathNotFound`）」「显式 `null`」「类型不匹配」三种非布尔中间态。若引入通用前缀/包裹求反 `not(...)`，`not(body.x == 1)` 或 `not(body.x contains "err")` 在 `body.x` 缺失（或 JSONPath 拼错）时会把 `Error` / `UNKNOWN` 翻转或坍缩为 `TRUE`，重演 SQL 三值逻辑（`TRUE` / `FALSE` / `UNKNOWN`）泥潭，导致接口根本未返回字段却静默变绿（假守护）。*

- **规则（否定族封顶）**：否定断言运算符**封顶于 `exists` 与 `contains` 两族**——即仅保留 `not exists` / `!exists` 与 `not contains` / `!contains`；**永久拒绝引入通用 `not(...)` 求反语法或任意二元运算符的通用否定包装**。
- **规则（缺失语义正交表）**：
  - `not exists` / `!exists`：结构性在场判定——`PathNotFound` → 通过，显式 `null` 或任意值在场 → 失败（`src/assertion/evaluator.rs`）。
  - `not contains` / `!contains`：缺失空满足（`absent -> pass`）——`PathNotFound` → 通过；在场字符串命中 → 失败、未命中 → 通过；显式 `null` / 非字符串左值 / 非法 JSON → 显式报错失败（不放行类型错误）。
  - `!=`：非空值回归边界——`PathNotFound` **继续报错失败**（仅右值显式为 `None` / `null` 时按泛化空值求值）。

### 17.2 新运算符准入双门槛 ⚓
***规则***：后续任何新增 `@assert` 运算符 PR/方案必须在设计文档与 `src/assertion/mod.rs` 同时给出以下两项硬证明，缺一不可：
1. **不可表达性证明**：列出既有运算符组合（`==`/`!=`/`>`/`<`/`>=`/`<=`/`exists`/`!exists`/`contains`/`!contains`/`matches`）**无法表达的真实失败场景**（例：`!contains` 应对“正常响应体省略错误字段，仅异常体含错误子串”，`!=` 因缺失报错、`!exists` 因正常字段在场报错，三者互不可代）。
2. **缺失语义定义**：逐行写明该运算符在「路径缺失 `PathNotFound`」「显式 `null`」「右值 `None`」「非目标类型」四种态下的确切真值或错误类型，并配表驱动决策测试与反假守护变异验证。
