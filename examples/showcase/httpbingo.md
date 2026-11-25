# Showcase：httpbingo.org 活文档验收（W1 自证）

> 本文档同时是**给人读的 API 说明**与**可执行的回归测试**——RuPost 活文档支柱的
> 第一份真实世界证据。目标服务：[httpbingo.org](https://httpbingo.org)（公共 HTTP
> 反射场，无鉴权、无状态）。
>
> 运行：`rupost test examples/showcase/httpbingo.md`（需外网可达）

## 根端点回显

`GET /get` 回显请求要素——验证基础连通性与查询串透传。

```http
@name get-root
GET https://httpbingo.org/get?page=1&size=10
@assert status == 200
@assert body.url contains "page=1"
@assert body.headers exists
```

## 请求头透传

自定义头部会被服务端原样回显在 `body.headers`（httpbingo 的头值是**数组**
形态，用 JSONPath 数字索引取首元素）——验证头部注入语义。

```http
@name header-echo
GET https://httpbingo.org/headers
X-Showcase: rupost-living-doc
@assert status == 200
@assert body.headers.X-Showcase.0 == "rupost-living-doc"
```

## JSON 提交往返

`POST /post` 回显提交体——验证 JSON 请求体构造与断言。

```http
@name json-roundtrip
POST https://httpbingo.org/post
Content-Type: application/json

{"tool": "rupost", "mode": "living-doc"}
@assert status == 200
@assert body.json.tool == "rupost"
@assert body.json.mode contains "living"
```

## 非标准状态码契约

`/status/{code}` 精确返回指定码——验证非 2xx 断言的可执行性。

```http
@name status-contract
GET https://httpbingo.org/status/201
@assert status == 201
```

## 重放与捕获链

捕获响应字段供后续请求复用（免重填主线的最小闭环）：捕获回显 URL（标量），
注入下一请求的自定义头并断言其到达服务端。

```http
@name capture-origin
GET https://httpbingo.org/get
@assert status == 200
@capture origin_url from body.url
```

```http
@name use-captured
GET https://httpbingo.org/headers
X-Origin-Url: {{origin_url}}
@assert status == 200
@assert body.headers.X-Origin-Url.0 contains "httpbingo.org"
```
