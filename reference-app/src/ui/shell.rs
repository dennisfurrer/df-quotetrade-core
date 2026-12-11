// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Logo and status bar.

use leptos::prelude::*;

use crate::live::use_majors;
use crate::state::use_app;

/// The app's mark: a quote mark over a candlestick chart, the same file as the favicon.
#[component]
pub fn Logo() -> impl IntoView {
    view! { <img class="logo" src="/favicon.svg" alt="" width="30" height="30" /> }
}

/// Bottom bar: the venue host and whether its quotes are live, and the source.
#[component]
pub fn StatusBar() -> impl IntoView {
    let app = use_app();
    let majors = use_majors();
    let feed = move || majors.map(|majors| majors.status.get()).unwrap_or_default();
    view! {
        <footer class="status">
            <span class="status-live" title=move || format!("Quotes {}", feed().to_lowercase())>
                <i class=move || if feed() == "Live" { "dot" } else { "dot idle" }></i>
                {move || app.rest.get().trim_start_matches("https://").to_owned()}
            </span>
            <a class="status-repo" href="https://github.com/dennisfurrer/df-quotetrade-core" target="_blank" rel="noopener">"GitHub"</a>
        </footer>
    }
}
