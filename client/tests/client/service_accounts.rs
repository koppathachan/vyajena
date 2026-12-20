//! service-accounts on the device (change `service-class-referee`): the class
//! pinned with the identity key, the lists that leave service accounts out, the
//! Adds and messages accepted from one, and who may be named referee. Fast: no
//! server.

use std::time::{Duration, SystemTime};

use client::engine::step::hidden::{
    HiddenContent, accepts_from, add_allowed, keeps, listed, referee_applies,
};
use client::keystore::MemoryKeyStore;
use client::messaging::{Decoded, decode, encode_hidden_settings};
use client::store::PinOutcome;
use client::{AccountClass, Member, UserId};

const KEY: [u8; 32] = [1; 32];
const OTHER_KEY: [u8; 32] = [2; 32];

fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

// spec: service-accounts/clients-learn-the-account-class-with-the-identity-key
#[test]
fn the_class_is_pinned_with_the_identity_key() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &keys);
    assert_eq!(
        store.pinned_class("ref@game").expect("class"),
        AccountClass::User,
        "a user not pinned yet reads as a user"
    );
    let first = store
        .pin_identity("ref@game", &KEY, AccountClass::Referee, now())
        .expect("pin");
    assert_eq!(first, PinOutcome::Pinned);
    assert_eq!(
        store.pinned_class("ref@game").expect("class"),
        AccountClass::Referee
    );
    let again = store
        .pin_identity("ref@game", &KEY, AccountClass::Referee, now())
        .expect("pin");
    assert_eq!(again, PinOutcome::Matches);
}

// spec: service-accounts/clients-learn-the-account-class-with-the-identity-key
#[test]
fn a_class_flip_is_treated_like_a_changed_identity_key() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &keys);
    store
        .pin_identity("bob@home", &KEY, AccountClass::User, now())
        .expect("pin");
    let flipped = store
        .pin_identity("bob@home", &KEY, AccountClass::Referee, now())
        .expect("pin");
    assert_eq!(flipped, PinOutcome::Changed, "a flip warns and blocks adds");
    assert_eq!(
        store.pinned_class("bob@home").expect("class"),
        AccountClass::User,
        "the pinned class stands until the flip is accepted"
    );
    let pinned = store
        .pinned_identity_key("bob@home")
        .expect("read")
        .expect("pinned");
    assert_eq!(pinned.pending_class, Some(AccountClass::Referee));
    assert!(
        store
            .accept_identity_key("bob@home", &KEY, now())
            .expect("accept"),
        "the user accepts the flip like a changed key"
    );
    assert_eq!(
        store.pinned_class("bob@home").expect("class"),
        AccountClass::Referee
    );
}

// spec: service-accounts/clients-learn-the-account-class-with-the-identity-key
#[test]
fn a_changed_key_keeps_the_class_and_the_old_api_pins_a_user() {
    let keys = MemoryKeyStore::new();
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &keys);
    store
        .pin_identity_key("carol@home", &KEY, now())
        .expect("pin");
    assert_eq!(
        store.pinned_class("carol@home").expect("class"),
        AccountClass::User
    );
    let changed = store
        .pin_identity_key("carol@home", &OTHER_KEY, now())
        .expect("pin");
    assert_eq!(changed, PinOutcome::Changed);
    assert!(
        store
            .accept_identity_key("carol@home", &OTHER_KEY, now())
            .expect("accept")
    );
    assert_eq!(
        store.pinned_class("carol@home").expect("class"),
        AccountClass::User
    );
}

// spec: service-accounts/service-accounts-are-never-listed
#[test]
fn service_accounts_are_left_out_of_every_list() {
    let member = |user: &str| Member {
        user: UserId::parse(user).expect("user id"),
        device: [3; 16],
    };
    let members = vec![
        member("alice@home"),
        member("ref@game"),
        member("bob@home"),
        member("odd@home"),
    ];
    let class_of = |m: &Member| match m.user.to_string().as_str() {
        "ref@game" => AccountClass::Referee,
        "odd@home" => AccountClass::Unknown(9),
        _ => AccountClass::User,
    };
    let shown: Vec<String> = listed(members, class_of)
        .into_iter()
        .map(|m| m.user.to_string())
        .collect();
    assert_eq!(shown, ["alice@home", "bob@home"]);
}

// spec: service-accounts/clients-add-the-referee-only-to-game-groups
#[test]
fn a_service_device_is_added_only_to_a_game_group() {
    assert!(add_allowed(AccountClass::User, false));
    assert!(add_allowed(AccountClass::User, true));
    assert!(add_allowed(AccountClass::Referee, true));
    assert!(
        !add_allowed(AccountClass::Referee, false),
        "no service device in a chat, DM or the lobby"
    );
    assert!(!add_allowed(AccountClass::Unknown(7), false));
}

// spec: service-accounts/clients-accept-only-referee-messages-from-a-service-account
#[test]
fn only_a_referee_hello_is_read_from_a_service_account() {
    assert!(accepts_from(AccountClass::User, false));
    assert!(accepts_from(AccountClass::Referee, true));
    assert!(
        !accepts_from(AccountClass::Referee, false),
        "text, media, profiles and game events from the referee are dropped"
    );
    assert!(!accepts_from(AccountClass::Unknown(5), false));
    assert!(keeps(HiddenContent::Referee));
    assert!(!keeps(HiddenContent::Other));
}

// spec: service-accounts/only-a-service-referee-can-be-named-referee
#[test]
fn only_a_referee_class_account_can_be_named_referee() {
    assert!(referee_applies(
        AccountClass::Referee,
        "ref@game",
        "alice@home",
        "home"
    ));
    assert!(
        !referee_applies(AccountClass::User, "bob@game", "alice@home", "home"),
        "a user named referee is ignored"
    );
    assert!(
        referee_applies(AccountClass::User, "ref@game", "ref@game", "game"),
        "the referee's own core applies its own naming"
    );
}

// spec: service-accounts/the-referee-lives-on-its-own-game-server
#[test]
fn a_referee_on_the_own_server_is_ignored() {
    assert!(!referee_applies(
        AccountClass::Referee,
        "ref@home",
        "alice@home",
        "home"
    ));
    assert!(referee_applies(
        AccountClass::Referee,
        "ref@game",
        "alice@home",
        "home"
    ));
}

// spec: service-accounts/only-a-service-referee-can-be-named-referee
#[test]
fn hidden_settings_carry_the_parent_and_the_referee() {
    let content = encode_hidden_settings(&[4; 16], Some("ref@game"), now()).expect("encode");
    let body = decode(&content).body;
    assert!(
        matches!(
            &body,
            Decoded::GroupSettings { name: None, referee: Some(referee), parent: Some(parent) }
                if referee == "ref@game" && parent.as_slice() == [4; 16]
        ),
        "decoded {body:?}"
    );
}
