use crate::Result;
use crate::error::RupostError;
use crate::mock::matcher::MockMatcher;
use std::sync::Arc;

#[allow(async_fn_in_trait)]
pub trait MockServer: Send + Sync {
    async fn start(
        &self,
        port: u16,
        matcher: Arc<dyn MockMatcher>,
        enable_cors: bool,
    ) -> Result<()>;
}

pub struct DummyMockServer;

impl MockServer for DummyMockServer {
    async fn start(
        &self,
        port: u16,
        matcher: Arc<dyn MockMatcher>,
        enable_cors: bool,
    ) -> Result<()> {
        let _ = (port, matcher, enable_cors);
        Ok(())
    }
}

pub mod axum_adapter;
pub use axum_adapter::AxumMockServer;

use crate::history::model::SnapshotEntry;
use crate::mock::MockCompiler;
use crate::mock::matcher::{MockRouteConfig, TrieRouteMatcher};
use crate::mock::variant::{CompareOp, ConditionSource, MockVariant, VariantCondition};
use crate::parser::scanner::DirectoryScanner;
use crate::runner::{DependencyResolver, WorkflowGraph};
use crate::utils::path_guard::is_live_doc;
use colored::Colorize;
use std::collections::HashMap;
use std::fs;

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum MockFileConfig {
    Routes(Vec<MockRouteConfig>),
    Snapshots(Vec<SnapshotEntry>),
}

/// 快照来源变体的响应头收集（回放给被测端的 mock 响应头）。
/// lossy 收集：非 ASCII（含 obs-text）值保真——旧 `to_str()` 过滤静默丢弃，
/// mock 回放的响应头与定义分叉（wedge P0 T2）。
fn snapshot_response_headers(headers: &reqwest::header::HeaderMap) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for (name, val) in headers {
        map.insert(
            name.to_string(),
            String::from_utf8_lossy(val.as_bytes()).into_owned(),
        );
    }
    map
}

/// 解析 mock 配置文件/文档，并启动 Mock 服务器
pub fn build_mock_matcher(file_path: &str) -> Result<(TrieRouteMatcher, usize)> {
    let is_doc = is_live_doc(file_path);

    let file_config = if is_doc {
        let inputs = [file_path.to_string()];
        let scanned_files = DirectoryScanner::scan(&inputs)?;
        let sandbox_roots = DependencyResolver::sandbox_roots_from_inputs(&inputs);
        let files_map = DependencyResolver::resolve_and_parse(&scanned_files, &sandbox_roots)?;

        let parse_pairs: Vec<_> = files_map
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();

        let graph = WorkflowGraph::new(&parse_pairs);
        let execution_order = graph.resolve_execution_order()?;

        let mut all_routes = Vec::new();
        for p in execution_order {
            if let Some(parsed) = files_map.get(&p) {
                let routes = MockCompiler::try_compile(parsed)?;
                all_routes.extend(routes);
            }
        }
        MockFileConfig::Routes(all_routes)
    } else {
        let content = fs::read_to_string(file_path).map_err(RupostError::IoError)?;
        serde_json::from_str(&content).map_err(|e| {
            RupostError::ParseError(format!("Failed to parse JSON configuration: {}", e))
        })?
    };

    let mut matcher = TrieRouteMatcher::new();
    let route_count;

    match file_config {
        MockFileConfig::Routes(routes) => {
            route_count = routes.len();
            for r in routes {
                matcher.add_route(&r.method, &r.path, r.variants);
            }
        }
        MockFileConfig::Snapshots(snapshots) => {
            let mut groups: HashMap<(String, String), Vec<MockVariant>> = HashMap::new();
            for s in snapshots {
                let Some(ref resp) = s.response else {
                    continue;
                };

                let path = MockCompiler::extract_route_path(&s.request.url);
                let method = s.request.method.to_uppercase();

                let condition = if let Ok(parsed) = url::Url::parse(&s.request.url) {
                    let query_pairs: Vec<(String, String)> =
                        parsed.query_pairs().into_owned().collect();
                    if let Some((k, v)) = query_pairs.first() {
                        Some(VariantCondition {
                            source: ConditionSource::Query,
                            key: k.clone(),
                            operator: CompareOp::Equals,
                            expected_value: v.clone(),
                        })
                    } else {
                        None
                    }
                } else {
                    None
                };

                let headers = snapshot_response_headers(&resp.headers);

                let variant = MockVariant {
                    condition,
                    status: resp.status,
                    headers,
                    response_body: resp.body.clone(),
                    delay_ms: 0, // 快照回放路径无延迟配置面（KI-19 仅文档变体）
                };
                groups.entry((method, path)).or_default().push(variant);
            }

            route_count = groups.len();
            for ((method, path), mut variants) in groups {
                variants.sort_by_key(|v| v.condition.is_none()); // 有条件的在前，兜底的在后
                matcher.add_route(&method, &path, variants);
            }
        }
    }

    Ok((matcher, route_count))
}

/// 解析 mock 配置文件/文档，并启动 Mock 服务器（CLI 路径：阻塞式、固定端口）
pub async fn run_server_from_file(file_path: &str, port: u16, enable_cors: bool) -> Result<()> {
    println!(
        "{} Loading configuration from: {}",
        "[*]".bold().blue(),
        file_path.cyan()
    );

    let (matcher, route_count) = build_mock_matcher(file_path)?;
    println!(
        "{} Mock engine initialized with {} routes.",
        "[✓]".bold().green(),
        route_count
    );
    println!(
        "{} Mock server starting on: {}",
        "[*]".bold().blue(),
        format!("http://localhost:{}", port).bold().green()
    );

    let server = AxumMockServer;
    server.start(port, Arc::new(matcher), enable_cors).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 非 ASCII 响应头进快照变体（wedge P0 T2）：mock 回放头与定义一致
    #[test]
    fn test_snapshot_response_headers_preserves_non_ascii() {
        let mut headers = reqwest::header::HeaderMap::new();
        headers.insert(
            "x-note",
            reqwest::header::HeaderValue::from_bytes("中文备注".as_bytes()).unwrap(),
        );
        let out = snapshot_response_headers(&headers);
        assert_eq!(out.get("x-note").map(String::as_str), Some("中文备注"));
    }

    #[tokio::test]
    async fn test_run_server_invalid_file() {
        let res = run_server_from_file("nonexistent_file.json", 9999, true).await;
        assert!(res.is_err());
        match res.unwrap_err() {
            RupostError::IoError(_) => {}
            other => panic!("Expected IoError, got: {:?}", other),
        }
    }
}
