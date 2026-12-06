#![allow(
    clippy::collapsible_if,
    clippy::needless_borrow,
    clippy::too_many_arguments
)]
use reqwest::header::HeaderMap;
use std::time::{Duration, Instant};
use tracing::{error, info, warn};

use crate::assertion::evaluate_assertions;
use crate::history::model::RequestSnapshot;
use crate::http::{Request, Response};
use crate::middleware::MiddlewarePipeline;
use crate::parser::types::ParsedRequest;
use crate::runner::types::TestResult;
use crate::runner::utils::file_sync::write_log_with_limit;
use crate::variable::capture::VariableCapture;
use crate::variable::{VariableContext, VariableResolver};
use crate::ws::{
    FrameDirection, MsgPackDecoder, WsAction, WsActionParser, WsClientConfig, WsFrame, WsFrameType,
    WsSession,
};

pub struct WsRunner;

impl WsRunner {
    /// 执行 WebSocket 流式剧本用例
    pub async fn execute(
        parsed: ParsedRequest,
        request_number: usize,
        context: &mut VariableContext,
        middlewares: MiddlewarePipeline,
        observer: std::sync::Arc<dyn crate::runner::observer::ExecutionObserver>,
        stream_sender: Option<
            tokio::sync::mpsc::UnboundedSender<crate::runner::types::StreamEvent>,
        >,
    ) -> TestResult {
        let start_time = Instant::now();
        let name = parsed.name().map(|s| s.to_string());
        let source_line = parsed.metadata.source_line;
        let initial_url = parsed.url.clone();

        let request_snapshot = RequestSnapshot::from_parsed(&parsed);

        // 默认自动创建物理日志落盘文件，使用 request_number 或者是根据系统 UUID/时间戳命名
        let timestamp = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
        let default_log_name = format!("ws_{}_{}.log", timestamp, request_number);
        let log_path_str = parsed.metadata.stream_to.clone().unwrap_or_else(|| {
            crate::platform::history_logs_dir()
                .join(&default_log_name)
                .to_string_lossy()
                .into_owned()
        });
        let log_path = std::path::PathBuf::from(&log_path_str);

        // 如果在 TUI 下，把物理路径通知给前台
        if let Some(ref sender) = stream_sender {
            let _ = sender.send(crate::runner::types::StreamEvent::InitLogPath(
                log_path_str.clone(),
            ));
        }

        let mut accumulated_log: Vec<String> = Vec::new();
        let max_bytes = 5 * 1024 * 1024; // 5MB limit

        // 保存断言、捕获列表与超时/Body信息
        let assertions_to_eval = parsed.metadata.assertions.clone();
        let captures_to_eval: Vec<VariableCapture> = parsed
            .metadata
            .captures
            .iter()
            .map(VariableCapture::from)
            .collect();
        let decoder_name = parsed.metadata.decoder.clone();
        let handshake_timeout = parsed.metadata.timeout.unwrap_or(Duration::from_secs(5));
        let body_content = parsed.body.clone().unwrap_or_default();

        // 1. 构建临时的 HTTP Request 升级握手，用于流经中间件管道（注入 Cookie 与安全头）
        let mut temp_req = match Request::try_from(parsed) {
            Ok(req) => req,
            Err(e) => {
                return TestResult::error(
                    request_number,
                    name,
                    "GET".to_string(),
                    initial_url,
                    format!("Request build failed for middleware pipeline: {}", e),
                    start_time.elapsed(),
                );
            }
        };

        // 2. 调用所有中间件的 before_request 拦截与追加逻辑
        if let Err(e) = middlewares.run_before_request(&mut temp_req).await {
            return TestResult::error(
                request_number,
                name,
                "GET".to_string(),
                temp_req.url.to_string(),
                format!("Middleware before_request error: {}", e),
                start_time.elapsed(),
            );
        }

        // 3. 提取修改后的 URL，自适应协议转写为 ws:// 或 wss://
        let resolved_url = Self::resolve_ws_url(&temp_req.url.to_string());

        // 提取修改后的 Headers
        let resolved_headers = collect_ws_handshake_headers(&temp_req.headers);

        info!("Starting WebSocket session to {}", resolved_url);

        // 4. 建立 WebSocket 连接
        let config = WsClientConfig {
            url: resolved_url.clone(),
            headers: resolved_headers,
            ping_interval: Duration::from_secs(10), // 默认 10 秒自动心跳保活
            handshake_timeout,
        };

        let client = match WsSession::connect(config).await {
            Ok(c) => {
                if let Some(parent) = log_path.parent() {
                    crate::history::gc::LogGc::try_trigger_lazy_gc(parent);
                }
                c
            }
            Err(e) => {
                error!("WebSocket connection failed: {}", e);
                return TestResult::error(
                    request_number,
                    name,
                    "GET".to_string(), // WS 通常以 GET 握手启动
                    resolved_url,
                    format!("Connection failed: {}", e),
                    start_time.elapsed(),
                );
            }
        };

        // 5. 解析 Body 文本为 WsAction 流
        let actions = match WsActionParser::parse_body(&body_content) {
            Ok(act) => act,
            Err(e) => {
                error!("Failed to parse WsActions from body: {}", e);
                return TestResult::error(
                    request_number,
                    name,
                    "GET".to_string(),
                    resolved_url,
                    format!("Parser error in body: {}", e),
                    start_time.elapsed(),
                );
            }
        };

        let mut rx = client.subscribe();
        let mut assertion_results = Vec::new();
        let mut capture_warnings: Vec<String> = Vec::new();
        // 走查缺口 #6d 同款（审查补漏）：WS 帧日志写入失败不得静默——
        // once 闸门首个失败告警，后续事件不再重复
        let mut ws_log_write_failed = false;
        let mut final_error = None;

        // 获取解码器适配器
        let decoder: Option<MsgPackDecoder> = match decoder_name.as_deref() {
            Some("messagepack") => Some(MsgPackDecoder),
            Some(other) => {
                warn!("Unsupported decoder: {}, falling back to None", other);
                None
            }
            None => None,
        };

        if actions.is_empty() {
            // CLI 直接测试模式：如果有 body 则发包，然后持续打印 5 秒的入站流
            if !body_content.trim().is_empty() {
                let resolved_payload = VariableResolver::resolve(&body_content, context);
                info!("WS [SEND] Payload: {}", resolved_payload);
                let outbound_frame = WsFrame::new(
                    FrameDirection::Outbound,
                    WsFrameType::Text,
                    resolved_payload.clone().into_bytes(),
                    0,
                );
                // 审查 P1：发送失败不得静默（此前静默且日志已记 [→] SEND，
                // 日志与事实不符）——告警一次并跳过日志/事件
                match client.send_frame(outbound_frame).await {
                    Ok(()) => {
                        let ts = chrono::Local::now().format("%H:%M:%S").to_string();
                        let log_line = format!("[→] {} | {}\n", ts, resolved_payload);
                        accumulated_log.push(log_line.trim_end().to_string());
                        if let Err(e) = write_log_with_limit(&log_path, &log_line, max_bytes).await
                        {
                            if !ws_log_write_failed {
                                ws_log_write_failed = true;
                                capture_warnings.push(format!(
                                    "WS 流式日志 '{}' 写入失败，数据未落盘: {e}",
                                    log_path.display()
                                ));
                            }
                        }

                        if let Some(ref sender) = stream_sender {
                            let _ = sender.send(crate::runner::types::StreamEvent::WsFrame {
                                is_send: true,
                                content: resolved_payload,
                            });
                        }
                    }
                    Err(e) => {
                        // live 模式仅此一次发包，无需 once 闸门
                        capture_warnings.push(format!("WS 发送失败，帧未发出: {e}"));
                    }
                }
            }

            use colored::Colorize;
            info!(
                "WS Entering live monitoring mode for 5 seconds. Listening for incoming frames..."
            );
            let monitor_timer = tokio::time::sleep(Duration::from_secs(5));
            tokio::pin!(monitor_timer);

            loop {
                tokio::select! {
                    _ = &mut monitor_timer => {
                        info!("WS 5 seconds monitoring finished.");
                        break;
                    }
                    maybe_frame = rx.recv() => {
                        match maybe_frame {
                            Ok(frame) => {
                                if frame.direction == FrameDirection::Inbound {
                                    let payload_str = if frame.frame_type == WsFrameType::Binary {
                                        if let Some(ref dec) = decoder {
                                            dec.decode(&frame.payload).map(|v| v.to_string()).unwrap_or_else(|_| format!("0x{}", hex::encode(&frame.payload)))
                                        } else {
                                            format!("0x{}", hex::encode(&frame.payload))
                                        }
                                    } else {
                                        frame.payload_as_string()
                                    };
                                    println!("{} [INBOUND] [Type: {:?}] {}", "[WS]".green().bold(), frame.frame_type, payload_str);
                                    let ts = chrono::Local::now().format("%H:%M:%S").to_string();
                                    let log_line = format!("[←] {} | {}\n", ts, payload_str);
                                    accumulated_log.push(log_line.trim_end().to_string());
                                    if let Err(e) =
                                        write_log_with_limit(&log_path, &log_line, max_bytes).await
                                    {
                                        if !ws_log_write_failed {
                                            ws_log_write_failed = true;
                                            capture_warnings.push(format!(
                                                "WS 流式日志 '{}' 写入失败，数据未落盘: {e}",
                                                log_path.display()
                                            ));
                                        }
                                    }

                                    if let Some(ref sender) = stream_sender {
                                        let _ = sender.send(crate::runner::types::StreamEvent::WsFrame {
                                            is_send: false,
                                            content: payload_str.clone(),
                                        });
                                    }

                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(missed)) => {
                                warn!("WS monitor lagged by {} frames, skipping lagged packets.", missed);
                                continue;
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                break;
                            }
                        }
                    }
                }
            }

            // 优雅关闭
            let close_frame =
                WsFrame::new(FrameDirection::Outbound, WsFrameType::Close, Vec::new(), 0);
            let _ = client.send_frame(close_frame).await;
        } else {
            // 6. 驱动 WsAction 执行流
            for (action_idx, action) in actions.into_iter().enumerate() {
                match Self::execute_action(
                    action,
                    action_idx,
                    &client,
                    &mut rx,
                    context,
                    decoder.as_ref(),
                    &assertions_to_eval,
                    &captures_to_eval,
                    &mut assertion_results,
                    &mut capture_warnings,
                    stream_sender.as_ref(),
                    Some(&log_path),
                    &mut accumulated_log,
                    &mut ws_log_write_failed,
                )
                .await
                {
                    Ok(should_continue) => {
                        if !should_continue {
                            break;
                        }
                    }
                    Err(e) => {
                        final_error = Some(e);
                        break;
                    }
                }
            }
        }

        // 6. 构造执行报告 TestResult
        let duration = start_time.elapsed();
        let success = final_error.is_none() && assertion_results.iter().all(|a| a.passed);

        let final_body = accumulated_log.join("\n");
        let summary_response = Response::new(
            if success { 200 } else { 500 },
            HeaderMap::new(),
            final_body,
            duration,
            Duration::from_millis(0),
            Duration::from_millis(0),
        )
        .unwrap();

        let test_result = TestResult {
            request_number,
            name,
            method: "GET".to_string(),
            url: resolved_url,
            status: Some(summary_response.status.code()),
            duration,
            success,
            error: final_error.clone(),
            response: Some(summary_response.clone()),
            skipped: false,
            assertions: assertion_results,
            timing: None,
            diagnose_report: None,
            request: Some(request_snapshot.clone()),
            source_line, // WP-P2a 补全：与 HTTP/SSE 同源
            warnings: {
                capture_warnings.sort();
                capture_warnings.dedup();
                capture_warnings
            },
            is_teardown: false,
            phase: crate::runner::types::ExecutionPhase::Main,
            degraded: false,
            plugin_duration_us: None,
            connect_span: None,
            timing_source: None,
            timing_attribution: None,
            sensitive_keys: Vec::new(),
            no_redact_keys: Vec::new(),
            log_excerpt: None,
        };

        // 保存历史记录 (WebSocket 专用)
        observer.on_record_history(request_snapshot, &summary_response, None);

        test_result
    }
}

mod hex {
    pub fn encode(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }
}

impl WsRunner {
    /// 执行单个 WsAction 动作
    #[allow(clippy::too_many_arguments)]
    async fn execute_action(
        action: WsAction,
        action_idx: usize,
        client: &WsSession,
        rx: &mut tokio::sync::broadcast::Receiver<WsFrame>,
        context: &mut VariableContext,
        decoder: Option<&MsgPackDecoder>,
        assertions_to_eval: &[String],
        captures_to_eval: &[VariableCapture],
        assertion_results: &mut Vec<crate::assertion::AssertionResult>,
        warnings: &mut Vec<String>,
        stream_sender: Option<
            &tokio::sync::mpsc::UnboundedSender<crate::runner::types::StreamEvent>,
        >,
        log_path: Option<&std::path::Path>,
        accumulated_log: &mut Vec<String>,
        log_write_failed: &mut bool,
    ) -> Result<bool, String> {
        match action {
            WsAction::Connect { .. } => Ok(true),
            WsAction::Send(frame) => {
                let payload_str = frame.payload_as_string();
                let resolved_payload = VariableResolver::resolve(&payload_str, context);

                info!("WS [SEND #{}] Payload: {}", action_idx, resolved_payload);
                let outbound_frame = WsFrame::new(
                    FrameDirection::Outbound,
                    frame.frame_type,
                    resolved_payload.clone().into_bytes(),
                    0,
                );

                if let Err(e) = client.send_frame(outbound_frame).await {
                    Err(format!("Send failed: {}", e))
                } else {
                    let ts = chrono::Local::now().format("%H:%M:%S").to_string();
                    let log_line = format!("[→] {} | {}\n", ts, resolved_payload);
                    accumulated_log.push(log_line.trim_end().to_string());
                    if let Some(path) = log_path
                        && let Err(e) = write_log_with_limit(path, &log_line, 5 * 1024 * 1024).await
                        && !*log_write_failed
                    {
                        *log_write_failed = true;
                        warnings.push(format!(
                            "WS 流式日志 '{}' 写入失败，数据未落盘: {e}",
                            path.display()
                        ));
                    }

                    if let Some(sender) = stream_sender {
                        let _ = sender.send(crate::runner::types::StreamEvent::WsFrame {
                            is_send: true,
                            content: resolved_payload.clone(),
                        });
                    }
                    Ok(true)
                }
            }
            WsAction::Wait(duration) => {
                info!("WS [WAIT #{}] sleeping for {:?}", action_idx, duration);
                tokio::time::sleep(duration).await;
                Ok(true)
            }
            WsAction::Expect {
                condition,
                segments,
                expected_value,
                operator,
                timeout,
                assertions,
                captures,
            } => {
                let resolved_condition = VariableResolver::resolve(&condition, context);
                info!(
                    "WS [EXPECT #{}] Waiting up to {:?} for condition: {}",
                    action_idx, timeout, resolved_condition
                );

                let resolved_expected_value = expected_value
                    .as_ref()
                    .map(|ev| VariableResolver::resolve(ev, context));

                // 使用复用的领域层组件 WsConditionMatcher
                use crate::ws::FrameMatcher;
                let matcher = crate::ws::WsConditionMatcher::compile(
                    &resolved_condition,
                    &segments,
                    &resolved_expected_value,
                    &operator,
                );

                let expect_timer = tokio::time::sleep(timeout);
                tokio::pin!(expect_timer);

                let mut matched = false;
                let mut last_matching_payload = None;

                loop {
                    tokio::select! {
                        _ = &mut expect_timer => {
                            break;
                        }
                        maybe_frame = rx.recv() => {
                            match maybe_frame {
                                Ok(frame) => {
                                    if frame.direction == FrameDirection::Inbound {
                                        let payload_str = if frame.frame_type == WsFrameType::Binary {
                                            if let Some(dec) = decoder {
                                                dec.decode(&frame.payload).map(|v| v.to_string()).unwrap_or_else(|_| format!("0x{}", hex::encode(&frame.payload)))
                                            } else {
                                                format!("0x{}", hex::encode(&frame.payload))
                                            }
                                        } else {
                                            frame.payload_as_string()
                                        };
                                        let ts = chrono::Local::now().format("%H:%M:%S").to_string();
                                        let log_line = format!("[←] {} | {}\n", ts, payload_str);
                                        accumulated_log.push(log_line.trim_end().to_string());
                                        if let Some(path) = log_path
                                            && let Err(e) = write_log_with_limit(path, &log_line, 5 * 1024 * 1024).await
                                            && !*log_write_failed
                                        {
                                            *log_write_failed = true;
                                            warnings.push(format!(
                                                "WS 流式日志 '{}' 写入失败，数据未落盘: {e}",
                                                path.display()
                                            ));
                                        }

                                        if let Some(sender) = stream_sender {
                                            let _ = sender.send(crate::runner::types::StreamEvent::WsFrame {
                                                is_send: false,
                                                content: payload_str,
                                            });
                                        }
                                    }
                                    if frame.direction == FrameDirection::Inbound
                                        && matcher.matches(&frame, decoder)
                                    {
                                        let payload_str = if frame.frame_type == WsFrameType::Binary {
                                            if let Some(dec) = decoder {
                                                match dec.decode(&frame.payload) {
                                                    Ok(val) => val.to_string(),
                                                    Err(e) => {
                                                        warn!("Decoder failed during matching: {}. Falling back to hex.", e);
                                                        format!("0x{}", hex::encode(&frame.payload))
                                                    }
                                                }
                                            } else {
                                                format!("0x{}", hex::encode(&frame.payload))
                                            }
                                        } else {
                                            frame.payload_as_string()
                                        };

                                        last_matching_payload = Some(payload_str);
                                        matched = true;
                                        break;
                                    }
                                }
                                Err(tokio::sync::broadcast::error::RecvError::Lagged(missed)) => {
                                    warn!("WS expect channel lagged by {} frames, skipping lagged packets.", missed);
                                    continue;
                                }
                                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                    break;
                                }
                            }
                        }
                    }
                }

                if !matched {
                    return Err(format!(
                        "Expect match timed out or failed. Condition: {}",
                        resolved_condition
                    ));
                }

                if let Some(payload_str) = last_matching_payload {
                    let virtual_response = Response::new(
                        200,
                        HeaderMap::new(),
                        payload_str,
                        Duration::from_millis(0),
                        Duration::from_millis(0),
                        Duration::from_millis(0),
                    )
                    .unwrap();

                    if !captures.is_empty() {
                        warnings.extend(VariableCapture::capture_normal(
                            &captures,
                            &virtual_response.body,
                            &virtual_response.headers,
                            context,
                        ));
                    }

                    if !assertions.is_empty() {
                        let resolved_local_assertions: Vec<String> = assertions
                            .iter()
                            .map(|a| VariableResolver::resolve(a, context))
                            .collect();
                        let local_assert_results =
                            evaluate_assertions(&resolved_local_assertions, &virtual_response);
                        for mut r in local_assert_results {
                            r.stream_event_index = Some(action_idx + 1);
                            assertion_results.push(r);
                        }
                    }

                    warnings.extend(VariableCapture::capture_normal(
                        captures_to_eval,
                        &virtual_response.body,
                        &virtual_response.headers,
                        context,
                    ));

                    let resolved_assertions: Vec<String> = assertions_to_eval
                        .iter()
                        .map(|a| VariableResolver::resolve(a, context))
                        .collect();

                    let assertions = evaluate_assertions(&resolved_assertions, &virtual_response);
                    assertion_results.extend(assertions);
                }

                Ok(true)
            }
            WsAction::Close => {
                info!("WS [CLOSE #{}] Active Close connection.", action_idx);
                let close_frame =
                    WsFrame::new(FrameDirection::Outbound, WsFrameType::Close, Vec::new(), 0);
                let _ = client.send_frame(close_frame).await;
                Ok(false)
            }
        }
    }
}

impl WsRunner {
    pub(crate) fn resolve_ws_url(url: &str) -> String {
        crate::http::url::UrlTemplatizer::normalize_ws_url(url)
    }
}

/// 握手请求头收集：值经 `from_utf8_lossy` 读回，非 ASCII 头值不静默跳过
/// （旧 `if let Ok(to_str)` 丢弃臂使握手请求与文档定义不一致——wedge P0 保真同类收口）
fn collect_ws_handshake_headers(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_string(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect()
}

impl WsRunner {
    pub async fn run(
        &self,
        parsed: ParsedRequest,
        request_number: usize,
        context: &mut VariableContext,
        middlewares: &MiddlewarePipeline,
        observer: &std::sync::Arc<dyn crate::runner::observer::ExecutionObserver>,
        stream_sender: Option<
            tokio::sync::mpsc::UnboundedSender<crate::runner::types::StreamEvent>,
        >,
        _debug: bool,
        _debug_on_failure: bool,
        _client: &crate::http::Client,
        _source: Option<String>,
    ) -> crate::Result<TestResult> {
        Ok(Self::execute(
            parsed,
            request_number,
            context,
            middlewares.clone(),
            observer.clone(),
            stream_sender,
        )
        .await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ws::{FrameDirection, WsFrame, WsFrameType};
    use tokio::sync::broadcast;

    #[test]
    fn test_resolve_ws_url() {
        let url = "http://example.com/api?redirect=http://google.com";
        let resolved = WsRunner::resolve_ws_url(url);
        assert_eq!(resolved, "ws://example.com/api?redirect=http://google.com");
    }

    /// 非 ASCII 头值 lossy 读回 + 同名多值保序（不跳过、不折叠）
    #[test]
    fn test_collect_ws_handshake_headers_lossy_and_multi_value() {
        let mut headers = HeaderMap::new();
        headers.append("X-Trace-Note", "中文备注".parse().unwrap());
        headers.append("Set-Cookie", "session_id=abc".parse().unwrap());
        headers.append("Set-Cookie", "csrf_token=xyz".parse().unwrap());
        let out = collect_ws_handshake_headers(&headers);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0], ("x-trace-note".to_string(), "中文备注".to_string()));
        assert_eq!(
            out[1],
            ("set-cookie".to_string(), "session_id=abc".to_string())
        );
        assert_eq!(
            out[2],
            ("set-cookie".to_string(), "csrf_token=xyz".to_string())
        );
    }

    #[tokio::test]
    async fn test_lagged_broadcast_handling() {
        // Create a broadcast channel with capacity 1
        let (tx, mut rx) = broadcast::channel::<WsFrame>(1);

        // Send two frames to cause the receiver to lag
        let frame1 = WsFrame::new(
            FrameDirection::Inbound,
            WsFrameType::Text,
            b"msg1".to_vec(),
            0,
        );
        let frame2 = WsFrame::new(
            FrameDirection::Inbound,
            WsFrameType::Text,
            b"msg2".to_vec(),
            0,
        );

        tx.send(frame1).unwrap();
        tx.send(frame2).unwrap();

        // Test that our loop continues when encountering Lagged, rather than breaking
        let mut loop_count = 0;
        let mut received_msg2 = false;

        for _ in 0..5 {
            tokio::select! {
                maybe_frame = rx.recv() => {
                    match maybe_frame {
                        Ok(frame) => {
                            if frame.payload == b"msg2" {
                                received_msg2 = true;
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {
                            loop_count += 1;
                            continue;
                        }
                        Err(_) => break,
                    }
                }
            }
        }

        assert_eq!(
            loop_count, 1,
            "Should have encountered exactly 1 Lagged error"
        );
        assert!(
            received_msg2,
            "Should have successfully recovered and received msg2"
        );
    }
}
