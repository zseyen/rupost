# M1 C2-3 实现纪要与未竟事项（2026-12-07）

> **状态**：`Archived / Done`（2026-12-08 第四批文档治理：M1 与 G26 均已合入 `main`，工程教训已萃取至 [`executed_plans_digest.md` §11](../architecture/executed_plans_digest.md)，未执行项已统一并入 [`2026-12-08-unexecuted-work-master-inventory.md`](./2026-12-08-unexecuted-work-master-inventory.md)；本文件可按需删除，原文留 git 历史）
> **定位**：`m1-preflight-seed` 分支的实现过程留痕——实现中遇到的问题与解法、设计裁决、未执行清单与思考、以及 Wave 1（G26 多值 Header）开工前的完整讲解。供后续会话或他人接手时免于重挖。
> **阅读入口**：接手者先读 §一（现状）与 §五（未执行），再按需下钻。

---

## 一、分支与工作区现状（事实基线）

- **主干 `main`** @ `99d2dde3`（PR #22 审计批已合入）；干净全量回归 **88 套件 1506/0**（2026-12-07 门禁）；`checkpoint.md` 已回填（`089a8673`，default 工作区）。
- **`rupost-m1` 工作区**（bookmark `m1-preflight-seed`）：main 之上 8 笔原子提交，M1 代码面全部完成：

| 提交 | 内容 |
|---|---|
| `e2bf8953` | C2-1 红灯契约（11 场景，历史提交） |
| `6bcf057a` | C2-2 `rupost preflight` 子命令 + `t --preflight` 短路（历史提交） |
| `73037457` | rebase 后台账文档冲突收敛（docs sync） |
| `b5ab9cfb` | M1-0 rebase 对齐 + preflight `config_base` 贯穿 |
| `60a1020d` | C3-M1-1 `@seed` 解析层 + `ExecutionPhase` 阶段模型 |
| `01ee4abc` | C3-M1-2 三阶段执行机 + CLI 开关 + 报告面 |
| `db06cc90` | C2-3 台账同步（progress_summary / CHANGELOG / 04 执行计划） |
| `7f4e06c5` | fitness 棘轮边登记（preflight→variable） |
| `67af088d` | **代码审计修复**（双渲染一致性 + 组件化 + 守护补齐） |

- **验收口径**：`preflight_and_seed_test` **14/14**（11 原契约 + M1-0 套件相邻预检腿 + 2 条 F-09 守护腿）；lib 884；fitness 5/5；`verify_features.sh` 15 步 PASS；fmt/clippy `-D warnings` 零告警；三变异探针（拆屏障 / Site 严检失效 / F-09 失效）均确定性红。
- **default 工作区**：用户并行推进 `v0.6.1` 发版准备（LICENSE / binstall manifest / README badges）+ Wave 0 清尾落笔（竞品文档提取 `11414443` / checkpoint 回填 `089a8673`）。
- **2026-12-07 晚间更新（用户并行会话）**：`--phase m1` 云电脑走查**已执行**，3 断点修复（`45b77a08`：endpoints 变量渲染 / `t --site-file` / 夹具注释）；收口笔（`d8c8388d`：preflight spawn_blocking 隔离 + `--seed-filter` 守护测试 + 测试归组 `tests/runner_suite/`，125/0）；全链连同 TUI 批（z 面板全屏 / w 软换行）**已入本地 `main`**（`0b984e0f`），bookmark `m1-preflight-seed` 同步推进。审计登记的两个缺口（preflight spawn_blocking、`--seed-filter` 守护）均已在此轮闭合。

---

## 二、实现过程中遇到的问题与解法（事故台账）

每条：现象 → 根因 → 解法（防复发加粗）。

1. **rebase 文档冲突**：M1-0 rebase 到 PR #22 后的 main，代码侧零冲突，仅 `CHANGELOG.md` / `progress_summary.md` 2-sided（两侧都在 `[Unreleased]`/台账表头下加段）。解法：合并规则「**rebased 侧在前、destination 在后**」（台账最新在上；CHANGELOG Added 先于 Fixed），python 正则批量解 + `jj squash` 回原提交。
2. **clippy 工具链漂移**：rebase 后 rust 1.99 新 lint 咬旧代码——`collapsible-if`（`scope_for` 嵌套 if）与 `useless-format`（C2-1 夹具无参 `format!`）。解法：`and_then` / `is_some_and` 改写；无参 `format!` → 字面量。**教训：rebase 后先跑 clippy 再写新代码，新 lint 口径一次性对齐。**
3. **E0063 字面量清扫**：给 `TestResult` 加 `phase` 字段 → 全库 17 处字面量构造点爆 `missing field`（ws_runner / contract / json / snapshot_mask / junit / ai fixtures / 6 个测试文件）。解法：编译错误逐点补 + python 正则批量（`BatchRunRequest` / `TestSuiteOptions` 同理）。**教训：宽用 struct 加字段是全库事件；构造器收敛或 `..Default::default()` 可压爆炸半径。**
4. **phase 反序列化向后兼容**：`JsonTestReport.phase` 首版未加 `serde(default)` → 旧 JSON 报告被 `ai triage` 消费时炸 `missing field 'phase'`——**被 `verify_features.sh` 冒烟抓获**（M0 向后兼容红线险些破）。解法：`#[serde(default = "default_json_phase")]`；快照 `ExecutionSnapshotEntry.phase` 同模式。**教训：报告/快照 additive 字段必须 serde default；冒烟脚本里的旧格式消费路径（AI triage 离线降级）正是活网关。**
5. **fitness 棘轮咬合**：m1 全量回归唯红 = `preflight→variable` 边未登记（preflight 复用 `ConfigLoader`，C2-2 引入、M1-0 加深）。解法：按测试处方先入 `architecture_review §10` 矩阵 + `ALLOWED_EDGES` 再复绿。**棘轮按设计工作——这是它第二次抓真问题。**
6. **双渲染语义分叉（审计发现，P1）**：barrier 把 `rendered` 副本传给 `execute_one`（内部还会再渲染一次）——变量值本身含字面 `{{…}}` 时发生深度 2 替换，与主阶段/teardown 的单渲染语义分叉。解法：seed 本体执行**原始克隆**，`rendered` 仅用于 Site 预检与 dry-run 预览。
7. **F-09 零守护（审计发现，P1）**：静态依赖校验（app.rs 载入期）实现后没有任何测试。解法：补两腿黑盒（引用主阶段 `@capture` → exit 2 / 0 外发点名变量；seed→seed 捕获链合法防误伤）+ 变异探针（检查失效 → exit 1 脏放行红）。
8. **parse_seed 严格性不一致（审计发现，P2）**：`ensure` 拒绝多余参数而 env/site/secret 静默吞（`@seed env prod` 无声配成 env）。解法：四型统一显式拒绝，错误表补 2 行。
9. **zsh 提交信息陷阱（本会话再犯）**：message 含反引号（`` `@seed env prod` ``）被 zsh 当命令替换（`command not found: @seed`），文本被掏空；此前另有 `[ts]` glob 吞字事故。解法：**特殊字符信息一律 heredoc 落盘 + `jj describe -r <change> --stdin < file` 修复**。技能 `jj-workflow` 的 `-m` 铁律之上再加一条：含反引号/方括号/glob 元字符的描述走文件法。
10. **测试夹具 format! 转义**：`{{base}}` 经 `format!` 输出 `{base}`（单括号）→ 靶场 404/BaseUrlNotConfigured；需 4 括号 `{{{{base}}}}`。无参后又触发 `useless-format` lint → 最终**纯字面量内联**（人工反转义，勿照抄 clippy 的机械塌缩建议——它会给出错误的最终形态）。
11. **`@capture` 夹具语法**：裸 `# @capture x` 非法，必须 `# @capture x from body.path`；合法腿测试还需 mock 返回 JSON body 让捕获真实解析。
12. **plugin_pipeline_test SIG9 flake**：负载窗口（并行 cargo 构建）下复现、跨用例漂移；干净窗口主干回归 1506/0 全绿——与 future_backlog 已登记观察项吻合，未改代码。
13. **回归日志截断**：后台跑 `cargo test | grep | tail -40` 只留尾部 40 行 → 统计失真（「40 套件 379 过」的假象）。解法：**全量落盘 `/tmp/*.log` 再 python 汇总**（suites/passed/failed 三元组）。
14. **default 工作区并发**：用户在同一工作副本并行发版准备（提交链中途出现新父提交 `3869c7ee`）。解法：**主力移驻 `rupost-m1` 工作区**；主干侧只做快速原子笔（`jj status` 确认干净后一次 describe+new 收口）。
15. **jj workspace 清理**：`jj workspace remove --force` 不存在；实际路径 = `jj workspace forget <名>`（按名）+ `rm -rf` 目录 + `jj abandon` 空头。

---

## 三、设计裁决记录（实现期思考的结晶）

1. **SeedStage 三态**（`Run` / `Only` / `Skip`）挂 `BatchRunRequest`，而非散布尔——`--seed-only` 与 `--skip-seed` 互斥在 clap 层（`conflicts_with`）与编排层双重锁定。
2. **挂起合成（suspend_main）**：`--seed-only` / `--dry-run` / seed 失败三种情况主阶段不派发，改合成完整报告形状的占位结果（0 业务外发、编号契约零破坏）。**seed 失败保留 teardown 清理权**（Finally 的 `started` 从 results 推导，合成路径天然覆盖全文件）；`--seed-only` / `--dry-run` 置空 `started` 抑制 teardown（W11 测试锁「只发 seed PUT」）。
3. **`--only` 默认不跑 seed = 零新增代码**：复用既有 skip 标记豁免抽取（`--only` 选择器把未选中请求标 skip → seed 不入屏障）；`--with-deps` 连带前置 seed 自动成立——选择器统一语义，无特判分支。
4. **F-22（Secret 脱敏）MVP 挂点**：Secret 种子的 @capture 产物**名**进 `result.sensitive_keys`（既有脱敏机器：JSON 策略 `with_key_overrides` / 终端 own_credential_values 通道）；捕获**值**进 run 级 `secret_values` 的深水区**登记不修**（§五.7）。
5. **`--dry-run` 语义选型**：套件级 0 外发预演（非 `--seed-only` 专属组合）——barrier 内 seed 逐个预演 + 主阶段整体挂起合成，`--seed-only --dry-run` 为已测契约（W20）。
6. **双渲染裁决**：见 §二.6——「预检用渲染副本、执行用原始克隆」与 teardown P1-9 模式同构。
7. **`ExecutionPhase::of(metadata)` SSOT**：executor 常规占位与 batch 挂起合成共用同一判定；`is_teardown: bool` 保留为派生缓存向后兼容（pub 字段改方法会撕裂全部调用方）。
8. **phase 序列化**：JSON 报告恒序列化（键集合稳定，W23 锁死）+ `serde(default = "main")`（旧文件兼容）；快照条目 additive 记录 seed 条目（replay 行为不变，信息面扩展）。
9. **契约基线**：`build_contract_summary` 按 `phase != Main` 排除（F-08——seed/teardown 均不污染业务 API 契约）。
10. **ensure 探测**：PUT/PATCH 缺省同 URL GET；2xx 跳写（探测结果即 seed 结果 + 注记）、404 落写入、其余判失败——探测结果与写入结果不混合。

---

## 四、未执行清单（按优先级，含入口）

| # | 事项 | 入口 / 前置 | 状态 |
|---|---|---|---|
| 1 | **`m1-preflight-seed` 推送 + PR**（bookmark 已推进至含收口/走查修复/TUI 的 main tip） | 用户已下达推送指令；`jj git push --allow-new -b m1-preflight-seed` + `gh pr create` | 🔄 执行中 |
| 2 | **`--phase m1` 云电脑走查**（W09–W12/W20/W23 验收） | ✅ 已由用户执行；3 断点修复（`45b77a08`：endpoints 变量渲染 / `t --site-file` / 夹具注释）；`--seed-filter` 守护测试随收口笔落盘 | ✅ 完成 |
| 3 | **M1 合入 main**（Wave 3 收口） | ✅ 本地 `main` 已含全链（`0b984e0f`）；远端合入随 PR | ✅ 本地完成 |
| 4 | **Wave 1 · G26 多值 Header 开工** | 完整讲解与 TDD 计划见 §五；路线图验收原文锁死（双 ACAO 用例删合并逻辑必红） | 📝 讲解已交付，待开工 |
| 5 | **Wave 2 冷启动包 → v0.6.1** | NEG-1 `!contains` / 空满足可观测 / install.sh+binstall+Docker（CA 坑位）/ 冷启动模板；用户已并行启动 LICENSE/binstall/README badges 部分 | ⏳ |
| 6 | **Wave 4 M2 → v0.7.0** | C4-M2-1 红灯 → C4-M2-2 复现包 v2 + Cookie/CSRF（**直接复用 G26 的 SSOT 底座**）→ C4-M2-3 | ⏳ |
| 7 | **F-22 深水区**：Secret 捕获值进 run 级 `secret_values` 通道（现靠 N14 值形态规则 + own_credential_values + Authorization 内置键兜底） | 触发条件 = 「捕获密钥经后续响应回显漏掩码」实测反馈 | 📌 登记 |
| 8 | checkpoint.md 基线随 v0.6.1 发版再刷新（1506/88 → 新口径） | 随发版批 | ⏳ |

**接手速启**：`cd ../rupost-m1 && jj log -r 'main::@'` 看链；契约套件 `cargo test --test preflight_and_seed_test`；门禁 `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings`。

---

## 五、Wave 1 · G26 多值 Header：开工前讲解（全文留档）

### 5.1 缺陷本体

HTTP（RFC 9110 / 原 7230 §3.2.2）允许同名 Header 多行，语义等价于逗号合并列表；真实世界极常见。RuPost 三处 `.get(name)`（reqwest `HeaderMap::get` 只返回首条，其余**静默丢弃**）：

| 现场 | 代码 | 现行为 |
|---|---|---|
| 断言提取 | `src/assertion/extractor.rs:36` `extract_header` | 只见首值；非 UTF-8 直接 `ExtractionError` |
| 变量捕获 | `src/variable/capture.rs:234` `CaptureSource::Header` | 只见首值；非 UTF-8 **lossy**（两处解码语义分裂） |
| TUI 响应面板 | `src/tui/ui/response/headers.rs:37` | `keys()` 对重复名产出多行 + `.get` 每行取首值 → **同一首值重复显示多行**（比「只见首值」更具误导性） |

「静默」是关键词：无报错无告警，用户拿到被截断的事实还以为看见了全部。编号 G26 来自 `web-pitfalls-playbook` 账本。

### 5.2 相关用户与使用场景

**画像 A：写断言的 API 测试工程师**

| 场景 | 现行为（错） | 修复后 |
|---|---|---|
| A1 会话断言误判：网关两条 `Set-Cookie`（首条 tracking、次条 session），断言 `contains "session"` | 首值 tracking → 断言失败，误判「服务端没下发会话」 | 合并值含全部 cookie，断言通过 |
| A2 CORS 断言：双层网关重复 `Access-Control-Allow-Origin`，`==` 精确匹配 | 只比首条；第二条（可能是 `*` 危险配置）不可见 | 合并值全暴露——重复本身即可被断言捕获 |
| A3 代理链排障：多级 `Via` / `X-Forwarded-For` | 只见第一跳 | 全链可见 |

**画像 B：捕获链用户**——B1 `@capture … from header.Via` 只存第一跳（无声丢数据）；B2 同一 header 在断言报错/在捕获得到乱码的跨库语义分裂（心智模型不稳定）。

**画像 C：TUI 排障用户**——C1 响应面板见一条 ACAO 以为配置正确，实为重复两条（经典 CORS 事故形态）；修复后面板读同一 SSOT，所见即所测。

**画像 D：CI 门禁用户（与 Wave 2 直接联动）**——D1 CORS 漂移探针：重复 ACAO 正是漂移信号之一，G26 修好后探针才具备检测能力（**这是 G26 排 Wave 1 的直接原因**）；D2 安全基线多实例断言同理。

**画像 E：M2 复现包用户（Wave 4 底座）**——E1 C4-M2-2 的「上游 Set-Cookie 剥离下游旧 Cookie + XSRF-TOKEN→X-CSRF-Token 联动」必须遍历全部 Set-Cookie；路线图明文「Wave 4 直接复用 Wave 1 修好的多值 Header 底座」。

### 5.3 方案选型（路线图 C1-BUG-1 已冻结）

1. **SSOT 函数**：`src/http/` 新建 `merged_header_values(headers, name) -> Option<String>`（`get_all` + RFC 7230 逗号合并），三调用点全替换——禁三模块平写合并逻辑。
2. **不返回 `Vec<String>`**：断言 DSL 与捕获的值模型是字符串；合并是值模型不变前提下的最小正确修复。
3. **Set-Cookie 陷阱**：`Expires=Wed, 21 Oct …` 自带逗号，合并后不可靠再切分——测试矩阵特意放「多 Set-Cookie 含 Expires 逗号」锁死合并后字节形态；按 cookie 粒度操作留给 M2 Cookie Jar，G26 只负责「看见全部」。
4. **UTF-8 对齐**：统一 `from_utf8_lossy`（存在性 ≠ 可解码性——header 存在却报 ExtractionError 是第二层误判），表驱动含非 UTF-8 用例。
5. **破坏性变更**：`header.X == "精确值"` 在重复下发时从「比首值」变「比合并值」→ CHANGELOG 迁移指引（改 `contains` 或按合并字面量匹配）。
6. **TUI**：面板读同一 SSOT 函数。

### 5.4 TDD 落地计划

```
1. 红灯：SSOT 表驱动（单值 / 双 ACAO / 多 Set-Cookie 含 Expires 逗号 / 缺失 →
   None / 非 UTF-8 lossy）+ extractor/capture 双 ACAO 集成红      → cargo test 红
2. 绿灯：SSOT 实现 + 三调用点替换 + TUI 面板接线                → 全绿
3. 反假守护：退回 .get 首值 → 双 ACAO 用例确定性红（路线图验收
   原文）→ 还原复绿
4. CHANGELOG 破坏性变更条目 + progress_summary/checkpoint 台账   → 全量门禁
一笔原子提交；预计体量 100–150 行
```

**优先级理由**：patch 语义合法（修错误行为）、不依赖任何待裁决项、文件集与 AF 批不相交（可立即开工）、Wave 2 探针与 Wave 4 Cookie 底座的共同前置。

### 5.5 审查查漏补缺（2026-12-07 第二轮对抗审查，8 项）

**G1（事实修正·TUI 现场）**：见 §5.1 修正行——TUI 不止「只见首值」，是 `keys()` 重复名 × `.get` 首值 = **同一首值重复多行**。修法：`keys()` 排序去重 + 每名读 SSOT 合并值。

**G2（架构边预登记）**：`capture.rs:191` 入参本就是 `&HeaderMap`（外部 reqwest 类型，不构成内部边）；SSOT 落 `src/http/` 后 capture 调 `crate::http::` 将**新增内部边 `variable→http`** → fitness 棘轮必红。预登记两处：`ALLOWED_EDGES` + `architecture_review §10` 矩阵。裁决依据：HTTP header 语义知识归 http 模块（AGENTS §9 知识 SSOT），边登记是正价而非妥协（先例：preflight→variable）。

**G3（分隔符钉死）**：合并精确形态路线图未定——裁决 **`","` join（无空格）**：RFC 7230 规范形、最小变换；服务端单行自带 `", "` 的形态本就不受控，SSOT 只保证「多行 → 逗号串接」的确定性；测试矩阵锁字节形态，`==` 迁移指引引用该形态。

**G4（迁移指引扩面）**：CHANGELOG 破坏性条目原只写 `==`；实际波及三面全部入注记：① `==` 精确匹配多值 header；② F1 `matches` 正则**锚定模式**（`^v$` 对合并值 `"v1, v2"` 失配）；③ 非 UTF-8 从 `ExtractionError` 改 lossy（值含 U+FFFD 替换字符）。

**G5（测试落点指定）**：SSOT 表驱动 → `src/http/` mod tests；extractor 级（HeaderMap 夹具双 ACAO）→ `src/assertion/extractor.rs` mod tests；capture 级 → `src/variable/capture.rs` mod tests；TUI 离屏（TestBackend 渲染合并行）按 tui-design-guidelines 可选。红灯顺序：SSOT 表驱动 + extractor/capture 双 ACAO 红 → 实现 → TUI 接线。

**G6（范围裁决·防蔓延）**：全库 `.get` 审计完毕——response 提取面**仅路线图 3 处，无漏**；request 侧命中（mock CORS preflight `origin`/`access-control-request-headers`、web session `COOKIE`、http_runner `CONTENT_TYPE`）均为**单行语义**（请求侧 Header 构造性单行），明确不入 G26 范围。`x-sse-llm-content` 特例分支在合并值上继续生效（行为随合并值走，登记）。

**G7（时序协调）**：G26 文件集（assertion / variable / http / tui）与 M1 批（preflight / runner / parser）除 CHANGELOG 外不相交——可在 main（`99d2dde3`）上新分支/工作区**立即开工，与 M1 走查并行**；CHANGELOG 顺序编辑（先合者先写，后者 rebase 顺带解，本仓已演练两次）。

**G8（验收补充）**：docs 示例面同步——`README` / `doc/guides` 若有 header 断言示例需同步语义（KI-1~18 教训：文档-实现漂移），开工时 grep 一次；其余验收不变（表驱动 + 双 ACAO 删合并逻辑必红 + 全量门禁 + smoke）。

### 5.6 G1 的 TUI 呈现备选方案（四案对照，2026-12-07）

> 评审基准：TUI 是断言/捕获语义的可视化窗口——「所见即所测」是第一架构约束；tui-design-guidelines（无 Emoji、纯 ASCII、按键路由约束）是第二约束。

**方案 A｜合并单行（原计划基线）**
- 形态：每名一行 `set-cookie: session=abc, tracking=xyz`
- 场景：快速扫验存在性/大致值；与断言/捕获语义严格一致——A2 类用户从 TUI 复制值直接写 `contains` 断言即中
- 代价：Set-Cookie 合并串因 Expires 逗号不可逆切分；超长值依赖既有 word-wrap
- 体量：keys 去重 + SSOT 读取，约 10 行

**方案 B｜逐值直显（devtools 风格，pair 稳定排序）**
- 形态：`sort_by_key(name)` 稳定排序后**逐 pair 一行**，同名各值各占一行、保持线上顺序
- 场景：Cookie 分诊（每条 Set-Cookie 独立可读可复制）；协议教学/抓包对照（wire 保真）；**修 bug 最彻底——`.get` 整个消失，不经过键查找就没有键查找的 bug**
- 代价：**与断言语义分叉**——用户从 TUI 复制单值写 `==` 断言必失败（断言看合并串）；A2「复制即断言」场景反噬。弥合需 DSL 逐值索引语法（`header.X[1]`）——DSL 扩面，YAGNI（M2 Cookie Jar 落地前不做）
- 体量：重写展示循环，约 30 行

**方案 C｜计数徽标 + 按需展开（交互增强）**
- 形态：`set-cookie (2): <首值>` 徽标行，按键展开全部值
- 场景：日常扫描不被长值刷屏；徽标计数本身即漂移信号（CI 门禁画像 D：`(2)` 一眼看出 ACAO 重复）
- 代价：面板当前是纯渲染列表，无行级选择/焦点——需引入选中态、按键路由（Left/Right/Tab 冲突路由约束）、展开状态机；交互复杂度与 G26 的 patch 体量严重不匹配
- 体量：状态 + 路由 + 渲染三处，约 100+ 行

**方案 D（推荐）｜A + 重复计数前缀混合**
- 形态：`set-cookie[2]: session=abc, tracking=xyz`——合并单行 + 名后 `[N]` 计数（单值不加标记）
- 场景：A 的全部场景 + **漂移信号在默认视图零成本可见**（画像 D 的 CORS 重复一眼可辨）；诚实边界：单条 cookie 不可复制——这正是 M2 Cookie Jar 的活
- 代价：无（计数是去重循环的副产物）
- 体量：A 的 10 行 + 计数格式化约 5 行

**裁决建议**：采 **D**；**B** 登记为 M2 Cookie Jar 落地后的再评估项（届时 Set-Cookie 专用呈现有真实需求牵引，可连带评估 DSL 索引语法）；**C** 按「走查反馈信息过载」信号解锁。

---

## 六、登记不修项（本轮新增/重申）

- **F-22 深水区**（§四.7）
- **plugin SIG9 flake** 竞态处方（future_backlog 已登记，本轮主干回归再证「负载窗口复现、干净窗口全绿」）
- future_backlog J 段（file:// TOCTOU、W17 deque、walkthrough 风格项）——刻意终态
