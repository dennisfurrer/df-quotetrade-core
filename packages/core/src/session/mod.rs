// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The wallet sign-in: the venue's challenge, signed by the login wallet with `personal_sign`,
//! registers a new wallet or logs a known one on, and gives a session (a `requestToken` and its
//! HMAC-SHA256 `requestSecret`) that signs the account's calls like an API key.
//!
//! 1. [`challenge`]: `POST /api/getChallenge` with the wallet's address. The challenge's text
//!    begins `Sign auth token: `; the answer says whether the wallet is new.
//! 2. The wallet signs the exact text ([`crate::utils::sign::message_hash`]).
//! 3. [`register`] (`POST /api/registerUser`) for a new wallet, [`logon`] (`POST /api/logon`) for
//!    a known one. `paper` asks for a paper account (`paperTrading: 1`), which the venue never
//!    turns off again.
//!
//! [`sign_in`] does all three and checks the wallet signed as itself. [`profile`] reads the
//! account the session is for, with whether it trades on paper.

use serde::Deserialize;

use crate::client::{ApiError, Call, Fresh, Key, Transport, read};
use crate::utils::sign::Signature;
use crate::utils::{Address, lenient};

/// How every challenge's text begins.
pub const CHALLENGE_PREFIX: &str = "Sign auth token: ";

/// The venue's challenge for a wallet.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    /// The exact text the wallet signs.
    pub challenge: String,
    /// The wallet has no account yet: [`register`] it, else [`logon`].
    #[serde(default, deserialize_with = "lenient::flag")]
    pub is_new_user: bool,
}

/// What a sign-in gives: the session's token and secret, and the account's id when the venue
/// says it. Never printed but for its account.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    /// The account's id.
    #[serde(default, deserialize_with = "lenient::maybe_int")]
    pub id: Option<i64>,
    #[serde(default, deserialize_with = "lenient::maybe_int")]
    pub user_id: Option<i64>,
    pub request_token: String,
    pub request_secret: String,
    /// The owner's wallet-session credential, which key management and pairing need, when given.
    #[serde(default, deserialize_with = "lenient::maybe_text")]
    pub wallet_request_token: Option<String>,
    #[serde(default, deserialize_with = "lenient::maybe_text")]
    pub wallet_request_secret: Option<String>,
}

impl Session {
    /// The account's id, whichever field carried it.
    #[must_use]
    pub const fn account(&self) -> Option<i64> {
        match self.id {
            Some(id) => Some(id),
            None => self.user_id,
        }
    }

    /// The session as a client's key: its token, HMAC-SHA256 with its secret, and its account.
    #[must_use]
    pub fn key(&self) -> Key {
        let key = Key::hmac(&self.request_token, &self.request_secret, crate::utils::sign::HmacAlgorithm::Sha256);
        match self.account() {
            Some(id) => key.with_user_id(id),
            None => key,
        }
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").field("account", &self.account()).finish_non_exhaustive()
    }
}

/// `POST /api/getChallenge`.
#[must_use]
pub fn challenge_call(login: Address) -> Call {
    Call::post("/getChallenge").field("login", login.to_hex())
}

/// The challenge for `login`, the wallet's address.
pub async fn challenge(transport: &impl Transport, login: Address) -> Result<Challenge, ApiError> {
    read(transport, challenge_call(login)).await
}

fn signed_challenge(path: &str, challenge: &str, signature: &Signature, paper: bool) -> Call {
    let call = Call::post(path).field("challenge", challenge).field("signature", signature.to_hex());
    match paper {
        true => call.field("paperTrading", 1),
        false => call,
    }
}

/// `POST /api/registerUser`.
#[must_use]
pub fn register_call(challenge: &str, signature: &Signature, paper: bool) -> Call {
    signed_challenge("/registerUser", challenge, signature, paper)
}

/// Registers a new wallet with its signed challenge; `paper` for a paper account.
pub async fn register(
    transport: &impl Transport,
    challenge: &str,
    signature: &Signature,
    paper: bool,
) -> Result<Session, ApiError> {
    read(transport, register_call(challenge, signature, paper)).await
}

/// `POST /api/logon`.
#[must_use]
pub fn logon_call(challenge: &str, signature: &Signature, paper: bool) -> Call {
    signed_challenge("/logon", challenge, signature, paper)
}

/// Logs a known wallet on with its signed challenge; `paper` for its paper books.
pub async fn logon(
    transport: &impl Transport,
    challenge: &str,
    signature: &Signature,
    paper: bool,
) -> Result<Session, ApiError> {
    read(transport, logon_call(challenge, signature, paper)).await
}

/// Why a sign-in stopped.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignInError {
    #[error(transparent)]
    Api(#[from] ApiError),
    #[error(transparent)]
    Wallet(#[from] crate::utils::sign::WalletError),
    /// The venue's challenge was not one: nothing was signed.
    #[error("the venue's challenge does not begin `{CHALLENGE_PREFIX}`: {0}")]
    NotAChallenge(String),
}

/// Signs `wallet` in: its challenge, signed and checked, then [`register`] or [`logon`] as the
/// venue says. `paper` asks for a paper account. The session's calls go through `transport`
/// with [`Session::key`].
#[cfg(feature = "sign")]
pub async fn sign_in(
    transport: &impl Transport,
    wallet: &impl crate::utils::sign::Wallet,
    paper: bool,
) -> Result<Session, SignInError> {
    let asked = challenge(transport, wallet.address()).await?;
    if !asked.challenge.starts_with(CHALLENGE_PREFIX) {
        return Err(SignInError::NotAChallenge(asked.challenge));
    }
    let signature = crate::utils::sign::sign_checked(wallet, asked.challenge.as_bytes()).await?;
    let session = match asked.is_new_user {
        true => register(transport, &asked.challenge, &signature, paper).await?,
        false => logon(transport, &asked.challenge, &signature, paper).await?,
    };
    Ok(session)
}

/// The account a session is for. The venue's answer carries more than this; the rest is kept in
/// [`Profile::other`].
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    #[serde(default, deserialize_with = "lenient::maybe_int")]
    pub id: Option<i64>,
    #[serde(default, deserialize_with = "lenient::maybe_int")]
    pub user_id: Option<i64>,
    /// Paper trading is on: `1`. Once on, the venue never turns it off.
    #[serde(default, deserialize_with = "lenient::flag")]
    pub paper_trading: bool,
    #[serde(flatten)]
    pub other: serde_json::Map<String, serde_json::Value>,
}

/// `POST /api/getUserProfile`, signed with a timestamp.
#[must_use]
pub fn profile_call(user_id: i64) -> Call {
    Call::post("/getUserProfile").field("userId", user_id).field("account", user_id).signed().fresh(Fresh::TIMESTAMP)
}

/// The profile of the account `user_id`, read with its session.
pub async fn profile(transport: &impl Transport, user_id: i64) -> Result<Profile, ApiError> {
    read(transport, profile_call(user_id)).await
}

#[cfg(test)]
#[path = "tests/session.rs"]
mod tests;
