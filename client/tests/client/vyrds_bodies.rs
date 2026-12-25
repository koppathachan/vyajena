//! message-content: the three Vyrds bodies, fast (no server): they round-trip,
//! are always silent, never decode as an unknown body, and a hidden game group
//! keeps them.

use std::time::SystemTime;

use client::AccountClass;
use client::engine::step::hidden::{HiddenContent, accepts_from, keeps};
use client::messaging::{
    Decoded, decode, encode_vyrds_device_key, encode_vyrds_from_referee, encode_vyrds_to_referee,
    is_silent_content,
};
use client::vyrds::seal::{FromReferee, SealedPart, SealedRequest};

fn sealed_request() -> SealedRequest {
    SealedRequest {
        key_id: vec![9; 8],
        game_id: vec![7; 16],
        enc: vec![1; 32],
        ciphertext: vec![2; 528],
    }
}

fn answer() -> FromReferee {
    FromReferee {
        game_id: vec![7; 16],
        move_number: 4,
        public_view: b"board, scores, turn, bag count".to_vec(),
        sealed: vec![
            SealedPart {
                device_id: vec![1; 16],
                enc: vec![3; 32],
                ciphertext: vec![4; 1040],
            },
            SealedPart {
                device_id: vec![2; 16],
                enc: vec![5; 32],
                ciphertext: vec![6; 1040],
            },
        ],
        ruleset: b"board and tiles".to_vec(),
    }
}

// spec: message-content/vyrds-bodies
#[test]
fn the_three_bodies_round_trip() {
    let at = SystemTime::UNIX_EPOCH;
    let key = encode_vyrds_device_key(&[8; 32], at).expect("encodes");
    assert_eq!(decode(&key).body, Decoded::VyrdsDeviceKey(vec![8; 32]));

    let request = encode_vyrds_to_referee(&sealed_request(), at).expect("encodes");
    assert_eq!(
        decode(&request).body,
        Decoded::VyrdsToReferee(sealed_request())
    );

    let reply = encode_vyrds_from_referee(&answer(), at).expect("encodes");
    assert_eq!(decode(&reply).body, Decoded::VyrdsFromReferee(answer()));

    let refusal = FromReferee {
        public_view: Vec::new(),
        ..answer()
    };
    let refused = encode_vyrds_from_referee(&refusal, at).expect("encodes");
    assert_eq!(decode(&refused).body, Decoded::VyrdsFromReferee(refusal));
}

// spec: message-content/vyrds-bodies
#[test]
fn the_three_bodies_are_always_silent_and_never_a_placeholder() {
    let at = SystemTime::UNIX_EPOCH;
    let bodies = [
        encode_vyrds_device_key(&[8; 32], at).expect("encodes"),
        encode_vyrds_to_referee(&sealed_request(), at).expect("encodes"),
        encode_vyrds_from_referee(&answer(), at).expect("encodes"),
    ];
    for body in &bodies {
        assert!(is_silent_content(body));
        assert_ne!(decode(body).body, Decoded::Unsupported);
    }
}

// spec: message-content/vyrds-bodies
// spec: service-accounts/clients-accept-only-referee-messages-from-a-service-account
#[test]
fn a_game_group_keeps_the_vyrds_bodies_and_a_referees_answer_is_read() {
    assert!(keeps(HiddenContent::Vyrds));
    assert!(!keeps(HiddenContent::Other));
    assert!(accepts_from(AccountClass::Referee, true));
    assert!(!accepts_from(AccountClass::Referee, false));
    assert!(accepts_from(AccountClass::User, false));
}
