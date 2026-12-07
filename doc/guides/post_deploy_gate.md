# 部署后门禁与冷启动指南 (Post-Deploy Gate)

> **适用场景**：新服务接入后的 **30 分钟内冷启动验证**、CI/CD 部署后外部契约巡检（Post-Deploy Gate）与定时灰度守护。
> 开箱即用套装位于 [`examples/post_deploy_gate/`](../../examples/post_deploy_gate/)。

---

## 1. 为什么不能只靠单一 `GET /health == 200`？

上线后常见的真实故障往往绕过单点健康检查：

| 盲区 | 传统探针表现 | 真实线上影响 |
| :--- | :--- | :--- |
| **鉴权中间件配置回滚** | `/health` 200 绿灯 | `/api/v1/me` 未带 Token 也返回 200，接口裸奔 |
| **CORS 配置被通配符污染** | `Origin` 合法请求 200 | 恶意第三方域名同样拿到 `Access-Control-Allow-Origin: *` |
| **软失败（200 包裹错误）** | `status == 200` 绿灯 | 响应体含 `{"error": "fatal ..."}` 或调试头 `x-debug-token` 泄漏 |

RuPost 通过 **`rupost init smoke`** 脚手架与**三探针成对矩阵**，用纯声明式 `.http` 一次性封堵以上三类盲区。

---

## 2. 30 秒本地冷启动（`rupost init smoke`）

在任意项目根目录执行：

```bash
# 1. 生成最小门禁模板（smoke_template.http + rupost.toml，默认拒绝覆盖已有文件）
rupost init smoke

# 2. 开启 --strict-vars 与 --no-history 执行门禁（未注入变量时直接拒绝外发）
rupost t smoke_template.http --var base_url=http://127.0.0.1:8080 --strict-vars --no-history
```

生成的 `smoke_template.http` 默认包含三条正交断言基线：

```http
@assert status == 200
@assert body.status == "ok"
@assert body.error !contains "fatal"
@assert headers.x-debug-token !exists
```

- **`==`**：锁定正向状态与协议字段；
- **`!contains`（缺失空满足 `absent -> pass`）**：正常响应省略 `body.error` 时直接通过；若服务返回 `body.error` 且含 `"fatal"` 则立即拦截（终端与 JSON 报告显式标注空满足计数）；
- **`!exists`**：结构性禁止敏感或调试字段/Header 出现（即使是显式 `null` 亦判失败）。

---

## 3. 三探针成对矩阵（Paired Probes）

参考 [`examples/post_deploy_gate/probes_assured.http`](../../examples/post_deploy_gate/probes_assured.http)，生产门禁建议成对组织三组探针：

| 探针组 | 正向探针（Positive） | 配对负向探针（Negative / Fail-Closed） | 防守盲区 |
| :--- | :--- | :--- | :--- |
| **1. 健康与无泄漏** | `GET /health` → `status == 200`, `body.status == "ok"` | `body.error !contains "fatal"`, `body.stack !exists`, `headers.x-debug-token !exists` | 200 软错误、堆栈与调试头泄漏 |
| **2. 鉴权 Fail-Closed** | 带 `Bearer {{probe_token}}` → `status == 200`, `body.id exists` | 无 Token 访问同接口 → `status == 401`, `body.id !exists`, `body.token !exists` | 鉴权中间件回滚导致的未授权放行 |
| **3. CORS 隔离** | `Origin: {{allowed_origin}}` → `headers.access-control-allow-origin == "{{allowed_origin}}"` | `Origin: https://evil.example.com` → `headers.access-control-allow-origin !contains "*"` 且 `!contains "evil.example.com"` | 反向代理误配 `*` 或无条件反射任意 Origin |

> **为什么 `!contains` 适合 CORS 负向探针？**
> 当服务端安全地拒绝跨站请求并**省略** `Access-Control-Allow-Origin` 响应头时，`!contains` 触发**缺失空满足（`absent -> pass`）**直接通过；而一旦代理层错误回显 `*` 或恶意域名，断言立刻失败阻断。

---

## 4. CI 门禁四项工程实践

可直接复制 [`examples/post_deploy_gate/github-actions-post-deploy-gate.yml`](../../examples/post_deploy_gate/github-actions-post-deploy-gate.yml) 至 `.github/workflows/`：

### 4.1 `--strict-vars`：杜绝未注入 Secret 的脏请求外发
CI 中若遗漏 `PROBE_TOKEN` 或 `PROD_BASE_URL` 注入，不加 `--strict-vars` 会把字面量 `{{probe_token}}` 发往线上。加上 `--strict-vars` 后，只要对应变量未在配置/`--var` 显式赋值，RuPost 在发送前即拦截未解析变量并返回失败（**exit 1**，0 次网络外发，错误信息显式包含 `变量未解析（--strict-vars`）。注意在 `rupost.toml [environments.prod]` 中不要写 `probe_token = "${PROBE_TOKEN}"`，以免未设环境变量时被按字面量保留而绕过 `{{...}}` 未解析检测。

### 4.2 三值退出码分流（`0 / 1 / 2`）
- **`exit 0`**：全绿通过，门禁放行。
- **`exit 1`**：断言失败或请求期执行失败（含 `--strict-vars` 拦截）→ 若非 `--strict-vars` 缺变量错误，则进入迟滞确认与复现包收集。
- **`exit 2`**：CLI 用法、AST 语法或 `--incident-out` 工件错误 → **立即中止，禁止重试**（配置/语法问题重试无意义）。

### 4.3 连续 2 次失败迟滞（Consecutive 2-Failure Hysteresis）
为避免网络瞬态抖动或容器刚就绪的冷启动毛刺误报回滚，仅在**连续 2 次均为断言/运行时 `exit 1`** 时触发 `assured` 阻断（`exit 2` 与 `--strict-vars` 拦截立即中止，不作无意义重试）：

```bash
set +e
rupost "${GATE_ARGS[@]}" > gate-attempt-1.json
RC1=$?
if [ "$RC1" -eq 0 ]; then
  exit 0
elif [ "$RC1" -eq 2 ]; then
  exit 2   # 用法/语法/工件错误：立即失败，不重试
fi
if grep -q "变量未解析（--strict-vars" gate-attempt-1.json 2>/dev/null; then
  exit 1   # 未注入变量：立即失败，不重试
fi

sleep 15   # 退避等待后执行第 2 次确认，并仅在确认失败时收集复现包
rupost "${GATE_ARGS[@]}" \
  --incident-out ./gate-incident \
  --mask-secret-value "${PROBE_TOKEN}" \
  > gate-attempt-2.json
```

### 4.4 `advisory` 与 `assured` 分级标注
- **`advisory`**（`continue-on-error: true`，参见 `probes_advisory.http`）：用于延迟 SLA 观察或新接入实验性探针；失败时归档报告与复现包供人工分诊，不阻塞发布。
- **`assured`**（`continue-on-error: false`，参见 `probes_assured.http`）：核心安全与主链路成对探针；经稳定观察验证后晋升为 `assured`，连续 2 次失败即阻断流水线。

---

## 5. 公开仓库 `upload-artifact` 脱敏警示（`retention-days: 14`）

> [!WARNING]
> **公开仓库（Public Repository）安全必读**：GitHub Actions 的 `actions/upload-artifact@v4` 工件对**所有已登录 GitHub 用户开放下载**。

即使 `--incident-out` 强制启用 `masking: "secrets"`（对已知凭据头、值形态及 `--mask-secret-value` 指定值执行不可逆 `[REDACTED]` 掩码），且 CI 已开启 `--no-history`：
1. `snapshot.json` 与 `report.json` 中仍可能保留非标准业务字段、错误堆栈上下文或内网路径特征；
2. **公开仓库必须同时遵守三条底线**：
   - 在 `upload-artifact@v4` 显式设置 **`retention-days: 14`**（禁止使用默认 90 天长期暴露）；
   - 运行门禁时始终携带 `--no-history` 与 `--mask-secret-value "${{ secrets.PROBE_TOKEN }}"`；
   - 若探针响应包含敏感业务数据，**仅上传 `report.json`**（或关闭公开仓库 Artifact 上传，改用私有仓库 / 受控内网存储）。

---

## 6. 本地离线验证套装（无需公网）

`examples/post_deploy_gate/` 自带 loopback `mock.json`，可直接在本地完整演练（注意对 Mock 传入 `--no-cors` 以关闭默认通配智能 CORS，真实还原隔离分支）：

```bash
rupost mock examples/post_deploy_gate/mock.json --port 8100 --no-cors &
MOCK_PID=$!

rupost t examples/post_deploy_gate/probes_assured.http --env local --strict-vars --no-history
rupost t examples/post_deploy_gate/probes_advisory.http --env local --strict-vars --no-history

kill "$MOCK_PID"
```
