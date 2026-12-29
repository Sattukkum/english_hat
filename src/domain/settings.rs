use std::time::Duration;

use super::Error;
use crate::vocabulary::WordOptions;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub round_duration: Duration,
    pub hat_size: usize,
    pub return_unanswered: bool,
    pub refill: bool,
    pub words: WordOptions,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            round_duration: Duration::from_secs(30),
            hat_size: 100,
            return_unanswered: true,
            refill: true,
            words: WordOptions::default(),
        }
    }
}

impl Settings {
    pub(super) fn validate(&self) -> Result<(), Error> {
        if !(Duration::from_secs(15)..=Duration::from_secs(120)).contains(&self.round_duration)
            || !(10..=300).contains(&self.hat_size)
            || !self.words.valid()
        {
            return Err(Error::InvalidSettings);
        }
        Ok(())
    }
}
