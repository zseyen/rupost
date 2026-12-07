# RuPost 统一演进与冷启动执行计划（2026-12-05）

> **状态**：`执行中`（2026-12-07 更新：Wave 0、Wave 1.5 AF-1…AF-6、单包+测试合并、Wave 1 G26 与 Wave 2 C2-CS-1…4 全部完成并通过全量门禁，正在执行 Phase A `v0.6.1` 发版；随后进入 Phase B 修复 `rupost-m1` `--phase m1` 走查 3 断点〔`endpoints[].url` 渲染、`test --site-file`、夹具注释误触〕与 Phase C Wave 3 合流）——原始收敛来源：`web-pitfalls-playbook`、`rupost-m1` 工作区 `m1-preflight-seed`、`doc-lifecyle`（`xtqwnzmn`）与 `lifecycle` 计划
> **日落条款**：Wave 0–Wave 2 若未于 `2026-12-31` 前完成落地，本计划文档自动归档至历史并重审。
> **边界约定**：不修改已 `Accepted` 的 `doc/plans/2026-12-03-lifecycle-repro-logs-preflight/` 核心文档；本文件承载跨源收敛后的统一执行序列、Bug 修复、冷启动促进包、M1/M2 收口、发版指引与 AI 模块解耦方案。

---

## 一、实测基线与分支现状

| 来源 / 分支 | 当前状态（2026-12-05 实测） | 处置策略 |
| :--- | :--- | :--- |
| **`main`** | M0-Pre / F1 / M0 + PR #21（N-1 走查与契约门禁）+ PR #22（AF 审计批修 Wave 1.5）已合入；2026-12-07 @ `1053c84a`（发行准备文档批次整合提交，8 files +166/−16） | 统一合流主干 |
| **默认工作区** (`uvvusyzl` / `3704df0b`) | `refactor(cleanup)` 死代码清理提交 | ✅ 已合入 `main`（随 PR #22 列车）；2026-12-07 发行准备文档批次 5 笔整合为 `1053c84a` rebase 合入 |
| **`rupost-m1` 工作区** (`m1-preflight-seed`) | **M1 C2-1 / C2-2 / C2-3 代码面全部完成**（`preflight` 子命令 + `@seed` 三阶段执行机；`preflight_and_seed_test` 12/12 全绿 + 双变异探针） | 待 `--phase m1` 云电脑走查后合入 `main` |
| **`doc-lifecyle`** (`xtqwnzmn` / `10ecdf7d`) | 滞后于 `main`（基于 `v0.5.1`）；计划正文已全量进 `main` | ✅ C0-1 已执行（2026-12-07）：竞品文档 `2026-12-03-lifecycle-competitor-differentiation.md` 已随整合批次落 `main`，过期 bookmark 已删除 |
| **`web-pitfalls-playbook`** | 产出的工程需求：**G26**（多值 Header 合并提取）、**NEG-1**（`!contains` / `not contains` + 空满足观测 + Triage 签名 + DSL 治理上限）、**分发补齐**（`install.sh` 微调 + `binstall` + Docker）、**H4**（部署后持续外部探针） | 并入本计划 Wave 1 / Wave 2 / Wave 5 |

---

## 二、全局路线总览

```mermaid
flowchart LR
    W0["Wave 0: 仓库清理与基线对齐"] --> W1["Wave 1: Bug 修复 (G26 多值 Header)"]
    W1 --> W2["Wave 2: 冷启动加速包 (NEG-1 + 分发 + CI 模板) → v0.6.1"]
    W2 --> W3["Wave 3: M1 收口 (@seed 阶段机 + --dry-run)"]
    W3 --> W4["Wave 4: M2 收口 (repro.http v2 + Cookie/CSRF) → v0.7.0"]
    W4 --> W5["Wave 5: P1 扩展 + AI 解耦 + H4 评估"]
```

---

## 三、分阶段原子执行计划（TDD + `jj` 原子提交）

### Wave 0：仓库基线整理与历史遗留清理（0.5 小时）

| 提交 | 内容 | 验收标准 |
| :--- | :--- | :--- |
| **C0-1** | 从 `xtqwnzmn` 单文件提取 `doc/competition/2026-12-03-lifecycle-competitor-differentiation.md` 至 `main`，删除过期 bookmark `doc-lifecyle` | `jj bookmark list` 干净；该竞品文档落盘 |
| **C0-2** | 清理根目录临时杂物（`test_manual_init/`、`test_scratch/`、`test.http`），防止 `jj` 快照误吸；同步刷新 `checkpoint.md` §1 当前基线；合入 `uvvusyzl` | `jj st` 干净；`cargo test --workspace` 全绿 |

---

### Wave 1：高优 Bug 修复（0.5–1 天）

| 提交 | 缺陷 / 内容 | 触及模块 | 验收标准（TDD + 反假守护） |
| :--- | :--- | :--- | :--- |
| **C1-BUG-1** | **G26：多值 Header 提取静默丢值与语义分裂修复**<br>① 抽取单一权威函数（`HeaderMap::get_all` + RFC 7230 逗号合并），统一替换 `src/assertion/extractor.rs`（`extract_header`）与 `src/variable/capture.rs`（`CaptureSource::Header`）的 `.get(name)`；<br>② 对齐两处 UTF-8 解码行为；<br>③ 同步审计修复 `src/tui/ui/response/headers.rs` 的 `resp.headers.get(&k)` 多值展示截断；<br>④ 在 `CHANGELOG.md` 标注破坏性变更（精确 `==` 匹配多值 header 的迁移说明） | `src/http/` 或 `src/utils/`（SSOT 函数）、`src/assertion/extractor.rs`、`src/variable/capture.rs`、`src/tui/ui/response/headers.rs` | 表驱动单测覆盖：单值、双 `Access-Control-Allow-Origin`、多 `Set-Cookie`（含 Expires 逗号）、缺失、非 UTF-8；删除合并逻辑后双 ACAO 用例确定性变红 |

---

### Wave 2：冷启动促进包 → 发版 `v0.6.1`（1.5–2 天）

> 核心目标：让任意新项目 30 分钟内零摩擦接入 `rupost`，且首次运行即可闭环真实线上盲区（CORS 漂移 / 安全基线 / 响应异常）。

| 提交 | 内容 | 验收标准 |
| :--- | :--- | :--- |
| **C2-CS-1** | **NEG-1：否定包含断言 `!contains` / `not contains`**<br>① `src/assertion/{types,parser,evaluator}.rs` 新增 `CompareOp::NotContains`（缺失 → 空满足 `absent → pass`）；同步检查 `src/ws/matcher.rs` 的 `CompareOp` 复用分支；<br>② 表驱动测试锁死语义矩阵 + **锁定 `!=` 缺失仍报错**的回归边界；<br>③ 在 `src/assertion/mod.rs` 与 `doc/dev/development_standards.md` 写入 **DSL 治理上限**：否定族封顶于 `exists`/`contains`，永久拒绝通用 `not(...)`（规避 SQL 式三值逻辑泥潭），新运算符准入必须给出“现有组合不可表达的真实失败场景”与“缺失语义定义” | 决策表全绿；反假守护（删空满足分支 / 删 parser 预检）确定性变红 |
| **C2-CS-2** | **空满足可观测化 + AI Triage 新签名**<br>① 报告汇总行显式打印 `N/M 条否定断言为空满足（absent → pass）`，JSON 报告增加增量可选字段（不破坏旧消费者）；<br>② `src/ai/rules.rs` 增补 `PathNotFound-on-Compare` 失败签名 | 报告单测 + triage 规则单测全绿；`architecture_fitness_test` 零违规（不增 `eprintln!` 基线） |
| **C2-CS-3** | **多通道分发最后一公里（含 TLS CA 与 ARM64 坑位修复）**<br>① 微调 `install.sh`：支持 `RUPOST_INSTALL_VERSION`、兼容 `-v v0.6.1`（剥离可选 `v` 前缀）、新增 `aarch64-unknown-linux-musl` 平台分支；<br>② `Cargo.toml` 追加 `[package.metadata.binstall]`；<br>③ `.github/workflows/release.yml`：补 `aarch64-unknown-linux-musl` 构建矩阵；增加 `permissions: packages: write`；复用 `musl` 产物发布 multi-arch Docker 镜像至 `ghcr.io/zseyen/rupost`（**必须使用含系统 CA 证书的 `distroless/static-debian12:nonroot` 或 `alpine`，禁止裸 `scratch`——因 `reqwest` 使用系统根证书，`scratch` 会导致 HTTPS 全挂**） | `install.sh` 本地离线自证 PASS；Docker 容器内运行真实 HTTPS 请求（如 `GET https://httpbingo.org/get`）冒烟 PASS |
| **C2-CS-4** | **冷启动模板、脚手架与 CI 门禁最佳实践**<br>① 评估 `rupost init` 增加精简门禁模板（如 `--template smoke`），一键生成带 `==` / `!contains` / `!exists` 的最小 `.http` + `rupost.toml`；<br>② `examples/` 与 `doc/guides/` 新增开箱即用的「部署后门禁冷启动套装」：三探针成对矩阵 + `--strict-vars` + 连续 2 次失败迟滞 + `advisory/assured` 标注 + 公开仓库 `upload-artifact` 脱敏警示（`retention-days: 14`）；<br>③ 刷新 `README.md` 首屏 30 秒上手路径 | `make gate-all`（含 `verify_features.sh` 与 `examples/run_all.sh`）100% PASS；打 tag 发布 **`v0.6.1`** |

---

### Wave 3：M1 收口 — 部署预检与 `@seed` 阶段机（1.5–2 天）

在 `rupost-m1` 工作区（`m1-preflight-seed`，已完成 C2-1/C2-2）rebase 至最新 `main` 后完成 C2-3：

| 提交 | 内容 | 验收标准 |
| :--- | :--- | :--- |
| **C3-M1-1** | **Parser 与阶段模型**：解析 `# @seed [ensure [<probe-url>] \| env \| site \| secret]`；静态校验禁止与 `@teardown` 共用、禁止引用非 seed `@capture`（exit 2）；引入 `ExecutionPhase`（`Seed` / `Main` / `Teardown`）与 JSON 报告 `phase` 三态字段 | 静态校验与解析单测全绿 |
| **C3-M1-2** | **三阶段执行机与 CLI 开关**：`BatchExecutor` 落地 Stage 1 串行屏障 + 产物冻结广播；`Site` 阶段缺变量抛 `SeedInputError`（exit 2，0 外发防脏写）；`Secret` `@capture` 入 `RedactionPolicy` 脱敏集；接入 `--seed-only`、`--skip-seed`、`--seed-filter`、`--dry-run`（0 外发 exit 0）；`contract_drift` 按 `phase != Main` 排除 seed 请求 | `tests/preflight_and_seed_test.rs` **11/11 全绿**；反假守护变异必红；云电脑走查 `--phase m1`（W09–W12, W20, W23）全绿；合入 `main` |

---

### Wave 4：M2 收口 — 复现包闭环 + Cookie/CSRF 联动 → 发版 `v0.7.0`（3–4 天）

直接复用 Wave 1 修好的多值 Header 底座：

| 提交 | 内容 | 验收标准 |
| :--- | :--- | :--- |
| **C4-M2-1** | **M2 红灯测试**：编写 `tests/e2e_debug_deploy_release_loop_test.rs`（H 类状态机 + `Set-Cookie`/`XSRF-TOKEN` 刷新）与 `tests_e2e/` Python 异构 SHA-256 / 零明文 / PII 扫描 | 红灯覆盖 R8/R9/G15 全部契约 |
| **C4-M2-2** | **复现包 v2 + Cookie/CSRF 联动**：`--incident-out` 经 `suite_presenter` 注入脱敏 `repro.http` 与落盘 `logs/`（`IncidentExtras` 零循环依赖，全量入 `artifact_digests`）；`generator/trace.rs` 实现上游 `Set-Cookie` 剥离下游旧 Cookie + `XSRF-TOKEN` → `X-CSRF-Token` 联动 | 集成测试 + Python 异构验真全绿；`architecture_fitness_test` 零违规 |
| **C4-M2-3** | **文档同步与全量门禁**：同步 `README.md`、`CHANGELOG.md`、`progress_summary.md`、`checkpoint.md`、`examples/run_all.sh` | 全部收尾门禁 + 走查 **W01–W23 100% 全绿**；打 tag 发布 **`v0.7.0`** |

---

### Wave 5：P1 扩展、AI 解耦与 H4 远期评估（v0.7.0 后按信号解锁）

1. **P1 浏览器态与录制加速**：`--storage-state`、`rupost import har`、`rupost logs capture`、`--session`/`history prune`、`replay --pre-exec`、`--log-window-slack-secs`。
2. **H4（登记至 `future_backlog.md`）**：根据 `v0.6.1` 在真实项目中的冷启动试点反馈，评估是否将「部署后持续外部探针 + `config_hash` 契约闭环」升级为一等能力。
3. **AI 模块可插拔与脱离路径（若需编译期剥离 AI 或简化 `crates.io` 发布）**：
   - 现状实证：核心引擎对 AI **零依赖**，`rupost_ai` 在主仓的引用 100% 收敛在 `src/ai/`，外部仅 3 个薄调用点（`src/cli/dispatch.rs`、`src/cli/suite_presenter.rs`、`src/tui/integrations.rs`）。
   - 脱离步骤：① 若不想在 `crates.io` 维护双包，将 `crates/rupost-ai/src/` 迁回 `src/ai/`；② 为 `Cargo.toml` 增设 `[features] default = ["ai"]`、`ai = []`，对 `src/lib.rs` 及 3 个调用点加 `#[cfg(feature = "ai")]` 门控，即可通过 `--no-default-features` 编译出零 AI 依赖的纯确定性内核。
4. **明确不做（YAGNI）**：D5 空洞 lint（耦合 history 留存且在成对探针下 ROI 过低）、通用 `not(...)` 运算符、云厂商原生 SDK / MITM 代理。

---

## 四、发版指引速查（`v0.6.1` / `v0.7.0`）

### 1. 路径 A：GitHub Release 全通道（`v0.6.1` 推荐）
```bash
# 1. 更新 Cargo.toml 与 crates/rupost-ai/Cargo.toml 版本号 + CHANGELOG.md
# 2. 全量门禁（含外网 TLS 探针）
make gate-all
# 3. 推送主干并打 tag 触发 .github/workflows/release.yml
jj git push -b main
git tag v0.6.1 && git push origin v0.6.1
# 4. 发版后三通道实证（CI 完成后）
curl -fsSL https://raw.githubusercontent.com/zseyen/rupost/v0.6.1/install.sh | sh -s -- -v 0.6.1
docker run --rm ghcr.io/zseyen/rupost:v0.6.1 GET https://httpbingo.org/get
cargo binstall --git https://github.com/zseyen/rupost rupost
```

### 2. 路径 B：同步上架 `crates.io`（需先解除子 crate 依赖阻塞）
`crates.io` 校验 `[dependencies]` 中所有依赖（含 `optional`）必须带有已发布的 `version`：
- **选法一（双包发布）**：补全 `crates/rupost-ai/Cargo.toml` 的 `description`/`license`/`repository`/`readme`，根 `Cargo.toml` 为 `rupost-ai` 加上 `version = "0.6.1"`，按 `cargo publish -p rupost-ai` → 等待索引 → `cargo publish -p rupost` 顺序执行。
- **选法二（单包发布，推荐）**：按 Wave 5 方案将 `crates/rupost-ai` 并回 `src/ai/` 后，直接 `cargo publish` 单包上架。
