//! A [`Bot`] for the bot tests: a [`bot::Driver`] on a temporary data
//! directory, an in-memory key store and a manual clock matching the test
//! server, plus the usual admin/invited constructors.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bot::{Driver, WaitFor};
use client::keystore::MemoryKeyStore;
use client::{ClientConfig, ManualClock, Member, UserId};

use super::server::{ADMIN, SERVER_ID, TestServer};
use super::{Check, manual_clock};

/// `<username>@chat`.
pub fn user(username: &str) -> UserId {
    UserId::new(username, SERVER_ID)
}

/// This bot as a [`Member`] (its user and device).
pub fn member(bot: &Bot) -> Member {
    let (user, device, _) = bot.driver.whoami().check("whoami");
    Member {
        user: user.check("registered user"),
        device: device.check("registered device"),
    }
}

/// One bot device.
pub struct Bot {
    /// The driver over the device core.
    pub driver: Driver,
    /// Its keys (so a restart keeps them).
    pub keys: MemoryKeyStore,
    /// Its clock.
    pub clock: ManualClock,
    dir: tempfile::TempDir,
}

impl Bot {
    /// A fresh bot on its own manual clock.
    pub async fn new() -> Self {
        Self::with_clock(manual_clock()).await
    }

    /// A fresh bot on `clock`.
    pub async fn with_clock(clock: ManualClock) -> Self {
        let dir = tempfile::tempdir().check("temp dir");
        let keys = MemoryKeyStore::new();
        let config = ClientConfig::new(dir.path(), Arc::new(keys.clone()))
            .with_clock(Arc::new(clock.clone()));
        let driver = Driver::open(config).await.check("open driver");
        Self {
            driver,
            keys,
            clock,
            dir,
        }
    }

    /// The data directory.
    pub fn data_dir(&self) -> &Path {
        self.dir.path()
    }

    /// This bot's user id.
    pub fn user_id(&self) -> UserId {
        self.driver
            .whoami()
            .check("whoami")
            .0
            .check("registered user")
    }

    /// Polls this bot's core until `f` holds (up to 20s).
    pub async fn wait_until(&self, what: &str, f: impl Fn(&Driver) -> bool) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
        while !f(&self.driver) {
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {what}"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Waits until this bot's lobby members are exactly `members` (any order).
    pub async fn wait_members(&self, members: &[Member]) {
        let mut wanted = members.to_vec();
        wanted.sort();
        self.wait_until("the expected lobby members", |d| {
            d.members()
                .map(|mut m| {
                    m.sort();
                    m
                })
                .ok()
                .as_ref()
                == Some(&wanted)
        })
        .await;
    }
}

/// The admin's first device, registered from the bootstrap invite and started.
pub async fn admin(server: &TestServer) -> Bot {
    let mut bot = Bot::new().await;
    let id = bot
        .driver
        .register(&server.bootstrap)
        .await
        .check("register admin");
    assert_eq!(id, user(ADMIN));
    bot.driver.start().await.check("start admin");
    bot.driver
        .wait_default(WaitFor::Connected)
        .await
        .check("admin connected");
    bot
}

/// The admin with the group created.
pub async fn admin_with_group(server: &TestServer) -> Bot {
    let bot = admin(server).await;
    bot.driver.create_group().await.check("create group");
    bot
}

/// A user invited by the admin, registered and started (connected). The admin's
/// device adds it to the lobby on its own (group-membership: Automatic add).
pub async fn invited(admin: &Bot, username: &str) -> Bot {
    let invite = admin
        .driver
        .create_invite(username)
        .await
        .check("create invite");
    let mut bot = Bot::new().await;
    let id = bot.driver.register(&invite.payload).await.check("register");
    assert_eq!(id, user(username));
    bot.driver.start().await.check("start");
    bot.driver
        .wait_default(WaitFor::Connected)
        .await
        .check("connected");
    bot
}

/// A user invited, registered, started and joined to the lobby (waits for the
/// automatic add's `JoinedGroup`).
pub async fn member_of_group(admin: &Bot, username: &str) -> Bot {
    let mut bot = invited(admin, username).await;
    bot.driver
        .wait_default(WaitFor::Joined)
        .await
        .check("joined the group");
    bot
}
