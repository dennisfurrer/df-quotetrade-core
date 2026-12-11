// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The wallet that signs in: the account's login address, which signs the venue's challenge with
//! `personal_sign`. A browser app wraps the user's wallet; a native program may hold the key
//! itself ([`LocalWallet`]). What it signs is recovered before it is sent, so a wallet that signed
//! as someone else is caught before the venue sees it.

use std::future::Future;

use crate::utils::Address;
use crate::utils::sign::ecdsa::Signature;

/// Why the wallet gave no signature, or one that does not hold.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WalletError {
    /// The person said no, or the wallet failed.
    #[error("the wallet did not sign: {0}")]
    Declined(String),
    /// It signed, but as another address: nothing was sent.
    #[error("the wallet signed as {signed}, not as {expected}")]
    WrongSigner { expected: Address, signed: Address },
    #[error("the wallet's signature does not recover: {0}")]
    Unrecoverable(String),
}

/// Something that signs messages as one address.
pub trait Wallet {
    fn address(&self) -> Address;

    /// `personal_sign` of `message`'s bytes ([`crate::utils::sign::message_hash`]).
    fn sign_message(&self, message: &[u8]) -> impl Future<Output = Result<Signature, WalletError>>;
}

/// A wallet whose key this program holds.
#[cfg(feature = "sign")]
#[derive(Debug, Clone)]
pub struct LocalWallet(pub crate::utils::sign::PrivateKey);

#[cfg(feature = "sign")]
impl Wallet for LocalWallet {
    fn address(&self) -> Address {
        self.0.address()
    }

    fn sign_message(&self, message: &[u8]) -> impl Future<Output = Result<Signature, WalletError>> {
        let hash = crate::utils::sign::message_hash(message);
        let signed = self.0.sign_hash(&hash).map_err(|error| WalletError::Unrecoverable(error.to_string()));
        std::future::ready(signed)
    }
}

/// Has `wallet` sign `message` and checks the signature recovers to it.
#[cfg(feature = "sign")]
pub async fn sign_checked(wallet: &impl Wallet, message: &[u8]) -> Result<Signature, WalletError> {
    let signature = wallet.sign_message(message).await?;
    let hash = crate::utils::sign::message_hash(message);
    let signed = crate::utils::sign::recover(&hash, &signature)
        .map_err(|error| WalletError::Unrecoverable(error.to_string()))?;
    match signed == wallet.address() {
        true => Ok(signature),
        false => Err(WalletError::WrongSigner { expected: wallet.address(), signed }),
    }
}
