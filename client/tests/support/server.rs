//! The real server in-process for end-to-end tests (client-core design D8): a
//! temporary database and keys and a manual clock, behind a test relay whose
//! address the invites name. The server binds a port of its own choosing at every
//! start (no free port picked and released first, which a parallel test could
//! take), and the relay is pointed at it.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use prost::Message as _;
use server::push::{Notifier, Payload, SendResult, Target};
use server::runtime::{Bootstrap, Clock as _, Config, ManualClock, Server, ServerKeys, State};
use server::store::Store;
use tokio::sync::oneshot;

use super::relay::Relay;
use super::{Check, start_time};

/// The server id of test servers.
pub const SERVER_ID: &str = "chat";

/// How long a helper here waits for something it expects (the same as, and
/// generous for the same reason as, the device helpers' [`super::device::WAIT`]:
/// the server-concurrency gate below stops heavy tests co-running, but a heavy
/// test can still share a 2-core CI runner with a CPU-bound serverless test, so
/// a waited condition can be observed late under that load).
pub const WAIT: Duration = Duration::from_secs(120);

/// The admin's username on test servers.
pub const ADMIN: &str = "akira";

/// The game server's service account username, the referee.
pub const REFEREE: &str = "referee";

/// The `[referee_account]` section provisioning [`REFEREE`] with the identity
/// public key `identity` (service-accounts: Service account is provisioned
/// from host config).
pub fn referee_account_config(identity: &[u8; 32]) -> String {
    let key: String = identity.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("[referee_account]\nusername = \"{REFEREE}\"\nidentity_public_key = \"{key}\"\n")
}

/// How many [`TestServer`]s — hence heavy end-to-end tests — may run at once
/// across the whole suite.
///
/// Since #111 the entire client crate is a single test binary, so libtest runs
/// its ~320 tests in one process with one thread pool (default parallelism =
/// CPU count). Before #111 each `tests/<area>.rs` was its own binary and cargo
/// ran the binaries one after another, so heavy end-to-end tests from different
/// areas never co-ran; a file's own tests did, but that was a handful. The
/// merge removed that boundary: on a 2-core CI runner several heavy re-add/DM
/// tests — each driving a full in-process server, relay and multiple clients
/// with background tasks — co-schedule and oversubscribe the two cores. The
/// server's idle-stream close, a re-add commit, or an engine's data-dir guard
/// release then does not get enough CPU to finish inside the test's deadline,
/// so the suite fails a *different* subset of tests each run (even a very
/// generous deadline was not enough: the work genuinely stalls, it is not just
/// observed late). This semaphore restores the pre-#111 property — at most one
/// heavy test's server runs at a time — while keeping the one-binary build and
/// full parallelism for the light tests that start no server. Override with
/// `VYAJENA_TEST_SERVER_LIMIT` (minimum 1).
///
/// The semaphore is per process, so it gates plain `cargo test` only: under
/// `cargo nextest` (what CI runs, ci-test-parallel D2) each test is its own
/// process and nextest's thread count bounds how many servers run at once.
fn server_slots() -> &'static tokio::sync::Semaphore {
    static SLOTS: std::sync::LazyLock<tokio::sync::Semaphore> = std::sync::LazyLock::new(|| {
        let permits = std::env::var("VYAJENA_TEST_SERVER_LIMIT")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|&n| n >= 1)
            .unwrap_or(1);
        tokio::sync::Semaphore::new(permits)
    });
    &SLOTS
}

/// Records every wake ping the test server sends: the device id (looked up by
/// its token in the server's store, as the notifier interface carries only the
/// token) and the token (message-delivery: Content-free wake pings).
#[derive(Debug, Clone, Default)]
pub struct Pushes {
    sent: Arc<Mutex<Vec<Ping>>>,
    store: Arc<Mutex<Option<Store>>>,
}

/// One recorded ping: the device id and its token.
type Ping = ([u8; 16], String);

impl Pushes {
    /// The pings so far, oldest first: device id and token.
    pub fn sent(&self) -> Vec<Ping> {
        self.sent
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Pings sent to `device` so far.
    pub fn count(&self, device: &[u8; 16]) -> usize {
        self.sent().iter().filter(|(id, _)| id == device).count()
    }

    fn attach(&self, store: Store) {
        *self.store.lock().unwrap_or_else(PoisonError::into_inner) = Some(store);
    }

    async fn device_of(store: Option<Store>, token: String) -> [u8; 16] {
        let Some(store) = store else {
            return [0; 16];
        };
        store
            .call(move |conn| {
                Ok(conn
                    .query_row(
                        "SELECT device_id FROM devices WHERE push_token = ?1",
                        [token],
                        |row| row.get::<_, Vec<u8>>(0),
                    )
                    .ok())
            })
            .await
            .ok()
            .flatten()
            .and_then(|id| id.try_into().ok())
            .unwrap_or_default()
    }
}

// What `#[async_trait]` expands to, written out: the bridge tests share this
// file and do not depend on tonic or async-trait.
impl Notifier for Pushes {
    fn send<'life0, 'async_trait>(
        &'life0 self,
        target: Target,
        _payload: Payload,
    ) -> Pin<Box<dyn Future<Output = SendResult> + Send + 'async_trait>>
    where
        'life0: 'async_trait,
        Self: 'async_trait,
    {
        let Target::Token(token) = target;
        let store = self
            .store
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let sent = Arc::clone(&self.sent);
        Box::pin(async move {
            let device_id = Self::device_of(store, token.token.clone()).await;
            sent.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((device_id, token.token));
            SendResult::Sent
        })
    }
}

/// A running test server.
pub struct TestServer {
    /// Every wake ping it sent.
    pub pushes: Pushes,
    /// Moves the server's time.
    pub clock: ManualClock,
    /// Where it listens now (another port after a restart).
    pub addr: SocketAddr,
    /// The relay in front of it, whose address the invites name.
    pub relay: Relay,
    /// Its shared state.
    pub state: State,
    /// The bootstrap invite payload (encoded `InvitePayload`).
    pub bootstrap: Vec<u8>,
    stop: Option<oneshot::Sender<()>>,
    dir: tempfile::TempDir,
    /// The heavy-test slot ([`server_slots`]), held for this server's whole
    /// life and released on drop. `None` for a second server started inside a
    /// test that already holds the slot (see [`TestServer::start_second`]).
    _slot: Option<tokio::sync::SemaphorePermit<'static>>,
}

/// The server's config: any free local port, invites naming the relay.
fn config(dir: &std::path::Path, relay: SocketAddr) -> Config {
    config_with(dir, relay, "")
}

/// [`config`] plus extra TOML appended (e.g. a `[limits]` table), for a test that
/// needs a specific `max_video_blob_bytes` (video-messages: Config-driven limit).
fn config_with(dir: &std::path::Path, relay: SocketAddr, extra: &str) -> Config {
    config_id(dir, relay, SERVER_ID, extra)
}

/// [`config_with`] with the server id chosen (server-federation: a federated pair
/// needs two distinct `server_id`s, e.g. `chat` and `game`).
fn config_id(dir: &std::path::Path, relay: SocketAddr, server_id: &str, extra: &str) -> Config {
    let text = format!(
        r#"
server_id = "{server_id}"
admin_username = "{ADMIN}"
listen_address = "127.0.0.1:0"
public_address = "{relay}"
database_path = "server.sqlite"
key_dir = "keys"
{extra}

[blob_store]
backend = "filesystem"
path = "blobs"
"#
    );
    Config::from_toml(&text, dir).check("test config")
}

/// base64url without padding, as `[[federation_link]]`'s `peer_tls_spki_sha256`
/// wants a TLS SPKI pin (the server config decodes it the same way). Done by
/// hand so this shared support file needs no base64 dependency — the `bot`
/// crate shares it and has none.
fn b64url_no_pad(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let n = (b0 << 16) | (b1 << 8) | b2;
        // A 3-byte chunk makes 4 chars, a 2-byte 3, a 1-byte 2 (no padding).
        for i in 0..=chunk.len() {
            let sextet = (n >> (18 - 6 * i)) & 0x3f;
            out.push(ALPHABET[sextet as usize] as char);
        }
    }
    out
}

async fn serve(server: Server) -> oneshot::Sender<()> {
    let (stop, stopped) = oneshot::channel::<()>();
    tokio::spawn(server.serve(async {
        let _ = stopped.await;
    }));
    stop
}

async fn accepted_envelopes(store: &Store) -> i64 {
    store
        .call(|conn| Ok(conn.query_row("SELECT count(*) FROM dedup", [], |row| row.get(0))?))
        .await
        .check("count accepted envelopes")
}

impl TestServer {
    /// Starts a fresh server whose admin is `akira@chat`.
    pub async fn start() -> Self {
        Self::start_inner("", true).await
    }

    /// A store reviewers' server (`[review] reusable_admin_invite = true`):
    /// [`TestServer::bootstrap`] is its reusable admin invite payload
    /// (device-identity: Reusable review admin invite).
    pub async fn start_review() -> Self {
        Self::start_inner("[review]\nreusable_admin_invite = true\n", true).await
    }

    /// [`TestServer::start`] with the server's maximum blob size pinned to `cap`
    /// bytes (video-messages: Config-driven limit), so a test can exercise the
    /// advertised video size cap without multi-megabyte clips.
    pub async fn start_with_video_cap(cap: u64) -> Self {
        // The config key is `protocol::video::CONFIG_KEY`, written as a literal
        // because this support file is shared with the bridge tests, which do not
        // depend on the `protocol` crate.
        Self::start_inner(&format!("[limits]\nmax_video_blob_bytes = {cap}\n"), true).await
    }

    /// [`TestServer::start`] with the HTTP/2 keepalive pushed a day out of the
    /// way, so no server keepalive PING crosses the `Connect` stream during the
    /// test (wire-transport: Heartbeats). A test that counts relay bytes to
    /// detect the client's app-level heartbeat needs this, so only the heartbeat
    /// moves bytes on an otherwise-idle stream.
    pub async fn start_with_quiet_keepalive() -> Self {
        Self::start_inner("[limits]\nhttp2_keepalive_interval = 86400\n", true).await
    }

    /// [`TestServer::start`] with extra config TOML (a `[limits]` table), for a
    /// test that needs a server limit set low.
    pub async fn start_with(extra_config: &str) -> Self {
        Self::start_inner(extra_config, true).await
    }

    /// A second, concurrent server inside a test that already holds a heavy-test
    /// slot (only [`a_relay_forwarding_to_another_server_is_refused`], which
    /// points the relay at an impostor server). It does NOT take a slot of its
    /// own — the test's first server already holds the one slot — so the pair
    /// still counts as a single heavy test and cannot deadlock against itself.
    pub async fn start_second() -> Self {
        Self::start_inner("", false).await
    }

    /// Two servers joined by a real Federation link: the home `chat` (which
    /// dials) and the peer `game`; each pins the other's TLS SPKI, and the pair
    /// counts as one heavy test (a single slot). Returns once both sides see the
    /// link up. (server-federation: One bidirectional link reusing existing
    /// relays; task 6.1 two-server end-to-end.)
    pub async fn start_federated_pair() -> (Self, Self) {
        Self::start_federated_pair_with("", "").await
    }

    /// [`TestServer::start_federated_pair`] with the game referee provisioned:
    /// the peer `game` holds the service account `referee@game` with the
    /// identity public key `referee_identity` (`[referee_account]`), and the
    /// home `chat` offers it to its clients (`[game] referee`)
    /// (service-accounts: The referee lives on its own game server).
    pub async fn start_game_pair(referee_identity: &[u8; 32]) -> (Self, Self) {
        Self::start_game_pair_playing(referee_identity, &[]).await
    }

    /// [`TestServer::start_game_pair`] whose home lists the game kinds its
    /// referee plays (`[game] kinds`); an empty list sets no `kinds`
    /// (vyrds-games: Vyrds is offered only when the referee plays it).
    pub async fn start_game_pair_playing(
        referee_identity: &[u8; 32],
        kinds: &[&str],
    ) -> (Self, Self) {
        let kinds = if kinds.is_empty() {
            String::new()
        } else {
            let names: Vec<String> = kinds.iter().map(|kind| format!("\"{kind}\"")).collect();
            format!("kinds = [{}]\n", names.join(", "))
        };
        Self::start_federated_pair_with(
            &format!("[game]\nreferee = \"{REFEREE}@game\"\n{kinds}"),
            &referee_account_config(referee_identity),
        )
        .await
    }

    /// [`TestServer::start_federated_pair`] with extra config TOML appended
    /// after each side's `[[federation_link]]`: `home_extra` for `chat`,
    /// `peer_extra` for `game`.
    pub async fn start_federated_pair_with(home_extra: &str, peer_extra: &str) -> (Self, Self) {
        super::init_logging();
        let slot = server_slots().acquire().await.check("server slot");

        // Both relays bind first (their ports name the links); the servers'
        // keys are generated up front so each config can pin the other's SPKI.
        let relay_home = Relay::start(([127, 0, 0, 1], 0).into()).await;
        let relay_peer = Relay::start(([127, 0, 0, 1], 0).into()).await;
        let (addr_home, addr_peer) = (relay_home.addr, relay_peer.addr);
        let dir_home = Self::fresh_dir();
        let dir_peer = Self::fresh_dir();
        let pin_home = ServerKeys::load_or_create(&dir_home.path().join("keys"))
            .check("home keys")
            .tls_spki_sha256();
        let pin_peer = ServerKeys::load_or_create(&dir_peer.path().join("keys"))
            .check("peer keys")
            .tls_spki_sha256();
        let link = |peer_server_id: &str, peer_relay: SocketAddr, pin: [u8; 32], dial: bool| {
            format!(
                "[[federation_link]]\npeer_server_id = \"{peer_server_id}\"\npeer_relay_address = \"{peer_relay}\"\n\
                 peer_tls_spki_sha256 = \"{}\"\ndial = {dial}\n",
                b64url_no_pad(&pin)
            )
        };

        // The peer (acceptor) starts first so the home's dialer connects at once.
        let peer = Self::start_at(
            dir_peer,
            relay_peer,
            "game",
            &format!("{}{peer_extra}", link("chat", addr_home, pin_home, false)),
            None,
        )
        .await;
        let home = Self::start_at(
            dir_home,
            relay_home,
            "chat",
            &format!("{}{home_extra}", link("game", addr_peer, pin_peer, true)),
            Some(slot),
        )
        .await;
        home.wait_linked("game").await;
        peer.wait_linked("chat").await;
        (home, peer)
    }

    fn fresh_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().check("temp dir");
        std::fs::create_dir(dir.path().join("blobs")).check("blob directory");
        dir
    }

    /// Starts a server on a prepared directory (its `blobs` made and, for a
    /// federated pair, its keys pre-generated) behind `relay`.
    async fn start_at(
        dir: tempfile::TempDir,
        relay: Relay,
        server_id: &str,
        extra: &str,
        slot: Option<tokio::sync::SemaphorePermit<'static>>,
    ) -> Self {
        let clock = ManualClock::new(start_time());
        let pushes = Pushes::default();
        let server = Server::start_with_push(
            config_id(dir.path(), relay.addr, server_id, extra),
            Arc::new(clock.clone()),
            Arc::new(pushes.clone()),
        )
        .await
        .check("server start");
        let addr = server.local_addr();
        relay.retarget(addr);
        let bootstrap = match server.bootstrap() {
            Bootstrap::Created(invite) | Bootstrap::Reusable(invite) => {
                invite.payload.encode_to_vec()
            }
            other => panic!("expected a bootstrap invite, got {other:?}"),
        };
        let state = server.state().clone();
        pushes.attach(state.store.clone());
        let stop = serve(server).await;
        Self {
            pushes,
            clock,
            addr,
            relay,
            state,
            bootstrap,
            stop: Some(stop),
            dir,
            _slot: slot,
        }
    }

    /// Waits until this server has an established Federation link to `peer`.
    pub async fn wait_linked(&self, peer: &str) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while !self.state.federation_links.is_linked(peer) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for the federation link to {peer}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn start_inner(extra_config: &str, throttle: bool) -> Self {
        super::init_logging();
        // Take the heavy-test slot first, so only one server's worth of work
        // runs at a time (see [`server_slots`]). Held until this `TestServer`
        // drops at the end of the test.
        let slot = if throttle {
            Some(server_slots().acquire().await.check("server slot"))
        } else {
            None
        };
        let dir = tempfile::tempdir().check("temp dir");
        // The drive the blobs are on, mounted.
        std::fs::create_dir(dir.path().join("blobs")).check("blob directory");
        let clock = ManualClock::new(start_time());
        // The relay's own port is known before the server starts (its invites
        // name it); it learns the server's port once the server is listening.
        let relay = Relay::start(([127, 0, 0, 1], 0).into()).await;
        let pushes = Pushes::default();
        let server = Server::start_with_push(
            config_with(dir.path(), relay.addr, extra_config),
            Arc::new(clock.clone()),
            Arc::new(pushes.clone()),
        )
        .await
        .check("server start");
        let addr = server.local_addr();
        relay.retarget(addr);
        let bootstrap = match server.bootstrap() {
            Bootstrap::Created(invite) | Bootstrap::Reusable(invite) => {
                invite.payload.encode_to_vec()
            }
            other => panic!("expected a bootstrap invite, got {other:?}"),
        };
        let state = server.state().clone();
        pushes.attach(state.store.clone());
        let stop = serve(server).await;
        Self {
            pushes,
            clock,
            addr,
            relay,
            state,
            bootstrap,
            stop: Some(stop),
            dir,
            _slot: slot,
        }
    }

    /// Stops the server. Open streams stay up until the relay is cut.
    pub async fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        // Let the listener close.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }

    /// Starts the server again on the same database and keys, behind the
    /// same relay address (on a new port of its own, which the relay is
    /// pointed at).
    pub async fn restart(&mut self) {
        self.restart_with("").await;
    }

    /// [`TestServer::restart`] with extra config TOML, as a deploy that
    /// changes the config would.
    pub async fn restart_with(&mut self, extra_config: &str) {
        self.stop().await;
        let server = Server::start_with_push(
            config_with(self.dir.path(), self.relay.addr, extra_config),
            Arc::new(self.clock.clone()),
            Arc::new(self.pushes.clone()),
        )
        .await
        .check("server restart");
        // A re-minted bootstrap invite (e.g. after an admin reset) replaces the
        // stored payload, so a test can re-register the admin from it.
        if let Bootstrap::Created(invite) = server.bootstrap() {
            self.bootstrap = invite.payload.encode_to_vec();
        }
        self.addr = server.local_addr();
        self.relay.retarget(self.addr);
        self.state = server.state().clone();
        self.pushes.attach(self.state.store.clone());
        self.stop = Some(serve(server).await);
    }

    /// [`TestServer::restart`], and the server says from then on that `username` is
    /// its admin.
    pub async fn restart_as_if_admin_were(&mut self, username: &str) {
        self.stop().await;
        let mut config = config_with(self.dir.path(), self.relay.addr, "");
        config.admin_username = username.to_owned();
        let server = Server::start_with_push(
            config,
            Arc::new(self.clock.clone()),
            Arc::new(self.pushes.clone()),
        )
        .await
        .check("server restart");
        self.addr = server.local_addr();
        self.relay.retarget(self.addr);
        self.state = server.state().clone();
        self.pushes.attach(self.state.store.clone());
        self.stop = Some(serve(server).await);
    }

    /// The operator's break-glass reset, then a restart: [`TestServer::bootstrap`]
    /// is the new admin invite.
    pub async fn reset_admin(&mut self) {
        self.stop().await;
        let config = config_with(self.dir.path(), self.relay.addr, "");
        server::runtime::admin_reset::run(&config, None, self.now())
            .await
            .check("reset the admin");
        self.restart().await;
    }

    /// Restarts the server with new TLS and external sender keys, as an
    /// impostor at the same address would present: devices' pins no longer
    /// match.
    pub async fn restart_with_new_keys(&mut self) {
        self.stop().await;
        std::fs::remove_dir_all(self.dir.path().join("keys")).check("remove keys");
        self.restart().await;
    }

    /// The SHA-256 of the server's TLS SubjectPublicKeyInfo, the pin a device
    /// registers with.
    pub fn tls_pin(&self) -> [u8; 32] {
        self.state.keys.tls_spki_sha256()
    }

    /// The server's key folder.
    pub fn key_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("keys")
    }

    /// Installs the public half of the TLS rotation authority with `seed` in
    /// the key folder, as deploy does; the certificate carries it from the
    /// next start (change `tls-key-rotation`).
    pub fn install_rotation_authority(&self, seed: [u8; 32]) {
        let authority = server::runtime::rotation::AuthorityKey::from_seed(seed);
        std::fs::write(
            self.key_dir()
                .join(server::runtime::server_keys::ROTATION_AUTHORITY_FILE),
            server::runtime::server_keys::hex(&authority.public()),
        )
        .check("install the rotation authority");
    }

    /// Stops the server, rotates its TLS key as an operator rotation does
    /// (prepare, a statement signed by the authority with `seed`, commit) and
    /// starts it again on the same database: devices that hold the authority
    /// follow the new key.
    pub async fn restart_rotated(&mut self, seed: [u8; 32]) {
        use server::runtime::rotation;
        self.stop().await;
        let key_dir = self.key_dir();
        let server_id = self.state.config.server_id.clone();
        let prepared = rotation::prepare(&key_dir, &server_id).check("rotate-tls prepare");
        let statement = rotation::AuthorityKey::from_seed(seed)
            .sign(&server_id, prepared.seq, prepared.spki_sha256, None)
            .check("rotate-tls sign");
        rotation::commit(&key_dir, &server_id, &statement.encode()).check("rotate-tls commit");
        self.restart().await;
        assert_eq!(
            self.state.keys.tls_spki_sha256(),
            prepared.spki_sha256,
            "the server presents the rotated key"
        );
    }

    /// The server's current time.
    pub fn now(&self) -> SystemTime {
        self.clock.now()
    }

    /// Runs the server's time-driven upkeep now (inactivity, expiry).
    pub async fn sweep(&self) {
        server::messaging::sweep(&self.state).await.check("sweep");
        server::blobs::sweep(&self.state).await.check("blob sweep");
    }

    /// The directory the server keeps blobs in.
    pub fn blob_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("blobs")
    }

    /// The names of the blobs the server holds, each as its hex blob id.
    pub fn blobs(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.blob_dir())
            .check("blob directory")
            .map(|entry| {
                entry
                    .check("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    /// From the moment the server has accepted an envelope, its answers are
    /// lost, until the relay is cut.
    pub fn lose_answers_once_accepted(&self) {
        let store = self.state.store.clone();
        self.relay.lose_answers_once(move || {
            let store = store.clone();
            async move { accepted_envelopes(&store).await > 0 }
        });
    }

    /// How many envelopes the server accepted.
    pub async fn accepted_envelopes(&self) -> i64 {
        accepted_envelopes(&self.state.store).await
    }

    /// Runs a query on the server's database.
    pub async fn query<R, F>(&self, f: F) -> R
    where
        R: Send + 'static,
        F: FnOnce(&rusqlite::Connection) -> rusqlite::Result<R> + Send + 'static,
    {
        self.state
            .store
            .call(move |conn| Ok(f(conn)?))
            .await
            .check("database query")
    }

    /// Whether `device` has an open `Connect` stream.
    pub fn is_connected(&self, device: &[u8; 16]) -> bool {
        self.state.hub.is_connected(device)
    }

    /// Waits until the server has registered `device`'s stream. The core reports
    /// Connected once the stream's response headers arrive; the server registers
    /// it only after reading its `Hello`, a moment later.
    pub async fn wait_connected(&self, device: &[u8; 16]) {
        self.wait_connection(device, true).await;
    }

    /// Waits until the server no longer has a stream for `device` (it
    /// unregisters a stream after the device has seen it end).
    pub async fn wait_disconnected(&self, device: &[u8; 16]) {
        self.wait_connection(device, false).await;
    }

    /// Waits until the server has closed the stream of `device` (stopped by the
    /// test) and recorded its last-seen time, which it writes right after
    /// unregistering the stream: a later clock jump is then not taken for
    /// time online.
    pub async fn wait_offline_recorded(&self, device: &[u8; 16]) {
        self.wait_disconnected(device).await;
        // The server reads its clock for the presence row after unregistering,
        // and the clock does not move while this waits.
        let now = self
            .now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| {
                i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
            });
        let id = *device;
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let seen: Option<i64> = self
                .query(move |db| {
                    db.query_row(
                        "SELECT max(last_seen_at) FROM presence WHERE device_id = ?1",
                        [id.as_slice()],
                        |row| row.get(0),
                    )
                })
                .await;
            if seen.is_some_and(|seen| seen >= now) {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the server did not record the device's last-seen time"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The last-resort KeyPackage the server holds for `device`.
    pub async fn last_resort(&self, device: &[u8; 16]) -> Vec<u8> {
        let id = *device;
        self.query(move |db| {
            db.query_row(
                "SELECT key_package FROM key_packages WHERE device_id = ?1 AND last_resort = 1",
                [id.as_slice()],
                |row| row.get(0),
            )
        })
        .await
    }

    /// Waits until `device` has replaced its last-resort KeyPackage `first`.
    /// A device does that on the same timer check that finds its own leaf
    /// due for rotation (both are due a week after it joined), so this also
    /// tells a test that the device's timer has seen its clock.
    pub async fn wait_last_resort_replaced(&self, device: &[u8; 16], first: &[u8]) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while self.last_resort(device).await == first {
            assert!(
                tokio::time::Instant::now() < deadline,
                "no last-resort refresh"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn wait_connection(&self, device: &[u8; 16], connected: bool) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while self.is_connected(device) != connected {
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for the server to see the stream {}",
                if connected { "open" } else { "closed" }
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}
