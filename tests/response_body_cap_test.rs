//! N6（外部走查 2026-12-07 回流）：响应体内存上限——此前 `response.text().await`
//! 无上限整读（64MB 响应峰值 RSS 134–153MB）。
//! 用户裁决（2026-12-07）：默认上限 **1MiB**（可经 rupost.toml
//! `[http] max_response_body_bytes` 调整）；超限行为 = **截断 + 显式警告**
//! （读满后继续读到 EOF 边读边丢弃，连接正常收尾），请求本身不因此失败——
//! 状态码断言照常求值，body 引用面以警告显式暴露（禁止静默截断）。

mod common;

use rupost::runner::{TestSuiteOptions, run_test_suite};
use tempfile::TempDir;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn oversized_body_is_capped_with_warning_and_status_assertion_unaffected() {
    let server = MockServer::start().await;
    // 2MB 体：远超默认 1MiB 上限
    let big = "x".repeat(2 * 1024 * 1024);
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string(big))
        .mount(&server)
        .await;

    let dir = TempDir::new().unwrap();
    let file = dir.path().join("big.http");
    std::fs::write(
        &file,
        format!("###\n# @assert status == 200\nGET {}/big\n", server.uri()),
    )
    .unwrap();

    let options = TestSuiteOptions {
        paths: vec![file.to_string_lossy().to_string()],
        report: "terminal".to_string(),
        no_cookies: true,
        ..TestSuiteOptions::default()
    };
    let outcome = run_test_suite(options).await.unwrap();
    let result = &outcome.batch_results[0].1[0];
    assert!(
        result.success,
        "截断+警告语义：状态码断言不受截断影响，请求不因此失败"
    );
    assert!(
        result
            .warnings
            .iter()
            .any(|w| w.contains("response body truncated")),
        "超限必须有显式警告（禁止静默截断）: {:?}",
        result.warnings
    );
}

/// 边界对照：恰好等于上限的体不算截断（无警告）——防 off-by-one 假守护。
#[tokio::test]
async fn body_exactly_at_cap_is_not_truncated() {
    let server = MockServer::start().await;
    let exact = "y".repeat(1024 * 1024); // == 默认上限 1MiB
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string(exact))
        .mount(&server)
        .await;

    let dir = TempDir::new().unwrap();
    let file = dir.path().join("exact.http");
    std::fs::write(&file, format!("###\nGET {}/exact\n", server.uri())).unwrap();

    let options = TestSuiteOptions {
        paths: vec![file.to_string_lossy().to_string()],
        report: "terminal".to_string(),
        no_cookies: true,
        ..TestSuiteOptions::default()
    };
    let outcome = run_test_suite(options).await.unwrap();
    let result = &outcome.batch_results[0].1[0];
    assert!(
        !result
            .warnings
            .iter()
            .any(|w| w.contains("response body truncated")),
        "恰好等于上限不得误报截断: {:?}",
        result.warnings
    );
}
