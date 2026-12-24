//! polaroid-cards: the limits, the link rule, the addresses a link is not
//! fetched from, and the tilt (change `channels-tab-and-cards`).

use protocol::cards::{
    MAX_CARD_CAPTION_CHARS, MAX_CARD_LINK_BYTES, MAX_CARD_NOTE_CHARS, MAX_CARD_TILT_DEGREES,
    MIN_CARD_TILT_DEGREES, card_link_host, card_tilt_millidegrees, is_player_site,
    refused_card_address, valid_card_caption, valid_card_note,
};

// spec: polaroid-cards/post-a-card-in-a-channel
#[test]
fn a_caption_and_a_note_are_counted_in_characters() {
    assert!(valid_card_caption(&"പ".repeat(MAX_CARD_CAPTION_CHARS)));
    assert!(!valid_card_caption(&"a".repeat(MAX_CARD_CAPTION_CHARS + 1)));
    assert!(valid_card_note(&"പ".repeat(MAX_CARD_NOTE_CHARS)));
    assert!(!valid_card_note(&"a".repeat(MAX_CARD_NOTE_CHARS + 1)));
}

// spec: polaroid-cards/post-a-card-in-a-channel
#[test]
fn a_card_link_is_an_https_url() {
    for (link, host) in [
        ("https://example.com", "example.com"),
        ("https://example.com/a?b=c#d", "example.com"),
        ("https://example.com?x", "example.com"),
        ("HTTPS://Example.com/", "Example.com"),
        ("https://example.com:8443/x", "example.com"),
        ("https://xn--mnchen-3ya.de/", "xn--mnchen-3ya.de"),
        ("https://example.com/പാട്ട്", "example.com"),
    ] {
        assert_eq!(card_link_host(link), Some(host), "{link}");
    }
    for link in [
        "",
        "https://",
        "https:///path",
        "http://example.com",
        "javascript:alert(1)",
        "example.com",
        "https://user@example.com/",
        "https://example.com:pw@evil.test/",
        "https://example.com\\@evil.test/",
        "https://example.com:0/",
        "https://example.com:99999/",
        "https://example..com/",
        "https://münchen.de/",
        "https://[::1]/",
        "https://example.com/a b",
        " https://example.com",
        "https://example.com/\u{0}",
        "പാട്ട് https://example.com",
    ] {
        assert_eq!(card_link_host(link), None, "{link}");
    }
    let longest = format!("https://e.com/{}", "a".repeat(MAX_CARD_LINK_BYTES - 14));
    assert_eq!(card_link_host(&longest), Some("e.com"));
    assert_eq!(card_link_host(&format!("{longest}a")), None);
}

// spec: polaroid-cards/a-card-flips-and-opens-its-link
#[test]
fn music_and_video_sites_show_a_play_symbol() {
    for host in [
        "open.spotify.com",
        "youtu.be",
        "music.youtube.com",
        "M.YouTube.com",
        "artist.bandcamp.com",
    ] {
        assert!(is_player_site(host), "{host}");
    }
    for host in ["example.com", "notspotify.com", "spotify.com.evil.test"] {
        assert!(!is_player_site(host), "{host}");
    }
}

// spec: polaroid-cards/fetching-a-link-is-bounded
#[test]
fn a_link_is_never_fetched_from_a_private_address() {
    for address in [
        "0.0.0.0",
        "10.1.2.3",
        "100.64.0.1",
        "127.0.0.1",
        "169.254.169.254",
        "172.16.0.1",
        "192.168.1.1",
        "192.0.0.1",
        "198.18.0.1",
        "224.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "fc00::1",
        "fd12::1",
        "fe80::1",
        "fec0::1",
        "ff02::1",
        "2001:db8::1",
        "::ffff:192.168.1.1",
        "64:ff9b::10.0.0.1",
        "2002:c0a8:0101::1",
    ] {
        assert!(
            refused_card_address(address.parse().expect("an address")),
            "{address}"
        );
    }
    for address in [
        "1.1.1.1",
        "100.63.0.1",
        "172.32.0.1",
        "2606:4700::1111",
        "::ffff:1.1.1.1",
        "64:ff9b::1.1.1.1",
    ] {
        assert!(
            !refused_card_address(address.parse().expect("an address")),
            "{address}"
        );
    }
}

// spec: polaroid-cards/every-card-has-its-own-tilt
#[test]
fn the_tilt_comes_from_the_message_id() {
    let mut left = 0;
    let mut tilts = Vec::new();
    for n in 0..=255u8 {
        let mut id = [0u8; 16];
        id[0] = n;
        id[1] = n.wrapping_mul(37);
        let tilt = card_tilt_millidegrees(&id);
        assert_eq!(tilt, card_tilt_millidegrees(&id));
        assert!(
            (MIN_CARD_TILT_DEGREES * 1000..=MAX_CARD_TILT_DEGREES * 1000).contains(&tilt.abs())
        );
        left += usize::from(tilt < 0);
        tilts.push(tilt);
    }
    assert_eq!(left, 128);
    tilts.sort_unstable();
    tilts.dedup();
    assert!(tilts.len() > 200);
    assert_eq!(
        card_tilt_millidegrees(&[0; 16]),
        MIN_CARD_TILT_DEGREES * 1000
    );
    assert_eq!(
        card_tilt_millidegrees(&[255; 16]),
        -MAX_CARD_TILT_DEGREES * 1000
    );
}
