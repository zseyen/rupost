# RuPost

[English](README.md) | 简体中文

[![CI](https://github.com/zseyen/rupost/actions/workflows/ci.yml/badge.svg)](https://github.com/zseyen/rupost/actions/workflows/ci.yml)
[![nightly 自证](https://github.com/zseyen/rupost/actions/workflows/nightly.yml/badge.svg)](https://github.com/zseyen/rupost/actions/workflows/nightly.yml)
[![GitHub Release](https://img.shields.io/github/v/release/zseyen/rupost.svg)](https://github.com/zseyen/rupost/releases)
[![MIT License](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

> **面向代码库的、本地优先的 API 活文档验证与失败复现工具**——交付物是**文档**与**失败工件**，不是客户端。

RuPost 基于"文档即测试，测试即文档"：`.http`/`.md` 活文档同时是给人读的 API 说明与可执行的回归；失败不只是一行红字，而是脱敏、可重放、可归因的**复现包**。单二进制、本地优先、核心链零 AI 依赖（AI 仅是受脱敏与确定性基线约束的创作辅助）。

![RuPost 终端演示](https://raw.githubusercontent.com/zseyen/rupost/main/doc/assets/rupost-demo.gif)

**两件核心能力**（自证实况见 [examples/showcase/](examples/showcase/)——RuPost 用自己的活文档测真实 API，失败即复现包，夜间 CI 持续跑）：

1. **活文档验收**：`.md` 文档在 PR 里同时被审"文案与断言"；`--contract-baseline` 契约漂移门禁拦截"改了实现没改文档"。
2. **失败可移交**：`--incident-out` 一键产出复现包（manifest + 脱敏快照 + 失败报告 + 可执行脱敏 `repro.http` + `logs/`，digest 验真），`rupost replay` 做基线 Diff，`rupost t <dir>/repro.http` 一键验修。

> 初次使用？推荐先阅读 **[5 分钟新手快速上手指南](doc/guides/quickstart.md)** · **[部署后门禁冷启动指南](doc/guides/post_deploy_gate.md)**。

### 30 秒首屏冷启动（`init smoke` + `!contains` 门禁）

```bash
# 1. 一键生成最小冒烟门禁模板（smoke_template.http + rupost.toml，绝不覆盖已有文件）
rupost init smoke

# 2. 用 == / !contains / !exists 跑通部署后门禁（--strict-vars 拒绝未解析变量外发）
rupost t smoke_template.http --var base_url=https://api.example.com --strict-vars --no-history
```

生成骨架即内置四条正交基线：`status == 200`（契约）、`body.status == "ok"`、`body.error !contains "fatal"`（缺失空满足 `absent -> pass`）、`headers.x-debug-token !exists`（调试头禁令）。需要**三探针成对矩阵 + 连续 2 次失败迟滞 + CI 工作流模板**，见 [examples/post_deploy_gate/](examples/post_deploy_gate/) 与 [部署后门禁指南](doc/guides/post_deploy_gate.md)。

主路径口令：`rupost init smoke` → `rupost t …` → 失败时 `--incident-out` → `rupost replay` / `rupost t <dir>/repro.http`。TUI / Web / AI / Plugin 均为**可选工作台或扩展**，见文末「可选工作台」。

---

## 二、5 分钟快速开始

### 1. 安装

官方 Release、`install.sh` 与 Docker 镜像提供的都是 `full` 完整二进制（含 TUI / Web / AI）。

**方式 A：Linux / macOS 二进制安装（推荐）**——`install.sh` 会按平台下载 [Releases](https://github.com/zseyen/rupost/releases) 产物，并用随附 `.sha256` 强校验，失败即拒装。脚本覆盖 `Linux/x86_64`、`Linux/aarch64`、`Darwin/arm64`、`Darwin/x86_64`：

```bash
# 先下载后执行：curl 失败时整个命令以非 0 退出（`sh <(curl …)` 会吞掉下载失败）
curl -fsSL https://raw.githubusercontent.com/zseyen/rupost/main/install.sh -o /tmp/rupost-install.sh && sh /tmp/rupost-install.sh
# 指定版本：sh /tmp/rupost-install.sh -v 0.6.4
# 离线 / 自证：下载产物后 RUPOST_INSTALL_LOCAL=/path/to/dist sh install.sh -v <ver>
```

**方式 B：Windows 二进制安装**——`install.sh` 不覆盖 Windows。从 Releases 下载 `rupost-x86_64-pc-windows-msvc.zip` 与同名 `.sha256`，校验通过后再解压。Windows 产物目前为 experimental，已知限制见 [SECURITY.md](SECURITY.md)。

```powershell
# 将 0.6.4 换成目标版本
$ver = "0.6.4"
$base = "https://github.com/zseyen/rupost/releases/download/v$ver"
Invoke-WebRequest "$base/rupost-x86_64-pc-windows-msvc.zip" -OutFile rupost.zip
Invoke-WebRequest "$base/rupost-x86_64-pc-windows-msvc.zip.sha256" -OutFile rupost.zip.sha256
$expected = ((Get-Content rupost.zip.sha256) -split "\s+")[0].ToLower()
$actual = (Get-FileHash rupost.zip -Algorithm SHA256).Hash.ToLower()
if ($expected -ne $actual) { throw "checksum mismatch" }
Expand-Archive rupost.zip -DestinationPath . -Force
.\rupost.exe --version
```

**方式 C：Docker 镜像**——公开镜像 `ghcr.io/zseyen/rupost`，标签为版本号（如 `0.6.4`）与 `latest`。镜像基于 Alpine，入口就是 `rupost`，工作目录是 `/workspace`。Mac / Windows 通过 Docker Desktop 运行这份 Linux 镜像。

```bash
docker pull ghcr.io/zseyen/rupost:0.6.4

# 查看版本，或直接发请求（不需要挂载本地文件）
docker run --rm ghcr.io/zseyen/rupost:0.6.4 --version
docker run --rm ghcr.io/zseyen/rupost:0.6.4 GET https://httpbin.org/get

# 跑本地 .http / .md：把当前目录挂到 /workspace
docker run --rm -v "$PWD:/workspace" -w /workspace \
  ghcr.io/zseyen/rupost:0.6.4 t demo.http --no-history
```

容器访问宿主机服务时：Docker Desktop 一般可用 `host.docker.internal`；Linux 可用 `--network host` 后请求 `http://127.0.0.1:<port>`，或加 `--add-host=host.docker.internal:host-gateway`。不挂载目录时，容器看不到宿主机上的用例文件。

**方式 D：源码安装**——确保本机已安装 Rust 工具链（`rustc` / `cargo`），在仓库根目录执行：

```bash
# 默认源码构建只启用 cli-core（不含 TUI / Web / AI）。
# 需要与官方产物对齐时：
cargo install --path . --features full

# 或仅编译完整 release 二进制（target/release/rupost）
cargo build --release --features full
```

### 2. 免建文件，直接发一个请求

```bash
# 支持 curl / httpie 风格的快捷请求
rupost GET https://httpbin.org/get
rupost POST https://httpbin.org/post name=alice role=admin

# 内联模式下，全局选项（如 --debug）需紧跟在 rupost 之后
rupost --debug GET https://httpbin.org/get
```

### 3. 创建或导入你的第一个测试文件

```bash
# 方式 A：生成初始化模板（config 为 rupost.toml，smoke 为 .http + rupost.toml 门禁套装，均不覆盖已有文件）
rupost init
rupost init smoke

# 方式 B：直接把现有 curl 命令转换为可执行 .http 文件
rupost import curl 'curl -X POST https://api.example.com/login -d "{\"user\":\"alice\"}"' -o login.http
```

**已有 `.http` 文件零迁移**：核心语法（`###` 请求分隔、请求行 / Header / Body、`{{var}}` 变量、`# @name` 命名）与 VS Code REST Client / JetBrains HTTP Client 同源——存量文件直接 `rupost t` 即可运行。RuPost 专属能力（`@assert` / `@capture` / `@websocket` 等）以独立行承载，不影响两类工具打开同一文件；REST Client 的响应引用（`{{response...}}`）不在兼容范围，等价能力见 `@capture` + `--var-state`。

你也可以手写一个 `.http` 或 `.md` 文件（`demo.http`）：

```http
### 获取用户信息
# @name = GetUser
# @timeout = 3s
GET {{base_url}}/users/1
Authorization: Bearer {{token}}
X-Request-Id: {{$uuid}}

@assert status == 200
@assert body.name == "Alice"
@capture user_id from body.id
```

Markdown（`.md`）同样可以直接作为测试文件运行，只需把请求写在 ```` ```http ```` 代码块中：

````markdown
# 用户接口文档

```http
GET {{base_url}}/users/1
@assert status == 200
```
````

### 4. 运行测试并查看结果

```bash
# 运行单个文件（t 为 test 的别名）
rupost t demo.http

# 指定环境，并把提取到的 @capture 变量持久化供下次请求复用
rupost t demo.http -e dev --var-state

# 递归扫描并并行执行整个目录
rupost t examples/batch/ --mode parallel --concurrency 4
```

### 5. 失败时产出复现包并重放

```bash
# 仅失败时产出脱敏复现包（manifest + snapshot + report + repro.http + logs/）
rupost t suite/ --incident-out ./incident-01

# 快照基线 Diff；验修直接跑复现包内 repro.http
rupost replay incident-01/snapshot.json --target http://staging.example.com
rupost t incident-01/repro.http --strict-vars
```

---

## 三、为什么是 RuPost（定位对比）

差异化不在「又一个 HTTP 客户端」，而在**回归引擎**：文档即测试、失败即工件。与主流工具的定位对照（标注以 2026-12 各家公开文档为基线，欢迎 Issue 勘误；功能级 20 域 × 11 工具完整矩阵见 [doc/competition/](doc/competition/)）：

| 能力域 | curl / HTTPie | REST Client / JetBrains | Hurl | Bruno | TUI 客户端（Posting 等） | RuPost |
| :--- | :-: | :-: | :-: | :-: | :-: | :-: |
| `.http` 格式 | ❌ | ✅ 原生 | ❌（`.hurl`） | ❌（`.bru`） | ⚠️ 部分导入 | ✅ 原生 |
| Markdown 即测试 | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ **独有** |
| 声明式断言（免 JS） | ❌ | ⚠️ 需写 JS | ✅ 谓词最全 | ⚠️ 需写 JS | ❌ | ✅ `@assert` |
| 跨文件依赖 DAG 编排 | ❌ | ❌ | ❌ 线性 | ❌ 顺序 | ❌ | ✅ **独有** |
| SSE / WebSocket / LLM 流式断言 | ⚠️ 裸流 | ❌ | ❌ | ⚠️ 仅连接 | ❌ | ✅ 剧本级 |
| Mock 与用例同源（`@mock-when`） | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ **独有** |
| 失败复现包（脱敏重放 + 归因） | ❌ | ❌ | ❌ | ❌ | ❌ | ✅ **独有** |
| CI 门禁（三值退出码 + JUnit/JSON 报告） | ⚠️ 仅退出码 | ✅ | ✅ | ✅ | ❌ TUI-only | ✅ |
| 脚本扩展逃生舱（JS / Python） | — | ✅ | ❌ | ✅ | ✅（Posting 插件） | ❌ |

**诚实承认的三笔账**：① 脚本扩展逃生舱——复杂场景暂无编程扩展点，声明式 DSL 覆盖不到的长尾欢迎提 Issue 反推；② 协议广度——GraphQL / gRPC / HTTP/3 显式不做（「通用客户端」不是目标，验证引擎才是）；③ TUI 打磨精细度——Posting 公认第一，RuPost 以「可回归」（TUI-only 对手没有 CI 模式）与快照还原重发的闭环对打。

---

## 四、核心能力（wedge 两件）

### 1. W1 · 活文档验收

`.md`/`.http` 活文档同时是给人读的 API 说明与可执行的回归，在 PR 里同时被审"文案与断言"。`--contract-baseline` 让"改了实现没改文档"无处遁形：

```bash
# 首次运行生成断言基线（只记录断言原文与通过状态，不记录响应字段结构；提交进仓库，随 PR 评审）
rupost t api.http --contract-baseline baseline.json

# CI 门禁：--contract-strict 使缺失/转失败判失败（exit 1），红时基线保留不吸收漂移
rupost t api.http --contract-baseline baseline.json --contract-strict

# 非 strict 复跑仅在 stderr 显式报告漂移四态（缺失/转失败/修复/新增）并写回基线
rupost t api.http --contract-baseline baseline.json
```

自证实况见 [examples/showcase/](examples/showcase/)：RuPost 用自己的活文档测真实公共 API，`run_showcase.sh` 一键复现——含**故意漂移的失败演示文档**（失败即产出复现包），夜间 CI 持续自证。

### 2. W2 · 失败可移交

失败不只是一行红字，而是脱敏、可重放、可归因的**复现包**：

```bash
# 仅失败时产出复现包：manifest.json + report.json + snapshot.json + 脱敏可执行 repro.http + logs/（digest 验真，绝不覆盖已有目录）
rupost t suite/ --incident-out ./incident-01 --explain

# 快照基线 Diff：对比 snapshot baseline 与目标环境的响应差异
rupost replay incident-01/snapshot.json --target http://staging.example.com

# 验证修复：直接运行复现包内的脱敏可执行用例（自动处理 Cookie Jar 与 XSRF-TOKEN → X-CSRF-Token 联动）
rupost t incident-01/repro.http --strict-vars
```

配合 `--report json` 机器可读报告与稳定三值退出码（0 全绿 / 1 断言失败 / 2 工具或工件错误），失败可在人与本地与 CI 之间无损移交。进程被 `SIGINT`/`SIGTERM` 中断时交由 OS 原生信号语义终止（Shell 惯例分别对应 `130`/`143`），且原子落盘确保不写入半截复现包或快照。可选的 `rupost ai triage` 仅在配置 Key 时增强归因，无 Key 时降级为确定性分组。

GitHub Actions 可直接引用本仓库的 Composite Action（校验 Release SHA-256、写 Step Summary、失败时上传 `--incident-out`）：

```yaml
- uses: zseyen/rupost@main
  with:
    paths: api/
    strict-vars: "true"
    incident-out: incident
```

---

## 五、支撑能力速查

以下能力处于维持区（只修正确性缺陷，不再扩面），完整语义见[用户手册](doc/guides/user_guide.md)与各专题指南：

- **文档测试与执行控制**：`--only` / `路径#片段` 单请求精选，`--with-deps` 自动按 `@depends-on` 拓扑序先跑前置；`--var-state` 变量跨运行延续、`--cookie-file` Cookie 持久化、`--strict-vars` / `--strict-plugins` / `--no-history` 严格校验与无痕执行；内置断言运算符（`==` / `contains` / `!contains` / `exists` / `!exists` / `matches`，其中 `contains`/`!contains` 同时支持字符串子串与 JSON 数组精确元素成员匹配，如 `@assert body.roles contains "admin"`）与 `{{$uuid}}` 等动态宏。
- **批量与并发**：`rupost t dir/ --mode parallel --concurrency 4`——DAG 拓扑调度、并行状态克隆与 Fail-Fast。
- **网络诊断与快照**：`rupost diagnose <url>` 分阶段拆解 DNS / TCP / TLS / HTTP 耗时与证书健康度；`--save-snapshot` 录制快照。
- **本地 Mock**：`rupost mock config.json --port 9000`——Trie 路径参数捕获与多变体条件响应。
- **多协议流式**：`@websocket` 长连接 `SEND`/`EXPECT` 剧本与自动重连；SSE 流式响应断言与大模型增量输出落盘（`@stream_to`）。
- **导入导出与历史**：与 `curl` / `httpie` / `wget` 双向互通（`import curl ... --templatize-host` 导入并模板化域名；`export curl demo.http --redact` 脱敏导出）；`history list/export` 与 `generate` 从历史提炼回归文件。

### 可选工作台与扩展（非主楔子）

源码默认构建不含下列命令。需要时使用 `cargo install --path . --features full`，或安装 GitHub Release / `install.sh` / Docker 镜像中的完整二进制。

| 能力 | 命令 | 说明 |
| :--- | :--- | :--- |
| TUI（可选） | `rupost tui [file]` | 终端内编辑 / 时延瀑布 / 一键 Mock；CLI 帮助标注 optional |
| Web（可选） | `rupost web` | 浏览器活文档工作台；web API 为内部接口，DTO 无跨版本兼容承诺 |
| AI（可选） | `rupost ai …` | 创作期辅助（assert / resolve / bootstrap / triage）；执行期零 AI 依赖，无 Key 确定性降级 |
| Plugin（可选） | `rupost plugin …` | 官方样板见 [社区插件索引](doc/community-plugins.md)；SPI 广度已冻结（ADR-004） |

---

## 六、工作区配置与凭据安全

RuPost 通过项目根目录 `rupost.toml` 管理环境、路径沙箱、插件默认门禁与 AI Profile，并通过 `$HOME/.rupost/credentials.toml`（强制 `0600` 权限与防符号链接保护）安全存放个人密钥：

```toml
# rupost.toml（可安全提交至 Git，禁止写入明文 api_key）
default_env = "dev"

[environments.dev]
base_url = "http://127.0.0.1:8080"

[paths]
history_file = ".rupost/history.jsonl"
logs_dir = ".rupost/logs"
snapshots_dir = "snapshots"

[plugins]
allow_missing_plugins = false
strict_plugins = false
strict_vars = false

[ai]
default_profile = "default"

[ai.profiles.default]
base_url = "https://api.openai.com/v1"
model = "gpt-4o-mini"
api_key_env = "OPENAI_API_KEY"
```

---

## 七、文档导航

| 主题 | 文档 |
| :--- | :--- |
| **新手入门** | [5 分钟快速上手指南](doc/guides/quickstart.md) · [部署后门禁冷启动指南](doc/guides/post_deploy_gate.md) · [用户手册](doc/guides/user_guide.md) |
| **环境与批量** | [变量与环境管理](doc/guides/variables_and_environments.md) · [批量与并发测试](doc/guides/batch_testing.md) |
| **调试与 Mock** | [全链路调试指南](doc/guides/debug_guide.md) · [网络诊断工具](doc/guides/network_diagnostics.md) · [本地 Mock 服务器](doc/guides/mock_server.md) |
| **流式协议** | [WebSocket 调试指南](doc/guides/websocket_testing.md) · [SSE 与大模型流式测试](doc/guides/sse_testing.md) · [LLM 模板](doc/guides/llm_templates.md) |
| **插件与生态** | [插件与扩展架构](doc/architecture/features/plugin_and_extensibility.md) · [社区插件索引](doc/community-plugins.md) |
| **测试与自证** | [测试与功能验证指引](doc/guides/testing_guide.md) · [test 旗标分层](doc/guides/cli_test_flags.md) · [GitHub Action](doc/guides/github_action.md) · [Dogfood 实况套件](examples/showcase/) · [金路径 examples](examples/README.md) · [安全策略 (SECURITY)](SECURITY.md) |
| **项目演进** | [更新日志 (CHANGELOG)](CHANGELOG.md) · [贡献指南 (CONTRIBUTING)](CONTRIBUTING.md) · [架构决策 (ADR)](doc/adr/README.md) |

---

## 八、技术栈与设计原则

- **技术选型**：Rust · Tokio · Clap · Reqwest (`rustls`) · Axum · Ratatui · Serde · Tracing
- **设计原则**：
  1. **第一性原理**：从零思考每一个功能的最优解。
  2. **Clean Architecture & 极致简洁**：严格分层解耦，奥卡姆剃刀，如无必要勿增实体。
