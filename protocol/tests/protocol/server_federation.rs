//! server-federation: the shared federation rules — link tokens and TLS pinning,
//! the home-server authority rule, link version negotiation and `server_id`
//! uniqueness, the fixed interop ceilings, and the cross-server TOFU identity rule
//! (change `server-federation`).

use protocol::server_federation::{
    FederationLink, FederationLinkProblem, HomeRole, LinkError, TLS_SPKI_SHA256_LEN,
    application_ciphertext_fits_link, handshake_envelope_fits_link, home_role, negotiate_link,
    vouch_accepted,
};
use protocol::wire_transport::{
    MAX_APPLICATION_CIPHERTEXT_BYTES, MAX_HANDSHAKE_ENVELOPE_BYTES, SUPPORTED_PROTOCOL_VERSIONS,
};

fn link(pin: [u8; TLS_SPKI_SHA256_LEN]) -> FederationLink {
    FederationLink {
        peer_relay_address: "relay.peer.example:443".to_owned(),
        peer_tls_spki_sha256: pin,
        scope: String::new(),
    }
}

// spec: server-federation/admin-to-admin-federation-link
#[test]
fn a_link_pins_exactly_its_peer_tls_key() {
    let pinned = [7u8; TLS_SPKI_SHA256_LEN];
    let link = link(pinned);
    assert!(link.pins(&pinned), "the pinned key is accepted");
}

// spec: server-federation/admin-to-admin-federation-link
#[test]
fn an_unpinned_peer_key_is_refused() {
    let link = link([7u8; TLS_SPKI_SHA256_LEN]);
    assert!(
        !link.pins(&[9u8; TLS_SPKI_SHA256_LEN]),
        "a different key is refused"
    );
    assert!(!link.pins(&[]), "an empty presented key is refused");
    assert!(
        !link.pins(&[7u8; TLS_SPKI_SHA256_LEN - 1]),
        "a truncated key is refused"
    );
}

// spec: server-federation/admin-to-admin-federation-link
#[test]
fn a_link_token_validates_its_relay_address() {
    assert_eq!(link([0u8; TLS_SPKI_SHA256_LEN]).problem(), None);
    let mut bad = link([0u8; TLS_SPKI_SHA256_LEN]);
    bad.peer_relay_address = "not-a-host-port".to_owned();
    assert_eq!(bad.problem(), Some(FederationLinkProblem::RelayAddress));
    bad.peer_relay_address = "host:notaport".to_owned();
    assert_eq!(bad.problem(), Some(FederationLinkProblem::RelayAddress));
}

// spec: server-federation/one-home-server-owns-each-shared-group-f1
#[test]
fn the_creators_server_is_the_home_the_other_forwards() {
    // A shared group created by a user on "chat": chat is home, game forwards.
    assert_eq!(home_role("chat", "chat"), HomeRole::Home);
    assert_eq!(home_role("game", "chat"), HomeRole::Forwarder);
    // A cross-server DM initiated by a user on "game": game is home.
    assert_eq!(home_role("game", "game"), HomeRole::Home);
    assert_eq!(home_role("chat", "game"), HomeRole::Forwarder);
}

// spec: server-federation/one-home-server-owns-each-shared-group-f1
#[test]
fn exactly_one_side_is_home_no_split_brain() {
    for creator in ["chat", "game"] {
        let a = home_role("chat", creator);
        let b = home_role("game", creator);
        assert_ne!(a, b, "exactly one of the two servers is the home server");
        assert!(a == HomeRole::Home || b == HomeRole::Home);
    }
}

// spec: server-federation/link-protocol-version-negotiation
#[test]
fn the_link_runs_at_the_highest_common_version() {
    // Peer supports up to 3, this build up to the current max: the link runs at 3.
    let v = negotiate_link("chat", "game", &[1, 2, 3]).expect("a common version");
    assert_eq!(v, 3);
    // Peer supports the same full set: the link runs at this build's top version.
    let top = *SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .max()
        .expect("a supported version");
    let v = negotiate_link("chat", "game", &SUPPORTED_PROTOCOL_VERSIONS).expect("a common version");
    assert_eq!(v, top);
}

// spec: server-federation/link-protocol-version-negotiation
#[test]
fn no_common_version_refuses_the_link() {
    let err = negotiate_link("chat", "game", &[99]).expect_err("no common version");
    assert_eq!(err, LinkError::NoCommonVersion);
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[test]
fn a_link_whose_peer_reports_our_own_server_id_is_refused() {
    let err =
        negotiate_link("chat", "chat", &SUPPORTED_PROTOCOL_VERSIONS).expect_err("server_id clash");
    assert_eq!(err, LinkError::ServerIdClash("chat".to_owned()));
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[test]
fn a_server_vouches_only_for_its_own_users() {
    // The peer "game" vouches for a @game user: accepted.
    assert!(vouch_accepted("game", "game"));
    // The peer "game" tries to vouch for a @chat user: ignored.
    assert!(!vouch_accepted("game", "chat"));
}

// spec: server-federation/compromise-of-a-peer-stays-contained
#[test]
fn a_peer_cannot_forge_another_servers_users() {
    // Whatever a compromised "game" asserts, it is accepted only for @game users,
    // so the blast radius stays within its own namespace.
    assert!(!vouch_accepted("game", "chat"));
    assert!(!vouch_accepted("game", "third"));
    assert!(vouch_accepted("game", "game"));
}

// spec: server-federation/fixed-interop-ceilings-across-the-link
#[test]
fn the_link_enforces_the_fixed_protocol_ceilings() {
    assert!(application_ciphertext_fits_link(
        MAX_APPLICATION_CIPHERTEXT_BYTES
    ));
    assert!(!application_ciphertext_fits_link(
        MAX_APPLICATION_CIPHERTEXT_BYTES + 1
    ));
    assert!(handshake_envelope_fits_link(MAX_HANDSHAKE_ENVELOPE_BYTES));
    assert!(!handshake_envelope_fits_link(
        MAX_HANDSHAKE_ENVELOPE_BYTES + 1
    ));
}
