//! `rupost preflight` 命令面（M1 C2-2）：部署预检的用户入口。
//!
//! 三值退出码契约：全就绪 exit 0；任一检查不满足 exit 2（`run_cli` 内裁决）；
//! 配置/用法错误（--format 非法、--site-file 不可读、[preflight] 段畸形）
//! 以 `RupostError` 上浮，由 main.rs exit-2 matches! 归流。

use clap::Args;

/// `rupost preflight` 参数面（R6）
#[derive(Debug, Clone, Args)]
pub struct PreflightArgs {
    /// 目标环境（[preflight.env.<env>] 作用域 + [environments.<env>] 变量基座）
    #[arg(short = 'e', long)]
    pub env: Option<String>,

    /// 现场配置文件（C 类硬件/站点变量；优先级 --var > 本文件 > .env > [environments]）
    #[arg(long, value_name = "FILE")]
    pub site_file: Option<String>,

    /// 变量注入（KEY=VALUE；最高优先级）
    #[arg(long, value_name = "KEY=VALUE")]
    pub var: Vec<String>,

    /// 显式 env 文件（缺省回退 .env）
    #[arg(long = "env-file", value_name = "FILE")]
    pub env_file: Option<String>,

    /// 输出格式（terminal | json；stdout 纯文本行 / 纯 JSON，诊断走 stderr）
    #[arg(long, default_value = "terminal")]
    pub format: String,
}

/// `rupost preflight` 执行体（装配 [`rupost::preflight::PreflightOptions`] 后交库内 SSOT）
pub fn run_preflight_command(args: &PreflightArgs) -> rupost::Result<i32> {
    rupost::preflight::run_cli(&rupost::preflight::PreflightOptions {
        env: args.env.clone(),
        site_file: args.site_file.clone(),
        var_specs: args.var.clone(),
        env_file: args.env_file.clone(),
        format: args.format.clone(),
        // 独立子命令：cwd 语义（无套件基点）
        config_base: None,
    })
}
