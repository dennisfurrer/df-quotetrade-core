// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The enums orders are described by, as the venue writes them. The REST answers use names
//! (`FILLED`, `FILL_OR_KILL`); the private stream uses FIX codes (`"2"` for filled, `"4"` for
//! fill or kill). Each enum reads both, and a value it does not know is kept as
//! [`OrderStatus::Other`] (and the like) rather than refused, so a new state never breaks a read.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Reads an enum from its text, a JSON number read as its digits.
fn text_of<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Loose {
        Words(String),
        Number(i64),
    }
    Ok(match Option::<Loose>::deserialize(deserializer)? {
        None => String::new(),
        Some(Loose::Words(text)) => text,
        Some(Loose::Number(number)) => number.to_string(),
    })
}

macro_rules! venue_enum {
    ($(#[$doc:meta])* $name:ident { $($(#[$vdoc:meta])* $variant:ident => $wire:literal $(| $alias:literal)*,)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vdoc])* $variant,)*
            /// A value this build does not know, as the venue wrote it.
            Other(String),
        }

        impl $name {
            /// How it is sent.
            #[must_use]
            pub fn as_str(&self) -> &str {
                match self {
                    $($name::$variant => $wire,)*
                    $name::Other(text) => text,
                }
            }

            /// From how the venue writes it, any case.
            #[must_use]
            pub fn read(text: &str) -> $name {
                let upper = text.trim().to_ascii_uppercase();
                match upper.as_str() {
                    $($wire $(| $alias)* => $name::$variant,)*
                    _ => $name::Other(text.trim().to_owned()),
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Ok($name::read(&text_of(deserializer)?))
            }
        }
    };
}

venue_enum! {
    /// Buy or sell. The private stream writes `1` and `2`.
    Side {
        Buy => "BUY" | "1",
        Sell => "SELL" | "2",
    }
}

impl Side {
    /// The other side.
    #[must_use]
    pub fn opposite(&self) -> Side {
        match self {
            Side::Buy => Side::Sell,
            Side::Sell => Side::Buy,
            Side::Other(text) => Side::Other(text.clone()),
        }
    }
}

venue_enum! {
    /// An order's type: the two regular ones, and the names managed orders and order lists use.
    /// The private stream writes FIX codes (`1` market, `2` limit, `3` stop, `4` stop limit).
    OrderType {
        Market => "MARKET" | "1",
        Limit => "LIMIT" | "2",
        /// A persistent limit the API holds until its price is available.
        SyntheticLimit => "SYNTHETIC_LIMIT",
        StopMarket => "STOP_MARKET" | "STOP" | "STOP_LOSS" | "3",
        StopLimit => "STOP_LOSS_LIMIT" | "STOP_LIMIT" | "4",
        TakeProfitMarket => "TAKE_PROFIT_MARKET" | "TAKE_PROFIT",
        TakeProfitLimit => "TAKE_PROFIT_LIMIT",
        TrailingStopMarket => "TRAILING_STOP_MARKET" | "TRAILING_STOP",
        TrailingStopLimit => "TRAILING_STOP_LIMIT",
        /// A synthetic maker: no exchange queue and no maker fee.
        LimitMaker => "LIMIT_MAKER" | "POST_ONLY",
        Iceberg => "ICEBERG",
        Twap => "TWAP",
        Vwap => "VWAP",
        /// Participation of volume.
        Pov => "POV",
    }
}

venue_enum! {
    /// How long an order may work. Answers spell it out (`GOOD_TILL_CANCEL`, `FILL_OR_KILL`); the
    /// private stream writes FIX codes (`1` GTC, `3` IOC, `4` FOK, `6` GTD).
    TimeInForce {
        Gtc => "GTC" | "GOOD_TILL_CANCEL" | "1",
        Ioc => "IOC" | "IMMEDIATE_OR_CANCEL" | "3",
        Fok => "FOK" | "FILL_OR_KILL" | "4",
        /// Good till a date: a managed parent with an expiry.
        Gtd => "GTD" | "GOOD_TILL_DATE" | "6",
        /// Post only: a synthetic maker.
        Gtx => "GTX",
    }
}

venue_enum! {
    /// Where an order stands. The private stream writes FIX codes (`0` new, `1` partly filled, `2`
    /// filled, `4` canceled, `8` rejected, `C` expired, `A` pending new).
    OrderStatus {
        New => "NEW" | "0",
        PartiallyFilled => "PARTIALLY_FILLED" | "1",
        Filled => "FILLED" | "2",
        Canceled => "CANCELED" | "CANCELLED" | "4",
        PendingCancel => "PENDING_CANCEL" | "6",
        /// A held leg of a list, waiting for its working order to fill.
        PendingNew => "PENDING_NEW" | "A",
        Rejected => "REJECTED" | "8",
        Expired => "EXPIRED" | "C" | "DONE_FOR_DAY" | "3",
        Unknown => "UNKNOWN",
    }
}

impl OrderStatus {
    /// Whether nothing more happens to the order: filled, canceled, rejected or expired.
    #[must_use]
    pub const fn is_final(&self) -> bool {
        matches!(self, OrderStatus::Filled | OrderStatus::Canceled | OrderStatus::Rejected | OrderStatus::Expired)
    }

    /// Whether it may still fill.
    #[must_use]
    pub const fn is_open(&self) -> bool {
        matches!(
            self,
            OrderStatus::New | OrderStatus::PartiallyFilled | OrderStatus::PendingNew | OrderStatus::PendingCancel
        )
    }
}

venue_enum! {
    /// What an execution report says happened (the private stream's `x`, FIX ExecType).
    ExecType {
        New => "NEW" | "0",
        Trade => "TRADE" | "F",
        Canceled => "CANCELED" | "4",
        Replaced => "REPLACED" | "5",
        Rejected => "REJECTED" | "8",
        Expired => "EXPIRED" | "C",
        Restated => "RESTATED" | "D",
        Status => "ORDER_STATUS" | "I",
    }
}

venue_enum! {
    /// A managed parent's own state: separate from its `status`.
    ApiState {
        /// Valid and waiting: a limit waiting for its price, a stop for its trigger.
        Waiting => "WAITING",
        /// A child is in flight.
        Working => "WORKING",
        /// The outcome is not known: reconcile by its ids before sending anything again.
        Unknown => "UNKNOWN",
        Filled => "FILLED",
        Canceled => "CANCELED",
        Expired => "EXPIRED",
        Rejected => "REJECTED",
    }
}

venue_enum! {
    /// A linked list's status (`listStatusType`).
    ListStatusType {
        /// Answering a failed action.
        Response => "RESPONSE",
        ExecStarted => "EXEC_STARTED",
        AllDone => "ALL_DONE",
    }
}

venue_enum! {
    /// A linked list's order status (`listOrderStatus`).
    ListOrderStatus {
        Executing => "EXECUTING",
        AllDone => "ALL_DONE",
        Reject => "REJECT",
    }
}
