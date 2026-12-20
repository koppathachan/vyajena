//! The one C function the iOS notification extension calls (design D11). Glue
//! only: it reads two C strings, calls [`crate::open_for_extension`] and copies
//! the kind, group id and room name out. No key bytes cross it.

use std::ffi::{CStr, c_char};

use protocol::game_push::{GamePushKind, MAX_ROOM_NAME_BYTES};

use crate::Error;

/// The longest group id the result holds.
pub const VYAJENA_GROUP_ID_MAX: usize = 64;

/// Opened.
pub const VYAJENA_PUSH_OK: i32 = 0;
/// A null pointer or a string that is not UTF-8.
pub const VYAJENA_PUSH_BAD_ARGUMENT: i32 = 1;
/// No key on this device for `k`.
pub const VYAJENA_PUSH_UNKNOWN_KEY: i32 = 2;
/// It did not open (wrong key, tampered, malformed).
pub const VYAJENA_PUSH_NOT_OPENED: i32 = 3;
/// The keychain failed (for example, the phone was never unlocked).
pub const VYAJENA_PUSH_KEYCHAIN: i32 = 4;

/// An opened game push. `kind`: 1 your turn, 2 move, 3 game over. `room` is
/// NUL-terminated UTF-8.
#[repr(C)]
pub struct VyajenaGamePush {
    pub kind: i32,
    pub group_id_len: u32,
    pub group_id: [u8; VYAJENA_GROUP_ID_MAX],
    pub room: [u8; MAX_ROOM_NAME_BYTES + 1],
}

/// Opens the game push with base64url key id `k` and ciphertext `e` into `out`.
/// Returns one of the `VYAJENA_PUSH_*` codes; `out` is written only on
/// [`VYAJENA_PUSH_OK`].
///
/// # Safety
/// `k` and `e` are null or NUL-terminated strings; `out` is null or points to a
/// writable `VyajenaGamePush`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vyajena_open_game_push(
    k: *const c_char,
    e: *const c_char,
    out: *mut VyajenaGamePush,
) -> i32 {
    if k.is_null() || e.is_null() || out.is_null() {
        return VYAJENA_PUSH_BAD_ARGUMENT;
    }
    // SAFETY: both are non-null, NUL-terminated per the contract.
    let (k, e) = unsafe { (CStr::from_ptr(k), CStr::from_ptr(e)) };
    let (Ok(k), Ok(e)) = (k.to_str(), e.to_str()) else {
        return VYAJENA_PUSH_BAD_ARGUMENT;
    };
    let view = match crate::open_for_extension(k, e) {
        Ok(view) => view,
        Err(Error::UnknownKey) => return VYAJENA_PUSH_UNKNOWN_KEY,
        Err(Error::KeyStore(_)) => return VYAJENA_PUSH_KEYCHAIN,
        Err(_) => return VYAJENA_PUSH_NOT_OPENED,
    };
    let mut result = VyajenaGamePush {
        kind: match view.kind {
            GamePushKind::YourTurn => 1,
            GamePushKind::Move => 2,
            GamePushKind::GameOver => 3,
        },
        group_id_len: 0,
        group_id: [0; VYAJENA_GROUP_ID_MAX],
        room: [0; MAX_ROOM_NAME_BYTES + 1],
    };
    let (Some(group), Some(room)) = (
        result.group_id.get_mut(..view.group_id.len()),
        result.room.get_mut(..view.room_name.len()),
    ) else {
        return VYAJENA_PUSH_NOT_OPENED;
    };
    group.copy_from_slice(&view.group_id);
    room.copy_from_slice(view.room_name.as_bytes());
    result.group_id_len = view.group_id.len() as u32;
    // SAFETY: `out` is non-null and writable per the contract.
    unsafe { out.write(result) };
    VYAJENA_PUSH_OK
}
