// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Deposits, withdrawals and staking as they go out.

use super::*;
use crate::test_support::{Recorded, block_on, fixture};
use crate::utils::{Address, Dec, hex};

fn dec(text: &str) -> Dec {
    Dec::parse(text).unwrap()
}

#[test]
fn the_deposit_address_is_read_and_the_transfer_built() {
    let venue = Recorded::answering(&fixture("deposit_address_usdc.json"));
    let found = block_on(deposit_address(&venue, "USDC")).unwrap();
    assert_eq!(found.chain, "ETHEREUM");
    let to = found.evm().unwrap();
    assert_eq!(venue.only().query_text(), "symbol=USDC");
    let data = erc20_transfer(to, dec("5"), USDT_DECIMALS).unwrap();
    assert_eq!(
        hex::encode(&data),
        format!(
            "a9059cbb000000000000000000000000{}00000000000000000000000000000000000000000000000000000000004c4b40",
            hex::encode(to.bytes())
        )
    );
    assert_eq!(erc20_transfer(to, dec("0.0000001"), 6), None);
    assert_eq!(USDT_ETHEREUM.to_hex(), "0xdac17f958d2ee523a2206206994597c13d831ec7");
    let docs: DepositAddress = serde_json::from_str(&fixture("docs/deposit_address.json")).unwrap();
    assert_eq!(docs.evm(), None);
}

#[test]
fn a_withdrawal_sends_base_units() {
    let withdrawal = Withdrawal {
        user_id: 222,
        instrument_id: 7,
        amount: dec("50"),
        scale: 6,
        address: Address::ZERO.to_hex(),
        code: Some("123456".into()),
    };
    let call = withdrawal.call().unwrap();
    assert_eq!(
        call.body_text().unwrap(),
        r#"{"userId":222,"account":222,"instrumentId":7,"quantity":"50000000","quantity_scale":6,"address":"0x0000000000000000000000000000000000000000","code":"123456"}"#
    );
    assert!(call.signed && call.fresh.nonce);
    assert!(!format!("{withdrawal:?}").contains("123456"));
    assert!(Withdrawal { amount: dec("0.0000001"), ..withdrawal.clone() }.call().is_err());
    assert!(Withdrawal { address: " ".into(), ..withdrawal }.call().is_err());
}

#[test]
fn staking_is_an_order() {
    let call = stake_call(123, "USDC", dec("100"), StakeTerm::Hours24).unwrap();
    assert_eq!(
        call.body_text().unwrap(),
        r#"{"liquidityOrder":1,"account":123,"symbol":"USDC","side":"BUY","type":"LIMIT","quantity":"100","stake":1,"stakeOption":1}"#
    );
    let redeem = redeem_call(123, "STAKE_USDC_24H", dec("100")).unwrap();
    assert_eq!(redeem.value("stakeOption").as_deref(), Some("0"));
    assert_eq!(redeem.value("side").as_deref(), Some("SELL"));
    assert_eq!(StakeTerm::Months18.option(), 4);
}

#[test]
fn the_polygon_request_is_encoded_as_viem_encodes_it() {
    // viem 2.57.7: encodeFunctionData(withdraw(string,int64), ["XUSDC", 12500000n])
    let xusdc = "096cd04500000000000000000000000000000000000000000000000000000000000000400000000000000000000000000000000000000000000000000000000000bebc2000000000000000000000000000000000000000000000000000000000000000055855534443000000000000000000000000000000000000000000000000000000";
    assert_eq!(hex::encode(&polygon_withdraw("XUSDC", dec("12.5"), 6).unwrap()), xusdc);
    let usdc = "096cd045000000000000000000000000000000000000000000000000000000000000004000000000000000000000000000000000000000000000000000000000004c4b4000000000000000000000000000000000000000000000000000000000000000045553444300000000000000000000000000000000000000000000000000000000";
    assert_eq!(hex::encode(&polygon_withdraw("USDC", dec("5"), 6).unwrap()), usdc);
    assert_eq!(polygon_withdraw("USDC", dec("0.0000001"), 6), None);
    assert_eq!(polygon_withdraw("", dec("1"), 6), None);
    assert_eq!(POSITION_MANAGER.to_checksum(), "0xf857aC7bed76B43c5457f56483803C4CebbD7eff");
}
