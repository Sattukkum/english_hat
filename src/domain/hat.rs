use std::{collections::HashSet, sync::Arc};

use rand::{seq::SliceRandom, Rng, RngExt};
use unicode_normalization::UnicodeNormalization;

use super::{Error, Settings};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    id: Arc<str>,
    word: Arc<str>,
    spelling: Arc<str>,
}

impl Card {
    pub fn new(id: &str, word: &str) -> Result<Self, Error> {
        let word = word.trim();
        if id.trim().is_empty() || word.is_empty() {
            return Err(Error::InvalidCard);
        }
        let spelling = word
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
            .nfc()
            .collect::<String>()
            .into();
        Ok(Self {
            id: id.into(),
            word: word.into(),
            spelling,
        })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn word(&self) -> &str {
        &self.word
    }

    pub fn normalized_word(&self) -> &str {
        &self.spelling
    }
}

#[derive(Default)]
pub(super) struct Hat {
    available: Vec<Card>,
    reserve: Vec<Card>,
    removed_ids: HashSet<Arc<str>>,
    removed_spellings: HashSet<Arc<str>>,
}

impl Hat {
    /// Порядок входного набора определяет приоритет при совпадении карточек.
    pub(super) fn rebuild(
        &mut self,
        candidates: &[Card],
        settings: Settings,
        allow_smaller: bool,
        rng: &mut impl Rng,
    ) -> Result<(), Error> {
        let mut ids = HashSet::new();
        let mut spellings = HashSet::new();
        let mut pool = Vec::new();
        for card in candidates {
            if self.removed_ids.contains(&card.id)
                || self.removed_spellings.contains(&card.spelling)
                || ids.contains(&card.id)
                || spellings.contains(&card.spelling)
            {
                continue;
            }
            ids.insert(card.id.clone());
            spellings.insert(card.spelling.clone());
            pool.push(card.clone());
        }
        if pool.is_empty() {
            return Err(Error::EmptyHat);
        }
        if pool.len() < settings.hat_size && !allow_smaller {
            return Err(Error::SmallerHat {
                available: pool.len(),
                target: settings.hat_size,
            });
        }

        pool.shuffle(rng);
        self.reserve = pool.split_off(settings.hat_size.min(pool.len()));
        self.available = pool;
        Ok(())
    }

    pub(super) fn ensure_available(&mut self, settings: Settings) -> bool {
        if self.available.is_empty() && settings.refill {
            let start = self.reserve.len().saturating_sub(settings.hat_size);
            self.available.extend(self.reserve.drain(start..));
        }
        !self.available.is_empty()
    }

    pub(super) fn draw(&mut self, settings: Settings) -> Option<Card> {
        self.ensure_available(settings);
        self.available.pop()
    }

    pub(super) fn return_card(&mut self, card: Card, rng: &mut impl Rng) {
        let position = rng.random_range(0..=self.available.len());
        self.available.insert(position, card);
    }

    pub(super) fn remove(&mut self, card: &Card) {
        self.removed_ids.insert(card.id.clone());
        self.removed_spellings.insert(card.spelling.clone());
    }

    pub(super) fn available_count(&self) -> usize {
        self.available.len()
    }
}
