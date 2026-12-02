# v0.5.0 外部实测问题批修方案（KI-1~KI-18）

> **状态**：Done（2026-12-02 执行完毕，随本工作副本提交）。
> **来源**：外部用户按 README/quickstart 全场景走查的三份报告——问题清单 18 项（3×P0 安装链 + 7×P1 + 8×P2）、16 场景测试指引、真实用户模拟报告（附 xfail 可复现套件）。
> **台账**：[progress_summary.md](progress_summary.md) 进度表「v0.5.0 外部实测问题批修」行；变更明细见 [CHANGELOG](../../CHANGELOG.md) `[Unreleased]`。

## 0. 范围裁决

- **KI-16 / KI-18**（仓库引用 `zsyzzx`→`zseyen`、Release `.sha256` sidecar）已由 2026-11-30 发布批预先修复（`b035dfb2` / release.yml `upload-checksums` job），本批不重复动作，仅补 README 一键命令的**失败传播**形态。
- **KI-14 / KI-15** 定性为文档缺口：`--var-state` 落盘范围写明即可，不改持久化行为；`matches` 运算符按「文档向实现对齐」处理（正则匹配属新特性，不进本批）。
- 其余 14 项全部代码/脚本侧修复，每项带守护测试或实机冒烟证据。

## 1. 修复方案（按问题簇）

### 簇 A：安装链（P0）

| KI | 方案 | 位置 |
| :--- | :--- | :--- |
| KI-17 | `fetch()` 远程分支补拼 `$BASE/v$VERSION/$1`（与 HEAD 探测同源；`BASE` 上提为全局变量，删除后置重复赋值） | `install.sh` |
| KI-16（残留） | README 一键命令改「先下载后执行」——`sh <(curl …)` 进程替换在 curl 404 时仍以空脚本 exit 0，伪装安装成功 | `README.md` |

验证：`sh -n` 语法检查；远程语义靠 11-30 followup 清单的在线冒烟（待写权限）覆盖。

### 簇 B：文档-实现漂移（KI-1/1c、KI-2、KI-3）

| KI | 方案 | 位置 | 守护 |
| :--- | :--- | :--- | :--- |
| KI-1/1c | `parse_metadata` 无空格时按 `=` 二次切分、指令尾 `:` 剥除；`parse_name` 剥 `=`/`:` 前缀，空名显式报错（不再静默 `name: null`） | `src/parser/metadata.rs` | 五形态 + 空名报错表驱动单测 |
| KI-2 | `VariableConfig` 新增顶层 `default_env` 字段（serde default 零破坏）；`build_context` 在未显式指定环境时回退（显式 `-e` 永远优先）——回退放 `build_context` 而非 `load_context`，SSOT 一处生效（test/内联/export/TUI 全走它） | `src/variable/{types,config}.rs` | fallback / 显式覆盖 / 旧 toml 三态单测 |
| KI-3 | 内联路径渲染诊断：`diagnose_report` 优先、否则 `print_timing_waterfall`（自 `TestReporter::print_timing` 抽出为公共自由函数，与批量终端报告共用） | `src/reporter.rs`, `src/cli/runner.rs` | 实机冒烟（`--debug` 出 `Network Diagnostics`） |

### 簇 C：退出码契约补全（KI-4~KI-9）

| KI | 方案 | 位置 | 守护 |
| :--- | :--- | :--- | :--- |
| KI-4 | `rupost::install_broken_pipe_guard()` panic 钩子：管道关闭类 panic（Unix `Broken pipe` / Windows `pipe is being closed`）→ SIGPIPE 惯例 exit 141 静默，其余 panic 不受影响；JSON 报告路径本就走 `Result` 错误链（单行 `[ERROR]` + exit 1） | `src/{lib,main}.rs` | 实机冒烟：1500 请求大输出双模式管道 `head`，无 panic 文案、退出码非 101 |
| KI-5 | 内联失败同样打印状态行与响应体（`result.response` 不再仅在 success 分支消费）；「非 2xx 视为失败」只体现在退出码 | `src/cli/runner.rs` | 实机冒烟（404 → `HTTP 404 Not Found` + body + exit 1） |
| KI-6 | 空扫描（路径存在但无 `.http`/`.md`）→ exit 2；裁决放 CLI dispatch 层（`run_test_suite` 领域语义不变，Web 等调用方不受影响） | `src/cli/dispatch.rs` | `run_exit_code_test` 契约更新（原锁定 exit 0，副作用断言保留） |
| KI-7 | `--mode`/`--report` 非法值显式拒绝 exit 2（与既有 `--timing` 校验同流同措辞） | `src/cli/dispatch.rs` | 实机冒烟（exit 2） |
| KI-8 | `history show` 未命中（空库/越界/短 ID 无匹配）→ `NotFound` 错误非 0 | `src/history/printer.rs` | `history_cli_test` 三分支断言更新 |
| KI-9 | `export` 过滤未命中 → `NotFound` 非零 | `src/exporter/mod.rs` | 实机冒烟（`-n Nope` exit 1 / `-n GetUser` exit 0） |

### 簇 D：覆盖契约统一（KI-10）

`generate` / `history export` 补 `--force`，目标已存在默认拒绝（新 `FileExists` 变体，文案与 `export -o` 一致）。连带修复两处既有消费方：`history_cli_test` 同文件多次导出补 `--force`；`verify_features.sh` mktemp **预创建**的占位路径补 `--force`（这是本契约首抓的真实误伤，恰好证明拒绝语义在工作）。

### 簇 E：体验与文档收尾（KI-11~KI-15）

| KI | 方案 | 位置 |
| :--- | :--- | :--- |
| KI-11 | 默认 UA `concat!("rupost/", env!("CARGO_PKG_VERSION"))`；测试改动态断言 | `src/http/client.rs`, `tests/user_agent_test.rs` |
| KI-12 | `suggestion()` 按消息上下文分流：「目标已存在」给换路径/删除处方，不附沙箱策略文案 | `src/error.rs` + 单测 |
| KI-13 | `is_system_plugin_root`（六系统目录按字面路径 + usrmerge symlink 解析后真实路径双重判定）：不可信告警对系统目录静默，其余目录维持告警不降级 | `src/plugin/registry.rs` + 单测 |
| KI-14 | quickstart 写明 `--var-state` 落盘全部键值（含 `--var` 显式值与捕获凭据，0600） | `doc/guides/quickstart.md` |
| KI-15 | 架构文档断言运算符对齐实现（删未实现的 `matches`，写明 `contains` 仅字符串） | `doc/architecture/features/batch_and_workflow.md` |

## 2. 守护与棘轮约束

- `RupostError::Other` 棘轮（登记簿 N1）禁止净增——本批新增未命中/覆盖两类语义改走新结构化变体 `NotFound` / `FileExists`（Other 计数维持基线 59）。
- fitness 依赖边登记簿：`generator → error` 边未登记，generator 侧经 crate 根 `pub use`（`crate::RupostError`）引用，不产生新文本边。
- 新增/更新守护：`metadata.rs` 表驱动 ×3、`config.rs` default_env 三态、`error.rs` 处方分流、`registry.rs` 系统目录判定；`history_cli` / `run_exit_code` / `user_agent` 三套既有测试按新契约更新。

## 3. 回归门禁（全绿）

| 层 | 结果 |
| :--- | :--- |
| `cargo test --workspace` | **84 套件 1397 通过 0 失败**（基线 1392 + 净增 5） |
| `tests/verify_features.sh` | 双跑绿（KI-10 误伤修复后幂等） |
| `examples/run_all.sh` | **19/19 ALL PASS** |
| 实机行为冒烟 | KI-1/2/3/4/5/6/7/8/9/10/12 十一项逐条通过（本地 mock + 管道 + ast 离线校验） |

## 4. 遗留与观察项

1. **`plugin_pipeline_test` 负载敏感假红（登记观察）**：全量并发下 1 次出现 2 例「插件子进程 SIG9」（265µs 即被击杀；用例显式 30s 超时排除超时击杀）。干净树对照未复现、修改树复跑 15/15 绿，判定环境 flake（假设：进程组击杀与结果判定竞态）。处置：不修代码，CI 侧观察；若复现频率上升，按「击杀前确认结果未产出」修竞态本体，不加容忍性假守护。
2. **v0.5.0 sidecar 补传与在线正向冒烟**：沿 [release-followup](2026-11-30-release-followup.md) 清单（待写权限），本批 KI-17 修复后安装链完整。
3. **后续防复发方向**（未排期）：文档示例契约化进 CI（本批 8 项 `[doc]` 类问题的根治手段）；release job 增 `RUPOST_INSTALL_LOCAL` 离线自证 install.sh。
