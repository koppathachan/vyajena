use protocol::device_history_sync::{
    DEFAULT_RECENT_WINDOW, MAX_CHUNK_BYTES, MAX_RECENT_WINDOW, REQUEST_ID_LEN,
};

// spec: device-history-sync/a-joining-device-requests-and-merges-history
#[test]
fn request_id_is_sixteen_bytes() {
    assert_eq!(REQUEST_ID_LEN, 16);
}

// spec: app-ui/link-time-history-choice
#[test]
fn recent_window_bounds_are_sane() {
    // 0 means full history; a positive bound is the recent window.
    const { assert!(MAX_RECENT_WINDOW > 0) };
    // The safe default used when the user does not choose is recent-only and no
    // larger than the hard cap.
    const { assert!(DEFAULT_RECENT_WINDOW > 0) };
    const { assert!(DEFAULT_RECENT_WINDOW <= MAX_RECENT_WINDOW) };
}

// spec: device-history-sync/an-online-source-device-serves-a-bounded-e2ee-bundle
#[test]
fn a_bundle_chunk_fits_one_grpc_frame() {
    // One stream frame carries a chunk within gRPC's default 4 MB message size,
    // with room for the rest of the frame.
    const { assert!(MAX_CHUNK_BYTES < 4 * 1024 * 1024) };
    assert_eq!(MAX_CHUNK_BYTES, 256 * 1024);
}
