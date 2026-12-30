use leptos::prelude::*;

use super::client::{Client, Label};

#[component]
pub(super) fn DialogPanel(
    client: Client,
    title: Label,
    children: Children,
    #[prop(default = "text-button")] trigger_class: &'static str,
    #[prop(optional)] trigger: Option<Children>,
) -> impl IntoView {
    let dialog = NodeRef::<leptos::html::Dialog>::new();

    view! {
        <button type="button" class=trigger_class aria-haspopup="dialog"
            on:click=move |_| {
                if let Some(dialog) = dialog.get_untracked() {
                    let _ = dialog.show_modal();
                }
            }>
            {trigger.map(|render| render()).unwrap_or_else(|| client.text(title.0, title.1).into_any())}
        </button>
        <dialog class="game-dialog" node_ref=dialog aria-label=client.text(title.0, title.1)>
            <div class="dialog-layout">
                <header class="dialog-header">
                    <h2>{client.text(title.0, title.1)}</h2>
                    <button type="button" class="button compact" autofocus
                        on:click=move |_| {
                            if let Some(dialog) = dialog.get_untracked() {
                                dialog.close();
                            }
                        }>{client.text("Close", "Закрыть")}</button>
                </header>
                <div class="dialog-content" tabindex="0">{children()}</div>
            </div>
        </dialog>
    }
}
