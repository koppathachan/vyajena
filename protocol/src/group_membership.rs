//! group-membership: commit authority and inactivity.
//!
//! [`check_commit_authority`] is the commit authority rule (Commit authority) on
//! plain types. The server and the device core each read a commit with OpenMLS,
//! describe its proposals as [`Proposal`]s and call it, so both sides apply the
//! same rule (server-core design D3).

use std::time::Duration;

use crate::DAY;

/// A member device that has not connected for this long is inactive
/// (Inactive devices are kept out).
pub const INACTIVITY_TIMEOUT: Duration = Duration::from_secs(30 * DAY);

/// A device commits an update of its own leaf once its leaf is this old (Own
/// leaf rotation; open decision #4), so a quiet group still moves its keys forward
/// weekly.
pub const OWN_LEAF_MAX_AGE: Duration = Duration::from_secs(7 * DAY);

/// How often a connected device checks whether its leaf is due, besides on
/// every connect (Own leaf rotation).
pub const ROTATION_CHECK_INTERVAL: Duration = Duration::from_secs(DAY);

/// A due rotation waits a random delay in `[0, ROTATION_MAX_JITTER]` so that
/// devices do not all commit at the same moment (Own leaf rotation).
pub const ROTATION_MAX_JITTER: Duration = Duration::from_secs(60 * 60);

/// How many times the server accepts `Keys.RequestReadd` from one device in any
/// [`READD_REQUEST_WINDOW`] (Re-add after an unusable Welcome): enough for a
/// passing fault, not a commit loop.
pub const MAX_READD_REQUESTS_PER_DAY: usize = 3;

/// The sliding window [`MAX_READD_REQUESTS_PER_DAY`] counts in.
pub const READD_REQUEST_WINDOW: Duration = Duration::from_secs(DAY);

/// The longest `RequestReaddRequest.reason` the server accepts, in bytes; the core
/// cuts its error text to this (at a character boundary).
pub const MAX_READD_REASON_BYTES: usize = 512;

/// `reason` cut to at most [`MAX_READD_REASON_BYTES`] bytes at a character
/// boundary.
pub fn readd_reason(reason: &str) -> &str {
    if reason.len() <= MAX_READD_REASON_BYTES {
        return reason;
    }
    let mut end = MAX_READD_REASON_BYTES;
    while !reason.is_char_boundary(end) {
        end -= 1;
    }
    reason.get(..end).unwrap_or_default()
}

/// Whether a leaf last updated `leaf_age` ago is due for rotation (Own leaf
/// rotation): at [`OWN_LEAF_MAX_AGE`] or older.
pub fn own_leaf_rotation_due(leaf_age: Duration) -> bool {
    leaf_age >= OWN_LEAF_MAX_AGE
}

/// MLS extension type (RFC 9420 private-use range) of the group context
/// extension that names the group's admins (admin-roles: Group admin set in the
/// group context). Its `extension_data` is [`admin_extension_data`]: the admins'
/// user ids `<username>@<server_id>`, sorted and joined by a newline, as UTF-8.
/// A one-admin set is that one id, as before co-admins. Because it is a group
/// context extension, every device lists this type in its leaf
/// `capabilities.extensions` (in each KeyPackage and leaf update), or OpenMLS
/// refuses to add it.
pub const ADMIN_EXTENSION_TYPE: u16 = 0xF0A1;

/// The admin-set capability marker (admin-roles: Admin sets reach only version
/// 6 apps). A version 6 core lists it in the capabilities of every KeyPackage
/// and leaf; it carries no data and never appears in a group context. The
/// server lets a group's [`ADMIN_EXTENSION_TYPE`] hold more than one id only
/// when every leaf lists it.
pub const ADMIN_SET_EXTENSION_TYPE: u16 = 0xF0A6;

/// The `extension_data` of the [`ADMIN_EXTENSION_TYPE`] extension for a set of
/// admin user ids: sorted, duplicates dropped, joined by a newline. One id
/// encodes as exactly its bytes.
pub fn admin_extension_data<S: AsRef<str>>(admins: &[S]) -> Vec<u8> {
    let mut ids: Vec<&str> = admins.iter().map(AsRef::as_ref).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.join("\n").into_bytes()
}

/// Why an [`ADMIN_EXTENSION_TYPE`] value is not an admin set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AdminSetError {
    /// It names no admin.
    #[error("the admin set is empty")]
    Empty,
    /// It is not UTF-8.
    #[error("the admin set is not UTF-8")]
    NotUtf8,
    /// One of its lines is empty.
    #[error("the admin set has an empty id")]
    EmptyId,
    /// An id appears twice.
    #[error("the admin set repeats an id")]
    Duplicate,
    /// The ids are not in sorted order.
    #[error("the admin set is not sorted")]
    Unsorted,
}

/// Parses an [`ADMIN_EXTENSION_TYPE`] value into its admin user ids, in order.
/// Rejects an empty set, an empty id, a duplicate and unsorted input, so every
/// set has exactly one encoding.
pub fn parse_admin_set(data: &[u8]) -> Result<Vec<String>, AdminSetError> {
    if data.is_empty() {
        return Err(AdminSetError::Empty);
    }
    let text = std::str::from_utf8(data).map_err(|_| AdminSetError::NotUtf8)?;
    let ids: Vec<&str> = text.split('\n').collect();
    for pair in ids.windows(2) {
        match pair[0].cmp(pair[1]) {
            std::cmp::Ordering::Less => {}
            std::cmp::Ordering::Equal => return Err(AdminSetError::Duplicate),
            std::cmp::Ordering::Greater => return Err(AdminSetError::Unsorted),
        }
    }
    if ids.iter().any(|id| id.is_empty()) {
        return Err(AdminSetError::EmptyId);
    }
    Ok(ids.into_iter().map(str::to_owned).collect())
}

/// Whether `user` is a group-admin of a group whose [`ADMIN_EXTENSION_TYPE`]
/// value is `data` (admin-roles: Group admin set in the group context). A
/// missing or malformed set makes nobody an admin.
pub fn is_group_admin(data: Option<&[u8]>, user: &str) -> bool {
    data.and_then(|data| parse_admin_set(data).ok())
        .is_some_and(|set| set.iter().any(|admin| admin == user))
}

/// Why a commit's resulting admin set may not reach the group (admin-roles:
/// Admin sets reach only version 6 apps).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AdminSetGateError {
    /// The new admin set does not parse or is empty.
    #[error("the group's admin set 0xF0A1 is invalid: {0}")]
    Invalid(AdminSetError),
    /// The set holds more than one admin while a leaf does not list `0xF0A6`.
    #[error("a member's app does not list the admin-set marker 0xF0A6; it must update first")]
    OldLeaf,
}

/// The admin-set gate over the group as a commit leaves it: its `0xF0A1` value
/// `admin_set` must parse and be non-empty, and if it holds more than one id
/// every leaf must list [`ADMIN_SET_EXTENSION_TYPE`] (`every_leaf_capable`).
pub fn check_admin_set_gate(
    admin_set: &[u8],
    every_leaf_capable: bool,
) -> Result<(), AdminSetGateError> {
    let set = parse_admin_set(admin_set).map_err(AdminSetGateError::Invalid)?;
    if set.len() > 1 && !every_leaf_capable {
        return Err(AdminSetGateError::OldLeaf);
    }
    Ok(())
}

/// MLS extension type of the group context extension that marks a DM and
/// names its two users (direct-messages: Opening a DM, change `dms` design D3).
/// Its `extension_data` is [`dm_extension_data`]. A DM carries no
/// [`ADMIN_EXTENSION_TYPE`] extension. A version 2 core lists this type in the
/// capabilities of every KeyPackage and leaf; a KeyPackage that lists it is
/// DM-capable (direct-messages: Old apps never join a DM).
pub const DM_EXTENSION_TYPE: u16 = 0xF0A2;

/// The `extension_data` of the [`DM_EXTENSION_TYPE`] extension: the two user
/// ids in their textual form, sorted, joined by a newline, as UTF-8. The same
/// for either order of `a` and `b`.
pub fn dm_extension_data(a: &str, b: &str) -> Vec<u8> {
    let (first, second) = if a <= b { (a, b) } else { (b, a) };
    format!("{first}\n{second}").into_bytes()
}

/// The two user ids a [`DM_EXTENSION_TYPE`] extension names, sorted, or `None`
/// if `data` is not exactly two different, non-empty user ids without
/// whitespace, in sorted order, joined by one newline.
pub fn parse_dm_extension(data: &[u8]) -> Option<(String, String)> {
    let text = std::str::from_utf8(data).ok()?;
    let (first, second) = text.split_once('\n')?;
    let valid = |user: &str| !user.is_empty() && !user.chars().any(char::is_whitespace);
    (valid(first) && valid(second) && first < second).then(|| (first.to_owned(), second.to_owned()))
}

/// MLS extension type of the group context extension that marks a named group
/// (multi-group: Named group creation, change `lobby-multi-group` design D3). It
/// travels next to [`ADMIN_EXTENSION_TYPE`] and carries no data worth reading
/// ([`named_extension_data`]). A version 3 core lists this type in the
/// capabilities of every KeyPackage and leaf, so OpenMLS refuses to add an older
/// device to a named group (design D7, spike S1); a KeyPackage that lists it is
/// named-group-capable.
pub const NAMED_EXTENSION_TYPE: u16 = 0xF0A3;

/// The `extension_data` of the [`NAMED_EXTENSION_TYPE`] extension: the fixed
/// marker `b"named"`.
pub fn named_extension_data() -> Vec<u8> {
    b"named".to_vec()
}

/// Whether `data` is the [`NAMED_EXTENSION_TYPE`] marker ([`named_extension_data`]).
pub fn parse_named_extension(data: &[u8]) -> bool {
    data == b"named"
}

/// MLS extension type of the group context extension that marks a game group
/// (game-referee: Game groups are a distinct kind, change `game-referee` design
/// D5). It travels next to [`ADMIN_EXTENSION_TYPE`] and [`NAMED_EXTENSION_TYPE`]:
/// a game group is a named group (so the blind server, which never learns the
/// game marker, applies the named-group commit authority to it) that additionally
/// carries this marker, which only the clients read — so the referee is added to
/// game groups alone and never to a chat group (T1). A current core lists this
/// type in the capabilities of every KeyPackage and leaf; a KeyPackage that lists
/// it is game-capable.
pub const GAME_EXTENSION_TYPE: u16 = 0xF0A4;

/// The `extension_data` of the [`GAME_EXTENSION_TYPE`] extension: the fixed
/// marker `b"game"`.
pub fn game_extension_data() -> Vec<u8> {
    b"game".to_vec()
}

/// Whether `data` is the [`GAME_EXTENSION_TYPE`] marker ([`game_extension_data`]).
pub fn parse_game_extension(data: &[u8]) -> bool {
    data == b"game"
}

/// The game push capability marker (game-push: Game push needs every member's
/// capability, change `referee-game-push` design D5). A current core lists it in
/// the capabilities of every KeyPackage and leaf; it carries no data and never
/// appears in a group context. A device sends `RefereeHello` or `SealedToReferee`
/// into a group only while every leaf lists it.
pub const GAME_PUSH_CAPABILITY: u16 = 0xF0A8;

/// The hidden game group capability marker (hidden-game-groups: Hidden game
/// groups need every member's app, change `service-class-referee`). A current
/// core lists it in the capabilities of every KeyPackage and leaf; it carries no
/// data and never appears in a group context. A device creates a chat's hidden
/// game group, or adds a device to one, only while every leaf of the chat lists
/// it.
pub const HIDDEN_GAME_GROUP_CAPABILITY: u16 = 0xF0A9;

/// MLS extension type of the group context extension that marks the channels
/// group (channels: The channels group, change `channels` design D1, D4). It
/// travels next to [`ADMIN_EXTENSION_TYPE`] and never with [`DM_EXTENSION_TYPE`]
/// or [`NAMED_EXTENSION_TYPE`], so an older core never takes the channels group
/// for a named group. A version 5 core lists this type in the capabilities of
/// every KeyPackage and leaf; a KeyPackage that lists it is channels-capable
/// (channels: Channels reach only version 5 apps).
pub const CHANNELS_EXTENSION_TYPE: u16 = 0xF0A5;

/// The `extension_data` of the [`CHANNELS_EXTENSION_TYPE`] extension: the fixed
/// marker `b"channels"`.
pub fn channels_extension_data() -> Vec<u8> {
    b"channels".to_vec()
}

/// Whether `data` is the [`CHANNELS_EXTENSION_TYPE`] marker
/// ([`channels_extension_data`]).
pub fn parse_channels_extension(data: &[u8]) -> bool {
    data == b"channels"
}

/// MLS extension type of the group context extension that lists the group's
/// paused devices (device-pause: Paused list in the group context, change
/// `quiet-devices-self-rejoin`). Its `extension_data` is a
/// [`PausedSet`](crate::device_pause::PausedSet). A core that lists this type in
/// the capabilities of its KeyPackages and leaves knows pauses and self-rejoins;
/// a group may use either only while every leaf lists it (device-pause: Pause
/// needs every member's app).
pub const PAUSE_EXTENSION_TYPE: u16 = 0xF0AA;

/// The kind of a group the server holds (group-membership: Membership state on
/// the server).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    /// The lobby: the one all-members group the admin created at bootstrap.
    System,
    /// An admin-created group holding a subset of the members.
    Named,
    /// A one-to-one chat.
    Dm,
    /// An admin-created game group: a named group that also carries the game
    /// marker ([`GAME_EXTENSION_TYPE`]). Only clients read the marker; the server
    /// stores it as a named group and applies the named-group commit authority
    /// (game-referee design D5).
    Game,
    /// The one channels group that carries every channel (channels: The channels
    /// group). Governed by the lobby's admin rule.
    Channels,
}

impl GroupKind {
    /// The text the server stores for this kind.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Named => "named",
            Self::Dm => "dm",
            Self::Game => "game",
            Self::Channels => "channels",
        }
    }

    /// Whether this kind is governed by the named-group commit authority rule and
    /// behaves like a named group for membership (the named group and the game
    /// group, which is a named group with the game marker).
    pub fn is_named_like(self) -> bool {
        matches!(self, Self::Named | Self::Game)
    }

    /// The kind stored as `s`, or `None` for an unknown text.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "system" => Some(Self::System),
            "named" => Some(Self::Named),
            "dm" => Some(Self::Dm),
            "game" => Some(Self::Game),
            "channels" => Some(Self::Channels),
            _ => None,
        }
    }

    /// The kind a group context's extensions say: `0xF0A2` makes a DM, else
    /// `0xF0A4` (beside `0xF0A3`) a game group, else `0xF0A3` a named group, else
    /// the system lobby. A game group carries both `0xF0A3` and `0xF0A4`, so the
    /// game marker is checked before the named one. Pass whether each extension
    /// is present. The channels marker ([`CHANNELS_EXTENSION_TYPE`]) is checked
    /// with [`GroupKind::from_extensions_with_channels`].
    pub fn from_extensions(has_dm: bool, has_game: bool, has_named: bool) -> Self {
        Self::from_extensions_with_channels(has_dm, false, has_game, has_named)
    }

    /// [`GroupKind::from_extensions`], with `0xF0A5` making the channels group
    /// (checked after the DM marker and before the others).
    pub fn from_extensions_with_channels(
        has_dm: bool,
        has_channels: bool,
        has_game: bool,
        has_named: bool,
    ) -> Self {
        if has_dm {
            Self::Dm
        } else if has_channels {
            Self::Channels
        } else if has_game {
            Self::Game
        } else if has_named {
            Self::Named
        } else {
            Self::System
        }
    }
}

/// The device that sent a commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Committer<'a> {
    /// The committing device's user id, in its textual form
    /// `<username>@<server_id>`.
    pub user: &'a str,
    /// Whether that user is in the group's admin set (`0xF0A1`), never
    /// whether it is the owner-admin or a server-admin.
    pub is_admin: bool,
    /// The committing device's leaf index in the ratchet tree.
    pub leaf_index: u32,
}

/// Who created a proposal that a commit includes, by value or by reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalSender {
    /// A member, by leaf index. A proposal carried by value in the commit has
    /// the committer as its sender.
    Member {
        /// The proposing member's leaf index.
        leaf_index: u32,
    },
    /// The server, as the group's MLS external sender (its inactivity Removes).
    Server,
    /// Any other external sender or new-member proposal.
    Other,
}

/// What a proposal does, reduced to what the rule needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposalKind<'a> {
    /// Adds a device. `target_user` is the user id in the device certificate of
    /// the added KeyPackage's leaf.
    Add {
        /// User id the added device is certified for.
        target_user: &'a str,
    },
    /// Updates the proposal sender's own leaf.
    Update,
    /// Removes a member device. `target_user` is the user id in the device
    /// certificate of the removed leaf.
    Remove {
        /// User id of the removed device.
        target_user: &'a str,
    },
    /// Removes the leaf of a device the same commit records as paused, whosever
    /// it is. Only for a device that
    /// [`check_paused_change`](crate::device_pause::check_paused_change) returned.
    Pause,
    /// Replaces the group context extensions in a way
    /// [`check_paused_change`](crate::device_pause::check_paused_change) allowed.
    PausedList,
    /// Any other proposal type (PreSharedKey, ReInit, ExternalInit,
    /// GroupContextExtensions, custom ...), by its RFC 9420 code point.
    Other {
        /// The MLS proposal type.
        proposal_type: u16,
    },
}

/// One proposal a commit includes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Proposal<'a> {
    /// Who created it.
    pub sender: ProposalSender,
    /// What it does.
    pub kind: ProposalKind<'a>,
}

/// Why a proposal breaks the commit authority rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Violation {
    /// A non-admin added a device certified for another user; in a DM, for a
    /// user outside the pair.
    AddForAnotherUser,
    /// A non-admin removed another user's device, and the server did not propose it.
    RemoveOfAnotherUser,
    /// A non-admin committed an Update of another member's leaf.
    UpdateOfAnotherLeaf,
    /// A non-admin committed a proposal of a kind only the admin may commit, or
    /// a proposal from an external sender other than the server.
    NotAllowed,
}

/// A commit that breaks the commit authority rule; the server answers it with
/// `REJECTION_REASON_POLICY_VIOLATION`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("proposal {index} breaks commit authority: {violation:?}")]
pub struct CommitAuthorityError {
    /// Position of the first offending proposal in the slice given to
    /// [`check_commit_authority`].
    pub index: usize,
    /// What is wrong with it.
    pub violation: Violation,
}

/// The commit authority rule (Commit authority).
///
/// An admin device may commit any proposals. Any other device may commit only
/// proposals that are each one of:
///
/// - an Update of the committer's own leaf (a commit with no proposals, which
///   only updates the committer's leaf through its path, is always allowed);
/// - an Add of a device certified for the committer's own user;
/// - a Remove of a device of the committer's own user;
/// - a Remove the server issued as external sender, whatever its target;
/// - a pause or another change of the paused list that
///   [`check_paused_change`](crate::device_pause::check_paused_change) allowed.
///
/// Returns the first proposal that breaks the rule. Proposal order does not
/// matter (OpenMLS does not keep it).
pub fn check_commit_authority(
    committer: &Committer<'_>,
    proposals: &[Proposal<'_>],
) -> Result<(), CommitAuthorityError> {
    if committer.is_admin {
        return Ok(());
    }
    for (index, proposal) in proposals.iter().enumerate() {
        if let Some(violation) = member_violation(committer, proposal) {
            return Err(CommitAuthorityError { index, violation });
        }
    }
    Ok(())
}

fn member_violation(committer: &Committer<'_>, proposal: &Proposal<'_>) -> Option<Violation> {
    match (proposal.sender, proposal.kind) {
        (ProposalSender::Server, ProposalKind::Remove { .. }) => None,
        (ProposalSender::Server | ProposalSender::Other, _) => Some(Violation::NotAllowed),
        (ProposalSender::Member { .. }, ProposalKind::Other { .. }) => Some(Violation::NotAllowed),
        (ProposalSender::Member { .. }, ProposalKind::Pause | ProposalKind::PausedList) => None,
        (ProposalSender::Member { leaf_index }, ProposalKind::Update) => {
            (leaf_index != committer.leaf_index).then_some(Violation::UpdateOfAnotherLeaf)
        }
        (ProposalSender::Member { .. }, ProposalKind::Add { target_user }) => {
            (target_user != committer.user).then_some(Violation::AddForAnotherUser)
        }
        (ProposalSender::Member { .. }, ProposalKind::Remove { target_user }) => {
            (target_user != committer.user).then_some(Violation::RemoveOfAnotherUser)
        }
    }
}

/// The named-group commit authority rule (group-membership: Commit authority,
/// change `lobby-multi-group` design D5): the main-group admin rule
/// ([`check_commit_authority`]), applied with the named group's admin.
pub fn check_named_commit_authority(
    committer: &Committer<'_>,
    proposals: &[Proposal<'_>],
) -> Result<(), CommitAuthorityError> {
    check_commit_authority(committer, proposals)
}

/// The game-group commit authority rule (game-referee: Game-group commit
/// authority follows the named-group rule, change `game-referee` design D5): a
/// game group is a named group with the game marker, so its commit authority is
/// the named-group rule ([`check_named_commit_authority`]).
pub fn check_game_commit_authority(
    committer: &Committer<'_>,
    proposals: &[Proposal<'_>],
) -> Result<(), CommitAuthorityError> {
    check_named_commit_authority(committer, proposals)
}

/// The channels-group commit authority rule (channels: Commit authority in the
/// channels group, design D3): the lobby's admin rule
/// ([`check_commit_authority`]), applied with the channels group's admin.
pub fn check_channels_commit_authority(
    committer: &Committer<'_>,
    proposals: &[Proposal<'_>],
) -> Result<(), CommitAuthorityError> {
    check_commit_authority(committer, proposals)
}

/// The DM commit authority rule (group-membership: Commit authority, change
/// `dms` design D4).
///
/// A member device of a DM between `users` may commit only proposals that are
/// each one of:
///
/// - an Update of the committer's own leaf (a commit with no proposals is
///   always allowed);
/// - an Add of a device certified for either of the two users;
/// - a Remove of a device of the committer's own user;
/// - a Remove the server issued as external sender, whatever its target.
///
/// No device has more power in a DM: `committer.is_admin` is ignored. A
/// committer who is not one of the two users breaks the rule with its first
/// proposal, or with [`Violation::NotAllowed`] at index 0 for an empty commit.
pub fn check_dm_commit_authority(
    committer: &Committer<'_>,
    users: (&str, &str),
    proposals: &[Proposal<'_>],
) -> Result<(), CommitAuthorityError> {
    let in_pair = |user: &str| user == users.0 || user == users.1;
    if !in_pair(committer.user) {
        return Err(CommitAuthorityError {
            index: 0,
            violation: Violation::NotAllowed,
        });
    }
    for (index, proposal) in proposals.iter().enumerate() {
        let violation = match (proposal.sender, proposal.kind) {
            (ProposalSender::Member { .. }, ProposalKind::Add { target_user }) => {
                (!in_pair(target_user)).then_some(Violation::AddForAnotherUser)
            }
            _ => member_violation(committer, proposal),
        };
        if let Some(violation) = violation {
            return Err(CommitAuthorityError { index, violation });
        }
    }
    Ok(())
}
