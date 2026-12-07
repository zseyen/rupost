//! M0 C0-3/C1-1 日志来源适配器与安全哨兵守护（crate 外黑盒）。
//!
//! 锁定契约：F-20 命名源解析优先级（显式 URI > 用户 logs.toml > 项目
//! rupost.toml 须门控）、明文凭据字段反序列化层拒绝、slack 范围、file://
//! 跨平台路径提取、`LogSource` trait 三态契约（fake 注入实现）。

use chrono::Utc;
use rupost::RupostError;
use rupost::logs::trust::{
    ResolvedSource, file_uri_to_path, resolve_log_source, validate_slack_secs,
};
use rupost::logs::types::{LogQuery, LogSourceSpec};
use std::collections::BTreeMap;

fn sources(entries: &[(&str, &str)]) -> BTreeMap<String, LogSourceSpec> {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), LogSourceSpec::named(*v)))
        .collect()
}

#[test]
fn resolution_priority_frozen() {
    let user = sources(&[("app", "user-app")]);
    let project = sources(&[("proj", "proj-app")]);

    // 显式 URI 直通
    assert!(matches!(
        resolve_log_source("file:///var/x.log", &user, &project, false),
        Ok(ResolvedSource::Uri(_))
    ));
    // 用户配置免门控
    let r = resolve_log_source("app", &user, &project, false).unwrap();
    assert!(matches!(
        r,
        ResolvedSource::Named(_, rupost::logs::trust::SourceOrigin::UserConfig)
    ));
    // 项目配置默认拒绝（development_standards §13 供应链姿态）
    let err = resolve_log_source("proj", &user, &project, false).unwrap_err();
    assert!(matches!(err, RupostError::LogSourceError(_)));
    assert!(err.to_string().contains("--allow-project-log-sources"));
    // 显式放行后登记来源
    let r = resolve_log_source("proj", &user, &project, true).unwrap();
    assert!(matches!(
        r,
        ResolvedSource::Named(_, rupost::logs::trust::SourceOrigin::ProjectConfig)
    ));
}

#[test]
fn slack_out_of_range_is_config_error() {
    assert!(validate_slack_secs(0).is_ok());
    assert!(validate_slack_secs(300).is_ok());
    assert!(matches!(
        validate_slack_secs(301),
        Err(RupostError::LogSourceError(_))
    ));
}

#[test]
fn plaintext_token_field_rejected_at_deserialize() {
    let raw = "[s]\nsource_type = \"http\"\ntoken = \"literal-secret\"\n";
    assert!(
        toml::from_str::<BTreeMap<String, LogSourceSpec>>(raw).is_err(),
        "明文 token 字段必须在反序列化层拒绝"
    );
}

#[test]
fn file_uri_handles_unix_and_windows_drive() {
    assert_eq!(
        file_uri_to_path("file:///var/log/app.log").unwrap(),
        std::path::PathBuf::from("/var/log/app.log")
    );
    assert_eq!(
        file_uri_to_path("file:///C:/log/app.log").unwrap(),
        std::path::PathBuf::from("C:/log/app.log")
    );
    assert!(file_uri_to_path("file://").is_err());
    assert!(file_uri_to_path("file:///").is_err());
    assert!(file_uri_to_path("gopher:///x").is_err());
}

/// `LogSource` trait 面可达且对象安全（C1-2 适配器落地前的 fake 注入基线）
#[test]
fn log_source_trait_contract_with_fake() {
    use rupost::logs::correlate::no_match;
    use rupost::logs::sources::LogSource;
    use rupost::logs::types::{LogFetchResult, LogFetchStatus};

    struct FakeSource;
    impl LogSource for FakeSource {
        fn name(&self) -> &str {
            "fake"
        }
        fn fetch(&self, _q: &LogQuery) -> LogFetchResult {
            no_match("fake", 3)
        }
    }

    let src: Box<dyn LogSource> = Box::new(FakeSource);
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
    assert_eq!(out.status, LogFetchStatus::NoMatch);
    assert_eq!(src.name(), "fake");
}

/// N13（AF-4b）：file 源主路径缺件/不可读 → SourceError（exit 2 面），不是
/// 「未命中」（exit 1）——Agent 必须能区分「路径写错」与「没有事件」；
/// warning 携带路径（写入前另有脱敏链）
#[test]
fn file_source_missing_path_is_source_error() {
    use rupost::logs::sources::{LogSource, file::FileLogSource};
    use rupost::logs::types::LogFetchStatus;

    let mut spec = LogSourceSpec::named("missing");
    spec.source_type = "file".to_string();
    spec.path = Some("/definitely/not/here-af4b.log".to_string());
    let src = FileLogSource::from_spec(spec).unwrap();
    let q = LogQuery {
        request_id: None,
        trace_id: None,
        start_ts: Utc::now() - chrono::Duration::minutes(5),
        end_ts: Utc::now(),
        method: "GET".to_string(),
        path: String::new(),
        status: None,
        max_lines: 200,
        max_bytes: 65_536,
    };
    let out = src.fetch(&q);
    assert_eq!(
        out.status,
        LogFetchStatus::SourceError,
        "缺件必须报来源错误而非未命中（旧实现 read 失败静默 continue → NoMatch）"
    );
    assert!(
        out.warning
            .as_deref()
            .is_some_and(|w| w.contains("here-af4b.log")),
        "错误须指名路径: {:?}",
        out.warning
    );
}
