//! The checks OpenMLS does not do, on real OpenMLS commits: the client half
//! of commit authority and the certificate and leaf-key checks
//! (client-core task 5.2; `client::mls::verify`). The server refuses such
//! commits first, so these build them with OpenMLS directly and hand them to
//! the same review the engine runs before merging.

use std::collections::BTreeMap;

use crate::support::Check;
use client::AccountClass;
use client::UserId;
use client::identity::DeviceKeys;
use client::identity::certificate;
use client::keystore::MemoryKeyStore;
use client::mls::group as mls_group;
use client::mls::verify::{self, LeafProblem};
use client::store::Store;
use ed25519_dalek::SigningKey;
use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{
    BasicCredential, Credential, ExternalProposal, ExternalSender, KeyPackage, MlsGroup,
    MlsMessageBodyIn, MlsMessageIn, MlsMessageOut, ProcessedMessageContent, Sender,
    SenderExtensionIndex, SignaturePublicKey, StagedCommit, StagedWelcome,
};
use openmls_traits::OpenMlsProvider as _;

const SERVER: &str = "chat";

fn seed() -> [u8; 32] {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).check("randomness");
    bytes
}

/// A device: its own store (OpenMLS state), keys and certificate.
struct Member {
    user: UserId,
    store: Store,
    keys: DeviceKeys,
    signed: Vec<u8>,
    _dir: tempfile::TempDir,
    group: Option<MlsGroup>,
}

struct User {
    id: UserId,
    identity: SigningKey,
}

impl User {
    fn new(name: &str) -> Self {
        Self::new_on(name, SERVER)
    }

    /// A user of a given server (server-federation: a `@peer` user lives on
    /// another `server_id`).
    fn new_on(name: &str, server_id: &str) -> Self {
        Self {
            id: UserId::new(name, server_id),
            identity: SigningKey::from_bytes(&seed()),
        }
    }

    fn public(&self) -> Vec<u8> {
        self.identity.verifying_key().to_bytes().to_vec()
    }

    fn device(&self) -> Member {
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
            _dir: dir,
            group: None,
        }
    }
}

impl Member {
    fn credential(&self) -> openmls::prelude::CredentialWithKey {
        openmls::prelude::CredentialWithKey {
            credential: BasicCredential::new(self.signed.clone()).into(),
            signature_key: self.keys.mls_public().to_vec().into(),
        }
    }

    /// A KeyPackage with this device's certificate, signed by `signer_of`
    /// (normally itself; another device for the wrong-key case).
    fn key_package_signed_by(&self, signer_of: &Member) -> KeyPackage {
        let credential = openmls::prelude::CredentialWithKey {
            credential: BasicCredential::new(self.signed.clone()).into(),
            signature_key: signer_of.keys.mls_public().to_vec().into(),
        };
        KeyPackage::builder()
            .leaf_node_capabilities(mls_group::capabilities())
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

    fn key_package(&self) -> KeyPackage {
        self.key_package_signed_by(self)
    }

    /// Commits Adds of `key_packages` and merges at once (as if accepted).
    fn add(&mut self, key_packages: Vec<KeyPackage>) -> (Vec<u8>, Vec<u8>) {
        let signer = self.keys.mls_signer();
        let provider = self.store.mls();
        let group = self.group.as_mut().check("group");
        let (commit, welcome, _) = group
            .add_members(provider, &signer, &key_packages)
            .check("add_members");
        group.merge_pending_commit(provider).check("merge");
        (wire(&commit), wire(&welcome))
    }

    fn join(&mut self, welcome: &[u8]) {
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
    fn stage(&mut self, commit: &[u8]) -> (StagedCommit, u32) {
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

    fn merge(&mut self, staged: StagedCommit) {
        let provider = self.store.mls();
        self.group
            .as_mut()
            .check("group")
            .merge_staged_commit(provider, staged)
            .check("merge");
    }
}

fn wire(message: &MlsMessageOut) -> Vec<u8> {
    mls_group::wire(message).check("wire")
}

fn server() -> ExternalSender {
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
struct Setup {
    users: BTreeMap<UserId, Vec<u8>>,
    alice_user: User,
    admin: Member,
    alice: Member,
    carol: Member,
    server: ExternalSender,
}

fn setup() -> Setup {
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

fn review(
    setup: &mut Setup,
    commit: &[u8],
    users: &BTreeMap<UserId, Vec<u8>>,
) -> Result<verify::CommitReview, LeafProblem> {
    let (staged, committer) = setup.carol.stage(commit);
    let group = setup.carol.group.as_ref().check("group");
    let server_index = mls_group::pi_sender_index(group.extensions(), &setup.server);
    let result = verify::review_commit(
        group,
        &staged,
        openmls::prelude::LeafNodeIndex::new(committer),
        server_index,
        &|user| users.get(user).cloned(),
        &|_| AccountClass::User,
        None,
    );
    if result.is_ok() {
        setup.carol.merge(staged);
    }
    result
}

// spec: group-membership/commit-authority
#[test]
fn clients_reject_a_member_adding_someone_else() {
    let mut setup = setup();
    let bob = User::new("bob");
    let bob_phone = bob.device();
    let mut users = setup.users.clone();
    users.insert(bob.id.clone(), bob.public());

    // Alice's device commits an Add of Bob's phone: OpenMLS allows it, the
    // rule does not.
    let (commit, _) = setup.alice.add(vec![bob_phone.key_package()]);
    let refused = review(&mut setup, &commit, &users);
    assert!(
        matches!(refused, Err(LeafProblem::Authority(_))),
        "{refused:?}"
    );
}

// spec: group-membership/commit-authority
// spec: group-membership/device-level-membership
#[test]
fn clients_accept_the_admin_adding_a_user_and_a_member_adding_their_own_device() {
    let mut setup = setup();
    let bob = User::new("bob");
    let bob_phone = bob.device();
    let mut users = setup.users.clone();
    users.insert(bob.id.clone(), bob.public());
    let (commit, _) = setup.admin.add(vec![bob_phone.key_package()]);
    let review_result = review(&mut setup, &commit, &users).check("admin adds bob");
    assert_eq!(
        review_result.added,
        vec![(bob.id.clone(), bob_phone_id(&bob_phone))]
    );
    setup.alice.stage_and_merge(&commit);

    // Alice links a tablet: her own device, so she may add it.
    let tablet = setup.alice_user.device();
    let (commit, _) = setup.alice.add(vec![tablet.key_package()]);
    let review_result = review(&mut setup, &commit, &users).check("alice adds her tablet");
    assert_eq!(
        review_result.added,
        vec![(setup.alice.user.clone(), tablet.keys.device_id())]
    );
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[test]
fn a_client_accepts_a_peer_members_leaf_against_a_pinned_identity() {
    let mut setup = setup();
    // Bob lives on another server; his identity key is pinned on first sight
    // (TOFU) — the client's own server served it from the peer's vouch.
    let bob = User::new_on("bob", "game");
    let bob_phone = bob.device();
    let mut users = setup.users.clone();
    users.insert(bob.id.clone(), bob.public());

    // The admin adds bob@game. The @peer leaf is accepted (verified against the
    // pinned key), no longer rejected for naming a user of another server.
    let (commit, _) = setup.admin.add(vec![bob_phone.key_package()]);
    let review_result = review(&mut setup, &commit, &users).check("admin adds bob@game");
    assert_eq!(bob.id.server_id, "game");
    assert_eq!(
        review_result.added,
        vec![(bob.id.clone(), bob_phone_id(&bob_phone))]
    );
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[test]
fn a_client_refuses_a_peer_leaf_it_has_pinned_no_identity_for() {
    let mut setup = setup();
    let bob = User::new_on("bob", "game");
    let bob_phone = bob.device();
    // No pin for bob@game: the client's server vouched no identity for him, so
    // there is nothing to verify his leaf against.
    let users = setup.users.clone();
    let (commit, _) = setup.admin.add(vec![bob_phone.key_package()]);
    let refused = review(&mut setup, &commit, &users);
    assert_eq!(refused, Err(LeafProblem::NotPinned("bob@game".into())));
}

fn bob_phone_id(member: &Member) -> [u8; 16] {
    member.keys.device_id()
}

impl Member {
    fn stage_and_merge(&mut self, commit: &[u8]) {
        let (staged, _) = self.stage(commit);
        self.merge(staged);
    }
}

// spec: group-membership/device-level-membership
#[test]
fn clients_reject_a_genuine_certificate_on_the_wrong_key() {
    let mut setup = setup();
    let bob = User::new("bob");
    let bob_phone = bob.device();
    let other = bob.device();
    let mut users = setup.users.clone();
    users.insert(bob.id.clone(), bob.public());
    // Bob's phone's certificate, with another device's signature key.
    let (commit, _) = setup
        .admin
        .add(vec![bob_phone.key_package_signed_by(&other)]);
    let refused = review(&mut setup, &commit, &users);
    assert_eq!(refused, Err(LeafProblem::WrongKey));
}

// spec: key-directory/clients-verify-the-identity-chain
// spec: group-membership/device-level-membership
#[test]
fn clients_reject_a_certificate_that_does_not_verify_against_the_pinned_key() {
    let mut setup = setup();
    let bob = User::new("bob");
    let bob_phone = bob.device();
    // Carol pinned a different key for Bob.
    let mut users = setup.users.clone();
    users.insert(bob.id.clone(), User::new("bob").public());
    let (commit, _) = setup.admin.add(vec![bob_phone.key_package()]);
    let refused = review(&mut setup, &commit, &users);
    assert_eq!(refused, Err(LeafProblem::Unverified("bob@chat".into())));

    // And with nothing pinned at all the leaf is not accepted either.
    let mut setup = self::setup();
    let users = setup.users.clone();
    let (commit, _) = setup.admin.add(vec![bob_phone.key_package()]);
    let refused = review(&mut setup, &commit, &users);
    assert_eq!(refused, Err(LeafProblem::NotPinned("bob@chat".into())));
}

/// What Carol decides about `commit` with `users` pinned: the review, and
/// whether she may look up the key of a user whose certificate failed.
fn review_with_lookup(
    setup: &mut Setup,
    commit: &[u8],
    users: &BTreeMap<UserId, Vec<u8>>,
    new_keys: &BTreeMap<UserId, Vec<u8>>,
) -> Result<verify::CommitReview, LeafProblem> {
    let (staged, committer) = setup.carol.stage(commit);
    let committer = openmls::prelude::LeafNodeIndex::new(committer);
    let group = setup.carol.group.as_ref().check("group");
    let server_index = mls_group::pi_sender_index(group.extensions(), &setup.server);
    let mut pinned = users.clone();
    loop {
        let result = verify::review_commit(
            group,
            &staged,
            committer,
            server_index,
            &|user| pinned.get(user).cloned(),
            &|_| AccountClass::User,
            None,
        );
        let problem = match result {
            Ok(review) => return Ok(review),
            Err(problem) => problem,
        };
        let Some(user) = verify::key_lookup_allowed(group, committer, &problem) else {
            return Err(problem);
        };
        // The server's answer to `Keys.GetIdentityKeys`.
        match new_keys.get(&user) {
            Some(key) if pinned.get(&user) != Some(key) => {
                pinned.insert(user, key.clone());
            }
            _ => return Err(problem),
        }
    }
}

// spec: key-directory/clients-verify-the-identity-chain
// spec: group-membership/device-level-membership
#[test]
fn an_admin_commit_with_a_reset_users_new_key_passes_after_a_lookup() {
    let mut setup = setup();
    let old_bob = User::new("bob");
    let new_bob = User::new("bob");
    let new_phone = new_bob.device();
    // Carol still has Bob's old key pinned; the server now has his new one.
    let mut users = setup.users.clone();
    users.insert(old_bob.id.clone(), old_bob.public());
    let new_keys: BTreeMap<UserId, Vec<u8>> = [(new_bob.id.clone(), new_bob.public())]
        .into_iter()
        .collect();

    let (commit, _) = setup.admin.add(vec![new_phone.key_package()]);
    let accepted =
        review_with_lookup(&mut setup, &commit, &users, &new_keys).check("admin re-adds bob");
    assert_eq!(
        accepted.added,
        vec![(new_bob.id.clone(), new_phone.keys.device_id())]
    );

    // A lookup that returns the old key again (a forged certificate) does
    // not help.
    let mut setup = self::setup();
    let forged = new_bob.device();
    let mut users = setup.users.clone();
    users.insert(old_bob.id.clone(), old_bob.public());
    let same: BTreeMap<UserId, Vec<u8>> = [(old_bob.id.clone(), old_bob.public())]
        .into_iter()
        .collect();
    let (commit, _) = setup.admin.add(vec![forged.key_package()]);
    let refused = review_with_lookup(&mut setup, &commit, &users, &same);
    assert_eq!(refused, Err(LeafProblem::Unverified("bob@chat".into())));
}

// spec: key-directory/clients-verify-the-identity-chain
#[test]
fn a_non_admin_commit_with_a_changed_key_is_refused_without_a_lookup() {
    let mut setup = setup();
    // Alice's tablet is certified by a new identity key of Alice, which the
    // Server would confirm; Alice's own device commits its Add.
    let new_alice = User::new("alice");
    let tablet = new_alice.device();
    let users = setup.users.clone();
    let new_keys: BTreeMap<UserId, Vec<u8>> = [(new_alice.id.clone(), new_alice.public())]
        .into_iter()
        .collect();
    let (commit, _) = setup.alice.add(vec![tablet.key_package()]);
    let refused = review_with_lookup(&mut setup, &commit, &users, &new_keys);
    assert_eq!(refused, Err(LeafProblem::Unverified("alice@chat".into())));
}

/// Alice's DM with Bob, with Bob's device in it, as Alice's device has it.
fn dm_of_alice_and_bob() -> (BTreeMap<UserId, Vec<u8>>, Member, ExternalSender) {
    let (alice_user, bob_user) = (User::new("alice"), User::new("bob"));
    let mut alice = alice_user.device();
    let bob = bob_user.device();
    let server = server();
    alice.group = Some(
        mls_group::create_dm(
            alice.store.mls(),
            &alice.keys.mls_signer(),
            alice.credential(),
            mls_group::new_group_id().check("group id"),
            server.clone(),
            ("alice@chat", "bob@chat"),
        )
        .check("create a DM"),
    );
    alice.add(vec![bob.key_package()]);
    let users = [&alice_user, &bob_user]
        .iter()
        .map(|u| (u.id.clone(), u.public()))
        .collect();
    (users, alice, server)
}

// spec: direct-messages/dm-members
#[test]
fn a_dm_welcome_names_its_two_users_and_nobody_else_joins_it() {
    let (users, alice, _server) = dm_of_alice_and_bob();
    let group = alice.group.as_ref().check("group");
    let pinned = |user: &UserId| users.get(user).cloned();
    // Bob's core finds itself in it, with Alice as the peer.
    let peer = verify::check_dm_welcome(
        group.members(),
        group.extensions(),
        &UserId::new("bob", SERVER),
        &pinned,
        &|_| AccountClass::User,
    )
    .check("Bob checks the DM");
    assert_eq!(peer, UserId::new("alice", SERVER));
    // Carol's core refuses a Welcome to a DM that does not name her.
    let refused = verify::check_dm_welcome(
        group.members(),
        group.extensions(),
        &UserId::new("carol", SERVER),
        &pinned,
        &|_| AccountClass::User,
    );
    assert!(matches!(refused, Err(LeafProblem::Context(_))));
    // And a main-group check refuses a DM's context (no admin extension).
    assert!(matches!(
        verify::check_welcome(group.members(), group.extensions(), &pinned, &|_| {
            AccountClass::User
        }),
        Err(LeafProblem::Context(_))
    ));
}

// spec: service-accounts/clients-add-the-referee-only-to-game-groups
// spec: direct-messages/no-dm-with-a-service-account
#[test]
fn a_dm_with_a_service_account_is_refused() {
    let (users, alice, _server) = dm_of_alice_and_bob();
    let group = alice.group.as_ref().check("group");
    let pinned = |user: &UserId| users.get(user).cloned();
    let alice_is_a_service = |user: &UserId| {
        if *user == UserId::new("alice", SERVER) {
            AccountClass::Referee
        } else {
            AccountClass::User
        }
    };
    let refused = verify::check_dm_welcome(
        group.members(),
        group.extensions(),
        &UserId::new("bob", SERVER),
        &pinned,
        &alice_is_a_service,
    );
    assert!(
        refused.is_err(),
        "Bob's core joins no DM with a service account"
    );
}

// spec: group-membership/commit-authority
#[test]
fn in_a_dm_a_member_adds_the_peers_device_but_removes_only_its_own() {
    use openmls_traits::OpenMlsProvider as _;
    let (mut users, mut alice, server) = dm_of_alice_and_bob();
    // Bob, reset since, now certifies devices with a new key.
    let bob_user = User::new("bob");
    users.insert(bob_user.id.clone(), bob_user.public());
    // Alice adds a device of Bob: allowed.
    let tablet = bob_user.device();
    let signer = alice.keys.mls_signer();
    let provider = alice.store.mls();
    let group = alice.group.as_mut().check("group");
    let (commit, welcome, _) = group
        .add_members(provider, &signer, &[tablet.key_package()])
        .check("add Bob's tablet");
    let _ = (wire(&commit), wire(&welcome));
    let staged = group.pending_commit().check("pending");
    let server_index = mls_group::pi_sender_index(group.extensions(), &server);
    let review = verify::review_commit(
        group,
        staged,
        group.own_leaf_index(),
        server_index,
        &|user| users.get(user).cloned(),
        &|_| AccountClass::User,
        None,
    );
    assert!(review.is_ok(), "{review:?}");
    group
        .clear_pending_commit(provider.storage())
        .check("clear");
    // Alice removes Bob's device: refused, only Bob may.
    let bobs_leaf = verify::members(group)
        .into_iter()
        .find(|(_, claim)| claim.claimed.user.username == "bob")
        .map(|(leaf, _)| openmls::prelude::LeafNodeIndex::new(leaf))
        .check("Bob's leaf");
    group
        .remove_members(provider, &signer, &[bobs_leaf])
        .check("remove Bob");
    let staged = group.pending_commit().check("pending");
    let review = verify::review_commit(
        group,
        staged,
        group.own_leaf_index(),
        server_index,
        &|user| users.get(user).cloned(),
        &|_| AccountClass::User,
        None,
    );
    assert!(
        matches!(review, Err(LeafProblem::Authority(_))),
        "{review:?}"
    );
}

/// An external sender named `server_id` with the key `signer` signs with.
fn sender_with(signer: &Member, server_id: &str) -> ExternalSender {
    ExternalSender::new(
        SignaturePublicKey::from(signer.keys.mls_public().to_vec()),
        Credential::from(BasicCredential::new(server_id.as_bytes().to_vec())),
    )
}

/// Akira's group with `members`, its external sender `server`: a game group
/// with `admins`, or a plain one.
fn group_homed_by(
    server: &ExternalSender,
    game: bool,
    admins: &[&str],
    members: &mut [&mut Member],
) -> Member {
    let mut akira = User::new("akira").device();
    let id = mls_group::new_group_id().check("group id");
    let (mls, signer) = (akira.store.mls(), akira.keys.mls_signer());
    let credential = akira.credential();
    let group = if game {
        let admins: Vec<String> = admins.iter().map(|a| (*a).to_owned()).collect();
        mls_group::create_hidden_game(mls, &signer, credential, id, server.clone(), &admins)
    } else {
        mls_group::create(mls, &signer, credential, id, server.clone(), admins[0])
    };
    akira.group = Some(group.check("create"));
    if !members.is_empty() {
        let (_, welcome) = akira.add(members.iter().map(|m| m.key_package()).collect());
        for member in members {
            member.join(&welcome);
        }
    }
    akira
}

// spec: server-federation/the-homes-own-proposals-reach-its-peers
#[test]
fn only_the_home_of_a_game_group_counts_as_its_server() {
    let keys = User::new("server").device();
    let (home, own) = (sender_with(&keys, "chat"), sender_with(&keys, "game"));
    let index = |game: bool, admins: &[&str], own: &ExternalSender| {
        let akira = group_homed_by(&home, game, admins, &mut []);
        mls_group::home_sender_index(akira.group.check("group").extensions(), own)
    };
    assert_eq!(index(true, &["akira@chat"], &home), Some(0), "own server");
    assert_eq!(index(true, &["akira@chat", "bob@chat"], &own), Some(0));
    assert_eq!(
        index(true, &["akira@chat", "bob@third"], &own),
        None,
        "admins on another server than the sender names"
    );
    assert_eq!(
        index(false, &["akira@chat"], &own),
        None,
        "only a game group is homed by a linked server"
    );
}

// A player who is no admin commits the home's Remove of a revoked device; the
// referee, whose own server is not the home, accepts that commit.
//
// spec: server-federation/the-homes-own-proposals-reach-its-peers
#[test]
fn the_referee_accepts_a_players_commit_of_the_homes_remove() {
    let keys = User::new("server").device();
    let home = sender_with(&keys, "chat");
    let bob_user = User::new("bob");
    let carol_user = User::new("carol");
    let referee_user = User::new_on("referee", "game");
    let (mut bob, mut revoked, mut referee) = (
        bob_user.device(),
        carol_user.device(),
        referee_user.device(),
    );
    group_homed_by(
        &home,
        true,
        &["akira@chat"],
        &mut [&mut bob, &mut revoked, &mut referee],
    );

    let group = bob.group.as_ref().check("group");
    let proposal = ExternalProposal::new_remove::<openmls_rust_crypto::OpenMlsRustCrypto>(
        revoked.group.as_ref().check("group").own_leaf_index(),
        group.group_id().clone(),
        group.epoch(),
        &keys.keys.mls_signer(),
        SenderExtensionIndex::new(0),
    )
    .check("the server's Remove");
    let proposal = wire(&proposal);
    for member in [&mut bob, &mut referee] {
        let message = MlsMessageIn::tls_deserialize_exact(proposal.as_slice())
            .check("proposal")
            .try_into_protocol_message()
            .check("protocol message");
        let group = member.group.as_mut().check("group");
        let processed = group
            .process_message(member.store.mls(), message)
            .check("process");
        let ProcessedMessageContent::ProposalMessage(queued) = processed.into_content() else {
            panic!("not a proposal");
        };
        group
            .store_pending_proposal(member.store.mls().storage(), *queued)
            .check("store");
    }
    let (commit, _, _) = bob
        .group
        .as_mut()
        .check("group")
        .commit_to_pending_proposals(bob.store.mls(), &bob.keys.mls_signer())
        .check("commit");

    let (staged, committer) = referee.stage(&wire(&commit));
    let group = referee.group.as_ref().check("group");
    let own = sender_with(&referee, "game");
    let review = |server| {
        verify::review_commit(
            group,
            &staged,
            openmls::prelude::LeafNodeIndex::new(committer),
            server,
            &|_| None,
            &|_| AccountClass::User,
            None,
        )
    };
    let accepted = review(mls_group::home_sender_index(group.extensions(), &own));
    assert_eq!(accepted.check("accepted").removed.len(), 1);
    assert!(
        matches!(review(None), Err(LeafProblem::Authority(_))),
        "a Remove from an unknown external sender is refused"
    );
}
