//! The engine's jobs: everything this device starts on its own or for the
//! UI that needs the connection and, for most, an own commit (client-core
//! tasks 5.1, 5.3, 5.4).
//!
//! A job is prepared when the stream is quiet and nothing is in flight. A
//! commit job stages its commit and hands it to [`Engine::send_commit`]; on
//! `STALE_EPOCH` it is prepared again from scratch once the device caught up,
//! so it re-checks whether it is still needed (a re-add someone else already
//! did, a rotation another commit made unnecessary).

use std::time::SystemTime;

use ed25519_dalek::SigningKey;
use openmls::prelude::tls_codec::Serialize as _;
use openmls::prelude::{KeyPackage, LeafNodeIndex, MlsGroup};
use openmls_traits::OpenMlsProvider as _;

use super::step::{JobSpec, ServerRemoves};
use super::{Engine, EngineError, Reply};
use crate::client::ClientError;
use crate::events::{DeviceId, ReaddOutcome, UserId};
use crate::identity::certificate::credential_with_key;
use crate::membership::pause::{PausePlan, has_paused_device, is_paused, member_users};
use crate::membership::{
    self, CommitPlan, StagedOwnCommit, check_fetched, device_ref, leaf_fingerprint, leaves_of_user,
    pending_removals, stale_leaves,
};
use crate::mls::group as mls_group;
use crate::mls::verify::leaf_of;
use crate::net::NetError;
use crate::pb;
use protocol::group_membership::GroupKind;
use protocol::service_accounts::AccountClass;

/// Something the engine does when it gets to it.
pub(crate) enum Job {
    /// Admin: create the group (group-membership: Group creation).
    CreateGroup { reply: Option<Reply> },
    /// Admin: add all of a user's devices with one commit and its Welcome.
    AddUser { user: UserId, reply: Option<Reply> },
    /// Admin: commit Removes of all of a user's devices, then
    /// `Admin.RemoveUser` (group-membership: Removing a user).
    RemoveUser { user: UserId, reply: Option<Reply> },
    /// Remove a device of this user from the group (after revoking it).
    RemoveDevice {
        device: DeviceId,
        reply: Option<Reply>,
    },
    /// group-membership: Approved devices return without a person. Put another
    /// device back into `group_id`. `seen` is the encryption key of its leaf when
    /// it asked (`None`: it had none).
    Readd {
        group_id: Vec<u8>,
        user: UserId,
        device: DeviceId,
        seen: Option<Vec<u8>>,
    },
    /// group-membership: Automatic add of new users. Admin: add a new user's
    /// device the server announced with a `JoinNotice`.
    AddNew { user: UserId, device: DeviceId },
    /// device-identity: Device linking. Add a device this device linked,
    /// once it has uploaded KeyPackages.
    AddLinked { device: DeviceId },
    /// Commit the server's pending Removes in `group_id`: the admin in the
    /// lobby and named groups, any member in a DM (group-membership: Liveness
    /// never ends a membership; direct-messages: Inactivity across groups).
    CommitServerRemoves { group_id: Vec<u8> },
    /// group-membership: Own leaf rotation, in `group_id`.
    Rotate { group_id: Vec<u8> },
    /// device-pause: A quiet device is paused. Commit what is left of the last
    /// `MembershipUpkeep` for `group_id`.
    MembershipUpkeep { group_id: Vec<u8> },
    /// self-rejoin: A device returns without help. Put this device back into
    /// `group_id` with an external commit.
    Rejoin { group_id: Vec<u8> },
    /// key-directory: upload KeyPackages. `Some(n)`: top up one-time
    /// KeyPackages from `n` (signup, linking, a low notice); `None`: only
    /// replace the last-resort one (weekly refresh). Every upload carries a
    /// new last-resort KeyPackage.
    UploadKeyPackages { remaining: Option<u32> },
    /// group-membership: Re-add after an unusable Welcome. Ask the server to be
    /// added again, with fresh KeyPackages: after refusing the Welcome at
    /// `refused_seq`, or (`0`) at start with no group. `wedged` is set when the
    /// device still holds the group locally but is wedged behind its epoch
    /// (group-membership: Orphaned device self-recovery): the ask is made even
    /// though it holds group state.
    RequestReadd {
        refused_seq: u64,
        reason: String,
        wedged: bool,
        /// The DM or named group the device is stuck out of; empty for the lobby
        /// (change `dm-welcome-recovery`).
        group_id: Vec<u8>,
    },
    /// direct-messages: Opening a DM with `peer`.
    OpenDm { peer: UserId, reply: Option<Reply> },
    /// direct-messages: DM members kept complete. Add `device` of `user` to
    /// the DM `group_id`, with the server's pending Remove of its old leaf.
    AddToDm {
        group_id: Vec<u8>,
        user: UserId,
        device: DeviceId,
    },
    /// multi-group: Named group creation. Admin: the named group `group_id` at
    /// epoch 0, then `Admin.CreateNamedGroup`; the name and the `members` are
    /// queued after it.
    CreateNamedGroup {
        group_id: Vec<u8>,
        name: Option<String>,
        members: Vec<UserId>,
        /// game-referee: when set, the group carries the game marker and is
        /// stored with the `game` kind; the server still sees a named group.
        game: bool,
        reply: Option<Reply>,
    },
    /// hidden-game-groups: Each chat has at most one hidden game group. Get the
    /// hidden game group of the chat `parent_group_id`: create it, or ask the
    /// chat's admin devices for it.
    CreateGameGroup {
        parent_group_id: Vec<u8>,
        reply: Option<Reply>,
    },
    /// multi-group: Named group membership. Admin: add all of `user`'s
    /// version 3 devices to the named group `group_id`.
    AddToGroup {
        group_id: Vec<u8>,
        user: UserId,
        reply: Option<Reply>,
    },
    /// multi-group: Named group membership. Admin: remove all of `user`'s
    /// devices from the named group `group_id`; `after` runs next (removing a
    /// user from every group, then `Admin.RemoveUser`).
    RemoveFromGroup {
        group_id: Vec<u8>,
        user: UserId,
        reply: Option<Reply>,
        after: Option<Box<Job>>,
    },
    /// admin-roles: Group admins change their group's admin set. A group
    /// admin commits `admins` as the group's `0xF0A1` set.
    SetGroupAdmins {
        group_id: Vec<u8>,
        admins: Vec<UserId>,
        reply: Option<Reply>,
    },
    /// self-rejoin: Return setting. A group admin commits `on` as the group's
    /// `PausedSet.auto_return`. Never waits for a connection: without somebody to
    /// answer it does nothing.
    SetAutoReturn {
        group_id: Vec<u8>,
        on: bool,
        reply: Option<Reply>,
    },
    /// invite-proof: Any member's device lets in an invited person. A lobby admin
    /// commits `inviters` as the lobby's inviter list.
    SetInviters {
        inviters: Vec<UserId>,
        reply: Option<Reply>,
    },
    /// invite-proof: A lobby admin records who left the lobby, so that their old
    /// invites let nobody in.
    RecordRemovals,
    /// multi-group: Closing a named group. Admin: `Admin.CloseGroup`.
    CloseGroup {
        group_id: Vec<u8>,
        reply: Option<Reply>,
    },
    /// message-deletion: Remove a closed DM; Remove a closed group.
    /// `Dms.RemoveClosedDm`, then the local delete.
    RemoveClosedDm {
        group_id: Vec<u8>,
        reply: Option<Reply>,
    },
    /// notification-prefs: Set a mute preference. `Prefs.SetMutePref`, then the
    /// local update (change `mute-notifications`).
    SetMutePref {
        scope: pb::MuteScope,
        /// The conversation's group id for `MUTE_SCOPE_CONVERSATION`; empty for
        /// `MUTE_SCOPE_GLOBAL`.
        group_id: Vec<u8>,
        muted: bool,
        reply: Option<Reply>,
    },
    /// message-deletion: Deleting media and replies. Purge the one stored blob
    /// of a deleted media message with `Blobs.DeleteBlob`, after this device's
    /// own delete was accepted. Best effort: a lost purge leaves the blob its
    /// 30 days.
    PurgeBlob { group_id: Vec<u8>, blob_id: Vec<u8> },
    /// channels: Admin creates a channel. Creates the channels group first if
    /// there is none (`Admin.CreateChannelsGroup`), then records the channel,
    /// queues the directory and joins it.
    CreateChannel {
        channel_id: [u8; 16],
        name: String,
        reply: Option<Reply>,
    },
    /// channels: Admin archives a channel. Records it archived and queues the
    /// directory.
    ArchiveChannel {
        channel_id: [u8; 16],
        reply: Option<Reply>,
    },
    /// channels: Join and leave a channel. `Prefs.SetChannelSubscription`, then
    /// the local update; with no reply (posting joins you) it is retried after
    /// a lost connection.
    SetChannelSubscription {
        channel_id: [u8; 16],
        subscribed: bool,
        reply: Option<Reply>,
    },
}

impl From<JobSpec> for Job {
    fn from(spec: JobSpec) -> Self {
        match spec {
            JobSpec::AddUser { user } => Job::AddUser { user, reply: None },
            JobSpec::RemoveUser { user } => Job::RemoveUser { user, reply: None },
            JobSpec::RemoveDevice { device } => Job::RemoveDevice {
                device,
                reply: None,
            },
            JobSpec::Readd {
                group_id,
                user,
                device,
                seen,
            } => Job::Readd {
                group_id,
                user,
                device,
                seen,
            },
            JobSpec::AddNew { user, device } => Job::AddNew { user, device },
            JobSpec::AddLinked { device } => Job::AddLinked { device },
            JobSpec::CommitServerRemoves { group_id } => Job::CommitServerRemoves { group_id },
            JobSpec::Rotate { group_id } => Job::Rotate { group_id },
            JobSpec::MembershipUpkeep { group_id } => Job::MembershipUpkeep { group_id },
            JobSpec::Rejoin { group_id } => Job::Rejoin { group_id },
            JobSpec::AddToDm {
                group_id,
                user,
                device,
            } => Job::AddToDm {
                group_id,
                user,
                device,
            },
            JobSpec::AddToGroup { group_id, user } => Job::AddToGroup {
                group_id,
                user,
                reply: None,
            },
            JobSpec::SetGroupAdmins { group_id, admins } => Job::SetGroupAdmins {
                group_id,
                admins,
                reply: None,
            },
            JobSpec::SetAutoReturn { group_id, on } => Job::SetAutoReturn {
                group_id,
                on,
                reply: None,
            },
            JobSpec::RecordRemovals => Job::RecordRemovals,
            JobSpec::SetInviters { inviters } => Job::SetInviters {
                inviters,
                reply: None,
            },
            JobSpec::RemoveFromGroup {
                group_id,
                user,
                after,
            } => Job::RemoveFromGroup {
                group_id,
                user,
                reply: None,
                after: after.map(|after| Box::new(Job::from(*after))),
            },
            JobSpec::UploadKeyPackages { remaining } => Job::UploadKeyPackages { remaining },
            JobSpec::RequestReadd {
                refused_seq,
                reason,
                wedged,
                group_id,
            } => Job::RequestReadd {
                refused_seq,
                reason,
                wedged,
                group_id,
            },
        }
    }
}

/// What preparing a job produced.
pub(super) enum Prepared {
    /// A staged commit and the devices its Welcome is for.
    Commit(StagedOwnCommit, Vec<pb::DeviceRef>),
    /// Nothing to send; the job is done.
    Nothing,
}

impl Job {
    /// Jobs that are the same whoever queued them, so one is enough.
    pub(crate) fn is_idempotent(&self) -> bool {
        matches!(
            self,
            Job::Readd { .. }
                | Job::AddNew { .. }
                | Job::AddLinked { .. }
                | Job::CommitServerRemoves { .. }
                | Job::Rotate { .. }
                | Job::MembershipUpkeep { .. }
                | Job::Rejoin { .. }
                | Job::UploadKeyPackages { .. }
                | Job::AddToDm { .. }
                | Job::CreateGameGroup { .. }
                | Job::RecordRemovals
        )
    }

    /// The group a job names to commit in; `None` for a lobby-only job (or
    /// no commit).
    pub(crate) fn group_id(&self) -> Option<&[u8]> {
        match self {
            Job::Readd { group_id, .. }
            | Job::AddToDm { group_id, .. }
            | Job::AddToGroup { group_id, .. }
            | Job::RemoveFromGroup { group_id, .. }
            | Job::SetGroupAdmins { group_id, .. }
            | Job::SetAutoReturn { group_id, .. }
            | Job::CommitServerRemoves { group_id }
            | Job::Rotate { group_id }
            | Job::MembershipUpkeep { group_id }
            | Job::Rejoin { group_id } => Some(group_id),
            _ => None,
        }
    }

    pub(crate) fn same_as(&self, other: &Job) -> bool {
        match (self, other) {
            (Job::AddNew { device: a, .. }, Job::AddNew { device: b, .. }) => a == b,
            (Job::AddLinked { device: a }, Job::AddLinked { device: b }) => a == b,
            (Job::UploadKeyPackages { .. }, Job::UploadKeyPackages { .. }) => true,
            (
                Job::CreateGameGroup {
                    parent_group_id: a, ..
                },
                Job::CreateGameGroup {
                    parent_group_id: b, ..
                },
            ) => a == b,
            (
                Job::Readd {
                    group_id: a,
                    device: x,
                    ..
                },
                Job::Readd {
                    group_id: b,
                    device: y,
                    ..
                },
            )
            | (
                Job::AddToDm {
                    group_id: a,
                    device: x,
                    ..
                },
                Job::AddToDm {
                    group_id: b,
                    device: y,
                    ..
                },
            ) => a == b && x == y,
            (
                Job::CommitServerRemoves { group_id: a },
                Job::CommitServerRemoves { group_id: b },
            )
            | (Job::Rotate { group_id: a }, Job::Rotate { group_id: b })
            | (Job::MembershipUpkeep { group_id: a }, Job::MembershipUpkeep { group_id: b })
            | (Job::Rejoin { group_id: a }, Job::Rejoin { group_id: b }) => a == b,
            _ => false,
        }
    }

    /// The recoverable record of this job's staged commit as data, or `None`
    /// for a job that never stages a commit (so never reaches the
    /// `outgoing_commit` row). Exhaustive over `Job`: adding a variant forces a
    /// decision here, and the `Some` arms are exactly the `Prepared::Commit` set.
    pub(crate) fn commit_spec(&self) -> Option<JobSpec> {
        Some(match self {
            Job::AddUser { user, .. } => JobSpec::AddUser { user: user.clone() },
            Job::RemoveUser { user, .. } => JobSpec::RemoveUser { user: user.clone() },
            Job::RemoveDevice { device, .. } => JobSpec::RemoveDevice { device: *device },
            Job::Readd {
                group_id,
                user,
                device,
                seen,
            } => JobSpec::Readd {
                group_id: group_id.clone(),
                user: user.clone(),
                device: *device,
                seen: seen.clone(),
            },
            Job::AddNew { user, device } => JobSpec::AddNew {
                user: user.clone(),
                device: *device,
            },
            Job::AddLinked { device } => JobSpec::AddLinked { device: *device },
            Job::CommitServerRemoves { group_id } => JobSpec::CommitServerRemoves {
                group_id: group_id.clone(),
            },
            Job::Rotate { group_id } => JobSpec::Rotate {
                group_id: group_id.clone(),
            },
            Job::MembershipUpkeep { group_id } => JobSpec::MembershipUpkeep {
                group_id: group_id.clone(),
            },
            Job::Rejoin { group_id } => JobSpec::Rejoin {
                group_id: group_id.clone(),
            },
            Job::AddToDm {
                group_id,
                user,
                device,
            } => JobSpec::AddToDm {
                group_id: group_id.clone(),
                user: user.clone(),
                device: *device,
            },
            Job::AddToGroup { group_id, user, .. } => JobSpec::AddToGroup {
                group_id: group_id.clone(),
                user: user.clone(),
            },
            Job::RemoveFromGroup {
                group_id,
                user,
                after,
                ..
            } => JobSpec::RemoveFromGroup {
                group_id: group_id.clone(),
                user: user.clone(),
                after: after.as_deref().and_then(Job::commit_spec).map(Box::new),
            },
            Job::SetGroupAdmins {
                group_id, admins, ..
            } => JobSpec::SetGroupAdmins {
                group_id: group_id.clone(),
                admins: admins.clone(),
            },
            Job::RecordRemovals => JobSpec::RecordRemovals,
            Job::SetInviters { inviters, .. } => JobSpec::SetInviters {
                inviters: inviters.clone(),
            },
            Job::SetAutoReturn { group_id, on, .. } => JobSpec::SetAutoReturn {
                group_id: group_id.clone(),
                on: *on,
            },
            // Jobs handled directly in `run_job`: they never stage a commit, so
            // they never reach `send_commit` or the `outgoing_commit` row.
            Job::CreateGroup { .. }
            | Job::UploadKeyPackages { .. }
            | Job::RequestReadd { .. }
            | Job::OpenDm { .. }
            | Job::CreateNamedGroup { .. }
            | Job::CreateGameGroup { .. }
            | Job::CloseGroup { .. }
            | Job::RemoveClosedDm { .. }
            | Job::SetMutePref { .. }
            | Job::PurgeBlob { .. }
            | Job::CreateChannel { .. }
            | Job::ArchiveChannel { .. }
            | Job::SetChannelSubscription { .. } => return None,
        })
    }

    /// The stored record of a staged commit, for the `outgoing_commit` row, so
    /// a restart can finish exactly this commit. An unexpected `None` yields an
    /// empty record, which [`super::step::resume`] rejects.
    pub(crate) fn stored_purpose(&self) -> String {
        self.commit_spec()
            .and_then(|spec| spec.stored_purpose())
            .unwrap_or_default()
    }

    /// A short, stable name for logs, total over every job (unlike the commit
    /// record, which exists only for commit-staging jobs).
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Job::CreateGroup { .. } => "create_group",
            Job::AddUser { .. } => "add_user",
            Job::RemoveUser { .. } => "remove_user",
            Job::RemoveDevice { .. } => "remove_device",
            Job::Readd { .. } => "readd",
            Job::AddNew { .. } => "add_new",
            Job::AddLinked { .. } => "add_linked",
            Job::CommitServerRemoves { .. } => "commit_server_removes",
            Job::Rotate { .. } => "rotate",
            Job::MembershipUpkeep { .. } => "membership_upkeep",
            Job::Rejoin { .. } => "rejoin",
            Job::UploadKeyPackages { .. } => "upload_key_packages",
            Job::RequestReadd { .. } => "request_readd",
            Job::OpenDm { .. } => "open_dm",
            Job::AddToDm { .. } => "dm_add",
            Job::CreateNamedGroup { .. } => "ng_create",
            Job::CreateGameGroup { .. } => "game_group_create",
            Job::AddToGroup { .. } => "ng_add",
            Job::RemoveFromGroup { .. } => "ng_remove",
            Job::SetGroupAdmins { .. } => "set_admins",
            Job::SetAutoReturn { .. } => "set_auto_return",
            Job::SetInviters { .. } => "set_inviters",
            Job::RecordRemovals => "record_removals",
            Job::CloseGroup { .. } => "ng_close",
            Job::RemoveClosedDm { .. } => "dm_remove",
            Job::SetMutePref { .. } => "mute",
            Job::PurgeBlob { .. } => "purge_blob",
            Job::CreateChannel { .. } => "channel_create",
            Job::ArchiveChannel { .. } => "channel_archive",
            Job::SetChannelSubscription { .. } => "channel_subscription",
        }
    }

    fn take_reply(&mut self) -> Option<Reply> {
        match self {
            Job::CreateGroup { reply }
            | Job::AddUser { reply, .. }
            | Job::RemoveUser { reply, .. }
            | Job::RemoveDevice { reply, .. }
            | Job::OpenDm { reply, .. }
            | Job::CreateNamedGroup { reply, .. }
            | Job::CreateGameGroup { reply, .. }
            | Job::AddToGroup { reply, .. }
            | Job::RemoveFromGroup { reply, .. }
            | Job::SetGroupAdmins { reply, .. }
            | Job::SetAutoReturn { reply, .. }
            | Job::SetInviters { reply, .. }
            | Job::CloseGroup { reply, .. }
            | Job::RemoveClosedDm { reply, .. }
            | Job::SetMutePref { reply, .. }
            | Job::CreateChannel { reply, .. }
            | Job::ArchiveChannel { reply, .. }
            | Job::SetChannelSubscription { reply, .. } => reply.take(),
            _ => None,
        }
    }

    /// Ends the job with `error`.
    pub(crate) fn fail(mut self, error: ClientError) {
        // A removal chained to this one cannot run now: it fails too.
        if let Job::RemoveFromGroup { after, reply, .. } = &mut self
            && reply.is_none()
            && let Some(after) = after.take()
        {
            after.fail(error);
            return;
        }
        match self.take_reply() {
            Some(reply) => {
                let _ = reply.send(Err(error));
            }
            None => tracing::warn!(job = self.label(), %error, "job failed"),
        }
    }

    /// self-rejoin: Return setting. The connection is gone: tells the user of a
    /// changed setting that it was not changed, and makes the job do nothing if
    /// it comes up again.
    pub(super) fn give_up_offline(&mut self) {
        if let Job::SetAutoReturn { reply, .. } = self
            && let Some(reply) = reply.take()
        {
            let _ = reply.send(Err(ClientError::Offline));
        }
    }

    fn succeed(mut self) {
        // A chained job still has to run: the caller queues it (see `finish`).
        if let Some(reply) = self.take_reply() {
            let _ = reply.send(Ok(()));
        }
    }
}

impl Engine {
    pub(super) async fn run_job(&mut self, job: Job) -> Result<(), EngineError> {
        match job {
            Job::CreateGroup { .. } => {
                let result = self.create_group().await;
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::OpenDm { ref peer, .. } => {
                let peer = peer.clone();
                let result = self.open_dm(&peer).await;
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::CreateNamedGroup { .. } => {
                let result = self.create_named_group(&job).await;
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::CreateGameGroup {
                ref parent_group_id,
                ref reply,
            } => {
                let parent_group_id = parent_group_id.clone();
                let retry = reply.is_none();
                match self.create_game_group(&parent_group_id).await {
                    Ok(()) => job.succeed(),
                    Err(ClientError::Net(NetError::Connect(_)) | ClientError::Offline) if retry => {
                        self.jobs.push_back(job);
                    }
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::CloseGroup { ref group_id, .. } => {
                let group_id = group_id.clone();
                let result = self.close_named_group(&group_id).await;
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::SetMutePref {
                scope,
                ref group_id,
                muted,
                ..
            } => {
                let group_id = group_id.clone();
                let result = self.set_mute_pref(scope, &group_id, muted).await;
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::RemoveClosedDm { ref group_id, .. } => {
                let group_id = group_id.clone();
                let result = self.remove_closed_dm(&group_id).await;
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::CreateChannel {
                channel_id,
                ref name,
                ..
            } => {
                let name = name.clone();
                let result = self.create_channel(channel_id, &name).await;
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::ArchiveChannel { channel_id, .. } => {
                let result = self.archive_channel(channel_id);
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::SetChannelSubscription {
                channel_id,
                subscribed,
                ref reply,
            } => {
                let retry = reply.is_none();
                match self.set_channel_subscription(channel_id, subscribed).await {
                    Ok(()) => job.succeed(),
                    Err(ClientError::Net(NetError::Connect(_)) | ClientError::Offline) if retry => {
                        self.jobs.push_back(job);
                    }
                    Err(error) => job.fail(error),
                }
                Ok(())
            }
            Job::Rejoin { group_id } => self.rejoin(group_id).await,
            Job::PurgeBlob { group_id, blob_id } => {
                if let Err(error) = self.purge_blob(&group_id, &blob_id).await {
                    tracing::warn!(%error, "could not purge a deleted blob");
                }
                Ok(())
            }
            Job::RequestReadd {
                refused_seq,
                reason,
                wedged,
                group_id,
            } => {
                if let Err(error) = self
                    .request_readd(refused_seq, &reason, wedged, &group_id)
                    .await
                {
                    tracing::warn!(%error, "asking to be added again failed");
                    if matches!(
                        error,
                        ClientError::Net(NetError::Connect(_)) | ClientError::Offline
                    ) {
                        self.push_job(Job::RequestReadd {
                            refused_seq,
                            reason,
                            wedged,
                            group_id,
                        });
                    }
                }
                Ok(())
            }
            Job::UploadKeyPackages { remaining } => {
                if let Err(error) = self.upload_key_packages(remaining).await {
                    tracing::warn!(%error, "KeyPackage upload failed");
                    if matches!(
                        error,
                        ClientError::Net(NetError::Connect(_)) | ClientError::Offline
                    ) {
                        self.push_job(Job::UploadKeyPackages { remaining });
                    }
                }
                Ok(())
            }
            job => {
                let prepared = self.prepare(&job).await;
                match prepared {
                    Ok(Prepared::Commit(staged, recipients)) => {
                        self.send_commit(job, staged, recipients).await
                    }
                    Ok(Prepared::Nothing) => {
                        self.finish(job).await;
                        Ok(())
                    }
                    // Not ready yet (a linked device without KeyPackages):
                    // the next poll queues it again.
                    Err(ClientError::NotYet) => Ok(()),
                    Err(ClientError::Offline) => {
                        // Try again once reconnected.
                        self.jobs.push_front(job);
                        Ok(())
                    }
                    Err(error) => {
                        job.fail(error);
                        Ok(())
                    }
                }
            }
        }
    }

    /// What to do after the server accepted a job's commit (or the job needed
    /// none).
    pub(super) async fn finish(&mut self, mut job: Job) {
        match job {
            Job::RemoveUser {
                ref user,
                ref mut reply,
            } => {
                // multi-group: Removing a user. Every named group the user is
                // in loses their devices first, one commit at a time.
                if let Some(group_id) = self.named_group_with(user) {
                    let user = user.clone();
                    let reply = reply.take();
                    self.jobs.push_front(Job::RemoveFromGroup {
                        group_id,
                        user: user.clone(),
                        reply: None,
                        after: Some(Box::new(Job::RemoveUser { user, reply })),
                    });
                    return;
                }
                let result = self.admin_remove_user(user).await;
                match result {
                    Ok(()) => job.succeed(),
                    Err(error) => job.fail(error),
                }
            }
            Job::MembershipUpkeep { ref group_id } => {
                // A device that lost its old entry just now is paused next.
                if self.step.owed_upkeep.contains_key(group_id) {
                    self.push_job(Job::MembershipUpkeep {
                        group_id: group_id.clone(),
                    });
                }
            }
            Job::AddLinked { device } => {
                if let Err(error) = self.store().remove_pending_link(&device) {
                    tracing::warn!(%error, "cannot clear a pending link");
                }
                // multi-group: Named group membership. A member adds their own
                // new device to the named groups they are in too.
                let named: Vec<Vec<u8>> = self
                    .side_groups()
                    .filter(|(_, group)| mls_group::is_named_like(group.extensions()))
                    .map(|(group_id, _)| group_id.clone())
                    .collect();
                for group_id in named {
                    self.push_job(Job::AddToDm {
                        group_id,
                        user: self.user(),
                        device,
                    });
                }
            }
            Job::RemoveFromGroup {
                ref mut after,
                ref mut reply,
                ..
            } => {
                let next = after.take();
                if let Some(reply) = reply.take() {
                    let _ = reply.send(Ok(()));
                }
                if let Some(next) = next {
                    self.jobs.push_front(*next);
                }
            }
            Job::AddNew { .. } | Job::AddUser { .. } => {
                // invite-verified-identity: the owner's device gives somebody it
                // added their badge. Best effort: it never fails the add.
                self.settle_badges().await;
                job.succeed();
            }
            job => job.succeed(),
        }
    }

    /// Signs, uploads and caches a `VERIFIED_IDENTITY` attestation for
    /// `subject` with `method`, binding the subject's currently pinned identity
    /// key. Returns `Ok(())` and does nothing when a verified attestation for
    /// the current key is already cached. The caller holds the admin identity
    /// key (`identity`).
    pub(super) async fn mint_attestation(
        &self,
        identity: &SigningKey,
        subject: &UserId,
        method: protocol::invite_verified_identity::AttestationMethod,
    ) -> Result<(), ClientError> {
        use protocol::invite_verified_identity::AttestationKind;

        let subject_id = subject.to_string();
        let Some(pinned) = self.store().pinned_identity_key(&subject_id)? else {
            // Not pinned yet (nothing to attest to).
            return Ok(());
        };
        // Minting is idempotent and never weakens the badge. A verified
        // attestation already binding this exact key covers the INVITE tier, so
        // an INVITE mint is a no-op; a CHALLENGE mint still upgrades an
        // INVITE-tier record and only no-ops once it is already CHALLENGE-tier.
        if let Some(cached) = self.store().cached_attestation(&subject_id)?
            && cached.subject_identity_key == pinned.key
            && cached.kind == i64::from(pb::AttestationKind::VerifiedIdentity as i32)
        {
            let already_challenge =
                cached.method == i64::from(pb::AttestationMethod::Challenge as i32);
            let skip = match method {
                protocol::invite_verified_identity::AttestationMethod::Invite => true,
                protocol::invite_verified_identity::AttestationMethod::Challenge => {
                    already_challenge
                }
            };
            if skip {
                return Ok(());
            }
        }
        self.put_attestation(
            identity,
            subject,
            &pinned.key,
            AttestationKind::VerifiedIdentity,
            Some(method),
        )
        .await?;
        tracing::info!(user = %subject, "minted a verified-identity attestation");
        Ok(())
    }

    /// invite-verified-identity: Admin revokes a badge, here of somebody who left
    /// the lobby: it would let them bring a newcomer into a false one.
    pub(super) async fn revoke_attestation(
        &self,
        identity: &SigningKey,
        subject: &UserId,
    ) -> Result<(), ClientError> {
        use protocol::invite_verified_identity::AttestationKind;

        // A badge the server answered with an error may be out there all the same,
        // so one is revoked for the pinned key even if this device has none.
        let name = subject.to_string();
        let key = match self.store().cached_attestation(&name)? {
            Some(badge)
                if badge.kind == i64::from(pb::AttestationKind::VerifiedIdentity as i32) =>
            {
                Some(badge.subject_identity_key)
            }
            Some(_) => None,
            None => self
                .store()
                .pinned_identity_key(&name)?
                .map(|pinned| pinned.key),
        };
        let Some(key) = key else {
            return Ok(());
        };
        self.put_attestation(identity, subject, &key, AttestationKind::Revoked, None)
            .await?;
        tracing::info!(user = %subject, "revoked a verified-identity attestation");
        Ok(())
    }

    async fn put_attestation(
        &self,
        identity: &SigningKey,
        subject: &UserId,
        subject_key: &[u8],
        kind: protocol::invite_verified_identity::AttestationKind,
        method: Option<protocol::invite_verified_identity::AttestationMethod>,
    ) -> Result<(), ClientError> {
        let issued_at = self
            .now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let attestation = crate::verified_identity::signed_attestation(
            identity,
            &self.user(),
            subject,
            subject_key,
            kind,
            method,
            issued_at,
        );
        let session = self.session().map_err(ClientError::from)?;
        session
            .conn()
            .admin()
            .put_attestation(session.request(pb::PutAttestationRequest {
                attestation: Some(attestation.clone()),
            })?)
            .await
            .map_err(NetError::from)?;
        if let Some(cached) = crate::verified_identity::cached_from_pb(&attestation) {
            self.store().cache_attestation(&cached)?;
        }
        Ok(())
    }

    async fn admin_remove_user(&self, user: &UserId) -> Result<(), ClientError> {
        let session = self.session().map_err(ClientError::from)?;
        session
            .conn()
            .admin()
            .remove_user(session.request(pb::RemoveUserRequest {
                user_id: Some(user.to_pb()),
            })?)
            .await
            .map_err(NetError::from)?;
        tracing::info!(user = %user, "removed a user");
        Ok(())
    }

    /// Stages a commit in the main group in a store transaction; reloads
    /// the group if it fails.
    pub(super) fn stage(&mut self, plan: CommitPlan) -> Result<StagedOwnCommit, ClientError> {
        let group_id = self.main_id().ok_or(ClientError::NoGroup)?;
        self.stage_in(&group_id, plan)
    }

    /// [`Engine::stage`] in the group `group_id` (change `dms`).
    pub(super) fn stage_in(
        &mut self,
        group_id: &[u8],
        plan: CommitPlan,
    ) -> Result<StagedOwnCommit, ClientError> {
        if self.paused_here(group_id) {
            return Err(ClientError::Stalled(
                "this device was paused and is coming back".into(),
            ));
        }
        let store = std::sync::Arc::clone(&self.shared.store);
        let signer = self.keys.mls_signer();
        let Some(group) = self.groups.get_mut(group_id) else {
            return Err(ClientError::NoGroup);
        };
        let staged = store.transaction(|| -> Result<StagedOwnCommit, EngineError> {
            Ok(membership::stage(group, store.mls(), &signer, plan)?)
        });
        match staged {
            Ok(staged) => Ok(staged),
            Err(error) => {
                self.reload_group_in(group_id).map_err(ClientError::from)?;
                Err(error.into())
            }
        }
    }

    /// `Keys.FetchKeyPackages` for `user`, optionally only `devices`.
    async fn fetch(
        &self,
        user: &UserId,
        devices: &[DeviceId],
    ) -> Result<Option<pb::FetchKeyPackagesResponse>, ClientError> {
        self.fetch_in(user, devices, &[]).await
    }

    /// [`Engine::fetch`] for the DM `group_id` (key-directory: KeyPackage
    /// fetch, change `dms`): only KeyPackages that list `0xF0A2`. Empty
    /// `group_id`: for the main group.
    pub(super) async fn fetch_in(
        &self,
        user: &UserId,
        devices: &[DeviceId],
        group_id: &[u8],
    ) -> Result<Option<pb::FetchKeyPackagesResponse>, ClientError> {
        let session = self.session().map_err(ClientError::from)?;
        let response = session
            .conn()
            .keys()
            .fetch_key_packages(session.request(pb::FetchKeyPackagesRequest {
                user_id: Some(user.to_pb()),
                device_ids: devices.iter().map(|d| d.to_vec()).collect(),
                group_id: group_id.to_vec(),
            })?)
            .await;
        match response {
            Ok(response) => Ok(Some(response.into_inner())),
            Err(status) if status.code() == tonic::Code::NotFound => Ok(None),
            Err(status) => Err(NetError::from(status).into()),
        }
    }

    /// The KeyPackages in `response` whose certificates chain to the identity
    /// key the fetch returned, with their devices, kept where `keep` accepts
    /// the device. One entry failing the check fails them all.
    pub(super) fn verified_key_packages(
        &self,
        user: &UserId,
        response: &pb::FetchKeyPackagesResponse,
        keep: impl Fn(&DeviceId) -> bool,
    ) -> Result<Vec<(KeyPackage, pb::DeviceRef)>, ClientError> {
        let mut checked = Vec::new();
        for entry in &response.devices {
            let (key_package, cert) = check_fetched(
                self.store().mls(),
                &response.identity_public_key,
                user,
                entry,
            )
            .map_err(|problem| ClientError::Certificate(problem.to_string()))?;
            if keep(&cert.device_id) {
                checked.push((key_package, device_ref(user, &cert.device_id)));
            }
        }
        Ok(checked)
    }

    /// Checks fetched KeyPackages of `user` against the identity key the
    /// fetch returned, after pinning it (key-directory: Clients verify the
    /// identity chain). Devices already in `group` are left out, and so are
    /// paused ones, which come back by themselves or after a person agreed
    /// ([`Job::Readd`]).
    fn checked_key_packages(
        &self,
        group: &MlsGroup,
        user: &UserId,
        response: &pb::FetchKeyPackagesResponse,
    ) -> Result<Vec<(KeyPackage, pb::DeviceRef)>, ClientError> {
        self.check_pin(
            user,
            &response.identity_public_key,
            AccountClass::from_wire(response.account_class),
        )?;
        self.verified_key_packages(user, response, |device| {
            leaf_of(group, device).is_none() && !is_paused(group, device)
        })
    }

    /// Warns about a changed key of somebody whose key is pinned.
    fn check_pin_if_known(
        &self,
        user: &UserId,
        response: &pb::FetchKeyPackagesResponse,
    ) -> Result<(), ClientError> {
        if self
            .store()
            .pinned_identity_key(&user.to_string())?
            .is_none()
        {
            return Ok(());
        }
        self.check_pin(
            user,
            &response.identity_public_key,
            AccountClass::from_wire(response.account_class),
        )
    }

    /// The KeyPackages in `response` of devices that are not in the lobby yet.
    /// Nothing is pinned: whether they may come in is [`Engine::admit`]'s answer.
    fn newcomers_for_lobby(
        &self,
        user: &UserId,
        response: &pb::FetchKeyPackagesResponse,
    ) -> Result<Vec<(KeyPackage, pb::DeviceRef)>, ClientError> {
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        self.verified_key_packages(user, response, |device| {
            leaf_of(group, device).is_none() && !is_paused(group, device)
        })
    }

    /// [`Engine::checked_key_packages`] for the lobby.
    fn checked_for_lobby(
        &self,
        user: &UserId,
        response: &pb::FetchKeyPackagesResponse,
    ) -> Result<Vec<(KeyPackage, pb::DeviceRef)>, ClientError> {
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        self.checked_key_packages(group, user, response)
    }

    async fn prepare(&mut self, job: &Job) -> Result<Prepared, ClientError> {
        match job {
            Job::AddUser { user, .. } => self.prepare_add_user(user).await,
            Job::RemoveUser { user, .. } => self.prepare_remove_user(user),
            Job::RemoveDevice { device, .. } => self.prepare_remove_device(device),
            Job::Readd {
                group_id,
                user,
                device,
                seen,
            } => {
                self.prepare_readd(group_id, user, device, seen.as_ref())
                    .await
            }
            Job::AddNew { user, device } => self.prepare_add_new(user, device).await,
            Job::AddLinked { device } => self.prepare_add_linked(device).await,
            Job::CommitServerRemoves { group_id } => self.prepare_server_removes(group_id),
            Job::Rotate { group_id } => self.prepare_rotate(group_id),
            Job::MembershipUpkeep { group_id } => self.prepare_upkeep(group_id),
            Job::AddToDm {
                group_id,
                user,
                device,
            } => self.prepare_add_to_dm(group_id, user, device).await,
            Job::AddToGroup { group_id, user, .. } => {
                self.prepare_add_to_group(group_id, user).await
            }
            Job::RemoveFromGroup { group_id, user, .. } => {
                self.prepare_remove_from_group(group_id, user)
            }
            Job::SetGroupAdmins {
                group_id, admins, ..
            } => self.prepare_set_group_admins(group_id, admins),
            Job::SetAutoReturn {
                group_id,
                on,
                reply: Some(_),
            } => self.prepare_set_auto_return(group_id, *on),
            Job::SetAutoReturn { reply: None, .. } => Ok(Prepared::Nothing),
            Job::SetInviters { inviters, .. } => self.prepare_set_inviters(inviters),
            Job::RecordRemovals => self.prepare_record_removals(),
            Job::CreateGroup { .. }
            | Job::CreateNamedGroup { .. }
            | Job::CreateGameGroup { .. }
            | Job::Rejoin { .. }
            | Job::CloseGroup { .. }
            | Job::RemoveClosedDm { .. }
            | Job::SetMutePref { .. }
            | Job::UploadKeyPackages { .. }
            | Job::RequestReadd { .. }
            | Job::PurgeBlob { .. }
            | Job::CreateChannel { .. }
            | Job::ArchiveChannel { .. }
            | Job::SetChannelSubscription { .. }
            | Job::OpenDm { .. } => Ok(Prepared::Nothing),
        }
    }

    async fn prepare_add_user(&mut self, user: &UserId) -> Result<Prepared, ClientError> {
        self.require_lobby_admin()?;
        self.usable_group()?;
        let Some(response) = self.fetch(user, &[]).await? else {
            return Err(ClientError::UnknownUser(user.clone()));
        };
        self.check_add_class(user, &response, &[])?;
        let checked = self.newcomers_for_lobby(user, &response)?;
        if checked.is_empty() {
            let all_in = !response.devices.is_empty();
            return if all_in {
                Ok(Prepared::Nothing)
            } else {
                Err(ClientError::NoKeyPackages(user.clone()))
            };
        }
        if !self.is_followed().await? {
            return Err(ClientError::NoBadge);
        }
        let newcomers: Vec<_> = checked.iter().map(|(package, _)| package).collect();
        let Some(proof) = self.admit(user, &response.identity_public_key, &newcomers)? else {
            return Err(ClientError::NotProven(user.clone()));
        };
        let (adds, recipients): (Vec<_>, Vec<_>) = checked.into_iter().unzip();
        // reinvite-user: Re-key evicts the user's old group leaves. If
        // this add re-admits a re-keyed user, drop their stale leaves
        // (certificates that no longer verify against the new pinned
        // key) in the same COMMIT, so no epoch holds both leaves. A
        // normal add of a user with no stale leaves removes nothing.
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        let removes = stale_leaves(group, user, &response.identity_public_key);
        let staged = self.stage(CommitPlan {
            adds,
            removes,
            proof,
            ..Default::default()
        })?;
        Ok(Prepared::Commit(staged, recipients))
    }

    fn prepare_remove_user(&mut self, user: &UserId) -> Result<Prepared, ClientError> {
        self.require_lobby_admin()?;
        self.usable_group()?;
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        let pending = pending_removals(group);
        let removes: Vec<LeafNodeIndex> = leaves_of_user(group, user)
            .into_iter()
            .map(|(leaf, _)| leaf)
            .filter(|leaf| !pending.contains(leaf))
            .collect();
        if removes.is_empty()
            && !has_paused_device(group, user)
            && !membership::has_pending_server_removes(group, self.server_index())
        {
            return Ok(Prepared::Nothing);
        }
        let staged = self.stage(CommitPlan {
            removes,
            context: self.context_with_removals(Some(user))?,
            paused: PausePlan {
                drop_users: vec![user.clone()],
                ..Default::default()
            },
            ..Default::default()
        })?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    fn prepare_remove_device(&mut self, device: &DeviceId) -> Result<Prepared, ClientError> {
        self.usable_group()?;
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        let leaf = leaf_of(group, device).map(LeafNodeIndex::new);
        if leaf.map_or(!is_paused(group, device), |leaf| {
            pending_removals(group).contains(&leaf)
        }) {
            return Ok(Prepared::Nothing);
        }
        let staged = self.stage(CommitPlan {
            removes: leaf.into_iter().collect(),
            paused: PausePlan {
                drop: vec![*device],
                ..Default::default()
            },
            ..Default::default()
        })?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    async fn prepare_add_new(
        &mut self,
        user: &UserId,
        device: &DeviceId,
    ) -> Result<Prepared, ClientError> {
        self.usable_group()?;
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        if leaf_of(group, device).is_some() {
            // Another admin device added it first (it lost the race
            // with STALE_EPOCH and caught up), or it is in already.
            tracing::info!("the new device is already a member; nothing to add");
            return Ok(Prepared::Nothing);
        }
        // invite-proof: Any member's device lets in an invited person, with a
        // commit that does nothing else: what the server wants removed goes
        // first.
        let is_admin = self.lobby_admin();
        if !is_admin && !pending_removals(group).is_empty() {
            let group_id = group.group_id().as_slice().to_vec();
            if matches!(
                self.server_removes(group, self.server_index()),
                ServerRemoves::Commit
            ) {
                self.push_job(Job::CommitServerRemoves { group_id });
                self.push_job(Job::AddNew {
                    user: user.clone(),
                    device: *device,
                });
            }
            return Ok(Prepared::Nothing);
        }
        let Some(response) = self.fetch(user, &[*device]).await? else {
            return Ok(Prepared::Nothing);
        };
        self.check_add_class(user, &response, &[])?;
        let checked = self.newcomers_for_lobby(user, &response)?;
        let wanted = device.to_vec();
        let Some((key_package, recipient)) = checked
            .into_iter()
            .find(|(_, recipient)| recipient.device_id == wanted)
        else {
            return Ok(Prepared::Nothing);
        };
        if !self.is_followed().await? {
            tracing::info!("this user has no badge yet; somebody else adds the new device");
            return Ok(Prepared::Nothing);
        }
        // A changed key fails with IdentityKeyChanged (after the warning event)
        // and the add waits for the admin to accept it.
        let Some(proof) = self.admit(user, &response.identity_public_key, &[&key_package])? else {
            return Ok(Prepared::Nothing);
        };
        // reinvite-user: Re-key evicts the user's old group leaves. When
        // the JoinNotice is for a re-keyed user, Remove their stale
        // leaves (certificates that no longer verify against the new
        // pinned key) in the same COMMIT as the Add. A first-time join
        // with no prior leaves removes nothing.
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        let removes = if is_admin {
            stale_leaves(group, user, &response.identity_public_key)
        } else {
            Vec::new()
        };
        let staged = self.stage(CommitPlan {
            adds: vec![key_package],
            removes,
            proof,
            ..Default::default()
        })?;
        Ok(Prepared::Commit(staged, vec![recipient]))
    }

    async fn prepare_add_linked(&mut self, device: &DeviceId) -> Result<Prepared, ClientError> {
        if self.main_group().is_none() || self.store().group()?.is_none() {
            // No group yet: it stays pending until there is one.
            return Err(ClientError::NotYet);
        }
        self.usable_group()?;
        let group = self.main_group().ok_or(ClientError::NoGroup)?;
        if leaf_of(group, device).is_some() {
            self.store().remove_pending_link(device)?;
            return Ok(Prepared::Nothing);
        }
        let user = self.user();
        let Some(response) = self.fetch(&user, &[*device]).await? else {
            // Revoked meanwhile.
            self.store().remove_pending_link(device)?;
            return Ok(Prepared::Nothing);
        };
        if response.devices.is_empty() {
            // No KeyPackages yet: the next poll tries again. Keep it
            // pending by not finishing the link.
            return Err(ClientError::NotYet);
        }
        let checked = self.checked_for_lobby(&user, &response)?;
        let (adds, recipients): (Vec<_>, Vec<_>) = checked.into_iter().unzip();
        if adds.is_empty() {
            return Ok(Prepared::Nothing);
        }
        let staged = self.stage(CommitPlan {
            adds,
            ..Default::default()
        })?;
        Ok(Prepared::Commit(staged, recipients))
    }

    /// group-membership: Liveness never ends a membership. Every server Remove
    /// is of a revoked / re-keyed leaf (inactivity issues none), so any member
    /// commits it; the one it refuses is of its own leaf, so a server cannot
    /// trick it into evicting itself. In the lobby only a usable group commits.
    fn prepare_server_removes(&mut self, group_id: &[u8]) -> Result<Prepared, ClientError> {
        if self.is_main(group_id) {
            self.usable_group()?;
        }
        if self.readd_takes_removes(group_id) {
            self.push_job(Job::CommitServerRemoves {
                group_id: group_id.to_vec(),
            });
            return Ok(Prepared::Nothing);
        }
        let server = self.server_index_in(group_id);
        let Some(group) = self.group_ref(group_id) else {
            return Ok(Prepared::Nothing);
        };
        match self.server_removes(group, server) {
            ServerRemoves::Nothing => return Ok(Prepared::Nothing),
            ServerRemoves::RefuseOwnLeaf => {
                tracing::warn!("refusing to commit a server Remove of our own leaf");
                return Ok(Prepared::Nothing);
            }
            ServerRemoves::Commit => {}
        }
        let staged = self.stage_in(group_id, CommitPlan::default())?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    /// group-membership: Own leaf rotation, once due in `group_id` and only in
    /// a group this device still follows.
    fn prepare_rotate(&mut self, group_id: &[u8]) -> Result<Prepared, ClientError> {
        let updated_at = if self.is_main(group_id) {
            self.usable_group()?;
            let Some(row) = self.store().group()? else {
                return Ok(Prepared::Nothing);
            };
            row.own_leaf_updated_at
        } else {
            let Some(dm) = self.store().dm_by_group(group_id)? else {
                return Ok(Prepared::Nothing);
            };
            if self.side_group(group_id).is_none() || dm.state.stalled.is_some() {
                return Ok(Prepared::Nothing);
            }
            dm.state.own_leaf_updated_at
        };
        // The same rule as the upkeep that queued this job: a leaf without the
        // core's current markers is due however fresh it is.
        let leaf_current = self
            .group_ref(group_id)
            .is_none_or(crate::mls::group::own_leaf_is_current);
        if !crate::keys::own_leaf_due(updated_at, self.now(), leaf_current) {
            tracing::debug!("own leaf is current and fresh; nothing to rotate");
            return Ok(Prepared::Nothing);
        }
        let staged = self.stage_in(
            group_id,
            CommitPlan {
                force_path: true,
                ..Default::default()
            },
        )?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    /// device-pause: A quiet device is paused; self-rejoin: Return limit. What is
    /// left of the server's last ask, against the group as it is now.
    fn prepare_upkeep(&mut self, group_id: &[u8]) -> Result<Prepared, ClientError> {
        let Some(paused) = self.owed_plan(group_id)? else {
            self.step.owed_upkeep.remove(group_id);
            return Ok(Prepared::Nothing);
        };
        let staged = self.stage_in(
            group_id,
            CommitPlan {
                paused,
                ..Default::default()
            },
        )?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    async fn prepare_add_to_dm(
        &mut self,
        group_id: &[u8],
        user: &UserId,
        device: &DeviceId,
    ) -> Result<Prepared, ClientError> {
        let Some(group) = self.side_group(group_id) else {
            // Closed, or not joined (yet): nothing to add to.
            return Ok(Prepared::Nothing);
        };
        // The server names a member's new device. A paused one comes back by
        // itself or is asked about, and in a group whose admins choose its
        // members, somebody with no device there is not added on its word.
        let chosen = matches!(
            mls_group::kind_of(group.extensions()),
            GroupKind::Named | GroupKind::Game
        );
        if is_paused(group, device) || (chosen && !member_users(group).contains(user)) {
            tracing::info!("the device does not join on the server's word");
            return Ok(Prepared::Nothing);
        }
        // invite-proof: a person not in the channels group yet is one the lobby
        // knows.
        let stranger = mls_group::kind_of(group.extensions()) == GroupKind::Channels
            && !member_users(group).contains(user);
        let current = leaf_fingerprint(group, device);
        let pending = pending_removals(group);
        if let Some((leaf, _)) = &current
            && !pending.contains(leaf)
        {
            tracing::info!("the device is in the DM already; nothing to add");
            return Ok(Prepared::Nothing);
        }
        let Some(response) = self.fetch_in(user, &[*device], group_id).await? else {
            return Ok(Prepared::Nothing);
        };
        self.check_add_class(user, &response, group_id)?;
        if stranger && !self.vouched(user, &response.identity_public_key)? {
            tracing::info!(user = %user, "a person not in the lobby waits for it first");
            self.adds_waiting.retain(|job| {
                !matches!(job, Job::AddToDm { group_id: g, device: d, .. } if g == group_id && d == device)
            });
            self.adds_waiting.push(Job::AddToDm {
                group_id: group_id.to_vec(),
                user: user.clone(),
                device: *device,
            });
            return Ok(Prepared::Nothing);
        }
        self.check_pin(
            user,
            &response.identity_public_key,
            AccountClass::from_wire(response.account_class),
        )?;
        let Some((key_package, recipient)) = self
            .verified_key_packages(user, &response, |id| id == device)?
            .into_iter()
            .next_back()
        else {
            return Ok(Prepared::Nothing);
        };
        // The server's pending Remove of an old leaf goes in by
        // reference (the stage consumes the proposal store).
        let staged = self.stage_in(
            group_id,
            CommitPlan {
                adds: vec![key_package],
                ..Default::default()
            },
        )?;
        Ok(Prepared::Commit(staged, vec![recipient]))
    }

    async fn prepare_add_to_group(
        &mut self,
        group_id: &[u8],
        user: &UserId,
    ) -> Result<Prepared, ClientError> {
        if self.side_group(group_id).is_none() {
            return Err(ClientError::NoSuchChat);
        }
        self.require_admin_in(group_id)?;
        // no-games: Admin devices do not add opted-out members to game groups.
        if self
            .side_group(group_id)
            .is_some_and(|g| mls_group::is_game(g.extensions()))
            && self
                .store()
                .profile(&user.to_string())?
                .and_then(|p| p.games_off)
                .unwrap_or(false)
        {
            return Err(ClientError::UserGamesOff(user.clone()));
        }
        let Some(response) = self.fetch_in(user, &[], group_id).await? else {
            return Err(ClientError::UnknownUser(user.clone()));
        };
        self.check_add_class(user, &response, group_id)?;
        // invite-proof: a person of this server is one the lobby knows.
        if user.server_id == self.account.server_id
            && !self.vouched(user, &response.identity_public_key)?
        {
            self.check_pin_if_known(user, &response)?;
            return Err(ClientError::NotProven(user.clone()));
        }
        let group = self.side_group(group_id).ok_or(ClientError::NoSuchChat)?;
        let checked = self.checked_key_packages(group, user, &response)?;
        if checked.is_empty() {
            return if response.devices.is_empty() {
                Err(ClientError::NoKeyPackages(user.clone()))
            } else {
                Ok(Prepared::Nothing)
            };
        }
        let (adds, recipients): (Vec<_>, Vec<_>) = checked.into_iter().unzip();
        // reinvite-user: Re-key evicts the user's old group leaves — in
        // named groups too. When the admin re-adds a re-keyed user to a
        // named group, drop their stale leaves there (certificates that
        // no longer verify against the new pinned key) in the same
        // COMMIT. A normal add removes nothing.
        let group = self.side_group(group_id).ok_or(ClientError::NoSuchChat)?;
        let removes = stale_leaves(group, user, &response.identity_public_key);
        let staged = self.stage_in(
            group_id,
            CommitPlan {
                adds,
                removes,
                ..Default::default()
            },
        )?;
        Ok(Prepared::Commit(staged, recipients))
    }

    fn prepare_remove_from_group(
        &mut self,
        group_id: &[u8],
        user: &UserId,
    ) -> Result<Prepared, ClientError> {
        if self.side_group(group_id).is_none() {
            return Ok(Prepared::Nothing);
        }
        self.require_admin_in(group_id)?;
        let Some(group) = self.side_group(group_id) else {
            return Ok(Prepared::Nothing);
        };
        let pending = pending_removals(group);
        let removes: Vec<LeafNodeIndex> = leaves_of_user(group, user)
            .into_iter()
            .map(|(leaf, _)| leaf)
            .filter(|leaf| !pending.contains(leaf))
            .collect();
        if removes.is_empty() && !has_paused_device(group, user) {
            return Ok(Prepared::Nothing);
        }
        let staged = self.stage_in(
            group_id,
            CommitPlan {
                removes,
                paused: PausePlan {
                    drop_users: vec![user.clone()],
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    /// admin-roles: Group admins change their group's admin set. One
    /// GroupContextExtensions commit replacing `0xF0A1` with `admins`; the
    /// server refuses it while a member's app is older than version 6 and
    /// the set has more than one admin.
    fn prepare_set_group_admins(
        &mut self,
        group_id: &[u8],
        admins: &[UserId],
    ) -> Result<Prepared, ClientError> {
        let Some(group) = self.groups.get(group_id) else {
            return Err(ClientError::NoSuchChat);
        };
        if mls_group::kind_of(group.extensions()) == protocol::group_membership::GroupKind::Dm {
            return Err(ClientError::NoSuchChat);
        }
        self.require_admin_in(group_id)?;
        let mut admins: Vec<String> = admins.iter().map(ToString::to_string).collect();
        admins.sort();
        admins.dedup();
        if admins.is_empty() {
            return Err(ClientError::LastAdmin);
        }
        let group = self.groups.get(group_id).ok_or(ClientError::NoSuchChat)?;
        if mls_group::admin_set(group.extensions()).as_deref() == Some(admins.as_slice()) {
            return Ok(Prepared::Nothing);
        }
        let context = mls_group::with_admin_set(group.extensions(), &admins)?;
        let staged = self.stage_in(
            group_id,
            CommitPlan {
                context: Some(context),
                ..Default::default()
            },
        )?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    fn prepare_set_auto_return(
        &mut self,
        group_id: &[u8],
        on: bool,
    ) -> Result<Prepared, ClientError> {
        let group = self.group_ref(group_id).ok_or(ClientError::NoSuchChat)?;
        if mls_group::kind_of(group.extensions()) == GroupKind::Dm {
            return Err(ClientError::NoSuchChat);
        }
        self.require_admin_in(group_id)?;
        if self.paused_here(group_id) {
            return Err(ClientError::Stalled("this device is paused there".into()));
        }
        if !mls_group::every_leaf_pauses(group.public_group()) {
            return Err(ClientError::MemberAppTooOld);
        }
        let paused = mls_group::paused_set(group.extensions())
            .map_err(|e| crate::mls::MlsError::new("the paused list", e))?;
        if paused.auto_return == on {
            return Ok(Prepared::Nothing);
        }
        let staged = self.stage_in(
            group_id,
            CommitPlan {
                paused: PausePlan {
                    auto_return: Some(on),
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        Ok(Prepared::Commit(staged, Vec::new()))
    }

    /// service-accounts: Clients add the referee only to game groups; The
    /// server offers one referee to its clients. hidden-game-groups: A hidden
    /// game group mirrors its chat. Refuses an Add of `user`, whose fetch said
    /// `response`, into `group_id` (empty: the lobby): a service account only
    /// into a game group, and there only the referee this device's server
    /// offers, on another server; into a linked hidden game group only a
    /// member of its chat or that referee.
    pub(super) fn check_add_class(
        &self,
        user: &UserId,
        response: &pb::FetchKeyPackagesResponse,
        group_id: &[u8],
    ) -> Result<(), ClientError> {
        let class = AccountClass::from_wire(response.account_class);
        let has_game_marker = !group_id.is_empty()
            && self
                .side_group(group_id)
                .is_some_and(|group| mls_group::is_game(group.extensions()));
        let text = user.to_string();
        if !super::step::hidden::add_allowed(class, has_game_marker) {
            return Err(ClientError::ServiceAccount(user.clone()));
        }
        let referee = self.offered_referee();
        if class.is_service()
            && (referee.as_deref() != Some(text.as_str())
                || !protocol::service_accounts::may_be_referee(
                    class,
                    &text,
                    &self.account.server_id,
                ))
        {
            return Err(ClientError::ServiceAccount(user.clone()));
        }
        if let Some(facts) = self.parent_facts(group_id)
            && !protocol::hidden_game_groups::may_join(
                &text,
                |member| facts.members.contains(member),
                referee.as_deref(),
            )
        {
            return Err(ClientError::NotAdmin);
        }
        Ok(())
    }

    /// The id of an open named group this device is in that `user` has a
    /// device in, if any.
    fn named_group_with(&self, user: &UserId) -> Option<Vec<u8>> {
        self.side_groups().find_map(|(group_id, group)| {
            (mls_group::is_named_like(group.extensions())
                && (!leaves_of_user(group, user).is_empty() || has_paused_device(group, user)))
            .then(|| group_id.clone())
        })
    }

    /// multi-group: Named group creation. The group at epoch 0 with this
    /// device (the admin's) as its only member, then `Admin.CreateNamedGroup`;
    /// afterwards the name and the member adds are queued.
    async fn create_named_group(&mut self, job: &Job) -> Result<(), ClientError> {
        let Job::CreateNamedGroup {
            group_id,
            name,
            members,
            game,
            ..
        } = job
        else {
            return Ok(());
        };
        let game = *game;
        if self.require_server_admin().is_err() {
            // admin-roles: a promotion since the last connect counts at once.
            self.refresh_roles().await;
            self.require_server_admin()?;
        }
        if !self
            .shared
            .server_knows_named_groups
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(ClientError::GroupsUnavailable);
        }
        let session = self.session().map_err(ClientError::from)?;
        let admin = self.user().to_string();
        let signer = self.keys.mls_signer();
        let group_id_mls = openmls::prelude::GroupId::from_slice(group_id);
        let mut group = if game {
            mls_group::create_game(
                self.store().mls(),
                &signer,
                self.credential(),
                group_id_mls,
                self.server.clone(),
                &admin,
            )
        } else {
            mls_group::create_named_group(
                self.store().mls(),
                &signer,
                self.credential(),
                group_id_mls,
                self.server.clone(),
                &admin,
            )
        }?;
        let group_info = group
            .export_group_info(self.store().mls().crypto(), &signer, false)
            .map_err(|e| crate::mls::MlsError::new("exporting the GroupInfo", e))?;
        let request = pb::CreateNamedGroupRequest {
            group_id: group.group_id().as_slice().to_vec(),
            group_info: mls_group::wire(&group_info)?,
            ratchet_tree: group
                .export_ratchet_tree()
                .tls_serialize_detached()
                .map_err(|e| crate::mls::MlsError::new("serializing the ratchet tree", e))?,
        };
        let created = session
            .conn()
            .admin()
            .create_named_group(session.request(request)?)
            .await;
        if let Err(status) = created {
            let _ = group.delete(self.store().mls().storage());
            return Err(NetError::from(status).into());
        }
        let now = self.now();
        let group_slice = group.group_id().as_slice().to_vec();
        let chat = if game {
            self.store().set_game_joined(&group_slice, now, 0)?
        } else {
            self.store().set_named_joined(&group_slice, now, 0)?
        };
        tracing::info!(game, "created a named group");
        self.groups
            .insert(group.group_id().as_slice().to_vec(), group);
        if let Some(name) = name {
            self.store().set_named_name(group_id, name)?;
            self.queue_named_name(chat, name)?;
        }
        for user in members {
            self.push_job(Job::AddToGroup {
                group_id: group_id.clone(),
                user: user.clone(),
                reply: None,
            });
        }
        self.emit(crate::events::Event::ChatsChanged);
        Ok(())
    }

    /// Queues a `GroupSettings` with `name` in the named group's chat `chat`.
    pub(super) fn queue_named_name(&self, chat: i64, name: &str) -> Result<(), ClientError> {
        let now = self.now();
        let content = crate::messaging::encode_group_settings(Some(name), now)
            .map_err(|_| ClientError::TooLong)?;
        let user = self.user().to_string();
        self.store().insert_outgoing_in(
            chat,
            &crate::store::OutgoingMessage {
                msg_id: super::random_msg_id()?,
                sender_user: &user,
                sender_device: self.account.device_id,
                content: &content,
                created_at: now,
            },
        )?;
        Ok(())
    }

    /// multi-group: Closing a named group. `Admin.CloseGroup`; the
    /// `GroupClosed` notice then marks the chat closed everywhere, this device
    /// included.
    async fn close_named_group(&mut self, group_id: &[u8]) -> Result<(), ClientError> {
        // A closed group is no longer held here: the server answers a repeat.
        if self.groups.contains_key(group_id) {
            self.require_admin_in(group_id)?;
        }
        let session = self.session().map_err(ClientError::from)?;
        session
            .conn()
            .admin()
            .close_group(session.request(pb::CloseGroupRequest {
                group_id: group_id.to_vec(),
            })?)
            .await
            .map_err(NetError::from)?;
        tracing::info!("closed a named group");
        Ok(())
    }

    /// notification-prefs: Set a mute preference. The server first, so the
    /// preference reaches this user's other devices (and the server can suppress
    /// the wake push); only then the local update. Nothing changes locally if
    /// the server call fails.
    async fn set_mute_pref(
        &mut self,
        scope: pb::MuteScope,
        group_id: &[u8],
        muted: bool,
    ) -> Result<(), ClientError> {
        let session = self.session().map_err(ClientError::from)?;
        session
            .conn()
            .prefs()
            .set_mute_pref(session.request(pb::SetMutePrefRequest {
                scope: scope.into(),
                group_id: group_id.to_vec(),
                muted,
            })?)
            .await
            .map_err(NetError::from)?;
        match scope {
            pb::MuteScope::Global => self.store().set_muted_all(muted)?,
            _ => self.store().set_conversation_muted(group_id, muted)?,
        }
        // game-push: a mute change re-registers the game groups, on the
        // device that made it too.
        self.mark_game_push_dirty();
        self.emit(crate::events::Event::MutePrefsChanged);
        tracing::info!(scope = scope.as_str_name(), muted, "set a mute preference");
        Ok(())
    }

    /// channels: The channels group. Admin: creates it at epoch 0 with this
    /// device as its only member and registers it (`Admin.CreateChannelsGroup`);
    /// the server then announces every lobby device to add. Nothing if this
    /// device already has it.
    async fn ensure_channels_group(&mut self) -> Result<(), ClientError> {
        if self.store().channels_group()?.is_some() {
            return Ok(());
        }
        if !self
            .shared
            .server_knows_channels
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(ClientError::ChannelsUnavailable);
        }
        let session = self.session().map_err(ClientError::from)?;
        let admin = self.user().to_string();
        let signer = self.keys.mls_signer();
        let group_id = mls_group::new_group_id()?;
        let mut group = mls_group::create_channels(
            self.store().mls(),
            &signer,
            self.credential(),
            group_id,
            self.server.clone(),
            &admin,
        )?;
        let group_info = group
            .export_group_info(self.store().mls().crypto(), &signer, false)
            .map_err(|e| crate::mls::MlsError::new("exporting the GroupInfo", e))?;
        let request = pb::CreateChannelsGroupRequest {
            group_id: group.group_id().as_slice().to_vec(),
            group_info: mls_group::wire(&group_info)?,
            ratchet_tree: group
                .export_ratchet_tree()
                .tls_serialize_detached()
                .map_err(|e| crate::mls::MlsError::new("serializing the ratchet tree", e))?,
        };
        let created = session
            .conn()
            .admin()
            .create_channels_group(session.request(request)?)
            .await;
        if let Err(status) = created {
            let _ = group.delete(self.store().mls().storage());
            return Err(NetError::from(status).into());
        }
        let group_slice = group.group_id().as_slice().to_vec();
        self.store()
            .set_channels_group_joined(&group_slice, self.now(), 0)?;
        tracing::info!("created the channels group");
        self.groups.insert(group_slice, group);
        Ok(())
    }

    /// channels: Admin creates a channel. The channels group first if needed,
    /// then the channel here, the directory to every member, and the creator
    /// joins it.
    async fn create_channel(
        &mut self,
        channel_id: [u8; 16],
        name: &str,
    ) -> Result<(), ClientError> {
        self.require_channels_admin()?;
        if !protocol::channels::valid_channel_name(name) {
            return Err(ClientError::InvalidChannelName);
        }
        let known = self.store().channels()?;
        if known
            .iter()
            .any(|c| c.archived_at.is_none() && c.name.as_deref() == Some(name))
        {
            return Err(ClientError::ChannelExists);
        }
        if known.len() >= protocol::channels::MAX_CHANNELS {
            return Err(ClientError::TooManyChannels);
        }
        self.ensure_channels_group().await?;
        let now = self.now();
        let announcement = crate::messaging::encode_channel_announcement(channel_id, name, now)
            .map_err(crate::client::too_long)?;
        self.store().transaction(|| -> Result<(), ClientError> {
            self.store().merge_channel_directory(
                &[crate::store::DirectoryEntry {
                    channel_id,
                    name: name.to_owned(),
                    archived: false,
                }],
                now,
            )?;
            if let Some(group) = self.store().channels_group()? {
                self.resend_channel_directory(&group.group_id)?;
            }
            self.queue_own(crate::store::MAIN_CHAT, &announcement)?;
            Ok(())
        })?;
        tracing::info!("created a channel");
        self.emit(crate::events::Event::ChatsChanged);
        if let Err(error) = self.set_channel_subscription(channel_id, true).await {
            tracing::warn!(%error, "joining the new channel failed; retrying");
            self.push_job(Job::SetChannelSubscription {
                channel_id,
                subscribed: true,
                reply: None,
            });
        }
        Ok(())
    }

    /// channels: Admin archives a channel. Read-only for everyone, history
    /// kept; the directory carries it.
    fn archive_channel(&mut self, channel_id: [u8; 16]) -> Result<(), ClientError> {
        self.require_channels_admin()?;
        let Some(channel) = self.store().channel(&channel_id)? else {
            return Err(ClientError::NoSuchChat);
        };
        let Some(name) = channel.name else {
            return Err(ClientError::NoSuchChat);
        };
        if channel.archived_at.is_some() {
            return Ok(());
        }
        self.store().merge_channel_directory(
            &[crate::store::DirectoryEntry {
                channel_id,
                name,
                archived: true,
            }],
            self.now(),
        )?;
        if let Some(group) = self.store().channels_group()? {
            self.resend_channel_directory(&group.group_id)?;
        }
        tracing::info!("archived a channel");
        self.emit_games_changed(channel.chat)
            .map_err(ClientError::from)?;
        self.emit(crate::events::Event::ChatsChanged);
        Ok(())
    }

    /// channels: Join and leave a channel. The server first, so the set
    /// reaches this user's other devices and gates wake pushes; then here.
    async fn set_channel_subscription(
        &mut self,
        channel_id: [u8; 16],
        subscribed: bool,
    ) -> Result<(), ClientError> {
        let session = self.session().map_err(ClientError::from)?;
        session
            .conn()
            .prefs()
            .set_channel_subscription(session.request(pb::SetChannelSubscriptionRequest {
                channel_id: channel_id.to_vec(),
                subscribed,
            })?)
            .await
            .map_err(NetError::from)?;
        if self
            .store()
            .set_channel_joined(&channel_id, subscribed, self.now())?
        {
            self.emit(crate::events::Event::ChatsChanged);
        }
        tracing::info!(subscribed, "set a channel subscription");
        Ok(())
    }

    /// message-deletion: Deleting media and replies. Purges the one stored blob
    /// of a deleted media message with `Blobs.DeleteBlob`; a no-op on the server
    /// when the blob already expired or was deleted.
    async fn purge_blob(&self, group_id: &[u8], blob_id: &[u8]) -> Result<(), ClientError> {
        let session = self.session().map_err(ClientError::from)?;
        session
            .conn()
            .blobs()
            .delete_blob(session.request(pb::DeleteBlobRequest {
                group_id: group_id.to_vec(),
                blob_id: blob_id.to_vec(),
            })?)
            .await
            .map_err(NetError::from)?;
        tracing::info!("purged a deleted blob");
        Ok(())
    }

    /// message-deletion: Remove a closed DM; Remove a closed group. The server
    /// first, so the removal reaches this user's other devices; only then the
    /// local delete.
    async fn remove_closed_dm(&mut self, group_id: &[u8]) -> Result<(), ClientError> {
        let session = self.session().map_err(ClientError::from)?;
        session
            .conn()
            .dms()
            .remove_closed_dm(session.request(pb::RemoveClosedDmRequest {
                group_id: group_id.to_vec(),
            })?)
            .await
            .map_err(NetError::from)?;
        self.apply_removed(group_id)?;
        tracing::info!("removed a closed conversation");
        Ok(())
    }

    /// Deletes the closed DM or closed named group `group_id` locally
    /// (idempotent; a chat that is open, a game group or unknown is left alone).
    pub(crate) fn apply_removed(
        &mut self,
        group_id: &[u8],
    ) -> Result<(), crate::store::StoreError> {
        if self.store().remove_closed_conversation(group_id)? {
            if !self.is_main(group_id) {
                self.groups.remove(group_id);
            }
            self.emit(crate::events::Event::ChatsChanged);
        }
        Ok(())
    }

    fn server_index_in(&self, group_id: &[u8]) -> Option<u32> {
        self.group_ref(group_id)
            .and_then(|g| mls_group::pi_sender_index(g.extensions(), &self.server))
    }

    /// direct-messages: Opening a DM. The DM at epoch 0 with this device as
    /// its only member, then `Dms.CreateDm`. When the peer opened it first,
    /// the server answers with theirs: this device drops its own and waits for
    /// the Welcome.
    async fn open_dm(&mut self, peer: &UserId) -> Result<(), ClientError> {
        if !self
            .shared
            .server_knows_dms
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(ClientError::DmsUnavailable);
        }
        if *peer == self.user() {
            return Err(ClientError::UnknownUser(peer.clone()));
        }
        if self.store().open_dm_with(&peer.to_string())?.is_some() {
            return Ok(());
        }
        // direct-messages: No DM with a service account.
        self.resolve_users(std::iter::once(peer.clone()))
            .await
            .map_err(ClientError::from)?;
        if self.store().pinned_class(&peer.to_string())?.is_service() {
            return Err(ClientError::ServiceAccount(peer.clone()));
        }
        let session = self.session().map_err(ClientError::from)?;
        let group_id = mls_group::new_group_id()?;
        let own = self.user().to_string();
        let other = peer.to_string();
        let signer = self.keys.mls_signer();
        let mut group = mls_group::create_dm(
            self.store().mls(),
            &signer,
            self.credential(),
            group_id,
            self.server.clone(),
            (&own, &other),
        )?;
        let group_info = group
            .export_group_info(self.store().mls().crypto(), &signer, false)
            .map_err(|e| crate::mls::MlsError::new("exporting the GroupInfo", e))?;
        let group_id = group.group_id().as_slice().to_vec();
        // group-roster: Pseudonymous member reference (change `roster-of-record`).
        // Carry our own ref so the DM's roster entry is recorded at open time
        // (design D7). Only the device holding the identity key derives it
        // (Option A); a linked device omits it and presents later.
        let member_ref_proof = self.identity.as_ref().map(|identity| {
            let reference = protocol::group_roster::member_ref(&identity.to_bytes(), &group_id);
            crate::membership::member_ref_proof(self.keys.auth(), &reference, &group_id)
        });
        let request = pb::CreateDmRequest {
            peer: Some(peer.to_pb()),
            group_id,
            group_info: mls_group::wire(&group_info)?,
            ratchet_tree: group
                .export_ratchet_tree()
                .tls_serialize_detached()
                .map_err(|e| crate::mls::MlsError::new("serializing the ratchet tree", e))?,
            member_ref_proof,
        };
        let answer = session
            .conn()
            .dms()
            .create_dm(session.request(request)?)
            .await;
        let answer = match answer {
            Ok(answer) => answer.into_inner(),
            Err(status) => {
                let _ = group.delete(self.store().mls().storage());
                if status.code() == tonic::Code::NotFound {
                    return Err(ClientError::UnknownUser(peer.clone()));
                }
                return Err(NetError::from(status).into());
            }
        };
        let now = self.now();
        if answer.created {
            self.store()
                .set_dm_joined(group.group_id().as_slice(), &other, now, 0)?;
            tracing::info!("opened a DM");
            self.groups
                .insert(group.group_id().as_slice().to_vec(), group);
        } else {
            let _ = group.delete(self.store().mls().storage());
            self.store().set_dm_waiting(&answer.group_id, &other, now)?;
            tracing::info!("the peer opened the DM first; waiting for its Welcome");
        }
        self.emit(crate::events::Event::ChatsChanged);
        Ok(())
    }

    fn server_index(&self) -> Option<u32> {
        self.main_group()
            .and_then(|g| mls_group::pi_sender_index(g.extensions(), &self.server))
    }

    fn require_admin(&self) -> Result<(), ClientError> {
        if self.account.is_admin {
            Ok(())
        } else {
            Err(ClientError::NotAdmin)
        }
    }

    /// admin-roles: Group admins manage their own group. This user is in the
    /// admin set of `group_id`.
    fn require_admin_in(&self, group_id: &[u8]) -> Result<(), ClientError> {
        if self.admin_in(group_id) {
            Ok(())
        } else {
            Err(ClientError::NotAdmin)
        }
    }

    /// channels: an admin of the channels group, or the owner before it exists
    /// (the owner creates it).
    fn require_channels_admin(&self) -> Result<(), ClientError> {
        match self.store().channels_group()? {
            Some(group) => self.require_admin_in(&group.group_id),
            None => self.require_admin(),
        }
    }

    /// This user is a lobby admin.
    pub(super) fn require_lobby_admin(&self) -> Result<(), ClientError> {
        if self.lobby_admin() {
            Ok(())
        } else {
            Err(ClientError::NotAdmin)
        }
    }

    /// admin-roles: Server-admins. This user is a server-admin.
    fn require_server_admin(&self) -> Result<(), ClientError> {
        if self.account.is_admin || self.store().flag(super::SERVER_ADMIN_FLAG)? {
            Ok(())
        } else {
            Err(ClientError::NotAdmin)
        }
    }

    pub(super) fn credential(&self) -> openmls::prelude::CredentialWithKey {
        credential_with_key(
            &pb::SignedDeviceCertificate {
                certificate: self.account.certificate.clone(),
                signature: self.account.certificate_signature.clone(),
            },
            &self.keys.mls_public(),
        )
    }

    /// group-membership: Group creation. The group at epoch 0 with this
    /// device as its only member, then `Admin.CreateGroup` with its public
    /// state.
    async fn create_group(&mut self) -> Result<(), ClientError> {
        self.require_admin()?;
        if self.store().group()?.is_some() {
            return Err(ClientError::AlreadyInGroup);
        }
        let session = self.session().map_err(ClientError::from)?;
        let group_id = mls_group::new_group_id()?;
        let admin = self.user().to_string();
        let signer = self.keys.mls_signer();
        let mut group = mls_group::create(
            self.store().mls(),
            &signer,
            self.credential(),
            group_id,
            self.server.clone(),
            &admin,
        )?;
        let group_info = group
            .export_group_info(self.store().mls().crypto(), &signer, false)
            .map_err(|e| crate::mls::MlsError::new("exporting the GroupInfo", e))?;
        let request = pb::CreateGroupRequest {
            group_id: group.group_id().as_slice().to_vec(),
            group_info: mls_group::wire(&group_info)?,
            ratchet_tree: group
                .export_ratchet_tree()
                .tls_serialize_detached()
                .map_err(|e| crate::mls::MlsError::new("serializing the ratchet tree", e))?,
        };
        let created = session
            .conn()
            .admin()
            .create_group(session.request(request)?)
            .await;
        if let Err(status) = created {
            let _ = group.delete(self.store().mls().storage());
            // The server already holds a lobby (e.g. a linked admin device that
            // has not synced yet raced an auto-create): report it as
            // AlreadyInGroup so the caller can treat it as benign and wait to be
            // synced in, not as a network error (app-ui: The lobby appears
            // without a manual create step).
            if status.code() == tonic::Code::AlreadyExists {
                return Err(ClientError::AlreadyInGroup);
            }
            return Err(NetError::from(status).into());
        }
        self.store()
            .set_group(group.group_id().as_slice(), self.now(), 0)?;
        tracing::info!("created the group");
        self.set_main(group);
        self.emit(crate::events::Event::MembersChanged {
            added: Vec::new(),
            removed: Vec::new(),
            by: Some(self.user()),
            automatic: Vec::new(),
        });
        Ok(())
    }

    /// key-directory: KeyPackage upload; Replenishment signal; Last-resort
    /// KeyPackage refresh.
    async fn upload_key_packages(&mut self, remaining: Option<u32>) -> Result<(), ClientError> {
        let session = self.session().map_err(ClientError::from)?;
        let count = remaining.map_or(0, crate::keys::top_up);
        let credential = self.credential();
        let signer = self.keys.mls_signer();
        let store = std::sync::Arc::clone(&self.shared.store);
        let upload = store.transaction(|| -> Result<_, EngineError> {
            Ok(crate::keys::new_upload(
                store.mls(),
                &signer,
                &credential,
                count,
            )?)
        })?;
        session
            .conn()
            .keys()
            .upload_key_packages(session.request(pb::UploadKeyPackagesRequest {
                key_packages: upload.one_time,
                last_resort_key_package: upload.last_resort,
            })?)
            .await
            .map_err(NetError::from)?;
        let old = store.add_last_resort(&upload.last_resort_ref, self.now())?;
        for hash_ref in old {
            if let Err(error) = crate::keys::forget(store.mls(), &hash_ref) {
                tracing::warn!(%error, "cannot delete an old last-resort KeyPackage");
            }
        }
        // direct-messages: Old apps never join a DM. These list 0xF0A2.
        store.set_flag(super::DM_KEY_PACKAGES_FLAG, self.now())?;
        tracing::info!(one_time = count, "uploaded KeyPackages");
        Ok(())
    }

    /// group-membership: Re-add after an unusable Welcome. Asks the server with
    /// fresh KeyPackages, which replace the device's stored ones only if the
    /// Server answers `ASKED` (welcome-recovery design D2, D3).
    /// group-roster: Pseudonymous member reference (change `roster-of-record`).
    /// Presents this device's per-group `member_ref` for `group_id` so the server
    /// records it in the roster of record. Only a device holding the user
    /// identity key derives the ref (Option A, design D2a); a linked device has
    /// nothing to present until the first device distributes it, so this is a
    /// no-op there.
    pub(crate) async fn present_member_ref(&mut self, group_id: &[u8]) -> Result<(), ClientError> {
        let Some(identity) = self.identity.as_ref() else {
            return Ok(());
        };
        let member_ref = protocol::group_roster::member_ref(&identity.to_bytes(), group_id);
        let proof = crate::membership::member_ref_proof(self.keys.auth(), &member_ref, group_id);
        let session = self.session().map_err(ClientError::from)?;
        session
            .conn()
            .keys()
            .present_member_ref(
                session.request(pb::PresentMemberRefRequest { proof: Some(proof) })?,
            )
            .await
            .map_err(NetError::from)?;
        Ok(())
    }

    async fn request_readd(
        &mut self,
        refused_seq: u64,
        reason: &str,
        wedged: bool,
        group_id: &[u8],
    ) -> Result<(), ClientError> {
        // Joined since the ask was queued: for the lobby it now holds the main
        // group; for a DM or named group it now holds that group locally (change
        // `dm-welcome-recovery`). A wedged device holds a *stale* group, so it asks
        // even though it has group state (group-membership: Orphaned device
        // self-recovery).
        if refused_seq == 0 && !wedged {
            let joined = if group_id.is_empty() {
                self.store().group()?.is_some()
            } else {
                self.side_group(group_id).is_some()
            };
            if joined {
                return Ok(());
            }
        }
        let session = self.session().map_err(ClientError::from)?;
        let credential = self.credential();
        let signer = self.keys.mls_signer();
        let store = std::sync::Arc::clone(&self.shared.store);
        let upload = store.transaction(|| -> Result<_, EngineError> {
            Ok(crate::keys::new_upload(
                store.mls(),
                &signer,
                &credential,
                protocol::key_directory::ONE_TIME_KEY_PACKAGES_TARGET,
            )?)
        })?;
        let response = session
            .conn()
            .keys()
            .request_readd(session.request(pb::RequestReaddRequest {
                refused_welcome_seq: refused_seq,
                reason: protocol::group_membership::readd_reason(reason).to_owned(),
                key_packages: upload.one_time.clone(),
                last_resort_key_package: upload.last_resort.clone(),
                group_id: group_id.to_vec(),
            })?)
            .await;
        let response = match response {
            Ok(response) => response.into_inner(),
            Err(status) => {
                forget_unused(&store, &upload);
                if status.code() == tonic::Code::Unimplemented {
                    // A server from before welcome-recovery: wait as before.
                    tracing::warn!("the server cannot re-add this device on request");
                    return Ok(());
                }
                return Err(NetError::from(status).into());
            }
        };
        let outcome = match pb::ReaddOutcome::try_from(response.outcome) {
            Ok(pb::ReaddOutcome::Asked) => ReaddOutcome::Asked,
            Ok(pb::ReaddOutcome::NotAMember) => ReaddOutcome::NotAMember,
            Ok(pb::ReaddOutcome::WelcomeQueued) => ReaddOutcome::WelcomeQueued,
            Ok(pb::ReaddOutcome::AlreadyWaiting) => ReaddOutcome::AlreadyWaiting,
            Ok(pb::ReaddOutcome::LimitReached) => ReaddOutcome::LimitReached,
            Ok(pb::ReaddOutcome::Unspecified) | Err(_) => {
                forget_unused(&store, &upload);
                return Err(NetError::Protocol("RequestReadd without an outcome".into()).into());
            }
        };
        if outcome == ReaddOutcome::Asked {
            let old = store.add_last_resort(&upload.last_resort_ref, self.now())?;
            for hash_ref in old {
                if let Err(error) = crate::keys::forget(store.mls(), &hash_ref) {
                    tracing::warn!(%error, "cannot delete an old last-resort KeyPackage");
                }
            }
        } else {
            forget_unused(&store, &upload);
        }
        // self-rejoin: Return limit. A paused device that has to ask waits for a
        // person's answer.
        if matches!(
            outcome,
            ReaddOutcome::Asked | ReaddOutcome::AlreadyWaiting | ReaddOutcome::LimitReached
        ) {
            let asked_in = match group_id {
                [] => self.main.clone(),
                group_id => Some(group_id.to_vec()),
            };
            if let Some(asked_in) = asked_in {
                let needs = self.paused_here(&asked_in);
                self.store().return_needs_approval(&asked_in, needs)?;
            }
        }
        tracing::info!(refused_seq, ?outcome, "asked to be added again");
        self.emit(crate::events::Event::ReaddRequested { outcome });
        Ok(())
    }
}

/// Deletes the private keys of KeyPackages the server did not take.
fn forget_unused(store: &crate::store::Store, upload: &crate::keys::Upload) {
    let forgot = store.transaction(|| -> Result<(), EngineError> {
        for hash_ref in upload
            .one_time_refs
            .iter()
            .chain(std::iter::once(&upload.last_resort_ref))
        {
            crate::keys::forget(store.mls(), hash_ref)?;
        }
        Ok(())
    });
    if let Err(error) = forgot {
        tracing::warn!(%error, "cannot delete unused KeyPackages");
    }
}
