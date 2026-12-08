# RuPost 新人接手认知成本审计与架构简化方案（2026-12-08）

> **视角**：假设明天有一位完全不了解项目、但工程能力极强的 Rust 工程师接手本仓库。  
> **审计基线**：`main` @ `1b6f1e92`（`v0.6.1`，单包结构）  
> **核心结论**：项目底层逻辑、单测覆盖与架构守护底座都很扎实，但**上手税（Onboarding Tax）偏高**——主要消耗在**命名撞车、参数大包与过度透传、历史代号黑话侵入源码、隐性门禁提示不友好，以及首屏/文档体量过重**五个方面。按当前形态，资深工程师需要约 **2–3 天** 才能在不踩雷的前提下安全修改代码；执行本文第一、二优先级方案后，可将安全改码时间压缩至 **半天以内**。

---

## 一、五大核心认知障碍（代码与文档实证）

### 1. 命名撞车与职责边界模糊（看目录名极易走错门）

`src/lib.rs` 顶层平铺了 **27 个 `pub mod`**，多组模块名称高度相似但承担完全不同的职责，缺乏清晰的分层边界：

| 混淆组合 | 当前实际职责 | 认知卡点 |
| :--- | :--- | :--- |
| `src/logger.rs` vs `src/logs/` | `logger.rs` 负责初始化本工具自身的 `tracing` 日志；`logs/` 负责抓取被测服务端的异构日志取证管道 | 排查日志能力时几乎必然进错目录 |
| `src/diagnostics/` vs `src/http/diagnose.rs` | `diagnostics/` 下仅有 `warning_sink.rs`（告警收集器）；真正的 DNS/TCP/TLS 网络诊断在 `http/diagnose.rs` | 名字叫 `diagnostics`，里面却没有诊断逻辑 |
| `src/report/` vs `src/reporter.rs` vs `src/cli/suite_presenter.rs` | `report/` 生成 JSON/HTML/JUnit/Contract；`reporter.rs` 负责终端打印；`suite_presenter.rs` 负责套件汇总展示、报告落盘与复现包编排 | 修改一个报告输出字段需在 3 个平行位置定位归属 |
| `src/exporter/` vs `src/generator/` | `exporter/` 导出 curl/httpie 命令；`generator/` 从历史记录生成 `.http` 回归脚本 | 两个动词语义几乎等价，只能翻源码区分 |
| `src/cli/runner.rs` vs `src/runner/{app,executor,engine/batch}.rs` | `cli/runner.rs` 是内联单请求模式（`CliRunner`）；`runner/app.rs` 是套件用例入口；`executor.rs` 是单请求执行器；`engine/batch.rs` 是批调度 | 四个“runner”嵌套，追踪“执行一次请求”需跳转 6+ 个文件 |
| 根 `templates/` vs `src/template/` vs `doc/templates/` | 三处平行模板目录（项目脚手架模板 / 运行时模板代码 / PRD 文档模板） | 全局搜索 `template` 时噪音大 |

### 2. 过度传参与“伪解耦”的参数大包

- **`TestSuiteOptions`（`src/runner/app.rs`）堆叠 40+ 个扁平 `pub` 字段**：
  - 同时混杂了执行调度参数（`mode`、`concurrency`、`fail_fast`）、变量/环境参数（`env`、`var`、`env_file`、`site_file`、`var_state`）、插件参数（`allow_missing_plugins`、`strict_plugins`、`plugin_timeout_secs`、`plugin_env`、`allow_project_plugins`）、Seed 参数（`seed_only`、`skip_seed`、`seed_filter`、`dry_run`）。
  - 更反直觉的是，它还背着 **`report`、`report_file`、`explain`、`triage`、`incident_out`、`contract_baseline`、`contract_strict`** 等纯表现层参数——注释里明确写着「表现层读写，runner 纯执行层不触碰」，但纯执行层的入参结构却被迫承载全套表现层配置。
- **过长的参数搬运链**：新增一个 CLI 选项需要机械穿越 `src/cli/commands/test.rs` → `src/cli/dispatch/test_cmd.rs` → `TestSuiteOptions` → `src/runner/suite_setup.rs` → `BatchRunRequest` 共 5 层。
- **为规避 650 行棘轮产生的碎片化**：`src/runner/` 下拆出了 `app.rs`、`suite_setup.rs`、`executor.rs`、`executor_factory.rs`、`executor_plugin.rs`、`engine/{batch,parallel,resolver,workflow,replayer}.rs`、`protocol/{http,sse,ws}_runner.rs`，部分文件仅做薄转发或胶水装配，打断了主执行链路的阅读连续性。

### 3. 历史代号与“部落黑话”深度侵入源码与报错

代码注释、测试函数名乃至面向用户的报错信息中，充斥着只有参与过历史迭代才能理解的内部编号：

- **源码注释高频黑话**：`src/main.rs` 与 `src/runner/app.rs` 遍布 `KI-4`、`M6-5`、`WP-4`、`WP-P2b`、`DX-Debug R7`、`R-1/R-2`、`M0-Pre C1-0b`、`B1/B4`、`M7-A`、`N-1/W18`、`P1-10` 等历史迭代代号。
- **用户报错暴露内部编号**：例如 `src/runner/app.rs` 的静态依赖校验直接向用户输出 `"F-09 静态依赖违规：..."`。
- **测试报错强依赖外部跳转**：`tests/architecture_fitness_test.rs` 报错要求开发者去翻阅 `登记簿 N1`、`G1/G4`、`wedge P0-T1`、`standards §16.3`。新人改一行代码触发红灯时，无法从报错本身直接获知修法，产生强烈的上下文焦虑。

### 4. 隐性门禁密度高，首次改码极易“莫名撞墙”

`tests/architecture_fitness_test.rs` 有效防止了架构劣化，但对新人的引导不够直接，且包含少量已过时残留：

- 新增跨模块 `use crate::xxx` → 撞 `ALLOWED_EDGES` / `GATED_EDGES`；
- 写出 `.to_str().ok()` → 撞逐文件锁定的 `TO_STR_OK_INVENTORY`；
- 返回 `Result<_, String>` 或 `RupostError::Other` → 撞 `RATCHET_OTHER_MAX (59)` / `RATCHET_STRING_RESULT_MAX (42)`；
- 单文件生产代码超过 650 行 → 撞 `LEGACY_LARGE_PROD_FILES`；
- 在非白名单文件使用 `reqwest::blocking` → 撞 `reqwest_blocking_confined_to_wrapped_log_source`；
- **过时扫描残留**：`collect_fidelity_scan_files()` 及其注释仍在扫描已合并删除的 `crates/` 子仓目录（`rupost-ai` 已收归 `src/ai/core`）。

### 5. 仓库首屏噪音与文档体量偏重

- **根目录 36 项噪音较多**：包含 `.agent/`、`.agents/`、`.zcode/`、`.workspace/`、`test_scratch/`、`.pytest_cache/`、`checkpoint.md`、`AGENTS.md`（12.6KB，且其中仍包含硬编码本机路径 `file:///Users/zsyzzx/project/rust/rupost/...`），新人打开根目录缺乏唯一清晰的“从这里开始”入口。
- **存量文档依然偏厚**：尽管已完成 ADR 收口（`doc/adr/README.md`），但 `doc/plans/progress_summary.md` 仍达 **170KB**、`CHANGELOG.md` 91KB、`future_backlog.md` 29KB，加上 `development_standards.md`（17 节）与 `architecture_review_2026-11.md`，新人难以在 30 分钟内分辨最小必读集。

---

## 二、分阶段简化方案（按投入产出比排序）

### Phase 1：立竿见影的“降噪与说人话”（0.5–1 天，零架构风险）

1. **新增 1 页纸 `CONTRIBUTING.md`（新人 10 分钟上手地图）**：
   - 仅保留 4 块内容：① 10 行核心执行主链路图（`main → cli/dispatch → runner/app → engine/batch → executor → http/ws/sse`）；② 3 条核心验证命令（`cargo test`、`tests/verify_features.sh`、`cargo test --test architecture_fitness_test`）；③ 撞到 `architecture_fitness_test` 5 类棘轮时的 1 分钟速查修法；④ 仅指向 `doc/adr/README.md` 与 `doc/architecture/directory_structure.md` 两个核心入口。
2. **源码注释与报错全面“去黑话化”**：
   - 确立硬纪律：**需求/缺陷代号（`KI-4`、`F-09`、`M0-Pre` 等）只写入 commit message 与 CHANGELOG，不再写入源码报错与新注释**；代码注释只说明“业务不变量”和“为什么这样设计”。
   - 去掉用户可见报错中的内部代号（如将 `"F-09 静态依赖违规：..."` 改为 `"@seed 静态依赖校验失败：..."`）。
   - 优化 `tests/architecture_fitness_test.rs` 报错文案，直接给出自包含的修复方法（不强迫新人查历史文档编号），并删除已失效的 `crates/` 目录扫描逻辑。
3. **清理根目录与历史巨型文档**：
   - 将 `AGENTS.md` 中的本机绝对路径 `file:///Users/zsyzzx/project/rust/rupost/...` 全部替换为仓库相对路径；
   - 在 `.gitignore` 收口本地临时/IDE 工具目录；
   - 对 170KB 的 `doc/plans/progress_summary.md` 做瘦身截断：历史里程碑归入 git 历史，仅保留最近 2 个版本的精简交付摘要。

### Phase 2：消除高混淆命名 + 拆解 `TestSuiteOptions`（1–2 天，绑定迭代顺路做）

1. **4 组精准重命名/合并（消除 80% 找文件摩擦）**：
   - `src/diagnostics/warning_sink.rs` → 合并为 `src/utils/warnings.rs`（或 `src/warnings.rs`），将 `diagnostics` 语义彻底归还网络诊断模块；
   - `src/reporter.rs` → 移入 `src/report/terminal.rs`，让终端输出、JSON/HTML/JUnit 与契约报告统一归口 `src/report/`；
   - `src/logger.rs` → 重命名为 `src/tracing_init.rs`（或并入 `src/platform/`），与 `src/logs/`（服务端日志取证）彻底区隔；
   - `src/cli/runner.rs` → 重命名为 `src/cli/inline_exec.rs`，消除与 `src/runner/` 的同名歧义。
2. **拆分 `TestSuiteOptions`（砍掉“纯执行层背表现层参数”的伪耦合）**：
   - 将仅由 `src/cli/suite_presenter.rs` 消费的 `report`、`report_file`、`explain`、`triage`、`incident_out`、`contract_baseline`、`contract_strict` 抽离为独立的 `SuitePresentationOptions`；
   - 其余执行期参数按领域聚合成 4 个内聚子结构：
     - `ExecutionOptions`（`paths`、`mode`、`concurrency`、`fail_fast`、`only`、`with_deps`、`dry_run`）
     - `VariableOptions`（`config_base`、`env`、`var`、`env_file`、`site_file`、`var_state`、`var_state_include_cli`、`strict_vars`、`default_scheme`）
     - `PluginOptions`（`allow_missing_plugins`、`strict_plugins`、`plugin_timeout_secs`、`plugin_env`、`allow_project_plugins`）
     - `SeedOptions`（`seed_only`、`skip_seed`、`seed_filter`）

### Phase 3：顶层模块门面与执行链路收敛（中长期，按需推进）

1. **收敛 `src/lib.rs` 暴露面**：
   - 区分“对外稳定核心领域 API”与“内部支撑/表现层适配器”，通过清晰的模块分组或精选 `pub use` 门面降低首屏 27 个平铺模块的视觉压迫感。
2. **收拢 `src/runner/` 胶水层**：
   - 将职责重叠的 `suite_setup.rs` 与 `executor_factory.rs` 合并为统一装配点，把 `app.rs` 重命名为 `suite.rs`，形成 `executor.rs`（单请求）→ `suite.rs`（套件编排）→ `engine/`（批/并发/重放调度）的直观三层直线。

---

## 三、建议执行检查表

- [x] **P1-1**：新增 1 页纸 `CONTRIBUTING.md`（主链路 + 验证命令 + 棘轮速查）*（已完成 `4989be54`）*
- [x] **P1-2**：修复 `AGENTS.md`（含 `.agents/AGENTS.md`）硬编码本机路径 `file:///Users/zsyzzx/...` 为相对路径 *（已完成 `4989be54`）*
- [x] **P1-3**：清理 `tests/architecture_fitness_test.rs` 失效 `crates/` 扫描，并重写报错提示为自包含修法 *（已在当前工作区 `@` `lrlrvwom` 实现，待提交）*
- [x] **P1-4**：去除用户可见报错中的内部编号（`src/runner/app.rs` 去 `F-09`），确立“新注释不写历史代号”纪律 *（已在当前工作区 `@` `lrlrvwom` 实现，待提交）*
- [x] **P1-5**：瘦身 `doc/plans/progress_summary.md`（170KB → 仅留近两版摘要）*（已完成 `4989be54`）*
- [ ] **P2-1**：完成 4 组高混淆模块重命名/归口（`diagnostics`、`reporter`、`logger`、`cli/runner`）*(已嵌入主清单 §4.2 C，随功能窗口顺路执行)*
- [ ] **P2-2**：拆分 `TestSuiteOptions` 为 `SuitePresentationOptions` + 4 个执行子结构 *(已嵌入主清单 §4.2 C，绑定 Wave 4 M2 签名变更窗口)*
- [ ] **P3-1**：收敛 `src/lib.rs` 顶层暴露面与 `src/runner/` 装配胶水层 *(已嵌入主清单 §4.2 C，绑定 Wave 5)*
