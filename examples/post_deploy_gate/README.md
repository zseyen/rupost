# 部署后门禁冷启动套装（Post-Deploy Gate Kit）

本目录提供开箱即用的**部署后外部契约门禁**最小套件，全部可通过本地 loopback Mock 离线复现，也可直接接入 GitHub Actions 巡检生产/预发环境。

## 文件清单

| 文件 | 角色 |
| :--- | :--- |
| [`rupost.toml`](rupost.toml) | `local`（本地 Mock）与 `prod`（环境变量引用）配置 |
| [`probes_assured.http`](probes_assured.http) | `[assured]` 三探针成对矩阵（健康+无泄漏 / 鉴权 Fail-Closed / CORS 隔离） |
| [`probes_advisory.http`](probes_advisory.http) | `[advisory]` 延迟与实验性观察探针（不阻断发布） |
| [`mock.json`](mock.json) | 本地闭环 Mock（注意配合 `--no-cors` 验证 CORS 隔离配对探针） |
| [`github-actions-post-deploy-gate.yml`](github-actions-post-deploy-gate.yml) | CI 模板（含 `--strict-vars`、连续 2 次失败迟滞、`retention-days: 14`） |

## 本地 30 秒闭环演练

```bash
# 1. 启动本地 Mock（关闭智能 CORS 以便验证未受信任 Origin 省略 ACAO 头）
rupost mock examples/post_deploy_gate/mock.json --port 8100 --no-cors &
MOCK_PID=$!

# 2. 运行 assured 与 advisory 探针（开启 --strict-vars 与 --no-history）
rupost t examples/post_deploy_gate/probes_assured.http --env local --strict-vars --no-history
rupost t examples/post_deploy_gate/probes_advisory.http --env local --strict-vars --no-history

# 3. 清理本地 Mock
kill "$MOCK_PID"
```

完整设计原则、迟滞机制与公开仓库脱敏警示见：[部署后门禁与冷启动指南](../../doc/guides/post_deploy_gate.md)。
