//! client-runtime: Connection lifecycle, end to end against the real server:
//! pinned TLS, challenge auth, token renewal, one `Connect` stream and
//! reconnect with backoff (client-core task 4.2).

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::identity::Invite;
use client::net::NetError;
use client::{ClientError, ConnectionState, Event, SendStatus};
use protocol::wire_transport::{LINK_PROBE_TIMEOUT, SEND_ANSWER_WAIT};

/// One minute past a session token's renewal point: the server's token lifetime
/// less the core's 5 minute renewal margin.
const PAST_RENEWAL: Duration =
    Duration::from_secs(protocol::wire_transport::SESSION_TOKEN_MAX_LIFETIME.as_secs() - 4 * 60);

// spec: client-runtime/connection-lifecycle
// spec: wire-transport/grpc-over-http-2-and-pinned-tls-on-tcp-443
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_pin_is_a_server_identity_error() {
    let server = TestServer::start().await;
    let mut invite = Invite::decode(&server.bootstrap).check("bootstrap invite");
    invite.tls_pin[0] ^= 0xff;
    let mut admin = Device::new().await;
    let result = admin.client.register(&invite.encode()).await;
    assert!(
        matches!(result, Err(ClientError::Net(NetError::ServerIdentity))),
        "{result:?}"
    );
    admin
        .wait_event("a server identity error", |e| {
            matches!(e, Event::ServerIdentityError)
        })
        .await;
    // Nothing was created on the server: the right invite still works.
    admin
        .client
        .register(&server.bootstrap)
        .await
        .check("register");
}

// spec: client-runtime/connection-lifecycle
// spec: client-runtime/reconnect-after-a-dropped-stream
// spec: wire-transport/single-persistent-messaging-stream
#[tokio::test(flavor = "multi_thread")]
async fn the_core_reconnects_on_its_own_and_catches_up_in_order() {
    let mut server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    assert!(server.is_connected(&alice.device_id()));

    // The network goes away (as when Alice's laptop loses it for a minute),
    // and the server restarts meanwhile.
    server.relay.cut();
    alice
        .wait_event("the drop", |e| {
            matches!(e, Event::Connection(ConnectionState::Connecting))
        })
        .await;
    server.restart().await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    server.relay.restore();
    alice.wait_connected().await;
    let mut admin = admin;
    admin.wait_connected().await;

    // While Alice is away again, the admin adds Bob; she catches up.
    alice.client.stop();
    let mut bob = device::invited(&admin, "bob").await;
    admin.client.add_user(&user("bob")).await.check("add bob");
    bob.wait_event("bob joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    alice.client.start().await.check("start alice");
    alice.wait_connected().await;
    alice
        .wait_members(&[member(&admin), member(&alice), member(&bob)])
        .await;
    assert_eq!(alice.epoch(), admin.epoch());
}

// spec: client-runtime/connection-lifecycle
// spec: wire-transport/session-authentication
#[tokio::test(flavor = "multi_thread")]
async fn the_session_token_is_renewed_before_it_expires() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let id = admin.device_id();
    let sessions = move |server: &TestServer| {
        let state = server.state.clone();
        async move {
            state
                .store
                .call(move |conn| {
                    Ok(conn.query_row(
                        "SELECT count(*) FROM sessions WHERE device_id = ?1",
                        [id.as_slice()],
                        |row| row.get::<_, i64>(0),
                    )?)
                })
                .await
                .check("sessions")
        }
    };
    let before = sessions(&server).await;

    // Just past the renewal point on the device's clock (the token's lifetime
    // less its 5 minute margin) the token is close to expiry: the core
    // authenticates again on the same connection.
    admin.clock.advance(PAST_RENEWAL);
    let deadline = tokio::time::Instant::now() + crate::support::device::WAIT;
    while sessions(&server).await <= before {
        assert!(tokio::time::Instant::now() < deadline, "no renewal");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // The stream stayed up, and calls work with the new token.
    assert!(
        !admin
            .sees_within_quiet(|e| matches!(e, Event::Connection(ConnectionState::Connecting)))
            .await
    );
    assert!(server.is_connected(&id));
    admin.client.create_invite("alice").await.check("invite");
}

// spec: client-runtime/connection-lifecycle
#[tokio::test(flavor = "multi_thread")]
async fn a_device_clock_ahead_of_the_server_does_not_renew_on_every_tick() {
    let server = TestServer::start().await;
    let admin = device::admin(&server).await;
    let id = admin.device_id();
    let count = move |server: &TestServer| {
        let state = server.state.clone();
        async move {
            state
                .store
                .call(move |conn| {
                    Ok(conn.query_row(
                        "SELECT count(*) FROM sessions WHERE device_id = ?1",
                        [id.as_slice()],
                        |row| row.get::<_, i64>(0),
                    )?)
                })
                .await
                .check("sessions")
        }
    };
    let before = count(&server).await;
    // Three days ahead: every token the server issues looks expired already. The
    // core renews once (its old token is due), then not again.
    admin.clock.advance(Duration::from_secs(3 * 24 * 60 * 60));
    let deadline = tokio::time::Instant::now() + crate::support::device::WAIT;
    while count(&server).await <= before {
        assert!(tokio::time::Instant::now() < deadline, "no renewal");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let after_first = count(&server).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(count(&server).await, after_first, "renewing in a loop");
    assert!(server.is_connected(&id));
}

// spec: client-runtime/connection-lifecycle
#[tokio::test(flavor = "multi_thread")]
async fn a_registered_device_refuses_a_server_with_another_key() {
    let mut server = TestServer::start().await;
    let mut admin = device::admin(&server).await;
    server.relay.cut();
    server.restart_with_new_keys().await;
    server.relay.restore();
    admin
        .wait_event("a server identity error", |e| {
            matches!(e, Event::ServerIdentityError)
        })
        .await;
    // It stops trying until it is started again.
    assert!(!admin.client.is_connected());
    assert!(
        !admin
            .sees_within_quiet(|e| matches!(e, Event::Connection(ConnectionState::Connected)))
            .await
    );
    assert!(!server.is_connected(&admin.device_id()));
}

/// Waits for the idle stream's next heartbeat to reach the server and the server's
/// answer to come back: bytes up through the relay, then bytes down. On a stream
/// that is idle apart from the heartbeat — the caller must keep the server's
/// HTTP/2 keepalive from pinging (see [`TestServer::start_with_quiet_keepalive`]),
/// or a keepalive PING/ACK would move these bytes first — only the heartbeat
/// crosses, and the server answers a frame only after counting it as activity.
/// The core sends its heartbeat after [`HEARTBEAT_INTERVAL`] of real idle time.
///
/// [`HEARTBEAT_INTERVAL`]: protocol::wire_transport::HEARTBEAT_INTERVAL
async fn heartbeat_answered(server: &TestServer) {
    let (up, down) = (server.relay.bytes_up(), server.relay.bytes_down());
    let deadline = tokio::time::Instant::now()
        + protocol::wire_transport::HEARTBEAT_INTERVAL
        + crate::support::device::WAIT;
    while server.relay.bytes_up() == up {
        assert!(tokio::time::Instant::now() < deadline, "no heartbeat");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    while server.relay.bytes_down() == down {
        assert!(tokio::time::Instant::now() < deadline, "no heartbeat reply");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// spec: wire-transport/heartbeats
// spec: wire-transport/protocol-version-negotiation
// spec: client-runtime/connection-lifecycle
#[tokio::test(flavor = "multi_thread")]
async fn heartbeats_keep_an_idle_stream_open() {
    // This test watches relay bytes to spot the client's app-level heartbeat, so
    // the server's HTTP/2 keepalive must not also cross the idle stream and move
    // bytes; push it a day out of the way. The keepalive's own behaviour (closing
    // a genuinely dead connection) is covered separately.
    let server = TestServer::start_with_quiet_keepalive().await;
    // The server accepted the stream, so the first frame named a protocol
    // version it supports.
    let mut admin = device::admin(&server).await;
    let id = admin.device_id();
    server.wait_connected(&id).await;

    // 80 s pass on the server's clock with the stream idle, then the core's
    // heartbeat (sent after 25 s of real idle time) arrives and the server
    // answers it. 20 s later the stream has been open 100 s, more than the
    // server's 90 s idle limit, but silent for only 20 s: the server keeps it.
    server.clock.advance(Duration::from_secs(80));
    heartbeat_answered(&server).await;
    server.clock.advance(Duration::from_secs(20));
    assert!(
        !admin
            .sees_within_quiet(|e| matches!(e, Event::Connection(ConnectionState::Connecting)))
            .await,
        "{:?}",
        admin.events()
    );
    // The server checks idle streams every second.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(server.is_connected(&id));
    assert!(
        !admin
            .sees_within_quiet(|e| matches!(e, Event::Connection(ConnectionState::Connecting)))
            .await,
        "{:?}",
        admin.events()
    );
}

// spec: client-runtime/connection-lifecycle
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_device_is_told_once_and_stops_connecting() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let sent = bob.client.send_text("before the removal").check("send");
    bob.wait_event("accepted", |e| {
        matches!(e, Event::SendStatus { id, status: client::SendStatus::Accepted } if *id == sent)
    })
    .await;

    // The server closes Bob's open stream with PERMISSION_DENIED.
    admin
        .client
        .remove_user(&user("bob"))
        .await
        .check("remove bob");
    bob.wait_event("removed", |e| matches!(e, Event::Removed))
        .await;
    bob.wait_event("disconnected", |e| {
        matches!(e, Event::Connection(ConnectionState::Disconnected))
    })
    .await;
    // No retry: no new connecting state, no second Removed.
    assert!(
        !bob.sees_within_quiet(|e| matches!(
            e,
            Event::Connection(ConnectionState::Connecting | ConnectionState::Connected)
                | Event::Removed
        ))
        .await,
        "{:?}",
        bob.events()
    );
    assert!(!bob.client.is_connected());
    server.wait_disconnected(&bob.device_id()).await;
    // reconnect_now does not undo it.
    bob.client.reconnect_now();
    assert!(
        !bob.sees_within_quiet(|e| matches!(e, Event::Connection(ConnectionState::Connecting)))
            .await
    );
    // History stays readable.
    let history = bob.client.history(10).check("history");
    assert!(history.iter().any(|m| m.id == sent), "{history:?}");
}

// spec: client-runtime/connection-lifecycle
#[tokio::test(flavor = "multi_thread")]
async fn a_revoked_device_is_told_by_authenticate() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    bob.client.stop();
    admin
        .client
        .remove_user(&user("bob"))
        .await
        .check("remove bob");

    // Back online: Devices.Authenticate answers PERMISSION_DENIED.
    bob.client.start().await.check("start bob");
    bob.wait_event("removed", |e| matches!(e, Event::Removed))
        .await;
    assert!(
        !bob.sees_within_quiet(|e| matches!(
            e,
            Event::Connection(ConnectionState::Connecting | ConnectionState::Connected)
                | Event::Removed
        ))
        .await,
        "{:?}",
        bob.events()
    );
    assert!(!server.is_connected(&bob.device_id()));
}

/// How many session rows the server holds for `device`: one per `Authenticate`, so
/// a resumed reconnect adds none and a full handshake adds one.
async fn session_count(server: &TestServer, device: [u8; 16]) -> i64 {
    let state = server.state.clone();
    state
        .store
        .call(move |conn| {
            Ok(conn.query_row(
                "SELECT count(*) FROM sessions WHERE device_id = ?1",
                [device.as_slice()],
                |row| row.get::<_, i64>(0),
            )?)
        })
        .await
        .check("sessions")
}

// spec: client-runtime/connection-lifecycle
// spec: wire-transport/session-resume
#[tokio::test(flavor = "multi_thread")]
async fn a_valid_token_is_reused_on_reconnect() {
    let server = TestServer::start().await;
    let mut alice = device::admin(&server).await;
    let id = alice.device_id();
    // Registering and opening the first stream each authenticate once (resume
    // is a reconnect-only path, client-runtime/connection-lifecycle), so take
    // the post-connect count as the baseline; the reconnect must add nothing.
    let before = session_count(&server, id).await;
    assert!(before >= 1, "a session from registering and connecting");

    // The stream drops and comes back while the token is still valid and not
    // yet due for renewal: the core opens the new stream with the same token.
    server.relay.cut();
    alice
        .wait_event("the drop", |e| {
            matches!(e, Event::Connection(ConnectionState::Connecting))
        })
        .await;
    server.relay.restore();
    alice.wait_connected().await;
    server.wait_connected(&id).await;

    // No new `Authenticate`: the server issued no second session.
    assert_eq!(
        session_count(&server, id).await,
        before,
        "resume must not re-authenticate"
    );
}

// spec: client-runtime/connection-lifecycle
// spec: wire-transport/session-resume
#[tokio::test(flavor = "multi_thread")]
async fn a_token_due_for_renewal_falls_back_to_the_full_handshake() {
    let server = TestServer::start().await;
    let mut alice = device::admin(&server).await;
    let id = alice.device_id();
    let before = session_count(&server, id).await;

    // The stream drops, and on the device's clock the token reaches its renewal
    // point (its lifetime less 5 minutes) while it is away.
    server.relay.cut();
    alice
        .wait_event("the drop", |e| {
            matches!(e, Event::Connection(ConnectionState::Connecting))
        })
        .await;
    alice.clock.advance(PAST_RENEWAL);
    server.relay.restore();
    alice.wait_connected().await;

    // The core ran the full handshake and the server minted a fresh session.
    let deadline = tokio::time::Instant::now() + crate::support::device::WAIT;
    while session_count(&server, id).await <= before {
        assert!(
            tokio::time::Instant::now() < deadline,
            "no fresh session from the full handshake"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

// spec: client-runtime/connection-lifecycle
// spec: wire-transport/session-resume
#[tokio::test(flavor = "multi_thread")]
async fn a_token_the_server_rejects_falls_back_and_connects() {
    let server = TestServer::start().await;
    let mut alice = device::admin(&server).await;
    let id = alice.device_id();

    // The stream drops. The server forgets the token (as an eviction would) while
    // the device still believes it valid, so the resume attempt is refused.
    server.relay.cut();
    alice
        .wait_event("the drop", |e| {
            matches!(e, Event::Connection(ConnectionState::Connecting))
        })
        .await;
    let state = server.state.clone();
    state
        .store
        .call(move |conn| {
            Ok(conn.execute("DELETE FROM sessions WHERE device_id = ?1", [id.as_slice()])?)
        })
        .await
        .check("forget the session");

    server.relay.restore();
    // Connecting at all proves the core fell back to the full handshake after
    // the resume was rejected; otherwise the stream open would keep failing.
    alice.wait_connected().await;
    server.wait_connected(&id).await;
    assert_eq!(
        session_count(&server, id).await,
        1,
        "the full handshake minted one fresh session"
    );
}

// spec: client-runtime/connection-lifecycle
#[tokio::test(flavor = "multi_thread")]
async fn reconnect_now_skips_the_backoff_wait() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;

    // While connected the server answers the check and the link stays.
    alice.client.reconnect_now();
    assert!(
        !alice
            .sees_within_quiet(|e| matches!(e, Event::Connection(ConnectionState::Connecting)))
            .await
    );
    assert!(alice.client.is_connected());

    // The network goes away. After the drop and four failed attempts the
    // next wait is at least 4 seconds (backoff 0.25, 0.5, 1, 2, then 4).
    server.relay.cut();
    for what in [
        "the drop",
        "attempt 1",
        "attempt 2",
        "attempt 3",
        "attempt 4",
    ] {
        alice
            .wait_event(what, |e| {
                matches!(e, Event::Connection(ConnectionState::Connecting))
            })
            .await;
    }
    // Let attempt 4 fail (the relay refuses at once).
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    server.relay.restore();
    let asked = std::time::Instant::now();
    alice.client.reconnect_now();
    alice.wait_connected().await;
    assert!(
        asked.elapsed() < std::time::Duration::from_secs(3),
        "connected after {:?}",
        asked.elapsed()
    );
}

// spec: wire-transport/protocol-version-negotiation
// The core surfaces the server's app-version advisory (update-nudge) from the
// unauthenticated GetServerInfo it fetches before Connect, so the app can nudge
// or block an outdated version, and the server's display name for the
// Profile tab.
// spec: app-shell/profile-tab
#[tokio::test(flavor = "multi_thread")]
async fn server_advisory_surfaces_the_configured_app_versions() {
    let server = TestServer::start_with(
        "display_name = \"Family\"\n[app]\nlatest_version = \"1.6.0\"\nmin_version = \"1.4.0\"\n",
    )
    .await;
    let admin = Device::new().await;
    admin
        .client
        .register(&server.bootstrap)
        .await
        .check("register");
    let advisory = admin
        .client
        .server_advisory()
        .await
        .check("server_advisory");
    assert_eq!(advisory.latest_app_version, "1.6.0");
    assert_eq!(advisory.min_app_version, "1.4.0");
    assert_eq!(advisory.display_name, "Family");
}

// spec: wire-transport/minimum-app-version-is-enforced
#[tokio::test(flavor = "multi_thread")]
async fn an_app_below_the_minimum_is_told_to_update() {
    let server = TestServer::start_with("[app]\nmin_version = \"2.0.0\"\n").await;
    let dir = crate::support::temp_dir();
    let keys = client::keystore::MemoryKeyStore::new();
    let old = client::Client::open(
        client::ClientConfig::new(dir.path(), crate::support::shared(&keys))
            .with_app_version("1.9.9"),
    )
    .await
    .check("open");
    let result = old.register(&server.bootstrap).await;
    let Err(ClientError::Net(error)) = &result else {
        panic!("an old app registered: {result:?}");
    };
    assert_eq!(error.update_required(), Some("2.0.0"));
}

// spec: wire-transport/minimum-app-version-is-enforced
// An app that is open when the server restarts with a minimum above it hears
// "update required" on the resume and stops reconnecting.
#[tokio::test(flavor = "multi_thread")]
async fn a_restart_with_a_higher_minimum_tells_the_open_app_to_update() {
    let mut server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    admin.wait_until("connected", |c| c.is_connected()).await;

    server
        .restart_with("[app]\nmin_version = \"100.0.0\"\n")
        .await;

    let event = admin
        .wait_event("update required", |e| {
            matches!(e, Event::UpdateRequired { .. })
        })
        .await;
    let Event::UpdateRequired { min_app_version } = event else {
        unreachable!();
    };
    assert_eq!(min_app_version, "100.0.0");
    assert!(!admin.client.is_connected(), "it stops connecting");
}

// spec: hidden-game-groups/games-need-the-server-s-referee
#[tokio::test(flavor = "multi_thread")]
async fn games_are_offered_only_with_a_referee() {
    let with = TestServer::start_with("[game]\nreferee = \"referee@game\"\n").await;
    let admin = device::admin_with_group(&with).await;
    admin
        .wait_until("the server offers games", |c| {
            c.games_offered().unwrap_or(false)
        })
        .await;
}

// spec: hidden-game-groups/games-need-the-server-s-referee
#[tokio::test(flavor = "multi_thread")]
async fn no_referee_means_no_games() {
    let without = TestServer::start().await;
    let admin = device::admin_with_group(&without).await;
    admin.wait_until("connected", |c| c.is_connected()).await;
    assert!(!admin.client.games_offered().check("games offered"));
}

// spec: client-runtime/connection-lifecycle
// The phone changes network: the old connection stays open and carries nothing,
// and neither side hears of it.
#[tokio::test(flavor = "multi_thread")]
async fn a_network_change_on_a_dead_connection_reconnects_within_seconds() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;

    server.relay.freeze();
    let id = alice.client.send_text("from the train").check("send");
    let asked = std::time::Instant::now();
    alice.client.reconnect_now();
    alice
        .wait_event(
            "the message accepted",
            |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
        )
        .await;
    assert!(
        asked.elapsed() < LINK_PROBE_TIMEOUT + Duration::from_secs(5),
        "accepted after {:?}",
        asked.elapsed()
    );
    // The admin's connection froze as well and is found the same way.
    admin.client.reconnect_now();
    admin
        .wait_event("Alice's message", |e| matches!(e, Event::Message(_)))
        .await;
}

// spec: client-runtime/connection-lifecycle
// The connection dies under an open app and nothing reports a network change.
#[tokio::test(flavor = "multi_thread")]
async fn a_message_sent_on_a_dead_connection_goes_out_within_seconds() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;

    server.relay.freeze();
    let id = alice.client.send_text("anyone there?").check("send");
    let sent = std::time::Instant::now();
    alice
        .wait_event(
            "the message accepted",
            |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
        )
        .await;
    assert!(
        sent.elapsed() < SEND_ANSWER_WAIT + LINK_PROBE_TIMEOUT + Duration::from_secs(5),
        "accepted after {:?}",
        sent.elapsed()
    );
}
