//! game-push: the sealed per-device game push payload and the device key store.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use protocol::game_push::{GamePushKind, SEALED_PUSH_CIPHERTEXT_BYTES};
use push_open::pb::{GamePushBody, GamePushKind as PbKind};
use push_open::{
    Error, GamePushKeys, KeyringGamePushKeys, MemoryGamePushKeys, entry_user, new_key, open,
    open_encoded, seal,
};

fn body(room: &str) -> GamePushBody {
    GamePushBody {
        kind: PbKind::YourTurn as i32,
        group_id: vec![9; 32],
        room_name: room.to_owned(),
        game_id: vec![7; 16],
        sent_at: Some(prost_types::Timestamp {
            seconds: 1_800_000_000,
            nanos: 0,
        }),
    }
}

// spec: game-push/the-game-push-payload-is-sealed-per-device
#[test]
fn round_trip_has_one_exact_length() {
    let (kid, key) = new_key().unwrap();
    let short = seal(&key, &kid, &body("R")).unwrap();
    let long = seal(&key, &kid, &body(&"x".repeat(200))).unwrap();
    assert_eq!(short.len(), SEALED_PUSH_CIPHERTEXT_BYTES);
    assert_eq!(long.len(), SEALED_PUSH_CIPHERTEXT_BYTES);
    let view = open(&key, &kid, &short).unwrap();
    assert_eq!(view.kind, GamePushKind::YourTurn);
    assert_eq!(view.room_name, "R");
    assert_eq!(view.group_id, vec![9; 32]);
    assert_eq!(view.game_id, vec![7; 16]);
    assert_eq!(view.text(), "Your turn in R");
    assert_ne!(short, seal(&key, &kid, &body("R")).unwrap(), "random nonce");
}

// spec: game-push/the-game-push-payload-is-sealed-per-device
#[test]
fn wrong_key_wrong_kid_and_tamper_do_not_open() {
    let (kid, key) = new_key().unwrap();
    let (other_kid, other_key) = new_key().unwrap();
    let sealed = seal(&key, &kid, &body("Room")).unwrap();
    assert!(matches!(open(&other_key, &kid, &sealed), Err(Error::Open)));
    assert!(matches!(open(&key, &other_kid, &sealed), Err(Error::Open)));
    for i in [0, 20, SEALED_PUSH_CIPHERTEXT_BYTES - 1] {
        let mut bad = sealed.clone();
        bad[i] ^= 1;
        assert!(matches!(open(&key, &kid, &bad), Err(Error::Open)));
    }
    assert!(matches!(
        open(&key, &kid, &sealed[1..]),
        Err(Error::CiphertextLength)
    ));
    assert!(matches!(
        open(&key[1..], &kid, &sealed),
        Err(Error::KeyLength)
    ));
}

// spec: game-push/the-game-push-payload-is-sealed-per-device
#[test]
fn room_name_is_cut_at_a_char_boundary_and_no_sender_rides() {
    let (kid, key) = new_key().unwrap();
    let name = format!("a{}", "é".repeat(50));
    let view = open(&key, &kid, &seal(&key, &kid, &body(&name)).unwrap()).unwrap();
    assert_eq!(view.room_name.len(), 63);
    assert!(name.starts_with(&view.room_name));
    // The body has exactly kind, group id, room, game id and send time: no sender.
    let GamePushBody {
        kind: _,
        group_id: _,
        room_name: _,
        game_id: _,
        sent_at: _,
    } = body("Room");
    let encoded = prost::Message::encode_to_vec(&body("Room"));
    let decoded: GamePushBody = prost::Message::decode(&encoded[..]).unwrap();
    assert_eq!(decoded, body("Room"));
}

// spec: game-push/each-device-holds-its-own-game-push-key
#[test]
fn keys_are_found_by_key_id_and_deleted() {
    let keys = MemoryGamePushKeys::default();
    let (kid, key) = new_key().unwrap();
    keys.set(&kid, &key).unwrap();
    let sealed = seal(&key, &kid, &body("Room")).unwrap();
    let k = URL_SAFE_NO_PAD.encode(kid);
    let e = URL_SAFE_NO_PAD.encode(&sealed);
    assert_eq!(open_encoded(&keys, &k, &e).unwrap().room_name, "Room");
    keys.delete(&kid).unwrap();
    assert!(matches!(
        open_encoded(&keys, &k, &e),
        Err(Error::UnknownKey)
    ));
    assert!(matches!(
        open_encoded(&keys, "!!", &e),
        Err(Error::Encoding)
    ));
}

// spec: game-push/each-device-holds-its-own-game-push-key
#[test]
fn keyring_entries_are_named_by_key_id() {
    assert_eq!(entry_user(&[0xab, 0x01]), "game-push/ab01");
    let store = keyring_core::mock::Store::new().unwrap();
    let keys = KeyringGamePushKeys::with_store(store, &[]);
    let (kid, key) = new_key().unwrap();
    assert!(keys.get(&kid).unwrap().is_none());
    keys.set(&kid, &key).unwrap();
    assert_eq!(keys.get(&kid).unwrap().unwrap().as_slice(), key.as_slice());
    keys.delete(&kid).unwrap();
    keys.delete(&kid).unwrap();
    assert!(keys.get(&kid).unwrap().is_none());
}

// spec: game-push/the-ios-extension-opens-a-game-push-without-the-core
#[test]
fn the_c_function_refuses_null_and_reports_no_keychain_off_ios() {
    use push_open::ffi::{
        VYAJENA_PUSH_BAD_ARGUMENT, VYAJENA_PUSH_KEYCHAIN, VyajenaGamePush, vyajena_open_game_push,
    };
    let mut out = std::mem::MaybeUninit::<VyajenaGamePush>::uninit();
    let k = c"AAAAAAAAAAA";
    let e = c"AAAA";
    // SAFETY: valid C strings and a writable out pointer.
    let code = unsafe { vyajena_open_game_push(std::ptr::null(), e.as_ptr(), out.as_mut_ptr()) };
    assert_eq!(code, VYAJENA_PUSH_BAD_ARGUMENT);
    // SAFETY: as above.
    let code = unsafe { vyajena_open_game_push(k.as_ptr(), e.as_ptr(), out.as_mut_ptr()) };
    assert_eq!(code, VYAJENA_PUSH_KEYCHAIN);
}
