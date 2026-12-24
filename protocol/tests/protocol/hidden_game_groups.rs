//! External tests for `protocol::hidden_game_groups` (change
//! `service-class-referee`, O9): create authority, the chat subset, the parent's
//! commit rule and the sync plan.
//!
//! Cast: Alice (admin of "Weekend", phone at leaf 0), Bob (leaf 1), Carol (leaf 2),
//! Dan (outside "Weekend"), and the referee `referee@game`.

use std::collections::BTreeSet;

use protocol::group_membership::{
    Committer, GroupKind, Proposal, ProposalKind, ProposalSender, Violation,
};
use protocol::hidden_game_groups::{
    CreateError, HIDDEN_GAME_GROUP_CAPABILITY, Parent, SyncAction, check_create,
    check_game_group_commit_authority, desired_members, may_join, pending_done, sync_plan,
};

const ALICE: &str = "alice@chat";
const BOB: &str = "bob@chat";
const CAROL: &str = "carol@chat";
const DAN: &str = "dan@chat";
const REFEREE: &str = "referee@game";

fn weekend(user: &str) -> bool {
    [ALICE, BOB, CAROL].contains(&user)
}

fn device(user: &'static str, is_admin: bool, leaf_index: u32) -> Committer<'static> {
    Committer {
        user,
        is_admin,
        leaf_index,
    }
}

fn add(target_user: &'static str) -> Proposal<'static> {
    Proposal {
        sender: ProposalSender::Member { leaf_index: 0 },
        kind: ProposalKind::Add { target_user },
    }
}

fn remove(target_user: &'static str) -> Proposal<'static> {
    Proposal {
        sender: ProposalSender::Member { leaf_index: 0 },
        kind: ProposalKind::Remove { target_user },
    }
}

fn set(users: &[&str]) -> BTreeSet<String> {
    users.iter().map(|user| (*user).to_owned()).collect()
}

// spec: hidden-game-groups/each-chat-has-at-most-one-hidden-game-group
#[test]
fn who_may_create_a_chats_game_group() {
    assert_eq!(check_create(GroupKind::Dm, false, true, false), Ok(()));
    assert_eq!(check_create(GroupKind::Named, false, true, true), Ok(()));
    assert_eq!(check_create(GroupKind::System, false, true, true), Ok(()));
    assert_eq!(
        check_create(GroupKind::Named, false, true, false),
        Err(CreateError::NotAllowed)
    );
    assert_eq!(
        check_create(GroupKind::Dm, false, false, false),
        Err(CreateError::NotAllowed)
    );
    assert_eq!(check_create(GroupKind::Channels, false, true, true), Ok(()));
    assert_eq!(
        check_create(GroupKind::Channels, false, true, false),
        Err(CreateError::NotAllowed)
    );
    assert_eq!(
        check_create(GroupKind::Game, false, true, true),
        Err(CreateError::BadParent)
    );
    assert_eq!(
        check_create(GroupKind::Named, true, true, true),
        Err(CreateError::BadParent)
    );
}

// spec: hidden-game-groups/a-hidden-game-group-mirrors-its-chat
#[test]
fn only_chat_members_and_the_referee_may_join() {
    assert!(may_join(BOB, weekend, Some(REFEREE)));
    assert!(may_join(REFEREE, weekend, Some(REFEREE)));
    assert!(!may_join(DAN, weekend, Some(REFEREE)));
    assert!(!may_join("umpire@game", weekend, Some(REFEREE)));
    assert_eq!(
        check_game_group_commit_authority(
            &device(ALICE, true, 0),
            Parent::Admin,
            Some(REFEREE),
            weekend,
            &[add(BOB), add(DAN)],
        )
        .map_err(|error| (error.index, error.violation)),
        Err((1, Violation::AddForAnotherUser))
    );
}

// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
// spec: game-referee/game-group-commit-authority-follows-the-named-group-rule
#[test]
fn a_named_parents_admins_manage_its_game_group() {
    assert_eq!(
        check_game_group_commit_authority(
            &device(ALICE, true, 0),
            Parent::Admin,
            Some(REFEREE),
            weekend,
            &[add(REFEREE), remove(BOB)],
        ),
        Ok(())
    );
    assert!(
        check_game_group_commit_authority(
            &device(CAROL, false, 2),
            Parent::Admin,
            Some(REFEREE),
            weekend,
            &[add(REFEREE)],
        )
        .is_err(),
        "a non-admin of the parent cannot add the referee"
    );
}

// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
#[test]
fn either_dm_user_adds_the_other_and_the_referee() {
    let dm = Parent::Dm {
        users: (ALICE, BOB),
    };
    let pair = |user: &str| user == ALICE || user == BOB;
    assert_eq!(
        check_game_group_commit_authority(
            &device(BOB, false, 1),
            dm,
            Some(REFEREE),
            pair,
            &[add(ALICE), add(REFEREE)],
        ),
        Ok(())
    );
    assert_eq!(
        check_game_group_commit_authority(
            &device(BOB, false, 1),
            dm,
            Some(REFEREE),
            pair,
            &[add(REFEREE), remove(ALICE)],
        ),
        Ok(()),
        "a DM user removes the other user's devices from the game group"
    );
    assert_eq!(
        check_game_group_commit_authority(
            &device(BOB, false, 1),
            dm,
            Some(REFEREE),
            pair,
            &[add(REFEREE), add(DAN)],
        )
        .map_err(|error| (error.index, error.violation)),
        Err((1, Violation::AddForAnotherUser)),
        "the error names the offending proposal in the full list"
    );
    assert!(
        check_game_group_commit_authority(&device(CAROL, false, 2), dm, Some(REFEREE), pair, &[],)
            .is_err(),
        "an outsider commits nothing"
    );
}

// spec: hidden-game-groups/the-games-switch-is-the-only-consent
#[test]
fn the_desired_set_drops_games_off_users_and_adds_the_referee() {
    let desired = desired_members([ALICE, BOB, CAROL], |user| user == BOB, Some(REFEREE));
    assert_eq!(desired, set(&[ALICE, CAROL, REFEREE]));
    assert_eq!(desired_members([ALICE], |_| false, None), set(&[ALICE]));
}

// spec: hidden-game-groups/the-system-keeps-the-game-group-in-sync
#[test]
fn the_sync_plan_adds_missing_and_removes_departed_users() {
    let desired = set(&[ALICE, CAROL, REFEREE]);
    let actual = set(&[ALICE, BOB]);
    assert_eq!(
        sync_plan(&desired, &actual, &BTreeSet::new(), ALICE),
        vec![
            SyncAction::Add(CAROL.to_owned()),
            SyncAction::Add(REFEREE.to_owned()),
            SyncAction::Remove(BOB.to_owned()),
        ]
    );
}

// spec: hidden-game-groups/the-system-keeps-the-game-group-in-sync
#[test]
fn pending_actions_are_not_repeated_and_clear_once_landed() {
    let desired = set(&[ALICE, CAROL]);
    let actual = set(&[ALICE]);
    let pending: BTreeSet<SyncAction> = [SyncAction::Add(CAROL.to_owned())].into();
    assert!(sync_plan(&desired, &actual, &pending, ALICE).is_empty());
    assert!(!pending_done(&SyncAction::Add(CAROL.to_owned()), &actual));
    assert!(pending_done(
        &SyncAction::Add(CAROL.to_owned()),
        &set(&[ALICE, CAROL])
    ));
    assert!(pending_done(&SyncAction::Remove(BOB.to_owned()), &actual));
}

// spec: hidden-game-groups/the-system-keeps-the-game-group-in-sync
#[test]
fn the_syncing_device_never_plans_for_its_own_user() {
    let desired = set(&[BOB]);
    let actual = set(&[ALICE]);
    assert_eq!(
        sync_plan(&desired, &actual, &BTreeSet::new(), ALICE),
        vec![SyncAction::Add(BOB.to_owned())]
    );
}

// spec: hidden-game-groups/hidden-game-groups-need-every-members-app
#[test]
fn the_capability_marker_is_new() {
    assert_eq!(HIDDEN_GAME_GROUP_CAPABILITY, 0xF0A9);
}
