//! Incoming order around the own commit (message-delivery: Ordered delivery
//! and catch-up, Strict epoch rule; client-runtime: No commit is skipped).
//!
//! While the own commit waits for its result every incoming envelope waits
//! too: a commit from someone else means ours will be `STALE_EPOCH`, and what
//! comes after ours is in the next epoch. The server delivers every entry below
//! the commit's `server_seq` before `Accepted`, so on `Accepted` the held
//! envelopes below it are read in the old epoch, then the commit merges, then
//! the rest follow. On `STALE_EPOCH` the job goes back to the front of the
//! queue and runs again once the device caught up to the epoch the server
//! named.

use super::{
    Effect, EnvelopeKind, Failure, JobFailure, MAX_COMMIT_APPLY_FAILURES, Sequenced, State,
    refuse_welcome,
};

/// A group's stored progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupRow {
    /// The last `server_seq` processed in it.
    pub processed_seq: u64,
    /// Whether this device stopped following it.
    pub stalled: bool,
}

/// The server's answer to an own envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnOutcome {
    /// Sequenced at `server_seq`.
    Accepted { server_seq: u64 },
    /// Refused.
    Rejected(Rejection),
    /// A result with neither.
    Empty,
}

/// Why the server refused the own commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    /// The group moved on to `current_epoch`: catch up and build it again.
    StaleEpoch { current_epoch: u64 },
    /// Any other reason, by its wire name.
    Other(String),
}

impl<J, E: Sequenced> State<J, E> {
    /// Where one envelope from the stream goes, in `server_seq` order.
    pub(super) fn route(&mut self, envelope: E, group: Option<GroupRow>) -> Vec<Effect<J, E>> {
        let waiting = self
            .own_commit
            .as_ref()
            .is_some_and(|own| own.accepted.is_none());
        let held = !self.deferred.is_empty() && !self.draining;
        let server_seq = envelope.server_seq();
        let ack = |envelope: &E| Effect::Ack {
            group_id: envelope.group_id().to_vec(),
            server_seq,
        };
        if envelope.kind() == EnvelopeKind::Welcome {
            // The Welcome this device already joined from, delivered again
            // because its ack was lost (client-runtime: Local message store,
            // "Crash before ack"): its KeyPackage is used up.
            if group.is_some_and(|row| server_seq <= row.processed_seq) {
                return vec![ack(&envelope)];
            }
            if held || waiting {
                return vec![Effect::Hold(envelope)];
            }
            return vec![Effect::Welcome(envelope)];
        }
        let Some(row) = group else {
            // Not in that group (yet): nothing here is for this device.
            return vec![ack(&envelope)];
        };
        if server_seq <= row.processed_seq {
            return vec![ack(&envelope)];
        }
        let mut out = Vec::new();
        if let Some(accepted) = self.own_commit.as_ref().and_then(|own| own.accepted)
            && server_seq > accepted
        {
            out.push(Effect::MergeOwn);
        }
        if held || waiting {
            tracing::debug!(server_seq, "holding an envelope while the own commit waits");
            out.push(Effect::Hold(envelope));
        } else if row.stalled {
            out.push(Effect::Skip(envelope));
        } else {
            match envelope.kind() {
                EnvelopeKind::Commit | EnvelopeKind::Proposal | EnvelopeKind::Application => {
                    out.push(Effect::Process(envelope));
                }
                EnvelopeKind::Welcome | EnvelopeKind::Other => out.push(Effect::Skip(envelope)),
            }
        }
        out
    }

    /// An envelope was processed, or failed. A failure is delivered again
    /// (the link drops; nothing after it is processed or acked) until
    /// [`MAX_COMMIT_APPLY_FAILURES`], then the group stalls with the reason (a
    /// Welcome is refused), which surfaces it and starts its re-add.
    pub(super) fn applied(
        &mut self,
        group_id: Vec<u8>,
        server_seq: u64,
        welcome: bool,
        outcome: Result<(), Failure>,
    ) -> Vec<Effect<J, E>> {
        let key = (group_id, server_seq);
        let error = match outcome {
            Ok(()) => {
                self.apply_failures.remove(&key);
                return Vec::new();
            }
            Err(failure) if failure.store_unavailable => {
                tracing::warn!(
                    server_seq,
                    welcome,
                    error = %failure.reason,
                    "the database could not be used; an envelope will be delivered again"
                );
                return vec![Effect::Redeliver];
            }
            Err(failure) => failure.reason,
        };
        let failures = self.apply_failures.entry(key.clone()).or_default();
        *failures += 1;
        let failures = *failures;
        tracing::warn!(
            server_seq,
            failures,
            welcome,
            %error,
            "an envelope could not be processed; it will be delivered again"
        );
        if failures < MAX_COMMIT_APPLY_FAILURES {
            return vec![Effect::Redeliver];
        }
        self.apply_failures.remove(&key);
        let (group_id, server_seq) = key;
        let reason = format!("could not apply an update: {error}");
        if welcome {
            return refuse_welcome(group_id, server_seq, reason);
        }
        vec![Effect::Stall {
            group_id,
            server_seq,
            reason,
        }]
    }

    /// The result of an own envelope. Only the own commit's is decided here.
    pub(super) fn own_result(
        &mut self,
        msg_id: [u8; 16],
        outcome: OwnOutcome,
    ) -> Vec<Effect<J, E>> {
        let Some(own) = self.own_commit.as_mut().filter(|own| own.msg_id == msg_id) else {
            return Vec::new();
        };
        match outcome {
            OwnOutcome::Accepted { server_seq } => {
                // Everything below the commit was delivered before this
                // result: read what is held below it in the old epoch (the
                // first envelope after it merges), then merge.
                own.accepted = Some(server_seq);
                vec![
                    Effect::ProcessDeferred,
                    Effect::MergeOwn,
                    Effect::ProcessDeferred,
                ]
            }
            OwnOutcome::Rejected(rejection) => vec![
                Effect::ClearPending {
                    group_id: own.group_id.clone(),
                },
                Effect::Reject(rejection),
            ],
            OwnOutcome::Empty => Vec::new(),
        }
    }

    /// The rejected own commit is cleared: on `STALE_EPOCH` its job goes back
    /// to the front once caught up to the named epoch; otherwise it fails.
    /// Then the held envelopes are read.
    pub(super) fn own_rejected(&mut self, rejection: Rejection) -> Vec<Effect<J, E>> {
        let Some(own) = self.own_commit.take() else {
            return Vec::new();
        };
        if let Some(external) = own.external {
            let mut out = self.external_rejected(own.group_id, external, rejection);
            out.push(Effect::ProcessDeferred);
            return out;
        }
        let mut out = Vec::new();
        match rejection {
            Rejection::StaleEpoch { current_epoch } => {
                tracing::info!(
                    current_epoch,
                    "commit was stale; retrying after catching up"
                );
                let hint = self.server_epochs.entry(own.group_id).or_default();
                *hint = (*hint).max(current_epoch);
                out.push(Effect::QueueFront(own.job));
            }
            Rejection::Other(reason) => {
                tracing::warn!(reason, "commit rejected");
                out.push(Effect::FailJob {
                    job: own.job,
                    failure: JobFailure::Rejected(reason),
                });
            }
        }
        out.push(Effect::ProcessDeferred);
        out
    }

    /// Merging the accepted own commit failed. The server has it: dropping
    /// it would leave this device a commit behind with a pending commit that
    /// blocks every send in the group. Try again after a reconnect, until
    /// [`MAX_COMMIT_APPLY_FAILURES`]; then stall the group.
    pub(super) fn own_merge_failed(&mut self, failure: &Failure) -> Vec<Effect<J, E>> {
        let Some(own) = self.own_commit.as_mut() else {
            return Vec::new();
        };
        let error = &failure.reason;
        if failure.store_unavailable {
            tracing::warn!(%error, "the database could not be used to merge the own commit");
            own.sent = false;
            return vec![Effect::Redeliver];
        }
        own.merge_failures += 1;
        tracing::warn!(
            failures = own.merge_failures,
            %error,
            "could not merge the own accepted commit"
        );
        if own.merge_failures < MAX_COMMIT_APPLY_FAILURES {
            own.sent = false;
            return vec![Effect::Redeliver];
        }
        let Some(own) = self.own_commit.take() else {
            return Vec::new();
        };
        let reason = format!("could not apply an own update: {error}");
        vec![
            Effect::ClearPending {
                group_id: own.group_id.clone(),
            },
            Effect::SetStalled {
                group_id: own.group_id,
                reason: reason.clone(),
            },
            Effect::Emit(crate::events::Event::CommitRefused {
                reason: reason.clone(),
            }),
            Effect::FailJob {
                job: own.job,
                failure: JobFailure::Stalled(reason),
            },
        ]
    }
}
