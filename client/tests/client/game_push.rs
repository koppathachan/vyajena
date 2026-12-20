//! game-push: the device's rules, fast (no server): hello acceptance, the
//! registration's sealing and binding, when a registration is due, the silent
//! new bodies and the per-device keys.

use std::time::{Duration, SystemTime};

use client::game_push::{
    GamePushError, GroupRegistrationState, HelloContext, HelloRefusal, RefereeKey, Registration,
    RegistrationSender, SealedRegistration, accept_hello, new_referee_key, open_registration,
    registration_due, seal_registration,
};
use client::messaging::{
    Decoded, decode, encode_group_referee, encode_referee_hello, encode_sealed_to_referee,
};
use client::{GamePushSetting, PushPlatform, UserId};
use zeroize::Zeroizing;

fn bob() -> UserId {
    UserId::new("bob", "chat")
}

fn registration() -> Registration {
    Registration {
        platform: PushPlatform::Apns,
        token: "token-1".into(),
        app_id: "com.purplechaamba.vyajena".into(),
        kid: vec![1; 8],
        key: Zeroizing::new(vec![2; 32]),
        setting: GamePushSetting::MyTurn,
        setting_set_at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
        muted: false,
        unregister: false,
    }
}

fn hello_context<'a>(sender: &'a str, referee: Option<&'a str>) -> HelloContext<'a> {
    HelloContext {
        is_game_group: true,
        referee,
        sender,
        gate_open: true,
    }
}

// spec: game-push/the-referee-announces-its-push-key
#[test]
fn a_hello_is_accepted_only_from_the_groups_referee() {
    let pk = [7u8; 32];
    let id = [8u8; 8];
    let key = accept_hello(&hello_context("ref@game", Some("ref@game")), &pk, &id).unwrap();
    assert_eq!(key.public_key, pk.to_vec());
    // Carol's forged hello: dropped, so nothing is ever sealed to her key.
    assert_eq!(
        accept_hello(&hello_context("carol@chat", Some("ref@game")), &pk, &id),
        Err(HelloRefusal::NotReferee)
    );
    assert_eq!(
        accept_hello(&hello_context("ref@game", None), &pk, &id),
        Err(HelloRefusal::NoReferee)
    );
    assert_eq!(
        accept_hello(&hello_context("ref@game", Some("ref@game")), &pk[..31], &id),
        Err(HelloRefusal::Malformed)
    );
}

// spec: game-push/game-pushes-only-in-refereed-game-groups
#[test]
fn a_hello_outside_a_game_group_is_dropped() {
    let context = HelloContext {
        is_game_group: false,
        ..hello_context("ref@game", Some("ref@game"))
    };
    assert_eq!(
        accept_hello(&context, &[7; 32], &[8; 8]),
        Err(HelloRefusal::NotGameGroup)
    );
    // No accepted key: no registration is ever due.
    let state = GroupRegistrationState {
        referee_key: None,
        gate_open: true,
        last_sent: None,
    };
    assert_eq!(registration_due(&state, &registration()), None);
}

// spec: game-push/game-push-needs-every-member-s-capability
#[test]
fn nothing_is_accepted_or_sent_while_the_gate_is_closed() {
    let context = HelloContext {
        gate_open: false,
        ..hello_context("ref@game", Some("ref@game"))
    };
    assert_eq!(
        accept_hello(&context, &[7; 32], &[8; 8]),
        Err(HelloRefusal::GateClosed)
    );
    let key = RefereeKey {
        public_key: vec![7; 32],
        key_id: vec![8; 8],
    };
    let closed = GroupRegistrationState {
        referee_key: Some(&key),
        gate_open: false,
        last_sent: None,
    };
    assert_eq!(registration_due(&closed, &registration()), None);
    // Both bodies decode as themselves, never as the "newer version" placeholder.
    let hello = encode_referee_hello(&[7; 32], &[8; 8], SystemTime::UNIX_EPOCH).unwrap();
    assert!(matches!(decode(&hello).body, Decoded::RefereeHello { .. }));
}

// spec: game-push/devices-register-sealed-to-the-referee
#[test]
fn a_registration_is_due_only_when_something_changed() {
    let pair = new_referee_key().unwrap();
    let key = RefereeKey {
        public_key: pair.public_key.clone(),
        key_id: pair.key_id.clone(),
    };
    let first = registration();
    let fresh = GroupRegistrationState {
        referee_key: Some(&key),
        gate_open: true,
        last_sent: None,
    };
    let sent = registration_due(&fresh, &first).expect("a newly accepted hello registers");
    let after = GroupRegistrationState {
        last_sent: Some(&sent),
        ..fresh.clone()
    };
    assert_eq!(
        registration_due(&after, &first),
        None,
        "not again on reconnect"
    );
    let changes = [
        Registration {
            token: "token-2".into(),
            kid: vec![3; 8],
            key: Zeroizing::new(vec![4; 32]),
            ..registration()
        },
        Registration {
            setting: GamePushSetting::EveryMove,
            setting_set_at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_100),
            ..registration()
        },
        Registration {
            muted: true,
            ..registration()
        },
        Registration {
            unregister: true,
            ..registration()
        },
    ];
    for changed in &changes {
        assert!(registration_due(&after, changed).is_some());
    }
    // A new referee key (rotation) re-registers too.
    let rotated = RefereeKey {
        key_id: vec![9; 8],
        ..key.clone()
    };
    let rotated_state = GroupRegistrationState {
        referee_key: Some(&rotated),
        ..after.clone()
    };
    assert!(registration_due(&rotated_state, &first).is_some());
    // An unregister to a group never registered with sends nothing.
    assert_eq!(registration_due(&fresh, &changes[3]), None);
}

// spec: game-push/devices-register-sealed-to-the-referee
#[test]
fn every_sealed_registration_has_one_size_and_is_silent() {
    let pair = new_referee_key().unwrap();
    let key = RefereeKey {
        public_key: pair.public_key.clone(),
        key_id: pair.key_id.clone(),
    };
    let user = bob();
    let sender = RegistrationSender {
        group_id: b"group",
        user: &user,
        device: &[5; 16],
    };
    let short = seal_registration(&key, &sender, &registration()).unwrap();
    let long = seal_registration(
        &key,
        &sender,
        &Registration {
            token: "t".repeat(400),
            ..registration()
        },
    )
    .unwrap();
    assert_eq!(short.ciphertext.len(), long.ciphertext.len());
    assert_eq!(short.enc.len(), long.enc.len());
    let a = encode_sealed_to_referee(&short, SystemTime::UNIX_EPOCH).unwrap();
    let b = encode_sealed_to_referee(&long, SystemTime::UNIX_EPOCH).unwrap();
    assert_eq!(a.len(), b.len());
    assert!(matches!(decode(&a).body, Decoded::SealedToReferee(_)));
}

// spec: game-push/only-the-referee-can-read-a-registration
#[test]
fn a_replayed_or_moved_registration_does_not_open() {
    let pair = new_referee_key().unwrap();
    let key = RefereeKey {
        public_key: pair.public_key.clone(),
        key_id: pair.key_id.clone(),
    };
    let user = bob();
    let sender = RegistrationSender {
        group_id: b"group",
        user: &user,
        device: &[5; 16],
    };
    let sealed = seal_registration(&key, &sender, &registration()).unwrap();
    let opened = open_registration(&pair.private_key, &sender, &sealed).unwrap();
    assert_eq!(opened, registration());

    let carol = UserId::new("carol", "chat");
    let replayed = RegistrationSender {
        user: &carol,
        device: &[6; 16],
        ..sender
    };
    assert_eq!(
        open_registration(&pair.private_key, &replayed, &sealed),
        Err(GamePushError::Open)
    );
    let other_group = RegistrationSender {
        group_id: b"other",
        ..sender
    };
    assert_eq!(
        open_registration(&pair.private_key, &other_group, &sealed),
        Err(GamePushError::Open)
    );
    let other_key = new_referee_key().unwrap();
    assert_eq!(
        open_registration(&other_key.private_key, &sender, &sealed),
        Err(GamePushError::Open)
    );
    let wrong_id = SealedRegistration {
        key_id: vec![0; 8],
        ..sealed
    };
    assert_eq!(
        open_registration(&pair.private_key, &sender, &wrong_id),
        Err(GamePushError::Open)
    );
}

// spec: game-push/each-user-chooses-every-move-or-my-turn
#[test]
fn the_setting_and_its_time_travel_in_the_registration() {
    let pair = new_referee_key().unwrap();
    let key = RefereeKey {
        public_key: pair.public_key.clone(),
        key_id: pair.key_id.clone(),
    };
    let user = bob();
    let sender = RegistrationSender {
        group_id: b"group",
        user: &user,
        device: &[5; 16],
    };
    let every = Registration {
        setting: GamePushSetting::EveryMove,
        ..registration()
    };
    let opened = open_registration(
        &pair.private_key,
        &sender,
        &seal_registration(&key, &sender, &every).unwrap(),
    )
    .unwrap();
    assert_eq!(opened.setting, GamePushSetting::EveryMove);
    assert_eq!(opened.setting_set_at, every.setting_set_at);
    assert_eq!(GamePushSetting::default(), GamePushSetting::MyTurn);
}

// spec: game-push/a-group-admin-names-the-referee
#[test]
fn the_referee_travels_in_group_settings_and_empty_clears_it() {
    let set = encode_group_referee("ref@game", SystemTime::UNIX_EPOCH).unwrap();
    assert_eq!(
        decode(&set).body,
        Decoded::GroupSettings {
            name: None,
            referee: Some("ref@game".into()),
            parent: None,
        }
    );
    let cleared = encode_group_referee("", SystemTime::UNIX_EPOCH).unwrap();
    assert_eq!(
        decode(&cleared).body,
        Decoded::GroupSettings {
            name: None,
            referee: Some(String::new()),
            parent: None,
        }
    );
}

// spec: game-push/each-device-holds-its-own-game-push-key
#[test]
fn registrations_carry_a_fresh_random_key_per_referee() {
    let (kid_a, key_a) = push_open::new_key().unwrap();
    let (kid_b, key_b) = push_open::new_key().unwrap();
    assert_ne!(kid_a, kid_b);
    assert_ne!(key_a.as_slice(), key_b.as_slice());
    // The Debug form never prints the key or the token.
    let text = format!("{:?}", registration());
    assert!(!text.contains("token-1"));
    assert!(!text.contains("[2, 2"));
}

// spec: game-push/game-pushes-come-only-from-the-referee
#[test]
fn hellos_registrations_and_moves_are_silent() {
    let hello = encode_referee_hello(&[7; 32], &[8; 8], SystemTime::UNIX_EPOCH).unwrap();
    assert!(client::messaging::is_silent_content(&hello));
    let pair = new_referee_key().unwrap();
    let key = RefereeKey {
        public_key: pair.public_key.clone(),
        key_id: pair.key_id.clone(),
    };
    let user = bob();
    let sealed = seal_registration(
        &key,
        &RegistrationSender {
            group_id: b"group",
            user: &user,
            device: &[5; 16],
        },
        &registration(),
    )
    .unwrap();
    let registration = encode_sealed_to_referee(&sealed, SystemTime::UNIX_EPOCH).unwrap();
    assert!(client::messaging::is_silent_content(&registration));
    let referee = encode_group_referee("ref@game", SystemTime::UNIX_EPOCH).unwrap();
    assert!(client::messaging::is_silent_content(&referee));
}
