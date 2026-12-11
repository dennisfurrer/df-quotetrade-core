// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Run as wasm in Node (`just web`), the feed on Node's own `WebSocket`, against a websocket server
//! on 127.0.0.1 started from the test (`server.js`). Its quote frames were recorded from the venue's
//! liquidity socket (`fixtures/liquidity_eth.txt`).

use std::{
    future::poll_fn,
    pin::{Pin, pin},
    task::Poll,
};

use crate::client::Hosts;
use crate::live::{Frame, Timing, subscribe_account, subscribe_symbol};
use js_sys::Promise;
use wasm_bindgen::{JsCast, prelude::wasm_bindgen};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::wasm_bindgen_test;

use super::*;

#[wasm_bindgen(module = "/fixtures/web/server.js")]
extern "C" {
    type Server;
    #[wasm_bindgen(static_method_of = Server)]
    fn listen() -> Promise;
    #[wasm_bindgen(method)]
    fn url(this: &Server) -> String;
    #[wasm_bindgen(method)]
    fn accept(this: &Server, ms: u32) -> Promise;
    #[wasm_bindgen(method)]
    fn close(this: &Server);

    type Peer;
    #[wasm_bindgen(method)]
    fn text(this: &Peer, ms: u32) -> Promise;
    #[wasm_bindgen(method)]
    fn send(this: &Peer, text: &str);
    #[wasm_bindgen(method)]
    fn close(this: &Peer);

    type Deadline;
    #[wasm_bindgen(constructor)]
    fn new(ms: u32) -> Deadline;
    #[wasm_bindgen(method, getter)]
    fn promise(this: &Deadline) -> Promise;
    #[wasm_bindgen(method)]
    fn cancel(this: &Deadline);
}

const FAST: Timing =
    Timing { silent_ms: 400, steady_ms: 10_000, first_retry_ms: 20, last_retry_ms: 40, renew_after_ms: 86_400_000 };

const WAIT: u32 = 5_000;

const QUOTE: &str = include_str!("../../../../../fixtures/liquidity_eth.txt");

fn quote() -> &'static str {
    QUOTE.lines().nth(1).unwrap()
}

async fn listen() -> Server {
    JsFuture::from(Server::listen()).await.unwrap().unchecked_into()
}

async fn accept(server: &Server) -> Peer {
    JsFuture::from(server.accept(WAIT)).await.unwrap().unchecked_into()
}

async fn text(peer: &Peer) -> String {
    JsFuture::from(peer.text(WAIT)).await.unwrap().as_string().unwrap()
}

async fn within<T>(ms: u32, future: impl Future<Output = T>) -> Option<T> {
    let deadline = Deadline::new(ms);
    let mut future = pin!(future);
    let mut timeout = JsFuture::from(deadline.promise());
    let out = poll_fn(|cx| match future.as_mut().poll(cx) {
        Poll::Ready(out) => Poll::Ready(Some(out)),
        Poll::Pending => match Pin::new(&mut timeout).poll(cx) {
            Poll::Ready(_) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        },
    })
    .await;
    deadline.cancel();
    out
}

async fn event(feed: &mut Feed) -> Event {
    within(WAIT, feed.next()).await.expect("an event in time").expect("a running feed")
}

#[wasm_bindgen_test]
async fn it_subscribes_on_open_and_hands_back_quotes() {
    let server = listen().await;
    let mut feed = Feed::start_at(server.url(), Session::liquidity(&Hosts::mainnet()));
    feed.subscribe("ETH").await.unwrap();
    let peer = accept(&server).await;
    assert_eq!(text(&peer).await, subscribe_symbol("ETH"));
    peer.send(quote());
    assert_eq!(event(&mut feed).await, Event::Opened);
    match event(&mut feed).await {
        Event::Frame(frame) => assert!(matches!(*frame, Frame::Quote(ref quote) if quote.symbol == "ETH")),
        other => panic!("expected a quote, got {other:?}"),
    }
    feed.close();
    server.close();
}

#[wasm_bindgen_test]
async fn a_silent_socket_is_dialled_again_and_resubscribed() {
    let server = listen().await;
    let mut feed = Feed::start_at(server.url(), Session::liquidity(&Hosts::mainnet()).with_timing(FAST));
    feed.subscribe("BTC").await.unwrap();
    let first = accept(&server).await;
    assert_eq!(text(&first).await, subscribe_symbol("BTC"));
    assert_eq!(event(&mut feed).await, Event::Opened);
    assert!(matches!(event(&mut feed).await, Event::Closed { .. }));
    let second = accept(&server).await;
    assert_eq!(text(&second).await, subscribe_symbol("BTC"));
    feed.close();
    server.close();
}

#[wasm_bindgen_test]
async fn the_account_socket_follows_its_key_and_sends_methods() {
    let server = listen().await;
    let mut feed = Feed::start_at(server.url(), Session::account(&Hosts::mainnet()));
    feed.set_listen_key("key-1", Some(7)).await.unwrap();
    let peer = accept(&server).await;
    assert_eq!(text(&peer).await, subscribe_account("key-1", Some(7)));
    assert_eq!(event(&mut feed).await, Event::Opened);
    feed.send("{\"id\":\"1\"}".to_owned()).await.unwrap();
    assert_eq!(text(&peer).await, "{\"id\":\"1\"}");
    peer.send(r#"{"id":"1","status":200,"result":[]}"#);
    assert!(matches!(event(&mut feed).await, Event::Frame(frame) if matches!(*frame, Frame::Reply(_))));
    feed.close();
    server.close();
}

#[wasm_bindgen_test]
async fn a_stopper_ends_the_feed_from_outside() {
    let server = listen().await;
    let mut feed = Feed::start_at(server.url(), Session::liquidity(&Hosts::mainnet()));
    let _peer = accept(&server).await;
    assert_eq!(event(&mut feed).await, Event::Opened);
    let stopper = feed.stopper();
    stopper.stop();
    assert_eq!(within(WAIT, feed.next()).await, Some(None));
    assert!(feed.subscribe("BTC").await.is_err());
    drop(feed);
    stopper.stop();
    server.close();
}
