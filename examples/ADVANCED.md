# 进阶 / 归档示例索引（非默认维护面）

> 金路径见 [`README.md`](README.md)：`showcase/` + `post_deploy_gate/` + `run_all.sh`。  
> 下列场景**仍保留且可跑**，但不进入默认自证；路径未搬迁（避免打断集成测试引用），仅标记认知层级（P1-7）。

可选一键：`bash examples/run_advanced.sh`（在 `run_all.sh` 之后或单独跑）。

## 教学与语法

| 路径 | 说明 |
| :--- | :--- |
| `assertions.md`、`multiple.http`、`nested-blocks.md` | Markdown / 多请求 / 嵌套块 |
| `variables.md`、`api-testing.md`、`api-docs.md`、`simple-api.md` | 变量与文档形态 |
| `auth-examples.md`、`auth-flow.http` | 鉴权流 |
| `cookie_demo.http` / `.md` | Cookie 会话 |
| `crud-operations.http`、`capture.http`、`capture_scenarios.http` | CRUD / 捕获 |
| `advanced.http`、`metadata.http`、`empty.md` | 零散样例 |
| `websocket.http` / `.md`、`websocket_interaction_test.http` | WebSocket |
| `sprint1_diagnostics_demo.*`、`postman_wss_echo.http` | 诊断 / 导入痕迹 |

## 批处理扩展

| 路径 | 说明 |
| :--- | :--- |
| `batch_complex/` | 多叉 DAG（`run_all` 仅保留 `batch/`） |

## 流式 / LLM

| 路径 | 说明 |
| :--- | :--- |
| `llm_and_sse/llm_demo.md`、`llm_demo.http`、`llm_cloud_test.http` | LLM 双形态与云侧；`run_all` 仅保留 `sse_demo.md` 闭环 |

## 领域场景（归档级）

| 路径 | 说明 |
| :--- | :--- |
| `design_scenarios/` | 幂等 / 限流 / 抽象 base_url |
| `iteration_scenarios/` | API 演进与迁移 |
| `lifecycle_showcase/` | 订单生命周期 |
| `scenario_order_fulfillment/`、`scenario_iam_tenant/` | OpenAPI 联动场景（仍有集成测引用） |
| `scenarios/scenario_c_ai_collaboration/` | AI 协作剧本 |

## AI / 调试工具链

| 路径 | 说明 |
| :--- | :--- |
| `ai_assert/`、`ai_triage/` | AI 断言与分诊（`verify_features.sh` 仍引用） |
| `debug_demo/`、`diagnose/` | 调试与诊断演示 |
| `incident_bundle/` | **金路径保留**（`run_all` 自证）；此处仅交叉引用 |

## 插件样板

| 路径 | 说明 |
| :--- | :--- |
| `plugins/` | **金路径保留**（有 python3 时 `run_all` 跑）；额外 `sample_plugin.http` 等属进阶阅读 |
