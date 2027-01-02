//! Members of a group built with OpenMLS directly, each on the core's own encrypted
//! store and with a certificate signed by its user's identity key: for the
//! client's checks of commits the server would refuse first.

use std::collections::BTreeMap;

use client::UserId;
use client::identity::DeviceKeys;
use client::identity::certificate;
use client::keystore::MemoryKeyStore;
use client::membership::{self, CommitPlan, StagedOwnCommit};
use client::mls::group as mls_group;
use client::store::Store;
use ed25519_dalek::SigningKey;
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::{
    BasicCredential, Capabilities, Credential, ExtensionType, ExternalSender, KeyPackage,
    LeafNodeIndex, MlsGroup, MlsMessageBodyIn, MlsMessageIn, MlsMessageOut,
    ProcessedMessageContent, Sender, SignaturePublicKey, StagedCommit, StagedWelcome,
};
use protocol::group_membership::PAUSE_EXTENSION_TYPE;
use protocol::invite_proof::INVITER_LIST_EXTENSION_TYPE;

use super::Check;

pub const SERVER: &str = "chat";

pub fn seed() -> [u8; 32] {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).check("randomness");
    bytes
}

/// A device: its own store (OpenMLS state), keys and certificate.
pub struct Member {
    pub user: UserId,
    pub store: Store,
    pub keys: DeviceKeys,
    pub signed: Vec<u8>,
    _dir: Option<tempfile::TempDir>,
    pub group: Option<MlsGroup>,
}

pub struct User {
    pub id: UserId,
    pub identity: SigningKey,
}

impl User {
    pub fn new(name: &str) -> Self {
        Self::new_on(name, SERVER)
    }

    /// A user of a given server (server-federation: a `@peer` user lives on
    /// another `server_id`).
    pub fn new_on(name: &str, server_id: &str) -> Self {
        Self {
            id: UserId::new(name, server_id),
            identity: SigningKey::from_bytes(&seed()),
        }
    }

    pub fn public(&self) -> Vec<u8> {
        self.identity.verifying_key().to_bytes().to_vec()
    }

    pub fn device(&self) -> Member {
        let dir = crate::support::temp_dir();
        let keys = MemoryKeyStore::new();
        let store = crate::support::open_store(dir.path(), &keys);
        let device_keys = DeviceKeys::load_or_create(&keys).check("device keys");
        let signed = certificate::sign(
            &self.identity,
            &self.id,
            &device_keys.auth_public(),
            &device_keys.mls_public(),
            crate::support::start_time(),
        );
        Member {
            user: self.id.clone(),
            store,
            keys: device_keys,
            signed: prost::Message::encode_to_vec(&signed),
            _dir: Some(dir),
            group: None,
        }
    }
}

impl Member {
    /// An installed app's device, on that app's own store.
    pub fn installed(
        user: UserId,
        store: Store,
        keys: DeviceKeys,
        (certificate, signature): (Vec<u8>, Vec<u8>),
    ) -> Self {
        let signed = server::pb::SignedDeviceCertificate {
            certificate,
            signature,
        };
        Self {
            user,
            store,
            keys,
            signed: prost::Message::encode_to_vec(&signed),
            _dir: None,
            group: None,
        }
    }

    pub fn credential(&self) -> openmls::prelude::CredentialWithKey {
        openmls::prelude::CredentialWithKey {
            credential: BasicCredential::new(self.signed.clone()).into(),
            signature_key: self.keys.mls_public().to_vec().into(),
        }
    }

    /// A KeyPackage with this device's certificate, signed by `signer_of`
    /// (normally itself; another device for the wrong-key case).
    pub fn key_package_signed_by(&self, signer_of: &Member) -> KeyPackage {
        self.key_package_with(signer_of, mls_group::capabilities())
    }

    /// The KeyPackage of an app from before 1.21.0: it lists neither `0xF0AA`
    /// nor `0xF0AC`.
    pub fn old_key_package(&self) -> KeyPackage {
        self.key_package_with(self, old_capabilities())
    }

    fn key_package_with(&self, signer_of: &Member, capabilities: Capabilities) -> KeyPackage {
        let credential = openmls::prelude::CredentialWithKey {
            credential: BasicCredential::new(self.signed.clone()).into(),
            signature_key: signer_of.keys.mls_public().to_vec().into(),
        };
        KeyPackage::builder()
            .leaf_node_capabilities(capabilities)
            .build(
                mls_group::CIPHERSUITE,
                self.store.mls(),
                &signer_of.keys.mls_signer(),
                credential,
            )
            .check("KeyPackage")
            .key_package()
            .clone()
    }

    pub fn key_package(&self) -> KeyPackage {
        self.key_package_signed_by(self)
    }

    /// Commits Adds of `key_packages` and merges at once (as if accepted).
    pub fn add(&mut self, key_packages: Vec<KeyPackage>) -> (Vec<u8>, Vec<u8>) {
        let signer = self.keys.mls_signer();
        let provider = self.store.mls();
        let group = self.group.as_mut().check("group");
        let (commit, welcome, _) = group
            .add_members(provider, &signer, &key_packages)
            .check("add_members");
        group.merge_pending_commit(provider).check("merge");
        (wire(&commit), wire(&welcome))
    }

    pub fn join(&mut self, welcome: &[u8]) {
        let MlsMessageBodyIn::Welcome(welcome) = MlsMessageIn::tls_deserialize_exact(welcome)
            .check("welcome")
            .extract()
        else {
            panic!("not a Welcome");
        };
        let staged =
            StagedWelcome::build_from_welcome(self.store.mls(), &mls_group::join_config(), welcome)
                .check("staged welcome")
                .build()
                .check("build");
        self.group = Some(staged.into_group(self.store.mls()).check("join"));
    }

    /// Processes another member's commit up to the staged commit.
    pub fn stage(&mut self, commit: &[u8]) -> (StagedCommit, u32) {
        let message = MlsMessageIn::tls_deserialize_exact(commit)
            .check("commit")
            .try_into_protocol_message()
            .check("protocol message");
        let provider = self.store.mls();
        let group = self.group.as_mut().check("group");
        let processed = group.process_message(provider, message).check("process");
        let Sender::Member(leaf) = *processed.sender() else {
            panic!("not from a member");
        };
        let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() else {
            panic!("not a commit");
        };
        (*staged, leaf.u32())
    }

    pub fn stage_and_merge(&mut self, commit: &[u8]) {
        let (staged, _) = self.stage(commit);
        self.merge(staged);
    }

    /// Processes an external commit up to the staged commit.
    pub fn stage_external(&mut self, commit: &[u8]) -> StagedCommit {
        let message = MlsMessageIn::tls_deserialize_exact(commit)
            .check("commit")
            .try_into_protocol_message()
            .check("protocol message");
        let group = self.group.as_mut().check("group");
        let processed = group
            .process_message(self.store.mls(), message)
            .check("process");
        assert!(matches!(processed.sender(), Sender::NewMemberCommit));
        let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() else {
            panic!("not a commit");
        };
        *staged
    }

    /// Commits `plan` as the engine does, and merges at once (as if accepted).
    pub fn commit(&mut self, plan: CommitPlan) -> StagedOwnCommit {
        let provider = self.store.mls();
        let group = self.group.as_mut().check("group");
        let staged = membership::stage(group, provider, &self.keys.mls_signer(), plan)
            .check("stage a commit");
        group.merge_pending_commit(provider).check("merge");
        staged
    }

    /// The group, as this member has it.
    pub fn group(&self) -> &MlsGroup {
        self.group.as_ref().check("group")
    }

    /// The leaf of `device`.
    pub fn leaf_of(&self, device: &Member) -> LeafNodeIndex {
        LeafNodeIndex::new(
            client::mls::verify::leaf_of(self.group(), &device.keys.device_id())
                .check("the device's leaf"),
        )
    }

    /// The ratchet tree, as the server hands it out.
    pub fn tree(&self) -> Vec<u8> {
        self.group()
            .export_ratchet_tree()
            .tls_serialize_detached()
            .check("ratchet tree")
    }

    /// The paused devices, as this member reads them.
    pub fn paused(&self) -> Vec<[u8; 16]> {
        mls_group::paused_set(self.group().extensions())
            .check("the paused list")
            .devices()
            .map(|entry| entry.credential.device_id)
            .collect()
    }

    pub fn merge(&mut self, staged: StagedCommit) {
        let provider = self.store.mls();
        self.group
            .as_mut()
            .check("group")
            .merge_staged_commit(provider, staged)
            .check("merge");
    }
}

/// The leaf capabilities of an app from before 1.21.0: neither device-pause nor
/// invite-proof.
pub fn old_capabilities() -> Capabilities {
    let extensions: Vec<ExtensionType> = mls_group::capabilities()
        .extensions()
        .iter()
        .copied()
        .filter(|kind| {
            ![PAUSE_EXTENSION_TYPE, INVITER_LIST_EXTENSION_TYPE]
                .map(ExtensionType::Unknown)
                .contains(kind)
        })
        .collect();
    Capabilities::new(
        None,
        Some(&[mls_group::CIPHERSUITE]),
        Some(&extensions),
        None,
        None,
    )
}

pub fn wire(message: &MlsMessageOut) -> Vec<u8> {
    mls_group::wire(message).check("wire")
}

pub fn server() -> ExternalSender {
    ExternalSender::new(
        SignaturePublicKey::from(
            SigningKey::from_bytes(&seed())
                .verifying_key()
                .to_bytes()
                .to_vec(),
        ),
        Credential::from(BasicCredential::new(SERVER.as_bytes().to_vec())),
    )
}

/// The admin's group with Carol (who reviews) and Alice in it.
pub struct Setup {
    pub users: BTreeMap<UserId, Vec<u8>>,
    pub alice_user: User,
    pub admin: Member,
    pub alice: Member,
    pub carol: Member,
    pub server: ExternalSender,
}

pub fn setup() -> Setup {
    let (akira, alice_user, carol_user) =
        (User::new("akira"), User::new("alice"), User::new("carol"));
    let mut admin = akira.device();
    let mut alice = alice_user.device();
    let mut carol = carol_user.device();
    let server = server();
    admin.group = Some(
        mls_group::create(
            admin.store.mls(),
            &admin.keys.mls_signer(),
            admin.credential(),
            mls_group::new_group_id().check("group id"),
            server.clone(),
            "akira@chat",
        )
        .check("create"),
    );
    let (_, welcome) = admin.add(vec![alice.key_package(), carol.key_package()]);
    alice.join(&welcome);
    carol.join(&welcome);
    let users = [&akira, &alice_user, &carol_user]
        .iter()
        .map(|u| (u.id.clone(), u.public()))
        .collect();
    Setup {
        users,
        alice_user,
        admin,
        alice,
        carol,
        server,
    }
}
