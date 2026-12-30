use std::{
    net::{IpAddr, SocketAddr},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use axum::{
    extract::{
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
        ConnectInfo,
    },
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::get,
    Router,
};
use serde_json::Value;
use tokio::{
    sync::{mpsc, oneshot, Semaphore},
    time::{interval, timeout, MissedTickBehavior},
};

use crate::origin::AllowedOrigins;

use super::{
    dictionary,
    protocol::{Envelope, Input, BUSY, INVALID, UNAUTHORIZED},
    registry::{Binding, Registry},
    room::{CloseCause, PeerLink, RoomEvent},
};

const MAX_FRAME_BYTES: usize = 64 * 1024;
const OUTGOING_QUEUE: usize = 16;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const PING_INTERVAL: Duration = Duration::from_secs(15);
const PEER_TIMEOUT: Duration = Duration::from_secs(45);
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

pub(super) fn client_ip(peer: IpAddr, headers: &HeaderMap, trust_proxy: bool) -> IpAddr {
    let mut values = headers.get_all("x-the-hat-client-ip").iter();
    if trust_proxy {
        if let (Some(value), None) = (values.next(), values.next()) {
            if let Some(ip) = value.to_str().ok().and_then(|value| value.parse().ok()) {
                return ip;
            }
        }
    }
    peer
}

pub(crate) fn routes<S: Clone + Send + Sync + 'static>(
    addr: SocketAddr,
) -> Result<Router<S>, Box<dyn std::error::Error>> {
    let origins = Arc::new(AllowedOrigins::from_env("ENGLISH_HAT_ORIGIN", addr)?);
    let trust_proxy = std::env::var("ENGLISH_HAT_TRUST_PROXY").as_deref() == Ok("true");
    let registry = Registry::new(dictionary::built_in()?);
    let sockets = Arc::new(Semaphore::new(256));
    let generations = Arc::new(AtomicU64::new(1));

    Ok(Router::new().route(
        "/ws",
        get(
            move |ConnectInfo(peer): ConnectInfo<SocketAddr>,
                  headers: HeaderMap,
                  upgrade: WebSocketUpgrade| async move {
                if !origins.allows(&headers) {
                    return StatusCode::FORBIDDEN.into_response();
                }
                let Ok(slot) = sockets.try_acquire_owned() else {
                    return StatusCode::TOO_MANY_REQUESTS.into_response();
                };
                let ip = client_ip(peer.ip(), &headers, trust_proxy);
                if !registry.admit(ip, Instant::now()).await {
                    return StatusCode::TOO_MANY_REQUESTS.into_response();
                }
                let generation = generations.fetch_add(1, Ordering::Relaxed);
                upgrade
                    .max_frame_size(MAX_FRAME_BYTES)
                    .max_message_size(MAX_FRAME_BYTES)
                    .write_buffer_size(0)
                    .max_write_buffer_size(2 * MAX_FRAME_BYTES)
                    .on_upgrade(move |socket| async move {
                        let _slot = slot;
                        serve(socket, registry, generation).await;
                    })
            },
        ),
    ))
}

async fn serve(mut socket: WebSocket, registry: Registry, generation: u64) {
    let (outbound, mut outgoing) = mpsc::channel(OUTGOING_QUEUE);
    let mut outbound = Some(outbound);
    let mut binding: Option<Binding> = None;
    let mut closing: Option<oneshot::Receiver<CloseCause>> = None;
    let created = Instant::now();
    let mut last_read = created;
    let mut window = created;
    let mut request_count = 0;
    let mut heartbeat = interval(PING_INTERVAL);
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    heartbeat.tick().await;

    loop {
        tokio::select! {
            biased;
            cause = async {
                match &mut closing {
                    Some(signal) => signal.await.ok(),
                    None => std::future::pending().await,
                }
            } => {
                closing = None;
                if let Some(cause) = cause {
                    if matches!(cause, CloseCause::Replaced) {
                        write(&mut socket, Message::Close(Some(CloseFrame {
                            code: 4001,
                            reason: "connection_replaced".into(),
                        }))).await;
                    }
                    break;
                }
            }
            _ = tokio::time::sleep_until((created + HANDSHAKE_TIMEOUT).into()), if binding.is_none() => break,
            _ = heartbeat.tick() => {
                if last_read.elapsed() >= PEER_TIMEOUT || !write(&mut socket, Message::Ping(Vec::new().into())).await {
                    break;
                }
            }
            outgoing = outgoing.recv(), if binding.is_some() => {
                let Some(event) = outgoing else { break };
                if !send(&mut socket, event).await {
                    break;
                }
            }
            incoming = socket.recv() => {
                let now = Instant::now();
                last_read = now;
                let Some(Ok(message)) = incoming else { break };
                let raw = match message {
                    Message::Text(text) => text,
                    Message::Ping(_) | Message::Pong(_) => continue,
                    _ => break,
                };
                if now.saturating_duration_since(window) >= Duration::from_secs(1) {
                    window = now;
                    request_count = 0;
                }
                request_count += 1;
                if request_count > 30 {
                    send(&mut socket, BUSY.event(None, None)).await;
                    break;
                }
                let Ok(envelope) = serde_json::from_str::<Envelope>(&raw) else {
                    if !send(&mut socket, INVALID.event(None, None)).await { break }
                    continue;
                };
                if envelope.request_id.as_ref().is_some_and(|id| id.is_empty() || id.len() > 64 || id.chars().any(char::is_control)) {
                    if !send(&mut socket, INVALID.event(None, None)).await { break }
                    continue;
                }
                let request_id = envelope.request_id.clone();
                let request = match envelope.decode() {
                    Ok(request) => request,
                    Err(error) => {
                        if !send(&mut socket, error.event(request_id.as_deref(), None)).await { break }
                        continue;
                    }
                };
                if let Some(current) = &binding {
                    let result = current.room.try_send(RoomEvent::Command {
                        player: current.player, generation: current.generation, request,
                    });
                    match result {
                        Ok(()) => {}
                        Err(mpsc::error::TrySendError::Full(_)) => {
                            if !send(&mut socket, BUSY.event(request_id.as_deref(), None)).await { break }
                        }
                        Err(mpsc::error::TrySendError::Closed(_)) => break,
                    }
                    continue;
                }
                if let Input::Ping(data) = &request.body {
                    if !send(&mut socket, serde_json::json!({
                        "v": 1, "type": "pong", "client_time_ms": data.client_time_ms,
                        "server_time_ms": super::views::epoch_ms()
                    })).await { break }
                    continue;
                }
                if !matches!(request.body, Input::CreateSession(_) | Input::JoinSession(_) | Input::ResumeSession(_)) {
                    if !send(&mut socket, UNAUTHORIZED.event(request_id.as_deref(), None)).await { break }
                    continue;
                }
                let (close, signal) = oneshot::channel();
                let Some(out) = outbound.as_ref().cloned() else { break };
                let Some(id) = request.id else { break };
                let link = PeerLink { generation, out, close };
                match registry.attach(request.body, id, link).await {
                    Ok(attached) => {
                        outbound = None;
                        binding = Some(attached);
                        closing = Some(signal);
                    }
                    Err(error) => {
                        if !send(&mut socket, error.event(request_id.as_deref(), None)).await { break }
                    }
                }
            }
        }
    }

    if let Some(binding) = binding {
        let _ = binding
            .room
            .send(RoomEvent::Disconnect {
                player: binding.player,
                generation: binding.generation,
            })
            .await;
    }
    write(&mut socket, Message::Close(None)).await;
}

async fn write(socket: &mut WebSocket, message: Message) -> bool {
    matches!(
        timeout(WRITE_TIMEOUT, socket.send(message)).await,
        Ok(Ok(()))
    )
}

async fn send(socket: &mut WebSocket, event: Value) -> bool {
    write(socket, Message::Text(event.to_string().into())).await
}
