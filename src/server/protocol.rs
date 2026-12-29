use std::time::Duration;

use english_hat::domain::{self, CircleCount, Settings};
use english_hat::vocabulary::{CardDetails, Level, Mode, Source, Topic, WordOptions};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Copy)]
pub(super) struct ApiError(pub(super) &'static str, pub(super) &'static str);
pub(super) type Result<T> = std::result::Result<T, ApiError>;

pub(super) const INVALID: ApiError = ApiError("INVALID_MESSAGE", "Некорректное сообщение");
pub(super) const UNAUTHORIZED: ApiError =
    ApiError("UNAUTHORIZED", "Действие недоступно для этой роли");
pub(super) const PHASE: ApiError = ApiError("INVALID_PHASE", "Действие недоступно на этом этапе");
pub(super) const BUSY: ApiError =
    ApiError("RATE_LIMITED", "Слишком много запросов. Повторите позже");
pub(super) const INTERNAL: ApiError = ApiError("INTERNAL_ERROR", "Сервер не смог выполнить запрос");
pub(super) const NOT_FOUND: ApiError = ApiError("SESSION_NOT_FOUND", "Комната не найдена");
pub(super) const RECOVERY: ApiError =
    ApiError("RECOVERY_FAILED", "Не удалось восстановить подключение");

impl ApiError {
    pub(super) fn event(self, request: Option<&str>, revision: Option<u64>) -> Value {
        let mut event = json!({"v": 1, "type": "error", "code": self.0, "message": self.1});
        if let Some(request) = request {
            event["request_id"] = json!(request);
        }
        if let Some(revision) = revision {
            event["current_revision"] = json!(revision);
        }
        event
    }
}

impl From<domain::Error> for ApiError {
    fn from(error: domain::Error) -> Self {
        use domain::Error::*;
        match error {
            Forbidden => UNAUTHORIZED,
            WrongPhase => PHASE,
            UnknownPlayer => Self("PARTICIPANT_NOT_FOUND", "Участник не найден"),
            DuplicatePlayer => Self("INVALID_ORDER", "Участник указан повторно"),
            InvalidName => Self("INVALID_NAME", "Укажите имя от 1 до 40 символов"),
            TooFewPlayers => Self("NOT_ENOUGH_PLAYERS", "Нужно минимум два активных игрока"),
            InvalidSettings | InvalidCircleCount => {
                Self("INVALID_SETTINGS", "Проверьте параметры партии")
            }
            InvalidCard => Self("INVALID_CARD", "Проверьте список карточек"),
            WrongGame => Self("STALE_GAME", "Партия уже изменилась"),
            WrongRound => Self("STALE_ROUND", "Раунд уже изменился"),
            WrongAttempt => Self("STALE_ATTEMPT", "Эта карточка уже обработана"),
            StaleReview => Self("STALE_REVIEW", "Результаты раунда были изменены"),
            PairOffline => Self("PAIR_OFFLINE", "Один из игроков не подключён"),
            PairOnline => Self("PAIR_ONLINE", "Оба игрока подключены"),
            DeadlineElapsed => Self("TIMER_EXPIRED", "Время раунда истекло"),
            EmptyHat => Self("NO_ELIGIBLE_WORDS", "Нет подходящих карточек"),
            SmallerHat { .. } => Self("SMALLER_HAT", "Подтвердите старт с меньшим числом карточек"),
        }
    }
}

#[derive(Deserialize)]
pub(super) struct Envelope {
    v: u8,
    pub(super) request_id: Option<String>,
    #[serde(flatten)]
    body: Value,
}

impl Envelope {
    pub(super) fn decode(mut self) -> Result<Request> {
        if self.v != 1 {
            return Err(ApiError(
                "UNSUPPORTED_VERSION",
                "Версия протокола не поддерживается",
            ));
        }
        let object = self.body.as_object_mut().ok_or(INVALID)?;
        object.entry("payload").or_insert_with(|| json!({}));
        let fingerprint = super::auth::digest(self.body.to_string().as_bytes());
        let body: Input = serde_json::from_value(self.body).map_err(|_| INVALID)?;
        let read_only = matches!(
            body,
            Input::Ping(_) | Input::Sync(_) | Input::GetReport(_) | Input::GetReview(_)
        );
        if !read_only && self.request_id.is_none() {
            return Err(INVALID);
        }
        Ok(Request {
            id: self.request_id,
            fingerprint,
            body,
        })
    }
}

pub(super) struct Request {
    pub(super) id: Option<String>,
    pub(super) fingerprint: [u8; 32],
    pub(super) body: Input,
}

#[derive(Deserialize)]
#[serde(tag = "type", content = "payload", rename_all = "snake_case")]
pub(super) enum Input {
    CreateSession(Name),
    JoinSession(Join),
    ResumeSession(Resume),
    Sync(#[serde(default)] Empty),
    LeaveSession(#[serde(default)] Empty),
    Ping(Ping),
    SetTeacherParticipation(Participation),
    ReorderPlayers(Order),
    ShufflePlayers(#[serde(default)] Empty),
    RemoveMember(Target),
    TransferTeacher(Target),
    ClaimTeacher(#[serde(default)] Empty),
    UpdateSettings(Update),
    UpsertCustomCards(Upsert),
    StartGame(Start),
    Ready(RoundKey),
    WordGuessed(AttemptKey),
    RoundFailed(AttemptKey),
    PauseRound(RoundKey),
    ResumeRound(RoundKey),
    CancelRound(RoundKey),
    SkipUnavailableRound(Skip),
    EditAttempt(Edit),
    ConfirmRound(Confirm),
    StartNextCircle(Next),
    RefillHat(Refill),
    FinishGame(GameKey),
    ReturnToLobby(GameKey),
    GetReview(ReviewPage),
    GetReport(ReportPage),
}

#[derive(Deserialize, Default)]
pub(super) struct Empty {}

#[derive(Deserialize)]
pub(super) struct Name {
    pub(super) name: String,
}
#[derive(Deserialize)]
pub(super) struct Join {
    pub(super) code: String,
    pub(super) name: String,
}
#[derive(Deserialize)]
pub(super) struct Resume {
    pub(super) session_id: String,
    pub(super) participant_id: String,
    pub(super) recovery_token: String,
}
#[derive(Deserialize)]
pub(super) struct Ping {
    pub(super) client_time_ms: u64,
}
#[derive(Deserialize)]
pub(super) struct Participation {
    pub(super) participate: bool,
}
#[derive(Deserialize)]
pub(super) struct Order {
    pub(super) ordered_ids: Vec<String>,
}
#[derive(Deserialize)]
pub(super) struct Target {
    pub(super) target_id: String,
}
#[derive(Deserialize)]
pub(super) struct Update {
    pub(super) game_id: Option<String>,
    pub(super) settings: SettingsInput,
}
#[derive(Deserialize)]
pub(super) struct Upsert {
    pub(super) game_id: Option<String>,
    pub(super) cards: Vec<CardInput>,
    pub(super) replace: bool,
}
#[derive(Deserialize)]
pub(super) struct CardInput {
    pub(super) word: String,
    #[serde(flatten)]
    pub(super) details: CardDetails,
}
#[derive(Deserialize)]
pub(super) struct Start {
    pub(super) allow_smaller_hat: bool,
}
#[derive(Deserialize)]
pub(super) struct GameKey {
    pub(super) game_id: String,
}
#[derive(Deserialize)]
pub(super) struct RoundKey {
    pub(super) game_id: String,
    pub(super) round_id: String,
}
#[derive(Deserialize)]
pub(super) struct AttemptKey {
    #[serde(flatten)]
    pub(super) round: RoundKey,
    pub(super) attempt_id: String,
}
#[derive(Deserialize)]
pub(super) struct Skip {
    #[serde(flatten)]
    pub(super) round: RoundKey,
    pub(super) reason: String,
}
#[derive(Deserialize)]
pub(super) struct Edit {
    #[serde(flatten)]
    pub(super) attempt: AttemptKey,
    pub(super) guessed: bool,
}
#[derive(Deserialize)]
pub(super) struct Confirm {
    #[serde(flatten)]
    pub(super) round: RoundKey,
    pub(super) expected_review_version: u64,
}
#[derive(Deserialize)]
pub(super) struct Next {
    pub(super) game_id: String,
    pub(super) allow_smaller_hat: bool,
}
#[derive(Deserialize)]
pub(super) struct Refill {
    #[serde(flatten)]
    pub(super) next: Next,
    pub(super) settings: Option<RefillSettings>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RefillSettings {
    pub(super) source: Source,
    pub(super) levels: Vec<Level>,
    pub(super) include_unleveled: bool,
    pub(super) topics: Vec<Topic>,
}

impl RefillSettings {
    pub(super) fn words(self, mode: Mode) -> WordOptions {
        WordOptions {
            mode,
            source: self.source,
            levels: self.levels,
            include_unleveled: self.include_unleveled,
            topics: self.topics,
        }
    }
}
#[derive(Deserialize)]
pub(super) struct ReviewPage {
    #[serde(flatten)]
    pub(super) round: RoundKey,
    pub(super) offset: usize,
}
#[derive(Deserialize)]
pub(super) struct ReportPage {
    pub(super) game_id: String,
    pub(super) offset: usize,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AllPairs {
    AllPairs,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(untagged)]
pub(super) enum Circles {
    Fixed(usize),
    All(AllPairs),
}

impl From<Circles> for CircleCount {
    fn from(value: Circles) -> Self {
        match value {
            Circles::Fixed(count) => CircleCount::Fixed(count),
            Circles::All(_) => CircleCount::AllPairs,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SettingsInput {
    pub(super) duration_sec: u64,
    pub(super) hat_size: usize,
    pub(super) return_unmatched: bool,
    pub(super) refill_on_empty: bool,
    pub(super) circles: Option<Circles>,
    mode: Option<Mode>,
    source: Option<Source>,
    levels: Option<Vec<Level>>,
    include_unleveled: Option<bool>,
    topics: Option<Vec<Topic>>,
}

impl SettingsInput {
    pub(super) fn domain(self, current: &WordOptions) -> Result<Settings> {
        let words = WordOptions {
            mode: self.mode.unwrap_or(current.mode),
            source: self.source.unwrap_or(current.source),
            levels: self.levels.unwrap_or_else(|| current.levels.clone()),
            include_unleveled: self.include_unleveled.unwrap_or_else(|| {
                self.source.map_or(current.include_unleveled, |source| {
                    if source == current.source {
                        current.include_unleveled
                    } else {
                        source == Source::Custom
                    }
                })
            }),
            topics: self.topics.unwrap_or_else(|| current.topics.clone()),
        };
        if !(15..=120).contains(&self.duration_sec)
            || !(10..=300).contains(&self.hat_size)
            || matches!(self.circles, Some(Circles::Fixed(0 | 20..)))
            || !words.valid()
        {
            return Err(domain::Error::InvalidSettings.into());
        }
        Ok(Settings {
            round_duration: Duration::from_secs(self.duration_sec),
            hat_size: self.hat_size,
            return_unanswered: self.return_unmatched,
            refill: self.refill_on_empty,
            words,
        })
    }
}

pub(super) fn settings_json(settings: &Settings, circles: CircleCount) -> Value {
    let circles = match circles {
        CircleCount::AllPairs => json!("all_pairs"),
        CircleCount::Fixed(count) => json!(count),
    };
    json!({
        "duration_sec": settings.round_duration.as_secs(),
        "hat_size": settings.hat_size,
        "return_unmatched": settings.return_unanswered,
        "refill_on_empty": settings.refill,
        "circles": circles,
        "mode": settings.words.mode,
        "source": settings.words.source,
        "levels": settings.words.levels,
        "include_unleveled": settings.words.include_unleveled,
        "topics": settings.words.topics
    })
}

pub(super) fn parse_id(prefix: &str, value: &str, error: ApiError) -> Result<u64> {
    let number = value.strip_prefix(prefix).ok_or(error)?;
    let id: u64 = number.parse().map_err(|_| error)?;
    if number != id.to_string() {
        return Err(error);
    }
    Ok(id)
}

pub(super) fn person(value: &str) -> Result<domain::PlayerId> {
    parse_id(
        "p-",
        value,
        ApiError("PARTICIPANT_NOT_FOUND", "Участник не найден"),
    )
    .map(domain::PlayerId)
}
pub(super) fn game(value: &str) -> Result<domain::GameId> {
    parse_id("g-", value, domain::Error::WrongGame.into()).map(domain::GameId)
}
pub(super) fn round(value: &str) -> Result<domain::RoundId> {
    parse_id("r-", value, domain::Error::WrongRound.into()).map(domain::RoundId)
}
pub(super) fn attempt(value: &str) -> Result<domain::AttemptId> {
    parse_id("a-", value, domain::Error::WrongAttempt.into()).map(domain::AttemptId)
}
