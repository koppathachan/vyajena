//! The restore guarantee for a purged blob (change `delete-wipes-local-media`,
//! blob-store: Delete a blob): restoring a database snapshot taken before a
//! delete does not resurrect the purged blob. Image blobs are never in a
//! snapshot (server-deployment: Database snapshot), so a restore brings back at most the
//! `blobs` metadata row — never the bytes — and `DownloadBlob` answers
//! `NOT_FOUND`, because it needs both the row and the bytes behind it.

use crate::support::Check;
use crate::support::clients::TestDevice;
use crate::support::harness::{Blobs, TestServer, authed};
use crate::support::messaging::{GROUP_ID, World, world_on};
use crate::support::pb;
use rusqlite::params;
use tonic::Code;

fn blob_id(n: u8) -> Vec<u8> {
    vec![n; 16]
}

fn ciphertext(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

async fn filesystem() -> World {
    world_on(TestServer::start_with_blobs(Blobs::Filesystem).await).await
}

async fn upload(w: &World, who: &TestDevice, id: &[u8], bytes: &[u8]) {
    w.conn
        .blobs()
        .upload_blob(authed(
            who.token(),
            pb::UploadBlobRequest {
                group_id: GROUP_ID.to_vec(),
                blob_id: id.to_vec(),
                ciphertext: bytes.to_vec(),
            },
        ))
        .await
        .check("UploadBlob");
}

async fn download(w: &World, who: &TestDevice, id: &[u8]) -> Result<Vec<u8>, tonic::Status> {
    w.conn
        .blobs()
        .download_blob(authed(
            who.token(),
            pb::DownloadBlobRequest {
                group_id: GROUP_ID.to_vec(),
                blob_id: id.to_vec(),
            },
        ))
        .await
        .map(|response| response.into_inner().ciphertext)
}

async fn delete(w: &World, who: &TestDevice, id: &[u8]) {
    w.conn
        .blobs()
        .delete_blob(authed(
            who.token(),
            pb::DeleteBlobRequest {
                group_id: GROUP_ID.to_vec(),
                blob_id: id.to_vec(),
            },
        ))
        .await
        .check("DeleteBlob");
}

/// The seven columns of a `blobs` row, enough to reinsert it as a snapshot
/// restore of the database would.
type BlobRow = (Vec<u8>, Vec<u8>, Vec<u8>, i64, Vec<u8>, i64, i64);

// spec: blob-store/delete-a-blob
#[tokio::test]
async fn restoring_a_pre_delete_snapshot_does_not_resurrect_a_purged_blob() {
    let w = filesystem().await;
    upload(&w, &w.laptop, &blob_id(1), &ciphertext(1000)).await;
    download(&w, &w.laptop, &blob_id(1))
        .await
        .check("downloadable before the delete");

    // A snapshot is taken: the database carries the blob's metadata row;
    // image blobs are not copied, so the snapshot holds no bytes.
    let snapshot_row: BlobRow = w
        .server
        .query(|conn| {
            conn.query_row(
                "SELECT blob_id, group_id, uploader_device_id, size, sha256, uploaded_at, \
                 expires_at FROM blobs WHERE blob_id = ?1",
                [blob_id(1)],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
        })
        .await;

    // The admin purges the blob: both the file and the row go.
    delete(&w, &w.admin, &blob_id(1)).await;
    assert_eq!(
        download(&w, &w.laptop, &blob_id(1))
            .await
            .err()
            .map(|s| s.code()),
        Some(Code::NotFound),
        "gone right after the purge"
    );

    // Restore the pre-delete snapshot: the database comes back, so its `blobs`
    // row returns — but no blob files are restored (they were never copied).
    w.server
        .query(move |conn| {
            conn.execute(
                "INSERT INTO blobs (blob_id, group_id, uploader_device_id, size, sha256, \
                 uploaded_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    snapshot_row.0,
                    snapshot_row.1,
                    snapshot_row.2,
                    snapshot_row.3,
                    snapshot_row.4,
                    snapshot_row.5,
                    snapshot_row.6,
                ],
            )
        })
        .await;

    // The restored row has no bytes behind it, so the blob stays NOT_FOUND:
    // the restore did not bring it back.
    assert_eq!(
        download(&w, &w.laptop, &blob_id(1))
            .await
            .err()
            .map(|s| s.code()),
        Some(Code::NotFound),
        "a restored metadata row does not resurrect the purged blob"
    );
}
