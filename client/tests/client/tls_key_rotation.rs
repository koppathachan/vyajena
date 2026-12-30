//! wire-transport: TLS key rotation, Rotation authority (change
//! `tls-key-rotation`), end to end against the real server. The rule variants
//! (replay, wrong signer, no authority, sequence, chain) are fast tests in
//! `protocol/tests/`; this is the one full flow: devices joined every way
//! follow rotations of the server's key and keep their messages.

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::{ADMIN, TestServer};
use client::{ConnectionState, Event, MessageBody};

const AUTHORITY: [u8; 32] = [0x5A; 32];

fn is_text(event: &Event, text: &str) -> bool {
    matches!(event, Event::Message(m) if m.body == MessageBody::Text(text.to_owned()))
}

fn texts(device: &Device) -> Vec<String> {
    device
        .client
        .history(100)
        .check("history")
        .into_iter()
        .filter_map(|m| match m.body {
            MessageBody::Text(text) => Some(text),
            _ => None,
        })
        .collect()
}

fn refused(event: &Event) -> bool {
    matches!(event, Event::ServerIdentityError)
}

/// Waits until `device` is connected again after a restart of the server.
async fn reconnected(device: &mut Device, what: &str) {
    device
        .wait_event(what, |e| {
            matches!(e, Event::Connection(ConnectionState::Connected)) || refused(e)
        })
        .await;
    assert!(
        !device.events().iter().any(refused),
        "{what}: the device refused the rotated key"
    );
}

// spec: wire-transport/tls-key-rotation
// spec: wire-transport/rotation-authority
// spec: wire-transport/grpc-over-http-2-and-pinned-tls-on-tcp-443
#[tokio::test(flavor = "multi_thread")]
async fn devices_joined_every_way_follow_rotations_and_keep_their_messages() {
    let mut server = TestServer::start().await;
    // The owner installs the authority after first start: the bootstrap
    // invite carries none, so the admin learns it from its first connection
    // to the pinned key (an invite from before this change).
    server.install_rotation_authority(AUTHORITY);
    server.restart().await;
    let mut admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    for d in [&admin, &alice] {
        d.wait_members(&[member(&admin), member(&alice)]).await;
    }
    let id = alice.client.send_text("before").check("send");
    alice
        .wait_event(
            "accepted",
            |e| matches!(e, Event::SendStatus { id: i, .. } if *i == id),
        )
        .await;
    admin.wait_event("before", |e| is_text(e, "before")).await;

    // Erin joins with an invite that carries the authority, and the admin
    // links a tablet; neither connects again before the rotation.
    let invite = admin.client.create_invite("erin").await.check("invite");
    let mut erin = Device::new().await;
    erin.client
        .register(&invite.payload)
        .await
        .check("erin registers");
    let mut tablet = Device::new().await;
    let request = tablet.client.link_request().await.check("link request");
    let approval = admin.client.approve_link(&request).await.check("approve");
    assert_eq!(
        tablet
            .client
            .complete_link(&approval)
            .await
            .check("complete link"),
        user(ADMIN)
    );

    // Alice goes offline; the admin queues a message for her.
    alice.client.stop();
    let queued = admin.client.send_text("queued").check("send");
    admin
        .wait_event(
            "queued accepted",
            |e| matches!(e, Event::SendStatus { id: i, .. } if *i == queued),
        )
        .await;

    // Two rotations while Alice is offline; the admin's phone is online
    // through both.
    let old_pin = server.state.keys.tls_spki_sha256();
    server.relay.cut();
    server.restart_rotated(AUTHORITY).await;
    server.relay.restore();
    reconnected(&mut admin, "the admin after the first rotation").await;
    server.relay.cut();
    server.restart_rotated(AUTHORITY).await;
    server.relay.restore();
    assert_ne!(server.state.keys.tls_spki_sha256(), old_pin);
    reconnected(&mut admin, "the admin after the second rotation").await;

    // Alice catches up across both: her history stays and the queued
    // message arrives.
    alice.restart().await;
    alice
        .wait_event("the queued message", |e| is_text(e, "queued"))
        .await;
    assert!(!alice.events().iter().any(refused));
    assert_eq!(texts(&alice), ["before", "queued"]);
    assert!(texts(&admin).contains(&"before".to_owned()));

    // Erin and the tablet connect for the second time: they follow too.
    erin.client.start().await.check("start erin");
    reconnected(&mut erin, "erin").await;
    tablet.client.start().await.check("start tablet");
    reconnected(&mut tablet, "the tablet").await;
    for d in [&admin, &alice, &erin, &tablet] {
        server.wait_connected(&d.device_id()).await;
    }

    // Every device reported the authority it holds when it authenticated.
    let ids: Vec<Vec<u8>> = [&admin, &alice, &erin, &tablet]
        .iter()
        .map(|d| d.device_id().to_vec())
        .collect();
    let reported = server
        .query(move |conn| {
            ids.iter()
                .map(|id| {
                    conn.query_row(
                        "SELECT tls_rotation_authority_sha256 IS NOT NULL FROM devices
                         WHERE device_id = ?1",
                        [id],
                        |row| row.get::<_, bool>(0),
                    )
                })
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .await;
    assert_eq!(reported, [true; 4]);
}

// spec: wire-transport/rotation-authority
// spec: device-identity/invites
#[test]
fn invites_and_link_approvals_carry_the_authority_and_older_ones_still_decode() {
    use client::UserId;
    use client::identity::{Invite, LinkApproval};

    let invite = Invite {
        relay_address: "relay.example:443".to_owned(),
        tls_pin: [1; 32],
        tls_rotation_authority: Some([2; 32]),
        code: "code".to_owned(),
        user: UserId::new("erin", "chat"),
        secret: None,
        owner: None,
    };
    assert_eq!(Invite::decode(&invite.encode()), Ok(invite.clone()));
    let older = Invite {
        tls_rotation_authority: None,
        ..invite.clone()
    };
    assert_eq!(
        Invite::decode(&older.encode())
            .check("an invite without the field")
            .tls_rotation_authority,
        None
    );

    let approval = LinkApproval {
        relay_address: "relay.example:443".to_owned(),
        tls_pin: [1; 32],
        tls_rotation_authority: Some([2; 32]),
        user: UserId::new("akira", "chat"),
        identity_key: Some([3; 32]),
        owner: Some(client::identity::Owner {
            user: UserId::new("alice", "chat"),
            identity_key: [4; 32],
        }),
    };
    assert_eq!(LinkApproval::decode(&approval.encode()), Ok(approval));

    // A truncated authority is refused rather than half-trusted.
    let mut bytes = invite.encode();
    let at = bytes.len() - 32;
    bytes[at - 1] = 31;
    bytes.pop();
    assert!(Invite::decode(&bytes).is_err());
}
