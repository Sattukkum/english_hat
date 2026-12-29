use crate::vocabulary::{CardDetails, WordOptions};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Phase {
    Lobby,
    AwaitingReady,
    Countdown,
    Active,
    Paused,
    Review,
    BetweenCircles,
    HatExhausted,
    Finished,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Role {
    Lobby,
    Explainer,
    Guesser,
    Observer,
}

#[derive(Clone, Deserialize)]
pub(super) struct Snapshot {
    pub(super) session: Session,
    #[serde(rename = "self")]
    pub(super) me: Participant,
    pub(super) phase: Phase,
    pub(super) game: Option<Game>,
    pub(super) settings: Settings,
    pub(super) pending_settings: Option<Settings>,
    pub(super) teacher_participates: bool,
    pub(super) custom_card_count: usize,
    pub(super) eligible_card_count: Option<usize>,
    pub(super) private: Option<Private>,
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    #[serde(skip)]
    pub(super) revision: u64,
    #[serde(skip)]
    pub(super) received_at: f64,
}

impl Snapshot {
    pub(super) fn name(&self, id: &str) -> &str {
        self.session
            .members
            .iter()
            .find(|member| member.id == id)
            .map_or("—", |member| member.name.as_str())
    }

    pub(super) fn lobby_players(&self) -> impl Iterator<Item = &Member> {
        self.session
            .members
            .iter()
            .filter(|member| self.teacher_participates || member.id != self.session.teacher_id)
    }

    pub(super) fn pair_online(&self, round: &Round) -> bool {
        [&round.explainer_id, &round.guesser_id]
            .into_iter()
            .all(|id| {
                self.session
                    .members
                    .iter()
                    .any(|member| member.id == *id && member.connected)
            })
    }
}

#[derive(Clone, Deserialize)]
pub(super) struct Session {
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    pub(super) id: String,
    pub(super) code: String,
    pub(super) teacher_id: String,
    pub(super) members: Vec<Member>,
}

#[derive(Clone, PartialEq, Eq, Deserialize)]
pub(super) struct Member {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) connected: bool,
}

#[derive(Clone, Deserialize)]
pub(super) struct Participant {
    pub(super) id: String,
    pub(super) is_teacher: bool,
    pub(super) role: Role,
}

#[derive(Clone, Deserialize)]
pub(super) struct Game {
    pub(super) id: String,
    pub(super) ordered_player_ids: Vec<String>,
    pub(super) circle: usize,
    pub(super) circle_count: usize,
    pub(super) round: usize,
    pub(super) round_info: Option<Round>,
    pub(super) standings: Vec<Standing>,
    pub(super) hat_remaining: usize,
    pub(super) finish_reason: Option<String>,
    #[serde(default)]
    pub(super) incomplete_circle: bool,
    #[serde(default)]
    pub(super) between_circles: bool,
}

impl Game {
    pub(super) fn pair_at(&self, circle: usize, round: usize) -> Option<(&str, &str)> {
        if circle == 0 || circle > self.circle_count {
            return None;
        }
        let index = round.checked_sub(1)?;
        let explainer = self.ordered_player_ids.get(index)?;
        let guesser = self
            .ordered_player_ids
            .get((index + circle) % self.ordered_player_ids.len())?;
        Some((explainer, guesser))
    }

    pub(super) fn next_pair(&self) -> Option<(&str, &str)> {
        if self.round < self.ordered_player_ids.len() {
            self.pair_at(self.circle, self.round + 1)
        } else {
            self.pair_at(self.circle + 1, 1)
        }
    }
}

#[derive(Clone, Deserialize)]
pub(super) struct Round {
    pub(super) id: String,
    pub(super) explainer_id: String,
    pub(super) guesser_id: String,
    pub(super) guessed_count: usize,
    pub(super) shown_count: usize,
    pub(super) remaining_ms: Option<u64>,
    pub(super) review_version: Option<u64>,
    pub(super) end_reason: Option<String>,
    pub(super) pause_reason: Option<String>,
    pub(super) paused_phase: Option<Phase>,
}

#[derive(Clone, Deserialize)]
pub(super) struct Standing {
    pub(super) id: String,
    pub(super) rank: usize,
    pub(super) points: usize,
    pub(super) rounds_played: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Circles {
    Count(u64),
    All(AllPairs),
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AllPairs {
    AllPairs,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Settings {
    pub(super) duration_sec: u64,
    pub(super) hat_size: u64,
    pub(super) return_unmatched: bool,
    pub(super) refill_on_empty: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) circles: Option<Circles>,
    #[serde(flatten)]
    pub(super) words: WordOptions,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            duration_sec: 30,
            hat_size: 100,
            return_unmatched: true,
            refill_on_empty: true,
            circles: None,
            words: WordOptions::default(),
        }
    }
}

#[derive(Clone, Deserialize)]
pub(super) struct Private {
    pub(super) current_card: Option<Card>,
    pub(super) review_attempts: Option<Vec<Attempt>>,
    pub(super) review_next_offset: Option<usize>,
}

#[derive(Clone, Deserialize)]
pub(super) struct Card {
    pub(super) attempt_id: String,
    pub(super) word: String,
    #[serde(default)]
    pub(super) taboo_words: Vec<String>,
    pub(super) details: Option<CardDetails>,
}

#[derive(Clone, Deserialize)]
pub(super) struct Attempt {
    pub(super) attempt_id: String,
    pub(super) word: String,
    pub(super) guessed: bool,
    pub(super) details: Option<CardDetails>,
}

#[derive(Clone, Deserialize)]
pub(super) struct ReviewPage {
    pub(super) game_id: String,
    pub(super) round_id: String,
    pub(super) review_version: u64,
    pub(super) items: Vec<Attempt>,
    pub(super) next_offset: Option<usize>,
    #[serde(skip)]
    pub(super) offset: usize,
}

#[derive(Clone, Deserialize)]
pub(super) struct ReportPage {
    pub(super) game_id: String,
    pub(super) items: Vec<ReportRow>,
    pub(super) next_offset: Option<usize>,
}

#[derive(Clone, Deserialize)]
pub(super) struct ReportRow {
    pub(super) circle: usize,
    pub(super) round: usize,
    pub(super) explainer_id: String,
    pub(super) guesser_id: String,
    pub(super) end_reason: String,
    pub(super) attempt: Option<Attempt>,
}

pub(super) fn outcome(reason: Option<&str>) -> super::client::Label {
    match reason {
        Some("timeout") => ("Time’s up", "Время вышло"),
        Some("failure") => ("Failed", "Провал"),
        Some("hat_empty") => ("The hat is empty", "Шляпа опустела"),
        Some("teacher_stop" | "teacher_stopped") => {
            ("The host ended the game", "Ведущий завершил игру")
        }
        Some("cancelled") => ("Round cancelled", "Раунд отменён"),
        Some("disconnected") => ("A player disconnected", "Игрок отключился"),
        Some("schedule_complete") => (
            "All scheduled rounds were played",
            "Все запланированные раунды сыграны",
        ),
        _ => ("Round complete", "Раунд завершён"),
    }
}
