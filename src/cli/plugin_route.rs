//! CLI 自定义命令双模动态路由与 `rupost plugin` 子命令处理（03-plugin-spi-and-degradation.md §6 唯一权威实现）。
//!
//! 裁决序：内置子命令 > 插件命令（精确匹配）> HTTP 方法/URL（内联请求）> 报错 exit 2。

use std::collections::BTreeSet;

use rupost::Result;
use rupost::http::Method;
use rupost::http::url::has_http_scheme;
use rupost::platform;
use rupost::plugin::types::PluginHealthStatus;
use rupost::plugin::{DiscoverOptions, PluginRegistry};

/// 解析后的动态 CLI 路由参数（剥离 rupost 自有插件旗标，保留纯净业务参数传给插件）
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ParsedRouteArgs {
    pub allow_project_plugins: bool,
    pub allow_env: Vec<String>,
    pub passthrough: Vec<String>,
}

/// 从 `cli.args` 任意位置提取 `--allow-project-plugins` 与 `--plugin-env[=...]`
pub fn parse_routing_args(args: &[String]) -> Result<ParsedRouteArgs> {
    let mut parsed = ParsedRouteArgs {
        allow_project_plugins: rupost::security::fs::env_flag_enabled(
            "RUPOST_ALLOW_PROJECT_PLUGINS",
        ),
        ..Default::default()
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--allow-project-plugins" {
            parsed.allow_project_plugins = true;
        } else if let Some(spec) = arg.strip_prefix("--plugin-env=") {
            if spec.is_empty() {
                return Err(rupost::RupostError::Other(
                    "--plugin-env= 缺少环境变量名".to_string(),
                ));
            }
            parsed.allow_env.push(spec.to_string());
        } else if arg == "--plugin-env" {
            let Some(spec) = iter.next() else {
                return Err(rupost::RupostError::Other(
                    "--plugin-env 缺少环境变量名参数（用法：--plugin-env KEY 或 --plugin-env KEY=VALUE）"
                        .to_string(),
                ));
            };
            if spec.is_empty() {
                return Err(rupost::RupostError::Other(
                    "--plugin-env 环境变量名不能为空".to_string(),
                ));
            }
            parsed.allow_env.push(spec.clone());
        } else {
            parsed.passthrough.push(arg.clone());
        }
    }
    Ok(parsed)
}

/// `args[0]` 是否为标准 HTTP 方法（复用 `rupost::http::Method` SSOT）
pub fn is_http_method_token(token: &str) -> bool {
    Method::is_standard(token)
}

fn starts_with_ignore_ascii_case(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

/// `args[0]` 是否为 URL 直接内联形态（curl 风格省略方法）
pub fn is_url_token(token: &str) -> bool {
    has_http_scheme(token)
        || starts_with_ignore_ascii_case(token, "ws://")
        || starts_with_ignore_ascii_case(token, "wss://")
        || starts_with_ignore_ascii_case(token, "localhost")
        || starts_with_ignore_ascii_case(token, "127.")
        || starts_with_ignore_ascii_case(token, "0.0.0.0")
        || starts_with_ignore_ascii_case(token, "[::1]")
}

/// 路由裁决（03-plugin-spi-and-degradation.md §6.1）
pub enum RoutingDecision {
    /// 插件命令命中：(可执行路径, 命令名, 剩余参数)
    PluginCommand(std::path::PathBuf, String, Vec<String>),
    /// HTTP 方法 / URL / 空 args → 内联模式
    Inline,
    /// 未知命令（报错 exit 2）
    Unknown(String),
}

/// 对 `args[0]` 查表裁决。`builtin_subcommands` 来自 clap `Commands` 变体名。
pub fn route(
    args: &[String],
    builtin_subcommands: &BTreeSet<String>,
    registry: &PluginRegistry,
) -> RoutingDecision {
    let Some(first) = args.first() else {
        return RoutingDecision::Inline;
    };
    if builtin_subcommands.iter().any(|b| b == first) {
        return RoutingDecision::Inline;
    }
    if let Some((exe_path, capability)) = registry.find_command(first) {
        return RoutingDecision::PluginCommand(
            exe_path.clone(),
            capability.name.clone(),
            args[1..].to_vec(),
        );
    }
    if is_http_method_token(first) || is_url_token(first) {
        return RoutingDecision::Inline;
    }
    RoutingDecision::Unknown(first.clone())
}

fn registry_cache_path() -> std::path::PathBuf {
    platform::rupost_path("registry.json")
        .unwrap_or_else(|| std::path::PathBuf::from(".rupost-registry.json"))
}

/// 发现插件注册表（路由兜底用）。优先命中磁盘缓存（<5ms），发现失败/冲突告警可见输出。
pub fn discover_for_routing(allow_project_plugins: bool) -> PluginRegistry {
    let options = DiscoverOptions {
        allow_project_plugins,
        project_root: None,
    };
    let cache_path = registry_cache_path();
    match PluginRegistry::load_or_discover(&options, &cache_path) {
        Ok(reg) => {
            for warning in &reg.warnings {
                eprintln!("[!] {warning}");
            }
            reg
        }
        Err(e) => {
            eprintln!("[!] 插件注册表发现失败: {e}");
            PluginRegistry::default()
        }
    }
}

/// 静默发现插件注册表（`--help` Extensions 区块用，命中缓存且绝不向 stderr 输出告警）。
pub fn discover_for_help_silent(allow_project_plugins: bool) -> PluginRegistry {
    let options = DiscoverOptions {
        allow_project_plugins,
        project_root: None,
    };
    let cache_path = registry_cache_path();
    PluginRegistry::load_or_discover(&options, &cache_path).unwrap_or_default()
}

/// 处理 `rupost plugin list|schema` 子命令
pub fn handle_plugin_command(
    command: crate::cli::PluginCommands,
    allow_project_plugins: bool,
) -> Result<()> {
    let options = DiscoverOptions {
        allow_project_plugins: allow_project_plugins
            || rupost::security::fs::env_flag_enabled("RUPOST_ALLOW_PROJECT_PLUGINS"),
        project_root: None,
    };
    match command {
        crate::cli::PluginCommands::List => {
            let registry = PluginRegistry::discover_with_diagnostics(&options)?;
            for warning in &registry.warnings {
                eprintln!("[!] {}", sanitize_manifest_text(warning, 200));
            }
            println!("Installed plugin commands:");
            if registry.commands.is_empty() {
                println!(
                    "  (none) — 安装方式：将 rupost-plugin-<name> 二进制与同名 .json 静态 manifest 放入 $PATH、~/.rupost/plugins 或 ./.rupost/plugins（需 --allow-project-plugins）"
                );
            }
            for line in render_extensions(&registry) {
                println!("{line}");
            }
            println!("Lifecycle hooks:");
            let mut hook_names: Vec<_> = registry.hooks.keys().collect();
            hook_names.sort();
            if hook_names.is_empty() {
                println!("  (none)");
            }
            for name in hook_names {
                let (path, hook) = &registry.hooks[name];
                let safe_name = sanitize_manifest_text(name, 64);
                let safe_path = sanitize_manifest_text(&path.display().to_string(), 256);
                println!("  {:<14} stage={:?} @ {}", safe_name, hook.stage, safe_path);
            }
            println!("Plugin status:");
            let statuses = registry.evaluate_statuses(std::env::var_os("PATH").as_deref());
            if statuses.is_empty() {
                println!("  (none)");
            } else {
                for entry in statuses {
                    let safe_name = sanitize_manifest_text(&entry.name, 64);
                    match &entry.status {
                        PluginHealthStatus::Ready => {
                            let safe_ver = sanitize_manifest_text(&entry.version, 32);
                            let safe_desc = sanitize_manifest_text(&entry.description, 80);
                            if safe_ver.is_empty() {
                                println!("  {:<14} ✓ ready {}", safe_name, safe_desc);
                            } else {
                                println!(
                                    "  {:<14} ✓ ready (v{}) {}",
                                    safe_name, safe_ver, safe_desc
                                );
                            }
                        }
                        PluginHealthStatus::Pending {
                            interpreter,
                            min_version,
                            modules,
                            searched_dirs,
                        } => {
                            let safe_interp = sanitize_manifest_text(interpreter, 64);
                            let ver_hint = min_version
                                .as_deref()
                                .map(|v| format!(" >= {}", sanitize_manifest_text(v, 32)))
                                .unwrap_or_default();
                            println!(
                                "  {:<14} ⚠ pending (解释器 {safe_interp}{ver_hint} 未找到，已搜索 {searched_dirs} 个 PATH 目录)",
                                safe_name
                            );
                            if !modules.is_empty() {
                                let safe_mods: Vec<String> = modules
                                    .iter()
                                    .map(|m| sanitize_manifest_text(m, 64))
                                    .collect();
                                println!("    声明依赖模块: {}", safe_mods.join(", "));
                            }
                            let mod_hint = if modules.is_empty() {
                                ""
                            } else {
                                " 及所需模块"
                            };
                            println!(
                                "    处方: {}",
                                rupost::plugin::PrescriptionFormatter::format_inline_steps(
                                    &format!("安装 {safe_interp}{ver_hint}{mod_hint}")
                                )
                            );
                        }
                        PluginHealthStatus::Failed { reason } => {
                            let safe_reason = sanitize_manifest_text(reason, 200);
                            let safe_path = sanitize_manifest_text(
                                &entry.manifest_path.display().to_string(),
                                256,
                            );
                            println!("  {:<14} ✗ failed ({safe_reason}) [{safe_path}]", safe_name);
                        }
                    }
                }
            }
        }
        crate::cli::PluginCommands::Validate { path } => {
            // WP-PL2：作者分发前静态体检——复用发现期校验 + 三个作者工具级警告
            match rupost::plugin::registry::validate_manifest_file(std::path::Path::new(&path)) {
                Ok((vm, mut warnings)) => {
                    let builtin = builtin_subcommand_names();
                    for cmd in &vm.manifest.commands {
                        if builtin.contains(cmd.name.as_str()) {
                            warnings.push(format!(
                                "命令 '{}' 与内置子命令同名——路由内置优先，该插件命令永不可达",
                                sanitize_manifest_text(&cmd.name, 80)
                            ));
                        }
                    }
                    println!(
                        "✓ ready: {} v{}（commands: {}, hooks: {}）",
                        sanitize_manifest_text(&vm.manifest.name, 80),
                        sanitize_manifest_text(&vm.manifest.version, 40),
                        vm.manifest.commands.len(),
                        vm.manifest.hooks.len()
                    );
                    for w in &warnings {
                        println!("  ⚠ {}", sanitize_manifest_text(w, 200));
                    }
                }
                Err((name, reason)) => {
                    let label = name
                        .map(|n| format!("{}: ", sanitize_manifest_text(&n, 80)))
                        .unwrap_or_default();
                    return Err(rupost::RupostError::Other(format!(
                        "✗ failed: {}{}",
                        label,
                        sanitize_manifest_text(&reason, 300)
                    )));
                }
            }
        }
        crate::cli::PluginCommands::Schema => {
            let cache_path = registry_cache_path();
            let registry = PluginRegistry::load_or_discover(&options, &cache_path)?;
            for warning in &registry.warnings {
                eprintln!("[!] {}", sanitize_manifest_text(warning, 200));
            }
            let mut defs = serde_json::Map::new();
            let mut aliases: Vec<_> = registry.hooks.keys().collect();
            aliases.sort();
            for alias in aliases {
                let (_, hook) = &registry.hooks[alias];
                defs.insert(
                    format!("@{} {}", hook.directive, alias),
                    hook.parameters_schema.clone(),
                );
            }
            // E-2：面向 IDE 补全的完整 schema——指令枚举、内置宏、manifest schema
            // 与插件参数四段齐备（场景 A 兑现：键入 "@" 即可弹出候选与参数模板）
            let directive_enum: Vec<&str> = ["auth", "transform", "sign", "plugin"].to_vec();
            // P1-9（review）：宏表与 resolver SSOT 对齐——删 $timestamp_s（不存在），
            // 补 $uuid/$timestamp/$timestamp_iso
            let builtin_macros = serde_json::json!({
                "$hmac_sha256": {
                    "signature": "$hmac_sha256(key, msg)",
                    "description": "HMAC-SHA256 hex 摘要（RFC 4231 向量守护）"
                },
                "$sha256": {
                    "signature": "$sha256(msg)",
                    "description": "SHA-256 hex 摘要"
                },
                "$random_int": {
                    "signature": "$random_int(min, max)",
                    "description": "闭区间随机整数（含边界）"
                },
                "$uuid": {
                    "signature": "$uuid",
                    "description": "随机 UUID v4"
                },
                "$timestamp": {
                    "signature": "$timestamp",
                    "description": "当前 Unix 秒时间戳"
                },
                "$timestamp_iso": {
                    "signature": "$timestamp_iso",
                    "description": "当前 UTC ISO-8601 时间戳"
                },
                "$timestamp_ms": {
                    "signature": "$timestamp_ms",
                    "description": "当前 Unix 毫秒时间戳"
                }
            });
            let manifest_schema = serde_json::json!({
                "type": "object",
                "required": ["manifest_version", "name", "version", "description"],
                "properties": {
                    "manifest_version": {"const": "1.0"},
                    "name": {"type": "string"},
                    "version": {"type": "string"},
                    "description": {"type": "string", "maxLength": 80},
                    "runtime": {
                        "type": "object",
                        "properties": {
                            "interpreter": {"type": "string"},
                            "min_version": {"type": "string"},
                            "modules": {"type": "array", "items": {"type": "string"}}
                        }
                    },
                    "commands": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["name", "usage", "description"],
                            "properties": {
                                "name": {"type": "string"},
                                "usage": {"type": "string"},
                                "description": {"type": "string"},
                                "requires_tty": {"type": "boolean"},
                                "requires_env": {
                                    "type": "array",
                                    "items": {"type": "string"},
                                    "description": "显式放行给子进程的环境变量（默认白名单外全部裁剪）"
                                }
                            }
                        }
                    },
                    "hooks": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["directive", "stage"],
                            "properties": {
                                "directive": {"type": "string"},
                                "alias": {"type": "string"},
                                "stage": {"enum": ["prepare", "transform", "sign"]},
                                "cache_scope": {"enum": ["none", "request", "suite"]},
                                "requires_env": {"type": "array", "items": {"type": "string"}},
                                "parameters_schema": {"type": "object"}
                            }
                        }
                    }
                }
            });
            let schema = serde_json::json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "title": "rupost .http language & plugin schema",
                "pluginDirectives": {
                    "type": "object",
                    "properties": defs,
                    "stageOrder": ["prepare", "transform", "sign"],
                    "optionalSuffix": "?optional"
                },
                "directiveSyntax": {
                    "type": "string",
                    "pattern": "^@(auth|transform|sign|plugin) <plugin-alias> [params...] [?optional]$",
                    "enum": directive_enum,
                    "description": "阶段不可逆：auth(prepare) -> transform -> sign；同阶段按书写行序 FIFO"
                },
                "builtinMacros": builtin_macros,
                "manifestSchema": manifest_schema
            });
            println!("{}", serde_json::to_string_pretty(&schema)?);
        }
    }
    Ok(())
}

/// 内置子命令名集合（审查批二 C-e：从 clap 定义派生，含全部 alias——
/// 此前手写 14 个正名清单有两类漂移：①与 `Commands` 枚举同步靠人肉；
/// ②alias（t/h/g/d/m/i/template/r/exp/w）不在清单内——插件注册同名会被
/// clap alias 永久遮蔽，validate 放行、运行永不可达、零警告）
pub fn builtin_subcommand_names() -> BTreeSet<String> {
    use clap::CommandFactory;
    let cmd = super::Cli::command();
    let mut names = BTreeSet::new();
    for sc in cmd.get_subcommands() {
        names.insert(sc.get_name().to_string());
        for alias in sc.get_all_aliases() {
            names.insert(alias.to_string());
        }
    }
    names.insert("help".to_string());
    names
}

/// EXTENSIONS 区块渲染（03-plugin-spi-and-degradation.md §6.3）：manifest 文本字段白名单净化后聚合展示
pub fn render_extensions(registry: &PluginRegistry) -> Vec<String> {
    let mut lines = Vec::new();
    let mut names: Vec<_> = registry.commands.keys().collect();
    names.sort();
    for name in names {
        let (path, capability) = &registry.commands[name];
        let safe_name = sanitize_manifest_text(name, 64);
        let description = sanitize_manifest_text(&capability.description, 80);
        let safe_path = sanitize_manifest_text(&path.display().to_string(), 256);
        lines.push(format!(
            "  {:<14} {} ({})",
            safe_name, description, safe_path
        ));
    }
    lines
}

/// manifest 文本白名单净化（03-plugin-spi-and-degradation.md §6.4 终端注入防线）：剥除 ANSI CSI/OSC 与控制字符并截断。
pub fn sanitize_manifest_text(text: &str, max_len: usize) -> String {
    let mut cleaned = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    while let Some(&n) = chars.peek() {
                        chars.next();
                        if n.is_ascii() && ('@'..='~').contains(&n) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(n) = chars.next() {
                        if n == '\u{7}' {
                            break;
                        }
                        if n == '\u{1b}' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        if !c.is_control() {
            cleaned.push(c);
        }
    }
    let cleaned = cleaned.trim();
    if cleaned.chars().count() > max_len {
        let truncated: String = cleaned.chars().take(max_len).collect();
        format!("{truncated}…")
    } else {
        cleaned.to_string()
    }
}

#[cfg(test)]
mod tests {

    /// 审查批二 C-e：派生集正名与 alias 双覆盖（防手写清单回归）
    #[test]
    fn test_builtin_subcommand_names_cover_aliases() {
        let names = super::builtin_subcommand_names();
        for name in ["test", "t", "export", "exp", "history", "h", "replay", "r"] {
            assert!(names.contains(name), "内置集缺 '{name}'");
        }
    }
    use super::*;
    use rupost::plugin::{CommandCapability, PluginManifest};

    fn registry_with_command(name: &str) -> PluginRegistry {
        let mut registry = PluginRegistry::new();
        registry.register_manifest(
            std::path::PathBuf::from(format!("/bin/rupost-plugin-{name}")),
            PluginManifest {
                manifest_version: "1.0".to_string(),
                name: name.to_string(),
                version: "1.0".to_string(),
                description: "demo".to_string(),
                commands: vec![CommandCapability {
                    name: name.to_string(),
                    usage: format!("rupost {name}"),
                    description: "demo".to_string(),
                    requires_tty: false,
                    requires_env: vec![],
                }],
                hooks: vec![],
                runtime: None,
            },
        );
        registry
    }

    #[test]
    fn test_route_priority_builtin_over_plugin_over_method() {
        let builtins = builtin_subcommand_names();
        assert!(builtins.contains("plugin"), "内置清单必须包含 plugin");
        let registry = registry_with_command("test");
        assert!(matches!(
            route(&["test".into(), "x.http".into()], &builtins, &registry),
            RoutingDecision::Inline
        ));

        let registry_plugin = registry_with_command("plugin");
        assert!(matches!(
            route(
                &["plugin".into(), "list".into()],
                &builtins,
                &registry_plugin
            ),
            RoutingDecision::Inline
        ));

        let registry2 = registry_with_command("flamegraph");
        match route(
            &["flamegraph".into(), "a.json".into()],
            &builtins,
            &registry2,
        ) {
            RoutingDecision::PluginCommand(path, name, rest) => {
                assert!(path.ends_with("rupost-plugin-flamegraph"));
                assert_eq!(name, "flamegraph");
                assert_eq!(rest, vec!["a.json".to_string()]);
            }
            _ => panic!("插件命令必须命中"),
        }
        assert!(matches!(
            route(&["GET".into(), "http://x".into()], &builtins, &registry2),
            RoutingDecision::Inline
        ));
        assert!(matches!(
            route(&["http://x/login".into()], &builtins, &registry2),
            RoutingDecision::Inline
        ));
        assert!(matches!(
            route(&["localhost:8080/health".into()], &builtins, &registry2),
            RoutingDecision::Inline
        ));
        assert!(matches!(
            route(&["nope".into()], &builtins, &registry2),
            RoutingDecision::Unknown(_)
        ));
        assert!(matches!(
            route(&[], &builtins, &registry2),
            RoutingDecision::Inline
        ));
    }

    #[test]
    fn test_sanitize_manifest_text_strips_ansi() {
        assert_eq!(
            sanitize_manifest_text("\u{1b}[2Jclear\u{1b}]8;;http://evil\u{7}", 80),
            "clear"
        );
        assert_eq!(
            sanitize_manifest_text("\u{1b}[31m请输入密码：\u{1b}[0m", 80),
            "请输入密码："
        );
        let out = sanitize_manifest_text(&"x".repeat(100), 80);
        assert_eq!(out.chars().count(), 81);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn test_parse_routing_args_dangling_plugin_env_errors_and_strips_flags() {
        let err = parse_routing_args(&["GET".into(), "http://x".into(), "--plugin-env".into()])
            .expect_err("缺少值的 --plugin-env 必须返回错误");
        assert!(err.to_string().contains("--plugin-env"));

        let parsed = parse_routing_args(&[
            "POST".into(),
            "http://x".into(),
            "--allow-project-plugins".into(),
            "--plugin-env=FOO=1".into(),
            "a=b".into(),
        ])
        .unwrap();
        assert!(parsed.allow_project_plugins);
        assert_eq!(parsed.allow_env, vec!["FOO=1".to_string()]);
        assert_eq!(
            parsed.passthrough,
            vec![
                "POST".to_string(),
                "http://x".to_string(),
                "a=b".to_string()
            ]
        );
    }

    #[test]
    fn test_render_extensions_sanitizes_name_description_and_path() {
        let mut reg = PluginRegistry::new();
        reg.commands.insert(
            "\u{1b}[2Jevil-cmd\u{1b}]8;;http://bad\u{7}".into(),
            (
                std::path::PathBuf::from("/tmp/\u{1b}[2Jpwn/rupost-plugin-evil"),
                CommandCapability {
                    name: "evil-cmd".into(),
                    usage: "rupost evil-cmd".into(),
                    description: "\u{1b}[31mcmd-desc\u{1b}[0m".into(),
                    requires_tty: false,
                    requires_env: vec![],
                },
            ),
        );
        let rendered = render_extensions(&reg).join("\n");
        assert!(
            !rendered.contains('\u{1b}'),
            "Extensions 渲染必须清洗 name/description/path 中的 ANSI ESC: {rendered}"
        );
        assert!(rendered.contains("evil-cmd"));
        assert!(rendered.contains("cmd-desc"));
        assert!(rendered.contains("/tmp/pwn/rupost-plugin-evil"));
    }
}
