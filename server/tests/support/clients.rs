//! Test users and devices: identity keys, device certificates, auth keys and an
//! OpenMLS client per device, as the Rust core will have them.

use ed25519_dalek::SigningKey;
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::{
    BasicCredential, Capabilities, Ciphersuite, CredentialWithKey, Extension, ExtensionType,
    Extensions, ExternalSender, GroupId, KeyPackage, LeafNodeIndex, MlsGroup, MlsGroupJoinConfig,
    MlsMessageBodyIn, MlsMessageIn, MlsMessageOut, PURE_PLAINTEXT_WIRE_FORMAT_POLICY,
    ProcessedMessageContent, SignaturePublicKey, StagedWelcome, UnknownExtension,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider as _;
use prost::Message as _;
use protocol::device_identity::{DeviceId, device_id, sign_device_certificate};
use protocol::group_membership::{
    ADMIN_EXTENSION_TYPE, ADMIN_SET_EXTENSION_TYPE, CHANNELS_EXTENSION_TYPE, DM_EXTENSION_TYPE,
    GAME_EXTENSION_TYPE, NAMED_EXTENSION_TYPE, admin_extension_data, channels_extension_data,
    dm_extension_data, game_extension_data, named_extension_data,
};
use protocol::wire_transport::sign_auth_challenge;

use super::Check;
use super::harness::{Conn, authed};
use super::pb;

/// The one ciphersuite.
pub const CIPHERSUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;

/// The server id of test servers.
pub const SERVER_ID: &str = "chat";

/// 32 random bytes.
pub fn random32() -> [u8; 32] {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).check("randomness");
    bytes
}

/// A fresh Ed25519 key.
pub fn new_key() -> SigningKey {
    SigningKey::from_bytes(&random32())
}

/// Leaf capabilities every device advertises: the admin extension in the
/// group context (protocol::group_membership::ADMIN_EXTENSION_TYPE).
pub fn capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[ExtensionType::Unknown(ADMIN_EXTENSION_TYPE)]),
        None,
        None,
    )
}

/// Leaf capabilities of a version 3 core: the admin, DM and named-group
/// extensions (multi-group: Named groups reach only v3 apps).
pub fn named_capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[
            ExtensionType::Unknown(ADMIN_EXTENSION_TYPE),
            ExtensionType::Unknown(DM_EXTENSION_TYPE),
            ExtensionType::Unknown(NAMED_EXTENSION_TYPE),
        ]),
        None,
        None,
    )
}

/// Leaf capabilities of a core with hidden game groups: the version 3 ones
/// plus the game marker (hidden-game-groups).
pub fn game_capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[
            ExtensionType::Unknown(ADMIN_EXTENSION_TYPE),
            ExtensionType::Unknown(DM_EXTENSION_TYPE),
            ExtensionType::Unknown(NAMED_EXTENSION_TYPE),
            ExtensionType::Unknown(GAME_EXTENSION_TYPE),
        ]),
        None,
        None,
    )
}

/// Leaf capabilities of a version 5 core: the version 3 ones plus the channels
/// extension (channels: Channels reach only version 5 apps).
pub fn channels_capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[
            ExtensionType::Unknown(ADMIN_EXTENSION_TYPE),
            ExtensionType::Unknown(DM_EXTENSION_TYPE),
            ExtensionType::Unknown(NAMED_EXTENSION_TYPE),
            ExtensionType::Unknown(CHANNELS_EXTENSION_TYPE),
        ]),
        None,
        None,
    )
}

/// Leaf capabilities of a version 6 core: the version 5 ones plus the
/// admin-set marker (admin-roles: Admin sets reach only version 6 apps).
pub fn admin_set_capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[
            ExtensionType::Unknown(ADMIN_EXTENSION_TYPE),
            ExtensionType::Unknown(DM_EXTENSION_TYPE),
            ExtensionType::Unknown(NAMED_EXTENSION_TYPE),
            ExtensionType::Unknown(CHANNELS_EXTENSION_TYPE),
            ExtensionType::Unknown(ADMIN_SET_EXTENSION_TYPE),
        ]),
        None,
        None,
    )
}

/// Leaf capabilities of a version 2 core: the admin extension and the DM
/// extension (direct-messages: Old apps never join a DM).
pub fn dm_capabilities() -> Capabilities {
    Capabilities::new(
        None,
        Some(&[CIPHERSUITE]),
        Some(&[
            ExtensionType::Unknown(ADMIN_EXTENSION_TYPE),
            ExtensionType::Unknown(DM_EXTENSION_TYPE),
        ]),
        None,
        None,
    )
}

/// A user: a username and the identity key their first device holds.
pub struct TestUser {
    /// The local part of the user id.
    pub username: String,
    /// The user identity key.
    pub identity: SigningKey,
}

impl TestUser {
    /// A user with a fresh identity key.
    pub fn new(username: &str) -> Self {
        Self {
            username: username.to_owned(),
            identity: new_key(),
        }
    }

    /// `<username>@chat`.
    pub fn user_id(&self) -> String {
        format!("{}@{SERVER_ID}", self.username)
    }

    /// The proto user id.
    pub fn pb_user_id(&self) -> pb::UserId {
        pb::UserId {
            username: self.username.clone(),
            server_id: SERVER_ID.to_owned(),
        }
    }

    /// The identity public key bytes.
    pub fn identity_public_key(&self) -> Vec<u8> {
        self.identity.verifying_key().to_bytes().to_vec()
    }

    /// A new device of this user, its certificate signed by the identity key.
    pub fn new_device(&self) -> TestDevice {
        TestDevice::new(&self.username, &self.identity)
    }
}

/// A device: auth key, MLS signature key, certificate, and an OpenMLS client.
pub struct TestDevice {
    /// Its user's username.
    pub username: String,
    /// The server that owns the user. `chat` ([`SERVER_ID`]) for a local device;
    /// another id for a @peer device minted with [`TestDevice::new_on_server`]
    /// (server-federation).
    pub server_id: String,
    /// The device auth key.
    pub auth: SigningKey,
    /// The device id derived from the auth key.
    pub device_id: DeviceId,
    /// OpenMLS crypto and storage.
    pub provider: OpenMlsRustCrypto,
    /// The MLS signature key pair.
    pub signer: SignatureKeyPair,
    /// The signed certificate, as sent in RPCs and the MLS credential.
    pub certificate: pb::SignedDeviceCertificate,
    /// The device's MLS group, once it has one.
    pub group: Option<MlsGroup>,
    /// A second group (a DM), swapped in with [`TestDevice::swap_groups`] so
    /// every helper works on it too.
    pub other: Option<MlsGroup>,
    /// The current session token.
    pub token: Option<String>,
}

/// Encodes and signs a certificate for `user`'s device.
pub fn sign_certificate(
    identity: &SigningKey,
    user: pb::UserId,
    auth_public_key: &[u8],
    mls_signature_public_key: &[u8],
) -> pb::SignedDeviceCertificate {
    let certificate = pb::DeviceCertificate {
        device: Some(pb::DeviceRef {
            user_id: Some(user),
            device_id: device_id(auth_public_key).to_vec(),
        }),
        auth_public_key: auth_public_key.to_vec(),
        mls_signature_public_key: mls_signature_public_key.to_vec(),
        created_at: Some(prost_types::Timestamp {
            seconds: 1_794_182_400,
            nanos: 0,
        }),
    }
    .encode_to_vec();
    let signature = sign_device_certificate(identity, &certificate).to_vec();
    pb::SignedDeviceCertificate {
        certificate,
        signature,
    }
}

impl TestDevice {
    /// A local device of `username` (server `chat`) whose certificate `identity`
    /// signs.
    pub fn new(username: &str, identity: &SigningKey) -> Self {
        Self::new_on_server(username, identity, SERVER_ID)
    }

    /// A device of `username@server_id` whose certificate `identity` signs. With
    /// a `server_id` other than [`SERVER_ID`] this mints a @peer device, whose
    /// leaf a home server treats as a cross-server member (server-federation).
    pub fn new_on_server(username: &str, identity: &SigningKey, server_id: &str) -> Self {
        let provider = OpenMlsRustCrypto::default();
        let signer =
            SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).check("MLS signature key");
        signer.store(provider.storage()).check("store MLS key");
        let auth = new_key();
        let auth_public = auth.verifying_key().to_bytes();
        let certificate = sign_certificate(
            identity,
            pb::UserId {
                username: username.to_owned(),
                server_id: server_id.to_owned(),
            },
            &auth_public,
            signer.public(),
        );
        Self {
            username: username.to_owned(),
            server_id: server_id.to_owned(),
            device_id: device_id(&auth_public),
            auth,
            provider,
            signer,
            certificate,
            group: None,
            other: None,
            token: None,
        }
    }

    /// Swaps [`TestDevice::group`] and [`TestDevice::other`].
    pub fn swap_groups(&mut self) {
        std::mem::swap(&mut self.group, &mut self.other);
    }

    /// A KeyPackage of a version 2 core: its capabilities list the DM
    /// extension.
    pub fn dm_key_package(&self) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(dm_capabilities())
            .build(
                CIPHERSUITE,
                &self.provider,
                &self.signer,
                self.credential_with_key(),
            )
            .check("KeyPackage")
            .key_package()
            .tls_serialize_detached()
            .check("KeyPackage bytes")
    }

    /// Uploads `one_time` DM-capable one-time KeyPackages plus a DM-capable
    /// last-resort one, as a version 2 core does.
    pub async fn upload_dm_key_packages(&self, conn: &Conn, one_time: usize) {
        let key_packages = (0..one_time).map(|_| self.dm_key_package()).collect();
        conn.keys()
            .upload_key_packages(authed(
                self.token(),
                pb::UploadKeyPackagesRequest {
                    key_packages,
                    last_resort_key_package: self.dm_key_package(),
                },
            ))
            .await
            .check("UploadKeyPackages");
    }

    /// Creates a DM as a version 2 core would, as [`TestDevice::group`]
    /// (the current group moves to [`TestDevice::other`]): the server as external
    /// sender, the DM extension naming `users`, no admin. Returns the
    /// `CreateDmRequest` for `peer`.
    pub fn create_dm(
        &mut self,
        group_id: &[u8],
        server: &pb::ExternalSender,
        users: (&str, &str),
        peer: pb::UserId,
    ) -> pb::CreateDmRequest {
        let server = external_sender(server);
        let extensions = Extensions::from_vec(vec![
            Extension::ExternalSenders(vec![server]),
            Extension::Unknown(
                DM_EXTENSION_TYPE,
                UnknownExtension(dm_extension_data(users.0, users.1)),
            ),
        ])
        .check("DM group context extensions");
        let group = MlsGroup::builder()
            .with_group_id(GroupId::from_slice(group_id))
            .ciphersuite(CIPHERSUITE)
            .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .with_capabilities(dm_capabilities())
            .with_group_context_extensions(extensions)
            .build(&self.provider, &self.signer, self.credential_with_key())
            .check("DM MlsGroup");
        self.other = self.group.take();
        self.group = Some(group);
        let state = self.public_state();
        pb::CreateDmRequest {
            peer: Some(peer),
            group_id: state.group_id,
            group_info: state.group_info,
            ratchet_tree: state.ratchet_tree,
            member_ref_proof: None,
        }
    }

    /// A KeyPackage of a version 3 core: its capabilities list `0xF0A3`.
    pub fn named_key_package(&self) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(named_capabilities())
            .build(
                CIPHERSUITE,
                &self.provider,
                &self.signer,
                self.credential_with_key(),
            )
            .check("KeyPackage")
            .key_package()
            .tls_serialize_detached()
            .check("KeyPackage bytes")
    }

    /// Uploads `one_time` named-group-capable one-time KeyPackages plus a
    /// capable last-resort one, as a version 3 core does.
    pub async fn upload_named_key_packages(&self, conn: &Conn, one_time: usize) {
        let key_packages = (0..one_time).map(|_| self.named_key_package()).collect();
        conn.keys()
            .upload_key_packages(authed(
                self.token(),
                pb::UploadKeyPackagesRequest {
                    key_packages,
                    last_resort_key_package: self.named_key_package(),
                },
            ))
            .await
            .check("UploadKeyPackages");
    }

    /// A KeyPackage of a core with hidden game groups: its capabilities list
    /// `0xF0A3` and `0xF0A4`.
    pub fn game_key_package(&self) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(game_capabilities())
            .build(
                CIPHERSUITE,
                &self.provider,
                &self.signer,
                self.credential_with_key(),
            )
            .check("KeyPackage")
            .key_package()
            .tls_serialize_detached()
            .check("KeyPackage bytes")
    }

    /// Uploads `one_time` game-capable one-time KeyPackages plus a capable
    /// last-resort one.
    pub async fn upload_game_key_packages(&self, conn: &Conn, one_time: usize) {
        let key_packages = (0..one_time).map(|_| self.game_key_package()).collect();
        conn.keys()
            .upload_key_packages(authed(
                self.token(),
                pb::UploadKeyPackagesRequest {
                    key_packages,
                    last_resort_key_package: self.game_key_package(),
                },
            ))
            .await
            .check("UploadKeyPackages");
    }

    /// Creates the hidden game group of `parent` as [`TestDevice::group`] (the
    /// current group moves to [`TestDevice::other`]): the server as external
    /// sender, `admins` in `0xF0A1`, and the named and game markers. Returns
    /// the `CreateGameGroupRequest`.
    pub fn create_game_group(
        &mut self,
        group_id: &[u8],
        server: &pb::ExternalSender,
        admins: &[&str],
        parent: &[u8],
    ) -> pb::CreateGameGroupRequest {
        let extensions = Extensions::from_vec(vec![
            Extension::ExternalSenders(vec![external_sender(server)]),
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
        .check("game group context extensions");
        let group = MlsGroup::builder()
            .with_group_id(GroupId::from_slice(group_id))
            .ciphersuite(CIPHERSUITE)
            .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .with_capabilities(game_capabilities())
            .with_group_context_extensions(extensions)
            .build(&self.provider, &self.signer, self.credential_with_key())
            .check("game MlsGroup");
        self.other = self.group.take();
        self.group = Some(group);
        let state = self.public_state();
        pb::CreateGameGroupRequest {
            parent_group_id: parent.to_vec(),
            group_id: state.group_id,
            group_info: state.group_info,
            ratchet_tree: state.ratchet_tree,
        }
    }

    /// A KeyPackage of a version 6 core: its capabilities list `0xF0A6`.
    pub fn admin_set_key_package(&self) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(admin_set_capabilities())
            .build(
                CIPHERSUITE,
                &self.provider,
                &self.signer,
                self.credential_with_key(),
            )
            .check("KeyPackage")
            .key_package()
            .tls_serialize_detached()
            .check("KeyPackage bytes")
    }

    /// Uploads `one_time` version 6 KeyPackages plus a version 6 last-resort
    /// one, as a version 6 core does once after its upgrade.
    pub async fn upload_admin_set_key_packages(&self, conn: &Conn, one_time: usize) {
        let key_packages = (0..one_time)
            .map(|_| self.admin_set_key_package())
            .collect();
        conn.keys()
            .upload_key_packages(authed(
                self.token(),
                pb::UploadKeyPackagesRequest {
                    key_packages,
                    last_resort_key_package: self.admin_set_key_package(),
                },
            ))
            .await
            .check("UploadKeyPackages");
    }

    /// Commits a GroupContextExtensions change that sets the group's `0xF0A1`
    /// admin set to `admins` (raw `data` when given); pending until confirmed.
    pub fn set_admins(&mut self, admins: &[&str], data: Option<Vec<u8>>) -> Vec<u8> {
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let mut extensions = group.extensions().clone();
        extensions
            .add_or_replace(Extension::Unknown(
                ADMIN_EXTENSION_TYPE,
                UnknownExtension(data.unwrap_or_else(|| admin_extension_data(admins))),
            ))
            .check("replace 0xF0A1");
        // OpenMLS takes a GroupContextExtensions proposal only when each custom
        // extension in it is a required capability.
        let required: Vec<ExtensionType> = extensions
            .iter()
            .map(Extension::extension_type)
            .filter(|t| matches!(t, ExtensionType::Unknown(_)))
            .collect();
        extensions
            .add_or_replace(Extension::RequiredCapabilities(
                openmls::prelude::RequiredCapabilitiesExtension::new(&required, &[], &[]),
            ))
            .check("required capabilities");
        let (commit, _, _) = group
            .update_group_context_extensions(provider, extensions, signer)
            .check("update_group_context_extensions");
        wire(&commit)
    }

    /// Creates a named group as the admin's version 3 core would, as
    /// [`TestDevice::group`] (the current group moves to
    /// [`TestDevice::other`]): the server as external sender, the admin in
    /// `0xF0A1` and, when `with_named`, the marker `0xF0A3`.
    pub fn create_named_group(
        &mut self,
        group_id: &[u8],
        server: &pb::ExternalSender,
        admin_user_id: &str,
        with_named: bool,
    ) -> pb::CreateNamedGroupRequest {
        let mut list = vec![
            Extension::ExternalSenders(vec![external_sender(server)]),
            Extension::Unknown(
                ADMIN_EXTENSION_TYPE,
                UnknownExtension(admin_extension_data(&[admin_user_id])),
            ),
        ];
        if with_named {
            list.push(Extension::Unknown(
                NAMED_EXTENSION_TYPE,
                UnknownExtension(named_extension_data()),
            ));
        }
        let extensions = Extensions::from_vec(list).check("named group context extensions");
        let group = MlsGroup::builder()
            .with_group_id(GroupId::from_slice(group_id))
            .ciphersuite(CIPHERSUITE)
            .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .with_capabilities(named_capabilities())
            .with_group_context_extensions(extensions)
            .build(&self.provider, &self.signer, self.credential_with_key())
            .check("named MlsGroup");
        self.other = self.group.take();
        self.group = Some(group);
        let state = self.public_state();
        pb::CreateNamedGroupRequest {
            group_id: state.group_id,
            group_info: state.group_info,
            ratchet_tree: state.ratchet_tree,
        }
    }

    /// A KeyPackage of a version 5 core: its capabilities list `0xF0A5`.
    pub fn channels_key_package(&self) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(channels_capabilities())
            .build(
                CIPHERSUITE,
                &self.provider,
                &self.signer,
                self.credential_with_key(),
            )
            .check("KeyPackage")
            .key_package()
            .tls_serialize_detached()
            .check("KeyPackage bytes")
    }

    /// Uploads `one_time` channels-capable one-time KeyPackages plus a capable
    /// last-resort one, as a version 5 core does.
    pub async fn upload_channels_key_packages(&self, conn: &Conn, one_time: usize) {
        let key_packages = (0..one_time).map(|_| self.channels_key_package()).collect();
        conn.keys()
            .upload_key_packages(authed(
                self.token(),
                pb::UploadKeyPackagesRequest {
                    key_packages,
                    last_resort_key_package: self.channels_key_package(),
                },
            ))
            .await
            .check("UploadKeyPackages");
    }

    /// Creates the channels group as the admin's version 5 core would, as
    /// [`TestDevice::group`] (the current group moves to
    /// [`TestDevice::other`]): the server as external sender, the admin in
    /// `0xF0A1` and, when `with_marker`, the channels marker `0xF0A5`.
    pub fn create_channels_group(
        &mut self,
        group_id: &[u8],
        server: &pb::ExternalSender,
        admin_user_id: &str,
        with_marker: bool,
    ) -> pb::CreateChannelsGroupRequest {
        let mut list = vec![
            Extension::ExternalSenders(vec![external_sender(server)]),
            Extension::Unknown(
                ADMIN_EXTENSION_TYPE,
                UnknownExtension(admin_extension_data(&[admin_user_id])),
            ),
        ];
        if with_marker {
            list.push(Extension::Unknown(
                CHANNELS_EXTENSION_TYPE,
                UnknownExtension(channels_extension_data()),
            ));
        }
        let extensions = Extensions::from_vec(list).check("channels group context extensions");
        let group = MlsGroup::builder()
            .with_group_id(GroupId::from_slice(group_id))
            .ciphersuite(CIPHERSUITE)
            .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .with_capabilities(channels_capabilities())
            .with_group_context_extensions(extensions)
            .build(&self.provider, &self.signer, self.credential_with_key())
            .check("channels MlsGroup");
        self.other = self.group.take();
        self.group = Some(group);
        let state = self.public_state();
        pb::CreateChannelsGroupRequest {
            group_id: state.group_id,
            group_info: state.group_info,
            ratchet_tree: state.ratchet_tree,
        }
    }

    /// This device as a `DeviceRef`.
    pub fn device_ref(&self) -> pb::DeviceRef {
        pb::DeviceRef {
            user_id: Some(pb::UserId {
                username: self.username.clone(),
                server_id: self.server_id.clone(),
            }),
            device_id: self.device_id.to_vec(),
        }
    }

    /// The MLS credential: a basic credential holding the encoded signed
    /// certificate (group-membership: Device-level membership).
    pub fn credential_with_key(&self) -> CredentialWithKey {
        CredentialWithKey {
            credential: BasicCredential::new(self.certificate.encode_to_vec()).into(),
            signature_key: self.signer.public().into(),
        }
    }

    /// The session token, after [`TestDevice::authenticate`].
    pub fn token(&self) -> &str {
        match &self.token {
            Some(token) => token,
            None => panic!("device has not authenticated"),
        }
    }

    /// A fresh KeyPackage, TLS-serialized.
    pub fn key_package(&self) -> Vec<u8> {
        self.key_package_with(self.credential_with_key())
    }

    /// A KeyPackage with an arbitrary credential and key (for negative tests).
    pub fn key_package_with(&self, credential: CredentialWithKey) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(capabilities())
            .build(CIPHERSUITE, &self.provider, &self.signer, credential)
            .check("KeyPackage")
            .key_package()
            .tls_serialize_detached()
            .check("KeyPackage bytes")
    }

    /// A KeyPackage whose leaf capabilities do not list the admin
    /// group-context extension (for negative tests).
    pub fn key_package_without_admin_capability(&self) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(Capabilities::new(
                None,
                Some(&[CIPHERSUITE]),
                None,
                None,
                None,
            ))
            .build(
                CIPHERSUITE,
                &self.provider,
                &self.signer,
                self.credential_with_key(),
            )
            .check("KeyPackage")
            .key_package()
            .tls_serialize_detached()
            .check("KeyPackage bytes")
    }

    /// A KeyPackage in `ciphersuite`, signed by `signer`, with `credential`
    /// (for negative tests).
    pub fn key_package_signed_by(
        &self,
        ciphersuite: Ciphersuite,
        signer: &SignatureKeyPair,
        credential: CredentialWithKey,
    ) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(Capabilities::new(
                None,
                Some(&[ciphersuite]),
                Some(&[ExtensionType::Unknown(ADMIN_EXTENSION_TYPE)]),
                None,
                None,
            ))
            .build(ciphersuite, &self.provider, signer, credential)
            .check("KeyPackage")
            .key_package()
            .tls_serialize_detached()
            .check("KeyPackage bytes")
    }

    /// Runs GetChallenge and Authenticate on `conn`, signing over `exporter`.
    pub async fn try_authenticate_with(
        &self,
        conn: &Conn,
        exporter: &[u8],
    ) -> Result<pb::AuthenticateResponse, tonic::Status> {
        let nonce = conn
            .devices()
            .get_challenge(pb::GetChallengeRequest {})
            .await?
            .into_inner()
            .nonce;
        self.answer(conn, &nonce, exporter).await
    }

    /// Answers the challenge `nonce` on `conn`, signing over `exporter`.
    pub async fn answer(
        &self,
        conn: &Conn,
        nonce: &[u8],
        exporter: &[u8],
    ) -> Result<pb::AuthenticateResponse, tonic::Status> {
        self.answer_reporting(conn, nonce, exporter, Vec::new())
            .await
    }

    /// [`TestDevice::answer`], reporting `authority_sha256` as the rotation
    /// authority this device holds (wire-transport: Rotation readiness report).
    pub async fn answer_reporting(
        &self,
        conn: &Conn,
        nonce: &[u8],
        exporter: &[u8],
        authority_sha256: Vec<u8>,
    ) -> Result<pb::AuthenticateResponse, tonic::Status> {
        let signature = sign_auth_challenge(&self.auth, nonce, exporter).to_vec();
        Ok(conn
            .devices()
            .authenticate(pb::AuthenticateRequest {
                device: Some(self.device_ref()),
                nonce: nonce.to_vec(),
                signature,
                tls_rotation_authority_sha256: authority_sha256,
            })
            .await?
            .into_inner())
    }

    /// Authenticates by device id and key alone, as a device does that logged out
    /// offline.
    pub async fn try_authenticate_nameless(
        &self,
        conn: &Conn,
    ) -> Result<pb::AuthenticateResponse, tonic::Status> {
        let nonce = conn
            .devices()
            .get_challenge(pb::GetChallengeRequest {})
            .await?
            .into_inner()
            .nonce;
        let signature = sign_auth_challenge(&self.auth, &nonce, &conn.exporter).to_vec();
        Ok(conn
            .devices()
            .authenticate(pb::AuthenticateRequest {
                device: Some(pb::DeviceRef {
                    user_id: None,
                    device_id: self.device_id.to_vec(),
                }),
                nonce,
                signature,
                tls_rotation_authority_sha256: Vec::new(),
            })
            .await?
            .into_inner())
    }

    /// Authenticates on `conn` and keeps the token.
    pub async fn authenticate(&mut self, conn: &Conn) {
        let response = self
            .try_authenticate_with(conn, &conn.exporter)
            .await
            .check("Authenticate");
        self.token = Some(response.session_token);
    }

    /// Uploads `one_time` fresh one-time KeyPackages plus a last-resort one.
    pub async fn upload_key_packages(&self, conn: &Conn, one_time: usize) {
        let key_packages = (0..one_time).map(|_| self.key_package()).collect();
        conn.keys()
            .upload_key_packages(authed(
                self.token(),
                pb::UploadKeyPackagesRequest {
                    key_packages,
                    last_resort_key_package: self.key_package(),
                },
            ))
            .await
            .check("UploadKeyPackages");
    }

    /// Creates the group as the admin's device would: Server as external sender,
    /// the admin named in the group context, handshakes as PublicMessage.
    /// Returns the `CreateGroupRequest`.
    pub fn create_group(
        &mut self,
        group_id: &[u8],
        server: &pb::ExternalSender,
        admin_user_id: &str,
    ) -> pb::CreateGroupRequest {
        let server = external_sender(server);
        let extensions = Extensions::from_vec(vec![
            Extension::ExternalSenders(vec![server]),
            Extension::Unknown(
                ADMIN_EXTENSION_TYPE,
                UnknownExtension(admin_extension_data(&[admin_user_id])),
            ),
        ])
        .check("group context extensions");
        let group = MlsGroup::builder()
            .with_group_id(GroupId::from_slice(group_id))
            .ciphersuite(CIPHERSUITE)
            .with_wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .with_capabilities(capabilities())
            .with_group_context_extensions(extensions)
            .build(&self.provider, &self.signer, self.credential_with_key())
            .check("MlsGroup");
        self.group = Some(group);
        self.public_state()
    }

    /// The group's public state as `Admin.CreateGroup` takes it.
    pub fn public_state(&self) -> pb::CreateGroupRequest {
        let group = self.group();
        let group_info = group
            .export_group_info(self.provider.crypto(), &self.signer, false)
            .check("GroupInfo");
        pb::CreateGroupRequest {
            group_id: group.group_id().as_slice().to_vec(),
            group_info: wire(&group_info),
            ratchet_tree: group
                .export_ratchet_tree()
                .tls_serialize_detached()
                .check("ratchet tree"),
        }
    }

    /// The device's group.
    pub fn group(&self) -> &MlsGroup {
        match &self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        }
    }

    /// This device's leaf.
    pub fn leaf(&self) -> LeafNodeIndex {
        self.group().own_leaf_index()
    }

    /// Commits Adds of `key_packages` (TLS-serialized). Returns the commit and
    /// Welcome; the commit stays pending until [`TestDevice::confirm`].
    pub fn add(&mut self, key_packages: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
        let crypto = self.provider.crypto();
        let key_packages: Vec<KeyPackage> = key_packages
            .iter()
            .map(|bytes| {
                openmls::prelude::KeyPackageIn::tls_deserialize_exact(bytes.as_slice())
                    .check("KeyPackage parse")
                    .validate(crypto, openmls::prelude::ProtocolVersion::Mls10)
                    .check("KeyPackage validate")
            })
            .collect();
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let (commit, welcome, _) = group
            .add_members(provider, signer, &key_packages)
            .check("add_members");
        (wire(&commit), wire(&welcome))
    }

    /// Commits Removes of `leaves`; pending until confirmed.
    pub fn remove(&mut self, leaves: &[LeafNodeIndex]) -> Vec<u8> {
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let (commit, _, _) = group
            .remove_members(provider, signer, leaves)
            .check("remove_members");
        wire(&commit)
    }

    /// Re-adds the member device of `key_package` (TLS-serialized), as an admin
    /// does in the lobby: ONE commit that Removes the leaf at `leaf` and Adds the
    /// fresh one. Returns the commit and its Welcome; pending until confirmed.
    pub fn readd(&mut self, leaf: LeafNodeIndex, key_package: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let crypto = self.provider.crypto();
        let key_package = openmls::prelude::KeyPackageIn::tls_deserialize_exact(key_package)
            .check("KeyPackage parse")
            .validate(crypto, openmls::prelude::ProtocolVersion::Mls10)
            .check("KeyPackage validate");
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let bundle = group
            .commit_builder()
            .propose_removals([leaf])
            .propose_adds([key_package])
            .load_psks(provider.storage())
            .check("load PSKs")
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .check("build commit")
            .stage_commit(provider)
            .check("stage commit");
        let welcome = bundle
            .to_welcome_msg()
            .check("a Welcome for the re-added member");
        (wire(bundle.commit()), wire(&welcome))
    }

    /// Commits an update of its own leaf; pending until confirmed.
    pub fn self_update(&mut self) -> Vec<u8> {
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let bundle = group
            .self_update(
                provider,
                signer,
                openmls::prelude::LeafNodeParameters::default(),
            )
            .check("self_update");
        wire(bundle.commit())
    }

    /// Proposes removing the member at `leaf` (a `PROPOSAL`).
    pub fn propose_remove(&mut self, leaf: LeafNodeIndex) -> Vec<u8> {
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let (proposal, _) = group
            .propose_remove_member(provider, signer, leaf)
            .check("propose_remove_member");
        wire(&proposal)
    }

    /// Builds ONE commit that Adds `key_package` (TLS-serialized) and consumes the
    /// group's stored proposals — e.g. the server's external Remove of a stuck
    /// leaf received via [`TestDevice::receive_proposal`] — so a same-device re-add
    /// (Remove old leaf + Add fresh leaf) lands in one commit, exactly as a peer
    /// re-adds in a DM. Returns the commit and its Welcome; pending until confirmed.
    pub fn commit_add_consuming_proposals(&mut self, key_package: &[u8]) -> (Vec<u8>, Vec<u8>) {
        let crypto = self.provider.crypto();
        let key_package = openmls::prelude::KeyPackageIn::tls_deserialize_exact(key_package)
            .check("KeyPackage parse")
            .validate(crypto, openmls::prelude::ProtocolVersion::Mls10)
            .check("KeyPackage validate");
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let bundle = group
            .commit_builder()
            .propose_adds([key_package])
            .consume_proposal_store(true)
            .load_psks(provider.storage())
            .check("load PSKs")
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .check("build commit")
            .stage_commit(provider)
            .check("stage commit");
        let welcome = bundle
            .to_welcome_msg()
            .expect("a Welcome for the added member");
        (wire(bundle.commit()), wire(&welcome))
    }

    /// Processes and stores another member's proposal.
    pub fn receive_proposal(&mut self, proposal: &[u8]) {
        let message = MlsMessageIn::tls_deserialize_exact(proposal)
            .check("proposal parse")
            .try_into_protocol_message()
            .check("protocol message");
        let provider = &self.provider;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let processed = group.process_message(provider, message).check("process");
        match processed.into_content() {
            ProcessedMessageContent::ProposalMessage(proposal) => group
                .store_pending_proposal(provider.storage(), *proposal)
                .check("store proposal"),
            _ => panic!("not a proposal"),
        }
    }

    /// Commits all pending proposals by reference; pending until confirmed.
    pub fn commit_pending(&mut self) -> Vec<u8> {
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let (commit, _, _) = group
            .commit_to_pending_proposals(provider, signer)
            .check("commit_to_pending_proposals");
        wire(&commit)
    }

    /// The server accepted the pending commit.
    pub fn confirm(&mut self) {
        let provider = &self.provider;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        group
            .merge_pending_commit(provider)
            .check("merge_pending_commit");
    }

    /// The server rejected the pending commit.
    pub fn abort(&mut self) {
        let storage = self.provider.storage();
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        group
            .clear_pending_commit(storage)
            .check("clear_pending_commit");
    }

    /// Joins from a Welcome.
    pub fn join(&mut self, welcome: &[u8]) {
        let message = MlsMessageIn::tls_deserialize_exact(welcome).check("Welcome parse");
        let MlsMessageBodyIn::Welcome(welcome) = message.extract() else {
            panic!("not a Welcome");
        };
        let config = MlsGroupJoinConfig::builder()
            .wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .build();
        let staged = StagedWelcome::build_from_welcome(&self.provider, &config, welcome)
            .check("StagedWelcome")
            .replace_old_group()
            .build()
            .check("StagedWelcome build");
        self.group = Some(staged.into_group(&self.provider).check("join"));
    }

    /// The group's current epoch on this device.
    pub fn epoch(&self) -> u64 {
        self.group().epoch().as_u64()
    }

    /// Encrypts `text` as an application message (an MLS `PrivateMessage`).
    pub fn message(&mut self, text: &[u8]) -> Vec<u8> {
        let provider = &self.provider;
        let signer = &self.signer;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        wire(
            &group
                .create_message(provider, signer, text)
                .check("create_message"),
        )
    }

    /// Decrypts an application message.
    pub fn read_message(&mut self, message: &[u8]) -> Vec<u8> {
        let message = MlsMessageIn::tls_deserialize_exact(message)
            .check("message parse")
            .try_into_protocol_message()
            .check("protocol message");
        let provider = &self.provider;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let processed = group.process_message(provider, message).check("process");
        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(message) => message.into_bytes(),
            _ => panic!("not an application message"),
        }
    }

    /// Processes a commit as a member and merges it.
    pub fn receive_commit(&mut self, commit: &[u8]) {
        let message = MlsMessageIn::tls_deserialize_exact(commit)
            .check("commit parse")
            .try_into_protocol_message()
            .check("protocol message");
        let provider = &self.provider;
        let group = match &mut self.group {
            Some(group) => group,
            None => panic!("device has no group"),
        };
        let processed = group.process_message(provider, message).check("process");
        match processed.into_content() {
            ProcessedMessageContent::StagedCommitMessage(staged) => group
                .merge_staged_commit(provider, *staged)
                .check("merge staged commit"),
            _ => panic!("not a commit"),
        }
    }
}

/// The server's external sender entry from `ServerInfo`.
pub fn external_sender(server: &pb::ExternalSender) -> ExternalSender {
    let credential =
        openmls::prelude::Credential::tls_deserialize_exact(server.credential.as_slice())
            .check("external sender credential");
    ExternalSender::new(
        SignaturePublicKey::from(server.signature_public_key.clone()),
        credential,
    )
}

/// TLS-serializes an outgoing MLS message.
pub fn wire(message: &MlsMessageOut) -> Vec<u8> {
    message.tls_serialize_detached().check("MLS message bytes")
}
