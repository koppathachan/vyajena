use std::time::{Duration, Instant};

use protocol::read_state_sync::{
    MAX_MARKS_PER_UPDATE, PUSH_DELAY, merge_mark, push_due, request_transcript, update_transcript,
};

// spec: read-state-sync/read-state-converges-across-a-users-devices-zero-knowledge-to-the-server
#[test]
fn a_push_waits_for_the_delay_and_no_longer() {
    let first = Instant::now();
    assert!(!push_due(first, first));
    assert!(!push_due(
        first,
        first + PUSH_DELAY - Duration::from_millis(1)
    ));
    assert!(push_due(first, first + PUSH_DELAY));
    assert!(push_due(first, first + PUSH_DELAY * 3));
    assert!(PUSH_DELAY <= Duration::from_secs(2));
}

// spec: read-state-sync/read-state-converges-across-a-users-devices-zero-knowledge-to-the-server
#[test]
fn a_full_update_fits_one_grpc_frame() {
    // group id 32 + channel id 16 + seq 10 + framing: well under 128 bytes each.
    const { assert!(MAX_MARKS_PER_UPDATE * 128 < 4 * 1024 * 1024) };
}

// spec: read-state-sync/read-state-merges-monotonically-and-idempotently
#[test]
fn an_older_mark_does_not_regress() {
    assert_eq!(merge_mark(50, 40), None);
    assert_eq!(merge_mark(50, 50), None);
    assert_eq!(merge_mark(50, 0), None);
}

// spec: read-state-sync/read-state-merges-monotonically-and-idempotently
#[test]
fn concurrent_reads_converge_to_the_furthest() {
    // Phone read to 60, tablet to 55: each applies the other's mark.
    let phone = merge_mark(60, 55).unwrap_or(60);
    let tablet = merge_mark(55, 60).unwrap_or(55);
    assert_eq!((phone, tablet), (60, 60));
    // Re-delivery is a no-op.
    assert_eq!(merge_mark(tablet, 60), None);
}

// spec: read-state-sync/read-state-converges-across-a-users-devices-zero-knowledge-to-the-server
#[test]
fn transcripts_bind_every_field_without_collisions() {
    assert_ne!(
        update_transcript(b"ab", b"c", b"k"),
        update_transcript(b"a", b"bc", b"k")
    );
    assert_ne!(
        update_transcript(b"a", b"b", b"k1"),
        update_transcript(b"a", b"b", b"k2")
    );
    assert_ne!(request_transcript(b"k"), update_transcript(b"", b"", b"k"));
}

// spec: read-state-sync/device-names-stay-between-a-user-s-own-devices
#[test]
fn a_device_name_holds_at_most_64_bytes() {
    assert_eq!(protocol::read_state_sync::MAX_DEVICE_NAME_BYTES, 64);
}
