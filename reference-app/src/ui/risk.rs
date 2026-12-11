// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The risk notice shown before a wallet connects: the README's caution and warning, and a box to
//! tick before the Connect button turns on.

use leptos::html::Input;
use leptos::portal::Portal;
use leptos::prelude::*;

use super::arrow;

/// While open, the html element has this attribute so the page under the notice does not scroll.
const OPEN: &str = "data-modal";

/// The notice. `on_accept` runs when the box is ticked and Connect is pressed; Cancel, the
/// backdrop, the close button and Escape close it without connecting.
#[component]
pub fn RiskNotice(open: RwSignal<bool>, #[prop(into)] on_accept: Callback<()>) -> impl IntoView {
    let agreed = RwSignal::new(false);
    let check = NodeRef::<Input>::new();

    Effect::new(move |_| {
        let shown = open.get();
        if let Some(root) = document().document_element() {
            let _ = if shown { root.set_attribute(OPEN, "") } else { root.remove_attribute(OPEN) };
        }
        if shown {
            agreed.set(false);
        }
    });
    Effect::new(move |_| {
        if let Some(input) = check.get() {
            let _ = input.focus();
        }
    });

    let close = move || open.set(false);
    let accept = move || {
        if agreed.get_untracked() {
            open.set(false);
            on_accept.run(());
        }
    };

    view! {
        <Show when=move || open.get()>
            <Portal>
                <div
                    class="risk"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="risk-title"
                    on:keydown=move |event| {
                        if event.key() == "Escape" {
                            event.prevent_default();
                            close();
                        }
                    }
                >
                    <div class="risk-backdrop" on:click=move |_| close()></div>
                    <div class="risk-panel raised tk">
                        <div class="risk-head">
                            <span class="risk-kicker">"Read before you connect"</span>
                            <button class="risk-x" aria-label="Close" on:click=move |_| close()>
                                <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
                            </button>
                        </div>
                        <h2 id="risk-title" class="risk-title">
                            <span>"Test integration."</span>
                            <span class="dim">"Unverified and unaudited."</span>
                        </h2>
                        <ul class="risk-list">
                            <li class="risk-item caution">
                                <span class="risk-icon" aria-hidden="true">
                                    <svg viewBox="0 0 24 24"><path d="M12 3 2 20h20L12 3Z" /><path d="M12 10v4.5M12 17.2v.3" /></svg>
                                </span>
                                <div>
                                    <span class="risk-tag">"Caution"</span>
                                    <p>"This is a test integration. Do not use it in a production application. It is not an endorsement of Quote.Trade. Do your own research."</p>
                                </div>
                            </li>
                            <li class="risk-item warning">
                                <span class="risk-icon" aria-hidden="true">
                                    <svg viewBox="0 0 24 24"><path d="M12 2.5 4 5.5v6c0 5 3.4 8.6 8 10 4.6-1.4 8-5 8-10v-6l-8-3Z" /><path d="M12 8v5M12 15.7v.3" /></svg>
                                </span>
                                <div>
                                    <span class="risk-tag">"Warning"</span>
                                    <p>"This app is only a proof of concept of a Rust interface to Quote.Trade. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself. This includes their security."</p>
                                    <p>"Nothing here is an endorsement of, or a testimonial for, the Quote.Trade project, its founders or their technology."</p>
                                </div>
                            </li>
                            <li class="risk-item funds">
                                <span class="risk-icon" aria-hidden="true">
                                    <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9" /><path d="M12 7.5v9M14.8 9.6c-.5-.9-1.5-1.4-2.8-1.4-1.6 0-2.8.8-2.8 2s1.1 1.6 2.8 1.9c1.7.3 2.8.8 2.8 2s-1.2 2-2.8 2c-1.4 0-2.5-.6-3-1.5" /></svg>
                                </span>
                                <div>
                                    <span class="risk-tag">"Funds"</span>
                                    <p>"Any funds you send through this app or to Quote.Trade are at your own risk."</p>
                                </div>
                            </li>
                        </ul>
                        <label class="risk-check" class:on=move || agreed.get()>
                            <input
                                type="checkbox"
                                node_ref=check
                                prop:checked=move || agreed.get()
                                on:change=move |event| agreed.set(event_target_checked(&event))
                            />
                            <span class="risk-box" aria-hidden="true">
                                <svg viewBox="0 0 24 24"><path d="M5 12.5 10 17.5 19 7" /></svg>
                            </span>
                            <span class="risk-agree">"I have read this. I understand the code and Quote.Trade are unaudited, and I use this app at my own risk."</span>
                        </label>
                        <div class="risk-actions">
                            <button class="ghost" on:click=move |_| close()>"Cancel"</button>
                            <button class="send buy risk-go" disabled=move || !agreed.get() on:click=move |_| accept()>
                                "Connect wallet"{arrow()}
                            </button>
                        </div>
                    </div>
                </div>
            </Portal>
        </Show>
    }
}
