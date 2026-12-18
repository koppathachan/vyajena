use protocol::device_history_sync::{
    HistoryTarget, MAX_CHUNK_BYTES, MAX_RECENT_WINDOW, REQUEST_ID_LEN, history_target,
};

// spec: device-history-sync/a-joining-device-requests-and-merges-history
#[test]
fn request_id_is_sixteen_bytes() {
    assert_eq!(REQUEST_ID_LEN, 16);
}

// spec: device-history-sync/an-online-source-device-serves-a-bounded-e2ee-bundle
#[test]
fn a_recent_only_request_has_a_positive_cap() {
    // 0 means full history, uncapped; a positive limit is clamped to this.
    const { assert!(MAX_RECENT_WINDOW > 0) };
}

// spec: device-history-sync/an-online-source-device-serves-a-bounded-e2ee-bundle
#[test]
fn a_bundle_chunk_fits_one_grpc_frame() {
    // One stream frame carries a chunk within gRPC's default 4 MB message size,
    // with room for the rest of the frame.
    const { assert!(MAX_CHUNK_BYTES < 4 * 1024 * 1024) };
    assert_eq!(MAX_CHUNK_BYTES, 256 * 1024);
}

// spec: device-history-sync/channel-posts-travel-in-the-channels-group-backfill
#[test]
fn a_backfilled_message_is_filed_by_its_channel_id() {
    let id = [7u8; 16];
    assert_eq!(history_target(&[], true), Some(HistoryTarget::Group));
    assert_eq!(history_target(&[], false), Some(HistoryTarget::Group));
    assert_eq!(history_target(&id, true), Some(HistoryTarget::Channel(id)));
}

// spec: device-history-sync/channel-posts-travel-in-the-channels-group-backfill
#[test]
fn a_malformed_or_misplaced_channel_id_is_skipped() {
    assert_eq!(history_target(&[7u8; 15], true), None);
    assert_eq!(history_target(&[7u8; 17], true), None);
    assert_eq!(history_target(&[7u8; 16], false), None);
}
