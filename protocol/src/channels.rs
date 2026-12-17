//! channels: channel ids, the channel limit and the channel name rule (change
//! `channels`).

/// The length of a channel id (channels: Channel posts carry the channel id).
pub const CHANNEL_ID_LEN: usize = 16;

/// The most channels a directory holds and a user subscribes to (channels: The
/// channel directory; Join and leave a channel; design D5).
pub const MAX_CHANNELS: usize = 200;

/// The longest channel name, in characters (channels: Admin creates a channel).
pub const MAX_CHANNEL_NAME_CHARS: usize = 32;

/// The name the lobby shows as; no channel may take it (channels: The lobby is
/// the first channel).
pub const LOBBY_CHANNEL_NAME: &str = "lobby";

/// Whether `name` is a valid channel name (channels: Admin creates a channel):
/// 1 to [`MAX_CHANNEL_NAME_CHARS`] characters, each a lowercase ASCII letter, a
/// digit or `-`, and not [`LOBBY_CHANNEL_NAME`].
pub fn valid_channel_name(name: &str) -> bool {
    let len = name.chars().count();
    (1..=MAX_CHANNEL_NAME_CHARS).contains(&len)
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && name != LOBBY_CHANNEL_NAME
}

/// Whether `id` has the length of a channel id.
pub fn valid_channel_id(id: &[u8]) -> bool {
    id.len() == CHANNEL_ID_LEN
}
