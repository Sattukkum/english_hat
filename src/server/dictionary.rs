use std::{collections::HashSet, io, sync::Arc};

use english_hat::{
    domain::Card,
    vocabulary::{CardDetails, Kind, Level, Source, Topic},
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Dictionary {
    schema_version: u8,
    language: String,
    cards: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    word: String,
    level: Level,
    kind: Kind,
    topics: Vec<Topic>,
    #[serde(flatten)]
    details: CardDetails,
}

pub(super) fn built_in() -> io::Result<Arc<[Card]>> {
    load(include_str!("../../assets/dictionaries/pilot.json"))
}

pub(super) fn load(json: &str) -> io::Result<Arc<[Card]>> {
    let file: Dictionary = serde_json::from_str(json)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    if file.schema_version != 1 || file.language != "en" || file.cards.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid dictionary header",
        ));
    }
    let mut ids = HashSet::new();
    let mut cards = Vec::with_capacity(file.cards.len());
    for entry in file.cards {
        if !entry.id.starts_with("en-") || !ids.insert(entry.id.clone()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid or duplicate dictionary ID",
            ));
        }
        let details = CardDetails {
            level: Some(entry.level),
            kind: entry.kind,
            topics: entry.topics,
            ..entry.details
        };
        let card =
            Card::with_details(&entry.id, &entry.word, Source::BuiltIn, details).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("invalid dictionary card: {}", entry.id),
                )
            })?;
        cards.push(card);
    }
    Ok(cards.into())
}
