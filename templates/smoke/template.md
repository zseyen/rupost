# RuPost 最小冒烟 / 部署后门禁活文档 (Smoke Gate)

> 运行：`rupost test smoke.md --strict-vars`

## 健康检查与安全基线探针

```http
# @name health-smoke
GET {{base_url}}/health
Accept: application/json

@assert status == 200
@assert body.status == "ok"
@assert body.error !contains "fatal"
@assert headers.x-debug-token !exists
```
