// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Root component: top bar, routes and status bar.

use leptos::prelude::*;
use leptos_router::components::{A, Route, Router, Routes};
use leptos_router::path;

use crate::keyboard;
use crate::live::Majors;
use crate::pages::{Access, Funds, MarketPage, Markets, Portfolio, Settings};
use crate::state::{AppState, Listing, use_listing};
use crate::ui::{Connect, Logo, RiskNotice, StatusBar, Toasts};

/// The line under the top bar. Narrow screens scroll it as a ticker, so a second copy follows it.
const BANNER: &str = "This is a work-in-progress reference application built only for testing & validation purposes. Do not use it for trading with real funds.";

#[component]
pub fn App() -> impl IntoView {
    let app = AppState::new();
    provide_context(app);
    Listing::provide(app);
    crate::daily::Daily::provide(app);
    if let Some(listing) = use_listing() {
        Majors::provide(app, listing);
    }
    keyboard::install();
    view! {
        <Router>
            <div class="shell">
                <header class="top">
                    <A href="/" attr:class="brand" attr:aria-label="Markets">
                        <Logo />
                        <span class="brand-name">
                            <span>"df-quotetrade"</span>
                            <span class="brand-tag">"Unofficial reference app"</span>
                        </span>
                    </A>
                    <nav class="nav" aria-label="Pages">
                        <A href="/" exact=true>"Markets"</A>
                        <A href="/portfolio">"Portfolio"</A>
                        <A href="/funds">"Funds"</A>
                        <A href="/access">"Access"</A>
                        <A href="/settings">"Settings"</A>
                    </nav>
                    <div class="who"><Connect /></div>
                </header>
                <div class="banner">
                    <div class="banner-track">
                        <span>{BANNER}</span>
                        <span class="banner-copy" aria-hidden="true">{BANNER}</span>
                    </div>
                </div>
                <div class="body">
                    <main class="main">
                        <Routes fallback=|| view! { <p class="empty">"Nothing here."</p> }>
                            <Route path=path!("/") view=Markets />
                            <Route path=path!("/market/:symbol") view=MarketPage />
                            <Route path=path!("/portfolio") view=Portfolio />
                            <Route path=path!("/funds") view=Funds />
                            <Route path=path!("/access") view=Access />
                            <Route path=path!("/settings") view=Settings />
                        </Routes>
                    </main>
                </div>
                <StatusBar />
            </div>
            <Toasts />
            <RiskNotice />
        </Router>
    }
}
