use leptos::prelude::*;

use super::client::{Client, Label};

#[component]
pub(super) fn Dropdown(
    client: Client,
    id: &'static str,
    label: Label,
    value: Signal<String>,
    options: Signal<Vec<(String, String)>>,
    on_select: Callback<String>,
) -> impl IntoView {
    let open = RwSignal::new(false);
    let active = RwSignal::new(0_usize);
    let trigger = NodeRef::<leptos::html::Button>::new();
    let list = NodeRef::<leptos::html::Div>::new();
    #[cfg(all(feature = "hydrate", target_arch = "wasm32"))]
    Effect::new(move |_| {
        use wasm_bindgen::JsCast;

        if !open.get() {
            return;
        }
        let index = active.get();
        let Some(list) = list.get() else {
            return;
        };
        let Some(option) = list
            .query_selector(&format!("#{}-option-{index}", id))
            .ok()
            .flatten()
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        else {
            return;
        };
        let top = option.offset_top();
        let bottom = top + option.offset_height();
        if top < list.scroll_top() {
            list.set_scroll_top(top);
        } else if bottom > list.scroll_top() + list.client_height() {
            list.set_scroll_top(bottom - list.client_height());
        }
    });
    let selected = move || {
        options.with(|options| {
            let value = value.get();
            options.iter().position(|(key, _)| key == &value)
        })
    };
    let open_menu = move || {
        active.set(selected().unwrap_or_default());
        open.set(true);
    };
    let choose = move |index: usize| {
        if let Some(key) =
            options.with_untracked(|options| options.get(index).map(|(key, _)| key.clone()))
        {
            on_select.run(key);
        }
        open.set(false);
    };
    let keydown = move |event: leptos::ev::KeyboardEvent| {
        let expanded = open.get_untracked();
        let key = event.key();
        let key = key.as_str();
        if !expanded {
            if matches!(key, "ArrowDown" | "ArrowUp") {
                event.prevent_default();
                open_menu();
            }
            return;
        }
        let last = options.with_untracked(|options| options.len().saturating_sub(1));
        match key {
            "ArrowDown" => active.update(|index| *index = index.saturating_add(1).min(last)),
            "ArrowUp" => active.update(|index| *index = index.saturating_sub(1)),
            "Home" => active.set(0),
            "End" => active.set(last),
            "Enter" | " " => choose(active.get_untracked()),
            "Escape" => {
                event.stop_propagation();
                open.set(false);
            }
            _ => return,
        }
        event.prevent_default();
    };
    let list_id = format!("{id}-options");
    let label_id = format!("{id}-label");

    view! {
        <div class="field dropdown">
            <span id=label_id.clone()>{client.text(label.0, label.1)}</span>
            <button type="button" class="dropdown-trigger" role="combobox" node_ref=trigger
                aria-labelledby=label_id aria-controls=list_id.clone() aria-expanded=move || open.get().to_string()
                aria-activedescendant=move || open.get().then(|| format!("{id}-option-{}", active.get()))
                on:click=move |_| {
                    if open.get_untracked() {
                        open.set(false);
                    } else {
                        if let Some(trigger) = trigger.get_untracked() {
                            let _ = trigger.focus();
                        }
                        open_menu();
                    }
                }
                on:keydown=keydown on:blur=move |_| open.set(false)>
                <span>{move || options.with(|options| {
                    let value = value.get();
                    options.iter().find(|(key, _)| key == &value).map(|(_, title)| title.clone()).unwrap_or_default()
                })}</span>
            </button>
            <div id=list_id class="dropdown-list" role="listbox" node_ref=list aria-label=client.text(label.0, label.1)
                hidden=move || !open.get()>
                {move || options.get().into_iter().enumerate().map(|(index, (key, title))| view! {
                    <button type="button" id=format!("{id}-option-{index}") role="option" tabindex="-1" class="dropdown-option"
                        aria-selected=move || (value.get() == key).to_string()
                        class:highlighted=move || active.get() == index
                        on:pointerdown=|event| event.prevent_default()
                        on:pointerenter=move |_| active.set(index)
                        on:click=move |_| choose(index)>
                        {title}
                    </button>
                }).collect_view()}
            </div>
        </div>
    }
}
