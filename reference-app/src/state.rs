// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! App state shared through context: hosts, wallet, the key the client signs with, the SDK client,
//! the listing and toasts.

use std::rc::Rc;
use std::time::Duration;

use df_quotetrade_core::client::web::{Web, clock};
use df_quotetrade_core::client::{ApiError, Credentials, Hosts, Key, TransportError};
use df_quotetrade_core::markets::{self, Symbol};
use df_quotetrade_core::utils::sign::HmacAlgorithm;
use df_quotetrade_core::{Address, Client};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// What the client signs with: a wallet session or an API key, or nothing.
#[derive(Clone, Default)]
pub struct Creds(pub Option<Key>);

impl Credentials for Creds {
    fn api_key(&self) -> Option<&str> {
        self.0.as_ref().and_then(Credentials::api_key)
    }

    fn sign(&self, payload: &[u8]) -> Result<String, TransportError> {
        match &self.0 {
            Some(key) => key.sign(payload),
            None => ().sign(payload),
        }
    }

    fn user_id(&self) -> Option<i64> {
        self.0.as_ref().and_then(Credentials::user_id)
    }
}

pub type Qt = Client<Web, Creds>;

/// A key as it is kept: what it is, the account, and its parts.
#[derive(Clone, Serialize, Deserialize)]
pub struct Saved {
    /// `session` or `api`.
    pub kind: String,
    pub user_id: Option<i64>,
    pub key: String,
    pub secret: String,
    /// `SHA256` or `SHA512`.
    pub algorithm: String,
}

impl Saved {
    fn key(&self) -> Key {
        let algorithm = match self.algorithm.as_str() {
            "SHA512" => HmacAlgorithm::Sha512,
            _ => HmacAlgorithm::Sha256,
        };
        let key = Key::hmac(&self.key, &self.secret, algorithm);
        match self.user_id {
            Some(id) => key.with_user_id(id),
            None => key,
        }
    }
}

/// What the app shows of the key: never its secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Access {
    pub kind: String,
    pub user_id: Option<i64>,
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub rest: RwSignal<String>,
    pub ws: RwSignal<String>,
    pub recv_window: RwSignal<u32>,
    /// The connected wallet's address and name.
    pub wallet: RwSignal<Option<(Address, String)>>,
    /// The key held, shown without its secret.
    pub access: RwSignal<Option<Access>>,
    /// Incremented after each write so account reads refetch.
    pub revision: RwSignal<u64>,
    pub toasts: RwSignal<Vec<(u64, String, bool)>>,
    /// Whether the risk notice was accepted in this page load.
    pub accepted: RwSignal<bool>,
    /// Whether the risk notice is open.
    pub notice: RwSignal<bool>,
    /// What runs once the notice is accepted.
    pending: StoredValue<Option<Box<dyn FnOnce()>>, LocalStorage>,
    /// A key kept from an earlier visit; held only once the notice is accepted.
    remembered: StoredValue<Option<Saved>, LocalStorage>,
    key: StoredValue<Option<Key>, LocalStorage>,
    client: StoredValue<Rc<Qt>, LocalStorage>,
}

const REST: &str = "quotetrade.rest";
const WS: &str = "quotetrade.ws";
const RECV_WINDOW: &str = "quotetrade.recv_window";
const KEY: &str = "quotetrade.key";

pub fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

pub fn load(name: &str) -> Option<String> {
    storage()?.get_item(name).ok().flatten().filter(|value| !value.is_empty())
}

pub fn save(name: &str, value: Option<&str>) {
    if let Some(storage) = storage() {
        let _ = match value {
            Some(value) => storage.set_item(name, value),
            None => storage.remove_item(name),
        };
    }
}

impl AppState {
    pub fn new() -> AppState {
        let saved: Option<Saved> = load(KEY).and_then(|text| serde_json::from_str(&text).ok());
        let app = AppState {
            rest: RwSignal::new(load(REST).unwrap_or_else(|| df_quotetrade_core::client::REST_URL.to_owned())),
            ws: RwSignal::new(load(WS).unwrap_or_else(|| df_quotetrade_core::client::WS_URL.to_owned())),
            recv_window: RwSignal::new(load(RECV_WINDOW).and_then(|text| text.parse().ok()).unwrap_or(0)),
            wallet: RwSignal::new(None),
            access: RwSignal::new(None),
            revision: RwSignal::new(0),
            toasts: RwSignal::new(Vec::new()),
            accepted: RwSignal::new(false),
            notice: RwSignal::new(saved.is_some()),
            pending: StoredValue::new_local(None),
            remembered: StoredValue::new_local(saved),
            key: StoredValue::new_local(None),
            client: StoredValue::new_local(Rc::new(Client::new(Web, clock, Creds::default()))),
        };
        app.rebuild();
        app
    }

    pub fn hosts(&self) -> Hosts {
        Hosts::mainnet().with_rest(self.rest.get_untracked()).with_ws(self.ws.get_untracked())
    }

    /// Replaces the client for the current hosts and key, and syncs its clock in the background.
    fn rebuild(&self) {
        let mut client = Client::new(Web, clock, Creds(self.key.get_value())).with_hosts(self.hosts());
        let window = self.recv_window.get_untracked();
        if window > 0 {
            client = client.with_recv_window(window);
        }
        let client = Rc::new(client);
        self.client.set_value(client.clone());
        leptos::task::spawn_local(async move {
            let _ = client.sync_clock().await;
        });
    }

    pub fn client(&self) -> Rc<Qt> {
        self.client.get_value()
    }

    pub fn has_key(&self) -> bool {
        self.key.with_value(Option::is_some)
    }

    pub fn set_hosts(&self, rest: &str, ws: &str) {
        save(REST, Some(rest));
        save(WS, Some(ws));
        self.rest.set(rest.trim_end_matches('/').to_owned());
        self.ws.set(ws.trim_end_matches('/').to_owned());
        self.rebuild();
        self.bump();
    }

    pub fn set_recv_window(&self, ms: u32) {
        save(RECV_WINDOW, Some(&ms.to_string()));
        self.recv_window.set(ms);
        self.rebuild();
    }

    /// Holds `saved` as the client's key; `remember` also keeps it in local storage.
    pub fn set_key(&self, saved: Option<Saved>, remember: bool) {
        let kept = saved.as_ref().filter(|_| remember).and_then(|saved| serde_json::to_string(saved).ok());
        save(KEY, kept.as_deref());
        self.remembered.set_value(None);
        self.access.set(saved.as_ref().map(|saved| Access { kind: saved.kind.clone(), user_id: saved.user_id }));
        self.key.set_value(saved.as_ref().map(Saved::key));
        self.rebuild();
        self.bump();
    }

    /// Runs `action` once the risk notice is accepted: now if it was accepted in this page load,
    /// otherwise after the notice is shown and accepted.
    pub fn gate(&self, action: impl FnOnce() + 'static) {
        if self.accepted.get_untracked() {
            action();
        } else {
            self.pending.set_value(Some(Box::new(action)));
            self.notice.set(true);
        }
    }

    /// The notice was accepted: holds a key remembered from an earlier visit, then runs what was waiting.
    pub fn accept(&self) {
        self.accepted.set(true);
        self.notice.set(false);
        let remembered = self.remembered.try_update_value(Option::take).flatten();
        if let Some(saved) = remembered.filter(|_| !self.has_key()) {
            self.set_key(Some(saved), true);
        }
        let action = self.pending.try_update_value(Option::take).flatten();
        if let Some(action) = action {
            action();
        }
    }

    /// The notice was closed without accepting: nothing waiting runs and no remembered key is held.
    pub fn decline(&self) {
        self.notice.set(false);
        self.pending.set_value(None);
    }

    pub fn bump(&self) {
        self.revision.update(|revision| *revision += 1);
    }

    pub fn toast(&self, message: impl Into<String>, ok: bool) {
        let id = clock();
        self.toasts.update(|toasts| toasts.push((id, message.into(), ok)));
        let toasts = self.toasts;
        set_timeout(move || toasts.update(|toasts| toasts.retain(|(at, _, _)| *at != id)), Duration::from_secs(8));
    }

    pub fn fail(&self, error: impl std::fmt::Display) {
        self.toast(error.to_string(), false);
    }
}

pub fn use_app() -> AppState {
    use_context::<AppState>().unwrap_or_else(AppState::new)
}

/// An API error as shown, with a warning when a write may have gone through.
pub fn describe(error: &ApiError) -> String {
    let base = error.to_string();
    match error.may_have_landed() {
        true => format!("{base}. It may have gone through: check the account before trying again."),
        false => base,
    }
}

/// The instrument catalog, read once per REST root and shared by every page: every listed market,
/// best ranked first.
#[derive(Clone, Copy)]
pub struct Listing(pub LocalResource<Result<Rc<Vec<Symbol>>, String>>);

impl Listing {
    pub fn provide(app: AppState) {
        let list = LocalResource::new(move || {
            let _ = app.rest.get();
            let client = app.client();
            async move {
                let page = markets::instrument_pairs(&*client, 0, 0).await.map_err(|error| describe(&error))?;
                let mut symbols = page.instrument_pairs;
                symbols.sort_by_key(|symbol| (symbol.rank.unwrap_or(i64::MAX), symbol.id));
                Ok(Rc::new(symbols))
            }
        });
        provide_context(Listing(list));
    }

    /// The listing, once it has loaded.
    pub fn get(&self) -> Option<Rc<Vec<Symbol>>> {
        self.0.get().and_then(Result::ok)
    }
}

pub fn use_listing() -> Option<Listing> {
    use_context::<Listing>()
}

/// The listed market named `symbol`, once the listing has loaded.
pub fn find(listing: &[Symbol], symbol: &str) -> Option<Symbol> {
    listing.iter().find(|listed| listed.symbol.eq_ignore_ascii_case(symbol)).cloned()
}
