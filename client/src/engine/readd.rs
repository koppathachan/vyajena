//! group-membership: Approved devices return without a person. What this device
//! does when the server says another device asks to be back in a group (change
//! `quiet-devices-self-rejoin`).
//!
//! ```text
//! RejoinNotice -> own copy holds its leaf, or an entry it may return with?
//!                   yes -> Readd: Remove + Add, no question
//!                   no  -> question stored -> agreed -> Readd
//!                                          -> dismissed: nothing
//! ```
//!
//! The server's word alone adds nobody. The job looks at the group again when it
//! runs, so a device another helper brought back is not added twice.

use openmls::prelude::MlsGroup;
use protocol::group_membership::GroupKind;
use protocol::service_accounts::AccountClass;

use super::jobs::Prepared;
use super::step::{Input, Standing};
use super::{Engine, EngineError, Job, Member, UserId, mls_group, pb};
use crate::client::ClientError;
use crate::events::{DeviceId, Event};
use crate::membership::pause::{is_paused, member_devices, paused_devices};
use crate::membership::{CommitPlan, leaf_fingerprint, pending_removals};
use crate::mls::rejoin::returns_without_a_person;
use crate::mls::verify::leaf_of;

impl Engine {
    /// The server says a device asks to be back in a group.
    pub(super) async fn on_rejoin_notice(
        &mut self,
        notice: pb::RejoinNotice,
    ) -> Result<(), EngineError> {
        let Some(notice) = self.device_notice(notice.group_id, notice.device) else {
            return Ok(());
        };
        let standing = self.standing(&notice.group_id, &notice.user, &notice.device)?;
        let seen = self.leaf_key(&notice.group_id, &notice.device);
        let effects = self.step.step(Input::RejoinNotice {
            notice,
            standing,
            seen,
        });
        self.run_effects(effects).await
    }

    fn leaf_key(&self, group_id: &[u8], device: &DeviceId) -> Option<Vec<u8>> {
        let group = self.group_ref(group_id)?;
        leaf_fingerprint(group, device).map(|(_, key)| key)
    }

    /// Whether `device` of `user` may be put back into `group_id` with nobody
    /// asked, by this device's own copy of the group alone.
    fn standing(
        &self,
        group_id: &[u8],
        user: &UserId,
        device: &DeviceId,
    ) -> Result<Standing, EngineError> {
        let Some(group) = self.group_ref(group_id) else {
            return Ok(Standing::Unknown);
        };
        // self-rejoin: Return setting. A hidden game group follows its chat: who
        // is not back there is not brought back here, and nobody is asked twice.
        let parent = self.store().game_group_parent(group_id)?;
        let unlisted = match &parent {
            Some(_) => Standing::FollowsChat,
            None => Standing::Unknown,
        };
        if let Some(parent) = &parent
            && !self
                .group_ref(parent)
                .is_some_and(|chat| leaf_of(chat, device).is_some())
        {
            return Ok(unlisted);
        }
        let member = Member {
            user: user.clone(),
            device: *device,
        };
        let listed = member_devices(group)
            .into_iter()
            .any(|(user, device)| Member { user, device } == member);
        if !listed {
            return Ok(unlisted);
        }
        let name = user.to_string();
        let pinned = self.store().pinned_identity_key(&name)?;
        let is_service = self.store().pinned_class(&name)?.is_service();
        let approved = returns_without_a_person(
            group,
            device,
            pinned.as_ref().map(|pinned| pinned.key.as_slice()),
            is_service,
        );
        Ok(if approved {
            Standing::Approved
        } else {
            unlisted
        })
    }

    /// Stores the question whether `device` may be back, and tells the UI of a
    /// new one.
    pub(super) fn ask_readd(
        &self,
        group_id: &[u8],
        user: UserId,
        device: DeviceId,
    ) -> Result<(), EngineError> {
        let Some(chat) = self.chat_of(group_id)? else {
            return Ok(());
        };
        let listed = self
            .group_ref(group_id)
            .is_some_and(|group| is_paused(group, &device));
        if self
            .store()
            .ask_readd(group_id, &user, &device, listed, self.now())?
        {
            tracing::info!(user = %user, "a device asks to be back; asking the user");
            self.emit(Event::ReaddPrompt { chat, user, device });
        }
        Ok(())
    }

    /// Queues the re-add of every device the user agreed to.
    pub(super) fn queue_agreed_readds(&mut self) -> Result<(), EngineError> {
        for question in self.store().readd_questions()? {
            if question.agreed {
                let seen = self.leaf_key(&question.group_id, &question.device);
                self.push_job(Job::Readd {
                    group_id: question.group_id,
                    user: question.user,
                    device: question.device,
                    seen,
                });
            }
        }
        Ok(())
    }

    /// Drops the questions `group` answers itself: the device is back in it, or
    /// its paused entry is gone because it was evicted or revoked.
    pub(super) fn settle_readds(&self, group: &MlsGroup) -> Result<(), EngineError> {
        let group_id = group.group_id().as_slice();
        let paused = paused_devices(group);
        let mut settled = false;
        for question in self.store().readd_questions()? {
            let gone =
                question.listed && !paused.iter().any(|(_, device)| *device == question.device);
            if question.group_id == group_id && (gone || leaf_of(group, &question.device).is_some())
            {
                settled |= self.store().settle_readd(group_id, &question.device)?;
            }
        }
        if settled {
            self.emit(Event::ReaddQuestionsChanged);
        }
        Ok(())
    }

    /// This device adds nobody to `group_id` any more: the chat was closed, or it
    /// was evicted.
    pub(super) fn settle_readds_in(&self, group_id: &[u8]) -> Result<(), EngineError> {
        if self.store().settle_readds_in(group_id)? {
            self.emit(Event::ReaddQuestionsChanged);
        }
        Ok(())
    }

    /// Whether a queued re-add takes in one of the server's pending Removes in
    /// `group_id`. That Remove is not committed alone first: the group would then
    /// no longer hold what the re-add relies on.
    pub(super) fn readd_takes_removes(&self, group_id: &[u8]) -> bool {
        let Some(group) = self.group_ref(group_id) else {
            return false;
        };
        let pending = pending_removals(group);
        self.jobs.iter().any(|job| match job {
            Job::Readd {
                group_id: g,
                device,
                ..
            } => {
                g == group_id
                    && leaf_fingerprint(group, device)
                        .is_some_and(|(leaf, _)| pending.contains(&leaf))
            }
            _ => false,
        })
    }

    /// The server's Remove a waiting re-add needs has arrived: it goes on.
    pub(super) fn resume_readds(&mut self, group_id: &[u8]) {
        let waiting = std::mem::take(&mut self.readds_waiting);
        for job in waiting {
            if job.group_id() == Some(group_id) {
                self.push_job(job);
            } else {
                self.readds_waiting.push(job);
            }
        }
    }

    /// Prepares [`Job::Readd`]: one commit with the device's fresh KeyPackage,
    /// the Remove of its old leaf and the drop of its paused entry.
    pub(super) async fn prepare_readd(
        &mut self,
        group_id: &[u8],
        user: &UserId,
        device: &DeviceId,
        seen: Option<&Vec<u8>>,
    ) -> Result<Prepared, ClientError> {
        let Some(group) = self.group_ref(group_id) else {
            return Ok(Prepared::Nothing);
        };
        let is_main = self.is_main(group_id);
        if is_main {
            self.usable_group()?;
        } else if self
            .store()
            .group_for(group_id)?
            .is_none_or(|row| row.stalled.is_some())
        {
            return Ok(Prepared::Nothing);
        }
        let is_dm = mls_group::kind_of(group.extensions()) == GroupKind::Dm;
        let own = *user == self.user();
        let is_admin = self.admin_in(group_id);
        if !is_dm && !own && !is_admin {
            return Ok(Prepared::Nothing);
        }
        let current = leaf_fingerprint(group, device);
        if let Some((_, key)) = &current
            && Some(key) != seen
        {
            tracing::info!("the device is already back; nothing to re-add");
            return Ok(Prepared::Nothing);
        }
        let known = member_devices(group)
            .iter()
            .any(|(member, _)| member == user);
        let agreed = self.store().readd_agreed(group_id, device)?;
        match self
            .standing(group_id, user, device)
            .map_err(ClientError::from)?
        {
            Standing::Approved => {}
            Standing::Unknown if agreed => {}
            Standing::Unknown => {
                self.ask_readd(group_id, user.clone(), *device)
                    .map_err(ClientError::from)?;
                return Ok(Prepared::Nothing);
            }
            Standing::FollowsChat => return Ok(Prepared::Nothing),
        }
        let group = self.group_ref(group_id).ok_or(ClientError::NoGroup)?;
        let pending = pending_removals(group);
        let removes: Vec<_> = current
            .map(|(leaf, _)| leaf)
            .filter(|leaf| !pending.contains(leaf))
            .into_iter()
            .collect();
        // direct-messages: nobody removes the other user's leaf on their own
        // word there; the server's Remove goes in by reference, once it is here.
        if !removes.is_empty() && !own && !is_admin {
            self.readds_waiting.retain(|job| {
                !matches!(job, Job::Readd { group_id: g, device: d, .. } if g == group_id && d == device)
            });
            self.readds_waiting.push(Job::Readd {
                group_id: group_id.to_vec(),
                user: user.clone(),
                device: *device,
                seen: seen.cloned(),
            });
            return Ok(Prepared::Nothing);
        }
        let fetch_for: &[u8] = if is_main { &[] } else { group_id };
        let Some(response) = self.fetch_in(user, &[*device], fetch_for).await? else {
            return Ok(Prepared::Nothing);
        };
        self.check_add_class(user, &response, fetch_for)?;
        let Some((key_package, recipient)) = self
            .verified_key_packages(user, &response, |id| id == device)?
            .into_iter()
            .next_back()
        else {
            return Ok(Prepared::Nothing);
        };
        let key = &response.identity_public_key;
        let proof = if is_main {
            match self.admit(user, key, &[&key_package])? {
                Some(proof) => proof,
                None => return Ok(Prepared::Nothing),
            }
        } else {
            self.check_pin(user, key, AccountClass::from_wire(response.account_class))?;
            let local = user.server_id == self.account.server_id;
            if !is_dm && !known && local && !self.vouched(user, key)? {
                tracing::info!(user = %user, "the lobby does not know this person");
                return Ok(Prepared::Nothing);
            }
            None
        };
        let staged = self.stage_in(
            group_id,
            CommitPlan {
                adds: vec![key_package],
                removes,
                proof,
                ..Default::default()
            },
        )?;
        Ok(Prepared::Commit(staged, vec![recipient]))
    }
}
