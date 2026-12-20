//! service-accounts: the server's one service account, the game referee
//! (change `service-class-referee`). The rules the server and the device core
//! share: the account class, the startup reconcile of the host config, the
//! `RegisterService` check, what the server refuses a service account, the
//! offered referee, and how a client decides whether a user may be a referee.

use sha2::{Digest, Sha256};

use crate::group_membership::GroupKind;

/// The length of an Ed25519 identity public key.
pub const IDENTITY_KEY_LEN: usize = 32;

/// An account's class (service-accounts: Clients learn the account class with
/// the identity key). Mirrors `vyajena.v1.AccountClass`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccountClass {
    /// An ordinary user, created by an admin's invite.
    User,
    /// The server's one service account, the game referee.
    Referee,
    /// A class this version does not know: never listed, never a referee.
    Unknown(i32),
}

impl AccountClass {
    /// The class for a `vyajena.v1.AccountClass` wire value. `UNSPECIFIED` (0),
    /// sent by an older server or peer, reads as [`AccountClass::User`].
    pub fn from_wire(value: i32) -> Self {
        match value {
            0 | 1 => Self::User,
            2 => Self::Referee,
            other => Self::Unknown(other),
        }
    }

    /// The `vyajena.v1.AccountClass` wire value.
    pub fn to_wire(self) -> i32 {
        match self {
            Self::User => 1,
            Self::Referee => 2,
            Self::Unknown(other) => other,
        }
    }

    /// The text stored for this class (`service_accounts.class` on the server,
    /// the pinned class on the client).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Referee => "referee",
            Self::Unknown(_) => "unknown",
        }
    }

    /// The class stored as `s`; an unknown text is [`AccountClass::Unknown`].
    pub fn parse(s: &str) -> Self {
        match s {
            "user" => Self::User,
            "referee" => Self::Referee,
            _ => Self::Unknown(-1),
        }
    }

    /// Whether this is a service class (any class but [`AccountClass::User`]).
    pub fn is_service(self) -> bool {
        self != Self::User
    }
}

/// Whether a member of `class` may appear in a people list, picker, DM list,
/// admin user list, presence or game invite picker (service-accounts: Service
/// accounts are never listed). Only users are listed.
pub fn is_listed(class: AccountClass) -> bool {
    class == AccountClass::User
}

/// Whether a pinned class may change to `served` for the same user. Any change
/// is a changed identity (service-accounts: Clients learn the account class
/// with the identity key; Account class travels over federation).
pub fn class_conflict(pinned: AccountClass, served: AccountClass) -> bool {
    pinned != served
}

/// The SHA-256 fingerprint of an identity key, as lowercase hex, for the audit
/// log and the log line (service-accounts: Service account changes are
/// audited). Never the key itself.
pub fn fingerprint(identity_public_key: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(identity_public_key))
}

/// `[referee_account]` from the server's config (service-accounts: Service
/// account is provisioned from host config).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceAccountConfig {
    /// The account's username, the local part of its user id.
    pub username: String,
    /// Its Ed25519 identity public key.
    pub identity_public_key: [u8; IDENTITY_KEY_LEN],
}

/// The service account row the server holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredServiceAccount {
    /// The account's username.
    pub username: String,
    /// The identity public key it was last provisioned with.
    pub identity_public_key: [u8; IDENTITY_KEY_LEN],
    /// Whether it was revoked; a revoked username is never reused.
    pub revoked: bool,
}

/// What the startup reconcile does (service-accounts: Service account is
/// provisioned from host config; Rotating or revoking the service key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reconcile {
    /// Nothing to do.
    Unchanged,
    /// Insert the configured account.
    Provision,
    /// The configured key changed: revoke the account's devices and keep the
    /// new key.
    Rotate {
        /// The key the account had.
        old: [u8; IDENTITY_KEY_LEN],
        /// The configured key.
        new: [u8; IDENTITY_KEY_LEN],
    },
    /// The section is gone: mark the account revoked and revoke its devices.
    Revoke,
}

/// Why the server refuses to start (service-accounts: A server holds at most one
/// service account; device-identity: Usernames are unique across account
/// classes).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReconcileError {
    /// The configured username is an ordinary user's.
    #[error("the service username {0:?} belongs to a user")]
    UsernameIsUser(String),
    /// A non-revoked service account with another username exists.
    #[error(
        "a service account {existing:?} already exists; remove it before naming {configured:?}"
    )]
    SecondAccount {
        /// The account the server holds.
        existing: String,
        /// The account the config names.
        configured: String,
    },
    /// The configured username was revoked earlier; usernames are never reused.
    #[error("the service username {0:?} was revoked and cannot be reused")]
    UsernameRevoked(String),
}

/// Decides what the startup reconcile does with `config` (the
/// `[referee_account]` section, if any) against `stored` (the server's
/// service account row, revoked or not). `username_is_user` says whether the
/// configured username is a row of `users`.
pub fn reconcile(
    config: Option<&ServiceAccountConfig>,
    stored: Option<&StoredServiceAccount>,
    username_is_user: bool,
) -> Result<Reconcile, ReconcileError> {
    let Some(config) = config else {
        return Ok(match stored {
            Some(stored) if !stored.revoked => Reconcile::Revoke,
            _ => Reconcile::Unchanged,
        });
    };
    if username_is_user {
        return Err(ReconcileError::UsernameIsUser(config.username.clone()));
    }
    let Some(stored) = stored else {
        return Ok(Reconcile::Provision);
    };
    if stored.username != config.username {
        if stored.revoked {
            return Ok(Reconcile::Provision);
        }
        return Err(ReconcileError::SecondAccount {
            existing: stored.username.clone(),
            configured: config.username.clone(),
        });
    }
    if stored.revoked {
        return Err(ReconcileError::UsernameRevoked(config.username.clone()));
    }
    if stored.identity_public_key == config.identity_public_key {
        Ok(Reconcile::Unchanged)
    } else {
        Ok(Reconcile::Rotate {
            old: stored.identity_public_key,
            new: config.identity_public_key,
        })
    }
}

/// Why `Devices.RegisterService` is refused (service-accounts: Service device
/// registers without an invite). Every case is `PERMISSION_DENIED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RegisterServiceError {
    /// The server has no non-revoked service account.
    #[error("this server has no service account")]
    NoAccount,
    /// The request's identity key is not the configured one.
    #[error("the identity key is not the service account's")]
    WrongKey,
    /// The certificate names another user id.
    #[error("the certificate does not name the service account")]
    WrongSubject,
}

/// Checks a `RegisterService` request against the server's non-revoked service
/// account `account` (`None` if it has none). `certificate_user` is the user id
/// the certificate names, `server_id` this server's id. The caller verifies the
/// certificate's signature under `identity_public_key` itself.
pub fn check_register_service(
    account: Option<&StoredServiceAccount>,
    identity_public_key: &[u8],
    certificate_user: &str,
    server_id: &str,
) -> Result<(), RegisterServiceError> {
    let account = account
        .filter(|account| !account.revoked)
        .ok_or(RegisterServiceError::NoAccount)?;
    if account.identity_public_key.as_slice() != identity_public_key {
        return Err(RegisterServiceError::WrongKey);
    }
    if certificate_user != format!("{}@{server_id}", account.username) {
        return Err(RegisterServiceError::WrongSubject);
    }
    Ok(())
}

/// An RPC the server refuses for a service account or its device
/// (service-accounts: Server refuses service accounts outside game play).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceRefusedRpc {
    /// `Admin.CreateInvite` for the service username.
    CreateInvite,
    /// `Admin.RemoveUser` of the service account.
    RemoveUser,
    /// `Devices.DeleteAccount` by the service account.
    DeleteAccount,
    /// `Devices.LinkDevice` by the service account.
    LinkDevice,
    /// `Devices.UpdatePushToken` by the service device.
    UpdatePushToken,
    /// Any `Admin` RPC called by the service device.
    Admin,
    /// `Dms.CreateDm` by or naming the service account.
    CreateDm,
}

/// Every RPC the server refuses a service account, for tests and docs.
pub const SERVICE_REFUSED_RPCS: [ServiceRefusedRpc; 7] = [
    ServiceRefusedRpc::CreateInvite,
    ServiceRefusedRpc::RemoveUser,
    ServiceRefusedRpc::DeleteAccount,
    ServiceRefusedRpc::LinkDevice,
    ServiceRefusedRpc::UpdatePushToken,
    ServiceRefusedRpc::Admin,
    ServiceRefusedRpc::CreateDm,
];

/// The message the server answers a refused RPC with, as
/// `FAILED_PRECONDITION`.
pub fn refusal_message(rpc: ServiceRefusedRpc) -> &'static str {
    match rpc {
        ServiceRefusedRpc::CreateInvite => "that username belongs to the service account",
        ServiceRefusedRpc::RemoveUser => "the service account is managed by the host config",
        ServiceRefusedRpc::DeleteAccount => "the service account is managed by the host config",
        ServiceRefusedRpc::LinkDevice => "the service account has one device",
        ServiceRefusedRpc::UpdatePushToken => "the service account takes no push token",
        ServiceRefusedRpc::Admin => "the service account has no admin rights",
        ServiceRefusedRpc::CreateDm => "there are no DMs with the service account",
    }
}

/// Whether a device of class `class` may be added to a group of `kind`, as far
/// as the server can tell (service-accounts: Server refuses service accounts
/// outside game play). The server cannot see the game marker in a named group,
/// so it allows named and game groups and leaves the rest to clients.
pub fn server_allows_add(class: AccountClass, kind: GroupKind) -> bool {
    !class.is_service() || matches!(kind, GroupKind::Named | GroupKind::Game)
}

/// Whether a client may add or keep a device of class `class` in a group:
/// a service device only in a group whose context carries the game marker
/// (service-accounts: Clients add the referee only to game groups).
pub fn client_allows_add(class: AccountClass, has_game_marker: bool) -> bool {
    !class.is_service() || has_game_marker
}

/// The user id's `server_id` part, or `None` if `user` has no `@`.
pub fn server_of(user: &str) -> Option<&str> {
    user.rsplit_once('@').map(|(_, server)| server)
}

/// Why a server refuses to start with its `[game] referee` (service-accounts:
/// The referee lives on its own game server).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OfferedRefereeError {
    /// The config has both `[referee_account]` and `[game] referee`.
    #[error("a server holding the referee's service account offers no referee to its own clients")]
    HoldsServiceAccount,
    /// `[game] referee` names this server.
    #[error("the offered referee {0:?} is on this server; it must be on its own game server")]
    OwnServer(String),
    /// `[game] referee` is not a `<username>@<server_id>` id.
    #[error("the offered referee {0:?} is not a user id")]
    Malformed(String),
}

/// Checks the config's offered referee for a server with id `server_id`
/// (service-accounts: The referee lives on its own game server).
pub fn check_offered_referee(
    server_id: &str,
    holds_service_account: bool,
    offered: Option<&str>,
) -> Result<(), OfferedRefereeError> {
    let Some(offered) = offered else {
        return Ok(());
    };
    if holds_service_account {
        return Err(OfferedRefereeError::HoldsServiceAccount);
    }
    match offered.rsplit_once('@') {
        Some((username, server)) if !username.is_empty() && !server.is_empty() => {
            if server == server_id {
                Err(OfferedRefereeError::OwnServer(offered.to_owned()))
            } else {
                Ok(())
            }
        }
        _ => Err(OfferedRefereeError::Malformed(offered.to_owned())),
    }
}

/// Whether a client may treat `user`, whose pinned class is `class`, as a
/// referee: a referee-class account on another server than the client's own
/// `own_server_id` (service-accounts: Only a service referee can be named
/// referee; The referee lives on its own game server).
pub fn may_be_referee(class: AccountClass, user: &str, own_server_id: &str) -> bool {
    class == AccountClass::Referee && server_of(user).is_some_and(|server| server != own_server_id)
}
