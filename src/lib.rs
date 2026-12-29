#![recursion_limit = "256"]

pub mod app;
#[cfg(any(feature = "ssr", feature = "hydrate"))]
mod ui;
pub mod vocabulary;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use crate::app::*;
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}

#[cfg(not(target_arch = "wasm32"))]
pub mod domain;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../tests/unit/mod.rs"]
mod tests;
