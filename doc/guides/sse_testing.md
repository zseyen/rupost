# Rupost SSE (Server-Sent Events) 流式测试与命令行机制设计指南

本指南系统地阐述了 RuPost 对 **SSE (Server-Sent Events) / 流式大模型接口**的测试支持能力，并深度对比剖析了 `rupost template` 与 `rupost init` 两个辅助命令的定位、异同点及架构设计哲学。

---

## 一、 SSE 流式测试与调试指南

### 1. 核心原理解析
传统的 HTTP 测试工具是“请求-立即响应”模式。但在大模型时代，SSE 连接会保持长期开启，服务端不断通过流（Stream）推送增量 Token。

RuPost 针对这一痛点设计了**非阻塞式流解析引擎**：
* 当遇到 `@sse` 标记时，RuPost 会将连接转为 SSE 流监听模式。
* 自动过滤并解析 `data: ` 前缀及控制字符，并将每一帧的 `content` 实时拼接，还原出完整文本。
* 针对非大模型（如系统构建日志流、行情推送等）的通用 SSE 帧，支持底层的控制字段（`event`、`id`）的高级校验。

---

### 2. 核心语法指令集

在 `.http` 或 `.md` 测试文件中，可以通过以下专用元数据指令来编排流式测试：

| 指令语法 | 作用描述 | 核心应用场景 |
| :--- | :--- | :--- |
| **`@sse`** | 启用流式解析器。如果不声明该指令，流式接口会被当作常规长文本下载，无法触发实时断言。 | 流式接口测试的前置声明 |
| **`@assert stream.llm.content contains "X"`** | 断言流式响应拼接后的完整 LLM 文本是否包含指定字符串。 | 大模型输出结果内容正确性校验 |
| **`@assert stream.event == "X"`** | 断言 SSE 的 `event` 事件类型字段。 | 通用推送流的控制帧校验 |
| **`@assert stream.id == "X"`** | 断言最近一帧的事件 ID 标识。 | 重连、追踪链断言 |
| **`@capture var_name from stream.llm.content`** | 在流式响应完全结束后，捕获并保存拼接后的文本到环境变量中。 | 链式调用（如：前一步问大模型，下一步把回答作为 prompt 再次发送） |
| **`@stream_to <path> [overwrite\|append]`** | 将大模型吐出的 Token **实时**写入本地物理文件。`overwrite` 会清空后写入；`append` 会追加写入。 | IDE 分屏预览实时生成 markdown 报告 |

---

### 3. 实战场景演练

以下是 SSE 测试模板的具体使用方式。

#### 场景 1：零配置本地 Mock 闭环测试
在不依赖外部网络与真实 API Key 的情况下，验证 SSE 链路：
```bash
# 终端 1：启动 mock 服务
rupost mock <mock_config.json> --port 8080  # file 为必填：提供含 /v1/chat/completions 路由的 mock 配置
```

```http
# 终端 2 执行的测试 file (example.http)
###
@sse
@assert status == 200
@assert stream.llm.content contains "Rust is perfect."
POST http://127.0.0.1:8080/v1/chat/completions
Content-Type: application/json

{
  "model": "mock",
  "messages": [{"role": "user", "content": "hello"}],
  "stream": true
}
```

#### 场景 2：真实大模型流式调用与变量链式捕获
```http
###
@sse
@assert status == 200
@capture ai_answer from stream.llm.content
POST https://api.openai.com/v1/chat/completions
Content-Type: application/json
Authorization: Bearer {{env.API_KEY}}

{
  "model": "gpt-4",
  "messages": [{"role": "user", "content": "用一句简短的话介绍 Rust。"}],
  "stream": true
}

### 下一步请求：直接使用上一步捕获的内容
POST http://httpbin.org/post
Content-Type: application/json

{
  "previous_result": "{{ai_answer}}"
}
```

---

## 二、 用 `init` 生成 SSE 模板

`template` 是 `init` 的别名。当前命令是：

```bash
rupost init --list
rupost init sse -o tests/my_sse.http
```

`rupost init sse` 只生成指定的 `.http` 文件，不会额外写出 `.env.example`。已存在文件默认拒绝覆盖，需要时加 `--force`。

---

## 三、 命令行工具的最佳实践工作流

如何将这两个命令有机结合，快速在本地开展高效率的接口测试？

```mermaid
graph TD
    A[新建测试目录] --> B[运行 rupost init]
    B --> C[生成 rupost.toml]
    C --> D[运行 rupost init sse -o tests/sse_test.http]
    D --> E[生成 tests/sse_test.http]
    E --> F[按需配置环境变量]
    F --> G[运行 rupost mock examples/debug_demo/mock_backend.json --port 8080]
    G --> H[运行 rupost test tests/sse_test.http 自动化断言]
```

### 1. 快速启动三部曲
1. **初始化底座**：
   ```bash
   rupost init
   ```
   这会在当前目录生成 `rupost.toml`。你可以在其中定义全局的 `base_url` 与公共变量。

2. **拉取流式测试用例**：
   ```bash
   rupost init sse -o tests/my_sse.http
   ```
   它会在 `tests/` 目录下创建 `my_sse.http`。

3. **配置密钥并执行**：
   * 按模板注释配置所需环境变量。
   * 启动本地 mock测试：`rupost mock examples/debug_demo/mock_backend.json --port 8080`
   * 执行用例：`rupost test tests/my_sse.http --verbose`
