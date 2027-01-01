# RuPost 新手快速上手指南

本指南面向初次接触 RuPost 的开发者，带你在 **5~10 分钟**内走通主路径：发送请求 → `init smoke` / `rupost t` → 失败时 `--incident-out` → `replay` / `repro.http`。TUI / Web / AI 为可选工作台，文末简述。

---

## 1. 安装与验证

不想装 Rust 工具链？按平台选官方产物。完整命令见 [中文 README「安装」](../../README.zh-CN.md) 或 [English README](../../README.md)。

**Linux / macOS** 用安装脚本（下载 + `.sha256` 强校验，失败拒装）：

```bash
curl -fsSL https://raw.githubusercontent.com/zseyen/rupost/main/install.sh -o /tmp/rupost-install.sh && sh /tmp/rupost-install.sh
```

**Windows** 从 [Releases](https://github.com/zseyen/rupost/releases) 下载 `rupost-x86_64-pc-windows-msvc.zip` 与同名 `.sha256`，校验通过后解压得到 `rupost.exe`。`install.sh` 不覆盖 Windows；该产物目前为 experimental。

**Docker** 使用公开镜像 `ghcr.io/zseyen/rupost:<version>` 或 `latest`。入口就是 `rupost`，工作目录是 `/workspace`：

```bash
docker run --rm ghcr.io/zseyen/rupost:0.6.4 --version
docker run --rm ghcr.io/zseyen/rupost:0.6.4 GET https://httpbin.org/get
docker run --rm -v "$PWD:/workspace" -w /workspace \
  ghcr.io/zseyen/rupost:0.6.4 t demo.http --no-history
```

本地文件必须挂载进容器。访问宿主机服务时，Docker Desktop 一般可用 `host.docker.internal`；Linux 可用 `--network host`。

源码安装需要本机已有 Rust 工具链（`rustc` / `cargo`），在项目根目录执行：

```bash
# 默认源码构建只启用 cli-core。完整能力（TUI / Web / AI）需要 --features full。
# GitHub Release、install.sh 与 Docker 镜像已是 full。
cargo install --path . --features full

# 或者仅编译完整 release 二进制（位于 target/release/rupost）
cargo build --release --features full
```

安装完成后检查版本与命令列表：

```bash
rupost --version
rupost --help
```

---

## 2. 第一步：不建文件，直接发请求

像 `httpie` 或 `curl` 一样，你可以直接把 HTTP 方法和 URL 传给 `rupost`：

```bash
# 发送 GET 请求
rupost GET https://httpbin.org/get

# 发送 POST JSON 请求（key=value 语法自动组装 JSON）
rupost POST https://httpbin.org/post name=alice role=admin

# 附带自定义 Header
rupost GET https://httpbin.org/headers X-Demo:hello
```

> **提示**：内联请求模式下，全局选项（如 `--debug`、`--no-history`）必须紧跟在 `rupost` 后面，例如 `rupost --debug GET https://httpbin.org/get`。

---

## 3. 第二步：把常用请求写成 `.http` 或 `.md` 文件

### 3.1 方式一：用脚手架生成模板（优先 `init smoke`）

```bash
# 推荐：一键生成最小冒烟门禁（smoke_template.http + rupost.toml，不覆盖已有文件）
rupost init smoke
rupost t smoke_template.http --var base_url=https://httpbin.org --strict-vars --no-history

# 或生成基础配置与示例文件
rupost init

# 生成 SSE 流式测试模板（进阶）
rupost init sse -o sse_demo.http
```

### 3.2 方式二：从现有 `curl` 命令一键导入

如果你手头已经有从浏览器 DevTools 复制的 `curl` 命令，可以直接转成 `.http`：

```bash
rupost import curl 'curl -X POST https://api.example.com/login -H "Content-Type: application/json" -d "{\"user\":\"alice\"}"' -o login.http

# 加上 --templatize-host 会自动把域名替换为 {{base_url}}，方便切环境
rupost import curl 'curl https://api.example.com/users' --templatize-host -o users.http
```

### 3.3 手写 `.http` 与 `.md`（文档即测试）

**`.http` 示例（`demo.http`）**：

```http
### 登录并提取 token
# @name = Login
# @timeout = 3s
POST {{base_url}}/login
Content-Type: application/json

{
  "username": "alice",
  "password": "{{password}}"
}

@assert status == 200
@assert body.token exists
@capture token from body.token

### 使用上一步提取的 token 查询用户信息
# @name = GetProfile
GET {{base_url}}/me
Authorization: Bearer {{token}}
X-Request-Id: {{$uuid}}

@assert status == 200
@assert body.username == "alice"
```

断言还支持正则与反向存在性（正式语法，非法正则在套件加载时即报错退出）：

```http
GET {{base_url}}/me

@assert body.username matches "^alice-[0-9]+$"
@assert body.legacy_token not exists
@assert body.cache_hint !exists
```

**`.md` 示例（`api-doc.md`）**：直接把请求放在 Markdown 的 ```` ```http ```` 代码块中，文档和测试用例合二为一：

````markdown
# 用户接口文档

## 获取用户列表

```http
GET {{base_url}}/users
@assert status == 200
```
````

运行测试文件（`t` 是 `test` 的简写）：

```bash
rupost t demo.http
rupost t api-doc.md
```

---

## 4. 第三步：多环境、变量持久化与局部重跑

### 4.1 用 `rupost.toml` 管理环境

在项目根目录创建 `rupost.toml`：

```toml
default_env = "dev"

[environments.dev]
base_url = "http://127.0.0.1:8080"

[environments.staging]
base_url = "https://staging.example.com"
```

通过 `-e` / `--env` 切换环境，或用 `--var` 临时覆盖单个变量：

```bash
rupost t demo.http -e staging
rupost t demo.http --var base_url=http://127.0.0.1:9000
```

### 4.2 只跑某一个请求 / 带上前置依赖

当一个测试文件有很多请求、或者依赖其他文件中的登录请求时：

```bash
# 只运行第 2 个请求（或按 @name 指定：demo.http#GetProfile）
rupost t demo.http --only 2
rupost t demo.http#GetProfile

# 若目标文件通过 @depends-on 依赖 login.http，加上 --with-deps 自动先跑依赖
rupost t profile.http --only 1 --with-deps
```

### 4.3 跨运行保留变量与 Cookie

```bash
# 自动保存与回灌 @capture 捕获的变量（默认写入 .rupost/vars.json）
rupost t login.http --var-state
rupost t profile.http --var-state

# 跨运行持久化 Cookie（配合 -e 自动按环境隔离）
rupost t login.http --cookie-file cookies.json -e dev
```

> **注意**：`--var-state` 默认只把配置变量和 `@capture` 捕获值写入
> `.rupost/vars.json`（文件权限 `0600`）。命令行 `--var` 默认不落盘；需要一并写入时加
> `--var-state-include-cli`。请勿把该文件提交到仓库。

---

## 5. 第四步：失败复现包、重放与 CI 门禁（主路径）

1. **失败时保留完整复现现场**：
   ```bash
   # 仅在测试失败时生成脱敏、可重放的故障复现包（目标目录不可已存在）
   rupost t suite/ --incident-out ./incident-01
   ```
2. **重放快照对比差异，并用 repro.http 验修**：
   ```bash
   rupost replay ./incident-01/snapshot.json --target http://127.0.0.1:8080
   rupost t ./incident-01/repro.http --strict-vars
   ```
3. **API 契约漂移检测（适合接入 CI）**：
   ```bash
   # 首次运行建立断言基线（断言原文 + 通过状态）；后续运行对比断言漂移
   rupost t api.http --contract-baseline baseline.json
   ```
4. **严格模式与无痕运行**：
   ```bash
   # 未解析的 {{var}} 立即报错拦截；插件降级视为失败；不写入本地 history.jsonl
   rupost --no-history t api.http --strict-vars --strict-plugins
   ```
5. **网络连通性与证书检查**（需要时）：
   ```bash
   rupost diagnose https://api.example.com
   ```
6. **日志输出降噪（Debug 构建）**：
   Debug 构建默认输出 `DEBUG` 级别追踪日志；若需精简 stderr 输出，请使用 `RUST_LOG=warn`（不建议设为 `RUST_LOG=off` 以免隐藏告警；`RUPOST_LOG` 不生效）。

---

## 6. 工作区配置：`rupost.toml` 与凭据安全

RuPost 推荐**“项目配置与个人密钥分离”**：
- 项目内放 `rupost.toml`（可提交 Git，**切勿写入明文 API Key**）：
  ```toml
  [paths]
  # 所有路径均严格限制在当前工作区目录内，防止越界
  history_file = ".rupost/history.jsonl"
  logs_dir = ".rupost/logs"
  snapshots_dir = "snapshots"

  [plugins]
  allow_missing_plugins = false
  strict_plugins = false
  strict_vars = false
  ```
- 个人敏感密钥（仅在使用可选 AI 时需要）放在用户主目录 `~/.rupost/credentials.toml`（权限须为 `0600`）。

---

## 7. 可选工作台与 AI（非主路径）

主楔子不依赖 TUI / Web / AI。这些命令需要 `--features full`（或对应 `tui` / `web` / `ai` feature）构建的二进制；默认 `cargo install --path .` 不含它们。GitHub Release、`install.sh` 与 Docker 镜像已是完整二进制。需要本地可视化或创作辅助时再用：

```bash
# [optional] 终端交互界面
rupost tui demo.http

# [optional] 浏览器活文档工作台（只读分享加 --readonly）
rupost web --port 8080

# [optional] AI 辅助（无 Key 时确定性降级）
rupost ai assert "状态码 200 且 data.items 非空"
rupost ai resolve demo.http --dry-run
rupost ai bootstrap --from history --last 5 -o regression.http
```

TUI 常用键：`Tab` 切换面板、`Enter`/`r` 发送、`#` 按序号/`@name` 选请求、`M` 启停 Mock、`Ctrl+S` 保存脱敏快照、`q` 退出。TUI 若被外部信号终止，终端状态不会恢复，可执行 `reset`（见[调试指南](debug_guide.md) §12）。Web 会话经 `rupost_session` Cookie 隔离变量与 Cookie。

---

## 8. 下一步阅读

- [用户手册](user_guide.md) — 更完整的命令与功能说明
- [部署后门禁冷启动](post_deploy_gate.md) — `init smoke` 之后的成对探针与 CI 迟滞
- [变量与环境管理](variables_and_environments.md) — 多层变量覆盖顺序详解
- [批量测试指南](batch_testing.md) — 多文件目录扫描、DAG 依赖编排与并发控制
- [调试指南](debug_guide.md) — 失败定位、快照重放与复现包工作流
- [本地 Mock 服务器](mock_server.md) — 离线联调与条件变体响应
- [WebSocket 测试指南](websocket_testing.md) / [SSE 测试指南](sse_testing.md) — 长连接与大模型流式调试
