//! admin-roles: the group admin set in `0xF0A1`, the authority it gives, and
//! the version-6 gate.

use protocol::group_membership::{
    ADMIN_EXTENSION_TYPE, ADMIN_SET_EXTENSION_TYPE, AdminSetError, AdminSetGateError,
    CHANNELS_EXTENSION_TYPE, Committer, Proposal, ProposalKind, ProposalSender,
    admin_extension_data, check_admin_set_gate, check_commit_authority, is_group_admin,
    parse_admin_set,
};

// spec: admin-roles/group-admin-set-in-the-group-context
#[test]
fn one_admin_encodes_as_today() {
    assert_eq!(
        admin_extension_data(&["akhil@chat"]),
        b"akhil@chat".to_vec()
    );
    assert_eq!(
        parse_admin_set(b"akhil@chat"),
        Ok(vec!["akhil@chat".to_owned()])
    );
}

// spec: admin-roles/group-admin-set-in-the-group-context
#[test]
fn a_set_is_sorted_newline_joined_and_round_trips() {
    let data = admin_extension_data(&["carol@chat", "akhil@chat", "carol@chat"]);
    assert_eq!(data, b"akhil@chat\ncarol@chat".to_vec());
    assert_eq!(
        parse_admin_set(&data),
        Ok(vec!["akhil@chat".to_owned(), "carol@chat".to_owned()])
    );
}

// spec: admin-roles/group-admin-set-in-the-group-context
#[test]
fn a_malformed_set_is_refused() {
    assert_eq!(parse_admin_set(b""), Err(AdminSetError::Empty));
    assert_eq!(parse_admin_set(b"a@c\na@c"), Err(AdminSetError::Duplicate));
    assert_eq!(parse_admin_set(b"b@c\na@c"), Err(AdminSetError::Unsorted));
    assert_eq!(parse_admin_set(b"\na@c"), Err(AdminSetError::EmptyId));
    assert_eq!(parse_admin_set(&[0xff, 0xfe]), Err(AdminSetError::NotUtf8));
}

// spec: admin-roles/group-admin-set-in-the-group-context
#[test]
fn group_admin_is_membership_in_the_set() {
    let data = admin_extension_data(&["akhil@chat", "bob@chat"]);
    assert!(is_group_admin(Some(&data), "bob@chat"));
    assert!(is_group_admin(Some(&data), "akhil@chat"));
    assert!(!is_group_admin(Some(&data), "carol@chat"));
    assert!(!is_group_admin(None, "akhil@chat"));
    assert!(!is_group_admin(Some(b"b@c\na@c"), "a@c"));
}

fn remove_of(target_user: &str) -> Proposal<'_> {
    Proposal {
        sender: ProposalSender::Member { leaf_index: 0 },
        kind: ProposalKind::Remove { target_user },
    }
}

// spec: group-membership/commit-authority
#[test]
fn a_co_admin_may_commit_and_a_demoted_admin_may_not() {
    let promoted = admin_extension_data(&["akhil@chat", "bob@chat"]);
    let bob = |set: &[u8]| Committer {
        user: "bob@chat",
        is_admin: is_group_admin(Some(set), "bob@chat"),
        leaf_index: 0,
    };
    let proposals = [remove_of("carol@chat")];
    assert_eq!(check_commit_authority(&bob(&promoted), &proposals), Ok(()));
    let demoted = admin_extension_data(&["akhil@chat"]);
    assert!(check_commit_authority(&bob(&demoted), &proposals).is_err());
}

// spec: admin-roles/admin-sets-reach-only-version-6-apps
#[test]
fn the_gate_needs_every_leaf_for_more_than_one_admin() {
    const { assert!(ADMIN_SET_EXTENSION_TYPE >= 0xF000) };
    assert_ne!(ADMIN_SET_EXTENSION_TYPE, ADMIN_EXTENSION_TYPE);
    assert_ne!(ADMIN_SET_EXTENSION_TYPE, CHANNELS_EXTENSION_TYPE);
    let one = admin_extension_data(&["akhil@chat"]);
    let two = admin_extension_data(&["akhil@chat", "bob@chat"]);
    assert_eq!(check_admin_set_gate(&one, false), Ok(()));
    assert_eq!(check_admin_set_gate(&two, true), Ok(()));
    assert_eq!(
        check_admin_set_gate(&two, false),
        Err(AdminSetGateError::OldLeaf)
    );
    assert_eq!(
        check_admin_set_gate(b"", true),
        Err(AdminSetGateError::Invalid(AdminSetError::Empty))
    );
}
