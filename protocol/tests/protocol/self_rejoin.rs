//! External tests for `protocol::self_rejoin` (public API only).
//!
//! Bob's tablet is paused in "Weekend", whose admin is Akira, and returns.

use std::time::Duration;

use protocol::device_identity::{CertificateError, DeviceCredential};
use protocol::device_pause::{PausedSet, PausedSetError};
use protocol::self_rejoin::{
    ExternalCommit, ExternalProposal, MAX_REJOIN_ATTEMPTS, PAUSE_RETURN_LIMIT, Rejoin, RejoinError,
    RejoinFacts, RejoinGroup, check_external_commit,
};

use crate::support::{device, identity_bytes_with_key, identity_public};

const INIT: ExternalProposal = ExternalProposal::ExternalInit;

fn tablet() -> DeviceCredential {
    device("bob", 3)
}

fn remove(device: &DeviceCredential) -> ExternalProposal {
    ExternalProposal::Remove {
        device_id: device.device_id,
    }
}

struct Case {
    group: RejoinGroup,
    every_leaf_capable: bool,
    paused: PausedSet,
    proposals: Vec<ExternalProposal>,
    device: DeviceCredential,
    leaf_key: [u8; 32],
    pinned: Option<[u8; 32]>,
    old_leaf_key: Option<[u8; 32]>,
    is_admin: bool,
    admin_has_leaf: bool,
    facts: RejoinFacts,
}

impl Case {
    /// Bob's paused tablet returns, with what the server knows.
    fn paused() -> Self {
        let mut paused = PausedSet::default();
        paused.pause(tablet()).expect("room in the set");
        Self {
            group: RejoinGroup::Admin,
            every_leaf_capable: true,
            paused,
            proposals: vec![INIT],
            device: tablet(),
            leaf_key: tablet().mls_public_key,
            pinned: Some(identity_public("bob@chat")),
            old_leaf_key: None,
            is_admin: false,
            admin_has_leaf: true,
            facts: RejoinFacts {
                authenticated: Some(tablet().device_id),
                revoked: Some(false),
                past_limit: Some(false),
                in_parent: None,
            },
        }
    }

    /// Bob's tablet has a leaf but fell behind.
    fn wedged() -> Self {
        Self {
            paused: PausedSet::default(),
            proposals: vec![INIT, remove(&tablet())],
            old_leaf_key: Some(tablet().mls_public_key),
            ..Self::paused()
        }
    }

    fn check(&self) -> Result<Rejoin, RejoinError> {
        self.check_with(&self.facts)
    }

    /// What a client answers, which knows none of the server's facts.
    fn check_as_client(&self) -> Result<Rejoin, RejoinError> {
        self.check_with(&RejoinFacts::default())
    }

    fn check_with(&self, facts: &RejoinFacts) -> Result<Rejoin, RejoinError> {
        let paused = self.paused.encode();
        check_external_commit(
            &ExternalCommit {
                group: self.group,
                every_leaf_capable: self.every_leaf_capable,
                paused: Some(&paused),
                proposals: &self.proposals,
                credential: &self.device,
                leaf_signature_key: &self.leaf_key,
                pinned_identity_key: self.pinned.as_ref().map(<[u8; 32]>::as_slice),
                old_leaf_signature_key: self.old_leaf_key.as_ref().map(<[u8; 32]>::as_slice),
                is_admin: self.is_admin,
                admin_has_leaf: self.admin_has_leaf,
            },
            facts,
        )
    }

    /// Asserts that server and client both answer `expected`.
    fn both(&self, expected: Result<Rejoin, RejoinError>) {
        assert_eq!(self.check(), expected);
        assert_eq!(self.check_as_client(), expected);
    }
}

// spec: self-rejoin/return-limit
// spec: self-rejoin/a-waiting-return-never-blocks-the-user
#[test]
fn a_device_returns_alone_for_180_days_and_tries_three_times() {
    assert_eq!(PAUSE_RETURN_LIMIT, Duration::from_secs(180 * 24 * 60 * 60));
    assert_eq!(MAX_REJOIN_ATTEMPTS, 3);
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn a_paused_device_returns_and_a_wedged_one_replaces_its_leaf() {
    for group in [RejoinGroup::Admin, RejoinGroup::Dm, RejoinGroup::HiddenGame] {
        Case {
            group,
            ..Case::paused()
        }
        .both(Ok(Rejoin::Return));
        Case {
            group,
            ..Case::wedged()
        }
        .both(Ok(Rejoin::Resync));
    }
    // A device back since its pause, whose old entry is still listed.
    Case {
        paused: Case::paused().paused,
        ..Case::wedged()
    }
    .both(Ok(Rejoin::Resync));
}

// spec: self-rejoin/who-may-rejoin
// spec: device-pause/pause-needs-every-member-s-app
#[test]
fn an_old_leaf_keeps_self_rejoin_out() {
    for mut case in [Case::paused(), Case::wedged()] {
        case.every_leaf_capable = false;
        case.both(Err(RejoinError::OldLeaf));
    }
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn the_commit_holds_one_external_init_at_most_one_remove_and_nothing_else() {
    let with = |proposals: Vec<ExternalProposal>, expected| {
        Case {
            proposals,
            ..Case::wedged()
        }
        .both(Err(expected));
    };
    let own = remove(&tablet());
    with(vec![own], RejoinError::ExternalInit);
    with(vec![INIT, INIT, own], RejoinError::ExternalInit);
    with(vec![INIT, own, own], RejoinError::TooManyRemoves);
    // An Add (1), a PreSharedKey (4) and a GroupContextExtensions (7).
    for proposal_type in [1, 4, 7] {
        with(
            vec![INIT, own, ExternalProposal::Other { proposal_type }],
            RejoinError::OtherProposal(proposal_type),
        );
    }
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn the_certificate_verifies_against_the_pinned_key_and_names_the_leaf_key() {
    let mut unknown = Case::paused();
    unknown.pinned = None;
    unknown.both(Err(RejoinError::UnknownUser));

    let mut forged = Case::paused();
    forged.pinned = Some(identity_public("mallory@chat"));
    forged.both(Err(RejoinError::Certificate(
        CertificateError::BadSignature,
    )));

    let mut other_key = Case::paused();
    other_key.leaf_key = [8; 32];
    other_key.both(Err(RejoinError::LeafKey));
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn a_device_with_neither_an_entry_nor_a_leaf_is_refused() {
    let mut stranger = Case::paused();
    stranger.paused = PausedSet::default();
    stranger.both(Err(RejoinError::NotAMember));

    // Bob's laptop, while his tablet is paused.
    let laptop = device("bob", 4);
    let mut another = Case::paused();
    another.leaf_key = laptop.mls_public_key;
    another.facts.authenticated = Some(laptop.device_id);
    another.device = laptop;
    another.both(Err(RejoinError::NotAMember));

    // The same device with another certificate than its entry holds.
    let renewed = DeviceCredential::parse(&identity_bytes_with_key("bob", 3, [8; 32]))
        .expect("a valid credential");
    let mut recertified = Case::paused();
    recertified.leaf_key = renewed.mls_public_key;
    recertified.device = renewed;
    recertified.both(Err(RejoinError::NotAMember));

    // An entry, no leaf, and a Remove that names nothing.
    let mut removes_nothing = Case::paused();
    removes_nothing.proposals = vec![INIT, remove(&tablet())];
    removes_nothing.both(Err(RejoinError::NotAMember));
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn the_remove_names_the_devices_own_leaf_with_the_same_key() {
    let mut kept = Case::wedged();
    kept.proposals = vec![INIT];
    kept.both(Err(RejoinError::OldLeafKept));

    for mut case in [Case::wedged(), Case::paused()] {
        case.proposals = vec![INIT, remove(&device("alice", 1))];
        case.both(Err(RejoinError::RemovesAnother));
    }

    let mut other_key = Case::wedged();
    other_key.old_leaf_key = Some([8; 32]);
    other_key.both(Err(RejoinError::OldLeafKey));
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn the_server_checks_the_stream_and_revocation() {
    for wrap in [Case::paused, Case::wedged] {
        let mut stream = wrap();
        stream.facts.authenticated = Some(device("bob", 4).device_id);
        assert_eq!(stream.check(), Err(RejoinError::NotAuthenticatedDevice));
        assert!(stream.check_as_client().is_ok());

        let mut revoked = wrap();
        revoked.facts.revoked = Some(true);
        assert_eq!(revoked.check(), Err(RejoinError::Revoked));
        assert!(revoked.check_as_client().is_ok());
    }
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn a_malformed_paused_list_lets_nobody_in() {
    let case = Case::paused();
    let result = check_external_commit(
        &ExternalCommit {
            group: case.group,
            every_leaf_capable: true,
            paused: Some(&[0xff]),
            proposals: &case.proposals,
            credential: &case.device,
            leaf_signature_key: &case.leaf_key,
            pinned_identity_key: case.pinned.as_ref().map(<[u8; 32]>::as_slice),
            old_leaf_signature_key: None,
            is_admin: false,
            admin_has_leaf: true,
        },
        &case.facts,
    );
    assert_eq!(
        result,
        Err(RejoinError::PausedSet(PausedSetError::Malformed))
    );
}

// spec: self-rejoin/return-setting
#[test]
fn with_the_setting_off_only_admins_dms_and_game_groups_return() {
    let off = |group, is_admin| {
        let mut case = Case::paused();
        case.paused.auto_return = false;
        case.group = group;
        case.is_admin = is_admin;
        case
    };
    off(RejoinGroup::Admin, false).both(Err(RejoinError::ReturnOff));
    off(RejoinGroup::Admin, true).both(Ok(Rejoin::Return));
    off(RejoinGroup::Dm, false).both(Ok(Rejoin::Return));
    off(RejoinGroup::HiddenGame, false).both(Ok(Rejoin::Return));

    let mut wedged = Case::wedged();
    wedged.paused.auto_return = false;
    wedged.both(Ok(Rejoin::Resync));
}

// spec: self-rejoin/return-setting
#[test]
fn a_game_group_waits_for_its_parent() {
    let mut case = Case::paused();
    case.group = RejoinGroup::HiddenGame;
    case.facts.in_parent = Some(false);
    assert_eq!(case.check(), Err(RejoinError::NotInParent));
    assert_eq!(case.check_as_client(), Ok(Rejoin::Return));
    case.facts.in_parent = Some(true);
    assert_eq!(case.check(), Ok(Rejoin::Return));
}

// spec: self-rejoin/return-limit
#[test]
fn past_the_limit_a_person_must_agree() {
    for group in [RejoinGroup::Admin, RejoinGroup::Dm] {
        // The server refuses before the entry is marked, clients cannot know.
        let mut late = Case::paused();
        late.group = group;
        late.facts.past_limit = Some(true);
        assert_eq!(late.check(), Err(RejoinError::PastLimit));
        assert_eq!(late.check_as_client(), Ok(Rejoin::Return));

        // Once marked, everyone refuses.
        assert!(late.paused.require_approval(&tablet().device_id));
        late.both(Err(RejoinError::NeedsApproval));
    }
}

// spec: self-rejoin/return-limit
#[test]
fn the_limit_spares_a_sole_admin_game_groups_and_devices_with_a_leaf() {
    let late = || {
        let mut case = Case::paused();
        case.facts.past_limit = Some(true);
        assert!(case.paused.require_approval(&tablet().device_id));
        case
    };
    let mut admin = late();
    admin.is_admin = true;
    admin.both(Err(RejoinError::NeedsApproval));
    admin.admin_has_leaf = false;
    admin.both(Ok(Rejoin::Return));
    // A DM has no admin, so nobody is exempt there.
    admin.group = RejoinGroup::Dm;
    admin.both(Err(RejoinError::NeedsApproval));

    let mut no_admin_left = late();
    no_admin_left.admin_has_leaf = false;
    no_admin_left.both(Err(RejoinError::NeedsApproval));

    let mut game = late();
    game.group = RejoinGroup::HiddenGame;
    game.both(Ok(Rejoin::Return));

    let wedged = Case {
        facts: late().facts,
        paused: late().paused,
        ..Case::wedged()
    };
    wedged.both(Ok(Rejoin::Resync));
}
