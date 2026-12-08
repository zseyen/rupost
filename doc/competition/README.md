# RuPost 竞品清单与简略功能说明

> **定位**：单一事实来源（SSOT），只保留**参战竞品清单、简略功能定位与 RuPost 差异化对照**；历史长篇深度剖析已归档至 git 历史，产品战略红线见 [`doc/adr/README.md`](../adr/README.md) **ADR-001** 与 [`doc/plans/2026-11-25-wedge-first-refocus.md`](../plans/2026-11-25-wedge-first-refocus.md)。

---

## 一、竞品清单与简略功能说明

| 赛道 | 竞品 | 简略功能说明 | 相对 RuPost 的定位差异 |
| :--- | :--- | :--- | :--- |
| **CLI 单请求基准** | **curl / HTTPie / xh** | 经典命令行 HTTP 客户端，单次请求语法简洁、生态普及、cookie jar 与 HTTP/2/3 支持成熟。 | 偏单次交互发包，无声明式回归断言套件、无 DAG 编排与复现包。 |
| **`.http` 事实标准** | **VS Code REST Client / JetBrains ijhttp** | `.http` 文本格式事实标准持有者；ijhttp 可脱离 IDE 在 CI 中运行，支持环境变量与 JS 响应脚本。 | 缺乏 Markdown 一等公民执行、跨文件 DAG、原生流式剧本断言与脱敏复现包。 |
| **文件驱动测试标杆** | **Hurl** | 基于 `.hurl` 纯文本的 CLI API 回归测试工具，断言表达力强（18+ 谓词），JUnit/TAP/HTML 报告成熟。 | 不支持 `.http`/`.md` 活文档、无跨文件 DAG、无 `preflight`/`@seed`/异构日志取证/同源 Mock。 |
| **Git-native GUI+CLI** | **Bruno** | 开源本地优先 API 客户端（`.bru` 格式），支持 GUI、CLI、GraphQL/gRPC 与 JS 脚本扩展。 | 依赖 Node 运行时；断言需写 JS，无声明式流式剧本与零侵入日志取证。 |
| **平台型 CLI** | **Newman (Postman) / Hoppscotch CLI** | 依托云端/桌面集合生态的 CI 执行器，报告与团队协作生态完善。 | 强绑定平台集合导出或云端体系、依赖 Node；无与用例同源的 `@mock-when` 与单二进制离线交付。 |
| **TUI 终端客户端** | **Posting / slumber / ATAC / ain** | Posting（Python/Textual，TUI 交互精致）、slumber（YAML 惰性依赖链）、ATAC（Rust TUI，跨格式导入）、ain（Unix 管道哲学）。 | Posting/ATAC 偏纯 TUI 调试、无 CI 回归与报告出口；slumber 无断言 DSL 与流式剧本。 |
| **流量录制与可观测测试** | **Keploy / Tracetest** | Keploy 基于 eBPF 自动录流量与生成 Mock；Tracetest 基于 OpenTelemetry 链路做微服务断言。 | 落地门槛重（需 eBPF 内核权限或全套 OTel 基础设施），产出的黑盒 YAML 不适合活文档评审。 |
| **部署预检与取证** | **Replicated Troubleshoot / Goss / Venom** | Troubleshoot 主打 K8s/私有化预检与静态诊断包；Goss 测宿主机静态项；Venom 支持多协议（HTTP/SQL/Redis）YAML 测试。 | Troubleshoot/Goss 偏基础设施，不懂业务 API 状态机（`@seed`）与开发机可重跑 `repro.http`。 |

---

## 二、核心能力简表（RuPost 聚焦面）

- **活文档与双载体**：原生执行 `.http` 与 `.md`（含契约漂移门禁 `--contract-baseline` / `--contract-strict`）。
- **编排与流式**：跨文件 Kahn DAG 依赖拓扑、并发 Cookie 隔离、SSE / WebSocket / LLM 流式帧规整断言。
- **全生命周期闭环**：部署预检（`preflight`）→ 分层初始化（`@seed`）→ 零 SDK 异构日志取证（`file`/`http`/`docker`/`k8s`/`cmd`/`plugin`）→ 脱敏可验真复现包（`--incident-out` / `replay`）。
- **三模一体与单二进制**：CLI + Ratatui TUI + 嵌入式 Web 工作台，单二进制交付（`install.sh` / `cargo-binstall` / multi-arch Docker）。
- **诚实短板（Scope Out）**：不做 GraphQL/gRPC 原生协议、不做 MITM 抓包代理、不做通用 `not(...)` 复杂逻辑或平台级 SaaS。
