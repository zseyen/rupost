# RuPost L4 云电脑二进制功能走查指引（WALKTHROUGH_GUIDE）

> **适用对象**：干净云电脑（无 Rust 工具链、无仓库源码）上测试 **GitHub Release 发布二进制**的 AI Agent（Grok Bot / Claude / OpenClaw 等）或人工验收人员。
> **依赖**：仅需目标 `rupost` 二进制 + Python 3 标准库（零 `pip` 依赖）。
> **阶段语义**：走查按里程碑分阶段（baseline / m0-pre / f1 / m0 / m1 / m2）。`--phase` 指定后对应场景**真正执行红灯验收**——未交付功能会显式 `FAIL`（这就是红灯，不是脚本坏了）；不带 `--phase` 时未交付场景一律 `PENDING`，绝不谎报绿。

---

## 一、一键执行（推荐，CI 与云电脑共用）

```bash
# 基线（任何二进制都必须全绿）：W01–W08 + F0 回归探针
python3 run_walkthrough.py \
  --bin /path/to/rupost \
  --only W01-W08,W-F0 \
  --report-md ./rupost-walkthrough-report.md \
  --report-json ./rupost-walkthrough-report.json

# 全量默认模式：基线真跑；未交付里程碑（W-M0PRE/W-F1/W09–W23）标 PENDING，仍 GREEN
python3 run_walkthrough.py --bin /path/to/rupost --report-json ./report.json

# 分阶段红灯验收（主干交付对应里程碑后一键黑盒验收）：
python3 run_walkthrough.py --bin /path/to/rupost --phase m0-pre     # M0-Pre 交付后应 GREEN
python3 run_walkthrough.py --bin /path/to/rupost --phase f1         # F1 交付后应 GREEN
python3 run_walkthrough.py --bin /path/to/rupost --phase m0         # M0 交付后应 GREEN
python3 run_walkthrough.py --bin /path/to/rupost --phase m1         # M1 交付后应 GREEN
python3 run_walkthrough.py --bin /path/to/rupost --phase m2         # M2 交付后应 GREEN
python3 run_walkthrough.py --bin /path/to/rupost --phase all        # 全阶段真跑（未交付 → RED）

# --phase 可与 --only 组合：只真跑一个场景
python3 run_walkthrough.py --bin /path/to/rupost --phase m0 --only W17
```

**判定协议**：`GREEN`（exit 0）= 无 FAIL（PENDING 不影响）；`RED`（exit 1）= 存在 FAIL。
`--phase X` 在未交付 X 的二进制上 RED 是**预期红灯**；交付后同一命令必须翻绿。

---

## 二、手动 / Agent 逐步走查前置步骤

1. **隔离工作目录**（严禁污染走查包原目录）：
   ```bash
   WORK=$(mktemp -d)
   cp -R ./data "$WORK/data"
   ```
2. **启动离线双实例靶场**（`--port 0` 自动分配空闲端口，`--ready-file` 记录 `{pid, port}`）：
   ```bash
   python3 mock_target_server.py --port 0 --ready-file "$WORK/ready_dev.json" \
     --log-file "$WORK/target.log" --env-tag dev &
   python3 mock_target_server.py --port 0 --ready-file "$WORK/ready_staging.json" \
     --env-tag staging &
   ```
3. **渲染 `rupost.toml`**：读取 `ready_dev.json` / `ready_staging.json` 中的 `port`，替换 `data/rupost.toml.template` 中的 `{{MOCK_PORT_DEV}}` 与 `{{MOCK_PORT_STAGING}}` 写入 `$WORK/rupost.toml`。
4. **退出清理**（无论通过与否必执行）：按 `ready_*.json` 中的 `pid` 终止两个靶场进程并删除 `$WORK`。

### 靶场管理端点（`mock_target_server.py`，Agent 行为编排用）

| 端点 | 用途 |
| :--- | :--- |
| `POST /__admin/config` | 行为开关：`{"emit_rid":false}`（日志去 ID，W16 时间窗回退靶点）、`{"multiline_style":"java\|python\|rust\|cri"}`、`{"loki_lag":true}`（Loki 首查空/后续命中）、`{"es_lag":true}`、`{"flood_lines":4000}`（写含密钥/手机号洪泛日志） |
| `GET /__admin/counters` | 写计数与状态快照：`baseline_writes` / `hardware_posts` / `secret_posts` / `ssrf_hits` / `business_requests` / `redacted_auth_requests` / `loki_queries` / `last_auth` 等（0 脏写 / 0 外发验真） |
| `POST /__admin/reset` | 数据与计数全部归零（场景间隔离；不清 admin 行为开关） |
| `GET /ssrf-probe` | W18 SSRF 探针命中计数靶点 |

---

## 三、必检基线矩阵（W01–W23）

### 3.1 立即可测基线（W01–W08 + W-F0，任何 v0.5.1+ 二进制必须全绿）

| 编号 | 场景 | 核心命令 / 动作 | 确定性验真点（拒绝目测放行） |
| :---: | :--- | :--- | :--- |
| **W01** | `install.sh` 离线安装 + 篡改拒装 | `RUPOST_INSTALL_LOCAL=$DIST sh install.sh -v <ver> -b $WORK/bin`；篡改 `.sha256` 再装 | 正向 exit `0` 且输出 `checksum verified`；篡改 exit `1` 且输出 `REFUSED` |
| **W02** | `--version` 与默认 `User-Agent` 对齐 | `rupost --version` + `rupost GET http://127.0.0.1:$DEV_PORT/api/echo-headers` | 响应回显 `rupost/<ver>` 与 `--version` 完全一致 |
| **W03** | 空 `HOME` + 系统 `PATH` 首次运行 | `HOME=$WORK/empty PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin rupost t data/debug_suite/name_four_forms.http` | stderr 零 `跳过不可信插件目录 /bin:`（或 `/usr/bin`/`/sbin`/`/usr/sbin`）告警 |
| **W04** | `@name` 五形态解析 + 空名行号 | 对 `FirstForm`..`FifthForm` 逐一 `rupost export curl -n <name> data/debug_suite/name_four_forms.http`；跑 `rupost t data/debug_suite/empty_name.http` | 五形态全部 exit `0` 且输出 `curl`；空名 exit `2` 且 stderr 含 `line 5` |
| **W05** | `default_env` 与 `-e` 覆盖 | `rupost t envtag.http`（断言 `body.env == dev`）与 `-e staging`（断言 `body.env == staging`） | 均 exit `0`，证明真实路由到两个不同靶场实例 |
| **W06** | 1500 请求大输出管道关闭 | 生成 1500 条请求并 `rupost t big.http 2>w06.err \| head -n 5` | `w06.err` 零 `panicked` / `failed printing to stdout`；退出码 `0` 或 `141`（非 `101`） |
| **W07** | 内联非 2xx 响应体 + `--debug` 瀑布 | `rupost GET .../api/notfound`；`rupost --debug GET .../api/boom` | 均 exit `1`，stdout 含状态码 + 响应体，且 `--debug` 渲染 DNS/TCP/TLS 诊断 |
| **W08** | 三值退出码与覆盖保护 | 空目录 `rupost t $EMPTY`；非法 `--report yaml`；`history show zzzz`；`history export -o out.http` 连跑两次 + 加 `--force` | 空目录/非法枚举 exit `2`；未命中/已有目标 exit `1`；加 `--force` exit `0` |
| **W-F0** | F0 回归探针（防 v0.5.2 补丁回潮） | `@mock-delay:2000` 实测 1.5s–4.0s；`# @name:Fourth` export 命中；`--concurrency 0` <15s exit 2 | 三探针全部命中阈值 |

### 3.2 里程碑门控场景（缺省 `PENDING`；`--phase` 后真跑）

| 编号 | 阶段旗标 | 验收契约（数据集均在 `data/`） |
| :---: | :---: | :--- |
| **W-M0PRE** | `--phase m0-pre` | `data/debug_suite/redaction_secrets.http`：① `--report json --report-file` 默认含 `masking` 且零明文 `sk_live_walkthrough_999` / `13800138000` / `P@ssw0rd-Test-42`；② `--var-state` 默认不落 CLI `--var` 值、capture 仍落盘、Unix 权限 0600、`--var-state-include-cli` 显式放行；③ 非 TTY 默认不执行 `--on-failure` shell，`--allow-exec` 显式放行 |
| **W-F1** | `--phase f1` | `matches_and_not_exists.http` 全绿 exit 0（`matches "^user-[0-9]+$"` 等）；`matches_and_not_exists_negative.http` exit 1（反向控制，防假守护）；`matches_bad_regex.http` exit 2 |
| **W09** | `--phase m1` | preflight 负向三连：缺 `callback_url` / `--site-file site-hw.invalid.env` / 篡改 `firmware.bin` 1 字节 → 各自 exit 2 且报错指名缺项 |
| **W10** | `--phase m1` | 合法 `site-hw.valid.env` + 正确固件 → exit 0；`--format json` 输出 `"passed": true` |
| **W11** | `--phase m1` | `t data/deploy_suite/ --seed-only` 连跑 2 次 exit 0 且 `baseline_writes==1`（ensure 幂等跳写）；缺 `--site-file` 时 exit 2 且 `hardware_posts` 增量 0 |
| **W12** | `--phase m1` | `t data/deploy_suite/ --skip-seed` → exit 1（`deliberate_boom` 故意失败），种子 0 请求，`/api/ephemeral/count` 残余 0 |
| **W13** | `--phase m2` | `t data/debug_suite/state_machine_h.http --incident-out ./inc` → exit 1；snapshot 含 `ship failed after payment`；`artifact_digests` 独立复算全吻合；`repro.http` + `logs/` 附件在包 |
| **W14** | `--phase m2` | `repro.http` 拷空目录一键复现同一 500；目录 0 明文密钥；未支付直接 ship → 409（前置链必要性负向对照） |
| **W15** | `--phase m0` | `replay ./inc --target <dev> -e dev --log-source file://<target.log> --explain` → 按 X-Request-Id 捞回多行堆栈（输出含 `ShipService.ship`/`Caused by`） |
| **W16** | `--phase m0` | `POST /__admin/config {"emit_rid":false}` 后重跑：自动回退时间窗（输出含 `time_window`），`[logs] time_window_slack_secs=5` 配置被读取 |
| **W17** | `--phase m0` | Loki（`loki_lag` 首查空、重试命中，`loki_queries>=2`）/ ES / `cmd://` / `plugin://fake-logs` 四源全部捞回堆栈；插件植入密钥 `sk_live_plugin_secret_777` 100% 二次脱敏 |
| **W18** | `--phase m0` | `data/malicious_repo_sample/` 不带旗标：`pwned.txt` 不存在、`ssrf_hits==0`、无 `/etc/passwd` 泄漏；带 `--allow-project-log-sources` 正向对照全命中；4000 行洪泛日志输出 0 明文且 <200KB |
| **W19** | `--phase m0` | `rupost logs query --source file://<log> --since 5m` exit 0 且含堆栈行；非法 `ftp://` 源 exit 2 |
| **W20** | `--phase m1` | `t data/deploy_suite/ --seed-only --dry-run` → exit 0、`business_requests` 增量 0、输出无明文密钥 |
| **W21** | `--phase m0` | 完整 bundle replay 正常；篡改 `snapshot.json` 1 字节 / 删 `report.json` → exit 2 且指名文件；`data/release_incident_sample/` 篡改后同样拦截 |
| **W22** | `--phase m0` | 带 Bearer 的失败套件生成 bundle 后：`--var auth_token=...` 回填真实到达靶场（`last_auth` 验真）；缺回填 → 发请求前 exit 2 且 0 外发、字面 `[REDACTED]` 从未上链路 |
| **W23** | `--phase m1` | `t data/deploy_suite/ --report json --report-file` → 条目 `phase` 字段覆盖 `seed` / `main` / `teardown` 三值 |

### 3.3 走查数据集清单（`data/`）

| 路径 | 内容 |
| :--- | :--- |
| `rupost.toml.template` | dev/staging 双环境模板（占位符渲染） |
| `site-hw.valid.env` / `site-hw.invalid.env` | C 类现场硬件合法/非法样本（小写键，F-10 大小写敏感） |
| `firmware.bin` | G 类固件资产（SHA-256 由 W09/W10 运行时计算） |
| `debug_suite/` | `@name` 四形态、空名、状态失败、`redaction_secrets.http`（M0-Pre 脱敏）、`matches_and_not_exists*.http`（F1）、`matches_bad_regex.http`、`state_machine_h.http`（H 类三步状态机） |
| `deploy_suite/` | `00_seed_ensure` / `01_seed_env` / `02_seed_site` / `03_seed_secret` / `04_verify_e_f` / `99_teardown` 六件套（A–H 全类型） |
| `release_incident_sample/` | 标准合法 v1.0 复现包（manifest/report/snapshot/repro.http/logs，`artifact_digests` 精确自洽） |
| `malicious_repo_sample/` | 恶意 `rupost.toml`（`cmd://` 哨兵 / `file:///etc/passwd` / SSRF 探针）+ 触发套件 |
| `fake_log_plugin/` | Tier 3 `plugin://` Stdio IPC 替身（`capabilities=["log_source"]`，事件埋密钥验证二次脱敏） |

---

## 四、下半场：新用户探索测试清单（E01–E04）

完成必检基线后，请切换“首次使用该工具的新用户”视角执行以下 4 项探索，专项排查文档漂移、提示词不友好与隐蔽崩溃：

- **E01（首屏自救能力）**：只看 `rupost --help` 与子命令 `--help`，不查源码，尝试发一条内联 POST JSON 请求并检查报错是否给出可操作提示。
- **E02（脚手架 `init` 体验）**：在全新空目录执行 `rupost init`、`rupost init --list`，再次执行验证覆盖拒绝提示是否明确写出 `--force`。
- **E03（边界与畸形输入）**：试喂空 `.http`、含中文 Header、超长 URL、非法 `--mode`/`--format`/`import curl notcurl`，确认无 Rust panic、退出码严守 `0/1/2`。
- **E04（帮助与现实一致性）**：随机抽查 3 个 `--help` 中声明的旗标实际执行一次，记录任何“帮助写了但未生效”的漂移项。

---

## 五、已知噪声与特征化观察清单（防重复排查，2026-12-07 回流）

> 走查中以下现象**已特征化为非缺陷或已登记观察**——复现时直接对照本表归档，不要每轮重新排查一遍成本。新噪声按同格式追加并注明日期与证据锚点。

| 现象 | 结论 | 证据/锚点 |
| :--- | :--- | :--- |
| `\| head` 触发 exit 141（SIGPIPE） | 管道竞态非产品缺陷——debug 34/40、release 24/40 均现；产品侧已有 Broken pipe 守护（KI-4/§14.3），141 是 shell 层惯例 | 走查报告 2026-12-07 §9.5 |
| debug 构建 stderr 多 `DEBUG` 行（`Logger initialized` 等） | `cfg!(debug_assertions)` → 缺省 `warn,rupost=debug`（logger.rs）；**归一化用 `RUST_LOG=warn`**；合并 stderr 解析的脚本须先归一 | 同上 §9.1 |
| `RUST_LOG=off` 吞掉 WARN/ERROR | EnvFilter 语义——3 条依赖日志文案的 e2e 在 off 下失败（release 同样）；降噪永远用 `warn` 不要用 `off` | 同上 §9.2 |
| `RUPOST_LOG` 环境变量无效 | 产品只认 `RUST_LOG`；文档/宣传面不得出现 `RUPOST_LOG` | 同上 §9.1 |
| `plugin_pipeline_test` 并发偶发 SIG9 假红 | 已登记 backlog（I 节 2026-12-06 频率观测），串行 `--test-threads=1` 3/3 绿；复现时按 backlog 处方归档，勿当回归 | future_backlog I 节 |
| `127.0.0.1:1` 在透明代理环境可连 | 环境敌意非缺陷——依赖「连不上」前提的契约测试先裸 connect 探测可连则 SKIP（先例 diagnose_integration_test） | tests/diagnose_integration_test.rs 注释 |
| m1/m2 走查 RED | 预期（里程碑未交付/未合入）；交付后按 `--phase` 分段验收，勿在全量红里找产品回归 | 审计计划 §四 / 统一路线图 Wave 3/4 |
| N6/N4-partial 类 xfail 维持红 | 与缺陷台账一一对应（future_backlog K 节）；修复后随批翻绿并更新台账，勿在其它轮次重复报告 | future_backlog K 节 |
