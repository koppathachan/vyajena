//! The one MLS group on the device: its configuration and the helpers the
//! engine uses to create, load and join it (group-membership: Group creation;
//! client-core design D5).

use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _, VLBytes};
use openmls::prelude::{
    BasicCredential, Capabilities, Ciphersuite, Credential, CredentialWithKey, Extension,
    ExtensionType, Extensions, ExternalSender, GroupId, MlsGroup, MlsGroupJoinConfig,
    MlsMessageOut, PURE_PLAINTEXT_WIRE_FORMAT_POLICY, SignaturePublicKey, UnknownExtension,
};
use openmls_traits::signatures::Signer;
use protocol::group_membership::{
    ADMIN_EXTENSION_TYPE, ADMIN_SET_EXTENSION_TYPE, CHANNELS_EXTENSION_TYPE, DM_EXTENSION_TYPE,
    GAME_EXTENSION_TYPE, GroupKind, NAMED_EXTENSION_TYPE, PAUSE_EXTENSION_TYPE,
    admin_extension_data, channels_extension_data, dm_extension_data, game_extension_data,
    is_group_admin, named_extension_data, parse_admin_set, parse_dm_extension,
};

use protocol::device_pause::{PausedSet, PausedSetError};
use protocol::hidden_game_groups::HIDDEN_GAME_GROUP_CAPABILITY;
use protocol::invite_proof::{INVITER_LIST_EXTENSION_TYPE, InviterList};
use protocol::message_padding::PADDING_EXTENSION_TYPE;

use super::MlsProvider;

/// The only ciphersuite (key-directory: KeyPackage upload).
pub const CIPHERSUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

/// Epoch secrets kept after a commit: none (invariant: strict epoch rule,
/// OpenMLS `max_past_epochs = 0`).
pub const MAX_PAST_EPOCHS: usize = 0;

/// Length of the group id this core creates.
pub const GROUP_ID_LEN: usize = 16;

/// Why an MLS step failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("MLS: {0}")]
pub struct MlsError(pub String);

impl MlsError {
    /// An error from `what`.
    pub fn new(what: &str, error: impl std::fmt::Debug) -> Self {
        Self(format!("{what}: {error:?}"))
    }
}

/// Leaf capabilities of every leaf and KeyPackage this device makes: the
/// admin group-context extension `0xF0A1` (without which it could not be
/// added), the DM extension `0xF0A2` (direct-messages: Old apps never join a
/// DM), the named-group extension `0xF0A3` (multi-group: Named groups reach only
/// v3 apps), the game extension `0xF0A4` (game-referee: a game group is a named
/// group that also carries this marker), the channels extension `0xF0A5`
/// (channels: Channels reach only version 5 apps), the admin-set marker
/// `0xF0A6` (admin-roles: Admin sets reach only version 6 apps), the padding
/// marker `0xF0A7` (message-padding: Blob padding waits for every member's app),
/// the game push marker `0xF0A8` (game-push: Game push needs every member's
/// capability), the hidden game group marker `0xF0A9` (hidden-game-groups:
/// Hidden game groups need every member's app), the pause extension `0xF0AA`
/// (device-pause: Pause needs every member's app), the inviter list `0xF0AC`
/// (invite-proof: Any member's device lets in an invited person) and
/// `LastResort` (which the last-resort KeyPackage carries).
pub fn capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[
            ExtensionType::Unknown(ADMIN_EXTENSION_TYPE),
            ExtensionType::Unknown(DM_EXTENSION_TYPE),
            ExtensionType::Unknown(NAMED_EXTENSION_TYPE),
            ExtensionType::Unknown(GAME_EXTENSION_TYPE),
            ExtensionType::Unknown(CHANNELS_EXTENSION_TYPE),
            ExtensionType::Unknown(ADMIN_SET_EXTENSION_TYPE),
            ExtensionType::Unknown(PADDING_EXTENSION_TYPE),
            ExtensionType::Unknown(protocol::game_push::GAME_PUSH_CAPABILITY),
            ExtensionType::Unknown(HIDDEN_GAME_GROUP_CAPABILITY),
            ExtensionType::Unknown(PAUSE_EXTENSION_TYPE),
            ExtensionType::Unknown(INVITER_LIST_EXTENSION_TYPE),
            ExtensionType::LastResort,
        ]),
        None,
        None,
    )
}

/// The padding a group's stored configuration starts with: the smallest
/// application bucket (message-padding D4). The send path sets the bucket of
/// each message before encrypting it.
pub const DEFAULT_PADDING: usize = protocol::message_padding::APPLICATION_BUCKETS[0];

/// Whether this device's own leaf in `group` lists the newest of the markers in
/// [`capabilities`], the inviter list `0xF0AC`; every app that lists it lists
/// the others. A leaf that does not is from an older version and due for
/// rotation (message-padding: The own leaf lists the core's current
/// capabilities).
pub fn own_leaf_is_current(group: &MlsGroup) -> bool {
    group
        .own_leaf_node()
        .is_some_and(|leaf| leaf_lists(leaf, INVITER_LIST_EXTENSION_TYPE))
}

/// Whether `leaf` lists the private capability `code`.
pub fn leaf_lists(leaf: &openmls::prelude::LeafNode, code: u16) -> bool {
    leaf.capabilities()
        .extensions()
        .contains(&ExtensionType::Unknown(code))
}

/// Whether `leaf` lists the pause extension `0xF0AA` (device-pause: Pause needs
/// every member's app).
pub fn leaf_pauses(leaf: &openmls::prelude::LeafNode) -> bool {
    leaf_lists(leaf, PAUSE_EXTENSION_TYPE)
}

/// Whether every leaf of `group` lists `0xF0AA`, so it may pause devices and let
/// them return (device-pause: Pause needs every member's app).
pub fn every_leaf_pauses(group: &openmls::prelude::PublicGroup) -> bool {
    group
        .members()
        .all(|member| group.leaf(member.index).is_some_and(leaf_pauses))
}

/// How this device joins the group from a Welcome: handshakes as
/// `PublicMessage`, the tree in the Welcome, no past epochs, application
/// messages padded to the smallest bucket.
pub fn join_config() -> MlsGroupJoinConfig {
    join_config_padded(DEFAULT_PADDING)
}

/// [`join_config`] with application messages padded to `bucket`
/// (message-padding: Application messages are padded to buckets): OpenMLS then
/// makes the encrypted content a multiple of `bucket`, exactly `bucket` when
/// it fits.
pub fn join_config_padded(bucket: usize) -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder()
        .wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .max_past_epochs(MAX_PAST_EPOCHS)
        .padding_size(bucket)
        .build()
}

/// The server's external sender entry from `ServerInfo.external_sender`.
pub fn server_external_sender(key: &[u8], credential: &[u8]) -> Result<ExternalSender, MlsError> {
    let credential = Credential::tls_deserialize_exact(credential)
        .map_err(|e| MlsError::new("the server's external sender credential", e))?;
    Ok(ExternalSender::new(
        SignaturePublicKey::from(key.to_vec()),
        credential,
    ))
}

/// A fresh random group id.
pub fn new_group_id() -> Result<GroupId, MlsError> {
    let mut id = [0u8; GROUP_ID_LEN];
    getrandom::fill(&mut id).map_err(|e| MlsError::new("randomness", e))?;
    Ok(GroupId::from_slice(&id))
}

/// Creates the lobby at epoch 0 with this device as its only member
/// (group-membership: Group creation): [`create`] with an inviter list that
/// names `admin_user_id` alone (invite-proof: The lobby names who may invite).
pub fn create_lobby(
    provider: &MlsProvider,
    signer: &impl Signer,
    credential: CredentialWithKey,
    group_id: GroupId,
    server: ExternalSender,
    admin_user_id: &str,
) -> Result<MlsGroup, MlsError> {
    let list = InviterList {
        inviters: [admin_user_id.to_owned()].into(),
        ..InviterList::default()
    };
    let extensions = with_inviter_list(&admin_context(server, admin_user_id)?, &list)?;
    build_lobby(provider, signer, credential, group_id, extensions)
}

/// Creates a group at epoch 0 with this device as its only member: the server as
/// the only external sender, the `0xF0A1` extension naming `admin_user_id`,
/// handshakes as `PublicMessage`. A lobby made before [`create_lobby`] is one.
pub fn create(
    provider: &MlsProvider,
    signer: &impl Signer,
    credential: CredentialWithKey,
    group_id: GroupId,
    server: ExternalSender,
    admin_user_id: &str,
) -> Result<MlsGroup, MlsError> {
    let extensions = admin_context(server, admin_user_id)?;
    build_lobby(provider, signer, credential, group_id, extensions)
}

fn admin_context(
    server: ExternalSender,
    admin_user_id: &str,
) -> Result<Extensions<openmls::prelude::GroupContext>, MlsError> {
    Extensions::from_vec(vec![
        Extension::ExternalSenders(vec![server]),
        Extension::Unknown(
            ADMIN_EXTENSION_TYPE,
            UnknownExtension(admin_extension_data(&[admin_user_id])),
        ),
    ])
    .map_err(|e| MlsError::new("group context extensions", e))
}

fn build_lobby(
    provider: &MlsProvider,
    signer: &impl Signer,
    credential: CredentialWithKey,
    group_id: GroupId,
    extensions: Extensions<openmls::prelude::GroupContext>,
) -> Result<MlsGroup, MlsError> {
    MlsGroup::builder()
        .with_group_id(group_id)
        .ciphersuite(CIPHERSUITE)
        .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .max_past_epochs(MAX_PAST_EPOCHS)
        .padding_size(DEFAULT_PADDING)
        .with_capabilities(capabilities())
        .with_group_context_extensions(extensions)
        .build(provider, signer, credential)
        .map_err(|e| MlsError::new("creating the group", e))
}

/// Creates a DM at epoch 0 with this device as its only member
/// (direct-messages: Opening a DM): the server as the only external sender, the
/// `0xF0A2` extension naming `users`, no admin, handshakes as
/// `PublicMessage`.
pub fn create_dm(
    provider: &MlsProvider,
    signer: &impl Signer,
    credential: CredentialWithKey,
    group_id: GroupId,
    server: ExternalSender,
    users: (&str, &str),
) -> Result<MlsGroup, MlsError> {
    let extensions = Extensions::from_vec(vec![
        Extension::ExternalSenders(vec![server]),
        Extension::Unknown(
            DM_EXTENSION_TYPE,
            UnknownExtension(dm_extension_data(users.0, users.1)),
        ),
    ])
    .map_err(|e| MlsError::new("DM group context extensions", e))?;
    MlsGroup::builder()
        .with_group_id(group_id)
        .ciphersuite(CIPHERSUITE)
        .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .max_past_epochs(MAX_PAST_EPOCHS)
        .padding_size(DEFAULT_PADDING)
        .with_capabilities(capabilities())
        .with_group_context_extensions(extensions)
        .build(provider, signer, credential)
        .map_err(|e| MlsError::new("creating a DM", e))
}

/// Creates a named group at epoch 0 with this device (the admin's) as its only
/// member (multi-group: Named group creation): the server as the only external
/// sender, the `0xF0A1` extension naming `admin_user_id` (so the admin commit
/// authority rule applies) and the `0xF0A3` marker, handshakes as
/// `PublicMessage`.
pub fn create_named_group(
    provider: &MlsProvider,
    signer: &impl Signer,
    credential: CredentialWithKey,
    group_id: GroupId,
    server: ExternalSender,
    admin_user_id: &str,
) -> Result<MlsGroup, MlsError> {
    let extensions = Extensions::from_vec(vec![
        Extension::ExternalSenders(vec![server]),
        Extension::Unknown(
            ADMIN_EXTENSION_TYPE,
            UnknownExtension(admin_extension_data(&[admin_user_id])),
        ),
        Extension::Unknown(
            NAMED_EXTENSION_TYPE,
            UnknownExtension(named_extension_data()),
        ),
    ])
    .map_err(|e| MlsError::new("named group context extensions", e))?;
    MlsGroup::builder()
        .with_group_id(group_id)
        .ciphersuite(CIPHERSUITE)
        .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .max_past_epochs(MAX_PAST_EPOCHS)
        .padding_size(DEFAULT_PADDING)
        .with_capabilities(capabilities())
        .with_group_context_extensions(extensions)
        .build(provider, signer, credential)
        .map_err(|e| MlsError::new("creating a named group", e))
}

/// Creates a game group at epoch 0 with this device (the admin's) as its only
/// member (game-referee design D5): the server as the only external sender, the
/// `0xF0A1` extension naming `admin_user_id` (so the admin commit authority rule
/// applies), the `0xF0A3` named marker (so the blind server sees a named group)
/// and the `0xF0A4` game marker (which only clients read), handshakes as
/// `PublicMessage`.
pub fn create_game(
    provider: &MlsProvider,
    signer: &impl Signer,
    credential: CredentialWithKey,
    group_id: GroupId,
    server: ExternalSender,
    admin_user_id: &str,
) -> Result<MlsGroup, MlsError> {
    let extensions = Extensions::from_vec(vec![
        Extension::ExternalSenders(vec![server]),
        Extension::Unknown(
            ADMIN_EXTENSION_TYPE,
            UnknownExtension(admin_extension_data(&[admin_user_id])),
        ),
        Extension::Unknown(
            NAMED_EXTENSION_TYPE,
            UnknownExtension(named_extension_data()),
        ),
        Extension::Unknown(GAME_EXTENSION_TYPE, UnknownExtension(game_extension_data())),
    ])
    .map_err(|e| MlsError::new("game group context extensions", e))?;
    MlsGroup::builder()
        .with_group_id(group_id)
        .ciphersuite(CIPHERSUITE)
        .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .max_past_epochs(MAX_PAST_EPOCHS)
        .padding_size(DEFAULT_PADDING)
        .with_capabilities(capabilities())
        .with_group_context_extensions(extensions)
        .build(provider, signer, credential)
        .map_err(|e| MlsError::new("creating a game group", e))
}

/// Creates a chat's hidden game group at epoch 0 with this device as its only
/// member (hidden-game-groups: Each chat has at most one hidden game group):
/// like [`create_game`], with `0xF0A1` naming `admins` (a named group's or the
/// lobby's admin set, or a DM's two users).
pub fn create_hidden_game(
    provider: &MlsProvider,
    signer: &impl Signer,
    credential: CredentialWithKey,
    group_id: GroupId,
    server: ExternalSender,
    admins: &[String],
) -> Result<MlsGroup, MlsError> {
    let extensions = Extensions::from_vec(vec![
        Extension::ExternalSenders(vec![server]),
        Extension::Unknown(
            ADMIN_EXTENSION_TYPE,
            UnknownExtension(admin_extension_data(admins)),
        ),
        Extension::Unknown(
            NAMED_EXTENSION_TYPE,
            UnknownExtension(named_extension_data()),
        ),
        Extension::Unknown(GAME_EXTENSION_TYPE, UnknownExtension(game_extension_data())),
    ])
    .map_err(|e| MlsError::new("hidden game group context extensions", e))?;
    MlsGroup::builder()
        .with_group_id(group_id)
        .ciphersuite(CIPHERSUITE)
        .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .max_past_epochs(MAX_PAST_EPOCHS)
        .padding_size(DEFAULT_PADDING)
        .with_capabilities(capabilities())
        .with_group_context_extensions(extensions)
        .build(provider, signer, credential)
        .map_err(|e| MlsError::new("creating a hidden game group", e))
}

/// Creates the channels group at epoch 0 with this device (the admin's) as its
/// only member (channels: The channels group): the server as the only external
/// sender, the `0xF0A1` extension naming `admin_user_id` and the `0xF0A5`
/// marker, handshakes as `PublicMessage`.
pub fn create_channels(
    provider: &MlsProvider,
    signer: &impl Signer,
    credential: CredentialWithKey,
    group_id: GroupId,
    server: ExternalSender,
    admin_user_id: &str,
) -> Result<MlsGroup, MlsError> {
    let extensions = Extensions::from_vec(vec![
        Extension::ExternalSenders(vec![server]),
        Extension::Unknown(
            ADMIN_EXTENSION_TYPE,
            UnknownExtension(admin_extension_data(&[admin_user_id])),
        ),
        Extension::Unknown(
            CHANNELS_EXTENSION_TYPE,
            UnknownExtension(channels_extension_data()),
        ),
    ])
    .map_err(|e| MlsError::new("channels group context extensions", e))?;
    MlsGroup::builder()
        .with_group_id(group_id)
        .ciphersuite(CIPHERSUITE)
        .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
        .use_ratchet_tree_extension(true)
        .max_past_epochs(MAX_PAST_EPOCHS)
        .padding_size(DEFAULT_PADDING)
        .with_capabilities(capabilities())
        .with_group_context_extensions(extensions)
        .build(provider, signer, credential)
        .map_err(|e| MlsError::new("creating the channels group", e))
}

/// The kind a group context says (multi-group: the 3-way classifier,
/// game-referee: the game marker, channels: the channels marker): `0xF0A2` is a
/// DM, else `0xF0A5` the channels group, else `0xF0A4` (beside `0xF0A3`) a game
/// group, else `0xF0A3` a named group, else the system lobby.
pub fn kind_of(extensions: &Extensions<openmls::prelude::GroupContext>) -> GroupKind {
    GroupKind::from_extensions_with_channels(
        extensions.unknown(DM_EXTENSION_TYPE).is_some(),
        extensions.unknown(CHANNELS_EXTENSION_TYPE).is_some(),
        extensions.unknown(GAME_EXTENSION_TYPE).is_some(),
        extensions.unknown(NAMED_EXTENSION_TYPE).is_some(),
    )
}

/// Whether the group context marks a named group.
pub fn is_named(extensions: &Extensions<openmls::prelude::GroupContext>) -> bool {
    kind_of(extensions) == GroupKind::Named
}

/// Whether the group context marks a game group (game-referee).
pub fn is_game(extensions: &Extensions<openmls::prelude::GroupContext>) -> bool {
    extensions.unknown(GAME_EXTENSION_TYPE).is_some()
}

/// Whether the group context marks a named-like group: a named group, a game
/// group (game-referee) or the channels group (channels), all joined by
/// Welcome from the admin and kept in the device's group list.
pub fn is_named_like(extensions: &Extensions<openmls::prelude::GroupContext>) -> bool {
    kind_named_like(kind_of(extensions))
}

/// Whether `kind` joins and lives like a named group on this device.
pub fn kind_named_like(kind: GroupKind) -> bool {
    kind.is_named_like() || kind == GroupKind::Channels
}

/// Whether the group context marks the channels group (channels).
pub fn is_channels(extensions: &Extensions<openmls::prelude::GroupContext>) -> bool {
    kind_of(extensions) == GroupKind::Channels
}

/// The two user ids a DM's `0xF0A2` extension names, sorted; `None` for the
/// main group (or a garbled extension).
pub fn dm_users(
    extensions: &Extensions<openmls::prelude::GroupContext>,
) -> Option<(String, String)> {
    extensions
        .unknown(DM_EXTENSION_TYPE)
        .and_then(|ext| parse_dm_extension(&ext.0))
}

/// Whether the group context marks a DM.
pub fn is_dm(extensions: &Extensions<openmls::prelude::GroupContext>) -> bool {
    extensions.unknown(DM_EXTENSION_TYPE).is_some()
}

/// The group stored under `group_id`, if any.
pub fn load(provider: &MlsProvider, group_id: &[u8]) -> Result<Option<MlsGroup>, MlsError> {
    use openmls_traits::OpenMlsProvider as _;
    MlsGroup::load(provider.storage(), &GroupId::from_slice(group_id))
        .map_err(|e| MlsError::new("loading the group", e))
}

/// admin-roles: The group admin set lives in the group context. The user ids
/// the group context's `0xF0A1` extension names, sorted; `None` without one
/// (a DM) or when it does not parse.
pub fn admin_set(extensions: &Extensions<openmls::prelude::GroupContext>) -> Option<Vec<String>> {
    extensions
        .unknown(ADMIN_EXTENSION_TYPE)
        .and_then(|ext| parse_admin_set(&ext.0).ok())
}

/// admin-roles: Group admins change their group's admin set. The group's
/// context extensions with `0xF0A1` naming `admins`, and the required
/// capabilities listing every private extension in them (OpenMLS accepts a
/// GroupContextExtensions proposal only then).
pub fn with_admin_set<S: AsRef<str>>(
    extensions: &Extensions<openmls::prelude::GroupContext>,
    admins: &[S],
) -> Result<Extensions<openmls::prelude::GroupContext>, MlsError> {
    let mut extensions = extensions.clone();
    extensions
        .add_or_replace(Extension::Unknown(
            ADMIN_EXTENSION_TYPE,
            UnknownExtension(admin_extension_data(admins)),
        ))
        .map_err(|e| MlsError::new("setting the admin set", e))?;
    require_private_extensions(&mut extensions)?;
    Ok(extensions)
}

/// Makes the required capabilities list every private extension the context
/// carries: OpenMLS accepts a GroupContextExtensions proposal only then.
fn require_private_extensions(
    extensions: &mut Extensions<openmls::prelude::GroupContext>,
) -> Result<(), MlsError> {
    let private: Vec<ExtensionType> = extensions
        .iter()
        .map(Extension::extension_type)
        .filter(|kind| matches!(kind, ExtensionType::Unknown(_)))
        .collect();
    extensions
        .add_or_replace(Extension::RequiredCapabilities(
            openmls::prelude::RequiredCapabilitiesExtension::new(&private, &[], &[]),
        ))
        .map(drop)
        .map_err(|e| MlsError::new("setting the required capabilities", e))
}

/// The `0xF0AA` data a group context carries, if any.
pub fn paused_data(extensions: &Extensions<openmls::prelude::GroupContext>) -> Option<&[u8]> {
    extensions
        .unknown(PAUSE_EXTENSION_TYPE)
        .map(|extension| extension.0.as_slice())
}

/// device-pause: Paused list in the group context. The group's paused devices; a
/// context without the extension has none.
pub fn paused_set(
    extensions: &Extensions<openmls::prelude::GroupContext>,
) -> Result<PausedSet, PausedSetError> {
    PausedSet::read(paused_data(extensions))
}

/// device-pause: Paused list in the group context. The group's context
/// extensions with `paused` as `0xF0AA`, and the required capabilities listing
/// every private extension in them.
pub fn with_paused_set(
    extensions: &Extensions<openmls::prelude::GroupContext>,
    paused: &PausedSet,
) -> Result<Extensions<openmls::prelude::GroupContext>, MlsError> {
    let mut extensions = extensions.clone();
    extensions
        .add_or_replace(Extension::Unknown(
            PAUSE_EXTENSION_TYPE,
            UnknownExtension(paused.encode()),
        ))
        .map_err(|e| MlsError::new("setting the paused list", e))?;
    require_private_extensions(&mut extensions)?;
    Ok(extensions)
}

/// invite-proof: Any member's device lets in an invited person. The lobby's
/// context extensions with `list` as `0xF0AC`, and the required capabilities
/// listing every private extension in them.
pub fn with_inviter_list(
    extensions: &Extensions<openmls::prelude::GroupContext>,
    list: &InviterList,
) -> Result<Extensions<openmls::prelude::GroupContext>, MlsError> {
    let mut extensions = extensions.clone();
    extensions
        .add_or_replace(Extension::Unknown(
            INVITER_LIST_EXTENSION_TYPE,
            UnknownExtension(list.encode()),
        ))
        .map_err(|e| MlsError::new("setting the inviter list", e))?;
    require_private_extensions(&mut extensions)?;
    Ok(extensions)
}

/// Whether `user` is in the group's admin set.
pub fn is_admin_of(extensions: &Extensions<openmls::prelude::GroupContext>, user: &str) -> bool {
    is_group_admin(
        extensions
            .unknown(ADMIN_EXTENSION_TYPE)
            .map(|ext| ext.0.as_slice()),
        user,
    )
}

/// Position of the server in the group context's external senders.
pub fn pi_sender_index(
    extensions: &Extensions<openmls::prelude::GroupContext>,
    server: &ExternalSender,
) -> Option<u32> {
    extensions
        .external_senders()
        .and_then(|senders| senders.iter().position(|s| s == server))
        .and_then(|index| u32::try_from(index).ok())
}

/// Position of the server that homes the group in its external senders: this
/// device's own `server`, or, in a game group homed by a linked server
/// (server-federation: The home's own proposals reach its peers), the one
/// external sender when it names the server every admin of the group is on.
/// Any other foreign external sender counts for nothing.
pub fn home_sender_index(
    extensions: &Extensions<openmls::prelude::GroupContext>,
    server: &ExternalSender,
) -> Option<u32> {
    if let Some(own) = pi_sender_index(extensions, server) {
        return Some(own);
    }
    if !is_game(extensions) {
        return None;
    }
    let [home] = extensions.external_senders()?.as_slice() else {
        return None;
    };
    let home = sender_identity(home)?;
    let admins = admin_set(extensions)?;
    let homed = !admins.is_empty()
        && admins.iter().all(|admin| {
            protocol::service_accounts::server_of(admin).map(str::as_bytes) == Some(home.as_slice())
        });
    homed.then_some(0)
}

/// The identity in an external sender's basic credential: its server id.
/// OpenMLS keeps the credential private, so it is read from the wire form, the
/// signature key and then the credential.
fn sender_identity(sender: &ExternalSender) -> Option<Vec<u8>> {
    let bytes = sender.tls_serialize_detached().ok()?;
    let mut rest = bytes.as_slice();
    VLBytes::tls_deserialize(&mut rest).ok()?;
    let credential = Credential::tls_deserialize_exact(rest).ok()?;
    BasicCredential::try_from(credential)
        .ok()
        .map(|basic| basic.identity().to_vec())
}

/// TLS-serializes an outgoing MLS message.
pub fn wire(message: &MlsMessageOut) -> Result<Vec<u8>, MlsError> {
    message
        .tls_serialize_detached()
        .map_err(|e| MlsError::new("serializing an MLS message", e))
}
