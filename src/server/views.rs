use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use english_hat::{
    domain::{Attempt, EndReason, FinishReason, PauseReason, Phase, PlayerId, RoundRecord},
    vocabulary::Mode,
};
use serde_json::{json, Value};

use super::{
    protocol::{self, ApiError, Result, PHASE, UNAUTHORIZED},
    room::Room,
};

const PAGE: usize = 50;
const REPORT_PAGE: usize = 10;

pub(super) fn player_id(id: PlayerId) -> String {
    format!("p-{}", id.0)
}

fn milliseconds(duration: Duration) -> u64 {
    duration.as_millis().try_into().unwrap_or(u64::MAX)
}

pub(super) fn epoch_ms() -> u64 {
    milliseconds(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default(),
    )
}

fn end_reason(reason: EndReason) -> &'static str {
    match reason {
        EndReason::Timeout => "timeout",
        EndReason::Failure => "failure",
        EndReason::HatEmpty => "hat_empty",
        EndReason::TeacherStop => "teacher_stop",
        EndReason::Cancelled => "cancelled",
        EndReason::Unavailable => "disconnected",
    }
}

fn finish_reason(reason: FinishReason) -> &'static str {
    match reason {
        FinishReason::ScheduleComplete => "schedule_complete",
        FinishReason::TeacherStopped => "teacher_stopped",
        FinishReason::HatEmpty => "hat_empty",
    }
}

pub(super) fn snapshot(
    room: &Room,
    viewer: PlayerId,
    now: Instant,
    eligible_count: Option<usize>,
) -> Value {
    let server_time = epoch_ms();
    let session = &room.session;
    let members = session
        .players()
        .iter()
        .map(|player| {
            json!({
                "id": player_id(player.id), "name": player.name, "connected": player.online
            })
        })
        .collect::<Vec<_>>();
    let is_teacher = session.teacher() == viewer;
    let mut payload = json!({
        "session": {"id": room.id, "code": room.code, "teacher_id": player_id(session.teacher()), "members": members},
        "self": {"id": player_id(viewer), "role": "lobby", "is_teacher": is_teacher},
        "phase": "lobby",
        "game": null,
        "settings": protocol::settings_json(&room.settings, room.circles),
        "pending_settings": null,
        "teacher_participates": room.teacher_plays,
        "custom_card_count": room.cards.len(),
        "eligible_card_count": eligible_count
    });

    if let Some(game) = session.game() {
        let pair = game.pair();
        let phase = game.phase();
        let plays_round = matches!(
            phase,
            Phase::AwaitingReady
                | Phase::Countdown { .. }
                | Phase::Active { .. }
                | Phase::Paused { .. }
                | Phase::Review { .. }
        );
        let phase_name = match phase {
            Phase::AwaitingReady => "awaiting_ready",
            Phase::Countdown { .. } => "countdown",
            Phase::Active { .. } => "active",
            Phase::Paused { .. } => "paused",
            Phase::Review { .. } => "review",
            Phase::BetweenCircles => "between_circles",
            Phase::HatExhausted { .. } => "hat_exhausted",
            Phase::Finished { .. } => "finished",
        };
        let role = if plays_round && pair.explainer == viewer {
            "explainer"
        } else if plays_round && pair.guesser == viewer {
            "guesser"
        } else {
            "observer"
        };
        let round_info = plays_round.then(|| {
            let mut round = json!({
                "id": format!("r-{}", game.round_id().0),
                "explainer_id": player_id(pair.explainer),
                "guesser_id": player_id(pair.guesser),
                "guessed_count": game.provisional_points(),
                "shown_count": game.shown_count(),
                "end_reason": null
            });
            match phase {
                Phase::Countdown { deadline } | Phase::Active { deadline } => {
                    let remaining = milliseconds(deadline.saturating_duration_since(now));
                    round["remaining_ms"] = json!(remaining);
                    round["deadline_server_ms"] = json!(server_time.saturating_add(remaining));
                }
                Phase::Paused {
                    remaining,
                    reason,
                    timer,
                } => {
                    round["remaining_ms"] = json!(milliseconds(remaining));
                    round["pause_reason"] = json!(match reason {
                        PauseReason::Teacher => "teacher",
                        PauseReason::Disconnected => "disconnected",
                    });
                    round["paused_phase"] = json!(match timer {
                        english_hat::domain::TimerKind::Countdown => "countdown",
                        english_hat::domain::TimerKind::Active => "active",
                    });
                }
                Phase::Review { reason, version } => {
                    round["end_reason"] = json!(end_reason(reason));
                    round["review_version"] = json!(version);
                }
                _ => {}
            }
            round
        });
        let standing = game.standings();
        let scores = standing
            .iter()
            .map(|entry| (player_id(entry.player), json!(entry.points)))
            .collect::<serde_json::Map<String, Value>>();
        let standings = standing
            .iter()
            .map(|entry| {
                json!({
                    "id": player_id(entry.player), "rank": entry.rank, "points": entry.points,
                    "rounds_played": entry.rounds_played
                })
            })
            .collect::<Vec<_>>();
        let (circle, round) = game.position();

        payload["phase"] = json!(phase_name);
        payload["self"]["role"] = json!(role);
        payload["settings"] = protocol::settings_json(game.settings(), room.circles);
        if let Some(settings) = game.pending_settings() {
            payload["pending_settings"] = protocol::settings_json(settings, room.circles);
        }
        payload["game"] = json!({
            "id": format!("g-{}", game.id().0),
            "ordered_player_ids": game.players().iter().copied().map(player_id).collect::<Vec<_>>(),
            "circle": circle + 1, "circle_count": game.circle_count(), "round": round + 1,
            "scores": scores, "standings": standings, "round_info": round_info,
            "hat_remaining": game.cards_available()
        });
        if let Phase::Finished {
            reason,
            incomplete_circle,
        } = phase
        {
            payload["game"]["finish_reason"] = json!(finish_reason(reason));
            payload["game"]["incomplete_circle"] = json!(incomplete_circle);
            payload["game"]["report_available"] = json!(true);
        } else if let Phase::HatExhausted { between_circles } = phase {
            payload["game"]["between_circles"] = json!(between_circles);
        }
        if let Some(attempt) = session.current_attempt(viewer) {
            let taboo = if game.settings().words.mode == Mode::Taboo {
                attempt.card.details().taboo_words.as_slice()
            } else {
                &[]
            };
            payload["private"]["current_card"] = json!({
                "attempt_id": format!("a-{}", attempt.id.0),
                "word": attempt.card.word(), "taboo_words": taboo
            });
            if is_teacher && !game.players().contains(&viewer) {
                payload["private"]["current_card"]["details"] = glossary(attempt);
            }
        }
        if let Some(attempts) = session.review_attempts(viewer) {
            payload["private"]["review_attempts"] = attempts
                .iter()
                .take(PAGE)
                .map(attempt_json)
                .collect::<Vec<_>>()
                .into();
            payload["private"]["review_next_offset"] = json!(next_offset(0, attempts.len(), PAGE));
        }
    }
    json!({"v": 1, "type": "snapshot", "revision": room.revision, "server_time_ms": server_time, "payload": payload})
}

fn attempt_json(attempt: &Attempt) -> Value {
    json!({"attempt_id": format!("a-{}", attempt.id.0), "word": attempt.card.word(), "guessed": attempt.guessed})
}

fn next_offset(offset: usize, count: usize, page_size: usize) -> Option<usize> {
    let next = offset.saturating_add(page_size);
    (next < count).then_some(next)
}

pub(super) fn review_page(
    room: &Room,
    viewer: PlayerId,
    data: &protocol::ReviewPage,
    request: Option<&str>,
) -> Result<Value> {
    let game = room.session.game().ok_or(PHASE)?;
    if game.id() != protocol::game(&data.round.game_id)? {
        return Err(english_hat::domain::Error::WrongGame.into());
    }
    if game.round_id() != protocol::round(&data.round.round_id)? {
        return Err(english_hat::domain::Error::WrongRound.into());
    }
    let Phase::Review { version, .. } = game.phase() else {
        return Err(PHASE);
    };
    let attempts = room.session.review_attempts(viewer).ok_or(UNAUTHORIZED)?;
    Ok(json!({
        "v": 1, "type": "review", "request_id": request, "revision": room.revision,
        "payload": {
            "game_id": data.round.game_id, "round_id": data.round.round_id, "review_version": version,
            "items": attempts.iter().skip(data.offset).take(PAGE).map(attempt_json).collect::<Vec<_>>(),
            "next_offset": next_offset(data.offset, attempts.len(), PAGE)
        }
    }))
}

pub(super) fn report_page(
    room: &Room,
    viewer: PlayerId,
    data: &protocol::ReportPage,
    request: Option<&str>,
) -> Result<Value> {
    let game = room.session.game().ok_or(PHASE)?;
    if game.id() != protocol::game(&data.game_id)? {
        return Err(english_hat::domain::Error::WrongGame.into());
    }
    let records = room.session.report(viewer).ok_or(PHASE)?;
    let total = records
        .iter()
        .map(|record| record.attempts.len().max(1))
        .sum();
    if data.offset > total {
        return Err(ApiError("INVALID_OFFSET", "Страница отчёта недоступна"));
    }
    let items = records
        .iter()
        .flat_map(|record| {
            let skip = record.attempts.is_empty().then_some((record, None));
            skip.into_iter().chain(
                record
                    .attempts
                    .iter()
                    .map(move |attempt| (record, Some(attempt))),
            )
        })
        .skip(data.offset)
        .take(REPORT_PAGE)
        .map(|(record, attempt)| report_row(record, attempt))
        .collect::<Vec<_>>();
    Ok(json!({
        "v": 1, "type": "report", "request_id": request, "revision": room.revision,
        "payload": {"game_id": data.game_id, "items": items, "next_offset": next_offset(data.offset, total, REPORT_PAGE)}
    }))
}

fn report_row(round: &RoundRecord, attempt: Option<&Attempt>) -> Value {
    json!({
        "round_id": format!("r-{}", round.id.0), "circle": round.circle + 1, "round": round.round + 1,
        "explainer_id": player_id(round.pair.explainer), "guesser_id": player_id(round.pair.guesser),
        "end_reason": end_reason(round.reason), "round_points": round.points,
        "attempt": attempt.map(|attempt| {
            let mut value = attempt_json(attempt);
            value["details"] = glossary(attempt);
            value
        })
    })
}

fn glossary(attempt: &Attempt) -> Value {
    let details = attempt.card.details();
    json!({
        "level": details.level, "kind": details.kind, "part_of_speech": details.part_of_speech,
        "ipa": details.ipa, "translation_ru": details.translation_ru,
        "definition_en": details.definition_en, "examples_en": details.examples_en
    })
}
