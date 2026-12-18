//! read-state-sync: the server's side of read-state convergence (change
//! `cross-device-read-state`). It relays `ReadStateRequest` to the sender's own
//! other connected devices and `ReadStateUpdate` to one named own device,
//! filling the sender from the authenticated stream, and retains nothing.

use crate::support::link_device;
use crate::support::messaging::{Stream, world};
use crate::support::pb;
use crate::support::pb::client_frame::Frame as In;
use crate::support::pb::server_frame::Frame as Out;

/// Every table's row count, to show the relay stored nothing.
async fn row_counts(server: &crate::support::harness::TestServer) -> Vec<(String, i64)> {
    server
        .query(|db| {
            let tables: Vec<String> = db
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut counts = Vec::new();
            for table in tables {
                let count: i64 =
                    db.query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |row| {
                        row.get(0)
                    })?;
                counts.push((table, count));
            }
            Ok(counts)
        })
        .await
}

// spec: read-state-sync/read-state-converges-across-a-users-devices-zero-knowledge-to-the-server
// spec: read-state-sync/a-device-catches-up-when-it-next-overlaps-with-an-own-device
#[tokio::test]
async fn read_state_frames_reach_only_the_senders_own_devices_and_are_not_kept() {
    let mut w = world().await;
    let tablet = link_device(&w.conn, &w.alice, &w.laptop).await;
    tablet.upload_key_packages(&w.conn, 10).await;
    let mut tablet_stream = Stream::open(&w.conn, &tablet).await;
    tablet_stream.sync().await;
    tablet_stream.forget_presence_updates();
    for stream in [
        &mut w.laptop_stream,
        &mut w.admin_stream,
        &mut w.phone_stream,
    ] {
        stream.sync().await;
        stream.forget_presence_updates();
        stream.forget_join_notices();
    }
    let before = row_counts(&w.server).await;

    // The laptop connects and asks: only Alice's tablet hears it, with the
    // requester filled in by the server (a forged one is overwritten).
    w.laptop_stream
        .send(In::ReadStateRequest(pb::ReadStateRequest {
            recipient_hpke_key: b"laptop-key".to_vec(),
            signature: b"sig".to_vec(),
            requester: Some(w.phone.device_ref()),
        }))
        .await;
    match tablet_stream.next().await {
        Out::ReadStateRequest(req) => {
            assert_eq!(req.recipient_hpke_key, b"laptop-key");
            assert_eq!(req.requester, Some(w.laptop.device_ref()));
        }
        other => panic!("expected a ReadStateRequest, got {other:?}"),
    }

    // The tablet answers the laptop: the sealed bytes reach it unchanged, with
    // the source filled in by the server.
    let sealed = b"opaque sealed read state".to_vec();
    tablet_stream
        .send(In::ReadStateUpdate(pb::ReadStateUpdate {
            recipient: Some(w.laptop.device_ref()),
            sealed: sealed.clone(),
            source: Some(w.phone.device_ref()),
        }))
        .await;
    match w.laptop_stream.next().await {
        Out::ReadStateUpdate(update) => {
            assert_eq!(update.sealed, sealed);
            assert_eq!(update.source, Some(tablet.device_ref()));
        }
        other => panic!("expected a ReadStateUpdate, got {other:?}"),
    }

    // An update addressed to another user's device, or to the sender itself,
    // goes nowhere.
    for recipient in [w.phone.device_ref(), tablet.device_ref()] {
        tablet_stream
            .send(In::ReadStateUpdate(pb::ReadStateUpdate {
                recipient: Some(recipient),
                sealed: sealed.clone(),
                source: None,
            }))
            .await;
    }
    for stream in [
        &mut w.phone_stream,
        &mut w.admin_stream,
        &mut tablet_stream,
        &mut w.laptop_stream,
    ] {
        stream.sync().await;
        stream.assert_quiet().await;
    }

    // Nothing was stored: no table gained or lost a row.
    assert_eq!(row_counts(&w.server).await, before);
}
