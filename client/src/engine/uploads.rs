//! Uploading the blob of a queued image or voice message at send time
//! (client-runtime: Blob crypto and send order).
//!
//! An own image message waits in the outbox like text, whether or not the
//! device is connected; its plaintext WebP is in the media cache and its key and
//! blob id are in its stored `Content`. When the outbox reaches it with a
//! connection, it uploads the blob first and sends the envelope only after the
//! Server accepted the blob, so a receiver never sees an `Image` whose blob is
//! missing, however long the message waited.
//!
//! The upload runs in a task of its own, so a slow link does not stall the
//! heartbeats and the stream; the task reports back as
//! [`Command::Uploaded`]. The chat's later messages wait behind the image, as
//! they do behind any message that cannot go out yet.

use std::sync::Arc;
use std::time::{Instant, SystemTime};

use protocol::blob_store::BLOB_TTL;

use super::step::{Upload, UploadEnd, UploadStart, UploadVerdict};
use super::{Command, Engine, EngineError};
use crate::events::MessageId;
use crate::media::{BlobId, BlobKey};
use crate::media::{MediaCache, crypto};
use crate::messaging::{Decoded, decode};
use crate::net::Session;
use crate::pb;
use crate::store::{Store, StoredMessage};

/// What a queued blob holds, for the messages that name it.
#[derive(Debug, Clone, Copy)]
enum Noun {
    Picture,
    VoiceMessage,
    Video,
}

impl Noun {
    fn text(self) -> &'static str {
        match self {
            Self::Picture => "picture",
            Self::VoiceMessage => "voice message",
            Self::Video => "video",
        }
    }
}

/// Whether a status from `UploadBlob` is one a retry can fix.
fn classify(status: &tonic::Status, noun: Noun) -> UploadEnd {
    use tonic::Code::{
        AlreadyExists, DataLoss, FailedPrecondition, InvalidArgument, NotFound, OutOfRange,
        PermissionDenied, ResourceExhausted, Unavailable, Unimplemented,
    };
    match status.code() {
        // Not a member of the group, a blob the server will not take, a server
        // that cannot store it: no retry changes that.
        PermissionDenied | InvalidArgument | AlreadyExists | NotFound | FailedPrecondition
        | OutOfRange | Unimplemented | DataLoss => UploadEnd::Fail {
            reason: format!(
                "the server refused the {} ({})",
                noun.text(),
                status.message()
            ),
        },
        // Unavailable: the server's blob store is off (no `[blob_store]`) or its
        // drive is away. Retry a bounded number of times, then fail, so a server
        // that stores no media surfaces an error instead of hanging forever.
        Unavailable => UploadEnd::Unavailable {
            noun: noun.text().to_owned(),
        },
        // The blob store is full, or too many uploads: may pass, so retry a
        // bounded number of times, then fail with the server's words.
        ResourceExhausted => UploadEnd::Exhausted {
            reason: format!(
                "the server refused the {} ({})",
                noun.text(),
                status.message()
            ),
        },
        // Unauthenticated (the session ran out), a timeout: wait and retry.
        code => UploadEnd::Retry {
            why: format!("{code}: {}", status.message()),
        },
    }
}

/// Encrypts the cached picture or clip and uploads it.
async fn upload(
    store: Arc<Store>,
    cache: MediaCache,
    session: Session,
    group_id: Vec<u8>,
    (blob_id, key, noun, blob_size): (BlobId, BlobKey, Noun, u64),
    now: SystemTime,
) -> UploadEnd {
    let sealed = tokio::task::spawn_blocking(move || {
        let path = cache
            .get_path(&store, &blob_id, now)
            .map_err(|error| UploadEnd::Retry {
                why: error.to_string(),
            })?
            .ok_or_else(|| UploadEnd::Fail {
                reason: format!("the {} is no longer on this device", noun.text()),
            })?;
        let plain = std::fs::read(path).map_err(|error| UploadEnd::Retry {
            why: error.to_string(),
        })?;
        // message-padding: padded to the size fixed in the stored `Content`,
        // so a retry uploads the same bytes.
        crypto::encrypt_to(&key, &blob_id, &plain, blob_size).map_err(|error| UploadEnd::Fail {
            reason: error.to_string(),
        })
    })
    .await;
    let ciphertext = match sealed {
        Ok(Ok(ciphertext)) => ciphertext,
        Ok(Err(outcome)) => return outcome,
        Err(error) => {
            return UploadEnd::Retry {
                why: error.to_string(),
            };
        }
    };
    let request = match session.request(pb::UploadBlobRequest {
        group_id,
        blob_id: blob_id.to_vec(),
        ciphertext,
    }) {
        Ok(request) => request,
        Err(error) => {
            return UploadEnd::Retry {
                why: error.to_string(),
            };
        }
    };
    match session.conn().blobs().upload_blob(request).await {
        Ok(_) => UploadEnd::Done,
        Err(status) => classify(&status, noun),
    }
}

impl Engine {
    /// Starts uploading the blob of the queued image or voice `message`, whose chat is
    /// `group_id`, unless an upload runs or waits to retry. A message waiting
    /// longer than the blob would live fails instead.
    pub(super) fn start_upload(
        &mut self,
        message: &StoredMessage,
        group_id: Vec<u8>,
    ) -> Result<(), EngineError> {
        // Carry the consecutive-UNAVAILABLE count across a retry so the bound
        // counts real server answers, not restarts.
        let unavailable = match self.step.upload_start(message.id, Instant::now()) {
            UploadStart::Busy => return Ok(()),
            UploadStart::Start { unavailable } => unavailable,
        };
        let blob = match decode(&message.content).body {
            Decoded::Image(image) => (
                image.blob_id,
                image.blob_key,
                Noun::Picture,
                image.blob_size,
            ),
            Decoded::Audio(audio) => (
                audio.blob_id,
                audio.blob_key,
                Noun::VoiceMessage,
                audio.blob_size,
            ),
            Decoded::Video(video) => (video.blob_id, video.blob_key, Noun::Video, video.blob_size),
            _ => {
                // Marked pending but carrying no blob: nothing to upload.
                self.store().set_blob_pending(message.id, false)?;
                return Ok(());
            }
        };
        let waited = self
            .now()
            .duration_since(message.created_at)
            .unwrap_or_default();
        if waited >= BLOB_TTL {
            self.step.uploads.remove(&message.id);
            return self.fail(
                message.id,
                &format!("the {} could not be sent in time", blob.2.text()),
            );
        }
        let Some(link) = self.link.as_ref() else {
            return Ok(());
        };
        let session = link.session.clone();
        self.step
            .uploads
            .insert(message.id, Upload::Running { unavailable });
        let (id, now) = (message.id, self.now());
        let (tx, store) = (self.command_tx.clone(), Arc::clone(&self.shared.store));
        let cache = self.shared.media.clone();
        tokio::spawn(async move {
            let outcome = upload(store, cache, session, group_id, blob, now).await;
            let _ = tx.send(Command::Uploaded { id, outcome }).await;
        });
        Ok(())
    }

    /// An upload ended: the message goes out, waits to try again, or fails.
    pub(super) async fn on_uploaded(
        &mut self,
        id: MessageId,
        outcome: UploadEnd,
    ) -> Result<(), EngineError> {
        match self.step.upload_ended(id, outcome, Instant::now()) {
            UploadVerdict::Uploaded => self.store().set_blob_pending(id, false)?,
            UploadVerdict::Waiting => {}
            UploadVerdict::Fail { reason } => self.fail(id, &reason)?,
            UploadVerdict::FailIfStored { reason } => {
                // delete-unsent: the user may have cleared the message while
                // its blob was uploading; only fail a row that still exists.
                if self.store().message(id)?.is_some() {
                    self.fail(id, &reason)?;
                }
            }
        }
        self.flush_outbox().await
    }
}
