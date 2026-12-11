// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! Signing primitives: HMAC over a call's exact bytes (every account call), a [`Signer`] for keys
//! the venue verifies some other way, paired keys, and for the wallet sign-in keccak, EIP-191
//! message hashing, secp256k1 keys and signatures, and the wallet.

pub mod ecdsa;
pub mod hmac;
pub mod keccak;
pub mod personal;
pub mod wallet;

pub use self::hmac::{Hmac, HmacAlgorithm, Paired, SignError, Signer};
pub use ecdsa::{BadKey, BadSignature, Signature};
#[cfg(feature = "sign")]
pub use ecdsa::{PrivateKey, recover};
pub use keccak::keccak256;
pub use personal::message_hash;
#[cfg(feature = "sign")]
pub use wallet::{LocalWallet, sign_checked};
pub use wallet::{Wallet, WalletError};
