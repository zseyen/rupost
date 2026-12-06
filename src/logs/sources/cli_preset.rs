//! M0 C1-3（02-architecture-and-tech-choices.md §2.3 Tier 2）：`docker://` / `compose://` / `k8s://` 纯 argv 预设。
//!
//! 安全纪律：**纯 argv，无 shell**——命令串按表驱动模板拼接，目标/服务/命名
//! 空间等 URI 成分经白名单字符校验（防 `; rm -rf` 经容器名注入参数面）；
//! 相对时间窗在执行时刻派生（`--since {since_secs}s`，F-12 同源）。

use crate::RupostError;
use crate::logs::correlate::correlate_and_filter;
use crate::logs::sources::cmd::StdCommandRunner;
use crate::logs::sources::{CommandRunner, LogSource};
use crate::logs::types::{LogFetchResult, LogFetchStatus, LogQuery, LogSourceSpec};
use crate::security::redact::RedactionPolicy;
use std::time::Instant;

/// 容器名/服务名/选择器白名单字符（docker/k8s 命名规范交集）
fn valid_target(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | ',')
        })
        && !s.starts_with('-')
}

/// `docker://<container>` → `["docker","logs","--since","{since}s","--timestamps","<container>"]`
pub fn build_docker_argv(container: &str, since_secs: u64) -> Result<Vec<String>, RupostError> {
    if !valid_target(container) {
        return Err(RupostError::LogSourceError(format!(
            "docker:// 目标非法（空/含白名单外字符/以 - 开头）: {container:?}"
        )));
    }
    Ok(vec![
        "docker".to_string(),
        "logs".to_string(),
        "--since".to_string(),
        format!("{since_secs}s"),
        "--timestamps".to_string(),
        container.to_string(),
    ])
}

/// `compose://<service>` → `["docker","compose","logs","--no-color","--since","{since}s","--timestamps","<service>"]`
pub fn build_compose_argv(service: &str, since_secs: u64) -> Result<Vec<String>, RupostError> {
    if !valid_target(service) {
        return Err(RupostError::LogSourceError(format!(
            "compose:// 目标非法: {service:?}"
        )));
    }
    Ok(vec![
        "docker".to_string(),
        "compose".to_string(),
        "logs".to_string(),
        "--no-color".to_string(),
        "--since".to_string(),
        format!("{since_secs}s"),
        "--timestamps".to_string(),
        service.to_string(),
    ])
}

/// `k8s://<namespace>/<label-selector>` → kubectl argv（F-20 冻结模板）
pub fn build_k8s_argv(target: &str, since_secs: u64) -> Result<Vec<String>, RupostError> {
    let Some((ns, selector)) = target.split_once('/') else {
        return Err(RupostError::LogSourceError(format!(
            "k8s:// 形态必须为 <namespace>/<label-selector>: {target:?}"
        )));
    };
    if !valid_target(ns) || !valid_target(selector) {
        return Err(RupostError::LogSourceError(format!(
            "k8s:// namespace/selector 含非法字符: {target:?}"
        )));
    }
    Ok(vec![
        "kubectl".to_string(),
        "logs".to_string(),
        "-n".to_string(),
        ns.to_string(),
        "-l".to_string(),
        selector.to_string(),
        format!("--since={since_secs}s"),
        "--all-containers=true".to_string(),
        "--prefix=true".to_string(),
        "--timestamps=true".to_string(),
        "--tail=1000".to_string(),
    ])
}

/// URI scheme → argv 构造（路由单点）
pub fn build_preset_argv(
    scheme: &str,
    target: &str,
    since_secs: u64,
) -> Result<Vec<String>, RupostError> {
    match scheme {
        "docker" => build_docker_argv(target, since_secs),
        "compose" => build_compose_argv(target, since_secs),
        "k8s" => build_k8s_argv(target, since_secs),
        other => Err(RupostError::LogSourceError(format!(
            "未知预设 scheme: {other:?}（支持 docker|compose|k8s）"
        ))),
    }
}

/// Tier 2 预设源（经 [`CommandRunner`] 注入执行，L2 单测锁 argv 契约）
pub struct CliPresetSource<R: CommandRunner> {
    spec: LogSourceSpec,
    scheme: String,
    target: String,
    runner: R,
}

impl CliPresetSource<StdCommandRunner> {
    /// 从命名规格构造：`container`/`service`/`namespace`+`selector` 或
    /// `uri = "docker://app"` 形态二选一
    pub fn from_spec(spec: LogSourceSpec) -> Result<Self, RupostError> {
        Self::with_runner(spec, StdCommandRunner)
    }
}

impl<R: CommandRunner> CliPresetSource<R> {
    pub fn with_runner(spec: LogSourceSpec, runner: R) -> Result<Self, RupostError> {
        // 显式 URI 优先（cli_preset 形态下 uri 字段承载 docker://target 等）
        if let Some(uri) = spec.uri.clone() {
            let (scheme, target) = uri
                .split_once("://")
                .ok_or_else(|| RupostError::LogSourceError(format!("uri 缺少 scheme: {uri:?}")))?;
            return Ok(Self {
                spec,
                scheme: scheme.to_string(),
                target: target.to_string(),
                runner,
            });
        }
        let target_owned = if let Some(c) = spec.container.as_deref() {
            ("docker", c.to_string())
        } else if let Some(svc) = spec.service.as_deref() {
            ("compose", svc.to_string())
        } else if let (Some(ns), Some(sel)) = (spec.namespace.as_deref(), spec.selector.as_deref())
        {
            ("k8s", format!("{ns}/{sel}"))
        } else {
            return Err(RupostError::LogSourceError(format!(
                "预设日志源 {:?} 缺少 container/service/namespace+selector/uri 字段",
                spec.name
            )));
        };
        let (scheme, target) = target_owned;
        Ok(Self {
            spec,
            scheme: scheme.to_string(),
            target,
            runner,
        })
    }

    fn fetch_once(&self, _query: &LogQuery, since_secs: u64) -> Result<Vec<String>, RupostError> {
        let argv = build_preset_argv(&self.scheme, &self.target, since_secs)?;
        let out = self.runner.run(&argv, &[], 10_000)?;
        // code None = 超时被组杀（与 collect.rs 同语义：-1）——不得静默当数据消费
        let code = out.code.unwrap_or(-1);
        if code != 0 {
            let stderr = crate::security::redact::mask_pii(&String::from_utf8_lossy(&out.stderr));
            return Err(RupostError::LogSourceError(format!(
                "{} 退出码 {code}: {}",
                self.scheme,
                stderr.trim()
            )));
        }
        let stdout = String::from_utf8_lossy(&out.stdout);
        Ok(stdout.lines().map(|l| l.to_string()).collect())
    }
}

impl<R: CommandRunner> LogSource for CliPresetSource<R> {
    fn name(&self) -> &str {
        &self.spec.name
    }

    fn fetch(&self, query: &LogQuery) -> LogFetchResult {
        let t0 = Instant::now();
        let slack = crate::logs::resolve_logs_config()
            .map(|c| c.time_window_slack_secs)
            .unwrap_or(crate::logs::types::DEFAULT_TIME_WINDOW_SLACK_SECS);
        let since_secs = u64::try_from(
            (Utc::now() - query.start_ts).num_seconds().max(0) + i64::from(slack) + 60,
        )
        .unwrap_or(u64::MAX);

        let lines = match self.fetch_once(query, since_secs) {
            Ok(l) => l,
            Err(e) => {
                return LogFetchResult {
                    source_name: self.spec.name.clone(),
                    status: LogFetchStatus::SourceError,
                    match_mode: None,
                    events: Vec::new(),
                    truncated: false,
                    elapsed_ms: u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
                    concurrent_requests_in_window: None,
                    warning: Some(crate::security::redact::mask_pii(
                        &crate::security::redact::mask_inline_secrets(&e.to_string()),
                    )),
                    dropped_error_events: None,
                };
            }
        };
        let events = crate::logs::correlate::group_multiline(&lines);
        let policy = RedactionPolicy::builtin();
        let outcome = correlate_and_filter(&events, query, slack, &policy, 0);
        LogFetchResult {
            source_name: self.spec.name.clone(),
            status: if outcome.match_mode.is_some() {
                LogFetchStatus::Matched
            } else {
                LogFetchStatus::NoMatch
            },
            match_mode: outcome.match_mode,
            events: outcome.events,
            truncated: outcome.truncated,
            elapsed_ms: u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
            concurrent_requests_in_window: None,
            dropped_error_events: crate::logs::types::dropped_error_count(
                outcome.dropped_error_events,
            ),
            warning: None,
        }
    }
}

use chrono::Utc;

#[cfg(test)]
mod tests {
    use super::*;

    /// argv 决策表（02-architecture-and-tech-choices.md §2.3 冻结模板逐字段）
    #[test]
    fn preset_argv_tables() {
        let docker = build_docker_argv("order-svc", 90).unwrap();
        assert_eq!(
            docker,
            vec![
                "docker",
                "logs",
                "--since",
                "90s",
                "--timestamps",
                "order-svc"
            ]
        );
        let compose = build_compose_argv("web", 5).unwrap();
        assert!(compose.contains(&"--no-color".to_string()));
        assert_eq!(compose.last().unwrap(), "web");
        let k8s = build_k8s_argv("prod/app=web", 120).unwrap();
        assert!(k8s.contains(&"-n".to_string()) && k8s.contains(&"prod".to_string()));
        assert!(k8s.iter().any(|a| a == "--since=120s"));
        assert!(k8s.iter().any(|a| a == "--tail=1000"));
    }

    /// 注入防护决策表：`;`/反引号/空白/前导 `-` 一律拒绝（纯 argv 面不含 shell，
    /// 但仍防参数注入面污染——容器名不可携带白名单外成分）
    #[test]
    fn target_injection_rejected() {
        for bad in ["", "a b", "x;y", "`id`", "-rf", "a,b;c", "$(id)"] {
            assert!(build_docker_argv(bad, 1).is_err(), "{bad:?} 必须拒绝");
        }
        for good in ["order-svc", "app_1", "svc.web", "prod/app=web,other=b"] {
            assert!(build_docker_argv(good, 1).is_ok(), "{good:?} 必须放行");
        }
        // k8s 缺 '/' → Err
        assert!(build_k8s_argv("just-ns", 1).is_err());
    }

    /// fake runner：stdout 行 → 命中（ExactCorrelationId）+ argv 锁定
    #[test]
    fn cli_preset_source_with_fake_runner() {
        struct FakeRunner;
        impl CommandRunner for FakeRunner {
            fn run(
                &self,
                argv: &[String],
                _env: &[(String, String)],
                _timeout_ms: u64,
            ) -> std::io::Result<crate::logs::sources::ProcessOutput> {
                // 锁 argv：docker 预设收到的最后一段即容器名
                assert_eq!(argv[0], "docker");
                assert_eq!(argv[1], "logs");
                let stdout = b"2026-12-04T10:00:00.000000000Z rid-cli-9 exploded\nnoise\n";
                Ok(crate::logs::sources::ProcessOutput {
                    stdout: stdout.to_vec(),
                    stderr: Vec::new(),
                    code: Some(0),
                })
            }
        }
        let mut spec = LogSourceSpec::named("cli");
        spec.container = Some("order-svc".to_string());
        let src = CliPresetSource::with_runner(spec, FakeRunner).unwrap();
        let now = Utc::now();
        let q = LogQuery {
            request_id: Some("rid-cli-9".to_string()),
            trace_id: None,
            start_ts: now - chrono::Duration::seconds(200),
            end_ts: now - chrono::Duration::seconds(100),
            method: "GET".to_string(),
            path: "/x".to_string(),
            status: Some(500),
            max_lines: 200,
            max_bytes: 65_536,
        };
        let out = src.fetch(&q);
        assert_eq!(out.status, LogFetchStatus::Matched);
        assert_eq!(
            out.match_mode,
            Some(crate::logs::types::LogMatchMode::ExactCorrelationId)
        );
    }

    /// 非零退出 → SourceError 三态（warning 脱敏）
    #[test]
    fn nonzero_exit_is_source_error() {
        struct FailRunner;
        impl CommandRunner for FailRunner {
            fn run(
                &self,
                _argv: &[String],
                _env: &[(String, String)],
                _timeout_ms: u64,
            ) -> std::io::Result<crate::logs::sources::ProcessOutput> {
                Ok(crate::logs::sources::ProcessOutput {
                    stdout: Vec::new(),
                    stderr: b"Error response from daemon: no such container".to_vec(),
                    code: Some(1),
                })
            }
        }
        let mut spec = LogSourceSpec::named("cli");
        spec.uri = Some("docker://ghost".to_string());
        let src = CliPresetSource::with_runner(spec, FailRunner).unwrap();
        let now = Utc::now();
        let q = LogQuery {
            request_id: None,
            trace_id: None,
            start_ts: now,
            end_ts: now,
            method: "GET".to_string(),
            path: "/x".to_string(),
            status: None,
            max_lines: 200,
            max_bytes: 65_536,
        };
        let out = src.fetch(&q);
        assert_eq!(out.status, LogFetchStatus::SourceError);
        assert!(
            out.warning
                .as_deref()
                .is_some_and(|w| w.contains("退出码 1"))
        );
    }

    /// code None（超时被组杀）→ SourceError（-1），不得静默按空结果当数据处理
    /// （对齐 collect.rs 同语义；修复前 `if let Some(code)` 会跳过错误分支）
    #[test]
    fn timeout_none_exit_is_source_error() {
        struct TimeoutRunner;
        impl CommandRunner for TimeoutRunner {
            fn run(
                &self,
                _argv: &[String],
                _env: &[(String, String)],
                _timeout_ms: u64,
            ) -> std::io::Result<crate::logs::sources::ProcessOutput> {
                Ok(crate::logs::sources::ProcessOutput {
                    stdout: b"partial output while timing out".to_vec(),
                    stderr: Vec::new(),
                    code: None,
                })
            }
        }
        let mut spec = LogSourceSpec::named("cli");
        spec.uri = Some("docker://slow".to_string());
        let src = CliPresetSource::with_runner(spec, TimeoutRunner).unwrap();
        let now = Utc::now();
        let q = LogQuery {
            request_id: None,
            trace_id: None,
            start_ts: now,
            end_ts: now,
            method: "GET".to_string(),
            path: "/x".to_string(),
            status: None,
            max_lines: 200,
            max_bytes: 65_536,
        };
        let out = src.fetch(&q);
        assert_eq!(out.status, LogFetchStatus::SourceError);
        assert!(
            out.warning
                .as_deref()
                .is_some_and(|w| w.contains("退出码 -1"))
        );
    }
}
