//! Серверные правила игры без привязки к транспорту и системному времени.

mod game;
mod hat;
mod pairing;
mod round;
mod session;
mod settings;

pub use game::{Command, FinishReason, Game, Phase, Standing, TimerKind};
pub use hat::{eligible_card_count, normalize_word, Card};
pub use pairing::{CircleCount, Pair, Rotation};
pub use round::{Attempt, AttemptId, EndReason, PauseReason, RoundAction, RoundId, RoundRecord};
pub use session::{Player, Session, StartGame};
pub use settings::Settings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GameId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Forbidden,
    UnknownPlayer,
    DuplicatePlayer,
    InvalidName,
    TooFewPlayers,
    InvalidCircleCount,
    InvalidSettings,
    InvalidCard,
    WrongPhase,
    WrongGame,
    WrongRound,
    WrongAttempt,
    StaleReview,
    PairOffline,
    PairOnline,
    DeadlineElapsed,
    EmptyHat,
    SmallerHat { available: usize, target: usize },
}
