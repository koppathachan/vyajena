//! External tests for `protocol::service_accounts` (change
//! `service-class-referee`): the account class, the startup reconcile, the
//! `RegisterService` check, the refusals and the offered referee.
//!
//! Cast: the game server `game` holds the referee `referee@game`; Alice is a user
//! on the chat server `chat`; Mallory holds another key.

use protocol::group_membership::GroupKind;
use protocol::service_accounts::{
    AccountClass, OfferedRefereeError, Reconcile, ReconcileError, RegisterServiceError,
    SERVICE_REFUSED_RPCS, ServiceAccountConfig, StoredServiceAccount, check_offered_referee,
    check_register_service, class_conflict, client_allows_add, fingerprint, is_listed,
    may_be_referee, reconcile, refusal_message, server_allows_add,
};

const KEY: [u8; 32] = [7; 32];
const NEW_KEY: [u8; 32] = [8; 32];
const MALLORY_KEY: [u8; 32] = [9; 32];

fn config(username: &str, key: [u8; 32]) -> ServiceAccountConfig {
    ServiceAccountConfig {
        username: username.to_owned(),
        identity_public_key: key,
    }
}

fn stored(username: &str, key: [u8; 32], revoked: bool) -> StoredServiceAccount {
    StoredServiceAccount {
        username: username.to_owned(),
        identity_public_key: key,
        revoked,
    }
}

// spec: service-accounts/service-account-is-provisioned-from-host-config
#[test]
fn a_new_config_section_provisions_the_referee() {
    assert_eq!(
        reconcile(Some(&config("referee", KEY)), None, false),
        Ok(Reconcile::Provision)
    );
    assert_eq!(
        reconcile(
            Some(&config("referee", KEY)),
            Some(&stored("referee", KEY, false)),
            false
        ),
        Ok(Reconcile::Unchanged)
    );
    assert_eq!(reconcile(None, None, false), Ok(Reconcile::Unchanged));
}

// spec: service-accounts/a-server-holds-at-most-one-service-account
#[test]
fn a_second_account_is_refused() {
    assert_eq!(
        reconcile(
            Some(&config("umpire", KEY)),
            Some(&stored("referee", KEY, false)),
            false
        ),
        Err(ReconcileError::SecondAccount {
            existing: "referee".to_owned(),
            configured: "umpire".to_owned(),
        })
    );
    assert_eq!(
        reconcile(
            Some(&config("umpire", KEY)),
            Some(&stored("referee", KEY, true)),
            false
        ),
        Ok(Reconcile::Provision),
        "a revoked account leaves room for a new one"
    );
}

// spec: device-identity/usernames-are-unique-across-account-classes
// spec: service-accounts/a-server-holds-at-most-one-service-account
#[test]
fn a_users_username_cannot_be_the_service_account() {
    assert_eq!(
        reconcile(Some(&config("bob", KEY)), None, true),
        Err(ReconcileError::UsernameIsUser("bob".to_owned()))
    );
}

// spec: service-accounts/rotating-or-revoking-the-service-key
#[test]
fn a_changed_key_rotates_and_a_removed_section_revokes() {
    assert_eq!(
        reconcile(
            Some(&config("referee", NEW_KEY)),
            Some(&stored("referee", KEY, false)),
            false
        ),
        Ok(Reconcile::Rotate {
            old: KEY,
            new: NEW_KEY
        })
    );
    assert_eq!(
        reconcile(None, Some(&stored("referee", KEY, false)), false),
        Ok(Reconcile::Revoke)
    );
    assert_eq!(
        reconcile(None, Some(&stored("referee", KEY, true)), false),
        Ok(Reconcile::Unchanged)
    );
    assert_eq!(
        reconcile(
            Some(&config("referee", KEY)),
            Some(&stored("referee", KEY, true)),
            false
        ),
        Err(ReconcileError::UsernameRevoked("referee".to_owned())),
        "a revoked username is never reused"
    );
}

// spec: service-accounts/service-account-changes-are-audited
#[test]
fn the_audit_fingerprint_is_the_keys_sha256_not_the_key() {
    let print = fingerprint(&KEY);
    assert_eq!(print.len(), 64);
    assert_ne!(print, fingerprint(&NEW_KEY));
    assert!(!print.contains(&"07".repeat(32)));
}

// spec: service-accounts/service-device-registers-without-an-invite
#[test]
fn register_service_needs_the_configured_key_and_subject() {
    let account = stored("referee", KEY, false);
    assert_eq!(
        check_register_service(Some(&account), &KEY, "referee@game", "game"),
        Ok(())
    );
    assert_eq!(
        check_register_service(Some(&account), &MALLORY_KEY, "referee@game", "game"),
        Err(RegisterServiceError::WrongKey)
    );
    assert_eq!(
        check_register_service(Some(&account), &KEY, "mallory@game", "game"),
        Err(RegisterServiceError::WrongSubject)
    );
    assert_eq!(
        check_register_service(None, &KEY, "referee@game", "game"),
        Err(RegisterServiceError::NoAccount)
    );
    assert_eq!(
        check_register_service(
            Some(&stored("referee", KEY, true)),
            &KEY,
            "referee@game",
            "game"
        ),
        Err(RegisterServiceError::NoAccount)
    );
}

// spec: service-accounts/server-refuses-service-accounts-outside-game-play
#[test]
fn the_server_refuses_service_adds_outside_named_and_game_groups() {
    for kind in [GroupKind::System, GroupKind::Channels, GroupKind::Dm] {
        assert!(!server_allows_add(AccountClass::Referee, kind), "{kind:?}");
        assert!(server_allows_add(AccountClass::User, kind), "{kind:?}");
    }
    for kind in [GroupKind::Named, GroupKind::Game] {
        assert!(server_allows_add(AccountClass::Referee, kind), "{kind:?}");
    }
    for rpc in SERVICE_REFUSED_RPCS {
        assert!(!refusal_message(rpc).is_empty());
    }
}

// spec: service-accounts/clients-add-the-referee-only-to-game-groups
#[test]
fn clients_allow_a_service_device_only_with_the_game_marker() {
    assert!(client_allows_add(AccountClass::Referee, true));
    assert!(!client_allows_add(AccountClass::Referee, false));
    assert!(!client_allows_add(AccountClass::Unknown(7), false));
    assert!(client_allows_add(AccountClass::User, false));
}

// spec: service-accounts/clients-learn-the-account-class-with-the-identity-key
#[test]
fn the_wire_class_reads_unspecified_as_user_and_a_flip_conflicts() {
    assert_eq!(AccountClass::from_wire(0), AccountClass::User);
    assert_eq!(AccountClass::from_wire(1), AccountClass::User);
    assert_eq!(AccountClass::from_wire(2), AccountClass::Referee);
    assert_eq!(AccountClass::from_wire(2).to_wire(), 2);
    assert_eq!(
        AccountClass::parse(AccountClass::Referee.as_str()),
        AccountClass::Referee
    );
    assert!(class_conflict(AccountClass::User, AccountClass::Referee));
    assert!(!class_conflict(
        AccountClass::Referee,
        AccountClass::Referee
    ));
}

// spec: service-accounts/account-class-travels-over-federation
#[test]
fn a_peers_changed_class_is_a_conflict() {
    assert!(class_conflict(AccountClass::Referee, AccountClass::User));
    assert!(class_conflict(
        AccountClass::User,
        AccountClass::from_wire(2)
    ));
}

// spec: service-accounts/service-accounts-are-never-listed
#[test]
fn only_users_are_listed() {
    assert!(is_listed(AccountClass::User));
    assert!(!is_listed(AccountClass::Referee));
    assert!(!is_listed(AccountClass::Unknown(5)));
}

// spec: service-accounts/the-referee-lives-on-its-own-game-server
#[test]
fn a_server_never_offers_a_referee_on_itself() {
    assert_eq!(
        check_offered_referee("chat", false, Some("referee@game")),
        Ok(())
    );
    assert_eq!(check_offered_referee("chat", false, None), Ok(()));
    assert_eq!(
        check_offered_referee("chat", false, Some("referee@chat")),
        Err(OfferedRefereeError::OwnServer("referee@chat".to_owned()))
    );
    assert_eq!(
        check_offered_referee("game", true, Some("referee@other")),
        Err(OfferedRefereeError::HoldsServiceAccount)
    );
    assert_eq!(
        check_offered_referee("chat", false, Some("referee")),
        Err(OfferedRefereeError::Malformed("referee".to_owned()))
    );
}

// spec: service-accounts/only-a-service-referee-can-be-named-referee
// spec: service-accounts/the-referee-lives-on-its-own-game-server
#[test]
fn a_client_takes_only_a_referee_class_account_on_another_server() {
    assert!(may_be_referee(
        AccountClass::Referee,
        "referee@game",
        "chat"
    ));
    assert!(!may_be_referee(AccountClass::User, "carol@chat", "chat"));
    assert!(!may_be_referee(AccountClass::User, "carol@game", "chat"));
    assert!(!may_be_referee(
        AccountClass::Referee,
        "referee@chat",
        "chat"
    ));
}
