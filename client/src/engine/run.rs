//! Runs the step's effects in order (test-pyramid D4): the I/O half of each
//! decision. An effect that fails ends the run with its error, and an effect
//! that ends the tick (the link dropped, the token was not renewed) ends it
//! quietly; the rest are not done.

use std::time::Instant;

use super::step::{Effect, Input, JobFailure};
use super::{Engine, EngineError, Job, pb};
use crate::client::ClientError;
use crate::pb::client_frame::Frame as Out;

/// Whether the run goes on after an effect.
enum Flow {
    Go,
    Stop,
}

type StepEffect = Effect<Job, pb::Envelope>;

impl Engine {
    /// Runs `effects` in order.
    pub(super) async fn run_effects(
        &mut self,
        effects: Vec<StepEffect>,
    ) -> Result<(), EngineError> {
        for effect in effects {
            if let Flow::Stop = self.run_effect(effect).await? {
                break;
            }
        }
        Ok(())
    }

    async fn run_effect(&mut self, effect: StepEffect) -> Result<Flow, EngineError> {
        match effect {
            Effect::ProcessDeferred => {
                Box::pin(self.process_deferred()).await?;
                Box::pin(self.process_released()).await?;
            }
            Effect::FlushOutbox => self.flush_outbox().await?,
            Effect::LinkChecks => {
                let effects = self.step.step(Input::LinkTick {
                    now: Instant::now(),
                    wall: self.now(),
                });
                Box::pin(self.run_effects(effects)).await?;
            }
            Effect::Heartbeat => self.send(Out::Heartbeat(pb::Heartbeat {})).await?,
            Effect::DropLink(why) => {
                self.drop_link(why);
                return Ok(Flow::Stop);
            }
            Effect::RenewToken => {
                if !self.renew_token().await {
                    return Ok(Flow::Stop);
                }
            }
            Effect::RetryHistory => self.retry_history_requests().await?,
            Effect::Timers => Box::pin(self.timed_checks()).await?,
            Effect::PollLinks => {
                for device in self.store().pending_links()? {
                    self.push_job(Job::AddLinked { device });
                }
            }
            Effect::Surface { group_id, reason } => {
                Box::pin(self.surface_wedged(group_id, reason)).await?;
            }
            Effect::Queue(spec) => self.push_job(Job::from(spec)),
            Effect::QueueFront(job) => self.jobs.push_front(job),
            Effect::FailJob { job, failure } => job.fail(match failure {
                JobFailure::Rejected(reason)
                    if reason.contains(
                        &protocol::group_membership::AdminSetGateError::OldLeaf.to_string(),
                    ) =>
                {
                    ClientError::MemberAppTooOld
                }
                JobFailure::Rejected(reason) => ClientError::Rejected(reason),
                JobFailure::Stalled(reason) => ClientError::Stalled(reason),
            }),
            Effect::Ack {
                group_id,
                server_seq,
            } => self.ack(&group_id, server_seq).await?,
            Effect::Hold(envelope) => self.step.deferred.push_back(envelope),
            Effect::MergeOwn => Box::pin(self.merge_own()).await?,
            Effect::SendOwn => self.send_own().await?,
            Effect::Process(envelope) => Box::pin(self.process(envelope)).await?,
            Effect::Welcome(envelope) => Box::pin(self.on_welcome(envelope)).await?,
            Effect::Skip(envelope) => self.skip(&envelope).await?,
            Effect::Redeliver => return Err(EngineError::LinkLost),
            Effect::Stall {
                group_id,
                server_seq,
                reason,
            } => {
                let stub = pb::Envelope {
                    group_id,
                    server_seq,
                    ..Default::default()
                };
                self.stall(&stub, reason).await?;
            }
            Effect::ClearPending { group_id } => self.clear_pending_in(&group_id)?,
            Effect::Reject(rejection) => {
                let effects = self.step.step(Input::OwnRejected(rejection));
                Box::pin(self.run_effects(effects)).await?;
            }
            Effect::SetStalled { group_id, reason } => {
                self.store().set_stalled_in(&group_id, &reason)?;
            }
            Effect::Emit(event) => self.emit(event),
            Effect::AskReadd {
                group_id,
                user,
                device,
            } => self.ask_readd(&group_id, user, device)?,
            Effect::AdminEvent { kind, group_id } => {
                self.store().add_admin_event(kind, &group_id, self.now())?;
            }
            Effect::ResendNamedState { group_id } => self.resend_named_state(&group_id),
            Effect::ResendState => {
                if let Err(error) = self.resend_state() {
                    tracing::error!(%error, "cannot queue the re-sends after an add");
                }
            }
            Effect::IdentityKeyChanged(user) => self.identity_key_changed(user),
            Effect::RequestHistory { group_id } => {
                // device-history-sync: A joining device requests history for
                // groups it lacks.
                if let Err(error) = self.request_history_if_needed(&group_id).await {
                    tracing::warn!(%error, "could not request history backfill");
                }
                // read-state-sync: own devices can verify this device now.
                if let Err(error) = self.repeat_read_state_request().await {
                    tracing::warn!(%error, "could not repeat the read-state request");
                }
            }
            Effect::PresentMemberRef { group_id } => {
                // group-roster: Pseudonymous member reference. Advisory, so a
                // failure must not wedge the join.
                if let Err(error) = self.present_member_ref(&group_id).await {
                    tracing::warn!(%error, "could not present the member_ref");
                }
            }
            Effect::PetStarved { missed_ms, now_ms } => {
                // activity-pet: The pet can die and be chosen again.
                if let Err(error) = crate::pet::record_inactivity_death(
                    self.store(),
                    &self.user().to_string(),
                    missed_ms,
                    now_ms,
                ) {
                    tracing::warn!(%error, "could not record the pet's death");
                }
            }
        }
        Ok(Flow::Go)
    }
}
