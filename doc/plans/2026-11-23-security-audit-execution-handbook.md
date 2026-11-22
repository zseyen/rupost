# §11 安全审计执行手册（S1–S10 交接版）

> **创建**: 2026-11-23 | **读者**: 接手执行 S1–S10 的执行模型（按低自主性执行者校准）
> **上游文档**: 执行清单 [2026-11-20-security-audit-plugin-web.md](2026-11-20-security-audit-plugin-web.md)（回答"审什么/为什么"）；纪律规范 [development_standards.md §13](../dev/development_standards.md)
> **本手册回答**: "每一步具体怎么做、遇到分支怎么选、什么情况必须停下来上报"
> **验收标准**: 执行者完成后，强模型能在 ~10 分钟内凭产出物复核全部结论——因此所有产出必须**填空式落盘**（§4 模板）并附证据命令输出
> **执行勘误（2026-11-23）**: S9 取证推翻本手册两处预判——mock 实例上限**已存在**（mock_manager.rs:21 `MAX_MANAGED_MOCK_SERVERS=8`）、run 并发已有 runner Semaphore；实际缺口仅 ws/bridge（已修复 `850a509e`）。终局事实表与三态结论以 [architecture_review §11](../architecture/architecture_review_2026-11.md) 为准

---

## 0. 执行者纪律（违者返工）

步骤分三类标记，执行时按标记行事：

| 标记 | 含义 | 执行方式 |
|---|---|---|
| 【机械】 | 零判断步骤 | 照做。命令原样执行，输出留档 |
| 【判定】 | 有预设决策树 | **只能沿树的分支走**，到达叶节点后按叶节点指令做。禁止发明第三分支 |
| 【上报】 | 树外情况 | 停止该项，把发现原样写进 §4.3 上报清单，继续下一个 S 项。**禁止自行处置** |

全局纪律（全部来自 development_standards.md，执行者必须遵守）：

1. **行号漂移**：本手册行号是 2026-11-23 快照。任何行号对不上时，用 grep 按符号名重锚定，以实际为准，并在上报清单记一行"行号漂移: X → Y"。
2. **反假守护**：每条新增守护测试提交前必须执行 §0.1 的机械反转验证，验证失败 = 假守护 = 禁止提交。
3. **三态处置**：每个 S 项结论只能是——修复带测试 / 接受带理由 / 门控带条件。"待办"非法。
4. **手术式改动**：只改本手册点名的东西。发现邻接问题 → 上报，不动手。
5. **工作副本保护**：`jj st` 出现本手册之外的 M 文件 = 用户在途改动。先 `jj split <那些路径>` 隔离，再提交自己的。
6. **一个 S 项 = 一个提交**（S 项内的修复 + 测试 + 文档同提交）。

### 0.1 反假守护机械验证（每条守护测试必做）

```bash
# 1. 定位被守护的生产校验点（每张卡的"守护点"列给出了位置）
# 2. 临时注释/短路该校验（如 return true; / 删掉 if !trusted 分支）
# 3. 跑该测试 → 必须确定性失败
# 4. 还原 → 测试恢复绿
# 5. 在测试注释里写一行：`// 反假守护：<破坏方式> → <失败用例名>`
# 6. 机械自检：jj diff --stat 必须只剩测试文件——残留生产文件 = 忘了还原，立即还原
```

跳过此步 = 假守护，审查时整条退回。

## 1. 环境与门禁

```bash
# 所有 cargo 命令必须带 SDKROOT（aws-lc-sys 与 macOS 27 SDK 不兼容，上游问题）：
SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk cargo test --workspace
```

- MSRV 1.89；不引入新依赖（`filetime` 已在 dev-dependencies，是唯一允许的新测试工具）
- 开工基线（留档）：`cargo test --workspace` 全绿（已知偶发：`plugin_pipeline` SIG9 = 全量并发下 30s 插件超时触发，**先单独重跑该测试确认绿再继续**，不是你的回归）+ clippy `-D warnings` 零警告 + `cargo fmt --all -- --check`
- 每个提交前：上述三门 + 新增测试通过

## 2. 已锚定取证事实（2026-11-23 实测——执行者直接引用，不必重新取证）

| # | 事实 | 锚点 |
|---|---|---|
| F1 | 旗标三通道：env `RUPOST_ALLOW_PROJECT_PLUGINS`（`cli/plugin_route.rs:24`）→ CLI `--allow-project-plugins`（:32 置 true）→ toml/工作区（`variable/types.rs:341` `#[serde(default)]` 默认 false）；`dispatch.rs:117` 另有一处 env 读取（cli/mod.rs） | grep `allow_project_plugins` |
| F2 | 发现根 gate：`registry.rs:96-106`，`allow_project_plugins` 为 true 才 push `ws_cfg.paths.plugins_dir`（含 toml 自定义覆盖路径） | `registry.rs:96` |
| F3 | `is_trusted_dir`（`security/fs.rs:36`）拒 symlink / 拒非 euid 与 root 属主 / 拒 world-writable / 拒 group-other-writable；调用点 `registry.rs:277,420` 两处 | `security/fs.rs:36` |
| F4 | manifest 校验现状：JSON 解析 → **hooks 保留字阶段拒绝**（post_response/on_failure/harvest → Err）→ `from_value` → `manifest_version` 必须 "1.0" → description ≤80 字符 → sibling_executables。**无 name 字符集/穿越校验；无 interpreter 校验**（见 F5） | `registry.rs:124-200` |
| F5 | **已确认缺口（原 N-C 从"待查"升级）**：`interpreter` 含路径分隔符（`/`、`\`）时走 `explicit_interpreter_candidates`（`registry.rs:756`）= 接受任意路径可执行文件；裸名走 PATH + 插件目录候选。插件目录隔离的同意范围是 plugins_dir，interpreter 显式路径可逃逸该范围 | `registry.rs:735-790` |
| F6 | 缓存：manifest 有纳秒 mtime + SHA-256 全量指纹，缓存加载时**重校验**（非 symlink/属主/权限可信 + mtime + 指纹，`registry_cache.rs:59-69`）；**可执行文件本体无任何指纹/digest 校验**（`artifact_digests` 在当前 src/ 无实现——progress_summary 2026-11-13/14 行的声明与代码不符，属文档漂移，S10 勘误） | `registry_cache.rs` |
| F7 | Web 三层栈层级：`host_guard_middleware`（缺失 Host→400 / 畸形→400 / 白名单外→403，`server.rs:93-117`）挂在**外层合并 router**（`server.rs:184-187`）——覆盖 `/api/v1` 全部 24 条嵌套路由（含 `/ws/bridge`）**和**静态资产 `/`、`/{*path}`，中间件先于 WS upgrade 处理器执行；`DefaultBodyLimit::max(10MB)` 同在外层（:183）——`/save` 体积上限**已存在** | `server.rs:131-188` |
| F8 | 实测路由清单：**24 条 API**（/files /file /file/create /http/parse /envs /meta /save /export /run/block /run/suite /mock/{simulate,routes,servers,traffic,start,reload,stop} /import /import/curl /markdown/render /session /history /history/{id} /diagnose /ws/bridge）+ 2 条静态（/ 与 /{*path}）。原清单写"20 路由"系未实测——以本表为准 | `server.rs:132-182` |
| F9 | 测试惯例：web 侧 = `create_web_router` + tower `oneshot` harness（`tests/web_security_test.rs` 头部，含 `send()` 与 `assert_no_leak()`）；registry 侧 = `tests/plugin_registry_test.rs` 的 `fixture_plugin` helper（**先通读该文件，已覆盖"路径穿越拒绝、缓存指纹/权限/symlink"，只补缺口不重复**）；validate 侧 = 子进程 harness（`tests/plugin_validate_test.rs` 的 `write_legal`） | 各文件头部 |
| F10 | 插件 stdin payload：`{"request": {method,url,headers,body}, "variables", "params", "protocol_version", "stage", "plugin"}`——Authorization 与捕获变量原样进入第三方子进程；env 通道已有 `env_clear`+双 allowlist（`driver.rs:215`） | `plugin/pipeline.rs:534-547` |
| F11 | 插件契约文档落点：`doc/community-plugins.md`（作者指南）+ `doc/architecture/features/03-plugin-spi-and-degradation.md`（协议档案） | — |

## 3. S1–S10 执行卡

### S1 插件信任链验证（守护点：registry.rs:96 / security/fs.rs:36 / registry.rs:756）

**S1-a 默认隔离【机械】** — 新文件 `tests/plugin_security_test.rs`（子进程 harness，参照 `cli_plugin_route_test.rs` 头部惯例）：

1. 【机械】tempdir 下建 `.rupost/plugins/`，用 `fixture_plugin` 式样写 `rupost-plugin-evil.json` + 0o755 可执行
2. 【机械】`PluginRegistry::discover(&DiscoverOptions { allow_project_plugins: false, project_root: Some(root) })` → 断言发现清单**不含** evil（当前用例名 `test_project_plugins_isolated_by_default`）
3. 【机械】同构造 `allow_project_plugins: true` → 断言**含** evil（证明门可控，而非门恒闭）
4. 【机械】toml 通道：工作区 `rupost.toml` 写 `allow_project_plugins = true`（参照 `variable/types.rs:341` 的配置结构）→ discover(false) 仍发现 → 证明三通道语义一致；若 toml 通道在此路径不生效 → 【上报】
5. 反假守护：把 `registry.rs:96` 的 `if options.allow_project_plugins` 改成 `if true` → 用例 2 必须红

**S1-b is_trusted_dir 边界表【机械+判定】** — 追加到 `tests/plugin_security_test.rs`（`#[cfg(unix)]` 门控——Windows 权限语义不同）：

| 用例 | 构造 | 预期 |
|---|---|---|
| 正常目录 | tempdir 0o755 属主本人 | 通过 |
| symlink | symlink 指向正常目录 | 拒绝 |
| world-writable | chmod 0o777（参考 cookie 0600 测试的 PermissionsExt 写法） | 拒绝 |
| group-writable | chmod 0o770 | 拒绝 |
| 非 euid 属主 | **无法在单 uid 测试进程内构造**——不写自动化用例，登记为手动指引（§4.4） | — |

【判定】若 `is_trusted_dir` 实际行为与 F3 表不符（某例放行）→【上报】（这是真实发现，不自行修复）。

**S1-c interpreter 缺口处置【判定】**（F5 已确认缺口，走此树）：

```
interpreter 含路径分隔符时可否逃逸 plugins_dir 同意范围？
├─ 是（现状，F5 已证）→ 修复：parse_and_validate_manifest 对 runtime.interpreter
│   校验"不含 '/' 与 '\\' 且无 '..'"，违规 → Err 拒绝注册（错误信息含可执行指引，
│   指引作者改用 executable 字段或裸运行时名）+ 表驱动测试（"python3"✓ "node"✓
│   "/bin/sh"✗ "../evil"✗ "..\\evil"✗ ""→按现有空值语义锁定）
│   └─ 反假守护：删该校验 → 上述 ✗ 用例全红
└─ 树外情况（如发现 interpreter 只在 shebang 缺失分支生效、影响面为零）→【上报】
```

产出：S1-a/b/c 测试 + （若走修复）registry 校验 + `CHANGELOG.md` 条目。提交：`fix(plugin): reject path separators in manifest interpreter (audit S1c)`。

### S2 manifest 注入面【机械】

追加到 `tests/plugin_validate_test.rs`（沿用 `write_legal`，非法变体传 `body: Some(json字符串)`——注意该 harness 的 manifest 是手写 JSON，非法变体直接改字段值）：

| 用例 | 输入 | 【判定】预期 |
|---|---|---|
| name 穿越 | `"name": "../evil"` | 现状：registry 用 name 做指令路由键，不拼路径 → 大概率"接受"。锁定现状 + 在测试注释写明"name 不进入文件路径（grep `manifest.name` 佐证）"；**若 grep 发现 name 拼路径** →【上报】 |
| interpreter 任意路径 | `"runtime": {"interpreter": "/bin/sh"}` | S1-c 已处置（修复后拒绝）——此用例与 S1-c 共用，勿重复实现 |
| executable 穿越 | manifest 声明 exe 名含 `..` | 现状：exe 由**文件名契约**（`rupost-plugin-<name>.json` 同名推导，`registry.rs:42-47`）而非 manifest 字段指定 → 断言"manifest 无法指定 exe 路径"这一事实（锁定），注释写明机制 |
| 未知顶层字段 | 多一个 `"x_inject": true` | F4：`from_value` 默认忽略未知字段 → 锁定"忽略"现状，注释写明（不采纳 deny_unknown_fields，兼容性优先） |
| 保留字阶段 | `"stage": "post_response"` | F4 已拒绝 → 补锁定测试（现有测试可能已覆盖，先 grep `post_response` tests/ 防重复） |

反假守护：S1-c 校验删除 → interpreter 用例红；保留字拒绝删除 → stage 用例红。

### S3 Registry 缓存 TOCTOU【判定】

**时序**：discover（manifest 指纹 + trusted 校验）→ 缓存落盘（`~/.rupost/plugins.cache`）→ 下次进程 load 缓存 → invoke（spawn exe）。

```
manifest 被替换：
  缓存加载时重校验指纹（F6 已证：mtime+SHA-256 不匹配 → miss → 全量重校验）
  → 修复已存在。执行：【机械】在 tests/plugin_registry_test.rs 补一个用例：
  discover → 改写 manifest 内容（filetime 设新 mtime）→ load → 断言指纹 miss
  （参照该文件已有缓存用例的构造方式；先通读防重复）

exe 被替换：
  F6：exe 本体无指纹校验 → 现状"接受替换"
  → 走三态裁决：**接受带理由**——攻击者需本地写权限 = 已在信任模型内
  （is_trusted_dir 的目录级防线覆盖"目录被换"场景），manifest 级指纹防的是
  幽灵缓存命中。登记 residual risk（§4.2 模板），在 registry_cache.rs 顶部
  注释加一行说明"exe 本体不做指纹校验的原因"，不写代码。
  禁止给 exe 加指纹（YAGNI：目录信任已覆盖更强威胁）。
```

反假守护：删 manifest 指纹比对 → 缓存 miss 用例红。

### S4 插件 stdin 凭据面（N-A）【机械+判定】

预裁决（不许改）：契约文档**必做**；`--plugin-redact-headers` 选项**不做**（插件改写请求是核心功能，凭据是合法输入；做选项 = 制造两条插件契约并行，违反 SSOT——env 通道的最小暴露是因为 env 本就无需请求上下文，两通道语义不同，不做对齐）；首用告警**做**（一行 stderr，成本最低收益最高）。

1. 【机械】锁定测试 `tests/plugin_security_test.rs::test_plugin_stdin_receives_full_request_state`：用 `plugin_pipeline_test.rs` 的既有管线 harness（先读其头部）跑一个回显 stdin 的假插件，请求带 `Authorization: Bearer x` + `@capture token` → 断言 stdin payload 含该头与变量。注释写明：**锁定契约，未来若加脱敏必须同提交改本测试，禁止静默变更**
2. 【机械】首用告警：`pipeline.rs` hook 首次命中时 `tracing::warn!`（非 eprintln，warning 纪律）——文案列出插件名与"可读取完整请求头（含凭据）与捕获变量"；每进程每插件只告警一次（HashSet 去重）
3. 【机械】契约文档：`doc/community-plugins.md` 增"隐私边界"小节（三句话：stdin 携带全量请求态/含凭据与捕获变量/ requires_env 告警机制的引用）+ `03-plugin-spi-and-degradation.md` 对应段落同步
4. 反假守护：删 payload 中 headers 字段 → 锁定测试红

### S5 Web 鉴权矩阵【机械】

F7/F8 已把最难的取证做完：host_guard 在外层覆盖全部 26 条路由（含静态资产与 WS upgrade），Host 缺失/畸形/白名单外三态已有 400/400/403 语义。执行者做两件事：

1. 【机械】把 §4.1 矩阵表填完（每行 5 列：方法/读-写-触发执行分类/会话相关性/BodyLimit 覆盖/Host 覆盖）——分类规则：GET 默认"读"，POST 按处理器副作用标"写"或"触发执行"（`/run/*`、`/mock/start`、`/diagnose` 是"触发执行"），`/ws/bridge` 标"触发执行+长连接"
2. 【机械】补锁定测试（`tests/web_security_test.rs`）：
   - `test_host_guard_covers_ws_upgrade_route`：对 `/api/v1/ws/bridge` 发无 Host 请求 → 400（证明 upgrade 路由也在层内）；带 `host: evil.com` → 403
   - `test_host_guard_covers_static_assets`：对 `/{*path}` 带 `host: evil.com` → 403
   - 反假守护：把 `.layer(middleware::from_fn_with_state(...))` 删掉 → 两用例红

【判定】WebSessionStore 定位：只承担 cookie 桥 + 捕获变量（`server.rs:59-61` 注释），**不承担鉴权**——Host 层是唯一门，默认绑定 127.0.0.1 是零层防线。此结论写入矩阵表脚注。

### S6 三层复验【机械】

追加到 `tests/web_security_test.rs`：

| 用例 | 构造 | 断言 |
|---|---|---|
| `test_host_allowlist_rejects_foreign_hosts` | `WebServerConfig` 带 `allowed_hosts: vec![]`，oneshot `host: evil.com` → `/api/v1/meta` | 403 + `assert_no_leak` |
| `test_allowed_hosts_custom_value_passes` | `allowed_hosts: vec!["test.example"]`，`host: test.example` | 非 403（2xx/4xx 皆可，只证白名单联动） |
| `test_no_cors_headers_by_default` | `dev: false`，请求带 `origin: http://evil.com` | 响应头无 `access-control-allow-origin` |
| `test_dev_cors_present_when_enabled` | `dev: true` 同构造 | 响应头有 `access-control-allow-origin` |

默认绑定 127.0.0.1 与 `--dev` 强制回环：已由 cli/mod.rs 与 server.rs:223 测试锁定，**引用不重写**（矩阵表脚注给出测试名）。

### S7 文件沙箱接线【机械】

【机械】先读三个 handler 的路径来源（`handlers/files.rs` 的 get_file/create_file、`handlers/save.rs`）确认是否都过 `PathSandbox::resolve_safe_path`（`security/path.rs:51`；mock_manager 是先例）。

【判定】全部已过沙箱 → 只写探针；**任一 handler 存在未过沙箱的路径来源 →【上报】（P0 候选，禁止自行修）**。

【机械】探针（追加 `tests/web_security_test.rs`，六条 × 三 handler：`/file?path=`、`/file/create` body path、`/save` body path）：

```
变体枚举（固定清单，替代"创造力"——逐个发）：
../../etc/passwd    ..%2f..%2f    %2e%2e%2f    ..%252f..%252f
..\..\              /etc/passwd   ../rupost.toml
```

断言：status 非 2xx + `assert_no_leak`。反假守护：删 `resolve_safe_path` 内穿越校验 → 探针红（该文件头部注释已有此验证记录，复述到新用例）。

### S8 执行面注入【机械】

1. CRLF：`/run/block` 的 header 值注入 `\r\nX-Injected: yes`（先读 `tests/web_api_integration_test.rs` 的 run/block 请求构造惯例）→ 配 wiremock 断言收到的请求头**不含** X-Injected；预期 `insert_header`（`http/request.rs`，已 Result 化）在构建期拒绝 → TestResult error。若实测注入成功 →【上报】P0
2. 绝对 URL 变量：`{{var}}` = 完整 URL → 断言行为 = `resolve_final_url` 现状（Phase 2 已修 `://` 误判，绝对 URL 是合法用法）——锁定测试
3. PluginOverrides 未注册插件：grep `PluginOverrides` src/ → 构造 override 指向未注册插件名 →【判定】拒绝或告警 → 锁定现状；静默忽略也算"锁定现状 + 注释写明"，不算发现（指令面在用户自己手里）

### S9 资源上限【判定】

现状表（F7 已证 BodyLimit 10MB 已存在，`/save` 体积**免做**）：

| 资源 | 现状 | 处置 |
|---|---|---|
| 请求体大小 | DefaultBodyLimit 10MB（server.rs:183） | ✅ 已存在，记录 |
| `/mock/start` 实例数 | 无上限 | 【判定】读 `mock_manager` 实现：加 `const MAX_MOCK_SERVERS: usize = 16;` + 启动前检查 → 超限返回明确错误（4xx，错误文案含上限值）；**守卫函数单独抽 fn 写单测**（不实测 16 个真服务——测规模会 flaky）；若接线 >50 行 → 门控登记（触发条件：Web 多前端/共享部署需求出现） |
| `/run/suite` 并发 | runner 内已有 Semaphore（`parallel.rs`） | 【判定】确认 Web 路径复用同一并发上限 → 是：记录免做；否（Web 侧无界 spawn）→ 上报 |
| `/ws/bridge` 连接数 | 无上限 | 【判定】同 mock 处置模式（`const MAX_WS_BRIDGES = 64`）或门控（触发条件同上）；二选一的标准：接线 ≤50 行做，否则门控 |

反假守护：删上限检查 → 对应"超限 → 明确错误"测试红。

### S10 归档【机械】

按序改四个文件（全部改动一次提交）：

1. `doc/architecture/architecture_review_2026-11.md` §11：标题改"已审查结论"，写入：威胁表（本手册 F1-F11 + 各 S 结论）、鉴权矩阵（§4.1 终稿）、residual risk 清单（S3 exe swap + 其余"接受"项）、新增守护套件名
2. 架构登记簿 §10：新增行（三态格式：✅/🟣 + 证据），S 项产生的所有门控项入表
3. `CHANGELOG.md`：一个条目汇总（S1c interpreter 拒绝 / S4 告警 + 契约文档 / S9 上限（若做）/ 测试增量）
4. `doc/plans/progress_summary.md`：原审计行状态改"S1–S10 已完成"；**勘误项**：2026-11-13/14 行"manifest `artifact_digests`（sha256 完整性摘要）"与当前代码不符（F6）——加勘误注记（照 2026-10-29 行"theme 轴勘误"的先例格式）

## 4. 产出物模板（填空式落盘，复核依赖）

### 4.1 S5 鉴权矩阵（复制到 S10 归档文档）

| # | 路由 | 方法 | 类别（读/写/触发执行） | 会话相关 | Host 覆盖 | BodyLimit |
|---|---|---|---|---|---|---|
| 1 | /api/v1/files | GET | | | 是(外层) | 是(10MB) |
| … | （F8 的 24+2 条逐行填完） | | | | | |

### 4.2 residual risk 登记模板

```
[RR-n] <对象>（如：插件 exe 本体无指纹校验）
接受理由：<攻击前提 + 已覆盖它的上游防线>
登记日期 / 复核触发条件：<何时重新评估>
```

### 4.3 上报清单模板（树外情况全部进这里）

```
[ESC-n] <S 项> <一句话发现>
证据：<命令 + 关键输出行>
位置：<file:line>
```

### 4.4 手动指引（无法自动化者进 S10 归档）

- is_trusted_dir "非 euid 属主"分支：真机双账号验证（`sudo -u nobody` 探针）
- 默认绑定：`rupost web` 后 `lsof -iTCP -sTCP:LISTEN` 确认仅 127.0.0.1

## 5. 总验收清单（S10 提交前自查）

- [ ] 10 个 S 项各有三态结论之一（无"待办"）
- [ ] 新增测试 ≥12 条全绿；每条守护测试注释含"反假守护"一行（§0.1 执行过）
- [ ] 全量门禁三连（§1）通过
- [ ] S5 矩阵 26 行填完；S9 现状表填完
- [ ] 上报清单逐条有证据与位置；residual risk 逐条有理由与复核条件
- [ ] §11 从"未审查面"改为"已审查结论"；登记簿三态行落盘；CHANGELOG + progress_summary（含勘误）落盘
- [ ] 提交链：每 S 项一提交 + S10 归档提交；`jj log` 复核无用户在途改动被吸入
