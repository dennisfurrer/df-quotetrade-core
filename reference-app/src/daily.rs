// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The last 24 hours of each market a page shows, read once per visit: hourly bars from the
//! reference market the venue maps it to (`markets::market_bars`), and a ticker read for markets
//! the shared live feed does not follow. Reads run four at a time, in the order pages ask.

use std::collections::{HashMap, VecDeque};

use df_quotetrade_core::Dec;
use df_quotetrade_core::markets::{self, Interval};
use leptos::prelude::*;

use crate::state::AppState;

/// Reads at once.
const AT_ONCE: usize = 4;

/// A market's last 24 hours.
#[derive(Clone, PartialEq)]
pub struct Day {
    /// Hourly closes, oldest first.
    pub closes: Vec<Dec>,
    /// From the first open to the last close, as a fraction.
    pub change: Option<Dec>,
    pub low: Dec,
    pub high: Dec,
    /// In the reference market's volume unit, usually the base asset.
    pub volume: Dec,
}

/// What has been read for a market. `None` while the read is pending.
#[derive(Clone, PartialEq, Default)]
pub struct Read {
    pub day: Option<Option<Day>>,
    /// Bid and ask from a ticker read.
    pub quote: Option<(Dec, Dec)>,
}

#[derive(Clone, Copy)]
pub struct Daily {
    app: AppState,
    owner: StoredValue<Option<Owner>>,
    slots: StoredValue<HashMap<String, RwSignal<Read>>>,
    queue: StoredValue<VecDeque<(String, bool, u8)>>,
    running: StoredValue<usize>,
}

impl Daily {
    pub fn provide(app: AppState) {
        provide_context(Daily {
            app,
            owner: StoredValue::new(Owner::current()),
            slots: StoredValue::new(HashMap::new()),
            queue: StoredValue::new(VecDeque::new()),
            running: StoredValue::new(0),
        });
    }

    /// `symbol`'s reads, started on first ask. `quote` also reads its ticker.
    pub fn get(&self, symbol: &str, quote: bool) -> RwSignal<Read> {
        let key = symbol.to_ascii_uppercase();
        if let Some(slot) = self.slots.with_value(|slots| slots.get(&key).copied()) {
            return slot;
        }
        let make = || RwSignal::new(Read::default());
        let slot = self.owner.with_value(|owner| owner.as_ref().map_or_else(make, |owner| owner.with(make)));
        self.slots.update_value(|slots| {
            slots.insert(key.clone(), slot);
        });
        self.queue.update_value(|queue| queue.push_back((key, quote, 0)));
        self.pump();
        slot
    }

    fn pump(self) {
        while self.running.get_value() < AT_ONCE {
            let Some((symbol, quote, tries)) = self.queue.try_update_value(|queue| queue.pop_front()).flatten() else {
                return;
            };
            self.running.update_value(|running| *running += 1);
            let client = self.app.client();
            leptos::task::spawn_local(async move {
                let day = match markets::market_bars(&*client, &symbol, Interval::Hour1, Some(24)).await {
                    Ok(bars) => Some(bars.and_then(|bars| {
                        let (low, high) = bars.range()?;
                        Some(Day {
                            closes: bars.bars.iter().map(|bar| bar.close).collect(),
                            change: bars.change(6),
                            low,
                            high,
                            volume: bars.volume(),
                        })
                    })),
                    // A failed read is asked again, up to twice, at the back of the queue.
                    Err(_) if tries < 2 => {
                        self.queue.try_update_value(|queue| queue.push_back((symbol.clone(), quote, tries + 1)));
                        None
                    }
                    Err(_) => Some(None),
                };
                let ticker = match quote {
                    true => markets::ticker(&*client, &symbol).await.ok().flatten(),
                    false => None,
                };
                if let Some(day) = day
                    && let Some(slot) = self.slots.try_with_value(|slots| slots.get(&symbol).copied()).flatten()
                {
                    let _ = slot.try_set(Read {
                        day: Some(day),
                        quote: ticker.and_then(|ticker| Some((ticker.bid?, ticker.ask?))),
                    });
                }
                self.running.try_update_value(|running| *running = running.saturating_sub(1));
                self.pump();
            });
        }
    }
}

pub fn use_daily() -> Option<Daily> {
    use_context::<Daily>()
}
