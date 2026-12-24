//! polaroid-cards: the limits of a card, its link rule, the addresses a card's
//! link is never fetched from, and its tilt (change `channels-tab-and-cards`).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

/// The longest caption of a card, in characters (polaroid-cards: Post a card in
/// a channel).
pub const MAX_CARD_CAPTION_CHARS: usize = 60;

/// The longest note on a card's back, in characters.
pub const MAX_CARD_NOTE_CHARS: usize = 200;

/// The longest link of a card, in bytes.
pub const MAX_CARD_LINK_BYTES: usize = 2048;

/// The most redirects followed while fetching a link (polaroid-cards: Fetching
/// a link is bounded).
pub const MAX_CARD_REDIRECTS: usize = 5;

/// The longest a whole fetch takes, page and picture together.
pub const CARD_FETCH_TIMEOUT: Duration = Duration::from_secs(10);

/// The most of a page that is read.
pub const MAX_CARD_PAGE_BYTES: usize = 2 * 1024 * 1024;

/// The most of a page's picture that is read; a larger one is not used.
pub const MAX_CARD_PICTURE_BYTES: usize = 8 * 1024 * 1024;

/// The least a card is tilted, in degrees to either side (polaroid-cards: Every
/// card has its own tilt).
pub const MIN_CARD_TILT_DEGREES: i32 = 1;

/// The most a card is tilted, in degrees to either side.
pub const MAX_CARD_TILT_DEGREES: i32 = 4;

/// Music and video sites whose links show a play symbol, subdomains included.
const PLAYER_SITES: [&str; 14] = [
    "spotify.com",
    "spotify.link",
    "youtube.com",
    "youtu.be",
    "music.apple.com",
    "soundcloud.com",
    "bandcamp.com",
    "tidal.com",
    "deezer.com",
    "gaana.com",
    "jiosaavn.com",
    "music.amazon.com",
    "music.amazon.in",
    "vimeo.com",
];

const SCHEME: &str = "https://";

/// Whether `caption` is short enough for a card.
pub fn valid_card_caption(caption: &str) -> bool {
    caption.chars().count() <= MAX_CARD_CAPTION_CHARS
}

/// Whether `note` is short enough for a card.
pub fn valid_card_note(note: &str) -> bool {
    note.chars().count() <= MAX_CARD_NOTE_CHARS
}

/// The host of `link`, if a card may carry it: an `https://` URL of at most
/// [`MAX_CARD_LINK_BYTES`] bytes with an ASCII host name or IPv4 address, an
/// optional port, and no user name, backslash, space or control character. A
/// host with other letters is accepted only in its `xn--` form, and a user name
/// is refused, so the host shown on the card is the host that opens.
pub fn card_link_host(link: &str) -> Option<&str> {
    if link.len() > MAX_CARD_LINK_BYTES
        || link
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let (scheme, rest) = link.split_at_checked(SCHEME.len())?;
    if !scheme.eq_ignore_ascii_case(SCHEME) {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = match authority.split_once(':') {
        Some((host, port)) => {
            port.parse::<u16>().ok().filter(|port| *port != 0)?;
            host
        }
        None => authority,
    };
    let label = |label: &str| {
        !label.is_empty()
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    host.split('.').all(label).then_some(host)
}

/// Whether `host` is a music or video site, so the card's button shows a play
/// symbol (polaroid-cards: A card flips and opens its link).
pub fn is_player_site(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    PLAYER_SITES.iter().any(|site| {
        host.strip_suffix(site)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}

/// Whether a card's link must not be fetched from `address`: anything that is
/// not a public unicast address, so a link cannot reach into the user's own
/// network (polaroid-cards: Fetching a link is bounded). An IPv4 address inside
/// an IPv6 one (mapped, NAT64, 6to4) is judged as the IPv4 address.
pub fn refused_card_address(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => refused_v4(v4),
        IpAddr::V6(v6) => refused_v6(v6),
    }
}

fn refused_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_documentation()
        || a == 0
        || a >= 224
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19))
}

fn refused_v6(address: Ipv6Addr) -> bool {
    let [a, b, c, d, e, f, g, h] = address.segments();
    let embedded = |high: u16, low: u16| {
        let [w, x] = high.to_be_bytes();
        let [y, z] = low.to_be_bytes();
        refused_v4(Ipv4Addr::new(w, x, y, z))
    };
    match (a, b, c, d, e, f) {
        (0, 0, 0, 0, 0, 0xffff) | (0x64, 0xff9b, 0, 0, 0, 0) => embedded(g, h),
        (0x2002, ..) => embedded(b, c),
        (0x2001, 0xdb8, ..) => true,
        _ => a & 0xe000 != 0x2000,
    }
}

/// The tilt of the card whose message id is `msg_id`, in thousandths of a
/// degree, positive clockwise: between [`MIN_CARD_TILT_DEGREES`] and
/// [`MAX_CARD_TILT_DEGREES`] to either side. The same id always gives the same
/// tilt.
pub fn card_tilt_millidegrees(msg_id: &[u8; 16]) -> i32 {
    let [side, high, low, ..] = *msg_id;
    let range = (MAX_CARD_TILT_DEGREES - MIN_CARD_TILT_DEGREES) * 1000;
    let share = i32::from(u16::from_be_bytes([high, low]));
    let size = MIN_CARD_TILT_DEGREES * 1000 + share * range / i32::from(u16::MAX);
    if side & 1 == 0 { size } else { -size }
}
