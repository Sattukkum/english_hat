use std::{env, net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    extract::ws::{Message, Utf8Bytes, WebSocket, WebSocketUpgrade},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
    Router,
};
use tokio::{sync::broadcast, time::timeout};

use crate::origin::AllowedOrigins;

const MAX_MESSAGE_BYTES: usize = 4096;

pub fn routes<S: Clone + Send + Sync + 'static>(
    addr: SocketAddr,
) -> Result<Router<S>, env::VarError> {
    let origins = Arc::new(AllowedOrigins::from_env("ENGLISH_HAT_POC_ORIGIN", addr)?);
    let (messages, _) = broadcast::channel(32);

    Ok(Router::new().route(
        "/ws/echo",
        get(
            move |headers: HeaderMap, upgrade: WebSocketUpgrade| async move {
                if !origins.allows(&headers) {
                    return StatusCode::FORBIDDEN.into_response();
                }

                let incoming = messages.subscribe();
                upgrade
                    .max_frame_size(MAX_MESSAGE_BYTES)
                    .max_message_size(MAX_MESSAGE_BYTES)
                    .on_upgrade(move |socket| exchange(socket, messages, incoming))
            },
        ),
    ))
}

async fn exchange(
    mut socket: WebSocket,
    messages: broadcast::Sender<Utf8Bytes>,
    mut incoming: broadcast::Receiver<Utf8Bytes>,
) {
    loop {
        tokio::select! {
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => {
                    let _ = messages.send(text);
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => break,
            },
            message = incoming.recv() => {
                let Ok(text) = message else { break };
                if !matches!(timeout(Duration::from_secs(5), socket.send(Message::Text(text))).await, Ok(Ok(()))) {
                    break;
                }
            }
        }
    }
}
