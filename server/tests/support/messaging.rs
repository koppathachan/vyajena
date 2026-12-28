//! `Messaging.Connect` from the test side: a stream wrapper that sends frames
//! and reads them with a timeout, envelope builders, and a group of real
//! OpenMLS members built entirely over the stream.

use std::collections::VecDeque;
use std::time::Duration;

use protocol::wire_transport::PROTOCOL_VERSION;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use super::clients::{TestDevice, TestUser, random32};
use super::harness::{Conn, TestServer, authed};
use super::pb;
use super::pb::client_frame::Frame as In;
use super::pb::envelope::Kind;
use super::pb::server_frame::Frame as Out;
use super::{Check, bootstrap_admin, invite_user, server_external_sender};

/// How long a test waits for a frame it expects.
pub const WAIT: Duration = Duration::from_secs(10);

/// How long a test waits to be sure nothing arrives.
pub const QUIET: Duration = Duration::from_millis(300);

/// The group id the tests use.
pub const GROUP_ID: &[u8] = b"the-one-group";

/// A fresh 16-byte `msg_id`.
pub fn msg_id() -> Vec<u8> {
    random32()[..16].to_vec()
}

/// An envelope as a client builds it.
pub fn envelope(kind: Kind, epoch: u64, ciphertext: Vec<u8>) -> pb::Envelope {
    pb::Envelope {
        msg_id: msg_id(),
        group_id: GROUP_ID.to_vec(),
        epoch,
        kind: kind as i32,
        ciphertext,
        ..Default::default()
    }
}

/// An envelope for `group_id` (a DM) as a client builds it.
pub fn envelope_in(group_id: &[u8], kind: Kind, epoch: u64, ciphertext: Vec<u8>) -> pb::Envelope {
    pb::Envelope {
        group_id: group_id.to_vec(),
        ..envelope(kind, epoch, ciphertext)
    }
}

/// A `COMMIT` envelope for `group_id` with the Welcome for `joiners`.
pub fn commit_envelope_in(
    group_id: &[u8],
    epoch: u64,
    commit: Vec<u8>,
    welcome: Option<(Vec<u8>, &[&TestDevice])>,
) -> pb::Envelope {
    pb::Envelope {
        group_id: group_id.to_vec(),
        ..commit_envelope(epoch, commit, welcome)
    }
}

/// A `COMMIT` envelope with the Welcome for `joiners`.
pub fn commit_envelope(
    epoch: u64,
    commit: Vec<u8>,
    welcome: Option<(Vec<u8>, &[&TestDevice])>,
) -> pb::Envelope {
    let mut envelope = envelope(Kind::Commit, epoch, commit);
    envelope.welcome = welcome.map(|(welcome, joiners)| pb::WelcomeBundle {
        welcome,
        recipients: joiners.iter().map(|d| d.device_ref()).collect(),
    });
    envelope
}

/// One open `Connect` stream.
pub struct Stream {
    tx: mpsc::Sender<pb::ClientFrame>,
    rx: tonic::Streaming<pb::ServerFrame>,
    stash: VecDeque<Out>,
    /// `JoinNotice` frames, kept apart so tests about other frames see the
    /// same sequence as before automatic add (read with
    /// [`Stream::join_notice`]).
    joins: VecDeque<pb::JoinNotice>,
    /// `MutePrefs` snapshots, kept apart (sent on every connect,
    /// notification-prefs: Mute preference sync) so tests about other frames
    /// see the same sequence as before (read with [`Stream::mute_prefs`]).
    mutes: VecDeque<pb::MutePrefs>,
    /// `PresenceUpdate` frames, kept apart (the connect snapshot and live
    /// changes, manual-presence) so tests about other frames see the same
    /// sequence (read with [`Stream::presence_update`]).
    presences: VecDeque<pb::PresenceUpdate>,
}

impl Stream {
    /// Opens a stream with `token` and sends `first` as its first frame.
    pub async fn open_with(
        conn: &Conn,
        token: &str,
        first: Option<pb::ClientFrame>,
    ) -> Result<Self, tonic::Status> {
        let (tx, frames) = mpsc::channel(64);
        if let Some(first) = first {
            tx.send(first).await.check("first frame");
        }
        let rx = conn
            .messaging()
            .connect(authed(token, ReceiverStream::new(frames)))
            .await?
            .into_inner();
        Ok(Self {
            tx,
            rx,
            stash: VecDeque::new(),
            joins: VecDeque::new(),
            mutes: VecDeque::new(),
            presences: VecDeque::new(),
        })
    }

    /// Opens `device`'s stream and says Hello with the supported version.
    pub async fn open(conn: &Conn, device: &TestDevice) -> Self {
        Self::open_version(conn, device, PROTOCOL_VERSION).await
    }

    /// Opens `device`'s stream and says Hello with `protocol_version` (so a test
    /// can pose as an older client, manual-presence: Old client is not sent
    /// presence).
    pub async fn open_version(conn: &Conn, device: &TestDevice, protocol_version: u32) -> Self {
        let hello = pb::ClientFrame {
            frame: Some(In::Hello(pb::Hello { protocol_version })),
        };
        Self::open_with(conn, device.token(), Some(hello))
            .await
            .check("Connect")
    }

    /// The next message from the server within `wait`, with `JoinNotice`
    /// frames set aside.
    async fn recv(
        &mut self,
        wait: Duration,
    ) -> Result<Result<Option<pb::ServerFrame>, tonic::Status>, tokio::time::error::Elapsed> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let message = tokio::time::timeout_at(deadline, self.rx.message()).await?;
            match message {
                Ok(Some(pb::ServerFrame {
                    frame: Some(Out::JoinNotice(notice)),
                })) => self.joins.push_back(notice),
                Ok(Some(pb::ServerFrame {
                    frame: Some(Out::MutePrefs(prefs)),
                })) => self.mutes.push_back(prefs),
                Ok(Some(pb::ServerFrame {
                    frame: Some(Out::PresenceUpdate(update)),
                })) => self.presences.push_back(update),
                other => return Ok(other),
            }
        }
    }

    /// The next `JoinNotice` (group-membership: Automatic add of new users);
    /// other frames before it are kept for [`Stream::next`].
    pub async fn join_notice(&mut self) -> pb::JoinNotice {
        let mut skipped = VecDeque::new();
        let found = loop {
            if let Some(notice) = self.joins.pop_front() {
                break notice;
            }
            match tokio::time::timeout(WAIT, self.rx.message()).await {
                Ok(Ok(Some(pb::ServerFrame {
                    frame: Some(Out::JoinNotice(notice)),
                }))) => break notice,
                Ok(Ok(Some(pb::ServerFrame { frame: Some(frame) }))) => skipped.push_back(frame),
                other => panic!("expected a JoinNotice, got {other:?}"),
            }
        };
        self.stash.extend(skipped);
        found
    }

    /// Drops the `JoinNotice` frames received so far.
    pub fn forget_join_notices(&mut self) {
        self.joins.clear();
    }

    /// The next `MutePrefs` snapshot (notification-prefs: Mute preference sync);
    /// other frames before it are kept for [`Stream::next`].
    pub async fn mute_prefs(&mut self) -> pb::MutePrefs {
        let mut skipped = VecDeque::new();
        let found = loop {
            if let Some(prefs) = self.mutes.pop_front() {
                break prefs;
            }
            match tokio::time::timeout(WAIT, self.rx.message()).await {
                Ok(Ok(Some(pb::ServerFrame {
                    frame: Some(Out::MutePrefs(prefs)),
                }))) => break prefs,
                Ok(Ok(Some(pb::ServerFrame {
                    frame: Some(Out::JoinNotice(notice)),
                }))) => self.joins.push_back(notice),
                Ok(Ok(Some(pb::ServerFrame { frame: Some(frame) }))) => skipped.push_back(frame),
                other => panic!("expected a MutePrefs, got {other:?}"),
            }
        };
        self.stash.extend(skipped);
        found
    }

    /// Drops the `MutePrefs` snapshots received so far.
    pub fn forget_mute_prefs(&mut self) {
        self.mutes.clear();
    }

    /// Sends a `SetPresence` with the given `PresenceStatus` wire value
    /// (manual-presence: Setting your status).
    pub async fn send_presence(&self, status: i32) {
        self.send(In::SetPresence(pb::SetPresence { status })).await;
    }

    /// The next `PresenceUpdate` (manual-presence); other frames before it are
    /// kept for [`Stream::next`].
    pub async fn presence_update(&mut self) -> pb::PresenceUpdate {
        let mut skipped = VecDeque::new();
        let found = loop {
            if let Some(update) = self.presences.pop_front() {
                break update;
            }
            match tokio::time::timeout(WAIT, self.rx.message()).await {
                Ok(Ok(Some(pb::ServerFrame {
                    frame: Some(Out::PresenceUpdate(update)),
                }))) => break update,
                Ok(Ok(Some(pb::ServerFrame {
                    frame: Some(Out::JoinNotice(notice)),
                }))) => self.joins.push_back(notice),
                Ok(Ok(Some(pb::ServerFrame {
                    frame: Some(Out::MutePrefs(prefs)),
                }))) => self.mutes.push_back(prefs),
                Ok(Ok(Some(pb::ServerFrame { frame: Some(frame) }))) => skipped.push_back(frame),
                other => panic!("expected a PresenceUpdate, got {other:?}"),
            }
        };
        self.stash.extend(skipped);
        found
    }

    /// Drops the `PresenceUpdate` frames received so far.
    pub fn forget_presence_updates(&mut self) {
        self.presences.clear();
    }

    /// The `PresenceUpdate` frames set aside so far, drained (for the connect
    /// snapshot, manual-presence: Status snapshot on connect).
    pub fn drain_presence_updates(&mut self) -> Vec<pb::PresenceUpdate> {
        self.presences.drain(..).collect()
    }

    /// Asserts no `PresenceUpdate` arrives for a short while (other frames are
    /// kept for [`Stream::next`]).
    pub async fn assert_no_presence_update(&mut self) {
        assert!(
            self.presences.is_empty(),
            "unexpected presence updates: {:?}",
            self.presences
        );
        let deadline = tokio::time::Instant::now() + QUIET;
        while let Ok(message) = tokio::time::timeout_at(deadline, self.rx.message()).await {
            match message {
                Ok(Some(pb::ServerFrame {
                    frame: Some(Out::PresenceUpdate(update)),
                })) => panic!("expected no PresenceUpdate, got {update:?}"),
                Ok(Some(pb::ServerFrame { frame: Some(frame) })) => self.stash.push_back(frame),
                other => panic!("the stream ended: {other:?}"),
            }
        }
    }

    /// Asserts no `JoinNotice` arrives for a short while (other frames are
    /// kept for [`Stream::next`]).
    pub async fn assert_no_join_notice(&mut self) {
        assert!(
            self.joins.is_empty(),
            "unexpected notices: {:?}",
            self.joins
        );
        let deadline = tokio::time::Instant::now() + QUIET;
        while let Ok(message) = tokio::time::timeout_at(deadline, self.rx.message()).await {
            match message {
                Ok(Some(pb::ServerFrame {
                    frame: Some(Out::JoinNotice(notice)),
                })) => panic!("expected no JoinNotice, got {notice:?}"),
                Ok(Some(pb::ServerFrame { frame: Some(frame) })) => self.stash.push_back(frame),
                other => panic!("the stream ended: {other:?}"),
            }
        }
    }

    /// Sends a frame.
    pub async fn send(&self, frame: In) {
        self.tx
            .send(pb::ClientFrame { frame: Some(frame) })
            .await
            .check("send frame");
    }

    /// Sends an envelope.
    pub async fn send_envelope(&self, envelope: pb::Envelope) {
        self.send(In::Envelope(envelope)).await;
    }

    /// Sends a cumulative ack.
    pub async fn ack(&self, server_seq: u64) {
        self.send(In::Ack(pb::Ack {
            group_id: GROUP_ID.to_vec(),
            server_seq,
        }))
        .await;
    }

    /// Sends an ack in `group_id`; `server_seq` 0 acknowledges a `DmClosed`.
    pub async fn ack_in(&self, group_id: &[u8], server_seq: u64) {
        self.send(In::Ack(pb::Ack {
            group_id: group_id.to_vec(),
            server_seq,
        }))
        .await;
    }

    /// Round-trips a heartbeat, so every frame sent before (acks included)
    /// has been processed. Frames that arrive first are kept for
    /// [`Stream::next`].
    pub async fn sync(&mut self) {
        self.send(In::Heartbeat(pb::Heartbeat {})).await;
        let mut skipped = VecDeque::new();
        loop {
            let frame = match self.recv(WAIT).await {
                Ok(Ok(Some(pb::ServerFrame { frame: Some(frame) }))) => frame,
                other => panic!("expected a heartbeat, got {other:?}"),
            };
            match frame {
                Out::Heartbeat(_) => break,
                other => skipped.push_back(other),
            }
        }
        self.stash.extend(skipped);
    }

    /// The next frame from the server, or the status the stream ended with.
    pub async fn try_next(&mut self) -> Result<Option<Out>, tonic::Status> {
        if let Some(frame) = self.stash.pop_front() {
            return Ok(Some(frame));
        }
        match self.recv(WAIT).await {
            Ok(Ok(Some(frame))) => Ok(frame.frame),
            Ok(Ok(None)) => Ok(None),
            Ok(Err(status)) => Err(status),
            Err(_) => panic!("no frame within {WAIT:?}"),
        }
    }

    /// The next frame; panics if the stream ends.
    pub async fn next(&mut self) -> Out {
        match self.try_next().await {
            Ok(Some(frame)) => frame,
            other => panic!("expected a frame, got {other:?}"),
        }
    }

    /// The next envelope; panics on any other frame.
    pub async fn envelope(&mut self) -> pb::Envelope {
        match self.next().await {
            Out::Envelope(envelope) => envelope,
            other => panic!("expected an envelope, got {other:?}"),
        }
    }

    /// Reads and acks the next application envelope as `device`; other frames
    /// before it are kept for [`Stream::next`].
    pub async fn acknowledge_message(&mut self, device: &mut TestDevice) -> pb::Envelope {
        let mut skipped = VecDeque::new();
        let envelope = loop {
            match self.next().await {
                Out::Envelope(envelope) if envelope.kind == Kind::Application as i32 => {
                    break envelope;
                }
                other => skipped.push_back(other),
            }
        };
        skipped.append(&mut self.stash);
        self.stash = skipped;
        device.read_message(&envelope.ciphertext);
        self.ack(envelope.server_seq).await;
        envelope
    }

    /// The frames kept so far for [`Stream::next`], drained.
    pub fn take_frames(&mut self) -> Vec<Out> {
        self.stash.drain(..).collect()
    }

    /// The next `SendResult`; other frames before it are kept for
    /// [`Stream::next`].
    pub async fn result(&mut self) -> pb::SendResult {
        let mut skipped = VecDeque::new();
        let found = loop {
            let frame = match self.stash.pop_front() {
                Some(frame) => frame,
                None => match self.recv(WAIT).await {
                    Ok(Ok(Some(pb::ServerFrame { frame: Some(frame) }))) => frame,
                    other => panic!("expected a SendResult, got {other:?}"),
                },
            };
            match frame {
                Out::SendResult(result) => break result,
                other => skipped.push_back(other),
            }
        };
        skipped.append(&mut self.stash);
        self.stash = skipped;
        found
    }

    /// Sends `envelope` and expects `Accepted`; returns its `server_seq`.
    pub async fn accepted(&mut self, envelope: pb::Envelope) -> u64 {
        let msg_id = envelope.msg_id.clone();
        self.send_envelope(envelope).await;
        let result = self.result().await;
        assert_eq!(result.msg_id, msg_id);
        match result.result {
            Some(pb::send_result::Result::Accepted(accepted)) => accepted.server_seq,
            other => panic!("expected Accepted, got {other:?}"),
        }
    }

    /// Sends `envelope` and expects a rejection; returns it.
    pub async fn rejected(&mut self, envelope: pb::Envelope) -> pb::send_result::Rejected {
        let msg_id = envelope.msg_id.clone();
        self.send_envelope(envelope).await;
        let result = self.result().await;
        assert_eq!(result.msg_id, msg_id);
        match result.result {
            Some(pb::send_result::Result::Rejected(rejected)) => rejected,
            other => panic!("expected Rejected, got {other:?}"),
        }
    }

    /// Asserts no frame arrives for a short while.
    pub async fn assert_quiet(&mut self) {
        assert!(self.stash.is_empty(), "unexpected frames: {:?}", self.stash);
        if let Ok(frame) = self.recv(QUIET).await {
            panic!("expected no frame, got {frame:?}");
        }
    }

    /// Waits for the stream to end and returns its status (`Ok` for a clean
    /// end). Frames before the end are discarded.
    pub async fn ended(&mut self) -> Result<(), tonic::Status> {
        loop {
            match self.recv(WAIT).await {
                Ok(Ok(Some(_))) => continue,
                Ok(Ok(None)) => return Ok(()),
                Ok(Err(status)) => return Err(status),
                Err(_) => panic!("stream did not end within {WAIT:?}"),
            }
        }
    }
}

/// Reads the next envelope on `stream`, applies it to `device` (commit,
/// Welcome or proposal) and acks it. Returns it.
pub async fn receive(stream: &mut Stream, device: &mut TestDevice) -> pb::Envelope {
    let envelope = stream.envelope().await;
    match Kind::try_from(envelope.kind) {
        Ok(Kind::Commit) => device.receive_commit(&envelope.ciphertext),
        Ok(Kind::Welcome) => device.join(&envelope.ciphertext),
        Ok(Kind::Proposal) => device.receive_proposal(&envelope.ciphertext),
        Ok(Kind::Application) => {
            device.read_message(&envelope.ciphertext);
        }
        other => panic!("unexpected kind {other:?}"),
    }
    stream.ack(envelope.server_seq).await;
    envelope
}

/// The admin with the group created, and Alice's laptop and Bob's phone
/// added over `Connect`, each with an open stream.
pub struct World {
    pub server: TestServer,
    pub conn: Conn,
    pub admin_user: TestUser,
    pub admin: TestDevice,
    pub admin_stream: Stream,
    pub alice: TestUser,
    pub laptop: TestDevice,
    pub laptop_stream: Stream,
    pub bob: TestUser,
    pub phone: TestDevice,
    pub phone_stream: Stream,
}

/// Fetches one KeyPackage of each of `user`'s devices.
pub async fn fetch(conn: &Conn, caller: &TestDevice, user: &TestUser) -> Vec<Vec<u8>> {
    conn.keys()
        .fetch_key_packages(authed(
            caller.token(),
            pb::FetchKeyPackagesRequest {
                user_id: Some(user.pb_user_id()),
                device_ids: vec![],
                group_id: Vec::new(),
            },
        ))
        .await
        .check("FetchKeyPackages")
        .into_inner()
        .devices
        .into_iter()
        .map(|d| d.key_package)
        .collect()
}

/// `committer` adds `key_packages` over its stream; each joiner reads its
/// Welcome from its own stream and acks; each member processes the commit.
pub async fn add_over_stream(
    committer: &mut TestDevice,
    committer_stream: &mut Stream,
    key_packages: &[Vec<u8>],
    members: &mut [(&mut TestDevice, &mut Stream)],
    joiners: &mut [(&mut TestDevice, &mut Stream)],
) -> u64 {
    let epoch = committer.epoch();
    let (commit, welcome) = committer.add(key_packages);
    let refs: Vec<&TestDevice> = joiners.iter().map(|(d, _)| &**d).collect();
    let seq = committer_stream
        .accepted(commit_envelope(epoch, commit, Some((welcome, &refs))))
        .await;
    committer.confirm();
    for (member, stream) in members.iter_mut() {
        let got = receive(stream, member).await;
        assert_eq!(got.server_seq, seq);
    }
    for (joiner, stream) in joiners.iter_mut() {
        let got = receive(stream, joiner).await;
        assert_eq!(got.kind, Kind::Welcome as i32);
        assert_eq!(got.server_seq, seq);
    }
    seq
}

/// `device` sends `text` in its current epoch and expects `Accepted`;
/// returns the `server_seq`.
pub async fn say(device: &mut TestDevice, stream: &mut Stream, text: &[u8]) -> u64 {
    let epoch = device.epoch();
    let ciphertext = device.message(text);
    stream
        .accepted(envelope(Kind::Application, epoch, ciphertext))
        .await
}

/// `device` sends a `silent` application envelope (push-silent-app-envelopes: a
/// profile update, a group-settings change or a message-deletion tombstone — a
/// body the receiver applies with nothing to show) in its current epoch and
/// expects `Accepted`; returns the `server_seq`. The server never decrypts, so
/// any application ciphertext stands in for such a body; only `silent` matters.
pub async fn say_silent(device: &mut TestDevice, stream: &mut Stream, text: &[u8]) -> u64 {
    let epoch = device.epoch();
    let ciphertext = device.message(text);
    let mut env = envelope(Kind::Application, epoch, ciphertext);
    env.silent = true;
    stream.accepted(env).await
}

/// Authenticates `device` again (tokens last an hour) and opens a stream
/// whose connect-time work is done.
pub async fn reconnect(conn: &Conn, device: &mut TestDevice) -> Stream {
    device.authenticate(conn).await;
    let mut stream = Stream::open(conn, device).await;
    stream.sync().await;
    stream
}

/// A stream that never says Hello, so `device` counts as offline; use it to
/// replace (and so close) a device's real stream.
pub async fn offline(conn: &Conn, device: &TestDevice) -> Stream {
    Stream::open_with(conn, device.token(), None)
        .await
        .check("Connect without Hello")
}

/// Waits until the server no longer has a stream for `device`.
pub async fn wait_offline(server: &TestServer, device: &TestDevice) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while server.state.hub.is_connected(&device.device_id) {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the device's stream did not close"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// Builds the [`World`] on a fresh test server.
pub async fn world() -> World {
    world_on(TestServer::start().await).await
}

/// Builds the [`World`] on `server`.
pub async fn world_on(server: TestServer) -> World {
    let conn = server.connect().await;
    let (admin_user, mut admin) = bootstrap_admin(&server, &conn).await;
    let server_sender = server_external_sender(&conn).await;
    let request = admin.create_group(GROUP_ID, &server_sender, "akira@chat");
    conn.admin()
        .create_group(authed(admin.token(), request))
        .await
        .check("CreateGroup");
    let (alice, mut laptop) = invite_user(&conn, &admin, "alice").await;
    let (bob, mut phone) = invite_user(&conn, &admin, "bob").await;
    // Enough one-time KeyPackages that nobody gets a low-KeyPackages notice.
    admin.upload_key_packages(&conn, 10).await;
    laptop.upload_key_packages(&conn, 10).await;
    phone.upload_key_packages(&conn, 10).await;

    let mut admin_stream = Stream::open(&conn, &admin).await;
    let mut laptop_stream = Stream::open(&conn, &laptop).await;
    let mut phone_stream = Stream::open(&conn, &phone).await;
    let mut key_packages = fetch(&conn, &admin, &alice).await;
    key_packages.extend(fetch(&conn, &admin, &bob).await);
    add_over_stream(
        &mut admin,
        &mut admin_stream,
        &key_packages,
        &mut [],
        &mut [
            (&mut laptop, &mut laptop_stream),
            (&mut phone, &mut phone_stream),
        ],
    )
    .await;
    laptop_stream.sync().await;
    phone_stream.sync().await;
    // The admin's stream heard about the laptop and the phone before they
    // were added (group-membership: Automatic add of new users).
    admin_stream.sync().await;
    admin_stream.forget_join_notices();
    // own-device-presence: each stream's connect snapshot now carries that user's
    // own status (here the default Offline, since nobody has set one yet, and the
    // streams opened before the group formed, so there are no co-members). Drop
    // those self frames so a test observes only the presence traffic it drives.
    admin_stream.forget_presence_updates();
    laptop_stream.forget_presence_updates();
    phone_stream.forget_presence_updates();
    World {
        server,
        conn,
        admin_user,
        admin,
        admin_stream,
        alice,
        laptop,
        laptop_stream,
        bob,
        phone,
        phone_stream,
    }
}
