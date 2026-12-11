// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! API-managed parents (`POST /api/v2/order` with `apiManaged: true`): the API holds the parent
//! and submits executable children through the quote path when its condition is met; the engine
//! sees only the children. An acknowledgement means the parent was accepted, not that anything
//! filled: read [`Order::api_state`] as well as its status.
//!
//! Needs a deployment with advanced orders on, a USD market, and the account owner's data-sharing
//! consent, given in the venue's own app ([`crate::client::ApiError::needs_consent`]).
//!
//! - **Types**: a persistent limit; stop and take-profit, market or limit; trailing stop, market or
//!   limit; a synthetic maker; an iceberg; TWAP, VWAP and POV schedules.
//! - **Triggers** watch the executable side: the ask for a buy, the bid for a sell.
//! - **Size**: an opening notional of at least $15 ([`Managed::check_notional`]); reduce-only
//!   orders are exempt.
//! - **Pages**: every managed parent across markets, newest first (`GET /api/v3/openOrders`), and
//!   cancel-all (`DELETE /api/v3/openOrders`).

use serde::Deserialize;

use crate::client::{ApiError, Call, Fresh, Transport, read};
use crate::trade::error::{self, Invalid, TradeError};
use crate::trade::{MIN_NOTIONAL_USD, Order};
use crate::utils::{Dec, OrderType, Side, TimeInForce};

/// A trailing stop's distance: one of three.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trailing {
    /// Basis points, 1 to 9,999 (`trailingDelta`).
    Bps(u32),
    /// A percentage above zero and below 100: 1.5 is 1.5% (`price2`).
    Percent(Dec),
    /// A USD distance, at most eight places (`trailingAmount`).
    Amount(Dec),
}

/// A schedule: TWAP and VWAP attempts, or POV's participation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Schedule {
    /// Between attempts, 1,000 to 86,400,000 ms.
    pub interval_ms: Option<u64>,
    /// Attempts, 2 to 10,000.
    pub count: Option<u32>,
    /// Before the first, 0 to 604,800,000 ms.
    pub delay_ms: Option<u64>,
    /// A weight an attempt, at least one above zero (VWAP; the venue makes its own from history
    /// without one).
    pub volume_profile: Vec<u32>,
    /// POV's share of fresh volume, 1 to 10,000 bps.
    pub participation_bips: Option<u32>,
}

/// A managed parent, before it is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Managed {
    /// The pair (`BTC/USD`).
    pub symbol: String,
    pub side: Side,
    /// In the base asset, at most six places.
    pub quantity: Dec,
    pub order_type: OrderType,
    /// The limit.
    pub price: Option<Dec>,
    /// The trigger; for a trailing stop, when tracking starts.
    pub stop_price: Option<Dec>,
    pub trailing: Option<Trailing>,
    /// A trailing limit's distance from the trigger (added for a buy), instead of a fixed price.
    pub limit_offset: Option<Dec>,
    /// An iceberg's shown quantity.
    pub iceberg_qty: Option<Dec>,
    pub schedule: Option<Schedule>,
    /// A price-capped schedule: `LIMIT` with 180 (TWAP), 1,000,002 (VWAP) or 1,000,004 (POV).
    pub target_strategy: Option<u32>,
    /// Good till this time, unix ms; good till canceled when `None`.
    pub expire_time: Option<u64>,
    pub reduce_only: bool,
    /// 1 to 36 letters, digits, `_`, `.` or `-`.
    pub client_id: Option<String>,
    pub account: Option<i64>,
}

impl Managed {
    fn new(symbol: &str, side: Side, quantity: Dec, order_type: OrderType) -> Managed {
        Managed {
            symbol: crate::markets::pair(symbol),
            side,
            quantity,
            order_type,
            price: None,
            stop_price: None,
            trailing: None,
            limit_offset: None,
            iceberg_qty: None,
            schedule: None,
            target_strategy: None,
            expire_time: None,
            reduce_only: false,
            client_id: None,
            account: None,
        }
    }

    /// A limit the API holds until its price is there.
    #[must_use]
    pub fn persistent_limit(symbol: &str, side: Side, quantity: Dec, price: Dec) -> Managed {
        Managed { price: Some(price), ..Managed::new(symbol, side, quantity, OrderType::SyntheticLimit) }
    }

    /// A market order once the executable side reaches `stop` (at or above for a buy).
    #[must_use]
    pub fn stop_market(symbol: &str, side: Side, quantity: Dec, stop: Dec) -> Managed {
        Managed { stop_price: Some(stop), ..Managed::new(symbol, side, quantity, OrderType::StopMarket) }
    }

    /// A limit at `price` once the executable side reaches `stop`.
    #[must_use]
    pub fn stop_limit(symbol: &str, side: Side, quantity: Dec, stop: Dec, price: Dec) -> Managed {
        Managed {
            stop_price: Some(stop),
            price: Some(price),
            ..Managed::new(symbol, side, quantity, OrderType::StopLimit)
        }
    }

    /// A market order once the executable side reaches `stop` (at or below for a buy).
    #[must_use]
    pub fn take_profit_market(symbol: &str, side: Side, quantity: Dec, stop: Dec) -> Managed {
        Managed { stop_price: Some(stop), ..Managed::new(symbol, side, quantity, OrderType::TakeProfitMarket) }
    }

    /// A limit at `price` once the executable side reaches `stop`.
    #[must_use]
    pub fn take_profit_limit(symbol: &str, side: Side, quantity: Dec, stop: Dec, price: Dec) -> Managed {
        Managed {
            stop_price: Some(stop),
            price: Some(price),
            ..Managed::new(symbol, side, quantity, OrderType::TakeProfitLimit)
        }
    }

    /// A market order once the price moves `trailing` from its best since tracking began.
    #[must_use]
    pub fn trailing_stop(symbol: &str, side: Side, quantity: Dec, trailing: Trailing) -> Managed {
        Managed { trailing: Some(trailing), ..Managed::new(symbol, side, quantity, OrderType::TrailingStopMarket) }
    }

    /// A limit once the price moves `trailing`: at a fixed `price`, or set [`Managed::limit_offset`].
    #[must_use]
    pub fn trailing_limit(symbol: &str, side: Side, quantity: Dec, trailing: Trailing, price: Option<Dec>) -> Managed {
        Managed {
            trailing: Some(trailing),
            price,
            ..Managed::new(symbol, side, quantity, OrderType::TrailingStopLimit)
        }
    }

    /// A synthetic maker at `price`: no exchange queue and no maker fee.
    #[must_use]
    pub fn maker(symbol: &str, side: Side, quantity: Dec, price: Dec) -> Managed {
        Managed { price: Some(price), ..Managed::new(symbol, side, quantity, OrderType::LimitMaker) }
    }

    /// An iceberg at `price`, showing `shown` at a time.
    #[must_use]
    pub fn iceberg(symbol: &str, side: Side, quantity: Dec, price: Dec, shown: Dec) -> Managed {
        Managed {
            price: Some(price),
            iceberg_qty: Some(shown),
            ..Managed::new(symbol, side, quantity, OrderType::Iceberg)
        }
    }

    /// A TWAP over `count` attempts `interval_ms` apart.
    #[must_use]
    pub fn twap(symbol: &str, side: Side, quantity: Dec, interval_ms: u64, count: u32) -> Managed {
        let schedule = Schedule { interval_ms: Some(interval_ms), count: Some(count), ..Schedule::default() };
        Managed { schedule: Some(schedule), ..Managed::new(symbol, side, quantity, OrderType::Twap) }
    }

    /// A VWAP over `count` attempts `interval_ms` apart, weighted by the venue's volume (or set
    /// [`Schedule::volume_profile`]).
    #[must_use]
    pub fn vwap(symbol: &str, side: Side, quantity: Dec, interval_ms: u64, count: u32) -> Managed {
        let schedule = Schedule { interval_ms: Some(interval_ms), count: Some(count), ..Schedule::default() };
        Managed { schedule: Some(schedule), ..Managed::new(symbol, side, quantity, OrderType::Vwap) }
    }

    /// A share of fresh volume, `participation_bips` (1,000 is 10%).
    #[must_use]
    pub fn pov(symbol: &str, side: Side, quantity: Dec, participation_bips: u32) -> Managed {
        let schedule = Schedule { participation_bips: Some(participation_bips), ..Schedule::default() };
        Managed { schedule: Some(schedule), ..Managed::new(symbol, side, quantity, OrderType::Pov) }
    }

    #[must_use]
    pub fn client_id(mut self, id: impl Into<String>) -> Managed {
        self.client_id = Some(id.into());
        self
    }

    #[must_use]
    pub const fn reduce_only(mut self) -> Managed {
        self.reduce_only = true;
        self
    }

    /// Good till `expire_ms`, unix ms.
    #[must_use]
    pub const fn expires(mut self, expire_ms: u64) -> Managed {
        self.expire_time = Some(expire_ms);
        self
    }

    #[must_use]
    pub const fn account(mut self, account: i64) -> Managed {
        self.account = Some(account);
        self
    }

    /// The price the venue admits it at: its limit, else its trigger, else `reference` (the
    /// quote).
    #[must_use]
    pub fn admission_price(&self, reference: Dec) -> Dec {
        self.price.or(self.stop_price).unwrap_or(reference)
    }

    /// Whether its opening notional, at its admission price, meets the venue's $15. A reduce-only
    /// order is exempt. The venue checks each child again at its quote.
    pub fn check_notional(&self, reference: Dec) -> Result<(), Invalid> {
        if self.reduce_only {
            return Ok(());
        }
        let notional = self.quantity.checked_mul(self.admission_price(reference)).unwrap_or(Dec::ZERO);
        match notional >= MIN_NOTIONAL_USD {
            true => Ok(()),
            false => Err(Invalid::Range("notional", "an opening order is at least $15")),
        }
    }

    fn check(&self) -> Result<(), Invalid> {
        error::quantity("quantity", self.quantity)?;
        if let Some(id) = &self.client_id {
            error::managed_id(id)?;
        }
        if let Some(price) = self.price {
            error::price("price", price)?;
        }
        if let Some(stop) = self.stop_price {
            error::price("stopPrice", stop)?;
        }
        if let Some(shown) = self.iceberg_qty {
            error::quantity("icebergQty", shown)?;
            if shown > self.quantity {
                return Err(Invalid::Range("icebergQty", "at most the order's quantity"));
            }
        }
        let needs = |field: Option<Dec>, name| field.map(|_| ()).ok_or(Invalid::Missing(name));
        match self.order_type {
            OrderType::SyntheticLimit | OrderType::Limit | OrderType::LimitMaker => needs(self.price, "price")?,
            OrderType::StopMarket | OrderType::TakeProfitMarket => {
                needs(self.stop_price, "stopPrice")?;
                if self.price.is_some() {
                    return Err(Invalid::Unwanted("price"));
                }
            }
            OrderType::StopLimit | OrderType::TakeProfitLimit => {
                needs(self.stop_price, "stopPrice")?;
                needs(self.price, "price")?;
            }
            OrderType::TrailingStopMarket => {
                self.trailing.ok_or(Invalid::Missing("a trailing distance"))?;
            }
            OrderType::TrailingStopLimit => {
                self.trailing.ok_or(Invalid::Missing("a trailing distance"))?;
                if self.price.is_none() && self.limit_offset.is_none() {
                    return Err(Invalid::Missing("price or limitOffset"));
                }
            }
            OrderType::Iceberg => {
                needs(self.price, "price")?;
                needs(self.iceberg_qty, "icebergQty")?;
            }
            OrderType::Twap | OrderType::Vwap => {
                let schedule = self.schedule.as_ref().ok_or(Invalid::Missing("a schedule"))?;
                schedule.interval_ms.ok_or(Invalid::Missing("interval"))?;
                schedule.count.ok_or(Invalid::Missing("intervalCount"))?;
            }
            OrderType::Pov => {
                let schedule = self.schedule.as_ref().ok_or(Invalid::Missing("a schedule"))?;
                schedule.participation_bips.ok_or(Invalid::Missing("participationBips"))?;
            }
            _ => {}
        }
        if let Some(trailing) = self.trailing {
            match trailing {
                Trailing::Bps(bps) if !(1..=9_999).contains(&bps) => {
                    return Err(Invalid::Range("trailingDelta", "1 to 9,999 bps"));
                }
                Trailing::Percent(percent) if !percent.is_positive() || percent >= Dec::from_int(100) => {
                    return Err(Invalid::Range("price2", "above 0 and below 100"));
                }
                Trailing::Amount(amount) => {
                    error::price("trailingAmount", amount)?;
                }
                _ => {}
            }
        }
        if let Some(schedule) = &self.schedule {
            check_schedule(schedule)?;
        }
        Ok(())
    }

    /// The parent's call, or why it would be refused.
    pub fn call(&self) -> Result<Call, Invalid> {
        self.check()?;
        let wire = |dec: Option<Dec>| dec.map(Dec::to_wire);
        let mut call = Call::post("/v2/order")
            .field("symbol", self.symbol.as_str())
            .field("side", self.side.as_str())
            .field("type", self.order_type.as_str())
            .field("apiManaged", true)
            .field("quantity", self.quantity.to_wire())
            .maybe_field("price", wire(self.price))
            .maybe_field("stopPrice", wire(self.stop_price));
        call = match self.trailing {
            Some(Trailing::Bps(bps)) => call.field("trailingDelta", bps),
            Some(Trailing::Percent(percent)) => call.field("price2", percent.to_wire()),
            Some(Trailing::Amount(amount)) => call.field("trailingAmount", amount.to_wire()),
            None => call,
        };
        call =
            call.maybe_field("limitOffset", wire(self.limit_offset)).maybe_field("icebergQty", wire(self.iceberg_qty));
        if let Some(schedule) = &self.schedule {
            let profile = (!schedule.volume_profile.is_empty())
                .then(|| schedule.volume_profile.iter().map(u32::to_string).collect::<Vec<_>>().join(","));
            call = call
                .maybe_field("interval", schedule.interval_ms)
                .maybe_field("intervalCount", schedule.count)
                .maybe_field("intervalDelay", schedule.delay_ms)
                .maybe_field("volumeProfile", profile)
                .maybe_field("participationBips", schedule.participation_bips);
        }
        let lifetime = match self.expire_time {
            Some(_) => TimeInForce::Gtd,
            None => TimeInForce::Gtc,
        };
        let call = call
            .maybe_field("targetStrategy", self.target_strategy)
            .field("timeInForce", lifetime.as_str())
            .maybe_field("expireTime", self.expire_time)
            .maybe_field("reduceOnly", self.reduce_only.then_some(true))
            .maybe_field("newClientOrderId", self.client_id.as_deref())
            .maybe_field("account", self.account);
        Ok(call.signed().fresh(Fresh::BOTH).places(1))
    }
}

fn check_schedule(schedule: &Schedule) -> Result<(), Invalid> {
    if schedule.interval_ms.is_some_and(|ms| !(1_000..=86_400_000).contains(&ms)) {
        return Err(Invalid::Range("interval", "1,000 to 86,400,000 ms"));
    }
    if schedule.count.is_some_and(|count| !(2..=10_000).contains(&count)) {
        return Err(Invalid::Range("intervalCount", "2 to 10,000"));
    }
    if schedule.delay_ms.is_some_and(|ms| ms > 604_800_000) {
        return Err(Invalid::Range("intervalDelay", "0 to 604,800,000 ms"));
    }
    if !schedule.volume_profile.is_empty() && schedule.volume_profile.iter().all(|weight| *weight == 0) {
        return Err(Invalid::Range("volumeProfile", "at least one weight above zero"));
    }
    if schedule.participation_bips.is_some_and(|bips| !(1..=10_000).contains(&bips)) {
        return Err(Invalid::Range("participationBips", "1 to 10,000"));
    }
    Ok(())
}

/// The parent's call; see [`Managed::call`].
pub fn place_managed_call(order: &Managed) -> Result<Call, Invalid> {
    order.call()
}

/// Places a managed parent. Check the answer's `apiManaged` and `apiState`: without advanced
/// orders on, a deployment may read a named type as a regular order.
pub async fn place_managed(transport: &impl Transport, order: &Managed) -> Result<Order, TradeError> {
    Ok(read(transport, order.call()?).await?)
}

/// A page of managed parents.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedPage {
    #[serde(default)]
    pub api_managed: bool,
    #[serde(default)]
    pub includes_history: bool,
    #[serde(default)]
    pub newest_first: bool,
    /// Every matching parent, not the page's count.
    #[serde(default)]
    pub total: u64,
    /// The next page's cursor; 0 at the end.
    #[serde(default)]
    pub next_order_id: i64,
    #[serde(default)]
    pub orders: Vec<Order>,
}

impl ManagedPage {
    /// The cursor of the next page, when there is one.
    #[must_use]
    pub const fn next(&self) -> Option<i64> {
        match self.next_order_id {
            0 => None,
            cursor => Some(cursor),
        }
    }
}

/// `GET /api/v3/openOrders`: `limit` parents (1 to 1,000) after `after` (0 for the first page,
/// then [`ManagedPage::next`]); finished ones too with `history`; the newest first with
/// `newest_first`.
pub fn managed_orders_call(history: bool, newest_first: bool, limit: u32, after: i64) -> Result<Call, Invalid> {
    if !(1..=1_000).contains(&limit) {
        return Err(Invalid::Range("limit", "1 to 1,000"));
    }
    if after > 0 {
        return Err(Invalid::Range("afterOrderId", "0 or a cursor the venue gave, never above 0"));
    }
    Ok(Call::get("/v3/openOrders")
        .query("apiManaged", true)
        .query("includeHistory", history)
        .query("newestFirst", newest_first)
        .query("limit", limit)
        .query("afterOrderId", after)
        .signed()
        .fresh(Fresh::NONCE))
}

/// One page of the account's managed parents across every market.
pub async fn managed_orders(
    transport: &impl Transport,
    history: bool,
    newest_first: bool,
    limit: u32,
    after: i64,
) -> Result<ManagedPage, TradeError> {
    Ok(read(transport, managed_orders_call(history, newest_first, limit, after)?).await?)
}

/// What a cancel-all did. A cancel pending may still see a child fill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelAllAnswer {
    #[serde(default)]
    pub matched_count: u64,
    #[serde(default)]
    pub canceled_count: u64,
    #[serde(default)]
    pub cancel_pending_count: u64,
}

/// `DELETE /api/v3/openOrders`.
#[must_use]
pub fn cancel_all_managed_call() -> Call {
    Call::delete("/v3/openOrders").field("apiManaged", true).signed().fresh(Fresh::NONCE).places(1)
}

/// Cancels every pending managed parent on every market of the account.
pub async fn cancel_all_managed(transport: &impl Transport) -> Result<CancelAllAnswer, ApiError> {
    read(transport, cancel_all_managed_call()).await
}
