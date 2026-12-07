pub use crate::assertion::AssertionResult;
use crate::http::Response;
use std::time::Duration;

/// 长连接（SSE/WebSocket）流式事件
#[derive(Debug, Clone)]
pub enum StreamEvent {
    /// SSE 实时数据块
    SseChunk(String),
    /// WebSocket 实时收发帧
    WsFrame {
        /// 是否为发送帧
        is_send: bool,
        /// 帧文本内容
        content: String,
    },
    /// 初始化日志物理路径（用于 TUI 视口滑动窗口 seek 加载）
    InitLogPath(String),
}

/// 单个请求的执行结果
#[derive(Debug, Clone)]
pub struct TestResult {
    /// 请求序号（从 1 开始）
    pub request_number: usize,

    /// 请求名称（来自 @name 或自动生成）
    pub name: Option<String>,

    /// HTTP 方法
    pub method: String,

    /// 请求 URL
    pub url: String,

    /// 响应状态码（如果成功）
    pub status: Option<u16>,

    /// 执行耗时
    pub duration: Duration,

    /// 是否成功
    pub success: bool,

    /// 错误消息（如果失败）
    pub error: Option<String>,

    /// 完整的 HTTP 响应（用于详细输出）
    pub response: Option<Response>,

    /// 是否被跳过
    pub skipped: bool,

    /// 断言结果列表
    pub assertions: Vec<AssertionResult>,

    /// 细粒度网络时序诊断
    pub timing: Option<crate::http::timing::RequestTiming>,

    /// 深度网络诊断报告
    pub diagnose_report: Option<crate::http::DiagnosticsReport>,

    /// 完整的 HTTP 请求快照（用于录制重放）
    pub request: Option<crate::history::RequestSnapshot>,

    /// 非致命告警（如 @capture 失败、未定义变量占位符、畸形 JSON 降级发送）。
    /// 不影响 success 判定，但必须对用户可见，避免静默假通过。
    pub warnings: Vec<String>,

    /// WP-P2a：请求方法行的 1-based 行号（稳定定位 `<path>#L<行号>`；SSE/WS 路径暂缺为 None）
    pub source_line: Option<usize>,

    /// M3：是否为 @teardown 清理请求（快照导出默认排除；报告/终端可区分）
    pub is_teardown: bool,

    /// 插件管线是否以降级形态发送（03-plugin-spi-and-degradation.md §10.5 DegradedPass 判定源；
    /// 快照 outcome 与 --strict-plugins 门禁均由本标记驱动）
    pub degraded: bool,

    /// 外部插件管道总耗时（微秒；时延隔离，绝不混入物理网络 duration/ttfb）
    pub plugin_duration_us: Option<u64>,

    /// M7-A: 单连接时序原始观测区间（区分 None=连接复用/跳过 vs Some(0)=实际耗时 0us）
    pub connect_span: Option<crate::http::timing_connector::ConnectSpan>,

    /// M7-A: 时序采集来源
    pub timing_source: Option<crate::http::timing::TimingSource>,

    /// M7-A: 时序归属精度
    pub timing_attribution: Option<crate::http::timing::TimingAttribution>,

    /// M0-Pre (C1-0a)：请求级 `@sensitive` / `@no-redact` 元数据透传给报告脱敏管道
    pub sensitive_keys: Vec<String>,
    pub no_redact_keys: Vec<String>,
    /// M0 C1-4：日志取证摘要（`--log-source` + 失败条目时由表现层回填；
    /// 已过安全出口管线，随 FailureContext 进 AI 面）
    pub log_excerpt: Option<String>,

    /// M1 C2-3（F-08）：执行阶段标识——seed/main/teardown 三态（JSON 报告恒
    /// 序列化；`is_teardown` 保留为派生缓存向后兼容，`phase != Main` 的条目
    /// 不进契约基线）
    pub phase: ExecutionPhase,
}

/// M1 C2-3（F-08）：执行阶段（Seed Barrier / 主测试 / Finally 清理）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExecutionPhase {
    /// 主测试阶段（缺省——向后兼容：旧快照/报告缺省归主测试）
    #[default]
    Main,
    /// `# @seed` 前置准备阶段（Stage 1 串行屏障）
    Seed,
    /// `# @teardown` 清理阶段（Finally）
    Teardown,
}

impl ExecutionPhase {
    /// 请求元数据 → 执行阶段（SSOT——executor 常规阶段占位与 batch 挂起合成
    /// 共用同一判定，禁两处平写分支）
    pub fn of(metadata: &crate::parser::types::RequestMetadata) -> Self {
        if metadata.seed.is_some() {
            Self::Seed
        } else if metadata.is_teardown {
            Self::Teardown
        } else {
            Self::Main
        }
    }

    /// JSON 报告/快照序列化形态（W23 契约：小写字符串三态）
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Seed => "seed",
            Self::Main => "main",
            Self::Teardown => "teardown",
        }
    }
}

impl TestResult {
    /// N4（AF-3b）：本次请求自身的敏感凭据原值（Authorization/Cookie 等敏感头）。
    /// 服务端回显场景下，报告/终端出口用它按值掩码——这是短 token（躲过全部
    /// 值形态规则）的唯一精确拦截手段；请求头原值在 `request` 快照里，运行期已知。
    /// `@no-redact` 键放行、`@sensitive` 额外纳入（与报告策略派生同源）。
    pub fn own_credential_values(&self) -> Vec<String> {
        let Some(snapshot) = &self.request else {
            return Vec::new();
        };
        // N4 SSOT 委托（2026-12-07 审计 A1）：提取口径单点定义于
        // security::redact::collect_sensitive_header_values，AI/history/TUI
        // 出口复用同一函数，保证与报告面逐字节一致
        crate::security::redact::collect_sensitive_header_values(
            snapshot
                .headers
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_bytes())),
            &self.sensitive_keys,
            &self.no_redact_keys,
        )
    }

    pub fn success(
        request_number: usize,
        name: Option<String>,
        method: String,
        url: String,
        response: Response,
    ) -> Self {
        let status = response.status.code();
        let duration = response.duration;
        let success = response.is_success();

        Self {
            request_number,
            name,
            method,
            url,
            status: Some(status),
            duration,
            success,
            error: None,
            response: Some(response),
            skipped: false,
            assertions: Vec::new(),
            timing: None,
            diagnose_report: None,
            request: None,
            warnings: Vec::new(),
            source_line: None,
            is_teardown: false,
            phase: ExecutionPhase::Main,
            degraded: false,
            plugin_duration_us: None,
            connect_span: None,
            timing_source: None,
            timing_attribution: None,
            sensitive_keys: Vec::new(),
            no_redact_keys: Vec::new(),
            log_excerpt: None,
        }
    }

    pub fn error(
        request_number: usize,
        name: Option<String>,
        method: String,
        url: String,
        error: String,
        duration: Duration,
    ) -> Self {
        Self {
            request_number,
            name,
            method,
            url,
            status: None,
            duration,
            success: false,
            error: Some(error),
            response: None,
            skipped: false,
            assertions: Vec::new(),
            timing: None,
            diagnose_report: None,
            request: None,
            warnings: Vec::new(),
            source_line: None,
            is_teardown: false,
            phase: ExecutionPhase::Main,
            degraded: false,
            plugin_duration_us: None,
            connect_span: None,
            timing_source: None,
            timing_attribution: None,
            sensitive_keys: Vec::new(),
            no_redact_keys: Vec::new(),
            log_excerpt: None,
        }
    }

    pub fn skipped(
        request_number: usize,
        name: Option<String>,
        method: String,
        url: String,
    ) -> Self {
        Self {
            request_number,
            name,
            method,
            url,
            status: None,
            duration: Duration::from_secs(0),
            success: true, // 跳过的测试算作成功
            error: None,
            response: None,
            skipped: true,
            assertions: Vec::new(),
            timing: None,
            diagnose_report: None,
            request: None,
            warnings: Vec::new(),
            source_line: None,
            is_teardown: false,
            phase: ExecutionPhase::Main,
            degraded: false,
            plugin_duration_us: None,
            connect_span: None,
            timing_source: None,
            timing_attribution: None,
            sensitive_keys: Vec::new(),
            no_redact_keys: Vec::new(),
            log_excerpt: None,
        }
    }
}

/// 测试摘要
#[derive(Debug, Clone)]
pub struct TestSummary {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub total_duration: Duration,
    pub total_assertions: usize,
    pub passed_assertions: usize,
    pub failed_assertions: usize,
    /// C2-CS-2：否定断言总数（`not exists` / `!exists` / `not contains` / `!contains`）
    pub negative_assertions: usize,
    /// C2-CS-2：其中因目标路径缺失以空满足（`absent -> pass`）通过的条数
    pub empty_satisfaction_assertions: usize,
}

impl TestSummary {
    pub fn from_results(results: &[TestResult]) -> Self {
        let passed = results.iter().filter(|r| r.success && !r.skipped).count();
        let skipped = results.iter().filter(|r| r.skipped).count();
        let total_duration = results.iter().map(|r| r.duration).sum();

        // 统计断言
        let total_assertions = results.iter().map(|r| r.assertions.len()).sum();
        let passed_assertions = results
            .iter()
            .flat_map(|r| &r.assertions)
            .filter(|a| a.passed)
            .count();
        let failed_assertions = results
            .iter()
            .flat_map(|r| &r.assertions)
            .filter(|a| !a.passed)
            .count();
        let negative_assertions = results
            .iter()
            .flat_map(|r| &r.assertions)
            .filter(|a| a.is_negative())
            .count();
        let empty_satisfaction_assertions = results
            .iter()
            .flat_map(|r| &r.assertions)
            .filter(|a| a.is_absent_satisfied())
            .count();

        Self {
            total: results.len(),
            passed,
            failed: results.len() - passed - skipped,
            skipped,
            total_duration,
            total_assertions,
            passed_assertions,
            failed_assertions,
            negative_assertions,
            empty_satisfaction_assertions,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// N4（AF-3b）决策表：自身凭据值收集——敏感头纳入 / `@no-redact` 放行 /
    /// `@sensitive` 额外纳入 / 普通头与缺快照不产出
    #[test]
    fn test_own_credential_values_decision_table() {
        use crate::history::RequestSnapshot;
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

        fn snapshot_with_headers(pairs: &[(&str, &str)]) -> RequestSnapshot {
            let mut headers = HeaderMap::new();
            for (k, v) in pairs {
                headers.insert(
                    HeaderName::from_lowercase(k.as_bytes()).unwrap(),
                    HeaderValue::from_str(v).unwrap(),
                );
            }
            RequestSnapshot {
                method: "GET".to_string(),
                url: "http://x".to_string(),
                headers,
                body: None,
                timeout: None,
                redacted_var_hints: Vec::new(),
            }
        }

        // 敏感头（Authorization / X-Api-Key）纳入
        let mut r = TestResult::error(
            1,
            None,
            "GET".to_string(),
            "http://x".to_string(),
            "e".to_string(),
            Duration::from_millis(1),
        );
        r.request = Some(snapshot_with_headers(&[
            ("authorization", "Bearer tok-9z8y"),
            ("x-api-key", "short9z"),
            ("accept", "text/plain"),
        ]));
        let vals = r.own_credential_values();
        assert_eq!(vals.len(), 2, "普通头不产出: {vals:?}");
        assert!(vals.contains(&"Bearer tok-9z8y".to_string()));

        // @no-redact 对 Authorization 放行；@sensitive 额外纳入普通头
        r.no_redact_keys = vec!["Authorization".to_string()];
        r.sensitive_keys = vec!["accept".to_string()];
        let vals = r.own_credential_values();
        assert!(!vals.contains(&"Bearer tok-9z8y".to_string()), "放行生效");
        assert!(vals.contains(&"text/plain".to_string()), "@sensitive 纳入");

        // 缺快照 → 空
        r.request = None;
        assert!(r.own_credential_values().is_empty());
    }

    #[test]
    fn test_summary_all_passed() {
        let results = vec![
            TestResult::error(
                1,
                None,
                "GET".to_string(),
                "http://example.com".to_string(),
                "error".to_string(),
                Duration::from_millis(100),
            ),
            TestResult::error(
                2,
                None,
                "POST".to_string(),
                "http://example.com".to_string(),
                "error".to_string(),
                Duration::from_millis(200),
            ),
        ];

        let summary = TestSummary::from_results(&results);
        assert_eq!(summary.total, 2);
        assert_eq!(summary.passed, 0);
        assert_eq!(summary.failed, 2);
        assert_eq!(summary.total_duration, Duration::from_millis(300));
    }

    #[test]
    fn test_summary_counts_negative_and_empty_satisfaction_assertions() {
        let mut r = TestResult::error(
            1,
            None,
            "GET".to_string(),
            "http://example.com".to_string(),
            "none".to_string(),
            Duration::from_millis(10),
        );
        r.success = true;
        r.error = None;
        r.assertions = vec![
            AssertionResult::success("status == 200".into(), "200".into(), "== 200".into()),
            AssertionResult::success(
                "body.a not exists".into(),
                "not found".into(),
                "not exists".into(),
            ),
            AssertionResult::success(
                "body.b !contains \"err\"".into(),
                "not found".into(),
                "!contains \"err\"".into(),
            ),
            AssertionResult::success(
                "body.c !contains \"err\"".into(),
                "\"ok\"".into(),
                "!contains \"err\"".into(),
            ),
            AssertionResult::failure(
                "body.d not exists".into(),
                "\"x\"".into(),
                "not exists".into(),
                "found".into(),
            ),
        ];

        let summary = TestSummary::from_results(&[r]);
        assert_eq!(summary.total_assertions, 5);
        assert_eq!(summary.negative_assertions, 4);
        assert_eq!(summary.empty_satisfaction_assertions, 2);
    }
}
