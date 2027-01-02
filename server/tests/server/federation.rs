//! server-federation: the Federation link transport. A TLS-pinned peer server
//! establishes the link and the two negotiate a protocol version; an unpinned peer
//! (or one presenting no client certificate) is refused; no common version or a
//! `server_id` clash closes the link (change `server-federation`).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use hyper_util::rt::TokioIo;
use protocol::wire_transport::PROTOCOL_VERSION;
use rcgen::PublicKeyData as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_rustls::client::TlsStream;
use tokio_stream::wrappers::ReceiverStream;
use tonic::transport::{Channel, Endpoint};

use crate::support::clients::new_key;
use crate::support::harness::{Blobs, TestServer, authed};
use crate::support::messaging::{World, commit_envelope_in, envelope_in, world, world_on};
use crate::support::pb::federation_client::FederationClient;
use crate::support::{Check, pb, server_external_sender, tls_client};

/// A 16-byte named-group id for the federation membership tests.
const FED_NAMED: &[u8] = b"fed-named-group1";

/// The admin creates a named group (server-federation membership tests reuse it
/// as the shared group a @peer member joins).
async fn create_fed_named(w: &mut World) {
    let server = server_external_sender(&w.conn).await;
    let request = w
        .admin
        .create_named_group(FED_NAMED, &server, "akira@chat", true);
    w.conn
        .admin()
        .create_named_group(authed(w.admin.token(), request))
        .await
        .check("CreateNamedGroup");
}

/// A federated peer's TLS identity: a self-signed certificate (as the server makes
/// its own) and the 32-byte SPKI pin a FederationLink would carry.
struct PeerIdentity {
    cert: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
    pin: [u8; 32],
}

fn peer_identity() -> PeerIdentity {
    let keypair = rcgen::KeyPair::generate().expect("keypair");
    let params =
        rcgen::CertificateParams::new(vec!["vyajena2-server".to_owned()]).expect("cert params");
    let cert = params.self_signed(&keypair).expect("self-signed cert");
    let pin: [u8; 32] = Sha256::digest(keypair.subject_public_key_info()).into();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(keypair.serialize_der()));
    PeerIdentity {
        cert: cert.der().clone(),
        key,
        pin,
    }
}

/// The `[[federation_link]]` config that pins `pin` and binds it to peer "game"
/// (the id every federation test's peer client sends in its `LinkHello`).
fn link_config(pin: &[u8; 32]) -> String {
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(pin);
    format!(
        "[[federation_link]]\npeer_server_id = \"game\"\npeer_relay_address = \"peer.example:443\"\npeer_tls_spki_sha256 = \"{b64}\"\n"
    )
}

/// Wraps a connected TLS stream in a gRPC channel, as the harness does for a
/// device connection.
async fn channel_over(tls: TlsStream<TcpStream>) -> Channel {
    let slot = Arc::new(Mutex::new(Some(tls)));
    Endpoint::from_static("http://vyajena2-server")
        .connect_with_connector(tower::service_fn(move |_| {
            let stream = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
            async move {
                stream
                    .map(TokioIo::new)
                    .ok_or_else(|| std::io::Error::other("test connection already used"))
            }
        }))
        .await
        .check("gRPC channel")
}

/// A `Federation` client over an mTLS connection presenting `peer` as the client
/// certificate, pinned to the server's key (a federated peer server).
async fn peer_client(server: &TestServer, peer: &PeerIdentity) -> FederationClient<Channel> {
    let tls = tls_client::connect_pinned_mtls(
        server.addr,
        server.pin,
        peer.cert.clone(),
        peer.key.clone_key(),
    )
    .await
    .check("mTLS connection");
    FederationClient::new(channel_over(tls).await)
}

fn hello(server_id: &str, supported: Vec<u32>) -> pb::LinkFrame {
    pb::LinkFrame {
        frame: Some(pb::link_frame::Frame::Hello(pb::LinkHello {
            protocol_version: supported.iter().copied().max().unwrap_or(0),
            supported_protocol_versions: supported,
            server_id: server_id.to_owned(),
            rotation_authority_sha256: Vec::new(),
        })),
    }
}

fn heartbeat() -> pb::LinkFrame {
    pb::LinkFrame {
        frame: Some(pb::link_frame::Frame::Heartbeat(pb::LinkHeartbeat {})),
    }
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[tokio::test]
async fn a_vouched_peer_identity_is_pinned_on_first_sight_and_a_swap_is_refused() {
    use server::federation::identities::{self, Vouched};
    let server = TestServer::start().await;
    let now = server.clock_now();
    let key_a = vec![0xA1u8; 32];
    let key_b = vec![0xB2u8; 32];

    // First vouch for carol@game pins her key (TOFU).
    let first = server
        .state
        .store
        .call(move |conn| {
            identities::vouch(
                conn,
                "carol",
                "game",
                &key_a,
                protocol::service_accounts::AccountClass::User,
                now,
            )
        })
        .await
        .check("first vouch");
    assert_eq!(first, Vouched::Learned);

    // The same key again is a no-op; a DIFFERENT key is refused and the pin kept.
    let (again, swap, pinned) = {
        let key_a = vec![0xA1u8; 32];
        let key_b2 = key_b.clone();
        server
            .state
            .store
            .call(move |conn| {
                let again = identities::vouch(
                    conn,
                    "carol",
                    "game",
                    &key_a,
                    protocol::service_accounts::AccountClass::User,
                    now,
                )?;
                let swap = identities::vouch(
                    conn,
                    "carol",
                    "game",
                    &key_b2,
                    protocol::service_accounts::AccountClass::User,
                    now,
                )?;
                let pinned = identities::identity(conn, "carol", "game")?;
                Ok((again, swap, pinned))
            })
            .await
            .check("re-vouch")
    };
    assert_eq!(again, Vouched::AlreadyPinned);
    assert_eq!(
        swap,
        Vouched::Conflict,
        "a compromised peer cannot swap a pin"
    );
    assert_eq!(
        pinned.as_deref(),
        Some(&[0xA1u8; 32][..]),
        "the first key stays pinned"
    );

    // An unknown @peer user has no pinned identity.
    let none = server
        .state
        .store
        .call(move |conn| identities::identity(conn, "nobody", "game"))
        .await
        .check("unknown identity");
    assert_eq!(none, None);
}

// A pinned @peer identity whose owning server later reports another account
// class, with the same key, is a conflict like a changed key: the first class
// stays pinned, so a peer cannot turn a user into the referee or back.
//
// spec: service-accounts/account-class-travels-over-federation
#[tokio::test]
async fn a_changed_account_class_for_a_pinned_peer_identity_is_a_conflict() {
    use protocol::service_accounts::AccountClass;
    use server::federation::identities::{self, Vouched};
    let server = TestServer::start().await;
    let now = server.clock_now();
    let (first, flipped, flipped_back, pinned) = server
        .state
        .store
        .call(move |conn| {
            let key = [0xC3u8; 32];
            let first =
                identities::vouch(conn, "referee", "game", &key, AccountClass::Referee, now)?;
            let flipped =
                identities::vouch(conn, "referee", "game", &key, AccountClass::User, now)?;
            let carol = identities::vouch(conn, "carol", "game", &key, AccountClass::User, now)?;
            let flipped_back =
                identities::vouch(conn, "carol", "game", &key, AccountClass::Referee, now)?;
            assert_eq!(carol, Vouched::Learned);
            let pinned = identities::identity_with_class(conn, "referee", "game")?;
            Ok((first, flipped, flipped_back, pinned))
        })
        .await
        .check("vouch with a changed class");
    assert_eq!(first, Vouched::Learned);
    assert_eq!(flipped, Vouched::Conflict, "REFEREE to USER is refused");
    assert_eq!(
        flipped_back,
        Vouched::Conflict,
        "USER to REFEREE is refused"
    );
    assert_eq!(
        pinned,
        Some((vec![0xC3u8; 32], AccountClass::Referee)),
        "the first class stays pinned"
    );
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[tokio::test]
async fn a_server_serves_its_clients_a_vouched_peer_identity() {
    let w = world().await;
    let key = new_key().verifying_key().to_bytes().to_vec();
    let now = w.server.clock_now();
    let vouch_key = key.clone();
    w.server
        .state
        .store
        .call(move |conn| {
            server::federation::identities::vouch(
                conn,
                "bob",
                "game",
                &vouch_key,
                protocol::service_accounts::AccountClass::User,
                now,
            )
        })
        .await
        .check("vouch bob@game");

    // A local client asks its own server for a @peer user's identity; the server
    // serves the pinned vouched key (D5), so the client pins it on first sight.
    let served = w
        .conn
        .keys()
        .get_identity_keys(authed(
            w.admin.token(),
            pb::GetIdentityKeysRequest {
                user_ids: vec![pb::UserId {
                    username: "bob".into(),
                    server_id: "game".into(),
                }],
            },
        ))
        .await
        .check("GetIdentityKeys @peer")
        .into_inner();
    assert_eq!(served.keys.len(), 1);
    assert_eq!(
        served.keys[0].identity_public_key, key,
        "the server serves the vouched @peer key"
    );
    assert_eq!(
        served.keys[0].user_id.as_ref().check("user id").server_id,
        "game"
    );

    // A @peer user this server never vouched for is unknown.
    let missing = w
        .conn
        .keys()
        .get_identity_keys(authed(
            w.admin.token(),
            pb::GetIdentityKeysRequest {
                user_ids: vec![pb::UserId {
                    username: "mallory".into(),
                    server_id: "game".into(),
                }],
            },
        ))
        .await;
    assert_eq!(
        missing.err().check("an unvouched @peer is refused").code(),
        tonic::Code::NotFound,
    );
}

// spec: server-federation/one-bidirectional-link-reusing-existing-relays
#[tokio::test]
async fn the_server_dials_a_pinned_peer_and_negotiates() {
    // The acceptor (server_id "chat") pins the dialing peer and does not dial back
    // (dial = false), so there is exactly one link; the dialer plays peer "game".
    let dialer = peer_identity();
    let config = format!("{}dial = false\n", link_config(&dialer.pin));
    let acceptor = TestServer::start_with_blobs_and_config(Blobs::Off, &config).await;

    let (tx, rx) = tokio::sync::oneshot::channel();
    let addr = acceptor.addr.to_string();
    let cert = dialer.cert.clone();
    let key = dialer.key.clone_key();
    let pin = acceptor.pin;
    let handle = tokio::spawn(async move {
        server::federation::dial::dial_and_run(
            server::federation::dial::DialPeer {
                relay_address: &addr,
                tls_spki_sha256: pin,
                server_id: "chat",
                rotation_authority: None,
                rotation_seq: 0,
            },
            cert,
            key,
            "game",
            Some(tx),
            None,
        )
        .await
    });

    let version = tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .check("dial handshake timed out")
        .check("link established");
    assert!(
        protocol::wire_transport::SUPPORTED_PROTOCOL_VERSIONS.contains(&version),
        "negotiated a supported version, got {version}"
    );
    handle.abort();
}

// spec: server-federation/admin-to-admin-federation-link
#[tokio::test]
async fn the_server_refuses_to_dial_a_peer_with_the_wrong_pin() {
    // The acceptor pins the dialer, but the dialer pins the wrong server key, so
    // the mutual-TLS handshake fails and no link is established.
    let dialer = peer_identity();
    let config = format!("{}dial = false\n", link_config(&dialer.pin));
    let acceptor = TestServer::start_with_blobs_and_config(Blobs::Off, &config).await;

    let (tx, rx) = tokio::sync::oneshot::channel();
    let addr = acceptor.addr.to_string();
    let cert = dialer.cert.clone();
    let key = dialer.key.clone_key();
    let wrong_pin = [0xFFu8; 32];
    let handle = tokio::spawn(async move {
        server::federation::dial::dial_and_run(
            server::federation::dial::DialPeer {
                relay_address: &addr,
                tls_spki_sha256: wrong_pin,
                server_id: "chat",
                rotation_authority: None,
                rotation_seq: 0,
            },
            cert,
            key,
            "game",
            Some(tx),
            None,
        )
        .await
    });

    // The handshake never completes, so the established signal never fires.
    let established = tokio::time::timeout(Duration::from_secs(2), rx).await;
    assert!(
        established.is_err() || established.is_ok_and(|r| r.is_err()),
        "a wrong peer pin must not establish a link"
    );
    handle.abort();
}

// spec: server-federation/one-bidirectional-link-reusing-existing-relays
#[tokio::test]
async fn a_pinned_peer_establishes_the_link_and_negotiates() {
    let peer = peer_identity();
    let server = TestServer::start_with_blobs_and_config(Blobs::Off, &link_config(&peer.pin)).await;
    let mut client = peer_client(&server, &peer).await;

    let (tx, rx) = mpsc::channel(8);
    let mut inbound = client
        .link(ReceiverStream::new(rx))
        .await
        .check("open link")
        .into_inner();
    tx.send(hello("game", vec![PROTOCOL_VERSION]))
        .await
        .check("send hello");

    // The server sends its own LinkHello.
    let frame = inbound.message().await.check("read").expect("a frame");
    match frame.frame {
        Some(pb::link_frame::Frame::Hello(h)) => {
            assert_eq!(h.server_id, "chat");
            assert_eq!(h.supported_protocol_versions, [PROTOCOL_VERSION]);
        }
        other => panic!("expected a LinkHello, got {other:?}"),
    }

    // A heartbeat round-trips: the link is live.
    tx.send(heartbeat()).await.check("send heartbeat");
    let frame = inbound.message().await.check("read").expect("a frame");
    assert!(
        matches!(frame.frame, Some(pb::link_frame::Frame::Heartbeat(_))),
        "expected a heartbeat"
    );
}

/// The permission-denied status a federation call surfaces, whether on the initial
/// response or on the first stream read.
async fn link_rejected(client: &mut FederationClient<Channel>) -> tonic::Status {
    let (_tx, rx) = mpsc::channel(8);
    match client.link(ReceiverStream::new(rx)).await {
        Err(status) => status,
        Ok(response) => response
            .into_inner()
            .message()
            .await
            .expect_err("the link should be refused"),
    }
}

// spec: server-federation/admin-to-admin-federation-link
#[tokio::test]
async fn an_unpinned_peer_is_refused() {
    let peer = peer_identity();
    // The server pins a different key than the one this peer presents.
    let other = peer_identity();
    let server =
        TestServer::start_with_blobs_and_config(Blobs::Off, &link_config(&other.pin)).await;
    let mut client = peer_client(&server, &peer).await;
    let status = link_rejected(&mut client).await;
    assert_eq!(status.code(), tonic::Code::PermissionDenied, "{status:?}");
}

// spec: server-federation/admin-to-admin-federation-link
#[tokio::test]
async fn a_peer_presenting_no_client_certificate_is_refused() {
    let peer = peer_identity();
    let server = TestServer::start_with_blobs_and_config(Blobs::Off, &link_config(&peer.pin)).await;
    // Connect with no client certificate, as an ordinary device does.
    let tls = tls_client::connect_pinned(server.addr, server.pin)
        .await
        .check("tls connection");
    let mut client = FederationClient::new(channel_over(tls).await);
    let status = link_rejected(&mut client).await;
    assert_eq!(status.code(), tonic::Code::PermissionDenied, "{status:?}");
}

/// After the peer's opening hello, the server closes the link with the status
/// `read_status` returns, skipping the server's own hello.
async fn link_status_after_hello(
    client: &mut FederationClient<Channel>,
    peer_hello: pb::LinkFrame,
) -> tonic::Status {
    let (tx, rx) = mpsc::channel(8);
    let mut inbound = client
        .link(ReceiverStream::new(rx))
        .await
        .check("open link")
        .into_inner();
    tx.send(peer_hello).await.check("send hello");
    loop {
        match inbound.message().await {
            // The server's own hello arrives first; keep reading for the close.
            Ok(Some(_)) => {}
            Ok(None) => panic!("link closed without a status"),
            Err(status) => return status,
        }
    }
}

// spec: server-federation/link-protocol-version-negotiation
// spec: server-federation/cross-server-identity-vouching-with-tofu
// spec: server-federation/admin-to-admin-federation-link
#[tokio::test]
async fn a_hello_with_no_common_version_or_a_wrong_server_id_closes_the_link() {
    let peer = peer_identity();
    let server = TestServer::start_with_blobs_and_config(Blobs::Off, &link_config(&peer.pin)).await;
    let mut client = peer_client(&server, &peer).await;
    let status = link_status_after_hello(&mut client, hello("game", vec![99])).await;
    assert_eq!(status.code(), tonic::Code::FailedPrecondition, "{status:?}");
    // The peer claims "chat", this server's own id: server_id must be globally unique.
    let status = link_status_after_hello(&mut client, hello("chat", vec![PROTOCOL_VERSION])).await;
    assert_eq!(status.code(), tonic::Code::FailedPrecondition, "{status:?}");
    // H1: the link pins "game" (link_config). A peer that presents the pinned key
    // but claims a different id is an impersonation attempt: the pin
    // authenticates the key, not the identity.
    let status = link_status_after_hello(&mut client, hello("evil", vec![PROTOCOL_VERSION])).await;
    assert_eq!(status.code(), tonic::Code::FailedPrecondition, "{status:?}");
}

// spec: server-federation/cross-server-members-are-represented-without-re-keying-local-identity
#[tokio::test]
async fn remote_members_are_recorded_and_rebuilt_without_a_local_devices_row() {
    use server::federation::members::{self, RemoteMember};
    use server::store::records::device_id_from;

    let server = TestServer::start().await;
    let (first, after_rebuild) = server
        .state
        .store
        .call(move |conn| {
            // A shared group the home server hosts; its @peer members have no
            // local `devices` row, so they cannot go in `mls_members`.
            let group_id = b"fed-shared-group".to_vec();
            conn.execute(
                "INSERT INTO mls_groups (group_id, kind, epoch, pi_sender_index, created_at)
                 VALUES (?1, 'named', 0, 0, 0)",
                (group_id.as_slice(),),
            )?;
            let members = vec![
                RemoteMember {
                    leaf_index: 3,
                    device_id: device_id_from(&[0x11u8; 16]).expect("device id"),
                    username: "bob".into(),
                    server_id: "game".into(),
                },
                RemoteMember {
                    leaf_index: 5,
                    device_id: device_id_from(&[0x22u8; 16]).expect("device id"),
                    username: "carol".into(),
                    server_id: "game".into(),
                },
            ];
            members::replace(conn, &group_id, &members)?;
            let first = members::of_group(conn, &group_id)?;
            // A commit rebuilds the set from the tree: replace, never append.
            members::replace(conn, &group_id, &members[..1])?;
            let after_rebuild = members::of_group(conn, &group_id)?;
            Ok((first, after_rebuild))
        })
        .await
        .check("remote members round trip");

    assert_eq!(first.len(), 2, "both @peer members recorded");
    assert_eq!(first[0].leaf_index, 3);
    assert_eq!(first[0].username, "bob");
    assert_eq!(
        first[0].server_id, "game",
        "a @peer member carries its own server_id"
    );
    assert_eq!(first[1].username, "carol");
    assert_eq!(after_rebuild.len(), 1, "a rebuild replaces the set");
    assert_eq!(after_rebuild[0].username, "bob");
}

// spec: server-federation/cross-server-delivery-is-eventually-complete
#[tokio::test]
async fn member_leave_drops_a_departed_peers_outbox() {
    // L3 (design D18): when a commit removes a peer's last @peer member from a
    // group, the home drops that peer's stale home->peer outbox rows, so nothing
    // lingers or is forwarded to a peer that no longer participates.
    use server::federation::members::{self, RemoteMember};
    use server::federation::outbox;
    use server::store::records::device_id_from;

    let server = TestServer::start().await;
    let (before_leave, after_leave) = server
        .state
        .store
        .call(move |conn| {
            let group_id = b"fed-leave-group1".to_vec();
            conn.execute(
                "INSERT INTO mls_groups (group_id, kind, epoch, pi_sender_index, created_at)
                 VALUES (?1, 'named', 0, 0, 0)",
                (group_id.as_slice(),),
            )?;
            // A @peer member of "game" and a ForwardFromHome owed to "game".
            members::replace(
                conn,
                &group_id,
                &[RemoteMember {
                    leaf_index: 3,
                    device_id: device_id_from(&[0x11u8; 16]).expect("device id"),
                    username: "bob".into(),
                    server_id: "game".into(),
                }],
            )?;
            let frame = server::pb::LinkFrame {
                frame: Some(server::pb::link_frame::Frame::ForwardFromHome(
                    server::pb::ForwardFromHome::default(),
                )),
            };
            outbox::enqueue_from_home(conn, "game", 7, &group_id, &frame)?;
            let before_leave = count_outbox(conn, "game", &group_id)?;
            // The commit removes bob: the rebuilt roster has no "game" member.
            members::replace(conn, &group_id, &[])?;
            let after_leave = count_outbox(conn, "game", &group_id)?;
            Ok((before_leave, after_leave))
        })
        .await
        .check("outbox before and after the leave");

    assert_eq!(
        before_leave, 1,
        "the forward is queued while the member is present"
    );
    assert_eq!(
        after_leave, 0,
        "the departed peer's outbox rows are dropped"
    );
}

/// Rows in the home->peer outbox for `(peer, group_id)`.
fn count_outbox(
    conn: &rusqlite::Connection,
    peer: &str,
    group_id: &[u8],
) -> Result<i64, server::store::StoreError> {
    Ok(conn.query_row(
        "SELECT count(*) FROM federation_outbox WHERE peer_server_id = ?1 AND group_id = ?2",
        rusqlite::params![peer, group_id],
        |row| row.get(0),
    )?)
}

/// A `ForwardFromHome` for `group_id` carrying an envelope ordered at `server_seq`,
/// wrapped as a `LinkFrame` ready to enqueue into the home->peer outbox.
fn forward_frame(group_id: &[u8], server_seq: u64) -> server::pb::LinkFrame {
    server::pb::LinkFrame {
        frame: Some(server::pb::link_frame::Frame::ForwardFromHome(
            server::pb::ForwardFromHome {
                home_server_id: "chat".to_owned(),
                group_id: group_id.to_vec(),
                envelope: Some(server::pb::Envelope {
                    server_seq,
                    ..Default::default()
                }),
                recipients: vec![],
            },
        )),
    }
}

/// Receives the next frame and returns the `ForwardFromHome` in it.
async fn recv_forward(
    rx: &mut tokio::sync::mpsc::Receiver<server::pb::LinkFrame>,
) -> server::pb::ForwardFromHome {
    let frame = rx.recv().await.expect("a frame reaches the peer link");
    match frame.frame.expect("a frame") {
        server::pb::link_frame::Frame::ForwardFromHome(forward) => forward,
        other => panic!("expected a ForwardFromHome, got {other:?}"),
    }
}

// spec: server-federation/the-home-forwards-to-a-peer-in-server_seq-order
#[tokio::test]
async fn the_outbox_drains_in_server_seq_order_not_insertion_order() {
    // H3: two racing sends are ordered 5 then 6 under the single writer but their
    // outbox rows could be written in either order; the pump drains ORDER BY
    // server_seq, so the forwarder's strict cursor never drops the lower as a
    // duplicate. Enqueue 6 before 5 and assert 5 arrives first.
    let w = world().await;
    let group = FED_NAMED.to_vec();
    let g = group.clone();
    w.server
        .state
        .store
        .call(move |conn| {
            outbox_enqueue(conn, "game", 6, &g)?;
            outbox_enqueue(conn, "game", 5, &g)?;
            Ok(())
        })
        .await
        .check("enqueue two forwards out of order");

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

    let first = recv_forward(&mut peer_rx).await;
    let second = recv_forward(&mut peer_rx).await;
    assert_eq!(
        first.envelope.expect("envelope").server_seq,
        5,
        "the lower server_seq drains first"
    );
    assert_eq!(second.envelope.expect("envelope").server_seq, 6);
    pump.abort();
}

// spec: server-federation/cross-server-delivery-is-eventually-complete
#[tokio::test]
async fn an_unacked_forward_is_recovered_on_reconnect_then_pruned_on_ack() {
    // H2: the home orders a forward while the peer link is down (no pump). On
    // reconnect a fresh pump drains everything still un-acked (the resume), so the
    // frame is recovered, not lost; the peer's ack then prunes it.
    let w = world().await;
    let group = FED_NAMED.to_vec();
    let g = group.clone();
    w.server
        .state
        .store
        .call(move |conn| outbox_enqueue(conn, "game", 9, &g))
        .await
        .check("enqueue while the link is down");

    // Reconnect: register the link and start its pump.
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
    let forward = recv_forward(&mut peer_rx).await;
    assert_eq!(
        forward.envelope.expect("envelope").server_seq,
        9,
        "the frame queued while down is recovered on reconnect"
    );

    // The peer acknowledges it durably queued through server_seq 9; the home prunes.
    server::federation::forward::on_ack(
        &w.server.state,
        "game",
        server::pb::FederationAck {
            group_id: group.clone(),
            server_seq: 9,
        },
    )
    .await;
    let remaining = w
        .server
        .state
        .store
        .call(move |conn| count_outbox(conn, "game", &group))
        .await
        .check("outbox after the ack");
    assert_eq!(remaining, 0, "an acknowledged forward is pruned");
    pump.abort();
}

/// Enqueues a `ForwardFromHome` at `server_seq` into the home->peer outbox.
fn outbox_enqueue(
    conn: &rusqlite::Connection,
    peer: &str,
    server_seq: u64,
    group_id: &[u8],
) -> Result<(), server::store::StoreError> {
    server::federation::outbox::enqueue_from_home(
        conn,
        peer,
        server_seq,
        group_id,
        &forward_frame(group_id, server_seq),
    )
}

// spec: server-federation/cross-server-members-are-represented-without-re-keying-local-identity
#[tokio::test]
async fn a_vouched_peer_member_joins_a_shared_group_and_is_recorded_remotely() {
    use crate::support::clients::TestDevice;

    let mut w = world().await;
    create_fed_named(&mut w).await;

    // Bob lives on the peer server "game": his identity is vouched (TOFU), and
    // his device's leaf certificate names "game", not this home server "chat".
    let bob_identity = new_key();
    let bob_phone = TestDevice::new_on_server("bob", &bob_identity, "game");
    let bob_key_package = bob_phone.named_key_package();
    let bob_identity_public = bob_identity.verifying_key().to_bytes().to_vec();
    let now = w.server.clock_now();
    w.server
        .state
        .store
        .call(move |conn| {
            server::federation::identities::vouch(
                conn,
                "bob",
                "game",
                &bob_identity_public,
                protocol::service_accounts::AccountClass::User,
                now,
            )
        })
        .await
        .check("vouch bob@game");

    // The home admin adds Bob@game. The commit is accepted — so the gate let the
    // @peer leaf in (verified against the vouched key) AND save() routed it away
    // from mls_members; otherwise save's device_id -> devices foreign key crashes.
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&[bob_key_package]);
    w.admin_stream
        .accepted(commit_envelope_in(
            FED_NAMED,
            epoch,
            commit,
            Some((welcome, &[&bob_phone])),
        ))
        .await;
    w.admin.confirm();

    let bob_device = bob_phone.device_id;
    let recorded = w
        .server
        .state
        .store
        .call(move |conn| server::federation::members::of_group(conn, FED_NAMED))
        .await
        .check("read remote members");
    assert_eq!(recorded.len(), 1, "exactly the one @peer member recorded");
    assert_eq!(recorded[0].username, "bob");
    assert_eq!(recorded[0].server_id, "game");
    assert_eq!(
        recorded[0].device_id, bob_device,
        "the @peer member's leaf device is recorded"
    );
}

// spec: server-federation/compromise-of-a-peer-stays-contained
#[tokio::test]
async fn an_unvouched_peer_member_is_refused() {
    use crate::support::clients::TestDevice;

    let mut w = world().await;
    create_fed_named(&mut w).await;

    // No vouch for mallory@game: the home holds no identity to check her leaf
    // against, so a peer cannot place a leaf for a user it has not vouched.
    let mallory_identity = new_key();
    let mallory = TestDevice::new_on_server("mallory", &mallory_identity, "game");
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&[mallory.named_key_package()]);
    let rejected = w
        .admin_stream
        .rejected(commit_envelope_in(
            FED_NAMED,
            epoch,
            commit,
            Some((welcome, &[&mallory])),
        ))
        .await;
    assert_eq!(
        rejected.reason,
        pb::RejectionReason::PolicyViolation as i32,
        "an unvouched @peer leaf is a policy violation"
    );

    let recorded = w
        .server
        .state
        .store
        .call(move |conn| server::federation::members::of_group(conn, FED_NAMED))
        .await
        .check("read remote members");
    assert!(recorded.is_empty(), "nothing recorded for a refused Add");
}

// spec: server-federation/compromise-of-a-peer-stays-contained
//
// A compromised peer cannot forge one of its own users: having honestly vouched
// bob@game's identity K on first sight, it cannot later place a leaf for bob whose
// device certificate is signed by a different key K'. The home verifies every
// added @peer leaf against the vouched identity (D11), so a forged leaf is a
// policy violation and records nothing — the blast radius stays contained.
#[tokio::test]
async fn a_peer_cannot_forge_a_leaf_for_an_identity_it_vouched() {
    use crate::support::clients::TestDevice;

    let mut w = world().await;
    create_fed_named(&mut w).await;

    // The home honestly pinned bob@game's real identity K (first sight, D5).
    let bob_identity = new_key();
    let bob_identity_public = bob_identity.verifying_key().to_bytes().to_vec();
    let now = w.server.clock_now();
    w.server
        .state
        .store
        .call(move |conn| {
            server::federation::identities::vouch(
                conn,
                "bob",
                "game",
                &bob_identity_public,
                protocol::service_accounts::AccountClass::User,
                now,
            )
        })
        .await
        .check("vouch bob@game's real identity");

    // A compromised peer presents a device for bob whose certificate is signed by
    // a different key K' (an attacker's), not the vouched K.
    let forged_identity = new_key();
    let forged_bob = TestDevice::new_on_server("bob", &forged_identity, "game");
    let forged_key_package = forged_bob.named_key_package();

    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&[forged_key_package]);
    let rejected = w
        .admin_stream
        .rejected(commit_envelope_in(
            FED_NAMED,
            epoch,
            commit,
            Some((welcome, &[&forged_bob])),
        ))
        .await;
    assert_eq!(
        rejected.reason,
        pb::RejectionReason::PolicyViolation as i32,
        "a @peer leaf whose certificate does not chain to the vouched identity is refused"
    );

    let recorded = w
        .server
        .state
        .store
        .call(move |conn| server::federation::members::of_group(conn, FED_NAMED))
        .await
        .check("read remote members");
    assert!(recorded.is_empty(), "a forged @peer Add records nothing");
}

/// Vouches bob@game and has the home admin add him to the shared named group;
/// returns bob's @peer device.
async fn join_bob_at_game(w: &mut World) -> crate::support::clients::TestDevice {
    use crate::support::clients::TestDevice;
    let bob_identity = new_key();
    let mut bob = TestDevice::new_on_server("bob", &bob_identity, "game");
    let bob_key_package = bob.named_key_package();
    let bob_identity_public = bob_identity.verifying_key().to_bytes().to_vec();
    let now = w.server.clock_now();
    w.server
        .state
        .store
        .call(move |conn| {
            server::federation::identities::vouch(
                conn,
                "bob",
                "game",
                &bob_identity_public,
                protocol::service_accounts::AccountClass::User,
                now,
            )
        })
        .await
        .check("vouch bob@game");
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&[bob_key_package]);
    w.admin_stream
        .accepted(commit_envelope_in(
            FED_NAMED,
            epoch,
            commit,
            Some((welcome.clone(), &[&bob])),
        ))
        .await;
    w.admin.confirm();
    // bob processes the Welcome so it holds the group's MLS state and can send.
    bob.join(&welcome);
    bob
}

// spec: server-federation/a-user-talks-only-to-their-own-server
#[tokio::test]
async fn the_forwarder_queues_a_forward_from_home_once_and_drops_a_replay() {
    // This server is the forwarder; the admin's device is a local member to queue
    // to. The frame is built with the server's own pb types, as a real peer link
    // delivers it (the harness's client stubs are a different pb crate).
    let mut w = world().await;
    let home_seq = 42u64;
    let device = w.admin.device_id;
    let ordered = server::pb::Envelope {
        msg_id: vec![7u8; 16],
        group_id: FED_NAMED.to_vec(),
        epoch: 0,
        kind: server::pb::envelope::Kind::Application as i32,
        ciphertext: w.admin.message(b"from the home"),
        server_seq: home_seq,
        ..Default::default()
    };
    let frame = server::pb::ForwardFromHome {
        home_server_id: "chat".to_owned(),
        group_id: FED_NAMED.to_vec(),
        envelope: Some(ordered),
        recipients: vec![server::pb::DeviceRef {
            user_id: Some(server::pb::UserId {
                username: w.admin.username.clone(),
                server_id: "chat".to_owned(),
            }),
            device_id: device.to_vec(),
        }],
    };

    // Counts the device's queued application envelopes (as the server's internal
    // queue length does) without reaching into a crate-private module.
    const QUEUE_LEN: &str = "SELECT count(*) FROM deliveries d \
         JOIN envelopes e ON e.server_seq = d.server_seq \
         WHERE d.device_id = ?1 AND e.kind = ?2";
    let before = w
        .server
        .state
        .store
        .call(move |conn| {
            let n: i64 = conn.query_row(
                QUEUE_LEN,
                (device.as_slice(), pb::envelope::Kind::Application as i32),
                |row| row.get(0),
            )?;
            Ok(n)
        })
        .await
        .check("queue len before");

    // First receipt queues it; a replay of the same home server_seq is dropped.
    server::federation::forward::on_forward_from_home(&w.server.state, "chat", frame.clone()).await;
    server::federation::forward::on_forward_from_home(&w.server.state, "chat", frame).await;

    let (after, mark) = w
        .server
        .state
        .store
        .call(move |conn| {
            let n: i64 = conn.query_row(
                QUEUE_LEN,
                (device.as_slice(), pb::envelope::Kind::Application as i32),
                |row| row.get(0),
            )?;
            let mark = server::federation::cursors::delivered_through(conn, "chat", FED_NAMED)?;
            Ok((n, mark))
        })
        .await
        .check("queue len after");
    assert_eq!(after, before + 1, "the forward is queued exactly once");
    assert_eq!(mark, Some(home_seq), "the delivery cursor advanced");
}

// spec: server-federation/compromise-of-a-peer-stays-contained
#[tokio::test]
async fn a_forward_from_home_naming_another_server_as_home_is_dropped() {
    // A home only forwards over its own link, so a ForwardFromHome whose
    // home_server_id is not the authenticated link peer is a peer attributing the
    // group to a third server — and via record_home it could redirect where this
    // forwarder relays its own users' sends. The frame is dropped: nothing
    // queued, no delivery cursor, no group home recorded.
    let mut w = world().await;
    let device = w.admin.device_id;
    let ordered = server::pb::Envelope {
        msg_id: vec![5u8; 16],
        group_id: FED_NAMED.to_vec(),
        epoch: 0,
        kind: server::pb::envelope::Kind::Application as i32,
        ciphertext: w.admin.message(b"from a forged home"),
        server_seq: 11,
        ..Default::default()
    };
    // The frame claims "chat" as the home, but it arrives over the link whose
    // authenticated peer is "game".
    let frame = server::pb::ForwardFromHome {
        home_server_id: "chat".to_owned(),
        group_id: FED_NAMED.to_vec(),
        envelope: Some(ordered),
        recipients: vec![server::pb::DeviceRef {
            user_id: Some(server::pb::UserId {
                username: w.admin.username.clone(),
                server_id: "chat".to_owned(),
            }),
            device_id: device.to_vec(),
        }],
    };
    server::federation::forward::on_forward_from_home(&w.server.state, "game", frame).await;

    let (queued, mark, home) = w
        .server
        .state
        .store
        .call(move |conn| {
            let n: i64 = conn.query_row(
                "SELECT count(*) FROM deliveries d \
                 JOIN envelopes e ON e.server_seq = d.server_seq \
                 WHERE d.device_id = ?1 AND e.kind = ?2",
                (device.as_slice(), pb::envelope::Kind::Application as i32),
                |row| row.get(0),
            )?;
            let mark = server::federation::cursors::delivered_through(conn, "chat", FED_NAMED)?;
            let home = server::federation::homes::home_of(conn, FED_NAMED)?;
            Ok((n, mark, home))
        })
        .await
        .check("state after the dropped frame");
    assert_eq!(queued, 0, "nothing is queued for the forged home");
    assert_eq!(mark, None, "no delivery cursor advanced");
    assert_eq!(home, None, "no group home recorded");
}

// spec: server-federation/one-home-server-owns-each-shared-group-f1
#[tokio::test]
async fn an_ordered_message_reaches_the_peer_over_the_live_link() {
    // End to end through the real Federation service: the home orders a message in
    // a shared group and it arrives at the peer as a ForwardFromHome over the link.
    let peer = peer_identity();
    let server = TestServer::start_with_blobs_and_config(Blobs::Off, &link_config(&peer.pin)).await;
    let mut w = world_on(server).await;
    create_fed_named(&mut w).await;
    let bob = join_bob_at_game(&mut w).await;

    // Establish the federation link as peer "game" and read the server's hello.
    let mut client = peer_client(&w.server, &peer).await;
    let (tx, rx) = mpsc::channel(8);
    let mut inbound = client
        .link(ReceiverStream::new(rx))
        .await
        .check("open link")
        .into_inner();
    tx.send(hello("game", vec![PROTOCOL_VERSION]))
        .await
        .check("send hello");
    let server_hello = inbound.message().await.check("read").expect("a frame");
    assert!(
        matches!(server_hello.frame, Some(pb::link_frame::Frame::Hello(_))),
        "the server greets first"
    );

    // The home admin sends an application message in the shared group.
    let epoch = w.admin.epoch();
    let ciphertext = w.admin.message(b"hello over the link");
    let server_seq = w
        .admin_stream
        .accepted(envelope_in(
            FED_NAMED,
            pb::envelope::Kind::Application,
            epoch,
            ciphertext,
        ))
        .await;

    // It arrives over the live link, ordered, addressed to bob on "game". The
    // outbox also replays the commit that added bob (its Welcome); skip to the
    // application message under test (H2).
    let forward = loop {
        let frame = inbound
            .message()
            .await
            .check("read forward")
            .expect("a frame");
        let Some(pb::link_frame::Frame::ForwardFromHome(forward)) = frame.frame else {
            panic!("expected a ForwardFromHome");
        };
        if forward.envelope.as_ref().map(|e| e.kind) == Some(pb::envelope::Kind::Application as i32)
        {
            break forward;
        }
    };
    assert_eq!(forward.home_server_id, "chat");
    assert_eq!(forward.group_id, FED_NAMED);
    assert_eq!(
        forward.envelope.expect("an envelope").server_seq,
        server_seq,
        "the home's order rides the forward"
    );
    assert_eq!(
        forward.recipients.len(),
        1,
        "only bob, the peer's own member"
    );
    let recipient = &forward.recipients[0];
    assert_eq!(recipient.device_id, bob.device_id.to_vec());
    let user = recipient.user_id.as_ref().check("a user id");
    assert_eq!(user.username, "bob");
    assert_eq!(user.server_id, "game");
}

// spec: server-federation/cross-server-join-without-a-direct-device-connection
#[tokio::test]
async fn adding_a_peer_member_forwards_its_welcome_over_the_link() {
    use crate::support::clients::TestDevice;

    // The home adds a @peer member to a shared group; its Welcome must reach that
    // member over the link, with the roster stripped to the member's own server.
    let peer = peer_identity();
    let server = TestServer::start_with_blobs_and_config(Blobs::Off, &link_config(&peer.pin)).await;
    let mut w = world_on(server).await;
    create_fed_named(&mut w).await;

    let bob_identity = new_key();
    let bob = TestDevice::new_on_server("bob", &bob_identity, "game");
    let bob_identity_public = bob_identity.verifying_key().to_bytes().to_vec();
    let now = w.server.clock_now();
    w.server
        .state
        .store
        .call(move |conn| {
            server::federation::identities::vouch(
                conn,
                "bob",
                "game",
                &bob_identity_public,
                protocol::service_accounts::AccountClass::User,
                now,
            )
        })
        .await
        .check("vouch bob@game");

    // Bring the link up as peer "game" and read the server's hello.
    let mut client = peer_client(&w.server, &peer).await;
    let (tx, rx) = mpsc::channel(8);
    let mut inbound = client
        .link(ReceiverStream::new(rx))
        .await
        .check("open link")
        .into_inner();
    tx.send(hello("game", vec![PROTOCOL_VERSION]))
        .await
        .check("send hello");
    let server_hello = inbound.message().await.check("read").expect("a frame");
    assert!(matches!(
        server_hello.frame,
        Some(pb::link_frame::Frame::Hello(_))
    ));

    // Now the home admin adds bob@game.
    let bob_key_package = bob.named_key_package();
    let epoch = w.admin.epoch();
    let (commit, welcome) = w.admin.add(&[bob_key_package]);
    w.admin_stream
        .accepted(commit_envelope_in(
            FED_NAMED,
            epoch,
            commit,
            Some((welcome, &[&bob])),
        ))
        .await;
    w.admin.confirm();

    // The commit reaches the peer carrying the Welcome, addressed to bob, with the
    // bundle's roster stripped to "game".
    let frame = inbound
        .message()
        .await
        .check("read forward")
        .expect("a frame");
    let Some(pb::link_frame::Frame::ForwardFromHome(forward)) = frame.frame else {
        panic!("expected a ForwardFromHome");
    };
    let envelope = forward.envelope.expect("an envelope");
    assert_eq!(envelope.kind, pb::envelope::Kind::Commit as i32);
    let bundle = envelope.welcome.expect("a Welcome bundle rides the commit");
    assert_eq!(bundle.recipients.len(), 1, "roster stripped to the peer");
    let r = &bundle.recipients[0];
    assert_eq!(r.device_id, bob.device_id.to_vec());
    assert_eq!(
        r.user_id.as_ref().expect("a user id").server_id,
        "game",
        "only the peer's own member in the forwarded roster"
    );
    assert_eq!(forward.recipients[0].device_id, bob.device_id.to_vec());
}

// spec: server-federation/cross-server-join-without-a-direct-device-connection
#[tokio::test]
async fn a_forwarded_welcome_is_delivered_as_a_welcome_to_the_added_device() {
    // On the forwarder, a recipient named in the forwarded Welcome bundle is
    // delivered a Welcome (welcome=1), not the opaque commit it cannot read.
    let w = world().await;
    let device = w.admin.device_id;
    let recipient = server::pb::DeviceRef {
        user_id: Some(server::pb::UserId {
            username: w.admin.username.clone(),
            server_id: "chat".to_owned(),
        }),
        device_id: device.to_vec(),
    };
    let envelope = server::pb::Envelope {
        msg_id: vec![9u8; 16],
        group_id: FED_NAMED.to_vec(),
        epoch: 1,
        kind: server::pb::envelope::Kind::Commit as i32,
        ciphertext: b"opaque-commit".to_vec(),
        server_seq: 7,
        welcome: Some(server::pb::WelcomeBundle {
            welcome: b"opaque-welcome".to_vec(),
            recipients: vec![recipient.clone()],
        }),
        ..Default::default()
    };
    let frame = server::pb::ForwardFromHome {
        home_server_id: "chat".to_owned(),
        group_id: FED_NAMED.to_vec(),
        envelope: Some(envelope),
        recipients: vec![recipient],
    };
    server::federation::forward::on_forward_from_home(&w.server.state, "chat", frame).await;

    let welcome: i64 = w
        .server
        .state
        .store
        .call(move |conn| {
            let flag = conn.query_row(
                "SELECT d.welcome FROM deliveries d \
                 JOIN envelopes e ON e.server_seq = d.server_seq \
                 WHERE d.device_id = ?1 AND e.kind = ?2",
                (device.as_slice(), server::pb::envelope::Kind::Commit as i32),
                |row| row.get(0),
            )?;
            Ok(flag)
        })
        .await
        .check("welcome flag");
    assert_eq!(
        welcome, 1,
        "the added device gets a Welcome, not the commit"
    );
}

// spec: server-federation/cross-server-join-without-a-direct-device-connection
#[tokio::test]
async fn the_home_relays_a_key_package_fetch_to_the_owning_peer() {
    // D13: the home admin fetches a @peer user's KeyPackage. The home relays the
    // fetch to the owning peer over the link, pins the vouched identity (D5), and
    // returns what the peer sends — the device never talks to the home (D4).
    use crate::support::clients::TestDevice;
    let w = world().await;
    let bob_identity = new_key();
    let bob = TestDevice::new_on_server("bob", &bob_identity, "game");
    let bob_key_package = bob.named_key_package();
    let bob_identity_public = bob_identity.verifying_key().to_bytes().to_vec();

    let (peer_tx, mut peer_rx) = mpsc::channel::<server::pb::LinkFrame>(8);
    w.server
        .state
        .federation_links
        .register("game".to_owned(), peer_tx);
    // Stand in for server "game": answer the home's KeyPackageRequest with bob's
    // KeyPackage, exactly as the owning peer's `on_key_package_request` would.
    let state = w.server.state.clone();
    let answer_identity = bob_identity_public.clone();
    let answer_cert = server::pb::SignedDeviceCertificate {
        certificate: bob.certificate.certificate.clone(),
        signature: bob.certificate.signature.clone(),
    };
    tokio::spawn(async move {
        let Some(frame) = peer_rx.recv().await else {
            return;
        };
        let Some(server::pb::link_frame::Frame::KeyPackageRequest(request)) = frame.frame else {
            return;
        };
        state.federation_key_packages.resolve(
            "game",
            server::pb::KeyPackageResponse {
                request_id: request.request_id,
                not_found: false,
                identity_public_key: answer_identity,
                devices: vec![server::pb::DeviceKeyPackage {
                    certificate: Some(answer_cert),
                    key_package: bob_key_package,
                }],
                account_class: server::pb::AccountClass::User as i32,
            },
        );
    });

    let response = w
        .conn
        .keys()
        .fetch_key_packages(authed(
            w.admin.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(pb::UserId {
                    username: "bob".to_owned(),
                    server_id: "game".to_owned(),
                }),
                device_ids: vec![],
                group_id: vec![],
            },
        ))
        .await
        .check("FetchKeyPackages across servers")
        .into_inner();

    assert_eq!(
        response.identity_public_key, bob_identity_public,
        "bob@game's identity key is relayed to the home admin"
    );
    assert_eq!(response.devices.len(), 1, "bob's one device");
    assert!(!response.devices[0].key_package.is_empty());

    let pinned = w
        .server
        .state
        .store
        .call(move |conn| server::federation::identities::identity(conn, "bob", "game"))
        .await
        .check("read the vouch");
    assert_eq!(
        pinned,
        Some(bob_identity_public),
        "the home pinned bob@game so a later Add verifies against it"
    );
}

// spec: server-federation/cross-server-join-without-a-direct-device-connection
#[tokio::test]
async fn the_owning_peer_claims_and_returns_a_key_package_over_the_link() {
    // D13: the home relays a KeyPackage fetch; the owning peer claims one of its
    // own user's KeyPackages and sends it back over the link. A request for a
    // user this server does not own is answered not_found (D5).
    let w = world().await;
    let (dave, dave_device) = crate::support::invite_user(&w.conn, &w.admin, "dave").await;
    dave_device.upload_named_key_packages(&w.conn, 3).await;

    let (peer_tx, mut peer_rx) = mpsc::channel::<server::pb::LinkFrame>(8);
    w.server
        .state
        .federation_links
        .register("home1".to_owned(), peer_tx);

    server::federation::join::on_key_package_request(
        &w.server.state,
        "home1".to_owned(),
        server::pb::KeyPackageRequest {
            request_id: 77,
            user_id: Some(server::pb::UserId {
                username: "dave".to_owned(),
                server_id: "chat".to_owned(),
            }),
            device_ids: vec![],
        },
    )
    .await;

    let frame = peer_rx
        .recv()
        .await
        .expect("a KeyPackageResponse reaches the link");
    let server::pb::link_frame::Frame::KeyPackageResponse(response) = frame.frame.expect("a frame")
    else {
        panic!("expected a KeyPackageResponse");
    };
    assert_eq!(response.request_id, 77, "it echoes the request id");
    assert!(!response.not_found, "dave is a local user of this server");
    assert_eq!(
        response.identity_public_key,
        dave.identity_public_key(),
        "the owning server vouches dave's identity key"
    );
    assert_eq!(response.devices.len(), 1, "dave's one device");
    assert!(response.devices[0].certificate.is_some());
    assert!(!response.devices[0].key_package.is_empty());

    server::federation::join::on_key_package_request(
        &w.server.state,
        "home1".to_owned(),
        server::pb::KeyPackageRequest {
            request_id: 78,
            user_id: Some(server::pb::UserId {
                username: "bob".to_owned(),
                server_id: "game".to_owned(),
            }),
            device_ids: vec![],
        },
    )
    .await;
    let frame = peer_rx.recv().await.expect("a KeyPackageResponse");
    let server::pb::link_frame::Frame::KeyPackageResponse(response) = frame.frame.expect("a frame")
    else {
        panic!("expected a KeyPackageResponse");
    };
    assert_eq!(response.request_id, 78);
    assert!(response.not_found, "this server does not own a @game user");
    assert!(response.devices.is_empty());
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[tokio::test]
async fn the_forwarder_attributes_a_home_senders_forwarded_message() {
    // The delivery direction with a REAL cross-server sender: a ForwardFromHome
    // whose sender (carol@home1) has NO local `devices` row is queued to a local
    // member and delivered with carol@home1 resolved — closing the same
    // local-sender masking on the receive path, not just the send path.
    let mut w = world().await;
    create_fed_named(&mut w).await;
    let msg_id = vec![8u8; 16];
    let carol_device = vec![0x5au8; 16];
    let frame = server::pb::ForwardFromHome {
        home_server_id: "home1".to_owned(),
        group_id: FED_NAMED.to_vec(),
        envelope: Some(server::pb::Envelope {
            msg_id: msg_id.clone(),
            group_id: FED_NAMED.to_vec(),
            epoch: 0,
            kind: server::pb::envelope::Kind::Application as i32,
            ciphertext: b"opaque-from-home1".to_vec(),
            server_seq: 50,
            sender: Some(server::pb::DeviceRef {
                user_id: Some(server::pb::UserId {
                    username: "carol".to_owned(),
                    server_id: "home1".to_owned(),
                }),
                device_id: carol_device.clone(),
            }),
            ..Default::default()
        }),
        recipients: vec![server::pb::DeviceRef {
            user_id: Some(server::pb::UserId {
                username: w.admin.username.clone(),
                server_id: "chat".to_owned(),
            }),
            device_id: w.admin.device_id.to_vec(),
        }],
    };
    server::federation::forward::on_forward_from_home(&w.server.state, "home1", frame).await;

    let delivered = loop {
        if let pb::server_frame::Frame::Envelope(e) = w.admin_stream.next().await
            && e.msg_id == msg_id
        {
            break e;
        }
    };
    let sender = delivered
        .sender
        .expect("a sender")
        .user_id
        .expect("user id");
    assert_eq!(sender.username, "carol");
    assert_eq!(
        sender.server_id, "home1",
        "the home sender is attributed to its own server, not the forwarder"
    );
}

// spec: server-federation/a-user-talks-only-to-their-own-server
#[tokio::test]
async fn the_home_orders_a_peer_members_forwarded_send() {
    // End to end: a @peer member's application message, relayed to its home as a
    // ForwardToHome, is ordered there and the ordered copy is forwarded back for
    // the member's own device.
    let peer = peer_identity();
    let server = TestServer::start_with_blobs_and_config(Blobs::Off, &link_config(&peer.pin)).await;
    let mut w = world_on(server).await;
    create_fed_named(&mut w).await;
    let mut bob = join_bob_at_game(&mut w).await;

    let mut client = peer_client(&w.server, &peer).await;
    let (tx, rx) = mpsc::channel(8);
    let mut inbound = client
        .link(ReceiverStream::new(rx))
        .await
        .check("open link")
        .into_inner();
    tx.send(hello("game", vec![PROTOCOL_VERSION]))
        .await
        .check("send hello");
    let server_hello = inbound.message().await.check("read").expect("a frame");
    assert!(matches!(
        server_hello.frame,
        Some(pb::link_frame::Frame::Hello(_))
    ));

    // bob, a @peer member, sends an application; its own server relays it home.
    let epoch = bob.epoch();
    let ciphertext = bob.message(b"hi from bob across servers");
    let mut envelope = envelope_in(
        FED_NAMED,
        pb::envelope::Kind::Application,
        epoch,
        ciphertext,
    );
    envelope.sender = Some(bob.device_ref());
    tx.send(pb::LinkFrame {
        frame: Some(pb::link_frame::Frame::ForwardToHome(pb::ForwardToHome {
            group_id: FED_NAMED.to_vec(),
            envelope: Some(envelope),
        })),
    })
    .await
    .check("send ForwardToHome");

    // The home orders it and forwards the ordered copy back for bob's device. The
    // outbox also replays the commit that added bob (its Welcome); skip to the
    // application echo (H2).
    let (forward, ordered) = loop {
        let frame = inbound.message().await.check("read echo").expect("a frame");
        let Some(pb::link_frame::Frame::ForwardFromHome(forward)) = frame.frame else {
            panic!("expected a ForwardFromHome echo");
        };
        let ordered = forward.envelope.clone().expect("an ordered envelope");
        if ordered.kind == pb::envelope::Kind::Application as i32 {
            break (forward, ordered);
        }
    };
    assert_eq!(forward.home_server_id, "chat");
    assert!(ordered.server_seq > 0, "the home assigned a global order");
    assert_eq!(forward.recipients.len(), 1);
    assert_eq!(forward.recipients[0].device_id, bob.device_id.to_vec());
}

// spec: server-federation/cross-server-identity-vouching-with-tofu
#[tokio::test]
async fn a_local_member_sees_a_forwarded_messages_peer_sender() {
    // The delivery read resolves a cross-server sender from its recorded identity,
    // so a local recipient sees `bob@game` (not this server) and the client's
    // MLS-leaf cross-check can hold.
    let mut w = world().await;
    create_fed_named(&mut w).await;
    let mut bob = join_bob_at_game(&mut w).await;
    let epoch = bob.epoch();
    let ciphertext = bob.message(b"hi local members");
    let msg_id = vec![6u8; 16];
    let envelope = server::pb::Envelope {
        msg_id: msg_id.clone(),
        group_id: FED_NAMED.to_vec(),
        epoch,
        kind: server::pb::envelope::Kind::Application as i32,
        ciphertext,
        sender: Some(server::pb::DeviceRef {
            user_id: Some(server::pb::UserId {
                username: "bob".to_owned(),
                server_id: "game".to_owned(),
            }),
            device_id: bob.device_id.to_vec(),
        }),
        ..Default::default()
    };
    server::federation::forward::on_forward_to_home(
        &w.server.state,
        "game".to_owned(),
        server::pb::ForwardToHome {
            group_id: FED_NAMED.to_vec(),
            envelope: Some(envelope),
        },
    )
    .await;

    // The admin, a local member, is delivered bob's message; scan past any other
    // frames to the one we sent.
    let delivered = loop {
        if let pb::server_frame::Frame::Envelope(e) = w.admin_stream.next().await
            && e.msg_id == msg_id
        {
            break e;
        }
    };
    let sender = delivered
        .sender
        .expect("a sender")
        .user_id
        .expect("user id");
    assert_eq!(sender.username, "bob");
    assert_eq!(
        sender.server_id, "game",
        "the local member sees bob's own server, not this one"
    );
}

// spec: server-federation/a-user-talks-only-to-their-own-server
#[tokio::test]
async fn the_forwarder_records_and_reads_a_groups_home() {
    let w = world().await;
    let home = w
        .server
        .state
        .store
        .call(move |conn| {
            server::federation::homes::record_home(conn, FED_NAMED, "chat")?;
            server::federation::homes::home_of(conn, FED_NAMED)
        })
        .await
        .check("record + read home");
    assert_eq!(
        home.as_deref(),
        Some("chat"),
        "the recorded home is read back"
    );
    let none = w
        .server
        .state
        .store
        .call(move |conn| server::federation::homes::home_of(conn, b"no-such-group-id"))
        .await
        .check("home of an unknown group");
    assert_eq!(none, None, "a group with no row is homed locally");
}

// spec: server-federation/a-user-talks-only-to-their-own-server
#[tokio::test]
async fn the_forwarder_relays_a_members_send_to_the_home_over_the_link() {
    let mut w = world().await;

    // A local member's outgoing envelope for a group this server does not home.
    let msg_id = vec![3u8; 16];
    let envelope = server::pb::Envelope {
        msg_id: msg_id.clone(),
        group_id: FED_NAMED.to_vec(),
        epoch: 2,
        kind: server::pb::envelope::Kind::Application as i32,
        ciphertext: w.admin.message(b"to the home"),
        sender: Some(server::pb::DeviceRef {
            user_id: Some(server::pb::UserId {
                username: w.admin.username.clone(),
                server_id: "game".to_owned(),
            }),
            device_id: w.admin.device_id.to_vec(),
        }),
        ..Default::default()
    };
    // H2: the relay is enqueued durably, then drained over the link by the pump —
    // a full or down link never drops it.
    let frame = server::federation::forward::to_home_frame(FED_NAMED, envelope);
    let link_frame = server::pb::LinkFrame {
        frame: Some(server::pb::link_frame::Frame::ForwardToHome(frame)),
    };
    w.server
        .state
        .store
        .call(move |conn| {
            server::federation::outbox::enqueue_to_home(
                conn,
                "chat",
                FED_NAMED,
                &msg_id,
                &link_frame,
            )
        })
        .await
        .check("enqueue the relay to the home");

    // Stand in for the home "chat"'s link and run its outbox pump.
    let (home_tx, mut home_rx) = tokio::sync::mpsc::channel::<server::pb::LinkFrame>(8);
    let notify = w
        .server
        .state
        .federation_links
        .register("chat".to_owned(), home_tx.clone());
    tokio::spawn(server::federation::outbox::pump(
        w.server.state.clone(),
        "chat".to_owned(),
        home_tx,
        notify,
    ));

    let link = home_rx
        .recv()
        .await
        .expect("a ForwardToHome reaches the home link");
    let Some(server::pb::link_frame::Frame::ForwardToHome(relayed)) = link.frame else {
        panic!("expected a ForwardToHome");
    };
    assert_eq!(relayed.group_id, FED_NAMED);
    let envelope = relayed.envelope.expect("the member's envelope");
    assert_eq!(
        envelope
            .sender
            .expect("sender")
            .user_id
            .expect("user id")
            .server_id,
        "game",
        "the member's own sender rides to the home for ordering"
    );
}

mod rotation {
    use std::os::unix::fs::DirBuilderExt;
    use std::path::Path;
    use std::time::Duration;

    use protocol::server_federation::FederationLink;
    use protocol::wire_transport::{
        PinDecision, ROTATION_AUTHORITY_EXTENSION_OID, ROTATION_CHAIN_EXTENSION_OID,
        RotationExtensions, authority_extension_value, chain_extension_value,
    };
    use rcgen::PublicKeyData as _;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
    use server::federation::link_for_peer;
    use server::federation::link_tls::Followed;
    use server::runtime::config::ConfiguredLink;
    use server::runtime::rotation::{self, AuthorityKey, Readiness, Subject};
    use server::runtime::server_keys::{ROTATION_AUTHORITY_FILE, hex};
    use sha2::{Digest, Sha256};

    use super::{PeerIdentity, link_rejected, peer_client, peer_identity};
    use crate::support::Check;
    use crate::support::harness::{Blobs, TestServer};
    use server::runtime::Config;

    fn authority(n: u8) -> AuthorityKey {
        AuthorityKey::from_seed([n; 32])
    }

    /// A rotated peer server's identity: a new key whose certificate carries
    /// `authority` and a statement of sequence `seq` from it naming that key.
    fn rotated_identity(authority: &AuthorityKey, seq: u64) -> PeerIdentity {
        let keypair = rcgen::KeyPair::generate().expect("keypair");
        let pin: [u8; 32] = Sha256::digest(keypair.subject_public_key_info()).into();
        let statement = authority.sign("game", seq, pin, None).expect("sign");
        let mut params =
            rcgen::CertificateParams::new(vec!["vyajena2-server".to_owned()]).expect("cert params");
        params.custom_extensions = vec![
            rcgen::CustomExtension::from_oid_content(
                ROTATION_AUTHORITY_EXTENSION_OID,
                authority_extension_value(&authority.public()),
            ),
            rcgen::CustomExtension::from_oid_content(
                ROTATION_CHAIN_EXTENSION_OID,
                chain_extension_value(&[statement]),
            ),
        ];
        let cert = params.self_signed(&keypair).expect("self-signed cert");
        PeerIdentity {
            cert: cert.der().clone(),
            key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(keypair.serialize_der())),
            pin,
        }
    }

    fn configured(authority: Option<[u8; 32]>) -> ConfiguredLink {
        ConfiguredLink {
            link: FederationLink {
                peer_server_id: "game".to_owned(),
                peer_relay_address: "peer.example:443".to_owned(),
                peer_tls_spki_sha256: [0x10; 32],
                peer_rotation_authority: authority,
                scope: String::new(),
            },
            dial: false,
        }
    }

    fn presented(signer: &AuthorityKey, seq: u64, spki: [u8; 32]) -> RotationExtensions {
        RotationExtensions {
            authority: Some(signer.public()),
            chain: Some(vec![signer.sign("game", seq, spki, None).check("sign")]),
        }
    }

    // spec: server-federation/a-link-follows-the-peers-tls-key-rotation
    #[test]
    fn a_link_follows_a_vouched_key_and_never_goes_back() {
        let b = authority(2);
        let with = [configured(Some(b.public()))];
        let found = link_for_peer(
            &with,
            &[Followed::default()],
            &[0x11; 32],
            &presented(&b, 1, [0x11; 32]),
        );
        assert!(matches!(
            found.map(|(_, decision)| decision),
            Some(PinDecision::Rotated { seq: 1, .. })
        ));
        // Once followed, the configured (old) key with no statement is refused.
        let followed = [Followed {
            pin: Some([0x11; 32]),
            seq: 1,
        }];
        assert!(
            link_for_peer(
                &with,
                &followed,
                &[0x10; 32],
                &RotationExtensions::default()
            )
            .is_none()
        );
        // ... and so is an old key with its older statement.
        assert!(
            link_for_peer(&with, &followed, &[0x10; 32], &presented(&b, 1, [0x10; 32])).is_none()
        );
    }

    // spec: server-federation/a-link-follows-the-peers-tls-key-rotation
    #[test]
    fn a_link_without_an_authority_accepts_only_its_pin() {
        let b = authority(2);
        let without = [configured(None)];
        assert!(link_for_peer(&without, &[], &[0x11; 32], &presented(&b, 1, [0x11; 32])).is_none());
        assert!(
            link_for_peer(&without, &[], &[0x10; 32], &RotationExtensions::default()).is_some()
        );
    }

    // spec: server-federation/a-link-follows-the-peers-tls-key-rotation
    #[test]
    fn the_link_config_takes_the_peers_authority_in_hex() {
        let dir = tempfile::tempdir().check("temp dir");
        let base = crate::support::config_text();
        let link = |authority: &str| {
            format!(
                "{base}[[federation_link]]\npeer_server_id = \"game\"\npeer_relay_address = \"peer.example:443\"\n\
                 peer_tls_spki_sha256 = \"{}\"\npeer_rotation_authority = \"{authority}\"\n",
                base64::Engine::encode(
                    &base64::engine::general_purpose::URL_SAFE_NO_PAD,
                    [0x10u8; 32]
                )
            )
        };
        let b = authority(2);
        let config = Config::from_toml(&link(&hex(&b.public())), dir.path()).check("config");
        assert_eq!(
            config.federation_links[0].link.peer_rotation_authority,
            Some(b.public())
        );
        let error = Config::from_toml(&link("not hex"), dir.path()).expect_err("bad authority");
        assert!(
            error.to_string().contains("peer_rotation_authority"),
            "{error}"
        );
    }

    fn install_authority(key_dir: &Path, authority: &AuthorityKey) {
        if !key_dir.is_dir() {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .create(key_dir)
                .check("key folder");
        }
        std::fs::write(
            key_dir.join(ROTATION_AUTHORITY_FILE),
            hex(&authority.public()),
        )
        .check("authority file");
    }

    // spec: server-federation/a-link-follows-the-peers-tls-key-rotation
    #[tokio::test]
    async fn both_ends_of_a_link_follow_a_rotation_with_no_operator_action() {
        let chat_authority = authority(1);
        let game_authority = authority(2);
        let game_before = peer_identity();
        let config = format!(
            "{}peer_rotation_authority = \"{}\"\ndial = false\n",
            super::link_config(&game_before.pin),
            hex(&game_authority.public())
        );
        let mut chat = TestServer::start_with_blobs_and_config(Blobs::Off, &config).await;
        let chat_before = chat.pin;

        // The owner of chat installs its authority and rotates once.
        let key_dir = chat.state.config.key_dir.clone();
        install_authority(&key_dir, &chat_authority);
        let prepared = rotation::prepare(&key_dir, "chat").check("prepare");
        let statement = chat_authority
            .sign("chat", prepared.seq, prepared.spki_sha256, None)
            .check("sign");
        rotation::commit(&key_dir, "chat", &statement.encode()).check("commit");
        chat.restart().await;
        assert_eq!(chat.pin, prepared.spki_sha256);

        // game rotated too: its certificate carries a statement from its authority.
        let game_after = rotated_identity(&game_authority, 1);

        // game still pins chat's old key but holds chat's authority: it dials.
        let (tx, rx) = tokio::sync::oneshot::channel();
        let addr = chat.addr.to_string();
        let cert: CertificateDer<'static> = game_after.cert.clone();
        let key = game_after.key.clone_key();
        let chat_authority_public = chat_authority.public();
        let handle = tokio::spawn(async move {
            server::federation::dial::dial_and_run(
                server::federation::dial::DialPeer {
                    relay_address: &addr,
                    tls_spki_sha256: chat_before,
                    server_id: "chat",
                    rotation_authority: Some(chat_authority_public),
                    rotation_seq: 0,
                },
                cert,
                key,
                "game",
                Some(tx),
                None,
            )
            .await
        });
        tokio::time::timeout(Duration::from_secs(10), rx)
            .await
            .check("dial handshake timed out")
            .check("link established");

        // chat stored game's new key, and game's report of chat's authority.
        let reported = Sha256::digest(chat_authority.public()).to_vec();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let row = chat
                .query(|conn| {
                    conn.query_row(
                        "SELECT followed_pin, seq, reported_authority_sha256
                         FROM federation_link_tls WHERE peer_server_id = 'game'",
                        [],
                        |row| {
                            Ok((
                                row.get::<_, Option<Vec<u8>>>(0)?,
                                row.get::<_, i64>(1)?,
                                row.get::<_, Option<Vec<u8>>>(2)?,
                            ))
                        },
                    )
                    .map(Some)
                    .or_else(|e| match e {
                        rusqlite::Error::QueryReturnedNoRows => Ok(None),
                        other => Err(other),
                    })
                })
                .await;
            if let Some((pin, seq, Some(got))) = row {
                assert_eq!(pin, Some(game_after.pin.to_vec()));
                assert_eq!(seq, 1);
                assert_eq!(got, reported);
                break;
            }
            assert!(tokio::time::Instant::now() < deadline, "no report recorded");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        handle.abort();

        // The readiness gate counts the link as ready.
        let report = rotation::status(&chat.state.config, chat.clock_now(), &[])
            .await
            .check("status");
        assert!(report.entries.iter().any(|e| e.subject
            == Subject::Link {
                peer: "game".to_owned()
            }
            && e.readiness == Readiness::Ready));

        // Someone holding game's old key is refused now.
        let mut old = peer_client(&chat, &game_before).await;
        let status = link_rejected(&mut old).await;
        assert_eq!(status.code(), tonic::Code::PermissionDenied, "{status:?}");
    }
}
