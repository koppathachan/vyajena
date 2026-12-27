//! server-federation: A peer's device revocation reaches the groups it homes
//! (change `service-class-referee`, task 4.8). The test plays the linked peer
//! "game": on the home side it hands the server `PeerDeviceRevoked` frames as the
//! link does, and on the owning side it reads what the link's pump sends.

use crate::support::clients::{TestDevice, new_key};
use crate::support::harness::authed;
use crate::support::messaging::{Stream, World, commit_envelope_in, world};
use crate::support::pb::envelope::Kind;
use crate::support::pb::server_frame::Frame as Out;
use crate::support::{Check, pb, server_external_sender};

/// The shared named group the home server "chat" homes.
const SHARED: &[u8] = b"fed-revoke-group";

/// The admin creates the shared group and adds bob@game (vouched) to it; returns
/// bob's `@peer` device.
async fn shared_group_with_bob_at_game(w: &mut World) -> TestDevice {
    let server = server_external_sender(&w.conn).await;
    let request = w
        .admin
        .create_named_group(SHARED, &server, "akira@chat", true);
    w.conn
        .admin()
        .create_named_group(authed(w.admin.token(), request))
        .await
        .check("CreateNamedGroup");
    let bob_identity = new_key();
    let bob = TestDevice::new_on_server("bob", &bob_identity, "game");
    let key_package = bob.named_key_package();
    let identity_public = bob_identity.verifying_key().to_bytes().to_vec();
    let now = w.server.clock_now();
    w.server
        .state
        .store
        .call(move |conn| {
            server::federation::identities::vouch(
                conn,
                "bob",
                "game",
                &identity_public,
                protocol::service_accounts::AccountClass::User,
                now,
            )
        })
        .await
        .check("vouch bob@game");
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&[key_package]);
    w.admin_stream
        .accepted(commit_envelope_in(
            SHARED,
            epoch,
            commit,
            Some((welcome, &[&bob])),
        ))
        .await;
    w.admin.confirm();
    bob
}

fn revoked_frame(
    username: &str,
    server_id: &str,
    device_id: &[u8],
) -> server::pb::PeerDeviceRevoked {
    server::pb::PeerDeviceRevoked {
        user_id: Some(server::pb::UserId {
            username: username.to_owned(),
            server_id: server_id.to_owned(),
        }),
        device_id: device_id.to_vec(),
    }
}

/// The server-signed proposals stored for the shared group.
async fn proposals_in_shared(w: &World) -> i64 {
    w.server
        .query(|conn| {
            conn.query_row(
                "SELECT count(*) FROM envelopes WHERE group_id = ?1 AND kind = ?2",
                rusqlite::params![SHARED, Kind::Proposal as i32],
                |row| row.get(0),
            )
        })
        .await
}

/// The next server-signed `PROPOSAL` for the shared group on `stream`.
async fn shared_proposal(stream: &mut Stream) -> pb::Envelope {
    loop {
        if let Out::Envelope(envelope) = stream.next().await
            && envelope.kind == Kind::Proposal as i32
            && envelope.group_id == SHARED
        {
            assert_eq!(envelope.sender, None, "the server is the sender");
            stream.ack_in(SHARED, envelope.server_seq).await;
            return envelope;
        }
    }
}

// The scenario "The game server revokes the referee", home side: the owning
// peer's frame makes the home issue the server Remove of the leaf, a replay
// issues nothing new, each is acknowledged, and a member's commit of the Remove
// takes the leaf out.
//
// spec: server-federation/a-peers-device-revocation-reaches-the-groups-it-homes
#[tokio::test]
async fn a_peers_revocation_removes_its_leaf_from_the_groups_this_server_homes() {
    let mut w = world().await;
    let bob = shared_group_with_bob_at_game(&mut w).await;
    let bob_device = bob.device_id;
    let (link_tx, mut link_rx) = tokio::sync::mpsc::channel::<server::pb::LinkFrame>(8);
    let _notify = w
        .server
        .state
        .federation_links
        .register("game".to_owned(), link_tx);

    let frame = revoked_frame("bob", "game", &bob_device);
    server::federation::revocations::on_peer_device_revoked(&w.server.state, "game", frame.clone())
        .await;

    let proposal = shared_proposal(&mut w.admin_stream).await;
    let epoch = w.admin.epoch();
    assert_eq!(proposal.epoch, epoch);
    let ack = link_rx.recv().await.expect("an ack reaches the peer");
    match ack.frame {
        Some(server::pb::link_frame::Frame::PeerDeviceRevokedAck(ack)) => {
            assert_eq!(ack.device_id, bob_device.to_vec());
        }
        other => panic!("expected a PeerDeviceRevokedAck, got {other:?}"),
    }
    let owed = w
        .server
        .state
        .store
        .call(move |conn| {
            server::federation::revocations::proposed_epoch(conn, &bob_device, SHARED)
        })
        .await
        .check("owed remove");
    assert_eq!(owed, Some(epoch));

    // A replay changes nothing and is acknowledged again.
    server::federation::revocations::on_peer_device_revoked(&w.server.state, "game", frame).await;
    w.admin_stream.assert_quiet().await;
    assert!(matches!(
        link_rx.recv().await.and_then(|f| f.frame),
        Some(server::pb::link_frame::Frame::PeerDeviceRevokedAck(_))
    ));

    // A member commits the server's Remove of the @peer leaf.
    w.admin.receive_proposal(&proposal.ciphertext);
    let commit = w.admin.commit_pending();
    w.admin_stream
        .accepted(commit_envelope_in(SHARED, epoch, commit, None))
        .await;
    w.admin.confirm();
    let (members, owed) = w
        .server
        .state
        .store
        .call(move |conn| {
            Ok((
                server::federation::members::of_group(conn, SHARED)?,
                server::federation::revocations::proposed_epoch(conn, &bob_device, SHARED)?,
            ))
        })
        .await
        .check("after the commit");
    assert!(members.is_empty(), "the revoked @peer leaf left the group");
    assert_eq!(owed, None, "no Remove is owed for a leaf that left");
}

// The scenario "A peer cannot revoke another server's user": a frame from the
// link of "game" naming a user of this server, or of a third server, removes
// nothing and is not acknowledged.
//
// spec: server-federation/a-peers-device-revocation-reaches-the-groups-it-homes
#[tokio::test]
async fn a_peer_cannot_revoke_another_servers_user() {
    let mut w = world().await;
    let bob = shared_group_with_bob_at_game(&mut w).await;
    let (link_tx, mut link_rx) = tokio::sync::mpsc::channel::<server::pb::LinkFrame>(8);
    let _notify = w
        .server
        .state
        .federation_links
        .register("game".to_owned(), link_tx);
    let before = proposals_in_shared(&w).await;

    let state = &w.server.state;
    let laptop = w.laptop.device_id;
    for frame in [
        revoked_frame("alice", "chat", &laptop),
        revoked_frame("akira", "chat", &w.admin.device_id),
        revoked_frame("bob", "third", &bob.device_id),
    ] {
        server::federation::revocations::on_peer_device_revoked(state, "game", frame).await;
    }

    assert_eq!(proposals_in_shared(&w).await, before, "nothing removed");
    let recorded: i64 = w
        .server
        .query(|conn| {
            conn.query_row(
                "SELECT count(*) FROM federation_revoked_devices",
                [],
                |row| row.get(0),
            )
        })
        .await;
    assert_eq!(recorded, 0, "no device recorded revoked");
    assert!(
        link_rx.try_recv().is_err(),
        "an ignored frame is not acknowledged"
    );
    let pending: i64 = w
        .server
        .query(|conn| conn.query_row("SELECT count(*) FROM pi_removes", [], |row| row.get(0)))
        .await;
    assert_eq!(pending, 0, "no local device is owed a Remove");
}

// The owning side: this server revokes the device of its own user who is a
// member of a group homed by "game"; the link's pump sends `PeerDeviceRevoked`
// until the home acknowledges it, and a user with no peer-homed group causes
// nothing.
//
// spec: server-federation/a-peers-device-revocation-reaches-the-groups-it-homes
#[tokio::test]
async fn revoking_a_device_queues_a_durable_revocation_until_the_home_acks() {
    let mut w = world().await;
    let phone = w.phone.device_id;
    // "game" homes a group bob is in: it forwards him an ordered message.
    let forwarded = server::pb::ForwardFromHome {
        home_server_id: "game".to_owned(),
        group_id: SHARED.to_vec(),
        envelope: Some(server::pb::Envelope {
            msg_id: vec![7u8; 16],
            group_id: SHARED.to_vec(),
            kind: server::pb::envelope::Kind::Application as i32,
            ciphertext: w.admin.message(b"from the home"),
            server_seq: 3,
            ..Default::default()
        }),
        recipients: vec![server::pb::DeviceRef {
            user_id: Some(server::pb::UserId {
                username: "bob".to_owned(),
                server_id: "chat".to_owned(),
            }),
            device_id: phone.to_vec(),
        }],
    };
    server::federation::forward::on_forward_from_home(&w.server.state, "game", forwarded).await;

    for (device, token) in [
        (w.phone.device_id, w.phone.token().to_owned()),
        (w.laptop.device_id, w.laptop.token().to_owned()),
    ] {
        w.conn
            .devices()
            .revoke_device(authed(
                &token,
                pb::RevokeDeviceRequest {
                    device_id: device.to_vec(),
                },
            ))
            .await
            .check("RevokeDevice");
    }

    // The link to "game" comes up: its pump sends the queued revocation.
    let (peer_tx, mut peer_rx) = tokio::sync::mpsc::channel::<server::pb::LinkFrame>(8);
    let notify = w
        .server
        .state
        .federation_links
        .register("game".to_owned(), peer_tx.clone());
    let pump = tokio::spawn(server::federation::outbox::pump(
        w.server.state.clone(),
        "game".to_owned(),
        peer_tx,
        notify,
    ));
    let frame = peer_rx.recv().await.expect("a frame reaches the home");
    let revoked = match frame.frame {
        Some(server::pb::link_frame::Frame::PeerDeviceRevoked(revoked)) => revoked,
        other => panic!("expected a PeerDeviceRevoked, got {other:?}"),
    };
    let user = revoked.user_id.expect("user");
    assert_eq!(
        (user.username.as_str(), user.server_id.as_str()),
        ("bob", "chat")
    );
    assert_eq!(revoked.device_id, phone.to_vec());
    pump.abort();

    let queued = || {
        w.server.query(|conn| {
            conn.query_row(
                "SELECT count(*) FROM federation_revocation_outbox",
                [],
                |row| row.get::<_, i64>(0),
            )
        })
    };
    assert_eq!(
        queued().await,
        1,
        "only bob's device; alice is in no peer-homed group"
    );

    server::federation::revocations::on_ack(
        &w.server.state,
        "game",
        server::pb::PeerDeviceRevokedAck {
            device_id: phone.to_vec(),
        },
    )
    .await;
    assert_eq!(
        queued().await,
        0,
        "an acknowledged revocation leaves the outbox"
    );
}

/// The kinds and epochs of the frames the next link to "game" carries, in the
/// order its pump sends them, up to `count` frames.
async fn forwarded_to_game(w: &World, count: usize) -> Vec<(Kind, u64)> {
    let (link_tx, mut link_rx) = tokio::sync::mpsc::channel::<server::pb::LinkFrame>(8);
    let notify = w
        .server
        .state
        .federation_links
        .register("game".to_owned(), link_tx.clone());
    let pump = tokio::spawn(server::federation::outbox::pump(
        w.server.state.clone(),
        "game".to_owned(),
        link_tx,
        notify,
    ));
    let mut sent = Vec::new();
    while sent.len() < count {
        let frame = tokio::time::timeout(std::time::Duration::from_secs(5), link_rx.recv())
            .await
            .check("a forward within five seconds")
            .expect("the link is open");
        if let Some(server::pb::link_frame::Frame::ForwardFromHome(forward)) = frame.frame {
            let envelope = forward.envelope.expect("an envelope");
            sent.push((Kind::try_from(envelope.kind).check("kind"), envelope.epoch));
        }
    }
    pump.abort();
    sent
}

// The home's own Remove proposals, the first and the one reissued in the next
// epoch, reach the peer in the order the home gave them, on a link that was down
// when they were issued and again after that link dropped unacknowledged.
//
// spec: server-federation/the-homes-own-proposals-reach-its-peers
#[tokio::test]
async fn the_homes_own_proposals_are_forwarded_in_order_across_a_dropped_link() {
    let mut w = world().await;
    let bob = shared_group_with_bob_at_game(&mut w).await;
    let epoch = w.admin.epoch();
    server::federation::revocations::on_peer_device_revoked(
        &w.server.state,
        "game",
        revoked_frame("bob", "game", &bob.device_id),
    )
    .await;
    let commit = w.admin.self_update();
    w.admin_stream
        .accepted(commit_envelope_in(SHARED, epoch, commit, None))
        .await;
    w.admin.confirm();

    let expected = vec![
        (Kind::Commit, epoch - 1),
        (Kind::Proposal, epoch),
        (Kind::Commit, epoch),
        (Kind::Proposal, epoch + 1),
    ];
    assert_eq!(forwarded_to_game(&w, expected.len()).await, expected);
    assert_eq!(
        forwarded_to_game(&w, expected.len()).await,
        expected,
        "an unacknowledged proposal is sent again on the next link"
    );
}

fn readd_request(
    username: &str,
    server_id: &str,
    device_id: &[u8],
    group_id: &[u8],
) -> server::pb::PeerReaddRequest {
    server::pb::PeerReaddRequest {
        user_id: Some(server::pb::UserId {
            username: username.to_owned(),
            server_id: server_id.to_owned(),
        }),
        device_id: device_id.to_vec(),
        group_id: group_id.to_vec(),
    }
}

/// Makes the shared group a hidden game group in the server's records.
async fn as_game_group(w: &World) {
    w.server
        .query(|conn| {
            conn.execute(
                "UPDATE mls_groups SET parent_group_id = (SELECT group_id FROM mls_groups WHERE group_id != ?1 LIMIT 1)
                 WHERE group_id = ?1",
                [SHARED],
            )
        })
        .await;
}

// The home removes the stuck leaf once per epoch, reissues it in the next one,
// and refuses asks that are not the peer's own member's to make.
//
// spec: server-federation/a-stuck-peer-member-is-added-again
#[tokio::test]
async fn the_home_removes_a_stuck_peer_leaf_only_when_its_own_server_asks() {
    let mut w = world().await;
    let bob = shared_group_with_bob_at_game(&mut w).await;
    let state = w.server.state.clone();
    let ask = readd_request("bob", "game", &bob.device_id, SHARED);
    let before = proposals_in_shared(&w).await;

    server::federation::readd::on_peer_readd_request(&state, "game", ask.clone()).await;
    assert_eq!(proposals_in_shared(&w).await, before, "not a game group");
    as_game_group(&w).await;

    for (peer, refused) in [
        ("third", ask.clone()),
        (
            "game",
            readd_request("akira", "chat", &w.admin.device_id, SHARED),
        ),
        (
            "game",
            readd_request("carol", "game", &bob.device_id, SHARED),
        ),
        ("game", readd_request("bob", "game", &[9u8; 16], SHARED)),
        (
            "game",
            readd_request("bob", "game", &bob.device_id, b"no-group"),
        ),
    ] {
        server::federation::readd::on_peer_readd_request(&state, peer, refused).await;
    }
    assert_eq!(proposals_in_shared(&w).await, before, "nothing removed");

    // The Welcome that first added bob is unacknowledged: he is on his way in.
    server::federation::readd::on_peer_readd_request(&state, "game", ask.clone()).await;
    assert_eq!(proposals_in_shared(&w).await, before, "a Welcome is queued");
    w.server
        .query(|conn| conn.execute("DELETE FROM federation_outbox", []))
        .await;

    server::federation::readd::on_peer_readd_request(&state, "game", ask.clone()).await;
    server::federation::readd::on_peer_readd_request(&state, "game", ask).await;
    assert_eq!(proposals_in_shared(&w).await, before + 1, "one per epoch");

    let epoch = w.admin.epoch();
    let commit = w.admin.self_update();
    w.admin_stream
        .accepted(commit_envelope_in(SHARED, epoch, commit, None))
        .await;
    w.admin.confirm();
    assert_eq!(
        proposals_in_shared(&w).await,
        before + 2,
        "reissued in the next epoch"
    );
}

// The owning server keeps the ask, sends it on every new link, and drops it when
// the device's Welcome arrives.
//
// spec: server-federation/a-stuck-peer-member-is-added-again
#[tokio::test]
async fn an_ask_is_sent_on_every_link_until_the_welcome_arrives() {
    let w = world().await;
    let phone = w.phone.device_id;
    let from_home = |server_seq: u64, welcome: bool| {
        let recipient = server::pb::DeviceRef {
            user_id: Some(server::pb::UserId {
                username: "bob".to_owned(),
                server_id: "chat".to_owned(),
            }),
            device_id: phone.to_vec(),
        };
        server::pb::ForwardFromHome {
            home_server_id: "game".to_owned(),
            group_id: SHARED.to_vec(),
            envelope: Some(server::pb::Envelope {
                msg_id: vec![server_seq as u8; 16],
                group_id: SHARED.to_vec(),
                kind: Kind::Commit as i32,
                ciphertext: vec![1],
                server_seq,
                welcome: welcome.then(|| server::pb::WelcomeBundle {
                    welcome: vec![1],
                    recipients: vec![recipient.clone()],
                }),
                ..Default::default()
            }),
            recipients: vec![recipient],
        }
    };
    let ask = || {
        let (key_packages, last_resort_key_package) =
            (vec![w.phone.key_package()], w.phone.key_package());
        authed(
            w.phone.token(),
            pb::RequestReaddRequest {
                refused_welcome_seq: 0,
                reason: "stalled".to_owned(),
                key_packages,
                last_resort_key_package,
                group_id: SHARED.to_vec(),
            },
        )
    };
    let outcome = w
        .conn
        .keys()
        .request_readd(ask())
        .await
        .check("unknown group");
    assert_eq!(
        outcome.into_inner().outcome,
        pb::ReaddOutcome::NotAMember as i32
    );

    server::federation::forward::on_forward_from_home(&w.server.state, "game", from_home(3, false))
        .await;
    let outcome = w
        .conn
        .keys()
        .request_readd(ask())
        .await
        .check("RequestReadd");
    assert_eq!(outcome.into_inner().outcome, pb::ReaddOutcome::Asked as i32);

    for _ in 0..2 {
        let (link_tx, mut link_rx) = tokio::sync::mpsc::channel::<server::pb::LinkFrame>(8);
        let notify = w
            .server
            .state
            .federation_links
            .register("game".to_owned(), link_tx.clone());
        let pump = tokio::spawn(server::federation::outbox::pump(
            w.server.state.clone(),
            "game".to_owned(),
            link_tx,
            notify,
        ));
        let frame = tokio::time::timeout(std::time::Duration::from_secs(5), link_rx.recv())
            .await
            .check("the ask within five seconds")
            .expect("the link is open");
        pump.abort();
        match frame.frame {
            Some(server::pb::link_frame::Frame::PeerReaddRequest(sent)) => {
                assert_eq!(sent, readd_request("bob", "chat", &phone, SHARED));
            }
            other => panic!("expected a PeerReaddRequest, got {other:?}"),
        }
    }

    server::federation::forward::on_forward_from_home(&w.server.state, "game", from_home(4, true))
        .await;
    let queued: i64 = w
        .server
        .query(|conn| {
            conn.query_row("SELECT count(*) FROM federation_to_home_outbox", [], |r| {
                r.get(0)
            })
        })
        .await;
    assert_eq!(queued, 0, "the Welcome answers the ask");
}

// A device's acknowledgement of a group homed by a peer empties its queue there, as
// for a group homed here.
//
// spec: server-federation/a-peer-homed-groups-envelopes-are-acknowledged
#[tokio::test]
async fn an_ack_in_a_peer_homed_group_empties_the_devices_queue() {
    let mut w = world().await;
    let forwarded = server::pb::ForwardFromHome {
        home_server_id: "game".to_owned(),
        group_id: SHARED.to_vec(),
        envelope: Some(server::pb::Envelope {
            msg_id: vec![7u8; 16],
            group_id: SHARED.to_vec(),
            kind: Kind::Application as i32,
            ciphertext: vec![1],
            server_seq: 3,
            ..Default::default()
        }),
        recipients: vec![server::pb::DeviceRef {
            user_id: Some(server::pb::UserId {
                username: "bob".to_owned(),
                server_id: "chat".to_owned(),
            }),
            device_id: w.phone.device_id.to_vec(),
        }],
    };
    server::federation::forward::on_forward_from_home(&w.server.state, "game", forwarded).await;
    let envelope = w.phone_stream.envelope().await;
    assert_eq!(envelope.group_id, SHARED);

    w.phone_stream.ack_in(SHARED, envelope.server_seq).await;
    w.phone_stream.sync().await;

    let seq = envelope.server_seq as i64;
    let queued: i64 = w
        .server
        .query(move |conn| {
            conn.query_row(
                "SELECT count(*) FROM deliveries WHERE server_seq = ?1",
                [seq],
                |r| r.get(0),
            )
        })
        .await;
    assert_eq!(queued, 0, "an acknowledged envelope leaves the queue");
}
