// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Run as wasm in Node (`just web`), through Node's own `fetch`. `data:` URLs answer without any
//! network; a server on 127.0.0.1 started from the test (`echo.js`) hands back what it was sent; a
//! port nothing listens on is no answer.

use crate::client::{Http, Method, Request, TransportError};
use js_sys::Promise;
use serde_json::Value;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::wasm_bindgen_test;

use super::*;

#[wasm_bindgen(module = "/fixtures/web/echo.js")]
extern "C" {
    fn echo() -> Promise;
}

async fn echoed(request: impl FnOnce(&str) -> Request) -> Value {
    let url = JsFuture::from(echo()).await.unwrap().as_string().unwrap();
    let response = Web.send(request(&url)).await.unwrap();
    serde_json::from_slice(&response.body).unwrap()
}

#[wasm_bindgen_test]
async fn an_answer_comes_back_whole() {
    let response = Web.send(Request::get(r#"data:application/json,{"ok":true}"#)).await.unwrap();
    assert_eq!((response.status, response.text()), (200, r#"{"ok":true}"#.to_owned()));
    assert_eq!(response.header("Content-Type"), Some("application/json"));
}

#[wasm_bindgen_test]
async fn a_signed_body_goes_out_as_it_was_signed() {
    let body = r#"{"symbol":"BTC","quantity":"0.001"}"#.to_owned();
    let post = echoed(|url| {
        Request::json(Method::Post, format!("{url}/api/v2/order"), body)
            .with_header("X-MBX-APIKEY", "k1")
            .with_header("signature", "ab")
    })
    .await;
    assert_eq!((&post["method"], &post["url"]), (&Value::from("POST"), &Value::from("/api/v2/order")));
    assert_eq!(
        (&post["headers"]["x-mbx-apikey"], &post["headers"]["signature"]),
        (&Value::from("k1"), &Value::from("ab"))
    );
    assert_eq!(post["body"], r#"{"symbol":"BTC","quantity":"0.001"}"#);
    let delete = echoed(|url| Request::json(Method::Delete, format!("{url}/api/v2/order"), "{}".to_owned())).await;
    assert_eq!((&delete["method"], &delete["body"]), (&Value::from("DELETE"), &Value::from("{}")));
}

#[wasm_bindgen_test]
async fn no_answer_is_unreachable() {
    let error = Web.send(Request::get("http://127.0.0.1:9/api/status")).await.unwrap_err();
    assert!(matches!(error, TransportError::Unreachable(_)), "{error:?}");
}

#[wasm_bindgen_test]
fn the_clock_reads_unix_milliseconds() {
    let now = clock();
    assert!(now > 1_790_000_000_000 && now < 4_102_444_800_000, "{now}");
}
