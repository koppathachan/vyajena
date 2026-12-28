//! read-state-sync: Device names stay between a user's own devices (change
//! `quiet-devices-self-rejoin`). The guess and the rule which name counts as fast
//! tests; one flow against the real server: names reach the user's own devices
//! and nobody else.

use std::collections::BTreeSet;

use crate::support::away::{count, go_offline, linked, linked_as, start};
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use crate::support::{Check, open_store, temp_dir};
use client::device_names::{DeviceName, GUESSED, guess, renamed_at, replaces, valid};
use client::keystore::MemoryKeyStore;
use client::{ClientError, Event};
use protocol::read_state_sync::MAX_DEVICE_NAME_BYTES;

fn named(name: &str, set_at: i64) -> DeviceName {
    DeviceName {
        name: name.into(),
        set_at,
    }
}

// spec: read-state-sync/device-names-stay-between-a-users-own-devices
#[test]
fn a_guess_names_the_model_family_and_never_repeats_what_it_was_given() {
    for (model, os, name) in [
        (Some("iPhone16,2"), "ios", "iPhone"),
        (Some("iPad Pro (11-inch)"), "ios", "iPad"),
        (Some("MacBook Air"), "macos", "MacBook Air"),
        (Some("MacBookPro18,3"), "macos", "MacBook Pro"),
        (Some("Mac14,2"), "macos", "Mac"),
        (Some("Pixel 9 Pro"), "android", "Pixel"),
        (Some("SM-S921B"), "android", "Android phone"),
        (Some("Alice Example's Mac"), "macos", "Mac"),
        (Some("Alice's phone"), "ios", "iPhone"),
        (None, "linux", "Linux PC"),
        (None, "plan9", "Device"),
    ] {
        assert_eq!(guess(model, os), name, "{model:?}");
    }
}

// spec: read-state-sync/device-names-stay-between-a-users-own-devices
#[test]
fn a_name_has_a_limit_and_no_control_characters() {
    assert_eq!(valid("  Kitchen "), Some("Kitchen"));
    let longest = "k".repeat(MAX_DEVICE_NAME_BYTES);
    assert_eq!(valid(&longest), Some(longest.as_str()));
    for bad in ["", "   ", "a\nb", &format!("{longest}k")] {
        assert_eq!(valid(bad), None, "{bad:?}");
    }
}

// spec: read-state-sync/device-names-stay-between-a-users-own-devices
#[test]
fn the_newest_name_counts_and_a_guess_never_beats_a_choice() {
    let kitchen = named("Kitchen", 100);
    assert!(replaces(None, &kitchen, false));
    assert!(!replaces(Some(&kitchen), &named("Old", 99), true));
    assert!(replaces(Some(&kitchen), &named("Den", 101), false));
    assert!(!replaces(Some(&kitchen), &named("iPad", GUESSED), true));
    // The same millisecond on two devices: both end up with the same one.
    let (a, b) = (named("A", 5), named("B", 5));
    assert!(replaces(Some(&a), &b, false) && !replaces(Some(&b), &a, false));
    // A better guess, only from the device itself.
    let (old, new) = (named("Mac", GUESSED), named("MacBook Air", GUESSED));
    assert!(replaces(Some(&old), &new, true) && !replaces(Some(&old), &new, false));
    // A clock that runs behind does not lose a rename.
    assert_eq!(renamed_at(Some(&kitchen), 50), 101);
    assert_eq!(renamed_at(None, 50), 50);
    assert!(renamed_at(None, -5) > GUESSED);
}

// spec: read-state-sync/device-names-stay-between-a-users-own-devices
#[test]
fn the_store_keeps_only_own_devices_names() {
    let keys = MemoryKeyStore::new();
    let dir = temp_dir();
    let store = open_store(dir.path(), &keys);
    for device in [1, 2] {
        store
            .set_device_name(&[device; 16], &named("Kitchen", 1))
            .check("set");
    }
    store
        .set_device_name(&[1; 16], &named("Den", 2))
        .check("rename");
    let own = BTreeSet::from([[1; 16]]);
    assert!(store.keep_device_names(&own).check("keep"));
    assert!(!store.keep_device_names(&own).check("keep"));
    let names = store.device_names().check("names");
    assert_eq!(
        names.into_iter().collect::<Vec<_>>(),
        [([1; 16], named("Den", 2))]
    );
}

fn name_of(on: &Device, device: [u8; 16]) -> Option<String> {
    let mut names = on.client.device_names().check("names");
    names.remove(&device)
}

async fn wait_name(on: &Device, device: [u8; 16], name: &str) {
    on.wait_until(&format!("the name {name:?}"), |_| {
        name_of(on, device).as_deref() == Some(name)
    })
    .await;
}

/// Whether any text or blob the server stores holds `needle`.
async fn server_holds(server: &TestServer, needle: &'static str) -> bool {
    server
        .query(move |db| {
            let columns: Vec<(String, String)> = db
                .prepare(
                    "SELECT m.name, c.name FROM sqlite_master m, pragma_table_info(m.name) c
                     WHERE m.type = 'table'",
                )?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (table, column) in columns {
                let found: bool = db.query_row(
                    &format!(
                        "SELECT EXISTS (SELECT 1 FROM \"{table}\"
                                        WHERE instr(CAST(\"{column}\" AS BLOB), ?1) > 0)"
                    ),
                    [needle.as_bytes()],
                    |row| row.get(0),
                )?;
                if found {
                    return Ok(true);
                }
            }
            Ok(false)
        })
        .await
}

// spec: read-state-sync/device-names-stay-between-a-users-own-devices
#[tokio::test(flavor = "multi_thread")]
async fn names_reach_the_users_own_devices_and_nobody_else() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let mut tablet = linked_as(&alice, "iPad Pro").await;
    let everyone = [member(&admin), member(&alice), member(&tablet)];
    for device in [&admin, &alice, &tablet] {
        device.wait_members(&everyone).await;
    }
    wait_name(&alice, tablet.device_id(), "iPad").await;
    wait_name(&tablet, alice.device_id(), "Pixel").await;

    // Renamed offline: it shows at once and is passed on later, in no message.
    let sent = |id| {
        count(
            &server,
            "SELECT count(*) FROM envelopes WHERE sender_device_id = ?1",
            id,
        )
    };
    let before = sent(tablet.device_id()).await + sent(alice.device_id()).await;
    go_offline(&server, &tablet).await;
    tablet
        .client
        .rename_device(&tablet.device_id(), "Kitchen")
        .check("rename");
    wait_name(&tablet, tablet.device_id(), "Kitchen").await;
    start(&mut tablet).await;
    wait_name(&alice, tablet.device_id(), "Kitchen").await;
    // Renamed online, from another own device.
    alice
        .client
        .rename_device(&alice.device_id(), "Work phone")
        .check("rename");
    wait_name(&tablet, alice.device_id(), "Work phone").await;
    assert_eq!(
        sent(tablet.device_id()).await + sent(alice.device_id()).await,
        before,
        "a name went into a group"
    );
    assert!(!server_holds(&server, "Kitchen").await);
    assert!(
        server_holds(&server, "alice").await,
        "the search finds things"
    );
    let known: Vec<_> = admin
        .client
        .device_names()
        .check("names")
        .into_keys()
        .collect();
    assert_eq!(known, [admin.device_id()]);
    let foreign = admin.client.rename_device(&tablet.device_id(), "Mine");
    assert!(
        matches!(foreign, Err(ClientError::NotOwnDevice)),
        "{foreign:?}"
    );
    let bad = alice.client.rename_device(&alice.device_id(), " ");
    assert!(matches!(bad, Err(ClientError::BadDeviceName)), "{bad:?}");

    // A new device hears the name of one that is off.
    go_offline(&server, &tablet).await;
    let laptop = linked(&alice).await;
    wait_name(&laptop, tablet.device_id(), "Kitchen").await;

    // A revoked device's name goes everywhere.
    alice
        .client
        .revoke_device(&tablet.device_id())
        .await
        .check("revoke");
    for device in [&alice, &laptop] {
        device
            .wait_until("the name dropped", |_| {
                name_of(device, tablet.device_id()).is_none()
            })
            .await;
    }
    let told = laptop
        .events()
        .iter()
        .any(|e| matches!(e, Event::DeviceNamesChanged));
    assert!(told);
}
