// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Access page: sign in with the wallet (a session the venue issues), or enter an API key; the
//! profile of the account the key acts for.

use df_quotetrade_core::session;
use leptos::prelude::*;

use crate::state::{Saved, describe, use_app};
use crate::ui::{Connect, PageHead};
use crate::wallet::BrowserWallet;

#[component]
pub fn Access() -> impl IntoView {
    let app = use_app();
    let second = Signal::derive(move || match app.access.get() {
        None => "Wallet or API key.".to_owned(),
        Some(access) if access.kind == "session" => "Wallet session held.".to_owned(),
        Some(_) => "API key held.".to_owned(),
    });
    view! {
        <div class="pg">
            <PageHead title="Access" second=second
                lead="Account calls are signed in this page. Signing in with a wallet gives a session that signs like an API key; an API key comes from Quote.Trade's API Management. Neither leaves the browser unless kept." />
            <div class="pg-grid">
                <div class="column">
                    <SignIn />
                    <ApiKey />
                </div>
                <div class="column">
                    <div class="card">
                        <div class="card-head">
                            <h2>"Key held"</h2>
                            <span class="pill" class:idle=move || app.access.get().is_none()><i></i>{move || if app.access.get().is_some() { "Held" } else { "None" }}</span>
                        </div>
                        {move || match app.access.get() {
                            None => view! { <p class="muted">"Account calls need a key. Sign in with the wallet or enter an API key."</p> }.into_any(),
                            Some(access) => view! {
                                <dl class="facts">
                                    <dt>"Kind"</dt><dd>{if access.kind == "session" { "Wallet session" } else { "API key" }}</dd>
                                    <dt>"Account"</dt><dd class="mono">{access.user_id.map(|id| id.to_string()).unwrap_or_else(|| "Not known".to_owned())}</dd>
                                </dl>
                                <div class="row"><button class="ghost small" on:click=move |_| { app.set_key(None, false); app.toast("Key forgotten", true); }>"Forget the key"</button></div>
                            }.into_any(),
                        }}
                    </div>
                    <Profile />
                </div>
            </div>
        </div>
    }
}

#[component]
fn SignIn() -> impl IntoView {
    let app = use_app();
    let paper = RwSignal::new(true);
    let remember = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let sign_in = move |_| {
        let Some((address, _)) = app.wallet.get() else { return app.fail("Connect a wallet first") };
        busy.set(true);
        let client = app.client();
        let paper = paper.get();
        let remember = remember.get();
        leptos::task::spawn_local(async move {
            match session::sign_in(&*client, &BrowserWallet(address), paper).await {
                Ok(signed) => {
                    let saved = Saved {
                        kind: "session".to_owned(),
                        user_id: signed.account(),
                        key: signed.request_token.clone(),
                        secret: signed.request_secret.clone(),
                        algorithm: "SHA256".to_owned(),
                    };
                    app.set_key(Some(saved), remember);
                    app.toast("Signed in", true);
                }
                Err(session::SignInError::Api(error)) => app.fail(describe(&error)),
                Err(error) => app.fail(error),
            }
            busy.set(false);
        });
    };
    view! {
        <div class="card raised tk signin">
            <h2><span class="n">"01"</span>"Sign in with the wallet"</h2>
            <p class="muted">"The wallet signs the venue's challenge (personal_sign). A new wallet is registered, a known one logged on. The session signs account calls like an API key."</p>
            <div class="row"><Connect /></div>
            <label class="check"><input type="checkbox" prop:checked=move || paper.get() on:change=move |ev| paper.set(event_target_checked(&ev)) />"Paper trading (the venue never turns it off again)"</label>
            <label class="check"><input type="checkbox" prop:checked=move || remember.get() on:change=move |ev| remember.set(event_target_checked(&ev)) />"Keep the session in this browser"</label>
            <button class="send buy" disabled=move || busy.get() || app.wallet.get().is_none() on:click=sign_in>{move || if busy.get() { "Waiting for the wallet" } else { "Sign in" }}</button>
        </div>
    }
}

#[component]
fn ApiKey() -> impl IntoView {
    let app = use_app();
    let key = RwSignal::new(String::new());
    let secret = RwSignal::new(String::new());
    let algorithm = RwSignal::new("SHA512".to_owned());
    let account = RwSignal::new(String::new());
    let remember = RwSignal::new(false);
    let hold = move |_| {
        if key.get().trim().is_empty() || secret.get().trim().is_empty() {
            return app.fail("Enter the key and its secret");
        }
        let saved = Saved {
            kind: "api".to_owned(),
            user_id: account.get().trim().parse().ok(),
            key: key.get().trim().to_owned(),
            secret: secret.get().trim().to_owned(),
            algorithm: algorithm.get(),
        };
        let remember = remember.get();
        secret.set(String::new());
        app.gate(move || {
            app.set_key(Some(saved), remember);
            app.toast("API key held", true);
        });
    };
    view! {
        <div class="card">
            <h2><span class="n">"02"</span>"Or use an API key"</h2>
            <p class="muted">"Made in Quote.Trade's API Management. New keys sign with HMAC-SHA512 unless chosen otherwise. The private stream needs one with READ permission."</p>
            <label class="field">"API key"<input prop:value=move || key.get() on:input=move |ev| key.set(event_target_value(&ev)) /></label>
            <label class="field">"Secret"<input type="password" prop:value=move || secret.get() on:input=move |ev| secret.set(event_target_value(&ev)) /></label>
            <div class="field-row">
                <div class="tabs">
                    {["SHA512", "SHA256"].into_iter().map(|id| view! {
                        <button aria-pressed=move || (algorithm.get() == id).to_string() on:click=move |_| algorithm.set(id.to_owned())>{format!("HMAC-{id}")}</button>
                    }).collect_view()}
                </div>
                <label class="field">"Account id (optional)"<input inputmode="numeric" prop:value=move || account.get() on:input=move |ev| account.set(event_target_value(&ev)) /></label>
            </div>
            <label class="check"><input type="checkbox" prop:checked=move || remember.get() on:change=move |ev| remember.set(event_target_checked(&ev)) />"Keep the key in this browser"</label>
            <div class="row"><button class="primary" on:click=hold>"Use this key"</button></div>
        </div>
    }
}

#[component]
fn Profile() -> impl IntoView {
    let app = use_app();
    let profile = LocalResource::new(move || {
        let account = app.access.get().and_then(|access| access.user_id);
        let client = app.client();
        async move {
            match account {
                None => Ok(None),
                Some(id) => session::profile(&*client, id).await.map(Some).map_err(|error| describe(&error)),
            }
        }
    });
    view! {
        <div class="card">
            <h2>"Profile"</h2>
            {move || match profile.get() {
                None => view! { <p class="empty">"Loading"</p> }.into_any(),
                Some(Ok(None)) => view! { <p class="muted">"Shown once the key's account id is known."</p> }.into_any(),
                Some(Err(error)) => view! { <p class="notice error">{error}</p> }.into_any(),
                Some(Ok(Some(profile))) => view! {
                    <dl class="facts">
                        <dt>"Paper trading"</dt><dd>{if profile.paper_trading { "On" } else { "Off" }}</dd>
                        {profile.other.iter().filter(|(_, value)| value.is_string() || value.is_number() || value.is_boolean()).take(16).map(|(name, value)| view! {
                            <dt>{name.clone()}</dt><dd class="mono">{value.to_string()}</dd>
                        }).collect_view()}
                    </dl>
                }.into_any(),
            }}
        </div>
    }
}
