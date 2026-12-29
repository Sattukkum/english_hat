#[cfg(any(feature = "ssr", feature = "hydrate"))]
use serde::{Deserialize, Serialize};

macro_rules! options {
    ($name:ident { $($variant:ident => $key:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[cfg_attr(any(feature = "ssr", feature = "hydrate"), derive(Serialize, Deserialize))]
        pub enum $name {
            $(#[cfg_attr(any(feature = "ssr", feature = "hydrate"), serde(rename = $key))] $variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            pub const fn key(self) -> &'static str {
                match self { $(Self::$variant => $key),+ }
            }

            pub fn from_key(key: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.key() == key)
            }
        }
    };
}

options!(Mode {
    Classic => "classic", Taboo => "taboo", OneWord => "one_word",
    Idioms => "idioms", PhrasalVerbs => "phrasal_verbs",
});
options!(Source { BuiltIn => "built_in", Custom => "custom", Combined => "combined" });
options!(Level { A1 => "A1", A2 => "A2", B1 => "B1", B2 => "B2", C1 => "C1", C2 => "C2" });
options!(Kind { Word => "word", Idiom => "idiom", PhrasalVerb => "phrasal_verb", Phrase => "phrase" });
options!(Topic {
    EverydayLife => "everyday_life", Travel => "travel", Business => "business",
    Technology => "technology", Food => "food", Emotions => "emotions",
    Education => "education", Health => "health", Culture => "culture",
    Nature => "nature", Sports => "sports",
});
options!(PartOfSpeech { Noun => "noun", Verb => "verb", Adjective => "adjective", Adverb => "adverb", Other => "other" });

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    any(feature = "ssr", feature = "hydrate"),
    derive(Serialize, Deserialize)
)]
#[cfg_attr(any(feature = "ssr", feature = "hydrate"), serde(default))]
pub struct WordOptions {
    pub mode: Mode,
    pub source: Source,
    pub levels: Vec<Level>,
    pub include_unleveled: bool,
    pub topics: Vec<Topic>,
}

impl Default for WordOptions {
    fn default() -> Self {
        Self {
            mode: Mode::Classic,
            source: Source::Custom,
            levels: Level::ALL.to_vec(),
            include_unleveled: true,
            topics: Vec::new(),
        }
    }
}

impl WordOptions {
    pub fn valid(&self) -> bool {
        self.levels.len() <= Level::ALL.len()
            && self.topics.len() <= Topic::ALL.len()
            && (!self.levels.is_empty()
                || (self.include_unleveled && self.source != Source::BuiltIn))
    }

    pub fn matches(&self, source: Source, details: &CardDetails) -> bool {
        (self.source == Source::Combined || self.source == source)
            && details
                .level
                .map_or(self.include_unleveled, |level| self.levels.contains(&level))
            && (self.topics.is_empty()
                || details
                    .topics
                    .iter()
                    .any(|topic| self.topics.contains(topic)))
            && match self.mode {
                Mode::Classic | Mode::OneWord => true,
                Mode::Taboo => details.taboo_words.len() >= 3,
                Mode::Idioms => details.kind == Kind::Idiom,
                Mode::PhrasalVerbs => details.kind == Kind::PhrasalVerb,
            }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    any(feature = "ssr", feature = "hydrate"),
    derive(Serialize, Deserialize)
)]
#[cfg_attr(any(feature = "ssr", feature = "hydrate"), serde(default))]
pub struct CardDetails {
    pub level: Option<Level>,
    pub kind: Kind,
    pub topics: Vec<Topic>,
    pub part_of_speech: Option<PartOfSpeech>,
    pub ipa: Option<String>,
    pub translation_ru: Option<String>,
    pub definition_en: Option<String>,
    pub examples_en: Vec<String>,
    pub taboo_words: Vec<String>,
    pub source_note: Option<String>,
}

impl Default for CardDetails {
    fn default() -> Self {
        Self {
            level: None,
            kind: Kind::Word,
            topics: Vec::new(),
            part_of_speech: None,
            ipa: None,
            translation_ru: None,
            definition_en: None,
            examples_en: Vec::new(),
            taboo_words: Vec::new(),
            source_note: None,
        }
    }
}
