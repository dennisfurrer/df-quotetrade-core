// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Components shared by the pages: stat, toasts, wallet connect and the key prompt.

use leptos::prelude::*;
use leptos_router::components::A;

use crate::state::use_app;
use crate::wallet;

mod risk;
mod shell;
pub mod skeleton;
pub mod watch;

pub use risk::RiskNotice;
pub use shell::{Logo, StatusBar};
pub use watch::Picker;

#[component]
pub fn Stat(#[prop(into)] label: String, #[prop(into)] value: Signal<String>) -> impl IntoView {
    view! {
        <div class="stat">
            <span class="label">{label}</span>
            <span class="value">{move || value.get()}</span>
        </div>
    }
}

#[component]
pub fn Toasts() -> impl IntoView {
    let app = use_app();
    view! {
        <div class="toasts" aria-live="polite">
            <For each=move || app.toasts.get() key=|(id, _, _)| *id let:toast>
                <div class=if toast.2 { "toast ok" } else { "toast error" }>{toast.1}</div>
            </For>
        </div>
    }
}

/// Connect wallet button, or the connected wallet with a disconnect button. The button first opens
/// the risk notice; the wallet is asked only after the notice is accepted.
#[component]
pub fn Connect() -> impl IntoView {
    let app = use_app();
    let busy = RwSignal::new(false);
    let notice = RwSignal::new(false);
    let connect = move |()| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            match wallet::connect(None).await {
                Ok((address, name)) => {
                    app.wallet.set(Some((address, name.clone())));
                    app.toast(format!("Connected {name}"), true);
                }
                Err(error) => app.fail(error),
            }
            busy.set(false);
        });
    };
    let disconnect = move |_| {
        leptos::task::spawn_local(async move {
            wallet::disconnect().await;
            app.wallet.set(None);
        });
    };
    view! {
        {move || match app.wallet.get() {
            Some((address, name)) => view! {
                <span class="badge" title=address.to_checksum()>{format!("{name} {}", short(&address))}</span>
                <button class="small ghost" on:click=disconnect>"Disconnect"</button>
            }.into_any(),
            None => view! {
                <button class="primary small" disabled=move || busy.get() on:click=move |_| notice.set(true)>
                    {move || if busy.get() { "Connecting" } else { "Connect wallet" }}
                </button>
            }.into_any(),
        }}
        <RiskNotice open=notice on_accept=connect />
    }
}

/// `0x1234...abcd`.
pub fn short(address: &df_quotetrade_core::Address) -> String {
    let text = address.to_checksum();
    format!("{}...{}", &text[..6], &text[text.len() - 4..])
}

/// Shown where a page needs a key and none is held.
#[component]
pub fn NeedKey() -> impl IntoView {
    view! {
        <div class="needkey raised tk">
            <span class="pill idle"><i></i>"No key held"</span>
            <h2 class="needkey-title">"Account calls are signed"</h2>
            <p class="needkey-text">"Sign in with a wallet, or enter an API key from Quote.Trade's API Management, on Access. The key stays in this page."</p>
            <A href="/access" attr:class="btn-white">"Open Access"{arrow()}</A>
        </div>
    }
}

/// A page heading: the title, a second line in grey and a short paragraph under it.
#[component]
pub fn PageHead(
    #[prop(into)] title: String,
    #[prop(into)] second: Signal<String>,
    #[prop(into)] lead: String,
) -> impl IntoView {
    view! {
        <header class="pg-head">
            <h1 class="pg-h1"><span>{title}</span><span class="dim">{move || second.get()}</span></h1>
            <p class="pg-lead">{lead}</p>
        </header>
    }
}

/// Arrow pointing up and right, drawn in the text colour.
pub fn arrow() -> impl IntoView {
    view! { <svg class="arrow" viewBox="0 0 24 24" aria-hidden="true"><path d="M7 17 17 7M8 7h9v9" /></svg> }
}
