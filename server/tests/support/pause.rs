//! A current core in a group that can pause devices (changes
//! `quiet-devices-self-rejoin`): leaves that list `0xF0AA`, commits that change the
//! paused list and carry the new epoch's GroupInfo, and external commits. The
//! core's own versions are section 5 of that change.

use std::time::Duration;

use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _, VLBytes};
use openmls::prelude::{
    BasicCredential, Capabilities, CredentialWithKey, Extension, ExtensionType, KeyPackage,
    KeyPackageIn, LeafNodeIndex, LeafNodeParameters, MlsGroup, MlsGroupJoinConfig,
    MlsMessageBodyIn, MlsMessageIn, PURE_PLAINTEXT_WIRE_FORMAT_POLICY, ProtocolVersion,
    RatchetTreeIn, RequiredCapabilitiesExtension, UnknownExtension,
};
use openmls_traits::OpenMlsProvider as _;
use openmls_traits::signatures::Signer as _;
use prost::Message as _;
use protocol::device_identity::DeviceCredential;
use protocol::device_pause::PausedSet;
use protocol::group_membership::{
    ADMIN_EXTENSION_TYPE, ADMIN_SET_EXTENSION_TYPE, CHANNELS_EXTENSION_TYPE, DM_EXTENSION_TYPE,
    GAME_EXTENSION_TYPE, NAMED_EXTENSION_TYPE, PAUSE_EXTENSION_TYPE,
};

use server::auth::Caller;
use server::membership::{AcceptedCommit, CommitContext, GroupState, HandshakeRejection};

use super::Check;
use super::clients::{CIPHERSUITE, TestDevice, wire};
use super::harness::{Conn, TestServer, authed};
use super::messaging::{GROUP_ID, Stream, World, commit_envelope_in, receive, wait_offline};
use super::pb;
use super::pb::server_frame::Frame as Out;

/// 31 days: longer than `inactivity_timeout`.
pub const QUIET_TIME: Duration = Duration::from_secs(31 * 24 * 3600);

/// 7 months: longer than `pause_return_limit`.
pub const PAST_LIMIT: Duration = Duration::from_secs(210 * 24 * 3600);

/// Leaf capabilities of a current core: every extension it knows.
pub fn pause_capabilities() -> Capabilities {
    let extensions = [
        ADMIN_EXTENSION_TYPE,
        DM_EXTENSION_TYPE,
        NAMED_EXTENSION_TYPE,
        GAME_EXTENSION_TYPE,
        CHANNELS_EXTENSION_TYPE,
        ADMIN_SET_EXTENSION_TYPE,
        PAUSE_EXTENSION_TYPE,
    ]
    .map(ExtensionType::Unknown);
    Capabilities::new(None, Some(&[CIPHERSUITE]), Some(&extensions), None, None)
}

/// What a commit does.
#[derive(Default)]
pub struct Change {
    /// The leaves it removes.
    pub remove: Vec<LeafNodeIndex>,
    /// The KeyPackages it adds.
    pub add: Vec<Vec<u8>>,
    /// The data it writes into `0xF0AA`.
    pub paused: Option<Vec<u8>>,
}

/// A commit with what goes with it.
#[derive(Clone)]
pub struct Committed {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub commit: Vec<u8>,
    pub welcome: Option<Vec<u8>>,
    pub group_info: Vec<u8>,
}

impl Committed {
    /// Its envelope; `joiners` are the devices its Welcome is for.
    pub fn envelope(&self, joiners: &[&TestDevice]) -> pb::Envelope {
        let welcome = self.welcome.clone().map(|welcome| (welcome, joiners));
        pb::Envelope {
            group_info: self.group_info.clone(),
            ..commit_envelope_in(&self.group_id, self.epoch, self.commit.clone(), welcome)
        }
    }
}

impl TestDevice {
    /// Commits `change`; pending until confirmed.
    pub fn commit_change(&mut self, change: Change) -> Committed {
        self.commit_with(change, LeafNodeParameters::default())
    }

    /// Commits the proposals it stored, the server's Removes among them; pending
    /// until confirmed. OpenMLS takes them into every commit.
    pub fn commit_change_with_proposals(&mut self) -> Committed {
        self.commit_change(Change::default())
    }

    /// Commits its own leaf with a current core's capabilities, as after an app
    /// update; pending until confirmed.
    pub fn upgrade(&mut self) -> Committed {
        let leaf = LeafNodeParameters::builder()
            .with_capabilities(pause_capabilities())
            .build();
        self.commit_with(Change::default(), leaf)
    }

    fn commit_with(&mut self, change: Change, leaf: LeafNodeParameters) -> Committed {
        let crypto = self.provider.crypto();
        let added: Vec<KeyPackage> = change
            .add
            .iter()
            .map(|bytes| {
                KeyPackageIn::tls_deserialize_exact(bytes.as_slice())
                    .check("KeyPackage parse")
                    .validate(crypto, ProtocolVersion::Mls10)
                    .check("KeyPackage validate")
            })
            .collect();
        let provider = &self.provider;
        let signer = &self.signer;
        let group = self.group.as_mut().check("the device's group");
        let (group_id, epoch) = (group.group_id().to_vec(), group.epoch().as_u64());
        let extensions = change.paused.map(|data| {
            let mut extensions = group.extensions().clone();
            extensions
                .add_or_replace(Extension::Unknown(
                    PAUSE_EXTENSION_TYPE,
                    UnknownExtension(data),
                ))
                .check("0xF0AA");
            let required: Vec<ExtensionType> = extensions
                .iter()
                .map(Extension::extension_type)
                .filter(|kind| matches!(kind, ExtensionType::Unknown(_)))
                .collect();
            extensions
                .add_or_replace(Extension::RequiredCapabilities(
                    RequiredCapabilitiesExtension::new(&required, &[], &[]),
                ))
                .check("required capabilities");
            extensions
        });
        let mut builder = group
            .commit_builder()
            .propose_removals(change.remove)
            .propose_adds(added)
            .leaf_node_parameters(leaf);
        if let Some(extensions) = extensions {
            builder = builder
                .propose_group_context_extensions(extensions)
                .check("GroupContextExtensions");
        }
        let bundle = builder
            .load_psks(provider.storage())
            .check("load PSKs")
            .create_group_info(true)
            .build(provider.rand(), provider.crypto(), signer, |_| true)
            .check("build commit")
            .stage_commit(provider)
            .check("stage commit");
        let (commit, welcome, group_info) = bundle.into_messages();
        Committed {
            group_id,
            epoch,
            commit: wire(&commit),
            welcome: welcome.map(|welcome| wire(&welcome)),
            group_info: wire(&group_info.check("a GroupInfo")),
        }
    }

    /// The group's paused list as this device reads it.
    pub fn paused_set(&self) -> PausedSet {
        let data = self
            .group()
            .extensions()
            .iter()
            .find_map(|extension| match extension {
                Extension::Unknown(PAUSE_EXTENSION_TYPE, data) => Some(data.0.as_slice()),
                _ => None,
            });
        PausedSet::read(data).check("the paused list")
    }

    /// This device's certificate as its leaf carries it.
    pub fn device_credential(&self) -> DeviceCredential {
        DeviceCredential::parse(&self.certificate.encode_to_vec()).check("device credential")
    }

    /// The leaf of `device` in this device's group, if it has one.
    pub fn find_leaf(&self, device: &TestDevice) -> Option<LeafNodeIndex> {
        self.group()
            .members()
            .find(|member| {
                BasicCredential::try_from(member.credential.clone())
                    .is_ok_and(|basic| basic.identity() == device.certificate.encode_to_vec())
            })
            .map(|member| member.index)
    }

    /// Commits the pause of `devices`: their leaves go, their entries come.
    pub fn pause(&mut self, devices: &[&TestDevice]) -> Committed {
        let mut set = self.paused_set();
        let mut remove = Vec::new();
        for device in devices {
            set.pause(device.device_credential()).check("room");
            remove.push(self.find_leaf(device).check("a leaf to pause"));
        }
        self.commit_change(Change {
            remove,
            paused: Some(set.encode()),
            ..Change::default()
        })
    }

    /// Commits a paused list `edit` changes, and nothing else.
    pub fn edit_paused(&mut self, edit: impl FnOnce(&mut PausedSet)) -> Committed {
        let mut set = self.paused_set();
        edit(&mut set);
        self.commit_change(Change {
            paused: Some(set.encode()),
            ..Change::default()
        })
    }

    /// Commits the return of the paused `device` with `key_package`, as a person
    /// who agreed: it adds the device and drops its entry.
    pub fn add_back(&mut self, device: &TestDevice, key_package: Vec<u8>) -> Committed {
        let mut set = self.paused_set();
        assert!(set.drop_entry(&device.device_id), "the device has an entry");
        self.commit_change(Change {
            add: vec![key_package],
            paused: Some(set.encode()),
            ..Change::default()
        })
    }

    /// Puts itself back into the group of `state` with an external commit, as
    /// [`TestDevice::group`]. A leaf it still has there is Removed.
    pub fn rejoin(&mut self, state: &pb::GetRejoinInfoResponse) -> Committed {
        self.rejoin_as(state, self.credential_with_key(), pause_capabilities())
    }

    /// [`TestDevice::rejoin`] with another credential or capabilities, for refusals.
    pub fn rejoin_as(
        &mut self,
        state: &pb::GetRejoinInfoResponse,
        credential: CredentialWithKey,
        capabilities: Capabilities,
    ) -> Committed {
        let provider = &self.provider;
        let MlsMessageBodyIn::GroupInfo(info) =
            MlsMessageIn::tls_deserialize_exact(state.group_info.as_slice())
                .check("GroupInfo parse")
                .extract()
        else {
            panic!("not a GroupInfo");
        };
        let tree = RatchetTreeIn::tls_deserialize_exact(state.ratchet_tree.as_slice())
            .check("ratchet tree parse");
        let group_id = info.group_context().group_id().to_vec();
        let epoch = info.group_context().epoch().as_u64();
        let config = MlsGroupJoinConfig::builder()
            .wire_format_policy(PURE_PLAINTEXT_WIRE_FORMAT_POLICY)
            .use_ratchet_tree_extension(true)
            .build();
        let (group, bundle) = MlsGroup::external_commit_builder()
            .with_ratchet_tree(tree)
            .with_config(config)
            .build_group(provider, info, credential)
            .check("external commit group")
            .leaf_node_parameters(
                LeafNodeParameters::builder()
                    .with_capabilities(capabilities)
                    .build(),
            )
            .load_psks(provider.storage())
            .check("load PSKs")
            .create_group_info(true)
            .use_ratchet_tree_extension(false)
            .build(provider.rand(), provider.crypto(), &self.signer, |_| true)
            .check("build external commit")
            .finalize(provider)
            .check("finalize external commit");
        self.group = Some(group);
        let (commit, _, group_info) = bundle.into_messages();
        Committed {
            group_id,
            epoch,
            commit: wire(&commit),
            welcome: None,
            group_info: wire(&group_info.check("a GroupInfo")),
        }
    }

    /// A commit that only Adds `key_package`, built and signed by hand, so that no
    /// check of the client library runs. Its confirmation and membership tags are
    /// empty words: a server without group secrets cannot verify either.
    pub fn unchecked_add(&self, key_package: &[u8]) -> Vec<u8> {
        const VERSION_AND_PUBLIC_MESSAGE: [u8; 4] = [0, 1, 0, 1];
        const MEMBER: u8 = 1;
        const COMMIT: u8 = 3;
        const INLINE_ADD: [u8; 3] = [1, 0, 1];
        const NO_PATH: u8 = 0;
        let vector = |bytes: &[u8]| {
            VLBytes::new(bytes.to_vec())
                .tls_serialize_detached()
                .check("a variable-size vector")
        };
        let group = self.group();
        let content = [
            vector(group.group_id().as_slice()),
            group.epoch().as_u64().to_be_bytes().to_vec(),
            vec![MEMBER],
            self.leaf().u32().to_be_bytes().to_vec(),
            vector(&[]),
            vec![COMMIT],
            vector(&[&INLINE_ADD, key_package].concat()),
            vec![NO_PATH],
        ]
        .concat();
        let MlsMessageBodyIn::GroupInfo(info) =
            MlsMessageIn::tls_deserialize_exact(self.public_state().group_info.as_slice())
                .check("GroupInfo parse")
                .extract()
        else {
            panic!("not a GroupInfo");
        };
        let context = info
            .group_context()
            .tls_serialize_detached()
            .check("group context");
        let signed = [&VERSION_AND_PUBLIC_MESSAGE[..], &content, &context].concat();
        let signature = self
            .signer
            .sign(&[vector(b"MLS 1.0 FramedContentTBS"), vector(&signed)].concat())
            .check("sign the commit");
        [
            VERSION_AND_PUBLIC_MESSAGE.to_vec(),
            content,
            vector(&signature),
            vector(&[0; 32]),
            vector(&[0; 32]),
        ]
        .concat()
    }

    /// A KeyPackage of a current core.
    pub fn pause_key_package(&self) -> Vec<u8> {
        KeyPackage::builder()
            .leaf_node_capabilities(pause_capabilities())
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

    /// Asks with `Keys.RequestReadd` to be added back into `group_id`; `key_package`
    /// is the one a helper would use.
    pub async fn request_readd(
        &self,
        conn: &Conn,
        group_id: &[u8],
        key_package: Vec<u8>,
    ) -> pb::ReaddOutcome {
        conn.keys()
            .request_readd(authed(
                self.token(),
                pb::RequestReaddRequest {
                    key_packages: vec![key_package],
                    last_resort_key_package: self.pause_key_package(),
                    group_id: group_id.to_vec(),
                    ..Default::default()
                },
            ))
            .await
            .check("RequestReadd")
            .into_inner()
            .outcome()
    }

    /// `Keys.GetRejoinInfo` for `group_id`.
    pub async fn rejoin_info(
        &self,
        conn: &Conn,
        group_id: &[u8],
    ) -> Result<pb::GetRejoinInfoResponse, tonic::Status> {
        conn.keys()
            .get_rejoin_info(authed(
                self.token(),
                pb::GetRejoinInfoRequest {
                    group_id: group_id.to_vec(),
                },
            ))
            .await
            .map(tonic::Response::into_inner)
    }
}

/// `committer` sends `committed`, which must be accepted, and every other member
/// reads it.
pub async fn commit_over_stream(
    committer: &mut TestDevice,
    stream: &mut Stream,
    committed: Committed,
    others: &mut [(&mut TestDevice, &mut Stream)],
) -> u64 {
    let seq = stream.accepted(committed.envelope(&[])).await;
    committer.confirm();
    for (other, stream) in others.iter_mut() {
        assert_eq!(receive(stream, other).await.server_seq, seq);
        stream.sync().await;
    }
    seq
}

/// What the server's commit check says to `commit` from `device`, with nothing
/// saved.
pub async fn check_commit(
    w: &World,
    device: &TestDevice,
    group_id: &[u8],
    commit: Vec<u8>,
) -> Result<AcceptedCommit, HandshakeRejection> {
    let caller = Caller {
        user_id: format!("{}@{}", device.username, device.server_id),
        username: device.username.clone(),
        device_id: device.device_id,
        is_admin: device.username == "akira",
        is_server_admin: device.username == "akira",
        is_service: false,
    };
    let (hub, now) = (w.server.state.hub.clone(), w.server.clock_now());
    let limits = w.server.state.config.limits;
    let group_id = group_id.to_vec();
    w.server
        .state
        .store
        .call(move |conn| {
            let ctx = CommitContext {
                server_id: "chat",
                referee: None,
                now,
                limits,
                hub: &hub,
            };
            GroupState::load(conn, &group_id)?
                .check("the group")
                .check_commit(conn, &caller, &ctx, &commit)
        })
        .await
        .check("check_commit")
}

/// `device`, paused or stuck in `group_id`, returns by itself.
pub async fn return_by_itself(
    conn: &Conn,
    device: &mut TestDevice,
    stream: &mut Stream,
    group_id: &[u8],
) -> u64 {
    let state = device
        .rejoin_info(conn, group_id)
        .await
        .check("GetRejoinInfo");
    let committed = device.rejoin(&state);
    stream.accepted(committed.envelope(&[])).await
}

/// Every device of `w` commits a current core's leaf, so the lobby is past the
/// gate (device-pause: Pause needs every member's app).
pub async fn upgrade_all(w: &mut World) {
    let committed = w.admin.upgrade();
    commit_over_stream(
        &mut w.admin,
        &mut w.admin_stream,
        committed,
        &mut [
            (&mut w.laptop, &mut w.laptop_stream),
            (&mut w.phone, &mut w.phone_stream),
        ],
    )
    .await;
    let committed = w.phone.upgrade();
    commit_over_stream(
        &mut w.phone,
        &mut w.phone_stream,
        committed,
        &mut [
            (&mut w.admin, &mut w.admin_stream),
            (&mut w.laptop, &mut w.laptop_stream),
        ],
    )
    .await;
    let committed = w.laptop.upgrade();
    commit_over_stream(
        &mut w.laptop,
        &mut w.laptop_stream,
        committed,
        &mut [
            (&mut w.admin, &mut w.admin_stream),
            (&mut w.phone, &mut w.phone_stream),
        ],
    )
    .await;
    for stream in [
        &mut w.admin_stream,
        &mut w.laptop_stream,
        &mut w.phone_stream,
    ] {
        stream.sync().await;
    }
}

/// A stream that never opened a call: `device` is offline once this returns.
pub async fn go_offline(
    server: &TestServer,
    conn: &Conn,
    device: &TestDevice,
    stream: &mut Stream,
) {
    *stream = super::messaging::offline(conn, device).await;
    wait_offline(server, device).await;
}

/// `device` authenticates again and connects; its connect-time frames wait in the
/// stream.
pub async fn come_back(conn: &Conn, device: &mut TestDevice, stream: &mut Stream) {
    *stream = super::messaging::reconnect(conn, device).await;
}

/// The next `MembershipUpkeep`; panics on any other frame.
pub async fn next_upkeep(stream: &mut Stream) -> pb::MembershipUpkeep {
    match stream.next().await {
        Out::MembershipUpkeep(upkeep) => upkeep,
        other => panic!("expected a MembershipUpkeep, got {other:?}"),
    }
}

/// [`super::messaging::world`] past the gate, with Bob's phone quiet for 31 days
/// and paused in the lobby by Alice's laptop. The admin and Alice are connected.
pub async fn world_with_paused_phone() -> World {
    world_with_paused_phone_on(TestServer::start().await).await
}

/// [`world_with_paused_phone`] on `server`.
pub async fn world_with_paused_phone_on(server: TestServer) -> World {
    let mut w = quiet_phone_world_on(server).await;
    let committed = w.laptop.pause(&[&w.phone]);
    commit_over_stream(
        &mut w.laptop,
        &mut w.laptop_stream,
        committed,
        &mut [(&mut w.admin, &mut w.admin_stream)],
    )
    .await;
    w
}

/// [`super::messaging::world`] past the gate, with Bob's phone offline for 31 days
/// and every connected device told to pause it, the notices read.
pub async fn quiet_phone_world_on(server: TestServer) -> World {
    let mut w = super::messaging::world_on(server).await;
    upgrade_all(&mut w).await;
    go_offline(&w.server, &w.conn, &w.phone, &mut w.phone_stream).await;
    w.server.clock.advance(QUIET_TIME);
    for (device, stream) in [
        (&mut w.admin, &mut w.admin_stream),
        (&mut w.laptop, &mut w.laptop_stream),
    ] {
        come_back(&w.conn, device, stream).await;
        let upkeep = next_upkeep(stream).await;
        assert_eq!(upkeep.group_id, GROUP_ID);
        assert!(upkeep.quiet.contains(&w.phone.device_ref()));
    }
    w
}
