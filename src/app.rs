use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::{
    components::{Route, Router, Routes},
    StaticSegment,
};

#[cfg(any(feature = "ssr", feature = "hydrate"))]
use crate::ui::GamePage;

pub(crate) const GAME_TITLE: &str = "The Hat";

pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <link rel="icon" type="image/x-icon" href="/favicon.ico?v=2"/>
                <AutoReload options=options.clone() />
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    // Provides context that manages stylesheets, titles, meta tags, etc.
    provide_meta_context();

    view! {
        // injects a stylesheet into the document <head>
        // id=leptos means cargo-leptos will hot-reload this stylesheet
        <Stylesheet id="leptos" href="/pkg/english_hat.css"/>

        // sets the document title
        <Title text=GAME_TITLE/>

        // content for this welcome page
        <Router>
            <Routes fallback=|| "Page not found.".into_view()>
                <Route path=StaticSegment("") view=GamePage/>
                <Route path=StaticSegment("probe") view=ProbePage/>
            </Routes>
        </Router>
    }
}

#[component]
fn ProbePage() -> impl IntoView {
    view! {
        <main class="probe-page" lang="ru">
        <script type="module" src="/ws-probe.js"></script>
        <h1>{GAME_TITLE}</h1>
        <p>"Проверка WebSocket. Отправьте тестовое сообщение и проверьте его в другом клиенте."</p>
        <p>"Соединение " <span id="connection-status" role="status">"Ожидание…"</span></p>
        <p>"Хранилище вкладки " <span id="storage-status">"Ожидание…"</span></p>
        <div class="echo-controls">
            <label for="echo-message">"Тестовое сообщение"</label>
            <input id="echo-message" type="text" maxlength="1024" required />
            <button id="echo-send" type="button" disabled>"Отправить"</button>
        </div>
        <p id="send-error" role="alert"></p>
        <p>"Последнее сообщение " <output id="echo-result">"Пока нет"</output></p>
        </main>
    }
}

#[cfg(not(any(feature = "ssr", feature = "hydrate")))]
#[component]
fn GamePage() -> impl IntoView {
    view! { <main><h1>{GAME_TITLE}</h1></main> }
}
