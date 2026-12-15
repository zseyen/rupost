# RuPost 示例：金路径与进阶场景

本目录示例按**维护面**分层。默认只维护与自证金路径；其余场景标为进阶，不进入默认 `run_all.sh`。

## 金路径（默认维护面）

| 路径 | 角色 |
| :--- | :--- |
| [`showcase/`](showcase/) | W1 活文档验收 dogfood——真实公共 API；`run_showcase.sh` 由 nightly `showcase-dogfood` 调用 |
| [`post_deploy_gate/`](post_deploy_gate/) | W2 部署后门禁冷启动套装（assured / advisory 探针） |
| [`run_all.sh`](run_all.sh) | 夜间/发布自证最小集：TLS 探针 + 变量/DAG/SSE + 插件 + incident + post_deploy_gate |
| [`rupost.toml`](rupost.toml) | 金路径与进阶共用的多环境配置样板 |

```bash
# Dogfood（需外网）
./examples/showcase/run_showcase.sh

# 发布/nightly 最小自证（含唯一真实 TLS 探针）
bash examples/run_all.sh
```

详见 [`doc/guides/testing_guide.md`](../doc/guides/testing_guide.md) 与 [`doc/guides/post_deploy_gate.md`](../doc/guides/post_deploy_gate.md)。

## `run_all.sh` 覆盖什么

脚本刻意收窄为自证所需最小集（P1-7），避免「示例矩阵 = 默认维护面」：

1. **TLS / 冒烟**：`basic.http`、`assertions.http`（真实 HTTPS）
2. **变量与环境**：`basic-api.http --env mock`
3. **DAG 批跑**：`batch/`
4. **SSE 闭环**：本地 mock + `llm_and_sse/sse_demo.md`
5. **插件**：`plugins/`（无 python3 则跳过）
6. **复现包**：`incident_bundle/`
7. **部署后门禁**：`post_deploy_gate/`

完整进阶矩阵（cookie / CRUD / 复杂 DAG / LLM 双形态等）见 [`ADVANCED.md`](ADVANCED.md) 与 `run_advanced.sh`。

## 进阶 / 归档（非默认维护面）

教学与长尾场景仍保留在仓库内，但**不作为默认 CI/文档入口**。索引与可选一键脚本：

- [`ADVANCED.md`](ADVANCED.md) — 场景清单与命令
- [`run_advanced.sh`](run_advanced.sh) — 可选全量进阶回归（不替代 `run_all.sh`）

含：`cookie_demo`、`auth-flow`、`crud-operations`、`batch_complex`、`llm_and_sse` 双形态、`design_scenarios`、`iteration_scenarios`、`lifecycle_showcase`、`scenario_*`、`ai_*`、`debug_demo`、`diagnose` 等。

## 快速上手（免配置）

```bash
rupost test examples/basic.http
rupost test examples/assertions.http
rupost test examples/showcase/httpbingo.md   # 需外网
```

带变量时复制配置并指定环境：

```bash
cp examples/rupost.toml .
rupost test examples/basic-api.http --env mock
```

## 旗标分层

日常 CI 常用旗标见 `rupost test --help` 默认区；日志取证 / seed / 插件严格 / 脱敏覆盖见 Advanced 标题与 [`doc/guides/cli_test_flags.md`](../doc/guides/cli_test_flags.md)。
