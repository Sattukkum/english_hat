use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use rand::{seq::SliceRandom, Rng, RngExt};
use unicode_normalization::UnicodeNormalization;

use super::{Error, Settings};
use crate::vocabulary::{CardDetails, Source, Topic, WordOptions};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    id: Arc<str>,
    word: Arc<str>,
    spelling: Arc<str>,
    source: Source,
    details: Arc<CardDetails>,
}

pub fn normalize_word(word: &str) -> String {
    word.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .nfc()
        .collect()
}

impl Card {
    pub fn new(id: &str, word: &str) -> Result<Self, Error> {
        Self::with_details(id, word, Source::Custom, CardDetails::default())
    }

    pub fn with_details(
        id: &str,
        word: &str,
        source: Source,
        mut details: CardDetails,
    ) -> Result<Self, Error> {
        let word = word.trim();
        let valid = |text: &str, max| {
            let len = text.chars().count();
            len > 0
                && len <= max
                && !text.trim().is_empty()
                && !text
                    .chars()
                    .any(|ch| ch.is_control() || matches!(ch, '<' | '>'))
        };
        let spelling = normalize_word(word);
        if !valid(id, 80)
            || !valid(word, 80)
            || (source == Source::BuiltIn && details.level.is_none())
            || details.topics.len() > Topic::ALL.len()
            || details.ipa.as_deref().is_some_and(|text| !valid(text, 80))
            || details
                .translation_ru
                .as_deref()
                .is_some_and(|text| !valid(text, 120))
            || details
                .definition_en
                .as_deref()
                .is_some_and(|text| !valid(text, 240))
            || details
                .source_note
                .as_deref()
                .is_some_and(|text| !valid(text, 120))
            || details.examples_en.len() > 3
            || details.examples_en.iter().any(|text| !valid(text, 160))
            || details.taboo_words.len() > 5
            || details.taboo_words.iter().any(|text| !valid(text, 40))
        {
            return Err(Error::InvalidCard);
        }
        let mut taboo = HashSet::new();
        if details.taboo_words.iter().any(|text| {
            let key = normalize_word(text);
            key == spelling || !taboo.insert(key)
        }) {
            return Err(Error::InvalidCard);
        }
        for text in &mut details.taboo_words {
            *text = text.trim().to_owned();
        }
        Ok(Self {
            id: id.into(),
            word: word.into(),
            spelling: spelling.into(),
            source,
            details: Arc::new(details),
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
    pub fn details(&self) -> &CardDetails {
        &self.details
    }
}

#[derive(Default)]
pub(super) struct Hat {
    available: Vec<Card>,
    reserve: Vec<Card>,
    removed_ids: HashSet<Arc<str>>,
    removed_spellings: HashSet<Arc<str>>,
    exposed: HashMap<Arc<str>, Card>,
}

impl Hat {
    fn pool<'a>(&'a self, candidates: &'a [Card], options: &WordOptions) -> Vec<&'a Card> {
        let mut ids = HashSet::new();
        let mut spellings = HashSet::new();
        let mut pool = Vec::new();
        for candidate in candidates {
            let card = self.exposed.get(&candidate.spelling).unwrap_or(candidate);
            if self.removed_ids.contains(&card.id)
                || self.removed_spellings.contains(&card.spelling)
                || ids.contains(&card.id)
                || spellings.contains(&card.spelling)
                || !options.matches(card.source, &card.details)
            {
                continue;
            }
            ids.insert(&card.id);
            spellings.insert(&card.spelling);
            pool.push(card);
        }
        pool
    }

    pub(super) fn eligible_count(&self, candidates: &[Card], options: &WordOptions) -> usize {
        self.pool(candidates, options).len()
    }

    /// Порядок входного набора определяет приоритет при совпадении карточек.
    pub(super) fn rebuild(
        &mut self,
        candidates: &[Card],
        settings: &Settings,
        allow_smaller: bool,
        rng: &mut impl Rng,
    ) -> Result<(), Error> {
        let mut pool: Vec<_> = self
            .pool(candidates, &settings.words)
            .into_iter()
            .cloned()
            .collect();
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

    pub(super) fn ensure_available(&mut self, settings: &Settings) -> bool {
        if self.available.is_empty() && settings.refill {
            let start = self.reserve.len().saturating_sub(settings.hat_size);
            self.available.extend(self.reserve.drain(start..));
        }
        !self.available.is_empty()
    }

    pub(super) fn draw(&mut self, settings: &Settings) -> Option<Card> {
        self.ensure_available(settings);
        let card = self.available.pop()?;
        self.exposed
            .entry(card.spelling.clone())
            .or_insert_with(|| card.clone());
        Some(card)
    }

    pub(super) fn return_card(&mut self, card: Card, rng: &mut impl Rng) {
        let position = rng.random_range(0..=self.available.len());
        self.available.insert(position, card);
    }

    pub(super) fn remove(&mut self, card: &Card) {
        self.removed_ids.insert(card.id.clone());
        self.removed_spellings.insert(card.spelling.clone());
        self.exposed.remove(&card.spelling);
    }

    pub(super) fn available_count(&self) -> usize {
        self.available.len()
    }
}

pub fn eligible_card_count(candidates: &[Card], options: &WordOptions) -> usize {
    Hat::default().eligible_count(candidates, options)
}
