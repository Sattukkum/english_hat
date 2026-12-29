use leptos::prelude::*;

use super::{
    client::{Client, Label},
    dropdown::Dropdown,
};
use crate::vocabulary::{CardDetails, Level, Mode, PartOfSpeech, Source, Topic, WordOptions};

pub(super) const CUSTOM_CARDS_VISIBLE: bool = false;

pub(super) fn mode_title(mode: Mode) -> &'static str {
    match mode {
        Mode::Classic => "Classic",
        Mode::Taboo => "Taboo",
        Mode::OneWord => "One Word",
        Mode::Idioms => "Idioms",
        Mode::PhrasalVerbs => "Phrasal Verbs",
    }
}

pub(super) fn mode_rule(mode: Mode) -> Label {
    match mode {
        Mode::Classic => (
            "Describe the word in English without saying it.",
            "Объясняйте слово по-английски, не называя его.",
        ),
        Mode::Taboo => (
            "Describe the word without using any of the forbidden words.",
            "Объясняйте слово, избегая всех слов под карточкой.",
        ),
        Mode::OneWord => (
            "Give only one English clue word for each card.",
            "Дайте только одну английскую ассоциацию на карточку.",
        ),
        Mode::Idioms => (
            "Explain what the idiom means, rather than describing its words literally.",
            "Объясняйте смысл идиомы, а не буквальное значение её слов.",
        ),
        Mode::PhrasalVerbs => (
            "Explain what the phrasal verb means without saying it.",
            "Объясняйте значение фразового глагола, не произнося его.",
        ),
    }
}

fn source_title(source: Source) -> Label {
    match source {
        Source::BuiltIn => ("Built-in dictionary", "Встроенный словарь"),
        Source::Custom => ("Host’s cards", "Карточки преподавателя"),
        Source::Combined => ("Both sources", "Оба источника"),
    }
}

pub(super) fn topic_title(topic: Topic) -> Label {
    match topic {
        Topic::EverydayLife => ("Everyday life", "Повседневная жизнь"),
        Topic::Travel => ("Travel", "Путешествия"),
        Topic::Business => ("Business", "Работа и бизнес"),
        Topic::Technology => ("Technology", "Технологии"),
        Topic::Food => ("Food & cooking", "Еда и готовка"),
        Topic::Emotions => ("Emotions & relationships", "Эмоции и отношения"),
        Topic::Education => ("Education", "Образование"),
        Topic::Health => ("Health & lifestyle", "Здоровье и образ жизни"),
        Topic::Culture => ("Culture & entertainment", "Культура и развлечения"),
        Topic::Nature => ("Nature & environment", "Природа и окружающая среда"),
        Topic::Sports => ("Sports & hobbies", "Спорт и увлечения"),
    }
}

fn speech_title(kind: PartOfSpeech) -> Label {
    match kind {
        PartOfSpeech::Noun => ("Noun", "Существительное"),
        PartOfSpeech::Verb => ("Verb", "Глагол"),
        PartOfSpeech::Adjective => ("Adjective", "Прилагательное"),
        PartOfSpeech::Adverb => ("Adverb", "Наречие"),
        PartOfSpeech::Other => ("Other", "Другое"),
    }
}

#[component]
pub(super) fn WordFields(
    client: Client,
    words: RwSignal<WordOptions>,
    #[prop(default = true)] show_mode: bool,
) -> impl IntoView {
    view! {
        <div class="settings-fields">
            <div class="field-grid">
                <Show when=move || show_mode>
                    <Dropdown client id="game-mode" label={("Mode", "Режим")}
                        value=Signal::derive(move || words.with(|words| words.mode.key().to_owned()))
                        options=Signal::derive(|| Mode::ALL.iter().map(|mode| (mode.key().to_owned(), mode_title(*mode).to_owned())).collect())
                        on_select=Callback::new(move |key: String| {
                            if let Some(mode) = Mode::from_key(&key) {
                                words.update(|words| words.mode = mode);
                            }
                        })/>
                </Show>
                <Show when=move || CUSTOM_CARDS_VISIBLE fallback=move || view! {
                    <div class="field">
                        <span>{client.text("Word source", "Источник слов")}</span>
                        <span class="field-value">{move || words.with(|words| {
                            let (en, ru) = source_title(words.source);
                            client.tr(en, ru)
                        })}</span>
                    </div>
                }>
                    <Dropdown client id=if show_mode { "game-word-source" } else { "refill-word-source" } label={("Word source", "Источник слов")}
                        value=Signal::derive(move || words.with(|words| words.source.key().to_owned()))
                        options=Signal::derive(move || Source::ALL.iter().map(|source| {
                            let (en, ru) = source_title(*source);
                            (source.key().to_owned(), client.tr(en, ru).to_owned())
                        }).collect())
                        on_select=Callback::new(move |key: String| {
                            if let Some(source) = Source::from_key(&key) {
                                words.update(|words| {
                                    words.source = source;
                                    words.include_unleveled = source == Source::Custom;
                                });
                            }
                        })/>
                </Show>
            </div>
            <fieldset class="word-filters">
                <legend>{client.text("CEFR levels", "Уровни CEFR")}</legend>
                <div class="filter-options">
                    {Level::ALL.iter().map(|&level| view! {
                        <label class="check">
                            <input type="checkbox" prop:checked=move || words.with(|words| words.levels.contains(&level))
                                on:change=move |event| words.update(|words| {
                                    if event_target_checked(&event) { words.levels.push(level); }
                                    else { words.levels.retain(|entry| *entry != level); }
                                })/>
                            {level.key()}
                        </label>
                    }).collect_view()}
                </div>
                <Show when=move || CUSTOM_CARDS_VISIBLE && words.with(|words| words.source != Source::BuiltIn)>
                    <label class="check">
                        <input type="checkbox" prop:checked=move || words.with(|words| words.include_unleveled)
                            on:change=move |event| words.update(|words| words.include_unleveled = event_target_checked(&event))/>
                        {client.text("Include cards without a level", "Включать карточки без уровня")}
                    </label>
                </Show>
            </fieldset>
            <details class="topic-filters">
                <summary>{client.text("Topics", "Темы")}
                    <span class="hint">{move || words.with(|words| {
                        if words.topics.is_empty() { client.tr(" · Any topic", " · Любая тема").to_owned() }
                        else { client.tr(format!(" · {} selected", words.topics.len()), format!(" · Выбрано {}", words.topics.len())) }
                    })}</span>
                </summary>
                {Topic::ALL.iter().map(|&topic| {
                    let (en, ru) = topic_title(topic);
                    view! {
                        <label class="check">
                            <input type="checkbox" prop:checked=move || words.with(|words| words.topics.contains(&topic))
                                on:change=move |event| words.update(|words| {
                                    if event_target_checked(&event) { words.topics.push(topic); }
                                    else { words.topics.retain(|entry| *entry != topic); }
                                })/>
                            {client.text(en, ru)}
                        </label>
                    }
                }).collect_view()}
            </details>
        </div>
    }
}

#[component]
pub(super) fn Glossary(client: Client, details: CardDetails) -> impl IntoView {
    let missing = client.text("No data", "Нет данных");
    let pronunciation = details.ipa;
    let translation = details.translation_ru;
    let definition = details.definition_en;
    let level = details.level.map(Level::key);
    let speech = details.part_of_speech.map(speech_title);
    let examples_empty = details.examples_en.is_empty();
    view! {
        <dl class="glossary">
            <dt>{client.text("Level", "Уровень")}</dt>
            <dd>{move || level.unwrap_or_else(missing)}</dd>
            <dt>{client.text("Part of speech", "Часть речи")}</dt>
            <dd>{move || speech.map_or_else(missing, |(en, ru)| client.tr(en, ru))}</dd>
            <dt>{client.text("Pronunciation", "Произношение")}</dt>
            <dd>{move || pronunciation.clone().unwrap_or_else(|| missing().into())}</dd>
            <dt>{client.text("Russian translation", "Русский перевод")}</dt>
            <dd>{move || translation.clone().map(|text| view! { <span lang="ru">{text}</span> }.into_any())
                .unwrap_or_else(|| missing().into_any())}</dd>
            <dt>{client.text("Definition", "Определение")}</dt>
            <dd>{move || definition.clone().map(|text| view! { <span lang="en">{text}</span> }.into_any())
                .unwrap_or_else(|| missing().into_any())}</dd>
            <dt>{client.text("Examples", "Примеры")}</dt>
            <dd>{if examples_empty {
                missing.into_any()
            } else {
                view! { <ul lang="en">{details.examples_en.into_iter().map(|example| view! { <li>{example}</li> }).collect_view()}</ul> }.into_any()
            }}</dd>
        </dl>
    }
}
