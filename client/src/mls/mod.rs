//! OpenMLS on the device: the encrypted storage provider (design D3), the
//! group's configuration ([`group`]) and the checks OpenMLS does not do
//! ([`verify`], [`pause`], [`rejoin`]) and how a Welcome is opened
//! ([`welcome`]). The engine ([`crate::engine`]) drives the group itself.

pub mod group;
pub mod invited;
pub mod pause;
pub mod rejoin;
mod storage;
pub mod verify;
pub mod welcome;

use openmls_rust_crypto::RustCrypto;
use openmls_traits::OpenMlsProvider;

use crate::store::StoreError;

pub use group::{CIPHERSUITE, MlsError};
pub use storage::{EncryptedStorage, MlsStorageError, STORAGE_KEY_LEN};

/// The OpenMLS provider of one device: RustCrypto for crypto and randomness,
/// [`EncryptedStorage`] for group state. Get it from
/// [`crate::store::Store::mls`].
///
/// The MLS signature key is not in here: OpenMLS takes the signer as a
/// parameter, and the key lives only in the key store.
#[derive(Debug)]
pub struct MlsProvider {
    crypto: RustCrypto,
    storage: EncryptedStorage,
}

impl MlsProvider {
    pub(crate) fn new(storage: EncryptedStorage) -> Self {
        Self {
            crypto: RustCrypto::default(),
            storage,
        }
    }

    /// Forgets earlier database failures; see [`MlsProvider::fault`].
    pub(crate) fn clear_fault(&self) {
        self.storage.clear_fault();
    }

    /// The database failure under an OpenMLS call since
    /// [`MlsProvider::clear_fault`], if any. Ask for it whenever OpenMLS refuses
    /// something: a failed read can look like a message that does not decrypt
    /// (client-runtime: No envelope is skipped).
    pub(crate) fn fault(&self) -> Option<StoreError> {
        self.storage.fault().map(StoreError::from)
    }

    /// The same provider writing to the staged rejoin's own table: a group
    /// built with it touches nothing of the group it will replace
    /// (self-rejoin: A device returns without help).
    pub fn staged(&self) -> Self {
        Self::new(self.storage.staged())
    }
}

impl OpenMlsProvider for MlsProvider {
    type CryptoProvider = RustCrypto;
    type RandProvider = RustCrypto;
    type StorageProvider = EncryptedStorage;

    fn storage(&self) -> &Self::StorageProvider {
        &self.storage
    }

    fn crypto(&self) -> &Self::CryptoProvider {
        &self.crypto
    }

    fn rand(&self) -> &Self::RandProvider {
        &self.crypto
    }
}
