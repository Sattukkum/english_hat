mod client;
mod dropdown;
mod lobby;
mod model;
mod play;
mod report;
mod vocabulary;

use leptos::prelude::*;
use serde_json::json;

use crate::app::GAME_TITLE;

use client::{Client, Connection, Label, Language};
use lobby::Lobby;
use model::Phase;
use play::Play;
use report::FinalReport;

#[component]
pub(crate) fn GamePage() -> impl IntoView {
    let client = Client::new();
    let connection = Memo::new(move |_| client.status.get());
    let screen = Memo::new(move |_| match client.phase() {
        Some(Phase::Lobby) => 1,
        Some(Phase::Finished) => 3,
        Some(_) => 2,
        None => 0,
    });

    view! {
        <div class="game-app">
            <header class="site-header">
                <div class="site-header-inner">
                    <div class="brand">
                        <img class="brand-mark" src="/hat-icon.png" alt="" width="36" height="36"/>
                        {GAME_TITLE}
                    </div>
                    <div class="header-actions">
                    <Show when=move || connection.get() != Connection::Landing>
                        <span class="connection" class:connected=move || connection.get() == Connection::Online role="status">
                            {move || match connection.get() {
                                Connection::Online => client.tr("Online", "В сети"),
                                Connection::Reconnecting => client.tr("Reconnecting", "Переподключение"),
                                Connection::Replaced => client.tr("Open in another tab", "Открыто в другой вкладке"),
                                _ => client.tr("Connecting", "Подключение"),
                            }}
                        </span>
                    </Show>
                    <button type="button" class="button compact language-switch"
                        aria-label=client.text("Switch interface to Russian", "Переключить интерфейс на английский")
                        disabled=move || !client.hydrated.get()
                        on:click=move |_| client.toggle_language()>
                        {move || if client.language.get() == Language::English { "RU" } else { "EN" }}
                    </button>
                    </div>
                </div>
            </header>
            <main class="game-main">
                <Show when=move || client.error.get().is_some()>
                    <p class="message error" role="alert">{move || client.error.get().map(|(en, ru)| client.tr(en, ru)).unwrap_or_default()}</p>
                </Show>
                <Show when=move || client.notice.get().is_some()>
                    <p class="message notice" role="status">{move || client.notice.get().map(|(en, ru)| client.tr(en, ru)).unwrap_or_default()}</p>
                </Show>
                <Show when=move || connection.get() == Connection::Reconnecting
                    && client.show_recovery.get() && client.recovery_text.with(Option::is_some)>
                    <section class="surface recovery-panel" aria-labelledby="connection-lost-title">
                        <h2 id="connection-lost-title">{client.text("Connection lost", "Соединение потеряно")}</h2>
                        <p class="hint">{client.text("We’re still trying to reconnect. Keep these private recovery details if you need to rejoin manually.", "Переподключение продолжается. Сохраните секретные данные, если понадобится вернуться в комнату вручную.")}</p>
                        <RecoveryDetails client/>
                    </section>
                </Show>
                {move || match screen.get() {
                    1 => view! { <RoomHeader client/> <Lobby client/> }.into_any(),
                    2 => view! { <RoomHeader client/> <Play client/> }.into_any(),
                    3 => view! { <RoomHeader client/> <FinalReport client/> }.into_any(),
                    _ => view! { <Entrance client/> }.into_any(),
                }}
            </main>
        </div>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EntranceMode {
    Join,
    Create,
    Restore,
}

#[component]
fn Entrance(client: Client) -> impl IntoView {
    let mode = RwSignal::new(EntranceMode::Join);
    let name = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let recovery = RwSignal::new(String::new());
    let waiting = move || {
        matches!(
            client.status.get(),
            Connection::Joining | Connection::Reconnecting
        )
    };
    let disabled = move || !client.hydrated.get() || waiting();
    let submit = move || match mode.get_untracked() {
        EntranceMode::Restore => client.recover(recovery.get_untracked()),
        EntranceMode::Join | EntranceMode::Create => client.authenticate(
            mode.get_untracked() == EntranceMode::Create,
            name.get_untracked(),
            code.get_untracked(),
        ),
    };
    let enter = move |event: leptos::ev::KeyboardEvent| {
        if event.key() == "Enter" && !event.is_composing() {
            event.prevent_default();
            submit();
        }
    };

    view! {
        <div class="landing">
            <section class="landing-copy" aria-labelledby="landing-title">
                <h1 id="landing-title">{GAME_TITLE}</h1>
                <p class="intro">{client.text("Describe words in English and guess them with a partner.", "Объясняйте слова на английском и угадывайте их в паре.")}</p>
                <div class="entry-panel surface">
                    <Show when=move || client.status.get() == Connection::Replaced fallback=move || view! {
                        <Show when=move || mode.get() != EntranceMode::Restore fallback=move || view! {
                            <h2 class="small-heading">{client.text("Return to your room", "Вернуться в комнату")}</h2>
                            <label class="field" for="recovery-input">
                                <span>{client.text("Recovery details", "Данные восстановления")}</span>
                                <textarea id="recovery-input" rows="3" maxlength="512" autocomplete="off" spellcheck="false"
                                    prop:value=move || recovery.get()
                                    on:input=move |e| recovery.set(event_target_value(&e)) disabled=disabled/>
                            </label>
                        }>
                            <div class="segmented" role="group" aria-label=client.text("Sign-in options", "Способ входа")>
                                <button type="button" aria-pressed=move || (mode.get() == EntranceMode::Join).to_string()
                                    disabled=disabled on:click=move |_| { mode.set(EntranceMode::Join); client.error.set(None); }>
                                    {client.text("Join with a code", "Войти по коду")}
                                </button>
                                <button type="button" aria-pressed=move || (mode.get() == EntranceMode::Create).to_string()
                                    disabled=disabled on:click=move |_| { mode.set(EntranceMode::Create); client.error.set(None); }>
                                    {client.text("Create a room", "Создать комнату")}
                                </button>
                            </div>
                            <label class="field" for="player-name">
                                <span>{client.text("Your name", "Ваше имя")}</span>
                                <input id="player-name" type="text" maxlength="40" autocomplete="nickname"
                                    placeholder=client.text("What should we call you?", "Как к вам обращаться?") prop:value=move || name.get()
                                    on:input=move |e| name.set(event_target_value(&e)) on:keydown=enter disabled=disabled/>
                            </label>
                            <Show when=move || mode.get() == EntranceMode::Join>
                                <label class="field" for="join-code">
                                    <span>{client.text("Room code", "Код комнаты")}</span>
                                    <input id="join-code" class="code-input" maxlength="6" autocomplete="off" spellcheck="false"
                                        autocapitalize="characters" placeholder=client.text("6 characters", "6 символов") prop:value=move || code.get()
                                        on:input=move |e| code.set(event_target_value(&e).to_ascii_uppercase())
                                        on:keydown=enter disabled=disabled/>
                                </label>
                            </Show>
                        </Show>
                        <button type="button" class="button primary full" disabled=disabled on:click=move |_| submit()>
                            {move || if !client.hydrated.get() { client.tr("Loading…", "Загрузка…") } else if waiting() { client.tr("Connecting…", "Подключаемся…") } else {
                                match mode.get() {
                                    EntranceMode::Join => client.tr("Join room", "Войти в комнату"),
                                    EntranceMode::Create => client.tr("Create room", "Создать комнату"),
                                    EntranceMode::Restore => client.tr("Reconnect", "Восстановить подключение"),
                                }
                            }}
                        </button>
                        <Show when=move || client.status.get() == Connection::Reconnecting
                            fallback=move || view! {
                                <button type="button" class="text-button" disabled=disabled on:click=move |_| {
                                    client.error.set(None);
                                    mode.update(|mode| *mode = if *mode == EntranceMode::Restore { EntranceMode::Join } else { EntranceMode::Restore });
                                }>
                                    {move || if mode.get() == EntranceMode::Restore { client.tr("Back to sign-in", "Назад ко входу") } else { client.tr("I have recovery details", "Есть данные восстановления") }}
                                </button>
                            }>
                            <button type="button" class="text-button" on:click=move |_| client.go_home()>{client.text("Back to sign-in", "Вернуться ко входу")}</button>
                        </Show>
                    }>
                        <h2 class="small-heading">{client.text("This room is open in another tab", "Комната открыта в другой вкладке")}</h2>
                        <button type="button" class="button primary full" on:click=move |_| client.take_over()>{client.text("Continue here", "Продолжить здесь")}</button>
                        <button type="button" class="text-button" on:click=move |_| client.go_home()>{client.text("Back to sign-in", "Вернуться ко входу")}</button>
                    </Show>
                </div>
                <Rules client/>
            </section>
            <div class="landing-art" aria-hidden="true"><img src="/hat-portrait.webp" alt="" width="900" height="1200"/></div>
        </div>
    }
}

#[component]
fn Rules(client: Client) -> impl IntoView {
    view! {
        <details class="rules">
            <summary>{client.text("How to play", "Как играть")}</summary>
            <p>{client.text("Describe the word in English. No related words, translations, spelling clues, or rhymes. The explainer and guesser each earn a point for every correct answer.", "Объясняющий описывает слово по-английски. Однокоренные слова, перевод, подсказки по буквам и созвучию запрещены. За каждый верный ответ объясняющий и отгадывающий получают по одному очку.")}</p>
        </details>
    }
}

#[component]
fn RoomHeader(client: Client) -> impl IntoView {
    view! {
        <section class="room-bar" aria-label=client.text("Room", "Комната")>
            <div class="invite">
                <span>{client.text("Room code", "Код комнаты")}</span>
                <code>{move || client.view(|state| state.session.code.clone()).unwrap_or_default()}</code>
                <button type="button" class="button compact" on:click=move |_| {
                    if let Some(code) = client.view(|state| state.session.code.clone()) {
                        client.copy(code, ("Room code copied.", "Код комнаты скопирован."));
                    }
                }>{client.text("Copy", "Копировать")}</button>
            </div>
            <details class="room-menu">
                <summary>{client.text("Room menu", "Меню комнаты")}</summary>
                <div class="menu-popover surface">
                    <details>
                        <summary>{client.text("Recovery details", "Данные восстановления")}</summary>
                        <p class="hint">{client.text("Save these details so you can rejoin as the same player. Keep them separate from the room code.", "Сохраните их, чтобы при необходимости вернуться на своё место. Храните отдельно от кода комнаты.")}</p>
                        <RecoveryDetails client/>
                    </details>
                    <ConfirmButton label={("Leave room", "Выйти из комнаты")} prompt={("Leave this room?", "Выйти из текущей комнаты?")}
                        client action=Callback::new(move |_| client.send("leave_session", json!({})))/>
                </div>
            </details>
        </section>
    }
}

#[component]
fn RecoveryDetails(client: Client) -> impl IntoView {
    view! {
        <label class="field">
            <span class="sr-only">{client.text("Private recovery details", "Секретные данные восстановления")}</span>
            <textarea rows="3" readonly autocomplete="off" spellcheck="false"
                prop:value=move || client.recovery_text.get().unwrap_or_default()></textarea>
        </label>
        <button type="button" class="button compact" on:click=move |_| {
            if let Some(text) = client.recovery_text.get_untracked() {
                client.copy(text, ("Recovery details copied.", "Данные восстановления скопированы."));
            }
        }>{client.text("Copy recovery details", "Скопировать данные")}</button>
    }
}

#[component]
fn ConfirmButton(
    client: Client,
    label: Label,
    prompt: Label,
    action: Callback<()>,
) -> impl IntoView {
    let confirming = RwSignal::new(false);
    view! {
        <div class="confirm-action">
            <Show when=move || confirming.get() fallback=move || view! {
                <button type="button" class="button compact" disabled=move || client.blocked()
                    on:click=move |_| confirming.set(true)>{client.text(label.0, label.1)}</button>
            }>
                <span class="hint">{client.text(prompt.0, prompt.1)}</span>
                <div class="actions">
                    <button type="button" class="button danger compact" disabled=move || client.blocked()
                        on:click=move |_| { confirming.set(false); action.run(()); }>{client.text("Confirm", "Подтвердить")}</button>
                    <button type="button" class="button compact" on:click=move |_| confirming.set(false)>{client.text("Back", "Назад")}</button>
                </div>
            </Show>
        </div>
    }
}

#[component]
fn Standings(client: Client, #[prop(default = false)] final_score: bool) -> impl IntoView {
    view! {
        <section class="surface standings" aria-label=client.text("Standings", "Рейтинг")>
            <h2>{move || if final_score { client.tr("Final scores", "Итоговый счёт") } else { client.tr("Scores", "Счёт игры") }}</h2>
            <ol class="score-list">
                {move || client.view(|state| {
                    state.game.as_ref().map(|game| game.standings.iter().map(|standing| {
                        let name = state.name(&standing.id).to_owned();
                        let me = standing.id == state.me.id;
                        let points = standing.points;
                        let rank = standing.rank;
                        let rounds = standing.rounds_played;
                        view! {
                            <li class:own-score=me>
                                <span class="score-rank">{rank}</span>
                                <span class="score-name">{name}
                                    {me.then(|| view! { <small>{client.text(" · You", " · Вы")}</small> })}
                                    {final_score.then(|| view! { <small class="rounds-played">{client.text("Turns · ", "Ходы · ")}{rounds}</small> })}
                                </span>
                                <strong>{points}</strong>
                            </li>
                        }
                    }).collect_view())
                }).flatten()}
            </ol>
        </section>
    }
}
