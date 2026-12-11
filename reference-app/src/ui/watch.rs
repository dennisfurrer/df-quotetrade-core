// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Market rows shared by the rail, the picker and the markets page: the logo, symbol and name, a
//! line of the last 24 hours, the price and the 24 hour change. Prices of the top markets come from
//! the shared live feed, other markets' from a ticker read.

use std::cmp::Ordering;

use df_quotetrade_core::Dec;
use df_quotetrade_core::utils::Round;
use leptos::prelude::*;
use leptos_router::components::A;
use leptos_router::hooks::{use_location, use_navigate};
use wasm_bindgen::JsCast;

use crate::coins;
use crate::daily::{Day, Read, use_daily};
use crate::fmt;
use crate::icons::{Glyph, Icon};
use crate::live::{self, Live, use_majors};
use crate::state::Listing;
use crate::ui::skeleton::{RowSkeleton, Skel};

/// A market's symbol and name.
pub type Row = (String, String);

/// The markets whose symbol or name holds `query`, best ranked first, at most `limit`.
pub fn rows(listing: Listing, query: Signal<String>, limit: usize) -> Memo<Option<Result<Vec<Row>, String>>> {
    Memo::new(move |_| {
        let found = listing.0.get()?;
        Some(found.map(|symbols| {
            let wanted = query.get().trim().to_lowercase();
            symbols
                .iter()
                .filter(|symbol| {
                    wanted.is_empty()
                        || symbol.symbol.to_lowercase().contains(&wanted)
                        || symbol.name.to_lowercase().contains(&wanted)
                })
                .take(limit)
                .map(|symbol| (symbol.symbol.clone(), symbol.name.clone()))
                .collect()
        }))
    })
}

/// The market's logo, or the first letters of its symbol when there is none or it fails to load.
#[component]
pub fn Coin(#[prop(into)] symbol: String, #[prop(optional)] size: Option<u32>) -> impl IntoView {
    let size = size.unwrap_or(24);
    let hue = symbol.bytes().fold(7_u32, |hash, byte| hash.wrapping_mul(31).wrapping_add(u32::from(byte))) % 360;
    let letters: String = symbol.chars().filter(char::is_ascii_alphanumeric).take(3).collect();
    let logo = coins::logo(&symbol);
    let failed = RwSignal::new(logo.is_none());
    let style = format!("--c: hsl({hue} 55% 55%); width: {size}px; height: {size}px; font-size: {}px", size * 3 / 8);
    view! {
        <span class="coin" style=style aria-hidden="true">
            {move || match (failed.get(), logo.clone()) {
                (false, Some(src)) => view! {
                    <img src=src alt="" loading="lazy" decoding="async" on:error=move |_| failed.set(true) />
                }.into_any(),
                _ => view! { <span class="coin-letters">{letters.clone()}</span> }.into_any(),
            }}
        </span>
    }
}

/// A line through `values`, scaled to their range, green when the last is at or above the first.
#[component]
pub fn Spark(values: Signal<Option<Vec<Dec>>>, #[prop(optional)] wide: bool) -> impl IntoView {
    const WIDTH: i128 = 48;
    const HEIGHT: i128 = 18;
    let shape = move || {
        let values = values.get()?;
        if values.len() < 2 {
            return None;
        }
        let units: Vec<i128> = values.iter().map(|value| value.units_at(8, Round::Nearest).unwrap_or(0)).collect();
        let low = units.iter().copied().min().unwrap_or(0);
        let high = units.iter().copied().max().unwrap_or(0);
        let span = (high - low).max(1);
        let last = i128::try_from(units.len() - 1).unwrap_or(1).max(1);
        let points: Vec<String> = units
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let x = i128::try_from(index).unwrap_or(0) * WIDTH / last;
                let y = HEIGHT - 2 - (value - low) * (HEIGHT - 4) / span;
                format!("{x},{y}")
            })
            .collect();
        let rising = units.last() >= units.first();
        Some((points.join(" "), rising))
    };
    view! {
        <svg class="spark" class:wide=wide viewBox=format!("0 0 {WIDTH} {HEIGHT}") preserveAspectRatio="none" aria-hidden="true">
            {move || shape().map(|(points, rising)| view! {
                <polyline class:up=rising class:down=!rising points=points vector-effect="non-scaling-stroke" />
            })}
        </svg>
    }
}

/// A market's price and day, read reactively: the live mid for the top markets, else the ticker's.
#[derive(Clone, Copy)]
pub struct Watch {
    pub slot: Signal<Option<RwSignal<Option<Live>>>>,
    pub read: Signal<Read>,
}

impl Watch {
    pub fn new(symbol: &str) -> Watch {
        let majors = use_majors();
        let daily = use_daily();
        let wanted = StoredValue::new(symbol.to_owned());
        let slot = Signal::derive(move || majors.and_then(|majors| wanted.with_value(|wanted| majors.get(wanted))));
        let followed = slot.get_untracked().is_some();
        let read = daily.map(|daily| daily.get(symbol, !followed));
        let read = Signal::derive(move || read.map(|read| read.get()).unwrap_or_default());
        Watch { slot, read }
    }

    fn live<T>(&self, pick: impl Fn(&Live) -> Option<T>) -> Option<T> {
        self.slot.get().and_then(|slot| slot.with(|live| live.as_ref().and_then(&pick)))
    }

    pub fn mid(&self) -> Option<Dec> {
        self.live(Live::mid).or_else(|| self.read.with(|read| read.quote.and_then(|(bid, ask)| live::mid(bid, ask))))
    }

    pub fn bid(&self) -> Option<Dec> {
        self.live(Live::bid).or_else(|| self.read.with(|read| read.quote.map(|(bid, _)| bid)))
    }

    pub fn ask(&self) -> Option<Dec> {
        self.live(Live::ask).or_else(|| self.read.with(|read| read.quote.map(|(_, ask)| ask)))
    }

    pub fn spread(&self) -> Option<Dec> {
        self.live(Live::spread_bps)
            .or_else(|| self.read.with(|read| read.quote.and_then(|(bid, ask)| live::spread_bps(bid, ask))))
    }

    /// Up or down since the last mid.
    pub fn tick(&self) -> Ordering {
        self.live(|live| Some(live.trend())).unwrap_or(Ordering::Equal)
    }

    /// True while the price or the day is still being read.
    pub fn loading(&self) -> bool {
        self.read.with(|read| read.day.is_none())
            || (self.slot.get().is_some_and(|slot| slot.with(Option::is_none)) && self.mid().is_none())
    }

    pub fn change(&self) -> Option<Dec> {
        self.read.with(|read| read.day.as_ref().and_then(|day| day.as_ref().and_then(|day| day.change)))
    }

    pub fn day(&self) -> Option<Day> {
        self.read.with(|read| read.day.clone().flatten())
    }

    /// Where the mid sits between the 24 hour low and high, as a percentage from 0 to 100.
    pub fn in_range(&self) -> Option<Dec> {
        let day = self.day()?;
        let mid = self.mid()?.max(day.low).min(day.high);
        let span = day.high.checked_sub(day.low)?;
        if span <= Dec::ZERO {
            return None;
        }
        mid.checked_sub(day.low)?.checked_mul(Dec::from_int(100))?.checked_div(span, 2, Round::Nearest)
    }

    pub fn closes(&self) -> Option<Vec<Dec>> {
        self.read.with(|read| read.day.as_ref().and_then(|day| day.as_ref().map(|day| day.closes.clone())))
    }
}

/// A signed change, coloured: `+1.23%` in green, `-0.40%` in red.
#[component]
pub fn Change(#[prop(into)] value: Signal<Option<Dec>>) -> impl IntoView {
    view! {
        <span class="num change" class:up=move || value.get().is_some_and(|value| !value.is_negative())
            class:down=move || value.get().is_some_and(Dec::is_negative)>
            {move || value.get().map(fmt::change).unwrap_or_else(|| "-".to_owned())}
        </span>
    }
}

/// One market: logo, symbol and name, the last 24 hours, price and change. `active` marks the row
/// the picker's arrow keys are on.
#[component]
pub fn MarketRow(
    symbol: String,
    name: String,
    #[prop(optional, into)] active: Signal<bool>,
    #[prop(optional)] on_pick: Option<Callback<()>>,
) -> impl IntoView {
    let location = use_location();
    let href = format!("/market/{symbol}");
    let path = href.clone();
    let current = move || (location.pathname.get() == path).then_some("true");
    let watch = Watch::new(&symbol);
    let closes = Signal::derive(move || watch.closes());
    let change = Signal::derive(move || watch.change());
    view! {
        <A href=href attr:class="mrow" attr:aria-current=current attr:data-active=move || active.get().then_some("")
            on:click=move |_| { if let Some(pick) = on_pick { pick.run(()) } }>
            <Coin symbol=symbol.clone() />
            <span class="mrow-id">
                <span class="mrow-symbol">{symbol.clone()}</span>
                <span class="mrow-name" title=name.clone()>{name.clone()}</span>
            </span>
            {move || match watch.closes().is_none() && watch.loading() {
                true => view! { <Skel width="48px" height="14px" /> }.into_any(),
                false => view! { <Spark values=closes /> }.into_any(),
            }}
            <span class="mrow-px">
                {move || match watch.mid().is_none() && watch.loading() {
                    true => view! { <Skel width="60px" height="10px" /> <Skel width="36px" height="8px" /> }.into_any(),
                    false => view! {
                        <span class="num mrow-mid" class:up=move || watch.tick() == Ordering::Greater class:down=move || watch.tick() == Ordering::Less>
                            {move || fmt::opt_price(watch.mid())}
                        </span>
                        <Change value=change />
                    }.into_any(),
                }}
            </span>
        </A>
    }
}

/// The list of `rows`, with a note while the listing loads, fails or matches nothing.
#[component]
pub fn MarketList(
    rows: Memo<Option<Result<Vec<Row>, String>>>,
    #[prop(optional)] active: Option<RwSignal<usize>>,
    #[prop(optional)] on_pick: Option<Callback<()>>,
) -> impl IntoView {
    move || {
        match rows.get() {
        None => (0..12).map(|_| view! { <RowSkeleton /> }).collect_view().into_any(),
        Some(Err(error)) => view! { <p class="notice error mlist-note">{error}</p> }.into_any(),
        Some(Ok(rows)) if rows.is_empty() => view! { <p class="empty mlist-note">"No market matches."</p> }.into_any(),
        Some(Ok(rows)) => rows
            .into_iter()
            .enumerate()
            .map(|(index, (symbol, name))| {
                let active = Signal::derive(move || active.is_some_and(|active| active.get() == index));
                view! { <MarketRow symbol=symbol name=name active=active on_pick=on_pick.unwrap_or(Callback::new(|_| ())) /> }
            })
            .collect_view()
            .into_any(),
    }
    }
}

/// A search field with its glyph.
#[component]
pub fn SearchBox(
    query: RwSignal<String>,
    #[prop(optional)] node: NodeRef<leptos::html::Input>,
    #[prop(optional)] on_key: Option<Callback<web_sys::KeyboardEvent>>,
) -> impl IntoView {
    view! {
        <label class="msearch">
            <Glyph icon=Icon::Search size=14 />
            <input node_ref=node placeholder="Search markets" aria-label="Search markets" autocomplete="off" spellcheck="false"
                prop:value=move || query.get()
                on:input=move |ev| query.set(event_target_value(&ev))
                on:keydown=move |ev| { if let Some(on_key) = on_key { on_key.run(ev) } } />
        </label>
    }
}

/// Markets the picker lists.
const PICKED: usize = 60;

/// The market name in the market page header. Pressing it opens a searchable list of markets with
/// live mids; arrows move, Enter opens, Escape closes.
#[component]
pub fn Picker(listing: Listing, symbol: String, pair: String, name: String) -> impl IntoView {
    let navigate = use_navigate();
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let active = RwSignal::new(0_usize);
    let input = NodeRef::<leptos::html::Input>::new();
    let button = NodeRef::<leptos::html::Button>::new();
    let found = rows(listing, query.into(), PICKED);
    Effect::new(move |_| {
        query.track();
        active.set(0);
    });
    let close = Callback::new(move |_: ()| {
        open.set(false);
        query.set(String::new());
        if let Some(button) = button.get_untracked() {
            let _ = button.focus();
        }
    });
    let toggle = move |_| {
        if open.get_untracked() {
            close.run(());
            return;
        }
        open.set(true);
        request_animation_frame(move || {
            if let Some(input) = input.get_untracked() {
                let _ = input.focus();
            }
        });
    };
    let count = move || found.with(|found| found.as_ref().and_then(|found| found.as_ref().ok()).map_or(0, Vec::len));
    let show_active = move || {
        request_animation_frame(|| {
            let Some(row) = document().query_selector(".picker-list .mrow[data-active]").ok().flatten() else { return };
            if let Some(row) = row.dyn_ref::<web_sys::HtmlElement>() {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                row.scroll_into_view_with_scroll_into_view_options(&options);
            }
        });
    };
    let on_key = Callback::new(move |ev: web_sys::KeyboardEvent| match ev.key().as_str() {
        "ArrowDown" => {
            ev.prevent_default();
            active.update(|index| *index = (*index + 1).min(count().saturating_sub(1)));
            show_active();
        }
        "ArrowUp" => {
            ev.prevent_default();
            active.update(|index| *index = index.saturating_sub(1));
            show_active();
        }
        "Enter" => {
            ev.prevent_default();
            let picked = found.with(|found| {
                found
                    .as_ref()
                    .and_then(|found| found.as_ref().ok())
                    .and_then(|rows| rows.get(active.get()).map(|row| row.0.clone()))
            });
            if let Some(picked) = picked {
                open.set(false);
                query.set(String::new());
                navigate(&format!("/market/{picked}"), Default::default());
            }
        }
        "Escape" => {
            ev.prevent_default();
            close.run(());
        }
        _ => {}
    });
    let on_pick = Callback::new(move |_: ()| {
        open.set(false);
        query.set(String::new());
    });
    view! {
        <div class="picker">
            <button node_ref=button class="picker-button" aria-haspopup="dialog" aria-expanded=move || open.get().to_string() on:click=toggle
                title="Switch market">
                <Coin symbol=symbol.clone() size=36 />
                <span class="picker-names">
                    <span class="picker-pair">{pair}</span>
                    <span class="picker-name">{name}</span>
                </span>
                <span class="picker-chevron" class:open=move || open.get()><Glyph icon=Icon::ChevronDown size=16 /></span>
            </button>
            <Show when=move || open.get()>
                <div class="picker-backdrop" on:click=move |_| close.run(())></div>
                <div class="picker-panel" role="dialog" aria-label="Switch market">
                    <SearchBox query=query node=input on_key=on_key />
                    <div class="mlist-cols"><span>"Market"</span><span>"Price, 24h"</span></div>
                    <div class="picker-list">
                        <MarketList rows=found active=active on_pick=on_pick />
                    </div>
                    <div class="picker-foot">
                        <span class="faint">"Arrows move, Enter opens, Escape closes"</span>
                        <A href="/" on:click=move |_| on_pick.run(())>"All markets"</A>
                    </div>
                </div>
            </Show>
        </div>
    }
}
