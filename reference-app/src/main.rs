// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Client-side reference app for df-quotetrade-core, built by Trunk into `dist/`.

#![deny(clippy::float_arithmetic)]

mod app;
mod coins;
mod daily;
mod fmt;
mod icons;
mod keyboard;
mod live;
mod pages;
mod sending;
mod state;
mod ui;
mod wallet;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
