use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

use english_hat::{
    domain::{
        self, Card, CircleCount, Command, Phase, PlayerId, RoundAction, Session, Settings,
        StartGame,
    },
    vocabulary::{Source, WordOptions},
};
use rand::{rngs::StdRng, seq::SliceRandom, SeedableRng};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use super::{
    auth,
    protocol::{self, ApiError, Input, Request, Result, INVALID, PHASE, RECOVERY, UNAUTHORIZED},
    registry::Registry,
    views,
};

pub(super) const ROOM_QUEUE: usize = 64;
const MAX_MEMBERS: usize = 40;
const MAX_PLAYERS: usize = 20;
const MAX_CARDS: usize = 1_000;
const CACHE_SIZE: usize = 64;
const IDLE_TTL: Duration = Duration::from_secs(2 * 60 * 60);
const MAX_LIFETIME: Duration = Duration::from_secs(12 * 60 * 60);
const TEACHER_GRACE: Duration = Duration::from_secs(60);
const PREFIX_TEACHER: PlayerId = PlayerId(0);

pub(super) struct PeerLink {
    pub(super) generation: u64,
    pub(super) out: mpsc::Sender<Value>,
    pub(super) close: oneshot::Sender<CloseCause>,
}

pub(super) enum CloseCause {
    Replaced,
    Disconnect,
}

pub(super) enum Attachment {
    Join(String),
    Resume { player: PlayerId, token: String },
}

pub(super) enum RoomEvent {
    Attach {
        request: String,
        link: PeerLink,
        attachment: Attachment,
        reply: oneshot::Sender<Result<PlayerId>>,
    },
    Command {
        player: PlayerId,
        generation: u64,
        request: Request,
    },
    Disconnect {
        player: PlayerId,
        generation: u64,
    },
}

struct Member {
    token_hash: [u8; 32],
    link: Option<PeerLink>,
    disconnected_at: Option<Instant>,
    recent: VecDeque<Cached>,
}

struct Cached {
    id: String,
    fingerprint: [u8; 32],
    outcome: Value,
}

pub(super) struct Room {
    pub(super) id: String,
    pub(super) code: String,
    pub(super) revision: u64,
    pub(super) session: Session,
    pub(super) settings: Settings,
    pub(super) circles: CircleCount,
    pub(super) teacher_plays: bool,
    pub(super) cards: Vec<Card>,
    dictionary: Arc<[Card]>,
    peers: HashMap<PlayerId, Member>,
    next_player: u64,
    next_card: u64,
    rng: StdRng,
    created_at: Instant,
    idle_since: Option<Instant>,
}

impl Room {
    pub(super) fn new(
        id: String,
        code: String,
        name: &str,
        request: &str,
        link: PeerLink,
        dictionary: Arc<[Card]>,
    ) -> Result<Self> {
        let name = validate_name(name)?;
        let session = Session::new(PREFIX_TEACHER, name)?;
        let rng = StdRng::from_seed(auth::random::<32>()?);
        let mut room = Self {
            id,
            code,
            revision: 1,
            session,
            settings: Settings {
                words: WordOptions {
                    source: Source::BuiltIn,
                    include_unleveled: false,
                    ..WordOptions::default()
                },
                ..Settings::default()
            },
            circles: CircleCount::AllPairs,
            teacher_plays: false,
            cards: Vec::new(),
            dictionary,
            peers: HashMap::new(),
            next_player: 1,
            next_card: 1,
            rng,
            created_at: tokio::time::Instant::now().into_std(),
            idle_since: None,
        };
        let (token, token_hash) = auth::issue_token()?;
        room.welcome(&link, PREFIX_TEACHER, request, Some(&token))?;
        room.peers.insert(
            PREFIX_TEACHER,
            Member {
                token_hash,
                link: Some(link),
                disconnected_at: None,
                recent: VecDeque::new(),
            },
        );
        Ok(room)
    }

    fn candidates(&self, custom: &[Card]) -> Vec<Card> {
        custom
            .iter()
            .chain(self.dictionary.iter())
            .cloned()
            .collect()
    }

    fn eligible_count(&self) -> Option<usize> {
        if let Some(game) = self.session.game() {
            if !matches!(
                game.phase(),
                Phase::BetweenCircles | Phase::HatExhausted { .. }
            ) {
                return None;
            }
            let settings = if game.phase()
                == (Phase::HatExhausted {
                    between_circles: false,
                }) {
                game.settings()
            } else {
                game.pending_settings().unwrap_or(game.settings())
            };
            let options = &settings.words;
            Some(game.eligible_count(&self.candidates(&self.cards), options))
        } else {
            Some(domain::eligible_card_count(
                &self.candidates(&self.cards),
                &self.settings.words,
            ))
        }
    }

    pub(super) async fn run(mut self, mut inbox: mpsc::Receiver<RoomEvent>, registry: Registry) {
        self.broadcast(tokio::time::Instant::now().into_std());
        let reason = loop {
            let expiry = self.expiry();
            let deadline = self
                .timer_deadline()
                .map_or(expiry, |timer| timer.min(expiry));
            tokio::select! {
                biased;
                _ = tokio::time::sleep_until(deadline.into()) => {
                    let now = tokio::time::Instant::now().into_std();
                    if now >= expiry {
                        break "expired";
                    }
                    if self.session.advance_time(now) {
                        self.changed(now);
                    }
                }
                event = inbox.recv() => match event {
                    Some(event) => self.event(event, tokio::time::Instant::now().into_std()),
                    None => break "server_restart",
                }
            }
        };
        for member in self.peers.values() {
            if let Some(link) = &member.link {
                let _ = link.out.try_send(closed(reason));
            }
        }
        registry.remove(&self.code).await;
    }

    fn expiry(&self) -> Instant {
        let maximum = self.created_at + MAX_LIFETIME;
        self.idle_since
            .map_or(maximum, |idle| (idle + IDLE_TTL).min(maximum))
    }

    fn timer_deadline(&self) -> Option<Instant> {
        match self.session.game()?.phase() {
            Phase::Countdown { deadline } | Phase::Active { deadline } => Some(deadline),
            _ => None,
        }
    }

    fn event(&mut self, event: RoomEvent, now: Instant) {
        match event {
            RoomEvent::Attach {
                request,
                link,
                attachment,
                reply,
            } => {
                if reply.is_closed() || link.out.is_closed() {
                    return;
                }
                let generation = link.generation;
                let result = self.attach(&request, link, attachment, now);
                if let Ok(player) = result {
                    if reply.send(Ok(player)).is_err() {
                        self.disconnect(player, generation, now);
                    } else {
                        self.changed(now);
                    }
                } else {
                    let _ = reply.send(result);
                }
            }
            RoomEvent::Command {
                player,
                generation,
                request,
            } => {
                if self.is_current(player, generation) {
                    self.request(player, request, now);
                }
            }
            RoomEvent::Disconnect { player, generation } => {
                self.disconnect(player, generation, now);
            }
        }
    }

    fn attach(
        &mut self,
        request: &str,
        link: PeerLink,
        attachment: Attachment,
        now: Instant,
    ) -> Result<PlayerId> {
        match attachment {
            Attachment::Join(name) => {
                if self.peers.len() >= MAX_MEMBERS {
                    return Err(ApiError("SESSION_FULL", "Комната заполнена"));
                }
                let name = validate_name(&name)?;
                let player = PlayerId(self.next_player);
                let (token, token_hash) = auth::issue_token()?;
                self.welcome(&link, player, request, Some(&token))?;
                self.session.join(player, name)?;
                self.next_player += 1;
                self.peers.insert(
                    player,
                    Member {
                        token_hash,
                        link: Some(link),
                        disconnected_at: None,
                        recent: VecDeque::new(),
                    },
                );
                self.idle_since = None;
                Ok(player)
            }
            Attachment::Resume { player, token } => {
                let member = self.peers.get(&player).ok_or(RECOVERY)?;
                if !auth::verifies(&member.token_hash, &token) {
                    return Err(RECOVERY);
                }
                self.welcome(&link, player, request, None)?;
                self.session.set_online(player, true, now)?;
                let member = self.peers.get_mut(&player).ok_or(RECOVERY)?;
                if let Some(old) = member.link.replace(link) {
                    let _ = old.close.send(CloseCause::Replaced);
                }
                member.disconnected_at = None;
                self.idle_since = None;
                Ok(player)
            }
        }
    }

    fn welcome(
        &self,
        link: &PeerLink,
        player: PlayerId,
        request: &str,
        token: Option<&str>,
    ) -> Result<()> {
        let mut event = json!({
            "v": 1, "type": "session_welcome", "request_id": request,
            "payload": {"session_id": self.id, "code": self.code, "participant_id": views::player_id(player)}
        });
        if let Some(token) = token {
            event["payload"]["recovery_token"] = json!(token);
        }
        link.out.try_send(event).map_err(|_| protocol::BUSY)
    }

    fn is_current(&self, player: PlayerId, generation: u64) -> bool {
        self.peers
            .get(&player)
            .and_then(|member| member.link.as_ref())
            .is_some_and(|link| link.generation == generation)
    }

    fn disconnect(&mut self, player: PlayerId, generation: u64, now: Instant) {
        if self.is_current(player, generation) {
            self.detach(player, now);
            self.changed(now);
        }
    }

    fn detach(&mut self, player: PlayerId, now: Instant) {
        if let Some(member) = self.peers.get_mut(&player) {
            if let Some(old) = member.link.take() {
                let _ = old.close.send(CloseCause::Disconnect);
            }
            member.disconnected_at = Some(now);
            let _ = self.session.set_online(player, false, now);
            self.refresh_idle(now);
        }
    }

    fn refresh_idle(&mut self, now: Instant) {
        if self.peers.values().all(|member| member.link.is_none()) {
            self.idle_since.get_or_insert(now);
        }
    }

    fn send(&mut self, player: PlayerId, event: Value, now: Instant) -> bool {
        let accepted = self
            .peers
            .get(&player)
            .and_then(|member| member.link.as_ref())
            .is_some_and(|link| link.out.try_send(event).is_ok());
        if !accepted {
            self.detach(player, now);
        }
        accepted
    }

    fn changed(&mut self, now: Instant) {
        self.revision += 1;
        self.broadcast(now);
    }

    fn broadcast(&mut self, now: Instant) {
        loop {
            let eligible_count = self.eligible_count();
            let lagging: Vec<_> = self
                .peers
                .iter()
                .filter_map(|(&player, member)| {
                    let link = member.link.as_ref()?;
                    link.out
                        .try_send(views::snapshot(self, player, now, eligible_count))
                        .err()
                        .map(|_| player)
                })
                .collect();
            if lagging.is_empty() {
                return;
            }
            for player in lagging {
                self.detach(player, now);
            }
            self.revision += 1;
        }
    }

    fn request(&mut self, player: PlayerId, request: Request, now: Instant) {
        match request.body {
            Input::Ping(ref data) => {
                let pong = json!({
                    "v": 1, "type": "pong", "client_time_ms": data.client_time_ms,
                    "server_time_ms": views::epoch_ms()
                });
                if !self.send(player, pong, now) {
                    self.changed(now);
                }
                return;
            }
            Input::Sync(_) | Input::GetReview(_) | Input::GetReport(_) => {
                let response = match &request.body {
                    Input::GetReview(data) => {
                        views::review_page(self, player, data, request.id.as_deref())
                    }
                    Input::GetReport(data) => {
                        views::report_page(self, player, data, request.id.as_deref())
                    }
                    _ => Ok(views::snapshot(self, player, now, self.eligible_count())),
                };
                let response = response.unwrap_or_else(|error| {
                    error.event(request.id.as_deref(), Some(self.revision))
                });
                if !self.send(player, response, now) {
                    self.changed(now);
                }
                return;
            }
            _ => {}
        }

        let Some(id) = request.id else { return };
        if let Some(previous) = self
            .peers
            .get(&player)
            .and_then(|member| member.recent.iter().find(|entry| entry.id == id))
        {
            let response = if previous.fingerprint == request.fingerprint {
                previous.outcome.clone()
            } else {
                ApiError("REQUEST_ID_REUSED", "Идентификатор запроса уже использован")
                    .event(Some(&id), Some(self.revision))
            };
            if !self.send(player, response, now) {
                self.changed(now);
            }
            return;
        }

        let leaving = matches!(request.body, Input::LeaveSession(_));
        let previous_phase = self.session.game().map(|game| game.phase());
        let result = self.apply(player, request.body, now);
        let mutated =
            result.is_ok() || self.session.game().map(|game| game.phase()) != previous_phase;
        if mutated {
            self.revision += 1;
        }
        let response = match result {
            Ok(()) => {
                json!({"v": 1, "type": "ack", "request_id": id, "applied_revision": self.revision})
            }
            Err(error) => error.event(Some(&id), Some(self.revision)),
        };
        if let Some(member) = self.peers.get_mut(&player) {
            if member.recent.len() == CACHE_SIZE {
                member.recent.pop_front();
            }
            member.recent.push_back(Cached {
                id,
                fingerprint: request.fingerprint,
                outcome: response.clone(),
            });
        }

        let sent = self.send(player, response, now);
        if leaving && result.is_ok() {
            self.leave(player, now);
        }
        if !sent && !mutated {
            self.revision += 1;
        }
        if mutated || !sent {
            self.broadcast(now);
        }
    }

    fn apply(&mut self, player: PlayerId, input: Input, now: Instant) -> Result<()> {
        match input {
            Input::LeaveSession(_) => {}
            Input::SetTeacherParticipation(data) => {
                self.lobby_teacher(player)?;
                self.teacher_plays = data.participate;
            }
            Input::ReorderPlayers(data) => {
                self.lobby_teacher(player)?;
                let order = data
                    .ordered_ids
                    .iter()
                    .map(|id| protocol::person(id))
                    .collect::<Result<Vec<_>>>()?;
                self.session
                    .reorder_lobby(player, &order, self.teacher_plays)?;
            }
            Input::ShufflePlayers(_) => {
                self.lobby_teacher(player)?;
                let mut order = self
                    .session
                    .players()
                    .iter()
                    .map(|entry| entry.id)
                    .filter(|id| self.teacher_plays || *id != self.session.teacher())
                    .collect::<Vec<_>>();
                order.shuffle(&mut self.rng);
                self.session
                    .reorder_lobby(player, &order, self.teacher_plays)?;
            }
            Input::RemoveMember(data) => {
                self.lobby_teacher(player)?;
                let target = protocol::person(&data.target_id)?;
                self.session.remove_lobby_player(player, target)?;
                if let Some(link) = self.peers.remove(&target).and_then(|member| member.link) {
                    let _ = link.out.try_send(closed("removed"));
                }
            }
            Input::TransferTeacher(data) => self
                .session
                .transfer_teacher(player, protocol::person(&data.target_id)?)?,
            Input::ClaimTeacher(_) => {
                let offline = self
                    .peers
                    .get(&self.session.teacher())
                    .and_then(|member| member.disconnected_at);
                if !offline
                    .is_some_and(|since| now.saturating_duration_since(since) >= TEACHER_GRACE)
                {
                    return Err(UNAUTHORIZED);
                }
                self.session.claim_offline_teacher(player)?;
            }
            Input::UpdateSettings(data) => {
                self.require_teacher(player)?;
                self.check_settings_game(data.game_id.as_deref())?;
                let circles = data.settings.circles;
                let current = self.session.game().map_or(&self.settings, |game| {
                    game.pending_settings().unwrap_or(game.settings())
                });
                let settings = data.settings.domain(&current.words)?;
                if let Some(game) = self.session.game() {
                    if circles.is_some() {
                        return Err(domain::Error::InvalidSettings.into());
                    }
                    let id = game.id();
                    self.session.command(
                        player,
                        id,
                        Command::SetPendingSettings {
                            settings,
                            candidates: self.candidates(&self.cards),
                        },
                        now,
                        &mut self.rng,
                    )?;
                } else {
                    self.settings = settings;
                    if let Some(circles) = circles {
                        self.circles = circles.into();
                    }
                }
            }
            Input::UpsertCustomCards(data) => self.upsert(player, data, now)?,
            Input::StartGame(data) => {
                self.lobby_teacher(player)?;
                if self.session.players().len() - usize::from(!self.teacher_plays) > MAX_PLAYERS {
                    return Err(ApiError(
                        "TOO_MANY_PLAYERS",
                        "В партии могут участвовать не более 20 игроков",
                    ));
                }
                self.session.start(
                    player,
                    StartGame {
                        teacher_plays: self.teacher_plays,
                        circles: self.circles,
                        settings: self.settings.clone(),
                        candidates: self.candidates(&self.cards),
                        allow_smaller_hat: data.allow_smaller_hat,
                    },
                    &mut self.rng,
                )?;
            }
            Input::StartNextCircle(data) => {
                self.session.command(
                    player,
                    protocol::game(&data.game_id)?,
                    Command::StartNextCircle {
                        allow_smaller_hat: data.allow_smaller_hat,
                    },
                    now,
                    &mut self.rng,
                )?;
                if let Some(game) = self.session.game() {
                    self.settings = game.settings().clone();
                }
            }
            Input::RefillHat(data) => {
                let words = data.settings.map(|settings| {
                    let mode = self
                        .session
                        .game()
                        .map_or(self.settings.words.mode, |game| game.settings().words.mode);
                    settings.words(mode)
                });
                self.session.command(
                    player,
                    protocol::game(&data.next.game_id)?,
                    Command::RefillHat {
                        candidates: self.candidates(&self.cards),
                        allow_smaller_hat: data.next.allow_smaller_hat,
                        words,
                    },
                    now,
                    &mut self.rng,
                )?;
                if let Some(game) = self.session.game() {
                    self.settings = game.settings().clone();
                }
            }
            Input::FinishGame(data) => {
                self.session.command(
                    player,
                    protocol::game(&data.game_id)?,
                    Command::Finish,
                    now,
                    &mut self.rng,
                )?;
            }
            Input::ReturnToLobby(data) => self
                .session
                .return_to_lobby(player, protocol::game(&data.game_id)?)?,
            Input::Ready(key) => self.round(player, &key, RoundAction::Ready, now)?,
            Input::WordGuessed(key) => self.round(
                player,
                &key.round,
                RoundAction::Guess(protocol::attempt(&key.attempt_id)?),
                now,
            )?,
            Input::RoundFailed(key) => self.round(
                player,
                &key.round,
                RoundAction::Fail(protocol::attempt(&key.attempt_id)?),
                now,
            )?,
            Input::PauseRound(key) => self.round(player, &key, RoundAction::Pause, now)?,
            Input::ResumeRound(key) => self.round(player, &key, RoundAction::Resume, now)?,
            Input::CancelRound(key) => self.round(player, &key, RoundAction::Cancel, now)?,
            Input::SkipUnavailableRound(data) => {
                if data.reason != "disconnected" {
                    return Err(INVALID);
                }
                self.round(player, &data.round, RoundAction::SkipUnavailable, now)?;
            }
            Input::EditAttempt(data) => self.round(
                player,
                &data.attempt.round,
                RoundAction::Edit {
                    attempt: protocol::attempt(&data.attempt.attempt_id)?,
                    guessed: data.guessed,
                },
                now,
            )?,
            Input::ConfirmRound(data) => self.round(
                player,
                &data.round,
                RoundAction::Confirm {
                    expected_version: data.expected_review_version,
                },
                now,
            )?,
            _ => return Err(INVALID),
        }
        Ok(())
    }

    fn round(
        &mut self,
        player: PlayerId,
        key: &protocol::RoundKey,
        action: RoundAction,
        now: Instant,
    ) -> Result<()> {
        let id = protocol::game(&key.game_id)?;
        let id_round = protocol::round(&key.round_id)?;
        self.session.command(
            player,
            id,
            Command::Round {
                id: id_round,
                action,
            },
            now,
            &mut self.rng,
        )?;
        Ok(())
    }

    fn upsert(&mut self, actor: PlayerId, data: protocol::Upsert, now: Instant) -> Result<()> {
        self.require_teacher(actor)?;
        self.check_settings_game(data.game_id.as_deref())?;
        let phase = self.session.game().map(|game| game.phase());
        if !matches!(
            phase,
            None | Some(Phase::BetweenCircles | Phase::HatExhausted { .. })
        ) {
            return Err(PHASE);
        }
        if data.cards.len() > MAX_CARDS {
            return Err(ApiError(
                "TOO_MANY_CARDS",
                "Достигнут лимит карточек комнаты",
            ));
        }
        let mut cards = if data.replace {
            Vec::new()
        } else {
            self.cards.clone()
        };
        let mut known: HashMap<_, _> = cards
            .iter()
            .enumerate()
            .map(|(index, card)| (card.normalized_word().to_owned(), index))
            .collect();
        let mut next_id = self.next_card;
        let previous: HashMap<_, _> = self
            .cards
            .iter()
            .map(|card| (card.normalized_word(), card.id()))
            .collect();
        for entry in data.cards {
            let key = domain::normalize_word(&entry.word);
            let existing_id = known
                .get(&key)
                .map(|&index| cards[index].id())
                .or_else(|| previous.get(key.as_str()).copied());
            let id = existing_id.map(str::to_owned).unwrap_or_else(|| {
                let id = format!("custom-{next_id}");
                next_id += 1;
                id
            });
            let card = Card::with_details(&id, &entry.word, Source::Custom, entry.details)?;
            if let Some(&index) = known.get(card.normalized_word()) {
                cards[index] = card;
            } else {
                known.insert(card.normalized_word().to_owned(), cards.len());
                cards.push(card);
            }
        }
        if cards.len() > MAX_CARDS {
            return Err(ApiError(
                "TOO_MANY_CARDS",
                "Достигнут лимит карточек комнаты",
            ));
        }
        if let Some(game) = self.session.game().filter(|game| {
            matches!(game.phase(), Phase::BetweenCircles) || game.pending_settings().is_some()
        }) {
            let settings = game
                .pending_settings()
                .unwrap_or_else(|| game.settings())
                .clone();
            self.session.command(
                actor,
                game.id(),
                Command::SetPendingSettings {
                    settings,
                    candidates: self.candidates(&cards),
                },
                now,
                &mut self.rng,
            )?;
        }
        self.cards = cards;
        self.next_card = next_id;
        Ok(())
    }

    fn leave(&mut self, player: PlayerId, now: Instant) {
        if self.session.remove_lobby_player(player, player).is_ok() {
            self.peers.remove(&player);
        } else if let Some(member) = self.peers.get_mut(&player) {
            // Закрываем очередь после отправки ack. Токен остаётся действительным.
            member.link = None;
            member.disconnected_at = Some(now);
            let _ = self.session.set_online(player, false, now);
        }
        self.refresh_idle(now);
    }

    fn require_teacher(&self, actor: PlayerId) -> Result<()> {
        if actor != self.session.teacher() {
            return Err(UNAUTHORIZED);
        }
        Ok(())
    }

    fn check_settings_game(&self, id: Option<&str>) -> Result<()> {
        match (self.session.game(), id) {
            (None, None) => Ok(()),
            (Some(game), Some(id)) if game.id() == protocol::game(id)? => Ok(()),
            _ => Err(domain::Error::WrongGame.into()),
        }
    }

    fn lobby_teacher(&self, actor: PlayerId) -> Result<()> {
        self.require_teacher(actor)?;
        if self.session.game().is_some() {
            return Err(PHASE);
        }
        Ok(())
    }
}

fn validate_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if !(1..=40).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(domain::Error::InvalidName.into());
    }
    Ok(name)
}

fn closed(reason: &str) -> Value {
    json!({"v": 1, "type": "session_closed", "payload": {"reason": reason}})
}
