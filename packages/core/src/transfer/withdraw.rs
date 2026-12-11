// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! A withdrawal request, made one of two ways, each paid to the account's registered wallet:
//!
//! - through the API (`POST /api/v2/sendWithdrawRequest`, signed, with a fresh nonce): [`withdraw`];
//! - on-chain, by the registered wallet calling `withdraw(string,int64)` on the PositionManager on
//!   Polygon ([`polygon_withdraw`]), the request the venue's Proof of Withdrawals page shows.
//!
//! The API request needs a key with withdrawal permission (a trade-only key is refused), the
//! asset's instrument id, and a 2FA code when the account has 2FA. Its quantity is an integer
//! string in the token's base units (50 USDT is `"50000000"` at scale 6). Either way, accepted is
//! not paid: the payout follows on the funding chain (Ethereum, or XDC for `XUSDC`) once the venue's
//! contracts allow it.

use serde::Deserialize;

use crate::client::{ApiError, Call, Fresh, Transport, read};
use crate::trade::Invalid;
use crate::utils::{Address, Dec, Round};

/// The PositionManager on Polygon: where a wallet sends an on-chain withdrawal request.
pub const POSITION_MANAGER: Address = Address::from_bytes([
    0xf8, 0x57, 0xac, 0x7b, 0xed, 0x76, 0xb4, 0x3c, 0x54, 0x57, 0xf5, 0x64, 0x83, 0x80, 0x3c, 0x4c, 0xeb, 0xbd, 0x7e,
    0xff,
]);

/// Polygon PoS, the chain the on-chain request is sent on.
pub const POLYGON_CHAIN_ID: u64 = 137;

/// The calldata of `withdraw(asset, amount)` on the [`POSITION_MANAGER`]: `asset` as the venue names
/// it (`USDC`, `USDT`, `XUSDC` for USDC paid on XDC), `amount` in whole tokens at `decimals` (12.50
/// USDC is sent as 12500000). Refused when the amount is not above zero, has more places than the
/// token, or does not fit an `int64`. The wallet signs and sends it on Polygon and pays gas in POL;
/// a reverted transaction requests nothing.
#[must_use]
pub fn polygon_withdraw(asset: &str, amount: Dec, decimals: u32) -> Option<Vec<u8>> {
    if asset.is_empty() || !amount.is_positive() || amount.places() > decimals {
        return None;
    }
    let units = i64::try_from(amount.units_at(decimals, Round::Down)?).ok()?;
    let word = |value: u64| {
        let mut word = [0u8; 32];
        word[24..].copy_from_slice(&value.to_be_bytes());
        word
    };
    let mut data = Vec::with_capacity(4 + 32 * 4 + asset.len());
    // keccak256("withdraw(string,int64)")[..4]
    data.extend_from_slice(&[0x09, 0x6c, 0xd0, 0x45]);
    data.extend_from_slice(&word(64));
    data.extend_from_slice(&word(units.unsigned_abs()));
    data.extend_from_slice(&word(u64::try_from(asset.len()).ok()?));
    data.extend_from_slice(asset.as_bytes());
    data.resize(data.len() + (32 - asset.len() % 32) % 32, 0);
    Some(data)
}

/// A withdrawal request.
#[derive(Clone, PartialEq, Eq)]
pub struct Withdrawal {
    /// The account withdrawn from, which must be the key's.
    pub user_id: i64,
    /// The asset's instrument id, from the deployment's catalog.
    pub instrument_id: i64,
    /// In whole tokens.
    pub amount: Dec,
    /// The token's decimals.
    pub scale: u32,
    /// The registered wallet; the venue pays nowhere else.
    pub address: String,
    /// The 2FA code, when the account needs one.
    pub code: Option<String>,
}

impl std::fmt::Debug for Withdrawal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Withdrawal")
            .field("user_id", &self.user_id)
            .field("instrument_id", &self.instrument_id)
            .field("amount", &self.amount)
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl Withdrawal {
    /// The quantity as sent: base units at the token's scale.
    pub fn units(&self) -> Result<String, Invalid> {
        if !self.amount.is_positive() {
            return Err(Invalid::NotPositive("amount"));
        }
        if self.amount.places() > self.scale {
            return Err(Invalid::TooFine { field: "amount", places: self.amount.places(), most: self.scale });
        }
        self.amount
            .units_at(self.scale, Round::Down)
            .map(|units| units.to_string())
            .ok_or(Invalid::Range("amount", "too large"))
    }

    /// `POST /api/v2/sendWithdrawRequest`.
    pub fn call(&self) -> Result<Call, Invalid> {
        if self.address.trim().is_empty() {
            return Err(Invalid::Missing("the registered wallet's address"));
        }
        Ok(Call::post("/v2/sendWithdrawRequest")
            .field("userId", self.user_id)
            .field("account", self.user_id)
            .field("instrumentId", self.instrument_id)
            .field("quantity", self.units()?)
            .field("quantity_scale", self.scale)
            .field("address", self.address.as_str())
            .maybe_field("code", self.code.as_deref())
            .signed()
            .fresh(Fresh::NONCE))
    }
}

/// What a withdrawal request answered: kept whole, since its fields are not documented.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(transparent)]
pub struct WithdrawalAnswer(pub serde_json::Value);

/// The withdrawal's call; see [`Withdrawal::call`].
pub fn withdraw_call(withdrawal: &Withdrawal) -> Result<Call, Invalid> {
    withdrawal.call()
}

/// Requests a withdrawal.
pub async fn withdraw(
    transport: &impl Transport,
    withdrawal: &Withdrawal,
) -> Result<WithdrawalAnswer, crate::trade::TradeError> {
    let read: Result<WithdrawalAnswer, ApiError> = read(transport, withdrawal.call()?).await;
    Ok(read?)
}
