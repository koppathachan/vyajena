//! vyrds-games: who gets a sealed part, and how an answer is split over
//! bodies that fit a message. Fast: no key, no server.

use std::collections::BTreeSet;

use client::vyrds::seal::SealedPart;
use protocol::vyrds_games::VYRDS_ANSWER_MAX_BYTES;
use referee::VyrdsDeviceKey;
use refereed::vyrds::judge::To;
use refereed::vyrds::parts::{addressees, bodies};

const ALICE: &str = "alice@chat";
const BOB: &str = "bob@chat";
const CAROL: &str = "carol@chat";

fn key(user: &str, device: u8) -> VyrdsDeviceKey {
    VyrdsDeviceKey {
        group_id: b"group".to_vec(),
        user: user.to_owned(),
        device: vec![device; 16],
        public_key: vec![device; 32],
        updated_at_ms: 1,
    }
}

fn members(devices: &[(&str, u8)]) -> BTreeSet<(String, Vec<u8>)> {
    devices
        .iter()
        .map(|&(user, device)| (user.to_owned(), vec![device; 16]))
        .collect()
}

fn players() -> Vec<String> {
    vec![ALICE.to_owned(), BOB.to_owned()]
}

fn devices(found: &[&VyrdsDeviceKey]) -> Vec<u8> {
    found.iter().map(|key| key.device[0]).collect()
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn both_devices_of_a_player_get_a_part() {
    let keys = [key(ALICE, 1), key(BOB, 2), key(BOB, 3)];
    let group = members(&[(ALICE, 1), (BOB, 2), (BOB, 3)]);
    let found = addressees(BOB, &To::AllDevices, &players(), &keys, &group);
    assert_eq!(devices(&found), [2, 3]);
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn a_member_who_holds_no_seat_gets_no_part() {
    let keys = [key(ALICE, 1), key(CAROL, 4)];
    let group = members(&[(ALICE, 1), (CAROL, 4)]);
    assert!(addressees(CAROL, &To::AllDevices, &players(), &keys, &group).is_empty());
    assert!(addressees(CAROL, &To::Device(vec![4; 16]), &players(), &keys, &group).is_empty());
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn a_device_that_left_the_group_gets_no_part() {
    let keys = [key(BOB, 2), key(BOB, 3)];
    let group = members(&[(ALICE, 1), (BOB, 2)]);
    let found = addressees(BOB, &To::AllDevices, &players(), &keys, &group);
    assert_eq!(devices(&found), [2], "the phone, not the removed tablet");
}

// spec: vyrds-games/a-late-device-gets-its-view-by-asking
#[test]
fn an_answer_for_one_device_goes_to_that_device_alone() {
    let keys = [key(BOB, 2), key(BOB, 3)];
    let group = members(&[(BOB, 2), (BOB, 3)]);
    let found = addressees(BOB, &To::Device(vec![3; 16]), &players(), &keys, &group);
    assert_eq!(devices(&found), [3]);
    let none = addressees(BOB, &To::Device(vec![9; 16]), &players(), &keys, &group);
    assert!(
        none.is_empty(),
        "a device that announced no key gets nothing"
    );
}

fn sealed(device: u8, bytes: usize) -> SealedPart {
    SealedPart {
        device_id: vec![device; 16],
        enc: vec![0; 32],
        ciphertext: vec![0; bytes],
    }
}

fn size(body: &client::vyrds::seal::FromReferee) -> usize {
    body.public_view.len()
        + body.ruleset.len()
        + body
            .sealed
            .iter()
            .map(|part| part.device_id.len() + part.enc.len() + part.ciphertext.len())
            .sum::<usize>()
}

// spec: game-referee/referee-sends-only-its-push-key-announcement
#[test]
fn a_small_answer_is_one_body() {
    let out = bodies(
        &[7; 16],
        3,
        vec![1; 900],
        vec![2; 300],
        vec![sealed(1, 1040), sealed(2, 1040)],
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].game_id, [7; 16]);
    assert_eq!(out[0].move_number, 3);
    assert_eq!(out[0].sealed.len(), 2);
    assert!(bodies(&[7; 16], 3, Vec::new(), Vec::new(), Vec::new()).is_empty());
}

// spec: game-referee/referee-sends-only-its-push-key-announcement
#[test]
fn a_large_answer_is_split_and_every_body_fits_a_message() {
    let parts: Vec<SealedPart> = (0..12)
        .map(|device| sealed(device, 6 * 1024 + 16))
        .collect();
    let out = bodies(&[7; 16], 40, vec![1; 5000], Vec::new(), parts);

    assert!(
        out.len() > 1,
        "four players with three devices each do not fit one body"
    );
    assert_eq!(out[0].public_view.len(), 5000, "the table goes first");
    assert!(out.iter().skip(1).all(|body| body.public_view.is_empty()));
    assert!(out.iter().all(|body| size(body) <= VYRDS_ANSWER_MAX_BYTES));
    assert!(
        out.iter()
            .all(|body| body.move_number == 40 && body.game_id == [7; 16])
    );
    let sent: Vec<u8> = out
        .iter()
        .flat_map(|body| body.sealed.iter().map(|part| part.device_id[0]))
        .collect();
    assert_eq!(
        sent,
        (0..12).collect::<Vec<u8>>(),
        "every part is sent once, in order"
    );
}
