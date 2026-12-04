//! M0 C1-1（02-architecture-and-tech-choices.md §2.4 + development_standards §13）：日志源信任边界——纯决策。
//!
//! 裁决面：slack 合法范围、项目仓库配置源默认拒绝（供应链姿态，与插件
//! `--allow-project-log-sources` 同型）、命名源解析优先级。所有裁决表驱动，
//! 错误一律 [`RupostError::LogSourceError`]（main.rs 注册为 exit 2）。

use crate::RupostError;
use crate::logs::types::{LogSourceSpec, MAX_TIME_WINDOW_SLACK_SECS};

/// slack 合法范围校验：`0..=300`（0 = 不加松弛，仅精确落在窗口）。
/// 越界属配置错误（exit 2），绝不静默钳制（防「配 3000 却静默跑 300」的假绿）。
pub fn validate_slack_secs(v: u32) -> Result<(), RupostError> {
    if v <= MAX_TIME_WINDOW_SLACK_SECS {
        Ok(())
    } else {
        Err(RupostError::LogSourceError(format!(
            "[logs] time_window_slack_secs = {v} 超出合法范围 0..={MAX_TIME_WINDOW_SLACK_SECS}（配置期拒绝，请修正 rupost.toml / ~/.rupost/logs.toml）"
        )))
    }
}

/// 命名源解析结果：显式 URI 直通（不经仓库配置），或来自用户/项目配置的规格
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedSource {
    /// CLI 显式 URI（`--log-source file:///x.log` 等，含 `://` 即视为 URI）
    Uri(String),
    /// 命中命名配置（来源登记在案，供 warning 标注）
    Named(Box<LogSourceSpec>, SourceOrigin),
}

/// 命名配置的来源层级（报告与告警引用）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceOrigin {
    /// `~/.rupost/logs.toml`（用户主目录，信任级高于项目仓库）
    UserConfig,
    /// 项目 `rupost.toml [logs.sources.*]`（须 `--allow-project-log-sources` 显式放行）
    ProjectConfig,
}

/// 命名源解析（F-20 优先级冻结）：
/// 1. `arg` 含 `://` → 显式 URI，直通；
/// 2. 用户 logs.toml 命中 → `Named(.., UserConfig)`；
/// 3. 项目 rupost.toml 命中 → **须 `allow_project_log_sources` 放行**，否则
///    `LogSourceError`（默认拒绝——仓库可执行配置供应链姿态，与插件门控同型）；
/// 4. 两者皆无 → `LogSourceError` 指名处方。
pub fn resolve_log_source(
    arg: &str,
    user_sources: &std::collections::BTreeMap<String, LogSourceSpec>,
    project_sources: &std::collections::BTreeMap<String, LogSourceSpec>,
    allow_project_log_sources: bool,
) -> Result<ResolvedSource, RupostError> {
    if arg.contains("://") {
        return Ok(ResolvedSource::Uri(arg.to_string()));
    }
    if let Some(spec) = user_sources.get(arg) {
        let mut spec = spec.clone();
        if spec.name.is_empty() {
            spec.name = arg.to_string();
        }
        return Ok(ResolvedSource::Named(
            Box::new(spec),
            SourceOrigin::UserConfig,
        ));
    }
    if let Some(spec) = project_sources.get(arg) {
        if !allow_project_log_sources {
            return Err(RupostError::LogSourceError(format!(
                "日志源 \"{arg}\" 来自项目 rupost.toml [logs.sources.*]——仓库内可执行/可寻址配置默认拒绝；\
                 确认可信请加 --allow-project-log-sources，或将源迁入 ~/.rupost/logs.toml（用户级，免门控）"
            )));
        }
        let mut spec = spec.clone();
        if spec.name.is_empty() {
            spec.name = arg.to_string();
        }
        return Ok(ResolvedSource::Named(
            Box::new(spec),
            SourceOrigin::ProjectConfig,
        ));
    }
    Err(RupostError::LogSourceError(format!(
        "未找到日志源 \"{arg}\"：既非含 :// 的显式 URI，也未在 ~/.rupost/logs.toml 或项目 rupost.toml [logs.sources.*] 中定义"
    )))
}

/// `file://` URI 提取本地路径（H-08：Windows 盘符形态 `file:///C:/x` 与
/// Unix `file:///var/log/x.log` 统一处理；非法形态拒绝不留糊区）。
pub fn file_uri_to_path(uri: &str) -> Result<std::path::PathBuf, RupostError> {
    let rest = uri
        .strip_prefix("file://")
        .ok_or_else(|| RupostError::LogSourceError(format!("非 file:// URI: {uri}")))?;
    if rest.is_empty() || rest == "/" {
        return Err(RupostError::LogSourceError(
            "file:// URI 缺少路径".to_string(),
        ));
    }
    // `file:///var/x` → `/var/x`（Unix 绝对路径即 rest 本身）；
    // Windows 盘符 `file:///C:/x` → rest = `/C:/x` → 剥引导斜杠取 `C:/x`
    let path = if rest.len() >= 3
        && rest.starts_with('/')
        && rest.as_bytes()[1].is_ascii_alphabetic()
        && rest.as_bytes()[2] == b':'
    {
        &rest[1..]
    } else {
        rest
    };
    // 绝对性判定跨平台：Unix `/` 前缀或 Windows 盘符 `X:/`
    let bytes = path.as_bytes();
    let absolute = path.starts_with('/')
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && (bytes[2] == b'/' || bytes[2] == b'\\'));
    if !absolute {
        return Err(RupostError::LogSourceError(format!(
            "file:// URI 必须携带绝对路径（形如 file:///var/log/app.log 或 Windows file:///C:/log/app.log）: {uri}"
        )));
    }
    Ok(std::path::PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn sources(entries: &[(&str, &str)]) -> BTreeMap<String, LogSourceSpec> {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), LogSourceSpec::named(*v)))
            .collect()
    }

    /// slack 范围决策表：0/2/300 合法，301+ 拒绝（不静默钳制）
    #[test]
    fn test_slack_range_table() {
        assert!(validate_slack_secs(0).is_ok());
        assert!(validate_slack_secs(2).is_ok());
        assert!(validate_slack_secs(300).is_ok());
        let err = validate_slack_secs(301).unwrap_err();
        assert!(err.to_string().contains("0..=300"), "{err}");
        assert!(matches!(err, RupostError::LogSourceError(_)));
    }

    /// F-20 优先级决策表（反假守护：删 allow_project 臂 → 项目源静默放行，
    /// 拒绝臂红；删 unknown 臂 → 未知名静默通过红）
    #[test]
    fn test_resolve_priority_table() {
        let user = sources(&[("app", "user-app")]);
        let project = sources(&[("app", "proj-app"), ("proj", "proj-only")]);

        // 显式 URI 直通
        let r = resolve_log_source("file:///var/log/x.log", &user, &project, false).unwrap();
        assert_eq!(r, ResolvedSource::Uri("file:///var/log/x.log".to_string()));

        // 用户配置优先（同名遮蔽项目）
        let r = resolve_log_source("app", &user, &project, false).unwrap();
        assert_eq!(
            r,
            ResolvedSource::Named(
                Box::new(LogSourceSpec::named("user-app")),
                SourceOrigin::UserConfig
            )
        );

        // 仅项目有 → 默认拒绝（供应链门控）
        let err = resolve_log_source("proj", &user, &project, false).unwrap_err();
        assert!(
            err.to_string().contains("--allow-project-log-sources"),
            "{err}"
        );

        // 显式放行 → 通过且来源登记
        let r = resolve_log_source("proj", &user, &project, true).unwrap();
        assert_eq!(
            r,
            ResolvedSource::Named(
                Box::new(LogSourceSpec::named("proj-only")),
                SourceOrigin::ProjectConfig
            )
        );

        // 未知名 → 处方性错误
        let err = resolve_log_source("ghost", &user, &project, true).unwrap_err();
        assert!(err.to_string().contains("ghost"), "{err}");
    }

    /// file:// 路径提取：Unix / Windows 盘符 / 缺路径 / 相对糊区（H-08）
    #[test]
    fn test_file_uri_variants() {
        assert_eq!(
            file_uri_to_path("file:///var/log/app.log").unwrap(),
            std::path::PathBuf::from("/var/log/app.log")
        );
        assert_eq!(
            file_uri_to_path("file:///C:/Users/x/app.log").unwrap(),
            std::path::PathBuf::from("C:/Users/x/app.log")
        );
        assert!(file_uri_to_path("http:///not-file").is_err());
        assert!(file_uri_to_path("file://").is_err());
        assert!(file_uri_to_path("file:///").is_err());
    }
}
