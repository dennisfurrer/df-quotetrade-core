// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Market page: the live ladder of quotes by size, mids since the page opened, the all-in price at
//! several sizes, the order ticket, API-managed orders and the account's orders on the market.

use df_quotetrade_core::Dec;
use df_quotetrade_core::markets::{self, Bar, Interval, Symbol, book};
use df_quotetrade_core::trade::{self, AllOrders, Execution, Managed, NewOrder, Order, Trailing};
use df_quotetrade_core::utils::{Round, Side, TimeInForce};
use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use crate::daily::use_daily;
use crate::fmt;
use crate::icons::{Glyph, Icon};
use crate::live::{self, Live};
use crate::state::{describe, find, use_app, use_listing};
use crate::ui::skeleton::{BookRowsSkeleton, ChartSkeleton, LowerSkeleton, Skel, TicketSkeleton};
use crate::ui::watch::Change;
use crate::ui::watch::Coin;
use crate::ui::{NeedKey, Picker};
use wasm_bindgen::prelude::wasm_bindgen;

#[component]
pub fn MarketPage() -> impl IntoView {
    let params = use_params_map();
    let symbol = move || params.read().get("symbol").unwrap_or_default();
    // Rebuild the view when the symbol changes so it opens a new socket.
    move || view! { <MarketView symbol=symbol() /> }
}

/// The market's live quote, shared with the ticket.
#[derive(Clone, Copy)]
struct LiveData {
    slot: RwSignal<Option<Live>>,
    status: RwSignal<String>,
    /// The price of the last clicked level, and whether it was an ask.
    picked: RwSignal<Option<(Dec, bool)>>,
}

/// The market page. The live quotes, the chart and the 24 hour figures start at once from the
/// symbol in the address; the parts that need the market's listing (its name, size step and
/// smallest order) show placeholders until the listing arrives.
#[component]
fn MarketView(symbol: String) -> impl IntoView {
    let app = use_app();
    let listing = use_listing();
    let wanted = StoredValue::new(symbol.clone());
    let found = Memo::new(move |_| -> Option<Result<Symbol, String>> {
        let symbols = listing?.0.get()?;
        Some(symbols.and_then(|symbols| {
            find(&symbols, &wanted.get_value()).ok_or_else(|| format!("{} is not listed", wanted.get_value()))
        }))
    });
    let facts = move || found.get().and_then(Result::ok);
    let base =
        found.get_untracked().and_then(Result::ok).map_or_else(|| symbol.to_ascii_uppercase(), |facts| facts.symbol);
    let (slot, status) = live::watch(&app.hosts(), &base);
    let live = LiveData { slot, status, picked: RwSignal::new(None) };
    provide_context(live);
    let read = move |pick: fn(&Live) -> Option<Dec>| move || slot.with(|held| held.as_ref().and_then(pick));
    let mid = read(Live::mid);
    let spread = read(Live::spread_bps);
    let bid = read(Live::bid);
    let ask = read(Live::ask);
    let daily = use_daily().map(|daily| daily.get(&base, false));
    let day_pending = move || daily.is_some_and(|daily| daily.with(|read| read.day.is_none()));
    let day = move || daily.and_then(|daily| daily.with(|read| read.day.clone().flatten()));
    let change = Signal::derive(move || day().and_then(|day| day.change));
    let pair = format!("{base}/USD");
    let base = StoredValue::new(base);

    // A figure, a placeholder while it loads, or a dash when there is none.
    let shown = |text: Option<String>, loading: bool, width: &'static str| match (text, loading) {
        (Some(text), _) => text.into_any(),
        (None, true) => view! { <Skel width=width height="11px" /> }.into_any(),
        (None, false) => "-".into_any(),
    };
    let quoting = move || slot.with(Option::is_none);
    // The mid of a bid and an ask carries one more decimal than either; the header shows it at
    // the quote's own precision, at least two places.
    let shown_places = move || [bid(), ask()].into_iter().flatten().map(fmt::places).max().unwrap_or(2).max(2);
    let page = move || {
        view! {
            <div class="market-page">
                <section class="market-bar">
                    {
                        let pair = pair.clone();
                        move || match (listing, facts()) {
                            (Some(listing), Some(facts)) => view! {
                                <Picker listing=listing symbol=facts.symbol.clone() pair=facts.pair() name=facts.name.clone() />
                            }.into_any(),
                            _ => view! {
                                <div class="picker">
                                    <div class="picker-button">
                                        <Coin symbol=base.get_value() size=36 />
                                        <span class="picker-names">
                                            <span class="picker-pair">{pair.clone()}</span>
                                            <Skel width="64px" height="10px" />
                                        </span>
                                    </div>
                                </div>
                            }.into_any(),
                        }
                    }
                    <div class="bar-mid">
                        {move || match mid() {
                            Some(mid) => view! { <span class="bar-mid-px">{format!("${}", fmt::price_at(mid, shown_places()))}</span> }.into_any(),
                            None => view! { <Skel width="170px" height="26px" /> }.into_any(),
                        }}
                        {move || match (change.get(), day_pending()) {
                            (None, true) => view! { <Skel width="48px" height="12px" /> }.into_any(),
                            _ => view! { <Change value=change /> }.into_any(),
                        }}
                    </div>
                    <dl class="bar-stats">
                        <div><dt>"Bid"</dt><dd class="num long">{move || shown(bid().map(fmt::price), quoting(), "64px")}</dd></div>
                        <div><dt>"Ask"</dt><dd class="num short">{move || shown(ask().map(fmt::price), quoting(), "64px")}</dd></div>
                        <div><dt>"Spread"</dt><dd class="num">{move || shown(spread().map(fmt::bps), quoting(), "56px")}</dd></div>
                        <div><dt>"24h high"</dt><dd class="num">{move || shown(day().map(|day| fmt::price(day.high)), day_pending(), "64px")}</dd></div>
                        <div><dt>"24h low"</dt><dd class="num">{move || shown(day().map(|day| fmt::price(day.low)), day_pending(), "64px")}</dd></div>
                        <div class="hide-narrow-flex"><dt>"24h volume"</dt><dd class="num">{move || shown(day().map(|day| format!("{} {}", fmt::compact(day.volume), base.get_value())), day_pending(), "80px")}</dd></div>
                    </dl>
                    <span class="live-state bar-live">
                        <i class=move || if status.get() == "Live" { "dot" } else { "dot idle" }></i>
                        {move || status.get()}
                    </span>
                </section>
                <div class="desk">
                    <div class="desk-chart"><PriceChart symbol=base.get_value() /></div>
                    <div class="desk-book"><LadderCard /></div>
                    <div class="desk-ticket">{move || match facts() {
                        Some(facts) => view! { <TradePanel symbol=facts /> }.into_any(),
                        None => view! { <TicketSkeleton /> }.into_any(),
                    }}</div>
                    <div class="desk-lower">{move || match facts() {
                        Some(facts) => view! { <Lower symbol=facts /> }.into_any(),
                        None => view! { <LowerSkeleton /> }.into_any(),
                    }}</div>
                </div>
            </div>
        }
    };
    view! {
        <Show when=move || !matches!(found.get(), Some(Err(_))) fallback=move || view! {
            <p class="notice error">{found.get().and_then(Result::err).unwrap_or_default()}</p>
        }>
            {page.clone()}
        </Show>
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = quotetradeChart, js_name = create)]
    fn chart_create(id: &str, precision: u32);
    #[wasm_bindgen(js_namespace = quotetradeChart, js_name = setBars)]
    fn chart_set_bars(id: &str, json: &str);
    #[wasm_bindgen(js_namespace = quotetradeChart, js_name = update)]
    fn chart_update(id: &str, json: &str);
    #[wasm_bindgen(js_namespace = quotetradeChart, js_name = setMid)]
    fn chart_set_mid(id: &str, price: &str, label: &str);
    #[wasm_bindgen(js_namespace = quotetradeChart, js_name = destroy)]
    fn chart_destroy(id: &str);
}

/// Bars as the chart bridge takes them: `[[timeMs, "open", "high", "low", "close", "volume"], ...]`.
fn bars_json(bars: &[Bar]) -> String {
    let rows: Vec<String> = bars
        .iter()
        .map(|bar| {
            format!(
                "[{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\"]",
                bar.time, bar.open, bar.high, bar.low, bar.close, bar.volume
            )
        })
        .collect();
    format!("[{}]", rows.join(","))
}

/// Candles from the reference market the venue maps this market to, with Quote.Trade's own mid
/// drawn across them. The last bars are read again every 15 seconds.
#[component]
fn PriceChart(symbol: String) -> impl IntoView {
    let app = use_app();
    let live = use_context::<LiveData>();
    let id = format!("chart-{}", symbol.replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
    let id = StoredValue::new(id);
    let base = StoredValue::new(symbol);
    // The axis takes the bars' own decimals once they arrive.
    let precision = 2;
    let loading = RwSignal::new(true);
    let interval = RwSignal::new(Interval::Hour1);
    let source = RwSignal::new(None::<String>);
    let missing = RwSignal::new(false);
    let turn = StoredValue::new(0_u32);
    let node = NodeRef::<leptos::html::Div>::new();
    let made = StoredValue::new(false);

    Effect::new(move |_| {
        if node.get().is_some() && !made.get_value() {
            id.with_value(|id| chart_create(id, precision));
            made.set_value(true);
        }
    });
    on_cleanup(move || {
        if let Some(id) = id.try_get_value() {
            chart_destroy(&id);
        }
    });

    Effect::new(move |_| {
        let chosen = interval.get();
        if node.get().is_none() {
            return;
        }
        turn.update_value(|turn| *turn += 1);
        let mine = turn.get_value();
        loading.set(true);
        let client = app.client();
        let symbol = base.get_value();
        leptos::task::spawn_local(async move {
            let answer = markets::market_bars(&*client, &symbol, chosen, Some(500)).await;
            if turn.try_get_value() != Some(mine) {
                return;
            }
            let _ = loading.try_set(false);
            match answer {
                Ok(Some(bars)) => {
                    let _ = missing.try_set(false);
                    let _ = source.try_set(Some(format!("{} {}", title(&bars.source.exchange), bars.source.symbol)));
                    if let Some(id) = id.try_get_value() {
                        chart_set_bars(&id, &bars_json(&bars.bars));
                    }
                }
                _ => {
                    let _ = missing.try_set(true);
                    let _ = source.try_set(None);
                }
            }
        });
    });

    if let Ok(handle) = set_interval_with_handle(
        move || {
            let Some(chosen) = interval.try_get_untracked() else { return };
            let client = app.client();
            let symbol = base.get_value();
            let mine = turn.get_value();
            leptos::task::spawn_local(async move {
                if let Ok(Some(bars)) = markets::market_bars(&*client, &symbol, chosen, Some(2)).await
                    && turn.try_get_value() == Some(mine)
                    && let Some(id) = id.try_get_value()
                {
                    chart_update(&id, &bars_json(&bars.bars));
                }
            });
        },
        std::time::Duration::from_secs(15),
    ) {
        on_cleanup(move || handle.clear());
    }

    Effect::new(move |_| {
        let mid = live.and_then(|live| live.slot.with(|held| held.as_ref().and_then(Live::mid)));
        if let Some(mid) = mid
            && made.get_value()
        {
            id.with_value(|id| chart_set_mid(id, &mid.to_string(), "Quote.Trade"));
        }
    });

    let names = [
        (Interval::Minute1, "1m"),
        (Interval::Minutes5, "5m"),
        (Interval::Minutes15, "15m"),
        (Interval::Hour1, "1h"),
        (Interval::Hours6, "6h"),
        (Interval::Day1, "1D"),
        (Interval::Week1, "1W"),
    ];
    view! {
        <div class="card flush chart-card">
            <div class="chart-head">
                <div class="seg seg-small" role="group" aria-label="Interval">
                    {names.into_iter().map(|(each, name)| view! {
                        <button aria-pressed=move || (interval.get() == each).to_string() on:click=move |_| interval.set(each)>{name}</button>
                    }).collect_view()}
                </div>
                <span class="chart-source faint" title="The bars come from the reference market the venue maps this market to. The dashed line is Quote.Trade's own mid.">
                    {move || source.get().map(|source| format!("Bars from {source}"))}
                </span>
            </div>
            <div class="chart-body">
                <div class="chart-canvas" id=id.get_value() node_ref=node></div>
                <Show when=move || loading.get()>
                    <ChartSkeleton />
                </Show>
                <Show when=move || missing.get()>
                    <p class="chart-missing">"The venue has no price history for this market."</p>
                </Show>
            </div>
        </div>
    }
}

fn title(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

#[component]
fn LadderCard() -> impl IntoView {
    let Some(live) = use_context::<LiveData>() else { return ().into_any() };
    let depth = 10;
    let ladder = move || {
        let Some(quote) = live.slot.with(|held| held.as_ref().map(|held| held.quote.clone())) else {
            return view! {
                <BookRowsSkeleton count=depth />
                <div class="mid"><Skel width="96px" height="14px" /></div>
                <BookRowsSkeleton count=depth />
            }
            .into_any();
        };
        let asks: Vec<_> = quote.asks.iter().take(depth).copied().collect();
        let bids: Vec<_> = quote.bids.iter().take(depth).copied().collect();
        let deepest = asks
            .last()
            .map(|level| level.through)
            .unwrap_or(Dec::ZERO)
            .max(bids.last().map(|level| level.through).unwrap_or(Dec::ZERO));
        let rows = move |levels: Vec<book::Level>, ask: bool| {
            let own = book::per_level(&levels);
            let mut rows: Vec<_> = levels
                .into_iter()
                .zip(own.into_iter().map(|level| level.through).chain(std::iter::repeat(Dec::ZERO)))
                .map(|(level, own)| {
                    let share = level
                        .through
                        .checked_mul(Dec::from_int(1_000))
                        .and_then(|scaled| scaled.checked_div(deepest, 0, Round::Down))
                        .and_then(|share| share.units_at(0, Round::Down))
                        .unwrap_or(0)
                        .clamp(0, 1_000);
                    let style = format!("--d:{}.{:03}", share / 1_000, share % 1_000);
                    let price = level.price;
                    view! {
                        <div class="lvl" class:ask=ask class:bid=!ask role="button" tabindex="-1" title="Fill the ticket at this price"
                            on:click=move |_| live.picked.set(Some((price, ask)))>
                            <i class="depth" style=style></i>
                            <span class="px">{fmt::price(level.price)}</span>
                            <span>{fmt::qty_short(own)}</span>
                            <span class="faint">{fmt::qty_short(level.through)}</span>
                        </div>
                    }
                })
                .collect();
            if ask {
                rows.reverse();
            }
            rows.collect_view()
        };
        let mid = live.slot.with(|held| held.as_ref().and_then(Live::mid));
        let spread = live.slot.with(|held| held.as_ref().and_then(Live::spread_bps));
        view! {
            <div class="ladder-side asks">{rows(asks, true)}</div>
            <div class="mid">
                <span class="mid-px">{fmt::opt_price(mid)}</span>
                <span class="faint">"mid"</span>
                <span class="faint num push">{spread.map(|bps| format!("Spread {}", fmt::bps(bps))).unwrap_or_default()}</span>
            </div>
            <div class="ladder-side bids">{rows(bids, false)}</div>
        }
        .into_any()
    };
    view! {
        <div class="card flush book-card">
            <div class="card-head">
                <h2 title="Each level is the price for everything through it: an order fills whole at the first level that covers its size. Click a level to fill the ticket.">"Quotes by size"</h2>
                <span class="live-state">
                    <i class=move || if live.status.get() == "Live" { "dot" } else { "dot idle" }></i>
                    {move || live.status.get()}
                </span>
            </div>
            <div class="ladder-cols"><span>"Price"</span><span>"Size"</span><span>"Total"</span></div>
            <div class="ladder">{ladder}</div>
        </div>
    }
    .into_any()
}

/// Tabs below the ladder: prices by size, the account's orders, and the listing's facts.
#[component]
fn Lower(symbol: Symbol) -> impl IntoView {
    let tab = RwSignal::new("orders");
    let tabs = [
        ("orders", "My orders", Icon::Activity),
        ("sizes", "Price by size", Icon::Scale),
        ("about", "About", Icon::BookOpen),
    ];
    view! {
        <div class="card flush">
            <div class="card-head tabbar">
                {tabs.into_iter().map(|(id, name, icon)| view! {
                    <button class="tab" aria-pressed=move || (tab.get() == id).to_string() on:click=move |_| tab.set(id)><Glyph icon=icon size=14 />{name}</button>
                }).collect_view()}
            </div>
            <div class="pane" hidden=move || tab.get() != "sizes"><Sizes /></div>
            <div class="pane" hidden=move || tab.get() != "orders"><MyOrders pair=symbol.pair() /></div>
            <div class="pane pad" hidden=move || tab.get() != "about">
                <dl class="facts">
                    <dt>"Symbol"</dt><dd class="mono">{symbol.symbol.clone()}</dd>
                    <dt>"Pair"</dt><dd class="mono">{symbol.pair()}</dd>
                    <dt>"Instrument id"</dt><dd class="mono">{symbol.id}</dd>
                    <dt>"Size step"</dt><dd class="mono">{fmt::qty(symbol.size_step())}</dd>
                    <dt>"Smallest order"</dt><dd class="mono">{symbol.minimum_notional_usd.map(fmt::usd).unwrap_or_else(|| "-".to_owned())}</dd>
                    <dt>"Fees"</dt><dd>"None: quotes are all-in"</dd>
                    <dt>"Quantity scale"</dt><dd>{symbol.quantity_scale}</dd>
                    <dt>"Smallest order scale"</dt><dd>{symbol.min_order_quantity_scale.map(|scale| scale.to_string()).unwrap_or_else(|| "-".to_owned())}</dd>
                    <dt>"Chart"</dt><dd>{symbol.chart_symbol.clone().unwrap_or_default()}</dd>
                    <dt>"Contract"</dt><dd class="mono">{if symbol.address.is_empty() { "-".to_owned() } else { symbol.address.clone() }}</dd>
                    <dt>"Reference"</dt><dd>{(!symbol.url.is_empty()).then(|| view! { <a href=symbol.url.clone() target="_blank" rel="noopener">{symbol.url.clone()}</a> })}</dd>
                </dl>
            </div>
        </div>
    }
}

/// The all-in price to buy and to sell at several USD sizes, from the live ladder.
#[component]
fn Sizes() -> impl IntoView {
    let Some(live) = use_context::<LiveData>() else { return ().into_any() };
    let sizes = [1_000, 10_000, 100_000, 1_000_000, 10_000_000];
    let rows = move || {
        live.slot.with(|held| {
            let Some(held) = held else { return Vec::new() };
            let Some(mid) = held.mid() else { return Vec::new() };
            sizes
                .iter()
                .map(|usd| {
                    let quantity = Dec::from_int(*usd).checked_div(mid, 6, Round::Down).unwrap_or(Dec::ZERO);
                    let buy = held.quote.price_for(&Side::Buy, quantity);
                    let sell = held.quote.price_for(&Side::Sell, quantity);
                    let away = |price: Option<Dec>| {
                        price
                            .and_then(|price| price.checked_sub(mid))
                            .and_then(|gap| gap.abs().checked_mul(Dec::from_int(10_000)))
                            .and_then(|scaled| scaled.checked_div(mid, 1, Round::Nearest))
                    };
                    (*usd, quantity, buy, away(buy), sell, away(sell))
                })
                .collect()
        })
    };
    view! {
        <div class="table-wrap"><table>
            <thead><tr><th>"Size"</th><th class="r">"Quantity"</th><th class="r">"Buy at"</th><th class="r hide-narrow">"From mid"</th><th class="r">"Sell at"</th><th class="r hide-narrow">"From mid"</th></tr></thead>
            <tbody>
                {move || rows().into_iter().map(|(usd, quantity, buy, buy_away, sell, sell_away)| view! {
                    <tr>
                        <td class="num">{fmt::usd(Dec::from_int(usd))}</td>
                        <td class="r num">{fmt::qty(quantity)}</td>
                        <td class="r num short">{buy.map(fmt::price).unwrap_or_else(|| "Not quoted".to_owned())}</td>
                        <td class="r num hide-narrow muted">{buy_away.map(fmt::bps).unwrap_or_default()}</td>
                        <td class="r num long">{sell.map(fmt::price).unwrap_or_else(|| "Not quoted".to_owned())}</td>
                        <td class="r num hide-narrow muted">{sell_away.map(fmt::bps).unwrap_or_default()}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table></div>
        <p class="foot">"Read from the live ladder: the first level that covers each quantity. The venue checks the quote again when the order arrives."</p>
    }
    .into_any()
}

/// The account's orders on this market (`GET /api/v2/allOrders`).
#[component]
fn MyOrders(pair: String) -> impl IntoView {
    let app = use_app();
    let pair = StoredValue::new(pair);
    let orders = LocalResource::new(move || {
        let _ = app.revision.get();
        let held = app.has_key();
        let client = app.client();
        let query = AllOrders { symbol: pair.get_value(), limit: Some(50), ..AllOrders::default() };
        async move {
            if !held {
                return Ok(None);
            }
            trade::all_orders(&*client, &query).await.map(Some).map_err(|error| error.to_string())
        }
    });
    view! {
        {move || match orders.get() {
            None => view! { <p class="empty">"Loading"</p> }.into_any(),
            Some(Ok(None)) => view! { <NeedKey /> }.into_any(),
            Some(Err(error)) => view! { <p class="notice error">{error}</p> }.into_any(),
            Some(Ok(Some(rows))) if rows.is_empty() => view! { <p class="empty">"No orders on this market."</p> }.into_any(),
            Some(Ok(Some(mut rows))) => {
                rows.reverse();
                view! { <OrderTable rows=rows /> }.into_any()
            }
        }}
    }
}

#[component]
pub fn OrderTable(rows: Vec<Order>) -> impl IntoView {
    view! {
        <div class="table-wrap"><table>
            <thead><tr><th>"Order"</th><th>"Side"</th><th class="r">"Quantity"</th><th class="r">"Filled"</th><th class="r">"Price"</th><th>"Status"</th><th class="r hide-narrow">"Updated"</th></tr></thead>
            <tbody>
                {rows.into_iter().map(|order| {
                    let side = order.side.as_ref().map(|side| side.to_string()).unwrap_or_default();
                    let tone = if side == "BUY" { "long" } else { "short" };
                    view! {
                        <tr>
                            <td><div class="mono">{order.order_id}</div><div class="faint mono">{order.client_id().unwrap_or_default().to_owned()}</div></td>
                            <td class=tone>{side}</td>
                            <td class="r num">{fmt::qty(order.orig_qty)}</td>
                            <td class="r num">{fmt::qty(order.executed_qty)}</td>
                            <td class="r num">{fmt::opt_price(order.price)}</td>
                            <td>{order.status.to_string()}{order.why().map(|why| view! { <div class="faint">{why.to_owned()}</div> })}</td>
                            <td class="r faint hide-narrow">{(order.update_time > 0).then(|| fmt::time(order.update_time))}</td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table></div>
    }
}

/// The order ticket: a regular order, decided at once against the quote.
#[component]
fn Ticket(symbol: Symbol) -> impl IntoView {
    let app = use_app();
    let live = use_context::<LiveData>();
    let buy = RwSignal::new(true);
    let kind = RwSignal::new("aggressive");
    let in_usd = RwSignal::new(true);
    let size_text = RwSignal::new("100".to_owned());
    let price_text = RwSignal::new(String::new());
    let tif = RwSignal::new("FOK");
    let closing = RwSignal::new(false);
    let unleveraged = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let last = RwSignal::new(None::<String>);
    let symbol = StoredValue::new(symbol);

    let quote = move || live.and_then(|live| live.slot.get());

    // A clicked level makes a limit at its price: buy at an ask, sell at a bid.
    Effect::new(move |_| {
        if let Some((price, ask)) = live.and_then(|live| live.picked.get()) {
            buy.set(ask);
            kind.set("limit");
            price_text.set(price.to_string());
        }
    });

    let side = move || if buy.get() { Side::Buy } else { Side::Sell };

    // The size in the base asset, from what was typed.
    let quantity = move || -> Result<Dec, String> {
        let typed = Dec::parse(size_text.get().trim()).map_err(|_| "Size is a decimal".to_owned())?;
        let step = symbol.with_value(Symbol::size_step);
        if !in_usd.get() {
            return Ok(typed);
        }
        let held = quote().ok_or("Waiting for a quote to size in USD")?;
        let reference = if buy.get() { held.ask() } else { held.bid() };
        let reference = reference.ok_or("No quote on this side")?;
        let raw = typed.checked_div(reference, 18, Round::Down).ok_or("Size is too large")?;
        let steps = raw.checked_div(step, 0, Round::Down).ok_or("Size is too large")?;
        steps.checked_mul(step).ok_or_else(|| "Size is too large".to_owned())
    };

    let order = move || -> Result<NewOrder, String> {
        let quantity = quantity()?;
        let base = symbol.with_value(|symbol| symbol.symbol.clone());
        let id = format!("web-{}", app.client().now_ms());
        let mut order = match kind.get() {
            "aggressive" => NewOrder::aggressive(&base, side(), quantity),
            "market" => NewOrder::market(&base, side(), quantity),
            "server" => NewOrder::server_priced(&base, side(), quantity),
            _ => {
                let price = Dec::parse(price_text.get().trim()).map_err(|_| "Enter a limit price".to_owned())?;
                let tif = match tif.get() {
                    "IOC" => TimeInForce::Ioc,
                    "GTC" => TimeInForce::Gtc,
                    _ => TimeInForce::Fok,
                };
                NewOrder::limit(&base, side(), quantity, price).time_in_force(tif)
            }
        };
        order = order.client_id(id);
        if closing.get() {
            order = order.closing();
        }
        if unleveraged.get() {
            order = order.unleveraged();
        }
        order.call().map_err(|error| error.to_string())?;
        Ok(order)
    };

    let estimate = move || {
        let order = order().ok()?;
        let held = quote()?;
        let price = match &order.execution {
            Execution::Limit { price: Some(price), .. } => Some(*price),
            _ => held.quote.price_for(&order.side, order.quantity),
        }?;
        Some((order.quantity, price, order.quantity.checked_mul(price)?))
    };

    // The quoted price on each side for the size typed, for the side buttons.
    let side_price = move |buying: bool| {
        let held = quote()?;
        let typed = Dec::parse(size_text.get().trim()).ok()?;
        let side = if buying { Side::Buy } else { Side::Sell };
        let quantity = match in_usd.get() {
            false => typed,
            true => {
                let reference = if buying { held.ask() } else { held.bid() }?;
                typed.checked_div(reference, 18, Round::Down)?
            }
        };
        held.quote.price_for(&side, quantity)
    };

    let from_mid = move |price: Dec| {
        let mid = quote()?.mid()?;
        price.checked_sub(mid)?.abs().checked_mul(Dec::from_int(10_000))?.checked_div(mid, 1, Round::Nearest)
    };

    let request = move || {
        let order = order().ok()?;
        let body = order.call().ok().and_then(|call| call.body_text())?;
        let pretty = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|value| serde_json::to_string_pretty(&value).ok())
            .unwrap_or(body);
        Some(format!("POST /api/v2/order\n{pretty}"))
    };

    let minimum = symbol.with_value(|symbol| symbol.minimum_notional_usd);
    // True when the order's total is under the smallest order the venue takes.
    let too_small = move || estimate().zip(minimum).is_some_and(|((_, _, notional), minimum)| notional < minimum);

    let summary = move || match order() {
        Err(error) => view! { <p class="ticket-note">{error}</p> }.into_any(),
        Ok(order) => {
            let price = estimate().map(|(_, price, _)| price);
            view! {
                <dl class="sum">
                    <div><dt>"Quantity"</dt><dd class="num">{format!("{} {}", fmt::qty(order.quantity), symbol.with_value(|symbol| symbol.symbol.clone()))}</dd></div>
                    <div><dt>"Price"</dt><dd class="num">{price.map(fmt::price).unwrap_or_else(|| "Not quoted for this size".to_owned())}</dd></div>
                    <div><dt>"From mid"</dt><dd class="num">{price.and_then(from_mid).map(fmt::bps).unwrap_or_else(|| "-".to_owned())}</dd></div>
                    <div><dt>"Total"</dt><dd class="num">{estimate().map(|(_, _, notional)| fmt::usd(notional)).unwrap_or_else(|| "-".to_owned())}</dd></div>
                </dl>
                {too_small().then(|| view! {
                    <p class="ticket-note error">{format!("The total is below the smallest order, {}. Raise the size.", minimum.map(fmt::usd).unwrap_or_default())}</p>
                })}
            }.into_any()
        }
    };

    let submit = move |_| {
        if !crate::sending::ON {
            return app.fail(crate::sending::OFF);
        }
        let order = match order() {
            Ok(order) => order,
            Err(error) => return app.fail(error),
        };
        if !app.has_key() {
            return app.fail("Trading needs a key: sign in or enter an API key on Access.");
        }
        busy.set(true);
        let client = app.client();
        leptos::task::spawn_local(async move {
            match trade::place(&*client, &order).await {
                Ok(answer) => {
                    let text = placed(&answer);
                    last.set(Some(text.clone()));
                    app.toast(text, answer.is_filled_whole() || answer.status.is_open());
                    app.bump();
                }
                Err(trade::TradeError::Api(error)) => app.fail(describe(&error)),
                Err(error) => app.fail(error),
            }
            busy.set(false);
        });
    };

    let kinds = [
        ("market", "Market", "Fills at the venue's quote for the size."),
        ("aggressive", "Aggressive", "Fills whole within the venue's allowance of its quote, or not at all."),
        ("limit", "Limit", "Fills at the limit price or better."),
        ("server", "Server", "A limit the server prices at its quote for the size."),
    ];
    let base = symbol.with_value(|symbol| symbol.symbol.clone());
    let unit = {
        let base = base.clone();
        move || if in_usd.get() { "USD".to_owned() } else { base.clone() }
    };
    let presets = [("100", "$100"), ("1000", "$1K"), ("10000", "$10K"), ("100000", "$100K")];
    view! {
        <div class="ticket" data-nav-start="">
            <div class="side-pick">
                <button class="side side-buy" aria-pressed=move || buy.get().to_string() on:click=move |_| buy.set(true)>
                    <span class="side-name">"Buy"</span>
                    <span class="side-px">{move || fmt::dollars(side_price(true))}</span>
                </button>
                <button class="side side-sell" aria-pressed=move || (!buy.get()).to_string() on:click=move |_| buy.set(false)>
                    <span class="side-name">"Sell"</span>
                    <span class="side-px">{move || fmt::dollars(side_price(false))}</span>
                </button>
            </div>
            <div class="seg" role="group" aria-label="Order type">
                {kinds.into_iter().map(|(id, name, _)| view! {
                    <button aria-pressed=move || (kind.get() == id).to_string() on:click=move |_| kind.set(id)>{name}</button>
                }).collect_view()}
            </div>
            <p class="ticket-hint">{move || kinds.iter().find(|(id, _, _)| *id == kind.get()).map(|(_, _, hint)| *hint)}</p>
            <div class="fld">
                <span class="fld-label fld-label-row">
                    <span>"Size"</span>
                    {minimum.map(|minimum| view! { <span class="fld-tip">{format!("Smallest order {}", fmt::usd(minimum))}</span> })}
                </span>
                <div class="fld-box" class:invalid=too_small>
                    <input inputmode="decimal" aria-label="Size" prop:value=move || size_text.get() on:input=move |ev| size_text.set(event_target_value(&ev)) />
                    <button class="fld-unit" title="Size in USD or in the asset" on:click=move |_| in_usd.update(|usd| *usd = !*usd)>
                        {unit.clone()}<Glyph icon=Icon::ArrowLeftRight size=12 />
                    </button>
                </div>
            </div>
            <Show when=move || in_usd.get()>
                <div class="presets">
                    {presets.into_iter().map(|(value, name)| view! {
                        <button class="preset" aria-pressed=move || (size_text.get() == value).to_string() on:click=move |_| size_text.set(value.to_owned())>{name}</button>
                    }).collect_view()}
                </div>
            </Show>
            <Show when=move || kind.get() == "limit">
                <div class="fld">
                    <span class="fld-label">"Limit price"</span>
                    <div class="fld-box">
                        <input inputmode="decimal" aria-label="Limit price" prop:value=move || price_text.get() on:input=move |ev| price_text.set(event_target_value(&ev)) />
                        <button class="fld-unit" title="Use the mid" on:click=move |_| {
                            if let Some(mid) = quote().and_then(|held| held.mid()) { price_text.set(mid.to_string()) }
                        }>"Mid"</button>
                    </div>
                </div>
                <div class="seg seg-small" role="group" aria-label="Time in force">
                    {[("FOK", "Fill or kill"), ("IOC", "Fill and cancel the rest"), ("GTC", "Rest until cancelled")].into_iter().map(|(id, hint)| view! {
                        <button title=hint aria-pressed=move || (tif.get() == id).to_string() on:click=move |_| tif.set(id)>{id}</button>
                    }).collect_view()}
                </div>
            </Show>
            <div class="toggles">
                <label class="check"><input type="checkbox" prop:checked=move || closing.get() on:change=move |ev| closing.set(event_target_checked(&ev)) />"Reduce only"</label>
                <label class="check"><input type="checkbox" prop:checked=move || unleveraged.get() on:change=move |ev| unleveraged.set(event_target_checked(&ev)) />"No leverage"</label>
            </div>
            {summary}
            <button class=move || if buy.get() { "send buy" } else { "send sell" } disabled=move || busy.get() || too_small() || !crate::sending::ON on:click=submit>
                {move || match (busy.get(), buy.get()) {
                    (true, _) => "Sending".to_owned(),
                    (false, true) => format!("Buy {base}"),
                    (false, false) => format!("Sell {base}"),
                }}
            </button>
            <crate::sending::SendOff />
            {move || last.get().map(|text| view! { <p class="ticket-note">{text}</p> })}
            {move || request().map(|text| view! {
                <details class="request">
                    <summary>"Request"</summary>
                    <pre>{text}</pre>
                </details>
            })}
        </div>
    }
}

/// The right column: a regular order, or one the API manages.
#[component]
fn TradePanel(symbol: Symbol) -> impl IntoView {
    let tab = RwSignal::new("trade");
    let regular = symbol.clone();
    view! {
        <div class="card flush trade-card">
            <div class="card-head tabbar">
                <button class="tab" aria-pressed=move || (tab.get() == "trade").to_string() on:click=move |_| tab.set("trade")>"Trade"</button>
                <button class="tab" aria-pressed=move || (tab.get() == "managed").to_string() on:click=move |_| tab.set("managed")>"Managed"</button>
            </div>
            <div class="pane" hidden=move || tab.get() != "trade"><Ticket symbol=regular /></div>
            <div class="pane" hidden=move || tab.get() != "managed"><ManagedCard symbol=symbol /></div>
        </div>
    }
}

fn placed(order: &Order) -> String {
    let price = order.price.map(|price| format!(" at {}", fmt::price(price))).unwrap_or_default();
    let why = order.why().map(|why| format!(" ({why})")).unwrap_or_default();
    format!(
        "Order {}: {}, {} of {} filled{price}{why}",
        order.order_id,
        order.status,
        fmt::qty(order.executed_qty),
        fmt::qty(order.orig_qty)
    )
}

/// An API-managed order: the API holds it and sends children when its condition is met.
#[component]
fn ManagedCard(symbol: Symbol) -> impl IntoView {
    let app = use_app();
    let live = use_context::<LiveData>();
    let kind = RwSignal::new("limit");
    let buy = RwSignal::new(true);
    let size_text = RwSignal::new(String::new());
    let price_text = RwSignal::new(String::new());
    let stop_text = RwSignal::new(String::new());
    let trail_text = RwSignal::new("100".to_owned());
    let reduce_only = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let base = StoredValue::new(symbol.symbol.clone());

    let decimal =
        |text: RwSignal<String>, what: &str| Dec::parse(text.get().trim()).map_err(|_| format!("Enter {what}"));
    let order = move || -> Result<Managed, String> {
        let side = if buy.get() { Side::Buy } else { Side::Sell };
        let quantity = decimal(size_text, "a quantity")?;
        let symbol = base.get_value();
        let id = format!("web-{}", app.client().now_ms());
        let order = match kind.get() {
            "stop" => Managed::stop_market(&symbol, side, quantity, decimal(stop_text, "a trigger")?),
            "stop-limit" => Managed::stop_limit(
                &symbol,
                side,
                quantity,
                decimal(stop_text, "a trigger")?,
                decimal(price_text, "a limit")?,
            ),
            "take-profit" => Managed::take_profit_market(&symbol, side, quantity, decimal(stop_text, "a trigger")?),
            "trailing" => {
                let bps: u32 =
                    trail_text.get().trim().parse().map_err(|_| "Trailing distance is whole bps".to_owned())?;
                Managed::trailing_stop(&symbol, side, quantity, Trailing::Bps(bps))
            }
            _ => Managed::persistent_limit(&symbol, side, quantity, decimal(price_text, "a limit")?),
        };
        let order = order.client_id(id);
        let order = if reduce_only.get() { order.reduce_only() } else { order };
        order.call().map_err(|error| error.to_string())?;
        let reference =
            live.and_then(|live| live.slot.with(|held| held.as_ref().and_then(Live::mid))).unwrap_or(Dec::ZERO);
        order.check_notional(reference).map_err(|error| error.to_string())?;
        Ok(order)
    };

    let submit = move |_| {
        if !crate::sending::ON {
            return app.fail(crate::sending::OFF);
        }
        let order = match order() {
            Ok(order) => order,
            Err(error) => return app.fail(error),
        };
        if !app.has_key() {
            return app.fail("Trading needs a key: sign in or enter an API key on Access.");
        }
        busy.set(true);
        let client = app.client();
        leptos::task::spawn_local(async move {
            match trade::place_managed(&*client, &order).await {
                Ok(answer) if answer.api_managed => {
                    let state = answer.api_state.map(|state| state.to_string()).unwrap_or_default();
                    app.toast(format!("Managed order {} accepted, {state}", answer.order_id), true);
                    app.bump();
                }
                Ok(answer) => app.fail(format!(
                    "Order {} came back as a regular order: advanced orders may be off here",
                    answer.order_id
                )),
                Err(trade::TradeError::Api(error)) if error.needs_consent() => {
                    app.fail("Managed orders need data-sharing consent, given in Quote.Trade's own app.");
                }
                Err(trade::TradeError::Api(error)) => app.fail(describe(&error)),
                Err(error) => app.fail(error),
            }
            busy.set(false);
        });
    };
    let kinds = [
        ("limit", "Persistent limit"),
        ("stop", "Stop"),
        ("stop-limit", "Stop limit"),
        ("take-profit", "Take profit"),
        ("trailing", "Trailing stop"),
    ];
    let wants_price = move || matches!(kind.get(), "limit" | "stop-limit");
    let wants_stop = move || matches!(kind.get(), "stop" | "stop-limit" | "take-profit");
    let hint = move || match kind.get() {
        "stop" => "Sends a market order when the price reaches the trigger.",
        "stop-limit" => "Sends a limit order when the price reaches the trigger.",
        "take-profit" => "Sends a market order when the price reaches the target.",
        "trailing" => "Follows the price and sends a market order when it turns back by the distance.",
        _ => "Rests at the limit price; the API resends it until it fills or is cancelled.",
    };
    let base = symbol.symbol.clone();
    view! {
        <div class="ticket">
            <div class="seg seg-small" role="group" aria-label="Side">
                <button class="seg-buy" aria-pressed=move || buy.get().to_string() on:click=move |_| buy.set(true)>"Buy"</button>
                <button class="seg-sell" aria-pressed=move || (!buy.get()).to_string() on:click=move |_| buy.set(false)>"Sell"</button>
            </div>
            <div class="fld">
                <span class="fld-label">"Type"</span>
                <select class="fld-select" on:change=move |ev| {
                    let chosen = event_target_value(&ev);
                    if let Some((id, _)) = kinds.iter().find(|(id, _)| *id == chosen) { kind.set(id); }
                }>
                    {kinds.into_iter().map(|(id, name)| view! { <option value=id selected=move || kind.get() == id>{name}</option> }).collect_view()}
                </select>
            </div>
            <p class="ticket-hint">{hint}</p>
            <div class="fld">
                <span class="fld-label">"Quantity"</span>
                <div class="fld-box">
                    <input inputmode="decimal" aria-label="Quantity" prop:value=move || size_text.get() on:input=move |ev| size_text.set(event_target_value(&ev)) />
                    <span class="fld-suffix">{base.clone()}</span>
                </div>
            </div>
            <Show when=wants_stop>
                <div class="fld">
                    <span class="fld-label">"Trigger price"</span>
                    <div class="fld-box">
                        <input inputmode="decimal" aria-label="Trigger price" prop:value=move || stop_text.get() on:input=move |ev| stop_text.set(event_target_value(&ev)) />
                        <span class="fld-suffix">"USD"</span>
                    </div>
                </div>
            </Show>
            <Show when=wants_price>
                <div class="fld">
                    <span class="fld-label">"Limit price"</span>
                    <div class="fld-box">
                        <input inputmode="decimal" aria-label="Limit price" prop:value=move || price_text.get() on:input=move |ev| price_text.set(event_target_value(&ev)) />
                        <span class="fld-suffix">"USD"</span>
                    </div>
                </div>
            </Show>
            <Show when=move || kind.get() == "trailing">
                <div class="fld">
                    <span class="fld-label">"Distance"</span>
                    <div class="fld-box">
                        <input inputmode="numeric" aria-label="Distance" prop:value=move || trail_text.get() on:input=move |ev| trail_text.set(event_target_value(&ev)) />
                        <span class="fld-suffix">"bps"</span>
                    </div>
                </div>
            </Show>
            <div class="toggles">
                <label class="check"><input type="checkbox" prop:checked=move || reduce_only.get() on:change=move |ev| reduce_only.set(event_target_checked(&ev)) />"Reduce only"</label>
            </div>
            {move || match order() {
                Ok(_) => ().into_any(),
                Err(error) => view! { <p class="ticket-note">{error}</p> }.into_any(),
            }}
            <button class=move || if buy.get() { "send buy" } else { "send sell" } disabled=move || busy.get() || !crate::sending::ON on:click=submit>
                {move || if busy.get() { "Sending".to_owned() } else { "Place managed order".to_owned() }}
            </button>
            <crate::sending::SendOff />
            {move || order().ok().and_then(|order| order.call().ok()).and_then(|call| {
                let body = call.body_text()?;
                let pretty = serde_json::from_str::<serde_json::Value>(&body).ok().and_then(|value| serde_json::to_string_pretty(&value).ok()).unwrap_or(body);
                Some(view! { <details class="request"><summary>"Request"</summary><pre>{format!("{} /api{}\n{pretty}", call.method.as_str(), call.path)}</pre></details> })
            })}
        </div>
    }
}
