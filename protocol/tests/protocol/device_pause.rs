//! External tests for `protocol::device_pause` (public API only).
//!
//! Cast: the admin (`akira@chat`, leaf 0), Alice (`alice@chat`, phone at leaf 1)
//! and Bob (`bob@chat`, phone at leaf 2, tablet at leaf 3).

use protocol::device_identity::{CredentialError, DeviceCredential, DeviceId};
use protocol::device_pause::{
    ContextView, DeviceFacts, MAX_PAUSED_DEVICES, PAUSE_EXTENSION_TYPE, PausedChange,
    PausedChangeError, PausedSet, PausedSetError, RemovedLeaf, check_paused_change,
};
use protocol::group_membership::{
    ADMIN_EXTENSION_TYPE, CommitAuthorityError, Committer, NAMED_EXTENSION_TYPE, Proposal,
    ProposalKind, ProposalSender, Violation, check_commit_authority, check_dm_commit_authority,
    check_named_commit_authority,
};
use protocol::hidden_game_groups::{Parent, check_game_group_commit_authority};

use crate::support::{certificate, device, field, flag, identity_bytes, signed};

const ADMIN: Committer<'static> = Committer {
    user: "akira@chat",
    is_admin: true,
    leaf_index: 0,
};
const ALICE: Committer<'static> = Committer {
    user: "alice@chat",
    is_admin: false,
    leaf_index: 1,
};
const BOB: Committer<'static> = Committer {
    user: "bob@chat",
    is_admin: false,
    leaf_index: 2,
};
const TABLET_LEAF: u32 = 3;

fn tablet() -> DeviceCredential {
    device("bob", 3)
}

fn paused(devices: &[DeviceCredential]) -> PausedSet {
    let mut set = PausedSet::default();
    for device in devices {
        set.pause(device.clone()).expect("room in the set");
    }
    set
}

fn marked(devices: &[DeviceCredential]) -> PausedSet {
    let mut set = paused(devices);
    for device in devices {
        assert!(set.require_approval(&device.device_id));
    }
    set
}

/// The encoded entry of device `n` of `user`.
fn entry(user: &str, n: u8) -> Vec<u8> {
    field(2, &field(1, &identity_bytes(user, n)))
}

/// Entries of devices 1 to `count`, in device id order.
fn sorted_entries(count: u16) -> Vec<Vec<u8>> {
    let mut entries: Vec<(DeviceId, Vec<u8>)> = (0..count)
        .map(|n| {
            let auth_key: Vec<u8> = n.to_be_bytes().repeat(16);
            let id = protocol::device_identity::device_id(&auth_key);
            let cert = certificate("bob", &id, &auth_key, &[1; 32]);
            (id, field(2, &field(1, &signed(&cert, &[2; 64]))))
        })
        .collect();
    entries.sort();
    entries.into_iter().map(|(_, bytes)| bytes).collect()
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn the_extension_type_is_private_use_and_its_limit_is_256() {
    assert_eq!(PAUSE_EXTENSION_TYPE, 0xF0AA);
    assert_eq!(MAX_PAUSED_DEVICES, 256);
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn a_group_without_the_extension_has_nobody_paused_and_auto_return_on() {
    let set = PausedSet::read(None).expect("absent reads as the default");
    assert_eq!(set, PausedSet::default());
    assert!(set.auto_return);
    assert_eq!(set.devices().len(), 0);
    assert_eq!(set.encode(), Vec::<u8>::new());
    assert_eq!(PausedSet::read(Some(&[])), Ok(set));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn a_set_encodes_as_the_wire_message_and_reads_back() {
    let (first, second) = {
        let mut both = [("alice", 1), ("bob", 3)];
        both.sort_by_key(|(user, n)| device(user, *n).device_id);
        (both[0], both[1])
    };
    let mut set = paused(&[device(second.0, second.1), device(first.0, first.1)]);
    set.auto_return = false;
    assert!(set.require_approval(&device(second.0, second.1).device_id));

    let marked_entry = [field(1, &identity_bytes(second.0, second.1)), flag(2)].concat();
    let wire = [flag(1), entry(first.0, first.1), field(2, &marked_entry)].concat();
    assert_eq!(set.encode(), wire);
    assert_eq!(PausedSet::parse(&wire), Ok(set));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn malformed_sets_are_refused() {
    let malformed = Err(PausedSetError::Malformed);
    let good = entry("bob", 3);
    assert_eq!(PausedSet::parse(&[0xff]), malformed);
    assert_eq!(PausedSet::parse(&good[..good.len() - 1]), malformed);
    // An unknown field, a default written out, an entry without a certificate.
    assert_eq!(
        PausedSet::parse(&[good.clone(), flag(3)].concat()),
        malformed
    );
    assert_eq!(PausedSet::parse(&[1 << 3, 0]), malformed);
    assert_eq!(PausedSet::parse(&[good, flag(1)].concat()), malformed);
    assert_eq!(PausedSet::parse(&field(2, &[])), malformed);
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn entries_without_a_usable_certificate_are_refused() {
    let auth_key = [9u8; 32];
    let id = protocol::device_identity::device_id(&auth_key);
    let with = |cert: Vec<u8>, signature: &[u8]| {
        PausedSet::parse(&field(2, &field(1, &signed(&cert, signature))))
    };
    let cert = |id: &[u8], auth: &[u8], mls: &[u8]| certificate("bob", id, auth, mls);
    let refused = |error| Err(PausedSetError::Certificate(error));

    assert!(with(cert(&id, &auth_key, &[1; 32]), &[2; 64]).is_ok());
    assert_eq!(
        with(cert(&id, &auth_key, &[1; 31]), &[2; 64]),
        refused(CredentialError::WrongLength)
    );
    assert_eq!(
        with(cert(&id, &auth_key, &[1; 32]), &[2; 63]),
        refused(CredentialError::WrongLength)
    );
    assert_eq!(
        with(cert(&[7; 16], &auth_key, &[1; 32]), &[2; 64]),
        refused(CredentialError::WrongDeviceId)
    );
    assert_eq!(
        with(certificate("", &id, &auth_key, &[1; 32]), &[2; 64]),
        refused(CredentialError::NoUser)
    );
    assert_eq!(
        with(b"not a certificate".to_vec(), &[2; 64]),
        refused(CredentialError::Malformed)
    );
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn unsorted_and_duplicate_entries_are_refused() {
    let entries = sorted_entries(2);
    let backwards = [entries[1].clone(), entries[0].clone()].concat();
    assert_eq!(PausedSet::parse(&backwards), Err(PausedSetError::Unsorted));
    let twice = [entries[0].clone(), entries[0].clone()].concat();
    assert_eq!(PausedSet::parse(&twice), Err(PausedSetError::Duplicate));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn a_set_holds_at_most_256_devices() {
    let entries = sorted_entries(257);
    let mut full = PausedSet::parse(&entries[..256].concat()).expect("256 entries fit");
    assert_eq!(full.devices().len(), 256);
    assert_eq!(
        PausedSet::parse(&entries.concat()),
        Err(PausedSetError::TooMany)
    );
    assert_eq!(full.pause(tablet()), Err(PausedSetError::TooMany));
    // Pausing a listed device again needs no room.
    let listed = full
        .devices()
        .next()
        .map(|entry| entry.credential.clone())
        .expect("an entry");
    assert_eq!(full.pause(listed.clone()), Ok(()));
    assert!(full.drop_entry(&listed.device_id));
    assert!(!full.drop_entry(&listed.device_id));
    assert_eq!(full.pause(tablet()), Ok(()));
}

const PRIVATE: &[u16] = &[ADMIN_EXTENSION_TYPE, NAMED_EXTENSION_TYPE];
const REQUIRED: &[u16] = &[
    ADMIN_EXTENSION_TYPE,
    NAMED_EXTENSION_TYPE,
    PAUSE_EXTENSION_TYPE,
];

/// A commit by `committer` in "Weekend" that leaves the paused list as `after`.
struct Case {
    committer: Committer<'static>,
    is_dm: bool,
    before: Option<PausedSet>,
    after: Option<PausedSet>,
    removed: Vec<(u32, DeviceCredential)>,
    removes_service: bool,
    removed_by_server: bool,
    users_after: Vec<&'static str>,
    added: Vec<DeviceId>,
    leaves: Vec<DeviceId>,
    every_leaf_capable: bool,
    other_context_changed: bool,
    required_before: &'static [u16],
    required_after: &'static [u16],
    facts: DeviceFacts,
}

impl Case {
    fn new(committer: Committer<'static>, before: PausedSet, after: PausedSet) -> Self {
        Self {
            committer,
            is_dm: false,
            before: Some(before),
            after: Some(after),
            removed: Vec::new(),
            removes_service: false,
            removed_by_server: false,
            users_after: vec!["akira@chat", "alice@chat", "bob@chat"],
            added: Vec::new(),
            leaves: Vec::new(),
            every_leaf_capable: true,
            other_context_changed: false,
            required_before: REQUIRED,
            required_after: REQUIRED,
            facts: DeviceFacts::default(),
        }
    }

    /// `committer` pauses Bob's tablet.
    fn pause(committer: Committer<'static>) -> Self {
        Self {
            removed: vec![(TABLET_LEAF, tablet())],
            leaves: vec![tablet().device_id],
            ..Self::new(committer, PausedSet::default(), paused(&[tablet()]))
        }
    }

    fn check(&self) -> Result<Vec<DeviceId>, PausedChangeError> {
        let before = self.before.as_ref().map(PausedSet::encode);
        let after = self.after.as_ref().map(PausedSet::encode);
        let removed: Vec<RemovedLeaf<'_>> = self
            .removed
            .iter()
            .map(|(leaf_index, credential)| RemovedLeaf {
                leaf_index: *leaf_index,
                credential,
                is_service: self.removes_service,
                by_server: self.removed_by_server,
            })
            .collect();
        let view = |paused, required_extensions| ContextView {
            paused,
            private_extensions: PRIVATE,
            required_extensions,
        };
        check_paused_change(
            &PausedChange {
                committer: self.committer,
                is_dm: self.is_dm,
                before: view(before.as_deref(), self.required_before),
                after: view(after.as_deref(), self.required_after),
                other_context_changed: self.other_context_changed,
                every_leaf_capable: self.every_leaf_capable,
                removed: &removed,
                added: &self.added,
                users_after: &self.users_after,
            },
            |id| self.leaves.contains(id),
            |_| self.facts,
        )
    }
}

fn quiet(quiet: bool) -> DeviceFacts {
    DeviceFacts {
        quiet: Some(quiet),
        revoked: Some(false),
        past_limit: Some(false),
    }
}

// spec: device-pause/paused-list-in-the-group-context
// spec: group-membership/commit-authority
#[test]
fn any_member_may_pause_a_quiet_device() {
    for committer in [ADMIN, ALICE] {
        for facts in [quiet(true), DeviceFacts::default()] {
            let mut case = Case::pause(committer);
            case.facts = facts;
            assert_eq!(case.check(), Ok(vec![tablet().device_id]));
        }
    }
    // The first pause in a group brings the extension and its requirement.
    let mut first = Case::pause(ALICE);
    first.before = None;
    first.required_before = &[];
    assert_eq!(first.check(), Ok(vec![tablet().device_id]));

    let mut dm = Case::pause(ALICE);
    dm.is_dm = true;
    assert_eq!(dm.check(), Ok(vec![tablet().device_id]));
}

// spec: group-membership/commit-authority
#[test]
fn an_allowed_pause_passes_commit_authority_and_a_bare_remove_does_not() {
    let by_alice = |kind| Proposal {
        sender: ProposalSender::Member { leaf_index: 1 },
        kind,
    };
    let pause = [
        by_alice(ProposalKind::Pause),
        by_alice(ProposalKind::PausedList),
    ];
    assert_eq!(check_commit_authority(&ALICE, &pause), Ok(()));
    assert_eq!(
        check_dm_commit_authority(&ALICE, ("alice@chat", "bob@chat"), &pause),
        Ok(())
    );
    let bare = [by_alice(ProposalKind::Remove {
        target_user: "bob@chat",
    })];
    assert!(check_commit_authority(&ALICE, &bare).is_err());
    let external = Proposal {
        sender: ProposalSender::Other,
        kind: ProposalKind::Pause,
    };
    assert!(check_commit_authority(&ALICE, &[external]).is_err());
}

// spec: device-pause/a-quiet-device-is-paused
// spec: group-membership/commit-authority
#[test]
fn a_pause_of_a_device_that_is_not_quiet_is_refused() {
    let mut case = Case::pause(ALICE);
    case.facts = quiet(false);
    assert_eq!(case.check(), Err(PausedChangeError::NotQuiet));
}

// spec: device-pause/a-quiet-device-is-paused
#[test]
fn a_revoked_device_is_not_paused() {
    let mut case = Case::pause(ALICE);
    case.facts = DeviceFacts {
        revoked: Some(true),
        ..quiet(true)
    };
    assert_eq!(case.check(), Err(PausedChangeError::PausedRevoked));
}

// spec: device-pause/a-quiet-device-is-paused
#[test]
fn a_device_never_pauses_itself_and_the_referee_is_never_paused() {
    let mut own = Case::pause(BOB);
    own.removed = vec![(BOB.leaf_index, tablet())];
    assert_eq!(own.check(), Err(PausedChangeError::PausedItself));

    let mut referee = Case::pause(ADMIN);
    referee.removes_service = true;
    assert_eq!(referee.check(), Err(PausedChangeError::RefereePaused));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn an_entry_is_added_only_with_the_remove_of_that_leaf() {
    let mut without = Case::pause(ADMIN);
    without.removed.clear();
    assert_eq!(without.check(), Err(PausedChangeError::PausedWithoutRemove));

    let mut another = Case::pause(ADMIN);
    another.removed = vec![(1, device("alice", 1))];
    assert_eq!(another.check(), Err(PausedChangeError::PausedWithoutRemove));

    let mut re_added = Case::pause(ADMIN);
    re_added.added = vec![tablet().device_id];
    assert_eq!(re_added.check(), Err(PausedChangeError::PausedAndAdded));

    let mut other_certificate = Case::pause(ADMIN);
    let changed = crate::support::identity_bytes_with_key("bob", 3, [8; 32]);
    let changed = DeviceCredential::parse(&changed).expect("a valid credential");
    assert_eq!(changed.device_id, tablet().device_id);
    other_certificate.after = Some(paused(&[changed]));
    assert_eq!(
        other_certificate.check(),
        Err(PausedChangeError::WrongCertificate)
    );

    let mut already_marked = Case::pause(ADMIN);
    already_marked.after = Some(marked(&[tablet()]));
    assert_eq!(already_marked.check(), Err(PausedChangeError::BeforeLimit));
}

// spec: device-pause/paused-list-in-the-group-context
// spec: self-rejoin/return-limit
#[test]
fn an_entry_is_dropped_by_an_admin_the_same_user_or_for_a_good_reason() {
    let dropped = |committer| Case::new(committer, paused(&[tablet()]), PausedSet::default());
    let known = |revoked| DeviceFacts {
        revoked: Some(revoked),
        ..DeviceFacts::default()
    };

    for committer in [ADMIN, BOB] {
        let mut case = dropped(committer);
        case.facts = known(false);
        assert_eq!(case.check(), Ok(vec![]));
    }
    let mut stranger = dropped(ALICE);
    stranger.facts = known(false);
    assert_eq!(stranger.check(), Err(PausedChangeError::DropNotAllowed));
    // Nobody is an admin in a DM.
    let mut dm = dropped(ADMIN);
    dm.is_dm = true;
    dm.facts = known(false);
    assert_eq!(dm.check(), Err(PausedChangeError::DropNotAllowed));

    let mut has_leaf = dropped(ALICE);
    has_leaf.facts = known(false);
    has_leaf.leaves = vec![tablet().device_id];
    assert_eq!(has_leaf.check(), Ok(vec![]));
    let mut agreed = dropped(ALICE);
    agreed.facts = known(false);
    agreed.added = vec![tablet().device_id];
    assert_eq!(agreed.check(), Ok(vec![]));

    let mut revoked = dropped(ALICE);
    revoked.facts = known(true);
    assert_eq!(revoked.check(), Ok(vec![]));
    // A client cannot know, and trusts the server that accepted it.
    assert_eq!(dropped(ALICE).check(), Ok(vec![]));
    // Dropping the whole extension is dropping its entries.
    let mut extension_gone = dropped(ALICE);
    extension_gone.after = None;
    extension_gone.facts = known(false);
    assert_eq!(
        extension_gone.check(),
        Err(PausedChangeError::DropNotAllowed)
    );
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn an_eviction_must_drop_the_old_entry() {
    let evict = |after| Case {
        removed: vec![(TABLET_LEAF, tablet())],
        leaves: vec![tablet().device_id],
        ..Case::new(ADMIN, paused(&[tablet()]), after)
    };
    assert_eq!(
        evict(paused(&[tablet()])).check(),
        Err(PausedChangeError::EntryLeftBehind)
    );
    assert_eq!(evict(PausedSet::default()).check(), Ok(vec![]));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn removing_a_person_drops_the_entries_of_all_their_devices() {
    let phone = || device("bob", 2);
    let removed = || {
        let mut case = Case::new(ADMIN, paused(&[tablet()]), paused(&[tablet()]));
        case.removed = vec![(2, phone())];
        case.users_after = vec!["akira@chat", "alice@chat"];
        case.facts = quiet(false);
        case
    };
    let refused = Err(PausedChangeError::PersonLeftBehind);
    assert_eq!(removed().check(), refused);
    // Pausing one device is no cover for removing the other.
    let mut pausing = removed();
    pausing.before = Some(PausedSet::default());
    pausing.removed.push((TABLET_LEAF, tablet()));
    pausing.facts = quiet(true);
    assert_eq!(pausing.check(), refused);

    let mut dropped = removed();
    dropped.after = Some(PausedSet::default());
    assert_eq!(dropped.check(), Ok(vec![]));
    // Bob keeps a leaf, or is added again in the same commit.
    let mut stays = removed();
    stays.users_after.push("bob@chat");
    assert_eq!(stays.check(), Ok(vec![]));
    let mut others_entry = removed();
    let alices = paused(&[device("alice", 4)]);
    others_entry.before = Some(alices.clone());
    others_entry.after = Some(alices);
    assert_eq!(others_entry.check(), Ok(vec![]));

    let mut by_server = removed();
    by_server.removed_by_server = true;
    assert_eq!(by_server.check(), Ok(vec![]));
    let mut own = removed();
    own.committer = BOB;
    assert_eq!(own.check(), Ok(vec![]));
    let mut both_paused = pausing;
    both_paused.after = Some(paused(&[phone(), tablet()]));
    assert_eq!(both_paused.check().map(|paused| paused.len()), Ok(2));

    let mut revoked = removed();
    revoked.facts.revoked = Some(true);
    assert_eq!(revoked.check(), Ok(vec![]));
    // A client does not know, and trusts the server that accepted it.
    let mut unknown = removed();
    unknown.facts = DeviceFacts::default();
    assert_eq!(unknown.check(), Ok(vec![]));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn a_member_who_removes_a_person_drops_that_persons_entries() {
    let phone = || device("bob", 2);
    // The hidden game group of Alice's DM with Bob, whose games went off.
    let removed = || {
        let mut case = Case::new(ALICE, paused(&[tablet()]), PausedSet::default());
        case.is_dm = true;
        case.removed = vec![(2, phone())];
        case.users_after = vec!["alice@chat"];
        case.facts = quiet(false);
        case
    };
    let refused = Err(PausedChangeError::DropNotAllowed);
    assert_eq!(removed().check(), Ok(vec![]));

    let mut kept = removed();
    kept.after = Some(paused(&[tablet()]));
    assert_eq!(kept.check(), Err(PausedChangeError::PersonLeftBehind));

    let mut nobody_removed = removed();
    nobody_removed.removed.clear();
    assert_eq!(nobody_removed.check(), refused);
    let mut a_leaf_stays = removed();
    a_leaf_stays.users_after.push("bob@chat");
    assert_eq!(a_leaf_stays.check(), refused);
    let mut pausing = removed();
    pausing.after = Some(paused(&[phone()]));
    pausing.facts = quiet(true);
    assert_eq!(pausing.check(), refused);
    let mut by_server = removed();
    by_server.removed_by_server = true;
    assert_eq!(by_server.check(), refused);

    let mut others_entry = removed();
    others_entry.before = Some(paused(&[device("akira", 4)]));
    assert_eq!(others_entry.check(), refused);
}

// spec: device-pause/paused-list-in-the-group-context
// spec: group-membership/commit-authority
#[test]
fn dropping_a_persons_entries_needs_the_right_to_remove_them() {
    let evict_bob = [
        Proposal {
            sender: ProposalSender::Member { leaf_index: 1 },
            kind: ProposalKind::Remove {
                target_user: "bob@chat",
            },
        },
        Proposal {
            sender: ProposalSender::Member { leaf_index: 1 },
            kind: ProposalKind::PausedList,
        },
    ];
    let refused = Err(CommitAuthorityError {
        index: 0,
        violation: Violation::RemoveOfAnotherUser,
    });
    assert_eq!(check_named_commit_authority(&ALICE, &evict_bob), refused);
    let in_game = |parent| {
        check_game_group_commit_authority(&ALICE, parent, None, |_: &str| true, &evict_bob)
    };
    assert_eq!(in_game(Parent::Admin), refused);
    let dm = Parent::Dm {
        users: ("alice@chat", "bob@chat"),
    };
    assert_eq!(in_game(dm), Ok(()));
}

// spec: device-pause/paused-list-in-the-group-context
// spec: self-rejoin/return-limit
#[test]
fn needs_approval_is_set_past_the_limit_and_never_cleared() {
    let set = |facts| {
        let mut case = Case::new(ALICE, paused(&[tablet()]), marked(&[tablet()]));
        case.facts = facts;
        case.check()
    };
    let past = |past_limit| DeviceFacts {
        past_limit: Some(past_limit),
        ..DeviceFacts::default()
    };
    assert_eq!(set(past(true)), Ok(vec![]));
    assert_eq!(set(DeviceFacts::default()), Ok(vec![]));
    assert_eq!(set(past(false)), Err(PausedChangeError::BeforeLimit));

    let cleared = Case::new(ADMIN, marked(&[tablet()]), paused(&[tablet()]));
    assert_eq!(cleared.check(), Err(PausedChangeError::ApprovalCleared));
}

// spec: device-pause/paused-list-in-the-group-context
// spec: self-rejoin/return-setting
#[test]
fn only_an_admin_changes_auto_return_and_nobody_in_a_dm() {
    let off = || {
        let mut set = PausedSet::default();
        set.auto_return = false;
        set
    };
    let change = |committer| Case::new(committer, PausedSet::default(), off());
    assert_eq!(change(ADMIN).check(), Ok(vec![]));
    assert_eq!(
        change(BOB).check(),
        Err(PausedChangeError::ReturnSettingByMember)
    );
    let back_on = Case::new(BOB, off(), PausedSet::default());
    assert_eq!(
        back_on.check(),
        Err(PausedChangeError::ReturnSettingByMember)
    );
    let mut dm = change(ADMIN);
    dm.is_dm = true;
    assert_eq!(dm.check(), Err(PausedChangeError::ReturnSettingInDm));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn a_member_changes_nothing_else_in_the_context() {
    let mut other = Case::pause(ALICE);
    other.other_context_changed = true;
    assert_eq!(other.check(), Err(PausedChangeError::OtherContextChanged));
    other.committer = ADMIN;
    assert_eq!(other.check(), Ok(vec![tablet().device_id]));

    const TOO_MANY: &[u16] = &[
        ADMIN_EXTENSION_TYPE,
        NAMED_EXTENSION_TYPE,
        PAUSE_EXTENSION_TYPE,
        0xF0AB,
    ];
    let mut required = Case::pause(ALICE);
    required.required_after = TOO_MANY;
    assert_eq!(
        required.check(),
        Err(PausedChangeError::OtherContextChanged)
    );
    let mut lowered = Case::pause(ALICE);
    lowered.required_before = TOO_MANY;
    assert_eq!(lowered.check(), Err(PausedChangeError::OtherContextChanged));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn the_required_capabilities_name_every_private_extension() {
    let required = |required_after| {
        let mut case = Case::pause(ADMIN);
        case.required_after = required_after;
        case.check()
    };
    assert_eq!(
        required(PRIVATE),
        Err(PausedChangeError::NotRequired(PAUSE_EXTENSION_TYPE))
    );
    assert_eq!(
        required(&[ADMIN_EXTENSION_TYPE, PAUSE_EXTENSION_TYPE]),
        Err(PausedChangeError::NotRequired(NAMED_EXTENSION_TYPE))
    );
}

// spec: device-pause/pause-needs-every-member-s-app
#[test]
fn an_old_leaf_keeps_the_extension_out() {
    let mut case = Case::pause(ADMIN);
    case.every_leaf_capable = false;
    assert_eq!(case.check(), Err(PausedChangeError::OldLeaf));
    // Also an Add of an old leaf to a group that already carries it.
    let mut add = Case::new(ADMIN, PausedSet::default(), PausedSet::default());
    add.every_leaf_capable = false;
    assert_eq!(add.check(), Err(PausedChangeError::OldLeaf));
    // A group without the extension goes on as before.
    add.before = None;
    add.after = None;
    add.required_before = &[];
    add.required_after = &[];
    assert_eq!(add.check(), Ok(vec![]));
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn a_malformed_set_in_a_commit_is_refused() {
    let view = |paused| ContextView {
        paused: Some(paused),
        private_extensions: PRIVATE,
        required_extensions: REQUIRED,
    };
    let change = PausedChange {
        committer: ADMIN,
        is_dm: false,
        before: view(&[]),
        after: view(&[0xff]),
        other_context_changed: false,
        every_leaf_capable: true,
        removed: &[],
        added: &[],
        users_after: &[],
    };
    assert_eq!(
        check_paused_change(&change, |_| false, |_| DeviceFacts::default()),
        Err(PausedChangeError::Malformed(PausedSetError::Malformed))
    );
}
