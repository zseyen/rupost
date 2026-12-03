# 03 - 全层级测试方案与云电脑二进制走查规约

- **状态**：`Accepted`（严格遵循“先建测试、后开发”，Phase 0 落盘执行）
- **日期**：2026-12-03
- **关联文档**：[总纲](./README.md) · [产品 PRD](./01-prd-and-user-stories.md) · [技术选型与架构](./02-architecture-and-tech-choices.md) · [执行计划](./04-mvp-execution-plan.md) · [testing_guide.md](../../guides/testing_guide.md)
- **事实源分工**：本文件为**全层级测试策略（L1 单元 / L2-L3 端到端 / L4 云电脑二进制走查）、A–H 八类数据测试矩阵与反假守护变异规则的唯一事实来源**。

---

## 一、四层测试金字塔总览

| 层级 | 测试形态 | 承载位置 | 执行前提 | 核心职责 |
| :--- | :--- | :--- | :--- | :--- |
| **L1** | 单元测试（表驱动纯函数） | `src/logs/`, `src/preflight/`, `src/parser/`, `src/runner/`, `src/history/` | `cargo test --lib` / `--bin rupost`（毫秒级、零网络） | 锁定解析、多行归组、两级过滤、安全白名单、阶段状态机与向后兼容 |
| **L2** | 集成测试（本地 Test Double） | `tests/log_correlator_test.rs`<br>`tests/log_sources_adapter_test.rs`<br>`tests/preflight_and_seed_test.rs` | `wiremock` / `tempdir` / 临时脚本替身（三平台 CI 全跑） | 验证文件轮转、Loki/ES HTTP、CLI 预设注入拒绝、超时强杀、A–H 八类 HTTP 初始化全路径 |
| **L3** | 二进制契约与异构黑盒 E2E | `tests/e2e_debug_deploy_release_loop_test.rs`<br>`tests_e2e/`（Python pytest 复用 `walkthrough/` 靶场与数据） | `Command::cargo_bin` + `RUPOST_BIN`（CI `e2e-pytest` 测 Release 产物） | 独立复算 SHA-256、独立扫 0 明文凭据、校验 0600 权限、`JsonTestReport` `masking` 标识与 0/1/2/141 退出码 |
| **L4** | **云电脑二进制功能走查包** | `tests_e2e/walkthrough/`（可独立打包 `.tar.gz`） | **零 Rust / 零源码**，仅需 Release 二进制 + Python 3 标准库 | 面向干净云电脑（Linux/macOS/Windows）人工或 Agent 实测发布软件，产出验收报告 |

---

## 二、L1 单元测试清单（表驱动 + 反假守护）

| 模块 | 测试函数 | 覆盖边界 | 反假守护（删实现必红点） |
| :--- | :--- | :--- | :--- |
| `logs/types.rs` | `test_parse_log_source_uri_table` | `file://`（含 Windows `C:/` 与 UNC）/`http(s)://`/`docker://`/`compose://`/`k8s://`/`cmd://`/`plugin://` 合法与畸形 URI | 删 scheme 分发臂 → 未知源报错 |
| `logs/trust.rs` | `test_cli_preset_identifier_whitelist_rejects_injection` | 容器名/ns/selector 合法字符通过；`;`/`\|`/`&`/`$(...)`/反引号/`..`/换行全拒 | 删白名单正则 → 注入样本未报错变红 |
| `logs/trust.rs` | `test_http_log_source_rejects_plaintext_token` | `token = "sk_..."` 明文直接配置报错；`token_env = "LOKI_TOKEN"` 放行 | 删明文拒收检查 → 放行明文变红 |
| `logs/correlate.rs` | `test_multiline_grouping_java_python_rust_and_cri` | Java `at`/`Caused by:`、Python `Traceback`、Rust `stack backtrace:`、**CRI 逐行带时间戳缩进续行**归组；120 行单事件硬上限 | 删 CRI/缩进续行判定 → 堆栈被拆散变红 |
| `logs/correlate.rs` | `test_two_stage_filter_exact_then_time_window` | 有 ID 走 `ExactCorrelationId`；0 命中自动回退 `TimeWindowPath`（默认 `slack=2`；可注入 `time_window_slack_secs=0/5` 验证边界）；窗外日志排除；无命中返回 `NoMatch` | 删回退、忽略配置或边界算错 → 0 结果/窗外混入/改 slack 无效变红 |
| `logs` 配置解析 | `test_time_window_slack_secs_config_priority` | 缺省=2；项目/`~/.rupost/logs.toml` 覆盖生效；越界（如 `-1`/`301`）配置期 exit 2；**M0 无 CLI**（P1 再测 CLI>配置） | 写死魔法数 2 忽略配置 → 改 toml 不生效变红 |
| `history` 落盘 | `test_history_mode_session_plaintext_default_and_redacted` | 默认 `session_plaintext` 保留可复用值 + `masking` 标识；`mode=redacted` 零明文凭据；Linux/mac 断言 `0600`；Windows 跳过 POSIX mode 或断言 owner-only 尽力路径 | 默认改 redacted 或明文漏进 redacted → 变红 |
| `logs/correlate.rs` | `test_redact_strip_ansi_pii_and_hard_caps` | `Bearer`/`password=` + 手机号/邮箱 `mask_pii` 脱敏、CSI/OSC ANSI 剥离、200 行/64KiB 截断与 `truncated=true` | 删脱敏/PII 或截断 → 明文泄露或超限变红 |
| `logs/sources/cli_preset.rs` | `test_docker_compose_k8s_argv_no_shell` | 锁定纯 `argv` 数组与动态计算 `--since {N}s`（绝不出现 `sh`/`-c`/`cmd`） | 改为 shell 拼接 → `argv[0]` 断言变红 |
| `logs/sources/cmd.rs` | `test_cmd_placeholder_substitution_cross_platform` | `{request_id}`/`{trace_id}`/`{since_secs}` 替换进独立 `argv` 元素（Windows/Unix 同构） | 删占位替换 → 透传字面 `{request_id}` 变红 |
| `preflight/mod.rs` | `test_preflight_var_regex_file_sha256_and_bom_rules` | B/C/D/G 四类规则、`[preflight.env.*]`、`PreflightReport` JSON 脱敏、Windows `.env` BOM/CRLF、近似大小写诊断提示（`DEVICE_SN` vs `device_sn`） | 删正则/摘要/BOM 或大小写提示 → 断言变红 |
| `parser/metadata.rs` | `test_parse_seed_directive_and_static_checks` | `# @seed`（默认 Env）、`ensure [<probe-url>]`（POST 缺探测 URL 报错）；`@seed`+`@teardown` 冲突；seed 引用非 seed `@capture` 静态拒绝 | 删冲突或静态检查 → 歧义块未报错变红 |
| `runner/on_failure.rs` | `test_extract_trace_id_and_correlation_split` | 锁定 `on_failure::extract_trace_id` 原顺序不变；独立 `trace_id`/`request_id` 提取优先级及插件前注入先后 | 改优先级或注入顺序 → 断言变红 |
| `history/incident.rs` | `test_incident_manifest_v1_compat_and_digest_verify` | v0.5.0 旧 `manifest.json` 反序列化成功；`open_incident_bundle` 遇文件篡改/缺件返回 `IncidentBundleError`（exit 2） | 缺 `serde(default)` 或删 digest 校验 → 变红 |
| `logs/mod.rs` | `test_parallel_fetch_budget_atomic_cap` | 多并发任务同时失败竞争抓取预算时，`AtomicUsize` 严格封顶不超抓（默认 5 条） | 改非原子计数器或删预算门 → 超抓变红 |
| `platform/process.rs` | `test_subprocess_env_whitelist_isolation` | 子进程 `env_clear()` 后仅保留白名单变量 + `RUPOST_*` + 配置 `pass_env`，父进程 `AWS_SECRET_ACCESS_KEY` 不可见 | 删 `env_clear` → 子进程读到父密钥变红 |

---

## 三、按 A–H 八类数据组织的端到端测试矩阵（L2 / L3）

每一类数据均锁定「**正向写入 → 拦截防错 → 重复幂等 → 安全脱敏 → 清理留痕**」全生命周期契约：

| 数据类别 | 自动化套件与核心测试用例 | 断言与反假守护红线 |
| :--- | :--- | :--- |
| **A · 静态基线** | `preflight_and_seed_test::test_seed_ensure_skips_existing_and_backfills_missing` | 靶场返回 200 → 写接口收到 **0 次**请求；返回 404 → 补写 **1 次**；连跑 2 次幂等均 exit 0 |
| **B · 环境配置** | `preflight_and_seed_test::test_seed_env_upsert_and_readback_across_envs` | 缺必选环境键 → `preflight` **exit 2**；切换 `-e dev`/`-e staging` 写入不同配置并 `GET` 回读比对生效；重复运行幂等 |
| **C · 硬件 / 现场绑定** | `preflight_and_seed_test::test_site_hardware_preflight_and_forced_strict_vars` | 非法 IP/缺 `device_sn` → `preflight` **exit 2**；上下文仅有 `DEVICE_SN` 时须带近似大小写诊断提示；跳过预检直接跑 `@seed site` 缺变量 → **预渲染拦截（mock 收到 0 请求，exit 2）**；补齐 `--site-file` → 写入并回验在线 |
| **D · 凭据 / 密钥 / 证书** | `preflight_and_seed_test::test_secret_seed_zero_plaintext_in_all_artifacts`<br>`tests_e2e/test_lifecycle_blackbox.py::test_zero_secret_leak` | 注入 `sk_live_walkthrough_999` → 不回读明文，仅验脱敏/探活；Python 异构扫描 `manifest`/`report`/`snapshot`/`logs`/`repro.http` → **0 命中**；过期/临期 TLS 证书被 `preflight` 拦截；`var-state` 权限 `0600` |
| **E · 拓扑与动态绑定** | `preflight_and_seed_test::test_seed_captures_and_cookies_broadcast_to_parallel_workers` | 文件 1 `@seed` 建租户 `@capture tenant_id` + 获 Cookie → `--mode parallel` 文件 2/3 同时成功读到 `{{tenant_id}}`；文件 1 失败 → 主测试 **0 请求发出（熔断）** |
| **F · 验收临时夹具** | `preflight_and_seed_test::test_ephemeral_fixture_cleaned_by_teardown_even_on_failure` | 主测试创建 `rupost_smoke_` 记录并触发断言失败 → `@teardown` 必然执行删除 → 结束查靶场残余数为 **0** |
| **G · 大体积二进制 / 文件** | `preflight_and_seed_test::test_binary_asset_preflight_sha256_and_snapshot_cap` | 篡改 `firmware.bin` 1 字节 → `preflight` **exit 2**；正确哈希 → exit 0；超限响应体入快照截断 + SHA-256 摘要保留不 OOM |
| **H · 时效 / 状态机数据** | `e2e_debug_deploy_release_loop_test::test_state_machine_repro_http_standalone` | 靶场要求 `DRAFT → PAID → SHIP(500)` 状态推进；`--incident-out` 生成的 `repro.http` 保留前置推进链，拷到空目录运行一次复现 500（丢前置链则报 400 非 500） |

### 日志源专项 L2/L3 自动化测试（`tests/log_correlator_test.rs` + `tests/log_sources_adapter_test.rs` + `tests/e2e_debug_deploy_release_loop_test.rs`）
1. `test_file_source_tail_rotated_and_non_utf8_bytes`：大文件尾部读取 + `.log.1` 轮转补读 + 夹杂非法 UTF-8 字节不崩溃；
2. `test_http_source_loki_es_custom_and_flush_lag_retry`：`wiremock` 首次返回空、第二次返回命中（验证 `wait_ms` 退避重试）；Loki 二维数组与 ES `_source` 双格式提取；
3. `test_cmd_and_plugin_timeout_pg_kill_and_2mb_flood_cap`：`sleep 30` 超时在 10s 内确定性回收无僵尸进程；5MB 输出流在 2MB 截断；
4. `test_project_toml_log_source_blocked_without_flag_sentinel`：恶意 `rupost.toml` 带 `cmd://`、`file:///etc/passwd`、`http://127.0.0.1`（SSRF 替身），不传 `--allow-project-log-sources` 时**哨兵文件绝不存在且 0 读/0 请求**；传旗标后放行；
5. `test_replay_per_entry_isolation_redacted_refill_and_budget`：10 条请求 7 条失败时，验证 `-e dev` 优先按 `redacted_var_hints` 回填 `[REDACTED]`（缺凭据发请求前 **exit 2** 且前置依赖条目报错引导改用 `repro.http`）、每条独立 `X-Request-Id` 与默认前 5 条预算上限；
6. `test_log_source_error_never_masks_original_exit_code_1`：运行期日志源不可达/命令失败仅产生 `LogFetchStatus::SourceError` + warning，原测试/重放 exit 1 保持不变；
7. `test_test_command_log_collect_and_incident_logs_binding`：`rupost t --log-source ... --incident-out ./inc` 失败时同屏渲染堆栈并将 `logs/<file_seq>-<req_seq>-<src>.log` 与 `LogArtifact` 写入包内；
8. `test_security_redaction_hardening_s2_to_s5_and_g14`：验证 `JsonTestReport` 携带 `masking` 标识且应用项目 `@sensitive`、`redact_url_audited` 模板 URL 降级脱敏、非 UTF-8 敏感 Header 强制 `[REDACTED]`，以及 `rupost-ai` 出网前 0 明文凭据/PII（G14）。
9. `test_trace_inject_gating_q1a`：**无** `--log-source`/`--incident-out` 的普通 `rupost t` 不得改写请求头；开启任一旗标后注入，且 `--no-trace-inject` 可关；带 `@sign` 插件时注入发生在签名前（抓 Mock 收到的头断言）。
10. `test_only_with_deps_runs_seed_barrier`：`--only <main>` 默认跳过 `@seed`；加 `--with-deps` 时先跑相关 `@seed` 再跑选中主请求；与 `--skip-seed` 互斥语义表驱动锁定。
11. `test_incident_out_all_green_creates_nothing`：全绿 + `--incident-out ./inc` → 目录不存在 + stderr 含既有提示；失败时才创建且 `artifacts` 仍为 3 元素。
12. `test_incident_out_without_log_source_still_emits_repro`：失败 + `--incident-out` 且无 `--log-source` → 有 `repro.http`、无 `logs/`、`log_artifacts` 为空、digest 仍完整。

---

## 四、L4 云电脑 Agent 通用功能走查体系（发布软件实测包）

专门用于在**无 Rust 工具链、无仓库源码的干净云电脑（Linux / macOS / Windows）**上，以**真实下载的 GitHub Release 发布二进制**驱动 **Grok Bot 或任意 AI Agent（以及人工）** 执行全功能验收。

### 4.1 独立走查包物理结构（`tests_e2e/walkthrough/`）

```text
tests_e2e/walkthrough/
├── AGENT_PROMPT.md               # 通用 Agent 任务契约（平台无关：强制临时目录隔离、靶场启停、防幻觉证据报告模板、双轨执行流程）
├── WALKTHROUGH_GUIDE.md          # 步骤化测试指引（含每条场景命令、预期退出码与防“目测放行”的确定性单行校验命令）
├── run_walkthrough.py            # 可选一键编排入口（CI/Agent 共用；内部仍按 GUIDE 逐步调用 rupost + 单行验真；缺省平台能力标 SKIP）
├── mock_target_server.py         # 零依赖离线靶场（支持 --port 0 --ready-file 自动分配端口与进程清理）：业务接口 + A-H 八类数据 + 故障注入 + X-Request-Id 多行日志 + 模拟 Loki/ES
└── data/
    ├── rupost.toml               # 含 default_env / [environments.dev] / [environments.staging] / [preflight] / [logs.sources.*]
    ├── site-hw.valid.env         # 合法现场硬件清单（device_sn / nic_ip / camera_rtsp）
    ├── site-hw.invalid.env       # 非法硬件格式样本（触发 preflight exit 2）
    ├── firmware.bin              # G 类固件资产校验样本（配预置 SHA-256）
    ├── deploy_suite/             # 00_seed_ensure.http / 01_seed_env.http / 02_seed_site.http / 03_seed_secret.http / 04_verify_e_f.http / 99_teardown.http
    ├── debug_suite/              # @name 四形态 / 4xx-5xx / H 类状态机 / --var-state / 大输出管道样本
    ├── release_incident_sample/  # 预置发布故障复现包（供直接验证开发机 replay + 取日志）
    ├── malicious_repo_sample/    # 含恶意 cmd:// / file:// / http:// 的 rupost.toml（验证默认拒执防 RCE/SSRF）
    └── fake_log_plugin/          # 跨平台本地插件替身（验证 Tier 3 plugin://）
```

### 4.2 云电脑 23 场景走查矩阵（W01–W23）

| 阶段模块 | 编号 | 走查场景 | 预期退出码与核心验真点 | 可用时机 |
| :--- | :---: | :--- | :--- | :---: |
| **M1 · 安装与发布完整性** | W01 | `install.sh` 离线安装 + `.sha256` 篡改拒装 | 正向 exit 0；篡改 `REFUSED` exit 1 | **立即可测（v0.5.1）** |
| | W02 | `--version` 与默认 `User-Agent` 版本对齐 | 均精确匹配发布版本号 | **立即可测（v0.5.1）** |
| | W03 | 全新空 `HOME` 首次运行系统目录告警检查 | stderr 零 `/bin` 不可信告警噪声 | **立即可测（v0.5.1）** |
| **M2 · 历史 KI 回归防复发** | W04 | `@name` 四形态解析 + `--only` / `export -n` | 四形态全部命中；空名 exit 2 | **立即可测（v0.5.1）** |
| | W05 | `rupost.toml` `default_env` 全线生效与 `-e` 覆盖 | 默认进 dev，`-e staging` 覆盖 | **立即可测（v0.5.1）** |
| | W06 | 1500 请求大输出 `\| head -n 5` 管道关闭 | 零 Rust panic 回溯，非 101 | **立即可测（v0.5.1）** |
| | W07 | 内联 404/500 响应体打印 + `--debug` 网络瀑布 | 打印状态行+响应体+瀑布，exit 1 | **立即可测（v0.5.1）** |
| | W08 | 三值退出码与覆盖保护（空扫描/非法枚举/未命中/`--force`） | 空扫描/非法枚举 exit 2；未命中/已有目标 exit 1；加 `--force` exit 0 | **立即可测（v0.5.1）** |
| **M3 · 部署预检与 A–G 数据** | W09 | `preflight` 负向全测（缺 B 环境键 / 非法 C 硬件 IP / 篡改 G 固件 SHA-256） | 精准列出全部缺项，**exit 2** | M1 交付后绿 |
| | W10 | 补齐 `site-hw.valid.env` 与正确 `firmware.bin` 跑 `preflight` | 全部绿灯，**exit 0** | M1 交付后绿 |
| | W11 | `--seed-only` 连跑两次验证 A(`ensure`) / B(`env`回读) / C(`site`防脏写) / D(`secret`0明文) / E(并行广播) | 缺 site-file 时 C 类 0 脏请求；合法连跑 2 次幂等 exit 0 | M1 交付后绿 |
| | W12 | `--skip-seed` 业务验收（含故意失败）+ F 类 `@teardown` 清理 | 靶场残余测试数据为 **0** | M1 交付后绿 |
| **M4 · 调试最小复现（含 H 类）** | W13 | 触发 H 类三步状态机 500 故障并 `--incident-out ./inc` | 生成 `manifest/report/snapshot/logs/repro.http`，全部 SHA-256 验真通过 | M2 交付后绿 |
| | W14 | 将 `./inc` 拷至全新空目录跑 `rupost t ./inc/repro.http -e dev` | 1 条命令复现同一 500；全目录 0 明文 D 类密钥 | M2 交付后绿 |
| **M5 · 发布回流与全日志源** | W15 | `replay ./inc --target <dev> --log-source file://... --explain` | 按 `X-Request-Id` 精确捞出完整多行堆栈并注入 `--explain` | M0 交付后绿 |
| | W16 | 关闭靶场 ID 日志输出重跑（默认 slack=2；可选改 `time_window_slack_secs` 验证配置生效） | 自动回退时间窗并标注 `TimeWindowPath`；改配置后边界随之变化 | M0 交付后绿 |
| | W17 | 走查 `http://`（模拟 Loki & ES 含延迟重试）、`cmd://`、`plugin://`（装了 Docker/K8s 则增测真机，否则显式标 `SKIP (env)`） | 三层日志源全部成功拉回脱敏堆栈；日志源报错不掩盖 exit 1 | M0 交付后绿 |
| **M6 · 安全与边界兜底** | W18 | 恶意 `rupost.toml` `cmd://`/`file://`/`http://` 拒执 + 1MB 含密钥与手机号日志洪泛 | 哨兵文件不存在、0 文件/SSRF 外发；密钥与 PII 100% 脱敏；输出 ≤64KB/200 行 | M0 交付后绿 |
| **M7 · 走查增补（06 号）** | W19 | `rupost logs query --source ... --since 5m` 独立自检（待 Q10） | 不依赖失败直接输出脱敏日志；配置错 exit 2 | M0 交付后绿 |
| | W20 | `rupost t deploy/ --site-file site-hw.valid.env --seed-only --dry-run`（待 Q10） | 打印脱敏请求，靶场收到 **0 请求**，exit 0 | M1 交付后绿 |
| | W21 | 篡改 `./inc/snapshot.json` 1 字节或删文件后执行 `rupost replay ./inc` | `open_incident_bundle` 拦截并指明文件名，**exit 2** | M0/M2 绿 |
| | W22 | 脱敏复现包 `replay ./inc -e dev` 回填成功；省略 `-e` 时遇 `[REDACTED]` | 有 `-e dev` 正常重放；省略 `-e` 在发请求前 **exit 2** | M0/M2 绿 |
| | W23 | `rupost t deploy/ --report json` 验证 `phase` 字段 | JSON 清晰区分 `seed` / `main` / `teardown` 阶段 | M1 交付后绿 |

### 4.3 Agent 双轨走查机制与 CI 复用防腐烂
* **上半场（必检基线 W01–W23）**：AI Agent（Grok Bot 或其他任意 Agent）按 `AGENT_PROMPT.md` 先拷贝 `data/` 至 `mktemp -d` 隔离工作目录，启动 `mock_target_server.py --port 0 --ready-file ...`，严格对照 `WALKTHROUGH_GUIDE.md` 逐项执行并运行确定性单行校验命令，报告中**必须附实际命令、实测退出码与原始输出摘录**。
* **下半场（探索测试 E01–E04）**：AI Agent 切换“首次使用该工具的新用户”视角，试跑 `--help`、内联请求、`init`/`mock`、报错可读性与边界输入，专项排查**文档漂移、提示词不友好、隐蔽 Crash**，合并输出结构化验收报告，最后按 `ready-file` 中的 `pid` 清理靶场进程。
* **CI 常态化防腐烂（同一套靶场与数据 SSOT）**：`tests_e2e/` 保留轻量化 `pytest` 用例直接复用 `walkthrough/mock_target_server.py` 与 `walkthrough/data/`，接入 `ci.yml` `e2e-pytest` Job 每次 PR 零成本自动验证，彻底消灭「文档测试指引随版本腐烂」的历史顽疾。
