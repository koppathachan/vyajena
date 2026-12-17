//! When a queued media message's blob upload runs, waits or fails
//! (client-runtime: Blob crypto and send order, Media the server will not
//! store fails promptly, Refused uploads fail promptly).

use std::time::{Duration, Instant};

use super::{Sequenced, State};
use crate::events::MessageId;

/// How long a queued blob waits before its upload is tried again after a
/// failure that may pass.
pub const UPLOAD_RETRY_DELAY: Duration = Duration::from_secs(3);

/// The most consecutive `UNAVAILABLE` answers from `UploadBlob` tolerated before
/// an upload fails. At [`UPLOAD_RETRY_DELAY`] each, this is ~30s: long enough to
/// ride out a drive remount, short enough that a server with no blob store
/// surfaces an error instead of a silent 7-day (blob-TTL) hourglass.
pub const MAX_BLOB_UNAVAILABLE_RETRIES: u32 = 10;

/// The most consecutive `RESOURCE_EXHAUSTED` answers from `UploadBlob` tolerated
/// before an upload fails with the server's reason (change
/// `fix-device-send-wedge`).
pub const MAX_BLOB_EXHAUSTED_RETRIES: u32 = 10;

/// Where one queued blob's upload stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upload {
    /// A task is uploading it. `unavailable` is the count of consecutive
    /// bounded refusals that led here, carried across retries.
    Running { unavailable: u32 },
    /// It failed in a way that may pass: try again at `at`.
    RetryAt { at: Instant, unavailable: u32 },
}

/// Whether an upload may start now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadStart {
    /// One runs, or its retry is not due.
    Busy,
    /// Start it, carrying the count of bounded refusals so far.
    Start { unavailable: u32 },
}

/// How an upload ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadEnd {
    /// The server has the blob.
    Done,
    /// It did not work now (no connection, the session ran out, a timeout).
    Retry { why: String },
    /// `UNAVAILABLE`; `noun` names the blob ("picture", "voice message").
    Unavailable { noun: String },
    /// `RESOURCE_EXHAUSTED`, with the reason to fail with.
    Exhausted { reason: String },
    /// It will never work.
    Fail { reason: String },
}

/// What the shell does after an upload ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadVerdict {
    /// The blob is up: the message may go.
    Uploaded,
    /// It waits to retry.
    Waiting,
    /// The message fails with this reason.
    Fail { reason: String },
    /// The message fails with this reason if it is still stored (the user may
    /// have cleared it while its blob was uploading).
    FailIfStored { reason: String },
}

impl<J, E: Sequenced> State<J, E> {
    /// Whether the upload of `id` may start at `now`.
    pub fn upload_start(&self, id: MessageId, now: Instant) -> UploadStart {
        match self.uploads.get(&id) {
            Some(Upload::Running { .. }) => UploadStart::Busy,
            Some(Upload::RetryAt { at, .. }) if now < *at => UploadStart::Busy,
            Some(Upload::RetryAt { unavailable, .. }) => UploadStart::Start {
                unavailable: *unavailable,
            },
            None => UploadStart::Start { unavailable: 0 },
        }
    }

    /// The upload of `id` ended at `now`.
    pub fn upload_ended(&mut self, id: MessageId, end: UploadEnd, now: Instant) -> UploadVerdict {
        let unavailable = match self.uploads.get(&id) {
            Some(Upload::Running { unavailable }) => *unavailable,
            _ => 0,
        };
        let retry = |unavailable| Upload::RetryAt {
            at: now + UPLOAD_RETRY_DELAY,
            unavailable,
        };
        match end {
            UploadEnd::Done => {
                self.uploads.remove(&id);
                tracing::debug!(id = id.0, "uploaded the blob of a queued image");
                UploadVerdict::Uploaded
            }
            UploadEnd::Retry { why } => {
                tracing::debug!(id = id.0, %why, "an image upload will be tried again");
                self.uploads.insert(id, retry(0));
                UploadVerdict::Waiting
            }
            UploadEnd::Unavailable { noun } => {
                let count = unavailable + 1;
                if count >= MAX_BLOB_UNAVAILABLE_RETRIES {
                    let reason = format!("the server is not storing {noun}s right now");
                    tracing::warn!(id = id.0, %reason, "a blob upload gave up after UNAVAILABLE");
                    self.uploads.remove(&id);
                    return UploadVerdict::FailIfStored { reason };
                }
                tracing::debug!(
                    id = id.0,
                    count,
                    "the server is UNAVAILABLE for this blob; will try again"
                );
                self.uploads.insert(id, retry(count));
                UploadVerdict::Waiting
            }
            UploadEnd::Exhausted { reason } => {
                let count = unavailable + 1;
                if count >= MAX_BLOB_EXHAUSTED_RETRIES {
                    tracing::warn!(id = id.0, %reason, "a blob upload gave up after RESOURCE_EXHAUSTED");
                    self.uploads.remove(&id);
                    return UploadVerdict::Fail { reason };
                }
                tracing::info!(id = id.0, count, %reason, "a blob upload was refused for now; will try again");
                self.uploads.insert(id, retry(count));
                UploadVerdict::Waiting
            }
            UploadEnd::Fail { reason } => {
                tracing::warn!(id = id.0, %reason, "an image upload failed for good");
                self.uploads.remove(&id);
                UploadVerdict::Fail { reason }
            }
        }
    }

    /// Whether an upload that waited to retry is due at `now`.
    pub fn upload_due(&self, now: Instant) -> bool {
        self.uploads
            .values()
            .any(|upload| matches!(upload, Upload::RetryAt { at, .. } if now >= *at))
    }

    /// A new connection: retries that waited go at once.
    pub fn retry_uploads_now(&mut self) {
        self.uploads
            .retain(|_, upload| matches!(upload, Upload::Running { .. }));
    }
}
