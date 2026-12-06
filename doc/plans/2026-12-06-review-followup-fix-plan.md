# Code Review 跟进修復计划（2026-12-06）——交接执行文档

> **状态**：`Proposed`
> **执行者**：任何模型均可，本文档自包含（含精确改点、TDD 步骤、验收命令、陷阱清单）。
> **来源**：2026-12-06 对 AF 批次尾部四笔提交的 code review + walkthrough harness KISS 走查。
> 被审提交（git sha）：`e1ccb771`（AF-4 logs 证据保真）、`fc561c3f`（AF-5 校验先行）、
> `15991024`（spawn_blocking）、`14a7eeb7`（AF-6 harness 修复）。
> **前置背景**：AF-1…AF-6 修复批已全部落地（见 `2026-12-05-external-test-audit-bugfix-plan.md`，
> 状态 `Executed`）。本批是 review 的收口项，**不是新功能**，全部为 1–20 行级小改。
> **边界约定**（沿袭主计划）：不向 GitHub 推送 issue/PR；测试资料目录
> `/Users/zsyzzx/Downloads/rupost-test/` 只读；不修改已 `Accepted` 的
> `2026-12-03-lifecycle-repro-logs-preflight/`；不修改仍 `Proposed` 的
> `2026-12-05-unified-roadmap-coldstart-m1-m2.md`。

---

## 〇、任务总表

| 任务 | 优先级 | 规模 | 内容 | 提交信息 |
| :--- | :--- | :--- | :--- | :--- |
| **T1** | **P2 必做** | ~15 行 | order-check 守卫收窄到 `--phase m0`（消除 `--phase all` 组合的结构性假红） | `fix(walkthrough): restrict --order-check to m0 phase (review P2-1)` |
| **T2** | **P3 必做** | ~8 行 | 断言解析错误指名真实行号（计划 AF-5 验收缺口） | `fix(parser): name real line number for assertion parse errors (review P3-1)` |
| T3a | P3 可选 | ~12 行 | `dropped_error_events` 折叠口径收敛为单一权威函数 | `refactor(logs): single authority for dropped_error_count folding (review P3-2)` |
| T3b | P3 可选 | 净减 ~15 行 | dispatch.rs 两段 spawn_blocking 闭包块提取为单一接线点 | `refactor(cli): single spawn_blocking wrapper for log fetch (review P3-3)` |
| T4 | 随手 | 文档 | backlog 登记 3 项 + correlate.rs 补 1 行前提注释（随 T3a） | 随 T3 提交或单独 `docs(backlog): …` |

**纪律**：一次只做一个任务，做完→验证→`jj commit`→再做下一个。禁止多任务混在工作副本里。

---

## 一、T1（P2-1）：order-check 守卫收窄

### 背景（为什么改）

`--order-check` 是 walkthrough harness 的乱序复跑自检（复跑 2 轮校验各场景结果一致）。
当前守卫放行 `--phase m0` **和** `--phase all`，但乱序复跑轮会重跑**全部**已选场景：

- `W08`（baseline）向 **workdir 根固定路径** 写 `export.http`（`run_walkthrough.py:344`），
  第二轮的「首次 export」会撞 KI-12 覆盖保护 exit 1，而断言期望 exit 0 → **确定性 FAIL**；
- `W-M0PRE`（m0-pre）的 `m0pre_report.json`（workdir 根固定路径）同理：第二轮
  `--report-file` 撞已存在文件 → exit 2 → FAIL；
- `W01` 的 `installed/` 目录同理疑似不幂等。

这是**结构性假红**（不是顺序问题）：`--phase all --order-check` 必然把 GREEN 误判成 RED。
计划 AF-6b③ 原文是「打乱 **M0** 场序跑 2 次」，实现把乱序范围扩大到全部场景，超出计划意图。
m0 阶段本身不受影响（m0 七场景全走 `_phase_dir` 轮次命名空间，已实测三连绿）——
里程碑验收主流程健康，本修只封死错误组合。

### 改点（文件：`tests_e2e/walkthrough/run_walkthrough.py`）

> 行号以当前工作副本为准（约 1335 附近），**先用 grep 锚定再改**：
> `grep -n 'order_check and args.phase' tests_e2e/walkthrough/run_walkthrough.py`

1. **守卫收窄 + 显式拒绝**（在启动自检 while 循环之后、`real_ids = set()` 之前插入）：

```python
    if args.order_check and args.phase != "m0":
        print(
            "[ABORT] --order-check 仅支持 --phase m0：baseline/m0-pre 等场景向 workdir 根"
            "写固定路径文件（export.http / m0pre_report.json），乱序复跑轮必撞 KI-12"
            "覆盖保护而确定性假红（2026-12-06 review P2-1）",
            file=sys.stderr,
        )
        raise SystemExit(2)
```

2. **原守卫条件删掉 phase 判断**（守卫已保证 m0）：

```python
        # 旧：if args.order_check and args.phase in ("m0", "all"):
        if args.order_check:
```

3. **help 文本同步**（argparse 定义处，搜 `--order-check`）：`--phase m0/all 运行后` →
   `--phase m0 运行后`。

### TDD 与验收

1. **红灯先行**：先写/改守卫（改完就是行为本身），验证三步：
   - `python3 tests_e2e/walkthrough/run_walkthrough.py --bin target/debug/rupost --phase all --order-check`
     → **必须 exit 2** 且 stderr 指名组合不支持（快速 abort，不启动服务器，秒级返回）；
   - `--phase m0 --order-check` → **GREEN**，最终行 `VERDICT: GREEN {'PASS': 7}`，
     report JSON 里 `"order_check": "pass"`（约数分钟，3 轮 × 7 场景）；
   - 变异检验（反假守护）：把守卫临时改回 `in ("m0", "all")` → `--phase all --order-check`
     不再 abort → 改回。确认守卫真实生效。
2. 若 `target/debug/rupost` 不存在先 `cargo build`。

---

## 二、T2（P3-1）：断言解析错误指名真实行号

### 背景（为什么改）

计划 AF-5 验收写明「ast exit 2 **且指名行号**」，但实现落了 `line: 0`，用户看到
`Invalid metadata at line 0: Invalid assertion syntax…`——误导（文件没有第 0 行）。
`line_no` 就在分派函数 `parse_metadata_at` 的签名里，`parse_name` 已有传真行号的先例
（`:283`，注释 KI-22）。顺带治同病的 F1 `matches` 臂（同函数内另一处 `line: 0`）。

### 改点（文件：`src/parser/metadata.rs`，共 4 处）

> 锚定：`grep -n "parse_assert\|line: 0" src/parser/metadata.rs`

1. 分派点（约 `:38`）：
   `"@assert" => parse_assert(content).map(Some),` →
   `"@assert" => parse_assert(content, line_no).map(Some),`
2. 函数签名（约 `:305`）：
   `fn parse_assert(content: &str) -> ParseResult<Metadata> {` →
   `fn parse_assert(content: &str, line_no: usize) -> ParseResult<Metadata> {`
3. **同一函数内两处** `line: 0,` → `line: line_no,`：
   - `validate_matches_pattern` 失败臂（约 `:311`，F1 matches）；
   - `parse_assertion` 失败臂（约 `:321`，N2）。
   **注意**：文件里 `parse_capture` 等其他函数也有 `line: 0`（先例），**不要动**——
   只改 `parse_assert` 函数体内部的两处。

### TDD（红 → 绿 → 变异）

1. **先改测试**（`tests/ast_exit_code_test.rs` 两个测试都加一行行号断言）。
   fixture 内容 `"GET http://127.0.0.1:1/x\n\n# @assert status ?? 200\n"` 中
   `@assert` 在**第 3 行**（1-based）。在 `assert_eq!(out.status.code(), Some(2), …)` 之后加：

```rust
    assert!(
        stderr.contains("line 3"),
        "错误必须指名 @assert 所在真实行号（3），不得报 line 0: {stderr}"
    );
```

   （第二个测试 `test_ast_reports_invalid_assertion_syntax` 同理，对 `stdout/stderr` 合并
   或按现有写法断言 `line 3`。）
2. **跑红**：`cargo test --test ast_exit_code_test` → 两个测试必须红，**红跑输出里读一下
   实际报的行号**——若不是 `line 0` 而是其他数字，停下核对 fixture 行数后再定断言值
   （正确值必须等于 `@assert` 所在物理行）。
3. **再改实现**（上面 4 处）→ 跑绿。
4. **变异检验**：把 `line: line_no` 改回 `line: 0` → 测试必须红 → 改回。
5. 单元测试 `src/parser/metadata.rs` mod tests 走 `parse_metadata(...)` 包装，
   签名变更不影响它们；若有编译错误以编译器指引为准（只有一个生产调用点 `:38`）。

### CHANGELOG

`CHANGELOG.md` `[Unreleased]` Fixed 里 AF-5/N2 那一行（搜 `校验先行`）末尾追加：
`；错误信息指名断言所在真实行号（原误报 line 0）`。

---

## 三、T3a（可选，P3-2）：`dropped_error_events` 折叠口径收敛

### 背景

`Some(n).filter(|&n| n > 0)`（语义：0 折叠为 None）在 5 个 `LogFetchResult` 构造点平写，
「0 → None」口径缺单一权威定义点（DRY/SSOT）。

### 改点

1. **新增权威函数**（`src/logs/types.rs`，放在 `pub struct LogFetchResult`（约 `:82`）定义之后）：

```rust
/// `dropped_error_events` 口径的单一权威定义：0 折叠为 None
/// （None = 无丢弃信息；Some(n) = 丢弃 n 条，n ≥ 1）。全部 LogFetchResult
/// 构造点统一经此折叠，禁止平写 `Some(x).filter(...)`（2026-12-06 review P3-2）
pub fn dropped_error_count(n: usize) -> Option<usize> {
    (n > 0).then_some(n)
}
```

2. **替换 5 处**（先 grep 锚定：`grep -rn 'filter(|&n| n > 0)' src/`）：

| 文件 | 现状（约行号） | 改为 |
| :--- | :--- | :--- |
| `src/logs/collect.rs` | `:290` `dropped_error_events: Some(outcome.dropped_error_events).filter(|&n| n > 0),` | `dropped_error_events: crate::logs::types::dropped_error_count(outcome.dropped_error_events),` |
| `src/logs/sources/file.rs` | `:215` `let dropped_error_events = Some(…).filter(…);` | `let dropped_error_events = crate::logs::types::dropped_error_count(outcome.dropped_error_events);` |
| `src/logs/sources/cli_preset.rs` | `:221` 同 collect 形态 | 同上改法 |
| `src/logs/sources/plugin.rs` | `:132` 同 file 形态 | 同上改法 |
| `src/logs/sources/http.rs` | `:344` 同 collect 形态 | 同上改法 |

3. **顺带补 1 行前提注释**（`src/logs/correlate.rs`，搜 `ordered[kept..]`，在其上方加）：

```rust
    // 前提：上方循环对 ordered 顺序推入、预算耗尽即 break——kept 即首个被丢弃
    // 事件下标；若改变循环形状（条件推入/提前 continue），此处必须同步重算
```

### 验收

- 纯重构无行为变化：`cargo test --test log_correlator_test --test log_sources_adapter_test`
  绿即可（无需新测试——既有测试已锁行为）；
- `grep -rn 'filter(|&n| n > 0)' src/` → **0 命中**；
- 架构门禁无需改动（`logs::sources → logs::types` 边已在 ALLOWED_EDGES 内）。

---

## 四、T3b（可选，P3-3）：spawn_blocking 单一接线点

### 背景

`src/cli/dispatch.rs` 两段 15 行近逐字相同的
`spawn_blocking(closure).await.unwrap_or_else(join 失败)` 块（约 `:217-232` 与 `:374-389`）。
提取单一接线点，未来第三个调用点出现时只改一处。

### 改点（文件：`src/cli/dispatch.rs`）

1. **新增私有 async fn**（放在两个调用点之前的文件级作用域；类型路径**从
   `src/logs/collect.rs` 顶部 `use` 块照抄**，勿凭记忆写）：

```rust
/// http.rs:55 处方的单一接线点：reqwest::blocking 严禁 async 上下文直调——
/// 日志源抓取统一经 spawn_blocking；join 失败映射 LogSourceError
/// （外部审计验证期实证：loki wait_ms 重试窗内 runtime drop → shutdown.rs:51 panic，rc=101）
async fn collect_result_blocking(
    opts: <照抄 collect_result 的 opts 参数类型，如 rupost::logs::collect::LogCollectOptions>,
    query: <照抄 collect_result 的 query 参数类型>,
) -> Result<<照抄返回类型>, rupost::RupostError> {
    tokio::task::spawn_blocking(move || rupost::logs::collect::collect_result(&opts, &query))
        .await
        .unwrap_or_else(|e| {
            Err(rupost::RupostError::LogSourceError(format!(
                "日志抓取任务 join 失败: {e}"
            )))
        })
}
```

2. **两个调用点替换**（保持与现状完全相同的 clone 语义，零行为变化）：

```rust
// 调用点 1（replay 逐条目，原 :217-232 整块替换）：
let fetch_res = collect_result_blocking(entry_opts.clone(), query.clone()).await;

// 调用点 2（history/logs 面板，原 :374-389 整块替换）：
let fetch_res = collect_result_blocking(collect_opts.clone(), query.clone()).await;
```

   原两块内的旧注释删除（内容已上移到 helper doc）。

### 验收

- `cargo clippy --all-targets -- -D warnings` 绿（注意：若 clone 后变量不再使用触发
  lint，以 clippy 输出为准微调 move/clone，但**不得改变每次抓取拿独立快照的语义**）；
- `cargo test --workspace` 绿（replay/incident 相关套件重点看）；
- 行为等价性由 walkthrough m0（T1 的验收跑）覆盖——replay 场景 W15 正是这两处的用户。

---

## 五、T4：backlog 登记（文档，随手做）

`grep -rn "future_backlog" doc/ | head -3` 找到登记文件，追加 3 条（格式随既有条目）：

1. **file:// 目录/TOCTOU 边缘**（P3）：`src/logs/sources/file.rs:185` 读循环
   `let Ok(lines) = … else { continue; }`——主路径是**目录**时 metadata 通过、读取静默
   continue → exit 1（未命中），与 N13「路径写错 → exit 2」意图边缘不一致；metadata
   与读取之间的竞态同理。低频，登记不修。
2. **harness W17 cmd 臂全量 readlines**（P4）：`readlines()` 全量加载后取尾 50，宜改
   `deque(f, maxlen=50)` 内存有界；harness 规模日志下现状可接受。
3. **harness 启动自检 while 祖先链**（P4）：手写 while 可换 `Path(workdir).resolve().parents`
   省约 5 行；纯风格，不急。

---

## 六、执行陷阱清单（务必读，均为本仓库实测踩过的坑）

1. **jj 工作副本即提交**：一次只做一个任务。提交前 `jj st` 确认工作副本**只含本任务文件**；
   若混入其他改动，用 `jj split <文件集>` **位置传参** + 环境变量 `JJ_EDITOR=true`
   （无参数的 split 会开交互编辑器直接挂死）。提交：`jj commit -m "<上表提交信息>"`，
   随后 `jj log --no-pager -n 3` 核对。
2. **rustfmt 语法**：`cargo fmt --check <路径>` 是**无效用法**；正确的是
   `rustfmt --check --edition 2024 src/parser/metadata.rs src/cli/dispatch.rs …`
   （对本批触碰的每个 .rs 文件跑一遍）。
3. **clippy**：`cargo clippy --all-targets -- -D warnings` 必须绿。
4. **Python 批量替换**：`str.replace` 对不存在的 pattern **静默 no-op**——任何脚本化
   替换后必须 `assert` 替换计数，或直接用编辑工具手改（本批全部改点推荐手改）。
5. **并发会话**：本仓库可能有多会话共享工作副本。提交前 `jj log --no-pager -n 3`
   核对 @ 内容归属；发现他人已提交的内容**不要回滚**，报告即可。
6. **TDD 纪律**：T2 必须先红后绿；红跑输出要**读一遍**核对（上次 ast 测试曾因命令写错
   而以错误原因「通过」）。
7. **守护测试反假**：每个行为改动都要做「变异 → 确定性变红 → 还原」三步（T1/T2 各有
   具体变异法，见各节）。

---

## 七、最终验证链（全部任务收口后依次跑）

```
cargo test --workspace                      # 全绿（约 88 套件）
cargo clippy --all-targets -- -D warnings   # 绿
rustfmt --check --edition 2024 <本批触碰文件>
tests/verify_features.sh                    # PASS
examples/run_all.sh                         # 19/19
python3 tests_e2e/walkthrough/run_walkthrough.py --bin target/debug/rupost --phase m0 --order-check
                                            # VERDICT: GREEN {'PASS': 7} + order_check: pass
```

> 走查命令须在**仓库外工作目录**语义下运行（harness 默认 mktemp workdir 即安全；
> 若传 `--workdir` 指向仓库树内会被启动自检 exit 2 拒绝——那是 T1 之外的既有防腐自检，正常）。

## 八、明确不做（保持手术刀边界）

- 祖先链 while → pathlib parents 重写（纯风格，T4 登记）
- W17 readlines → deque（T4 登记）
- file:// 目录边缘的行为修复（T4 登记）
- correlate.rs `need_rank` 预估算口径（脱敏/ANSI 前估算 vs 实际预算的极端偏差）——
  接受近似，已评注
- 任何「顺手改进」相邻代码/注释/格式
