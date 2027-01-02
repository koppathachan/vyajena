//! server-federation: the shared federation rules — link tokens and TLS pinning,
//! the home-server authority rule, link version negotiation and `server_id`
//! uniqueness, the fixed interop ceilings, and the cross-server TOFU identity rule
//! (change `server-federation`).

use protocol::server_federation::{
    FederationLink, FederationLinkProblem, ForwardAdmit, HomeSequenceCursor, LinkError,
    PeerDeviceRefused, TLS_SPKI_SHA256_LEN, application_ciphertext_fits_link,
    forwarder_sees_member, handshake_envelope_fits_link, negotiate_link, peer_owned_device,
    vouch_accepted,
};
use protocol::wire_transport::{
    MAX_APPLICATION_CIPHERTEXT_BYTES, MAX_HANDSHAKE_ENVELOPE_BYTES, SUPPORTED_PROTOCOL_VERSIONS,
};

fn link(pin: [u8; TLS_SPKI_SHA256_LEN]) -> FederationLink {
    FederationLink {
        peer_server_id: "game".to_owned(),
        peer_relay_address: "relay.peer.example:443".to_owned(),
        peer_tls_spki_sha256: pin,
        peer_rotation_authority: None,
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

// spec: server-federation/a-user-talks-only-to-their-own-server
#[test]
fn the_forwarder_delivers_forwarded_envelopes_in_server_seq_order() {
    let mut cursor = HomeSequenceCursor::new();
    assert_eq!(cursor.delivered_through(), None);
    // The home server's counter is global, so this group sees gaps (5, 9, 40):
    // each is newer than the last, so each is delivered.
    assert_eq!(cursor.admit(5), ForwardAdmit::Deliver);
    assert_eq!(cursor.admit(9), ForwardAdmit::Deliver);
    assert_eq!(cursor.admit(40), ForwardAdmit::Deliver);
    assert_eq!(cursor.delivered_through(), Some(40));
}

// spec: server-federation/a-user-talks-only-to-their-own-server
#[test]
fn the_forwarder_drops_a_replayed_forwarded_envelope() {
    // After a reconnect the home server may re-forward from the last ack: the
    // forwarder delivers each server_seq exactly once.
    let mut cursor = HomeSequenceCursor::resuming_from(40);
    assert_eq!(cursor.admit(9), ForwardAdmit::Duplicate);
    assert_eq!(cursor.admit(40), ForwardAdmit::Duplicate);
    assert_eq!(cursor.admit(41), ForwardAdmit::Deliver);
    assert_eq!(cursor.delivered_through(), Some(41));
}

// spec: server-federation/a-forwarder-sees-only-its-own-users-leaves
#[test]
fn a_forwarder_learns_only_its_own_users_members() {
    // "game" forwards for a group homed on "chat": it sees its own @game members,
    // never the home side's @chat roster.
    assert!(forwarder_sees_member("game", "game"));
    assert!(!forwarder_sees_member("chat", "game"));
    assert!(!forwarder_sees_member("third", "game"));
}

// spec: server-federation/link-protocol-version-negotiation
#[test]
fn the_link_runs_at_the_highest_common_version() {
    // A peer from before invite proofs lists more versions than this build: the
    // link runs at the one they share.
    let v = negotiate_link("chat", "game", "game", &[1, 2, 3, 4, 5, 6, 7, 8])
        .expect("a common version");
    assert_eq!(v, 8);
    // Peer supports the same full set: the link runs at this build's top version.
    let top = *SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .max()
        .expect("a supported version");
    let v = negotiate_link("chat", "game", "game", &SUPPORTED_PROTOCOL_VERSIONS)
        .expect("a common version");
    assert_eq!(v, top);
}

// spec: server-federation/link-protocol-version-negotiation
#[test]
fn no_common_version_refuses_the_link() {
    let err = negotiate_link("chat", "game", "game", &[99]).expect_err("no common version");
    assert_eq!(err, LinkError::NoCommonVersion);
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[test]
fn a_link_whose_peer_reports_our_own_server_id_is_refused() {
    let err = negotiate_link("chat", "chat", "chat", &SUPPORTED_PROTOCOL_VERSIONS)
        .expect_err("server_id clash");
    assert_eq!(err, LinkError::ServerIdClash("chat".to_owned()));
}

// spec: server-federation/admin-to-admin-federation-link
#[test]
fn a_pinned_peer_reporting_a_different_server_id_is_refused() {
    // H1: the link pins "game" but the peer behind the pinned key claims "evil";
    // the pin authenticates the key, not the identity, so this is refused.
    let err = negotiate_link("chat", "game", "evil", &SUPPORTED_PROTOCOL_VERSIONS)
        .expect_err("peer id mismatch");
    assert_eq!(
        err,
        LinkError::PeerIdMismatch {
            expected: "game".to_owned(),
            got: "evil".to_owned(),
        }
    );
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

// spec: server-federation/a-peers-device-revocation-reaches-the-groups-it-homes
#[test]
fn a_peer_revokes_its_own_users_device() {
    assert_eq!(
        peer_owned_device("game", "chat", Some("game"), &[0x5Au8; 16]),
        Ok([0x5Au8; 16])
    );
}

// spec: server-federation/a-peers-device-revocation-reaches-the-groups-it-homes
#[test]
fn a_peer_cannot_revoke_another_servers_user() {
    assert_eq!(
        peer_owned_device("game", "chat", Some("chat"), &[0x5Au8; 16]),
        Err(PeerDeviceRefused::OwnUser),
        "the home's own user"
    );
    assert_eq!(
        peer_owned_device("game", "chat", Some("third"), &[0x5Au8; 16]),
        Err(PeerDeviceRefused::NotThePeersUser),
        "a third server's user"
    );
    assert_eq!(
        peer_owned_device("game", "chat", None, &[0x5Au8; 16]),
        Err(PeerDeviceRefused::NoUser)
    );
}

// spec: server-federation/a-peers-device-revocation-reaches-the-groups-it-homes
#[test]
fn a_revocation_with_a_malformed_device_id_is_ignored() {
    for bad in [&[][..], &[1u8; 15][..], &[1u8; 17][..]] {
        assert_eq!(
            peer_owned_device("game", "chat", Some("game"), bad),
            Err(PeerDeviceRefused::BadDeviceId)
        );
    }
}
