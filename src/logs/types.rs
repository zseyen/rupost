//! M0 C1-1（[02-architecture-and-tech-choices.md §2.2](file:///Users/zsyzzx/project/rust/rupost/doc/plans/2026-12-03-lifecycle-repro-logs-preflight/02-architecture-and-tech-choices.md)
//! 接口冻结 v1.0）：日志取证核心类型。
//!
//! 冻结纪律：字段只增不改名；[`LogQuery`] **禁止**派生 `since_secs` 存储
//! （F-12——由 cmd/http 适配器在执行时刻按 `now - start_ts + 余量` 动态
//! 计算，避免「配置时间」与「执行时间」漂移成两个口径）。

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// 无精确关联 ID 时 TimeWindowPath 两侧松弛秒数缺省（02-architecture-and-tech-choices.md §2.4 Q14 冻结）
pub const DEFAULT_TIME_WINDOW_SLACK_SECS: u32 = 2;
/// slack 合法范围上限（越界配置期 exit 2；0 表示不加松弛）
pub const MAX_TIME_WINDOW_SLACK_SECS: u32 = 300;
/// 单次批量运行默认最多对前 N 个失败条目触发远程日志抓取（02-architecture-and-tech-choices.md §2.4 全局抓取预算）
pub const DEFAULT_MAX_LOG_FETCHES: usize = 5;
/// 抓取事件默认行数上限（防畸形大段文本）
pub const DEFAULT_MAX_LINES: usize = 200;
/// 抓取事件默认字节数上限（64 KiB）
pub const DEFAULT_MAX_BYTES: usize = 65_536;

/// 日志查询请求（冻结接口）。
///
/// `method`/`path`/`status` 供 TimeWindowPath 过滤与查询模板占位符使用；
/// `path` 仅 URL path，**严禁携带 query 参数**（防凭据泄入日志查询命令）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    pub start_ts: DateTime<Utc>,
    pub end_ts: DateTime<Utc>,
    pub method: String,
    /// 仅 URL path，严禁包含 query 参数（防凭据泄露到日志查询命令）
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    #[serde(default = "default_max_lines")]
    pub max_lines: usize,
    #[serde(default = "default_max_bytes")]
    pub max_bytes: usize,
}

fn default_max_lines() -> usize {
    DEFAULT_MAX_LINES
}

fn default_max_bytes() -> usize {
    DEFAULT_MAX_BYTES
}

/// 抓取三态（冻结接口）：命中 / 未命中 / 来源错误（错误详情走 `warning`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogFetchStatus {
    Matched,
    NoMatch,
    SourceError,
}

/// 命中模式（冻结接口）：级 1 精确关联 ID → 级 2 时间窗 + 路径 → 兜底尾部窗口
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogMatchMode {
    ExactCorrelationId,
    TimeWindowPath,
    RawWindow,
}

/// 单条日志事件（已按多行归组；`text` 含原始换行）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEvent {
    /// 识别并剥离前缀后的时间戳（CRI / Docker `--timestamps` 等；无则 None）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<DateTime<Utc>>,
    pub text: String,
}

/// 抓取结果（冻结接口）：三态 + 命中模式 + 脱敏后事件 + 体量与混杂提示
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogFetchResult {
    pub source_name: String,
    pub status: LogFetchStatus,
    /// 仅 status == Matched 时为 Some(...)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_mode: Option<LogMatchMode>,
    pub events: Vec<LogEvent>,
    pub truncated: bool,
    pub elapsed_ms: u64,
    /// F-28：并行模式下命中窗内并发请求数（附混杂提示的依据）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concurrent_requests_in_window: Option<usize>,
    /// 来源错误详情 / 降级说明（不携带凭据——写入前经脱敏链）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
    /// 04（AF-4a）：预算截断丢弃的事件中含错误标记的条数（证据灭失提示面；
    /// additive 字段——旧消费方按未知键忽略即可）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped_error_events: Option<usize>,
}

/// `dropped_error_events` 口径的单一权威定义：0 折叠为 None
/// （None = 无丢弃信息；Some(n) = 丢弃 n 条，n ≥ 1）。全部 `LogFetchResult`
/// 构造点统一经此折叠，禁止平写 `Some(x).filter(...)`（2026-12-06 review P3-2）
pub fn dropped_error_count(n: usize) -> Option<usize> {
    (n > 0).then_some(n)
}

/// 命名日志源配置（`rupost.toml` / `~/.rupost/logs.toml` 的
/// `[logs.sources.<name>]` 段，冻结字段面）。
///
/// 凭据纪律：**只有 `token_env`**（环境变量名）——`deny_unknown_fields` 使
/// `token = "明文"` 等凭据字面量键在反序列化层即被拒（02-architecture-and-tech-choices.md §2.3「出现明文
/// token 字段即配置报错」的机制化），同时锁死字段拼写笔误静默丢配置。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LogSourceSpec {
    /// 段名（`logs.sources.<name>` 的 `<name>`；序列化时保留以便报告引用）
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// 源类型：`file` | `http` | `docker` | `compose` | `k8s` | `cmd` | `plugin`
    /// （`https` 归并 `http`；显式 URI 形态时由 scheme 推导，可缺省）
    /// serde 规范名 `type`（02-architecture-and-tech-choices.md §2.3 冻结拼写）；`source_type` 为兼容别名
    #[serde(
        rename = "type",
        alias = "source_type",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub source_type: String,
    /// 显式 URI 形态（Tier2/3 预设：`docker://<container>` / `k8s://<ns>/<sel>` 等）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    // ---- Tier 1 · file ----
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// `local` | `utc`（默认 local）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate_fallback: Option<bool>,
    // ---- Tier 1 · http(s) ----
    /// `loki` | `es` | `custom`（缺省按 URL 特征推断）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_template: Option<String>,
    /// 环境变量名清单（headers 取自 env，不落明文）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers_env: Option<Vec<String>>,
    /// 点路径提取（如 `hits.hits[*]._source.message`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extract_path: Option<String>,
    /// 凭据环境变量名（仅允许 env 名；明文 token 字段被 serde 未知字段拒绝）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_env: Option<String>,
    /// 首查 0 命中时的退避等待（对抗异步索引延迟）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
    // ---- Tier 2 · docker/compose/k8s/cmd ----
    /// `cmd://` 纯 argv 数组（跨平台无 shell；支持 `{request_id}` 占位符）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argv: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<String>,
    // ---- Tier 3 · plugin ----
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
}

impl LogSourceSpec {
    /// 命名构造（段名回填；toml map 反序列化后逐项调用）
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 冻结契约（02-architecture-and-tech-choices.md §2.2）：serde 字段名与 snake_case 三态/模式拼写锁定——
    /// 下游（incident bundle / 插件 IPC / replay）按此消费，改名即断链。
    #[test]
    fn test_frozen_serde_contract() {
        let q = LogQuery {
            request_id: Some("rid-1".to_string()),
            trace_id: None,
            start_ts: DateTime::parse_from_rfc3339("2026-12-03T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            end_ts: DateTime::parse_from_rfc3339("2026-12-03T00:00:01Z")
                .unwrap()
                .with_timezone(&Utc),
            method: "GET".to_string(),
            path: "/api/users/7".to_string(),
            status: Some(500),
            max_lines: DEFAULT_MAX_LINES,
            max_bytes: DEFAULT_MAX_BYTES,
        };
        let json = serde_json::to_value(&q).unwrap();
        for key in [
            "request_id",
            "start_ts",
            "end_ts",
            "method",
            "path",
            "status",
            "max_lines",
            "max_bytes",
        ] {
            assert!(json.get(key).is_some(), "冻结字段缺失: {key}");
        }
        // trace_id=None 跳过序列化（冻结的 skip 形态）
        assert!(json.get("trace_id").is_none());
        // 缺省 max_lines/max_bytes 回填默认值
        let back: LogQuery = serde_json::from_str(
            r#"{"start_ts":"2026-12-03T00:00:00Z","end_ts":"2026-12-03T00:00:01Z","method":"GET","path":"/x"}"#,
        )
        .unwrap();
        assert_eq!(back.max_lines, 200);
        assert_eq!(back.max_bytes, 65_536);

        // 三态 / 模式拼写
        assert_eq!(
            serde_json::to_string(&LogFetchStatus::NoMatch).unwrap(),
            "\"no_match\""
        );
        assert_eq!(
            serde_json::to_string(&LogMatchMode::ExactCorrelationId).unwrap(),
            "\"exact_correlation_id\""
        );
        assert_eq!(
            serde_json::to_string(&LogMatchMode::TimeWindowPath).unwrap(),
            "\"time_window_path\""
        );
        assert_eq!(
            serde_json::to_string(&LogMatchMode::RawWindow).unwrap(),
            "\"raw_window\""
        );
    }

    /// 冻结契约：`LogSourceSpec` 不存在 `token` 字面量字段——含明文凭据键的
    /// 配置在反序列化层即被拒（trust 层补 `token` 值形态的纵深）。
    #[test]
    fn test_source_spec_rejects_plaintext_token_field() {
        let raw = r#"
            [prod]
            source_type = "http"
            url = "http://127.0.0.1:3100"
            token = "glc-secret-literal"
        "#;
        let parsed = toml::from_str::<std::collections::BTreeMap<String, LogSourceSpec>>(raw);
        assert!(parsed.is_err(), "明文 token 字段必须被拒绝");
    }

    /// 冻结契约：合法命名源 round-trip；`token_env` 仅 env 名
    #[test]
    fn test_source_spec_roundtrip() {
        let raw = r#"
            [prod_loki]
            source_type = "http"
            preset = "loki"
            url = "http://127.0.0.1:3100"
            query = '{app="order-svc"}'
            token_env = "LOKI_TOKEN"
            wait_ms = 1500

            [app_file]
            source_type = "file"
            path = "./logs/app.log"
            timezone = "local"
            rotate_fallback = true

            [legacy_cmd]
            source_type = "cmd"
            argv = ["journalctl", "-u", "app", "{request_id}"]
        "#;
        let parsed: std::collections::BTreeMap<String, LogSourceSpec> =
            toml::from_str(raw).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed["prod_loki"].token_env.as_deref(), Some("LOKI_TOKEN"));
        assert_eq!(parsed["app_file"].rotate_fallback, Some(true));
        assert_eq!(
            parsed["legacy_cmd"].argv.as_deref().map(<[String]>::len),
            Some(4)
        );
    }
}
