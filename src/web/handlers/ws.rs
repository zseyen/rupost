use crate::web::handlers::diagnose::validate_outbound_url;
use crate::web::server::AppState;
use crate::web::types::ApiResponse;
use crate::ws::client::{WsClient, WsClientConfig};
use crate::ws::frame::{FrameDirection, WsFrame, WsFrameType};
use axum::Json;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::SinkExt;
use serde::Deserialize;
use std::time::{Duration, Instant};

#[derive(Debug, Deserialize)]
pub struct WsBridgeQuery {
    pub url: String,
}

/// S9（§11 专项审计）：活动 WebSocket 桥并发上限。
/// 恶意网页可向本机端口发起连接洪泛（CSRF/DNS 重绑定）；每桥持有一条上游
/// ws 连接。上限 64 与 mock 实例上限（MAX_MANAGED_MOCK_SERVERS = 8）同量级。
/// 接纳判定为纯函数（表驱动单测锁定）；handler 在 upgrade 前接线（升级
/// 资源分配之前拒绝），计数在升级成功回调内增减（升级失败零泄漏）。
const MAX_WS_BRIDGES: usize = 64;

fn ws_bridge_admission(current: usize) -> Result<(), &'static str> {
    if current >= MAX_WS_BRIDGES {
        Err("Maximum concurrent WebSocket bridges reached")
    } else {
        Ok(())
    }
}

/// WebSocket 实时调试桥（只读模式禁止，且受 SSRF 护栏保护）
pub async fn ws_bridge_handler(
    State(state): State<AppState>,
    Query(query): Query<WsBridgeQuery>,
    ws: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
) -> Response {
    if state.readonly {
        return (
            StatusCode::FORBIDDEN,
            Json(ApiResponse::<()>::err(
                "WebSocket bridge is disabled in read-only mode",
            )),
        )
            .into_response();
    }

    // S9：升级前并发闸门（放最前——洪泛防线不做 SSRF 的异步探测工作）
    if let Err(reason) =
        ws_bridge_admission(state.ws_bridges.load(std::sync::atomic::Ordering::SeqCst))
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ApiResponse::<()>::err(reason)),
        )
            .into_response();
    }

    if let Err(reason) =
        validate_outbound_url(&query.url, &["ws", "wss"], &state.allowed_hosts).await
    {
        return (StatusCode::FORBIDDEN, Json(ApiResponse::<()>::err(reason))).into_response();
    }

    let ws = match ws {
        Ok(upgrade) => upgrade,
        Err(rejection) => return rejection.into_response(),
    };

    let target_url = query.url;
    let bridges = state.ws_bridges.clone();
    ws.on_upgrade(move |socket| async move {
        bridges.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        handle_ws_bridge(socket, target_url).await;
        bridges.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    })
}

async fn handle_ws_bridge(mut client_ws: WebSocket, target_url: String) {
    let config = WsClientConfig {
        url: target_url,
        headers: Vec::new(),
        ping_interval: Duration::from_secs(30),
        handshake_timeout: Duration::from_secs(10),
    };

    let upstream = match WsClient::connect(config).await {
        Ok(c) => c,
        Err(err) => {
            let _ = client_ws
                .send(Message::Text(
                    format!(
                        "{{\"type\":\"error\",\"error\":{}}}",
                        serde_json::json!(err)
                    )
                    .into(),
                ))
                .await;
            let _ = client_ws.close().await;
            return;
        }
    };

    let mut rx = upstream.subscribe();
    let started_at = Instant::now();

    loop {
        tokio::select! {
            incoming = client_ws.recv() => {
                match incoming {
                    Some(Ok(Message::Text(txt))) => {
                        let frame = WsFrame::new(
                            FrameDirection::Outbound,
                            WsFrameType::Text,
                            txt.as_bytes().to_vec(),
                            started_at.elapsed().as_nanos() as u64,
                        );
                        if upstream.send_frame(frame).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Binary(bin))) => {
                        let frame = WsFrame::new(
                            FrameDirection::Outbound,
                            WsFrameType::Binary,
                            bin.to_vec(),
                            started_at.elapsed().as_nanos() as u64,
                        );
                        if upstream.send_frame(frame).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
            upstream_frame = rx.recv() => {
                match upstream_frame {
                    Ok(frame) if frame.direction == FrameDirection::Inbound => {
                        let msg = match frame.frame_type {
                            WsFrameType::Text => Message::Text(frame.payload_as_string().into()),
                            WsFrameType::Binary => Message::Binary(frame.payload.into()),
                            WsFrameType::Close => break,
                            _ => continue,
                        };
                        if client_ws.send(msg).await.is_err() {
                            break;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
    }

    let _ = client_ws.close().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// S9：桥接纳判定表（0 / 上限-1 放行，上限 / 上限+1 拒绝）。
    /// 反假守护：判定改 `>=` 为 `>` → 上限位用例红；
    /// handler 接线由 tests/web_security_test.rs::ws_bridge_admission_429_when_counter_at_cap
    /// 锁定（满载状态直接打 upgrade 请求 → 429，删接线调用即红）。
    #[test]
    fn test_ws_bridge_admission_table() {
        assert!(ws_bridge_admission(0).is_ok());
        assert!(ws_bridge_admission(MAX_WS_BRIDGES - 1).is_ok());
        assert_eq!(
            ws_bridge_admission(MAX_WS_BRIDGES),
            Err("Maximum concurrent WebSocket bridges reached")
        );
        assert!(ws_bridge_admission(MAX_WS_BRIDGES + 1).is_err());
    }
}
