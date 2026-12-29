use std::{collections::HashMap, time::Instant};

use rand::Rng;

use super::{
    game::Actor, Attempt, Card, CircleCount, Command, Error, Game, GameId, Phase, PlayerId,
    Rotation, RoundRecord, Settings,
};

#[derive(Debug)]
pub struct Player {
    pub id: PlayerId,
    pub name: String,
    pub online: bool,
}

pub struct StartGame {
    pub teacher_plays: bool,
    pub circles: CircleCount,
    pub settings: Settings,
    pub candidates: Vec<Card>,
    pub allow_smaller_hat: bool,
}

pub struct Session {
    teacher: PlayerId,
    players: Vec<Player>,
    game: Option<Game>,
    next_game: u64,
}

impl Session {
    pub fn new(teacher: PlayerId, name: &str) -> Result<Self, Error> {
        let mut session = Self {
            teacher,
            players: Vec::new(),
            game: None,
            next_game: 1,
        };
        session.join(teacher, name)?;
        Ok(session)
    }

    pub fn join(&mut self, id: PlayerId, name: &str) -> Result<(), Error> {
        if self.player(id).is_some() {
            return Err(Error::DuplicatePlayer);
        }
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidName);
        }
        self.players.push(Player {
            id,
            name: name.into(),
            online: true,
        });
        Ok(())
    }

    pub fn players(&self) -> &[Player] {
        &self.players
    }

    pub fn teacher(&self) -> PlayerId {
        self.teacher
    }

    pub fn game(&self) -> Option<&Game> {
        self.game.as_ref()
    }

    pub fn transfer_teacher(&mut self, actor: PlayerId, target: PlayerId) -> Result<(), Error> {
        self.require_teacher(actor)?;
        if !self.player(target).is_some_and(|player| player.online) {
            return Err(Error::UnknownPlayer);
        }
        self.teacher = target;
        Ok(())
    }

    pub fn claim_offline_teacher(&mut self, actor: PlayerId) -> Result<(), Error> {
        if !self.player(actor).is_some_and(|player| player.online)
            || self
                .player(self.teacher)
                .is_some_and(|player| player.online)
            || self.game.as_ref().is_some_and(|game| {
                !matches!(game.phase(), Phase::Finished { .. }) && !game.players().contains(&actor)
            })
        {
            return Err(Error::Forbidden);
        }
        self.teacher = actor;
        Ok(())
    }

    pub fn reorder_lobby(
        &mut self,
        actor: PlayerId,
        order: &[PlayerId],
        teacher_plays: bool,
    ) -> Result<(), Error> {
        self.require_teacher(actor)?;
        if self.game.is_some() {
            return Err(Error::WrongPhase);
        }
        let eligible = self
            .players
            .iter()
            .filter(|player| teacher_plays || player.id != self.teacher);
        let indices: HashMap<_, _> = order
            .iter()
            .copied()
            .enumerate()
            .map(|(index, id)| (id, index))
            .collect();
        if indices.len() != order.len() {
            return Err(Error::DuplicatePlayer);
        }
        if eligible.clone().count() != order.len()
            || eligible
                .into_iter()
                .any(|player| !indices.contains_key(&player.id))
        {
            return Err(Error::UnknownPlayer);
        }
        self.players
            .sort_by_key(|player| indices.get(&player.id).copied());
        Ok(())
    }

    pub fn remove_lobby_player(&mut self, actor: PlayerId, target: PlayerId) -> Result<(), Error> {
        if actor != target {
            self.require_teacher(actor)?;
        }
        if target == self.teacher {
            return Err(Error::Forbidden);
        }
        if self.game.is_some() {
            return Err(Error::WrongPhase);
        }
        let index = self
            .players
            .iter()
            .position(|player| player.id == target)
            .ok_or(Error::UnknownPlayer)?;
        self.players.remove(index);
        Ok(())
    }

    pub fn start(
        &mut self,
        actor: PlayerId,
        setup: StartGame,
        rng: &mut impl Rng,
    ) -> Result<GameId, Error> {
        self.require_teacher(actor)?;
        if self.game.is_some() {
            return Err(Error::WrongPhase);
        }
        let active = self
            .players
            .iter()
            .filter(|player| setup.teacher_plays || player.id != self.teacher)
            .map(|player| player.id)
            .collect();
        let rotation = Rotation::new(active, setup.circles)?;
        let id = GameId(self.next_game);
        let game = Game::new(
            id,
            rotation,
            setup.settings,
            &setup.candidates,
            setup.allow_smaller_hat,
            rng,
        )?;
        self.game = Some(game);
        self.next_game += 1;
        Ok(id)
    }

    pub fn return_to_lobby(&mut self, actor: PlayerId, id: GameId) -> Result<(), Error> {
        self.require_teacher(actor)?;
        let game = self.checked_game(id)?;
        if !matches!(game.phase(), Phase::Finished { .. }) {
            return Err(Error::WrongPhase);
        }
        self.game = None;
        Ok(())
    }

    pub fn command(
        &mut self,
        actor: PlayerId,
        id: GameId,
        command: Command,
        now: Instant,
        rng: &mut impl Rng,
    ) -> Result<(), Error> {
        let player = self.player(actor).ok_or(Error::UnknownPlayer)?;
        if !player.online {
            return Err(Error::Forbidden);
        }
        let pair = self.checked_game(id)?.pair();
        let pair_online = [pair.explainer, pair.guesser]
            .into_iter()
            .all(|id| self.player(id).is_some_and(|player| player.online));
        let actor = Actor {
            id: actor,
            teacher: actor == self.teacher,
            pair_online,
        };
        self.game
            .as_mut()
            .ok_or(Error::WrongPhase)?
            .apply(actor, command, now, rng)
    }

    pub fn advance_time(&mut self, now: Instant) -> bool {
        self.game
            .as_mut()
            .is_some_and(|game| game.advance_time(now))
    }

    pub fn set_online(&mut self, id: PlayerId, online: bool, now: Instant) -> Result<(), Error> {
        let player = self
            .players
            .iter_mut()
            .find(|player| player.id == id)
            .ok_or(Error::UnknownPlayer)?;
        if player.online != online {
            player.online = online;
            if let Some(game) = &mut self.game {
                if online {
                    game.advance_time(now);
                } else {
                    game.player_disconnected(id, now);
                }
            }
        }
        Ok(())
    }

    pub fn current_attempt(&self, viewer: PlayerId) -> Option<&Attempt> {
        self.word_view(viewer)?.current_attempt()
    }

    pub fn review_attempts(&self, viewer: PlayerId) -> Option<&[Attempt]> {
        self.word_view(viewer)?.review_attempts()
    }

    pub fn report(&self, viewer: PlayerId) -> Option<&[RoundRecord]> {
        self.player(viewer)?;
        self.game.as_ref()?.report()
    }

    fn word_view(&self, viewer: PlayerId) -> Option<&Game> {
        self.player(viewer)?;
        let game = self.game.as_ref()?;
        let teacher_observer = viewer == self.teacher && !game.players().contains(&viewer);
        (viewer == game.pair().explainer || teacher_observer).then_some(game)
    }

    fn player(&self, id: PlayerId) -> Option<&Player> {
        self.players.iter().find(|player| player.id == id)
    }

    fn checked_game(&self, id: GameId) -> Result<&Game, Error> {
        let game = self.game.as_ref().ok_or(Error::WrongPhase)?;
        if game.id() != id {
            return Err(Error::WrongGame);
        }
        Ok(game)
    }

    fn require_teacher(&self, actor: PlayerId) -> Result<(), Error> {
        if actor != self.teacher || !self.player(actor).is_some_and(|player| player.online) {
            return Err(Error::Forbidden);
        }
        Ok(())
    }
}
