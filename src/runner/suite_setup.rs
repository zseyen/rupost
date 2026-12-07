use crate::Result;
use crate::RupostError;
use crate::diagnostics::{StderrWarningSink, WarningSeverity, WarningSink};
use crate::middleware::resolve_cookie_path;
use crate::plugin::pipeline::PluginRuntimeOptions;
use crate::plugin::{
    DiscoverOptions, PluginRegistry, extract_authorized_env_keys, parse_plugin_env_specs,
};
use crate::runner::executor_factory::discover_plugin_registry;
use crate::runner::{TestExecutor, TestSuiteOptions};
use crate::security::fs::env_flag_enabled;
use crate::variable::var_state::{backfill_missing, load_var_state};
use crate::variable::{ConfigLoader, EnvFileParser, VariableContext, parse_var_specs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// 加载工作区配置、环境变量文件、现场 `--site-file` 与 `--var` 覆盖，构造套件变量上下文。
pub(crate) fn load_suite_context(options: &TestSuiteOptions) -> Result<VariableContext> {
    load_suite_context_with_sink(options, &StderrWarningSink)
}

/// 允许注入 `WarningSink` 的套件变量上下文加载（确定性捕获 `--var-state` 损坏等告警）。
pub(crate) fn load_suite_context_with_sink(
    options: &TestSuiteOptions,
    sink: &dyn WarningSink,
) -> Result<VariableContext> {
    // 优先级低 → 高：environments/.env 基座 → site-file → CLI --var
    let (mut var_context, warnings) = ConfigLoader::load_context_with_var_specs_base(
        options.env.as_deref(),
        &[],
        options.env_file.as_deref(),
        options.config_base.as_deref(),
    );
    for warning in &warnings {
        sink.emit(WarningSeverity::Alert, "suite_setup", warning);
    }
    if let Some(site_path) = options.site_file.as_deref() {
        let pairs = EnvFileParser::parse_file(site_path)
            .map_err(|e| RupostError::ParseError(format!("--site-file 读取失败: {e}")))?;
        for (k, v) in pairs {
            var_context.insert(&k, &v);
        }
    }
    for spec in &options.var {
        if !spec.contains('=') {
            sink.emit(
                WarningSeverity::Alert,
                "suite_setup",
                &format!("忽略无效的 --var 参数 '{spec}'，期望格式为 KEY=VALUE"),
            );
        }
    }
    for (k, v) in parse_var_specs(&options.var) {
        var_context.insert(&k, &v);
    }
    var_context.set_default_scheme(&options.default_scheme);
    // R-2 免重填：--var-state 回灌为最低优先级层（只补缺；缺失静默、损坏指名告警）
    if let Some(state_path) = &options.var_state {
        match load_var_state(Path::new(state_path)) {
            None => {}
            Some(Ok(vars)) => {
                let filled = backfill_missing(&mut var_context, &vars);
                if filled > 0 {
                    sink.emit(
                        WarningSeverity::Info,
                        "suite_setup",
                        &format!(
                            "已从 {state_path} 回灌 {filled} 个捕获变量（仅补缺，显式值优先）"
                        ),
                    );
                }
            }
            Some(Err(e)) => {
                sink.emit(
                    WarningSeverity::Alert,
                    "suite_setup",
                    &format!("--var-state 文件损坏，已忽略回灌: {state_path} ({e})"),
                );
            }
        }
    }
    Ok(var_context)
}

/// 装配插件注册表与运行时降级/门禁选项；即使发现失败也返回空注册表而非 None，
/// 以保障 `--strict-plugins` 与必需插件报错门禁始终生效。
pub(crate) fn assemble_plugin_runtime(
    options: &TestSuiteOptions,
) -> (Arc<PluginRegistry>, PluginRuntimeOptions) {
    let plugin_runtime = PluginRuntimeOptions {
        allow_missing_plugins: options.allow_missing_plugins,
        strict_plugins: options.strict_plugins,
        plugin_timeout: Duration::from_secs(options.plugin_timeout_secs),
        plugin_env: parse_plugin_env_specs(&options.plugin_env),
    };
    let discover_options = DiscoverOptions {
        allow_project_plugins: options.allow_project_plugins
            || env_flag_enabled("RUPOST_ALLOW_PROJECT_PLUGINS"),
        project_root: None,
    };
    let authorized_env_keys = extract_authorized_env_keys(&options.plugin_env);
    let registry = discover_plugin_registry(&discover_options, &authorized_env_keys);
    (registry, plugin_runtime)
}

/// 基于选项构建测试套件的主 `TestExecutor`（含 Cookie 策略、调试模式与插件装配）。
pub(crate) fn build_suite_executor(options: &TestSuiteOptions) -> Result<TestExecutor> {
    let executor = if options.no_cookies {
        TestExecutor::new()
    } else if let Some(cookie_path) = &options.cookie_file {
        let resolved = resolve_cookie_path(PathBuf::from(cookie_path), options.env.as_deref())?;
        TestExecutor::with_cookies(resolved)?
    } else {
        if options.verbose {
            println!(
                "[i] 会话 Cookie 为临时模式（仅本次运行内共享）；加 --cookie-file <FILE> 可跨运行持久化"
            );
        }
        tracing::debug!("Cookies are ephemeral for this run; pass --cookie-file to persist");
        TestExecutor::with_ephemeral_cookies()
    };

    let (registry, plugin_runtime) = assemble_plugin_runtime(options);
    Ok(executor
        .with_debug(options.debug)
        .with_debug_on_failure(options.debug_on_failure)
        .with_strict_vars(options.strict_vars)
        .with_plugins(registry, plugin_runtime))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::BufferedWarningSink;
    use crate::plugin::types::{HookCapability, PluginManifest, PluginStage};
    use std::collections::HashSet;

    #[test]
    fn test_load_suite_context_with_sink_captures_corrupted_var_state() {
        let dir = tempfile::tempdir().unwrap();
        let state_file = dir.path().join("vars.json");
        std::fs::write(&state_file, "{broken-json").unwrap();

        let opts = TestSuiteOptions {
            var_state: Some(state_file.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let sink = BufferedWarningSink::new();
        let _ctx = load_suite_context_with_sink(&opts, &sink).unwrap();
        let msgs = sink.messages();
        assert!(
            msgs.iter().any(|m| m.contains("--var-state 文件损坏")),
            "损坏的 --var-state 必须通过 WarningSink 捕获: {msgs:?}"
        );
    }

    #[test]
    fn test_extract_authorized_env_keys_preserves_bare_and_kv_specs() {
        let specs = vec![
            "UNSET_BARE_KEY".to_string(),
            "  TRIMMED_KEY = value=with=eq ".to_string(),
            "   ".to_string(),
            "=empty_key".to_string(),
        ];
        let keys = extract_authorized_env_keys(&specs);
        assert!(keys.contains("UNSET_BARE_KEY"));
        assert!(keys.contains("TRIMMED_KEY"));
        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn test_registry_missing_env_warnings_respects_bare_plugin_env_key() {
        let mut reg = PluginRegistry::new();
        reg.register_manifest(
            PathBuf::from("/tmp/vault/rupost-plugin-vault"),
            PluginManifest {
                manifest_version: "1.0".to_string(),
                name: "vault-plugin".to_string(),
                version: "1.0.0".to_string(),
                description: "vault".to_string(),
                runtime: None,
                hooks: vec![HookCapability {
                    directive: "vault".to_string(),
                    alias: None,
                    stage: PluginStage::Prepare,
                    cache_scope: Default::default(),
                    requires_env: vec!["VAULT_TOKEN".to_string()],
                    parameters_schema: serde_json::json!({}),
                }],
                commands: vec![],
            },
        );

        let directives = vec!["vault".to_string()];
        let warnings_missing = reg.collect_missing_env_warnings(&directives, &HashSet::new());
        assert_eq!(warnings_missing.len(), 1);
        assert!(warnings_missing[0].contains("VAULT_TOKEN"));

        let authorized = extract_authorized_env_keys(&["VAULT_TOKEN".to_string()]);
        let warnings_allowed = reg.collect_missing_env_warnings(&directives, &authorized);
        assert!(warnings_allowed.is_empty());
    }

    #[test]
    fn test_load_suite_context_with_sink_captures_var_state_backfill_and_bad_var_spec() {
        let dir = tempfile::tempdir().unwrap();
        let state_file = dir.path().join("vars.json");
        std::fs::write(&state_file, r#"{"token":"tok-123"}"#).unwrap();

        let opts = TestSuiteOptions {
            var: vec!["bad_spec_without_eq".to_string()],
            var_state: Some(state_file.to_string_lossy().into_owned()),
            ..Default::default()
        };
        let sink = BufferedWarningSink::new();
        let ctx = load_suite_context_with_sink(&opts, &sink).unwrap();
        assert_eq!(ctx.get("token").as_deref(), Some("tok-123"));
        let recs = sink.records();
        assert!(
            recs.iter().any(|r| r.severity == WarningSeverity::Alert
                && r.message.contains("bad_spec_without_eq")),
            "非法 --var 必须通过 Alert 捕获: {recs:?}"
        );
        assert!(
            recs.iter()
                .any(|r| r.severity == WarningSeverity::Info
                    && r.message.contains("回灌 1 个捕获变量")),
            "--var-state 成功回灌必须通过 Info 捕获: {recs:?}"
        );
    }
}
