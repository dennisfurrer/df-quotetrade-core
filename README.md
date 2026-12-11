> [!CAUTION]
> **THIS IS A TEST INTEGRATION. DO NOT USE THIS SDK IN A PRODUCTION APPLICATION. THIS REPOSITORY IS NOT AN ENDORSEMENT OF QUOTE.TRADE. DO YOUR OWN RESEARCH.**

> [!WARNING]
> **UNVERIFIED AND UNAUDITED. USE AT YOUR OWN RISK.**
>
> - This repository is only a proof of concept of how a Rust interface to Quote.Trade can be built.
> - The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself. This includes their security.
> - Nothing in this repository is an endorsement of, or a testimonial for, the Quote.Trade project, its founders or their technology.
> - Any funds you send through this code or to Quote.Trade are at your own risk.

<p align="center">
  <a href="https://dfurrer.com">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://dfu-cl-storybook.pages.dev/brand/markdfu-raised.svg">
      <img src="https://dfu-cl-storybook.pages.dev/brand/markdfu-raised-ink.svg" alt="DFU" width="72">
    </picture>
  </a>
</p>

# df-quotetrade-core

Rust SDK for [Quote.Trade](https://quote.trade): markets, wallet sign-in, account, regular and managed orders, linked orders, deposits, withdrawals, staking and websocket streams in one crate, with exact decimals, HMAC signing in Rust and native or wasm transports.

## SDK

```text
df-quotetrade-core
├── client          the Client, keys and sessions, fresh values, the clock, rate limits, the hosts
│   ├── http        the REST API, the wire, calls, refusals, the gate
│   ├── native      reqwest and tokio-tungstenite (feature native)
│   └── web         fetch and WebSocket (feature web)
├── markets         what is listed and what it quotes
│   ├── system      status, the venue's clock, its contracts
│   ├── info        the listing, the instrument catalog, the order limit
│   ├── ticker      price, bid and ask
│   ├── book        quotes by size, cumulative; the all-in price for a size
│   └── chart       the public price bars the venue's app draws; candles and the reference chart (prompt API)
├── session         the wallet sign-in: challenge, register, logon, profile
├── account         what an account holds
│   ├── summary     equity, margin, the paper balances
│   ├── positions   assets and positions, cash and exposure
│   └── listen_key  the private stream's key: make, keep alive, close
├── trade           orders
│   ├── order       market, market aggressive, limit, server-priced limit; V2 and the legacy route
│   ├── query       one order by id or client id, a symbol's orders
│   ├── cancel      one order
│   ├── managed     persistent limits, stops, take-profits, trailing, iceberg, TWAP, VWAP, POV
│   └── lists       OCO, OTO, OTOCO
├── transfer        moving money
│   ├── deposit     the deposit address, ERC-20 transfer calldata
│   ├── withdraw    a withdrawal request in base units, or its calldata on Polygon
│   └── staking     stake and redeem
├── live            liquidity and account sockets, frames, signed methods, sessions, the latest quotes
└── utils           decimals, addresses, enums, nonces, query encoding, HMAC, keccak, EIP-191, secp256k1
```

```mermaid
flowchart TB
    app["<b>your app</b>"]

    subgraph sdk ["df-quotetrade-core"]
        direction TB
        domains["<b>markets, session, account</b><br/><b>trade, transfer</b><br/>reads and signed calls"]
        live["<b>live</b><br/>sockets, quotes"]
        client["<b>client</b><br/>sign, send, nonces, rate limits"]
        utils["<b>utils</b><br/>decimals, HMAC, EIP-191, keys"]
    end

    subgraph venue ["Quote.Trade"]
        direction LR
        rest["<b>/api, /api/v2, /api/v3</b>"]
        liquidity["<b>/ws/liquidity</b>"]
        account["<b>/ws/listenKey</b>"]
        evm["<b>Ethereum, XDC</b>"]
    end

    app --> domains
    app --> live
    domains --> client
    live --> client
    domains --> utils
    client --> rest
    client --> liquidity
    client --> account
    app -. "deposit calldata" .-> evm
```

## Signing

| Call | Signed bytes | Fresh values |
|---|---|---|
| V2 order, cancel, account, positions, listen key | raw query, then the exact JSON body | timestamp and nonce on orders |
| V2 order queries | the encoded query | timestamp, receive window |
| V3 managed orders and lists | raw query, then the exact JSON body | nonce |
| Socket methods | params sorted by name, `key=value` joined by `&` | timestamp, receive window |
| Wallet sign-in | the challenge's text, EIP-191 | none |

Keys: HMAC-SHA256 or HMAC-SHA512 (an API key, or a wallet session's secret), any other algorithm through `Signer`, and a key paired with a post-quantum co-signer through `Paired`.

## Examples

| Example | What it does |
|---|---|
| `cargo run -p df-quotetrade-core --example market_order` | Reads BTC's listing and quotes (or `-- ETH`), prints the all-in price and the unsigned market aggressive order for a $100 buy |

## Reference app

`reference-app/` is a browser app on this crate, built with Leptos and Trunk: markets with logos, prices and the last 24 hours; a market page with candles, quotes by size, and a ticket for regular and API-managed orders; portfolio, funds, wallet sign-in and settings. It is deployed to https://quote.perps.at. The deployed build does not send anything: orders, deposits, withdrawals and staking show the request they would send, but stay off unless the app is built with `DF_QT_SEND` set (`DF_QT_SEND=1 just serve`).

| Command | What it runs |
|---|---|
| `just serve` | the app at http://localhost:5173 |
| `just app` | format check and lint of the app |
| `just icons` | rebuilds the logo map, `reference-app/icons/icons.json` |
| `just deploy-app` | a release build, deployed to Cloudflare Pages |

Charts use [TradingView Lightweight Charts](https://github.com/tradingview/lightweight-charts) (Apache-2.0), kept in `reference-app/public` with its license.

## Tests

```text
packages/core
├── src/**/tests       unit: decimals, encoding, signing, refusals, every call and every answer
├── tests
│   ├── conformance    every signature matches viem's personal_sign and Node's HMAC, and the docs' examples
│   ├── mocked         whole journeys through Client against a fake venue that checks every signature
│   └── live           read only: every public read and the liquidity stream
├── fixtures           recorded venue answers and frames, and the docs' examples for account calls
└── vectors            what viem and Node produce, and the program that made them
```

| Command | What it runs |
|---|---|
| `just check` | format, lint, unit, conformance, mocked, the browser transport in Node, docs |
| `just live` | the live suite against Quote.Trade |
| `just cover` | line coverage of everything but the live suite |
| `just drift` | the copied utils against the other df-core crates |

## License

Copyright (c) 2026 Dennis Furrer. All rights reserved. See [LICENSE](LICENSE).

Personal, non-commercial use only. Commercial use needs a signed agreement with the author. Commercial use without one carries a contractual penalty of USD 10,000 for each calendar day (UTC) of use.

<br>

<p align="center">
  <sub><sub><a href="https://dfurrer.com">DFU</a></sub></sub>
  &emsp;&emsp;&emsp;
  <sub><a href="https://dfurrer.com">dfurrer.com</a></sub>
  &emsp;&emsp;&emsp;
  <sub><sub><a href="https://dfurrer.com">df.quotetrade</a></sub></sub>
</p>
