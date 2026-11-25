# Showcase：GitHub 公共 API 只读活文档

> 只读、无鉴权（GitHub API 要求 User-Agent 头，RuPost 默认 UA 即满足）。
> 运行：`rupost test examples/showcase/github_api.md`（需外网可达；
> 未鉴权配额 60 次/小时/IP，nightly 低频足以）

## 仓库元数据契约

以长期稳定的公共仓库为契约面（GitHub API 的代表性真实负载：
重定向、分页头、UA 要求）。

```http
@name repo-meta
GET https://api.github.com/repos/rust-lang/rust
@assert status == 200
@assert body.full_name == "rust-lang/rust"
@assert body.stargazers_count exists
```

## 组织无关的稳定端点

GitHub 根 API 是长期稳定的契约面，适合作为连通性哨兵。

```http
@name api-root
GET https://api.github.com
@assert status == 200
```
