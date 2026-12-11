// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Where to deposit (`GET /api/getDepositAddress`, public), and the ERC-20 `transfer` the wallet
//! sends there. The answer names the chain; use the address it gives, never one copied from
//! elsewhere. Retrieving an address moves nothing.

use serde::Deserialize;

use crate::client::{ApiError, Call, Transport, read};
use crate::utils::{Address, Dec, Round, lenient};

/// What the deposit lookup takes.
pub const DEPOSIT_ASSETS: &[&str] = &["USDC", "USDT", "XUSDC"];

/// USDT on Ethereum, as the docs name it.
pub const USDT_ETHEREUM: Address = Address::from_bytes([
    0xda, 0xc1, 0x7f, 0x95, 0x8d, 0x2e, 0xe5, 0x23, 0xa2, 0x20, 0x62, 0x06, 0x99, 0x45, 0x97, 0xc1, 0x3d, 0x83, 0x1e,
    0xc7,
]);

/// USDT's decimals.
pub const USDT_DECIMALS: u32 = 6;

/// Where a deposit goes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct DepositAddress {
    /// The chain the address is on (`ETHEREUM`).
    #[serde(default, deserialize_with = "lenient::text")]
    pub chain: String,
    /// As the venue wrote it; [`DepositAddress::evm`] reads it.
    #[serde(default, deserialize_with = "lenient::text")]
    pub address: String,
}

impl DepositAddress {
    /// The address, when it is an EVM one.
    #[must_use]
    pub fn evm(&self) -> Option<Address> {
        self.address.parse().ok()
    }
}

/// `GET /api/getDepositAddress`.
#[must_use]
pub fn deposit_address_call(asset: &str) -> Call {
    Call::get("/getDepositAddress").query("symbol", asset)
}

/// Where to send `asset` (`USDC`, `USDT` or `XUSDC`).
pub async fn deposit_address(transport: &impl Transport, asset: &str) -> Result<DepositAddress, ApiError> {
    read(transport, deposit_address_call(asset)).await
}

/// The calldata of `transfer(to, amount)` on an ERC-20 with `decimals`: `amount` in whole tokens,
/// refused if it has more places than the token. The wallet sends it to the token's contract.
#[must_use]
pub fn erc20_transfer(to: Address, amount: Dec, decimals: u32) -> Option<Vec<u8>> {
    if !amount.is_positive() || amount.places() > decimals {
        return None;
    }
    let units = u128::try_from(amount.units_at(decimals, Round::Down)?).ok()?;
    let mut data = Vec::with_capacity(68);
    // keccak256("transfer(address,uint256)")[..4]
    data.extend_from_slice(&[0xa9, 0x05, 0x9c, 0xbb]);
    data.extend_from_slice(&[0u8; 12]);
    data.extend_from_slice(to.bytes());
    data.extend_from_slice(&[0u8; 16]);
    data.extend_from_slice(&units.to_be_bytes());
    Some(data)
}
