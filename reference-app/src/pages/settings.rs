// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Settings page: the REST root and websocket host, the receive window, the clock offset and the
//! deployment's order limit.

use df_quotetrade_core::markets;
use leptos::prelude::*;

use crate::state::{describe, use_app};
use crate::ui::{PageHead, arrow};

#[component]
pub fn Settings() -> impl IntoView {
    let app = use_app();
    let rest = RwSignal::new(app.rest.get_untracked());
    let ws = RwSignal::new(app.ws.get_untracked());
    let window = RwSignal::new(app.recv_window.get_untracked().to_string());
    let offset = RwSignal::new(app.client().clock_offset_ms());
    let limit = RwSignal::new(None::<String>);
    let sync = move |_| {
        let client = app.client();
        leptos::task::spawn_local(async move {
            match client.sync_clock().await {
                Ok(ms) => offset.set(ms),
                Err(error) => app.fail(describe(&error)),
            }
        });
    };
    let read_limit = move |_| {
        let client = app.client();
        leptos::task::spawn_local(async move {
            match markets::exchange_info(&*client).await {
                Ok(info) => match info.orders_per_minute() {
                    Some(per_minute) => {
                        client.set_order_budget(per_minute);
                        limit.set(Some(format!("{per_minute} orders a minute, kept to by this client")));
                    }
                    None => limit.set(Some("The deployment names no order limit".to_owned())),
                },
                Err(error) => app.fail(describe(&error)),
            }
        });
    };
    let save_window = move |_| match window.get().trim().parse::<u32>() {
        Ok(ms) => {
            app.set_recv_window(ms);
            app.toast("Saved", true);
        }
        Err(_) => app.fail("Milliseconds, 0 to 60000"),
    };
    view! {
        <div class="pg">
            <PageHead title="Settings" second="Hosts and timing."
                lead="Where this page sends its calls, how long the venue may take to accept a timestamped call, and how far its clock is from this one. Kept in this browser." />
            <div class="pg-grid">
                <div class="column">
                    <div class="card">
                        <h2><span class="n">"01"</span>"Connection"</h2>
                        <label class="field">"REST root, with /api"
                            <input prop:value=move || rest.get() on:input=move |ev| rest.set(event_target_value(&ev)) />
                        </label>
                        <label class="field">"Websocket host"
                            <input prop:value=move || ws.get() on:input=move |ev| ws.set(event_target_value(&ev)) />
                        </label>
                        <div class="row">
                            <button class="primary" on:click=move |_| { app.set_hosts(rest.get().trim(), ws.get().trim()); app.toast("Hosts saved", true); }>"Save hosts"</button>
                        </div>
                    </div>
                    <div class="card">
                        <h2><span class="n">"02"</span>"Timing"</h2>
                        <label class="field">"Receive window, ms (0 sends none; the venue's default is 5,000)"
                            <span class="inline">
                                <input inputmode="numeric" prop:value=move || window.get() on:input=move |ev| window.set(event_target_value(&ev)) />
                                <button on:click=save_window>"Save"</button>
                            </span>
                        </label>
                        <ul class="kv">
                            <li>
                                <span>"Venue clock"</span>
                                <span class="num">{move || format!("{} ms ahead", offset.get())}</span>
                                <button class="small" on:click=sync>"Check again"</button>
                            </li>
                            <li>
                                <span>"Order limit"</span>
                                <span class="num">{move || limit.get().unwrap_or_else(|| "Not read yet".to_owned())}</span>
                                <button class="small" on:click=read_limit>"Read"</button>
                            </li>
                        </ul>
                        <p class="faint">"Reading the order limit fetches exchangeInfo, about half a megabyte."</p>
                    </div>
                </div>
                <div class="column">
                    <div class="card raised tk about">
                        <h2>"About this app"</h2>
                        <p class="muted">"This app is the reference for df-quotetrade-core, the Rust SDK for Quote.Trade. Everything here goes through the SDK: reads over fetch, quotes over the liquidity socket, account calls signed in the page with HMAC, and the wallet's sign-in and transactions built by the SDK and checked before sending."</p>
                        <ul class="kv links">
                            <li><a href="https://github.com/dennisfurrer/df-quotetrade-core" target="_blank" rel="noopener">"Source on GitHub"</a>{arrow()}</li>
                            <li><a href="https://doc.quote.trade" target="_blank" rel="noopener">"Quote.Trade API docs"</a>{arrow()}</li>
                        </ul>
                    </div>
                </div>
            </div>
        </div>
    }
}
