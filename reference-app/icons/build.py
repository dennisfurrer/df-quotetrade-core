# WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
"""Writes icons/icons.json: a logo for each listed market.

Crypto markets get CoinMarketCap's logo, found from the CoinMarketCap page each listing links to.
Options and other derived symbols take their underlying's logo. Stocks, commodities, currencies and
indices get Hyperliquid's logo for the matching market, where Hyperliquid has one, and other stocks
and funds the logo Financial Modeling Prep serves for their ticker. Markets left out show their
letters. Run with `just icons`.
"""

import json
import re
import urllib.request

LISTING = "https://app.quote.trade/api/getInstrumentPairs"
CMC = "https://s3.coinmarketcap.com/generated/core/crypto/cryptos.json"
HL = "https://app.hyperliquid.xyz/coins/{}.svg"
HL_DEXES = ["xyz", "flx", "km", "vntl", "cash"]
STOCK = "https://financialmodelingprep.com/image-stock/{}.png"


def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "icons-build"})
    with urllib.request.urlopen(request, timeout=60) as answer:
        return answer.read()


def is_image(url, kind):
    try:
        request = urllib.request.Request(url, method="HEAD", headers={"User-Agent": "icons-build"})
        with urllib.request.urlopen(request, timeout=20) as answer:
            return answer.headers.get("Content-Type", "").startswith(kind)
    except Exception:
        return False


def underlying(symbol):
    return symbol.split("-")[0].split("_")[0]


def main():
    pairs = json.loads(get(LISTING))["instrumentPairs"]
    table = json.loads(get(CMC))
    fields = table["fields"]
    slug_at, id_at, symbol_at, rank_at = (fields.index(name) for name in ("slug", "id", "symbol", "rank"))
    by_slug = {row[slug_at]: row[id_at] for row in table["values"]}
    by_symbol = {}
    for row in sorted(table["values"], key=lambda row: row[rank_at] or 10**9):
        by_symbol.setdefault(row[symbol_at].upper(), row[id_at])

    cmc, hl, stock = {}, {}, {}
    for pair in pairs:
        found = re.search(r"/currencies/([^/?#]+)", pair.get("url") or "")
        if found and found.group(1) in by_slug and "real-world-assets" not in (pair.get("address") or ""):
            cmc[pair["symbol"]] = by_slug[found.group(1)]
    first = {}
    for symbol, coin in cmc.items():
        first.setdefault(underlying(symbol), coin)
    left = []
    for pair in pairs:
        symbol = pair["symbol"]
        if symbol in cmc:
            continue
        if underlying(symbol) in first:
            cmc[symbol] = first[underlying(symbol)]
        else:
            left.append(pair)

    for pair in left:
        symbol = pair["symbol"]
        names = [symbol]
        market = re.search(r"/trade/(?:[a-z]+:)?([A-Za-z0-9]+)", pair.get("address") or "")
        if market:
            names.append(market.group(1))
        coin = next(
            (f"{dex}:{name}" for name in names for dex in HL_DEXES if is_image(HL.format(f"{dex}:{name}"), "image/svg")),
            None,
        )
        if coin:
            hl[symbol] = coin
        elif (pair.get("address") or "").startswith("http"):
            if is_image(STOCK.format(symbol), "image/png"):
                stock[symbol] = symbol
        elif symbol.upper() in by_symbol:
            cmc[symbol] = by_symbol[symbol.upper()]

    with open("icons/icons.json", "w") as out:
        shown = {"cmc": dict(sorted(cmc.items())), "hl": dict(sorted(hl.items())), "stock": sorted(stock)}
        json.dump(shown, out, separators=(",", ":"))
    letters = len(pairs) - len(cmc) - len(hl) - len(stock)
    print(f"{len(pairs)} markets: {len(cmc)} CoinMarketCap, {len(hl)} Hyperliquid, {len(stock)} stock, {letters} letters")


main()
