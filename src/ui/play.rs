use leptos::prelude::*;
use serde_json::json;

use super::{
    client::Client,
    dialog::DialogPanel,
    lobby::{CardEditor, EligibleCount, Members, SettingsEditor},
    model::{outcome, Attempt, Phase, Role},
    vocabulary::{mode_rule, mode_title, Glossary, WordFields, CUSTOM_CARDS_VISIBLE},
};

#[component]
pub(super) fn Play(client: Client) -> impl IntoView {
    let phase = Memo::new(move |_| client.phase());
    let teacher = move || client.view(|state| state.me.is_teacher).unwrap_or(false);
    let in_round = move || {
        matches!(
            phase.get(),
            Some(
                Phase::AwaitingReady
                    | Phase::Countdown
                    | Phase::Active
                    | Phase::Paused
                    | Phase::Review
            )
        )
    };

    view! {
        <section class="page-heading">
            <div class="section-heading">
                <h1>{move || match phase.get() {
                    Some(Phase::BetweenCircles) => client.tr("Between circles", "Перерыв между кругами"),
                    Some(Phase::HatExhausted) => client.tr("The hat is empty", "Шляпа пуста"),
                    Some(Phase::Review) => client.tr("Round review", "Проверка раунда"),
                    _ => client.tr("Game in progress", "Игра идёт"),
                }}</h1>
                <span class="pill">{move || client.view(|state| state.game.as_ref().map(|game| {
                    if phase.get() == Some(Phase::BetweenCircles) || phase.get() == Some(Phase::HatExhausted) {
                        client.tr(format!("Next: circle {} of {}", game.circle, game.circle_count), format!("Далее круг {} из {}", game.circle, game.circle_count))
                    } else {
                        client.tr(format!("Circle {} of {} · Round {}", game.circle, game.circle_count, game.round), format!("Круг {} из {} · Раунд {}", game.circle, game.circle_count, game.round))
                    }
                })).flatten().unwrap_or_default()}</span>
            </div>
        </section>
        <div class="game-grid round-grid play-grid">
            <div class="stack play-primary">
                <Show when=in_round fallback=move || view! { <Intermission client/> }>
                    <RoundPanel client/>
                </Show>
                <Show when=move || teacher() && in_round() && !client.embedded.get()>
                    <SettingsEditor client/>
                </Show>
            </div>
            <aside class="stack">
                <super::Standings client/>
                <Show when=teacher>
                    <section class="surface teacher-panel">
                        <h2>{client.text("Game controls", "Управление партией")}</h2>
                        <TeacherActions client/>
                    </section>
                </Show>
                <Show when=move || teacher() && in_round() && client.embedded.get()>
                    <SettingsEditor client/>
                </Show>
                <Members client/>
            </aside>
        </div>
    }
}

fn round_time(client: Client, now: f64) -> Option<(f64, f64)> {
    client
        .view(|state| {
            if !matches!(
                state.phase,
                Phase::Countdown | Phase::Active | Phase::Paused
            ) {
                return None;
            }
            let round = state.game.as_ref()?.round_info.as_ref()?;
            let max = if state.phase == Phase::Countdown
                || round.paused_phase == Some(Phase::Countdown)
            {
                3_000.0
            } else {
                state.settings.duration_sec as f64 * 1_000.0
            };
            let time = round.remaining_ms? as f64;
            let elapsed = if state.phase == Phase::Paused {
                0.0
            } else {
                (now - state.received_at).max(0.0)
            };
            Some(((time - elapsed).clamp(0.0, max), max))
        })
        .flatten()
}

#[component]
fn RoundPanel(client: Client) -> impl IntoView {
    let phase = Memo::new(move |_| client.phase());
    let role = Memo::new(move |_| client.view(|state| state.me.role));
    let pair_online = move || {
        client
            .view(|state| {
                state
                    .game
                    .as_ref()
                    .and_then(|game| game.round_info.as_ref())
                    .is_some_and(|round| state.pair_online(round))
            })
            .unwrap_or(false)
    };
    let role_label = move || match role.get() {
        Some(Role::Explainer) => client.tr("You explain", "Вы объясняете"),
        Some(Role::Guesser) => client.tr("You guess", "Вы отгадываете"),
        _ => client.tr("You’re watching", "Вы наблюдаете"),
    };
    let side_name = move |explaining: bool| {
        client
            .view(|state| {
                let round = state.game.as_ref()?.round_info.as_ref()?;
                Some(
                    state
                        .name(if explaining {
                            &round.explainer_id
                        } else {
                            &round.guesser_id
                        })
                        .to_owned(),
                )
            })
            .flatten()
            .unwrap_or_default()
    };
    let word = move || {
        client
            .view(|state| {
                state
                    .private
                    .as_ref()?
                    .current_card
                    .as_ref()
                    .map(|card| card.word.clone())
            })
            .flatten()
    };
    let mode = move || {
        client
            .view(|state| state.settings.words.mode)
            .unwrap_or(crate::vocabulary::Mode::Classic)
    };
    let submit_card = move |kind| {
        if let Some(id) = client
            .view(|state| {
                state
                    .private
                    .as_ref()?
                    .current_card
                    .as_ref()
                    .map(|card| card.attempt_id.clone())
            })
            .flatten()
        {
            client.round_command(kind, json!({"attempt_id": id}));
        }
    };
    let timer = Memo::new(move |_| round_time(client, client.now.get()));
    let has_time = move || timer.get().is_some_and(|(time, _)| time > 0.0);

    view! {
        <section class="surface round-panel">
            <div class="round-top">
                <span class="pill role-pill">{role_label}</span>
                <span class="pill">{move || mode_title(mode())}</span>
                <span class="hint">{client.text("In the hat: ", "В шляпе ")}{move || client.view(|state| state.game.as_ref().map(|game| game.hat_remaining)).flatten().unwrap_or_default()}</span>
            </div>
            <div class="versus">
                <div><small>{client.text("Explains", "Объясняет")}</small><strong>{move || side_name(true)}</strong></div>
                <span aria-hidden="true">"→"</span>
                <div><small>{client.text("Guesses", "Отгадывает")}</small><strong>{move || side_name(false)}</strong></div>
            </div>
            <Show when=move || timer.get().is_some()>
                <div class="clock" class:clock-low=move || matches!(phase.get(), Some(Phase::Active)) && timer.get().is_some_and(|(time, _)| time <= 5_000.0)>
                    <div class="clock-label"><span>{move || match phase.get() {
                        Some(Phase::Countdown) => client.tr("Starting in", "До начала"),
                        Some(Phase::Paused) => client.tr("Paused", "Пауза"),
                        _ => client.tr("Time left", "Осталось"),
                    }}</span>
                    <span class="clock-time" role="timer" aria-label=client.text("Time remaining", "Оставшееся время")>
                        {move || {
                            let seconds = timer.get().map_or(0, |(time, _)| (time / 1000.0).ceil() as u64);
                            format!("{}:{:02}", seconds / 60, seconds % 60)
                        }}
                    </span></div>
                    <div class="timer-track" aria-hidden="true"><div
                        style:transform=move || format!("scaleX({})", timer.get().map_or(0.0, |(time, max)| time / max))>
                    </div></div>
                </div>
            </Show>
            <div class="round-main" aria-live="polite">
                {move || match phase.get() {
                    Some(Phase::AwaitingReady) => view! {
                        <div class="round-prompt">
                            <h2>{move || if role.get() == Some(Role::Explainer) { client.tr("Ready to explain?", "Готовы объяснять?") } else { client.tr("Waiting for the explainer", "Ждём готовности") }}</h2>
                            <p>{move || if !pair_online() { client.tr("One of the players is offline.", "Один из игроков пары сейчас не в сети.") } else if role.get() == Some(Role::Explainer) {
                                client.tr("The first word will appear after a short countdown.", "После короткого отсчёта откроется первое слово.")
                            } else { client.tr("The round starts when the explainer is ready.", "Раунд начнётся, когда объясняющий будет готов.") }}</p>
                            <Show when=move || role.get() == Some(Role::Explainer)>
                                <button type="button" class="button primary" disabled=move || client.blocked() || !pair_online()
                                    on:click=move |_| client.round_command("ready", json!({}))>{client.text("Ready", "Готов")}</button>
                            </Show>
                        </div>
                    }.into_any(),
                    Some(Phase::Countdown) => view! {
                        <div class="round-prompt"><h2>{client.text("Get ready", "Приготовьтесь")}</h2><p>{client.text("The word will appear when the round starts.", "Слово откроется с началом раунда.")}</p></div>
                    }.into_any(),
                    Some(Phase::Active | Phase::Paused) => view! {
                        <div class="active-round">
                        <Show when=move || word().is_some() fallback=move || view! {
                            <div class="round-prompt">
                                <h2>{move || if phase.get() == Some(Phase::Paused) { client.tr("Round paused", "Раунд приостановлен") } else if role.get() == Some(Role::Guesser) { client.tr("It’s your turn to guess", "Ваша очередь угадывать") } else { client.tr("Another pair is playing", "Сейчас играет другая пара") }}</h2>
                                <p>{move || if phase.get() == Some(Phase::Paused) { client.tr("The host will resume the round.", "Продолжение запустит ведущий.") } else if role.get() == Some(Role::Guesser) { client.tr("Say your guesses aloud in English.", "Называйте догадки вслух по-английски.") } else { client.tr("Watch the clock and the round score.", "Следите за временем и счётом раунда.") }}</p>
                            </div>
                        }>
                            <div class="word-card" class:long-word=move || word().is_some_and(|text| text.chars().count() > 32)>
                                <small>{client.text("Current word", "Текущее слово")}</small>
                                <strong lang="en" data-testid="current-word">{move || word().unwrap_or_default()}</strong>
                            </div>
                            {move || client.view(|state| {
                                let card = state.private.as_ref()?.current_card.as_ref()?;
                                (!card.taboo_words.is_empty()).then(|| card.taboo_words.clone())
                            }).flatten().map(|words| view! {
                                <div class="taboo-panel">
                                    <strong>{client.text("Forbidden words", "Запрещённые слова")}</strong>
                                    <ul class="taboo-list" lang="en">{words.into_iter().map(|word| view! { <li class="pill">{word}</li> }).collect_view()}</ul>
                                </div>
                            })}
                            {move || client.view(|state| state.private.as_ref()?.current_card.as_ref()?.details.clone()).flatten().map(|details| view! {
                                <div class="round-word-notes"><DialogPanel client title={("Word notes", "Справка о слове")}>
                                    <Glossary client details/>
                                </DialogPanel></div>
                            })}
                        </Show>
                        <Show when=move || role.get() == Some(Role::Explainer) && phase.get() == Some(Phase::Active) && word().is_some()>
                            <div class="round-actions">
                                <button type="button" class="button success" disabled=move || client.blocked() || !has_time()
                                    on:click=move |_| submit_card("word_guessed")>{client.text("Guessed", "Отгадано")}</button>
                                <button type="button" class="button danger" disabled=move || client.blocked() || !has_time()
                                    on:click=move |_| submit_card("round_failed")>{client.text("Failed", "Провал")}</button>
                            </div>
                        </Show>
                        <Show when=move || phase.get() == Some(Phase::Paused)>
                            <p class="hint pause-note">{move || client.view(|state| {
                                state.game.as_ref()?.round_info.as_ref()?.pause_reason.as_deref()
                                    .map(|reason| if reason == "disconnected" { client.tr("Paused because a player disconnected.", "Пауза из-за отключения игрока.") } else { client.tr("The host paused the round.", "Ведущий поставил раунд на паузу.") })
                            }).flatten().unwrap_or(client.tr("The round is paused.", "Раунд на паузе."))}</p>
                        </Show>
                        </div>
                    }.into_any(),
                    Some(Phase::Review) => view! { <Review client/> }.into_any(),
                    _ => ().into_any(),
                }}
            </div>
            <p class="hint round-rule">{move || { let (en, ru) = mode_rule(mode()); client.tr(en, ru) }}</p>
            <footer class="round-footer">
                <span>{move || client.view(|state| state.game.as_ref()?.round_info.as_ref().map(|round| {
                    client.tr(format!("Guessed {} of {}", round.guessed_count, round.shown_count), format!("Отгадано {} из {}", round.guessed_count, round.shown_count))
                })).flatten().unwrap_or_default()}</span>
                {move || client.view(|state| {
                    let (next, guesser) = state.game.as_ref()?.next_pair()?;
                    Some(client.tr(format!("Next: {} → {}", state.name(next), state.name(guesser)), format!("Дальше: {} → {}", state.name(next), state.name(guesser))))
                }).flatten().map(|next| view! { <span class="next-pair">{next}</span> })}
                <super::Rules client/>
            </footer>
        </section>
    }
}

#[component]
fn TeacherActions(client: Client) -> impl IntoView {
    let phase = Memo::new(move |_| client.phase());
    let offline = move || {
        client
            .view(|state| {
                state
                    .game
                    .as_ref()
                    .and_then(|game| game.round_info.as_ref())
                    .is_some_and(|round| !state.pair_online(round))
            })
            .unwrap_or(false)
    };

    view! {
        <div class="teacher-actions">
            <Show when=move || matches!(phase.get(), Some(Phase::Countdown | Phase::Active))>
                <button type="button" class="button compact" disabled=move || client.blocked()
                    on:click=move |_| client.round_command("pause_round", json!({}))>{client.text("Pause", "Пауза")}</button>
            </Show>
            <Show when=move || phase.get() == Some(Phase::Paused)>
                <button type="button" class="button compact" disabled=move || client.blocked() || offline()
                    on:click=move |_| client.round_command("resume_round", json!({}))>{client.text("Resume round", "Продолжить раунд")}</button>
                <super::ConfirmButton client label={("Restart round", "Начать раунд заново")} prompt={("Reset this round’s results?", "Сбросить результаты текущего раунда?")}
                    action=Callback::new(move |_| client.round_command("cancel_round", json!({})))/>
            </Show>
            <Show when=move || phase.get() == Some(Phase::AwaitingReady) && offline()>
                <super::ConfirmButton client label={("Skip unavailable pair", "Пропустить недоступную пару")} prompt={("This turn will end with no points.", "Этот ход завершится без очков.")}
                    action=Callback::new(move |_| client.round_command("skip_unavailable_round", json!({"reason": "disconnected"})))/>
            </Show>
            <super::ConfirmButton client label={("End game", "Завершить партию")} prompt={("End the game early?", "Завершить игру досрочно?")}
                action=Callback::new(move |_| client.game_command("finish_game", json!({}))) />
        </div>
    }
}

#[component]
fn Intermission(client: Client) -> impl IntoView {
    let smaller = RwSignal::new(false);
    let empty = move || client.phase() == Some(Phase::HatExhausted);
    let teacher = move || client.view(|state| state.me.is_teacher).unwrap_or_default();
    let next_circle = move || {
        client
            .view(|state| {
                state.phase == Phase::BetweenCircles
                    || state.game.as_ref().is_some_and(|game| game.between_circles)
            })
            .unwrap_or(false)
    };
    let pending = move || {
        client
            .view(|state| state.pending_settings.is_some())
            .unwrap_or(false)
    };
    let refill = move || empty() && !(next_circle() && pending());
    let effective = Memo::new(move |_| {
        client
            .view(|state| state.settings.words.clone())
            .unwrap_or_default()
    });
    let words = RwSignal::new(effective.get_untracked());
    Effect::new(move |_| words.set(effective.get()));
    view! {
        <section class="surface intermission">
            <h2>{move || if empty() { client.tr("More words needed", "Нужны новые слова") } else { client.tr("Next pair", "Следующая пара") }}</h2>
            <p>{move || if empty() {
                client.tr("The host can adjust the filters, refill the hat, or end the game.", "Ведущий может изменить фильтры, пополнить шляпу или завершить партию.").to_owned()
            } else {
                client.view(|state| {
                    let game = state.game.as_ref()?;
                    let (from, to) = game.pair_at(game.circle, game.round)?;
                    Some(client.tr(format!("{} explains for {}.", state.name(from), state.name(to)), format!("{} объясняет для {}.", state.name(from), state.name(to))))
                }).flatten().unwrap_or_default()
            }}</p>
            <Show when=move || client.view(|state| state.pending_settings.is_some()).unwrap_or(false)>
                <p class="hint">{client.text("Settings saved for the next circle.", "Настройки на следующий круг сохранены.")}</p>
            </Show>
            <Show when=teacher>
                <EligibleCount client/>
                <Show when=refill><WordFields client words show_mode=false/></Show>
                <label class="check"><input type="checkbox" prop:checked=move || smaller.get()
                    on:change=move |event| smaller.set(event_target_checked(&event))/>{client.text("Continue with fewer cards if needed", "Продолжить с меньшим набором, если слов не хватит")}</label>
                <button type="button" class="button primary" disabled=move || client.blocked() || (refill() && !words.with(|options| options.valid()))
                    on:click=move |_| {
                        let mut payload = json!({"allow_smaller_hat": smaller.get_untracked()});
                        if refill() {
                            let values = words.get_untracked();
                            payload["settings"] = json!({"source": values.source, "levels": values.levels,
                                "include_unleveled": values.include_unleveled, "topics": values.topics});
                            client.game_command("refill_hat", payload);
                        } else {
                            client.game_command("start_next_circle", payload);
                        }
                    }>
                    {move || if refill() { client.tr("Refill the hat", "Пополнить шляпу") } else { client.tr("Start next circle", "Начать следующий круг") }}
                </button>
            </Show>
        </section>
        <Show when=move || teacher() && next_circle()><SettingsEditor client/></Show>
        <Show when=move || CUSTOM_CARDS_VISIBLE && teacher()><CardEditor client/></Show>
    }
}

#[component]
fn Review(client: Client) -> impl IntoView {
    let offset = RwSignal::new(0usize);
    let version = Memo::new(move |_| {
        client
            .view(|state| {
                let game = state.game.as_ref()?;
                let round = game.round_info.as_ref()?;
                state.private.as_ref()?.review_attempts.as_ref()?;
                Some((game.id.clone(), round.id.clone(), round.review_version?))
            })
            .flatten()
    });
    Effect::new(move |_| {
        let selected = offset.get();
        let current = version.get();
        if selected > 0 && current.is_some() && !client.blocked() {
            let loaded = client.review.with(|page| {
                page.as_ref().is_some_and(|page| {
                    current.as_ref().is_some_and(|(game, round, version)| {
                        &page.game_id == game
                            && &page.round_id == round
                            && page.review_version == *version
                            && page.offset == selected
                    })
                })
            });
            if !loaded && client.error.get().is_none() {
                client.round_command("get_review", json!({"offset": selected}));
            }
        }
    });
    let items = move || -> Option<(Vec<Attempt>, Option<usize>)> {
        let selected = offset.get();
        if selected == 0 {
            return client
                .view(|state| {
                    state.private.as_ref().and_then(|data| {
                        data.review_attempts
                            .clone()
                            .map(|attempts| (attempts, data.review_next_offset))
                    })
                })
                .flatten();
        }
        let (game, round, revision) = version.get()?;
        client.review.with(|page| {
            page.as_ref()
                .filter(|page| {
                    page.game_id == game
                        && page.round_id == round
                        && page.review_version == revision
                        && page.offset == selected
                })
                .map(|page| (page.items.clone(), page.next_offset))
        })
    };
    let can_confirm = move || {
        client
            .view(|state| state.me.is_teacher || state.me.role == Role::Explainer)
            .unwrap_or(false)
    };
    let reason = move || {
        client
            .view(|state| {
                Some(outcome(
                    state
                        .game
                        .as_ref()?
                        .round_info
                        .as_ref()?
                        .end_reason
                        .as_deref(),
                ))
            })
            .flatten()
            .unwrap_or(outcome(None))
    };

    view! {
        <div class="review">
            <h2>{move || { let (en, ru) = reason(); client.tr(en, ru) }}</h2>
            <Show when=move || version.get().is_some() fallback=move || view! {
                <p class="hint">{client.text("The explainer or host confirms the results.", "Объясняющий или ведущий подтверждает результаты.")}</p>
            }>
                <p class="hint">{move || if client.view(|state| state.game.as_ref()?.round_info.as_ref().map(|round| round.end_reason.as_deref() == Some("timeout"))).flatten().unwrap_or(false) { client.tr("You can count the final guess here.", "Здесь можно учесть последнюю догадку.") } else { client.tr("Check the answers before awarding points.", "Проверьте отметки перед начислением очков.") }}</p>
                <ul class="review-list">
                    {move || items().map(|(items, _)| items.into_iter().map(|attempt| view! {
                        <li><label class="check">
                            <input type="checkbox" prop:checked=attempt.guessed disabled=move || client.blocked()
                                on:change=move |event| client.round_command("edit_attempt", json!({
                                    "attempt_id": attempt.attempt_id, "guessed": event_target_checked(&event)
                                }))/>
                            <span lang="en">{attempt.word}</span>
                        </label></li>
                    }).collect_view())}
                </ul>
                <div class="actions">
                    <Show when={move || offset.get() > 0}>
                        <button type="button" class="button compact" disabled=move || client.blocked()
                            on:click=move |_| { client.error.set(None); offset.update(|offset| *offset = offset.saturating_sub(50)); }>{client.text("Previous", "Предыдущие")}</button>
                    </Show>
                    <Show when=move || items().and_then(|(_, next)| next).is_some()>
                        <button type="button" class="button compact" disabled=move || client.blocked() on:click=move |_| {
                            if let Some(next) = items().and_then(|(_, next)| next) { client.error.set(None); offset.set(next); }
                        }>{client.text("Next", "Следующие")}</button>
                    </Show>
                </div>
            </Show>
            <Show when=can_confirm>
                <button type="button" class="button primary" disabled=move || client.blocked()
                    on:click=move |_| {
                        if let Some(version) = client.view(|state| state.game.as_ref()?.round_info.as_ref()?.review_version).flatten() {
                            client.round_command("confirm_round", json!({"expected_review_version": version}));
                        }
                    }>{client.text("Confirm results", "Подтвердить результаты")}</button>
            </Show>
        </div>
    }
}
