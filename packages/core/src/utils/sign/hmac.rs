// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! What signs an account call: the bytes the venue names for the route (the raw query, then the
//! exact body), signed with the key's algorithm and written as the `signature` header.
//!
//! - [`Hmac`]: HMAC-SHA256 or HMAC-SHA512 keyed by the secret's UTF-8 text, written as lowercase
//!   hex (64 or 128 digits). An API key made in API Management, and a wallet session's
//!   `requestSecret`, which is always HMAC-SHA256.
//! - [`Signer`]: anything else the venue verifies (Ed25519, ML-DSA, SLH-DSA), whose signature is
//!   padded standard Base64. A program brings its own: this crate holds no post-quantum code.
//! - [`Paired`]: a key paired with a post-quantum co-signer. Both sign the same bytes, each in its
//!   own encoding, joined by one period: `primary.secondary`.

use ::hmac::Mac;
use ::hmac::digest::KeyInit;
use zeroize::Zeroizing;

/// Why nothing was signed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("could not sign: {0}")]
pub struct SignError(pub String);

/// Signs the exact bytes of a call. What comes back is the `signature` header's value.
pub trait Signer {
    fn sign(&self, payload: &[u8]) -> Result<String, SignError>;
}

impl<S: Signer + ?Sized> Signer for &S {
    fn sign(&self, payload: &[u8]) -> Result<String, SignError> {
        (**self).sign(payload)
    }
}

impl<S: Signer + ?Sized> Signer for Box<S> {
    fn sign(&self, payload: &[u8]) -> Result<String, SignError> {
        (**self).sign(payload)
    }
}

/// The two HMAC algorithms API Management issues. New keys default to SHA-512; a wallet session
/// signs with SHA-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HmacAlgorithm {
    #[default]
    Sha256,
    Sha512,
}

impl HmacAlgorithm {
    /// How key creation names it (`keyType`).
    #[must_use]
    pub const fn key_type(self) -> &'static str {
        match self {
            HmacAlgorithm::Sha256 => "SHA256",
            HmacAlgorithm::Sha512 => "SHA512",
        }
    }

    /// The hex digits a signature has: 64 or 128.
    #[must_use]
    pub const fn hex_len(self) -> usize {
        match self {
            HmacAlgorithm::Sha256 => 64,
            HmacAlgorithm::Sha512 => 128,
        }
    }
}

/// An HMAC secret. Never printed; its memory is wiped when it is dropped.
#[derive(Clone)]
pub struct Hmac {
    secret: Zeroizing<Vec<u8>>,
    algorithm: HmacAlgorithm,
}

impl Hmac {
    /// `secret` as issued (its UTF-8 text is the key, not the bytes its hex spells), with
    /// `algorithm`.
    #[must_use]
    pub fn new(secret: &str, algorithm: HmacAlgorithm) -> Self {
        Hmac { secret: Zeroizing::new(secret.as_bytes().to_vec()), algorithm }
    }

    /// HMAC-SHA256: a session's `requestSecret`, or an API key made with `keyType: "SHA256"`.
    #[must_use]
    pub fn sha256(secret: &str) -> Self {
        Hmac::new(secret, HmacAlgorithm::Sha256)
    }

    /// HMAC-SHA512: what API Management makes by default.
    #[must_use]
    pub fn sha512(secret: &str) -> Self {
        Hmac::new(secret, HmacAlgorithm::Sha512)
    }

    #[must_use]
    pub const fn algorithm(&self) -> HmacAlgorithm {
        self.algorithm
    }

    /// The MAC of `payload` as lowercase hex.
    #[must_use]
    pub fn hex(&self, payload: &[u8]) -> String {
        match self.algorithm {
            HmacAlgorithm::Sha256 => mac::<::hmac::Hmac<sha2::Sha256>>(&self.secret, payload),
            HmacAlgorithm::Sha512 => mac::<::hmac::Hmac<sha2::Sha512>>(&self.secret, payload),
        }
    }
}

fn mac<M: Mac + KeyInit>(secret: &[u8], payload: &[u8]) -> String {
    // HMAC takes a key of any length, so this never fails.
    let Ok(mut mac) = <M as KeyInit>::new_from_slice(secret) else { return String::new() };
    mac.update(payload);
    crate::utils::hex::encode(&mac.finalize().into_bytes())
}

impl Signer for Hmac {
    fn sign(&self, payload: &[u8]) -> Result<String, SignError> {
        Ok(self.hex(payload))
    }
}

impl std::fmt::Debug for Hmac {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Hmac({:?})", self.algorithm)
    }
}

/// A key and its post-quantum co-signer: both sign the same bytes, and the header carries
/// `primary.secondary`. Once a key is paired the venue takes nothing less.
#[derive(Debug, Clone)]
pub struct Paired<P, S> {
    pub primary: P,
    pub secondary: S,
}

impl<P: Signer, S: Signer> Signer for Paired<P, S> {
    fn sign(&self, payload: &[u8]) -> Result<String, SignError> {
        Ok(format!("{}.{}", self.primary.sign(payload)?, self.secondary.sign(payload)?))
    }
}

#[cfg(test)]
#[path = "tests/hmac.rs"]
mod tests;
