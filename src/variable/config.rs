use crate::diagnostics::{StderrWarningSink, WarningSeverity, WarningSink};
use crate::platform;
use crate::security::redact::RedactionPolicy;
use crate::variable::PluginTomlConfig;
use crate::variable::env_file::{EnvFileOutcome, load_env_file};
use crate::variable::resolver::VariableResolver;
use crate::variable::types::{VariableConfig, VariableContext};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

/// `--var` 解析决策（#6 家族：显式意图落空 → Warn；合法 → Parsed）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliVarOutcome {
    Parsed(String, String),
    /// 携带出站 warning 文本
    Warn(String),
}

/// 配置文件加载器
pub struct ConfigLoader;

impl ConfigLoader {
    /// 配置文件名
    const CONFIG_FILE: &'static str = "rupost.toml";

    /// 从指定路径加载配置文件
    pub fn load_from_path<P: AsRef<Path>>(path: P) -> Result<VariableConfig, String> {
        let content = fs::read_to_string(path.as_ref())
            .map_err(|e| format!("Failed to read config file: {}", e))?;

        toml::from_str(&content).map_err(|e| format!("Failed to parse config file: {}", e))
    }

    /// 查找配置文件物理路径（查找顺序：当前目录 -> 父目录递归 -> ~/.config/rupost/）
    pub fn find_config_path() -> Option<std::path::PathBuf> {
        Self::find_config_path_with_base(None)
    }

    /// 带「套件相邻」优先的配置发现（N-1/W18）：`base`（套件父目录）上溯命中
    /// 即返回；未命中回退 cwd 上溯链 + `~/.config/rupost/` 出厂位。此前 cwd 链
    /// 先行会命中间接祖先的同名配置，遮蔽套件自身的项目配置（W18 正向对照不可达）。
    pub fn find_config_path_with_base(base: Option<&Path>) -> Option<std::path::PathBuf> {
        if let Some(start) = base {
            let mut current = if start.is_dir() {
                start.to_path_buf()
            } else {
                start
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| start.to_path_buf())
            };
            loop {
                let candidate = current.join(Self::CONFIG_FILE);
                if candidate.exists() {
                    return Some(candidate);
                }
                if !current.pop() {
                    break;
                }
            }
        }
        if let Ok(mut current) = std::env::current_dir() {
            loop {
                let config_path = current.join(Self::CONFIG_FILE);
                if config_path.exists() {
                    return Some(config_path);
                }
                if !current.pop() {
                    break;
                }
            }
        }

        let home = platform::home_dir()?;
        let user_path = home.join(".config").join("rupost").join(Self::CONFIG_FILE);
        if user_path.exists() {
            Some(user_path)
        } else {
            None
        }
    }

    /// 从指定路径加载脱敏策略，区分“文件不存在”（静默回退）与“读取/解析失败”（返回告警并回退内置默认策略）。
    fn load_redaction_policy_from_path(path: &Path) -> (RedactionPolicy, Option<String>) {
        // 批三-6 #17 收口：读+解析委托 load_toml_document 单点（损坏告警文本保持
        // "[!] " 前缀——load_redaction_policy_from_path_with_sink 有 strip_prefix 剥离逻辑）
        match Self::load_toml_document(path) {
            Ok(None) => (RedactionPolicy::builtin(), None),
            Ok(Some((raw, _doc))) => {
                let content = raw;
                match RedactionPolicy::from_toml_str(&content) {
                    Ok(policy) => (policy, None),
                    Err(e) => (
                        RedactionPolicy::builtin(),
                        Some(format!(
                            "[!] 解析 {} 脱敏策略失败: {e}，已回退到内置默认脱敏策略",
                            path.display()
                        )),
                    ),
                }
            }
            Err(root_cause) => (
                RedactionPolicy::builtin(),
                Some(format!("[!] {root_cause}，已回退到内置默认脱敏策略")),
            ),
        }
    }

    /// 查找并加载脱敏策略配置 [export.redaction]（三级级联查找，未配置时回退到内置默认策略）。
    /// ⚠️ 同一 rupost.toml 的三条加载路径之一，损坏策略各异（本路径静默回退内置；
    /// `find_and_load` 携根因告警；`find_and_load_plugin_config` 回退 default）——
    /// 修改解析行为时三处联动。
    pub fn find_and_load_redaction_policy() -> RedactionPolicy {
        Self::find_and_load_redaction_policy_with_base(None)
    }

    /// 带「套件相邻」优先的脱敏策略发现（与 `--save-snapshot` / `[logs]` 同源）。
    pub fn find_and_load_redaction_policy_with_base(base: Option<&Path>) -> RedactionPolicy {
        let Some(path) = Self::find_config_path_with_base(base) else {
            return RedactionPolicy::builtin();
        };
        Self::load_redaction_policy_from_path_with_sink(&path, &StderrWarningSink)
    }

    /// M0 C1-1：日志取证配置文档发现（F-20 优先级同源——用户级信任高于仓库级）：
    /// `~/.rupost/logs.toml` 优先，回退 [`find_config_path`] 命中的 rupost.toml。
    /// 返回 `(来源路径, 原文)`；两者皆缺 → `Ok(None)`（消费方取出厂默认）。
    /// 读失败属配置期故障 → `LogSourceError`（exit 2），不静默降级。
    pub fn find_logs_document() -> crate::Result<Option<(std::path::PathBuf, String)>> {
        Self::find_logs_document_with_base(None)
    }

    /// 带「套件相邻」回退的发现链（N-1/W18）：`~/.rupost/logs.toml` → cwd 上溯
    /// `rupost.toml` → `base`（套件文件所在目录）上溯。cwd 与套件目录分离时
    /// （`rupost t repo/suite.http` 自他处执行），项目 [logs] 配置仍可发现。
    pub fn find_logs_document_with_base(
        base: Option<&std::path::Path>,
    ) -> crate::Result<Option<(std::path::PathBuf, String)>> {
        if let Some(home) = platform::home_dir() {
            let user = home.join(".rupost").join("logs.toml");
            if user.exists() {
                let raw = std::fs::read_to_string(&user).map_err(|e| {
                    crate::RupostError::LogSourceError(format!("读取 {} 失败: {e}", user.display()))
                })?;
                return Ok(Some((user, raw)));
            }
        }
        // 套件目录上溯优先（N-1/W18 复跑教训：cwd 链先行的间接祖先同名配置会
        // 遮蔽套件自身的项目配置——具体性优先，cwd 链降为回退）
        if let Some(found) = Self::walk_up_config_file(base) {
            let raw = std::fs::read_to_string(&found).map_err(|e| {
                crate::RupostError::LogSourceError(format!("读取 {} 失败: {e}", found.display()))
            })?;
            return Ok(Some((found, raw)));
        }
        if let Some(p) = Self::find_config_path() {
            let raw = std::fs::read_to_string(&p).map_err(|e| {
                crate::RupostError::LogSourceError(format!("读取 {} 失败: {e}", p.display()))
            })?;
            return Ok(Some((p, raw)));
        }
        Ok(None)
    }

    /// 自 base（文件取父目录）向上逐级找 `rupost.toml`；base 为 None 返回 None
    fn walk_up_config_file(base: Option<&Path>) -> Option<std::path::PathBuf> {
        let start = base?;
        let mut current = if start.is_dir() {
            start.to_path_buf()
        } else {
            start
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| start.to_path_buf())
        };
        loop {
            let candidate = current.join(Self::CONFIG_FILE);
            if candidate.exists() {
                return Some(candidate);
            }
            if !current.pop() {
                break;
            }
        }
        None
    }

    /// Q13（M0-Pre C1-0b）：查找并解析 `[history] mode`——配置缺失/段缺失 →
    /// `Ok(false)`（出厂默认 session_plaintext）；未知取值 → `Err`（防静默假绿）。
    pub fn find_history_mode() -> crate::Result<bool> {
        Self::find_history_mode_with_base(None)
    }

    /// 带「套件相邻」优先的 `[history] mode` 查找（Issue #30：与 `--save-snapshot` 共用同一配置源）。
    pub fn find_history_mode_with_base(base: Option<&Path>) -> crate::Result<bool> {
        let Some(path) = Self::find_config_path_with_base(base) else {
            return Ok(false);
        };
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(_) => return Ok(false),
        };
        let cfg: crate::variable::types::VariableConfig = toml::from_str(&raw)
            .map_err(|e| crate::RupostError::ParseError(format!("[history] 配置解析失败: {e}")))?;
        let mode = cfg.history.as_ref().and_then(|h| h.mode.as_deref());
        parse_history_mode(mode)
    }

    /// 查找并加载脱敏策略配置 [export.redaction]（通过 `WarningSink` 输出异常告警）
    pub fn find_and_load_redaction_policy_with_sink(sink: &dyn WarningSink) -> RedactionPolicy {
        let Some(path) = Self::find_config_path() else {
            return RedactionPolicy::builtin();
        };
        Self::load_redaction_policy_from_path_with_sink(&path, sink)
    }

    /// 从指定路径加载脱敏策略配置并通过 `WarningSink` 输出异常告警（消除重复 `[!]` 前缀）。
    pub fn load_redaction_policy_from_path_with_sink(
        path: &Path,
        sink: &dyn WarningSink,
    ) -> RedactionPolicy {
        let (policy, warning) = Self::load_redaction_policy_from_path(path);
        if let Some(w) = warning {
            let stripped = w.strip_prefix("[!] ").unwrap_or(&w);
            sink.emit(WarningSeverity::Alert, "variable::config", stripped);
        }
        policy
    }

    /// 三路径共用的读 + 解析单点（批三-6 #17 收口：`find_and_load` /
    /// `find_and_load_redaction_policy` / `find_and_load_plugin_config` 此前各自
    /// 读盘解析——同一 run 磁盘 I/O ×3 且错误措辞三套）。
    /// 返回：Ok(None) = 文件不存在（各消费者自行决定缺省）；
    ///       Ok(Some((原文, 解析值))) = 有效（原文供 redaction 的 from_toml_str
    ///       复用——toml::Value 重序列化会改变文档形态，喂原文保证逐字节一致）；
    ///       Err(根因) = 存在但损坏（各消费者加语义后缀）。
    fn load_toml_document(path: &Path) -> Result<Option<(String, toml::Value)>, String> {
        if !path.exists() {
            return Ok(None);
        }
        let content =
            fs::read_to_string(path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
        let value =
            toml::from_str(&content).map_err(|e| format!("解析 {} 失败: {e}", path.display()))?;
        Ok(Some((content, value)))
    }

    /// 单个 toml 路径的分类加载（走查缺口 #6c：存在但损坏必须区分于不存在——
    /// 此前 `.ok()` 把解析失败与"没有配置"混为一谈，环境变量层被静默清空）。
    /// 不存在 → Ok(None)（继续下一查找位）；损坏 → Err(根因)（调用方停止搜索，
    /// 坏文件优先于静默回退，否则用户会误用更高层级目录的错误配置）。
    fn try_load_config_file(path: &Path) -> Result<Option<VariableConfig>, String> {
        match Self::load_toml_document(path) {
            // 走查 #6c 完整契约：读取/解析失败与 schema 失配同口径——
            // 根因（load_toml_document）之外必须说明后果并携带修复指引
            Err(e) => Err(format!(
                "{e} —— 环境变量配置未加载，请修复 rupost.toml 后重试"
            )),
            Ok(None) => Ok(None),
            Ok(Some((_, doc))) => doc
                .try_into()
                .map(Some)
                .map_err(|e| format!("{e} —— 环境变量配置未加载，请修复 rupost.toml 后重试")),
        }
    }

    /// 查找并加载配置文件（路径发现复用 [`Self::find_config_path`]：
    /// 当前目录 -> 父目录递归 -> 用户配置目录 ~/.config/rupost/）。
    ///
    /// 返回 `(配置, 告警)`：配置损坏时 `config` 为 None 且 `告警` 携带根因
    /// （坏文件优先于静默回退——首个存在的配置损坏即停止，不再搜索其他位置）。
    /// 渲染决策留给调用方（CLI stderr / Web tracing / TUI 状态栏各不相同）。
    /// B3（免重填主线）：读取 `rupost.toml [plugins]` 段——TUI/Web 交互入口专用单点。
    /// 缺失/无段 → 默认；解析失败 → 默认 + 指名告警（与 find_and_load 告警策略一致）。
    /// TUI/Web 均经此单点，禁止各自解析 toml。
    pub fn find_and_load_plugin_config() -> (PluginTomlConfig, Vec<String>) {
        let Some(path) = Self::find_config_path() else {
            return (PluginTomlConfig::default(), Vec::new());
        };
        Self::load_plugin_config_from_path(&path)
    }

    /// 可注入路径变体（测试用，避免 set_current_dir 全局状态污染）
    pub fn load_plugin_config_from_path<P: AsRef<Path>>(
        path: P,
    ) -> (PluginTomlConfig, Vec<String>) {
        let mut warnings = Vec::new();
        let path = path.as_ref();
        // 批三-6 #17 收口：读+解析委托 load_toml_document 单点
        match Self::load_toml_document(path) {
            Ok(Some((_, doc))) => match doc.try_into::<VariableConfig>() {
                Ok(config) => match config.plugins {
                    Some(cfg) => (cfg, warnings),
                    None => (PluginTomlConfig::default(), warnings),
                },
                Err(e) => {
                    warnings.push(format!("rupost.toml [plugins] 段解析失败，已回退默认: {e}"));
                    (PluginTomlConfig::default(), warnings)
                }
            },
            Ok(None) => (PluginTomlConfig::default(), warnings),
            Err(root_cause) => {
                warnings.push(format!(
                    "rupost.toml [plugins] 段解析失败，已回退默认: {root_cause}"
                ));
                (PluginTomlConfig::default(), warnings)
            }
        }
    }

    pub fn find_and_load() -> (Option<VariableConfig>, Vec<String>) {
        Self::find_and_load_with_base(None)
    }

    /// 带「套件相邻」优先的整包加载（N-1/W18：变量面与 [logs] 同一发现语义；
    /// 解析/告警行为与 find_and_load 同源——try_load_config_file 单点复用）
    pub fn find_and_load_with_base(base: Option<&Path>) -> (Option<VariableConfig>, Vec<String>) {
        let mut warnings = Vec::new();
        let config =
            Self::find_config_path_with_base(base).and_then(
                |path| match Self::try_load_config_file(&path) {
                    Ok(config) => config,
                    Err(e) => {
                        warnings.push(e);
                        None
                    }
                },
            );
        (config, warnings)
    }

    /// 构建变量上下文
    /// env_name: 环境名称（如 "dev", "prod"）
    /// cli_vars: CLI 传入的变量覆盖（--var key=value）
    /// env_file: `(路径, 是否显式指定)`——显式指定的失败必须告警（`--env-file` /
    ///   `.env.<env>`），默认探测 `.env` 的缺失是常态须静默；为 None 时不加载任何 `.env` 文件
    ///
    /// 返回 `(上下文, 告警)`：告警文本由调用方渲染（stderr / tracing / 状态栏）。
    pub fn build_context(
        config: &VariableConfig,
        env_name: Option<&str>,
        cli_vars: &[(String, String)],
        env_file: Option<(&str, bool)>,
    ) -> (VariableContext, Vec<String>) {
        // KI-2：未显式指定环境时回退 rupost.toml 顶层 default_env（显式 -e 永远优先）；
        // 回落后的行为与显式 -e 完全一致。
        // KI-23：来源必须区分——`--env` 点名 vs `default_env` 回退，告警文案不得把
        // 回退环境写成用户传了 `--env`。
        let explicit_env = env_name.is_some();
        let env_name = env_name.or(config.default_env.as_deref());
        let mut context = VariableContext::new();
        let mut vars = HashMap::new();
        let mut warnings = Vec::new();

        // 1. 从共享 toml 配置文件加载环境变量
        let env_matched = env_name.and_then(|name| config.get_environment(name));
        if let Some(env) = env_matched {
            for (key, value) in &env.variables {
                // 解析系统环境变量 ${VAR}；未设置的引用必须告警（此前静默
                // 保留字面量外发，且 {{var}} 残留检查捕获不到 ${} 形态）
                let (resolved_value, mut env_warnings) =
                    VariableResolver::resolve_env_vars_with_warnings(value);
                warnings.append(&mut env_warnings);
                vars.insert(key.clone(), resolved_value);
            }
        }

        // 2. 加载本地局部 `.env` 文件（覆盖 toml）——决策统一走 load_env_file
        if let Some((path, explicit)) = env_file {
            apply_env_file(
                load_env_file(Path::new(path), explicit),
                &mut vars,
                &mut warnings,
            );
        }

        // 如果指定了具体环境名称，如 prod，也可以尝试加载特定环境的本地文件
        // `.env.prod`（可选覆盖文件：缺失是常态静默，存在但损坏仍告警）
        let mut env_specific_missed = false;
        if let Some(name) = env_name {
            let env_file_name = format!(".env.{name}");
            let outcome = load_env_file(Path::new(&env_file_name), false);
            env_specific_missed = matches!(outcome, EnvFileOutcome::Silent);
            apply_env_file(outcome, &mut vars, &mut warnings);
        }

        // 走查缺口 #6a 强信号裁决（审查精度修正）：仅在"两层同时落空"时告警——
        // ① toml 存在其他环境段但不含目标名（拼写错误的最强信号）；
        // ② `.env.<name>` 也未找到（Silent；损坏/目录形态已有专属告警，不重复）。
        // toml 无任何环境段时不告警：此时 --env 可能仅用于 cookie 隔离或
        // env 文件模式，逐次告警会造成告警疲劳，反而回归变相静默。
        if let Some(name) = env_name
            && env_matched.is_none()
            && env_specific_missed
            && !config.environments.is_empty()
        {
            if explicit_env {
                warnings.push(format!(
                    "--env {name}: rupost.toml 中不存在 [environments.{name}] 且未找到 .env.{name}，环境切换未生效"
                ));
            } else {
                warnings.push(format!(
                    "default_env {name}（来自 rupost.toml）: 未找到 [environments.{name}] 或 .env.{name}，环境回退未生效——可显式传 --env 覆盖"
                ));
            }
        }

        // 3. 应用当前进程的系统环境变量进行同名覆盖 (覆盖 .env & toml)
        for key in vars.keys().cloned().collect::<Vec<String>>() {
            if let Ok(sys_val) = std::env::var(&key) {
                vars.insert(key, sys_val);
            }
        }

        // 4. 应用 CLI 覆盖（优先级最高，覆盖一切）
        for (key, value) in cli_vars {
            vars.insert(key.clone(), value.clone());
        }

        // 同一未设置变量可能在多个键中重复引用，告警去重（ws_runner sort+dedup 先例）
        warnings.sort();
        warnings.dedup();
        context.extend(vars);
        (context, warnings)
    }

    /// 解析 CLI 变量参数（走查缺口 #6 家族收尾：`--var no_equals` 此前经
    /// filter_map 静默丢弃——用户显式传参落空必须告警，与 --env-file 同语义）
    pub fn parse_cli_var_outcome(s: &str) -> CliVarOutcome {
        match s.split_once('=') {
            Some((k, v)) if !k.trim().is_empty() => {
                CliVarOutcome::Parsed(k.trim().to_string(), v.trim().to_string())
            }
            // 值允许为空（`key=` → 空串，既有语义保留）
            // 空键（`=v` / 纯 `=`）单独成文案：与"缺 '=' "是不同的笔误形态
            Some((k, _)) if k.trim().is_empty() => {
                CliVarOutcome::Warn(format!("--var '{s}': 变量名为空，变量未生效"))
            }
            _ => CliVarOutcome::Warn(format!("--var '{s}': 缺少 '=' 分隔，变量未生效")),
        }
    }

    /// 解析多个 CLI `--var key=val` 参数；非法项不静默丢弃，收集到 warnings。
    pub fn parse_cli_vars_with_warnings(specs: &[String]) -> (Vec<(String, String)>, Vec<String>) {
        let mut parsed = Vec::new();
        let mut warnings = Vec::new();
        for s in specs {
            match Self::parse_cli_var_outcome(s) {
                CliVarOutcome::Parsed(k, v) => parsed.push((k, v)),
                CliVarOutcome::Warn(msg) => warnings.push(msg),
            }
        }
        (parsed, warnings)
    }

    /// 统一 5 层上下文装配入口（已具备 K-V 对的场景，如 Web `extra_variables`）。
    /// `env_file`: `Some(path)` 为显式 `--env-file`（缺失/损坏必告警）；
    /// `None` 为默认探测 `.env`（缺失是常态静默）。告警渲染权归调用方。
    pub fn load_context(
        env_name: Option<&str>,
        cli_vars: &[(String, String)],
        env_file: Option<&str>,
    ) -> (VariableContext, Vec<String>) {
        let (config, mut warnings) = Self::find_and_load();
        let config = config.unwrap_or_default();
        let env_file_to_load = env_file.map(|p| (p, true)).or(Some((".env", false)));
        let (context, env_warnings) =
            Self::build_context(&config, env_name, cli_vars, env_file_to_load);
        warnings.extend(env_warnings);
        (context, warnings)
    }

    /// 统一 5 层上下文装配入口（接收原始 `--var` 字符串切片，供 CLI Runner/Exporter/TUI 共用）。
    pub fn load_context_with_var_specs(
        env_name: Option<&str>,
        var_specs: &[String],
        env_file: Option<&str>,
    ) -> (VariableContext, Vec<String>) {
        Self::load_context_with_var_specs_base(env_name, var_specs, env_file, None)
    }

    /// 带「套件相邻」优先的上下文装配（N-1/W18：`rupost t <suite>` 时变量
    /// [environments] 与 [logs]/预检同一发现语义——base 上溯优先于 cwd 链）
    pub fn load_context_with_var_specs_base(
        env_name: Option<&str>,
        var_specs: &[String],
        env_file: Option<&str>,
        base: Option<&Path>,
    ) -> (VariableContext, Vec<String>) {
        let (cli_vars, mut warnings) = Self::parse_cli_vars_with_warnings(var_specs);
        let (config, mut cfg_warnings) = Self::find_and_load_with_base(base);
        let config = config.unwrap_or_default();
        let env_file_to_load = env_file.map(|p| (p, true)).or(Some((".env", false)));
        let (context, env_warnings) =
            Self::build_context(&config, env_name, &cli_vars, env_file_to_load);
        warnings.append(&mut cfg_warnings);
        warnings.extend(env_warnings);
        (context, warnings)
    }
}

/// 将 env 文件加载决策合并进变量表（`Warn` 文本转出站 warning）。
/// `.env` / `--env-file` / `.env.<env>` 三个加载点共用，DRY 归口。
fn apply_env_file(
    outcome: EnvFileOutcome,
    vars: &mut HashMap<String, String>,
    warnings: &mut Vec<String>,
) {
    match outcome {
        EnvFileOutcome::Loaded(env_vars) => {
            for (key, value) in env_vars {
                vars.insert(key, value);
            }
        }
        EnvFileOutcome::Silent => {}
        EnvFileOutcome::Warn(msg) => warnings.push(msg),
    }
}

#[cfg(test)]
mod tests {

    /// T1（WP-2026-11-14-01）：[plugins] 段 serde round-trip——全字段/缺段/未知字段容忍。
    #[test]
    fn test_plugin_toml_config_roundtrip_and_missing_section() {
        // 全字段
        let full = r#"
[environments.dev]
base_url = "http://x"

[plugins]
allow_missing_plugins = true
strict_plugins = false
plugin_timeout_secs = 15
plugin_env = ["AWS_ACCESS_KEY_ID", "VAULT_TOKEN=abc"]
allow_project_plugins = true
strict_vars = true
"#;
        let config: crate::variable::VariableConfig = toml::from_str(full).unwrap();
        let plugins = config.plugins.expect("[plugins] 段必须被解析");
        assert!(plugins.allow_missing_plugins);
        assert!(!plugins.strict_plugins);
        assert_eq!(plugins.plugin_timeout_secs, Some(15));
        assert_eq!(
            plugins.plugin_env,
            vec![
                "AWS_ACCESS_KEY_ID".to_string(),
                "VAULT_TOKEN=abc".to_string()
            ]
        );
        assert!(plugins.allow_project_plugins);
        assert!(plugins.strict_vars);

        // 缺段 → None（零破坏：旧 toml 兼容）
        let legacy: crate::variable::VariableConfig = toml::from_str(
            "[environments.dev]
base_url = \"http://x\"",
        )
        .unwrap();
        assert!(
            legacy.plugins.is_none(),
            "旧 toml 缺 [plugins] 段必须为 None"
        );

        // 未知字段容忍
        let future: crate::variable::VariableConfig =
            toml::from_str("[plugins]\nallow_missing_plugins = true\nfuture_field = \"whatever\"")
                .unwrap();
        assert!(future.plugins.unwrap().allow_missing_plugins);
    }

    /// T2（WP-2026-11-14-01）：find_and_load_plugin_config 决策表——
    /// 合法段/缺段/无文件/损坏文件四形态（损坏 → 默认 + 指名告警）。
    #[test]
    fn test_find_and_load_plugin_config_decision_table() {
        let dir = tempfile::tempdir().unwrap();
        let toml_path = dir.path().join("rupost.toml");

        // 形态 1：合法段
        std::fs::write(
            &toml_path,
            "[plugins]\nplugin_timeout_secs = 12\nallow_missing_plugins = true\n",
        )
        .unwrap();
        let (cfg, warnings) = ConfigLoader::load_plugin_config_from_path(&toml_path);
        assert_eq!(cfg.plugin_timeout_secs, Some(12));
        assert!(cfg.allow_missing_plugins);
        assert!(warnings.is_empty());

        // 形态 2：无 [plugins] 段 → 默认
        std::fs::write(&toml_path, "[environments.dev]\nbase_url = \"http://x\"").unwrap();
        let (cfg2, _) = ConfigLoader::load_plugin_config_from_path(&toml_path);
        assert_eq!(cfg2, PluginTomlConfig::default());

        // 形态 3：损坏 toml → 默认 + 指名告警（不 panic）
        std::fs::write(&toml_path, "[plugins\nbroken").unwrap();
        let (cfg3, warnings3) = ConfigLoader::load_plugin_config_from_path(&toml_path);
        assert_eq!(cfg3, PluginTomlConfig::default());
        assert!(
            warnings3.iter().any(|w| w.contains("[plugins]")),
            "解析失败必须指名 [plugins] 段: {:?}",
            warnings3
        );
    }
    use super::*;
    use crate::diagnostics::{BufferedWarningSink, warning_sink::format_stderr_line};
    use std::io::Write;
    use tempfile::NamedTempFile;

    #[test]
    fn test_load_from_path() {
        let config_content = r#"
[environments.dev]
base_url = "http://localhost:8080"
api_key = "dev-key"
"#;

        let mut temp_file = NamedTempFile::new().unwrap();
        temp_file.write_all(config_content.as_bytes()).unwrap();
        temp_file.flush().unwrap();

        let config = ConfigLoader::load_from_path(temp_file.path()).unwrap();
        assert_eq!(config.environments.len(), 1);
        assert!(config.get_environment("dev").is_some());
    }

    #[test]
    fn test_build_context() {
        let config_content = r#"
[environments.dev]
base_url = "http://localhost:8080"
token = "dev-token"

[environments.prod]
base_url = "https://api.example.com"
token = "${PROD_TOKEN}"
"#;

        let config: VariableConfig = toml::from_str(config_content).unwrap();

        // 测试 dev 环境
        let (context, warnings) = ConfigLoader::build_context(&config, Some("dev"), &[], None);
        assert!(
            warnings.is_empty(),
            "None env_file 不得产生告警: {warnings:?}"
        );
        assert_eq!(
            context.get("base_url").as_deref(),
            Some("http://localhost:8080")
        );
        assert_eq!(context.get("token").as_deref(), Some("dev-token"));

        // 测试 CLI 覆盖
        let cli_vars = vec![("token".to_string(), "custom-token".to_string())];
        let (context, _) = ConfigLoader::build_context(&config, Some("dev"), &cli_vars, None);
        assert_eq!(context.get("token").as_deref(), Some("custom-token"));
    }

    /// KI-2：顶层 `default_env` 必须被解析，且未显式指定环境时作为默认环境生效；
    /// 显式 -e 永远优先。
    #[test]
    fn test_default_env_fallback_and_explicit_override() {
        let config: VariableConfig = toml::from_str(
            r#"
default_env = "dev"

[environments.dev]
base_url = "http://dev.local"

[environments.staging]
base_url = "http://staging.local"
"#,
        )
        .unwrap();
        assert_eq!(config.default_env.as_deref(), Some("dev"));

        // 未显式指定环境 → 使用 default_env 指向的环境
        let (context, _) = ConfigLoader::build_context(&config, None, &[], None);
        assert_eq!(context.get("base_url").as_deref(), Some("http://dev.local"));

        // 显式指定环境 → 优先于 default_env
        let (context, _) = ConfigLoader::build_context(&config, Some("staging"), &[], None);
        assert_eq!(
            context.get("base_url").as_deref(),
            Some("http://staging.local")
        );

        // 旧 toml 无该键 → None（零破坏）
        let legacy: VariableConfig = toml::from_str(
            r#"
[environments.dev]
base_url = "http://dev.local"
"#,
        )
        .unwrap();
        assert!(legacy.default_env.is_none());
    }

    #[test]
    fn test_build_context_cascading_priority() {
        let config_content = r#"
[environments.dev]
base_url = "http://dev-gateway.internal:8080"
api_key = "global-key"
"#;
        let config: VariableConfig = toml::from_str(config_content).unwrap();

        // 1. 使用 tempfile 创建隔离的临时 `.env` 文件
        let env_content = r#"
base_url = http://localhost:8081
api_key = local-key
sys_var = local-sys
"#;
        let mut temp_file = tempfile::NamedTempFile::new().unwrap();
        temp_file.write_all(env_content.as_bytes()).unwrap();
        temp_file.flush().unwrap();
        let temp_path = temp_file.path().to_string_lossy().to_string();

        // 2. 注入系统环境变量（测试其覆盖 .env）
        unsafe {
            std::env::set_var("sys_var", "system-override-val");
        }

        // 3. 定义 CLI 覆盖
        let cli_vars = vec![("api_key".to_string(), "cli-override-key".to_string())];

        // 4. 执行 build_context 并验证 (显式传入 tempfile 路径)
        let (context, warnings) =
            ConfigLoader::build_context(&config, Some("dev"), &cli_vars, Some((&temp_path, true)));
        assert!(warnings.is_empty(), "存在的显式文件不得告警: {warnings:?}");

        // 5. 清理临时系统环境变量
        unsafe {
            std::env::remove_var("sys_var");
        }

        // 6. 验证级联优先级：
        // CLI > 系统变量 > .env > toml
        assert_eq!(context.get("api_key").as_deref(), Some("cli-override-key")); // CLI 覆盖了 toml 与 .env
        assert_eq!(
            context.get("sys_var").as_deref(),
            Some("system-override-val")
        ); // 系统变量覆盖了 .env
        assert_eq!(
            context.get("base_url").as_deref(),
            Some("http://localhost:8081")
        ); // .env 覆盖了 toml 中的 base_url
    }

    #[test]
    fn test_build_context_with_specific_env_file() {
        let config_content = r#"
[environments.prod]
base_url = "https://api.production.com"
api_key = "prod-global-key"
"#;
        let config: VariableConfig = toml::from_str(config_content).unwrap();

        // 创建临时 .env.prod 文件
        let env_content = "base_url = https://api.local-prod-proxy.com";
        fs::write(".env.prod", env_content).unwrap();

        // 执行加载 (env_name = "prod"；.env.prod 存在 → Loaded，零告警)
        let (context, warnings) = ConfigLoader::build_context(&config, Some("prod"), &[], None);
        assert!(
            warnings.is_empty(),
            "存在的 .env.prod 不得告警: {warnings:?}"
        );

        // 清理临时文件
        let _ = fs::remove_file(".env.prod");

        // 验证特定环境文件级联覆盖成功
        assert_eq!(
            context.get("base_url").as_deref(),
            Some("https://api.local-prod-proxy.com")
        );
        assert_eq!(context.get("api_key").as_deref(), Some("prod-global-key")); // 未在 .env.prod 覆盖的依然保持 toml 中定义
    }

    #[test]
    fn test_build_context_env_name_missing_in_toml_warns() {
        // 走查缺口 #6a 完整形态：--env 点名的环境在 toml 中不存在 → 告警
        // （toml 层与 .env.<name> 层同时落空，"以为切了环境实际没切"的最响信号）
        let config_content = r#"
[environments.dev]
base_url = "http://localhost:8080"
"#;
        let config: VariableConfig = toml::from_str(config_content).unwrap();

        // 拼错的环境名 → 恰好一条指名道姓的告警
        let (_context, warnings) =
            ConfigLoader::build_context(&config, Some("stagging"), &[], None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("[environments.stagging]")
                && warnings[0].contains(".env.stagging"),
            "告警应同时指明两层落空: {warnings:?}"
        );
        // 环境名命中 → 零告警
        let (_, warnings) = ConfigLoader::build_context(&config, Some("dev"), &[], None);
        assert!(warnings.is_empty(), "命中环境名不得告警: {warnings:?}");
        // 不指定环境 → 零告警
        let (_, warnings) = ConfigLoader::build_context(&config, None, &[], None);
        assert!(warnings.is_empty(), "{warnings:?}");

        // 反向守护①：toml 无任何环境段（未使用环境机制——cookie 隔离/env 文件
        // 模式）→ --env 不告警（审查精度修正：防逐次告警疲劳）
        let empty_config = VariableConfig::default();
        let (_, warnings) = ConfigLoader::build_context(&empty_config, Some("anything"), &[], None);
        assert!(
            warnings.is_empty(),
            "无环境段的配置不得因 --env 告警: {warnings:?}"
        );

        // 反向守护②：toml 未命中但 .env.<name> 命中 → 只落空一层不算，不告警
        let probe = ".env.gap6_review_probe";
        fs::write(probe, "probe_key = probe_val").unwrap();
        let (context, warnings) =
            ConfigLoader::build_context(&config, Some("gap6_review_probe"), &[], None);
        let _ = fs::remove_file(probe);
        assert!(warnings.is_empty(), "env 文件命中时不得告警: {warnings:?}");
        assert_eq!(context.get("probe_key").as_deref(), Some("probe_val"));
    }

    /// KI-23：default_env 回退命中的告警必须写明「来自 rupost.toml default_env」，
    /// 不得把回退环境写成用户传了 `--env`（反假守护：删 else 分支回落旧文案必红）。
    #[test]
    fn test_default_env_fallback_warning_names_source_not_fake_cli_flag() {
        // 场景：toml 声明了 default_env = "stagging"（拼错名）+ 其他环境段 →
        // 两层落空 → 告警来源必须是 default_env
        let config_content = r#"
default_env = "stagging"

[environments.dev]
base_url = "http://localhost:8080"
"#;
        let config: VariableConfig = toml::from_str(config_content).unwrap();

        // 未显式传环境 → default_env 回退落空 → 告警写 default_env 来源，无假 --env
        let (_, warnings) = ConfigLoader::build_context(&config, None, &[], None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("default_env stagging")
                && warnings[0].contains("来自 rupost.toml"),
            "告警必须写 default_env 来源: {warnings:?}"
        );
        assert!(
            !warnings[0].contains("--env stagging"),
            "回退场景不得出现假 --env 文案: {warnings:?}"
        );

        // 对照：显式 --env 同样落空 → 仍用 --env 文案
        let (_, warnings) = ConfigLoader::build_context(&config, Some("stagging"), &[], None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].contains("--env stagging"),
            "显式 --env 落空应保留 --env 文案: {warnings:?}"
        );
    }

    #[test]
    fn test_build_context_explicit_env_file_missing_warns() {
        // 走查缺口 #6b：显式指定的 env 文件不存在必须告警
        // （反转原 test_build_context_missing_env_file_tolerance 锁定的静默契约）
        let config_content = r#"
[environments.dev]
base_url = "http://localhost:8080"
"#;
        let config: VariableConfig = toml::from_str(config_content).unwrap();

        let (context, warnings) = ConfigLoader::build_context(
            &config,
            Some("dev"),
            &[],
            Some(("non_existent_file_path_123.env", true)),
        );

        // toml 变量不受影响，且恰好一条指名道姓的告警
        assert_eq!(
            context.get("base_url").as_deref(),
            Some("http://localhost:8080")
        );
        assert_eq!(warnings.len(), 1, "显式缺失应恰好一条告警: {warnings:?}");
        assert!(warnings[0].contains("不存在"), "{warnings:?}");
        assert!(
            warnings[0].contains("non_existent_file_path_123.env"),
            "{warnings:?}"
        );
    }

    /// 批三-6 #17 收口一致性守护：同一坏 toml，三路径的告警必须携带同一根因
    /// （"解析 ... 失败"）——杜绝"某路径静默、某路径告警"的漂移。
    #[test]
    fn test_corrupt_toml_warns_consistently_across_three_paths() {
        let dir = tempfile::TempDir::new().unwrap();
        let corrupt = dir.path().join("rupost.toml");
        std::fs::write(&corrupt, "not valid toml [[[").unwrap();

        // 路径 1：variables（try_load_config_file → find_and_load 链）
        let err = ConfigLoader::try_load_config_file(&corrupt).unwrap_err();
        assert!(err.contains("解析"), "{err}");

        // 路径 2：redaction（损坏 → 告警 + 回退 builtin，非静默）
        let (policy, warnings) = ConfigLoader::load_redaction_policy_from_path(&corrupt);
        assert!(
            warnings.iter().any(|w| w.contains("解析")),
            "redaction 路径损坏必须告警: {warnings:?}"
        );
        assert!(
            policy.is_sensitive("Authorization"),
            "回退后应为内置默认（硬键仍敏感）"
        );

        // 路径 3：plugins（损坏 → 告警 + 回退 default）
        let (cfg, warnings) = ConfigLoader::load_plugin_config_from_path(&corrupt);
        assert!(
            warnings.iter().any(|w| w.contains("解析")),
            "plugin 路径损坏必须告警: {warnings:?}"
        );
        assert!(cfg == Default::default(), "回退后应为默认配置");

        // 三路径根因同源：都含 "解析 {} 失败" 的路径名
        let _ = err; // 已断言
    }

    #[test]
    fn test_try_load_config_file_classifies_missing_vs_corrupt() {
        // 走查缺口 #6c：不存在 → Ok(None)（继续查找位），损坏 → Err(根因)
        use tempfile::NamedTempFile;

        // 1. 不存在 → Ok(None)
        let missing = std::path::Path::new("/no/such/rupost_toml_for_gap6.toml");
        assert!(
            ConfigLoader::try_load_config_file(missing)
                .unwrap()
                .is_none()
        );

        // 2. 合法 → Ok(Some)
        let mut ok = NamedTempFile::new().unwrap();
        ok.write_all(b"[environments.dev]\nbase_url = \"http://x\"\n")
            .unwrap();
        ok.flush().unwrap();
        assert!(
            ConfigLoader::try_load_config_file(ok.path())
                .unwrap()
                .is_some()
        );

        // 3. 损坏 → Err 且根因含"解析失败"（不再与"缺失"混同）
        let mut corrupt = NamedTempFile::new().unwrap();
        corrupt.write_all(b"not valid toml [[[\n").unwrap();
        corrupt.flush().unwrap();
        let err = ConfigLoader::try_load_config_file(corrupt.path()).unwrap_err();
        assert!(err.contains("失败"), "{err}");
        assert!(
            err.contains("环境变量配置未加载") && err.contains("请修复"),
            "损坏告警应说明后果并携带修复指引: {err}"
        );
    }

    #[test]
    fn test_parse_cli_var_outcome_parity() {
        assert_eq!(
            ConfigLoader::parse_cli_var_outcome("key=value"),
            CliVarOutcome::Parsed("key".to_string(), "value".to_string())
        );

        assert_eq!(
            ConfigLoader::parse_cli_var_outcome("url=https://example.com"),
            CliVarOutcome::Parsed("url".to_string(), "https://example.com".to_string())
        );

        assert!(matches!(
            ConfigLoader::parse_cli_var_outcome("invalid"),
            CliVarOutcome::Warn(_)
        ));
    }

    /// `--var` 决策表（#6 家族收尾）：显式传参落空必须告警，三调用点共用
    #[test]
    fn test_parse_cli_var_outcome_decision_table() {
        let cases: Vec<(&str, Option<(&str, &str)>)> = vec![
            ("key=value", Some(("key", "value"))),
            // 值含 '=' → 仅按首个切分（既有语义保留）
            ("a=b=c", Some(("a", "b=c"))),
            // 空值合法（`key=` → 空串）
            ("key=", Some(("key", ""))),
            // 两侧空白 trim
            ("  k  =  v  ", Some(("k", "v"))),
            // 缺 '=' → Warn
            ("no_equals", None),
            // 空键 → Warn
            ("=value", None),
            // 空串 → Warn
            ("", None),
        ];
        for (input, expected) in cases {
            match (ConfigLoader::parse_cli_var_outcome(input), expected) {
                (CliVarOutcome::Parsed(k, v), Some((ek, ev))) => {
                    assert_eq!((k.as_str(), v.as_str()), (ek, ev), "input={input:?}");
                }
                (CliVarOutcome::Warn(msg), None) => {
                    assert!(msg.contains("--var"), "告警应点名 --var: {msg}");
                    assert!(msg.contains("未生效"), "告警应说明后果: {msg}");
                }
                (got, want) => panic!("input={input:?}: got {got:?}, want {want:?}"),
            }
        }
    }

    /// toml `${VAR}` 未设置告警 + 同变量多处引用去重
    #[test]
    fn test_build_context_unset_toml_env_ref_warns_once() {
        let config_content = r#"
[environments.dev]
base_url = "${RUPOST_GAP6_UNSET_PROBE}/v1"
api_host = "${RUPOST_GAP6_UNSET_PROBE}"
plain = "no-ref"
"#;
        let config: VariableConfig = toml::from_str(config_content).unwrap();
        let (context, warnings) = ConfigLoader::build_context(&config, Some("dev"), &[], None);

        // 同一变量在两个键中引用 → 去重后恰好一条
        let hits: Vec<_> = warnings
            .iter()
            .filter(|w| w.contains("RUPOST_GAP6_UNSET_PROBE"))
            .collect();
        assert_eq!(hits.len(), 1, "同变量多处引用应去重: {warnings:?}");
        assert!(hits[0].contains("未设置"), "{hits:?}");
        // 字面量保留语义不变（既有行为）
        assert_eq!(
            context.get("base_url").as_deref(),
            Some("${RUPOST_GAP6_UNSET_PROBE}/v1")
        );
        assert_eq!(context.get("plain").as_deref(), Some("no-ref"));
    }

    /// `load_context` / `load_context_with_var_specs` 等价契约：
    /// 两条装配入口对同一输入产出一致上下文，且非法 `--var` 告警不静默。
    /// 注意：本测试有意走真实级联（`find_and_load` 从 cwd 发现仓库根 rupost.toml）——
    /// 断言均按探针键过滤，与宿主配置内容解耦，不因环境差异漂移。
    #[test]
    fn test_load_context_entry_points_equivalent() {
        // SAFETY: 测试进程单线程访问该探针变量，无并发读写
        unsafe {
            std::env::set_var("RUPOST_STEP5_PROBE_SET", "v-set");
        }

        // 规格入口：合法 + 非法 --var 混合
        let specs = vec![
            "k1=v1".to_string(),
            "bad_spec_no_equals".to_string(),
            "RUPOST_STEP5_PROBE_SET=cli-overrides".to_string(),
        ];
        let (ctx_specs, warn_specs) = ConfigLoader::load_context_with_var_specs(None, &specs, None);

        // 等价入口：手工解析出 K-V 对后走 load_context（Web extra_variables 形态）
        let (pairs, mut warn_kv) = ConfigLoader::parse_cli_vars_with_warnings(&specs);
        let (ctx_kv, warn_kv_rest) = ConfigLoader::load_context(None, &pairs, None);
        warn_kv.extend(warn_kv_rest);

        assert_eq!(
            ctx_specs.get("k1").as_deref(),
            ctx_kv.get("k1").as_deref(),
            "两入口对合法变量必须等价"
        );
        // CLI 覆盖优先于系统环境变量（5 层级联第 4 层）
        assert_eq!(
            ctx_specs.get("RUPOST_STEP5_PROBE_SET").as_deref(),
            Some("cli-overrides")
        );
        // 非法 spec 告警在两入口都可见且一致（反静默契约）
        let bad_specs: Vec<_> = warn_specs
            .iter()
            .filter(|w| w.contains("bad_spec_no_equals"))
            .collect();
        let bad_kv: Vec<_> = warn_kv
            .iter()
            .filter(|w| w.contains("bad_spec_no_equals"))
            .collect();
        assert_eq!(bad_specs.len(), 1, "规格入口应告警: {warn_specs:?}");
        assert_eq!(bad_kv.len(), 1, "K-V 入口应告警: {warn_kv:?}");
        assert_eq!(bad_specs[0], bad_kv[0], "告警文本应逐字一致");
        // 告警必须点名变量并说明后果（反静默文案契约，反转文案即红）
        assert!(
            bad_specs[0].contains("--var") && bad_specs[0].contains("未生效"),
            "{bad_specs:?}"
        );

        // SAFETY: 与上方 set_var 成对清理
        unsafe {
            std::env::remove_var("RUPOST_STEP5_PROBE_SET");
        }
    }

    #[test]
    fn test_find_and_load_redaction_policy_fallback() {
        // 未提供配置文件时，应回退至内置默认策略，且游标默认豁免
        let policy = ConfigLoader::find_and_load_redaction_policy();
        assert!(policy.is_sensitive("Authorization"));
        assert!(!policy.is_sensitive("next_token"));
    }

    #[test]
    fn test_load_redaction_policy_from_path_distinguishes_missing_and_malformed() {
        // 1. 文件不存在 -> 静默回退内置默认策略（无 warning）
        let missing = std::path::PathBuf::from("/tmp/rupost-nonexistent-redaction-policy.toml");
        let (policy, warning) = ConfigLoader::load_redaction_policy_from_path(&missing);
        assert!(warning.is_none(), "缺失文件不应产生告警: {warning:?}");
        assert!(policy.is_sensitive("Authorization"));

        // 2. 损坏的 TOML -> 产生可见 [!] 告警并安全回退内置默认策略
        let mut malformed = NamedTempFile::new().unwrap();
        malformed
            .write_all(b"[export.redaction\nbroken = [")
            .unwrap();
        malformed.flush().unwrap();
        let (policy, warning) = ConfigLoader::load_redaction_policy_from_path(malformed.path());
        let w = warning.expect("损坏配置必须产生可见告警");
        assert!(w.contains("[!]"), "{w}");
        assert!(policy.is_sensitive("Authorization"));

        // 3. 读取失败（传入目录路径） -> 产生可见 [!] 告警并安全回退内置默认策略
        let dir = tempfile::tempdir().unwrap();
        let (policy, warning) = ConfigLoader::load_redaction_policy_from_path(dir.path());
        let w = warning.expect("读取失败必须产生可见告警");
        assert!(w.contains("[!]"), "{w}");
        assert!(policy.is_sensitive("Authorization"));

        // 4. 合法配置 -> 正常加载自定义策略且无告警
        let mut valid = NamedTempFile::new().unwrap();
        valid
            .write_all(
                br#"[export.redaction]
sensitive_keys = ["x_custom_secret"]
"#,
            )
            .unwrap();
        valid.flush().unwrap();
        let (policy, warning) = ConfigLoader::load_redaction_policy_from_path(valid.path());
        assert!(warning.is_none(), "合法配置不应产生告警: {warning:?}");
        assert!(policy.is_sensitive("x_custom_secret"));
    }

    #[test]
    fn test_redaction_policy_sink_strips_duplicate_alert_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.toml");
        std::fs::write(&broken, "[export.redaction\nbad").unwrap();
        let sink = BufferedWarningSink::new();
        let _policy = ConfigLoader::load_redaction_policy_from_path_with_sink(&broken, &sink);
        let recs = sink.records();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].severity, WarningSeverity::Alert);
        let formatted = format_stderr_line(recs[0].severity, &recs[0].message);
        assert!(formatted.starts_with("[!] "));
        assert!(!formatted.contains("[!] [!]") && !formatted.contains("[WARN] [!]"));
    }
}

/// Q13（M0-Pre C1-0b）：`[history] mode` 解析——`session_plaintext`（出厂默认）
/// 记录明文（0600 本地私有），`redacted` 记录前就地脱敏（凭据/PII 不可逆打码）。
/// 未知取值**显式报错**（防 KI-7 静默回退把"以为开了脱敏"变成假绿）。
pub fn parse_history_mode(mode: Option<&str>) -> crate::Result<bool> {
    match mode.map(str::trim) {
        None => Ok(false),
        Some("session_plaintext") => Ok(false),
        Some("redacted") => Ok(true),
        Some(other) => Err(crate::RupostError::ParseError(format!(
            "无效的 [history] mode '{other}'（合法取值: session_plaintext|redacted）"
        ))),
    }
}

/// Issue #30：`--save-snapshot` 脱敏裁决（优先级：CLI 显式旗标 > `[history] mode` 配置）。
pub fn resolve_snapshot_masking(cli_mask: bool, cli_no_mask: bool, config_redacted: bool) -> bool {
    if cli_mask {
        true
    } else if cli_no_mask {
        false
    } else {
        config_redacted
    }
}

#[cfg(test)]
mod history_mode_tests {
    use super::{ConfigLoader, parse_history_mode, resolve_snapshot_masking};

    /// Q13（M0-Pre C1-0b）决策表：默认明文；显式 redacted 开；未知值显式报错
    /// （反假守护：未知值若静默回退 → 第三臂变红）。
    #[test]
    fn test_parse_history_mode_decision_table() {
        assert!(
            !parse_history_mode(None).unwrap(),
            "缺省 = session_plaintext"
        );
        assert!(!parse_history_mode(Some("session_plaintext")).unwrap());
        assert!(parse_history_mode(Some("redacted")).unwrap());
        assert!(parse_history_mode(Some(" redacted ")).unwrap(), "容忍空白");
        let err = parse_history_mode(Some("encrypted")).unwrap_err();
        assert!(
            err.to_string().contains("session_plaintext|redacted"),
            "{err}"
        );
    }

    /// Issue #30：`--save-snapshot` 与 `[history] mode` 统一裁决表
    #[test]
    fn test_resolve_snapshot_masking_and_base_discovery() {
        assert!(resolve_snapshot_masking(true, false, false));
        assert!(!resolve_snapshot_masking(false, true, true));
        assert!(resolve_snapshot_masking(false, false, true));
        assert!(!resolve_snapshot_masking(false, false, false));

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("rupost.toml"),
            "[history]\nmode = \"redacted\"\n",
        )
        .unwrap();
        assert!(ConfigLoader::find_history_mode_with_base(Some(dir.path())).unwrap());

        std::fs::write(
            dir.path().join("rupost.toml"),
            "[history]\nmode = \"session_plaintext\"\n",
        )
        .unwrap();
        assert!(!ConfigLoader::find_history_mode_with_base(Some(dir.path())).unwrap());
    }
}
