use std::time::{Duration, Instant};

use rand::Rng;

use crate::vocabulary::WordOptions;

use super::{
    hat::Hat, round::Round, Attempt, AttemptId, Card, EndReason, Error, GameId, Pair, PauseReason,
    PlayerId, Rotation, RoundAction, RoundId, RoundRecord, Settings,
};

const COUNTDOWN: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerKind {
    Countdown,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinishReason {
    ScheduleComplete,
    TeacherStopped,
    HatEmpty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    AwaitingReady,
    Countdown {
        deadline: Instant,
    },
    Active {
        deadline: Instant,
    },
    Paused {
        timer: TimerKind,
        remaining: Duration,
        reason: PauseReason,
    },
    Review {
        reason: EndReason,
        version: u64,
    },
    BetweenCircles,
    HatExhausted {
        between_circles: bool,
    },
    Finished {
        reason: FinishReason,
        incomplete_circle: bool,
    },
}

#[derive(Debug)]
pub enum Command {
    Round {
        id: RoundId,
        action: RoundAction,
    },
    SetPendingSettings {
        settings: Settings,
        candidates: Vec<Card>,
    },
    StartNextCircle {
        allow_smaller_hat: bool,
    },
    RefillHat {
        candidates: Vec<Card>,
        allow_smaller_hat: bool,
        words: Option<WordOptions>,
    },
    Finish,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    pub player: PlayerId,
    pub rank: usize,
    pub points: usize,
    pub rounds_played: usize,
}

pub(super) struct Actor {
    pub id: PlayerId,
    pub teacher: bool,
    pub pair_online: bool,
}

pub struct Game {
    id: GameId,
    rotation: Rotation,
    circle: usize,
    position: usize,
    pair: Pair,
    round: Round,
    next_attempt: u64,
    phase: Phase,
    settings: Settings,
    pending: Option<(Settings, Vec<Card>)>,
    hat: Hat,
    records: Vec<RoundRecord>,
    finish_after_review: bool,
}

impl Game {
    pub(super) fn new(
        id: GameId,
        rotation: Rotation,
        settings: Settings,
        candidates: &[Card],
        allow_smaller_hat: bool,
        rng: &mut impl Rng,
    ) -> Result<Self, Error> {
        settings.validate()?;
        let pair = rotation.pair(0, 0).ok_or(Error::TooFewPlayers)?;
        let mut hat = Hat::default();
        hat.rebuild(candidates, &settings, allow_smaller_hat, rng)?;
        Ok(Self {
            id,
            rotation,
            circle: 0,
            position: 0,
            pair,
            round: Round::new(1),
            next_attempt: 1,
            phase: Phase::AwaitingReady,
            settings,
            pending: None,
            hat,
            records: Vec::new(),
            finish_after_review: false,
        })
    }

    pub fn id(&self) -> GameId {
        self.id
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn round_id(&self) -> RoundId {
        self.round.id
    }

    pub fn position(&self) -> (usize, usize) {
        (self.circle, self.position)
    }

    pub fn pair(&self) -> Pair {
        self.pair
    }

    pub fn players(&self) -> &[PlayerId] {
        self.rotation.players()
    }

    pub fn circle_count(&self) -> usize {
        self.rotation.circles()
    }

    pub fn shown_count(&self) -> usize {
        self.round.attempts.len()
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn pending_settings(&self) -> Option<&Settings> {
        self.pending.as_ref().map(|(settings, _)| settings)
    }

    pub fn eligible_count(&self, candidates: &[Card], options: &WordOptions) -> usize {
        self.hat.eligible_count(candidates, options)
    }

    pub fn cards_available(&self) -> usize {
        self.hat.available_count()
    }

    pub fn provisional_points(&self) -> usize {
        self.round
            .attempts
            .iter()
            .filter(|attempt| attempt.guessed)
            .count()
    }

    pub fn standings(&self) -> Vec<Standing> {
        let mut standings: Vec<_> = self
            .players()
            .iter()
            .map(|&player| {
                let played = self.records.iter().filter(|record| {
                    record.pair.includes(player)
                        && !matches!(record.reason, EndReason::Cancelled | EndReason::Unavailable)
                });
                let (points, rounds_played) = played.fold((0, 0), |(points, rounds), record| {
                    (points + record.points, rounds + 1)
                });
                Standing {
                    player,
                    rank: 0,
                    points,
                    rounds_played,
                }
            })
            .collect();
        standings.sort_by_key(|standing| std::cmp::Reverse(standing.points));
        let mut previous = None;
        let mut rank = 0;
        for (index, standing) in standings.iter_mut().enumerate() {
            if previous != Some(standing.points) {
                rank = index + 1;
                previous = Some(standing.points);
            }
            standing.rank = rank;
        }
        standings
    }

    pub(super) fn current_attempt(&self) -> Option<&Attempt> {
        if matches!(
            self.phase,
            Phase::Active { .. }
                | Phase::Paused {
                    timer: TimerKind::Active,
                    ..
                }
        ) {
            return self.round.attempts.last();
        }
        None
    }

    pub(super) fn review_attempts(&self) -> Option<&[Attempt]> {
        matches!(self.phase, Phase::Review { .. }).then_some(self.round.attempts.as_slice())
    }

    pub(super) fn report(&self) -> Option<&[RoundRecord]> {
        matches!(self.phase, Phase::Finished { .. }).then_some(self.records.as_slice())
    }

    pub(super) fn advance_time(&mut self, now: Instant) -> bool {
        match self.phase {
            Phase::Countdown { deadline } if now >= deadline => {
                self.phase = Phase::Active {
                    deadline: now + self.settings.round_duration,
                };
                self.issue(now);
            }
            Phase::Active { deadline } if now >= deadline => self.review(EndReason::Timeout),
            _ => return false,
        }
        true
    }

    pub(super) fn player_disconnected(&mut self, player: PlayerId, now: Instant) {
        let active_pair = self.pair.includes(player);
        if !active_pair || !matches!(self.phase, Phase::Countdown { .. }) {
            self.advance_time(now);
        }
        if active_pair {
            self.pause(now, PauseReason::Disconnected);
        }
    }

    pub(super) fn apply(
        &mut self,
        actor: Actor,
        command: Command,
        now: Instant,
        rng: &mut impl Rng,
    ) -> Result<(), Error> {
        if !actor.teacher && !matches!(command, Command::Round { .. }) {
            return Err(Error::Forbidden);
        }
        if !matches!(
            (&command, self.phase),
            (Command::Finish, Phase::Countdown { .. })
        ) {
            self.advance_time(now);
        }
        match command {
            Command::Round { id, action } => {
                if id != self.round.id {
                    return Err(Error::WrongRound);
                }
                self.apply_round(actor, action, now, rng)?;
            }
            Command::SetPendingSettings {
                settings,
                candidates,
            } => {
                if matches!(self.phase, Phase::Finished { .. }) {
                    return Err(Error::WrongPhase);
                }
                settings.validate()?;
                self.pending = Some((settings, candidates));
            }
            Command::StartNextCircle { allow_smaller_hat } => {
                if self.phase != Phase::BetweenCircles
                    && !(self.phase
                        == (Phase::HatExhausted {
                            between_circles: true,
                        })
                        && self.pending.is_some())
                {
                    return Err(Error::WrongPhase);
                }
                if let Some((settings, cards)) = &self.pending {
                    self.hat.rebuild(cards, settings, allow_smaller_hat, rng)?;
                    self.settings = settings.clone();
                    self.pending = None;
                }
                self.phase = Phase::AwaitingReady;
            }
            Command::RefillHat {
                candidates,
                allow_smaller_hat,
                words,
            } => {
                let Phase::HatExhausted { between_circles } = self.phase else {
                    return Err(Error::WrongPhase);
                };
                let mut settings = self.settings.clone();
                if let Some(words) = words {
                    if words.mode != settings.words.mode || !words.valid() {
                        return Err(Error::InvalidSettings);
                    }
                    settings.words = words;
                }
                self.hat
                    .rebuild(&candidates, &settings, allow_smaller_hat, rng)?;
                self.settings = settings;
                self.phase = if between_circles {
                    Phase::BetweenCircles
                } else {
                    Phase::AwaitingReady
                };
            }
            Command::Finish => self.request_finish()?,
        }
        Ok(())
    }

    fn apply_round(
        &mut self,
        actor: Actor,
        action: RoundAction,
        now: Instant,
        rng: &mut impl Rng,
    ) -> Result<(), Error> {
        let explainer = actor.id == self.pair.explainer;
        let teacher_observer = actor.teacher && !self.players().contains(&actor.id);
        let allowed = match action {
            RoundAction::Ready | RoundAction::Guess(_) | RoundAction::Fail(_) => explainer,
            RoundAction::Pause
            | RoundAction::Resume
            | RoundAction::Cancel
            | RoundAction::SkipUnavailable => actor.teacher,
            RoundAction::Edit { .. } => explainer || teacher_observer,
            RoundAction::Confirm { .. } => explainer || actor.teacher,
        };
        if !allowed {
            return Err(Error::Forbidden);
        }

        match action {
            RoundAction::Ready if self.phase == Phase::AwaitingReady => {
                if !actor.pair_online {
                    return Err(Error::PairOffline);
                }
                self.phase = Phase::Countdown {
                    deadline: now + COUNTDOWN,
                };
            }
            RoundAction::Guess(_) | RoundAction::Fail(_)
                if matches!(
                    self.phase,
                    Phase::Review {
                        reason: EndReason::Timeout,
                        ..
                    }
                ) =>
            {
                return Err(Error::DeadlineElapsed);
            }
            RoundAction::Guess(id) | RoundAction::Fail(id)
                if matches!(self.phase, Phase::Active { .. }) =>
            {
                let attempt = self
                    .round
                    .attempts
                    .last_mut()
                    .filter(|attempt| attempt.id == id)
                    .ok_or(Error::WrongAttempt)?;
                if matches!(action, RoundAction::Guess(_)) {
                    attempt.guessed = true;
                    self.issue(now);
                } else {
                    self.review(EndReason::Failure);
                }
            }
            RoundAction::Pause if self.pause(now, PauseReason::Teacher) => {}
            RoundAction::Resume => {
                let Phase::Paused {
                    timer, remaining, ..
                } = self.phase
                else {
                    return Err(Error::WrongPhase);
                };
                if !actor.pair_online {
                    return Err(Error::PairOffline);
                }
                let deadline = now + remaining;
                self.phase = match timer {
                    TimerKind::Countdown => Phase::Countdown { deadline },
                    TimerKind::Active => Phase::Active { deadline },
                };
            }
            RoundAction::Cancel
                if matches!(self.phase, Phase::Paused { .. } | Phase::AwaitingReady) =>
            {
                if !self.round.attempts.is_empty() {
                    for attempt in &self.round.attempts {
                        self.hat.return_card(attempt.card.clone(), rng);
                    }
                    self.record(EndReason::Cancelled, 0);
                }
                self.round = Round::new(self.round.id.0 + 1);
                self.phase = Phase::AwaitingReady;
            }
            RoundAction::SkipUnavailable if self.phase == Phase::AwaitingReady => {
                if actor.pair_online {
                    return Err(Error::PairOnline);
                }
                self.complete_round(EndReason::Unavailable, rng);
            }
            RoundAction::Edit { attempt, guessed } => {
                let Phase::Review { reason, version } = self.phase else {
                    return Err(Error::WrongPhase);
                };
                let attempt = self
                    .round
                    .attempts
                    .iter_mut()
                    .find(|item| item.id == attempt)
                    .ok_or(Error::WrongAttempt)?;
                attempt.guessed = guessed;
                self.phase = Phase::Review {
                    reason,
                    version: version + 1,
                };
            }
            RoundAction::Confirm { expected_version } => {
                let Phase::Review { reason, version } = self.phase else {
                    return Err(Error::WrongPhase);
                };
                if version != expected_version {
                    return Err(Error::StaleReview);
                }
                self.complete_round(reason, rng);
            }
            _ => return Err(Error::WrongPhase),
        }
        Ok(())
    }

    fn issue(&mut self, now: Instant) {
        if let Some(card) = self.hat.draw(&self.settings) {
            self.round.attempts.push(Attempt {
                id: AttemptId(self.next_attempt),
                card,
                exposed_at: now,
                guessed: false,
            });
            self.next_attempt += 1;
        } else {
            self.review(EndReason::HatEmpty);
        }
    }

    fn review(&mut self, reason: EndReason) {
        self.phase = Phase::Review { reason, version: 0 };
    }

    fn pause(&mut self, now: Instant, reason: PauseReason) -> bool {
        let (timer, deadline) = match self.phase {
            Phase::Countdown { deadline } => (TimerKind::Countdown, deadline),
            Phase::Active { deadline } => (TimerKind::Active, deadline),
            _ => return false,
        };
        self.phase = Phase::Paused {
            timer,
            remaining: deadline.saturating_duration_since(now),
            reason,
        };
        true
    }

    fn request_finish(&mut self) -> Result<(), Error> {
        match self.phase {
            Phase::Finished { .. } => return Err(Error::WrongPhase),
            Phase::Review { .. } => self.finish_after_review = true,
            Phase::Active { .. }
            | Phase::Paused {
                timer: TimerKind::Active,
                ..
            } => {
                self.finish_after_review = true;
                self.review(EndReason::TeacherStop);
            }
            _ => self.finish(FinishReason::TeacherStopped, self.position != 0),
        }
        Ok(())
    }

    fn complete_round(&mut self, reason: EndReason, rng: &mut impl Rng) {
        let points = self.provisional_points();
        for attempt in &self.round.attempts {
            if attempt.guessed || !self.settings.return_unanswered {
                self.hat.remove(&attempt.card);
            } else {
                self.hat.return_card(attempt.card.clone(), rng);
            }
        }
        self.record(reason, points);

        let next_position = self.position + 1;
        let between_circles = next_position == self.players().len();
        let next = if between_circles {
            (self.circle + 1, 0)
        } else {
            (self.circle, next_position)
        };
        let next_pair = self.rotation.pair(next.0, next.1);
        let available = self.hat.ensure_available(&self.settings);
        if self.finish_after_review {
            self.finish(FinishReason::TeacherStopped, !between_circles);
        } else if let Some(pair) = next_pair {
            if !self.settings.refill && (!available || reason == EndReason::HatEmpty) {
                self.finish(FinishReason::HatEmpty, !between_circles);
            } else {
                (self.circle, self.position) = next;
                self.pair = pair;
                self.round = Round::new(self.round.id.0 + 1);
                self.phase = if !available {
                    Phase::HatExhausted { between_circles }
                } else if between_circles {
                    Phase::BetweenCircles
                } else {
                    Phase::AwaitingReady
                };
            }
        } else {
            self.finish(FinishReason::ScheduleComplete, false);
        }
    }

    fn record(&mut self, reason: EndReason, points: usize) {
        self.records.push(RoundRecord {
            id: self.round.id,
            pair: self.pair,
            circle: self.circle,
            round: self.position,
            reason,
            attempts: std::mem::take(&mut self.round.attempts),
            points,
        });
    }

    fn finish(&mut self, reason: FinishReason, incomplete_circle: bool) {
        self.pending = None;
        self.phase = Phase::Finished {
            reason,
            incomplete_circle,
        };
    }
}
