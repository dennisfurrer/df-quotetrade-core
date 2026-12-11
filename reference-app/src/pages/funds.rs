// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Funds page: deposit addresses and the USDT transfer on Ethereum, withdrawals through the API or
//! on-chain on Polygon, and staking.

use df_quotetrade_core::Dec;
use df_quotetrade_core::trade::TradeError;
use df_quotetrade_core::transfer::{
    self, DEPOSIT_ASSETS, POLYGON_CHAIN_ID, POSITION_MANAGER, StakeTerm, USDT_DECIMALS, USDT_ETHEREUM, Withdrawal,
};
use leptos::prelude::*;
use leptos_router::components::A;

use crate::state::{describe, use_app};
use crate::ui::{PageHead, arrow};
use crate::wallet;

const ETHEREUM: u64 = 1;

#[component]
pub fn Funds() -> impl IntoView {
    view! {
        <div class="pg">
            <PageHead title="Funds" second="Deposit, withdraw, stake."
                lead="Deposits go to the address the venue names for each asset. Withdrawals pay only the wallet registered with the account. Nothing moves until the wallet or the API is asked to move it." />
            <div class="pg-grid even">
                <div class="column">
                    <Deposit />
                    <Staking />
                </div>
                <div class="column">
                    <WithdrawOnChain />
                    <WithdrawByApi />
                </div>
            </div>
        </div>
    }
}

#[component]
fn Deposit() -> impl IntoView {
    let app = use_app();
    let asset = RwSignal::new("USDT".to_owned());
    let amount = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let found = LocalResource::new(move || {
        let asset = asset.get();
        let client = app.client();
        async move { transfer::deposit_address(&*client, &asset).await.map_err(|error| describe(&error)) }
    });
    let send = move |_| {
        if !crate::sending::ON {
            return app.fail(crate::sending::OFF);
        }
        let Some(Ok(found)) = found.get() else { return };
        let Some(to) = found.evm() else { return app.fail("The venue gave no EVM address") };
        let Ok(value) = Dec::parse(amount.get().trim()) else { return app.fail("Enter an amount") };
        let Some(data) = transfer::erc20_transfer(to, value, USDT_DECIMALS) else {
            return app.fail("USDT takes six decimals and more than zero");
        };
        busy.set(true);
        leptos::task::spawn_local(async move {
            match wallet::send(ETHEREUM, USDT_ETHEREUM, &data).await {
                Ok(hash) => app.toast(format!("Sent: {hash}"), true),
                Err(error) => app.fail(error),
            }
            busy.set(false);
        });
    };
    view! {
        <div class="card">
            <h2><span class="n">"01"</span>"Deposit"</h2>
            <p class="muted">"The venue names the chain and the address for each asset. Retrieving an address moves nothing."</p>
            <div class="tabs">
                {DEPOSIT_ASSETS.iter().map(|name| {
                    let name = name.to_string();
                    let pressed = name.clone();
                    view! { <button aria-pressed=move || (asset.get() == pressed).to_string() on:click=move |_| asset.set(name.clone())>{name.clone()}</button> }
                }).collect_view()}
            </div>
            {move || match found.get() {
                None => view! { <p class="empty">"Loading"</p> }.into_any(),
                Some(Err(error)) => view! { <p class="notice error">{error}</p> }.into_any(),
                Some(Ok(found)) => view! {
                    <div class="addr">
                        <span class="addr-chain">{found.chain.clone()}</span>
                        <span class="addr-text mono">{found.address.clone()}</span>
                    </div>
                }.into_any(),
            }}
            <Show when=move || asset.get() == "USDT" && matches!(found.get(), Some(Ok(ref found)) if found.chain.eq_ignore_ascii_case("ETHEREUM"))>
                <div class="field-row">
                    <label class="field">"USDT to send from the wallet"
                        <input inputmode="decimal" prop:value=move || amount.get() on:input=move |ev| amount.set(event_target_value(&ev)) />
                    </label>
                </div>
                <button disabled=move || busy.get() || app.wallet.get().is_none() || !crate::sending::ON on:click=send>"Send with the wallet on Ethereum"</button>
                <crate::sending::SendOff />
            </Show>
        </div>
    }
}

/// The registered wallet asks for a withdrawal itself, on Polygon.
#[component]
fn WithdrawOnChain() -> impl IntoView {
    let app = use_app();
    let asset = RwSignal::new("USDC".to_owned());
    let amount = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let data = move || {
        let value = Dec::parse(amount.get().trim()).ok()?;
        transfer::polygon_withdraw(asset.get().trim(), value, 6)
    };
    let send = move |_| {
        if !crate::sending::ON {
            return app.fail(crate::sending::OFF);
        }
        let Some(data) = data() else { return app.fail("Enter an amount with at most six decimals") };
        busy.set(true);
        leptos::task::spawn_local(async move {
            match wallet::send(POLYGON_CHAIN_ID, POSITION_MANAGER, &data).await {
                Ok(hash) => app.toast(format!("Requested on Polygon: {hash}"), true),
                Err(error) => app.fail(error),
            }
            busy.set(false);
        });
    };
    view! {
        <div class="card">
            <h2><span class="n">"02"</span>"Withdraw on-chain"</h2>
            <p class="muted">"The registered wallet calls withdraw on the PositionManager on Polygon and pays gas in POL. The payout follows on Ethereum, or on XDC for XUSDC, to the same wallet."</p>
            <div class="field-row">
                <label class="field">"Asset (USDC, USDT, XUSDC)"
                    <input prop:value=move || asset.get() on:input=move |ev| asset.set(event_target_value(&ev)) />
                </label>
                <label class="field">"Amount"
                    <input inputmode="decimal" prop:value=move || amount.get() on:input=move |ev| amount.set(event_target_value(&ev)) />
                </label>
            </div>
            {move || data().map(|data| view! {
                <pre class="calldata">{format!("to   {}\ndata 0x{}", POSITION_MANAGER.to_checksum(), df_quotetrade_core::utils::hex::encode(&data))}</pre>
            })}
            <button disabled=move || busy.get() || app.wallet.get().is_none() || !crate::sending::ON on:click=send>"Request with the wallet on Polygon"</button>
            <crate::sending::SendOff />
            <Show when=move || app.wallet.get().is_none()><p class="faint">"Connect the registered wallet first."</p></Show>
        </div>
    }
}

/// A withdrawal request through the API, with a key that may withdraw.
#[component]
fn WithdrawByApi() -> impl IntoView {
    let app = use_app();
    let instrument = RwSignal::new(String::new());
    let amount = RwSignal::new(String::new());
    let address = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let sure = RwSignal::new(false);
    let answer = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        if let Some((wallet, _)) = app.wallet.get()
            && address.get_untracked().is_empty()
        {
            address.set(wallet.to_hex());
        }
    });
    let request = move || -> Result<Withdrawal, String> {
        let user_id = app.access.get().and_then(|access| access.user_id).ok_or("The key's account id is not known")?;
        Ok(Withdrawal {
            user_id,
            instrument_id: instrument.get().trim().parse().map_err(|_| "The instrument id is a number")?,
            amount: Dec::parse(amount.get().trim()).map_err(|_| "Enter an amount")?,
            scale: 6,
            address: address.get().trim().to_owned(),
            code: Some(code.get().trim().to_owned()).filter(|code| !code.is_empty()),
        })
    };
    let send = move |_| {
        if !crate::sending::ON {
            return app.fail(crate::sending::OFF);
        }
        let request = match request() {
            Ok(request) => request,
            Err(error) => return app.fail(error),
        };
        let client = app.client();
        leptos::task::spawn_local(async move {
            match transfer::withdraw(&*client, &request).await {
                Ok(done) => answer.set(Some(done.0.to_string())),
                Err(TradeError::Api(error)) => app.fail(describe(&error)),
                Err(error) => app.fail(error),
            }
        });
    };
    view! {
        {move || match app.access.get() {
            None => view! {
                <div class="card">
                    <h2><span class="n">"03"</span>"Withdraw through the API"</h2>
                    <p class="muted">"Needs an API key with withdrawal permission. No key is held in this page."</p>
                    <div class="row"><A href="/access" attr:class="btn-white">"Open Access"{arrow()}</A></div>
                </div>
            }.into_any(),
            Some(_) => view! {
                <div class="card">
                    <h2><span class="n">"03"</span>"Withdraw through the API"</h2>
                    <p class="muted">"Needs an API key with withdrawal permission, the asset's instrument id from the deployment, and a 2FA code when the account has 2FA. The venue pays only the registered wallet."</p>
                    <div class="field-row">
                        <label class="field">"Instrument id"<input inputmode="numeric" prop:value=move || instrument.get() on:input=move |ev| instrument.set(event_target_value(&ev)) /></label>
                        <label class="field">"Amount (six decimals)"<input inputmode="decimal" prop:value=move || amount.get() on:input=move |ev| amount.set(event_target_value(&ev)) /></label>
                    </div>
                    <div class="field-row">
                        <label class="field">"Registered wallet"<input prop:value=move || address.get() on:input=move |ev| address.set(event_target_value(&ev)) /></label>
                        <label class="field">"2FA code"<input inputmode="numeric" prop:value=move || code.get() on:input=move |ev| code.set(event_target_value(&ev)) /></label>
                    </div>
                    <label class="check"><input type="checkbox" prop:checked=move || sure.get() on:change=move |ev| sure.set(event_target_checked(&ev)) />"I mean to withdraw this amount"</label>
                    <button disabled=move || !sure.get() || !crate::sending::ON on:click=send>"Request withdrawal"</button>
                    <crate::sending::SendOff />
                    {move || answer.get().map(|text| view! { <p class="faint mono wrap">{text}</p> })}
                </div>
            }.into_any(),
        }}
    }
}

#[component]
fn Staking() -> impl IntoView {
    let app = use_app();
    let amount = RwSignal::new(String::new());
    let term = RwSignal::new(StakeTerm::Hours24);
    let run = move |stake: bool| {
        if !crate::sending::ON {
            return app.fail(crate::sending::OFF);
        }
        let Some(account) = app.access.get_untracked().and_then(|access| access.user_id) else {
            return app.fail("The key's account id is not known");
        };
        let Ok(value) = Dec::parse(amount.get_untracked().trim()) else { return app.fail("Enter an amount") };
        let call = match stake {
            true => transfer::stake_call(account, "USDC", value, term.get_untracked()),
            false => transfer::redeem_call(account, "STAKE_USDC_24H", value),
        };
        let call = match call {
            Ok(call) => call,
            Err(error) => return app.fail(error),
        };
        let client = app.client();
        leptos::task::spawn_local(async move {
            match transfer::stake(&*client, call).await {
                Ok(order) => {
                    app.toast(format!("Staking order {}: {}", order.order_id, order.status), true);
                    app.bump();
                }
                Err(TradeError::Api(error)) => app.fail(describe(&error)),
                Err(error) => app.fail(error),
            }
        });
    };
    let terms = [
        (StakeTerm::Hours24, "24 hours"),
        (StakeTerm::Months6, "6 months"),
        (StakeTerm::Months12, "12 months"),
        (StakeTerm::Months18, "18 months"),
    ];
    view! {
        <div class="card">
            <h2><span class="n">"04"</span>"Stake USDC"</h2>
            <p class="muted">"Staking is an order. Only a 24-hour stake can be redeemed through the API; check the terms in the venue's staking app first."</p>
            <div class="tabs">
                {terms.into_iter().map(|(choice, name)| view! {
                    <button aria-pressed=move || (term.get() == choice).to_string() on:click=move |_| term.set(choice)>{name}</button>
                }).collect_view()}
            </div>
            <label class="field">"USDC"<input inputmode="decimal" prop:value=move || amount.get() on:input=move |ev| amount.set(event_target_value(&ev)) /></label>
            <div class="row">
                <button disabled=move || app.access.get().is_none() || !crate::sending::ON on:click=move |_| run(true)>"Stake"</button>
                <button class="ghost" disabled=move || app.access.get().is_none() || !crate::sending::ON on:click=move |_| run(false)>"Redeem a 24-hour stake"</button>
            </div>
            <crate::sending::SendOff />
        </div>
    }
}
