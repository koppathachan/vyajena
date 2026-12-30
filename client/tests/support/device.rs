//! Real `Client`s for end-to-end tests: a temporary data directory, a memory
//! key store (kept across a "restart"), a manual clock, and an event log the
//! test can wait on.

use std::sync::Arc;
use std::time::Duration;

use client::keystore::MemoryKeyStore;
use client::{Client, ClientConfig, ConnectionState, Event, ManualClock, Member, UserId};
use parking_lot::Mutex;
use tokio::sync::Notify;

use super::server::{ADMIN, SERVER_ID, TestServer};
use super::{Check, manual_clock};

/// How long a test waits for something it expects.
///
/// Generous on purpose, and paired with the server-concurrency gate in
/// `server.rs` ([`super::server`]); the two together fix the 2-core CI load
/// flake and each is needed. The gate caps heavy end-to-end tests to one at a
/// time, so no two full server+relay+client stacks co-run (that combination
/// genuinely stalls — a longer deadline alone did not help). But a heavy test
/// can still co-run with a CPU-bound serverless test (image/video/audio codec
/// work), and on a 2-core runner that is enough to delay *observing* an
/// expected event — a stream close, a re-add — past a short deadline even
/// though the event does arrive. 120s is far longer than any real operation
/// here and only bites a test that genuinely never gets its event, so it
/// absorbs that scheduling lateness without masking real hangs.
pub const WAIT: Duration = Duration::from_secs(120);

/// How long a test waits to be sure something does not happen.
pub const QUIET: Duration = Duration::from_millis(800);

/// The app id every test device registers for game pushes as.
pub const PUSH_APP_ID: &str = "com.example.app";

/// `<username>@chat`.
pub fn user(username: &str) -> UserId {
    UserId::new(username, SERVER_ID)
}

#[derive(Default)]
struct Log {
    events: Mutex<Vec<Event>>,
    changed: Notify,
}

/// One device: a client and what it needs to restart.
pub struct Device {
    /// The client.
    pub client: Client,
    /// Its keys (shared by a restarted client).
    pub keys: MemoryKeyStore,
    /// Its game push keys (game-push), shared by a restarted client.
    pub push_keys: Arc<push_open::MemoryGamePushKeys>,
    /// Its clock.
    pub clock: ManualClock,
    dir: tempfile::TempDir,
    log: Arc<Log>,
    seen: usize,
}

/// The app version test devices report: newer than any minimum the tests set.
pub const TEST_APP_VERSION: &str = "99.0.0";

async fn open(
    dir: &std::path::Path,
    keys: &MemoryKeyStore,
    push_keys: &Arc<push_open::MemoryGamePushKeys>,
    clock: &ManualClock,
) -> (Client, Arc<Log>) {
    open_model(dir, keys, push_keys, clock, "Pixel 9").await
}

async fn open_model(
    dir: &std::path::Path,
    keys: &MemoryKeyStore,
    push_keys: &Arc<push_open::MemoryGamePushKeys>,
    clock: &ManualClock,
    model: &str,
) -> (Client, Arc<Log>) {
    let push_keys: Arc<dyn push_open::GamePushKeys> = push_keys.clone();
    let mut client = Client::open(
        ClientConfig::new(dir, Arc::new(keys.clone()))
            .with_clock(Arc::new(clock.clone()))
            .with_push_app_id(PUSH_APP_ID)
            .with_game_push_keys(push_keys)
            .with_app_version(TEST_APP_VERSION)
            .with_device_model(model),
    )
    .await
    .check("open client");
    let mut events = client.take_events().check("event stream");
    let log = Arc::new(Log::default());
    let sink = Arc::clone(&log);
    tokio::spawn(async move {
        while let Some(event) = events.next().await {
            sink.events.lock().push(event);
            sink.changed.notify_waiters();
        }
    });
    (client, log)
}

impl Device {
    /// A fresh device on its own clock.
    pub async fn new() -> Self {
        Self::with_clock(manual_clock()).await
    }

    /// A fresh device on `clock`.
    pub async fn with_clock(clock: ManualClock) -> Self {
        Self::of_model(clock, "Pixel 9").await
    }

    /// A fresh device on `clock` whose platform calls it a `model`.
    pub async fn of_model(clock: ManualClock, model: &str) -> Self {
        let dir = super::temp_dir();
        let keys = MemoryKeyStore::new();
        let push_keys = Arc::new(push_open::MemoryGamePushKeys::default());
        let (client, log) = open_model(dir.path(), &keys, &push_keys, &clock, model).await;
        Self {
            client,
            keys,
            push_keys,
            clock,
            dir,
            log,
            seen: 0,
        }
    }

    /// The same phone after the app was deleted and installed again on
    /// iOS: a new, empty data directory, but the Keychain (`keys`) still
    /// holds the old install's keys.
    pub async fn reinstalled(&self) -> Self {
        let dir = super::temp_dir();
        let (client, log) = open(dir.path(), &self.keys, &self.push_keys, &self.clock).await;
        Self {
            client,
            keys: self.keys.clone(),
            push_keys: Arc::clone(&self.push_keys),
            clock: self.clock.clone(),
            dir,
            log,
            seen: 0,
        }
    }

    /// Simulates a crash and restart: drops the client (its engine stops at
    /// once) and opens a new one on the same database and keys, then starts
    /// it.
    pub async fn restart(&mut self) {
        self.reopen().await;
        self.client.start().await.check("start after restart");
    }

    /// The app starts anew on the same database and keys, with no account in use
    /// yet (or before [`Client::start`]).
    pub async fn reopen(&mut self) {
        let (client, log) = open(self.dir.path(), &self.keys, &self.push_keys, &self.clock).await;
        // Dropping the old client aborts its engine.
        self.client = client;
        self.log = log;
        self.seen = 0;
    }

    /// A copy of this device's data directory as it is now. Stop the client
    /// first so the files are quiet.
    pub fn snapshot(&self) -> tempfile::TempDir {
        let copy = super::temp_dir();
        for entry in std::fs::read_dir(self.dir.path()).check("read data dir") {
            let path = entry.check("entry").path();
            if path.is_file() {
                std::fs::copy(&path, copy.path().join(path.file_name().check("name")))
                    .check("copy");
            }
        }
        copy
    }

    /// This device restored from `snapshot` (a restored copy, or a lost
    /// write): a fresh client on a copy of the snapshot with the same keys and
    /// clock, not started.
    pub async fn restored(&self, snapshot: &std::path::Path) -> Self {
        let dir = super::temp_dir();
        for entry in std::fs::read_dir(snapshot).check("read snapshot") {
            let path = entry.check("entry").path();
            if path.is_file() {
                std::fs::copy(&path, dir.path().join(path.file_name().check("name"))).check("copy");
            }
        }
        let (client, log) = open(dir.path(), &self.keys, &self.push_keys, &self.clock).await;
        Self {
            client,
            keys: self.keys.clone(),
            push_keys: Arc::clone(&self.push_keys),
            clock: self.clock.clone(),
            dir,
            log,
            seen: 0,
        }
    }

    /// The data directory.
    pub fn data_dir(&self) -> &std::path::Path {
        self.dir.path()
    }

    /// Every event so far.
    pub fn events(&self) -> Vec<Event> {
        self.log.events.lock().clone()
    }

    /// Waits for the next event (after those already matched) for which `f`
    /// holds, and returns it.
    pub async fn wait_event(&mut self, what: &str, f: impl Fn(&Event) -> bool) -> Event {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let notified = self.log.changed.notified();
            {
                let events = self.log.events.lock();
                if let Some(offset) = events[self.seen..].iter().position(&f) {
                    let index = self.seen + offset;
                    self.seen = index + 1;
                    return events[index].clone();
                }
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                panic!("timed out waiting for {what}; events: {:?}", self.events());
            }
        }
    }

    /// Whether an event for which `f` holds arrives within [`QUIET`] (after
    /// those already matched).
    pub async fn sees_within_quiet(&mut self, f: impl Fn(&Event) -> bool) -> bool {
        tokio::time::sleep(QUIET).await;
        let events = self.log.events.lock();
        events[self.seen..].iter().any(f)
    }

    /// Waits until `f` holds for this device's client.
    pub async fn wait_until(&self, what: &str, f: impl Fn(&Client) -> bool) {
        let deadline = tokio::time::Instant::now() + WAIT;
        while !f(&self.client) {
            if tokio::time::Instant::now() >= deadline {
                panic!("timed out waiting for {what}; events: {:?}", self.events());
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Waits until connected.
    pub async fn wait_connected(&mut self) {
        self.wait_event("connected", |e| {
            matches!(e, Event::Connection(ConnectionState::Connected))
        })
        .await;
    }

    /// This device's id.
    pub fn device_id(&self) -> [u8; 16] {
        self.client
            .device_id()
            .check("device id")
            .check("registered device")
    }

    /// This device's user.
    pub fn user(&self) -> UserId {
        self.client
            .user_id()
            .check("user id")
            .check("registered user")
    }

    /// The group's members as this device sees them.
    pub fn members(&self) -> Vec<Member> {
        self.client.members().check("members")
    }

    /// The group's epoch on this device (`None`: not in the group).
    pub fn epoch(&self) -> Option<u64> {
        self.client.epoch().check("epoch")
    }

    /// Waits until this device is at `epoch`.
    pub async fn wait_epoch(&self, epoch: u64) {
        self.wait_until(&format!("epoch {epoch}"), |c| {
            c.epoch().ok().flatten() == Some(epoch)
        })
        .await;
    }

    /// Waits until this device sees exactly `members` (any order).
    pub async fn wait_members(&self, members: &[Member]) {
        let mut wanted = members.to_vec();
        wanted.sort();
        self.wait_until("the expected members", |c| {
            c.members().ok().as_ref() == Some(&wanted)
        })
        .await;
    }
}

/// This device as a [`Member`].
pub fn member(device: &Device) -> Member {
    Member {
        user: device.user(),
        device: device.device_id(),
    }
}

/// The admin's first device, registered from the bootstrap invite and
/// started.
pub async fn admin(server: &TestServer) -> Device {
    let mut admin = Device::new().await;
    let id = admin
        .client
        .register(&server.bootstrap)
        .await
        .check("register admin");
    assert_eq!(id, user(ADMIN));
    admin.client.start().await.check("start admin");
    admin.wait_connected().await;
    admin
}

/// The admin with the group created.
pub async fn admin_with_group(server: &TestServer) -> Device {
    let admin = admin(server).await;
    admin.client.create_group().await.check("create group");
    admin
}

/// A new user invited by the admin, registered and started; the admin's
/// device adds it on its own (group-membership: Automatic add of new users).
pub async fn invited(admin: &Device, username: &str) -> Device {
    let invite = admin
        .client
        .create_invite(username)
        .await
        .check("create invite");
    let mut device = Device::new().await;
    let id = device
        .client
        .register(&invite.payload)
        .await
        .check("register");
    assert_eq!(id, user(username));
    device.client.start().await.check("start");
    device.wait_connected().await;
    device
}

/// A new user invited by the admin, then registered and started while the
/// admin's device is stopped, so nobody adds it yet; `admin.client.start()`
/// adds it (group-membership: Automatic add of new users).
pub async fn invited_while_admin_away(admin: &Device, username: &str) -> Device {
    let invite = admin
        .client
        .create_invite(username)
        .await
        .check("create invite");
    admin.client.stop();
    let mut device = Device::new().await;
    let id = device
        .client
        .register(&invite.payload)
        .await
        .check("register");
    assert_eq!(id, user(username));
    device.client.start().await.check("start");
    device.wait_connected().await;
    device
}

/// A new user invited, registered and started; the admin's device adds it
/// on its own (group-membership: Automatic add of new users). Waits until the
/// device joined.
pub async fn member_of_group(admin: &Device, username: &str) -> Device {
    let mut device = invited(admin, username).await;
    device
        .wait_event("joined the group", |e| matches!(e, Event::JoinedGroup))
        .await;
    device
}

/// [`admin_with_group`] for a server whose `server_id` is not the default
/// `chat` (server-federation: a peer server has its own admin, e.g.
/// `akira@game`).
pub async fn admin_with_group_on(server: &TestServer, server_id: &str) -> Device {
    let mut admin = Device::new().await;
    let id = admin
        .client
        .register(&server.bootstrap)
        .await
        .check("register admin");
    assert_eq!(id, UserId::new(ADMIN, server_id));
    admin.client.start().await.check("start admin");
    admin.wait_connected().await;
    admin.client.create_group().await.check("create group");
    admin
}

/// [`member_of_group`] on a server whose `server_id` is not the default `chat`
/// (server-federation: e.g. `bob@game` on the peer).
pub async fn member_of_group_on(admin: &Device, username: &str, server_id: &str) -> Device {
    let invite = admin
        .client
        .create_invite(username)
        .await
        .check("create invite");
    let mut device = Device::new().await;
    let id = device
        .client
        .register(&invite.payload)
        .await
        .check("register");
    assert_eq!(id, UserId::new(username, server_id));
    device.client.start().await.check("start");
    device.wait_connected().await;
    device
        .wait_event("joined the group", |e| matches!(e, Event::JoinedGroup))
        .await;
    device
}

/// A new device, registered with an invite's `payload` and connected.
pub async fn joined_with(payload: &[u8]) -> Device {
    let mut device = Device::new().await;
    device.client.register(payload).await.check("register");
    device.client.start().await.check("start");
    device.wait_connected().await;
    device
}

/// The safety number a device shows for its own user, as a code to scan.
pub fn own_number(device: &Device) -> String {
    device
        .client
        .safety_number(&device.user())
        .check("safety number")
        .check("own key")
        .qr_content()
}
