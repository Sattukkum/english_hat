use leptos::prelude::*;
use serde_json::{json, Value};

use super::model::{Phase, ReportPage, ReviewPage, Snapshot};

#[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
#[path = "transport.rs"]
mod transport;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Connection {
    Landing,
    #[cfg_attr(
        not(all(feature = "hydrate", target_arch = "wasm32")),
        allow(dead_code)
    )]
    Joining,
    Online,
    Reconnecting,
    Replaced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Language {
    English,
    Russian,
}

pub(super) type Label = (&'static str, &'static str);
pub(super) type Message = (String, String);

#[derive(Clone, Copy)]
pub(super) struct Client {
    pub(super) snapshot: RwSignal<Option<Snapshot>>,
    pub(super) status: RwSignal<Connection>,
    pub(super) embedded: RwSignal<bool>,
    pub(super) hydrated: RwSignal<bool>,
    pub(super) busy: RwSignal<bool>,
    pub(super) language: RwSignal<Language>,
    pub(super) error: RwSignal<Option<Message>>,
    pub(super) notice: RwSignal<Option<Message>>,
    pub(super) recovery_text: RwSignal<Option<String>>,
    pub(super) show_recovery: RwSignal<bool>,
    pub(super) now: RwSignal<f64>,
    pub(super) review: RwSignal<Option<ReviewPage>>,
    pub(super) report: RwSignal<Option<ReportPage>>,
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    transport: StoredValue<transport::Transport, LocalStorage>,
}

impl Client {
    pub(super) fn new() -> Self {
        let client = Self {
            snapshot: RwSignal::new(None),
            status: RwSignal::new(Connection::Landing),
            hydrated: RwSignal::new(false),
            embedded: RwSignal::new(false),
            busy: RwSignal::new(false),
            language: RwSignal::new(Language::English),
            error: RwSignal::new(None),
            notice: RwSignal::new(None),
            recovery_text: RwSignal::new(None),
            show_recovery: RwSignal::new(false),
            now: RwSignal::new(0.0),
            review: RwSignal::new(None),
            report: RwSignal::new(None),
            #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
            transport: StoredValue::new_local(transport::Transport::new()),
        };
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        Effect::new(move |_| client.mount());
        client
    }

    pub(super) fn view<T>(self, read: impl FnOnce(&Snapshot) -> T) -> Option<T> {
        self.snapshot.with(|current| current.as_ref().map(read))
    }

    pub(super) fn phase(self) -> Option<Phase> {
        self.view(|state| state.phase)
    }

    pub(super) fn blocked(self) -> bool {
        self.busy.get() || self.status.get() != Connection::Online
    }

    pub(super) fn tr<T>(self, en: T, ru: T) -> T {
        match self.language.get() {
            Language::English => en,
            Language::Russian => ru,
        }
    }

    pub(super) fn text(
        self,
        en: &'static str,
        ru: &'static str,
    ) -> impl Fn() -> &'static str + Copy {
        move || self.tr(en, ru)
    }

    pub(super) fn toggle_language(self) {
        self.language.update(|language| {
            *language = match *language {
                Language::English => Language::Russian,
                Language::Russian => Language::English,
            }
        });
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        self.save_language();
    }

    pub(super) fn fail(self, en: impl Into<String>, ru: impl Into<String>) {
        self.error.set(Some((en.into(), ru.into())));
    }

    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    fn notify(self, (en, ru): Label) {
        self.notice.set(Some((en.into(), ru.into())));
    }

    pub(super) fn authenticate(self, create: bool, name: String, code: String) {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        self.login(create, name, code);
        #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
        let _ = (create, name, code);
    }

    pub(super) fn recover(self, code: String) {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        self.restore_text(&code);
        #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
        let _ = code;
    }

    pub(super) fn take_over(self) {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        self.resume_here();
    }

    pub(super) fn go_home(self) {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        self.forget();
    }

    pub(super) fn send(self, kind: &'static str, payload: Value) {
        self.send_many(vec![(kind, payload)]);
    }

    pub(super) fn send_many(self, requests: Vec<(&'static str, Value)>) {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        self.submit(requests);
        #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
        let _ = requests;
    }

    pub(super) fn round_command(self, kind: &'static str, extra: Value) {
        let Some((game, round)) = self.snapshot.with_untracked(|snapshot| {
            let game = snapshot.as_ref()?.game.as_ref()?;
            Some((game.id.clone(), game.round_info.as_ref()?.id.clone()))
        }) else {
            return;
        };
        let mut payload = extra;
        payload["game_id"] = json!(game);
        payload["round_id"] = json!(round);
        self.send(kind, payload);
    }

    pub(super) fn game_command(self, kind: &'static str, mut payload: Value) {
        let Some(id) = self.snapshot.with_untracked(|snapshot| {
            snapshot.as_ref()?.game.as_ref().map(|game| game.id.clone())
        }) else {
            return;
        };
        payload["game_id"] = json!(id);
        self.send(kind, payload);
    }

    pub(super) fn copy(self, value: String, label: Label) {
        #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
        self.copy_text(value, label);
        #[cfg(not(all(feature = "hydrate", target_arch = "wasm32")))]
        let _ = (value, label);
    }
}
