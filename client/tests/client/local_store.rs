//! client-runtime: Local message store, and the store side of Send status and
//! identity pinning.

use std::time::Duration;

use crate::support::Check;
use client::keystore::{KeyName, KeyStore, MemoryKeyStore};
use client::store::{
    IncomingMessage, InsertOutcome, OutgoingMessage, PinOutcome, SCHEMA_VERSION, Store, StoreError,
};
use client::{MessageId, SendStatus};

const ALICE: &str = "alice@chat";
const BOB: &str = "bob@chat";
const ALICE_LAPTOP: [u8; 16] = [0xA1; 16];
const BOB_PHONE: [u8; 16] = [0xB0; 16];

fn hi(msg_id: u8) -> OutgoingMessage<'static> {
    OutgoingMessage {
        msg_id: [msg_id; 16],
        sender_user: ALICE,
        sender_device: ALICE_LAPTOP,
        content: b"encoded Content: hi",
        created_at: crate::support::start_time(),
    }
}

fn from_bob(server_seq: u64, msg_id: u8, content: &'static [u8]) -> IncomingMessage<'static> {
    IncomingMessage {
        server_seq,
        msg_id: [msg_id; 16],
        sender_user: BOB,
        sender_device: BOB_PHONE,
        content,
        accepted_at: crate::support::start_time() + Duration::from_secs(server_seq),
        received_at: crate::support::start_time() + Duration::from_secs(100 + server_seq),
        mentions_me: false,
    }
}

// spec: client-runtime/local-message-store
#[test]
fn own_message_survives_a_crash() {
    // Alice sends "hi" and her laptop crashes before Accepted arrives.
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let id = {
        let store = crate::support::open_store(dir.path(), &keys);
        let id = store.insert_outgoing(&hi(1)).check("store before sending");
        store
            .record_sent(id, 4, b"ciphertext of hi")
            .check("record the envelope");
        id
        // crash: the store is dropped without Accepted
    };

    let store = crate::support::open_store(dir.path(), &keys);
    let history = store.history(10).check("history");
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].content, b"encoded Content: hi");
    assert_eq!(history[0].status, Some(SendStatus::Sending));
    // The core resends it with the same msg_id and the same bytes.
    let in_flight = store.outgoing_in_flight().check("in flight");
    assert_eq!(in_flight.len(), 1);
    assert_eq!(in_flight[0].id, id);
    assert_eq!(in_flight[0].msg_id, [1; 16]);
    assert_eq!(in_flight[0].sent_epoch, Some(4));
    assert_eq!(
        in_flight[0].ciphertext.as_deref(),
        Some(&b"ciphertext of hi"[..])
    );

    store
        .mark_accepted(
            id,
            42,
            crate::support::start_time() + Duration::from_secs(5),
        )
        .check("accepted");
    let message = store.message(id).check("read").check("message");
    assert_eq!(message.status, Some(SendStatus::Accepted));
    assert_eq!(message.server_seq, Some(42));
    assert_eq!(message.ciphertext, None, "in-flight bytes dropped");
    assert!(store.outgoing_in_flight().check("in flight").is_empty());
}

// spec: client-runtime/local-message-store
#[test]
fn crash_before_ack_shows_the_message_once() {
    // Bob's core stores a message, crashes before acking, and the server
    // redelivers it.
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let first = {
        let store = crate::support::open_store(dir.path(), &keys);
        store
            .insert_incoming(&from_bob(7, 9, b"encoded Content: hello"))
            .check("store before ack")
    };
    let InsertOutcome::Inserted(id) = first else {
        panic!("first delivery not inserted: {first:?}");
    };

    let store = crate::support::open_store(dir.path(), &keys);
    let again = store
        .insert_incoming(&from_bob(7, 9, b"encoded Content: hello"))
        .check("redelivery");
    assert_eq!(again, InsertOutcome::Duplicate(id));
    assert_eq!(store.history(10).check("history").len(), 1);
    assert_eq!(store.highest_message_seq().check("highest"), Some(7));

    let message = store.message(id).check("read").check("message");
    assert!(!message.outgoing);
    assert_eq!(message.status, None);
    assert_eq!(message.sender_user, BOB);
    assert_eq!(message.sender_device, BOB_PHONE);
    assert_eq!(
        message.accepted_at,
        Some(crate::support::start_time() + Duration::from_secs(7))
    );
}

// spec: client-runtime/local-message-store
#[test]
fn history_is_in_server_order_with_unaccepted_own_messages_last() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);

    // Received out of local insertion order (catch-up merges), own messages
    // interleaved.
    store.insert_incoming(&from_bob(3, 3, b"three")).check("3");
    let own_accepted = store.insert_outgoing(&hi(10)).check("own");
    store.insert_incoming(&from_bob(1, 1, b"one")).check("1");
    let own_sending = store.insert_outgoing(&hi(11)).check("own");
    store
        .mark_accepted(own_accepted, 2, crate::support::start_time())
        .check("accepted at 2");

    let history = store.history(10).check("history");
    let order: Vec<Option<u64>> = history.iter().map(|m| m.server_seq).collect();
    assert_eq!(order, [Some(1), Some(2), Some(3), None]);
    assert_eq!(history[3].id, own_sending);

    // A limit keeps the newest.
    let newest = store.history(2).check("history");
    let order: Vec<Option<u64>> = newest.iter().map(|m| m.server_seq).collect();
    assert_eq!(order, [Some(3), None]);
}

// spec: client-runtime/send-status
#[test]
fn rejected_own_message_is_failed_with_its_reason() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);
    let id = store.insert_outgoing(&hi(1)).check("own");
    assert_eq!(
        store.message(id).check("read").check("message").status,
        Some(SendStatus::Sending)
    );
    store.mark_failed(id, "too large").check("failed");
    let message = store.message(id).check("read").check("message");
    assert_eq!(
        message.status,
        Some(SendStatus::Failed {
            reason: "too large".into()
        })
    );
    assert!(store.outgoing_in_flight().check("in flight").is_empty());

    // Only an own message that is still sending changes status.
    assert!(matches!(
        store.mark_accepted(id, 5, crate::support::start_time()),
        Err(StoreError::Inconsistent(_))
    ));
    let received = match store
        .insert_incoming(&from_bob(1, 1, b"x"))
        .check("incoming")
    {
        InsertOutcome::Inserted(id) => id,
        other => panic!("{other:?}"),
    };
    assert!(store.mark_failed(received, "nope").is_err());
    assert!(store.mark_failed(MessageId(999), "nope").is_err());
}

// spec: client-runtime/local-message-store
#[test]
fn own_msg_ids_are_unique_per_device() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);
    store.insert_outgoing(&hi(1)).check("first");
    assert!(store.insert_outgoing(&hi(1)).is_err(), "same msg_id twice");
    // Another device may use the same msg_id.
    let outcome = store.insert_incoming(&from_bob(1, 1, b"x")).check("bob");
    assert!(matches!(outcome, InsertOutcome::Inserted(_)));
}

// spec: key-directory/clients-verify-the-identity-chain
#[test]
fn identity_keys_are_pinned_on_first_sight() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let t0 = crate::support::start_time();
    let t1 = t0 + Duration::from_secs(60);
    {
        let store = crate::support::open_store(dir.path(), &keys);
        assert_eq!(store.pinned_identity_key(BOB).check("none yet"), None);
        assert_eq!(
            store.pin_identity_key(BOB, &[1; 32], t0).check("pin"),
            PinOutcome::Pinned
        );
    }
    // Pins survive a restart.
    let store = crate::support::open_store(dir.path(), &keys);
    assert_eq!(
        store.pin_identity_key(BOB, &[1; 32], t1).check("same"),
        PinOutcome::Matches
    );

    // A different key for Bob: changed, kept pending, the pinned key stays.
    assert_eq!(
        store.pin_identity_key(BOB, &[2; 32], t1).check("other"),
        PinOutcome::Changed
    );
    let pinned = store.pinned_identity_key(BOB).check("read").check("pinned");
    assert_eq!(pinned.key, [1; 32]);
    assert_eq!(pinned.pinned_at, t0);
    assert_eq!(pinned.pending.as_deref(), Some(&[2u8; 32][..]));
    // Still changed until the user accepts it.
    assert_eq!(
        store.pin_identity_key(BOB, &[2; 32], t1).check("again"),
        PinOutcome::Changed
    );

    // Accepting a key the user was not shown does nothing.
    assert!(
        !store
            .accept_identity_key(BOB, &[3; 32], t1)
            .check("accept other")
    );
    assert!(
        !store
            .accept_identity_key(ALICE, &[2; 32], t1)
            .check("accept unknown")
    );
    assert!(store.accept_identity_key(BOB, &[2; 32], t1).check("accept"));
    let pinned = store.pinned_identity_key(BOB).check("read").check("pinned");
    assert_eq!(pinned.key, [2; 32]);
    assert_eq!(pinned.pinned_at, t1);
    assert_eq!(pinned.pending, None);
    assert_eq!(
        store
            .pin_identity_key(BOB, &[2; 32], t1)
            .check("now matches"),
        PinOutcome::Matches
    );
}

// spec: client-runtime/local-message-store
#[test]
fn transaction_commits_together_or_not_at_all() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);

    let failed: Result<(), StoreError> = store.transaction(|| {
        store.insert_incoming(&from_bob(1, 1, b"one"))?;
        store.pin_identity_key(BOB, &[1; 32], crate::support::start_time())?;
        Err(StoreError::Inconsistent("processing failed".into()))
    });
    assert!(failed.is_err());
    assert!(store.history(10).check("history").is_empty());
    assert_eq!(store.pinned_identity_key(BOB).check("pin"), None);

    store
        .transaction(|| {
            store.insert_incoming(&from_bob(1, 1, b"one"))?;
            store.pin_identity_key(BOB, &[1; 32], crate::support::start_time())?;
            Ok::<_, StoreError>(())
        })
        .check("transaction");
    assert_eq!(store.history(10).check("history").len(), 1);
    assert!(store.pinned_identity_key(BOB).check("pin").is_some());
}

// spec: client-runtime/local-message-store
#[cfg(unix)]
#[test]
fn the_database_is_private_to_the_user() {
    use std::os::unix::fs::PermissionsExt;

    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let _store = crate::support::open_store(dir.path(), &keys);
    let mode = std::fs::metadata(dir.path().join("local.sqlite"))
        .check("database file")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

// spec: client-runtime/local-message-store
#[test]
fn a_database_from_a_newer_version_is_refused() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let path = dir.path().join("local.sqlite");
    drop(crate::support::open_store(dir.path(), &keys));
    let conn = rusqlite::Connection::open(&path).check("raw open");
    conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .check("bump version");
    drop(conn);
    let error = Store::open(&path, &keys).err().check("open newer");
    assert!(matches!(error, StoreError::NewerSchema { .. }), "{error:?}");
}

// spec: activity-pet/a-stale-overfeed-is-cleared-on-the-feed-cadence-upgrade
#[test]
fn the_feed_cadence_upgrade_clears_a_stale_overfeed() {
    // A heavy pre-upgrade user whose bucket was pinned above the overfeed cap,
    // with an overfeed start stamped days ago. Simulate the pre-upgrade row and
    // roll the schema version back to just before the clearing migration, so
    // reopening the store re-applies it. The clearing migration is
    // 0023_pet_overfeed_clear (the 23rd), so roll back to 22; migrations after
    // it re-run idempotently on reopen.
    const OVERFEED_CLEAR_MIGRATION: i64 = 23;
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let path = dir.path().join("local.sqlite");
    drop(crate::support::open_store(dir.path(), &keys));
    {
        let conn = rusqlite::Connection::open(&path).check("raw open");
        conn.execute(
            "INSERT INTO pet_state (id, fullness, updated_at, overfed_since) \
             VALUES (1, 1.0, 1000, 1000)",
            [],
        )
        .check("seed pinned pet_state");
        conn.pragma_update(None, "user_version", OVERFEED_CLEAR_MIGRATION - 1)
            .check("roll back to before the overfeed-clear migration");
    }
    drop(crate::support::open_store(dir.path(), &keys));
    let conn = rusqlite::Connection::open(&path).check("raw reopen");
    let (overfed_since, fullness): (Option<i64>, f64) = conn
        .query_row(
            "SELECT overfed_since, fullness FROM pet_state WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .check("read pet_state");
    assert_eq!(overfed_since, None, "the stale overfeed start is cleared");
    assert!(
        fullness <= 0.95,
        "fullness is clamped to the overfeed cap, not left pinned above it: {fullness}",
    );
}

// spec: activity-pet/the-pet-is-not-left-hungry-by-the-old-drain
#[test]
fn the_half_life_upgrade_refills_an_emptied_bucket_and_leaves_a_fuller_one() {
    const HALF_LIFE_MIGRATION: i64 = 38;
    for (before, after) in [(0.0, 0.5), (0.7, 0.7)] {
        let dir = crate::support::temp_dir();
        let keys = MemoryKeyStore::new();
        let path = dir.path().join("local.sqlite");
        drop(crate::support::open_store(dir.path(), &keys));
        {
            let conn = rusqlite::Connection::open(&path).check("raw open");
            conn.execute(
                "INSERT INTO pet_state (id, fullness, updated_at) VALUES (1, ?1, 1000)",
                [before],
            )
            .check("seed pet_state");
            conn.pragma_update(None, "user_version", HALF_LIFE_MIGRATION - 1)
                .check("roll back to before the half-life migration");
        }
        drop(crate::support::open_store(dir.path(), &keys));
        let conn = rusqlite::Connection::open(&path).check("raw reopen");
        let fullness: f64 = conn
            .query_row("SELECT fullness FROM pet_state WHERE id = 1", [], |row| {
                row.get(0)
            })
            .check("read pet_state");
        assert!(
            (fullness - after).abs() < 1e-6,
            "{before} became {fullness}"
        );
    }
}

// spec: client-runtime/key-storage
#[test]
fn copied_database_shows_messages_but_not_group_state() {
    // Someone copies Alice's SQLite file but not her key store.
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);
    store.insert_outgoing(&hi(1)).check("own");
    store
        .insert_incoming(&from_bob(1, 2, b"encoded Content: hello alice"))
        .check("received");
    drop(store);

    let copy = crate::support::temp_dir();
    std::fs::copy(
        dir.path().join("local.sqlite"),
        copy.path().join("local.sqlite"),
    )
    .check("copy");
    // They can read the messages ...
    let conn = rusqlite::Connection::open(copy.path().join("local.sqlite")).check("raw open");
    let contents: Vec<Vec<u8>> = conn
        .prepare("SELECT content FROM messages ORDER BY local_id")
        .check("prepare")
        .query_map([], |row| row.get(0))
        .check("query")
        .collect::<Result<_, _>>()
        .check("rows");
    assert_eq!(contents[1], b"encoded Content: hello alice");
    drop(conn);
    // ... but with their own key store the group state does not open.
    let thief_keys = MemoryKeyStore::new();
    let error = Store::open(&copy.path().join("local.sqlite"), &thief_keys)
        .err()
        .check("open without Alice's storage key");
    assert!(error.to_string().contains("another storage key"), "{error}");
    // The storage key never went into the file.
    let storage_key = keys.get(KeyName::StorageKey).check("get").check("key");
    let bytes = crate::support::database_bytes(&dir.path().join("local.sqlite"));
    assert!(!crate::support::contains(&bytes, &storage_key));
}

// spec: client-runtime/local-message-store
#[test]
fn the_database_stays_in_wal_mode() {
    // The store keeps WAL (change `lock-safe-db-reads`: keep WAL, relax only the
    // content-free `-shm` index's iOS protection class, plus `mmap_size = 0` +
    // soft-IOERR retry). `Store::open` fails loud (`StoreError::NotWal`) if the
    // journal is not WAL, and after a write the WAL sidecars are present. (The
    // `-shm` protection-class relax is iOS-only Data Protection and is verified on
    // device, not here.)
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);
    store.insert_outgoing(&hi(1)).check("write");
    assert!(
        dir.path().join("local.sqlite").exists(),
        "the database file exists"
    );
    assert!(
        dir.path().join("local.sqlite-wal").exists(),
        "the WAL sidecar is present (WAL mode kept)"
    );
}

// spec: client-runtime/local-message-store
#[test]
fn a_snapshot_read_does_not_wait_for_an_open_write() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);
    store.insert_incoming(&from_bob(1, 1, b"one")).check("1");

    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (read_tx, read_rx) = std::sync::mpsc::channel::<()>();
    std::thread::scope(|s| {
        // The engine's side: a write transaction that stays open until the
        // UI's read is done (or gives up after 10s, which fails the test).
        let writer = &store;
        s.spawn(move || {
            writer
                .transaction(|| {
                    writer.insert_incoming(&from_bob(2, 2, b"two"))?;
                    held_tx.send(()).check("signal held");
                    let _ = read_rx.recv_timeout(Duration::from_secs(10));
                    Ok::<_, StoreError>(())
                })
                .check("write");
        });
        held_rx.recv().check("write is open");
        let started = std::time::Instant::now();
        let seen = store
            .snapshot_read(|| store.history(10))
            .check("snapshot read");
        let waited = started.elapsed();
        read_tx.send(()).check("read done");
        // It did not wait for the write, and saw only what was committed.
        assert!(waited < Duration::from_secs(5), "waited {waited:?}");
        let order: Vec<Option<u64>> = seen.iter().map(|m| m.server_seq).collect();
        assert_eq!(order, [Some(1)]);
    });

    // Once committed, the next snapshot sees it.
    let after = store
        .snapshot_read(|| store.history(10))
        .check("snapshot after commit");
    assert_eq!(after.len(), 2);
}

// spec: client-runtime/local-message-store
#[test]
fn a_snapshot_read_cannot_write() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);

    let written = store.snapshot_read(|| store.insert_incoming(&from_bob(1, 1, b"one")));
    assert!(written.is_err(), "{written:?}");
    assert!(store.history(10).check("history").is_empty());
}

// spec: client-runtime/local-message-store
#[test]
fn a_transaction_reads_its_own_writes_inside_a_snapshot_scope() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);

    store
        .transaction(|| {
            store.insert_incoming(&from_bob(1, 1, b"one"))?;
            let seen = store.snapshot_read(|| store.history(10))?;
            assert_eq!(seen.len(), 1, "the uncommitted write is visible");
            Ok::<_, StoreError>(())
        })
        .check("transaction");
}

// spec: client-runtime/local-message-store
#[test]
fn history_keeps_unsent_messages_newest_across_a_limit() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);
    for seq in 1..=3 {
        store
            .insert_incoming(&from_bob(seq, u8::try_from(seq).check("seq"), b"m"))
            .check("received");
    }
    let first = store.insert_outgoing(&hi(10)).check("own");
    let second = store.insert_outgoing(&hi(11)).check("own");

    let newest = store.history(3).check("history");
    let order: Vec<Option<u64>> = newest.iter().map(|m| m.server_seq).collect();
    assert_eq!(order, [Some(3), None, None]);
    assert_eq!([newest[1].id, newest[2].id], [first, second]);
    let one = store.history(1).check("history");
    assert_eq!(one[0].id, second);
}

// spec: client-runtime/local-message-store
#[test]
fn the_chat_list_reads_are_indexed() {
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    drop(crate::support::open_store(dir.path(), &keys));
    let conn = rusqlite::Connection::open(dir.path().join("local.sqlite")).check("raw open");
    let plan = |sql: &str| -> String {
        let mut stmt = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .check("explain");
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(3))
            .check("plan")
            .map(|row| row.check("row"))
            .collect::<Vec<_>>();
        rows.join("\n")
    };
    let newest = plan("SELECT max(created_at) FROM messages WHERE chat_id = 1 AND kind = 'chat'");
    assert!(
        newest.contains("COVERING INDEX messages_chat_newest"),
        "{newest}"
    );
    let unread = plan(
        "SELECT count(*) FROM messages WHERE chat_id = 1 AND kind = 'chat' AND outgoing = 0
         AND local_id > 5",
    );
    assert!(
        unread.contains("COVERING INDEX messages_chat_unread"),
        "{unread}"
    );
}

// spec: app-shell/a-new-channel-shows-a-dot
#[test]
fn a_store_that_ran_the_half_life_upgrade_gains_the_seen_channels_and_keeps_its_pet() {
    const HALF_LIFE_MIGRATION: i64 = 38;
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let path = dir.path().join("local.sqlite");
    drop(crate::support::open_store(dir.path(), &keys));
    {
        let conn = rusqlite::Connection::open(&path).check("raw open");
        conn.execute_batch(
            "DROP TABLE channels_seen;
             INSERT INTO pet_state (id, fullness, updated_at) VALUES (1, 0.2, 1000);",
        )
        .check("the store as the half-life upgrade left it, its pet hungry since");
        conn.pragma_update(None, "user_version", HALF_LIFE_MIGRATION)
            .check("at the half-life migration");
    }
    drop(crate::support::open_store(dir.path(), &keys));
    let conn = rusqlite::Connection::open(&path).check("raw reopen");
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .check("read the version");
    assert_eq!(version, SCHEMA_VERSION);
    let seen: i64 = conn
        .query_row("SELECT count(*) FROM channels_seen", [], |row| row.get(0))
        .check("the seen channels table is there");
    assert_eq!(seen, 0);
    let fullness: f64 = conn
        .query_row("SELECT fullness FROM pet_state WHERE id = 1", [], |row| {
            row.get(0)
        })
        .check("read pet_state");
    assert!(
        (fullness - 0.2).abs() < 1e-9,
        "the refill does not run a second time: {fullness}"
    );
}

fn encoded_delete(target: u8) -> Vec<u8> {
    client::messaging::encode_delete(
        &client::messaging::DeleteContent {
            target_user: crate::support::device::user("alice"),
            target_device: ALICE_LAPTOP,
            target_msg_id: [target; 16],
        },
        crate::support::start_time(),
    )
    .check("encode a delete")
}

// spec: message-deletion/a-refused-delete-leaves-no-tombstone
#[test]
fn a_failed_delete_is_hidden_and_its_message_is_unchanged() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let target = store.insert_outgoing(&hi(1)).check("own");
    store
        .mark_accepted(target, 1, crate::support::start_time())
        .check("accepted");
    let content = encoded_delete(1);
    let delete = store
        .insert_outgoing(&OutgoingMessage {
            content: &content,
            ..hi(2)
        })
        .check("queue the delete");
    store.mark_failed(delete, "refused").check("failed");

    let shown = store.history(10).check("history");
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].id, target);
    assert!(!shown[0].deleted);
    // Its local id is not free for the next message: read marks are local ids.
    let next = store.insert_outgoing(&hi(3)).check("next");
    assert!(next.0 > delete.0);
}

// spec: message-deletion/sender-clears-their-own-unsent-message
#[test]
fn the_upgrade_hides_stuck_failed_tombstones_and_nothing_else() {
    const FAILED_TOMBSTONES_MIGRATION: i64 = 51;
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let content = encoded_delete(9);
    let delete = |msg_id| OutgoingMessage {
        content: &content,
        ..hi(msg_id)
    };
    let kept = {
        let store = crate::support::open_store(dir.path(), &keys);
        let accepted = store.insert_outgoing(&hi(1)).check("accepted");
        store
            .mark_accepted(accepted, 1, crate::support::start_time())
            .check("accepted");
        let deleted = store.insert_outgoing(&hi(2)).check("deleted");
        store
            .mark_accepted(deleted, 2, crate::support::start_time())
            .check("accepted");
        store
            .mark_deleted_by_ref(&ALICE_LAPTOP, &[2; 16], false, &content)
            .check("a delivered tombstone");
        let failed = store.insert_outgoing(&hi(3)).check("failed");
        store.mark_failed(failed, "refused").check("failed");
        // A message deleted after it had failed.
        let stuck = store.insert_outgoing(&hi(4)).check("stuck");
        store.mark_failed(stuck, "refused").check("failed");
        store
            .mark_deleted_by_ref(&ALICE_LAPTOP, &[4; 16], false, &content)
            .check("a failed tombstone");
        // A refused delete, which earlier versions left on screen.
        let refused = store.insert_outgoing(&delete(5)).check("refused");
        store.mark_failed(refused, "refused").check("failed");
        let waiting = store.insert_outgoing(&delete(6)).check("waiting");
        [accepted, deleted, failed, waiting]
    };
    {
        let conn = rusqlite::Connection::open(dir.path().join("local.sqlite")).check("raw open");
        conn.execute("UPDATE messages SET hidden = 0", [])
            .check("as an earlier version left them");
        conn.pragma_update(None, "user_version", FAILED_TOMBSTONES_MIGRATION - 1)
            .check("roll back");
    }

    let store = crate::support::open_store(dir.path(), &keys);
    let shown: Vec<MessageId> = store
        .history(10)
        .check("history")
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(shown, kept);
}
