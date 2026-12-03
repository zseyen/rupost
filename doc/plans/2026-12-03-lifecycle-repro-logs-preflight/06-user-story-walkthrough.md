# 06 - 用户画像驱动的 User Story 全集与数据结构 / API 走查记录

- **状态**：`Accepted / Archived`（F-01–F-28 与 Q8–Q10 已回写并冻结于 01–05；**本文件转为走查存档**，后续需求变更只改 01，接口变更只改 02）
- **日期**：2026-12-03
- **走查基线**：规划文档 01–05（拍板前曾为 `Proposed`）× 生产源码 `release/v0.5.1` @ `04e7ccbc`
- **关联文档**：[总纲](./README.md) · [PRD](./01-prd-and-user-stories.md) · [架构](./02-architecture-and-tech-choices.md) · [测试](./03-test-plan-and-walkthrough.md) · [执行计划](./04-mvp-execution-plan.md) · [难点](./05-risks-open-questions-and-gaps.md)
- **事实源分工**：本文件为**用户画像、完整 User Story 集与走查发现（F-xx）的历史存档**；需求条目以 01 为准，接口以 02 为准。Q13–Q14 已冻结见 `05 §六`；仍开放题见 `05` Q15–Q16。

---

## 一、走查方法

```text
① 画像建模：按「谁 / 在哪 / 用什么 / 怕什么」刻画 7 类真实用户
② 旅程切分：12 个生命周期阶段（S1 接入 → S12 发布验收），画像 × 阶段矩阵查覆盖空洞
③ 故事编写：每条 US 用 GWT 描述，并标注依赖的命令 / 数据结构 / API
④ 逐步走查：把每条 US 拆成「命令 → 解析 → 数据结构 → 函数调用 → 落盘 → 退出码」，
            每一步对照规划文档 + 现有源码，判定 ✅ 通过 / ⚠️ 有缺口 / ❌ 断裂
⑤ 问题归档：断点统一编号 F-xx，附证据（文件:行号）、影响故事与修改建议
```

判定口径：**规划文档没写清楚、写了但与现有源码冲突、写了但用户走不通**，三者都算问题。

---

## 二、用户画像（Personas）

| 编号 | 画像 | 工作环境 | 核心诉求 | 最怕什么 | 技术能力 |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **P1** | **林工 · 后端开发者** | macOS 开发机；本地 `cargo run` 或 Docker 起服务 | 拿到线上/发布故障后 **5 分钟内看到服务端堆栈并本地复现** | 复现包缺上下文、字段被脱敏后跑不起来、来回问运维要日志 | 高；会写 `.http`，熟悉服务日志格式 |
| **P2** | **周工 · 测试 / QA 工程师** | 维护仓库内验收套件；本地 + CI | 写一次套件，**dev/staging/现场都能跑**，失败时能说清是环境问题还是业务问题 | 测试数据残留污染环境；并行用例互相踩数据 | 中高；熟悉 `.http` 指令，不碰 Rust |
| **P3** | **陈工 · 现场实施 / 部署工程师** | 客户机房工控机（Linux 或 **Windows**），常弱网 / 离线；一机一配 | 照手册敲几条命令，**把设备 SN / IP / License 正确写进系统**并确认可用 | 写错硬件配置把现场搞坏；看不懂报错；不敢在生产上"试一下" | 低中；会改 `.env`，不会写脚本 |
| **P4** | **王工 · 发布负责人 / SRE** | GitLab CI / GitHub Actions；K8s + Loki/ES | 流水线**自动分辨失败原因**（环境没就绪 / 初始化失败 / 业务回归），失败自动打包证据交给开发 | 流水线卡死；日志查询拖垮 Loki；证据包泄露密钥 | 高；熟悉 kubectl、Loki 查询 |
| **P5** | **安全 / 平台管理员** | 审查团队工具链与开源依赖 | 工具**默认安全**：clone 陌生仓库运行不会被 RCE、证据包不外泄凭据与 PII | 仓库配置执行任意命令；SSRF 读云元数据 | 高 |
| **P6** | **发布验收者 / 云电脑 Agent** | 干净云电脑，无 Rust、无源码，只有 Release 二进制 + Python 3 | 一条命令跑完全功能验收，产出可归档报告 | 指引过期、环境缺 Docker 导致整体卡住 | 中；或为自动化 Agent |
| **P7** | **平台集成者 · 私有日志平台插件作者** | 公司自研日志平台（非 Loki/ES） | 用最小协议写一个插件，让全团队 `--log-source plugin://corp-log` 即用 | 协议不稳定、错误语义不清、插件被误当成请求插件调用 | 高 |

---

## 三、完整 User Story 集

### 3.1 画像 × 生命周期阶段覆盖矩阵

阶段：S1 接入配置 · S2 编写套件 · S3 环境预检 · S4 现场初始化 · S5 验收执行 · S6 失败取证打包 · S7 交接 · S8 回流重放 · S9 最小复现调试 · S10 修复沉淀 · S11 安全边界 · S12 发布验收

| 画像 | S1 | S2 | S3 | S4 | S5 | S6 | S7 | S8 | S9 | S10 | S11 | S12 |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| P1 开发 | | | | | | | US-11 | US-12/13/15 | US-14/22 | US-16 | | |
| P2 QA | | US-02 | | | US-07 | | | | | | | |
| P3 现场 | | | US-03 | US-05/06 | | | | | | | | |
| P3 现场（Windows） | US-21 | | US-21 | US-21 | | | | | | | | |
| P4 SRE | US-01 | | US-04 | | US-08 | US-09/10 | US-11 | | | | | |
| P5 安全 | | | | | | | | | | | US-17/18 | |
| P6 验收 | | | | | | | | | | | | US-20 |
| P7 插件作者 | US-19 | | | | | | | | | | | |

> 与原 01 号 US-1~US-8 对照：原 8 条覆盖 S3/S4/S5/S8/S9/S12；**S1 接入配置、S2 编写校验、S6 打包（test 侧抓日志）、S7 交接、S10 沉淀、S11 PII、Windows 现场、插件作者** 均无故事承载——这正是 F-04 / F-09 / F-21 / F-26 等问题长期隐身的原因。

### 3.2 User Story 明细（GWT）

> 标注：`[原 US-n]` = 对应 01 号既有故事；`[新增]` = 本次补齐。

#### S1 接入配置

**US-01 · SRE 配置日志源并验证可用** `[新增]` — P4
- **Given** 王工在 `~/.rupost/logs.toml` 里配置了 `prod_loki`（`token_env = "LOKI_TOKEN"`）；
- **When** 他在**还没有任何失败**时想确认配置正确，执行 `rupost logs query --source prod_loki --since 5m --grep ERROR`；
- **Then** 返回最近 5 分钟脱敏后的错误事件，或给出明确的配置错误（URL 不通 / token 环境变量缺失 / 查询语法错），配置错误 exit 2，不能等到发布失败那一刻才发现日志源配错了。

**US-19 · 插件作者接入私有日志平台** `[原 US-3 拆分]` — P7
- **Given** 公司日志平台只有自研 HTTP API；
- **When** 插件作者按 `plugin://` 协议写好插件并注册，团队成员执行 `--log-source plugin://corp-log`；
- **Then** 插件拿到冻结版的 `LogQuery`，返回成功 / 无命中 / 错误三种结果之一；核心对返回内容二次脱敏后统一展示；插件不会被当成 `@auth/@sign` 请求插件误调用。

**US-21 · Windows 现场机全流程** `[新增]` — P3
- **Given** 现场是 Windows 工控机，`site-hw.env` 用记事本编辑（CRLF、可能带 BOM），日志文件是 GBK；
- **When** 陈工执行 `rupost preflight` → `rupost t deploy/ --site-file site-hw.env` → `--log-source file://C:/app/logs/app.log`；
- **Then** 三步结果与 Linux 一致，路径 / 编码 / 换行均不导致误报。

#### S2 编写套件

**US-02 · QA 编写分层部署套件并获得静态校验** `[新增]` — P2
- **Given** 周工用 `# @seed ensure|env|site|secret` 标注初始化请求；
- **When** 他执行 `rupost t deploy/ --seed-only --dry-run`（或直接运行）；
- **Then** 以下写法在**发出任何请求前**被 exit 2 拦截并指出行号：同一请求同时标 `@seed` 与 `@teardown`；`@seed` 请求引用了只由非 seed 请求 `@capture` 的变量（seed 先跑，必然拿不到）；`@seed ensure` 用于 `POST` 集合接口却没有声明探测 URL。

#### S3 环境预检

**US-03 · 现场工程师预检环境与硬件** `[原 US-4]` — P3
- **Given** `rupost.toml [preflight]` 声明了必填变量、SN/IP 正则、固件 SHA-256、健康探针；
- **When** 陈工执行 `rupost preflight -e site --site-file site-hw.env`；
- **Then** 一次性列出**全部**缺失/非法项（不是遇到第一个就退出），每项给出「是什么、期望什么、怎么修」，exit 2；全部通过 exit 0。

**US-04 · 流水线按结构化预检结果归因** `[新增]` — P4
- **Given** 部署流水线第一步执行 `rupost preflight -e staging --format json > preflight.json`；
- **When** 预检失败；
- **Then** JSON 有稳定 schema（版本号、每项检查的类别 / 目标 / 结果 / 消息），流水线据此在 MR 评论里贴出缺项清单；JSON 中不含任何 D 类明文。

#### S4 现场初始化

**US-05 · 写入生产硬件前预览** `[新增]` — P3
- **Given** 陈工第一次在客户生产系统上做初始化，不敢直接写；
- **When** 执行 `rupost t deploy/ --site-file site-hw.env --seed-only --dry-run`；
- **Then** 终端按执行顺序打印**渲染后**的每条 seed 请求（D 类脱敏、未解析变量高亮），0 个请求真正外发，exit 0；确认无误后去掉 `--dry-run` 正式执行。

**US-06 · 现场配置幂等写入与半失败重跑** `[原 US-5 + D6]` — P3
- **Given** 部署目录含 A/B/C/D 四类 seed；
- **When** 第一次执行到第 4 条硬件接口超时失败，陈工排除网络问题后**原样重跑**；
- **Then** 已成功的 A（ensure 探测已存在则跳过）、B/C（PUT upsert）不产生重复数据或 409 误报；第 4 条起继续执行，最终 exit 0；省略 `--site-file` 时 C 类在第一个请求发出前被拦截（0 脏请求，exit 2）。

#### S5 验收执行

**US-07 · 并行验收共享初始化产物并零残留** `[原 US-6]` — P2
- **Given** `--mode parallel` 三个文件，seed 捕获 `tenant_id` 与登录 Cookie；
- **When** 主测试创建 `rupost_smoke_` 订单，其中一个文件断言失败；
- **Then** 三个文件都读到同一 `tenant_id` 与 Cookie；所有已启动文件的 `@teardown` 均执行，靶场残留 0。

**US-08 · CI 区分「初始化失败」与「业务回归」** `[新增]` — P4
- **Given** 流水线执行 `rupost t deploy/ --report json`；
- **When** 退出码为 1；
- **Then** 王工能从报告 JSON 的结构化字段直接判断失败发生在 seed / 主测试 / teardown 哪个阶段，而不是靠 grep 文本；`--contract-baseline` 只记录主测试断言。

#### S6 失败取证打包

**US-09 · 发布验收失败自动打包含服务端日志** `[原 US-7 前半 + R8]` — P4
- **Given** 发布流水线执行 `rupost t release/ -e prod --incident-out ./inc --log-source k8s://order/app=order-svc`；
- **When** 第 18 条请求返回 500；
- **Then** `./inc` 中除 manifest/report/snapshot 外，还有该条请求关联的 `logs/*.log` 与 `repro.http`；manifest 能说明**每份日志对应哪个文件的第几条请求、来自哪个源、命中方式**；全部纳入 `artifact_digests`；原退出码 1 不变。

**US-10 · 大面积失败时日志抓取不拖垮流水线** `[原 D3]` — P4
- **Given** 服务整体宕机，50 条请求全挂；
- **When** 开启了 `--log-source`；
- **Then** 只对前 N（默认 5）条失败抓日志，总额外耗时有上限，末尾打印 `omitted log fetches for 45 remaining failures`。

#### S7 交接

**US-11 · 复现包交接完整性与隐私** `[新增]` — P4 → P1
- **Given** 王工把 `./inc` 打包上传到工单，林工下载解压；
- **When** 林工对目录执行任何消费命令（replay / t repro.http）；
- **Then** 工具先按 `artifact_digests` 校验完整性，被篡改或缺件时 exit 2 并指出哪个文件；包内不含明文凭据、C 类硬件标识按策略模板化、日志中的 PII（邮箱/手机号）已掩码。

#### S8 回流重放

**US-12 · 开发机重放复现包并自动取日志** `[原 US-1]` — P1
- **Given** 林工拿到 `./inc`，本地起了服务，有本地 `dev` 环境凭据；
- **When** 执行 `rupost replay ./inc --target http://127.0.0.1:8080 -e dev --log-source file:///tmp/app.log`；
- **Then** 包内被脱敏的凭据由本地 `dev` 环境回填（缺失则发请求前 exit 2，绝不把 `[REDACTED]` 发出去）；每条重放带独立 `X-Request-Id`，失败条目拉回本地多行堆栈；replay 失败 exit 1。

**US-13 · 老服务无请求 ID 时诚实回退** `[原 US-2]` — P1
- **Given** 本地服务不打印 `X-Request-Id`；
- **When** 自动取日志精确匹配 0 命中；
- **Then** 回退到 `[start-slack, end+slack]`（`slack` 来自 `[logs] time_window_slack_secs`，**默认 2**；Q14：M0 配置项 / P1 CLI）+ path/错误级过滤，并显式标注 `MatchMode: TimeWindowPath`；并行模式下额外提示「时间窗内存在其他并发请求，结果可能混杂」。

**US-15 · `--explain` 结合服务端堆栈给出根因** `[原 US-1 后半]` — P1
- **Given** 失败条目已拉回日志；
- **When** 加 `--explain`；
- **Then** 规则版能识别常见栈特征（NPE / 连接池耗尽 / 超时），AI 版收到的是**截断到预算内**的脱敏摘要而非 64KB 原文；无 AI 配置时规则版照常输出。

#### S9 最小复现调试

**US-14 · 跨环境重建状态机故障** `[原 US-7 后半]` — P1
- **Given** 故障依赖 `建单 → 支付 → 发货(500)` 三步状态推进，生产的 `order_id` 在本地并不存在；
- **When** 林工把 `./inc` 拷到任意目录，执行 `rupost t ./inc/repro.http -e dev`；
- **Then** `repro.http` 在本地**重新建单并推进状态**（而不是复用生产 ID），一条命令复现同一 500；顶部变量清单告诉他需要补哪些本地变量。

**US-22 · 本地单步调试时同屏看日志** `[新增]` — P1
- **Given** 林工在改代码，反复运行 `rupost t ./inc/repro.http -e dev --log-source docker://order-svc`；
- **When** 某次运行失败；
- **Then** 终端在失败条目下方直接展示关联堆栈，与 replay 体验一致（同一套旗标、同一渲染）。

#### S10 修复沉淀

**US-16 · 修复后把复现脚本沉淀进回归套件** `[新增]` — P1
- **Given** 林工修好了 bug；
- **When** 把 `repro.http` 复制到仓库 `tests/regression/order-ship-500.http`；
- **Then** 文件可直接被 `rupost t` 执行、不含生产痕迹（主机名、明文凭据、生产 ID 均已模板化），只需补一条 `@assert status == 200` 即成回归用例。

#### S11 安全边界

**US-17 · 克隆陌生仓库运行不被 RCE / SSRF** `[原 R4 + G11]` — P5
- **Given** 某开源仓库的 `rupost.toml` 声明了 `cmd://`、`file:///etc/passwd`、`http://169.254.169.254` 三个日志源；
- **When** 用户 clone 后直接 `rupost t . --log-source ...` 或 `rupost replay`；
- **Then** 仓库声明的**任何**日志源都不会被使用（不执行、不读文件、不发请求），并提示需 `--allow-project-log-sources`；用户 CLI 显式传入或 `~/.rupost/logs.toml` 中的源正常可用。

**US-18 · 证据包零明文凭据与 PII** `[原 US-7 安全部分]` — P5
- **Given** seed 阶段写入 `sk_live_xxx`，响应中回显了新签发的 API Key，服务端日志里打印了用户手机号；
- **When** 生成复现包；
- **Then** 对 manifest/report/snapshot/logs/repro.http 全目录扫描，明文密钥（含 seed 响应**捕获**到的新密钥）与手机号均 0 命中。

#### S12 发布验收

**US-20 · 云电脑零源码全功能验收** `[原 US-8]` — P6
- **Given** 干净云电脑，只有 Release 二进制与走查包；
- **When** `python3 run_walkthrough.py --bin /path/to/rupost`；
- **Then** 跑完全部场景（含 US-01 日志源自检、US-05 dry-run、US-11 篡改拒收），缺 Docker/K8s 时标 `SKIP (env)` 而非失败，输出 Markdown + JSON 报告。

---

## 四、走查记录（逐故事逐步）

> 每步格式：`步骤 | 涉及规划 / 源码 | 判定 | 说明`。只展开有问题的步骤，通过的步骤合并书写。

### W-US-01 · 配置日志源并验证可用
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. 编写 `~/.rupost/logs.toml` | 02 §2.3 `[logs.sources.*]` | ✅ | 结构已定义 |
| 2. 与项目 `rupost.toml [logs]`、CLI `--log-source` 的合并优先级 | 01 §2、02 §2 | ⚠️ | **未定义**三处同名源的优先级与合并规则 → **F-20** |
| 3. 执行验证命令 | 01 R1–R12、02 全文 | ❌ | **不存在任何不依赖失败的日志源自检入口**；R10 `logs capture` 在 P1 且只服务 `cmd://` → **F-26** |
| 4. 配置错误退出码 | `src/main.rs:21-27` | ⚠️ | 计划新增的 `LogSourceError` 未进入 exit 2 白名单 → **F-21** |

### W-US-19 · 插件作者接入私有日志平台
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. 注册插件 | `src/plugin/registry.rs` | ⚠️ | 注册表无「插件能力 / 类别」概念，日志插件与 `@sign` 插件无法区分，可能被误调用 → **F-24** |
| 2. 接收 `LogQuery` | 02 §2.2 | ⚠️ | `since_secs` 是派生字段，插件可能与 `start_ts` 不一致 → **F-12** |
| 3. 返回结果 | 02 §2.3 Tier 3 | ⚠️ | 只定义了 `{"ok":true,"lines":[...]}`，**无错误形态、无「无命中」形态** → **F-24 / F-13** |
| 4. 核心二次脱敏 | 02 §2.3 | ✅ | 已规定 |

### W-US-21 · Windows 现场机
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. `--site-file` CRLF/BOM | `src/variable/env_file.rs` | ⚠️ | 规划复用 `.env` 解析器但未把 BOM/CRLF 列为测试边界；03 L1 清单缺 → 补测试即可（并入 **F-10**） |
| 2. GBK 日志 | 02 §2.3 `from_utf8_lossy` | ✅ | 不崩溃；中文变乱码属可接受降级，应在文档声明 |
| 3. `file://C:/...` URI 解析 | 03 `test_parse_log_source_uri_table` | ⚠️ | 表驱动样本未包含 Windows 盘符与 UNC 路径 → 补样本 |

### W-US-02 · 编写分层套件并获得静态校验
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. 解析 `# @seed <kind>` | 02 §3.2、`src/parser/types.rs:148` | ✅ | `RequestMetadata.seed: Option<SeedKind>` 可行 |
| 2. `@seed`+`@teardown` 冲突 | 02 §3.2 | ✅ | 已规定 ParseError |
| 3. seed 引用非 seed 捕获变量 | 02 §3.2 Stage 1 | ❌ | Stage 1 先于主测试执行，若 seed 请求依赖同文件前面普通请求的 `@capture`，必然未解析；规划**无静态校验** → **F-09** |
| 4. `ensure` 的探测目标 | 01 §3 A 行、02 §3.2 | ❌ | `SeedKind::Ensure` 无参数，`POST /roles` 无法推导探测 URL → **F-06** |
| 5. `--dry-run` | 01–04 | ❌ | 不存在 → **F-25** |

### W-US-03 / W-US-04 · 预检
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. 读取 `[preflight]` | 02 §3.1、`src/variable/types.rs:110-128` | ⚠️ | `VariableConfig` 需新增 `preflight` 字段；**PRD 写 `rupost.toml [env.*]`，实际键名为 `[environments.*]`**（`examples/rupost.toml:5`）→ **F-10** |
| 2. 按环境差异化必填项 | 02 §3.1 | ❌ | 只有全局 `[preflight]`；而 `Environment` 是 `#[serde(flatten)] HashMap<String,String>`（`types.rs:103-108`），**无法写 `[environments.prod.preflight]` 嵌套表**，必须另起 `[preflight.env.<name>]` → **F-10** |
| 3. `required_vars = ["BASE_URL"]` vs 模板 `{{base_url}}`、US-4 `DEVICE_SN` vs 01 C 行 `{{device_sn}}` | 01 §3/§4、02 §3.1 | ❌ | **变量命名空间与大小写未定义**：检查的是 OS 环境变量还是合并后的 rupost 变量？是否大小写折叠？ → **F-10** |
| 4. 汇总全部缺项后 exit 2 | 02 §3.1 | ✅ | 已规定 |
| 5. `--format json` 结构 | 02 §3.1 | ❌ | 只有旗标，**无 `PreflightReport` 数据结构与 schema 版本** → **F-11** |

### W-US-05 / W-US-06 · 现场初始化
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. dry-run 预览 | — | ❌ | → **F-25** |
| 2. C 类缺变量拦截 | 02 §3.2 ③、`src/runner/executor.rs:361-377` | ❌ | 现有 `strict_vars` 拦截返回 `TestResult::error` → 最终 **exit 1**；规划要求 **exit 2**，且 `batch.rs:106-113` 会把 `Err` 吞成 `TestResult::error` → **F-07** |
| 3. ensure 跳过已存在 | 01 §3 A 行 | ❌ | 依赖 F-06 |
| 4. 半失败重跑 | 05 D6 | ✅ | 依赖幂等写法约定 + 「连跑 2 次」测试，可接受 |
| 5. D 类 seed 响应中**新签发**的密钥 | 02 §3.2 ③ | ⚠️ | 只规定「请求变量键标记敏感」，**`@capture` 出的新密钥未进入 `create_incident_bundle(secret_values)`**（`incident.rs:125`）与 `--var-state` 风险提示 → **F-22** |

### W-US-07 / W-US-08 · 验收执行
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. seed 产物冻结广播 | 02 §3.2 ⑤、`batch.rs:81-96` | ✅ | 方向正确；`ParallelScheduler::new` 需新增初始 Cookie 快照入参 |
| 2. teardown 覆盖已启动文件 | `batch.rs:129-202` | ✅ | 现有逻辑满足 |
| 3. 报告区分阶段 | `src/runner/types.rs:23-75`、`src/report/contract.rs:79` | ❌ | `TestResult` 只有 `is_teardown: bool`；契约基线靠 `is_teardown` 排除。seed 结果**没有身份字段**，「不污染契约基线」与「CI 区分阶段」均无法实现 → **F-08** |

### W-US-09 / W-US-10 · 失败取证打包
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. `rupost t ... --log-source` | 01 R5、04 C1-4 | ❌ | **只给 `replay` 加了日志旗标，`test` 没有**；但 R8 的 `logs/` 附件必须由 `test` 抓取 → **F-04** |
| 2. 关联键落盘 | 02 §4.1 | ❌ | 规划把字段加到 `SnapshotEntry`（`model.rs:79`，旧版回放格式），而复现包写的是 `ExecutionSnapshotEntry`（`model.rs:251`）；且 `TestResult` 不是 `Serialize`（`types.rs:22`），「`#[serde(default)]` 追加」无意义 → **F-16** |
| 3. manifest 描述日志 | 02 §4.2 | ❌ | `log_artifacts: Vec<String>` 无法回答「哪份日志属于哪条请求」；`logs/<seq>-<src>.log` 的 `seq` 在多文件下有歧义（`request_number` 是**文件内**序号）；源名可能含 `://` 不能直接当文件名 → **F-14** |
| 4. `create_incident_bundle` 接入 | `incident.rs:121-128` | ⚠️ | 已有 6 个参数，再加 `repro_http`、`logs` 会膨胀且每次扩展都改签名 → **F-15** |
| 5. 既有字段契约测试 | `incident.rs:280-341` | ⚠️ | `test_manifest_schema_fields_exact_contract` 锁死 11 个键与 3 件 `artifacts` → **F-14** |
| 6. 抓取预算 | 02 §2.4 | ⚠️ | `--max-log-fetches` 在 02 出现，但 01 R5 / 04 C1-4 旗标清单都没有 → 并入 **F-04** |

### W-US-11 · 交接完整性与隐私
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. 消费前校验 digest | 01–04 | ❌ | 规划只**生成** digest，没有任何消费端**校验**契约 → **F-03** |
| 2. C 类硬件标识脱敏等级 | 01 §3 C 行、05 D8 | ❌ | D8 说「禁落明文硬件 SN」，01 C 行只说「禁止入 Git」，report/snapshot 中如何处理**未定义** → **F-23** |
| 3. 日志 PII | 02 §2.4 | ⚠️ | 只走 `RedactionPolicy`（凭据），未复用已有 `mask_pii`（`security/redact/primitives.rs:100`）→ **F-27** |

### W-US-12 · 开发机重放（核心主路径）
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. `replay ./inc`（目录） | `snapshot_legacy.rs:31-41` | ❌ | 直接 `read_to_string(path)`，目录必报错 → **F-03** |
| 2. 读取复现包快照 | `model.rs:479` `to_replay_suite` | ✅ | 已支持 `ExecutionSnapshotFile` → `SnapshotSuite` |
| 3. **发送脱敏后的请求** | `replayer.rs:132-137`、`incident.rs:174` | ❌ | 复现包强制 `masking=secrets`，`Authorization` 等已是 `[REDACTED]`；replay 只打印警告**照常外发** → 本地必 401，**主路径断裂** → **F-01** |
| 4. 录制的业务 ID 在本地不存在 | 01 US-1、README §2 | ❌ | replay 原样重发生产 `order_id`，本地 404 而非 500；replay 天然不适合跨环境 H 类故障 → **F-02** |
| 5. 注入 `X-Request-Id` | 02 §2、01 R1 | ⚠️ | 未定义：①与 `@sign` 签名插件的先后（签名覆盖请求头时，事后注入会破坏签名）；②快照里已录制的 `X-Request-Id` 是替换还是保留 → **F-18** |
| 6. 回读 trace 优先级 | `on_failure.rs:19` | ⚠️ | 与 01 R1 / 03 L1 顺序相反 → **F-19** |
| 7. 编排位置 | `src/cli/dispatch.rs:182-216` | ⚠️ | replay 编排已内联 34 行，再加日志与预算会违反 AGENTS.md §6 → **F-21** |

### W-US-13 / W-US-15 · 回退与归因
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. 回退并标注模式 | 02 §2.4 | ✅ | |
| 2. 结果区分「源报错」与「无命中」 | 02 §2.2 `LogFetchResult` | ❌ | 源不可达时 `match_mode` 填什么未定义；`warning: Option<String>` 是自由文本，无法机读 → **F-13** |
| 3. 事件携带时间戳 | 02 §2.2 `entries: Vec<String>` | ⚠️ | 多源结果无法按时间合并排序、无法显示事件时间 → **F-13** |
| 4. 并行混杂提示 | 02 §2.4 | ⚠️ | 未规定 → **F-28** |
| 5. 注入 `FailureContext` | `crates/rupost-ai/src/attribution.rs:25-38` | ⚠️ | `FailureContext` 位于独立 crate `rupost-ai`，规划未登记跨 crate 变更；**AI 输入预算未定义**（64KB 直接进 prompt 不可接受）→ **F-17** |

### W-US-14 / W-US-22 / W-US-16 · 最小复现与沉淀
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. 计算前置链 | 02 §4.3「失败请求 + 其 `@depends-on` 最小闭包」 | ❌ | `@depends-on` 是**文件级**声明（`parser/types.rs:256`），不存在请求级依赖；纯副作用中间步骤（支付）不产出变量会被 T2 溯源剪掉 → **F-05** |
| 2. 生成器输入 | `generator/http.rs:19-52` | ⚠️ | 生成器吃 `HistoryEntry`，而复现包手上是 `TestResult`；若从**已脱敏**快照生成，T2 按值溯源会因 `[REDACTED]` 全部失效 → 必须在内存中用原值生成后再脱敏 → **F-05** |
| 3. 变量清单头 | `generator/http.rs:94` | ⚠️ | 已有 `# Variables:` 头，再造 `# Required Vars:` 违反 SSOT → **F-05** |
| 4. 本地运行时同屏日志 | 01 R5 | ❌ | 同 F-04 |
| 5. 去生产痕迹 | `generator` templatize_host | ✅ | 已有主机模板化能力；C 类标识依赖 F-23 |

### W-US-17 / W-US-18 · 安全
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. 仓库日志源门控范围 | README §3、01 R4、02 §5.1 vs 05 Q4/G11 | ❌ | 前三处写「可执行类」，Q4/G11 推荐「全部」，**口径冲突** → **F-20** |
| 2. seed 捕获的新密钥 | — | ❌ | → **F-22** |
| 3. 日志 PII | — | ⚠️ | → **F-27** |

### W-US-20 · 云电脑验收
| 步骤 | 涉及 | 判定 | 说明 |
| :--- | :--- | :---: | :--- |
| 1. W01–W18 覆盖 | 03 §4.2 | ⚠️ | 缺：日志源自检（F-26）、dry-run（F-25）、篡改拒收（F-03）、脱敏快照回填（F-01）、阶段字段（F-08）场景 |
| 2. 缺 Docker 降级 | 05 Q7 | ✅ | |

### 走查统计

| 判定 | 步骤数 |
| :---: | :---: |
| ✅ 通过 | 13 |
| ⚠️ 有缺口 | 23 |
| ❌ 断裂 | 24 |

**结论**：业务方向与安全姿态正确，但**发布回流主路径（US-12）在现有设计下走不通**（F-01 + F-02 + F-03 三处同时断裂），且 test 侧日志能力缺失（F-04）导致 R8 无法落地。必须在 Phase 0 之前修订。

---

## 五、问题清单与修改建议

### 5.1 P0 —— 不修则核心故事走不通

| 编号 | 问题 | 证据 | 影响故事 | 修改建议 | 回写位置 |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **F-01** | 复现包强制脱敏，replay 照常外发 `[REDACTED]` 凭据，本地必 401 | `replayer.rs:132-137`；`incident.rs:174` | US-12 | `replay` 新增 `-e/--env` 与 `--var`：对快照中值为 `[REDACTED]` 的请求头 / 字段，按 **`HttpGenerator` 同一套凭据变量命名规则**（SSOT，不另造映射）回填；**任一 `[REDACTED]` 未回填 → 发请求前 exit 2**（发送 `[REDACTED]` 本身就是脏请求） | 01 R5、02 新增 §4.4 |
| **F-02** | replay 原样重发生产业务 ID，跨环境的状态机故障无法复现 | README §2；01 US-1 | US-12、US-14 | **明确两条回流路径分工**：`replay` = 同环境 / 无状态请求的对比重放；`t repro.http` = 跨环境重建数据与状态。README 闭环图与 01 US-1 改为「跨环境默认走 `repro.http`」，replay 输出中检测到写方法（POST/PUT/PATCH/DELETE）时提示改用 `repro.http` | README §2、01 §4 |
| **F-03** | `replay <DIR>` 直接读文件报错；消费端不校验 digest | `snapshot_legacy.rs:31-41` | US-11、US-12 | 新增 `history::incident::open_incident_bundle(dir) -> Result<VerifiedBundle>`：读 manifest → 逐件校验 `artifact_digests` → 返回快照路径 / repro 路径 / 日志清单；缺件或摘要不符返回 `IncidentBundleError`（已在 exit 2 白名单）。`replay` 与后续消费者统一走此入口 | 02 §4、03 L1 |
| **F-04** | 只有 `replay` 有日志旗标，`test` 没有，R8 的 `logs/` 无从产生 | 01 R5；04 C1-4 | US-09、US-10、US-22 | 定义一个 `LogCollectArgs`（clap `#[command(flatten)]`）：`--log-source`（可重复）、`--log-wait-ms`、`--max-log-fetches`、`--allow-project-log-sources`、`--no-trace-inject`，**`test` 与 `replay` 共用**（DRY）；R5 拆为「R5a 公共日志采集参数」「R5b replay 接入」「R5c test 接入」 | 01 R5、02 §2、04 C1-4 |
| **F-05** | `repro.http` 前置链算法不可实现：无请求级依赖；副作用步骤被剪；从脱敏快照生成会让溯源失效；变量头重复造 | `parser/types.rs:256`；`generator/http.rs:57-97` | US-14、US-16 | **MVP 采用「文件前缀闭包」**：失败请求所在文件中，从第 1 条到失败条目的全部非 teardown 请求 + 该文件 `@depends-on` 上游文件的全部非 teardown 请求。简单、确定、不丢副作用；「最小化剪枝」降为 P1。生成在**内存中用原值**进行（`TestResult` → `HistoryEntry` 适配，放在 `cli/suite_presenter` 编排层），再走 `generate_with_policy` 脱敏；变量清单**复用既有 `# Variables:` 头** | 01 US-7/R8、02 §4.3 |
| **F-06** | `@seed ensure` 无法确定探测目标 | 01 §3 A 行；02 §3.2 | US-02、US-06 | 语法定为 `# @seed ensure [<probe-url>]`：`PUT/PATCH` 省略时探测同 URL 的 `GET`；`POST` **必须**显式给出探测 URL，否则 ParseError exit 2。判定：探测 2xx → 跳过写；404 → 执行写；其余状态 → seed 失败 | 01 §3、02 §3.2 |
| **F-07** | C 类缺变量走现有 `strict_vars` 得到 exit 1，与 exit 2 契约冲突 | `executor.rs:361-377`；`batch.rs:106-113`；`main.rs:21-27` | US-06 | Stage 1 在执行前对全部 `Site` 请求**预渲染检查**未解析变量，命中即 `return Err(RupostError::SeedInputError(..))`（不经过 executor 的 `TestResult::error` 路径），并把该变体加入 `main.rs` exit 2 白名单；Q3 的「未外发输入错 = 2」由此真正落地 | 02 §3.2、05 Q3 |

### 5.2 P1 —— 不修会造成返工、口径漂移或安全隐患

| 编号 | 问题 | 证据 | 修改建议 | 回写位置 |
| :---: | :--- | :--- | :--- | :--- |
| **F-08** | seed 结果无身份字段，无法排除契约基线、无法让 CI 区分阶段 | `types.rs:69`；`contract.rs:79` | `TestResult` 与报告 JSON、`ExecutionSnapshotEntry` 追加 `phase: ExecutionPhase { Seed(SeedKind), Main, Teardown }`（JSON：`"phase":"seed"`, `"seed_kind":"site"`）；`is_teardown` 保留作兼容并由 `phase` 派生；`contract.rs` 改为按 `phase != Main` 排除 | 02 §3.2/§4 |
| **F-09** | seed 依赖非 seed 捕获变量无静态校验 | 02 §3.2 | 解析完成后做一次静态检查：收集非 seed 请求 `@capture` 的变量名集合，若任一 `@seed` 请求引用其中变量 → ParseError exit 2 并指出行号 | 02 §3.2、03 L1 |
| **F-10** | 预检变量命名空间 / 大小写未定义；环境级差异化无处放；PRD 键名写错 | `types.rs:103-128`；`examples/rupost.toml:5` | ① 明确 `required_vars` 校验的是**合并后的 rupost 变量**（来源：`--var` > `--site-file` > `.env` > `[environments.<env>]`），**区分大小写**，示例统一为小写 `device_sn`；`--site-file` 中的 `DEVICE_SN` 是否折叠为小写需二选一（推荐：原样保留，文档示例统一小写）② 环境差异用 `[preflight.env.<name>]` 追加覆盖全局 `[preflight]` ③ 01 中 `[env.*]` 更正为 `[environments.*]` ④ 03 补 BOM/CRLF 样本 | 01 §3/§4、02 §3.1、03 L1 |
| **F-11** | `preflight --format json` 无数据结构 | 02 §3.1 | 冻结 `PreflightReport { schema_version: "1.0", environment, passed: bool, checks: Vec<PreflightCheck> }`，`PreflightCheck { category: Var\|Pattern\|File\|Cert\|Endpoint, target, outcome: Pass\|Fail\|Skip, message, hint }`；`target` / `message` 必须过脱敏 | 02 §3.1 |
| **F-12** | `LogQuery.since_secs` 是 `start_ts` 的派生值，`wait_ms` 重试后会过期 | 02 §2.2 | 删除该字段，由 `cli_preset` / `cmd` 适配器在**执行时刻**计算 `now - start_ts + 余量`；插件协议同理只传绝对时间 | 02 §2.2 |
| **F-13** | `LogFetchResult` 无法区分「源报错 / 无命中 / 命中」；事件无时间戳 | 02 §2.2 | 改为 `status: LogFetchStatus { Matched, NoMatch, SourceError }` + `match_mode: Option<LogMatchMode>`（仅 Matched 时有值）+ `events: Vec<LogEvent { timestamp: Option<DateTime<Utc>>, text: String }>`；`warning` 保留作人类可读补充 | 02 §2.2 |
| **F-14** | manifest 日志清单无法关联请求；文件名有歧义；现有字段精确测试会红 | `incident.rs:43`、`:280-341` | `log_artifacts: Vec<LogArtifact { file, file_path, request_number, source_name, status, match_mode, truncated }>`；文件名 `logs/<文件序>-<请求序>-<源名规整>.log`（源名仅保留 `[A-Za-z0-9_-]`）；`artifacts` 保持 3 件套语义，新字段 `#[serde(default, skip_serializing_if = ...)]`，同步演进契约测试 | 02 §4.2、03 L1 |
| **F-15** | `create_incident_bundle` 参数膨胀 | `incident.rs:121-128` | 引入参数对象 `IncidentExtras { repro_http: Option<String>, logs: Vec<(LogArtifact, String)> }`，后续扩展只加字段不改签名（开闭原则） | 02 §4 |
| **F-16** | 关联键字段加错结构体；`TestResult` 无 serde | `model.rs:79` vs `:251`；`types.rs:22` | 落盘字段加在 `ExecutionSnapshotEntry`（`#[serde(default, skip_serializing_if)]`）与 `ReplayEntryResult`；`TestResult` 直接加普通字段；`to_replay_suite` 同步透传 | 02 §4.1 |
| **F-17** | `FailureContext` 在独立 crate；AI 输入预算缺失 | `crates/rupost-ai/src/attribution.rs:25-38` | 在 02 登记 `rupost-ai` crate 变更：追加 `log_excerpt: Option<String>`（serde default）；AI 输入硬上限 4 KiB / 40 行（优先保留首行异常与 `Caused by`）；规则版 `infer_possible_causes` 增加栈特征臂 | 02 §1 ADR-3 后新增 ADR-4 |
| **F-18** | `X-Request-Id` 注入时机与覆盖策略未定义 | 02 §2 | 注入发生在**插件管线（`@sign` 等）之前**，保证签名覆盖注入头；`.http` 已显式声明该头时尊重用户值；replay 时快照录制的 `X-Request-Id` **替换**为新值，原值记入结果 `original_request_id` 便于对照 | 01 R1、02 §2 |
| **F-19** | trace 提取优先级与现有实现相反 | `on_failure.rs:19` | `request_id` 与 `trace_id` 分开提取：`trace_id` = `traceparent` 段 > `x-trace-id`；`request_id` = 响应 `x-request-id` > 注入值；`on_failure::extract_trace_id` 原契约不动 | 01 R1、03 L1 |
| **F-20** | 仓库日志源门控范围口径冲突；多来源优先级未定义 | README §3、01 R4、02 §5.1 vs 05 Q4 | 采纳 Q4-A：仓库 `rupost.toml` 中**全部**日志源默认不用；优先级 CLI 显式 URI > `--log-source <name>` 引用 `~/.rupost/logs.toml` > 项目配置（需旗标）；`--log-source` 值含 `://` 视为 URI，否则视为配置名 | README、01 R4、02 §2/§5 |
| **F-21** | 新错误变体未进 exit 2 白名单；依赖边漏登记；replay 编排未下沉 | `main.rs:21-27`；`architecture_fitness_test.rs:115-128`；`dispatch.rs:182-216` | `PreflightFailed`、`SeedInputError`、`LogSourceError`（仅配置期错误）加入 exit 2；补登记 `("runner","preflight")`、`("runner","logs")`；replay 编排下沉为 `runner::run_replay(ReplayOptions)`，dispatch 只做参数映射 | 02 §5.2 |
| **F-22** | D 类 seed 响应捕获的新密钥未进入脱敏 | `incident.rs:125` | `SeedKind::Secret` 请求的 `@capture` 结果自动加入本次运行的 `secret_values`（喂给 `create_incident_bundle`）与 `RedactionPolicy` 显式值列表；`--var-state` 落盘时对其打印风险提示 | 02 §3.2 |
| **F-23** | C 类硬件标识的脱敏等级未定义 | 01 §3 C 行；05 D8 | 推荐分级：报告 / 快照**保留**（现场排障需要），`repro.http` 与日志附件中**模板化**为 `{{device_sn}}`；在 01 §3 C 行「安全与清理红线」列写明 | 01 §3 |
| **F-24** | 插件注册表无能力分类；`plugin://` 无错误形态 | `src/plugin/registry.rs` | 插件 manifest 追加 `capabilities = ["log_source"]`（缺省视为请求插件），`plugin://` 只调用声明该能力者；响应三态：`{"ok":true,"events":[...]}` / `{"ok":true,"events":[]}` / `{"ok":false,"error":"..."}` | 02 §2.3 Tier 3 |

### 5.3 P2 —— 体验与健壮性增强

| 编号 | 问题 | 修改建议 | 建议排期 |
| :---: | :--- | :--- | :--- |
| **F-25** | 无初始化预览，现场工程师不敢在生产执行 | `--dry-run`（配合 `--seed-only` 或全量）：渲染并打印将发出的请求（脱敏），0 外发，exit 0 | **建议提至 M1**（实现成本低，复用现有渲染 + 未解析检查；对 P3 是信任门槛） |
| **F-26** | 无日志源自检入口 | `rupost logs query --source <name\|uri> [--request-id ID] [--since 5m] [--grep PAT]`：薄封装 `LogPipeline`，同时作为 W17 与 L2 测试的黑盒入口 | **建议提至 M0**（约 0.5 天；没有它 SRE 只能等失败时才发现配置错） |
| **F-27** | 日志未做 PII 掩码 | 日志管道在 `RedactionPolicy` 后追加既有 `mask_pii` | M0 |
| **F-28** | 并行模式时间窗回退结果可能混杂其他请求 | 并行模式且 `TimeWindowPath` 时附加提示；`LogFetchResult` 记录 `concurrent_requests_in_window` 计数 | M0 |

---

## 六、修订影响汇总（拍板后执行）

| 文档 | 需回写的发现 |
| :--- | :--- |
| README | F-02（闭环图分工）、F-20（门控口径） |
| 01 PRD | 用户画像段 + 本文 22 条 US 替换原 US-1~8；F-01/F-04（R5 拆分）、F-05、F-06、F-10、F-18、F-19、F-20、F-23；新增 R13 `logs query`（F-26）、R14 `--dry-run`（F-25） |
| 02 架构 | F-03、F-05~F-09、F-11~F-18、F-20~F-22、F-24、F-27、F-28 |
| 03 测试 | 每条新增 US 对应测试；F-03 篡改拒收、F-01 未回填拒发、F-09 静态校验、F-10 BOM/CRLF、Windows 路径 URI 样本；走查包补 W19–W23 |
| 04 执行计划 | M0 加入 `LogCollectArgs` 共用、`logs query`、`run_replay` 下沉；M1 加入 `--dry-run`、`phase` 字段；工期预估 +1.5~2 天 |
| 05 风险 | Q3/Q4 结论落定；新增待拍板 Q8–Q10（见下） |

## 七、需要拍板的决策（历史 · 已冻结）

> 下表为走查当时的拍板提案；**最终裁决以 [`05 §二`](./05-risks-open-questions-and-gaps.md) Q8–Q12 及 §六 Q13–Q14 为准**。仍开放题见 `05` Q15–Q16。

| # | 决策 | 推荐（已采纳） | 理由 |
| :---: | :--- | :--- | :--- |
| **Q8** | F-01：replay 如何处理脱敏凭据 | **按生成器同名规则 / `redacted_var_hints` 从 `-e/--var` 回填，缺失即 exit 2** | 复用既有知识，不新增映射配置；绝不外发 `[REDACTED]` |
| **Q9** | F-05：`repro.http` 前置链策略 | **MVP 用「文件前缀闭包」，最小化剪枝放 P1** | 确定性强、不丢副作用步骤；体积稍大但可读、可沉淀 |
| **Q10** | F-25 / F-26：`--dry-run` 与 `logs query` 是否进入 MVP | **都进：`logs query` 进 M0，`--dry-run` 进 M1** | 分别是 SRE 与现场工程师的「首次信任」门槛，成本均低于 1 天 |
