# RuPost 剩余缺陷修复交接文档（面向小型/Flash 级模型执行）

> **日期**：2026-12-07
> **来源**：v0.6.0→`2e7118a` 外部全功能走查报告回流项（`future_backlog.md` K 节）+ 本文执行时新做的源码特征化
> **读者约定**：本文假设你已读根目录 `AGENTS.md` 与 `doc/dev/development_standards.md`。所有命令可直接复制执行；所有锚点（文件:行号）以 2026-12-07 的 `main` 为基准，若行号漂移按锚点描述重新 grep。
> **日落条款**：K 节全部条目关闭（划线标已修）后，本文档归档至 git 历史。

---

## 0. 交接快照（开工前必读）

### 0.1 仓库状态
- 分支：本地 `main`，**领先 origin/main 1 个提交（发行准备文档批次整合）——未经用户明确确认，禁止 `jj git push`**。
- 版本：Cargo.toml 仍 `0.6.0`（v0.6.1 bump 是独立任务，见 `future_backlog.md` L 节发版清单，勿顺手做）。
- 工作副本：N4-partial 修复已落盘（见 §2），**可能已提交也可能还在工作副本**——开工前先 `jj st` + `jj log -r 'main::@' --no-graph` 确认；若未提交且门禁已过，先按 §2.4 提交。

### 0.2 环境操作规约（违反会直接失败）
| 事项 | 规约 | 原因 |
| :--- | :--- | :--- |
| jj 提交 | 一律 `jj describe -m "..."` / `jj new` / `jj squash --from X --into Y -m "..."`，**所有写描述的命令必须带 `-m`** | 非交互 shell 下默认编辑器 nano 会 exit 1，整个操作回滚 |
| 分支操作 | 用 `jj bookmark set <名> -r <revset>` | jj ≥0.45 已把 `branch` 改名 `bookmark`，旧子命令不存在 |
| 提交序 | `jj log` 默认按**提交时间**排序，拓扑序要用 `jj log -r 'main::@'`（自带图）确认 | 本仓历史里时间序 ≠ 拓扑序，曾因此错判折叠范围 |
| 远端测试资产 | 原始 issue 草稿与 e2e-v060 套件在**远端测试盒** `/workspace/rupost-test/`，本机不可达 | N10/N11 的原始 complaint 若需对齐，向用户要，不要猜 |

### 0.3 每单必守的流程（缺一不可）
1. **TDD 三步**：先写红灯测试 → **实测变红并保留输出** → 最小实现转绿 → Refactor。
2. **反假守护**：守护测试必须经受「反转/删除生产逻辑后确定性变红」验证——写完测试后自己反转一次生产代码跑一遍确认。
3. **原子提交**：一个缺陷一笔提交（代码 + 红灯测试 + CHANGELOG 行 + 台账划线，同一笔）。
4. **三层门禁**：`cargo test --workspace` 全绿 + `cargo clippy --workspace --all-targets -- -D warnings` 零告警 + `cargo fmt --check` 零漂移；触碰 CLI 层再加 `tests/verify_features.sh`。
5. **台账闭环**：`future_backlog.md` K 节对应条目按 N4-partial 的已修划线格式更新；`checkpoint.md` §1 质量基线两处测试计数在全量跑过后更新为真实数字。

---

## 1. 术语与退出码契约（全文档共用）

- 退出码契约：**0** = 全部通过；**1** = 测试失败（断言红）；**2** = 用法/配置/来源错误（CLI 传参错、文件缺、载入拒绝）。先例：`--concurrency 0`→2（N1）、缺 file 源→2（N13）、非法 `@assert` 载入拒绝→2（N2）、`--report foo`→2。
- 「SSOT」：同一知识全库唯一权威定义点；修脱敏/截断/退出码这类横切语义时，**只修权威函数一处**，禁止在调用点写平形逻辑。
- patch 语义判据：修「错误行为」（泄漏/挂死/错误退出码）可进 patch 版本；新增能力走 minor。CHANGELOG 行为变更必须显著注明。

---

## 2. 已完成参考案例：N4-partial（照此模板执行后续条目）

- **缺陷**：服务端把 `Authorization` 原样回显进响应体时，报告四格式已掩（AF-3b），但 incident 复现包 `snapshot.json` 的响应体镜像仍是明文——短 token（8 字符）躲过一切形态规则。
- **根因**：AF-3b 的按值掩码通道 `TestResult::own_credential_values` 只接了报告面；快照链路 `src/history/snapshot_io.rs::save_batch_snapshot` 完全没接。
- **红灯**：`tests/failure_echo_secret_redaction_test.rs::incident_bundle_snapshot_never_leaks_echoed_authorization`（镜像 CLI 调用形态 `secret_values=[]`，断言 snapshot.json 无 token）。
- **修复**：`save_batch_snapshot` 掩码分支内 `let mut values = secret_values.to_vec(); values.extend(r.own_credential_values());`——**一点修复覆盖 incident 复现包与常规快照两条链路**。
- **勘误**：CHANGELOG AF-3b 行原称「junit/html/incident 经单一管线继承」失实，已改为 junit/html + 追加 N4-partial 补修条目。
- **台账**：future_backlog K 节条目划线标「已修复（2026-12-07）」。

---

## 3. N6 执行卡：响应体无上限（中工作量，动手前先问用户两个裁决点）

> **✅ 已执行（2026-12-07，提交 `90868022`）**：用户裁决 = 默认 1MB + 截断警告；实现与验收见该提交与 `tests/response_body_cap_test.rs`。以下卡片保留为设计记录。

### 3.1 现象与量化
64MB 响应 → 峰值 RSS 134–153MB（release/debug 同形态），全程无上限。外部套件 xfail `test_n6_large_response_body_is_capped` 维持红。

### 3.2 根因（已特征化）
响应体在 HTTP 层被**整体读入内存**，全下游共享这个 `String`：
- `src/http/client.rs:123`：`let body = response.text().await?;`（内联单请求路径）
- `src/runner/protocol/http_runner.rs:142`：`let body = match response.text().await { ... }`（套件批量路径）

全库无任何 `max_body`/上限常量作用于这两处（`grep -rn "max_body" src/http/ src/runner/protocol/` 仅有快照面的 `max_snapshot_body_bytes`，那是**落盘工件截断**，发生在内存已整读之后，救不了 RSS）。

### 3.3 为什么审计计划裁决「设计变更，不塞 patch 批」
截断会同时改变三面语义，每面都要显式裁决，不许静默：
| 面 | 现状 | 截断后的语义决策 |
| :--- | :--- | :--- |
| 断言 | `body.x == ...` 对完整 body 求值 | 引用 body 的断言在截断时**必须产生显式失败或显式警告**，严禁静默假绿/假红 |
| capture | `@capture body.token` 从完整 body 取值 | 截断时 capture 到的值可能不完整——必须注 warning，且不得让后续请求静默用到残缺值 |
| 快照 | 落盘前已有 256KB 截断（`DEFAULT_MAX_SNAPSHOT_BODY_BYTES`） | 内存截断后该常量语义不变（二级截断，正常并存） |

### 3.4 两个裁决点（**开工前必须问用户**，不要自选）
1. **默认上限值**：建议 `10MB`（API 测试工具的合理上界；超大文件下载不是 rupost 的用例）。
2. **超限行为**：建议「读满上限后**继续读到 EOF 但边读边丢弃**（连接正常收尾、内存有界）+ 请求结果加 warning + body 保留截断前缀并标注」；备选是直接判请求失败（更简单但会让大响应场景整单红）。

### 3.5 实现步骤（裁决后照做）
1. `src/http/` 新增 SSOT helper：`pub(crate) async fn read_body_capped(resp: reqwest::Response, cap: usize) -> Result<(String, bool)>`——chunk 循环读至 cap，超限转丢弃循环读到 EOF；UTF-8 处理与 `text()` 对齐（reqwest `text()` 内部即 lossy）。
2. 替换 §3.2 两处调用点；`truncated=true` 时向 `TestResult.warnings` 注入一条固定格式告警（如 `response body truncated at {cap} bytes (total unknown)`）。
3. 断言/capture 面：`truncated` 标记沿 `Response` 传递，`src/assertion/evaluator.rs` 与 capture 求值处对「引用 body 且 truncated」注入 warning（跟随面先最小化：只加 warning，不改判定——除非用户另有裁决）。
4. 配置入口：`rupost.toml` 增 `[http] max_response_body_bytes`（缺省 = 裁决值；0 或负值载入期拒绝 exit 2，与 N1 家族同型）。CLI 是否加旗标由用户裁决，**最小实现可以只做配置面**。
5. CHANGELOG：`Changed` 段，注明默认上限、截断告警文案、配置键。
6. 红灯测试（先写，实测变红）：单测 `read_body_capped`（本地 TCP server 写 >cap 字节——**复用 `tests/failure_echo_secret_redaction_test.rs::spawn_echo_server` 的裸 TcpListener 模式**）；断言：截断标志 true、返回体长度 ≤ cap、丢弃循环后连接正常收尾；再一条集成：套件跑大响应 mock，断言 warning 存在且请求退出码不因截断而变（裁决 2 选「截断+警告」时）。
7. 反假守护：删掉截断分支（helper 直接 `text()`）→ 红灯必红。

### 3.6 禁止事项
- 禁止静默截断（无 warning 即违规格）。
- 禁止改 `DEFAULT_MAX_SNAPSHOT_BODY_BYTES` 或快照 S-2 sha256 语义（那是已裁决的掩码后形态）。
- 禁止顺带改 SSE/WS 路径（流式协议另有边界，独立批次）。
- 禁止为省事把超限直接 panic/unwrap。

---

## 4. N8 执行卡：无子命令的退出码与输出形态（小工作量）

> **✅ 已执行（2026-12-07，提交 `32d372ac`）**：exit 2 + 干净 stderr；外部 e2e `test_no_args_is_error_exit1` 待重基线。以下卡片保留为设计记录。

### 4.1 现状（已特征化）
`src/cli/dispatch.rs` 的 `Commands::None` 臂：
```rust
None => {
    if cli.args.is_empty() {
        tracing::error!("No command provided");
        std::process::exit(1);
    } else { /* 插件/HTTP 方法双模路由，未知命令已 exit 2，勿动 */ }
}
```
问题两层：① 用户输错命令却看到带时间戳的 tracing 诊断行（`ERROR rupost::cli::dispatch: No command provided`）；② 退出码 1 = 「测试失败」语义，而这是用法错误——按 §1 契约家族应为 **2**（N1/N13/N2 全是先例）。

### 4.2 裁决点（倾向明确，可执行，但 CHANGELOG 要按行为变更写）
改为：`eprintln!` 干净文案（如 `error: 未提供子命令——运行 rupost --help 查看用法`，与 N13/N2 文案风格对齐）+ `std::process::exit(2)`。
- 注意：**外部** e2e-v060 有 `test_01_basics::test_no_args_is_error_exit1` 锁旧行为，合流时需重基线（仓内无锁，`grep -rn "no command" tests/` 已证）；README/文档若提及无子命令行为需同步。
- patch 判据：错误退出码修复有 v0.5.2 F0 先例，合法。

### 4.3 步骤
1. 红灯：仓内集成测试锁「无子命令 → exit 2 + stderr 含可读文案且**不含 tracing 时间戳/模块前缀**」。形态参考 `tests/ast_exit_code_test.rs`（子进程跑真实二进制断退出码/stderr 的既有模式）。
2. 改 `dispatch.rs` 两行（输出 + 退出码）。注意**不要动** `else` 臂的插件路由。
3. CHANGELOG 行为变更注记（exit 1→2 + 文案变更）。
4. 台账闭环 + 门禁。

---

## 5. N10 执行卡：SIGTERM 行为（特征化任务，**禁止直接改码**）

### 5.1 已证事实
全库 `grep -rn "SIGTERM|signal|ctrlc" src/ --include="*.rs"` 无任何信号处理（仅 redact 测试里 "signal" 一词撞名）——进程对 SIGTERM 无任何优雅处理，默认 OS 直杀。

### 5.2 原始 complaint 未对齐
N10 的原始 issue 草稿在远端测试盒 `docs/issue-drafts/`， complaint 具体指向未知（可能是：被 SIGTERM 杀掉时无清理/无提示/工件半截）。**第一步**：向用户索取草稿原文或授权从远端取回；拿不到再做本地特征化。

### 5.3 ✅ 特征化结论（2026-12-07 实测，macOS arm64 · debug 构建 · mock 3s 延迟中途 kill）
| 观察项 | 结果 |
| :--- | :--- |
| SIGTERM 中途杀 | **exit 143**（128+15，OS 默认直杀），无任何中断提示/清理输出，无 Batch Summary |
| 工件残留 | **无半截工件**——history/快照/incident/report 全部在运行完成后经 `AtomicFileWriter` 原子写入，中断时未开始写（结构性无损坏风险） |
| SIGINT 对照 | 非交互 shell 后台作业继承 `SIG_IGN`（shell 语义），**该环境不可测**；交互终端 Ctrl-C 行为待人工验证 |
| 判读 | 数据完整性无风险（原子写）；缺口仅在 UX 面——中断无提示、无干净退出码语义。**是否立项优雅退出（如 `interrupted` 提示 + 约定退出码）交用户裁决；在裁决前禁止加 signal handler** |

---

## 6. N11 执行卡：diagnose JSON 耗时格式（小工作量）

> **✅ 已执行（2026-12-07，提交 `e2e84fd9`）**：五字段毫秒整数化 + 语义锁翻转；消费面清点结论同提交说明。以下卡片保留为设计记录。

### 6.1 根因（已特征化）
`src/http/diagnose.rs` 的 `DiagnosticsReport` 四个字段是 `std::time::Duration`：
`dns_lookup_duration` / `tcp_connect_duration` / `tls_handshake_duration: Option<Duration>` / `total_duration`。
serde 对 `Duration` 的默认序列化是 `{"secs":0,"nanos":152837100}`——JSON 消费者（Agent/脚本）无法直接读出毫秒数；而快照侧 `SocketDiagnostics`/`TimingWaterfallUs` 早已是整数微秒（`_us` 后缀），同库两形态不一致。

### 6.2 方案（保持 JSON 键集合稳定）
给四个字段加 `#[serde(serialize_with = "...")]`，输出为**整数毫秒**（`u64`，建议 `as_millis()`，`Option` 臂跳过 null），**字段名不改**。反序列化保持宽容（`deserialize_with` 接受旧 `{secs,nanos}` 与新数字双形态，或只读数字 + `#[serde(default)]`——以不破坏既有文件回读为准）。

### 6.3 消费面清点（改前逐项核对，改后全绿）
| 面 | 影响 |
| :--- | :--- |
| `diagnose` CLI `--format json` stdout | 目标修复面 |
| `TestResult.diagnose_report` 进 JSON 测试报告 | 值形态变化——先读 `report_schema_test` 确认锁的是键集合还是值类型；若锁值型需同步更新该测试 |
| `SocketDiagnostics::from_diagnose`（快照面） | 内部 `as_micros()` 换算，读的是结构体不是 JSON——不受影响 |
| `tests/diagnose_integration_test.rs` | 断言 `.as_nanos()` 结构体字段——不受影响 |
| `src/ai/rules.rs` 是否解析 diagnose JSON 文本 | **改前先 grep**，有则同步 |

### 6.4 步骤
1. 红灯：diagnose json 文本断言 `"total_duration": <数字>`（非 `{"secs":..}` 对象）。
2. 实现 serde attrs。
3. CHANGELOG（`diagnose --format json` 与 JSON 报告中 diagnose 字段的值形态变更注记）。
4. 门禁 + 台账闭环。

---

## 7. 完工定义（每单收尾 checklist）

- [ ] 红灯测试先实测变红，输出留档在提交说明里
- [ ] 反假守护自验：反转生产逻辑 → 守护测试确定性变红 → 还原
- [ ] `cargo test --workspace` 全绿；`clippy -D warnings` 零告警；`fmt --check` 零漂移
- [ ] CHANGELOG 对应段更新（行为变更显著注明）
- [ ] `future_backlog.md` K 节条目划线标已修（格式照 N4-partial 条）
- [ ] `checkpoint.md` §1 两处测试计数更新为本次全量的真实数字
- [ ] 一笔原子提交（`jj describe -m` 带 -m！），message 格式：`fix(<域>): <一句话>（N<编号>）`
- [ ] **不 push**，等用户确认
