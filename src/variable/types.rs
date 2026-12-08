use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock};

/// 变量上下文，存储所有可用变量及显式运行元数据
#[derive(Debug, Clone)]
pub struct VariableContext {
    /// 局部变量映射表
    variables: HashMap<String, String>,
    /// 全局共享变量映射表
    global: Arc<RwLock<HashMap<String, String>>>,
    /// 默认协议 scheme（G2 消债：显式结构体字段，不再以魔法键混入 `variables`）
    default_scheme: Option<String>,
}

impl Default for VariableContext {
    fn default() -> Self {
        Self {
            variables: HashMap::new(),
            global: Arc::new(RwLock::new(HashMap::new())),
            default_scheme: None,
        }
    }
}

impl VariableContext {
    /// 创建新的空变量上下文
    pub fn new() -> Self {
        Self::default()
    }

    /// 插入变量
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let key_str = key.into();
        let val_str = value.into();
        if key_str.starts_with("global.") {
            if let Ok(mut g) = self.global.write() {
                g.insert(key_str, val_str);
            }
        } else {
            self.variables.insert(key_str, val_str);
        }
    }

    /// 设置变量 (insert 的别名)
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.insert(key, value);
    }

    /// 获取变量值
    pub fn get(&self, key: &str) -> Option<String> {
        if key.starts_with("global.") {
            self.global.read().ok()?.get(key).cloned()
        } else if let Some(env_name) = key.strip_prefix("env.") {
            std::env::var(env_name)
                .ok()
                .or_else(|| self.variables.get(env_name).cloned())
        } else {
            self.variables.get(key).cloned()
        }
    }

    /// 写入默认协议 scheme（显式字段，不污染变量表）
    pub fn set_default_scheme(&mut self, scheme: impl Into<String>) {
        self.default_scheme = Some(scheme.into());
    }

    /// 读取默认协议 scheme
    pub fn default_scheme(&self) -> Option<String> {
        self.default_scheme.clone()
    }

    /// 批量插入变量
    pub fn extend(&mut self, vars: HashMap<String, String>) {
        for (k, v) in vars {
            self.insert(k, v);
        }
    }

    /// 变量数量
    pub fn len(&self) -> usize {
        self.variables.len()
    }

    /// 是否为空
    pub fn is_empty(&self) -> bool {
        self.variables.is_empty()
    }

    /// 获取局部变量映射表引用
    pub fn variables(&self) -> &HashMap<String, String> {
        &self.variables
    }
}

/// 环境配置
#[derive(Debug, Clone, Deserialize, Default)]
pub struct Environment {
    /// 变量映射
    #[serde(flatten)]
    pub variables: HashMap<String, String>,
}

/// Q13（M0-Pre C1-0b）：`[history]` 段配置
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct HistorySectionToml {
    /// `session_plaintext`（默认，明文 0600 本地私有）| `redacted`（落盘前不可逆脱敏）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

/// N6（外部走查 2026-12-07 回流）：`rupost.toml [http]` 段（全部字段可选，向后兼容）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct HttpSectionToml {
    /// 响应体内存上限（字节）。省略或 0 = 默认 1MiB
    /// （http 模块的 `DEFAULT_MAX_RESPONSE_BODY_BYTES` 常量）。
    /// 注意：注释禁写跨模块全路径字面（依赖边守护按全文正则扫描，
    /// 注释中的 `crate::<模块>` 引用会被计为假依赖边，2026-12-07 实测）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_response_body_bytes: Option<usize>,
}

/// 完整的变量配置文件
#[derive(Debug, Clone, Deserialize, Default)]
pub struct VariableConfig {
    /// 所有环境配置
    #[serde(default)]
    pub environments: HashMap<String, Environment>,
    /// KI-2：顶层 `default_env`——未显式 `-e/--env` 时的默认环境
    /// （README/quickstart 承诺的写法；旧 toml 无该键 → None，零破坏）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_env: Option<String>,
    /// B3（免重填主线）：TUI/Web 交互入口的插件与门禁选项（rupost.toml [plugins] 段）。
    /// 仅交互入口消费——CLI 套件路径的旗标面不变（assemble_plugin_runtime 不读此段）。
    /// 旧 toml 无该段 → None（追加式演进，零破坏）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugins: Option<PluginTomlConfig>,
    /// Wave 2.1：`rupost.toml [paths]` 自定义路径段（仅允许工作区沙箱内相对路径）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paths: Option<WorkspacePathsToml>,
    /// Q13（M0-Pre C1-0b）：`[history]` 段——`mode = session_plaintext | redacted`
    /// （出厂默认 session_plaintext，0600 本地私有；redacted 落盘前不可逆脱敏）。
    /// 旧 toml 无该段 → None（追加式演进，零破坏）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<HistorySectionToml>,
    /// N6（外部走查 2026-12-07 回流）：`[http]` 段——响应体内存上限等 HTTP 层配置。
    /// 旧 toml 无该段 → None（追加式演进，零破坏）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http: Option<HttpSectionToml>,
}

/// `rupost.toml [paths]` 原始配置段（全部字段可选，向后兼容）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspacePathsToml {
    #[serde(default)]
    pub plugins_dir: Option<String>,
    #[serde(default)]
    pub history_file: Option<String>,
    #[serde(default)]
    pub logs_dir: Option<String>,
    #[serde(default)]
    pub cookie_dir: Option<String>,
    #[serde(default)]
    pub reports_dir: Option<String>,
    #[serde(default)]
    pub snapshots_dir: Option<String>,
}

/// 解析与沙箱校验后的强类型工作区路径集合（全部锚定显式 `project_root`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePathsConfig {
    pub plugins_dir: PathBuf,
    pub history_file: PathBuf,
    pub logs_dir: PathBuf,
    pub cookie_dir: PathBuf,
    pub reports_dir: PathBuf,
    pub snapshots_dir: PathBuf,
}

impl WorkspacePathsConfig {
    /// 基于显式 `project_root` 构建默认路径（兼容 `RUPOST_HISTORY_DIR` 覆盖）。
    pub fn default_for_root(project_root: &Path) -> Self {
        let rupost_root = project_root.join(crate::platform::DEFAULT_RUPOST_DIR);
        let history_root = std::env::var_os("RUPOST_HISTORY_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| rupost_root.clone());
        Self {
            plugins_dir: rupost_root.join("plugins"),
            history_file: history_root.join("history.jsonl"),
            logs_dir: history_root.join("logs"),
            cookie_dir: rupost_root.join("cookies"),
            reports_dir: rupost_root.join("reports"),
            snapshots_dir: rupost_root.join("snapshots"),
        }
    }
}

/// 统一工作区配置快照（CLI / TUI / Web 三端同源只读消费）。
#[derive(Debug, Clone)]
pub struct WorkspaceConfig {
    pub project_root: PathBuf,
    pub paths: WorkspacePathsConfig,
    pub plugins: PluginTomlConfig,
    /// 当 `rupost.toml [paths].snapshots_dir` 显式配置时为 `Some(...)`（供 TUI 保留默认 `snapshots/` 向后兼容）
    pub explicit_snapshots_dir: Option<PathBuf>,
}

impl WorkspaceConfig {
    /// 纯无状态加载：严格锚定传入的 `project_root`，绝不隐式读取 `current_dir()`。
    pub fn load(project_root: &Path, sink: &dyn crate::diagnostics::WarningSink) -> Self {
        let mut paths = WorkspacePathsConfig::default_for_root(project_root);
        let toml_path = project_root.join("rupost.toml");
        if !toml_path.exists() {
            return Self {
                project_root: project_root.to_path_buf(),
                paths,
                plugins: PluginTomlConfig::default(),
                explicit_snapshots_dir: None,
            };
        }

        let content = match std::fs::read_to_string(&toml_path) {
            Ok(c) => c,
            Err(e) => {
                sink.emit(
                    crate::diagnostics::WarningSeverity::Warn,
                    "workspace_config",
                    &format!("读取 {} 失败，回退默认配置: {e}", toml_path.display()),
                );
                return Self {
                    project_root: project_root.to_path_buf(),
                    paths,
                    plugins: PluginTomlConfig::default(),
                    explicit_snapshots_dir: None,
                };
            }
        };

        let parsed: VariableConfig = match toml::from_str(&content) {
            Ok(cfg) => cfg,
            Err(e) => {
                sink.emit(
                    crate::diagnostics::WarningSeverity::Warn,
                    "workspace_config",
                    &format!("解析 {} 失败，回退默认配置: {e}", toml_path.display()),
                );
                return Self {
                    project_root: project_root.to_path_buf(),
                    paths,
                    plugins: PluginTomlConfig::default(),
                    explicit_snapshots_dir: None,
                };
            }
        };

        let mut explicit_snapshots_dir = None;
        if let Some(p) = parsed.paths {
            let resolve = |field: &str,
                           raw: Option<String>,
                           fallback: PathBuf|
             -> (PathBuf, bool) {
                let Some(val) = raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
                    return (fallback, false);
                };
                match resolve_sandboxed_workspace_path(project_root, &val) {
                    Ok(safe) => (safe, true),
                    Err(reason) => {
                        sink.emit(
                            crate::diagnostics::WarningSeverity::Security,
                            "workspace_config",
                            &format!(
                                "[paths].{field} = {:?} 被工作区沙箱拒绝（{reason}），已回退默认路径",
                                val
                            ),
                        );
                        (fallback, false)
                    }
                }
            };
            paths.plugins_dir = resolve("plugins_dir", p.plugins_dir, paths.plugins_dir).0;
            paths.history_file = resolve("history_file", p.history_file, paths.history_file).0;
            paths.logs_dir = resolve("logs_dir", p.logs_dir, paths.logs_dir).0;
            paths.cookie_dir = resolve("cookie_dir", p.cookie_dir, paths.cookie_dir).0;
            paths.reports_dir = resolve("reports_dir", p.reports_dir, paths.reports_dir).0;
            let (snap, customized) = resolve("snapshots_dir", p.snapshots_dir, paths.snapshots_dir);
            paths.snapshots_dir = snap.clone();
            if customized {
                explicit_snapshots_dir = Some(snap);
            }
        }

        Self {
            project_root: project_root.to_path_buf(),
            paths,
            plugins: parsed.plugins.unwrap_or_default(),
            explicit_snapshots_dir,
        }
    }
}

/// 校验 `[paths]` 配置的相对路径是否严格囚禁在 `project_root` 沙箱内：
/// 拒绝绝对路径、根路径、`..` 父级回溯，以及任何直接/父级/悬空符号链接逃逸。
pub fn resolve_sandboxed_workspace_path(
    project_root: &Path,
    raw_rel: &str,
) -> std::result::Result<PathBuf, String> {
    let rel = Path::new(raw_rel);
    // Windows 下 `/etc/evil` 的 is_absolute() 为 false（属 RootDir 驱动器相对路径），
    // 且跨平台配置统一使用 POSIX `/` 分隔符，因此显式拦截前导 `/`、任意 `\` 以及 RootDir/Prefix/CurDir。
    if rel.is_absolute() || raw_rel.starts_with('/') || raw_rel.contains('\\') {
        return Err("禁止绝对路径、根路径或反斜杠分隔符".to_string());
    }
    let mut has_normal = false;
    for comp in rel.components() {
        match comp {
            Component::Normal(_) => has_normal = true,
            Component::CurDir
            | Component::RootDir
            | Component::ParentDir
            | Component::Prefix(_) => {
                return Err("禁止 `.`、根路径、父级回溯 `..` 或盘符前缀".to_string());
            }
        }
    }
    if !has_normal {
        return Err("路径必须包含有效的子目录或文件名".to_string());
    }

    let canon_root = std::fs::canonicalize(project_root)
        .map_err(|e| format!("无法解析工作区根目录 {}: {e}", project_root.display()))?;

    let mut cur = project_root.to_path_buf();
    for comp in rel.components() {
        if let Component::Normal(seg) = comp {
            cur.push(seg);
            if std::fs::symlink_metadata(&cur).is_ok() {
                let canon_cur = std::fs::canonicalize(&cur)
                    .map_err(|_| "目标路径或中间路径为无效或悬空符号链接".to_string())?;
                if !canon_cur.starts_with(&canon_root) {
                    return Err("目标路径或符号链接指向工作区之外".to_string());
                }
            }
        }
    }
    Ok(cur)
}

/// B3：`rupost.toml [plugins]` 段——TUI/Web 交互入口的插件运行时与门禁选项。
/// 优先级：Web 请求覆盖 > toml [plugins] > `PluginRuntimeOptions::default()`；
/// CLI 套件路径不受影响（旗标面完整）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PluginTomlConfig {
    /// 插件缺失/失败时降级为警告跳过（默认 false：阻断 + 三选一处方）
    #[serde(default)]
    pub allow_missing_plugins: bool,
    /// 严格门禁：发生任何降级 → 整体判失败（TUI run_results / Web 响应 success）
    #[serde(default)]
    pub strict_plugins: bool,
    /// 单次插件调用超时秒数（None = 默认 5s）
    #[serde(default)]
    pub plugin_timeout_secs: Option<u64>,
    /// 显式放行插件子进程环境变量（KEY 或 KEY=VALUE，语义同 --plugin-env）
    #[serde(default)]
    pub plugin_env: Vec<String>,
    /// 放行工作区 ./.rupost/plugins（默认隔离；RUPOST_ALLOW_PROJECT_PLUGINS 通道仍生效）
    #[serde(default)]
    pub allow_project_plugins: bool,
    /// E-4：未解析 {{var}} 拒绝外发
    #[serde(default)]
    pub strict_vars: bool,
}

impl VariableConfig {
    /// 获取指定环境的变量
    pub fn get_environment(&self, env_name: &str) -> Option<&Environment> {
        self.environments.get(env_name)
    }
}

/// CLI `--var KEY=VALUE` 规范解析（SSOT：test/replay 共用一义——
/// 此前 app.rs 与 dispatch.rs 各写一份平行 filter_map，AGENTS.md §9 违例）。
/// 无 `=` 的条目静默丢弃（沿用 test 既有语义）；KEY 去首尾空白，VALUE 原样不清洗。
pub fn parse_var_specs(specs: &[String]) -> HashMap<String, String> {
    specs
        .iter()
        .filter_map(|spec| {
            spec.split_once('=')
                .map(|(k, v)| (k.trim().to_string(), v.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--var KEY=VALUE` SSOT 解析表：KEY 首尾空白去除 / **VALUE 原样**（不清洗——
    /// 沿用 test 既有语义，首个 `=` 之后全部内容含前导空白）/ 无 `=` 条目静默丢弃 /
    /// VALUE 为空串保留。（反假守护：删 trim → 空白键臂红；删 filter_map → 无 `=` 臂红。）
    #[test]
    fn parse_var_specs_table() {
        let specs = vec![
            "auth_token = tok-1".to_string(),
            "url_a=http://h/?a=1".to_string(),
            "novalue".to_string(),
            "empty=".to_string(),
        ];
        let m = parse_var_specs(&specs);
        assert_eq!(m.get("auth_token").map(String::as_str), Some(" tok-1"));
        assert_eq!(
            m.get("url_a").map(String::as_str),
            Some("http://h/?a=1"),
            "VALUE 原样保留首个 = 之后全部内容"
        );
        assert_eq!(m.get("empty").map(String::as_str), Some(""));
        assert_eq!(m.len(), 3, "无 = 条目静默丢弃");
    }

    #[test]
    fn test_variable_context_basic() {
        let mut ctx = VariableContext::new();
        assert!(ctx.is_empty());

        ctx.insert("key", "value");
        assert_eq!(ctx.len(), 1);
        assert_eq!(ctx.get("key").as_deref(), Some("value"));
        assert_eq!(ctx.get("missing").as_deref(), None);
    }

    #[test]
    fn test_default_scheme_is_explicit_field_not_in_variables_map() {
        let mut ctx = VariableContext::new();
        assert_eq!(ctx.default_scheme(), None);

        ctx.set_default_scheme("https");
        assert_eq!(ctx.default_scheme().as_deref(), Some("https"));
        assert!(ctx.is_empty(), "显式 default_scheme 不应污染变量表");
        assert!(ctx.variables().is_empty());
        assert_eq!(ctx.get("__default_scheme"), None);
    }

    #[test]
    fn test_variable_context_extend() {
        let mut ctx = VariableContext::new();
        let mut vars = HashMap::new();
        vars.insert("key1".to_string(), "value1".to_string());
        vars.insert("key2".to_string(), "value2".to_string());

        ctx.extend(vars);
        assert_eq!(ctx.len(), 2);
        assert_eq!(ctx.get("key1").as_deref(), Some("value1"));
        assert_eq!(ctx.get("key2").as_deref(), Some("value2"));
    }

    #[test]
    fn test_variable_config_parse() {
        let toml_str = r#"
[environments.dev]
base_url = "http://localhost:8080"
api_key = "dev-key"

[environments.prod]
base_url = "https://api.example.com"
api_key = "${PROD_KEY}"
"#;

        let config: VariableConfig = toml::from_str(toml_str).unwrap();
        assert_eq!(config.environments.len(), 2);

        let dev = config.get_environment("dev").unwrap();
        assert_eq!(
            dev.variables.get("base_url"),
            Some(&"http://localhost:8080".to_string())
        );
    }

    #[test]
    fn test_workspace_config_load_compatibility_and_sandbox_guards() {
        use crate::diagnostics::BufferedWarningSink;
        let dir = tempfile::tempdir().unwrap();
        let sink = BufferedWarningSink::new();

        // 1. 无 rupost.toml 时 100% 兼容默认路径
        let cfg_default = WorkspaceConfig::load(dir.path(), &sink);
        assert_eq!(
            cfg_default.paths.plugins_dir,
            dir.path().join(".rupost").join("plugins")
        );
        assert!(sink.is_empty());

        // 2. 合法相对路径放行，越界绝对路径与 `..` 被沙箱拒绝并经 WarningSink 告警
        std::fs::write(
            dir.path().join("rupost.toml"),
            r#"
[paths]
plugins_dir = "custom/plugins"
reports_dir = "../outside"
snapshots_dir = "/etc/evil"
"#,
        )
        .unwrap();
        let cfg = WorkspaceConfig::load(dir.path(), &sink);
        assert_eq!(cfg.paths.plugins_dir, dir.path().join("custom/plugins"));
        assert_eq!(
            cfg.paths.reports_dir,
            dir.path().join(".rupost").join("reports")
        );
        assert_eq!(
            cfg.paths.snapshots_dir,
            dir.path().join(".rupost").join("snapshots")
        );
        let msgs = sink.messages();
        assert_eq!(msgs.len(), 2, "两处逃逸路径均应触发安全告警: {msgs:?}");

        // 3. `.` 与含 `\` 的路径同样必须被拒绝
        assert!(resolve_sandboxed_workspace_path(dir.path(), ".").is_err());
        assert!(resolve_sandboxed_workspace_path(dir.path(), "./sub").is_err());
        assert!(resolve_sandboxed_workspace_path(dir.path(), "a\\b").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn test_workspace_config_sandbox_blocks_direct_parent_and_dangling_symlink_escapes() {
        use crate::diagnostics::{BufferedWarningSink, WarningSeverity};
        use std::os::unix::fs::symlink;

        // KI-24：默认路径回退根受外部 RUPOST_HISTORY_DIR 影响（设了即断言
        // `<work>/.rupost` 落空）。测试期间把根钉到沙箱内、退出前恢复原值；
        // 持进程级锁防并行 harness 下与其他读 env 的 lib 测试竞态。
        static HISTORY_DIR_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = HISTORY_DIR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved_history_dir = std::env::var_os("RUPOST_HISTORY_DIR");

        let work = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let outside_target = outside.path().join("stolen_reports");
        std::fs::create_dir_all(&outside_target).unwrap();
        // 默认回退根 = `<project_root>/.rupost` 仅在 env 未设置时成立——
        // 测试期间移除外部注入，退出前恢复原值
        // SAFETY：单线程测试内进程级 env 突变（edition 2024 要求 unsafe；持锁防并行竞态）
        unsafe {
            std::env::remove_var("RUPOST_HISTORY_DIR");
        }

        // 1. 直接目录 symlink 指向工作区外
        symlink(&outside_target, work.path().join("direct_sym")).unwrap();
        // 2. 父目录 symlink 指向工作区外（子路径 sub/logs 尚不存在）
        symlink(outside.path(), work.path().join("parent_sym")).unwrap();
        // 3. 悬空文件 symlink 指向工作区外尚不存在的文件
        symlink(
            outside.path().join("dangling.jsonl"),
            work.path().join("dangling_sym"),
        )
        .unwrap();

        std::fs::write(
            work.path().join("rupost.toml"),
            r#"
[paths]
reports_dir = "direct_sym"
logs_dir = "parent_sym/sub/logs"
history_file = "dangling_sym"
"#,
        )
        .unwrap();

        let sink = BufferedWarningSink::new();
        let cfg = WorkspaceConfig::load(work.path(), &sink);
        assert_eq!(
            cfg.paths.reports_dir,
            work.path().join(".rupost").join("reports")
        );
        assert_eq!(cfg.paths.logs_dir, work.path().join(".rupost").join("logs"));
        assert_eq!(
            cfg.paths.history_file,
            work.path().join(".rupost").join("history.jsonl")
        );

        let recs = sink.records();
        assert_eq!(
            recs.len(),
            3,
            "三类 symlink 逃逸必须全部拦截并产生 Security 告警: {recs:?}"
        );
        assert!(recs.iter().all(|r| r.severity == WarningSeverity::Security));

        // KI-24：恢复外部 env 原值（Some → 还原，None → 移除），避免污染并行测试
        // SAFETY：同上，进程级 env 突变在测试线程内完成
        unsafe {
            match saved_history_dir {
                Some(v) => std::env::set_var("RUPOST_HISTORY_DIR", v),
                None => std::env::remove_var("RUPOST_HISTORY_DIR"),
            }
        }
    }

    #[test]
    fn test_workspace_config_load_warns_on_malformed_toml() {
        use crate::diagnostics::{BufferedWarningSink, WarningSeverity};
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("rupost.toml"), "[paths\nbroken").unwrap();
        let sink = BufferedWarningSink::new();
        let cfg = WorkspaceConfig::load(dir.path(), &sink);
        assert_eq!(
            cfg.paths.plugins_dir,
            dir.path().join(".rupost").join("plugins")
        );
        let recs = sink.records();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].severity, WarningSeverity::Warn);
        assert_eq!(recs[0].source, "workspace_config");
        assert!(recs[0].message.contains("解析"));
    }
}
