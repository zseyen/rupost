# RuPost 进度汇总 (Progress Summary)

本文件作为 RuPost 项目唯一的开发进度事实来源（SSOT），仅保留**最近两个版本的精简交付摘要**；更早期的历史里程碑细节已归档于 `git` 历史，核心架构结论已沉淀至 [`doc/adr/README.md`](../adr/README.md) 与 [`doc/architecture/executed_plans_digest.md`](../architecture/executed_plans_digest.md)。

---

## 进度概览（近两版摘要）

| 版本 / 阶段 | 核心交付摘要 | 状态 | 主要落点 |
| :--- | :--- | :---: | :--- |
| **`v0.6.1`（2026-12-07 ~ 08）** | **Wave 1–2 + M1 合入 + 规则/文档收口**：① **M1（PR #24）**：`rupost preflight` 子命令与 `@seed` 三阶段执行机（`Seed`/`Main`/`Teardown` 串行屏障、`--seed-only`/`--skip-seed`/`--seed-filter`/`--dry-run`）；② **Wave 1（G26）**：多值 Header 按 RFC 7230 逗号合并提取 SSOT（`src/http/headers.rs`），对齐 `assertion`/`capture`/TUI；③ **Wave 2（C2-CS-1…4）**：否定包含断言 `!contains` / `not contains`（缺失空满足 + DSL 治理上限 §17）、空满足可观测化 + AI Triage `PathNotFound-on-Compare`、`install.sh` ARM64/版本前缀 + `binstall` + multi-arch Docker、冷启动 `smoke` 模板与部署后门禁套装；④ **单包合并与测试提速**：`crates/rupost-ai` 并入 `src/ai/core`，65 个集成测试收敛为 5 个域套件（84→24 链接靶标）；⑤ **全库审计与文档收口**：`N4` 全出口脱敏闭环、TUI 裸切片 Panic 清零、650 行生产行数棘轮 `production_file_lines_ratchet`、建立 `doc/adr/README.md`（ADR-001~014）与 `CONTRIBUTING.md`、`release-plz` + `workflow_call` 零 Secret 自动发版。 | 已完成 | `src/preflight/`, `src/http/headers.rs`, `src/assertion/`, `src/ai/core/`, `templates/smoke/`, `CONTRIBUTING.md`, `doc/adr/README.md`, `.github/workflows/release-plz.yml`, `CHANGELOG.md` `[0.6.1]` |
| **`v0.6.0`（2026-12-04 ~ 06）** | **M0-Pre + F1 + M0 日志取证 + AF 审计批**：① **M0-Pre**：`@sensitive`/`@no-redact` 与 `[export.redaction]` 策略贯通三报告出口、URL/非 UTF-8 Header 脱敏、`--var-state` 默认排除 CLI `--var`、非 TTY `--on-failure` 门控、`[history] mode=redacted`；② **F1**：`matches` 正则断言（解析期校验 exit 2）与 `not exists`/`!exists`；③ **M0**：`src/logs/` 零 SDK 异构日志取证管道（`file`/`http`/`docker`/`compose`/`k8s`/`cmd`/`plugin`）、`rupost logs query`、incident 复现包（`manifest.json` SHA-256 + `snapshot.json`）与 `redacted_var_hints` 回填防外发拦截；④ **AF-2…AF-6 审计修复**：`cmd://` 64KiB 管道并发读写防死锁、裸厂商 token/JWT `mask_inline_secrets`、`@assert` 全运算符解析期严检 exit 2。 | 已完成 | `src/logs/`, `src/security/redact/`, `src/assertion/`, `src/history/incident.rs`, `CHANGELOG.md` `[0.6.0]` |
