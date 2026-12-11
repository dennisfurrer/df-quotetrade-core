// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The native wire against a local server: what goes out, byte for byte, and what comes back.

use std::io::{Read, Write};
use std::net::TcpListener;

use super::*;
use crate::client::{Call, Client, Key, Transport};

/// Answers one request with `answer`, and hands back what came in.
fn serve_once(answer: &'static str) -> (String, std::thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}", listener.local_addr().unwrap());
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut seen = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            let read = stream.read(&mut buffer).unwrap();
            seen.extend_from_slice(&buffer[..read]);
            let text = String::from_utf8_lossy(&seen);
            if let Some(end) = text.find("\r\n\r\n") {
                let length = text[..end]
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|n| n.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if seen.len() >= end + 4 + length {
                    break;
                }
            }
            if read == 0 {
                break;
            }
        }
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
            answer.len()
        );
        stream.write_all(response.as_bytes()).unwrap();
        String::from_utf8_lossy(&seen).into_owned()
    });
    (root, handle)
}

#[cfg(not(feature = "offline"))]
#[tokio::test]
async fn a_signed_order_goes_out_byte_for_byte() {
    let (root, seen) = serve_once(r#"{"orderId":1,"status":"FILLED"}"#);
    let client = Client::new(Native::new(), clock, Key::session(1, "tok", "sec"))
        .with_hosts(crate::Hosts::mainnet().with_rest(root));
    let call = Call::post("/v2/order").field("symbol", "BTC").field("quantity", "0.001").signed();
    let answer = client.call(call).await.unwrap();
    assert!(answer.contains("FILLED"));
    let request = seen.join().unwrap();
    let body = r#"{"symbol":"BTC","quantity":"0.001"}"#;
    assert!(request.starts_with("POST /v2/order HTTP/1.1"));
    assert!(request.to_ascii_lowercase().contains("x-mbx-apikey: tok"));
    let signature = crate::utils::sign::Hmac::sha256("sec").hex(body.as_bytes());
    assert!(request.contains(&format!("signature: {signature}")));
    assert!(request.ends_with(body));
}

#[tokio::test]
async fn nothing_answering_is_unreachable() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let error = Native::new().send(Request::get(root)).await.unwrap_err();
    assert!(matches!(error, TransportError::Unreachable(_)));
    assert!(clock() > 1_700_000_000_000);
}

/// An `offline` build sends nothing that may change the account, and still reads.
#[cfg(feature = "offline")]
#[tokio::test]
async fn offline_builds_refuse_signed_posts_before_they_go_out() {
    let client = Client::new(Native::new(), clock, Key::session(1, "tok", "sec"))
        .with_hosts(crate::Hosts::mainnet().with_rest("http://127.0.0.1:9"));
    let refused = client.call(Call::post("/v2/order").field("symbol", "BTC").signed()).await.unwrap_err();
    assert!(matches!(refused, TransportError::Offline(_)));
    let (root, seen) = serve_once("{}");
    let reader = Client::reader(Native::new(), clock).with_hosts(crate::Hosts::mainnet().with_rest(root));
    assert_eq!(reader.call(Call::get("/status")).await.unwrap(), "{}");
    assert!(seen.join().unwrap().starts_with("GET /status"));
}
