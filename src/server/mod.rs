mod auth;
mod dictionary;

mod protocol;
mod registry;
mod room;
mod views;
mod ws;

pub(super) use ws::routes;

#[cfg(test)]
#[path = "../../tests/unit/server/mod.rs"]
mod tests;
