//! device-pause and self-rejoin on real OpenMLS groups, without a server: the
//! commits the core makes, what goes with them, and what it refuses from others
//! and from the server (`client::membership::pause`, `client::mls::{pause,
//! rejoin}`).

use std::collections::BTreeMap;

use crate::support::Check;
use crate::support::members::{Member, Setup, User, setup, wire};
use client::membership::CommitPlan;
use client::membership::pause::{
    Owed, PausePlan, away_users, member_devices, member_users, plan_upkeep,
};
use client::mls::group as mls_group;
use client::mls::rejoin::{
    Known, RejoinProblem, RejoinState, returns_without_a_person, review_external_commit,
};
use client::mls::verify::{self, LeafProblem};
use client::{AccountClass, UserId};
use openmls::prelude::tls_codec::Deserialize as _;
use openmls::prelude::{LeafNodeIndex, MlsMessageBodyIn, MlsMessageIn};
use openmls_traits::OpenMlsProvider as _;
use protocol::group_membership::PAUSE_EXTENSION_TYPE;
use protocol::self_rejoin::{Rejoin, RejoinError};

type Users = BTreeMap<UserId, Vec<u8>>;

fn pause(leaf: LeafNodeIndex) -> CommitPlan {
    CommitPlan {
        paused: PausePlan {
            pause: vec![leaf],
            ..PausePlan::default()
        },
        ..CommitPlan::default()
    }
}

/// What `by` makes of a member's commit; merged if accepted.
fn review(by: &mut Member, commit: &[u8], users: &Users) -> Result<Vec<[u8; 16]>, LeafProblem> {
    let (staged, committer) = by.stage(commit);
    let result = verify::review_commit(
        by.group(),
        &staged,
        LeafNodeIndex::new(committer),
        None,
        &|user| users.get(user).cloned(),
        &|_| AccountClass::User,
        verify::CommitRule::Group,
    );
    if result.is_ok() {
        by.merge(staged);
    }
    result.map(|review| review.paused)
}

/// The epoch, `external_pub` and ratchet tree of a GroupInfo.
fn read_info(bytes: &[u8]) -> (u64, bool, bool) {
    let MlsMessageBodyIn::GroupInfo(info) = MlsMessageIn::tls_deserialize_exact(bytes)
        .check("GroupInfo")
        .extract()
    else {
        panic!("not a GroupInfo");
    };
    (
        info.epoch().as_u64(),
        info.extensions().external_pub().is_some(),
        info.extensions().ratchet_tree().is_some(),
    )
}

/// Alice's phone paused by Carol, whom Akira follows; with the GroupInfo.
struct Paused {
    setup: Setup,
    info: Vec<u8>,
}

fn paused() -> Paused {
    let mut setup = setup();
    let leaf = setup.carol.leaf_of(&setup.alice);
    let staged = setup.carol.commit(pause(leaf));
    let alice_id = setup.alice.keys.device_id();
    let users = setup.users.clone();
    let seen = review(&mut setup.admin, &staged.commit, &users).check("a pause");
    assert_eq!(seen, vec![alice_id]);
    Paused {
        info: staged.group_info.check("a GroupInfo"),
        setup,
    }
}

/// The state the server hands `device`, read by it.
fn state_for(device: &Member, info: &[u8], from: &Member) -> Result<RejoinState, RejoinProblem> {
    RejoinState::read(info, &from.tree(), &known(device))
}

fn known(device: &Member) -> Known<'_> {
    Known {
        group_id: device.group().group_id().as_slice(),
        group: device.group(),
        user: &device.user,
    }
}

/// An external commit of `device` from that state, unchecked.
fn external_commit(device: &Member, info: &[u8], from: &Member, known_as: &Member) -> Vec<u8> {
    let state = RejoinState::read(info, &from.tree(), &known(known_as)).check("the state");
    state
        .commit(
            device.store.mls(),
            &device.keys.mls_signer(),
            device.credential(),
        )
        .check("an external commit")
        .commit
}

fn review_external(
    by: &mut Member,
    commit: &[u8],
    users: &Users,
) -> Result<verify::CommitReview, LeafProblem> {
    let staged = by.stage_external(commit);
    review_external_commit(
        by.group(),
        &staged,
        &|user| users.get(user).cloned(),
        &|_| AccountClass::User,
    )
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
#[test]
fn a_commit_carries_the_group_info_of_the_epoch_it_creates() {
    let mut setup = setup();
    let staged = setup.carol.commit(CommitPlan {
        force_path: true,
        ..CommitPlan::default()
    });
    let info = staged.group_info.check("a GroupInfo");
    let epoch = setup.carol.group().epoch().as_u64();
    assert_eq!(staged.epoch + 1, epoch);
    assert_eq!(read_info(&info), (epoch, true, false), "without the tree");

    setup.admin.stage_and_merge(&staged.commit);
    let tablet = setup.alice_user.device();
    let staged = setup.admin.commit(CommitPlan {
        adds: vec![tablet.key_package()],
        ..CommitPlan::default()
    });
    let info = staged.group_info.check("a GroupInfo");
    assert_eq!(read_info(&info), (epoch + 1, true, true), "with an Add");
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
// spec: device-pause/pause-needs-every-member-s-app
#[test]
fn group_infos_start_with_the_last_upgrade() {
    let mut setup = setup();
    let old = [User::new("bob").device(), User::new("dora").device()];
    let [mut bob, mut dora] = old;
    let (_, welcome) = setup
        .admin
        .add(vec![bob.old_key_package(), dora.old_key_package()]);
    bob.join(&welcome);
    dora.join(&welcome);
    assert!(!mls_group::own_leaf_is_current(bob.group()));

    let rotate = || CommitPlan {
        force_path: true,
        ..CommitPlan::default()
    };
    let first = bob.commit(rotate());
    assert!(mls_group::own_leaf_is_current(bob.group()));
    assert_eq!(first.group_info, None, "Dora's leaf is still old");
    dora.stage_and_merge(&first.commit);
    let last = dora.commit(rotate());
    assert!(last.group_info.is_some(), "the last upgrade opens the gate");
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn a_member_pauses_a_device_and_every_client_reads_the_same_list() {
    let Paused { setup, .. } = paused();
    let alice_id = setup.alice.keys.device_id();
    for member in [&setup.carol, &setup.admin] {
        assert_eq!(member.paused(), vec![alice_id]);
        assert!(verify::leaf_of(member.group(), &alice_id).is_none());
        let context = member.group().extensions();
        let required = context.required_capabilities().check("required");
        for private in [
            PAUSE_EXTENSION_TYPE,
            protocol::group_membership::ADMIN_EXTENSION_TYPE,
        ] {
            assert!(
                required
                    .extension_types()
                    .contains(&openmls::prelude::ExtensionType::Unknown(private))
            );
        }
    }
}

// spec: device-pause/a-quiet-device-is-paused
#[test]
fn an_upkeep_somebody_else_did_leaves_nothing_to_commit() {
    let mut setup = setup();
    let alice_id = setup.alice.keys.device_id();
    let own = setup.admin.keys.device_id();
    let (_, seen) =
        client::membership::leaf_fingerprint(setup.admin.group(), &alice_id).check("a leaf");
    let owed = Owed {
        quiet: vec![(alice_id, seen)],
        ..Owed::default()
    };
    let plan = |member: &Member, own: &[u8; 16], service: bool| {
        plan_upkeep(member.group(), &owed, own, |_| service).check("a plan")
    };
    let first = plan(&setup.admin, &own, false).check("work");
    assert_eq!(first.pause, vec![setup.admin.leaf_of(&setup.alice)]);
    assert_eq!(plan(&setup.admin, &alice_id, false), None, "never itself");
    assert_eq!(plan(&setup.admin, &own, true), None, "never the referee");

    // Carol was faster.
    let leaf = setup.carol.leaf_of(&setup.alice);
    let staged = setup.carol.commit(pause(leaf));
    setup.admin.stage_and_merge(&staged.commit);
    assert_eq!(plan(&setup.admin, &own, false), None);
}

// spec: device-pause/a-quiet-device-is-paused
#[test]
fn a_device_that_came_back_meanwhile_is_not_paused() {
    let mut setup = setup();
    let alice_id = setup.alice.keys.device_id();
    let (_, seen) =
        client::membership::leaf_fingerprint(setup.admin.group(), &alice_id).check("a leaf");
    let rotated = setup.alice.commit(CommitPlan {
        force_path: true,
        ..CommitPlan::default()
    });
    setup.admin.stage_and_merge(&rotated.commit);
    let owed = Owed {
        quiet: vec![(alice_id, seen)],
        ..Owed::default()
    };
    let own = setup.admin.keys.device_id();
    let plan = plan_upkeep(setup.admin.group(), &owed, &own, |_| false).check("a plan");
    assert_eq!(plan, None);
}

// spec: self-rejoin/who-may-rejoin
// spec: device-pause/paused-list-in-the-group-context
#[test]
fn a_returned_device_loses_its_old_entry_before_it_is_paused_again() {
    let Paused { mut setup, info } = paused();
    let users = setup.users.clone();
    let alice_id = setup.alice.keys.device_id();
    let state = state_for(&setup.alice, &info, &setup.carol).check("the state");
    let pinned = users.get(&setup.alice.user).cloned();
    let credential = setup.alice.credential();
    assert_eq!(
        state.allows(&credential, pinned.as_deref()),
        Ok(Rejoin::Return)
    );
    let commit = external_commit(&setup.alice, &info, &setup.carol, &setup.alice);
    let review_result = review_external(&mut setup.carol, &commit, &users).check("a return");
    assert_eq!(
        review_result.added,
        vec![(setup.alice.user.clone(), alice_id)]
    );
    assert!(review_result.removed.is_empty());
    let staged = setup.carol.stage_external(&commit);
    setup.carol.merge(staged);
    assert_eq!(setup.carol.paused(), vec![alice_id], "still listed");

    let (_, seen) =
        client::membership::leaf_fingerprint(setup.carol.group(), &alice_id).check("a leaf");
    let owed = Owed {
        quiet: vec![(alice_id, seen)],
        ..Owed::default()
    };
    let own = setup.carol.keys.device_id();
    let mut next = || {
        let plan = plan_upkeep(setup.carol.group(), &owed, &own, |_| false).check("a plan");
        if let Some(paused) = plan.clone() {
            setup.carol.commit(CommitPlan {
                paused,
                ..CommitPlan::default()
            });
        }
        plan
    };
    let first = next().check("the drop");
    assert_eq!((first.drop, first.pause.len()), (vec![alice_id], 0));
    let second = next().check("the pause");
    assert_eq!((second.drop.len(), second.pause.len()), (0, 1));
    assert_eq!(next(), None);
    assert_eq!(setup.carol.paused(), vec![alice_id]);
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn a_device_that_fell_behind_replaces_its_own_leaf() {
    let mut setup = setup();
    let alice_id = setup.alice.keys.device_id();
    // Alice missed this commit.
    let staged = setup.carol.commit(CommitPlan {
        force_path: true,
        ..CommitPlan::default()
    });
    let info = staged.group_info.check("a GroupInfo");
    let state = state_for(&setup.alice, &info, &setup.carol).check("the state");
    let users = setup.users.clone();
    let pinned = users.get(&setup.alice.user).cloned();
    assert_eq!(
        state.allows(&setup.alice.credential(), pinned.as_deref()),
        Ok(Rejoin::Resync)
    );
    let commit = external_commit(&setup.alice, &info, &setup.carol, &setup.alice);
    let review_result = review_external(&mut setup.carol, &commit, &users).check("a resync");
    let alice = vec![(setup.alice.user.clone(), alice_id)];
    assert_eq!(review_result.added, alice);
    assert_eq!(review_result.removed, alice);
    assert!(review_result.evicted_users().is_empty());
    let staged = setup.carol.stage_external(&commit);
    setup.carol.merge(staged);
    let leaves = client::membership::leaves_of_user(setup.carol.group(), &setup.alice.user);
    assert_eq!(leaves.len(), 1, "shown once");
}

// spec: self-rejoin/who-may-rejoin
#[test]
fn clients_refuse_an_external_commit_of_a_stranger_or_an_evicted_device() {
    let Paused { mut setup, info } = paused();
    let mallory = User::new("mallory");
    let mut users = setup.users.clone();
    users.insert(mallory.id.clone(), mallory.public());
    let refusal = Err(LeafProblem::Rejoin(RejoinError::NotAMember));

    let commit = external_commit(&mallory.device(), &info, &setup.carol, &setup.alice);
    assert_eq!(review_external(&mut setup.carol, &commit, &users), refusal);

    // Another device of the paused user has no entry of its own.
    let laptop = setup.alice_user.device();
    let commit = external_commit(&laptop, &info, &setup.carol, &setup.alice);
    assert_eq!(review_external(&mut setup.carol, &commit, &users), refusal);

    // Akira removes Alice, whose only device is paused: no entry, no way back.
    let staged = setup.admin.commit(CommitPlan {
        paused: PausePlan {
            drop_users: vec![setup.alice.user.clone()],
            ..PausePlan::default()
        },
        ..CommitPlan::default()
    });
    review(&mut setup.carol, &staged.commit, &users).check("an eviction");
    assert!(setup.carol.paused().is_empty());
    let info = staged.group_info.check("a GroupInfo");
    let commit = external_commit(&setup.alice, &info, &setup.admin, &setup.alice);
    assert_eq!(review_external(&mut setup.carol, &commit, &users), refusal);
}

// spec: self-rejoin/return-limit
#[test]
fn clients_refuse_a_return_that_needs_a_person() {
    let Paused { mut setup, .. } = paused();
    let users = setup.users.clone();
    let alice_id = setup.alice.keys.device_id();
    let owed = Owed {
        needs_approval: vec![alice_id],
        ..Owed::default()
    };
    let own = setup.carol.keys.device_id();
    let plan = plan_upkeep(setup.admin.group(), &owed, &own, |_| false)
        .check("a plan")
        .check("work");
    let staged = setup.admin.commit(CommitPlan {
        paused: plan,
        ..CommitPlan::default()
    });
    review(&mut setup.carol, &staged.commit, &users).check("the mark");
    assert_eq!(
        plan_upkeep(setup.carol.group(), &owed, &own, |_| false).check("a plan"),
        None,
        "marked once"
    );
    let info = staged.group_info.check("a GroupInfo");
    let state = state_for(&setup.alice, &info, &setup.carol).check("the state");
    let pinned = users.get(&setup.alice.user).cloned();
    assert_eq!(
        state.allows(&setup.alice.credential(), pinned.as_deref()),
        Err(RejoinProblem::NotAllowed(RejoinError::NeedsApproval))
    );
    let commit = external_commit(&setup.alice, &info, &setup.carol, &setup.alice);
    assert_eq!(
        review_external(&mut setup.carol, &commit, &users),
        Err(LeafProblem::Rejoin(RejoinError::NeedsApproval))
    );
}

/// Whether `by`, from its own copy alone, puts `device` back with nobody asked.
fn helped(by: &Member, device: &Member, pinned: Option<&Vec<u8>>) -> bool {
    returns_without_a_person(
        by.group(),
        &device.keys.device_id(),
        pinned.map(Vec::as_slice),
        false,
    )
}

/// `by` turns the return setting off; `other` follows.
fn setting_off(by: &mut Member, other: &mut Member) {
    let mut set = mls_group::paused_set(by.group().extensions()).check("the list");
    set.auto_return = false;
    let context = mls_group::with_paused_set(by.group().extensions(), &set).check("a context");
    let staged = by.commit(CommitPlan {
        context: Some(context),
        ..CommitPlan::default()
    });
    other.stage_and_merge(&staged.commit);
}

// spec: group-membership/approved-devices-return-without-a-person
#[test]
fn a_helper_needs_a_leaf_or_an_entry_that_may_return() {
    let whole = setup();
    let alice = whole.users.get(&whole.alice.user);
    assert!(helped(&whole.admin, &whole.alice, alice), "it has a leaf");
    let stranger = whole.alice_user.device();
    assert!(!helped(&whole.admin, &stranger, alice), "never a member");

    let Paused { mut setup, .. } = paused();
    let alice = setup.users.get(&setup.alice.user).cloned();
    assert!(helped(&setup.admin, &setup.alice, alice.as_ref()));
    assert!(!helped(&setup.admin, &setup.alice, None), "no pinned key");
    let mallory = User::new("mallory").public();
    assert!(!helped(&setup.admin, &setup.alice, Some(&mallory)));

    let staged = setup.admin.commit(CommitPlan {
        paused: PausePlan {
            needs_approval: vec![setup.alice.keys.device_id()],
            ..PausePlan::default()
        },
        ..CommitPlan::default()
    });
    setup.carol.stage_and_merge(&staged.commit);
    for helper in [&setup.admin, &setup.carol] {
        assert!(!helped(helper, &setup.alice, alice.as_ref()), "marked");
    }

    // Evicted: its entry is gone.
    let staged = setup.admin.commit(CommitPlan {
        paused: PausePlan {
            drop: vec![setup.alice.keys.device_id()],
            ..PausePlan::default()
        },
        ..CommitPlan::default()
    });
    setup.carol.stage_and_merge(&staged.commit);
    assert!(!helped(&setup.carol, &setup.alice, alice.as_ref()));
}

// spec: group-membership/approved-devices-return-without-a-person
// spec: self-rejoin/return-setting
#[test]
fn with_the_return_setting_off_a_helper_asks_except_for_an_admin() {
    let Paused { mut setup, .. } = paused();
    setting_off(&mut setup.admin, &mut setup.carol);
    let alice = setup.users.get(&setup.alice.user);
    assert!(!helped(&setup.carol, &setup.alice, alice));
    let leaf = setup.carol.leaf_of(&setup.admin);
    setup.carol.commit(pause(leaf));
    let akira = setup.users.get(&setup.admin.user);
    assert!(helped(&setup.carol, &setup.admin, akira));
}

// spec: device-pause/a-paused-device-stays-a-member
#[test]
fn a_paused_person_is_a_member_who_is_away() {
    let Paused { mut setup, .. } = paused();
    let alice = setup.alice.user.clone();
    let alice_id = setup.alice.keys.device_id();
    let group = setup.admin.group();
    assert_eq!(member_users(group).len(), 3);
    assert!(member_devices(group).contains(&(alice.clone(), alice_id)));
    assert_eq!(away_users(group).into_iter().collect::<Vec<_>>(), [alice]);

    // Her tablet is there: she is not away.
    let tablet = setup.alice_user.device();
    setup.admin.add(vec![tablet.key_package()]);
    let group = setup.admin.group();
    assert!(away_users(group).is_empty());
    assert_eq!(member_devices(group).len(), 4);
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn removing_a_person_drops_every_entry_of_theirs() {
    let mut setup = setup();
    let users = setup.users.clone();
    let mut tablet = setup.alice_user.device();
    let (commit, welcome) = setup.alice.add(vec![tablet.key_package()]);
    tablet.join(&welcome);
    setup.admin.stage_and_merge(&commit);
    setup.carol.stage_and_merge(&commit);
    let leaf = setup.carol.leaf_of(&tablet);
    let staged = setup.carol.commit(pause(leaf));
    setup.admin.stage_and_merge(&staged.commit);
    assert_eq!(setup.admin.paused(), vec![tablet.keys.device_id()]);

    // The phone, her last leaf, goes; so does the tablet's entry.
    let phone = setup.admin.leaf_of(&setup.alice);
    let staged = setup.admin.commit(CommitPlan {
        removes: vec![phone],
        ..CommitPlan::default()
    });
    review(&mut setup.carol, &staged.commit, &users).check("the removal");
    assert!(setup.carol.paused().is_empty());
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn clients_refuse_an_entry_for_a_device_that_keeps_its_leaf() {
    let mut setup = setup();
    let users = setup.users.clone();
    let mut set = mls_group::paused_set(setup.carol.group().extensions()).check("the list");
    let credential = client::mls::pause::leaf_credential(
        setup.carol.group().own_leaf_node().check("the own leaf"),
    )
    .check("a certificate");
    set.pause(credential).check("room");
    let context =
        mls_group::with_paused_set(setup.carol.group().extensions(), &set).check("a context");
    let staged = setup.carol.commit(CommitPlan {
        context: Some(context),
        ..CommitPlan::default()
    });
    let refused = review(&mut setup.admin, &staged.commit, &users);
    assert!(
        matches!(refused, Err(LeafProblem::PausedList(_))),
        "{refused:?}"
    );
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn clients_refuse_a_member_changing_the_return_setting() {
    let mut setup = setup();
    let users = setup.users.clone();
    let mut set = mls_group::paused_set(setup.carol.group().extensions()).check("the list");
    set.auto_return = false;
    let context =
        mls_group::with_paused_set(setup.carol.group().extensions(), &set).check("a context");
    let staged = setup.carol.commit(CommitPlan {
        context: Some(context),
        ..CommitPlan::default()
    });
    let refused = review(&mut setup.admin, &staged.commit, &users);
    assert!(
        matches!(refused, Err(LeafProblem::PausedList(_))),
        "{refused:?}"
    );
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
#[test]
fn a_state_that_is_old_or_foreign_is_refused() {
    let Paused { mut setup, info } = paused();
    let old_tree = setup.carol.tree();
    // Alice was in a later epoch than the state is of.
    let staged = setup.carol.commit(CommitPlan {
        force_path: true,
        ..CommitPlan::default()
    });
    setup.admin.stage_and_merge(&staged.commit);
    let refused = RejoinState::read(&info, &old_tree, &known(&setup.admin));
    assert!(
        matches!(refused, Err(RejoinProblem::OldEpoch { state, known }) if state + 1 == known),
        "{refused:?}"
    );
    // A tree of another epoch than the GroupInfo's.
    let refused = state_for(&setup.alice, &info, &setup.carol);
    assert!(
        matches!(refused, Err(RejoinProblem::Unverified(_))),
        "{refused:?}"
    );
    // Another group's state, valid in itself.
    let other = paused();
    let refused = RejoinState::read(&other.info, &other.setup.carol.tree(), &known(&setup.alice));
    assert!(
        matches!(refused, Err(RejoinProblem::OtherGroup)),
        "{refused:?}"
    );
    for (info, tree) in [
        (&b"junk"[..], old_tree.as_slice()),
        (info.as_slice(), &b"junk"[..]),
    ] {
        let refused = RejoinState::read(info, tree, &known(&setup.alice));
        assert!(
            matches!(refused, Err(RejoinProblem::Malformed)),
            "{refused:?}"
        );
    }
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
#[test]
fn a_state_no_member_signed_is_refused() {
    let Paused { setup, .. } = paused();
    // The GroupInfo of the current epoch, signed by a key of no leaf.
    let stranger = User::new("mallory").device();
    let forged = setup
        .carol
        .group()
        .export_group_info(
            setup.carol.store.mls().crypto(),
            &stranger.keys.mls_signer(),
            false,
        )
        .check("a GroupInfo");
    let refused = state_for(&setup.alice, &wire(&forged), &setup.carol);
    assert!(
        matches!(refused, Err(RejoinProblem::Unverified(_))),
        "{refused:?}"
    );
}

// spec: self-rejoin/fresh-group-state-for-a-returning-device
// spec: key-directory/clients-verify-the-identity-chain
#[test]
fn a_state_with_an_unverifiable_leaf_is_refused() {
    let Paused { setup, info } = paused();
    let state = state_for(&setup.alice, &info, &setup.carol).check("the state");
    let check = |users: &Users| {
        state.check(
            &known(&setup.alice),
            &|user| users.get(user).cloned(),
            &|_| AccountClass::User,
        )
    };
    assert_eq!(check(&setup.users), Ok(()));

    let mut changed = setup.users.clone();
    changed.insert(setup.carol.user.clone(), User::new("carol").public());
    assert_eq!(
        check(&changed),
        Err(RejoinProblem::Member(LeafProblem::Unverified(
            "carol@chat".into()
        )))
    );
    let mut unknown = setup.users.clone();
    unknown.remove(&setup.carol.user);
    assert_eq!(
        check(&unknown),
        Err(RejoinProblem::Member(LeafProblem::NotPinned(
            "carol@chat".into()
        )))
    );
}

// spec: self-rejoin/a-device-returns-without-help
#[test]
fn a_staged_return_leaves_the_old_group_whole() {
    let Paused { setup, info } = paused();
    let alice = &setup.alice;
    let group_id = alice.group().group_id().as_slice().to_vec();
    let before = alice.group().epoch();
    let state = state_for(alice, &info, &setup.carol).check("the state");
    let staged = state
        .commit(
            &alice.store.mls().staged(),
            &alice.keys.mls_signer(),
            alice.credential(),
        )
        .check("an external commit");
    assert!(staged.group_info.is_some());
    let load = |provider| {
        mls_group::load(provider, &group_id)
            .check("load")
            .map(|group| group.epoch())
    };
    assert_eq!(load(alice.store.mls()), Some(before));
    assert!(load(&alice.store.mls().staged()) > Some(before));
}
