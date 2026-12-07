//! 无子命令模式派发（空参数 exit 2 与插件/HTTP 内联双模路由裁决）。

use std::process;

use rupost::Result;

use crate::cli::Cli;
use crate::cli::plugin_exec::launch_plugin_command;
use crate::cli::plugin_route::{
    RoutingDecision, builtin_subcommand_names, discover_for_routing, parse_routing_args,
    render_extensions, route,
};
use crate::cli::runner::{self, RunParams};

pub(super) async fn run_inline_mode(cli: Cli) -> Result<()> {
    if cli.args.is_empty() {
        // N8（外部走查 2026-12-07 回流）：无子命令 = 用法错误——契约家族
        // 归位 exit 2（N1/N13/N2 同型），干净 stderr 文案替代 tracing 诊断行
        eprintln!("error: 未提供子命令；请运行 rupost --help 查看可用命令");
        process::exit(2);
    }

    // 03-plugin-spi-and-degradation.md §6.1 双模路由裁决序：内置 > 插件 > HTTP 方法 > 未知 exit 2。
    // 先从 cli.args 剥离 rupost 路由旗标再查表，确保前置/后置均可达插件命令。
    let parsed = parse_routing_args(&cli.args)?;
    let builtins = builtin_subcommand_names();
    let registry = discover_for_routing(parsed.allow_project_plugins);
    match route(&parsed.passthrough, &builtins, &registry) {
        RoutingDecision::PluginCommand(exe_path, name, rest) => {
            let code =
                launch_plugin_command(&registry, &name, &exe_path, &rest, &parsed.allow_env).await;
            process::exit(code);
        }
        RoutingDecision::Unknown(command) => {
            eprintln!(
                "error: 未知命令 '{command}'（内置子命令见 --help；插件命令需先安装 rupost-plugin-<name> 静态 manifest）"
            );
            if !registry.commands.is_empty() {
                eprintln!("可用插件命令：");
                for line in render_extensions(&registry) {
                    eprintln!("{line}");
                }
            }
            process::exit(2);
        }
        RoutingDecision::Inline => {
            let mut params = RunParams::from_cli(&cli);
            params.args = parsed.passthrough;
            runner::run(params).await?;
        }
    }
    Ok(())
}
