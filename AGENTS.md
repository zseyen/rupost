# AGENTS.md - Rupost 智能体协作指南

本项目的智能体协作遵循 **Clean Architecture** 原则，旨在构建一个极致简洁且高度可扩展的 API 文档驱动型测试工具。


Behavioral guidelines to reduce common LLM coding mistakes. Merge with project-specific instructions as needed.

**Tradeoff:** These guidelines bias toward caution over speed. For trivial tasks, use judgment.

## 1. Think Before Coding

**Don't assume. Don't hide confusion. Surface tradeoffs.**

Before implementing:
- State your assumptions explicitly. If uncertain, ask.
- If multiple interpretations exist, present them - don't pick silently.
- If a simpler approach exists, say so. Push back when warranted.
- If something is unclear, stop. Name what's confusing. Ask.

## 2. Simplicity First

**Minimum code that solves the problem. Nothing speculative.**

- No features beyond what was asked.
- No abstractions for single-use code.
- No "flexibility" or "configurability" that wasn't requested.
- No error handling for impossible scenarios.
- If you write 200 lines and it could be 50, rewrite it.

Ask yourself: "Would a senior engineer say this is overcomplicated?" If yes, simplify.

## 3. Surgical Changes

**Touch only what you must. Clean up only your own mess.**

When editing existing code:
- Don't "improve" adjacent code, comments, or formatting.
- Don't refactor things that aren't broken.
- Match existing style, even if you'd do it differently.
- If you notice unrelated dead code, mention it - don't delete it.

When your changes create orphans:
- Remove imports/variables/functions that YOUR changes made unused.
- Don't remove pre-existing dead code unless asked.

The test: Every changed line should trace directly to the user's request.

## 4. Goal-Driven Execution

**Define success criteria. Loop until verified.**

Transform tasks into verifiable goals:
- "Add validation" → "Write tests for invalid inputs, then make them pass"
- "Fix the bug" → "Write a test that reproduces it, then make it pass"
- "Refactor X" → "Ensure tests pass before and after"

For multi-step tasks, state a brief plan:
```
1. [Step] → verify: [check]
2. [Step] → verify: [check]
3. [Step] → verify: [check]
```

Strong success criteria let you loop independently. Weak criteria ("make it work") require constant clarification.

---

**These guidelines are working if:** fewer unnecessary changes in diffs, fewer rewrites due to overcomplication, and clarifying questions come before implementation rather than after mistakes.

## 项目愿景

`rupost` 是一个基于文档的 API 测试工具。我们追求在细节中发现美感，通过最简约的设计实现最强大的功能。

## 实现时读哪些 Skill（Skills SSOT）

不设五角色剧场。按改动面加载 skill；权威目录为 `.agent/skills/`（`.agents/skills/` 仅符号链接兼容）：

| 你在改什么 | 先读 |
| :--- | :--- |
| 架构 / 范围 / ADR | [`brainstorming`](.agent/skills/brainstorming/SKILL.md)、[`rupost-architecture`](.agent/skills/rupost-architecture/SKILL.md) |
| 核心引擎（runner / parser / http / …） | [`rupost-architecture`](.agent/skills/rupost-architecture/SKILL.md)（Tokio 通用模式外置，不入库） |
| 可选适配器 UI（`cli` 呈现 / `tui` / `web`） | [`adapter-ui`](.agent/skills/adapter-ui/SKILL.md) |
| AI 创作辅助层 | [`ai-integration-guidelines`](.agent/skills/ai-integration-guidelines/SKILL.md) |
| 多 skill 编排 | [`superpower`](.agent/skills/superpower/SKILL.md) |
| jj 提交 / rebase / bookmark | [`jj-workflow`](.agent/skills/jj-workflow/SKILL.md) |

已移除：通用教材 `rust-async-patterns`；原 `frontend-design` / `cli-aesthetic-ux` / `tui-design-guidelines` 指针合并为 `adapter-ui`。

## 协作流程与规则

在 `rupost` 的开发生命周期中，无论是智能体（AI）还是人类开发者，都必须严格遵守 [开发规范（实战教训提炼版）](doc/dev/development_standards.md)（提交纪律/迁移纪律/测试守护/编码/安全姿态——每条锚定真实事故）与 [贡献指南](CONTRIBUTING.md)：

1. **需求与排期 (GitHub Issues)**：所有待办、缺陷、路线图与技术债统一在 GitHub Issues 跟踪，**禁止在仓库内新建 `doc/plans/`、`checkpoint.md` 等过程进度/台账文档**。
2. **关键代码与单元测试**：在动工前先设计核心 Trait 与数据模型，单元测试在 `mod tests` 编写，并通过 Mock 隔离外部网络与文件 IO。
3. **具体实现与 E2E 校验**：极致简洁实现，利用 `jj` 进行原子化提交，并在 `tests/` 下编写集成校验。
4. **文档同步最小化**：仅当发生用户可见变更时同步更新 [CHANGELOG.md](CHANGELOG.md)（`[Unreleased]`）及受影响的 [README.md](README.md) / `doc/guides/`；做出不可逆架构决策时追加 [doc/adr/README.md](doc/adr/README.md)；PR 描述关联 `Closes #N` 自动闭环 Issue。
5. **代码结构导航**：核心执行链路与架构守护速查见 [CONTRIBUTING.md](CONTRIBUTING.md) 与 [doc/adr/README.md](doc/adr/README.md)。

---

## 5. CLI 开发与命令行传参位置契约 (CLAP Parser Rule)

在使用 `clap` 解析命令行参数时，必须严格区分两种运行模式的位置契约（已由表驱动单测 `test_global_args_position_contract_table` 严格锁定）：
- **子命令模式 (Subcommands, 如 `test`, `mock`, `history`, `export`)**：
  clap v4 的 `global = true` 参数具备向下继承能力。无论是置于主程序之后（`rupost --debug test suite.http`）还是置于子命令之后（`rupost test suite.http --debug`），全局标志与值选项（如 `--env staging`）均可被正确解析与透传。
- **内联请求模式 (Inline Mode, 如直接运行 `rupost GET http://...`)**：
  由于根命令的 `args` 配置了 `trailing_var_arg = true` 以捕获任意 HTTP 请求参数与 Header，一旦将全局参数放置在 URL 之后（例如：`rupost GET http://example.com --debug`），该参数会被贪婪吸入 `cli.args` 数组中，导致 `cli.debug` 保持为 `false`。**因此，在内联请求模式下，所有全局参数必须紧跟在主程序名之后**（例如：`rupost --debug GET http://example.com`）。

---

## 6. CLI 入口层解耦规范 (Clean Architecture)

- **职责界限**：`main.rs` 和 `cli.rs` 属于外层接口适配器 (Interface Adapters)。其唯一职责是：解析命令行选项 (CLAP)、初始化全局基础设施 (如 Ring Cryptography Provider、Logger)、以及将命令分派给具体的领域用例 (Usecases)。
- **禁止内嵌业务**：禁止在命令行解析匹配的分支（如 `Commands::Mock`、`Commands::Test` 等）中直接包含路由读取、网络监听、依赖解析及大段转换逻辑。
- **高阶控制器下沉**：所有核心的批处理测试流、Mock 服务拉起过程必须封装在库内（例如 `rupost::runner::run_test_suite`、`rupost::mock::run_server_from_file`），主入口应当做到“即调即走”，主入口行数必须控制在 150 行以内。

## 7. 重构与测试回归保障规范 (Multi-Tiered Testing Strategy)

在对 CLI 层、Runner 核心层等关键路径进行重构或新特性注入时，必须在代码提交前执行以下三层自动化校验，不可忽略任何一层：

1. **单元测试 (Unit Tests)**：
   - 必须针对提炼出的高层服务函数编写对应的边缘用例（例如传入空路径数组、不存在的配置文件等场景），验证并阻断可能的 Panic。
2. **集成冒烟测试 (Smoke Tests)**：
   - 重构后必须在本地顺利执行 `tests/verify_features.sh` 脚本，验证包含 `init` 模板保护、`mock` 变体、`diagnose` 诊断等在内的全特性集成链路完好无损。
3. **示例与全量回归 (Regression Tests)**：
   - 执行 `cargo test` 以验证现有的集成测试和单元测试套件全部 PASS。
   - 执行 `examples/run_all.sh`，确保 examples 中内置的所有复杂场景（包括变量级联覆盖、WebSocket 握手、SSE 流式落盘等）100% 成功通过，不引入任何功能倒退。

---

## 8. 可选适配器 UI（Adapter-layer）

*   CLI 呈现 / TUI / Web 均为可选适配器，约束见 [adapter-ui](.agent/skills/adapter-ui/SKILL.md)（无 Emoji、M-V-VM、离屏 `TestBackend`、键冲突路由等）。新功能默认只进 CLI 核心链。

---

## 9. 离散逻辑治理、DRY 与 TDD 重构法则 (SSOT & TDD Refactoring)

- **DRY 与单一事实来源 (Knowledge SSOT)**：
  DRY 的第一性原理是**系统知识定义的唯一性**。任何关于 HTTP 方法集、文档后缀、协议头嗅探、URL Scheme 规范或跨平台路径转义的知识，在全库必须有且仅有一个权威定义点。
  - 严禁在两个及以上模块中书写平行的字面量数组或相同的私有 I/O 辅助函数；
  - 严禁在外部解构核心实体的内部结构做重复遍历（Rich Domain Model 优先）；
  - 业务层所有暴露到外部的相对路径必须统一经过 `normalize_posix_path`。
- **TDD 驱动重构三步法 (Red-Green-Refactor)**：
  1. **Red**：在重构或提取任何离散逻辑前，先写表驱动单元测试锁定输入/输出契约（包含正常、异常、极值、Unicode 与跨平台路径）；
  2. **Green**：在权威模块中极简实现，让新测试 100% 变绿；
  3. **Refactor**：批量替换全库离散调用点，并彻底清理孤儿代码（删除被废弃的私有辅助函数与多余 import）。
- **反假守护检验**：任何新增的守护测试必须经受“反转或删除生产逻辑后必须确定性变红”的验证，禁止假守护。



