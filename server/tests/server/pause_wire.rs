//! device-pause on the wire (change `quiet-devices-self-rejoin`): the paused list
//! the shared rules write is the `PausedSet` of the contract, and only streams on
//! version 7 are sent `MembershipUpkeep`.

use prost::Message as _;
use protocol::device_identity::{DeviceCredential, device_id, sign_device_certificate};
use protocol::device_pause::PausedSet;

use crate::support::messaging::{GROUP_ID, Stream, world};
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{Check, pb};

/// The certificate of device `n` of Bob, signed by his identity key.
fn certificate(n: u8) -> pb::SignedDeviceCertificate {
    let auth_public_key = vec![n; 32];
    let certificate = pb::DeviceCertificate {
        device: Some(pb::DeviceRef {
            user_id: Some(pb::UserId {
                username: "bob".into(),
                server_id: "chat".into(),
            }),
            device_id: device_id(&auth_public_key).to_vec(),
        }),
        auth_public_key,
        mls_signature_public_key: vec![n ^ 0xff; 32],
        created_at: Some(prost_types::Timestamp {
            seconds: 1_790_000_000,
            nanos: 5,
        }),
    }
    .encode_to_vec();
    let identity = ed25519_dalek::SigningKey::from_bytes(&[42; 32]);
    let signature = sign_device_certificate(&identity, &certificate).to_vec();
    pb::SignedDeviceCertificate {
        certificate,
        signature,
    }
}

// spec: device-pause/paused-list-in-the-group-context
#[test]
fn the_shared_paused_set_is_the_contracts_message() {
    let mut credentials: Vec<(DeviceCredential, pb::SignedDeviceCertificate)> = [1, 2, 3]
        .map(|n| {
            let signed = certificate(n);
            let credential =
                DeviceCredential::parse(&signed.encode_to_vec()).check("a valid credential");
            (credential, signed)
        })
        .into();
    let mut set = PausedSet::default();
    for (credential, _) in &credentials {
        set.pause(credential.clone()).check("room in the set");
    }
    set.auto_return = false;
    assert!(set.require_approval(&credentials[0].0.device_id));

    let marked = credentials[0].0.device_id;
    credentials.sort_by_key(|(credential, _)| credential.device_id);
    let message = pb::PausedSet {
        auto_return_off: true,
        devices: credentials
            .into_iter()
            .map(|(credential, signed)| pb::PausedDevice {
                certificate: Some(signed),
                needs_approval: credential.device_id == marked,
            })
            .collect(),
    }
    .encode_to_vec();
    assert_eq!(set.encode(), message);
    assert_eq!(PausedSet::parse(&message), Ok(set));
}

// spec: device-pause/a-quiet-device-is-paused
// spec: wire-transport/protocol-version-negotiation
#[tokio::test]
async fn only_version_7_streams_are_sent_a_membership_upkeep() {
    let w = world().await;
    let upkeep = || server::pb::ServerFrame {
        frame: Some(server::pb::server_frame::Frame::MembershipUpkeep(
            server::pb::MembershipUpkeep {
                group_id: GROUP_ID.to_vec(),
                ..Default::default()
            },
        )),
    };
    let phone = w.phone.device_id;

    let mut old = Stream::open_version(&w.conn, &w.phone, 6).await;
    old.sync().await;
    assert!(!w.server.state.hub.send_frame(&phone, upkeep()));
    old.assert_quiet().await;

    let mut current = Stream::open_version(&w.conn, &w.phone, 7).await;
    current.sync().await;
    assert!(w.server.state.hub.send_frame(&phone, upkeep()));
    match current.next().await {
        Out::MembershipUpkeep(upkeep) => assert_eq!(upkeep.group_id, GROUP_ID),
        other => panic!("expected a membership upkeep, got {other:?}"),
    }
}
