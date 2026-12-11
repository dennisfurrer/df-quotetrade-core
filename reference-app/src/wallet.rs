// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Calls into `window.quotetradeWallet` (public/wallet.js). The SDK builds the messages and the
//! calldata and checks the signatures.

use df_quotetrade_core::Address;
use df_quotetrade_core::utils::sign::{Signature, Wallet, WalletError};
use js_sys::{Array, Function, Promise, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;

fn bridge() -> Result<JsValue, String> {
    let window = web_sys::window().ok_or("no window")?;
    let bridge =
        Reflect::get(&window, &JsValue::from_str("quotetradeWallet")).map_err(|_| "the wallet bridge did not load")?;
    match bridge.is_undefined() {
        true => Err("the wallet bridge did not load".to_owned()),
        false => Ok(bridge),
    }
}

fn said(error: &JsValue) -> String {
    Reflect::get(error, &JsValue::from_str("message"))
        .ok()
        .and_then(|message| message.as_string())
        .or_else(|| error.as_string())
        .unwrap_or_else(|| "the wallet refused".to_owned())
}

async fn call(name: &str, args: &[JsValue]) -> Result<JsValue, String> {
    let bridge = bridge()?;
    let function: Function = Reflect::get(&bridge, &JsValue::from_str(name))
        .map_err(|e| said(&e))?
        .dyn_into()
        .map_err(|_| format!("{name} is missing"))?;
    let args = args.iter().collect::<Array>();
    let answer = function.apply(&bridge, &args).map_err(|e| said(&e))?;
    match answer.dyn_into::<Promise>() {
        Ok(promise) => JsFuture::from(promise).await.map_err(|e| said(&e)),
        Err(value) => Ok(value),
    }
}

/// Connects `name` (or the first wallet found) and returns its address and name.
pub async fn connect(name: Option<String>) -> Result<(Address, String), String> {
    let arg = name.map_or(JsValue::UNDEFINED, |name| JsValue::from_str(&name));
    let answer = call("connect", &[arg]).await?;
    let address =
        Reflect::get(&answer, &JsValue::from_str("address")).ok().and_then(|a| a.as_string()).ok_or("no address")?;
    let name = Reflect::get(&answer, &JsValue::from_str("name")).ok().and_then(|n| n.as_string()).unwrap_or_default();
    Ok((address.parse().map_err(|e: df_quotetrade_core::utils::BadAddress| e.to_string())?, name))
}

pub async fn disconnect() {
    let _ = call("disconnect", &[]).await;
}

/// The wallet's chain id.
pub async fn chain_id() -> Result<u64, String> {
    let answer = call("chainId", &[]).await?;
    answer.as_f64().map(|id| id as u64).ok_or_else(|| "the wallet gave no chain id".to_owned())
}

/// Asks the wallet to switch to `chain_id`.
pub async fn switch_chain(chain_id: u64) -> Result<(), String> {
    call("switchChain", &[JsValue::from_f64(chain_id as f64)]).await.map(|_| ())
}

/// Switches to `chain_id` if the wallet is elsewhere, then sends `data` to `to`; returns the hash.
pub async fn send(chain_id: u64, to: Address, data: &[u8]) -> Result<String, String> {
    if self::chain_id().await? != chain_id {
        switch_chain(chain_id).await?;
    }
    let answer = call("sendTransaction", &[JsValue::from_str(&to.to_hex()), Uint8Array::from(data).into()]).await?;
    answer.as_string().ok_or_else(|| "the wallet gave no transaction hash".to_owned())
}

/// The connected browser wallet, for the SDK's sign-in.
pub struct BrowserWallet(pub Address);

impl Wallet for BrowserWallet {
    fn address(&self) -> Address {
        self.0
    }

    async fn sign_message(&self, message: &[u8]) -> Result<Signature, WalletError> {
        let answer = call("signMessage", &[Uint8Array::from(message).into()]).await.map_err(WalletError::Declined)?;
        let text = answer.as_string().ok_or_else(|| WalletError::Declined("no signature".to_owned()))?;
        text.parse().map_err(|error: df_quotetrade_core::utils::sign::BadSignature| {
            WalletError::Unrecoverable(error.to_string())
        })
    }
}
