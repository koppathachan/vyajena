//! wire-transport: Protocol version negotiation; Size limits (what
//! `Devices.GetServerInfo` advertises).

use crate::support::Check;
use crate::support::harness::TestServer;
use crate::support::pb;
use protocol::wire_transport::{
    MAX_APPLICATION_CIPHERTEXT_BYTES, MAX_HANDSHAKE_ENVELOPE_BYTES, SUPPORTED_PROTOCOL_VERSIONS,
};

// spec: wire-transport/protocol-version-negotiation
#[tokio::test]
async fn server_info_lists_id_versions_limits_and_external_sender() {
    let server = TestServer::start().await;
    let conn = server.connect().await;
    // No session token needed.
    let info = conn
        .devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server_info");
    assert_eq!(info.server_id, "chat");
    assert_eq!(
        info.supported_protocol_versions,
        SUPPORTED_PROTOCOL_VERSIONS.to_vec()
    );
    let sender = info.external_sender.check("external_sender");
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
}

// spec: wire-transport/size-limits
#[tokio::test]
async fn server_info_advertises_both_size_limits() {
    let server = TestServer::start().await;
    let conn = server.connect().await;
    let limits = conn
        .devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server_info")
        .limits
        .check("limits");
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

// spec: la-pipopipette/board-size-and-player-count-bounds
#[tokio::test]
async fn server_info_advertises_the_configured_game_board_cap() {
    // The operator sets a smaller board cap; GetServerInfo advertises it as-is
    // (within the hard bounds), and a value above the ceiling is clamped down.
    let extra = "[limits]\nmax_game_box_rows = 6\nmax_game_box_cols = 99\n";
    let server =
        TestServer::start_with_blobs_and_config(crate::support::harness::Blobs::Off, extra).await;
    let conn = server.connect().await;
    let limits = conn
        .devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server_info")
        .limits
        .check("limits");
    assert_eq!(limits.max_game_box_rows, 6);
    assert_eq!(limits.max_game_box_cols, protocol::games::MAX_BOX_SIDE);
}

// spec: wire-transport/size-limits
#[tokio::test]
async fn server_info_advertises_the_configured_video_blob_cap() {
    // The operator raises max_video_blob_bytes; GetServerInfo advertises the new
    // value (video-messages: Config-driven limit, "Operator raises the limit").
    let cap = protocol::video::DEFAULT_MAX_VIDEO_BYTES as u64 + 1_000_000;
    let extra = format!("[limits]\n{} = {cap}\n", protocol::video::CONFIG_KEY);
    let server =
        TestServer::start_with_blobs_and_config(crate::support::harness::Blobs::Off, &extra).await;
    let conn = server.connect().await;
    let limits = conn
        .devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server_info")
        .limits
        .check("limits");
    assert_eq!(limits.max_video_blob_bytes, cap);
}

// spec: video-messages/config-driven-limit
#[tokio::test]
async fn a_config_above_the_ceiling_is_advertised_clamped() {
    // "Config beyond the ceiling": the server clamps to MAX_VIDEO_BYTES and
    // advertises the clamped value, rather than refusing to start.
    let extra = format!(
        "[limits]\n{} = {}\n",
        protocol::video::CONFIG_KEY,
        protocol::video::MAX_VIDEO_BYTES as u64 + 10_000_000
    );
    let server =
        TestServer::start_with_blobs_and_config(crate::support::harness::Blobs::Off, &extra).await;
    let conn = server.connect().await;
    let limits = conn
        .devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server_info")
        .limits
        .check("limits");
    assert_eq!(
        limits.max_video_blob_bytes,
        protocol::video::MAX_VIDEO_BYTES as u64
    );
}

// spec: wire-transport/protocol-version-negotiation
#[tokio::test]
async fn server_info_app_versions_empty_when_unset() {
    // "No advisory configured": with no [app] table GetServerInfo advertises
    // both app-version fields as the empty string, which the client reads as
    // "no nudge".
    let server = TestServer::start().await;
    let conn = server.connect().await;
    let info = conn
        .devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server_info");
    assert_eq!(info.latest_app_version, "");
    assert_eq!(info.min_app_version, "");
}

// spec: wire-transport/protocol-version-negotiation
#[tokio::test]
async fn server_info_advertises_the_configured_app_versions() {
    // "App versions advertised": the operator sets latest/min in [app] and
    // GetServerInfo carries them verbatim.
    let extra = "[app]\nlatest_version = \"1.6.0\"\nmin_version = \"1.4.0\"\n";
    let server =
        TestServer::start_with_blobs_and_config(crate::support::harness::Blobs::Off, extra).await;
    let conn = server.connect().await;
    let info = conn
        .devices()
        .get_server_info(pb::GetServerInfoRequest {})
        .await
        .check("GetServerInfo")
        .into_inner()
        .server_info
        .check("server_info");
    assert_eq!(info.latest_app_version, "1.6.0");
    assert_eq!(info.min_app_version, "1.4.0");
}
