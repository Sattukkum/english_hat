use std::time::Instant;

use super::{Card, Pair};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoundId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttemptId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseReason {
    Teacher,
    Disconnected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    Timeout,
    Failure,
    HatEmpty,
    TeacherStop,
    Cancelled,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundAction {
    Ready,
    Guess(AttemptId),
    Fail(AttemptId),
    Pause,
    Resume,
    Cancel,
    SkipUnavailable,
    Edit { attempt: AttemptId, guessed: bool },
    Confirm { expected_version: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub id: AttemptId,
    pub card: Card,
    pub exposed_at: Instant,
    pub guessed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundRecord {
    pub id: RoundId,
    pub pair: Pair,
    pub circle: usize,
    pub round: usize,
    pub reason: EndReason,
    pub attempts: Vec<Attempt>,
    pub points: usize,
}

pub(super) struct Round {
    pub id: RoundId,
    pub attempts: Vec<Attempt>,
}

impl Round {
    pub(super) fn new(id: u64) -> Self {
        Self {
            id: RoundId(id),
            attempts: Vec::new(),
        }
    }
}
