//! group-membership: the group's public state on the server (Membership state on
//! the server), built at `Admin.CreateGroup` (Group creation) and advanced by every
//! accepted commit (server validates handshakes without group secrets; Commit
//! authority).
//!
//! The server tracks the group with an OpenMLS `PublicGroup` (core-wire-protocol
//! design D5). OpenMLS keeps its state in a key-value store; the server uses
//! OpenMLS's in-memory store and saves its contents to the `mls_public_state`
//! table, in the same transaction as everything else an accepted commit
//! writes. All of it runs on the store's single writer thread (design D4).
//!
//! The usual flow, inside one `Store::call` transaction:
//!
//! ```text
//! let mut group = GroupState::load(&tx)?.ok_or(..)?;
//! match group.check_commit(&tx, &caller, &ctx, &mls_message)? {
//!     Ok(accepted) => { /* sequence, queue, log ... */ group.save(&tx)?; tx.commit()?; }
//!     Err(rejection) => { /* nothing written; drop `group` */ }
//! }
//! ```

mod pause;
mod rejoin;

use std::collections::HashMap;
use std::sync::RwLock;
use std::time::SystemTime;

use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::tls_codec::Serialize as _;
use openmls::prelude::{
    BasicCredential, Ciphersuite, ContentType, Credential, ExternalProposal, ExternalSender,
    GroupId, LeafNode, LeafNodeIndex, MlsMessageBodyIn, MlsMessageIn, ProcessedMessageContent,
    Proposal, ProposalStore, ProtocolMessage, PublicGroup, PublicMessageIn,
    PublicProcessMessageError, QueuedProposal, RatchetTreeIn, Sender, SenderExtensionIndex,
    SignaturePublicKey, StagedCommit, ValidationError,
};
use openmls_memory_storage::MemoryStorage;
use openmls_rust_crypto::{OpenMlsRustCrypto, RustCrypto};
use openmls_traits::signatures::{Signer, SignerError};
use openmls_traits::types::SignatureScheme;
use protocol::device_identity::DeviceId;
use protocol::group_membership::{
    ADMIN_EXTENSION_TYPE, ADMIN_SET_EXTENSION_TYPE, CHANNELS_EXTENSION_TYPE, Committer,
    DM_EXTENSION_TYPE, GAME_EXTENSION_TYPE, NAMED_EXTENSION_TYPE, PAUSE_EXTENSION_TYPE,
    ProposalSender, admin_extension_data, check_admin_set_gate, is_group_admin,
    parse_channels_extension, parse_dm_extension, parse_game_extension, parse_named_extension,
};
use protocol::invite_proof::{INVITER_LIST_EXTENSION_TYPE, InviterList};
use protocol::service_accounts::AccountClass;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use tonic::Status;

use crate::auth::Caller;
use crate::messaging::Hub;
use crate::pb;
use crate::runtime::ServerKeys;
use crate::runtime::clock::unix_millis;
use crate::runtime::config::Limits;
use crate::store::StoreError;
use crate::store::records::{self, DeviceRow};

use super::certificate::{self, claimed_device_id, claimed_user};
use super::decision::{
    GameParent, ParentRule, ReviewedKind, ReviewedProposal, check_kind_extension, decide_commit,
    decide_game_commit,
};
use super::paused::{self, PAUSED_MEMBERS};
use crate::federation::{identities, members};

pub(super) use pause::leaf_credential;
pub(crate) use rejoin::keep_group_info;
pub use rejoin::{RejoinState, RejoinStateError};

/// The only ciphersuite the group and KeyPackages may use (key-directory:
/// KeyPackage upload).
pub const CIPHERSUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

/// The server's MLS external sender entry: its Ed25519 key and a basic credential
/// whose identity is the server id. `GetServerInfo` publishes it, and the group
/// context must list it (Group creation).
pub fn external_sender(server_id: &str, keys: &ServerKeys) -> ExternalSender {
    ExternalSender::new(
        SignaturePublicKey::from(keys.external_sender_public_key().to_vec()),
        Credential::from(BasicCredential::new(server_id.as_bytes().to_vec())),
    )
}

/// The TLS-serialized credential of [`external_sender`], as published in
/// `ServerInfo.external_sender.credential`.
pub fn external_sender_credential(server_id: &str) -> Result<Vec<u8>, StoreError> {
    Credential::from(BasicCredential::new(server_id.as_bytes().to_vec()))
        .tls_serialize_detached()
        .map_err(|e| StoreError::Inconsistent(format!("credential does not serialize: {e}")))
}

/// A device in the group, at a leaf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberDevice {
    /// The device's user's username.
    pub username: String,
    /// The device id.
    pub device_id: DeviceId,
    /// Its leaf index in the ratchet tree.
    pub leaf_index: u32,
}

/// What a group is (changes `dms` D1, `lobby-multi-group` D1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupKind {
    /// The system lobby: the one all-members, admin-run group.
    System,
    /// An admin-created named group (multi-group: Named group creation).
    Named {
        /// When the server closed it (multi-group: Closing a named group).
        closed_at: Option<std::time::SystemTime>,
    },
    /// A DM between two users (direct-messages).
    Dm {
        /// The two usernames, sorted.
        users: (String, String),
        /// When the server closed it (direct-messages: DM closed on user removal).
        closed_at: Option<std::time::SystemTime>,
    },
    /// The one channels group that carries every channel (channels: The
    /// channels group). Never closed.
    Channels,
    /// A chat's hidden game group (hidden-game-groups), stored as a named group
    /// linked to its parent chat.
    Game {
        /// The MLS group id of the parent chat.
        parent_group_id: Vec<u8>,
        /// When the server closed it.
        closed_at: Option<std::time::SystemTime>,
    },
}

impl GroupKind {
    /// Whether this is a DM.
    pub fn is_dm(&self) -> bool {
        matches!(self, Self::Dm { .. })
    }

    /// Whether this is a named group, a hidden game group included (it is
    /// stored as one).
    pub fn is_named(&self) -> bool {
        matches!(self, Self::Named { .. } | Self::Game { .. })
    }

    /// Whether this is a hidden game group.
    pub fn is_game(&self) -> bool {
        matches!(self, Self::Game { .. })
    }

    /// Whether this is the channels group (channels: The channels group).
    pub fn is_channels(&self) -> bool {
        matches!(self, Self::Channels)
    }

    /// Whether the server closed this group.
    pub fn is_closed(&self) -> bool {
        matches!(
            self,
            Self::Dm {
                closed_at: Some(_),
                ..
            } | Self::Named { closed_at: Some(_) }
                | Self::Game {
                    closed_at: Some(_),
                    ..
                }
        )
    }
}

/// One `mls_groups` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupRow {
    /// The MLS group id.
    pub group_id: Vec<u8>,
    /// The current epoch.
    pub epoch: u64,
    /// System lobby, named group or DM.
    pub kind: GroupKind,
}

/// Why a handshake envelope was refused; maps to `RejectionReason`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HandshakeRejection {
    /// Does not parse, is not a `PublicMessage` of the expected content type
    /// for this group, or OpenMLS finds it invalid
    /// (`REJECTION_REASON_MALFORMED`).
    #[error("malformed handshake: {0}")]
    Malformed(String),
    /// Not for the group's current epoch (`REJECTION_REASON_STALE_EPOCH`).
    #[error("handshake is for epoch {sent}, the group is at {current}")]
    StaleEpoch {
        /// The epoch in the message.
        sent: u64,
        /// The group's current epoch.
        current: u64,
    },
    /// Bad signature, a sender that is not the authenticated device, a leaf
    /// whose certificate does not check out, or a commit that breaks commit
    /// authority (`REJECTION_REASON_POLICY_VIOLATION`).
    #[error("policy violation: {0}")]
    PolicyViolation(String),
}

impl HandshakeRejection {
    /// The wire reason.
    pub fn reason(&self) -> pb::RejectionReason {
        match self {
            Self::Malformed(_) => pb::RejectionReason::Malformed,
            Self::StaleEpoch { .. } => pb::RejectionReason::StaleEpoch,
            Self::PolicyViolation(_) => pb::RejectionReason::PolicyViolation,
        }
    }

    /// The group's current epoch, for `SendResult.Rejected.current_epoch`.
    pub fn current_epoch(&self) -> Option<u64> {
        match self {
            Self::StaleEpoch { current, .. } => Some(*current),
            _ => None,
        }
    }
}

fn malformed(why: impl Into<String>) -> HandshakeRejection {
    HandshakeRejection::Malformed(why.into())
}

fn policy(why: impl Into<String>) -> HandshakeRejection {
    HandshakeRejection::PolicyViolation(why.into())
}

/// What the server judges a commit by, besides the group's own state.
#[derive(Clone, Copy)]
pub struct CommitContext<'a> {
    /// This server's id.
    pub server_id: &'a str,
    /// The referee this server offers, whom a hidden game group may hold.
    pub referee: Option<&'a str>,
    /// When the commit arrived.
    pub now: SystemTime,
    /// `inactivity_timeout`, `pause_enabled` and `pause_return_limit` apply.
    pub limits: Limits,
    /// The open streams: a connected device is never quiet.
    pub hub: &'a Hub,
}

/// What an accepted commit changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcceptedCommit {
    /// The epoch the commit was sent in.
    pub from_epoch: u64,
    /// The epoch it creates.
    pub epoch: u64,
    /// The committing device.
    pub committer: MemberDevice,
    /// Devices the commit adds, at their new leaves. A `COMMIT` that adds
    /// devices must carry a Welcome for exactly these (message-delivery:
    /// Welcome travels with its commit).
    pub added: Vec<MemberDevice>,
    /// Devices the commit removes, at their old leaves.
    pub removed: Vec<MemberDevice>,
    /// The subset of `added` that are @peer members (their leaf certificate
    /// names another server). The home neither registers them locally nor queues
    /// their deliveries; it forwards to their own server instead (server-federation
    /// D12). Empty on a single-server commit.
    pub peer_added: Vec<DeviceId>,
    /// The subset of `removed` that the commit pauses: they stay members
    /// (device-pause: A paused device stays a member).
    pub paused: Vec<DeviceId>,
    /// The paused devices the commit marks as needing a person's agreement
    /// (self-rejoin: Return limit).
    pub marked: Vec<DeviceId>,
    /// Whether this is an external commit: `committer` put itself back
    /// (self-rejoin: Who may rejoin).
    pub rejoined: bool,
    /// Whether every leaf listed `0xF0AA` before the commit and does after it, so
    /// it must carry the GroupInfo of the epoch it creates (self-rejoin: Fresh group
    /// state for a returning device).
    pub owes_group_info: bool,
}

/// Why `Admin.CreateGroup` failed.
#[derive(Debug, thiserror::Error)]
pub enum CreateGroupError {
    /// A group exists already (`ALREADY_EXISTS`).
    #[error("the server already holds a group")]
    AlreadyExists,
    /// The public state is not acceptable (`INVALID_ARGUMENT`).
    #[error("invalid group state: {0}")]
    Invalid(String),
    /// The only member is not the calling device (`PERMISSION_DENIED`).
    #[error("the group's only member must be the calling device: {0}")]
    NotCaller(String),
    /// The database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<CreateGroupError> for Status {
    fn from(error: CreateGroupError) -> Self {
        match error {
            CreateGroupError::AlreadyExists => Status::already_exists(error.to_string()),
            CreateGroupError::Invalid(_) => Status::invalid_argument(error.to_string()),
            CreateGroupError::NotCaller(_) => Status::permission_denied(error.to_string()),
            CreateGroupError::Store(error) => error.into(),
        }
    }
}

fn invalid(why: impl Into<String>) -> CreateGroupError {
    CreateGroupError::Invalid(why.into())
}

/// The group's public state, loaded from the database.
pub struct GroupState {
    crypto: RustCrypto,
    storage: MemoryStorage,
    group: PublicGroup,
    pi_sender_index: u32,
    kind: GroupKind,
    /// When the last commit merged into this copy arrived.
    committed_at: Option<SystemTime>,
}

impl std::fmt::Debug for GroupState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupState")
            .field("epoch", &self.epoch())
            .field("pi_sender_index", &self.pi_sender_index)
            .finish_non_exhaustive()
    }
}

fn storage_error(
    what: &str,
) -> impl FnOnce(openmls_memory_storage::MemoryStorageError) -> StoreError + '_ {
    move |e| StoreError::Inconsistent(format!("MLS group state ({what}): {e:?}"))
}

/// Parses TLS-serialized bytes, refusing trailing bytes.
fn parse_exact<T: openmls::prelude::tls_codec::Deserialize>(bytes: &[u8]) -> Option<T> {
    T::tls_deserialize_exact(bytes).ok()
}

impl GroupState {
    /// The group `group_id`, if the server holds it (a closed DM has no state).
    pub fn load(conn: &Connection, group_id: &[u8]) -> Result<Option<Self>, StoreError> {
        let Some(row) = row(conn, group_id)? else {
            return Ok(None);
        };
        if row.kind.is_closed() {
            return Ok(None);
        }
        let pi_sender_index: i64 = conn.query_row(
            "SELECT pi_sender_index FROM mls_groups WHERE group_id = ?1",
            params![group_id],
            |row| row.get(0),
        )?;
        let mut values = HashMap::new();
        let mut stmt =
            conn.prepare("SELECT key, value FROM mls_public_state WHERE group_id = ?1")?;
        let rows = stmt.query_map(params![group_id], |row| {
            Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?))
        })?;
        for row in rows {
            let (key, value) = row?;
            values.insert(key, value);
        }
        let storage = MemoryStorage {
            values: RwLock::new(values),
        };
        let group = PublicGroup::load(&storage, &GroupId::from_slice(group_id))
            .map_err(storage_error("load"))?
            .ok_or_else(|| StoreError::Inconsistent("MLS group state is missing".into()))?;
        Ok(Some(Self {
            crypto: RustCrypto::default(),
            storage,
            group,
            pi_sender_index: u32::try_from(pi_sender_index)
                .map_err(|_| StoreError::Inconsistent("bad pi_sender_index".into()))?,
            kind: row.kind,
            committed_at: None,
        }))
    }

    /// The main group, if one was created.
    pub fn load_main(conn: &Connection) -> Result<Option<Self>, StoreError> {
        match main_row(conn)? {
            Some(row) => Self::load(conn, &row.group_id),
            None => Ok(None),
        }
    }

    /// Whether a main group exists.
    pub fn exists(conn: &Connection) -> Result<bool, StoreError> {
        Ok(main_row(conn)?.is_some())
    }

    /// `Admin.CreateGroup` (Group creation): builds the main group from its
    /// epoch-0 GroupInfo (without the ratchet tree extension) and ratchet
    /// tree, checks it and stores it in `tx`.
    ///
    /// Checks: those of [`GroupState::from_epoch_zero`], and the
    /// [`ADMIN_EXTENSION_TYPE`] extension names `admin_user_id`.
    pub fn create(
        tx: &Transaction<'_>,
        caller: &Caller,
        admin_user_id: &str,
        server: &ExternalSender,
        request: &pb::CreateGroupRequest,
        now: std::time::SystemTime,
    ) -> Result<Self, CreateGroupError> {
        if Self::exists(tx)? {
            return Err(CreateGroupError::AlreadyExists);
        }
        let mut state = Self::from_epoch_zero(
            tx,
            caller,
            server,
            &request.group_id,
            &request.group_info,
            &request.ratchet_tree,
        )?;
        let names_admin = state
            .group
            .group_context()
            .extensions()
            .unknown(ADMIN_EXTENSION_TYPE)
            .is_some_and(|ext| ext.0 == admin_extension_data(&[admin_user_id]));
        if !names_admin {
            return Err(invalid("the group context does not name the admin"));
        }
        if state
            .group
            .group_context()
            .extensions()
            .unknown(NAMED_EXTENSION_TYPE)
            .is_some()
        {
            return Err(invalid(
                "the system group must not carry the named extension",
            ));
        }
        state.kind = GroupKind::System;
        tx.execute(
            "INSERT INTO mls_groups (group_id, kind, epoch, pi_sender_index, created_at)
             VALUES (?1, 'system', 0, ?2, ?3)",
            params![request.group_id, state.pi_sender_index, unix_millis(now)],
        )
        .map_err(StoreError::from)?;
        state.save(tx)?;
        Ok(state)
    }

    /// `Admin.CreateNamedGroup` (multi-group: Named group creation): builds a
    /// named group from its epoch-0 state, checks it and stores it in `tx`. The
    /// caller checks that the device is the admin's.
    ///
    /// Checks: those of [`GroupState::from_epoch_zero`], the
    /// [`ADMIN_EXTENSION_TYPE`] extension names `admin_user_id`, the
    /// [`NAMED_EXTENSION_TYPE`] extension is present, and no DM extension.
    pub fn create_named(
        tx: &Transaction<'_>,
        caller: &Caller,
        admin_user_id: &str,
        server: &ExternalSender,
        request: &pb::CreateNamedGroupRequest,
        now: std::time::SystemTime,
    ) -> Result<Self, CreateGroupError> {
        if row(tx, &request.group_id)?.is_some() {
            return Err(CreateGroupError::AlreadyExists);
        }
        let mut state = Self::from_epoch_zero(
            tx,
            caller,
            server,
            &request.group_id,
            &request.group_info,
            &request.ratchet_tree,
        )?;
        let extensions = state.group.group_context().extensions();
        let names_admin = extensions
            .unknown(ADMIN_EXTENSION_TYPE)
            .is_some_and(|ext| ext.0 == admin_extension_data(&[admin_user_id]));
        if !names_admin {
            return Err(invalid("the group context does not name the admin"));
        }
        if !extensions
            .unknown(NAMED_EXTENSION_TYPE)
            .is_some_and(|ext| parse_named_extension(&ext.0))
        {
            return Err(invalid(
                "the group context does not carry the named-group extension 0xF0A3",
            ));
        }
        if extensions.unknown(DM_EXTENSION_TYPE).is_some() {
            return Err(invalid("a named group must not carry the DM extension"));
        }
        state.kind = GroupKind::Named { closed_at: None };
        tx.execute(
            "INSERT INTO mls_groups (group_id, kind, epoch, pi_sender_index, created_at)
             VALUES (?1, 'named', 0, ?2, ?3)",
            params![request.group_id, state.pi_sender_index, unix_millis(now)],
        )
        .map_err(StoreError::from)?;
        state.save(tx)?;
        Ok(state)
    }

    /// `Admin.CreateChannelsGroup` (channels: The channels group): builds the
    /// channels group from its epoch-0 state, checks it and stores it in `tx`.
    /// The caller checks that the device is the admin's.
    ///
    /// Checks: at most one channels group, those of
    /// [`GroupState::from_epoch_zero`], the [`ADMIN_EXTENSION_TYPE`] extension
    /// names `admin_user_id`, the [`CHANNELS_EXTENSION_TYPE`] marker is present,
    /// and neither the DM nor the named-group extension is.
    pub fn create_channels(
        tx: &Transaction<'_>,
        caller: &Caller,
        admin_user_id: &str,
        server: &ExternalSender,
        request: &pb::CreateChannelsGroupRequest,
        now: std::time::SystemTime,
    ) -> Result<Self, CreateGroupError> {
        let exists: bool = tx
            .query_row(
                "SELECT EXISTS (SELECT 1 FROM mls_groups WHERE kind = 'channels')",
                [],
                |row| row.get(0),
            )
            .map_err(StoreError::from)?;
        if exists || row(tx, &request.group_id)?.is_some() {
            return Err(CreateGroupError::AlreadyExists);
        }
        let mut state = Self::from_epoch_zero(
            tx,
            caller,
            server,
            &request.group_id,
            &request.group_info,
            &request.ratchet_tree,
        )?;
        let extensions = state.group.group_context().extensions();
        if !extensions
            .unknown(ADMIN_EXTENSION_TYPE)
            .is_some_and(|ext| ext.0 == admin_extension_data(&[admin_user_id]))
        {
            return Err(invalid("the group context does not name the admin"));
        }
        if !extensions
            .unknown(CHANNELS_EXTENSION_TYPE)
            .is_some_and(|ext| parse_channels_extension(&ext.0))
        {
            return Err(invalid(
                "the group context does not carry the channels extension 0xF0A5",
            ));
        }
        if extensions.unknown(DM_EXTENSION_TYPE).is_some()
            || extensions.unknown(NAMED_EXTENSION_TYPE).is_some()
        {
            return Err(invalid(
                "the channels group must not carry the DM or named-group extension",
            ));
        }
        state.kind = GroupKind::Channels;
        tx.execute(
            "INSERT INTO mls_groups (group_id, kind, epoch, pi_sender_index, created_at)
             VALUES (?1, 'channels', 0, ?2, ?3)",
            params![request.group_id, state.pi_sender_index, unix_millis(now)],
        )
        .map_err(StoreError::from)?;
        state.save(tx)?;
        Ok(state)
    }

    /// `Dms.CreateDm` (direct-messages: Opening a DM): builds a DM between
    /// `caller`'s user and `peer` (usernames) from its epoch-0 state, checks
    /// it and stores it in `tx`. The caller checks who may open it and that no
    /// open DM exists for the pair.
    ///
    /// Checks: those of [`GroupState::from_epoch_zero`], no
    /// [`ADMIN_EXTENSION_TYPE`] extension, and the [`DM_EXTENSION_TYPE`]
    /// extension names exactly the caller's user and `peer`.
    pub fn create_dm(
        tx: &Transaction<'_>,
        caller: &Caller,
        peer: &str,
        server_id: &str,
        server: &ExternalSender,
        request: &pb::CreateDmRequest,
        now: std::time::SystemTime,
    ) -> Result<Self, CreateGroupError> {
        let mut state = Self::from_epoch_zero(
            tx,
            caller,
            server,
            &request.group_id,
            &request.group_info,
            &request.ratchet_tree,
        )?;
        let extensions = state.group.group_context().extensions();
        if extensions.unknown(ADMIN_EXTENSION_TYPE).is_some() {
            return Err(invalid("a DM must not name an admin"));
        }
        let named = extensions
            .unknown(DM_EXTENSION_TYPE)
            .and_then(|ext| parse_dm_extension(&ext.0));
        let users = sorted(caller.username.clone(), peer.to_owned());
        let expected = (
            format!("{}@{server_id}", users.0),
            format!("{}@{server_id}", users.1),
        );
        if named.as_ref() != Some(&expected) {
            return Err(invalid(
                "the DM extension does not name the caller's user and the peer",
            ));
        }
        tx.execute(
            "INSERT INTO mls_groups (group_id, kind, epoch, pi_sender_index, created_at,
                                     dm_user_a, dm_user_b)
             VALUES (?1, 'dm', 0, ?2, ?3, ?4, ?5)",
            params![
                request.group_id,
                state.pi_sender_index,
                unix_millis(now),
                users.0,
                users.1
            ],
        )
        .map_err(StoreError::from)?;
        state.kind = GroupKind::Dm {
            users,
            closed_at: None,
        };
        state.save(tx)?;
        Ok(state)
    }

    /// `GameGroups.CreateGameGroup` (hidden-game-groups: Each chat has at most
    /// one hidden game group): builds the hidden game group of `parent_group_id`
    /// from its epoch-0 state, checks it and stores it with its parent link in
    /// `tx`. The caller checks who may create it and that the parent has none.
    ///
    /// Checks: those of [`GroupState::from_epoch_zero`], a parsable, non-empty
    /// [`ADMIN_EXTENSION_TYPE`] set, the [`NAMED_EXTENSION_TYPE`] and
    /// [`GAME_EXTENSION_TYPE`] markers, and neither the DM nor the channels
    /// extension.
    pub fn create_game(
        tx: &Transaction<'_>,
        caller: &Caller,
        parent_group_id: &[u8],
        server: &ExternalSender,
        request: &pb::CreateGameGroupRequest,
        now: std::time::SystemTime,
    ) -> Result<Self, CreateGroupError> {
        if row(tx, &request.group_id)?.is_some() {
            return Err(CreateGroupError::AlreadyExists);
        }
        let mut state = Self::from_epoch_zero(
            tx,
            caller,
            server,
            &request.group_id,
            &request.group_info,
            &request.ratchet_tree,
        )?;
        let extensions = state.group.group_context().extensions();
        let admin_set_ok = extensions
            .unknown(ADMIN_EXTENSION_TYPE)
            .is_some_and(|ext| check_admin_set_gate(&ext.0, true).is_ok());
        if !admin_set_ok {
            return Err(invalid(
                "the group context does not carry an admin set 0xF0A1",
            ));
        }
        if !extensions
            .unknown(NAMED_EXTENSION_TYPE)
            .is_some_and(|ext| parse_named_extension(&ext.0))
            || !extensions
                .unknown(GAME_EXTENSION_TYPE)
                .is_some_and(|ext| parse_game_extension(&ext.0))
        {
            return Err(invalid(
                "a game group carries the named-group 0xF0A3 and game 0xF0A4 extensions",
            ));
        }
        if extensions.unknown(DM_EXTENSION_TYPE).is_some()
            || extensions.unknown(CHANNELS_EXTENSION_TYPE).is_some()
        {
            return Err(invalid(
                "a game group must not carry the DM or channels extension",
            ));
        }
        tx.execute(
            "INSERT INTO mls_groups (group_id, kind, epoch, pi_sender_index, created_at,
                                     parent_group_id)
             VALUES (?1, 'named', 0, ?2, ?3, ?4)",
            params![
                request.group_id,
                state.pi_sender_index,
                unix_millis(now),
                parent_group_id
            ],
        )
        .map_err(StoreError::from)?;
        state.kind = GroupKind::Game {
            parent_group_id: parent_group_id.to_vec(),
            closed_at: None,
        };
        state.save(tx)?;
        Ok(state)
    }

    /// The public state of a new group at epoch 0, not stored.
    ///
    /// Checks: the GroupInfo and tree parse and verify (OpenMLS), `group_id`
    /// matches and is new, epoch 0, our ciphersuite, the server's
    /// [`external_sender`] is in `external_senders`, and the only member is
    /// `caller`'s device with its registered certificate and MLS key.
    fn from_epoch_zero(
        tx: &Transaction<'_>,
        caller: &Caller,
        server: &ExternalSender,
        group_id: &[u8],
        group_info: &[u8],
        ratchet_tree: &[u8],
    ) -> Result<Self, CreateGroupError> {
        let message: MlsMessageIn =
            parse_exact(group_info).ok_or_else(|| invalid("group_info does not parse"))?;
        let MlsMessageBodyIn::GroupInfo(group_info) = message.extract() else {
            return Err(invalid("group_info is not a GroupInfo"));
        };
        let tree: RatchetTreeIn =
            parse_exact(ratchet_tree).ok_or_else(|| invalid("ratchet_tree does not parse"))?;
        if group_info.group_id().as_slice() != group_id {
            return Err(invalid("group_id does not match the GroupInfo"));
        }
        if row(tx, group_id)?.is_some() {
            return Err(invalid("a group with this id exists"));
        }

        let crypto = RustCrypto::default();
        let storage = MemoryStorage::default();
        let (group, _) =
            PublicGroup::from_external(&crypto, &storage, tree, group_info, ProposalStore::new())
                .map_err(|e| invalid(format!("public state rejected: {e}")))?;

        let context = group.group_context();
        if context.epoch().as_u64() != 0 {
            return Err(invalid("the group must be created at epoch 0"));
        }
        if group.ciphersuite() != CIPHERSUITE {
            return Err(invalid(
                "the group must use MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519",
            ));
        }
        let pi_sender_index = context
            .extensions()
            .external_senders()
            .and_then(|senders| senders.iter().position(|s| s == server))
            .ok_or_else(|| invalid("external_senders does not list the server"))?;
        let pi_sender_index =
            u32::try_from(pi_sender_index).map_err(|_| invalid("too many external senders"))?;

        // device-pause: Paused list in the group context. An entry is only added
        // with the Remove of its device's leaf, so a new group has no list.
        if context.extensions().unknown(PAUSE_EXTENSION_TYPE).is_some() {
            return Err(invalid("a new group must not carry a paused list 0xF0AA"));
        }

        let members: Vec<_> = group.members().collect();
        let [member] = members.as_slice() else {
            return Err(invalid("the new group must have exactly one member"));
        };
        let device = records::device(tx, &caller.device_id)?
            .ok_or_else(|| StoreError::Inconsistent("caller's device is missing".into()))?;
        if !leaf_is_device(&member.credential, &member.signature_key, &device) {
            return Err(CreateGroupError::NotCaller(
                "leaf certificate or key differs".into(),
            ));
        }
        Ok(Self {
            crypto,
            storage,
            group,
            pi_sender_index,
            kind: GroupKind::System,
            committed_at: None,
        })
    }

    /// Writes the state to `tx`: the OpenMLS store, the epoch and the member
    /// devices with their leaves.
    pub fn save(&self, tx: &Transaction<'_>) -> Result<(), StoreError> {
        let group_id = self.group_id().to_vec();
        tx.execute(
            "DELETE FROM mls_public_state WHERE group_id = ?1",
            params![group_id],
        )?;
        {
            let values = self
                .storage
                .values
                .read()
                .map_err(|_| StoreError::Inconsistent("MLS state lock poisoned".into()))?;
            let mut insert = tx.prepare(
                "INSERT INTO mls_public_state (group_id, key, value) VALUES (?1, ?2, ?3)",
            )?;
            for (key, value) in values.iter() {
                insert.execute(params![group_id, key, value])?;
            }
        }
        tx.execute(
            "UPDATE mls_groups SET epoch = ?2, admin_set = ?3, pause_ready = ?4
             WHERE group_id = ?1",
            params![
                group_id,
                i64::try_from(self.epoch()).unwrap_or(i64::MAX),
                self.admin_set().unwrap_or_default(),
                self.pause_ready()
            ],
        )?;
        tx.execute(
            "DELETE FROM mls_members WHERE group_id = ?1",
            params![group_id],
        )?;
        let mut remote = Vec::new();
        {
            let mut insert = tx.prepare(
                "INSERT INTO mls_members (group_id, leaf_index, device_id, pause_capable)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for member in self.group.members() {
                let signed = certificate::from_credential(&member.credential).ok_or_else(|| {
                    StoreError::Inconsistent("member leaf without a device".into())
                })?;
                let device_id = claimed_device_id(&signed).ok_or_else(|| {
                    StoreError::Inconsistent("member leaf without a device".into())
                })?;
                // server-federation (D10): a local member's device is registered,
                // so its leaf goes in `mls_members` (whose `device_id` references
                // `devices`). A @peer member has no local `devices` row; its leaf is
                // recorded in `federation_members` instead.
                if records::device(tx, &device_id)?.is_some() {
                    let capable = self
                        .group
                        .leaf(member.index)
                        .is_some_and(pause::leaf_pause_capable);
                    insert.execute(params![
                        group_id,
                        member.index.u32(),
                        device_id.as_slice(),
                        capable
                    ])?;
                } else if let Some((username, server_id)) = claimed_user(&signed) {
                    remote.push(members::RemoteMember {
                        leaf_index: member.index.u32(),
                        device_id,
                        username,
                        server_id,
                    });
                } else {
                    return Err(StoreError::Inconsistent("member leaf names no user".into()));
                }
            }
        }
        members::replace(tx, &group_id, &remote)?;
        paused::replace(tx, &group_id, &self.paused_set()?, self.committed_at)?;
        // A leaf that left the tree needs no more server Removes.
        tx.execute(
            "DELETE FROM pi_removes WHERE group_id = ?1
               AND device_id NOT IN (SELECT device_id FROM mls_members WHERE group_id = ?1)",
            params![group_id],
        )?;
        if self.kind == GroupKind::System {
            // group-membership: Automatic add of new users: a member is never
            // announced again.
            tx.execute(
                "UPDATE devices SET was_member = 1
                 WHERE was_member = 0 AND device_id IN
                     (SELECT device_id FROM mls_members WHERE group_id = ?1)",
                params![group_id],
            )?;
        }
        Ok(())
    }

    /// The MLS group id.
    pub fn group_id(&self) -> &[u8] {
        self.group.group_id().as_slice()
    }

    /// The current epoch.
    pub fn epoch(&self) -> u64 {
        self.group.group_context().epoch().as_u64()
    }

    /// Position of the server in `external_senders`.
    pub fn pi_sender_index(&self) -> u32 {
        self.pi_sender_index
    }

    /// System lobby, named group or DM.
    pub fn kind(&self) -> &GroupKind {
        &self.kind
    }

    /// The OpenMLS public group (read only).
    pub fn public_group(&self) -> &PublicGroup {
        &self.group
    }

    /// The group's `0xF0A1` admin set as stored in its context, if any (a DM
    /// has none).
    pub fn admin_set(&self) -> Option<Vec<u8>> {
        self.group
            .group_context()
            .extensions()
            .unknown(ADMIN_EXTENSION_TYPE)
            .map(|ext| ext.0.clone())
    }

    /// Whether `user_id` is a group-admin here: in this group's own `0xF0A1`
    /// set (admin-roles: Group admin set in the group context). Never true in
    /// a DM.
    pub fn is_group_admin(&self, user_id: &str) -> bool {
        !self.kind.is_dm() && is_group_admin(self.admin_set().as_deref(), user_id)
    }

    /// The member devices of the main group and their leaves, as last saved.
    pub fn main_members(conn: &Connection) -> Result<Vec<MemberDevice>, StoreError> {
        match main_row(conn)? {
            Some(row) => Self::members(conn, &row.group_id),
            None => Ok(Vec::new()),
        }
    }

    /// The member devices of `group_id` and their leaves, as last saved.
    pub fn members(conn: &Connection, group_id: &[u8]) -> Result<Vec<MemberDevice>, StoreError> {
        let mut stmt = conn.prepare(
            "SELECT m.leaf_index, m.device_id, d.username FROM mls_members m
             JOIN devices d ON d.device_id = m.device_id
             WHERE m.group_id = ?1 ORDER BY m.leaf_index",
        )?;
        let rows = stmt.query_map(params![group_id], |row| {
            Ok((
                row.get::<_, u32>(0)?,
                row.get::<_, Vec<u8>>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut members = Vec::new();
        for row in rows {
            let (leaf_index, device_id, username) = row?;
            members.push(MemberDevice {
                username,
                device_id: records::device_id_from(&device_id)
                    .ok_or_else(|| StoreError::Inconsistent("bad member device id".into()))?,
                leaf_index,
            });
        }
        Ok(members)
    }

    /// Checks a `COMMIT` envelope's MLS message from the authenticated device
    /// `caller` (group-membership: Server validates handshakes without group
    /// secrets; Commit authority) and, if it passes, merges it into this
    /// in-memory state. Persist it with [`GroupState::save`], or drop the state
    /// if anything else makes the envelope fail.
    ///
    /// Checks, in order: it parses as a `PublicMessage` commit for this group
    /// (else `Malformed`); it is for the current epoch (else `StaleEpoch`);
    /// OpenMLS verifies the signature against the sender's leaf and validates
    /// the commit (a bad signature is a `PolicyViolation`, anything else
    /// `Malformed`); the sender leaf is `caller`'s leaf; every added leaf
    /// carries a certificate of a registered, non-revoked device that verifies
    /// against its user's identity key and names the leaf's signature key; the
    /// committer's new path leaf and any Update keep their device's
    /// certificate and key; and `protocol::group_membership`'s commit
    /// authority rule holds, with the paused list rule before it (device-pause:
    /// Paused list in the group context). Membership tags cannot be checked
    /// without group secrets (core-wire-protocol design D5). An external commit has
    /// its own rule instead (self-rejoin: Who may rejoin).
    pub fn check_commit(
        &mut self,
        conn: &Connection,
        caller: &Caller,
        ctx: &CommitContext<'_>,
        mls_message: &[u8],
    ) -> Result<Result<AcceptedCommit, HandshakeRejection>, StoreError> {
        let from_epoch = self.epoch();
        let (staged, authenticated_data) =
            match self.process(conn, caller, mls_message, ContentType::Commit)? {
                Ok(Processed::Commit(staged, authenticated_data)) => (staged, authenticated_data),
                Ok(Processed::ExternalCommit(staged)) => {
                    return self.accept_external_commit(conn, ctx, caller, *staged);
                }
                Ok(Processed::Proposal(_)) => return Ok(Err(malformed("not a commit"))),
                Err(rejection) => return Ok(Err(rejection)),
            };
        let CommitContext {
            server_id, referee, ..
        } = *ctx;
        let was_ready = self.pause_ready();
        let committer_leaf = match self.leaf_of(conn, &caller.device_id)? {
            Some(leaf) => leaf,
            None => return Ok(Err(policy("the sender is not a group member"))),
        };
        let committer = MemberDevice {
            username: caller.username.clone(),
            device_id: caller.device_id,
            leaf_index: committer_leaf,
        };
        let mut review = match self.review_commit(conn, caller, server_id, &staged)? {
            Ok(review) => review,
            Err(rejection) => return Ok(Err(rejection)),
        };

        let mut members = Vec::new();
        for added in &review.added {
            if self.leaf_of(conn, &added.device_id)?.is_some() {
                members.push(added.device_id);
            }
        }
        // admin-roles: the committer is an admin of this group exactly when its
        // user is in the group's own 0xF0A1 set, as the epoch it commits from
        // has it; the owner-admin is no admin of a group it is not in the set of.
        // service-accounts: a service device is never an admin anywhere.
        // hidden-game-groups: Hidden game group commit authority follows its
        // parent, by the parent's current admin set or DM pair.
        let parent = match &self.kind {
            GroupKind::Game {
                parent_group_id, ..
            } => Some(game_parent(
                conn,
                parent_group_id,
                server_id,
                &caller.user_id,
                referee,
            )?),
            _ => None,
        };
        let is_admin = parent.as_ref().map_or_else(
            || self.is_group_admin(&caller.user_id),
            |(_, parent_admin)| *parent_admin,
        );
        let rule = Committer {
            user: &caller.user_id,
            is_admin: !caller.is_service && is_admin,
            leaf_index: committer_leaf,
        };
        let is_dm = match &parent {
            Some((parent, _)) => matches!(parent.rule, ParentRule::Dm { .. }),
            None => self.kind.is_dm(),
        };
        let pauses = match self.check_paused_list(conn, ctx, &rule, is_dm, &staged, &mut review)? {
            Ok(pauses) => pauses,
            Err(rejection) => return Ok(Err(rejection)),
        };
        let is_member = |device_id: &DeviceId| members.contains(device_id);
        let decided = match &parent {
            Some((parent, _)) => decide_game_commit(parent, &rule, &review.proposals, is_member),
            None => {
                let newcomer = staged
                    .add_proposals()
                    .next()
                    .and_then(|add| leaf_credential(add.add_proposal().key_package().leaf_node()));
                let invited = self.invited(server_id, &authenticated_data, newcomer.as_ref())?;
                decide_commit(
                    &self.kind,
                    server_id,
                    &rule,
                    &review.proposals,
                    invited.as_ref(),
                    is_member,
                )
            }
        };
        if let Err(rejection) = decided {
            return Ok(Err(rejection));
        }
        if let Err(rejection) = self.check_admin_set(conn, &staged, &review)? {
            return Ok(Err(rejection));
        }
        if let Err(rejection) = self.check_inviter_list(&staged) {
            return Ok(Err(rejection));
        }

        self.group
            .merge_commit(&self.storage, *staged)
            .map_err(|e| StoreError::Inconsistent(format!("merging an accepted commit: {e:?}")))?;
        self.committed_at = Some(ctx.now);

        // Find where the added devices landed.
        let mut added = Vec::new();
        let mut peer_added = Vec::new();
        for leaf_added in review.added {
            let leaf = self
                .group
                .members()
                .find(|m| {
                    certificate::from_credential(&m.credential)
                        .as_ref()
                        .and_then(claimed_device_id)
                        == Some(leaf_added.device_id)
                })
                .map(|m| m.index.u32())
                .ok_or_else(|| StoreError::Inconsistent("added device has no leaf".into()))?;
            // server-federation (D12): a @peer member's leaf names another
            // server; the home forwards to that server instead of queuing locally.
            if leaf_added.server_id != server_id {
                peer_added.push(leaf_added.device_id);
            }
            added.push(MemberDevice {
                username: leaf_added.username,
                device_id: leaf_added.device_id,
                leaf_index: leaf,
            });
        }
        Ok(Ok(AcceptedCommit {
            from_epoch,
            epoch: self.epoch(),
            committer,
            added,
            removed: review.removed,
            peer_added,
            paused: pauses.paused,
            marked: pauses.marked,
            rejoined: false,
            owes_group_info: was_ready && self.pause_ready(),
        }))
    }

    /// Checks a member's `PROPOSAL` envelope MLS message from the
    /// authenticated device `caller` and adds it to the server's proposal store, so
    /// a later commit can include it by reference (core-wire-protocol design
    /// D5: the server keeps its own proposal store). Same parsing, epoch and sender
    /// checks as [`GroupState::check_commit`]; commit authority applies only
    /// when it is committed. Persist with [`GroupState::save`].
    pub fn check_proposal(
        &mut self,
        conn: &Connection,
        caller: &Caller,
        mls_message: &[u8],
    ) -> Result<Result<(), HandshakeRejection>, StoreError> {
        match self.process(conn, caller, mls_message, ContentType::Proposal)? {
            Ok(Processed::Proposal(proposal)) => {
                self.group
                    .add_proposal(&self.storage, *proposal)
                    .map_err(storage_error("add proposal"))?;
                Ok(Ok(()))
            }
            Ok(_) => Ok(Err(malformed("not a proposal"))),
            Err(rejection) => Ok(Err(rejection)),
        }
    }

    /// Issues the server's MLS external Remove proposal for the member at `leaf`
    /// in the current epoch, signed with the server's external sender key, and
    /// adds it to the server's own proposal store so a member's commit can include
    /// it by reference (group-membership: Inactive devices are kept out;
    /// core-wire-protocol design D5). Returns the TLS-serialized `MLSMessage`
    /// (a `PublicMessage`) for the `PROPOSAL` envelope. Persist with
    /// [`GroupState::save`].
    pub fn issue_external_remove(
        &mut self,
        leaf: u32,
        keys: &ServerKeys,
    ) -> Result<Vec<u8>, StoreError> {
        let inconsistent = |what: &str, e: &dyn std::fmt::Debug| {
            StoreError::Inconsistent(format!("issuing an external Remove ({what}): {e:?}"))
        };
        let signer = ServerSigner(keys.external_sender_key());
        let message = ExternalProposal::new_remove::<OpenMlsRustCrypto>(
            LeafNodeIndex::new(leaf),
            self.group.group_id().clone(),
            self.group.group_context().epoch(),
            &signer,
            SenderExtensionIndex::new(self.pi_sender_index),
        )
        .map_err(|e| inconsistent("sign", &e))?;
        let bytes = message
            .tls_serialize_detached()
            .map_err(|e| inconsistent("serialize", &e))?;
        // Run it through the server's own PublicGroup, as for a member's proposal.
        let protocol_message = MlsMessageIn::tls_deserialize_exact(bytes.as_slice())
            .map_err(|e| inconsistent("parse", &e))?
            .try_into_protocol_message()
            .map_err(|e| inconsistent("protocol message", &e))?;
        let processed = self
            .group
            .process_message(&self.crypto, protocol_message)
            .map_err(|e| inconsistent("process", &e))?;
        match processed.into_content() {
            ProcessedMessageContent::ProposalMessage(proposal) => self
                .group
                .add_proposal(&self.storage, *proposal)
                .map_err(storage_error("add external proposal"))?,
            _ => return Err(inconsistent("content", &"not a proposal")),
        }
        Ok(bytes)
    }

    /// The leaf of `device_id`, if it is a member.
    pub fn leaf_of(
        &self,
        conn: &Connection,
        device_id: &DeviceId,
    ) -> Result<Option<u32>, StoreError> {
        Ok(conn
            .query_row(
                "SELECT leaf_index FROM mls_members WHERE group_id = ?1 AND device_id = ?2",
                params![self.group_id(), device_id.as_slice()],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// The member device at `leaf`, as last saved.
    fn member_at(&self, conn: &Connection, leaf: u32) -> Result<Option<MemberDevice>, StoreError> {
        let row: Option<(Vec<u8>, String)> = conn
            .query_row(
                "SELECT m.device_id, d.username FROM mls_members m
                 JOIN devices d ON d.device_id = m.device_id
                 WHERE m.group_id = ?1 AND m.leaf_index = ?2",
                params![self.group_id(), leaf],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        row.map(|(device_id, username)| {
            Ok(MemberDevice {
                username,
                device_id: records::device_id_from(&device_id)
                    .ok_or_else(|| StoreError::Inconsistent("bad member device id".into()))?,
                leaf_index: leaf,
            })
        })
        .transpose()
    }

    /// Parses and processes one handshake message from `caller`.
    fn process(
        &self,
        conn: &Connection,
        caller: &Caller,
        mls_message: &[u8],
        expected: ContentType,
    ) -> Result<Result<Processed, HandshakeRejection>, StoreError> {
        let Some(message) = parse_exact::<MlsMessageIn>(mls_message) else {
            return Ok(Err(malformed("the MLS message does not parse")));
        };
        let Ok(message) = message.try_into_protocol_message() else {
            return Ok(Err(malformed("not an MLS PublicMessage")));
        };
        let ProtocolMessage::PublicMessage(public) = &message else {
            return Ok(Err(malformed("handshakes must be PublicMessages")));
        };
        let external = is_external_commit(public);
        if message.group_id() != self.group.group_id() {
            return Ok(Err(malformed("the message is for another group")));
        }
        if message.content_type() != expected {
            return Ok(Err(malformed(
                "the content type does not match the envelope",
            )));
        }
        let sent = message.epoch().as_u64();
        if sent != self.epoch() {
            return Ok(Err(HandshakeRejection::StaleEpoch {
                sent,
                current: self.epoch(),
            }));
        }
        let own_leaf = self.leaf_of(conn, &caller.device_id)?;
        if own_leaf.is_none() && !external {
            return Ok(Err(policy("the sender is not a group member")));
        }
        let processed = match self.group.process_message(&self.crypto, message) {
            Ok(processed) => processed,
            Err(PublicProcessMessageError::ValidationError(ValidationError::InvalidSignature)) => {
                return Ok(Err(policy(
                    "the signature does not verify against the sender's leaf",
                )));
            }
            // self-rejoin: Who may rejoin. What OpenMLS refuses in an external
            // commit (a second Remove, a missing capability) breaks that rule.
            Err(error) if external => {
                return Ok(Err(policy(format!("external commit refused: {error}"))));
            }
            Err(error) => return Ok(Err(malformed(format!("rejected by MLS: {error}")))),
        };
        match processed.sender() {
            Sender::Member(leaf) if Some(leaf.u32()) == own_leaf => {}
            Sender::NewMemberCommit if external => {}
            Sender::Member(_) => {
                return Ok(Err(policy(
                    "the sender leaf is not the authenticated device's leaf",
                )));
            }
            _ => return Ok(Err(policy("the sender is not a member"))),
        }
        let authenticated_data = processed.aad().to_vec();
        Ok(Ok(match processed.into_content() {
            ProcessedMessageContent::StagedCommitMessage(staged) if external => {
                Processed::ExternalCommit(staged)
            }
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                Processed::Commit(staged, authenticated_data)
            }
            ProcessedMessageContent::ProposalMessage(proposal) => Processed::Proposal(proposal),
            _ => return Ok(Err(malformed("unexpected MLS content"))),
        }))
    }

    /// Reads every proposal of a staged commit against the current tree and
    /// checks the certificates in new or changed leaves.
    fn review_commit(
        &self,
        conn: &Connection,
        caller: &Caller,
        server_id: &str,
        staged: &StagedCommit,
    ) -> Result<Result<Review, HandshakeRejection>, StoreError> {
        let committer_device = records::device(conn, &caller.device_id)?
            .ok_or_else(|| StoreError::Inconsistent("caller's device is missing".into()))?;
        if let Some(leaf) = staged.update_path_leaf_node()
            && !leaf_is_device(
                leaf.credential(),
                leaf.signature_key().as_slice(),
                &committer_device,
            )
        {
            return Ok(Err(policy(
                "the committer's new leaf changes its certificate or key",
            )));
        }

        let mut review = Review::default();
        for queued in staged.queued_proposals() {
            let sender = match queued.sender() {
                Sender::Member(leaf) => ProposalSender::Member {
                    leaf_index: leaf.u32(),
                },
                Sender::External(index)
                    if *index == SenderExtensionIndex::new(self.pi_sender_index) =>
                {
                    ProposalSender::Server
                }
                _ => ProposalSender::Other,
            };
            let kind = match queued.proposal() {
                Proposal::Add(add) => {
                    let leaf = add.key_package().leaf_node();
                    match self.check_added_leaf(conn, server_id, leaf)? {
                        Ok(added) => {
                            // server-federation: a @peer member carries its own
                            // server_id, so the commit-authority user id uses the
                            // leaf's server_id, not this server's.
                            let user_id = format!("{}@{}", added.username, added.server_id);
                            let device_id = added.device_id;
                            let class = added.class;
                            review.added.push(added);
                            ReviewedKind::Add {
                                user_id,
                                device_id,
                                class,
                            }
                        }
                        Err(rejection) => return Ok(Err(rejection)),
                    }
                }
                Proposal::Remove(remove) => {
                    match self.removed_member(conn, server_id, remove.removed())? {
                        Ok((member, user_id)) => {
                            let device_id = member.device_id;
                            review.removed.push(member);
                            ReviewedKind::Remove { user_id, device_id }
                        }
                        Err(rejection) => return Ok(Err(rejection)),
                    }
                }
                Proposal::SelfRemove => {
                    let ProposalSender::Member { leaf_index } = sender else {
                        return Ok(Err(malformed("SelfRemove from a non-member")));
                    };
                    match self.removed_member(conn, server_id, LeafNodeIndex::new(leaf_index))? {
                        Ok((member, user_id)) => {
                            let device_id = member.device_id;
                            review.removed.push(member);
                            ReviewedKind::Remove { user_id, device_id }
                        }
                        Err(rejection) => return Ok(Err(rejection)),
                    }
                }
                Proposal::Update(update) => {
                    let ProposalSender::Member { leaf_index } = sender else {
                        return Ok(Err(malformed("Update from a non-member")));
                    };
                    let Some(member) = self.member_at(conn, leaf_index)? else {
                        return Ok(Err(malformed("Update from an unknown leaf")));
                    };
                    let device = records::device(conn, &member.device_id)?.ok_or_else(|| {
                        StoreError::Inconsistent("member device is missing".into())
                    })?;
                    let leaf = update.leaf_node();
                    if !leaf_is_device(leaf.credential(), leaf.signature_key().as_slice(), &device)
                    {
                        return Ok(Err(policy("an Update changes a leaf's certificate or key")));
                    }
                    ReviewedKind::Update
                }
                other => ReviewedKind::Other(u16::from(other.proposal_type())),
            };
            review.proposals.push(ReviewedProposal { sender, kind });
        }
        Ok(Ok(review))
    }

    /// The member an Add's leaf is for, if its certificate checks out
    /// (group-membership: Device-level membership; the server checks it too, so it
    /// never sequences an Add honest members would reject for it). A leaf whose
    /// certificate names another server's id is a @peer member (server-federation
    /// D11): it is checked against that peer user's vouched identity key, not a
    /// local device row.
    fn check_added_leaf(
        &self,
        conn: &Connection,
        server_id: &str,
        leaf: &LeafNode,
    ) -> Result<Result<AddedLeaf, HandshakeRejection>, StoreError> {
        let Some(signed) = certificate::from_credential(leaf.credential()) else {
            return Ok(Err(policy("an added leaf carries no device certificate")));
        };
        let Some(device_id) = claimed_device_id(&signed) else {
            return Ok(Err(policy("an added leaf's certificate does not decode")));
        };
        if let Some((username, claimed_server)) = claimed_user(&signed)
            && claimed_server != server_id
        {
            return self.check_peer_added_leaf(
                conn,
                &signed,
                leaf,
                username,
                claimed_server,
                device_id,
            );
        }
        let Some(device) = records::device(conn, &device_id)? else {
            return Ok(Err(policy("an added device is not registered")));
        };
        if let Err(rejection) = self.check_group_kind_extension(leaf) {
            return Ok(Err(rejection));
        }
        if device.revoked {
            return Ok(Err(policy("an added device is revoked")));
        }
        let account = records::account(conn, &device.username)?
            .ok_or_else(|| StoreError::Inconsistent("device without an account".into()))?;
        match certificate::verify(&signed, &account.identity_public_key) {
            Ok(cert)
                if cert.username == device.username
                    && cert.server_id == server_id
                    && cert.mls_signature_public_key == leaf.signature_key().as_slice() => {}
            _ => {
                return Ok(Err(policy(
                    "an added leaf's certificate does not check out",
                )));
            }
        }
        Ok(Ok(AddedLeaf {
            username: device.username,
            server_id: server_id.to_owned(),
            device_id,
            class: account.class,
        }))
    }

    /// A @peer member's Add (server-federation D11): the home verifies the leaf
    /// certificate against the @peer user's identity key, pinned from that peer's
    /// vouch (trust on first use), never a local device row. A leaf whose
    /// `server_id` the home holds no vouched identity for is refused, so a peer
    /// can place leaves only for its own users; a compromised peer cannot forge
    /// another server's member.
    fn check_peer_added_leaf(
        &self,
        conn: &Connection,
        signed: &pb::SignedDeviceCertificate,
        leaf: &LeafNode,
        username: String,
        peer_server_id: String,
        device_id: DeviceId,
    ) -> Result<Result<AddedLeaf, HandshakeRejection>, StoreError> {
        let Some((identity_key, class)) =
            identities::identity_with_class(conn, &username, &peer_server_id)?
        else {
            return Ok(Err(policy("an added @peer leaf has no vouched identity")));
        };
        if let Err(rejection) = self.check_group_kind_extension(leaf) {
            return Ok(Err(rejection));
        }
        match certificate::verify(signed, &identity_key) {
            Ok(cert)
                if cert.username == username
                    && cert.server_id == peer_server_id
                    && cert.mls_signature_public_key == leaf.signature_key().as_slice() => {}
            _ => {
                return Ok(Err(policy(
                    "an added @peer leaf's certificate does not check out",
                )));
            }
        }
        Ok(Ok(AddedLeaf {
            username,
            server_id: peer_server_id,
            device_id,
            class,
        }))
    }

    /// The admin-set gate (admin-roles: Group admin set in the group context;
    /// Admin sets reach only version 6 apps): outside a DM the group context a
    /// commit leaves must hold a parsable, non-empty `0xF0A1`, and if it holds
    /// more than one admin every leaf the commit leaves must list `0xF0A6`, in
    /// its own capabilities or its device's last-resort KeyPackage.
    fn check_admin_set(
        &self,
        conn: &Connection,
        staged: &StagedCommit,
        review: &Review,
    ) -> Result<Result<(), HandshakeRejection>, StoreError> {
        if self.kind.is_dm() {
            return Ok(Ok(()));
        }
        let Some(set) = staged
            .group_context()
            .extensions()
            .unknown(ADMIN_EXTENSION_TYPE)
            .map(|ext| ext.0.clone())
        else {
            return Ok(Err(policy("the commit drops the admin set 0xF0A1")));
        };
        let needs_capable = protocol::group_membership::parse_admin_set(&set)
            .map(|admins| admins.len() > 1)
            .unwrap_or(false);
        let capable = needs_capable && self.every_leaf_capable(conn, staged, review)?;
        Ok(check_admin_set_gate(&set, capable || !needs_capable)
            .map_err(|error| policy(error.to_string())))
    }

    /// The inviter list the commit leaves parses, and only the lobby carries one
    /// (invite-proof: The lobby names who may invite). That every leaf supports
    /// it, OpenMLS checks through the required capabilities.
    fn check_inviter_list(&self, staged: &StagedCommit) -> Result<(), HandshakeRejection> {
        let Some(list) = staged
            .group_context()
            .extensions()
            .unknown(INVITER_LIST_EXTENSION_TYPE)
        else {
            return Ok(());
        };
        if self.kind != GroupKind::System {
            return Err(policy("only the lobby carries an inviter list"));
        }
        InviterList::parse(&list.0)
            .map(|_| ())
            .map_err(|error| policy(format!("the inviter list 0xF0AC is invalid: {error}")))
    }

    /// Whether every leaf the staged commit leaves lists `0xF0A6`: the current
    /// leaves it does not remove (the committer's as its new path leaf has
    /// it) and the leaves it adds.
    fn every_leaf_capable(
        &self,
        conn: &Connection,
        staged: &StagedCommit,
        review: &Review,
    ) -> Result<bool, StoreError> {
        let removed: Vec<u32> = review.removed.iter().map(|m| m.leaf_index).collect();
        for member in self.group.members() {
            let index = member.index.u32();
            if removed.contains(&index) {
                continue;
            }
            let Some(leaf) = self.group.leaf(member.index) else {
                continue;
            };
            let path_leaf = staged
                .update_path_leaf_node()
                .filter(|path| path.signature_key() == leaf.signature_key());
            if !leaf_admin_set_capable(conn, path_leaf.unwrap_or(leaf))?
                && !leaf_admin_set_capable(conn, leaf)?
            {
                return Ok(false);
            }
        }
        for queued in staged.queued_proposals() {
            if let Proposal::Add(add) = queued.proposal()
                && !leaf_admin_set_capable(conn, add.key_package().leaf_node())?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Rejects an added leaf that does not list the capability extension its
    /// group kind requires ([`check_kind_extension`]).
    fn check_group_kind_extension(&self, leaf: &LeafNode) -> Result<(), HandshakeRejection> {
        let extensions: Vec<u16> = leaf
            .capabilities()
            .extensions()
            .iter()
            .map(|extension| u16::from(*extension))
            .collect();
        check_kind_extension(&self.kind, &extensions)
    }

    /// The member at a removed leaf and its user id.
    fn removed_member(
        &self,
        conn: &Connection,
        server_id: &str,
        leaf: LeafNodeIndex,
    ) -> Result<Result<(MemberDevice, String), HandshakeRejection>, StoreError> {
        match self.member_at(conn, leaf.u32())? {
            Some(member) => {
                let user_id = format!("{}@{server_id}", member.username);
                Ok(Ok((member, user_id)))
            }
            // server-federation: a `@peer` leaf is recorded in
            // `federation_members`, with the user's own server.
            None => match members::at_leaf(conn, self.group_id(), leaf.u32())? {
                Some(remote) => {
                    let user_id = format!("{}@{}", remote.username, remote.server_id);
                    Ok(Ok((
                        MemberDevice {
                            username: remote.username,
                            device_id: remote.device_id,
                            leaf_index: remote.leaf_index,
                        },
                        user_id,
                    )))
                }
                None => Ok(Err(malformed("a Remove names an empty leaf"))),
            },
        }
    }
}

/// What processing a handshake produced.
enum Processed {
    /// A member's commit and its authenticated data.
    Commit(Box<StagedCommit>, Vec<u8>),
    /// A device's commit that brings its own new leaf. OpenMLS checked its
    /// signature and shape, but not whether the device may join.
    ExternalCommit(Box<StagedCommit>),
    Proposal(Box<QueuedProposal>),
}

/// Whether `message` is an external commit: a commit whose sender is not a
/// member (self-rejoin: Who may rejoin).
pub(crate) fn is_external_commit(message: &PublicMessageIn) -> bool {
    message.content_type() == ContentType::Commit && *message.sender() == Sender::NewMemberCommit
}

/// Whether `leaf` lists the admin-set marker `0xF0A6`, in its own capabilities
/// or, for a local device, in the device's last-resort KeyPackage (a version 6
/// core re-uploads once after upgrade, before its leaves are refreshed).
fn leaf_admin_set_capable(conn: &Connection, leaf: &LeafNode) -> Result<bool, StoreError> {
    if leaf
        .capabilities()
        .extensions()
        .iter()
        .any(|extension| u16::from(*extension) == ADMIN_SET_EXTENSION_TYPE)
    {
        return Ok(true);
    }
    let Some(device_id) = certificate::from_credential(leaf.credential())
        .as_ref()
        .and_then(claimed_device_id)
    else {
        return Ok(false);
    };
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM key_packages
                        WHERE device_id = ?1 AND last_resort = 1 AND admin_set_capable = 1)",
        params![device_id.as_slice()],
        |row| row.get(0),
    )?)
}

#[derive(Default)]
struct Review {
    proposals: Vec<ReviewedProposal>,
    added: Vec<AddedLeaf>,
    removed: Vec<MemberDevice>,
}

/// A member an Add's leaf is for, local or @peer (server-federation): its
/// username, the server that owns it (this server's id for a local member, a
/// peer's for a @peer member), and the device id its leaf certificate names.
struct AddedLeaf {
    username: String,
    server_id: String,
    device_id: DeviceId,
    class: AccountClass,
}

/// Whether a leaf carries exactly `device`'s registered certificate and its
/// MLS signature key.
fn leaf_is_device(credential: &Credential, signature_key: &[u8], device: &DeviceRow) -> bool {
    certificate::from_credential(credential).is_some_and(|signed| {
        signed.certificate == device.certificate && signed.signature == device.certificate_signature
    }) && signature_key == device.mls_signature_public_key.as_slice()
        && !device.revoked
}

/// The server's external sender key as an OpenMLS signer.
struct ServerSigner<'a>(&'a ed25519_dalek::SigningKey);

impl Signer for ServerSigner<'_> {
    fn sign(&self, payload: &[u8]) -> Result<Vec<u8>, SignerError> {
        use ed25519_dalek::Signer as _;
        Ok(self.0.sign(payload).to_bytes().to_vec())
    }

    fn signature_scheme(&self) -> SignatureScheme {
        SignatureScheme::ED25519
    }
}

fn sorted(a: String, b: String) -> (String, String) {
    if a <= b { (a, b) } else { (b, a) }
}

type RawRow = (
    Vec<u8>,
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<i64>,
    Option<Vec<u8>>,
);

fn finish_row(
    (group_id, kind, epoch, user_a, user_b, closed_at, parent): RawRow,
) -> Result<GroupRow, StoreError> {
    let kind = match (kind.as_str(), user_a, user_b, parent) {
        ("system", None, None, None) => GroupKind::System,
        ("channels", None, None, None) => GroupKind::Channels,
        ("named", None, None, None) => GroupKind::Named {
            closed_at: closed_at.map(crate::runtime::clock::from_unix_millis),
        },
        ("named", None, None, Some(parent_group_id)) => GroupKind::Game {
            parent_group_id,
            closed_at: closed_at.map(crate::runtime::clock::from_unix_millis),
        },
        ("dm", Some(a), Some(b), None) => GroupKind::Dm {
            users: (a, b),
            closed_at: closed_at.map(crate::runtime::clock::from_unix_millis),
        },
        _ => return Err(StoreError::Inconsistent("bad mls_groups row".into())),
    };
    Ok(GroupRow {
        group_id,
        epoch: u64::try_from(epoch).unwrap_or(0),
        kind,
    })
}

const ROW_COLUMNS: &str = "group_id, kind, epoch, dm_user_a, dm_user_b, closed_at, parent_group_id";

fn raw_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<RawRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
    ))
}

/// The usernames of this server's users in `group_id`'s `0xF0A1` admin set
/// (admin-roles: Group admin set in the group context): empty for a DM, a
/// closed or unknown group. Reads the copy [`GroupState::save`] keeps, or the
/// group's state when none is kept yet.
pub fn admin_usernames(
    conn: &Connection,
    group_id: &[u8],
    server_id: &str,
) -> Result<Vec<String>, StoreError> {
    let Some(set) = admin_set_of(conn, group_id)? else {
        return Ok(Vec::new());
    };
    let suffix = format!("@{server_id}");
    Ok(protocol::group_membership::parse_admin_set(&set)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|id| id.strip_suffix(&suffix).map(str::to_owned))
        .collect())
}

/// `group_id`'s `0xF0A1` admin set as its last saved state has it, if the group
/// exists and is open.
fn admin_set_of(conn: &Connection, group_id: &[u8]) -> Result<Option<Vec<u8>>, StoreError> {
    let kept: Option<Option<Vec<u8>>> = conn
        .query_row(
            "SELECT admin_set FROM mls_groups WHERE group_id = ?1",
            params![group_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(match kept {
        None => None,
        Some(Some(set)) => Some(set),
        Some(None) => {
            GroupState::load(conn, group_id)?.map(|state| state.admin_set().unwrap_or_default())
        }
    })
}

/// Whether `user_id` is in `group_id`'s current `0xF0A1` admin set
/// (admin-roles: Group admin set in the group context).
pub fn is_admin_of(conn: &Connection, group_id: &[u8], user_id: &str) -> Result<bool, StoreError> {
    Ok(is_group_admin(
        admin_set_of(conn, group_id)?.as_deref(),
        user_id,
    ))
}

/// The local member devices of `group_id` with their usernames: those with a
/// leaf, then the paused ones (device-pause: A paused device stays a member).
pub fn member_devices(
    conn: &Connection,
    group_id: &[u8],
) -> Result<Vec<(DeviceId, String)>, StoreError> {
    let mut members: Vec<(DeviceId, String)> = GroupState::members(conn, group_id)?
        .into_iter()
        .map(|member| (member.device_id, member.username))
        .collect();
    members.extend(paused::members(conn, group_id)?);
    Ok(members)
}

/// The user ids with a non-revoked member device in `group_id`: its local
/// members, paused ones included (device-pause: A paused device stays a member),
/// and its @peer members.
pub fn member_user_ids(
    conn: &Connection,
    group_id: &[u8],
    server_id: &str,
) -> Result<Vec<String>, StoreError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT d.username FROM mls_members m
         JOIN devices d ON d.device_id = m.device_id
         WHERE m.group_id = ?1 AND d.revoked_at IS NULL
         UNION SELECT username FROM ({PAUSED_MEMBERS}) WHERE group_id = ?1"
    ))?;
    let rows = stmt.query_map(params![group_id], |row| row.get::<_, String>(0))?;
    let mut users = Vec::new();
    for row in rows {
        users.push(format!("{}@{server_id}", row?));
    }
    for member in members::of_group(conn, group_id)? {
        let user = format!("{}@{}", member.username, member.server_id);
        if !users.contains(&user) {
            users.push(user);
        }
    }
    Ok(users)
}

/// The parent of a hidden game group, for its commit decision, and whether
/// `committer` is an admin of it (hidden-game-groups: Hidden game group commit
/// authority follows its parent). A parent that is gone, closed or of a kind
/// that cannot have a game group governs with no admin and no members, so only
/// a member's own-leaf changes and the server's Removes pass.
fn game_parent(
    conn: &Connection,
    parent_group_id: &[u8],
    server_id: &str,
    committer: &str,
    referee: Option<&str>,
) -> Result<(GameParent, bool), StoreError> {
    let referee = referee.map(str::to_owned);
    let none = |referee| {
        (
            GameParent {
                rule: ParentRule::Admin,
                members: Vec::new(),
                referee,
            },
            false,
        )
    };
    let Some(parent) = row(conn, parent_group_id)? else {
        return Ok(none(referee));
    };
    if parent.kind.is_closed() {
        return Ok(none(referee));
    }
    match parent.kind {
        GroupKind::System | GroupKind::Named { .. } | GroupKind::Channels => {
            let set = admin_set_of(conn, parent_group_id)?;
            Ok((
                GameParent {
                    rule: ParentRule::Admin,
                    members: member_user_ids(conn, parent_group_id, server_id)?,
                    referee,
                },
                is_group_admin(set.as_deref(), committer),
            ))
        }
        GroupKind::Dm { users, .. } => {
            let users = (
                format!("{}@{server_id}", users.0),
                format!("{}@{server_id}", users.1),
            );
            Ok((
                GameParent {
                    members: vec![users.0.clone(), users.1.clone()],
                    rule: ParentRule::Dm { users },
                    referee,
                },
                false,
            ))
        }
        GroupKind::Game { .. } => Ok(none(referee)),
    }
}

/// The open hidden game group of `parent_group_id`, if any (hidden-game-groups:
/// Each chat has at most one hidden game group).
pub fn game_group_of(
    conn: &Connection,
    parent_group_id: &[u8],
) -> Result<Option<Vec<u8>>, StoreError> {
    Ok(conn
        .query_row(
            "SELECT group_id FROM mls_groups
             WHERE parent_group_id = ?1 AND closed_at IS NULL",
            params![parent_group_id],
            |row| row.get(0),
        )
        .optional()?)
}

/// The `mls_groups` row of `group_id`.
pub fn row(conn: &Connection, group_id: &[u8]) -> Result<Option<GroupRow>, StoreError> {
    conn.query_row(
        &format!("SELECT {ROW_COLUMNS} FROM mls_groups WHERE group_id = ?1"),
        params![group_id],
        raw_row,
    )
    .optional()?
    .map(finish_row)
    .transpose()
}

/// The tables that hold an open group's state, one or more rows per `group_id`:
/// emptied when the group closes or is re-seeded.
pub(crate) const GROUP_STATE_TABLES: [&str; 6] = [
    "mls_public_state",
    "mls_members",
    "pi_removes",
    "gaps",
    "paused_devices",
    "group_infos",
];

/// admin-recovery: Break-glass re-seed of the system lobby. Drops the lobby's
/// server state entirely — its queued envelopes and their deliveries, the
/// OpenMLS public state, the member rows, the server's pending Removes and the
/// gap notices — and deletes the `mls_groups` row itself, so the recovered
/// admin's next `Admin.CreateGroup` seeds a fresh lobby at epoch 0,
/// unobstructed by the old (now revoked) admin leaf or any stale member leaf.
/// Every member device is marked "never a member" again (`was_member = 0`), so
/// the server re-announces it as waiting (group-membership: Automatic add of
/// new users) and the recovered admin re-adds it with a fresh Welcome. Returns
/// the number of non-revoked member devices that will rejoin, or `None` when
/// there is no system lobby to re-seed (so an `admin-reset` on a server that
/// never created the lobby is a no-op here). Pre-reset lobby history is dropped
/// for the recovered admin, which is the accepted break-glass trade-off;
/// members keep their own local history. Must run inside the reset transaction.
pub fn reseed_system_group(tx: &Transaction<'_>) -> Result<Option<usize>, StoreError> {
    let Some(system) = main_row(tx)? else {
        return Ok(None);
    };
    let group_id = system.group_id;
    // The members whose device is not revoked: these are re-announced as
    // waiting and rejoin with a fresh Welcome (the revoked old admin leaf does
    // not).
    let to_rejoin: usize = tx.query_row(
        &format!(
            "SELECT count(*) FROM (
                 SELECT m.device_id FROM mls_members m JOIN devices d ON d.device_id = m.device_id
                 WHERE m.group_id = ?1 AND d.revoked_at IS NULL
                 UNION SELECT device_id FROM ({PAUSED_MEMBERS}) WHERE group_id = ?1)"
        ),
        params![group_id],
        |row| row.get(0),
    )?;
    // Re-announce every member: its device "waits" for the fresh lobby again.
    // Done before the member rows go.
    tx.execute(
        "UPDATE devices SET was_member = 0 WHERE device_id IN
             (SELECT device_id FROM mls_members WHERE group_id = ?1
              UNION SELECT device_id FROM paused_devices WHERE group_id = ?1)",
        params![group_id],
    )?;
    // Drop the lobby's queued entries and their deliveries, then its public
    // state, member rows, pending server Removes and gap notices. Order keeps
    // the foreign keys satisfied (deliveries before envelopes; the children of
    // `mls_groups` before the row itself).
    tx.execute(
        "DELETE FROM deliveries WHERE server_seq IN
             (SELECT server_seq FROM envelopes WHERE group_id = ?1)",
        params![group_id],
    )?;
    tx.execute(
        "DELETE FROM envelopes WHERE group_id = ?1",
        params![group_id],
    )?;
    for table in GROUP_STATE_TABLES {
        tx.execute(
            &format!("DELETE FROM {table} WHERE group_id = ?1"),
            params![group_id],
        )?;
    }
    tx.execute(
        "DELETE FROM mls_groups WHERE group_id = ?1",
        params![group_id],
    )?;
    Ok(Some(to_rejoin))
}

/// The main group's row, if it was created.
pub fn main_row(conn: &Connection) -> Result<Option<GroupRow>, StoreError> {
    conn.query_row(
        &format!("SELECT {ROW_COLUMNS} FROM mls_groups WHERE kind = 'system'"),
        [],
        raw_row,
    )
    .optional()?
    .map(finish_row)
    .transpose()
}

/// Every open group `device_id` has a leaf in, main group first.
pub fn groups_of(conn: &Connection, device_id: &DeviceId) -> Result<Vec<GroupRow>, StoreError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM mls_groups g
         JOIN mls_members m ON m.group_id = g.group_id
         WHERE m.device_id = ?1 AND g.closed_at IS NULL
         ORDER BY g.kind DESC, g.created_at, g.group_id",
        ROW_COLUMNS
            .split(", ")
            .map(|c| format!("g.{c}"))
            .collect::<Vec<_>>()
            .join(", ")
    ))?;
    let rows = stmt.query_map(params![device_id.as_slice()], raw_row)?;
    let mut groups = Vec::new();
    for row in rows {
        groups.push(finish_row(row?)?);
    }
    Ok(groups)
}

/// Every open group: the system group, then the open named groups and DMs,
/// oldest first.
pub fn open_groups(conn: &Connection) -> Result<Vec<GroupRow>, StoreError> {
    let mut groups: Vec<GroupRow> = main_row(conn)?.into_iter().collect();
    groups.extend(open_of_kind(conn, "named")?);
    groups.extend(open_dms(conn)?);
    Ok(groups)
}

/// [`open_groups`] and the channels group: every group a quiet device is paused
/// in (device-pause: A quiet device is paused).
pub fn open_groups_with_channels(conn: &Connection) -> Result<Vec<GroupRow>, StoreError> {
    let mut groups = open_groups(conn)?;
    groups.extend(open_of_kind(conn, "channels")?);
    Ok(groups)
}

/// Every open named group, oldest first.
pub fn open_named_groups(conn: &Connection) -> Result<Vec<GroupRow>, StoreError> {
    open_of_kind(conn, "named")
}

/// Every open DM, oldest first.
pub fn open_dms(conn: &Connection) -> Result<Vec<GroupRow>, StoreError> {
    open_of_kind(conn, "dm")
}

fn open_of_kind(conn: &Connection, kind: &str) -> Result<Vec<GroupRow>, StoreError> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {ROW_COLUMNS} FROM mls_groups WHERE kind = '{kind}' AND closed_at IS NULL
         ORDER BY created_at, group_id"
    ))?;
    let rows = stmt.query_map([], raw_row)?;
    let mut groups = Vec::new();
    for row in rows {
        groups.push(finish_row(row?)?);
    }
    Ok(groups)
}

/// The open DM between two usernames, if any.
pub fn open_dm_between(
    conn: &Connection,
    a: &str,
    b: &str,
) -> Result<Option<GroupRow>, StoreError> {
    let (a, b) = sorted(a.to_owned(), b.to_owned());
    conn.query_row(
        &format!(
            "SELECT {ROW_COLUMNS} FROM mls_groups
             WHERE kind = 'dm' AND closed_at IS NULL AND dm_user_a = ?1 AND dm_user_b = ?2"
        ),
        params![a, b],
        raw_row,
    )
    .optional()?
    .map(finish_row)
    .transpose()
}
