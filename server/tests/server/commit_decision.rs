//! test-pyramid: The server decides commits over values. Each rule of
//! `membership::decision` over plain values: no database, no MLS group.
//!
//! Cast: the admin (`akira`), Alice, Bob and Carol on server `chat`.

use protocol::device_identity::DeviceId;
use protocol::group_membership::{
    CHANNELS_EXTENSION_TYPE, Committer, DM_EXTENSION_TYPE, NAMED_EXTENSION_TYPE, ProposalSender,
};
use protocol::service_accounts::AccountClass;
use server::membership::decision;
use server::membership::decision::{
    GameParent, ParentRule, ReviewedKind, ReviewedProposal, check_kind_extension,
    decide_game_commit,
};
use server::membership::group::{GroupKind, HandshakeRejection};

const SERVER: &str = "chat";

/// `decision::decide_commit` for a commit without an invite proof.
fn decide_commit(
    kind: &GroupKind,
    server_id: &str,
    committer: &Committer<'_>,
    proposals: &[ReviewedProposal],
    is_member: impl Fn(&DeviceId) -> bool,
) -> Result<(), HandshakeRejection> {
    decision::decide_commit(kind, server_id, committer, proposals, None, is_member)
}

const BOB_PHONE: DeviceId = [2; 16];
const BOB_TABLET: DeviceId = [3; 16];
const CAROL_PHONE: DeviceId = [4; 16];

fn by(user: &str, is_admin: bool) -> Committer<'_> {
    Committer {
        user,
        is_admin,
        leaf_index: 0,
    }
}

fn add(user_id: &str, device_id: DeviceId) -> ReviewedProposal {
    ReviewedProposal {
        sender: ProposalSender::Member { leaf_index: 0 },
        kind: ReviewedKind::Add {
            user_id: user_id.to_owned(),
            device_id,
            class: AccountClass::User,
        },
    }
}

fn add_service(user_id: &str, device_id: DeviceId) -> ReviewedProposal {
    ReviewedProposal {
        sender: ProposalSender::Member { leaf_index: 0 },
        kind: ReviewedKind::Add {
            user_id: user_id.to_owned(),
            device_id,
            class: AccountClass::Referee,
        },
    }
}

fn remove(user_id: &str, device_id: DeviceId) -> ReviewedProposal {
    ReviewedProposal {
        sender: ProposalSender::Member { leaf_index: 0 },
        kind: ReviewedKind::Remove {
            user_id: user_id.to_owned(),
            device_id,
        },
    }
}

fn dm(a: &str, b: &str) -> GroupKind {
    GroupKind::Dm {
        users: (a.to_owned(), b.to_owned()),
        closed_at: None,
    }
}

fn named() -> GroupKind {
    GroupKind::Named { closed_at: None }
}

fn nobody(_: &DeviceId) -> bool {
    false
}

fn is_policy(result: &Result<(), HandshakeRejection>) -> bool {
    matches!(result, Err(HandshakeRejection::PolicyViolation(_)))
}

// spec: test-pyramid/the-server-decides-commits-over-values
// spec: direct-messages/dm-members
#[test]
fn a_peer_add_in_a_dm_is_refused() {
    let proposals = [add("carol@chat", CAROL_PHONE)];
    let result = decide_commit(
        &dm("alice", "bob"),
        SERVER,
        &by("bob@chat", false),
        &proposals,
        nobody,
    );
    assert!(is_policy(&result), "{result:?}");
}

// spec: test-pyramid/the-server-decides-commits-over-values
// spec: direct-messages/dm-members
#[test]
fn a_dm_member_adds_a_device_of_the_other_user() {
    let proposals = [add("alice@chat", [5; 16])];
    let result = decide_commit(
        &dm("alice", "bob"),
        SERVER,
        &by("bob@chat", false),
        &proposals,
        nobody,
    );
    assert_eq!(result, Ok(()));
}

// spec: test-pyramid/the-server-decides-commits-over-values
// spec: group-membership/commit-authority
#[test]
fn a_re_add_without_the_remove_of_the_old_leaf_is_refused() {
    let still_member = |device: &DeviceId| *device == BOB_TABLET;
    let proposals = [add("bob@chat", BOB_TABLET)];
    let result = decide_commit(
        &GroupKind::System,
        SERVER,
        &by("akira@chat", true),
        &proposals,
        still_member,
    );
    assert!(is_policy(&result), "{result:?}");

    let proposals = [remove("bob@chat", BOB_TABLET), add("bob@chat", BOB_TABLET)];
    let result = decide_commit(
        &GroupKind::System,
        SERVER,
        &by("akira@chat", true),
        &proposals,
        still_member,
    );
    assert_eq!(result, Ok(()), "the re-add with its Remove passes");
}

// spec: test-pyramid/the-server-decides-commits-over-values
#[test]
fn the_same_device_added_twice_is_refused() {
    let proposals = [add("bob@chat", BOB_PHONE), add("bob@chat", BOB_PHONE)];
    let result = decide_commit(
        &GroupKind::System,
        SERVER,
        &by("akira@chat", true),
        &proposals,
        nobody,
    );
    assert!(is_policy(&result), "{result:?}");
}

// spec: test-pyramid/the-server-decides-commits-over-values
// spec: group-membership/commit-authority
#[test]
fn in_the_lobby_a_member_adds_only_their_own_devices() {
    let own = [add("bob@chat", BOB_TABLET)];
    let other = [add("carol@chat", CAROL_PHONE)];
    let bob = by("bob@chat", false);
    for kind in [GroupKind::System, named(), GroupKind::Channels] {
        assert_eq!(decide_commit(&kind, SERVER, &bob, &own, nobody), Ok(()));
        let result = decide_commit(&kind, SERVER, &bob, &other, nobody);
        assert!(is_policy(&result), "{kind:?}: {result:?}");
        let admin = decide_commit(&kind, SERVER, &by("akira@chat", true), &other, nobody);
        assert_eq!(admin, Ok(()), "{kind:?}: the admin commits anything");
    }
}

// spec: test-pyramid/the-server-decides-commits-over-values
// spec: group-membership/commit-authority
#[test]
fn a_server_remove_is_committed_by_any_member() {
    let proposals = [ReviewedProposal {
        sender: ProposalSender::Server,
        kind: ReviewedKind::Remove {
            user_id: "carol@chat".to_owned(),
            device_id: CAROL_PHONE,
        },
    }];
    let result = decide_commit(
        &GroupKind::System,
        SERVER,
        &by("bob@chat", false),
        &proposals,
        nobody,
    );
    assert_eq!(result, Ok(()));
}

// spec: test-pyramid/the-server-decides-commits-over-values
// spec: direct-messages/old-apps-never-join-a-dm
// spec: channels/commit-authority-in-the-channels-group
#[test]
fn an_added_leaf_needs_its_group_kinds_extension() {
    let cases = [
        (dm("alice", "bob"), DM_EXTENSION_TYPE),
        (named(), NAMED_EXTENSION_TYPE),
        (GroupKind::Channels, CHANNELS_EXTENSION_TYPE),
    ];
    for (kind, required) in cases {
        assert!(is_policy(&check_kind_extension(&kind, &[])), "{kind:?}");
        assert_eq!(check_kind_extension(&kind, &[0x000a, required]), Ok(()));
    }
    assert_eq!(check_kind_extension(&GroupKind::System, &[]), Ok(()));
}

const REFEREE: &str = "referee@game";
const REFEREE_DEVICE: DeviceId = [9; 16];

fn game() -> GroupKind {
    GroupKind::Game {
        parent_group_id: b"weekend-named-gr".to_vec(),
        closed_at: None,
    }
}

/// "Weekend"'s parent: the admin set's rule, its members, the offered referee.
fn weekend() -> GameParent {
    GameParent {
        rule: ParentRule::Admin,
        members: vec!["akira@chat".into(), "alice@chat".into(), "bob@chat".into()],
        referee: Some(REFEREE.into()),
    }
}

/// The Alice-Bob DM as a game group's parent.
fn alice_bob() -> GameParent {
    GameParent {
        rule: ParentRule::Dm {
            users: ("alice@chat".into(), "bob@chat".into()),
        },
        members: vec!["alice@chat".into(), "bob@chat".into()],
        referee: Some(REFEREE.into()),
    }
}

// spec: service-accounts/server-refuses-service-accounts-outside-game-play
#[test]
fn a_service_device_joins_no_lobby_channels_group_or_dm() {
    let proposals = [add_service("referee@chat", REFEREE_DEVICE)];
    let admin = by("akira@chat", true);
    for kind in [GroupKind::System, GroupKind::Channels, dm("akira", "alice")] {
        let result = decide_commit(&kind, SERVER, &admin, &proposals, nobody);
        assert!(is_policy(&result), "{kind:?}: {result:?}");
    }
    assert_eq!(
        decide_commit(&named(), SERVER, &admin, &proposals, nobody),
        Ok(()),
        "the server cannot tell a named group from a game group"
    );
}

// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
// spec: group-membership/commit-authority
// spec: game-referee/game-group-commit-authority-follows-the-named-group-rule
#[test]
fn a_parent_admin_manages_its_game_group_and_a_member_only_their_own_devices() {
    let parent = weekend();
    let admin = by("akira@chat", true);
    let adds = [
        add("bob@chat", BOB_PHONE),
        add_service(REFEREE, REFEREE_DEVICE),
    ];
    assert_eq!(decide_game_commit(&parent, &admin, &adds, nobody), Ok(()));
    let removes = [remove("bob@chat", BOB_PHONE)];
    assert_eq!(
        decide_game_commit(&parent, &admin, &removes, nobody),
        Ok(())
    );

    let alice = by("alice@chat", false);
    let result = decide_game_commit(&parent, &alice, &[add("bob@chat", BOB_PHONE)], nobody);
    assert!(
        is_policy(&result),
        "a non-admin adds another user: {result:?}"
    );
    assert_eq!(
        decide_game_commit(&parent, &alice, &[add("alice@chat", [6; 16])], nobody),
        Ok(())
    );
    assert!(is_policy(&decide_commit(
        &game(),
        SERVER,
        &admin,
        &adds,
        nobody
    )));
}

// spec: hidden-game-groups/a-hidden-game-group-mirrors-its-chat
#[test]
fn no_outsider_and_no_other_service_device_joins_a_game_group() {
    let admin = by("akira@chat", true);
    let outsider = [add("dan@chat", [7; 16])];
    let result = decide_game_commit(&weekend(), &admin, &outsider, nobody);
    assert!(is_policy(&result), "{result:?}");
    let impostor = [add_service("umpire@game", [8; 16])];
    let result = decide_game_commit(&weekend(), &admin, &impostor, nobody);
    assert!(is_policy(&result), "{result:?}");
    let no_offer = GameParent {
        referee: None,
        ..weekend()
    };
    let referee = [add_service(REFEREE, REFEREE_DEVICE)];
    let result = decide_game_commit(&no_offer, &admin, &referee, nobody);
    assert!(is_policy(&result), "no referee offered: {result:?}");
}

// spec: hidden-game-groups/hidden-game-group-commit-authority-follows-its-parent
// spec: group-membership/commit-authority
#[test]
fn in_a_dm_game_group_either_user_adds_both_users_and_the_referee() {
    let parent = alice_bob();
    let bob = by("bob@chat", false);
    let adds = [
        add("alice@chat", [5; 16]),
        add_service(REFEREE, REFEREE_DEVICE),
    ];
    assert_eq!(decide_game_commit(&parent, &bob, &adds, nobody), Ok(()));
    assert_eq!(
        decide_game_commit(&parent, &bob, &[remove("alice@chat", [5; 16])], nobody),
        Ok(()),
        "the server allows the shape; clients require Alice's games_off"
    );
    let result = decide_game_commit(&parent, &bob, &[add("carol@chat", CAROL_PHONE)], nobody);
    assert!(is_policy(&result), "Carol is not in the DM: {result:?}");
}

// spec: game-referee/game-groups-are-a-distinct-kind
#[test]
fn a_game_groups_added_leaf_needs_the_named_group_extension() {
    assert!(is_policy(&check_kind_extension(&game(), &[])));
    assert_eq!(
        check_kind_extension(&game(), &[NAMED_EXTENSION_TYPE]),
        Ok(())
    );
}

// spec: device-pause/a-quiet-device-is-paused
// spec: group-membership/commit-authority
#[test]
fn any_member_commits_a_pause_but_no_outsider_and_not_the_server() {
    let pause = |sender| {
        [ReviewedKind::Pause, ReviewedKind::PausedList]
            .map(|kind| ReviewedProposal { sender, kind })
    };
    let member = ProposalSender::Member { leaf_index: 0 };
    let decide = |kind: &GroupKind, user: &str, proposals: &[ReviewedProposal]| {
        decide_commit(kind, SERVER, &by(user, false), proposals, |_| true)
    };
    for kind in [
        GroupKind::System,
        named(),
        GroupKind::Channels,
        dm("alice", "bob"),
    ] {
        assert!(decide(&kind, "alice@chat", &pause(member)).is_ok());
        assert!(decide(&kind, "alice@chat", &pause(ProposalSender::Server)).is_err());
    }
    let strangers = decide(&dm("alice", "bob"), "carol@chat", &pause(member));
    assert!(strangers.is_err());

    // The rest of the commit stays under its own rule.
    let mut proposals = pause(member).to_vec();
    proposals.push(remove("bob@chat", BOB_PHONE));
    assert!(decide(&named(), "alice@chat", &proposals).is_err());
    let extensions = ReviewedProposal {
        sender: member,
        kind: ReviewedKind::Other(7),
    };
    assert!(decide(&named(), "alice@chat", &[extensions]).is_err());
}
