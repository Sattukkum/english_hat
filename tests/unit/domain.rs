use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use rand::{rngs::StdRng, SeedableRng};

use crate::domain::{
    AttemptId, Card, CircleCount, Command, EndReason, Error, FinishReason, Game, GameId,
    PauseReason, Phase, PlayerId, Rotation, RoundAction, RoundId, Session, Settings, StartGame,
    TimerKind,
};

const TEACHER: PlayerId = PlayerId(0);

fn seconds(value: u64) -> Duration {
    Duration::from_secs(value)
}

fn words(count: usize) -> Vec<Card> {
    (0..count)
        .map(|index| Card::new(&format!("id-{index}"), &format!("word-{index}")).unwrap())
        .collect()
}

fn settings() -> Settings {
    Settings {
        hat_size: 10,
        ..Settings::default()
    }
}

struct GameTest {
    session: Session,
    id: GameId,
    now: Instant,
    rng: StdRng,
}

impl GameTest {
    fn new(students: u64, teacher_plays: bool, settings: Settings, candidates: Vec<Card>) -> Self {
        let mut session = Session::new(TEACHER, "Teacher").unwrap();
        for id in 1..=students {
            session.join(PlayerId(id), &format!("Player {id}")).unwrap();
        }
        let mut rng = StdRng::seed_from_u64(9);
        let id = session
            .start(
                TEACHER,
                StartGame {
                    teacher_plays,
                    circles: CircleCount::AllPairs,
                    settings,
                    candidates,
                    allow_smaller_hat: true,
                },
                &mut rng,
            )
            .unwrap();
        Self {
            session,
            id,
            now: Instant::now(),
            rng,
        }
    }

    fn game(&self) -> &Game {
        self.session.game().unwrap()
    }

    fn command(&mut self, player: PlayerId, command: Command) -> Result<(), Error> {
        self.session
            .command(player, self.id, command, self.now, &mut self.rng)
    }

    fn round(&mut self, player: PlayerId, action: RoundAction) -> Result<(), Error> {
        self.command(
            player,
            Command::Round {
                id: self.game().round_id(),
                action,
            },
        )
    }

    fn start_round(&mut self) -> AttemptId {
        let explainer = self.game().pair().explainer;
        self.round(explainer, RoundAction::Ready).unwrap();
        self.now += seconds(3);
        assert!(self.session.advance_time(self.now));
        self.session.current_attempt(explainer).unwrap().id
    }

    fn confirm(&mut self, version: u64) {
        self.round(
            TEACHER,
            RoundAction::Confirm {
                expected_version: version,
            },
        )
        .unwrap();
    }

    fn set_online(&mut self, player: PlayerId, online: bool) {
        self.session.set_online(player, online, self.now).unwrap();
    }
}

#[test]
fn rotation_covers_each_directed_pair_once_for_even_and_odd_groups() {
    for count in 2..=9 {
        let players: Vec<_> = (0..count).map(PlayerId).collect();
        let rotation = Rotation::new(players.clone(), CircleCount::AllPairs).unwrap();
        let mut all_pairs = HashSet::new();
        assert_eq!(rotation.circles(), count as usize - 1);
        for circle in 0..rotation.circles() {
            let mut explainers = HashSet::new();
            let mut guessers = HashSet::new();
            for round in 0..players.len() {
                let pair = rotation.pair(circle, round).unwrap();
                assert_eq!(pair.explainer, players[round]);
                assert_eq!(pair.guesser, players[(round + circle + 1) % players.len()]);
                assert_ne!(pair.explainer, pair.guesser);
                assert!(explainers.insert(pair.explainer));
                assert!(guessers.insert(pair.guesser));
                assert!(all_pairs.insert(pair));
            }
            assert_eq!(rotation.pair(circle, players.len()), None);
        }
        assert_eq!(rotation.pair(rotation.circles(), 0), None);
        assert_eq!(all_pairs.len(), players.len() * (players.len() - 1));
    }
    assert!(matches!(
        Rotation::new(vec![TEACHER], CircleCount::AllPairs),
        Err(Error::TooFewPlayers)
    ));
    assert!(matches!(
        Rotation::new(vec![TEACHER; 2], CircleCount::AllPairs),
        Err(Error::DuplicatePlayer)
    ));
    for invalid in [0, 2] {
        assert!(matches!(
            Rotation::new(vec![TEACHER, PlayerId(1)], CircleCount::Fixed(invalid)),
            Err(Error::InvalidCircleCount)
        ));
    }
}

#[test]
fn entire_game_reaches_the_final_after_all_scheduled_pairs() {
    for count in [2, 5] {
        let mut state = GameTest::new(count, false, settings(), words(64));
        let mut pairs = HashSet::new();
        for circle in 0..count as usize - 1 {
            for round in 0..count as usize {
                assert_eq!(state.game().position(), (circle, round));
                let pair = state.game().pair();
                assert!(pairs.insert(pair));
                let first = state.start_round();
                state
                    .round(pair.explainer, RoundAction::Guess(first))
                    .unwrap();
                let next = state.session.current_attempt(pair.explainer).unwrap().id;
                assert_eq!(
                    state.round(pair.explainer, RoundAction::Guess(first)),
                    Err(Error::WrongAttempt)
                );
                state
                    .round(pair.explainer, RoundAction::Fail(next))
                    .unwrap();
                assert_eq!(state.game().provisional_points(), 1);

                let id = state.game().round_id();
                state.confirm(0);
                let standings = state.game().standings();
                let available = state.game().cards_available();
                assert!(state
                    .command(
                        TEACHER,
                        Command::Round {
                            id,
                            action: RoundAction::Confirm {
                                expected_version: 0
                            },
                        }
                    )
                    .is_err());
                assert_eq!(state.game().standings(), standings);
                assert_eq!(state.game().cards_available(), available);
            }
            if circle < count as usize - 2 {
                assert_eq!(state.game().phase(), Phase::BetweenCircles);
                state
                    .command(
                        TEACHER,
                        Command::StartNextCircle {
                            allow_smaller_hat: false,
                        },
                    )
                    .unwrap();
            }
        }

        assert_eq!(
            state.game().phase(),
            Phase::Finished {
                reason: FinishReason::ScheduleComplete,
                incomplete_circle: false,
            }
        );
        let report = state.session.report(PlayerId(1)).unwrap();
        assert_eq!(report.len(), (count * (count - 1)) as usize);
        let guessed_ids: HashSet<_> = report
            .iter()
            .flat_map(|round| {
                round
                    .attempts
                    .iter()
                    .filter(|attempt| attempt.guessed)
                    .map(|attempt| attempt.card.id())
            })
            .collect();
        assert_eq!(guessed_ids.len(), report.len());
        assert!(state.game().standings().iter().all(|standing| {
            standing.points == (2 * (count - 1)) as usize
                && standing.rounds_played == standing.points
                && standing.rank == 1
        }));

        state.session.return_to_lobby(TEACHER, state.id).unwrap();
        let previous = state.id;
        state.id = state
            .session
            .start(
                TEACHER,
                StartGame {
                    teacher_plays: false,
                    circles: CircleCount::AllPairs,
                    settings: settings(),
                    candidates: words(10),
                    allow_smaller_hat: false,
                },
                &mut state.rng,
            )
            .unwrap();
        assert_ne!(state.id, previous);
        assert!(state
            .game()
            .standings()
            .iter()
            .all(|standing| standing.points == 0));
        assert_eq!(
            state.session.command(
                TEACHER,
                previous,
                Command::Finish,
                state.now,
                &mut state.rng
            ),
            Err(Error::WrongGame)
        );
    }
}

#[test]
fn deadline_and_review_version_prevent_late_word_and_stale_confirmation() {
    let mut state = GameTest::new(2, false, settings(), words(12));
    let pair = state.game().pair();
    let attempt = state.start_round();
    state.now += seconds(30);
    assert_eq!(
        state.round(pair.explainer, RoundAction::Guess(attempt)),
        Err(Error::DeadlineElapsed)
    );
    assert_eq!(
        state.game().phase(),
        Phase::Review {
            reason: EndReason::Timeout,
            version: 0
        }
    );
    assert_eq!(
        state.session.review_attempts(pair.explainer).unwrap().len(),
        1
    );
    assert_eq!(state.game().cards_available(), 9);
    assert!(state
        .game()
        .standings()
        .iter()
        .all(|standing| standing.points == 0));
    state
        .round(
            pair.explainer,
            RoundAction::Edit {
                attempt,
                guessed: true,
            },
        )
        .unwrap();
    assert_eq!(
        state.round(
            TEACHER,
            RoundAction::Confirm {
                expected_version: 0
            }
        ),
        Err(Error::StaleReview)
    );
    assert_eq!(state.game().provisional_points(), 1);
    state.confirm(1);
    assert!(state
        .game()
        .standings()
        .iter()
        .all(|standing| standing.points == 1));
}

#[test]
fn roles_control_word_access_and_management_through_teacher_transfer() {
    let mut state = GameTest::new(2, true, settings(), words(10));
    let pair = state.game().pair();
    assert_eq!(pair.explainer, TEACHER);
    let late_player = PlayerId(8);
    state.session.join(late_player, "Late player").unwrap();
    assert_eq!(
        state.round(pair.guesser, RoundAction::Ready),
        Err(Error::Forbidden)
    );
    let first = state.start_round();
    state
        .session
        .transfer_teacher(TEACHER, pair.guesser)
        .unwrap();
    assert!(state.session.current_attempt(pair.guesser).is_none());
    assert!(state.session.current_attempt(late_player).is_none());
    assert!(state.session.report(late_player).is_none());
    assert_eq!(
        state.round(pair.guesser, RoundAction::Guess(first)),
        Err(Error::Forbidden)
    );
    state.round(TEACHER, RoundAction::Fail(first)).unwrap();
    assert!(state.session.review_attempts(pair.guesser).is_none());
    assert_eq!(
        state.round(
            pair.guesser,
            RoundAction::Edit {
                attempt: first,
                guessed: true
            }
        ),
        Err(Error::Forbidden)
    );
    state
        .session
        .transfer_teacher(pair.guesser, late_player)
        .unwrap();
    assert_eq!(
        state.session.review_attempts(late_player).unwrap()[0].id,
        first
    );
    state
        .round(
            late_player,
            RoundAction::Edit {
                attempt: first,
                guessed: true,
            },
        )
        .unwrap();
    state
        .round(
            late_player,
            RoundAction::Confirm {
                expected_version: 1,
            },
        )
        .unwrap();
    assert_eq!(state.game().players(), &[TEACHER, PlayerId(1), PlayerId(2)]);
}

#[test]
fn pauses_preserve_both_clocks_and_resume_requires_both_players_online() {
    let mut state = GameTest::new(3, false, settings(), words(20));
    let pair = state.game().pair();
    state.round(pair.explainer, RoundAction::Ready).unwrap();
    state.now += seconds(1);
    state.round(TEACHER, RoundAction::Pause).unwrap();
    assert_eq!(
        state.game().phase(),
        Phase::Paused {
            timer: TimerKind::Countdown,
            remaining: seconds(2),
            reason: PauseReason::Teacher,
        }
    );
    state.now += seconds(100);
    assert!(!state.session.advance_time(state.now));
    assert!(state.session.current_attempt(pair.explainer).is_none());
    state.round(TEACHER, RoundAction::Resume).unwrap();
    state.now += seconds(2);
    assert!(state.session.advance_time(state.now));
    let attempt = state.session.current_attempt(pair.explainer).unwrap().id;

    state.now += seconds(12);
    state.set_online(PlayerId(3), false);
    assert!(matches!(state.game().phase(), Phase::Active { .. }));
    state.set_online(pair.guesser, false);
    assert_eq!(
        state.game().phase(),
        Phase::Paused {
            timer: TimerKind::Active,
            remaining: seconds(18),
            reason: PauseReason::Disconnected,
        }
    );
    assert_eq!(
        state.session.current_attempt(pair.explainer).unwrap().id,
        attempt
    );
    assert_eq!(
        state.round(pair.explainer, RoundAction::Guess(attempt)),
        Err(Error::WrongPhase)
    );
    assert_eq!(
        state.round(TEACHER, RoundAction::Resume),
        Err(Error::PairOffline)
    );
    state.now += seconds(100);
    state.set_online(pair.guesser, true);
    state.round(TEACHER, RoundAction::Resume).unwrap();
    assert_eq!(
        state.game().phase(),
        Phase::Active {
            deadline: state.now + seconds(18)
        }
    );
}

#[test]
fn cancelling_restores_cards_and_retry_uses_new_round_and_attempt_ids() {
    let mut state = GameTest::new(
        2,
        false,
        Settings {
            return_unanswered: false,
            ..settings()
        },
        words(2),
    );
    let pair = state.game().pair();
    let round = state.game().round_id();
    let first = state.start_round();
    state
        .round(pair.explainer, RoundAction::Guess(first))
        .unwrap();
    state.round(TEACHER, RoundAction::Pause).unwrap();
    state.round(TEACHER, RoundAction::Cancel).unwrap();
    assert_eq!(state.game().phase(), Phase::AwaitingReady);
    assert_eq!(state.game().pair(), pair);
    assert_ne!(state.game().round_id(), round);
    assert_eq!(state.game().cards_available(), 2);
    assert_eq!(state.game().provisional_points(), 0);
    assert!(state
        .game()
        .standings()
        .iter()
        .all(|standing| standing.points == 0));
    let retry = state.start_round();
    assert_ne!(retry, first);
    assert_eq!(
        state.round(pair.explainer, RoundAction::Guess(first)),
        Err(Error::WrongAttempt)
    );
}

#[test]
fn empty_hat_requires_explicit_refill_and_excludes_previously_removed_spelling() {
    let original = Card::new("first", "Café au lait").unwrap();
    let alias = Card::new("alias", "CAFE\u{301}  AU  LAIT").unwrap();
    let mut state = GameTest::new(2, false, settings(), vec![original, alias.clone()]);
    let pair = state.game().pair();
    let first = state.start_round();
    state
        .round(pair.explainer, RoundAction::Guess(first))
        .unwrap();
    assert_eq!(
        state.game().phase(),
        Phase::Review {
            reason: EndReason::HatEmpty,
            version: 0
        }
    );
    assert_eq!(state.session.review_attempts(TEACHER).unwrap().len(), 1);
    state.confirm(0);
    assert_eq!(
        state.game().phase(),
        Phase::HatExhausted {
            between_circles: false
        }
    );
    assert_eq!(
        state.command(
            TEACHER,
            Command::RefillHat {
                words: None,
                candidates: vec![alias.clone()],
                allow_smaller_hat: true,
            }
        ),
        Err(Error::EmptyHat)
    );
    assert_eq!(
        state.command(
            TEACHER,
            Command::RefillHat {
                words: None,
                candidates: vec![alias.clone(), Card::new("new", "Tea").unwrap()],
                allow_smaller_hat: false,
            }
        ),
        Err(Error::SmallerHat {
            available: 1,
            target: 10
        })
    );
    state
        .command(
            TEACHER,
            Command::RefillHat {
                words: None,
                candidates: vec![alias, Card::new("new", "Tea").unwrap()],
                allow_smaller_hat: true,
            },
        )
        .unwrap();
    assert_eq!(state.game().phase(), Phase::AwaitingReady);
    state.start_round();
    assert_eq!(
        state.session.current_attempt(TEACHER).unwrap().card.id(),
        "new"
    );
}

#[test]
fn pending_settings_apply_at_circle_boundary_and_exclude_committed_words() {
    let full_set = words(12);
    let mut state = GameTest::new(3, false, settings(), full_set.clone());
    let next_settings = Settings {
        round_duration: seconds(20),
        return_unanswered: false,
        ..settings()
    };
    let mut removed = HashSet::new();
    for round in 0..3 {
        let pair = state.game().pair();
        let first = state.start_round();
        removed.insert(
            state
                .session
                .current_attempt(TEACHER)
                .unwrap()
                .card
                .id()
                .to_string(),
        );
        if round == 0 {
            state
                .command(
                    TEACHER,
                    Command::SetPendingSettings {
                        settings: next_settings.clone(),
                        candidates: full_set.clone(),
                    },
                )
                .unwrap();
        }
        assert_eq!(state.game().settings(), &settings());
        assert_eq!(state.game().pending_settings(), Some(&next_settings));
        state
            .round(pair.explainer, RoundAction::Guess(first))
            .unwrap();
        let next = state.session.current_attempt(TEACHER).unwrap().id;
        state
            .round(pair.explainer, RoundAction::Fail(next))
            .unwrap();
        state.confirm(0);
    }
    assert_eq!(state.game().phase(), Phase::BetweenCircles);
    let standings = state.game().standings();
    assert_eq!(
        state.command(
            TEACHER,
            Command::StartNextCircle {
                allow_smaller_hat: false
            }
        ),
        Err(Error::SmallerHat {
            available: 9,
            target: 10
        })
    );
    assert_eq!(state.game().pending_settings(), Some(&next_settings));
    state
        .command(
            TEACHER,
            Command::StartNextCircle {
                allow_smaller_hat: true,
            },
        )
        .unwrap();
    assert_eq!(state.game().settings(), &next_settings);
    assert_eq!(state.game().pending_settings(), None);
    assert_eq!(state.game().standings(), standings);

    let pair = state.game().pair();
    let first = state.start_round();
    assert_eq!(
        state.game().phase(),
        Phase::Active {
            deadline: state.now + seconds(20)
        }
    );
    assert!(!removed.contains(state.session.current_attempt(TEACHER).unwrap().card.id()));
    state
        .round(pair.explainer, RoundAction::Fail(first))
        .unwrap();
    state.confirm(0);
    assert_eq!(state.game().cards_available(), 8);
}

#[test]
fn no_refill_finishes_early_and_teacher_stop_requires_review_only_for_exposed_cards() {
    let mut state = GameTest::new(
        2,
        false,
        Settings {
            refill: false,
            ..settings()
        },
        words(1),
    );
    let attempt = state.start_round();
    state
        .round(state.game().pair().explainer, RoundAction::Guess(attempt))
        .unwrap();
    state.confirm(0);
    assert_eq!(
        state.game().phase(),
        Phase::Finished {
            reason: FinishReason::HatEmpty,
            incomplete_circle: true,
        }
    );

    let mut state = GameTest::new(2, false, settings(), words(10));
    state
        .round(state.game().pair().explainer, RoundAction::Ready)
        .unwrap();
    state.now += seconds(3);
    state.command(TEACHER, Command::Finish).unwrap();
    assert_eq!(
        state.game().phase(),
        Phase::Finished {
            reason: FinishReason::TeacherStopped,
            incomplete_circle: false,
        }
    );
    assert!(state.session.report(TEACHER).unwrap().is_empty());

    let mut state = GameTest::new(2, false, settings(), words(10));
    state.start_round();
    state.command(TEACHER, Command::Finish).unwrap();
    assert_eq!(
        state.game().phase(),
        Phase::Review {
            reason: EndReason::TeacherStop,
            version: 0
        }
    );
    state.confirm(0);
    assert_eq!(
        state.game().phase(),
        Phase::Finished {
            reason: FinishReason::TeacherStopped,
            incomplete_circle: true,
        }
    );
    assert_eq!(state.session.report(TEACHER).unwrap()[0].attempts.len(), 1);
}

#[test]
fn skipped_unavailable_pair_is_recorded_and_round_order_does_not_change() {
    let mut state = GameTest::new(2, false, settings(), words(10));
    let pair = state.game().pair();
    assert_eq!(
        state.round(TEACHER, RoundAction::SkipUnavailable),
        Err(Error::PairOnline)
    );
    state.set_online(pair.guesser, false);
    assert_eq!(
        state.round(pair.explainer, RoundAction::Ready),
        Err(Error::PairOffline)
    );
    state.round(TEACHER, RoundAction::SkipUnavailable).unwrap();
    assert_eq!(state.game().position(), (0, 1));
    assert_eq!(state.game().pair().explainer, pair.guesser);
    assert_eq!(state.game().cards_available(), 10);
    assert_eq!(state.game().round_id(), RoundId(2));
    state.command(TEACHER, Command::Finish).unwrap();
    let record = &state.session.report(TEACHER).unwrap()[0];
    assert_eq!(record.reason, EndReason::Unavailable);
    assert!(record.attempts.is_empty());
    assert_eq!(record.points, 0);
}

#[test]
fn automatic_refill_draws_fresh_cards_and_review_can_return_one_to_the_hat() {
    let mut state = GameTest::new(2, false, settings(), words(11));
    let explainer = state.game().pair().explainer;
    state.start_round();
    let mut dealt = HashSet::new();
    let mut last = AttemptId(0);
    for _ in 0..11 {
        let attempt = state.session.current_attempt(explainer).unwrap();
        assert!(dealt.insert(attempt.card.id().to_string()));
        last = attempt.id;
        state.round(explainer, RoundAction::Guess(last)).unwrap();
    }
    assert_eq!(
        state.game().phase(),
        Phase::Review {
            reason: EndReason::HatEmpty,
            version: 0
        }
    );
    let returned_id = state
        .session
        .review_attempts(explainer)
        .unwrap()
        .last()
        .unwrap()
        .card
        .id()
        .to_string();
    assert_eq!(state.game().cards_available(), 0);
    state
        .round(
            explainer,
            RoundAction::Edit {
                attempt: last,
                guessed: false,
            },
        )
        .unwrap();
    state.confirm(1);
    assert_eq!(state.game().phase(), Phase::AwaitingReady);
    assert_eq!(state.game().cards_available(), 1);
    assert!(state
        .game()
        .standings()
        .iter()
        .all(|standing| standing.points == 10));

    state.start_round();
    assert_eq!(
        state.session.current_attempt(TEACHER).unwrap().card.id(),
        returned_id
    );
}

#[test]
fn exhausted_hat_at_circle_boundary_keeps_the_next_circle_waiting_for_teacher() {
    let mut state = GameTest::new(3, false, settings(), words(3));
    for round_index in 0..3 {
        let pair = state.game().pair();
        let attempt = state.start_round();
        state.now += seconds(30);
        assert!(state.session.advance_time(state.now));
        state
            .round(
                pair.explainer,
                RoundAction::Edit {
                    attempt,
                    guessed: true,
                },
            )
            .unwrap();
        state.confirm(1);
        assert_eq!(
            state.game().position(),
            if round_index == 2 {
                (1, 0)
            } else {
                (0, round_index + 1)
            }
        );
    }
    assert_eq!(
        state.game().phase(),
        Phase::HatExhausted {
            between_circles: true
        }
    );
    state
        .command(
            TEACHER,
            Command::RefillHat {
                words: None,
                candidates: words(13),
                allow_smaller_hat: false,
            },
        )
        .unwrap();
    assert_eq!(state.game().phase(), Phase::BetweenCircles);
    state
        .command(
            TEACHER,
            Command::StartNextCircle {
                allow_smaller_hat: false,
            },
        )
        .unwrap();
    assert_eq!(state.game().phase(), Phase::AwaitingReady);
}

#[test]
fn a_rebuilt_hat_keeps_the_metadata_of_previously_shown_cards() {
    use crate::vocabulary::{CardDetails, Source};
    let make = |translation: &str| {
        Card::with_details(
            "custom-word",
            "reluctant",
            Source::Custom,
            CardDetails {
                translation_ru: Some(translation.to_owned()),
                ..CardDetails::default()
            },
        )
        .unwrap()
    };
    let mut state = GameTest::new(3, false, settings(), vec![make("первая редакция")]);
    for round in 0..3 {
        let pair = state.game().pair();
        let attempt = state.start_round();
        if round == 0 {
            state
                .command(
                    TEACHER,
                    Command::SetPendingSettings {
                        settings: settings(),
                        candidates: vec![make("новая редакция")],
                    },
                )
                .unwrap();
        }
        state
            .round(pair.explainer, RoundAction::Fail(attempt))
            .unwrap();
        state.confirm(0);
    }

    state
        .command(
            TEACHER,
            Command::StartNextCircle {
                allow_smaller_hat: true,
            },
        )
        .unwrap();
    state.start_round();
    let attempt = state.session.current_attempt(TEACHER).unwrap();
    assert_eq!(
        attempt.card.details().translation_ru.as_deref(),
        Some("первая редакция")
    );
}
