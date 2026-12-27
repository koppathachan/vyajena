//! game-referee / game-push: the referee's push store (design D14), fast.

use referee::{PushRegistration, RefereeKeyRow, Store};

fn store() -> (tempfile::TempDir, std::path::PathBuf, Store) {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("referee.sqlite");
    let store = Store::open(&path).expect("open");
    (dir, path, store)
}

fn reg(group: &[u8], user: &str, device: u8, kid: u8) -> PushRegistration {
    PushRegistration {
        group_id: group.to_vec(),
        user: user.to_owned(),
        device: vec![device; 16],
        platform: 2,
        token: format!("token-{user}-{device}"),
        app_id: "com.example.app".into(),
        kid: vec![kid; 8],
        key: vec![9; 32],
        updated_at_ms: 1,
    }
}

// spec: game-referee/referee-keeps-push-registrations-private
#[test]
fn the_push_store_is_private_and_debug_prints_no_secret() {
    let (_dir, path, store) = store();
    use std::os::unix::fs::PermissionsExt as _;
    let mode = std::fs::metadata(&path).expect("meta").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    store
        .put_registration(&reg(b"g", "bob@chat", 1, 1))
        .expect("put");
    let text = format!("{:?}", store.registrations_in(b"g").expect("list"));
    assert!(!text.contains("token-"));
    let key = RefereeKeyRow {
        key_id: vec![1; 8],
        public_key: vec![2; 32],
        private_key: vec![3; 32],
        created_at_ms: 0,
        retired_at_ms: None,
    };
    assert!(!format!("{key:?}").contains("3, 3"));
}

// spec: game-push/the-referee-forgets-departed-devices
#[test]
fn registrations_are_forgotten_by_device_kid_and_group() {
    let (_dir, _path, store) = store();
    store
        .put_registration(&reg(b"g1", "bob@chat", 1, 1))
        .expect("put");
    store
        .put_registration(&reg(b"g1", "bob@chat", 2, 2))
        .expect("put");
    store
        .put_registration(&reg(b"g2", "bob@chat", 1, 1))
        .expect("put");
    store
        .delete_registration(b"g1", "bob@chat", &[2; 16])
        .expect("delete");
    assert_eq!(store.registrations_in(b"g1").expect("list").len(), 1);
    // TOKEN_INVALID: every registration of that key id goes.
    store.delete_registrations_by_kid(&[1; 8]).expect("by kid");
    assert!(store.registrations_in(b"g1").expect("list").is_empty());
    assert!(store.registrations_in(b"g2").expect("list").is_empty());
    // A group that stops naming the referee is forgotten whole.
    store
        .put_registration(&reg(b"g3", "carol@chat", 3, 3))
        .expect("put");
    store
        .set_push_mute(b"g3", "carol@chat", true)
        .expect("mute");
    store.set_push_hello(b"g3", &[1; 8], b"m").expect("hello");
    store.forget_push_group(b"g3").expect("forget");
    assert!(store.registrations_in(b"g3").expect("list").is_empty());
    assert!(!store.push_muted(b"g3", "carol@chat").expect("muted"));
    assert_eq!(store.push_hello(b"g3").expect("hello"), None);
}

// spec: game-push/each-user-chooses-every-move-or-my-turn
#[test]
fn the_newest_setting_wins_per_user() {
    let (_dir, _path, store) = store();
    store.merge_push_setting("bob@chat", 2, 200).expect("merge");
    store.merge_push_setting("bob@chat", 1, 100).expect("older");
    assert_eq!(store.push_setting("bob@chat").expect("read"), Some(2));
    store.merge_push_setting("bob@chat", 1, 300).expect("newer");
    assert_eq!(store.push_setting("bob@chat").expect("read"), Some(1));
}

// spec: game-push/the-referee-announces-its-push-key
#[test]
fn a_replaced_key_is_kept_for_the_grace_period_and_other_groups_keep_theirs() {
    let (_dir, _path, store) = store();
    let key = |id: u8, at: i64| RefereeKeyRow {
        key_id: vec![id; 8],
        public_key: vec![id; 32],
        private_key: vec![id; 32],
        created_at_ms: at,
        retired_at_ms: None,
    };
    let announce = |group: &[u8], id: u8, at: i64| {
        store.add_referee_key(&key(id, at)).expect("a key");
        store
            .set_push_hello(group, &[id; 8], b"members")
            .expect("its hello");
        store.retire_unused_referee_keys(at, 1000).expect("retire");
    };
    let retired = |id: u8| {
        store
            .referee_key(&[id; 8])
            .expect("read")
            .map(|key| key.retired_at_ms)
    };
    announce(b"a", 1, 0);
    announce(b"b", 2, 5);
    announce(b"a", 3, 10);
    assert_eq!(retired(1), Some(Some(10)), "kept, but no group's key now");
    assert_eq!(retired(2), Some(None), "the other group keeps its key");
    assert_eq!(retired(3), Some(None));
    announce(b"b", 4, 1010);
    assert!(retired(1).is_some(), "still in its grace period");
    announce(b"b", 5, 1011);
    assert_eq!(retired(1), None, "gone after it");
    assert_eq!(retired(2), Some(Some(1010)));
}
