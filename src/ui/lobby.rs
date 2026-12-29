use leptos::prelude::*;
use serde_json::json;

use super::{
    client::Client,
    model::{AllPairs, Circles, Member, Phase, Settings},
};

#[component]
pub(super) fn Lobby(client: Client) -> impl IntoView {
    let smaller = RwSignal::new(false);
    let settings_dirty = RwSignal::new(false);
    let teacher = move || client.view(|state| state.me.is_teacher).unwrap_or(false);
    let can_start = move || {
        client
            .view(|state| {
                let players = state.lobby_players().count();
                players >= 2
                    && state.custom_card_count > 0
                    && !settings_dirty.get()
                    && (state.custom_card_count >= state.settings.hat_size as usize
                        || smaller.get())
            })
            .unwrap_or(false)
    };

    view! {
        <section class="page-heading">
            <h1>{client.text("Lobby", "Лобби")}</h1>
            <p>{move || if client.view(|state| state.me.is_teacher).unwrap_or(false) {
                client.tr("Share the code and prepare words for the first round.", "Поделитесь кодом и подготовьте слова к первому раунду.")
            } else {
                client.tr("You’re in the room. The host will start when everyone is ready.", "Вы в комнате. Ведущий начнёт партию, когда все будут готовы.")
            }}</p>
        </section>
        <div class="game-grid lobby-grid">
            <div class="lobby-members">
                <Members client/>
            </div>
            <div class="stack lobby-config">
                <Show when=teacher
                    fallback=move || view! { <section class="surface room-wait"><h2>{client.text("Waiting to start", "Ожидаем начала")}</h2><p>{client.text("Share the room code to invite more players.", "Пока можно позвать остальных игроков по коду комнаты.")}</p><super::Rules client/></section> }>
                    <SettingsEditor client lobby=true dirty_state=settings_dirty/>
                    <CardEditor client/>
                </Show>
            </div>
            <Show when=teacher>
                    <section class="surface start-panel">
                        <div class="section-heading">
                            <h2>{client.text("Start the game", "Начало партии")}</h2>
                            <span class="pill">{move || client.view(|state| state.lobby_players().count()).unwrap_or_default()}{client.text(" playing", " в игре")}</span>
                        </div>
                        <Show when=move || client.view(|state| state.lobby_players().count() < 2).unwrap_or(false)>
                            <p class="hint">{client.text("At least two active players are needed.", "Нужно минимум два активных игрока.")}</p>
                        </Show>
                        <Show when=move || client.view(|state| state.custom_card_count == 0).unwrap_or(false)>
                            <p class="hint">{client.text("Add cards to the hat.", "Добавьте карточки в шляпу.")}</p>
                        </Show>
                        <Show when=move || client.view(|state| state.custom_card_count > 0 && state.custom_card_count < state.settings.hat_size as usize).unwrap_or(false)>
                            <label class="check"><input type="checkbox" prop:checked=move || smaller.get()
                                on:change=move |e| smaller.set(event_target_checked(&e))/>{client.text("Start with fewer cards", "Начать с меньшим набором")}</label>
                        </Show>
                        <Show when=move || settings_dirty.get()>
                            <p class="hint">{client.text("Save your settings before starting.", "Сохраните изменённые настройки перед стартом.")}</p>
                        </Show>
                        <button type="button" class="button primary full" disabled=move || client.blocked() || !can_start()
                            on:click=move |_| client.send("start_game", json!({"allow_smaller_hat": smaller.get_untracked()}))>
                            {client.text("Start game", "Начать игру")}
                        </button>
                    </section>
            </Show>
        </div>
    }
}

#[component]
pub(super) fn Members(client: Client) -> impl IntoView {
    let members = Memo::new(move |_| {
        client
            .view(|state| state.session.members.clone())
            .unwrap_or_default()
    });
    let teacher = Memo::new(move |_| {
        client
            .view(|state| state.session.teacher_id.clone())
            .unwrap_or_default()
    });
    let am_teacher = move || client.view(|state| state.me.is_teacher).unwrap_or(false);
    let lobby = move || client.phase() == Some(Phase::Lobby);
    let disconnected_teacher =
        move || {
            client
                .view(|state| {
                    !state.me.is_teacher
                        && state.game.as_ref().is_none_or(|game| {
                            state.phase == Phase::Finished
                                || game.ordered_player_ids.contains(&state.me.id)
                        })
                        && state.session.members.iter().any(|member| {
                            member.id == state.session.teacher_id && !member.connected
                        })
                })
                .unwrap_or(false)
        };

    view! {
        <section class="surface member-panel">
            <div class="section-heading">
                <h2>{client.text("Participants", "Участники")}</h2><span class="pill">{move || members.get().len()}</span>
            </div>
            <Show when=move || am_teacher() && lobby()>
                <div class="lobby-options">
                    <label class="check">
                        <input type="checkbox" disabled=move || client.blocked()
                            prop:checked=move || client.view(|state| state.teacher_participates).unwrap_or(false)
                            on:change=move |e| client.send("set_teacher_participation", json!({"participate": event_target_checked(&e)}))/>
                        {client.text("I’m playing too", "Я тоже играю")}
                    </label>
                    <button type="button" class="button compact" disabled=move || client.blocked()
                        on:click=move |_| client.send("shuffle_players", json!({}))>{client.text("Shuffle", "Перемешать")}</button>
                </div>
            </Show>
            <ul class="member-list">
                <For each=move || members.get() key=|member| (member.id.clone(), member.name.clone(), member.connected)
                    children=move |member| view! { <MemberRow client member teacher/> }/>
            </ul>
            <Show when=disconnected_teacher>
                <div class="claim-teacher">
                    <p class="hint">{client.text("Another player can take over after the host has been offline for one minute.", "Если ведущий отсутствует больше минуты, управление может взять другой участник.")}</p>
                    <button type="button" class="button compact" disabled=move || client.blocked()
                        on:click=move |_| client.send("claim_teacher", json!({}))>{client.text("Become host", "Стать ведущим")}</button>
                </div>
            </Show>
        </section>
    }
}

#[component]
fn MemberRow(client: Client, member: Member, teacher: Memo<String>) -> impl IntoView {
    let id = StoredValue::new(member.id);
    let is_teacher = move || teacher.get() == id.get_value();
    let me = move || {
        client
            .view(|state| state.me.id == id.get_value())
            .unwrap_or(false)
    };
    let options = move || {
        client
            .view(|state| state.me.is_teacher && state.me.id != id.get_value())
            .unwrap_or(false)
    };
    let is_lobby = move || client.phase() == Some(Phase::Lobby);
    let plays = move || {
        client
            .view(|state| {
                if let Some(game) = &state.game {
                    game.ordered_player_ids.contains(&id.get_value())
                } else {
                    state
                        .lobby_players()
                        .any(|member| member.id == id.get_value())
                }
            })
            .unwrap_or(false)
    };
    let position = move || {
        client
            .view(|state| {
                let ids = state
                    .lobby_players()
                    .map(|member| &member.id)
                    .collect::<Vec<_>>();
                ids.iter()
                    .position(|entry| ***entry == id.get_value())
                    .map(|index| (index, ids.len()))
            })
            .flatten()
    };
    let shift = move |up: bool| {
        if let Some((mut order, index)) = client
            .view(|state| {
                let order = state
                    .lobby_players()
                    .map(|member| member.id.clone())
                    .collect::<Vec<_>>();
                let index = order.iter().position(|entry| *entry == id.get_value())?;
                Some((order, index))
            })
            .flatten()
        {
            let other = if up {
                index.checked_sub(1)
            } else {
                (index + 1 < order.len()).then_some(index + 1)
            };
            if let Some(other) = other {
                order.swap(index, other);
                client.send("reorder_players", json!({"ordered_ids": order}));
            }
        }
    };
    let name = StoredValue::new(member.name.clone());

    view! {
        <li>
            <div class="member-main">
                <span class="avatar" aria-hidden="true">{member.name.chars().next().unwrap_or('?').to_uppercase().to_string()}</span>
                <div class="member-copy">
                    <strong>{member.name}</strong>
                    <small class="member-meta">
                        {move || is_teacher().then_some(client.tr("Host · ", "Ведущий · "))}
                        {move || if plays() { client.tr("Player", "Игрок") } else { client.tr("Spectator", "Наблюдатель") }}
                        {move || me().then_some(client.tr(" · You", " · Вы"))}
                    </small>
                </div>
                <span class="member-status" class:present=member.connected>
                    {move || if member.connected { client.tr("Online", "В сети") } else { client.tr("Offline", "Не в сети") }}
                </span>
            </div>
            <Show when=move || client.view(|state| state.me.is_teacher).unwrap_or(false) && is_lobby() && plays()>
                <div class="member-order">
                    <button type="button" class="button compact icon" aria-label=move || client.tr(format!("Move {} up", name.get_value()), format!("Поднять {}", name.get_value()))
                        disabled=move || client.blocked() || position().is_none_or(|(index, _)| index == 0)
                        on:click=move |_| shift(true)>"↑"</button>
                    <button type="button" class="button compact icon" aria-label=move || client.tr(format!("Move {} down", name.get_value()), format!("Опустить {}", name.get_value()))
                        disabled=move || client.blocked() || position().is_none_or(|(index, len)| index + 1 == len)
                        on:click=move |_| shift(false)>"↓"</button>
                </div>
            </Show>
            <Show when=options>
                <details class="member-actions">
                    <summary aria-label=client.text("Participant actions", "Действия с участником")>"•••"</summary>
                    <div class="menu-popover surface">
                        <button type="button" class="button compact" disabled=move || client.blocked() || !member.connected
                            on:click=move |_| client.send("transfer_teacher", json!({"target_id": id.get_value()}))>
                            {client.text("Transfer host role", "Передать управление")}
                        </button>
                        <Show when=is_lobby>
                            <super::ConfirmButton client label={("Remove from room", "Удалить из комнаты")} prompt={("Remove this participant?", "Удалить участника?")}
                                action=Callback::new(move |_| client.send("remove_member", json!({"target_id": id.get_value()})))/>
                        </Show>
                    </div>
                </details>
            </Show>
        </li>
    }
}

#[component]
pub(super) fn SettingsEditor(
    client: Client,
    #[prop(default = false)] lobby: bool,
    #[prop(optional)] dirty_state: Option<RwSignal<bool>>,
) -> impl IntoView {
    let effective = Memo::new(move |_| {
        client
            .view(|state| state.pending_settings.unwrap_or(state.settings))
            .unwrap_or_default()
    });
    let draft = RwSignal::new(effective.get_untracked());
    Effect::new(move |_| draft.set(effective.get()));
    let dirty = move || draft.get() != effective.get();
    if let Some(signal) = dirty_state {
        Effect::new(move |_| signal.set(dirty()));
    }
    let max_circles = move || {
        client
            .view(|state| state.lobby_players().count().saturating_sub(1).max(1))
            .unwrap_or(1)
    };

    view! {
        <details class="surface settings-editor" open=lobby>
            <summary><span>{client.text("Game settings", "Настройки партии")}</span><small>"Classic"</small></summary>
            <div class="settings-fields">
                <div class="field-grid">
                    <label class="field"><span>{client.text("Round length (sec)", "Раунд, сек.")}</span>
                        <input type="number" min="15" max="120" prop:value=move || draft.get().duration_sec.to_string()
                            on:input=move |e| draft.update(|settings| settings.duration_sec = event_target_value(&e).parse().unwrap_or_default())/>
                    </label>
                    <label class="field"><span>{client.text("Hat size", "Размер шляпы")}</span>
                        <input type="number" min="10" max="300" prop:value=move || draft.get().hat_size.to_string()
                            on:input=move |e| draft.update(|settings| settings.hat_size = event_target_value(&e).parse().unwrap_or_default())/>
                    </label>
                    <Show when=move || lobby>
                        <label class="field"><span>{client.text("Circles", "Круги")}</span>
                            <select prop:value=move || match draft.get().circles {
                                Some(Circles::Count(n)) => n.to_string(),
                                _ => "all_pairs".to_owned(),
                            } on:change=move |e| draft.update(|settings| {
                                settings.circles = Some(event_target_value(&e).parse().map_or(Circles::All(AllPairs::AllPairs), Circles::Count));
                            })>
                                <option value="all_pairs">{client.text("All pairs", "Все пары")}</option>
                                <For each=move || 1..=max_circles() key=|n| *n
                                    children=|n| view! { <option value=n.to_string()>{n}</option> }/>
                            </select>
                        </label>
                    </Show>
                </div>
                <label class="check">
                    <input type="checkbox" prop:checked=move || draft.get().return_unmatched
                        on:change=move |e| draft.update(|settings| settings.return_unmatched = event_target_checked(&e))/>
                    {client.text("Return unguessed words", "Возвращать неотгаданные слова")}
                </label>
                <label class="check">
                    <input type="checkbox" prop:checked=move || draft.get().refill_on_empty
                        on:change=move |e| draft.update(|settings| settings.refill_on_empty = event_target_checked(&e))/>
                    {client.text("Refill the hat when empty", "Пополнять пустую шляпу")}
                </label>
                <Show when=move || !lobby>
                    <p class="hint">{client.text("Settings take effect at the start of the next circle.", "Настройки вступят в силу в начале следующего круга.")}</p>
                </Show>
                <button type="button" class="button" disabled=move || client.blocked() || !dirty() on:click=move |_| {
                    let mut settings: Settings = draft.get_untracked();
                    if !lobby { settings.circles = None; }
                    if !(15..=120).contains(&settings.duration_sec) || !(10..=300).contains(&settings.hat_size) {
                        client.fail("Round length must be 15–120 seconds and hat size must be 10–300.", "Длительность раунда должна быть от 15 до 120 секунд, размер шляпы — от 10 до 300.");
                        return;
                    }
                    let payload = json!({"settings": settings});
                    if lobby { client.send("update_settings", payload); } else { client.game_command("update_settings", payload); }
                }>{client.text("Save settings", "Сохранить настройки")}</button>
            </div>
        </details>
    }
}

#[component]
pub(super) fn CardEditor(client: Client) -> impl IntoView {
    let words = RwSignal::new(String::new());
    let replace = RwSignal::new(false);
    let save = move || {
        let source = words.get_untracked();
        let mut cards = Vec::new();
        for (index, word) in source.lines().enumerate() {
            let word = word.trim();
            if word.is_empty() {
                continue;
            }
            if word.chars().count() > 80 || word.chars().any(char::is_control) {
                client.fail(
                    format!(
                        "Line {} must have no more than 80 characters and no control characters.",
                        index + 1
                    ),
                    format!(
                        "Строка {} должна содержать не более 80 символов без управляющих знаков.",
                        index + 1
                    ),
                );
                return;
            }
            cards.push(json!({"word": word}));
        }
        if cards.is_empty() || cards.len() > 1_000 {
            client.fail(
                "Add 1–1,000 words or phrases, one per line.",
                "Добавьте от 1 до 1 000 слов или выражений, по одному на строку.",
            );
            return;
        }
        let game = client.snapshot.with_untracked(|snapshot| {
            snapshot.as_ref()?.game.as_ref().map(|game| game.id.clone())
        });
        let batches = cards
            .chunks(100)
            .enumerate()
            .map(|(index, batch)| {
                let mut payload =
                    json!({"cards": batch, "replace": index == 0 && replace.get_untracked()});
                if let Some(id) = &game {
                    payload["game_id"] = json!(id);
                }
                ("upsert_custom_cards", payload)
            })
            .collect();
        client.send_many(batches);
    };

    view! {
        <section class="surface card-editor">
            <div class="section-heading">
                <h2>{client.text("Host’s cards", "Карточки преподавателя")}</h2>
                <span class="pill">{move || client.view(|state| state.custom_card_count).unwrap_or_default()}</span>
            </div>
            <label class="field">
                <span>{client.text("Words and phrases", "Список слов и выражений")}</span>
                <textarea rows="4" spellcheck="false" placeholder="apple\ntake a break\nsunshine"
                    prop:value=move || words.get() on:input=move |e| words.set(event_target_value(&e))/>
            </label>
            <p class="hint">{client.text("One word or phrase per line.", "По одному слову или выражению на строку.")}</p>
            <label class="check">
                <input type="checkbox" prop:checked=move || replace.get()
                    on:change=move |e| replace.set(event_target_checked(&e))/>
                {client.text("Replace the previous set", "Заменить прежний набор")}
            </label>
            <button type="button" class="button" disabled=move || client.blocked() || words.with(|text| text.trim().is_empty())
                on:click=move |_| save()>{client.text("Save list", "Сохранить список")}</button>
        </section>
    }
}
