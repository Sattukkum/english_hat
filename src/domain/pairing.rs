use std::collections::HashSet;

use super::{Error, PlayerId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CircleCount {
    AllPairs,
    Fixed(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pair {
    pub explainer: PlayerId,
    pub guesser: PlayerId,
}

impl Pair {
    pub(super) fn includes(self, player: PlayerId) -> bool {
        self.explainer == player || self.guesser == player
    }
}

pub struct Rotation {
    players: Vec<PlayerId>,
    circles: usize,
}

impl Rotation {
    pub fn new(players: Vec<PlayerId>, circles: CircleCount) -> Result<Self, Error> {
        if players.len() < 2 {
            return Err(Error::TooFewPlayers);
        }
        if players.iter().collect::<HashSet<_>>().len() != players.len() {
            return Err(Error::DuplicatePlayer);
        }
        let max_circles = players.len() - 1;
        let circles = match circles {
            CircleCount::AllPairs => max_circles,
            CircleCount::Fixed(count) if (1..=max_circles).contains(&count) => count,
            CircleCount::Fixed(_) => return Err(Error::InvalidCircleCount),
        };
        Ok(Self { players, circles })
    }

    pub fn players(&self) -> &[PlayerId] {
        &self.players
    }

    pub fn circles(&self) -> usize {
        self.circles
    }

    /// Круг и позиция раунда имеют индексы с нуля.
    pub fn pair(&self, circle: usize, round: usize) -> Option<Pair> {
        if circle >= self.circles {
            return None;
        }
        Some(Pair {
            explainer: *self.players.get(round)?,
            guesser: self.players[(round + circle + 1) % self.players.len()],
        })
    }
}
