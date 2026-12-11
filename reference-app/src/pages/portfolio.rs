// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Portfolio page: equity and margin, positions with a close button, cash, API-managed orders with
//! cancel and cancel-all, the private stream, and an order lookup.

use df_quotetrade_core::account::{self, AccountSummary, AccountUpdate, Position};
use df_quotetrade_core::client::web::{Feed, Stopper};
use df_quotetrade_core::live::{Event, Frame, Session};
use df_quotetrade_core::trade::{self, NewOrder, OrderRef, TradeError};
use df_quotetrade_core::utils::Side;
use leptos::prelude::*;
use leptos_router::components::A;
use send_wrapper::SendWrapper;

use crate::fmt;
use crate::pages::market::OrderTable;
use crate::state::{describe, use_app};
use crate::ui::{NeedKey, PageHead, Stat};

#[component]
pub fn Portfolio() -> impl IntoView {
    let app = use_app();
    let second = Signal::derive(move || match app.access.get() {
        None => "No key held.".to_owned(),
        Some(access) => match access.user_id {
            Some(id) => format!("Account {id}."),
            None => "Account id not known.".to_owned(),
        },
    });
    view! {
        <div class="pg">
            <PageHead title="Portfolio" second=second
                lead="Equity, margin, positions, cash and orders for the account the key acts for. Figures are read when the page opens and after each order." />
            {move || match app.access.get() {
                None => view! { <NeedKey /> }.into_any(),
                Some(_) => view! { <Holdings /> }.into_any(),
            }}
        </div>
    }
}

#[component]
fn Holdings() -> impl IntoView {
    let app = use_app();
    let summary = LocalResource::new(move || {
        let _ = app.revision.get();
        let client = app.client();
        async move { account::summary(&*client).await.map_err(|error| describe(&error)) }
    });
    let positions = LocalResource::new(move || {
        let _ = app.revision.get();
        let client = app.client();
        async move { account::positions(&*client).await.map_err(|error| describe(&error)) }
    });
    let figure = move |pick: fn(&AccountSummary) -> String| {
        Signal::derive(move || match summary.get() {
            Some(Ok(read)) => pick(&read),
            Some(Err(_)) => "Unavailable".to_owned(),
            None => "-".to_owned(),
        })
    };
    view! {
        <div class="pg-stats">
            <Stat label="Equity" value=figure(|read| fmt::usd(read.total_margin_balance)) />
            <Stat label="Available" value=figure(|read| fmt::usd(read.available())) />
            <Stat label="Unrealized PnL" value=figure(|read| fmt::signed_usd(read.total_unrealized_profit)) />
            <Stat label="Initial margin" value=figure(|read| fmt::usd(read.total_initial_margin)) />
            <Stat label="Mode" value=figure(|read| if read.is_paper() { "Paper".to_owned() } else { "Live".to_owned() }) />
        </div>
        {move || summary.get().and_then(Result::err).map(|error| view! { <p class="notice error">{error}</p> })}
        <div class="pg-grid">
            <div class="column">
                <Positions positions=positions />
                <ManagedOrders />
            </div>
            <div class="column">
                <Stream />
                <Lookup />
            </div>
        </div>
    }
}

#[component]
fn Positions(positions: LocalResource<Result<AccountUpdate, String>>) -> impl IntoView {
    let app = use_app();
    let close = move |position: Position| {
        let side = if position.quantity.is_negative() { Side::Buy } else { Side::Sell };
        let order = NewOrder::aggressive(&position.symbol, side, position.quantity.abs())
            .closing()
            .client_id(format!("web-close-{}", app.client().now_ms()));
        let client = app.client();
        leptos::task::spawn_local(async move {
            match trade::place(&*client, &order).await {
                Ok(answer) => {
                    app.toast(
                        format!(
                            "Close {}: {}, {} filled",
                            position.symbol,
                            answer.status,
                            fmt::qty(answer.executed_qty)
                        ),
                        answer.is_filled_whole(),
                    );
                    app.bump();
                }
                Err(TradeError::Api(error)) => app.fail(describe(&error)),
                Err(error) => app.fail(error),
            }
        });
    };
    view! {
        <div class="card flush">
            <div class="card-head"><h2>"Positions"</h2></div>
            {move || match positions.get() {
                None => view! { <p class="empty">"Loading"</p> }.into_any(),
                Some(Err(error)) => view! { <p class="notice error">{error}</p> }.into_any(),
                Some(Ok(read)) => {
                    let holdings = read.holdings();
                    view! {
                        <div class="table-wrap"><table>
                            <thead><tr><th>"Market"</th><th class="r">"Quantity"</th><th class="r">"Entry"</th><th class="r">"Mark"</th><th class="r">"Unrealized"</th><th></th></tr></thead>
                            <tbody>
                                {holdings.positions.is_empty().then(|| view! { <tr><td colspan="6" class="empty">"No open positions."</td></tr> })}
                                {holdings.positions.into_iter().map(|position| {
                                    let shown = position.clone();
                                    let tone = if position.quantity.is_negative() { "short" } else { "long" };
                                    view! {
                                        <tr>
                                            <td><A href=format!("/market/{}", shown.symbol)>{shown.symbol.clone()}</A></td>
                                            <td class=format!("r num {tone}")>{fmt::qty(shown.quantity)}</td>
                                            <td class="r num">{fmt::opt_price(shown.entry)}</td>
                                            <td class="r num">{fmt::opt_price(shown.mark)}</td>
                                            <td class="r num">{shown.unrealized_pnl.map(fmt::signed_usd).unwrap_or_default()}</td>
                                            <td class="r"><button class="small" on:click=move |_| close(position.clone())>"Close"</button></td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table></div>
                        <div class="table-wrap"><table>
                            <thead><tr><th>"Cash"</th><th class="r">"Balance"</th><th class="r">"USD value"</th><th class="r">"Realized"</th></tr></thead>
                            <tbody>
                                {holdings.cash.into_iter().map(|row| view! {
                                    <tr>
                                        <td>{row.asset.clone()}</td>
                                        <td class="r num">{fmt::qty(row.wallet_balance)}</td>
                                        <td class="r num">{fmt::usd(row.value)}</td>
                                        <td class="r num">{fmt::signed_usd(row.realized_pnl)}</td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table></div>
                    }.into_any()
                }
            }}
        </div>
    }
}

#[component]
fn ManagedOrders() -> impl IntoView {
    let app = use_app();
    let history = RwSignal::new(false);
    let page = LocalResource::new(move || {
        let _ = app.revision.get();
        let history = history.get();
        let client = app.client();
        async move { trade::managed_orders(&*client, history, true, 50, 0).await.map_err(|error| error.to_string()) }
    });
    let cancel = move |symbol: String, id: i64| {
        let client = app.client();
        leptos::task::spawn_local(async move {
            match trade::cancel(&*client, &symbol, &OrderRef::Id(id)).await {
                Ok(answer) => {
                    app.toast(format!("Order {id}: {}", answer.status), true);
                    app.bump();
                }
                Err(error) => app.fail(error),
            }
        });
    };
    let cancel_all = move |_| {
        let client = app.client();
        leptos::task::spawn_local(async move {
            match trade::cancel_all_managed(&*client).await {
                Ok(done) => {
                    app.toast(
                        format!(
                            "Canceled {} of {}, {} pending",
                            done.canceled_count, done.matched_count, done.cancel_pending_count
                        ),
                        true,
                    );
                    app.bump();
                }
                Err(error) => app.fail(describe(&error)),
            }
        });
    };
    view! {
        <div class="card flush">
            <div class="card-head">
                <h2>"Managed orders"</h2>
                <label class="check"><input type="checkbox" prop:checked=move || history.get() on:change=move |ev| history.set(event_target_checked(&ev)) />"Finished too"</label>
                <button class="small ghost push" on:click=cancel_all>"Cancel all"</button>
            </div>
            {move || match page.get() {
                None => view! { <p class="empty">"Loading"</p> }.into_any(),
                Some(Err(error)) => view! { <p class="notice error">{error}</p> }.into_any(),
                Some(Ok(page)) if page.orders.is_empty() => view! { <p class="empty">"No managed orders."</p> }.into_any(),
                Some(Ok(page)) => view! {
                    <div class="table-wrap"><table>
                        <thead><tr><th>"Order"</th><th>"Type"</th><th class="r">"Quantity"</th><th class="r">"Filled"</th><th>"State"</th><th></th></tr></thead>
                        <tbody>
                            {page.orders.into_iter().map(|order| {
                                let (symbol, id) = (order.symbol.clone(), order.order_id);
                                let open = order.status.is_open();
                                view! {
                                    <tr>
                                        <td><div>{order.symbol.clone()}</div><div class="faint mono">{order.order_id}</div></td>
                                        <td>{order.order_type.as_ref().map(|kind| kind.to_string()).unwrap_or_default()}{order.side.as_ref().map(|side| format!(" {side}"))}</td>
                                        <td class="r num">{fmt::qty(order.orig_qty)}</td>
                                        <td class="r num">{fmt::qty(order.executed_qty)}</td>
                                        <td>{order.api_state.as_ref().map(|state| state.to_string()).unwrap_or_else(|| order.status.to_string())}</td>
                                        <td class="r">{open.then(|| view! { <button class="small" on:click=move |_| cancel(symbol.clone(), id)>"Cancel"</button> })}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any(),
            }}
        </div>
    }
}

/// The private stream: positions, orders and risk as they change, on a listen key.
#[component]
fn Stream() -> impl IntoView {
    let app = use_app();
    let lines = RwSignal::new(Vec::<String>::new());
    let status = RwSignal::new("Off".to_owned());
    let stopper = StoredValue::new(None::<SendWrapper<Stopper>>);
    on_cleanup(move || {
        let _ = stopper.try_with_value(|held| held.as_ref().map(|held| held.stop()));
    });
    let start = move |_| {
        status.set("Making a listen key".to_owned());
        let client = app.client();
        let hosts = app.hosts();
        leptos::task::spawn_local(async move {
            let key = match account::listen_key(&*client).await {
                Ok(key) => key,
                Err(error) => {
                    let _ = status.try_set(format!("No listen key: {}", describe(&error)));
                    return;
                }
            };
            let mut feed = Feed::start(Session::account(&hosts));
            if stopper.try_set_value(Some(SendWrapper::new(feed.stopper()))).is_some() {
                return;
            }
            let _ = feed.set_listen_key(&key.listen_key, Some(key.user_id)).await;
            while let Some(event) = feed.next().await {
                let line = match event {
                    Event::Opened => {
                        let _ = status.try_set("Live".to_owned());
                        None
                    }
                    Event::Closed { reason, .. } => {
                        let _ = status.try_set(format!("Reconnecting ({reason})"));
                        None
                    }
                    Event::Frame(frame) => match *frame {
                        Frame::AccountUpdate(update) => {
                            Some(format!("Account: {} assets", update.update.balances.len()))
                        }
                        Frame::OrderUpdate(update) => {
                            let order = &update.order;
                            Some(format!(
                                "Order {} {}: {} of {} filled at {}",
                                order.order_id,
                                order.status.as_ref().map(|status| status.to_string()).unwrap_or_default(),
                                fmt::qty(order.cumulative_qty),
                                fmt::qty(order.quantity),
                                fmt::opt_price(order.last_price)
                            ))
                        }
                        Frame::Risk(risk) => Some(format!(
                            "Risk: buying power {}, leverage {}",
                            fmt::usd(risk.buying_power),
                            risk.leverage_ratio
                        )),
                        Frame::Refusal { message } => Some(format!("Refused: {message}")),
                        _ => None,
                    },
                    Event::Unreadable(bad) => Some(format!("Unreadable: {}", bad.why)),
                };
                if let Some(line) = line {
                    let stopped = lines.try_update(|lines| {
                        lines.insert(0, line);
                        lines.truncate(40);
                    });
                    if stopped.is_none() {
                        return;
                    }
                }
            }
        });
    };
    view! {
        <div class="card">
            <div class="card-head">
                <h2>"Private stream"</h2>
                <span class="live-state"><i class=move || if status.get() == "Live" { "dot" } else { "dot idle" }></i>{move || status.get()}</span>
            </div>
            <p class="muted">"Positions, orders and risk as they change. A listen key needs an API key with READ permission: the docs say a wallet session's token is refused here."</p>
            <div class="row"><button class="small" disabled=move || status.get() != "Off" on:click=start>"Start the stream"</button></div>
            <ul class="log">
                {move || lines.with(Vec::is_empty).then(|| view! { <li class="log-empty">"No events yet."</li> })}
                {move || lines.get().into_iter().map(|line| view! { <li class="mono">{line}</li> }).collect_view()}
            </ul>
        </div>
    }
}

/// One order by its symbol and id or client id (`GET /api/v2/order`).
#[component]
fn Lookup() -> impl IntoView {
    let app = use_app();
    let symbol = RwSignal::new("BTC/USD".to_owned());
    let which = RwSignal::new(String::new());
    let found = RwSignal::new(None::<Result<Vec<trade::Order>, String>>);
    let look = move |_| {
        let text = which.get().trim().to_owned();
        let reference = match text.parse::<i64>() {
            Ok(id) => OrderRef::Id(id),
            Err(_) => OrderRef::Client(text),
        };
        let pair = df_quotetrade_core::markets::pair(symbol.get().trim());
        let client = app.client();
        leptos::task::spawn_local(async move {
            let answer = trade::order(&*client, &pair, &reference)
                .await
                .map(|order| vec![order])
                .map_err(|error| error.to_string());
            found.set(Some(answer));
        });
    };
    view! {
        <div class="card">
            <h2>"Find an order"</h2>
            <div class="field-row">
                <label class="field">"Pair"<input prop:value=move || symbol.get() on:input=move |ev| symbol.set(event_target_value(&ev)) /></label>
                <label class="field">"Order id or client id"<input prop:value=move || which.get() on:input=move |ev| which.set(event_target_value(&ev)) /></label>
            </div>
            <div class="row"><button class="small" on:click=look>"Find"</button></div>
            {move || match found.get() {
                None => ().into_any(),
                Some(Err(error)) => view! { <p class="notice error">{error}</p> }.into_any(),
                Some(Ok(rows)) => view! { <OrderTable rows=rows /> }.into_any(),
            }}
        </div>
    }
}
