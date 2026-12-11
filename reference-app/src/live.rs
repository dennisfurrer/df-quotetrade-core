// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Live quotes over the liquidity socket: one feed for the top markets, shared by the rail and the
//! markets page, and one per market page for the symbol it shows. Each symbol's latest ladder and
//! the mids seen since the page opened sit in a signal of their own, so a frame redraws only what
//! shows that symbol.

use std::collections::HashMap;

use df_quotetrade_core::Dec;
use df_quotetrade_core::client::Hosts;
use df_quotetrade_core::client::web::{Feed, clock};
use df_quotetrade_core::live::{Event, Frame, Quote, Session};
use df_quotetrade_core::utils::Round;
use leptos::prelude::*;
use send_wrapper::SendWrapper;

use crate::state::{AppState, Listing};

/// How many of the best ranked markets the shared feed follows.
pub const MAJORS: usize = 24;

/// Mids kept a symbol, at most one a second.
const MIDS: usize = 900;

/// A symbol's latest quote, and the mids seen since its feed opened.
#[derive(Clone, PartialEq)]
pub struct Live {
    pub quote: Quote,
    pub at: u64,
    pub mids: Vec<(u64, Dec)>,
}

impl Live {
    pub fn bid(&self) -> Option<Dec> {
        self.quote.best_bid().map(|level| level.price)
    }

    pub fn ask(&self) -> Option<Dec> {
        self.quote.best_ask().map(|level| level.price)
    }

    pub fn mid(&self) -> Option<Dec> {
        mid(self.bid()?, self.ask()?)
    }

    /// The quoted spread in basis points of the mid.
    pub fn spread_bps(&self) -> Option<Dec> {
        spread_bps(self.bid()?, self.ask()?)
    }

    /// Whether the last mid is above or below the one before it.
    pub fn trend(&self) -> std::cmp::Ordering {
        match self.mids.as_slice() {
            [.., (_, before), (_, last)] => last.cmp(before),
            _ => std::cmp::Ordering::Equal,
        }
    }
}

/// The spread between `bid` and `ask` in basis points of their mid.
pub fn spread_bps(bid: Dec, ask: Dec) -> Option<Dec> {
    let spread = ask.checked_sub(bid)?;
    spread.checked_mul(Dec::from_int(10_000))?.checked_div(mid(bid, ask)?, 2, Round::Nearest)
}

pub fn mid(bid: Dec, ask: Dec) -> Option<Dec> {
    bid.checked_add(ask)?.checked_div(Dec::from_int(2), 8, Round::Nearest)
}

/// Keeps `quote` in `slot`, with its mid added to the history.
fn keep(slot: RwSignal<Option<Live>>, quote: Quote) {
    let now = clock();
    slot.try_update(|held| {
        let mut mids = held.take().map(|live| live.mids).unwrap_or_default();
        let fresh = Live { quote, at: now, mids: Vec::new() };
        if let Some(value) = fresh.mid()
            && mids.last().is_none_or(|(at, _)| now.saturating_sub(*at) >= 1_000)
        {
            mids.push((now, value));
            if mids.len() > MIDS {
                mids.remove(0);
            }
        }
        *held = Some(Live { mids, ..fresh });
    });
}

/// Opens a liquidity socket on `hosts` for `symbols`, each kept in its slot, until the owner is
/// cleaned up. `status` says whether it is live.
fn run(hosts: &Hosts, slots: HashMap<String, RwSignal<Option<Live>>>, status: RwSignal<String>) {
    let mut feed = Feed::start(Session::liquidity(hosts));
    let stopper = SendWrapper::new(feed.stopper());
    on_cleanup(move || stopper.stop());
    leptos::task::spawn_local(async move {
        for symbol in slots.keys() {
            let _ = feed.subscribe(symbol).await;
        }
        while let Some(event) = feed.next().await {
            match event {
                Event::Opened => {
                    let _ = status.try_set("Live".to_owned());
                }
                Event::Closed { reason, retry } => {
                    let _ = status.try_set(format!("Reconnecting in {} s ({reason})", retry.after_ms / 1_000));
                }
                Event::Frame(frame) => {
                    if let Frame::Quote(quote) = *frame
                        && let Some(slot) = slots.get(&quote.symbol.to_ascii_uppercase())
                    {
                        keep(*slot, quote);
                    }
                }
                Event::Unreadable(_) => {}
            }
        }
    });
}

/// The shared feed's quotes, by symbol.
#[derive(Clone, Copy)]
pub struct Majors {
    pub slots: RwSignal<HashMap<String, RwSignal<Option<Live>>>>,
    pub status: RwSignal<String>,
}

impl Majors {
    /// Starts following the best ranked markets once the listing has loaded.
    pub fn provide(app: AppState, listing: Listing) {
        let majors = Majors {
            slots: RwSignal::new(HashMap::new()),
            status: RwSignal::new("Waiting for the listing".to_owned()),
        };
        provide_context(majors);
        let owner = Owner::current();
        Effect::new(move |started: Option<bool>| {
            if started == Some(true) {
                return true;
            }
            let Some(symbols) = listing.get() else { return false };
            let slots: HashMap<String, RwSignal<Option<Live>>> = symbols
                .iter()
                .take(MAJORS)
                .map(|symbol| (symbol.symbol.to_ascii_uppercase(), RwSignal::new(None)))
                .collect();
            majors.slots.set(slots.clone());
            majors.status.set("Connecting".to_owned());
            let hosts = app.hosts();
            if let Some(owner) = &owner {
                owner.with(|| run(&hosts, slots, majors.status));
            }
            true
        });
    }

    /// `symbol`'s slot, when the shared feed follows it. Tracked: a view that asks before the feed
    /// starts is redrawn once it has.
    pub fn get(&self, symbol: &str) -> Option<RwSignal<Option<Live>>> {
        self.slots.with(|slots| slots.get(&symbol.to_ascii_uppercase()).copied())
    }
}

pub fn use_majors() -> Option<Majors> {
    use_context::<Majors>()
}

/// Follows `symbol` on a socket of its own until the calling component is cleaned up.
pub fn watch(hosts: &Hosts, symbol: &str) -> (RwSignal<Option<Live>>, RwSignal<String>) {
    let slot = RwSignal::new(None);
    let status = RwSignal::new("Connecting".to_owned());
    let mut slots = HashMap::new();
    slots.insert(symbol.to_ascii_uppercase(), slot);
    run(hosts, slots, status);
    (slot, status)
}
