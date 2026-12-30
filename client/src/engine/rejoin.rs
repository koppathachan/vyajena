//! self-rejoin: A device returns without help. Fetches the group's current
//! state, checks it, and sends the external commit that puts this device back.
//!
//! ```text
//! GetRejoinInfo -> checks -> { staged group + outgoing commit } one transaction
//!                                   |
//!                  accepted: { old group out, staged group in } one transaction
//!                  refused:  { staged group out }               one transaction
//! ```
//!
//! The group this device held stays whole until the server accepted, so a crash
//! at any point leaves the old state or the new one. No state is used twice.

use std::sync::Arc;

use openmls_traits::OpenMlsProvider as _;
use protocol::group_membership::GroupKind;
use protocol::service_accounts::AccountClass;

use super::step::rejoin::{Backlog, External, RejoinFailure, is_refusal};
use super::step::{Input, OwnCommit};
use super::{Engine, EngineError, Job, MlsGroup, UserId, mls_group, pb, random_msg_id, verify};
use crate::mls::MlsError;
use crate::mls::rejoin::{Known, RejoinProblem, RejoinState};
use crate::net::NetError;
use crate::store::OutgoingCommitRow;

/// Why no external commit went out.
enum Stop {
    /// The link broke or the store failed: the next link tries again.
    Engine(EngineError),
    /// The server or a check refused.
    Failed(RejoinFailure),
}

impl<E: Into<EngineError>> From<E> for Stop {
    fn from(error: E) -> Self {
        Stop::Engine(error.into())
    }
}

fn refused(why: impl std::fmt::Display) -> Stop {
    Stop::Failed(RejoinFailure::Refused(why.to_string()))
}

/// A lookup the server did not answer: no return for now, as for a refusal.
fn lookup(error: EngineError) -> Stop {
    match error {
        EngineError::Lookup(error) => refused(error),
        other => Stop::Engine(other),
    }
}

impl From<RejoinProblem> for Stop {
    fn from(problem: RejoinProblem) -> Self {
        match problem {
            RejoinProblem::NotAllowed(error) => {
                Stop::Failed(RejoinFailure::NotAllowed(error.to_string()))
            }
            other => refused(other),
        }
    }
}

impl Engine {
    /// The groups this device waits to return to, with why: those it was paused
    /// in while away. A hidden game group follows its chat, so it waits until
    /// this device is back there (self-rejoin: Return setting).
    pub(super) fn paused_groups(&self) -> Result<Vec<(Vec<u8>, String)>, EngineError> {
        let mut paused = Vec::new();
        for group_id in self.groups.keys() {
            if self.paused_here(group_id) && !self.chat_waits(group_id)? {
                paused.push((group_id.clone(), "paused while this device was away".into()));
            }
        }
        Ok(paused)
    }

    /// Whether `group_id` is the hidden game group of a chat this device is
    /// paused in.
    pub(super) fn chat_waits(&self, group_id: &[u8]) -> Result<bool, EngineError> {
        Ok(self
            .store()
            .game_group_parent(group_id)?
            .is_some_and(|parent| self.paused_here(&parent)))
    }

    /// Whether this device still has to return to `group_id`: a Welcome may have
    /// brought it back since the job was queued.
    fn must_return(&self, group_id: &[u8]) -> Result<bool, EngineError> {
        let Some(row) = self.store().group_for(group_id)? else {
            return Ok(false);
        };
        Ok(match row.stalled {
            Some(why) => !is_refusal(&why),
            None => self.step.wedged.contains_key(group_id) || self.paused_here(group_id),
        })
    }

    /// Runs [`Job::Rejoin`].
    pub(super) async fn rejoin(&mut self, group_id: Vec<u8>) -> Result<(), EngineError> {
        // On a new link the backlog comes first; the group is then asked for again.
        if self.step.backlog != Backlog::Read
            || self.group_ref(&group_id).is_none()
            || !self.must_return(&group_id)?
        {
            return Ok(());
        }
        match self.send_external_commit(&group_id).await {
            Ok(()) => self.resend_inflight().await,
            Err(Stop::Engine(error)) => Err(error),
            Err(Stop::Failed(failure)) => {
                let is_main = self.is_main(&group_id);
                let effects = self.step.step(Input::RejoinFailed {
                    group_id,
                    is_main,
                    failure,
                });
                self.run_effects(effects).await
            }
        }
    }

    async fn fetch_rejoin_info(&self, group_id: &[u8]) -> Result<pb::GetRejoinInfoResponse, Stop> {
        let session = self.session()?;
        let request = session.request(pb::GetRejoinInfoRequest {
            group_id: group_id.to_vec(),
        })?;
        match session.conn().keys().get_rejoin_info(request).await {
            Ok(response) => Ok(response.into_inner()),
            Err(status) => match status.code() {
                tonic::Code::PermissionDenied
                | tonic::Code::FailedPrecondition
                | tonic::Code::NotFound
                | tonic::Code::Unimplemented => Err(Stop::Failed(RejoinFailure::NotAllowed(
                    format!("the server gave no state: {:?}", status.code()),
                ))),
                _ => Err(refused(NetError::from(status))),
            },
        }
    }

    /// Fetches fresh state, checks it, and stores the external commit with the
    /// group it creates.
    async fn send_external_commit(&mut self, group_id: &[u8]) -> Result<(), Stop> {
        let info = self.fetch_rejoin_info(group_id).await?;
        let user = self.user();
        let known = |engine: &Self| -> Result<RejoinState, Stop> {
            let group = engine
                .group_ref(group_id)
                .ok_or_else(|| refused("this device holds no group"))?;
            Ok(RejoinState::read(
                &info.group_info,
                &info.ratchet_tree,
                &Known {
                    group_id,
                    group,
                    user: &user,
                },
            )?)
        };
        let state = known(self)?;
        let repinned = self.check_state(group_id, &user, &state).await?;
        let credential = self.credential();
        let own_key = match repinned.iter().find(|(changed, _)| *changed == user) {
            Some((_, key)) => Some(key.clone()),
            None => self
                .resolve_users([user.clone()])
                .await
                .map_err(lookup)?
                .remove(&user),
        };
        state.allows(&credential, own_key.as_deref())?;

        let epoch = state.epoch();
        let is_main = self.is_main(group_id);
        let job = Job::Rejoin {
            group_id: group_id.to_vec(),
        };
        let msg_id = random_msg_id()?;
        let purpose = job.stored_purpose();
        let signer = self.keys.mls_signer();
        let store = Arc::clone(&self.shared.store);
        let now = self.now();
        let row = store.transaction(|| -> Result<OutgoingCommitRow, Stop> {
            for (user, key) in &repinned {
                self.take_key(user, key, now)?;
            }
            store
                .mls()
                .storage()
                .discard_staged()
                .map_err(|e| MlsError::new("clearing a staged return", e))?;
            let staged = state
                .commit(&store.mls().staged(), &signer, credential)
                .map_err(refused)?;
            let envelope = crate::membership::commit_envelope(msg_id, group_id, staged, Vec::new())
                .map_err(refused)?;
            let row = OutgoingCommitRow {
                msg_id,
                envelope,
                purpose,
            };
            store.set_outgoing_commit(&row)?;
            Ok(row)
        })?;
        for (user, _) in repinned {
            self.identity_key_changed(user);
        }
        tracing::info!(epoch, "sending an external commit to return to a group");
        let mut own = OwnCommit::new(
            row.msg_id,
            row.envelope,
            row.purpose,
            group_id.to_vec(),
            job,
        );
        own.external = Some(External { epoch, is_main });
        self.step.own_commit = Some(own);
        Ok(())
    }

    /// Checks the state's members against the pinned identity keys, looking a
    /// changed one up again as for a Welcome (key-directory: Clients verify the
    /// identity chain). Returns the keys to pin anew.
    async fn check_state(
        &self,
        group_id: &[u8],
        user: &UserId,
        state: &RejoinState,
    ) -> Result<Vec<(UserId, Vec<u8>)>, Stop> {
        let mut pinned = self
            .resolve_users(state.users().into_keys())
            .await
            .map_err(lookup)?;
        let classes = self.classes_of(pinned.keys());
        let class = |user: &UserId| classes.get(user).copied().unwrap_or(AccountClass::User);
        let mut repinned: Vec<(UserId, Vec<u8>)> = Vec::new();
        loop {
            let checked = {
                let group = self
                    .group_ref(group_id)
                    .ok_or_else(|| refused("this device holds no group"))?;
                let known = Known {
                    group_id,
                    group,
                    user,
                };
                state.check(&known, &|user| pinned.get(user).cloned(), &class)
            };
            let problem = match checked {
                Ok(()) => return Ok(repinned),
                Err(RejoinProblem::Member(problem)) => problem,
                Err(other) => return Err(other.into()),
            };
            let changed = verify::welcome_key_lookup(&problem)
                .filter(|user| !repinned.iter().any(|(done, _)| done == user));
            let new_key = match changed {
                Some(user) if !self.is_main(group_id) => self
                    .changed_identity_key(&user)
                    .await
                    .map_err(lookup)?
                    .map(|key| (user, key)),
                Some(user) => self
                    .key_to_take(&user)
                    .await
                    .map_err(lookup)?
                    .map(|key| (user, key)),
                None => None,
            };
            let Some((user, key)) = new_key else {
                self.note_key_change(&problem).await;
                return Err(refused(problem));
            };
            pinned.insert(user.clone(), key.clone());
            repinned.push((user, key));
        }
    }

    /// Whether the store holds the group an own external commit creates.
    pub(super) fn has_staged_rejoin(&self, group_id: &[u8]) -> Result<bool, EngineError> {
        Ok(mls_group::load(&self.store().mls().staged(), group_id)?.is_some())
    }

    /// The server accepted this device's external commit at `server_seq`: the
    /// staged group replaces the old one. History, settings, drafts and held
    /// messages of the chat stay.
    pub(super) async fn finish_rejoin(
        &mut self,
        own: OwnCommit<Job>,
        external: External,
        server_seq: u64,
    ) -> Result<(), EngineError> {
        let group_id = own.group_id.clone();
        let now = self.now();
        let store = Arc::clone(&self.shared.store);
        let returned = store.transaction(|| -> Result<MlsGroup, EngineError> {
            let mls = store.mls().storage();
            if let Some(mut old) = mls_group::load(store.mls(), &group_id)? {
                old.delete(mls)
                    .map_err(|e| MlsError::new("dropping the old group state", e))?;
            }
            mls.adopt_staged()
                .map_err(|e| MlsError::new("taking over a staged return", e))?;
            let group = mls_group::load(store.mls(), &group_id)?
                .ok_or_else(|| MlsError("a staged return holds no group".into()))?;
            let extensions = group.extensions();
            match mls_group::kind_of(extensions) {
                GroupKind::System => {
                    store.set_group(&group_id, now, server_seq)?;
                    super::admission::note_arrivals_until(&store, &group, now)?;
                }
                GroupKind::Dm => {
                    let peer = store
                        .dm_by_group(&group_id)?
                        .map(|row| row.peer)
                        .ok_or_else(|| MlsError("a returned DM has no chat".into()))?;
                    store.set_dm_joined(&group_id, &peer, now, server_seq)?;
                }
                GroupKind::Channels => {
                    store.set_channels_group_joined(&group_id, now, server_seq)?;
                }
                GroupKind::Game => {
                    store.set_game_joined(&group_id, now, server_seq)?;
                    store.vyrds_returned(&group_id)?;
                }
                GroupKind::Named => {
                    store.set_named_joined(&group_id, now, server_seq)?;
                }
            }
            store.end_waiting_return(&group_id)?;
            store.clear_outgoing_commit()?;
            Ok(group)
        });
        let group = match returned {
            Ok(group) => group,
            Err(error) => {
                self.reload_group_in(&group_id)?;
                self.step.own_commit = Some(own);
                let effects = self.step.step(Input::OwnMergeFailed {
                    error: error.to_string(),
                });
                return self.run_effects(effects).await;
            }
        };
        tracing::info!(
            server_seq,
            epoch = group.epoch().as_u64(),
            "returned to a group"
        );
        let newcomers = self.people_joined_meanwhile(&group)?;
        self.put_group(group);
        newcomers.into_iter().for_each(|event| self.emit(event));
        self.mark_game_push_dirty();
        let effects = self.step.step(Input::Returned {
            group_id,
            is_main: external.is_main,
        });
        self.run_effects(effects).await?;
        self.after_membership_change()
    }
}
