# WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
check: fmt clippy wasm test web features doc app

fmt:
    cargo fmt --all --check

clippy:
    cargo clippy --workspace --all-targets --features web -- -D warnings

wasm:
    cargo clippy -p df-quotetrade-core --no-default-features --features sign,web --target wasm32-unknown-unknown -- -D warnings

# Unit, conformance and mocked suites; the live suite is skipped here.
test:
    cargo test --workspace
    cargo test -p df-quotetrade-core --features offline --lib -- offline

# Against Quote.Trade, read only: every public read and the liquidity stream. Run by hand.
live:
    cargo test -p df-quotetrade-core --test live -- --ignored --test-threads 1

# Line coverage of the unit, conformance and mocked suites.
cover:
    cargo llvm-cov -p df-quotetrade-core --summary-only

# The browser transport, run as wasm in Node through wasm-bindgen's test runner.
web:
    cargo test -p df-quotetrade-core --no-default-features --features sign,web --target wasm32-unknown-unknown --lib

# Without `sign`, nothing pulls in the curve.
features:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo clippy -p df-quotetrade-core --no-default-features -- -D warnings
    cargo clippy -p df-quotetrade-core --no-default-features --target wasm32-unknown-unknown -- -D warnings
    if cargo tree -p df-quotetrade-core --no-default-features -e no-dev --target all | grep -q ' k256 v'; then
        echo "df-quotetrade-core pulls in k256 without sign" >&2
        exit 1
    fi

doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features

# The copied utils (decimals, hex, address, keccak) against the other df-core crates at main on
# GitHub. Needs the network.
drift:
    python3 drift/check.py

# Store the current differences as the accepted ones, after a difference is made on purpose.
drift-accept:
    python3 drift/check.py --update

# Format and lint the reference app.
app:
    cd reference-app && cargo fmt --check && cargo clippy --target wasm32-unknown-unknown -- -D warnings

# Run the reference app at http://localhost:5173.
serve:
    cd reference-app && trunk serve --port 5173

# Rebuild the reference app's logo map from the listing, CoinMarketCap and Hyperliquid.
icons:
    cd reference-app && python3 icons/build.py

# Build the reference app and deploy it to Cloudflare Pages (project df-quotetrade-web, served at quote.perps.at).
deploy-app:
    cd reference-app && rm -rf dist && trunk build --release && wrangler pages deploy dist --project-name=df-quotetrade-web --branch main
