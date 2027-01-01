//! group-membership: An unfinished join keeps the invite. OpenMLS deletes the
//! one-time KeyPackage a Welcome was made for as soon as it opens the Welcome.
//! Here a Welcome is opened without keeping that, checked, and joined with the
//! KeyPackage deleted in the same transaction.

use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{
    KeyPackageRef, MlsGroup, MlsMessageBodyIn, MlsMessageIn, StagedWelcome, Welcome,
};
use openmls_traits::OpenMlsProvider as _;
use openmls_traits::storage::StorageProvider as _;

use prost::Message as _;

use super::group::join_config;
use super::{MlsError, MlsProvider};
use crate::pb;
use crate::store::{Store, StoreError};

/// A Welcome this device can join from. The store still holds its KeyPackage.
pub struct OpenedWelcome {
    staged: StagedWelcome,
    /// `None`: the last-resort KeyPackage, which outlives a join.
    one_time: Option<KeyPackageRef>,
}

/// Why no Welcome was opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    /// This device cannot use the Welcome.
    #[error("{0}")]
    Unusable(String),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// How the transaction that opens a Welcome ends without keeping its changes.
enum Undo {
    Opened(Box<OpenedWelcome>),
    Store(StoreError),
}

impl From<StoreError> for Undo {
    fn from(error: StoreError) -> Self {
        Undo::Store(error)
    }
}

impl OpenedWelcome {
    /// Opens `welcome`, leaving the store as it was. A Welcome that cannot be
    /// used uses its KeyPackage up.
    pub fn open(store: &Store, welcome: Welcome) -> Result<Self, OpenError> {
        store.mls().clear_fault();
        match store.transaction(|| match Self::build(store.mls(), welcome) {
            Ok(opened) => Err(Undo::Opened(Box::new(opened))),
            Err(why) => store
                .mls()
                .fault()
                .map_or(Ok(why), |error| Err(Undo::Store(error))),
        }) {
            Ok(why) => Err(OpenError::Unusable(why)),
            Err(Undo::Opened(opened)) => Ok(*opened),
            Err(Undo::Store(error)) => Err(error.into()),
        }
    }

    fn build(provider: &MlsProvider, welcome: Welcome) -> Result<Self, String> {
        let builder = StagedWelcome::build_from_welcome(provider, &join_config(), welcome)
            .map_err(|e| e.to_string())?;
        let one_time = builder
            .processed_welcome()
            .own_key_package()
            .filter(|key_package| !key_package.last_resort())
            .map(|key_package| key_package.hash_ref(provider.crypto()))
            .transpose()
            .map_err(|e| e.to_string())?;
        let staged = builder
            .replace_old_group()
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { staged, one_time })
    }

    /// The group this Welcome leads into, to check before joining.
    pub fn staged(&self) -> &StagedWelcome {
        &self.staged
    }

    /// Deletes the one-time KeyPackage the Welcome was made for.
    pub fn use_up(&self, provider: &MlsProvider) -> Result<(), MlsError> {
        match &self.one_time {
            Some(key_package) => provider
                .storage()
                .delete_key_package(key_package)
                .map_err(|e| MlsError::new("deleting a used KeyPackage", e)),
            None => Ok(()),
        }
    }

    /// Joins the group. Run it in the transaction that records the join.
    pub fn join(self, provider: &MlsProvider) -> Result<MlsGroup, MlsError> {
        self.use_up(provider)?;
        self.staged
            .into_group(provider)
            .map_err(|e| MlsError::new("joining from a Welcome", e))
    }
}

/// The user refused the new key of `user_id` (admin-recovery: Admin re-key forces
/// peer re-trust): the lobbies held for it stay out, and what their Welcomes were
/// made for is used up. Whether any was held.
pub fn refuse_held(store: &Store, user_id: &str) -> Result<bool, StoreError> {
    for bytes in store.held_envelopes_of(user_id)? {
        let Some(MlsMessageBodyIn::Welcome(welcome)) = pb::Envelope::decode(bytes.as_slice())
            .ok()
            .and_then(|kept| MlsMessageIn::tls_deserialize_exact(kept.ciphertext).ok())
            .map(MlsMessageIn::extract)
        else {
            continue;
        };
        match OpenedWelcome::open(store, welcome) {
            Ok(opened) => opened
                .use_up(store.mls())
                .map_err(|error| StoreError::Inconsistent(error.to_string()))?,
            Err(OpenError::Unusable(why)) => tracing::warn!(%why, "a kept Welcome is of no use"),
            Err(OpenError::Store(error)) => return Err(error),
        }
    }
    store.refuse_held_lobbies(user_id)
}
