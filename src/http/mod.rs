pub mod client;
pub mod diagnose;
mod diagnose_render;
pub mod headers;
pub mod llm_adapter;
pub mod mock;
pub mod request;
pub mod request_builder;
pub mod response;
pub mod stream;
pub mod timing;
pub mod timing_connector;
pub mod types;

// Re-export commonly used types for convenient access
pub use client::Client;
pub use client::DEFAULT_MAX_RESPONSE_BODY_BYTES;
pub(crate) use client::{read_body_capped, resolve_max_response_body_bytes};
pub use diagnose::{
    CertInfo, DiagnosticsReport, diagnose_url, diagnose_url_lenient, print_diagnose_report,
    validate_ssl_cert_file_env, validate_ssl_cert_file_path,
};
pub use headers::{collect_header_values, extract_header_joined};
pub use llm_adapter::{LlmProvider, LlmStreamAdapter};
pub use mock::MockLlmServer;
pub use request::Request;
pub use request_builder::{to_request, try_from_parsed_with_warnings};
pub use response::Response;
pub use stream::{SseEvent, SseParser};
pub use timing::{
    DiagnosticsProber, NetworkLatency, RequestTiming, TimingAttribution, TimingSource,
};
pub use timing_connector::{ConnectSpan, TimingConnectorLayer, TimingDnsResolver};
pub use types::{Method, Status, Url};
pub mod url;
pub use url::resolve_final_url;

use crate::Result;

/// 执行网络诊断命令的机制层函数
pub async fn run_diagnose(url: &str, report: &str) -> Result<()> {
    // 配置期早失败：若环境变量 SSL_CERT_FILE 非法，统一返回 InvalidConfig（exit 2）
    validate_ssl_cert_file_env()?;
    match report.to_ascii_lowercase().as_str() {
        "terminal" | "json" => {}
        other => {
            return Err(crate::RupostError::ParseError(format!(
                "无效的 --report '{other}'（合法取值: terminal|json）"
            )));
        }
    }
    let report_data = diagnose_url(url)
        .await
        .map_err(crate::RupostError::NetworkError)?;
    if report.eq_ignore_ascii_case("json") {
        println!("{}", serde_json::to_string_pretty(&report_data)?);
    } else {
        print_diagnose_report(&report_data);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_run_diagnose_invalid_url_returns_err() {
        let res = run_diagnose("not a valid url ://", "terminal").await;
        assert!(res.is_err(), "无效 URL 应返回 Err 而非退出进程");
    }
}
