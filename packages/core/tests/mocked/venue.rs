// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! A fake venue: answers from the recorded fixtures, checks each signed call's HMAC against the
//! session it names, and checks the wallet's signature over the challenge it gave.

use std::cell::{Cell, RefCell};
use std::future::{Future, ready};
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use df_quotetrade_core::Key;
use df_quotetrade_core::client::{Http, Method, Request, Response, TransportError};
use df_quotetrade_core::utils::sign::Hmac;
use serde_json::{Value, json};

pub const TOKEN: &str = "token-mocked";
pub const SECRET: &str = "secret-mocked";
const CHALLENGE: &str = "Sign auth token: 1793793600000-mocked";

pub fn clock() -> u64 {
    1_793_793_600_000
}

pub fn session() -> Key {
    Key::session(423, TOKEN, SECRET)
}

#[cfg(feature = "sign")]
pub fn wallet() -> df_quotetrade_core::utils::sign::LocalWallet {
    let bytes = df_quotetrade_core::utils::sign::keccak256(b"df-quotetrade-core wallet");
    df_quotetrade_core::utils::sign::LocalWallet(
        df_quotetrade_core::utils::sign::PrivateKey::from_bytes(&bytes).unwrap(),
    )
}

pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut context) {
            return value;
        }
    }
}

fn fixture(name: &str) -> String {
    let path = format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

#[derive(Default)]
struct State {
    login: RefCell<Option<String>>,
    paper: Cell<Option<bool>>,
    consent: Cell<bool>,
    limit_next: Cell<bool>,
    requests: Cell<u32>,
    signed: Cell<u32>,
    managed: RefCell<Vec<Value>>,
}

#[derive(Clone, Default)]
pub struct Venue(Rc<State>);

impl Venue {
    pub fn new() -> Venue {
        Venue::default()
    }

    pub fn registered_paper(&self) -> Option<bool> {
        self.0.paper.get()
    }

    pub fn give_consent(&self) {
        self.0.consent.set(true);
    }

    pub fn limit_next(&self) {
        self.0.limit_next.set(true);
    }

    pub fn requests(&self) -> u32 {
        self.0.requests.get()
    }

    pub fn signed_calls(&self) -> u32 {
        self.0.signed.get()
    }

    fn answer(&self, request: &Request) -> (u16, String) {
        let (path, query) = request.url.split_once('?').unwrap_or((&request.url, ""));
        let path = path.trim_start_matches("https://app.quote.trade/api");
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        if let Some(key) = request.header("X-MBX-APIKEY") {
            let payload = format!("{query}{}", String::from_utf8_lossy(&request.body));
            let expected = Hmac::sha256(SECRET).hex(payload.as_bytes());
            if key != TOKEN || request.header("signature") != Some(expected.as_str()) {
                return (200, json!({ "error": "signature failed" }).to_string());
            }
            self.0.signed.set(self.0.signed.get() + 1);
        }
        match (request.method, path) {
            (Method::Get, "/status") => (200, fixture("status.json")),
            (Method::Get, "/exchangeInfo") => (200, fixture("exchange_info.json")),
            (Method::Get, "/depth") => (200, fixture("depth_btc.json")),
            (Method::Post, "/getChallenge") => {
                *self.0.login.borrow_mut() = body["login"].as_str().map(str::to_owned);
                (200, json!({ "challenge": CHALLENGE, "isNewUser": true }).to_string())
            }
            (Method::Post, "/registerUser") => self.register(&body),
            (Method::Post, "/v2/account") => (200, fixture("docs/account.json")),
            (Method::Post, "/v2/order") => self.order(&body),
            (Method::Get, "/v2/order") => match query.contains("orderId=999") {
                true => (200, json!({ "code": -2013, "msg": "Order does not exist" }).to_string()),
                false => (200, json!({ "symbol": "BTC/USD", "orderId": 1, "clientOrderId": "journey-1", "status": "FILLED", "origQty": "0.0003", "executedQty": "0.0003" }).to_string()),
            },
            (Method::Get, "/v3/openOrders") => {
                let orders = self.0.managed.borrow().clone();
                (200, json!({ "apiManaged": true, "includesHistory": false, "newestFirst": true, "total": orders.len(), "nextOrderId": 0, "orders": orders }).to_string())
            }
            (Method::Delete, "/v3/openOrders") => {
                let matched = self.0.managed.borrow_mut().drain(..).count();
                (200, json!({ "matchedCount": matched, "canceledCount": matched, "cancelPendingCount": 0 }).to_string())
            }
            (Method::Post | Method::Put, "/v2/userDataStream") => (200, json!({ "userId": 423, "listenKey": "listen-mocked" }).to_string()),
            (Method::Delete, "/v2/userDataStream") => (200, json!({ "status": "success" }).to_string()),
            _ => (404, String::new()),
        }
    }

    #[cfg(feature = "sign")]
    fn register(&self, body: &Value) -> (u16, String) {
        use df_quotetrade_core::utils::sign::{Signature, message_hash, recover};
        let challenge = body["challenge"].as_str().unwrap_or_default();
        let signature: Signature = body["signature"].as_str().unwrap_or_default().parse().unwrap();
        let signer = recover(&message_hash(challenge.as_bytes()), &signature).unwrap();
        if challenge != CHALLENGE || Some(signer.to_hex()) != *self.0.login.borrow() {
            return (200, json!({ "error": "signature failed" }).to_string());
        }
        self.0.paper.set(Some(body["paperTrading"] == 1));
        (200, json!({ "id": 423, "requestToken": TOKEN, "requestSecret": SECRET }).to_string())
    }

    #[cfg(not(feature = "sign"))]
    fn register(&self, _: &Value) -> (u16, String) {
        (404, String::new())
    }

    fn order(&self, body: &Value) -> (u16, String) {
        if body["apiManaged"] == true {
            if !self.0.consent.get() {
                return (
                    200,
                    json!({ "error": "enableDataSharing opt-in is required for this synthetic order" }).to_string(),
                );
            }
            let parent = json!({ "orderId": -101, "clientOrderId": body["newClientOrderId"], "symbol": body["symbol"], "apiManaged": true, "apiState": "WAITING", "status": "NEW", "origQty": body["quantity"], "executedQty": "0" });
            self.0.managed.borrow_mut().push(parent.clone());
            return (200, parent.to_string());
        }
        let quantity = body["quantity"].clone();
        (200, json!({ "accountId": 423, "symbol": body["symbol"], "clientOrderId": body["newClientOrderId"], "executedQty": quantity, "orderId": 1, "origQty": quantity, "price": "47443.78", "status": "FILLED", "timeInForce": "FILL_OR_KILL", "type": "MARKET", "isPaperTrade": true }).to_string())
    }
}

impl Http for Venue {
    fn send(&self, request: Request) -> impl Future<Output = Result<Response, TransportError>> {
        self.0.requests.set(self.0.requests.get() + 1);
        if self.0.limit_next.replace(false) {
            return ready(Ok(Response {
                status: 429,
                headers: vec![("Retry-After".into(), "3".into())],
                body: Vec::new(),
            }));
        }
        let (status, text) = self.answer(&request);
        ready(Ok(Response { status, headers: Vec::new(), body: text.into_bytes() }))
    }
}
