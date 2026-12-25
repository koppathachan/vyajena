//! vyrds-games: the sealing of a move to the referee and of a rack to one
//! device, fast (no server): who can open what, and what each seal is bound to.

use client::UserId;
use client::game_push::{RefereeKey, new_referee_key};
use client::vyrds::seal::{
    Ask, Party, Reply, Request, SealedPart, VyrdsSealError, new_device_key, open_reply,
    open_request, seal_reply, seal_request,
};
use protocol::vyrds_games::{VYRDS_REQUEST_ID_BYTES, VYRDS_VIEW_BUCKET_BYTES};
use zeroize::Zeroizing;

const WEEKEND: &[u8] = b"weekend-game-grp";
const OTHER_GROUP: &[u8] = b"another-game-grp";
const GAME: [u8; 16] = [7; 16];
const OTHER_GAME: [u8; 16] = [8; 16];
const BOB_PHONE: [u8; 16] = [1; 16];
const BOB_TABLET: [u8; 16] = [2; 16];
const ALICE_PHONE: [u8; 16] = [3; 16];
const CAROL_PHONE: [u8; 16] = [4; 16];

fn user(name: &str) -> UserId {
    UserId::new(name, "chat")
}

fn party<'a>(group_id: &'a [u8], user: &'a UserId, device: &'a [u8]) -> Party<'a> {
    Party {
        group_id,
        user,
        device,
    }
}

fn referee() -> (Zeroizing<Vec<u8>>, RefereeKey) {
    let pair = new_referee_key().expect("a referee key");
    let key = RefereeKey {
        public_key: pair.public_key,
        key_id: pair.key_id,
    };
    (pair.private_key, key)
}

fn placement() -> Request {
    Request::new(&GAME, 3, Ask::Move(b"place QUIZ at H8".to_vec())).expect("a request")
}

fn bobs_view() -> Reply {
    Reply {
        request_id: vec![5; VYRDS_REQUEST_ID_BYTES],
        view: Zeroizing::new(b"table and bob's rack: AEINRST".to_vec()),
        refusal: Vec::new(),
        ruleset: b"english".to_vec(),
    }
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn the_referee_opens_a_move_from_the_device_that_sealed_it() {
    let (private_key, key) = referee();
    let bob = user("bob");
    let sender = party(WEEKEND, &bob, &BOB_PHONE);
    let request = placement();
    assert_eq!(request.request_id.len(), VYRDS_REQUEST_ID_BYTES);
    assert_ne!(request.request_id, placement().request_id);

    let sealed = seal_request(&key, &sender, &request).expect("seals");
    assert_eq!(sealed.key_id, key.key_id);
    assert_eq!(sealed.game_id, GAME.to_vec());
    assert_eq!(open_request(&private_key, &sender, &sealed), Ok(request));
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn every_sealed_request_has_the_same_size() {
    let (_, key) = referee();
    let bob = user("bob");
    let sender = party(WEEKEND, &bob, &BOB_PHONE);
    let pass = Request::new(&GAME, 0, Ask::Move(b"p".to_vec())).expect("a request");
    let sync = Request::new(&GAME, 0, Ask::Sync).expect("a request");
    let long = Request::new(&GAME, 41, Ask::Move(vec![9; 300])).expect("a request");
    let sizes: Vec<usize> = [pass, sync, long]
        .iter()
        .map(|request| {
            seal_request(&key, &sender, request)
                .expect("seals")
                .ciphertext
                .len()
        })
        .collect();
    assert!(sizes.windows(2).all(|pair| pair[0] == pair[1]), "{sizes:?}");

    let huge = Request::new(&GAME, 0, Ask::Move(vec![9; 4096])).expect("a request");
    assert_eq!(
        seal_request(&key, &sender, &huge),
        Err(VyrdsSealError::TooLarge)
    );
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn a_copied_move_does_not_open() {
    let (private_key, key) = referee();
    let (bob, carol) = (user("bob"), user("carol"));
    let sender = party(WEEKEND, &bob, &BOB_PHONE);
    let sealed = seal_request(&key, &sender, &placement()).expect("seals");

    let from_carol = party(WEEKEND, &carol, &CAROL_PHONE);
    let from_bobs_tablet = party(WEEKEND, &bob, &BOB_TABLET);
    let in_other_group = party(OTHER_GROUP, &bob, &BOB_PHONE);
    for wrong in [from_carol, from_bobs_tablet, in_other_group] {
        assert_eq!(
            open_request(&private_key, &wrong, &sealed),
            Err(VyrdsSealError::Open)
        );
    }

    let mut other_game = sealed.clone();
    other_game.game_id = OTHER_GAME.to_vec();
    assert_eq!(
        open_request(&private_key, &sender, &other_game),
        Err(VyrdsSealError::Open)
    );
    let mut other_key = sealed.clone();
    other_key.key_id = vec![0; 8];
    assert_eq!(
        open_request(&private_key, &sender, &other_key),
        Err(VyrdsSealError::Open)
    );
    let mut tampered = sealed.clone();
    tampered.ciphertext[0] ^= 1;
    assert_eq!(
        open_request(&private_key, &sender, &tampered),
        Err(VyrdsSealError::Open)
    );

    let (carols_key, _) = referee();
    assert_eq!(
        open_request(&carols_key, &sender, &sealed),
        Err(VyrdsSealError::Open)
    );
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn a_request_with_malformed_ids_is_refused() {
    let (private_key, key) = referee();
    let bob = user("bob");
    let sender = party(WEEKEND, &bob, &BOB_PHONE);

    let mut short_id = placement();
    short_id.request_id = vec![1; 4];
    let sealed = seal_request(&key, &sender, &short_id).expect("seals");
    assert_eq!(
        open_request(&private_key, &sender, &sealed),
        Err(VyrdsSealError::Malformed)
    );

    let mut short_game = placement();
    short_game.game_id = vec![7; 3];
    let sealed = seal_request(&key, &sender, &short_game).expect("seals");
    assert_eq!(
        open_request(&private_key, &sender, &sealed),
        Err(VyrdsSealError::Malformed)
    );
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn a_part_opens_only_on_its_device() {
    let bob = user("bob");
    let alice = user("alice");
    let bobs_phone = new_device_key().expect("a device key");
    let alices_phone = new_device_key().expect("a device key");
    assert_ne!(bobs_phone.public_key, alices_phone.public_key);
    assert_eq!(bobs_phone.public_key.len(), 32);

    let to_bob = party(WEEKEND, &bob, &BOB_PHONE);
    let to_alice = party(WEEKEND, &alice, &ALICE_PHONE);
    let part = seal_reply(&bobs_phone.public_key, &to_bob, &GAME, &bobs_view()).expect("seals");
    assert_eq!(part.device_id, BOB_PHONE.to_vec());

    assert_eq!(
        open_reply(&bobs_phone.private_key, &to_bob, &GAME, &part),
        Ok(bobs_view())
    );
    assert_eq!(
        open_reply(&alices_phone.private_key, &to_alice, &GAME, &part),
        Err(VyrdsSealError::NotAddressed)
    );
    let relabelled = SealedPart {
        device_id: ALICE_PHONE.to_vec(),
        ..part.clone()
    };
    assert_eq!(
        open_reply(&alices_phone.private_key, &to_alice, &GAME, &relabelled),
        Err(VyrdsSealError::Open)
    );
    assert_eq!(
        open_reply(&alices_phone.private_key, &to_bob, &GAME, &part),
        Err(VyrdsSealError::Open)
    );
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn a_part_is_bound_to_its_game_group_user_and_device() {
    let (bob, carol) = (user("bob"), user("carol"));
    let phone = new_device_key().expect("a device key");
    let to_bob = party(WEEKEND, &bob, &BOB_PHONE);
    let part = seal_reply(&phone.public_key, &to_bob, &GAME, &bobs_view()).expect("seals");

    assert_eq!(
        open_reply(&phone.private_key, &to_bob, &OTHER_GAME, &part),
        Err(VyrdsSealError::Open)
    );
    let in_other_group = party(OTHER_GROUP, &bob, &BOB_PHONE);
    assert_eq!(
        open_reply(&phone.private_key, &in_other_group, &GAME, &part),
        Err(VyrdsSealError::Open)
    );
    let as_carol = party(WEEKEND, &carol, &BOB_PHONE);
    assert_eq!(
        open_reply(&phone.private_key, &as_carol, &GAME, &part),
        Err(VyrdsSealError::Open)
    );
    let on_tablet = party(WEEKEND, &bob, &BOB_TABLET);
    let moved = SealedPart {
        device_id: BOB_TABLET.to_vec(),
        ..part.clone()
    };
    assert_eq!(
        open_reply(&phone.private_key, &on_tablet, &GAME, &moved),
        Err(VyrdsSealError::Open)
    );
    let mut tampered = part;
    tampered.ciphertext[0] ^= 1;
    assert_eq!(
        open_reply(&phone.private_key, &to_bob, &GAME, &tampered),
        Err(VyrdsSealError::Open)
    );
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn both_of_a_players_devices_get_their_own_part() {
    let bob = user("bob");
    let phone = new_device_key().expect("a device key");
    let tablet = new_device_key().expect("a device key");
    let to_phone = party(WEEKEND, &bob, &BOB_PHONE);
    let to_tablet = party(WEEKEND, &bob, &BOB_TABLET);
    let for_phone = seal_reply(&phone.public_key, &to_phone, &GAME, &bobs_view()).expect("seals");
    let for_tablet =
        seal_reply(&tablet.public_key, &to_tablet, &GAME, &bobs_view()).expect("seals");

    assert_ne!(for_phone.ciphertext, for_tablet.ciphertext);
    assert_eq!(
        open_reply(&phone.private_key, &to_phone, &GAME, &for_phone),
        Ok(bobs_view())
    );
    assert_eq!(
        open_reply(&tablet.private_key, &to_tablet, &GAME, &for_tablet),
        Ok(bobs_view())
    );
    assert_eq!(
        open_reply(&tablet.private_key, &to_tablet, &GAME, &for_phone),
        Err(VyrdsSealError::NotAddressed)
    );
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn a_part_hides_the_size_of_a_rack() {
    let bob = user("bob");
    let phone = new_device_key().expect("a device key");
    let to_bob = party(WEEKEND, &bob, &BOB_PHONE);
    let full_rack = bobs_view();
    let one_tile = Reply {
        view: Zeroizing::new(b"table and bob's rack: A".to_vec()),
        ..bobs_view()
    };
    let full = seal_reply(&phone.public_key, &to_bob, &GAME, &full_rack).expect("seals");
    let small = seal_reply(&phone.public_key, &to_bob, &GAME, &one_tile).expect("seals");
    assert_eq!(full.ciphertext.len(), small.ciphertext.len());
    assert!(full.ciphertext.len() >= VYRDS_VIEW_BUCKET_BYTES);

    assert_eq!(
        seal_reply(&[1; 31], &to_bob, &GAME, &full_rack),
        Err(VyrdsSealError::Malformed)
    );
    let huge = Reply {
        view: Zeroizing::new(vec![0; 64 * 1024]),
        ..bobs_view()
    };
    assert_eq!(
        seal_reply(&phone.public_key, &to_bob, &GAME, &huge),
        Err(VyrdsSealError::TooLarge)
    );
}

// spec: vyrds-games/racks-stay-in-the-core-and-on-their-owner-s-screen
#[test]
fn debug_output_holds_no_tile_and_no_key() {
    let view = format!("{:?}", bobs_view());
    assert!(!view.contains("AEINRST"), "{view}");
    assert!(!view.contains("65, 69"), "{view}");
    let request = format!("{:?}", placement());
    assert!(!request.contains("QUIZ"), "{request}");
    let key = new_device_key().expect("a device key");
    let shown = format!("{key:?}");
    assert_eq!(shown, "DeviceKeyPair { .. }");
}
