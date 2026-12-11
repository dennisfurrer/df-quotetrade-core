// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The order budget and the gate.

use super::*;

#[test]
fn orders_wait_past_the_minutes_budget() {
    let mut meter = Meter::default();
    meter.set_budget(3);
    meter.record(0, 2);
    meter.record(10, 0);
    assert_eq!(meter.wait_for(20, 1), None);
    meter.record(20, 1);
    assert_eq!(meter.wait_for(30, 1), Some(WINDOW_MS - 30));
    assert_eq!(meter.wait_for(30, 0), None);
    let spent = meter.spent(30);
    assert_eq!((spent.orders_minute, spent.orders_budget, spent.requests_minute), (3, 3, 3));
    assert_eq!(meter.wait_for(WINDOW_MS, 2), None);
}

#[test]
fn the_gate_backs_off_and_counts_a_burst_once() {
    let mut gate = Gate::default();
    let first = gate.open(0).unwrap();
    let second = gate.open(0).unwrap();
    assert_eq!(gate.struck(first, 0, None), BASE_COOLDOWN_MS);
    assert_eq!(gate.struck(second, 0, None), BASE_COOLDOWN_MS);
    assert_eq!(gate.open(1_000).unwrap_err(), 1_000);
    let third = gate.open(2_000).unwrap();
    assert_eq!(gate.struck(third, 2_000, Some(5_000)), 5_000);
    let fourth = gate.open(10_000).unwrap();
    assert_eq!(gate.banned(fourth, 10_000, None), BAN_MS);
    let fifth = gate.open(10_000 + BAN_MS).unwrap();
    gate.passed(fifth);
    let sixth = gate.open(10_000 + BAN_MS).unwrap();
    assert_eq!(gate.blocked(sixth, 10_000 + BAN_MS), MAX_COOLDOWN_MS);
    assert_eq!(gate.cooldown_ms(10_000 + BAN_MS), MAX_COOLDOWN_MS);
}
