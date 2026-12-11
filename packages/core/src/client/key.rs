// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What a client holds to sign an account's calls: nothing (`()`, a reader), or a [`Key`]: the
//! value sent as `X-MBX-APIKEY` and what signs.
//!
//! Two kinds of credential sign the same way:
//!
//! - an API key made in API Management: its key, and its secret (HMAC-SHA256 or HMAC-SHA512) or
//!   its own private key ([`crate::utils::sign::Signer`]), paired or not;
//! - a wallet session from the sign-in ([`crate::session`]): its `requestToken` as the key and its
//!   `requestSecret`, HMAC-SHA256, with the account's id. [`Key::session`] makes one.

use crate::client::http::TransportError;
use crate::utils::sign::{Hmac, HmacAlgorithm, Signer};

/// What a client signs with.
pub trait Credentials {
    /// The `X-MBX-APIKEY` value; `None` when the client cannot sign.
    fn api_key(&self) -> Option<&str>;

    /// The `signature` value over `payload`, or why not.
    fn sign(&self, payload: &[u8]) -> Result<String, TransportError>;

    /// The account the key acts for, when it is known: a session always knows it.
    fn user_id(&self) -> Option<i64>;
}

impl Credentials for () {
    fn api_key(&self) -> Option<&str> {
        None
    }

    fn sign(&self, _payload: &[u8]) -> Result<String, TransportError> {
        Err(TransportError::NoKey("an account call".to_owned()))
    }

    fn user_id(&self) -> Option<i64> {
        None
    }
}

/// An API key or a wallet session. Never printed but for its account.
#[derive(Clone)]
pub struct Key<S = Hmac> {
    api_key: String,
    signer: S,
    user_id: Option<i64>,
}

impl Key<Hmac> {
    /// An API key with an HMAC secret.
    #[must_use]
    pub fn hmac(api_key: impl Into<String>, secret: &str, algorithm: HmacAlgorithm) -> Self {
        Key { api_key: api_key.into(), signer: Hmac::new(secret, algorithm), user_id: None }
    }

    /// A wallet session: its `requestToken`, its `requestSecret` and the account's id.
    #[must_use]
    pub fn session(user_id: i64, request_token: impl Into<String>, request_secret: &str) -> Self {
        Key { api_key: request_token.into(), signer: Hmac::sha256(request_secret), user_id: Some(user_id) }
    }
}

impl<S: Signer> Key<S> {
    /// A key that signs with `signer`: an Ed25519 or post-quantum key, or a paired one.
    #[must_use]
    pub fn new(api_key: impl Into<String>, signer: S) -> Self {
        Key { api_key: api_key.into(), signer, user_id: None }
    }

    /// The same key, knowing the account it acts for.
    #[must_use]
    pub const fn with_user_id(mut self, user_id: i64) -> Self {
        self.user_id = Some(user_id);
        self
    }

    #[must_use]
    pub const fn signer(&self) -> &S {
        &self.signer
    }
}

impl<S: Signer> Credentials for Key<S> {
    fn api_key(&self) -> Option<&str> {
        Some(&self.api_key)
    }

    fn sign(&self, payload: &[u8]) -> Result<String, TransportError> {
        self.signer.sign(payload).map_err(|error| TransportError::Unsigned(error.to_string()))
    }

    fn user_id(&self) -> Option<i64> {
        self.user_id
    }
}

impl<S> std::fmt::Debug for Key<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Key").field("user_id", &self.user_id).finish_non_exhaustive()
    }
}
