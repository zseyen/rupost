# 外部实测审计（v0.6.0）Bug 修复计划（2026-12-05）

> **状态**：`Proposed`
> **输入**：外部测试资料 v0.6.0 报告与 6 份 issue 草稿（被测 commit `668e7fe`；237 条 e2e 全绿、0 回归；新发现 N13–N16 + 走查包 01–05 + 未修遗留 N2/N4/N6）。
> **边界约定**：不修改已 `Accepted` 的 `2026-12-03-lifecycle-repro-logs-preflight/`；不修改 `2026-12-05-unified-roadmap-coldstart-m1-m2.md`（仍 `Proposed`，另有 4 项待裁决）；不向 GitHub 推送 issue/PR；测试资料目录（本机副本）只读。
> **事实核对**：本计划引用的全部源码位置已于当前 `main`（`cb95dfef`）逐一复核。`668e7fe` 之后合入的两个提交（死代码清理、根目录杂物清理）均不触及下列修复目标。

---

## 一、问题清单与定级（全部条目）

| ID | 摘要 | 定级 | 类别 | 归属 | 现成证据资产 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **N15** | `cmd://` 日志源 stdout > 64KiB 死锁 → 10s 超时 exit 2 | **高** | 可靠性 | 产品 | 草稿 03 + `repro/cmd_source_pipe_deadlock.sh`（65007B 过 / 65547B 挂的临界值） |
| **N4** | 服务端回显的 `Bearer` token 在断言**失败路径**泄入 terminal / json / junit / html / 复现包 | 中-高 | 安全 | 产品 | e2e-v060 xfail ×5 |
| **N14** | `logs query` 脱敏只认键名：裸 `sk_live_*` / `sk-*` / 引号 `secret="…"` 原样输出 | 中-高 | 安全 | 产品 | e2e-v060 xfail ×3 + 草稿 06 |
| **N16** | 快照中无回填线索的 `[REDACTED]` 被**字面发送**给服务端 + 误导性「遗留脱敏快照」警告 | 中 | 安全/契约 | 产品 | e2e-v060 xfail ×1 + debug-repro S03b |
| **04** | 默认 `--path /` 使级 2 几乎全命中；200 行预算保留**最早**行 → 窗口尾部 ERROR 被截断 | 中 | 证据质量 | 产品 | 草稿 04 + `repro/logs_query_default_path_truncation.sh` |
| **N13** | 不存在的 `file://` 源 exit 1（未命中）而非 2（来源错误），Agent 无法区分「路径写错」与「没事件」 | 低-中 | 契约 | 产品 | e2e-v060 xfail ×1 |
| **N2** | `@assert status ?? 200` 等语法错误**请求已发出后**才报；`rupost ast` 不报 | 中 | 契约 | 产品 | e2e-v060 xfail ×1（坏正则解析期拒绝已开先例） |
| **05** | 已交付 phase（baseline/m0-pre/f1/m0）未进 CI 绿灯断言；现有冒烟测试 PASS/FAIL 都算合格 | 中 | 流程 | 仓库 | 草稿 05（本机三 phase 已全绿，具备进 CI 条件） |
| **01** | 走查包在仓库内跑：套件目录上溯命中根 `rupost.toml`（httpbingo.org）→ 误红 + 公网请求 | 中 | harness | 走查包 | 草稿 01 + `repro/h1_config_shadowing.sh` |
| **02** | `--phase all` 下 W06 的 1500 请求污染共享 `target.log`（W17↔W19 互扰已证伪） | 中 | harness | 走查包 | 草稿 02（逐对隔离实验） |
| 特征化 A | replay 只校验 `snapshot.json` sha256，`report.json` 摘要进 manifest 却不校验 | 低 | 完整性 | 产品 | e2e 用例已锁现状 |
| 特征化 B | 摘要与数据同目录 → 完整性 ≠ 真实性（防损坏不防恶意） | — | 设计注记 | 产品 | 无需修复，登记设计边界 |
| N6 | 60MB 响应峰值 RSS ≈133MB（整体缓冲无上限） | 低-中 | 资源 | 产品 | e2e-v060 xfail ×1 → 转 backlog |
| N8/N10/N11 | exit 语义 / SIGTERM 输出 / diagnose json 耗时格式 | 未定 | 契约/UX | 产品 | 本轮未重测 → 移交测试侧复测 |

> v0.6.0 报告 §3 的口径修正被本计划承接：「M0 已交付」需附加限定——cmd:// 在 >64KiB 时不可用（N15）、日志脱敏漏裸 token（N14）、时间窗默认参数丢尾部 ERROR（04）、字面凭据重放外发 `[REDACTED]`（N16）。

---

## 二、与现行规划的关系

1. **插入位置**：作为 **Wave 1.5（外部审计修复）** 插入统一路线图的 Wave 1（G26）与 Wave 2（冷启动包 → v0.6.1）之间。全部条目是 bug 修复，**patch 语义合法**，随 **v0.6.1** 发布——与红队审查三的列车裁决（「v0.6.1 纯增量」）兼容；N15/N4/N14/N16/04/N13/N2 均为无争议修复，**不依赖**路线图那 4 项待裁决。
2. **与 G26 无耦合**：G26 改断言提取面（`extractor`/`capture`/TUI），本计划的 AF 波次改 `logs`/`security`/`replayer`/`walkthrough` 面，文件集不相交，可并行或任意顺序。
3. **命名消歧**：提交号用 **AF-\***（Audit-Fix），不与 lifecycle 的 `C-F0/C-F1/M0`、路线图的 `C0-/C1-BUG-/C2-CS-/C3-/C4-`、账本 `G26+` 冲突。问题 ID 沿用测试侧编号（N\*、草稿号），保持与测试资料可对照。

---

## 三、执行波次（TDD + `jj` 原子提交）

> 通用纪律：每项先落**红灯测试**（优先复用现成 xfail / repro 阈值），再实现转绿；每项守护测试经受「反转或删除生产逻辑后确定性变红」检验（反假守护）。全程无外网，靶场走 127.0.0.1。

### AF-1（修订）· 走查包定位澄清（裁决记录，0 天建设）

> 草稿 05 原案（phase 绿灯进 CI + nightly 预期红报告 + 拆分冒烟测试）**否决**，裁决依据留档：

1. **定位依据**：走查包 = 里程碑验收仪器，不是 CI 内容——统一路线图 Wave 3/4 的验收标准原文即「云电脑走查 `--phase m1/m2` 全绿；合入 `main`」，其设计执行时点是里程碑收口、执行者是云电脑上的人/agent。
2. **收益证伪**：实测隔离 phase 在**带本批全部产品 bug（N13/N14/N15/N16/04）的 v0.6.0 二进制上**为 m0-pre 1/1、f1 1/1、m0 7/7 全绿——「phase 绿灯进 CI」抓不到其中任何一个。bug 的真实发现路径是 `--phase all` 跨场景污染 + 外部对抗性输入（缺失文件/裸 token/大输出），均不在 phase 场景内。
3. **CI 保护已存在**：`ci.yml` 已跑 `cargo test --workspace`（多 OS 矩阵，含 logs/redaction/gating/incident 集成测试）+ `verify_features.sh`；且 AF-2…AF-5 的红灯测试将落进 `cargo test`——把本批 bug 类纳入 CI 门禁的路径是那条，不是提升 Python harness。
4. **耦合代价**：「已交付 phase 须 CI 绿」使 CI 绿灯集沦为交付状态的手工投影（每收口一个里程碑都要改 CI），与走查包的验收仪器定位冲突。

防腐改在用点：AF-6a 的启动自检让 harness 腐烂在下次验收运行时响亮失败；现有接线冒烟测试保持原样（docstring 明写「与交付状态解耦」，接线测试本就不该关心 PASS/FAIL）。

### AF-2 · N15：`cmd://` 管道死锁（高，0.5 天）

| 项 | 内容 | 验收 |
| :--- | :--- | :--- |
| AF-2 | **根因**（已核）：`src/logs/sources/cmd.rs:78-104` 的 `run()` 循环里 `try_wait()`，子进程**退出后**才 `read_bounded`——子进程写满 64KiB 管道缓冲即永久阻塞，2MiB 的 `MAX_STREAM_BYTES` 保护形同虚设。<br>**修法**：stdout/stderr 各起读线程与 `try_wait` 轮询**并发**；读侧累积至 2MiB 后**继续 drain 但丢弃**（保住子进程能退出与真实退出码，上限外数据放弃），EOF 即线程退出；超时路径组杀前先 join 读线程，取回已读字节。<br>① 超时错误信息附带「已读取 N 字节」，区分「没输出」与「读不动」；② `ProcessOutput` 语义不变 | 红灯：子进程输出 256KiB，断言 <1s 返回且数据完整/带截断标记（沿用 repro 的 65007/65547 临界值思路）；反转回「先 wait 后读」必须确定性超时变红；`cargo test` / `verify_features.sh` / `run_all.sh` 全绿 |

### AF-3 · 脱敏完整性专项（N4 + N14 + N16 + 特征化 A，1–1.5 天）

四项同根：**键名触发的脱敏对值形态全盲；快照掩码无回填线索时静默外发**。合并为一个 SSOT 工作流，避免三处各修一半。

| 项 | 内容 | 验收 |
| :--- | :--- | :--- |
| **AF-3a（N14）** | `src/security/redact/primitives.rs:138` `mask_inline_secrets` 增加**值形态规则**：`sk_live_[A-Za-z0-9_]{8,}`、`sk-[A-Za-z0-9]{16,}`、`ghp_`/`github_pat_`、`AKIA[0-9A-Z]{16}`、JWT `eyJ…\..+\..+`（现有 JWT 规则仅在键名锚定下生效，改为裸值亦命中）、引号值 `(password\|secret\|token\|api[_-]?key)\s*=\s*["'][^"']+["']` | e2e-v060 的 3 条 xfail 翻绿；原 5 种键名形态脱敏回归不破 |
| **AF-3b（N4）** | 断言**失败路径**的响应体渲染（terminal / json / junit / html / `--incident-out`）统一过同一掩码函数。执行时用 grep **枚举全部 body 渲染点**生成分类清单再逐一接线（不靠记忆，防 A6 式漏点）；默认开启，`--mask-secrets` 保持兼容 | 5 条 xfail 翻绿；`--mask-secret-value` 既有 mitigation 不回退；报告 schema 不变（只改内容） |
| **AF-3c（N16）** | `src/runner/engine/replayer.rs`：快照头含 `[REDACTED]` 且**无 hints / 回填变量缺失**时 → **fail-closed**：exit 2、0 外发、报错指名头与回填方法（`--var KEY=VALUE` 或带 `--var-state` 重制快照）；同时改写误导性「遗留脱敏快照」警告文案（v0.6.0 新制快照同样触发，不是「遗留」）。**范围收敛**：本轮只做 header 面（`:102-146` 回填机制已存在）；body 内嵌 `[REDACTED]` 字面量登记 backlog | 1 条 xfail 翻绿 + 新增「有 hints 正常回填」正向对照；反转回「字面外发 + exit 0」必须变红。**行为变更**：原 exit 0 场景变 exit 2，CHANGELOG 显著注明 |
| **AF-3d（特征化 A）** | replay 完整性校验补上 `report.json` sha256（`src/history/incident.rs` 校验链只验 snapshot） | 篡改 report 后 replay exit 2 指名文件；已有 `test_replay_does_not_verify_report_json_digest` 翻转为守护。特征化 B（真实性/签名）明确不做，登记设计边界 |

### AF-4 · logs query 证据保真（04 + N13，0.5–1 天）

| 项 | 内容 | 验收 |
| :--- | :--- | :--- |
| **AF-4a（04）** | `src/logs/correlate.rs`：① 收集全部候选后**排序再消费预算**——error-marker 事件及其后续堆栈行优先，其余按与锚点时间接近度，最终输出仍按时间序（`:206-234` 现为按输入正序耗尽预算）；② `src/cli/commands/logs.rs:242,263` 默认 `path` 改为空串，级 2 条件（`:159`）重构为「无 path 证据 → 仅 error-marker（+锚点接近度）」，**空串/`/` 都不得再当全匹配通配**；③ `truncated=true` 时 stderr 提示「丢弃 N 条后续事件，其中 M 条含错误标记」 | 红灯：1500 INFO + 末尾 ERROR + 默认参数 → ERROR 必须出现（repro 原样场景）；`--path /api/boom` 行为不回归；`LogFetchStatus` 三态（`types.rs:53` 冻结接口）不动，只改内部过滤 |
| **AF-4b（N13）** | file 源 `metadata()` 返回 NotFound/PermissionDenied → 归类 `LogSourceError`（exit 2，信息含路径），不再落「未命中 exit 1」 | 红灯：不存在路径 exit 2；存在但无命中仍 exit 1（正向对照）；`ftp://` 类未知 scheme exit 2 不回归 |

### AF-5 · N2：校验先于发送（0.5 天）

| 项 | 内容 | 验收 |
| :--- | :--- | :--- |
| AF-5 | 套件编译/解析期对全部 `@assert` 行跑 `parse_assertion`（`src/assertion/parser.rs:65`）——坏正则解析期拒绝（F1 先例）推广到**所有**运算符；`rupost ast` 同步输出诊断并对非法断言 exit 2 | 红灯：`@assert status ?? 200` + 命中计数靶场 → **0 次请求**、exit 2；`ast` exit 2 且指名行号；现有合法断言全量回归不破 |

### AF-6 · 走查包 harness 修复（01 + 02，0.25 天）

| 项 | 内容 | 验收 |
| :--- | :--- | :--- |
| AF-6a（01） | `run_walkthrough.py`：① 启动时把 `data/` 复制进 `ctx.workdir`，套件路径改引用拷贝（祖先链只剩 mktemp 目录）；② 启动自检：`workdir` 与套件文件的祖先链存在 `rupost.toml` 即 abort 并提示仓库外运行。**不改**仓库根 `rupost.toml` 文件名（tests/ 下 10+ 处以其为 fixture，改名破坏面大）；「遮蔽提示」UX 登记 backlog | 仓库内跑 `--phase m0-pre/f1/m0` 全绿且 0 公网请求（repro 场景原样验证：decoy 0 命中） |
| AF-6b（02） | ① 每场景独占 log 文件（`new_target_log(name)`），或 W06 单独靶场实例（类 W18 的 `flood.log` 模式）；② W17 cmd 臂改 `tail -n` 有界输出（N15 已修后仍保留，防大输出拖时）；③ `--phase all` 末尾加顺序无关自检（打乱 M0 场序跑 2 次） | `--phase all` 连续 3 次结果与单跑一致；`--only` 任意组合不互相致红 |

---

## 四、明确不做 / 转登机

| 项 | 处置 |
| :--- | :--- |
| N6（响应体无上限） | 转 `future_backlog` P2——流式上限属设计变更（影响 capture/断言/快照三面），不塞进 patch 批 |
| 特征化 B（完整性 ≠ 真实性） | 设计注记入 backlog：manifest 签名需外部信任根，当前威胁模型只防损坏 |
| N8/N10/N11 | **移交测试侧复测**（本轮未重测），复测结论回来再决定是否立 AF 批次 |
| 草稿 05（walkthrough phase 进 CI / nightly 预期红报告 / 拆分冒烟测试） | **否决**——走查包定位是里程碑验收仪器而非 CI 内容；实测隔离 phase 对本批全部产品 bug 均为绿，CI 化无捕获收益；持续回归保护由 `cargo test --workspace` + `verify_features.sh` 承担（裁决依据见 AF-1 修订） |
| 外部 e2e-v060 对抗用例（70 条）整包回收入库 | 转 backlog——AF-2…5 已为每项修复落红灯测试进 `cargo test`；整包回收属独立决策，不在本批 |
| M1/M2 走查红灯 | 预期（未交付），归统一路线图 Wave 3/4，不在此修 |
| 配置遮蔽 UX 提示（草稿 01 建议 4） | backlog |
| `rupost.toml` 改名 `.example` | 否决——tests/ 10+ 处 fixture 引用，破坏面大于收益；harness 隔离已消除误用路径 |

---

## 五、验证与外部协作

1. **本地验收链**：`cargo test --workspace` 全绿 → `tests/verify_features.sh` → `examples/run_all.sh` → 走查 `--phase m0-pre / f1 / m0` 在仓库外全绿（AF-6a 自检生效）。
2. **xfail 翻绿清单**（对外部套件 `e2e-v060` 的期望）：N2×1、N4×5、N6×1（**不翻**，转 backlog 维持 xfail）、N13×1、N14×3、N16×1 = **11 翻 1 留**。
3. **移交测试 agent 的回归项**：① 用新二进制重跑 `e2e-v060` 与三份旧脚本（usersim 74 项、debug-repro 30 项——AF-3c 会使 debug-repro S03b 断言过期，需重基线）；② N8/N10/N11 补测；③ 走查包更新后 `--phase all` 三连跑；④（AF-3d 落地追加）外部用例 `test_replay_does_not_verify_report_json_digest` 锁的是特征化 A 的**旧缺口行为**（篡改 report.json 放行），AF-3d 后确定性失败——需翻转为守护（篡改 → exit 2 指名）；⑤（AF-3c 落地追加）仓库内三处旧语义锁已随批翻转（resolve 决策表 / incident A4 / snapshot mask-secrets），外部如有个别断言旧「透传 + 遗留警告」文案的用例同理需重基线。
4. **CHANGELOG 行为变更面**（patch 批仍须显著注明）：N16 exit 0→2；N13 exit 1→2；04 默认 `--path` 语义；N4/N14 失败路径与日志输出出现新增掩码。
5. **发布挂点**：随统一路线图 Wave 2 的 **v0.6.1** tag；AF 批次全部合入是 v0.6.1 的新增前置项（与路线图原前置项叠加，列车裁决仍待路线图自己的 4 项裁定）。

---

## 六、排期汇总

| 波次 | 内容 | 估时 |
| :--- | :--- | :--- |
| AF-1 | 走查包定位澄清（裁决记录，无建设） | 0 |
| AF-2 | N15 管道死锁 | 0.5 天 |
| AF-3 | 脱敏完整性（N4/N14/N16/特征化A） | 1–1.5 天 |
| AF-4 | logs 证据保真（04/N13） | 0.5–1 天 |
| AF-5 | N2 校验先行 | 0.5 天 |
| AF-6 | harness（01/02，含防腐自检） | 0.25 天 |
| **合计** | | **2.75–3.75 天** + 0.5 天外部复测（移交） |
