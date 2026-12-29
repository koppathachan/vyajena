//! read-state-sync: Device names stay between a user's own devices. What a
//! device is called until its user names it, what a name may be, and which of two
//! names counts (change `quiet-devices-self-rejoin`, design D12). A name travels
//! only in the sealed `ReadStatePayload`.

use protocol::read_state_sync::MAX_DEVICE_NAME_BYTES;

/// Model families by how a platform's model starts, spaces left out, the more
/// specific first.
const FAMILIES: [(&str, &str); 9] = [
    ("iphone", "iPhone"),
    ("ipad", "iPad"),
    ("macbookair", "MacBook Air"),
    ("macbookpro", "MacBook Pro"),
    ("macbook", "MacBook"),
    ("macmini", "Mac mini"),
    ("imac", "iMac"),
    ("mac", "Mac"),
    ("pixel", "Pixel"),
];

/// The name of a device nobody named: its model family if `model` is one this
/// app knows, else the kind of device `os` ([`std::env::consts::OS`]) runs on.
/// `model` itself is never shown, so a system name passed by mistake, which often
/// holds the user's real name, goes nowhere.
pub fn guess(model: Option<&str>, os: &str) -> &'static str {
    let model: String = model
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    let family = FAMILIES
        .iter()
        .find(|(start, _)| model.starts_with(start))
        .map(|(_, name)| *name);
    family.unwrap_or(match os {
        "ios" => "iPhone",
        "android" => "Android phone",
        "macos" => "Mac",
        "windows" => "Windows PC",
        "linux" => "Linux PC",
        _ => "Device",
    })
}

/// `name` as it is stored and shown, or `None` if it cannot be one: empty, longer
/// than [`MAX_DEVICE_NAME_BYTES`] or with control characters.
pub fn valid(name: &str) -> Option<&str> {
    let name = name.trim();
    let fits = !name.is_empty() && name.len() <= MAX_DEVICE_NAME_BYTES;
    (fits && !name.chars().any(char::is_control)).then_some(name)
}

/// A device's name and when it was set, in Unix milliseconds: [`GUESSED`] for a
/// guess, which any name a user set beats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceName {
    /// The name.
    pub name: String,
    /// When it was set.
    pub set_at: i64,
}

/// [`DeviceName::set_at`] of a guess.
pub const GUESSED: i64 = 0;

/// Whether `received` takes the place of `held`: the newest name counts. Of two
/// guesses only the device's own (`from_itself`) counts, as its app knows the
/// model best; two names set in the same millisecond settle alike everywhere.
pub fn replaces(held: Option<&DeviceName>, received: &DeviceName, from_itself: bool) -> bool {
    let Some(held) = held else {
        return true;
    };
    if received.set_at != held.set_at {
        return received.set_at > held.set_at;
    }
    if received.set_at == GUESSED {
        from_itself && received.name != held.name
    } else {
        received.name > held.name
    }
}

/// When a name set at `now` over `held` counts as set: after `held` in any case,
/// or a clock that runs behind would lose the user's newest choice.
pub fn renamed_at(held: Option<&DeviceName>, now: i64) -> i64 {
    held.map_or(now, |held| now.max(held.set_at.saturating_add(1)))
        .max(GUESSED + 1)
}
