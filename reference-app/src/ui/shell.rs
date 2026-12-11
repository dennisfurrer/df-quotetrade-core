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

/// Bottom bar: whether the venue's quotes are live, a note not to trade with this app, and a link to
/// the source.
#[component]
pub fn StatusBar() -> impl IntoView {
    let app = use_app();
    let majors = use_majors();
    let feed = move || majors.map(|majors| majors.status.get()).unwrap_or_default();
    view! {
        <footer class="status">
            <span
                class="status-live"
                title=move || format!("Quotes {} from {}", feed().to_lowercase(), app.rest.get().trim_start_matches("https://"))
            >
                <i class=move || if feed() == "Live" { "dot" } else { "dot idle" }></i>
                "API"
            </span>
            <span class="status-note">"Do not use this app to trade."</span>
            <a
                class="status-repo"
                href="https://github.com/dennisfurrer/df-quotetrade-core"
                target="_blank"
                rel="noopener"
                aria-label="Source on GitHub"
                title="Source on GitHub"
            >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                    <path d="M8 0c4.42 0 8 3.58 8 8a8.013 8.013 0 0 1-5.45 7.59c-.4.08-.55-.17-.55-.38 0-.27.01-1.13.01-2.2 0-.75-.25-1.23-.54-1.48 1.78-.2 3.65-.88 3.65-3.95 0-.88-.31-1.59-.82-2.15.08-.2.36-1.02-.08-2.12 0 0-.67-.22-2.2.82-.64-.18-1.32-.27-2-.27-.68 0-1.36.09-2 .27-1.53-1.03-2.2-.82-2.2-.82-.44 1.1-.16 1.92-.08 2.12-.51.56-.82 1.28-.82 2.15 0 3.06 1.86 3.75 3.64 3.95-.23.2-.44.55-.51 1.07-.46.21-1.61.55-2.33-.66-.15-.24-.6-.83-1.23-.82-.67.01-.27.38.01.53.34.19.73.9.82 1.13.16.45.68 1.31 2.69.94 0 .67.01 1.3.01 1.49 0 .21-.15.45-.55.38A7.995 7.995 0 0 1 0 8c0-4.42 3.58-8 8-8Z" />
                </svg>
            </a>
        </footer>
    }
}
