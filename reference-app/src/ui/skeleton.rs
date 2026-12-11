// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Placeholders in the shape of what is loading, so the page keeps its layout while the listing,
//! the chart and the quotes arrive.

use leptos::prelude::*;

/// A shimmering block of `width` by `height` (CSS lengths).
#[component]
pub fn Skel(#[prop(into)] width: String, #[prop(optional, into)] height: Option<String>) -> impl IntoView {
    let height = height.unwrap_or_else(|| "12px".to_owned());
    view! { <span class="skel" style=format!("width: {width}; height: {height}") aria-hidden="true"></span> }
}

/// Candle shapes behind a shimmer, where the chart will be.
#[component]
pub fn ChartSkeleton() -> impl IntoView {
    // A fixed walk, so the placeholder looks like a chart and the same on every load.
    let mut level: i32 = 50;
    let mut seed: u32 = 7;
    let candles: Vec<(i32, i32)> = (0..56)
        .map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let step = i32::try_from((seed >> 16) % 11).unwrap_or(5) - 5;
            level = (level + step).clamp(18, 78);
            let body = 4 + i32::try_from((seed >> 8) % 9).unwrap_or(4);
            (level, body)
        })
        .collect();
    view! {
        <div class="chart-skel" aria-hidden="true">
            <div class="chart-skel-candles">
                {candles.into_iter().map(|(level, body)| view! {
                    <i style=format!("bottom: {level}%; height: {body}%")></i>
                }).collect_view()}
            </div>
            <div class="chart-skel-axis">
                {(0..7).map(|_| view! { <Skel width="44px" height="9px" /> }).collect_view()}
            </div>
        </div>
    }
}

/// `count` order book rows.
#[component]
pub fn BookRowsSkeleton(count: usize) -> impl IntoView {
    view! {
        <div class="ladder-side skel-rows" aria-hidden="true">
            {(0..count).map(|index| {
                let wide = 30 + (index * 37) % 40;
                view! {
                    <div class="lvl">
                        <span><Skel width="64px" height="9px" /></span>
                        <span><Skel width=format!("{wide}px") height="9px" /></span>
                        <span><Skel width="48px" height="9px" /></span>
                    </div>
                }
            }).collect_view()}
        </div>
    }
}

/// The trade panel's shape.
#[component]
pub fn TicketSkeleton() -> impl IntoView {
    view! {
        <div class="card flush trade-card" aria-hidden="true">
            <div class="card-head tabbar skel-tabs"><Skel width="40px" height="10px" /><Skel width="60px" height="10px" /></div>
            <div class="ticket">
                <div class="side-pick"><Skel width="100%" height="52px" /><Skel width="100%" height="52px" /></div>
                <Skel width="100%" height="36px" />
                <Skel width="80%" height="10px" />
                <Skel width="30px" height="10px" />
                <Skel width="100%" height="40px" />
                <Skel width="100%" height="26px" />
                <Skel width="60%" height="12px" />
                <Skel width="100%" height="84px" />
                <Skel width="100%" height="42px" />
            </div>
        </div>
    }
}

/// The tabs under the chart.
#[component]
pub fn LowerSkeleton() -> impl IntoView {
    view! {
        <div class="card flush" aria-hidden="true">
            <div class="card-head tabbar skel-tabs"><Skel width="70px" height="10px" /><Skel width="80px" height="10px" /><Skel width="44px" height="10px" /></div>
            <div class="pad-rows">
                {(0..4).map(|_| view! { <Skel width="100%" height="14px" /> }).collect_view()}
            </div>
        </div>
    }
}

/// A market row in the side panel or picker.
#[component]
pub fn RowSkeleton() -> impl IntoView {
    view! {
        <div class="mrow mrow-skel" aria-hidden="true">
            <Skel width="24px" height="24px" />
            <span class="mrow-id"><Skel width="44px" height="10px" /><Skel width="64px" height="8px" /></span>
            <Skel width="48px" height="14px" />
            <span class="mrow-px"><Skel width="64px" height="10px" /><Skel width="40px" height="8px" /></span>
        </div>
    }
}
