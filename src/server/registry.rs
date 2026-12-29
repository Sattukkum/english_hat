use std::{
    collections::HashMap,
    net::IpAddr,
    sync::Arc,
    time::{Duration, Instant},
};

use english_hat::domain::{Card, PlayerId};
use tokio::sync::{mpsc, oneshot, Mutex};

use super::{
    auth,
    protocol::{self, ApiError, Input, Result, BUSY, INTERNAL, INVALID, NOT_FOUND, RECOVERY},
    room::{Attachment, PeerLink, Room, RoomEvent, ROOM_QUEUE},
};

const MAX_ROOMS: usize = 100;
const ADMISSION_WINDOW: Duration = Duration::from_secs(60);

#[derive(Clone, Default)]
pub(super) struct Registry(Arc<Mutex<RegistryState>>, Arc<[Card]>);

#[derive(Default)]
struct RegistryState {
    rooms: HashMap<String, Entry>,
    admissions: HashMap<IpAddr, (Instant, u16)>,
}

struct Entry {
    id: String,
    sender: mpsc::Sender<RoomEvent>,
}

pub(super) struct Binding {
    pub(super) room: mpsc::Sender<RoomEvent>,
    pub(super) player: PlayerId,
    pub(super) generation: u64,
}

impl Registry {
    pub(super) fn new(dictionary: Arc<[Card]>) -> Self {
        Self(Arc::default(), dictionary)
    }

    pub(super) async fn admit(&self, ip: IpAddr, now: Instant) -> bool {
        let mut state = self.0.lock().await;
        state
            .admissions
            .retain(|_, (start, _)| now.saturating_duration_since(*start) < ADMISSION_WINDOW);
        if state.admissions.len() >= 1024 && !state.admissions.contains_key(&ip) {
            return false;
        }
        let (_, count) = state.admissions.entry(ip).or_insert((now, 0));
        if *count >= 60 {
            return false;
        }
        *count += 1;
        true
    }

    pub(super) async fn attach(
        &self,
        input: Input,
        request: String,
        link: PeerLink,
    ) -> Result<Binding> {
        let generation = link.generation;
        let (sender, attachment) = match input {
            Input::CreateSession(input) => {
                return self.create(&input.name, request, link).await;
            }
            Input::JoinSession(input) => {
                let code = input.code.trim().to_ascii_uppercase();
                if !auth::valid_code(&code) {
                    return Err(ApiError(
                        "INVALID_CODE",
                        "Введите шестисимвольный код комнаты",
                    ));
                }
                let room = self
                    .0
                    .lock()
                    .await
                    .rooms
                    .get(&code)
                    .map(|entry| entry.sender.clone())
                    .ok_or(NOT_FOUND)?;
                (room, Attachment::Join(input.name))
            }
            Input::ResumeSession(input) => {
                let room = self
                    .0
                    .lock()
                    .await
                    .rooms
                    .values()
                    .find(|entry| entry.id == input.session_id)
                    .map(|entry| entry.sender.clone())
                    .ok_or(RECOVERY)?;
                let player = protocol::person(&input.participant_id).map_err(|_| RECOVERY)?;
                (
                    room,
                    Attachment::Resume {
                        player,
                        token: input.recovery_token,
                    },
                )
            }
            _ => return Err(INVALID),
        };

        let (reply, result) = oneshot::channel();
        sender
            .try_send(RoomEvent::Attach {
                request,
                link,
                attachment,
                reply,
            })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Closed(_) => NOT_FOUND,
                mpsc::error::TrySendError::Full(_) => BUSY,
            })?;
        let player = result.await.map_err(|_| NOT_FOUND)??;
        Ok(Binding {
            room: sender,
            player,
            generation,
        })
    }

    async fn create(&self, name: &str, request: String, link: PeerLink) -> Result<Binding> {
        let mut state = self.0.lock().await;
        if state.rooms.len() >= MAX_ROOMS {
            return Err(ApiError("SERVER_FULL", "Достигнут лимит комнат"));
        }
        let code = (0..12)
            .find_map(|_| {
                let code = auth::join_code();
                match code {
                    Ok(code) if state.rooms.contains_key(&code) => None,
                    result => Some(result),
                }
            })
            .ok_or(INTERNAL)??;
        let id = auth::session_id()?;
        let generation = link.generation;
        let (sender, receiver) = mpsc::channel(ROOM_QUEUE);
        let room = Room::new(
            id.clone(),
            code.clone(),
            name,
            &request,
            link,
            self.1.clone(),
        )?;
        state.rooms.insert(
            code,
            Entry {
                id,
                sender: sender.clone(),
            },
        );
        let registry = self.clone();
        tokio::spawn(room.run(receiver, registry));
        Ok(Binding {
            room: sender,
            player: PlayerId(0),
            generation,
        })
    }

    pub(super) async fn remove(&self, code: &str) {
        self.0.lock().await.rooms.remove(code);
    }
}
