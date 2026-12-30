use std::collections::BTreeMap;

use leptos::prelude::*;
use serde_json::json;

use crate::vocabulary::CardDetails;

use super::{
    client::Client,
    dialog::DialogPanel,
    model::{outcome, ReportRow, Snapshot},
    vocabulary::Glossary,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    Guessed,
    Missed,
}

struct WordGroup {
    word: String,
    guessed: usize,
    missed: usize,
    attempts: Vec<String>,
    details: CardDetails,
}

fn group_words(
    client: Client,
    state: &Snapshot,
    entries: &[ReportRow],
    filter: Filter,
) -> Vec<WordGroup> {
    let mut groups = BTreeMap::new();
    for row in entries {
        let Some(attempt) = &row.attempt else {
            continue;
        };
        let key = attempt
            .word
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let entry = groups.entry(key).or_insert_with(|| WordGroup {
            word: attempt.word.clone(),
            guessed: 0,
            missed: 0,
            attempts: Vec::new(),
            details: attempt.details.clone().unwrap_or_default(),
        });
        let status = if row.end_reason == "cancelled" {
            client.tr("Round cancelled", "Раунд отменён")
        } else if attempt.guessed {
            entry.guessed += 1;
            client.tr("Guessed", "Отгадано")
        } else {
            entry.missed += 1;
            client.tr("Not guessed", "Не отгадано")
        };
        let from = state.name(&row.explainer_id);
        let to = state.name(&row.guesser_id);
        let circle = row.circle;
        let round = row.round;
        entry.attempts.push(client.tr(
            format!("Circle {circle}, round {round} · {from} → {to} · {status}"),
            format!("Круг {circle}, раунд {round} · {from} → {to} · {status}"),
        ));
    }
    groups
        .into_values()
        .filter(|group| match filter {
            Filter::All => true,
            Filter::Guessed => group.guessed > 0,
            Filter::Missed => group.missed > 0,
        })
        .collect()
}

#[component]
pub(super) fn FinalReport(client: Client) -> impl IntoView {
    let filter = RwSignal::new(Filter::All);
    let game = Memo::new(move |_| {
        client
            .view(|state| state.game.as_ref().map(|game| game.id.clone()))
            .flatten()
    });
    let current_report = move || {
        let game = game.get();
        client.report.with(|page| {
            page.as_ref()
                .filter(|page| Some(&page.game_id) == game.as_ref())
                .cloned()
        })
    };
    let groups = move || {
        let page = current_report()?;
        client.view(|state| group_words(client, state, &page.items, filter.get()))
    };
    let words_text = move || {
        groups()
            .map(|groups| {
                groups
                    .into_iter()
                    .map(|group| group.word)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    };
    Effect::new(move |previous: Option<Option<String>>| {
        let current = game.get();
        if current.is_some() && previous.as_ref() != Some(&current) {
            client.game_command("get_report", json!({"offset": 0}));
        }
        current
    });

    view! {
        <section class="page-heading">
            <h1>{client.text("Game results", "Итоги партии")}</h1>
            <p>{move || client.view(|state| { let (en, ru) = outcome(state.game.as_ref()?.finish_reason.as_deref()); Some(client.tr(en, ru)) })
                .flatten().unwrap_or_default()}</p>
            <Show when=move || client.view(|state| state.game.as_ref().is_some_and(|game| game.incomplete_circle)).unwrap_or(false)>
                <p class="hint">{client.text("The final circle was incomplete. The number of turns may differ.", "Последний круг сыгран не полностью. Число ходов может отличаться.")}</p>
            </Show>
        </section>
        <div class="game-grid round-grid report-grid">
            <section class="surface report">
                <div class="section-heading">
                    <h2>{client.text("Words played", "Слова партии")}</h2>
                    <button type="button" class="button compact" disabled=move || words_text().is_empty()
                        on:click=move |_| client.copy(words_text(), ("Word list copied.", "Список слов скопирован."))>{client.text("Copy list", "Скопировать список")}</button>
                </div>
                <div class="segmented report-filters" role="group" aria-label=client.text("Filter words", "Фильтр слов")>
                    <button type="button" aria-pressed=move || (filter.get() == Filter::All).to_string()
                        on:click=move |_| filter.set(Filter::All)>{client.text("All", "Все")}</button>
                    <button type="button" aria-pressed=move || (filter.get() == Filter::Guessed).to_string()
                        on:click=move |_| filter.set(Filter::Guessed)>{client.text("Guessed", "Отгаданные")}</button>
                    <button type="button" aria-pressed=move || (filter.get() == Filter::Missed).to_string()
                        on:click=move |_| filter.set(Filter::Missed)>{client.text("Not guessed", "Не отгадано")}</button>
                </div>
                <Show when=move || current_report().is_some() fallback=move || view! {
                    <p role="status">{move || if client.busy.get() { client.tr("Loading report…", "Загружаем отчёт…") } else { client.tr("The report is not available yet.", "Отчёт пока недоступен.") }}</p>
                    <button type="button" class="button" disabled=move || client.blocked()
                        on:click=move |_| client.game_command("get_report", json!({"offset": 0}))>{client.text("Load report", "Загрузить отчёт")}</button>
                }>
                    <ul class="report-list">
                        {move || groups().map(|words| words.into_iter().map(|group| {
                            let attempts = group.attempts;
                            let word = group.word.clone();
                            view! {
                                <li><DialogPanel client title={("Word notes", "Справка о слове")} trigger_class="report-word"
                                    trigger=Box::new(move || view! {
                                        <strong lang="en">{group.word}</strong>
                                        <span class="hint">{client.tr(format!("{} guessed / {} not guessed", group.guessed, group.missed), format!("{} отгадано / {} не отгадано", group.guessed, group.missed))}</span>
                                    }.into_any())>
                                    <strong lang="en">{word}</strong>
                                    <Glossary client details=group.details/>
                                    <ul class="report-attempts">{attempts.into_iter().map(|attempt| view! { <li>{attempt}</li> }).collect_view()}</ul>
                                </DialogPanel></li>
                            }
                        }).collect_view())}
                    </ul>
                    <Show when=move || groups().is_some_and(|groups| groups.is_empty())>
                        <p class="hint">{client.text("There are no words in this view yet.", "В этой выборке пока нет слов.")}</p>
                    </Show>
                    <Show when=move || current_report().and_then(|page| page.next_offset).is_some()>
                        <button type="button" class="button" disabled=move || client.blocked() on:click=move |_| {
                            if let Some(offset) = current_report().and_then(|page| page.next_offset) {
                                client.game_command("get_report", json!({"offset": offset}));
                            }
                        }>{client.text("Load more", "Загрузить ещё")}</button>
                    </Show>
                    <Show when=move || !words_text().is_empty()>
                        <DialogPanel client title={("Copy the list manually", "Список для ручного копирования")}>
                            <label class="field"><span class="sr-only">{client.text("Word list", "Список слов")}</span><textarea readonly rows="4" prop:value=words_text/></label>
                        </DialogPanel>
                    </Show>
                    {move || current_report().map(|page| page.items.into_iter()
                        .filter(|row| row.attempt.is_none() && row.end_reason == "disconnected")
                        .map(|row| view! { <p class="hint">{client.tr(format!("Circle {}, round {} was skipped because a player disconnected.", row.circle, row.round), format!("Круг {}, раунд {} пропущен из-за отключения игрока.", row.circle, row.round))}</p> })
                        .collect_view())}
                </Show>
            </section>
            <aside class="stack">
                <super::Standings client final_score=true/>
                <Show when=move || client.view(|state| state.me.is_teacher).unwrap_or(false)>
                    <button type="button" class="button primary" disabled=move || client.blocked()
                        on:click=move |_| client.game_command("return_to_lobby", json!({}))>{client.text("Back to lobby", "Вернуться в лобби")}</button>
                </Show>
            </aside>
        </div>
    }
}
