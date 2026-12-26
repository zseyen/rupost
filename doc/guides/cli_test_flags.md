# `rupost test` 旗标分层指南

> **常用优先**：默认 `rupost test --help` 靠前展示日常 CI / 活文档验收旗标；日志取证、seed 微调、插件严格门禁、快照脱敏覆盖等归入 **Advanced** 标题组。  
> **不改名、不删除**：进阶旗标仍可用；仅 clap `help_heading` + 本文档降低「帮助墙」认知税（P1-6）。

---

## 1. 常用旗标（默认 Options）

| 旗标 | 用途 |
| :--- | :--- |
| `-e/--env`、`--var`、`--env-file`、`--site-file` | 环境与变量覆盖 |
| `--report`、`--report-file` | 终端 / JSON / HTML / JUnit 报告 |
| `--fail-fast` | 首个失败文件后停止后续文件（按文件粒度，保留失败文件内完整诊断） |
| `--strict-vars` | 未解析 `{{var}}` 拒绝外发（CI 硬门禁） |
| `--incident-out` | 失败时产出复现包（强制脱敏） |
| `--contract-baseline`、`--contract-strict` | 契约漂移基线与门禁 |
| `--mode`、`--concurrency` | 串行 / 并行执行 |
| `-v/--verbose`、`--only`、`--with-deps` | 排障与单请求聚焦 |
| `--explain`、`--triage` | 失败原位解释 / 根因聚类（可选 AI） |

全局旗标（根命令，子命令前后均可）：`--debug`、`--debug-on-failure`、`--no-history`、`--default-scheme` 等——见 `rupost --help`。

---

## 2. Advanced 分组一览

在 `rupost test --help` 中按标题展开：

| Help 标题 | 旗标 | 何时需要 |
| :--- | :--- | :--- |
| **Advanced: log forensics** | `--log-source`、`--max-log-fetches`、`--allow-project-log-sources` | 失败条目远程捞日志摘要 |
| **Advanced: seed & preflight** | `--preflight`、`--seed-only`、`--skip-seed`、`--seed-filter`、`--dry-run` | 部署预检 / `@seed` 三阶段微调 |
| **Advanced: plugins** | `--allow-missing-plugins`、`--strict-plugins`、`--plugin-timeout`、`--plugin-env`、`--allow-project-plugins` | 插件降级与严格门禁 |
| **Advanced: snapshot & masking** | `--save-snapshot`、`--mask-secrets`、`--no-mask-secrets`、`--mask-secret-value`、`--max-snapshot-body-bytes`、`--timing` | 常规快照与脱敏覆盖（`--incident-out` 始终强制脱敏） |
| **Advanced: session & hooks** | `--no-cookies`、`--cookie-file`、`--on-failure`、`--allow-exec`、`--var-state`、`--var-state-include-cli` | Cookie 持久化、失败钩子、变量落盘 |

详细行为仍以各专题指南为准：[`post_deploy_gate.md`](post_deploy_gate.md)、[`testing_guide.md`](testing_guide.md)、[`debug_guide.md`](debug_guide.md)、[`variables_and_environments.md`](variables_and_environments.md)。

---

## 3. 金路径示例

```bash
# 活文档验收 + 契约基线
rupost t examples/showcase/httpbingo.md --contract-baseline .rupost/baseline.json

# 部署后门禁（assured）
rupost t examples/post_deploy_gate/probes_assured.http --env local --strict-vars --no-history

# 失败复现包
rupost t suite.http --incident-out ./incident --fail-fast
```
