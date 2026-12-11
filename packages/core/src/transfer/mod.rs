// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Moving money.
//!
//! - [`deposit`]: where to send a stablecoin (`GET /api/getDepositAddress`), and the ERC-20
//!   transfer's calldata for the wallet to send.
//! - [`withdraw`](mod@withdraw): a withdrawal request (`POST /api/v2/sendWithdrawRequest`), or the
//!   calldata for the same request on-chain (PositionManager on Polygon), paid to the account's
//!   registered wallet.
//! - [`staking`]: staking a funding asset and redeeming a 24-hour stake, which the venue takes as
//!   orders.
//!
//! Nothing here moves money by itself: a deposit is the wallet's own transfer, and a withdrawal
//! request needs a key with withdrawal permission and is checked again by the venue and its
//! contracts before anything is paid.

pub mod deposit;
pub mod staking;
pub mod withdraw;

pub use deposit::{
    DEPOSIT_ASSETS, DepositAddress, USDT_DECIMALS, USDT_ETHEREUM, deposit_address, deposit_address_call, erc20_transfer,
};
pub use staking::{StakeTerm, redeem_call, stake, stake_call};
pub use withdraw::{
    POLYGON_CHAIN_ID, POSITION_MANAGER, Withdrawal, WithdrawalAnswer, polygon_withdraw, withdraw, withdraw_call,
};

#[cfg(test)]
#[path = "tests/transfer.rs"]
mod tests;
