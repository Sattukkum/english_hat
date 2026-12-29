use crate::{
    domain::{eligible_card_count, Card, Error},
    vocabulary::{CardDetails, Kind, Level, Mode, Source, Topic, WordOptions},
};

fn card(
    id: &str,
    word: &str,
    source: Source,
    level: Option<Level>,
    kind: Kind,
    topics: Vec<Topic>,
    taboo: &[&str],
) -> Card {
    Card::with_details(
        id,
        word,
        source,
        CardDetails {
            level,
            kind,
            topics,
            taboo_words: taboo.iter().map(|word| (*word).to_owned()).collect(),
            ..CardDetails::default()
        },
    )
    .unwrap()
}

#[test]
fn filters_combine_sources_modes_levels_and_topics_before_deduplication() {
    let cards = vec![
        card(
            "custom-apple",
            " APPLE ",
            Source::Custom,
            None,
            Kind::Word,
            vec![Topic::Food],
            &[],
        ),
        card(
            "en-apple",
            "apple",
            Source::BuiltIn,
            Some(Level::A1),
            Kind::Word,
            vec![Topic::Food],
            &["red", "tree", "fruit"],
        ),
        card(
            "en-peach",
            "peach",
            Source::BuiltIn,
            Some(Level::A2),
            Kind::Word,
            vec![Topic::Food],
            &["fuzzy", "stone", "sweet"],
        ),
        card(
            "en-rain",
            "rain",
            Source::BuiltIn,
            Some(Level::A2),
            Kind::Word,
            vec![Topic::Nature],
            &["water", "sky"],
        ),
        card(
            "en-cake",
            "a piece of cake",
            Source::BuiltIn,
            Some(Level::B1),
            Kind::Idiom,
            vec![Topic::Food],
            &[],
        ),
        card(
            "custom-put-off",
            "put off",
            Source::Custom,
            None,
            Kind::PhrasalVerb,
            vec![Topic::Business],
            &[],
        ),
    ];
    let mut options = WordOptions {
        source: Source::Combined,
        levels: vec![Level::A1, Level::A2],
        topics: vec![Topic::Food, Topic::Nature],
        include_unleveled: false,
        ..WordOptions::default()
    };
    assert_eq!(eligible_card_count(&cards, &options), 3);
    options.include_unleveled = true;
    assert_eq!(eligible_card_count(&cards, &options), 3);
    options.mode = Mode::Taboo;
    assert_eq!(eligible_card_count(&cards, &options), 2);
    options.source = Source::Custom;
    assert_eq!(eligible_card_count(&cards, &options), 0);
    options.source = Source::BuiltIn;
    options.mode = Mode::Idioms;
    options.levels.push(Level::B1);
    assert_eq!(eligible_card_count(&cards, &options), 1);
    options.source = Source::Combined;
    options.mode = Mode::PhrasalVerbs;
    options.topics.clear();
    assert_eq!(eligible_card_count(&cards, &options), 1);
    options.mode = Mode::OneWord;
    assert_eq!(eligible_card_count(&cards, &options), 5);
}

#[test]
fn malformed_card_metadata_is_rejected() {
    for taboo in [
        vec!["fruit", "  FRUIT ", "tree"],
        vec!["tree", "fruit", " APPLE "],
        vec!["tree", "fruit", " "],
    ] {
        let result = Card::with_details(
            "custom-apple",
            "apple",
            Source::Custom,
            CardDetails {
                taboo_words: taboo.into_iter().map(str::to_owned).collect(),
                ..CardDetails::default()
            },
        );
        assert_eq!(result, Err(Error::InvalidCard));
    }
    assert_eq!(
        Card::new("custom-markup", "<b>apple</b>"),
        Err(Error::InvalidCard)
    );
}
