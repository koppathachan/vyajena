//! message-content: per-game settings travel in the profile, fast (no server):
//! the two fields on the wire, and how a stored profile takes a received one.

use client::keystore::MemoryKeyStore;
use client::messaging::{self, Decoded};
use client::store::ProfileRow;

use crate::support::Check;

fn settings(vyrds_on: Option<bool>, pipopipette_off: Option<bool>) -> ProfileRow {
    ProfileRow {
        vyrds_on,
        pipopipette_off,
        ..ProfileRow::default()
    }
}

fn sent_at(row: ProfileRow, ms: i64) -> ProfileRow {
    ProfileRow {
        games_off_at: Some(ms),
        vyrds_on_at: Some(ms),
        pipopipette_off_at: Some(ms),
        ..row
    }
}

fn round_trip(row: &ProfileRow) -> ProfileRow {
    let bytes = messaging::encode_profile(row, crate::support::start_time()).check("encode");
    let Decoded::Profile(decoded) = messaging::decode(&bytes).body else {
        panic!("not a profile");
    };
    decoded
}

// spec: message-content/per-game-settings-travel-in-the-profile
#[test]
fn a_profile_carries_each_setting_once_it_is_set() {
    let both = round_trip(&settings(Some(true), Some(true)));
    assert_eq!(both.vyrds_on, Some(true));
    assert_eq!(both.pipopipette_off, Some(true));

    let turned_off = round_trip(&settings(Some(false), Some(false)));
    assert_eq!(turned_off.vyrds_on, Some(false));
    assert_eq!(turned_off.pipopipette_off, Some(false));

    let never_set = round_trip(&ProfileRow {
        display_name: Some("Alice".into()),
        ..ProfileRow::default()
    });
    assert_eq!(never_set.vyrds_on, None);
    assert_eq!(never_set.pipopipette_off, None);
    assert_eq!(never_set.games_off, None);
}

// spec: message-content/per-game-settings-travel-in-the-profile
#[test]
fn an_older_clients_edit_keeps_the_settings() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let now = crate::support::start_time();
    store
        .set_profile(
            "alice@s",
            &sent_at(settings(Some(true), Some(true)), 2_000),
            now,
        )
        .check("alice turns Vyrds on and Pipopipette off");

    let name_only = ProfileRow {
        display_name: Some("Alice B".into()),
        ..ProfileRow::default()
    };
    store
        .set_profile("alice@s", &sent_at(name_only, 3_000), now)
        .check("her old laptop changes the name");

    let stored = store.profile("alice@s").check("read").check("a profile");
    assert_eq!(stored.display_name.as_deref(), Some("Alice B"));
    assert_eq!(stored.vyrds_on, Some(true));
    assert_eq!(stored.pipopipette_off, Some(true));
}

// spec: message-content/per-game-settings-travel-in-the-profile
#[test]
fn the_newest_value_of_each_setting_wins_on_its_own() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let now = crate::support::start_time();
    let read = || {
        let row = store.profile("alice@s").check("read").check("a profile");
        (row.vyrds_on, row.pipopipette_off)
    };
    store
        .set_profile("alice@s", &sent_at(settings(Some(true), None), 2_000), now)
        .check("Vyrds on from her phone");
    assert_eq!(read(), (Some(true), None));

    store
        .set_profile(
            "alice@s",
            &sent_at(settings(Some(false), Some(true)), 1_000),
            now,
        )
        .check("an older profile from her tablet");
    assert_eq!(
        read(),
        (Some(true), Some(true)),
        "the older Vyrds value loses; Pipopipette had none and takes it"
    );

    store
        .set_profile("alice@s", &sent_at(settings(Some(false), None), 3_000), now)
        .check("Vyrds off from her tablet, later");
    assert_eq!(read(), (Some(false), Some(true)));

    store
        .set_profile("alice@s", &settings(None, Some(false)), now)
        .check("a local edit, stamped now");
    assert_eq!(read(), (Some(false), Some(false)));
}

// spec: message-content/per-game-settings-travel-in-the-profile
#[test]
fn a_setting_is_recorded_for_its_sender_only() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let now = crate::support::start_time();
    store
        .set_profile("carol@s", &sent_at(settings(Some(true), None), 2_000), now)
        .check("carol turns Vyrds on");

    let carol = store.profile("carol@s").check("read").check("a profile");
    assert_eq!(carol.vyrds_on, Some(true));
    assert!(store.profile("alice@s").check("read").is_none());
}

// spec: message-content/per-game-settings-travel-in-the-profile
#[test]
fn a_stored_profile_goes_out_with_its_settings() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let now = crate::support::start_time();
    store
        .set_profile(
            "alice@s",
            &sent_at(settings(Some(true), Some(true)), 2_000),
            now,
        )
        .check("stored");
    let stored = store.profile("alice@s").check("read").check("a profile");

    let backfilled = round_trip(&stored);
    assert_eq!(backfilled.vyrds_on, Some(true));
    assert_eq!(backfilled.pipopipette_off, Some(true));
}
