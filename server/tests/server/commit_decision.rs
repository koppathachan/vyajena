//! test-pyramid: The server decides commits over values. Each rule of
//! `membership::decision` over plain values: no database, no MLS group.
//!
//! Cast: the admin (`akhil`), Alice, Bob and Carol on server `chat`.

use protocol::device_identity::DeviceId;
use protocol::group_membership::{
    CHANNELS_EXTENSION_TYPE, Committer, DM_EXTENSION_TYPE, NAMED_EXTENSION_TYPE, ProposalSender,
};
use server::membership::decision::{
    ReviewedKind, ReviewedProposal, check_kind_extension, decide_commit,
};
use server::membership::group::{GroupKind, HandshakeRejection};

const SERVER: &str = "chat";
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
        &by("akhil@chat", true),
        &proposals,
        still_member,
    );
    assert!(is_policy(&result), "{result:?}");

    let proposals = [remove("bob@chat", BOB_TABLET), add("bob@chat", BOB_TABLET)];
    let result = decide_commit(
        &GroupKind::System,
        SERVER,
        &by("akhil@chat", true),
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
        &by("akhil@chat", true),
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
        let admin = decide_commit(&kind, SERVER, &by("akhil@chat", true), &other, nobody);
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
