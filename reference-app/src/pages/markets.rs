// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Markets page: a heading with the kind filter beside the best ranked market's live quote, the
//! four best ranked markets as tiles, then the catalog by rank, filtered by kind and search, 25
//! rows at a time. Each row shows the price, the 24 hour change and a line of the
//! last 24 hours.

use df_quotetrade_core::markets::Symbol;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::use_navigate;

use crate::fmt;
use crate::state::use_listing;
use crate::ui::arrow;
use crate::ui::skeleton::Skel;
use crate::ui::watch::{Change, Coin, SearchBox, Spark, Watch};

/// Rows added per page.
const PAGE: usize = 25;

/// What a market tracks, from its symbol, name and the reference it links to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Crypto,
    Stock,
    Fund,
    Commodity,
    Currency,
    Index,
    Option,
}

impl Kind {
    const ALL: [Kind; 7] =
        [Kind::Crypto, Kind::Stock, Kind::Fund, Kind::Commodity, Kind::Currency, Kind::Index, Kind::Option];

    fn name(self) -> &'static str {
        match self {
            Kind::Crypto => "Crypto",
            Kind::Stock => "Stocks",
            Kind::Fund => "ETFs",
            Kind::Commodity => "Commodities",
            Kind::Currency => "Currencies",
            Kind::Index => "Indices",
            Kind::Option => "Options",
        }
    }

    pub fn of(symbol: &Symbol) -> Kind {
        let ticker = symbol.symbol.as_str();
        if ticker.ends_with("-C") || ticker.ends_with("-P") {
            return Kind::Option;
        }
        if !symbol.address.starts_with("http") {
            return Kind::Crypto;
        }
        match ticker {
            "CL" | "BRENTOIL" | "NATGAS" | "GOLD" | "SILVER" | "COPPER" | "PALLADIUM" | "PLATINUM" => Kind::Commodity,
            "EUR" | "GBP" | "JPY" | "CHF" | "AUD" | "CAD" => Kind::Currency,
            "US500" | "JP225" | "KR200" | "XYZ100" => Kind::Index,
            _ if ["ETF", "iShares", "SPDR", "Fund"].iter().any(|word| symbol.name.contains(word)) => Kind::Fund,
            _ => Kind::Stock,
        }
    }
}

#[component]
pub fn Markets() -> impl IntoView {
    let Some(listing) = use_listing() else { return ().into_any() };
    let query = RwSignal::new(String::new());
    let kind = RwSignal::new(None::<Kind>);
    let shown = RwSignal::new(PAGE);
    Effect::new(move |_| {
        query.track();
        kind.track();
        shown.set(PAGE);
    });

    let found = Memo::new(move |_| -> Option<Result<Vec<Symbol>, String>> {
        let symbols = listing.0.get()?;
        Some(symbols.map(|symbols| {
            let wanted = query.get().trim().to_lowercase();
            let only = kind.get();
            symbols
                .iter()
                .filter(|symbol| only.is_none_or(|only| Kind::of(symbol) == only))
                .filter(|symbol| {
                    wanted.is_empty()
                        || symbol.symbol.to_lowercase().contains(&wanted)
                        || symbol.name.to_lowercase().contains(&wanted)
                })
                .cloned()
                .collect()
        }))
    });
    let counts = Memo::new(move |_| {
        let symbols = listing.get().unwrap_or_default();
        Kind::ALL.map(|kind| (kind, symbols.iter().filter(|symbol| Kind::of(symbol) == kind).count()))
    });
    let total = move || listing.get().map(|symbols| symbols.len()).unwrap_or_default();
    let featured = move || listing.get().map(|symbols| symbols.iter().take(4).cloned().collect::<Vec<_>>());

    let first = move || listing.get().and_then(|symbols| symbols.first().cloned());

    view! {
        <div class="markets-page">
            <section class="mk-hero">
                <div class="mk-hero-copy">
                    <h1 class="mk-h1">
                        <span>"Quote.Trade markets,"</span>
                        <span class="dim">"read through the SDK."</span>
                    </h1>
                    <p class="mk-lead">
                        {move || match listing.0.with(Option::is_some) {
                            true => format!("{} markets, priced in USD. ", fmt::count(total())).into_any(),
                            false => view! { <Skel width="12em" height="0.9em" /> }.into_any(),
                        }}
                        "Each price is the all-in quote for its size, with no fees on top. Quotes stream from the venue; bars come from the reference market it maps each market to."
                    </p>
                    <div class="mk-kinds" role="group" aria-label="Kind">
                        <button class="mk-kind" aria-pressed=move || kind.get().is_none().to_string() on:click=move |_| kind.set(None)>
                            "All"<span class="num">{move || fmt::count(total())}</span>
                        </button>
                        {move || counts.get().into_iter().filter(|(_, count)| *count > 0).map(|(each, count)| view! {
                            <button class="mk-kind" aria-pressed=move || (kind.get() == Some(each)).to_string() on:click=move |_| kind.set(Some(each))>
                                {each.name()}<span class="num">{fmt::count(count)}</span>
                            </button>
                        }).collect_view()}
                    </div>
                </div>
                {move || match first() {
                    Some(symbol) => view! { <HeroQuote symbol=symbol /> }.into_any(),
                    None => view! { <div class="qc qc-skel"><Skel width="100%" height="100%" /></div> }.into_any(),
                }}
            </section>
            <div class="mk-featured">
                {move || match featured() {
                    Some(symbols) => symbols.into_iter().map(|symbol| view! { <Featured symbol=symbol /> }).collect_view().into_any(),
                    None => view! { <FeaturedSkeleton /> }.into_any(),
                }}
            </div>
            <div class="mk-tools">
                <h2 class="mk-tools-title">
                    {move || kind.get().map_or("All markets", Kind::name)}
                    <span class="num">{move || match found.get() {
                        Some(Ok(rows)) => fmt::count(rows.len()),
                        _ => String::new(),
                    }}</span>
                </h2>
                <div class="mk-search"><SearchBox query=query /></div>
            </div>
            {move || match found.get() {
                None => view! { <MarketsSkeleton /> }.into_any(),
                Some(Err(error)) => view! { <p class="notice error">{error}</p> }.into_any(),
                Some(Ok(rows)) if rows.is_empty() => view! { <p class="empty">"No market matches."</p> }.into_any(),
                Some(Ok(rows)) => {
                    let more = rows.len().saturating_sub(shown.get());
                    let rows: Vec<Symbol> = rows.into_iter().take(shown.get()).collect();
                    view! {
                        <div class="mk-card">
                            <MarketTable rows=rows />
                            {(more > 0).then(|| view! {
                                <button class="ghost mk-more" on:click=move |_| shown.update(|shown| *shown += PAGE)>
                                    {format!("Show {} more of {}", PAGE.min(more), fmt::count(more))}
                                </button>
                            })}
                        </div>
                    }.into_any()
                }
            }}
        </div>
    }
    .into_any()
}

/// The best ranked market's live quote: bid, ask, mid, where the mid sits in the last 24 hours,
/// the spread and the smallest order.
#[component]
fn HeroQuote(symbol: Symbol) -> impl IntoView {
    let watch = Watch::new(&symbol.symbol);
    let change = Signal::derive(move || watch.change());
    let streaming = move || watch.slot.get().is_some_and(|slot| slot.with(Option::is_some));
    let day = move || watch.day();
    let figure = move |text: Option<String>, width: &'static str| match text {
        Some(text) => text.into_any(),
        None => view! { <Skel width=width height="12px" /> }.into_any(),
    };
    let href = format!("/market/{}", symbol.symbol);
    let pair = symbol.pair();
    let smallest = symbol.minimum_notional_usd.map(fmt::usd).unwrap_or_else(|| "-".to_owned());
    view! {
        <div class="qc raised tk">
            <div class="qc-head">
                <span class="qc-k">"Live quote"</span>
                <span class="pill" class:idle=move || !streaming()><i></i>{move || if streaming() { "Streaming" } else { "Reading" }}</span>
            </div>
            <dl class="qc-row">
                <div><dt>"Market"</dt><dd class="qc-market"><Coin symbol=symbol.symbol.clone() size=18 />{pair.clone()}</dd></div>
                <div><dt>"Bid"</dt><dd class="num long">{move || figure(watch.bid().map(fmt::price), "72px")}</dd></div>
                <div><dt>"Ask"</dt><dd class="num short">{move || figure(watch.ask().map(fmt::price), "72px")}</dd></div>
            </dl>
            <div class="qc-price">
                <div class="qc-k">"Mid price"</div>
                <div class="qc-p">
                    {move || match watch.mid() {
                        Some(mid) => view! { <strong>{fmt::price(mid)}</strong> }.into_any(),
                        None => view! { <Skel width="220px" height="44px" /> }.into_any(),
                    }}
                    <span>"USD"</span>
                </div>
                <div class="qc-range" aria-hidden="true">
                    <i style=move || watch.in_range().map(|at| format!("left: {at}%")).unwrap_or_else(|| "display: none".to_owned())></i>
                </div>
                <div class="qc-ends">
                    <span>"24h low "<b class="num">{move || figure(day().map(|day| fmt::price(day.low)), "56px")}</b></span>
                    <span>"24h high "<b class="num">{move || figure(day().map(|day| fmt::price(day.high)), "56px")}</b></span>
                </div>
            </div>
            <ul class="qc-list">
                <li><span>"Spread"</span><span class="num">{move || figure(watch.spread().map(fmt::bps), "56px")}</span></li>
                <li><span>"24h change"</span>{move || match watch.change().is_none() && watch.loading() {
                    true => view! { <Skel width="48px" height="12px" /> }.into_any(),
                    false => view! { <Change value=change /> }.into_any(),
                }}</li>
                <li><span>"Smallest order"</span><span class="num">{smallest}</span></li>
            </ul>
            <A href=href attr:class="qc-go">{format!("Open {pair}")}{arrow()}</A>
        </div>
    }
}

/// A tile for one of the best ranked markets.
#[component]
fn Featured(symbol: Symbol) -> impl IntoView {
    let watch = Watch::new(&symbol.symbol);
    let closes = Signal::derive(move || watch.closes());
    let change = Signal::derive(move || watch.change());
    view! {
        <A href=format!("/market/{}", symbol.symbol) attr:class="mk-feature">
            <div class="mk-feature-top">
                <span class="mk-code"><Coin symbol=symbol.symbol.clone() size=22 />{symbol.symbol.clone()}</span>
                {arrow()}
            </div>
            <div class="mk-feature-name">{symbol.name.clone()}</div>
            <div class="mk-feature-price">
                {move || match watch.mid() {
                    Some(mid) => view! { <span class="num mk-feature-px">{fmt::dollars(Some(mid))}</span> }.into_any(),
                    None => view! { <Skel width="120px" height="20px" /> }.into_any(),
                }}
                {move || match watch.change().is_none() && watch.loading() {
                    true => view! { <Skel width="48px" height="12px" /> }.into_any(),
                    false => view! { <Change value=change /> }.into_any(),
                }}
            </div>
            <div class="mk-feature-spark">{move || match watch.closes().is_none() && watch.loading() {
                true => view! { <Skel width="100%" height="36px" /> }.into_any(),
                false => view! { <Spark values=closes wide=true /> }.into_any(),
            }}</div>
        </A>
    }
}

/// The four tiles' shape while the listing loads.
#[component]
fn FeaturedSkeleton() -> impl IntoView {
    (0..4)
        .map(|_| {
            view! {
                <div class="mk-feature" aria-hidden="true">
                    <div class="mk-feature-top"><Skel width="88px" height="36px" /></div>
                    <div class="mk-feature-name"><Skel width="72px" height="10px" /></div>
                    <div class="mk-feature-price"><Skel width="120px" height="20px" /></div>
                    <div class="mk-feature-spark"><Skel width="100%" height="36px" /></div>
                </div>
            }
        })
        .collect_view()
}

#[component]
fn MarketTable(rows: Vec<Symbol>) -> impl IntoView {
    view! {
        <div class="table-wrap" data-nav-start="">
            <table class="mk-table">
                <thead>
                    <tr>
                        <th class="mk-rank hide-narrow">"#"</th>
                        <th>"Market"</th>
                        <th class="r">"Price"</th>
                        <th class="r">"24h"</th>
                        <th class="r hide-narrow">"Bid"</th>
                        <th class="r hide-narrow">"Ask"</th>
                        <th class="r hide-narrow">"Spread"</th>
                        <th class="r hide-narrow">"Last 24h"</th>
                    </tr>
                </thead>
                <tbody>
                    {rows.into_iter().enumerate().map(|(index, symbol)| view! { <MarketLine symbol=symbol place=index + 1 /> }).collect_view()}
                </tbody>
            </table>
        </div>
    }
}

/// A figure, a placeholder while it loads, or a dash when there is none.
fn cell(text: Option<String>, loading: bool, width: &'static str) -> AnyView {
    match (text, loading) {
        (Some(text), _) => text.into_any(),
        (None, true) => view! { <Skel width=width height="11px" /> }.into_any(),
        (None, false) => "-".into_any(),
    }
}

/// The markets page's shape while the listing loads.
#[component]
fn MarketsSkeleton() -> impl IntoView {
    view! {
        <div class="mk-card" aria-hidden="true">
            <div class="table-wrap">
                <table class="mk-table">
                    <thead><tr><th class="mk-rank hide-narrow">"#"</th><th>"Market"</th><th class="r">"Price"</th><th class="r">"24h"</th><th class="r hide-narrow">"Bid"</th><th class="r hide-narrow">"Ask"</th><th class="r hide-narrow">"Spread"</th><th class="r hide-narrow">"Last 24h"</th></tr></thead>
                    <tbody>
                        {(0..10).map(|_| view! {
                            <tr>
                                <td class="mk-rank hide-narrow"><Skel width="12px" height="10px" /></td>
                                <td><div class="mk-market"><Skel width="28px" height="28px" /><div class="mk-names"><Skel width="48px" height="11px" /><Skel width="80px" height="9px" /></div></div></td>
                                <td class="r"><Skel width="84px" height="11px" /></td>
                                <td class="r"><Skel width="48px" height="11px" /></td>
                                <td class="r hide-narrow"><Skel width="72px" height="11px" /></td>
                                <td class="r hide-narrow"><Skel width="72px" height="11px" /></td>
                                <td class="r hide-narrow"><Skel width="56px" height="11px" /></td>
                                <td class="r hide-narrow"><Skel width="112px" height="28px" /></td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            </div>
        </div>
    }
}

#[component]
fn MarketLine(symbol: Symbol, place: usize) -> impl IntoView {
    let navigate = use_navigate();
    let href = format!("/market/{}", symbol.symbol);
    let watch = Watch::new(&symbol.symbol);
    let closes = Signal::derive(move || watch.closes());
    let change = Signal::derive(move || watch.change());
    view! {
        <tr class="link" tabindex="-1" on:click=move |_| navigate(&href, Default::default())>
            <td class="mk-rank hide-narrow faint num">{place}</td>
            <td>
                <div class="mk-market">
                    <Coin symbol=symbol.symbol.clone() size=28 />
                    <div class="mk-names">
                        <span class="mk-symbol">{symbol.symbol.clone()}</span>
                        <span class="mk-name">{symbol.name.clone()}</span>
                    </div>
                </div>
            </td>
            <td class="r num mk-price">{move || cell(watch.mid().map(fmt::price), watch.loading(), "84px")}</td>
            <td class="r">{move || match watch.change().is_none() && watch.loading() {
                true => view! { <Skel width="48px" height="11px" /> }.into_any(),
                false => view! { <Change value=change /> }.into_any(),
            }}</td>
            <td class="r num hide-narrow long">{move || cell(watch.bid().map(fmt::price), watch.loading(), "72px")}</td>
            <td class="r num hide-narrow short">{move || cell(watch.ask().map(fmt::price), watch.loading(), "72px")}</td>
            <td class="r num hide-narrow muted">{move || cell(watch.spread().map(fmt::bps), watch.loading(), "56px")}</td>
            <td class="r hide-narrow"><div class="mk-spark">{move || match watch.closes().is_none() && watch.loading() {
                true => view! { <Skel width="100%" height="28px" /> }.into_any(),
                false => view! { <Spark values=closes wide=true /> }.into_any(),
            }}</div></td>
        </tr>
    }
}
