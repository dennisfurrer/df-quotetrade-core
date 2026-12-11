// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
// Candle chart bridge over TradingView Lightweight Charts (lightweight-charts.js, Apache-2.0).
// The app reads the bars with the SDK and hands them over as JSON text of
// [[timeMs, "open", "high", "low", "close", "volume"], ...]; prices become numbers here only to be
// drawn. One chart per element; each call names the element's id.
(() => {
  "use strict";

  const charts = new Map(); // element id -> { chart, candles, volume, mid }
  const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

  function bar(row) {
    const time = Math.floor(row[0] / 1000);
    const open = Number(row[1]);
    const close = Number(row[4]);
    return {
      candle: { time, open, high: Number(row[2]), low: Number(row[3]), close },
      volume: {
        time,
        value: Number(row[5]),
        color: close >= open ? "rgba(92, 242, 196, 0.22)" : "rgba(255, 122, 138, 0.22)",
      },
    };
  }

  // The most decimals among the bars' prices, so the axis shows what the source quotes.
  function places(rows) {
    let most = 0;
    for (const row of rows.slice(-50)) {
      for (const price of row.slice(1, 5)) {
        const text = String(price);
        const dot = text.indexOf(".");
        if (dot >= 0) most = Math.max(most, text.length - dot - 1);
      }
    }
    return Math.min(Math.max(most, 2), 10);
  }

  function format(held, precision) {
    held.candles.applyOptions({ priceFormat: { type: "price", precision, minMove: Math.pow(10, -precision) } });
    held.chart.applyOptions({
      localization: {
        priceFormatter: (price) =>
          price.toLocaleString("en-US", { minimumFractionDigits: precision, maximumFractionDigits: precision }),
      },
    });
  }

  function create(id, precision) {
    destroy(id);
    const element = document.getElementById(id);
    if (!element) return;
    const L = window.LightweightCharts;
    const up = css("--long") || "#5cf2c4";
    const down = css("--short") || "#ff7a8a";
    const chart = L.createChart(element, {
      autoSize: true,
      layout: {
        background: { type: "solid", color: "transparent" },
        textColor: css("--text-3") || "#7d858f",
        fontFamily: "'Geist Mono', ui-monospace, Menlo, monospace",
        fontSize: 11,
        attributionLogo: true,
      },
      grid: {
        vertLines: { color: "rgba(255, 255, 255, 0.03)" },
        horzLines: { color: "rgba(255, 255, 255, 0.03)" },
      },
      rightPriceScale: { borderVisible: false, scaleMargins: { top: 0.08, bottom: 0.22 } },
      timeScale: { borderVisible: false, timeVisible: true, secondsVisible: false, rightOffset: 4 },
      crosshair: {
        mode: L.CrosshairMode.Normal,
        vertLine: { color: "rgba(255, 255, 255, 0.28)", labelBackgroundColor: "#14181d" },
        horzLine: { color: "rgba(255, 255, 255, 0.28)", labelBackgroundColor: "#14181d" },
      },
    });
    const candles = chart.addSeries(L.CandlestickSeries, {
      upColor: up,
      downColor: down,
      borderUpColor: up,
      borderDownColor: down,
      wickUpColor: up,
      wickDownColor: down,
      priceLineVisible: false,
    });
    const volume = chart.addSeries(L.HistogramSeries, {
      priceFormat: { type: "volume" },
      priceScaleId: "volume",
      lastValueVisible: false,
      priceLineVisible: false,
    });
    chart.priceScale("volume").applyOptions({ scaleMargins: { top: 0.82, bottom: 0 } });
    const held = { chart, candles, volume, mid: null };
    charts.set(id, held);
    format(held, precision);
  }

  function setBars(id, json) {
    const held = charts.get(id);
    if (!held) return;
    const raw = JSON.parse(json);
    if (raw.length) format(held, places(raw));
    const rows = raw.map(bar);
    held.candles.setData(rows.map((row) => row.candle));
    held.volume.setData(rows.map((row) => row.volume));
    held.chart.timeScale().fitContent();
  }

  function update(id, json) {
    const held = charts.get(id);
    if (!held) return;
    for (const row of JSON.parse(json).map(bar)) {
      try {
        held.candles.update(row.candle);
        held.volume.update(row.volume);
      } catch (_) {
        // An older bar than the last one drawn: the next full read replaces it.
      }
    }
  }

  // A line at Quote.Trade's own mid, over the reference market's candles.
  function setMid(id, price, label) {
    const held = charts.get(id);
    if (!held) return;
    const value = Number(price);
    if (!Number.isFinite(value)) return;
    if (held.mid) {
      held.mid.applyOptions({ price: value });
      return;
    }
    held.mid = held.candles.createPriceLine({
      price: value,
      color: css("--violet") || "#a585ff",
      lineWidth: 1,
      lineStyle: 2,
      axisLabelVisible: true,
      title: label,
    });
  }

  function destroy(id) {
    const held = charts.get(id);
    if (!held) return;
    held.chart.remove();
    charts.delete(id);
  }

  window.quotetradeChart = { create, setBars, update, setMid, destroy };
})();
