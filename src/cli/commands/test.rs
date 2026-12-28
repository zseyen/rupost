//! `rupost test`（别名 t）：批量测试执行参数。
//!
//! Help 分层（P1-6）：常用旗标保持默认 Options 区靠前；日志取证 / seed /
//! 插件严格 / 脱敏覆盖等归入 Advanced 标题组——不改名、不删除，仅 clap 分组。

use clap::Parser;

#[derive(Parser, Debug)]
pub struct TestArgs {
    /// Paths to .http/.md files or directories containing them
    #[arg(required = true, value_name = "PATHS")]
    pub paths: Vec<String>,

    /// Environment name (e.g., dev, staging, prod)
    #[arg(short, long)]
    pub env: Option<String>,

    /// Variable overrides (key=value)
    #[arg(long, value_name = "KEY=VALUE")]
    pub var: Vec<String>,

    /// Path to a local environment file (e.g., .env)
    #[arg(long, value_name = "FILE")]
    pub env_file: Option<String>,

    /// 现场/硬件变量文件（如 site-hw.env；覆盖环境配置，低于 CLI --var）
    #[arg(long, value_name = "FILE")]
    pub site_file: Option<String>,

    /// 报告输出格式 (terminal, json, html 或 junit/xml)
    #[arg(long, default_value = "terminal")]
    pub report: String,

    /// 将测试报告额外写入指定文件（支持 .json 或 .html 自动识别，不干扰终端输出）
    #[arg(long, value_name = "FILE")]
    pub report_file: Option<String>,

    /// 按文件粒度早停：遇到第一个失败文件后停止后续文件（同文件内剩余请求仍执行以保留完整单文件诊断）
    #[arg(long)]
    pub fail_fast: bool,

    /// E-4：未解析 {{var}} 拒绝外发（默认警告 + 字面量发送；CI 可开启硬门禁）。
    /// 注意：body/URL 中合法的 {{ }} 字面量（webhook 模板等）也会被拦截
    #[arg(long)]
    pub strict_vars: bool,

    /// WP-4 故障复现包：仅在运行失败时创建该目录（manifest/report/snapshot，
    /// 另含 repro.http 与可选 logs/；强制脱敏、绝不覆盖——目录必须不存在；
    /// 与 --save-snapshot 相互独立）
    #[arg(long, value_name = "DIR")]
    pub incident_out: Option<String>,

    /// WP-P2b 契约漂移基线：首跑创建基线；后续运行对比漂移（stderr 摘要）并更新。
    /// 只记录确定性字段：断言原文与通过与否，不记录响应值；漂移不改变退出码。
    #[arg(long, value_name = "FILE")]
    pub contract_baseline: Option<String>,

    /// 契约漂移门禁（PRD 2026-11-29-gate-closure R2）：漂移（缺失/由通过转为失败）
    /// 非零时整体判失败 exit 1；红时基线保留不吸收漂移。requires --contract-baseline。
    #[arg(long, requires = "contract_baseline")]
    pub contract_strict: bool,

    /// 执行模式 (sequential 或 parallel)
    #[arg(long, default_value = "sequential")]
    pub mode: String,

    /// 并行模式下的并发数（上限 256，超限截断；0 视为用法错误）
    #[arg(long, default_value = "4")]
    pub concurrency: usize,

    /// Show detailed request/response information
    #[arg(short, long)]
    pub verbose: bool,

    /// 只运行单个请求：文件内序号 (3) 或 @name (@login)；也可用 path#3 片段语法
    #[arg(long, value_name = "N|@NAME")]
    pub only: Option<String>,

    /// `--only` 时先执行目标文件的 @depends-on 依赖闭包（免重填：上游登录/取号自动先跑）
    #[arg(long)]
    pub with_deps: bool,

    /// 对每个失败请求输出原位原因分析与修复建议（兼容 --ai-explain 与 RUPOST_AI_EXPLAIN=1）
    #[arg(long, visible_alias = "ai-explain")]
    pub explain: bool,

    /// 在批量测试汇总后输出失败根因聚类分诊报告
    #[arg(long)]
    pub triage: bool,

    // --- Advanced: log forensics ---
    /// M0 C1-4：失败条目日志取证源（显式 URI 或 [logs.sources.*] 命名源；
    /// 缺省关闭——设置后失败条目按预算抓取日志摘要注入报告/stdout）
    #[arg(long, value_name = "SOURCE", help_heading = "Advanced: log forensics")]
    pub log_source: Option<String>,

    /// 日志抓取预算：最多对前 N 个失败条目触发远程抓取（缺省 5）
    #[arg(
        long,
        default_value_t = 5,
        value_name = "N",
        help_heading = "Advanced: log forensics"
    )]
    pub max_log_fetches: usize,

    /// 允许使用项目 rupost.toml [logs.sources.*]（仓库配置默认拒绝）
    #[arg(long, help_heading = "Advanced: log forensics")]
    pub allow_project_log_sources: bool,

    // --- Advanced: seed & preflight ---
    /// M1 C2-2（R6）：套件前先跑部署预检——任一不满足即短路 exit 2，不进 @seed/主测试
    #[arg(long, help_heading = "Advanced: seed & preflight")]
    pub preflight: bool,

    /// M1 C2-3（W11）：仅执行 Stage 1（@seed 前置准备）后退出——主测试与
    /// teardown 不执行（0 业务外发）
    #[arg(
        long,
        conflicts_with = "skip_seed",
        help_heading = "Advanced: seed & preflight"
    )]
    pub seed_only: bool,

    /// M1 C2-3（W12）：跳过 Stage 1 直进主测试（seed 占位 skipped，teardown 照常）
    #[arg(long, help_heading = "Advanced: seed & preflight")]
    pub skip_seed: bool,

    /// M1 C2-3：Stage 1 只执行 @name 含该子串的 seed 请求
    #[arg(long, value_name = "NAME", help_heading = "Advanced: seed & preflight")]
    pub seed_filter: Option<String>,

    /// M1 C2-3（W20）：渲染脱敏预演——0 外发 exit 0（@seed site 变量预检照常生效）
    #[arg(long, help_heading = "Advanced: seed & preflight")]
    pub dry_run: bool,

    // --- Advanced: plugins ---
    /// 插件缺失/失败时降级为警告跳过，请求按 .http 原样外发（03-plugin-spi-and-degradation.md §2；现场排障）
    #[arg(long, help_heading = "Advanced: plugins")]
    pub allow_missing_plugins: bool,

    /// CI 严格门禁：发生任何插件降级 → 整体判失败 exit 1（03-plugin-spi-and-degradation.md §10.5）
    #[arg(long, help_heading = "Advanced: plugins")]
    pub strict_plugins: bool,

    /// 单次插件调用超时秒数（默认 5；SigV4 STS 冷启动等慢插件可调大）
    #[arg(
        long,
        value_name = "SEC",
        default_value_t = 5,
        help_heading = "Advanced: plugins"
    )]
    pub plugin_timeout: u64,

    /// 显式放行插件子进程环境变量（manifest requires_env 声明外；KEY=VALUE）
    #[arg(long, value_name = "KEY=VALUE", help_heading = "Advanced: plugins")]
    pub plugin_env: Vec<String>,

    /// 放行工作区本地 ./.rupost/plugins 插件（默认隔离，防恶意仓库 RCE）
    #[arg(long, help_heading = "Advanced: plugins")]
    pub allow_project_plugins: bool,

    // --- Advanced: snapshot & masking ---
    /// File path to save HTTP request/response snapshot
    #[arg(
        long,
        value_name = "FILE",
        help_heading = "Advanced: snapshot & masking"
    )]
    pub save_snapshot: Option<String>,

    /// 强制对 --save-snapshot 快照脱敏（覆盖 rupost.toml [history] mode 配置）
    #[arg(
        long,
        conflicts_with = "no_mask_secrets",
        help_heading = "Advanced: snapshot & masking"
    )]
    pub mask_secrets: bool,

    /// 强制对 --save-snapshot 快照保留明文（覆盖 [history] mode = "redacted"；不影响强制脱敏的 --incident-out）
    #[arg(
        long,
        conflicts_with = "mask_secrets",
        help_heading = "Advanced: snapshot & masking"
    )]
    pub no_mask_secrets: bool,

    /// S-3 按值掩码：快照中精确命中的值替换为 [REDACTED]（可多次；独立于 --mask-secrets 生效）
    #[arg(
        long,
        value_name = "VALUE",
        help_heading = "Advanced: snapshot & masking"
    )]
    pub mask_secret_value: Vec<String>,

    /// 单响应体录入快照的上限字节（默认 262144=256KB；防 OOM，截断部分以 SHA-256 摘要验真）
    #[arg(
        long,
        value_name = "BYTES",
        help_heading = "Advanced: snapshot & masking"
    )]
    pub max_snapshot_body_bytes: Option<usize>,

    /// 时序采集模式（02-artifact-contract-for-plugins.md §2 契约）：仅支持 `off`——关闭时序采集，快照 timing_waterfall=null、timing_source=none
    #[arg(
        long,
        value_name = "MODE",
        help_heading = "Advanced: snapshot & masking"
    )]
    pub timing: Option<String>,

    // --- Advanced: session & hooks ---
    /// Disable automatic cookie handling
    #[arg(long, help_heading = "Advanced: session & hooks")]
    pub no_cookies: bool,

    /// File path for persistent cookie storage
    #[arg(long, value_name = "FILE", help_heading = "Advanced: session & hooks")]
    pub cookie_file: Option<String>,

    /// 失败时执行的 shell 命令（每个失败请求一次；env: RUPOST_FAILED_URL/STATUS/TRACE_ID）。
    /// 非 TTY（CI/Agent）环境默认不执行；确认脚本可信请加 `--allow-exec`
    #[arg(long, value_name = "CMD", help_heading = "Advanced: session & hooks")]
    pub on_failure: Option<String>,

    /// 显式放行非 TTY 环境执行 `--on-failure` 外部命令（M0-Pre B4 安全门控）
    #[arg(long, help_heading = "Advanced: session & hooks")]
    pub allow_exec: bool,

    /// 捕获变量持久化文件（免重填：结束落盘 @capture/插件变量，下次运行回灌补缺；默认 .rupost/vars.json）。
    /// CLI `--var` 注入键默认不落盘（M0-Pre B1：防密钥面随文件漂移）
    #[arg(
        long,
        value_name = "FILE",
        num_args = 0..=1,
        default_missing_value = ".rupost/vars.json",
        help_heading = "Advanced: session & hooks"
    )]
    pub var_state: Option<String>,

    /// 显式危险开关：CLI `--var` 注入键随 var-state 落盘（M0-Pre B1；默认排除）
    #[arg(long, help_heading = "Advanced: session & hooks")]
    pub var_state_include_cli: bool,
}
