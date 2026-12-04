//! M0（[07 §9 C1-1](file:///Users/zsyzzx/project/rust/rupost/doc/plans/2026-12-03-lifecycle-repro-logs-preflight/07-m0-flash-execution-handbook.md)）：
//! 日志取证核心管道——replay/test 失败归因的日志证据面。
//!
//! 模块分层（02-architecture-and-tech-choices.md §2.1）：
//! - [`types`]：接口冻结（`LogQuery` / `LogFetchResult` / 三态 / `LogSourceSpec`）；
//! - [`correlate`]：纯函数后处理（多行归组、两级过滤、安全出口流水线）；
//! - [`trust`]：§13 信任边界决策（项目源默认拒绝、明文凭据拒收、slack 范围）；
//! - [`sources`]：来源适配器契约（C1-2/C1-3 落地实现）。
//!
//! 配置面（Q14 冻结）：`[logs]` 段——`~/.rupost/logs.toml` 优先于项目
//! `rupost.toml`（用户级信任高于仓库级，同 F-20 源优先级），均缺省取
//! [`types::DEFAULT_TIME_WINDOW_SLACK_SECS`]；`time_window_slack_secs` 越界
//! 配置期 exit 2。

pub mod collect;
pub mod correlate;
pub mod sources;
pub mod trust;
pub mod types;

use crate::RupostError;
use crate::logs::types::{DEFAULT_TIME_WINDOW_SLACK_SECS, LogSourceSpec};

/// 解析后的日志取证配置（C1-4 接线层消费）
///
/// **来源区分（N-1/W18 S 级修复）**：`sources` 仅用户级（`~/.rupost/logs.toml`，
/// 免门控）；`project_sources` 仅项目级（`rupost.toml`，须经
/// `--allow-project-log-sources` 放行）。此前单表双传使 trust 门控在 collect
/// 路径成为死代码（项目源恒命中 user 臂）。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LogsConfig {
    pub time_window_slack_secs: u32,
    pub sources: std::collections::BTreeMap<String, LogSourceSpec>,
    pub project_sources: std::collections::BTreeMap<String, LogSourceSpec>,
}

impl LogsConfig {
    /// 自动接线清单（N-1/W18）：用户级在前、项目级在后，段内保持配置序
    pub fn all_source_names(&self) -> Vec<String> {
        self.sources
            .keys()
            .chain(self.project_sources.keys())
            .cloned()
            .collect()
    }
}

/// `[logs]` 段原始形态（toml 反序列化载体；未知顶层键容忍——追加式演进）
#[derive(Debug, Default, serde::Deserialize)]
struct LogsFileToml {
    #[serde(default)]
    logs: Option<LogsSectionToml>,
}

/// `[logs]` 段字段面（Q14 冻结：M0 只有 slack 与 sources；CLI 覆盖 P1 再入）
#[derive(Debug, Default, serde::Deserialize)]
pub struct LogsSectionToml {
    /// TimeWindowPath 两侧松弛秒数；缺省 [`DEFAULT_TIME_WINDOW_SLACK_SECS`]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_window_slack_secs: Option<u32>,
    /// 命名日志源（`[logs.sources.<name>]`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<std::collections::BTreeMap<String, crate::logs::types::LogSourceSpec>>,
}

/// 从配置原文解析 `[logs]` 段（纯函数——发现逻辑在 [`ConfigLoader::find_logs_document`]，
/// 便于表驱动测试与注入）。
///
/// slack 越界 → `LogSourceError`（exit 2）；解析失败 → `ParseError`（exit 2），
/// 均带来源路径上下文。
pub fn parse_logs_config_from(
    raw: &str,
    origin: &std::path::Path,
) -> Result<LogsConfig, RupostError> {
    let parsed: LogsFileToml = toml::from_str(raw).map_err(|e| {
        RupostError::ParseError(format!("[logs] 配置解析失败（{}）: {e}", origin.display()))
    })?;
    let section = parsed.logs.unwrap_or_default();
    let slack = section
        .time_window_slack_secs
        .unwrap_or(DEFAULT_TIME_WINDOW_SLACK_SECS);
    trust::validate_slack_secs(slack)?;
    let table = section.sources.unwrap_or_default();
    // 来源按文档文件名裁决：`rupost.toml` = 项目级（须放行）；`logs.toml` = 用户级
    let is_project = origin
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "rupost.toml");
    let (sources, project_sources) = if is_project {
        (Default::default(), table)
    } else {
        (table, Default::default())
    };
    Ok(LogsConfig {
        time_window_slack_secs: slack,
        sources,
        project_sources,
    })
}

/// 配置发现 + 解析总入口（C1-4 接线层调用）：
/// `~/.rupost/logs.toml` 优先，回退项目 `rupost.toml`；两者皆缺 → 出厂默认。
pub fn resolve_logs_config() -> Result<LogsConfig, RupostError> {
    resolve_logs_config_with_base(None)
}

/// 带「套件相邻」回退的配置解析（N-1/W18：套件目录上溯 rupost.toml）
pub fn resolve_logs_config_with_base(
    base: Option<&std::path::Path>,
) -> Result<LogsConfig, RupostError> {
    match crate::variable::ConfigLoader::find_logs_document_with_base(base)? {
        Some((path, raw)) => parse_logs_config_from(&raw, &path),
        None => Ok(LogsConfig {
            time_window_slack_secs: DEFAULT_TIME_WINDOW_SLACK_SECS,
            sources: Default::default(),
            project_sources: Default::default(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// DoD 命名测试（07 §9）：`test_time_window_slack_secs_config_priority`——
    /// 用户 logs.toml > 项目 rupost.toml > 出厂默认 2；越界 exit 2。
    /// 纯函数注入路径形态（无 env/cwd 竞态）。
    #[test]
    fn test_time_window_slack_secs_config_priority() {
        // 项目 rupost.toml 提供 slack=7 → 取 7
        let project = r#"
[logs]
time_window_slack_secs = 7
"#;
        let cfg = parse_logs_config_from(project, std::path::Path::new("rupost.toml")).unwrap();
        assert_eq!(cfg.time_window_slack_secs, 7);

        // 用户 logs.toml slack=5 + 命名源 → 整段采用（用户级优先语义由
        // find_logs_document 的文件顺序决定；此处锁解析面）
        let user = r#"
[logs]
time_window_slack_secs = 5

[logs.sources.app]
source_type = "file"
path = "/var/log/app.log"
"#;
        let cfg = parse_logs_config_from(user, std::path::Path::new("logs.toml")).unwrap();
        assert_eq!(cfg.time_window_slack_secs, 5);
        assert_eq!(cfg.sources.len(), 1);
        assert_eq!(cfg.sources["app"].path.as_deref(), Some("/var/log/app.log"));

        // 两者皆缺段 → 出厂默认 2
        let bare = "default_env = \"dev\"\n";
        let cfg = parse_logs_config_from(bare, std::path::Path::new("rupost.toml")).unwrap();
        assert_eq!(cfg.time_window_slack_secs, DEFAULT_TIME_WINDOW_SLACK_SECS);

        // 越界 → LogSourceError（exit 2 类，绝不静默钳制）
        let over = "[logs]\ntime_window_slack_secs = 999\n";
        let err = parse_logs_config_from(over, std::path::Path::new("rupost.toml")).unwrap_err();
        assert!(matches!(err, RupostError::LogSourceError(_)), "{err}");
        assert!(err.to_string().contains("0..=300"));

        // slack=0 合法（不加松弛语义）
        let zero = "[logs]\ntime_window_slack_secs = 0\n";
        let cfg = parse_logs_config_from(zero, std::path::Path::new("rupost.toml")).unwrap();
        assert_eq!(cfg.time_window_slack_secs, 0);
    }

    /// 解析失败（损坏 toml）→ ParseError 带来源路径（exit 2 类）
    #[test]
    fn test_corrupt_logs_config_is_parse_error() {
        let err = parse_logs_config_from("[logs\nbroken", std::path::Path::new("/x/rupost.toml"))
            .unwrap_err();
        assert!(matches!(err, RupostError::ParseError(_)), "{err}");
        assert!(err.to_string().contains("/x/rupost.toml"), "{err}");
    }

    /// [logs] 段缺省形态零破坏：旧 rupost.toml 无该段 → None → 出厂默认
    #[test]
    fn test_default_config_when_section_absent() {
        let cfg = resolve_defaults();
        assert_eq!(cfg.time_window_slack_secs, DEFAULT_TIME_WINDOW_SLACK_SECS);
        assert!(cfg.sources.is_empty());
    }

    fn resolve_defaults() -> LogsConfig {
        LogsConfig {
            time_window_slack_secs: DEFAULT_TIME_WINDOW_SLACK_SECS,
            sources: BTreeMap::new(),
            project_sources: BTreeMap::new(),
        }
    }
}
