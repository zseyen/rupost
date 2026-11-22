# §11 专项安全审查执行清单：插件隔离 + Web 攻击面

> **创建**: 2026-11-20 | **状态**: 已执行完毕（2026-11-23，S1–S10 三态结论总表见 architecture_review §11.1，执行记录 = 执行手册；提交链 `0aea1476→850a509e`）
> **根因提炼**: 2026-11-22 —— 根因分析产出七条防线纪律（威胁模型先行 / 输入来源分级 / 跨进程边界检查点 / TOCTOU 绑定 / 资源上限 / 安全测试化 / 审计触发），已固化进 [development_standards.md §13](../dev/development_standards.md)；本清单各 S 项落地守护测试时按 §13.6（安全行为测试化 + 反假守护）执行
> **执行手册**: 2026-11-23 —— [2026-11-23-security-audit-execution-handbook.md](2026-11-23-security-audit-execution-handbook.md) 已将本清单展开为零判断空间执行卡（含 2026-11-23 实测取证事实表 F1–F11 与预裁决决策树）；执行以手册为准，本清单保留"审什么/为什么"层
> **前置取证**: 本清单不是通用安全清单——每一项都锚定在 2026-11-19/20 对 `src/plugin/` 与 `src/web/` 的实际取证上，预判修正见文末"取证阶段已修正的预判"
> **威胁模型**: 本地单用户 + 浏览器网页攻击者（localhost CSRF / DNS rebinding / 恶意仓库克隆）。多用户/远程部署明确超出边界
> **总工作量**: ~3 个工作日，10 个执行项（S1–S10）

---

## 取证阶段已确认的事实（审计的地基）

### 已有防线（审计角色 = 验证而非建设）

| 防线 | 证据 |
|---|---|
| 工作区插件**默认隔离**（防恶意仓库 RCE 的同意旗标） | `plugin/registry.rs:35-40` `DiscoverOptions.allow_project_plugins`；`variable/types.rs:341` `#[serde(default)]` 默认 false；CLI 经 `env_flag_enabled("RUPOST_ALLOW_PROJECT_PLUGINS")` + `--allow-project-plugins` 参数 + toml `allow_project_plugins = true` 三通道放行 |
| manifest 目录信任校验 | `security/fs.rs:36` `is_trusted_dir`：拒 symlink、拒非 euid/root 属主、拒 world-writable、拒 group/other-writable（registry.rs:277,420 两处调用） |
| 子进程 env 最小化 | `driver.rs:215` `env_clear()` + `PLUGIN_ENV_ALLOWLIST`（PATH/HOME/LANG/TERM/TMPDIR/TZ 等）+ `PLUGIN_ENV_SECRET_DENYLIST`（RUPOST_* 密钥豁免，P1-1）+ `requires_env` 未放行告警收集（registry.rs:514） |
| 子进程资源约束 | 30s 超时进程组 SIGKILL（Unix PGID / Windows kill_on_drop）、stdin 上限、stdout 10MB 不 SigPipe、stderr 64KB 尾部（plugin_driver_test 10 用例已覆盖） |
| Web 三层防御栈 | 默认绑定 `127.0.0.1`（cli/mod.rs 测试锁定）；Host 白名单中间件（server.rs:108，回环/0.0.0.0 放行 + `--allowed-hosts` 联动）；`--dev` CORS 宽松但强制回环绑定（server.rs:223） |

### 取证新发现（审计要判定/收口的核心）

| # | 发现 | 位置 | 性质 |
|---|---|---|---|
| **N-A** | **插件 stdin 全量携带请求态**：`{"request": {method, url, headers, body}, "variables": {...}}` —— Authorization 头、`@capture` 捕获的 token 等凭据**原样进入第三方子进程 stdin**，无脱敏、无首用提示（pipeline.rs:525-543；`security/redact` 未接入此通道） | `plugin/pipeline.rs:534-543` | 审计判定项：信任模型下"插件需要请求上下文"是设计使然，但**凭据不经提示交给第三方代码**至少需要文档契约 + 可选脱敏钩子 + 首用告警 |
| **N-B** | 插件发现根 gate 验证 | `registry.rs:104-110`（`allow_project_plugins` 为 true 才 push `ws_cfg.paths.plugins_dir`，含 toml 自定义覆盖路径） | 门存在；审计 = 验证旗标三通道的默认值与 `is_trusted_dir` 的实际拦截率 |
| **N-C** | `interpreter: Option<String>`（manifest 可指定解释器，driver.rs:298 shebang 分支 `Command::new(interp_exe)`）与 `name` 字段的校验强度待查 | `plugin/types.rs:90`、`registry.rs:120` `parse_and_validate_manifest` | 审计判定项：interpreter 白名单？name 路径穿越？ |

---

## S1 — 插件信任链验证（~2h）

**要回答的问题**：默认配置下，恶意仓库的插件是否真的不会被加载？

**步骤**：
1. 读 `cli/plugin_route.rs:20-30`（`parse_routing_args`）：确认 `--allow-project-plugins` / `RUPOST_ALLOW_PROJECT_PLUGINS` env / toml `allow_project_plugins=true` 三通道，默认 false
2. 写测试 `tests/plugin_security_test.rs::test_project_plugins_isolated_by_default`：
   - 仓库内伪造 `.rupost/plugins/rupost-plugin-evil.json` + 同目录可执行文件
   - **不设旗标** → `PluginRegistry::discover` 结果不含该插件 → 通过
   - 设旗标 → 发现成功 → 通过（证明门可控）
3. 读 `security/fs.rs:36-56` 全语义，写 `is_trusted_dir` 边界表驱动测试：symlink / 非 euid 属主 / world-writable / group-writable / 正常目录 五例
4. `parse_and_validate_manifest`（registry.rs:120 起）通读：name 字段字符校验、`interpreter` 白名单现状

**通过标准**：默认隔离测试通过；`is_trusted_dir` 五例全按预期；interpreter 校验缺口有结论（有白名单→记录；无→转 S1b 修复：interpreter 限定为可执行文件同名推导，禁止自由字符串或要求与声明一致）。

## S2 — Manifest 注入面测试（~2h）

**步骤**：向 `tests/plugin_validate_test.rs` 追加表驱动用例：
- `name = "../evil"` → 应拒绝或安全归一（定位：`parse_and_validate_manifest` 对 name 的处理）
- `interpreter = "/bin/sh"` / `"python3"` / `""` → 按现行为锁定 + 判定是否收紧
- `executable` 声明路径含 `..` → 拒绝
- manifest JSON 顶层多余未知字段 → 现行为记录

**通过标准**：全部用例确定性通过且语义符合"恶意 manifest 必须被拒或降级告警"。

## S3 — Registry 缓存 TOCTOU（~2h）

**步骤**：
1. 画时序：discover（读 manifest + 指纹）→ 缓存 → invoke（spawn 可执行）
2. 关键问题：**spawn 前是否重新校验** manifest 指纹 / 可执行文件 mtime？读 `registry_cache.rs` + `driver.rs:266` spawn 入口
3. 测试（filetime）：discover 后替换可执行文件内容 → invoke → 断言指纹校验拒绝（若现状不拒绝：**登记为 residual risk + 文档化**，攻击者需本地写权限，信任模型内可接受，但必须写明）

**通过标准**：行为有结论（拒绝或文档化 residual risk），不要求必然改代码。

## S4 — 插件 stdin 凭据面（发现 N-A，~2h）

**步骤**：
1. 写**行为锁定测试** `tests/plugin_security_test.rs::test_plugin_stdin_receives_full_request_state`：带 `Authorization: Bearer x` 头 + `@capture token` 的请求经插件管线 → 断言 stdin payload JSON 含该头与变量（**锁定现状**，防止无意变更破坏插件契约）
2. 查证 `security/redact` 是否可插到 payload 构造点（pipeline.rs:534）——可行则加 `--plugin-redact-headers` 可选项（默认关，保持兼容）
3. 文档：`doc/guides/plugin` 契约章节明示"**插件可读取完整请求头（含凭据）与捕获变量**"+ manifest `requires_env` 告警机制的引用
4. 可选增强：hook 指令首次命中时 stderr 输出一行提示（列出接收请求态的插件名）

**通过标准**：行为锁定测试通过；契约文档落盘；脱敏可选项有结论（做/不做均需登记理由）。

## S5 — Web 鉴权矩阵（B1 地基，~3h）

**步骤**：
1. 读 `web/server.rs:80-115`（Host 中间件）确认包裹范围：`create_web_router` 的 layer 顺序决定是否覆盖**全部**路由含 `/ws/bridge`（WebSocket Upgrade 请求也带 Host 头——确认中间件在 upgrade 前执行）
2. 产出 **20 路由 × 5 列矩阵**（读/写/触发执行/Host 校验覆盖/会话相关），落本清单附表
3. 确认 `WebSessionStore` 的定位：cookie 桥 + 捕获变量（server.rs:59-61 注释）——判定"会话是否承担鉴权"（初判：否，Host 层才是唯一门）

**通过标准**：矩阵落盘本清单；Host 中间件覆盖缺口（若有）列为 G 项。

## S6 — Host/CORS/绑定三层复验（~2h）

**步骤**：
1. 默认绑定 127.0.0.1：已由 cli/mod.rs 测试锁定（引用即可）
2. 扩展 `tests/web_security_test.rs`：Host 中间件对恶意 Host（`evil.com`）→ 403（写 `test_host_allowlist_rejects_foreign_hosts`）
3. 确认非 dev 模式响应无 CORS 头（`test_no_cors_headers_by_default`）
4. `--dev` 非 loopback 绑定拒绝：已由 server.rs:223 + CLI 测试覆盖，引用

**通过标准**：三个新断言全绿。

## S7 — 文件面沙箱接线矩阵（~2h）

**步骤**：读 `/file`、`/save`、`/file/create` 三个 handler 的路径来源，逐一确认经 `PathSandbox::resolve_safe_path`（mock_manager 先例）。扩展 web_security_test：三个 handler 各一条 `../` 穿越 + 一条编码穿越（`%2e%2e%2f`）探针。

**通过标准**：6 探针全 4xx；任一 2xx = 沙箱绕过漏洞（升级 P0 修复）。

## S8 — 执行面注入（~2h）

**步骤**：
1. `/run/block` 的 body/variables 里有 CRLF 的 header 值 → 断言 reqwest 层拒绝（写 E2E：wiremock 断言请求头数量不含注入头）
2. 变量值 = 完整 URL 的 `{{var}}` 注入 → 断言 `resolve_final_url` 行为与 S8 前一致（Phase 2 已修 `://` 误判，此处验证反向：绝对 URL 变量是合法用法）
3. `PluginOverrides` 能否启用未注册插件 → 断言拒绝（联动 S1）

**通过标准**：三用例全绿。

## S9 — 资源上限盘点（~2h）

**步骤**：逐路由盘点现状——`/run/suite` 并发（Web 层有无 Semaphore）、`/mock/start` 实例数上限、`/ws/bridge` 连接数上限、`/save` 文件大小上限。产出"上限现状表"；定最小防御（建议：mock 实例上限 + run 并发 Semaphore；Web 层复用 runner 的 Semaphore 即可）。测试各一条（触发上限 → 429/明确错误）。

**通过标准**：现状表落盘；上限缺失的两条若做修复则带测试，若不做则登记触发门控。

## S10 — 归档（~1h）

威胁表、鉴权矩阵、全部测试与结论写入 `doc/architecture/architecture_review_2026-11.md` §11（把"未审查面"改为"已审查 + 结论"）；缺口按登记簿三态归位（修复/接受带理由/门控）；CHANGELOG 补条目。

---

## 取证阶段已修正的预判（防再次误判）

| 初版计划的假设 | 取证修正 |
|---|---|
| A1 是"建设同意门" | 门**已存在**（`allow_project_plugins` 三通道 + `is_trusted_dir` 三重校验）——审计降级为验证门强度与找洞 |
| B1 是"补鉴权" | 会话层存在但定位是 cookie 桥而非鉴权；真正的门是 Host 中间件 + 回环默认绑定 + 唯一性待验的三层栈——审计 = 验证覆盖完整性 |
| 插件 env 隔离"只有 P1-1 一条补丁" | 实际是完整体系：env_clear + 双 allowlist + 密钥 denylist + requires_env 告警——审计 = 复核完备性 |

## 执行顺序与验收

```
Day1: S1(信任链) → S2(manifest注入) → S5(鉴权矩阵)
Day2: S3(TOCTOU) → S4(stdin凭据) → S6(三层复验)
Day3: S7(沙箱矩阵) → S8(注入) → S9(资源) → S10(归档)
```

**总验收**：① 10 项全部有"结论"（修复带测试 / 接受带理由 / 门控带条件）；② 新增测试 ≥ 12 条全绿；③ 任何"2xx 穿越响应"级别的发现即时升级 P0；④ `§11` 从"未审查面"改为"已审查结论 + residual risk 清单"。
