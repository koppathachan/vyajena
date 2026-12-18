//! wire-transport: Protocol version negotiation; Size limits (what
//! `Devices.GetServerInfo` advertises). One server with no config and one
//! with every advertised setting configured.

use crate::support::Check;
use crate::support::harness::{Blobs, TestServer};
use crate::support::pb;
use protocol::wire_transport::{
    MAX_APPLICATION_CIPHERTEXT_BYTES, MAX_HANDSHAKE_ENVELOPE_BYTES, SUPPORTED_PROTOCOL_VERSIONS,
};

async fn server_info(server: &TestServer) -> pb::ServerInfo {
    let conn = server.connect().await;
    // No session token needed.
    conn.devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server_info")
}

// spec: wire-transport/protocol-version-negotiation
// spec: wire-transport/size-limits
#[tokio::test]
async fn server_info_lists_id_versions_limits_and_external_sender() {
    let server = TestServer::start().await;
    let info = server_info(&server).await;
    assert_eq!(info.server_id, "chat");
    assert_eq!(
        info.supported_protocol_versions,
        SUPPORTED_PROTOCOL_VERSIONS.to_vec()
    );
    let sender = info.external_sender.clone().check("external_sender");
    assert_eq!(
        sender.signature_public_key,
        server.state.keys.external_sender_public_key().to_vec()
    );
    // The credential is a TLS-serialized MLS Credential.
    let entry = crate::support::clients::external_sender(&sender);
    assert_eq!(
        entry,
        server::membership::external_sender("chat", &server.state.keys)
    );
    // "No advisory configured": both app-version fields are the empty string,
    // which the client reads as "no nudge".
    assert_eq!(info.latest_app_version, "");
    assert_eq!(info.min_app_version, "");
    // "No display name configured".
    assert_eq!(info.display_name, "");

    let limits = info.limits.check("limits");
    assert_eq!(
        limits.max_application_ciphertext_bytes as usize,
        MAX_APPLICATION_CIPHERTEXT_BYTES
    );
    assert_eq!(
        limits.max_handshake_envelope_bytes as usize,
        MAX_HANDSHAKE_ENVELOPE_BYTES
    );
    // video-messages: the configured blob cap, the video default with no config.
    assert_eq!(
        limits.max_video_blob_bytes,
        protocol::video::DEFAULT_MAX_VIDEO_BYTES as u64
    );
    // la-pipopipette: no config means the hard ceiling on each board side.
    assert_eq!(limits.max_game_box_rows, protocol::games::MAX_BOX_SIDE);
    assert_eq!(limits.max_game_box_cols, protocol::games::MAX_BOX_SIDE);
}

// spec: wire-transport/protocol-version-negotiation
// spec: wire-transport/size-limits
// spec: video-messages/config-driven-limit
// spec: la-pipopipette/board-size-and-player-count-bounds
#[tokio::test]
async fn server_info_advertises_the_configured_limits_and_app_versions() {
    // The operator raises the video blob cap, sets a smaller board cap (one
    // side above the ceiling, clamped down) and the app versions; GetServerInfo
    // carries each.
    let video_cap = protocol::video::DEFAULT_MAX_VIDEO_BYTES as u64 + 1_000_000;
    let extra = format!(
        "[limits]\n{} = {video_cap}\nmax_game_box_rows = 6\nmax_game_box_cols = 99\n\
         [app]\nlatest_version = \"1.6.0\"\nmin_version = \"1.4.0\"\n",
        protocol::video::CONFIG_KEY
    );
    let extra = format!("display_name = \"Family\"\n{extra}");
    let server = TestServer::start_with_blobs_and_config(Blobs::Off, &extra).await;
    let info = server_info(&server).await;
    assert_eq!(info.latest_app_version, "1.6.0");
    assert_eq!(info.min_app_version, "1.4.0");
    assert_eq!(info.display_name, "Family");
    let limits = info.limits.check("limits");
    assert_eq!(limits.max_video_blob_bytes, video_cap);
    assert_eq!(limits.max_game_box_rows, 6);
    assert_eq!(limits.max_game_box_cols, protocol::games::MAX_BOX_SIDE);
}
