use std::{collections::VecDeque, time::Duration};

use js_sys::{Date, Math};
use leptos::{leptos_dom::helpers::set_interval_with_handle, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use wasm_bindgen::{closure::Closure, JsCast};
use web_sys::{CloseEvent, Event, MessageEvent, Storage, WebSocket};

use super::{
    super::model::{ReportPage, ReviewPage, Snapshot},
    Client, Connection, Label, Language,
};

const LANGUAGE_KEY: &str = "english-hat-language";
const STORAGE_KEY: &str = "english-hat-session-v1";
const REPLACED: u16 = 4001;
const WAIT_MS: f64 = 8_000.0;
const RECOVERY_NOTICE_MS: f64 = 5_000.0;

#[derive(Clone, Serialize, Deserialize)]
struct Credentials {
    session_id: String,
    participant_id: String,
    recovery_token: String,
}

impl Credentials {
    fn valid(&self) -> bool {
        self.session_id.starts_with("s-")
            && self.session_id.len() <= 48
            && self.participant_id.starts_with("p-")
            && self.participant_id.len() <= 24
            && self.recovery_token.len() == 43
            && self
                .recovery_token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    }
}

#[derive(Deserialize)]
struct Welcome {
    session_id: String,
    participant_id: String,
    recovery_token: Option<String>,
}

struct Link {
    ws: WebSocket,
    _open: Closure<dyn FnMut(Event)>,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _close: Closure<dyn FnMut(CloseEvent)>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.ws.set_onopen(None);
        self.ws.set_onmessage(None);
        self.ws.set_onclose(None);
        let _ = self.ws.close();
    }
}

struct Pending {
    id: String,
    kind: &'static str,
    revision: Option<u64>,
    sent_at: f64,
    offset: usize,
}

pub(super) struct Transport {
    link: Option<Link>,
    generation: u64,
    serial: u64,
    prefix: String,
    credentials: Option<Credentials>,
    auth: Option<(&'static str, Value)>,
    pending: Option<Pending>,
    queue: VecDeque<(&'static str, Value)>,
    retry_at: Option<f64>,
    disconnected_at: Option<f64>,
    delay: f64,
    last_ping: f64,
    last_event: f64,
}

impl Transport {
    pub(super) fn new() -> Self {
        Self {
            link: None,
            generation: 0,
            serial: 0,
            prefix: format!(
                "{:x}-{:x}",
                Date::now() as u64,
                (Math::random() * (1u64 << 52) as f64) as u64
            ),
            credentials: None,
            auth: None,
            pending: None,
            queue: VecDeque::new(),
            retry_at: None,
            disconnected_at: None,
            delay: 500.0,
            last_ping: 0.0,
            last_event: 0.0,
        }
    }

    fn next_id(&mut self) -> String {
        self.serial += 1;
        format!("{}-{}", self.prefix, self.serial)
    }

    fn write(&self, data: &Value) -> bool {
        self.link.as_ref().is_some_and(|link| {
            link.ws.ready_state() == WebSocket::OPEN
                && link.ws.send_with_str(&data.to_string()).is_ok()
        })
    }
}

fn clock() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or_else(Date::now, |performance| performance.now())
}

fn storage() -> Option<Storage> {
    web_sys::window()?.session_storage().ok().flatten()
}

impl Client {
    fn mutate<T>(self, update: impl FnOnce(&mut Transport) -> T) -> T {
        update(&mut self.transport.write_value())
    }

    fn set_document_language(self) -> &'static str {
        let code = match self.language.get_untracked() {
            Language::English => "en",
            Language::Russian => "ru",
        };
        if let Some(root) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.document_element())
        {
            let _ = root.set_attribute("lang", code);
        }
        code
    }

    pub(super) fn save_language(self) {
        let code = self.set_document_language();
        if let Some(store) =
            web_sys::window().and_then(|window| window.local_storage().ok().flatten())
        {
            let _ = store.set_item(LANGUAGE_KEY, code);
        }
    }

    pub(super) fn mount(self) {
        self.embedded.set(web_sys::window().is_some_and(|window| {
            window
                .parent()
                .ok()
                .flatten()
                .is_some_and(|parent| parent != window)
        }));
        let saved = web_sys::window()
            .and_then(|window| window.local_storage().ok().flatten())
            .and_then(|store| store.get_item(LANGUAGE_KEY).ok().flatten());
        if saved.as_deref() == Some("ru") {
            self.language.set(Language::Russian);
        }
        self.set_document_language();
        self.hydrated.set(true);
        if let Ok(handle) =
            set_interval_with_handle(move || self.tick(), Duration::from_millis(200))
        {
            on_cleanup(move || handle.clear());
        }
        if let Some(credentials) = storage()
            .and_then(|store| store.get_item(STORAGE_KEY).ok().flatten())
            .and_then(|text| serde_json::from_str::<Credentials>(&text).ok())
            .filter(Credentials::valid)
        {
            self.transport
                .update_value(|transport| transport.credentials = Some(credentials));
            self.resume_here();
        }
    }

    pub(super) fn login(self, create: bool, name: String, code: String) {
        if self.status.get_untracked() != Connection::Landing {
            return;
        }
        let kind = if create {
            "create_session"
        } else {
            "join_session"
        };
        let name = name.trim();
        if !(1..=40).contains(&name.chars().count()) || name.chars().any(char::is_control) {
            self.fail(
                "Enter a name with 1–40 characters.",
                "Введите имя от 1 до 40 символов.",
            );
            return;
        }
        let code = code.trim().to_ascii_uppercase();
        if !create
            && (code.len() != 6
                || !code
                    .bytes()
                    .all(|byte| b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(&byte)))
        {
            self.fail(
                "Enter the six-character room code.",
                "Введите шестисимвольный код комнаты.",
            );
            return;
        }
        let payload = if create {
            json!({"name": name})
        } else {
            json!({"name": name, "code": code})
        };
        self.transport
            .update_value(|transport| transport.auth = Some((kind, payload)));
        self.status.set(Connection::Joining);
        self.error.set(None);
        self.connect();
    }

    pub(super) fn restore_text(self, text: &str) {
        if self.status.get_untracked() != Connection::Landing {
            return;
        }
        let credentials = serde_json::from_str::<Credentials>(text.trim())
            .ok()
            .filter(Credentials::valid);
        if let Some(credentials) = credentials {
            self.transport
                .update_value(|transport| transport.credentials = Some(credentials));
            self.resume_here();
        } else {
            self.fail(
                "Paste the recovery details you saved from the room.",
                "Вставьте данные восстановления, сохранённые в комнате.",
            );
        }
    }

    pub(super) fn resume_here(self) {
        let credentials = self
            .transport
            .with_value(|transport| transport.credentials.clone());
        if let Some(credentials) = credentials {
            if self.recovery_text.with_untracked(Option::is_none) {
                self.recovery_text
                    .set(serde_json::to_string(&credentials).ok());
            }
            self.transport.update_value(|transport| {
                transport.retry_at = None;
                transport.auth = Some(("resume_session", json!(credentials)));
            });
            self.status.set(Connection::Reconnecting);
            self.error.set(None);
            self.connect();
        }
    }

    fn connect(self) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let location = window.location();
        let protocol = if location.protocol().ok().as_deref() == Some("https:") {
            "wss"
        } else {
            "ws"
        };
        let Some(host) = location.host().ok() else {
            return;
        };
        let generation = self.mutate(|transport| {
            transport.generation += 1;
            transport.generation
        });
        let Ok(ws) = WebSocket::new(&format!("{protocol}://{host}/ws")) else {
            self.disconnected(0);
            return;
        };

        let open = Closure::wrap(Box::new(move |_: Event| {
            if self.is_current(generation) {
                let auth = self.mutate(|transport| transport.auth.take());
                if let Some((kind, payload)) = auth {
                    self.dispatch(kind, payload);
                }
            }
        }) as Box<dyn FnMut(_)>);
        let message = Closure::wrap(Box::new(move |event: MessageEvent| {
            if self.is_current(generation) {
                if let Some(text) = event.data().as_string() {
                    self.message(&text);
                }
            }
        }) as Box<dyn FnMut(_)>);
        let close = Closure::wrap(Box::new(move |event: CloseEvent| {
            if self.is_current(generation) {
                self.disconnected(event.code());
            }
        }) as Box<dyn FnMut(_)>);

        ws.set_onopen(Some(open.as_ref().unchecked_ref()));
        ws.set_onmessage(Some(message.as_ref().unchecked_ref()));
        ws.set_onclose(Some(close.as_ref().unchecked_ref()));
        self.transport.update_value(|transport| {
            transport.last_event = clock();
            transport.last_ping = clock();
            transport.link = Some(Link {
                ws,
                _open: open,
                _message: message,
                _close: close,
            });
        });
    }

    fn is_current(self, generation: u64) -> bool {
        self.transport
            .try_with_value(|transport| transport.generation == generation)
            .unwrap_or(false)
    }

    fn tick(self) {
        let now = clock();
        self.now.set(now);
        let status = self.status.get_untracked();
        let (retry, disconnected_at, last_event, last_ping, waiting) =
            self.transport.with_value(|transport| {
                (
                    transport.retry_at,
                    transport.disconnected_at,
                    transport.last_event,
                    transport.last_ping,
                    transport.pending.as_ref().map(|item| item.sent_at),
                )
            });
        if status == Connection::Reconnecting
            && disconnected_at.is_some_and(|at| now - at >= RECOVERY_NOTICE_MS)
            && !self.show_recovery.get_untracked()
        {
            self.show_recovery.set(true);
        }
        if retry.is_some_and(|at| now >= at) {
            self.resume_here();
            return;
        }
        let timed_out = match status {
            Connection::Online => now - last_event >= 25_000.0,
            Connection::Joining | Connection::Reconnecting => {
                retry.is_none() && now - last_event >= WAIT_MS
            }
            _ => false,
        };
        if timed_out {
            self.close_socket();
            self.disconnected(0);
        } else if status == Connection::Online {
            if now - last_ping >= 10_000.0 {
                self.transport.update_value(|transport| {
                    transport.last_ping = now;
                    transport.write(
                        &json!({"v": 1, "type": "ping", "payload": {"client_time_ms": Date::now() as u64}}),
                    );
                });
            }
            if waiting.is_some_and(|at| now - at >= WAIT_MS) {
                self.clear_pending();
                self.fail("The server didn’t respond. Wait for the room to refresh, then try again.", "Ответ не получен. Состояние комнаты обновится, затем можно повторить действие.");
                self.sync();
            }
        }
    }

    pub(super) fn submit(self, requests: Vec<(&'static str, Value)>) {
        if self.status.get_untracked() != Connection::Online || self.busy.get_untracked() {
            return;
        }
        self.error.set(None);
        self.notice.set(None);
        self.transport
            .update_value(|transport| transport.queue.extend(requests));
        self.dispatch_next();
    }

    fn dispatch_next(self) {
        let next = self.mutate(|transport| transport.queue.pop_front());
        if let Some((kind, payload)) = next {
            self.dispatch(kind, payload);
        } else {
            self.busy.set(false);
        }
    }

    fn dispatch(self, kind: &'static str, payload: Value) {
        let sent = self.mutate(|transport| {
            let id = transport.next_id();
            let offset = payload["offset"].as_u64().unwrap_or_default() as usize;
            if !transport
                .write(&json!({"v": 1, "type": kind, "request_id": id, "payload": payload}))
            {
                return false;
            }
            transport.pending = Some(Pending {
                id,
                kind,
                revision: None,
                sent_at: clock(),
                offset,
            });
            true
        });
        if sent {
            self.busy.set(true);
        } else {
            self.close_socket();
            self.disconnected(0);
        }
    }

    fn message(self, text: &str) {
        let Ok(mut event) = serde_json::from_str::<Value>(text) else {
            return;
        };
        if event["v"] != 1 {
            return;
        }
        self.transport
            .update_value(|transport| transport.last_event = clock());
        let request = event["request_id"].as_str().map(str::to_owned);
        match event["type"].as_str().unwrap_or_default() {
            "session_welcome" if self.matches_pending(request.as_deref()) => {
                if let Ok(welcome) = serde_json::from_value::<Welcome>(event["payload"].take()) {
                    self.welcomed(welcome);
                }
            }
            "snapshot" => {
                if let (Some(revision), Ok(mut snapshot)) = (
                    event["revision"].as_u64(),
                    serde_json::from_value::<Snapshot>(event["payload"].take()),
                ) {
                    let allowed = self.transport.with_value(|transport| {
                        transport.credentials.as_ref().is_some_and(|credentials| {
                            credentials.session_id == snapshot.session.id
                                && credentials.participant_id == snapshot.me.id
                        })
                    });
                    if allowed
                        && self.snapshot.with_untracked(|state| {
                            state
                                .as_ref()
                                .is_none_or(|state| revision >= state.revision)
                        })
                    {
                        snapshot.revision = revision;
                        snapshot.received_at = clock();
                        self.now.set(snapshot.received_at);
                        self.snapshot.set(Some(snapshot));
                        self.transport
                            .update_value(|transport| transport.disconnected_at = None);
                        self.show_recovery.set(false);
                        self.status.set(Connection::Online);
                        self.complete(revision);
                    }
                }
            }
            "ack" if self.matches_pending(request.as_deref()) => {
                let revision = event["applied_revision"].as_u64();
                let kind = self.mutate(|transport| {
                    transport.pending.as_mut().map(|pending| {
                        pending.revision = revision;
                        pending.kind
                    })
                });
                if kind == Some("leave_session") {
                    self.forget();
                } else if let Some(current) = self
                    .snapshot
                    .with_untracked(|state| state.as_ref().map(|state| state.revision))
                {
                    self.complete(current);
                }
            }
            "review" if self.matches_pending(request.as_deref()) => {
                if let Ok(mut page) = serde_json::from_value::<ReviewPage>(event["payload"].take())
                {
                    page.offset = self.transport.with_value(|transport| {
                        transport
                            .pending
                            .as_ref()
                            .map_or(0, |pending| pending.offset)
                    });
                    self.review.set(Some(page));
                }
                self.clear_pending();
            }
            "report" if self.matches_pending(request.as_deref()) => {
                if let Ok(mut page) = serde_json::from_value::<ReportPage>(event["payload"].take())
                {
                    self.report.update(|report| {
                        if let Some(previous) = report.as_mut().filter(|previous| {
                            previous.game_id == page.game_id && previous.next_offset.is_some()
                        }) {
                            previous.items.append(&mut page.items);
                            previous.next_offset = page.next_offset;
                        } else {
                            *report = Some(page);
                        }
                    });
                }
                self.clear_pending();
            }
            "error" if request.is_none() || self.matches_pending(request.as_deref()) => {
                let code = event["code"].as_str().unwrap_or_default();
                let message = event["message"]
                    .as_str()
                    .unwrap_or("Не удалось выполнить действие.");
                if matches!(
                    self.status.get_untracked(),
                    Connection::Joining | Connection::Reconnecting
                ) {
                    self.forget();
                } else {
                    self.clear_pending();
                    if code.starts_with("STALE_") || code == "TIMER_EXPIRED" {
                        self.sync();
                    }
                }
                self.fail(english_error(code), message);
            }
            "session_closed" => {
                let message = if event["payload"]["reason"] == "removed" {
                    (
                        "The host removed you from the room.",
                        "Ведущий удалил вас из комнаты.",
                    )
                } else {
                    (
                        "The room is closed. Create a new room or enter a valid room code.",
                        "Комната закрыта. Создайте новую комнату или введите действующий код.",
                    )
                };
                self.forget();
                self.fail(message.0, message.1);
            }
            _ => {}
        }
    }

    fn welcomed(self, welcome: Welcome) {
        let credentials = self.mutate(|transport| {
            if let Some(recovery_token) = welcome.recovery_token {
                transport.credentials = Some(Credentials {
                    session_id: welcome.session_id,
                    participant_id: welcome.participant_id,
                    recovery_token,
                });
            }
            transport.retry_at = None;
            transport.delay = 500.0;
            transport.credentials.clone()
        });
        if let Some(credentials) = credentials {
            if let Ok(text) = serde_json::to_string(&credentials) {
                let persisted =
                    storage().is_some_and(|store| store.set_item(STORAGE_KEY, &text).is_ok());
                self.recovery_text.set(Some(text));
                if !persisted {
                    self.notify(("Tab storage is unavailable. Save your recovery details from the room menu.",
                                 "Хранилище вкладки недоступно. Сохраните данные восстановления в меню комнаты."));
                }
            }
        }
        self.clear_pending();
    }

    fn matches_pending(self, id: Option<&str>) -> bool {
        self.transport.with_value(|transport| {
            transport
                .pending
                .as_ref()
                .is_some_and(|pending| Some(pending.id.as_str()) == id)
        })
    }

    fn complete(self, revision: u64) {
        let complete = self.mutate(|transport| {
            if transport
                .pending
                .as_ref()
                .and_then(|pending| pending.revision)
                .is_some_and(|ack| ack <= revision)
            {
                return transport.pending.take().map(|pending| pending.kind);
            }
            None
        });
        if let Some(kind) = complete {
            if self
                .transport
                .with_value(|transport| transport.queue.is_empty())
            {
                let notice = match kind {
                    "upsert_custom_cards" => Some(("Word list saved.", "Список слов сохранён.")),
                    "update_settings" => Some(("Settings saved.", "Настройки сохранены.")),
                    _ => None,
                };
                if let Some(notice) = notice {
                    self.notify(notice);
                }
            }
            self.dispatch_next();
        }
    }

    fn sync(self) {
        self.transport.with_value(|transport| {
            transport.write(&json!({"v": 1, "type": "sync", "payload": {}}));
        });
    }

    fn clear_pending(self) {
        self.transport.update_value(|transport| {
            transport.pending = None;
            transport.queue.clear();
        });
        self.busy.set(false);
    }

    fn close_socket(self) {
        self.transport.update_value(|transport| {
            transport.generation += 1;
            if let Some(link) = &transport.link {
                let _ = link.ws.close();
            }
        });
    }

    fn disconnected(self, code: u16) {
        let now = clock();
        let reconnect = self.mutate(|transport| {
            transport.generation += 1;
            transport.auth = None;
            transport.retry_at = None;
            let reconnect = transport.credentials.is_some() && code != REPLACED;
            if reconnect {
                transport.disconnected_at.get_or_insert(now);
                transport.retry_at = Some(now + transport.delay);
                transport.delay = (transport.delay * 2.0).min(8_000.0);
            } else {
                transport.disconnected_at = None;
            }
            reconnect
        });
        self.snapshot.set(None);
        self.report.set(None);
        self.review.set(None);
        self.clear_pending();
        self.error.set(None);
        if code == REPLACED {
            self.show_recovery.set(false);
            self.status.set(Connection::Replaced);
        } else if reconnect {
            self.status.set(Connection::Reconnecting);
        } else if self.status.get_untracked() == Connection::Joining {
            self.status.set(Connection::Landing);
            self.fail(
                "Couldn’t connect to the game server. Reload the page and try again.",
                "Не удалось подключиться к игровому серверу. Обновите страницу и попробуйте ещё раз.",
            );
        }
    }

    pub(super) fn forget(self) {
        self.close_socket();
        self.clear_pending();
        self.transport.update_value(|transport| {
            transport.credentials = None;
            transport.retry_at = None;
            transport.disconnected_at = None;
            transport.auth = None;
        });
        if let Some(store) = storage() {
            let _ = store.remove_item(STORAGE_KEY);
        }
        self.snapshot.set(None);
        self.review.set(None);
        self.report.set(None);
        self.recovery_text.set(None);
        self.show_recovery.set(false);
        self.error.set(None);
        self.notice.set(None);
        self.status.set(Connection::Landing);
    }

    pub(super) fn copy_text(self, text: String, label: Label) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let clipboard = window.navigator().clipboard();
        let value: &wasm_bindgen::JsValue = clipboard.as_ref();
        if value.is_null() || value.is_undefined() {
            self.fail(
                "Copying is unavailable. Select and copy the text manually.",
                "Копирование недоступно. Выделите и скопируйте текст вручную.",
            );
            return;
        }
        let promise = clipboard.write_text(&text);
        leptos::task::spawn_local(async move {
            if wasm_bindgen_futures::JsFuture::from(promise).await.is_ok() {
                self.error.set(None);
                self.notify(label);
            } else {
                self.fail(
                    "Copying is unavailable. Select and copy the text manually.",
                    "Копирование недоступно. Выделите и скопируйте текст вручную.",
                );
            }
        });
    }
}

fn english_error(code: &str) -> &'static str {
    match code {
        "INVALID_MESSAGE" => "The message is invalid.",
        "UNSUPPORTED_VERSION" => {
            "This version of the game is no longer supported. Reload the page."
        }
        "UNAUTHORIZED" => "This action isn’t available for your role.",
        "INVALID_PHASE" => "This action isn’t available right now.",
        "SESSION_NOT_FOUND" => "Room not found.",
        "SESSION_FULL" => "The room is full.",
        "SERVER_FULL" => "The server has reached its room limit. Try again later.",
        "INVALID_CODE" => "Enter the six-character room code.",
        "INVALID_NAME" => "Enter a name with 1–40 characters.",
        "PARTICIPANT_NOT_FOUND" => "Participant not found.",
        "INVALID_ORDER" => "The order contains a duplicate participant.",
        "INVALID_SETTINGS" => "Check the game settings.",
        "INVALID_CARD" => "Check the word list.",
        "NOT_ENOUGH_PLAYERS" => "At least two active players are needed.",
        "TOO_MANY_PLAYERS" => "Up to 20 players can take part in a game.",
        "TOO_MANY_CARDS" => "The room has reached its card limit.",
        "NO_ELIGIBLE_WORDS" => "No eligible cards are available.",
        "SMALLER_HAT" => "Confirm that you want to start with fewer cards.",
        "STALE_GAME" => "The game has changed.",
        "STALE_ROUND" => "The round has changed.",
        "STALE_ATTEMPT" => "This card has already been processed.",
        "STALE_REVIEW" => "The round results have changed.",
        "PAIR_OFFLINE" => "One of the players is offline.",
        "PAIR_ONLINE" => "Both players are online.",
        "TIMER_EXPIRED" => "Time’s up.",
        "RATE_LIMITED" => "Too many requests. Try again later.",
        "RECOVERY_FAILED" => "Couldn’t reconnect with these recovery details.",
        "REQUEST_ID_REUSED" => "The request ID has already been used.",
        "INVALID_OFFSET" => "This report page is unavailable.",
        _ => "Couldn’t complete the action.",
    }
}
