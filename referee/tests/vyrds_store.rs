//! game-referee / vyrds-games: the referee's Vyrds device keys, fast.

use referee::{Store, VyrdsDeviceKey};

fn store() -> (tempfile::TempDir, std::path::PathBuf, Store) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("referee.sqlite");
    let store = Store::open(&path).expect("open");
    (dir, path, store)
}

fn key(group: &[u8], user: &str, device: u8, public_key: u8, at: i64) -> VyrdsDeviceKey {
    VyrdsDeviceKey {
        group_id: group.to_vec(),
        user: user.to_owned(),
        device: vec![device; 16],
        public_key: vec![public_key; 32],
        updated_at_ms: at,
    }
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[test]
fn a_device_s_newest_key_replaces_its_earlier_one() {
    let (_dir, _path, store) = store();
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 1, 7, 10))
        .expect("first");
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 2, 8, 11))
        .expect("the tablet");
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 1, 9, 12))
        .expect("again");
    store
        .put_vyrds_device_key(&key(b"other", "bob@chat", 1, 5, 13))
        .expect("another group");

    let keys = store.vyrds_device_keys_in(b"g").expect("list");
    assert_eq!(
        keys,
        [
            key(b"g", "bob@chat", 1, 9, 12),
            key(b"g", "bob@chat", 2, 8, 11)
        ]
    );
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[test]
fn a_departed_device_and_a_dropped_group_are_forgotten() {
    let (_dir, _path, store) = store();
    for (group, device) in [(&b"g"[..], 1), (b"g", 2), (b"other", 1)] {
        store
            .put_vyrds_device_key(&key(group, "bob@chat", device, 7, 1))
            .expect("put");
    }
    store
        .delete_vyrds_device_key(b"g", "bob@chat", &[1; 16])
        .expect("delete");
    assert_eq!(
        store.vyrds_device_keys_in(b"g").expect("list"),
        [key(b"g", "bob@chat", 2, 7, 1)]
    );
    store.forget_vyrds_group(b"g").expect("forget");
    assert!(store.vyrds_device_keys_in(b"g").expect("list").is_empty());
    assert_eq!(store.vyrds_device_keys_in(b"other").expect("list").len(), 1);
}

// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn device_keys_live_in_the_private_file_and_survive_a_restart_unprinted() {
    let (_dir, path, store) = store();
    use std::os::unix::fs::PermissionsExt as _;
    store
        .put_vyrds_device_key(&key(b"g", "bob@chat", 1, 7, 1))
        .expect("put");
    let mode = std::fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    drop(store);

    let keys = Store::open(&path)
        .expect("reopen")
        .vyrds_device_keys_in(b"g")
        .expect("list");
    assert_eq!(keys, [key(b"g", "bob@chat", 1, 7, 1)]);
    let text = format!("{keys:?}");
    assert!(!text.contains("7, 7"), "a key was printed: {text}");
    assert!(!text.contains("bob"), "a user was printed: {text}");
}
