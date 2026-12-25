//! vyrds-games: A rack reaches only its player's devices. Which devices get a
//! part, and how the sealed parts of one answer are split over bodies that
//! each fit an application message. Pure: no key is opened here.

use std::collections::BTreeSet;

use client::vyrds::seal::{FromReferee, SealedPart};
use protocol::vyrds_games::VYRDS_ANSWER_MAX_BYTES;
use referee::VyrdsDeviceKey;

use super::judge::To;

/// The devices a part for `user` is sealed to: those of that user that are
/// members of the game group now and have announced a key, and only if the
/// user holds a seat. With [`To::Device`], that device alone.
pub fn addressees<'a>(
    user: &str,
    to: &To,
    players: &[String],
    keys: &'a [VyrdsDeviceKey],
    members: &BTreeSet<(String, Vec<u8>)>,
) -> Vec<&'a VyrdsDeviceKey> {
    if !players.iter().any(|player| player == user) {
        return Vec::new();
    }
    keys.iter()
        .filter(|key| key.user == user)
        .filter(|key| match to {
            To::AllDevices => true,
            To::Device(device) => &key.device == device,
        })
        .filter(|key| members.contains(&(key.user.clone(), key.device.clone())))
        .collect()
}

/// The bodies one answer is sent as. The first holds the table and the
/// ruleset; parts follow while they fit in [`VYRDS_ANSWER_MAX_BYTES`], and the
/// rest go into further bodies with the same game and move number and no
/// table. An answer with nothing to say gives no body.
pub fn bodies(
    game_id: &[u8],
    move_number: u32,
    public_view: Vec<u8>,
    ruleset: Vec<u8>,
    sealed: Vec<SealedPart>,
) -> Vec<FromReferee> {
    if public_view.is_empty() && ruleset.is_empty() && sealed.is_empty() {
        return Vec::new();
    }
    let empty = || FromReferee {
        game_id: game_id.to_vec(),
        move_number,
        public_view: Vec::new(),
        sealed: Vec::new(),
        ruleset: Vec::new(),
    };
    let mut size = public_view.len() + ruleset.len();
    let mut current = FromReferee {
        public_view,
        ruleset,
        ..empty()
    };
    let mut out = Vec::new();
    for part in sealed {
        let part_size = part.device_id.len() + part.enc.len() + part.ciphertext.len();
        if size > 0 && size + part_size > VYRDS_ANSWER_MAX_BYTES {
            out.push(std::mem::replace(&mut current, empty()));
            size = 0;
        }
        size += part_size;
        current.sealed.push(part);
    }
    out.push(current);
    out
}
