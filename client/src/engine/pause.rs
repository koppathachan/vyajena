//! device-pause: A quiet device is paused, on the member that commits it. The
//! server's `MembershipUpkeep` is judged against this device's own copy of the
//! group each time a commit is prepared, so a lost race commits nothing twice.

use std::time::{Duration, Instant};

use super::step::pause::MAX_UPKEEP_DELAY;
use super::step::{Input, ServerRemoves};
use super::{DeviceId, Engine, UserId, mls_group, pb};
use crate::client::ClientError;
use crate::membership::pause::{self, Owed, PausePlan};

fn named_devices(refs: &[pb::DeviceRef]) -> impl Iterator<Item = DeviceId> + '_ {
    refs.iter()
        .filter_map(|device| DeviceId::try_from(device.device_id.as_slice()).ok())
}

impl Engine {
    /// device-pause: Quiet devices list. Lists them anew on a server admin's
    /// device; anyone else's keeps none. Best effort: a failure keeps the last
    /// list.
    pub(super) async fn refresh_quiet_devices(&mut self) {
        self.quiet_listed = Instant::now();
        let is_admin = self.account.is_admin
            || self
                .store()
                .flag(super::SERVER_ADMIN_FLAG)
                .unwrap_or_default();
        let users = match (is_admin, self.session()) {
            (false, _) => Vec::new(),
            (true, Err(_)) => return,
            (true, Ok(session)) => match crate::quiet_devices::fetch(&session).await {
                Ok(users) => users,
                Err(error) => {
                    tracing::warn!(%error, "cannot list the quiet devices");
                    return;
                }
            },
        };
        match self.store().set_quiet_devices(&users) {
            Ok(true) => self.emit(crate::Event::QuietDevicesChanged),
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, "cannot store the quiet devices"),
        }
    }

    /// The server asks the group's members to pause, mark or drop devices.
    pub(super) fn on_membership_upkeep(&mut self, upkeep: &pb::MembershipUpkeep) {
        tracing::info!(
            quiet = upkeep.quiet.len(),
            revoked = upkeep.revoked.len(),
            needs_approval = upkeep.needs_approval.len(),
            "asked to keep a group's members in order"
        );
        let Some(group) = self.group_ref(&upkeep.group_id) else {
            return;
        };
        let owed = Owed {
            quiet: named_devices(&upkeep.quiet)
                .filter_map(|device| {
                    let (_, key) = crate::membership::leaf_fingerprint(group, &device)?;
                    Some((device, key))
                })
                .collect(),
            revoked: named_devices(&upkeep.revoked).collect(),
            needs_approval: named_devices(&upkeep.needs_approval).collect(),
        };
        let bound = u64::try_from(MAX_UPKEEP_DELAY.as_millis()).unwrap_or(u64::MAX);
        let wait = Duration::from_millis(crate::net::backoff::random_below(bound));
        self.step.step(Input::MembershipUpkeep {
            group_id: upkeep.group_id.clone(),
            owed,
            due: Instant::now() + wait,
        });
    }

    /// What is left to commit of the upkeep the server asked for in `group_id`.
    pub(super) fn owed_plan(&self, group_id: &[u8]) -> Result<Option<PausePlan>, ClientError> {
        let (Some(upkeep), Some(group)) = (
            self.step.owed_upkeep.get(group_id),
            self.group_ref(group_id),
        ) else {
            return Ok(None);
        };
        let follows = self
            .store()
            .group_for(group_id)?
            .is_some_and(|row| row.stalled.is_none());
        if !follows || !group.is_active() {
            return Ok(None);
        }
        // Every commit takes the server's pending Removes along.
        let server = mls_group::pi_sender_index(group.extensions(), &self.server);
        if self.server_removes(group, server) == ServerRemoves::RefuseOwnLeaf {
            tracing::warn!("refusing to commit a server Remove of our own leaf");
            return Ok(None);
        }
        let is_service = |user: &UserId| {
            self.store()
                .pinned_class(&user.to_string())
                .is_ok_and(|class| class.is_service())
        };
        Ok(pause::plan_upkeep(
            group,
            &upkeep.owed,
            &self.account.device_id,
            is_service,
        )?)
    }

    /// device-pause: A paused device stays a member. Whether this device was
    /// paused in `group_id`: it has an entry there and no leaf, so it waits for
    /// its return.
    pub(super) fn paused_here(&self, group_id: &[u8]) -> bool {
        self.group_ref(group_id).is_some_and(|group| {
            self.step.unseen_pauses.contains(group_id)
                || pause::is_paused(group, &self.account.device_id)
        })
    }
}
