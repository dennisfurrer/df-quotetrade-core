// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! EIP-191 messages (`personal_sign`), what a wallet signs to sign in: the challenge's exact text
//! behind `"\x19Ethereum Signed Message:\n"` and its length in bytes, hashed with keccak.

use crate::utils::sign::keccak256;

/// The hash a wallet signs for `message`.
#[must_use]
pub fn message_hash(message: &[u8]) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(message.len() + 32);
    bytes.extend_from_slice(b"\x19Ethereum Signed Message:\n");
    bytes.extend_from_slice(message.len().to_string().as_bytes());
    bytes.extend_from_slice(message);
    keccak256(&bytes)
}
