//! `rupost replay`（别名 r）：快照重放参数。

use clap::Parser;

#[derive(Parser, Debug)]
pub struct ReplayArgs {
    /// Path to the snapshot JSON file to replay
    #[arg(required = true, value_name = "FILE")]
    pub file: String,

    /// Override base URL target (e.g. http://localhost:8080)
    #[arg(short, long, value_name = "URL")]
    pub target: Option<String>,

    /// 环境名（快照回放上下文兼容；base_url 已由 --target 承载）
    #[arg(short, long, value_name = "NAME")]
    pub env: Option<String>,

    /// Show detailed request/response details
    #[arg(short, long)]
    pub verbose: bool,

    /// Additional leaf key names to exclude from body comparison (comma-separated)
    #[arg(long, value_name = "KEYS")]
    pub ignore_fields: Option<String>,

    /// Disable body comparison (status-code-only semantics)
    #[arg(long)]
    pub status_only: bool,

    /// M0 C1-4：失败条目日志取证源（显式 URI 或 [logs.sources.*] 命名源）
    #[arg(long, value_name = "SOURCE")]
    pub log_source: Option<String>,

    /// 日志抓取预算：最多对前 N 个失败条目触发远程抓取（缺省 5）
    #[arg(long, default_value_t = 5, value_name = "N")]
    pub max_log_fetches: usize,

    /// 允许使用项目 rupost.toml [logs.sources.*]（仓库配置默认拒绝）
    #[arg(long)]
    pub allow_project_log_sources: bool,

    /// 放行工作区本地 ./.rupost/plugins（plugin:// 发现；默认隔离防恶意仓库 RCE）
    #[arg(long)]
    pub allow_project_plugins: bool,

    /// W22：[REDACTED] 头回填变量（KEY=VALUE；缺回填发送前拦截 exit 2，0 外发）
    #[arg(long, value_name = "KEY=VALUE")]
    pub var: Vec<String>,

    /// Explain each failed entry in place (rule baseline + AI attribution when configured)
    #[arg(long, visible_alias = "ai-explain")]
    pub explain: bool,
}
