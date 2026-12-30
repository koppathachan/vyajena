//! The jobs the step queues, and the own commit left in flight by a crash
//! (client-runtime: Resume a staged own commit across a restart).
//!
//! An own commit is stored with a record of the job that staged it (serde
//! JSON in the `outgoing_commit.purpose` column) so a restart finishes exactly
//! the same commit. Records already stored on devices keep decoding: the
//! serialized names are fixed, and the lobby-only records written before the
//! lobby joined the group map ("Rotate", "CommitServerRemoves") decode into the
//! per-group job for the lobby.

use crate::events::{DeviceId, UserId};

/// A job as data, without a reply (nobody waits for the reply of a job the
/// step queues or a restart resumes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobSpec {
    AddUser {
        user: UserId,
    },
    RemoveUser {
        user: UserId,
    },
    RemoveDevice {
        device: DeviceId,
    },
    /// `seen`: the device's leaf key in the group when it asked.
    Readd {
        group_id: Vec<u8>,
        user: UserId,
        device: DeviceId,
        seen: Option<Vec<u8>>,
    },
    AddNew {
        user: UserId,
        device: DeviceId,
    },
    AddLinked {
        device: DeviceId,
    },
    CommitServerRemoves {
        group_id: Vec<u8>,
    },
    Rotate {
        group_id: Vec<u8>,
    },
    /// What the server asked the group's members to do, as last told.
    MembershipUpkeep {
        group_id: Vec<u8>,
    },
    /// Put this device back with an external commit.
    Rejoin {
        group_id: Vec<u8>,
    },
    AddToDm {
        group_id: Vec<u8>,
        user: UserId,
        device: DeviceId,
    },
    AddToGroup {
        group_id: Vec<u8>,
        user: UserId,
    },
    RemoveFromGroup {
        group_id: Vec<u8>,
        user: UserId,
        after: Option<Box<JobSpec>>,
    },
    SetGroupAdmins {
        group_id: Vec<u8>,
        admins: Vec<UserId>,
    },
    /// self-rejoin: Return setting.
    SetAutoReturn {
        group_id: Vec<u8>,
        on: bool,
    },
    SetInviters {
        inviters: Vec<UserId>,
    },
    RecordRemovals,
    /// `Some(n)`: top up from `n`; `None`: only the last-resort refresh.
    UploadKeyPackages {
        remaining: Option<u32>,
    },
    /// Ask the server to be added again; an empty `group_id` is the lobby.
    RequestReadd {
        refused_seq: u64,
        reason: String,
        wedged: bool,
        group_id: Vec<u8>,
    },
}

/// The stored record. One variant per job that stages a commit.
#[derive(serde::Serialize, serde::Deserialize)]
enum CommitPurpose {
    AddUser {
        user: String,
    },
    RemoveUser {
        user: String,
    },
    RemoveDevice {
        device: Vec<u8>,
    },
    Readd {
        user: String,
        device: Vec<u8>,
        seen: Option<Vec<u8>>,
        /// `None`: the lobby, as stored before every group shared this job.
        #[serde(default)]
        group_id: Option<Vec<u8>>,
    },
    AddNew {
        user: String,
        device: Vec<u8>,
    },
    AddLinked {
        device: Vec<u8>,
    },
    /// The lobby's server Removes, as stored before every group shared one job.
    #[serde(rename = "CommitServerRemoves")]
    MainCommitServerRemoves,
    /// The lobby's rotation, as stored before every group shared one job.
    #[serde(rename = "Rotate")]
    MainRotate,
    AddToDm {
        group_id: Vec<u8>,
        user: String,
        device: Vec<u8>,
    },
    #[serde(rename = "CommitServerRemovesIn")]
    CommitServerRemoves {
        group_id: Vec<u8>,
    },
    #[serde(rename = "RotateIn")]
    Rotate {
        group_id: Vec<u8>,
    },
    MembershipUpkeep {
        group_id: Vec<u8>,
    },
    Rejoin {
        group_id: Vec<u8>,
    },
    AddToGroup {
        group_id: Vec<u8>,
        user: String,
    },
    RemoveFromGroup {
        group_id: Vec<u8>,
        user: String,
        after: Option<Box<CommitPurpose>>,
    },
    SetGroupAdmins {
        group_id: Vec<u8>,
        admins: Vec<String>,
    },
    SetAutoReturn {
        group_id: Vec<u8>,
        on: bool,
    },
    SetInviters {
        inviters: Vec<String>,
    },
    RecordRemovals,
}

fn parse_user(text: &str) -> Option<UserId> {
    let (username, server_id) = text.split_once('@')?;
    Some(UserId::new(username, server_id))
}

fn to_device(bytes: &[u8]) -> Option<DeviceId> {
    DeviceId::try_from(bytes).ok()
}

impl JobSpec {
    /// The record stored with this job's staged commit, or `None` for a job
    /// that stages none.
    pub fn stored_purpose(&self) -> Option<String> {
        serde_json::to_string(&self.purpose()?).ok()
    }

    fn purpose(&self) -> Option<CommitPurpose> {
        Some(match self {
            JobSpec::AddUser { user } => CommitPurpose::AddUser {
                user: user.to_string(),
            },
            JobSpec::RemoveUser { user } => CommitPurpose::RemoveUser {
                user: user.to_string(),
            },
            JobSpec::RemoveDevice { device } => CommitPurpose::RemoveDevice {
                device: device.to_vec(),
            },
            JobSpec::Readd {
                group_id,
                user,
                device,
                seen,
            } => CommitPurpose::Readd {
                group_id: Some(group_id.clone()),
                user: user.to_string(),
                device: device.to_vec(),
                seen: seen.clone(),
            },
            JobSpec::AddNew { user, device } => CommitPurpose::AddNew {
                user: user.to_string(),
                device: device.to_vec(),
            },
            JobSpec::AddLinked { device } => CommitPurpose::AddLinked {
                device: device.to_vec(),
            },
            JobSpec::CommitServerRemoves { group_id } => CommitPurpose::CommitServerRemoves {
                group_id: group_id.clone(),
            },
            JobSpec::Rotate { group_id } => CommitPurpose::Rotate {
                group_id: group_id.clone(),
            },
            JobSpec::MembershipUpkeep { group_id } => CommitPurpose::MembershipUpkeep {
                group_id: group_id.clone(),
            },
            JobSpec::Rejoin { group_id } => CommitPurpose::Rejoin {
                group_id: group_id.clone(),
            },
            JobSpec::AddToDm {
                group_id,
                user,
                device,
            } => CommitPurpose::AddToDm {
                group_id: group_id.clone(),
                user: user.to_string(),
                device: device.to_vec(),
            },
            JobSpec::AddToGroup { group_id, user } => CommitPurpose::AddToGroup {
                group_id: group_id.clone(),
                user: user.to_string(),
            },
            JobSpec::RemoveFromGroup {
                group_id,
                user,
                after,
            } => CommitPurpose::RemoveFromGroup {
                group_id: group_id.clone(),
                user: user.to_string(),
                after: after.as_deref().and_then(JobSpec::purpose).map(Box::new),
            },
            JobSpec::SetGroupAdmins { group_id, admins } => CommitPurpose::SetGroupAdmins {
                group_id: group_id.clone(),
                admins: admins.iter().map(ToString::to_string).collect(),
            },
            JobSpec::SetAutoReturn { group_id, on } => CommitPurpose::SetAutoReturn {
                group_id: group_id.clone(),
                on: *on,
            },
            JobSpec::RecordRemovals => CommitPurpose::RecordRemovals,
            JobSpec::SetInviters { inviters } => CommitPurpose::SetInviters {
                inviters: inviters.iter().map(ToString::to_string).collect(),
            },
            JobSpec::UploadKeyPackages { .. } | JobSpec::RequestReadd { .. } => return None,
        })
    }
}

impl CommitPurpose {
    /// `None` if a field no longer parses, or a lobby record finds no lobby.
    fn into_job(self, main: Option<&[u8]>) -> Option<JobSpec> {
        Some(match self {
            CommitPurpose::AddUser { user } => JobSpec::AddUser {
                user: parse_user(&user)?,
            },
            CommitPurpose::RemoveUser { user } => JobSpec::RemoveUser {
                user: parse_user(&user)?,
            },
            CommitPurpose::RemoveDevice { device } => JobSpec::RemoveDevice {
                device: to_device(&device)?,
            },
            CommitPurpose::Readd {
                user,
                device,
                seen,
                group_id,
            } => JobSpec::Readd {
                group_id: match group_id {
                    Some(group_id) => group_id,
                    None => main?.to_vec(),
                },
                user: parse_user(&user)?,
                device: to_device(&device)?,
                seen,
            },
            CommitPurpose::AddNew { user, device } => JobSpec::AddNew {
                user: parse_user(&user)?,
                device: to_device(&device)?,
            },
            CommitPurpose::AddLinked { device } => JobSpec::AddLinked {
                device: to_device(&device)?,
            },
            CommitPurpose::MainCommitServerRemoves => JobSpec::CommitServerRemoves {
                group_id: main?.to_vec(),
            },
            CommitPurpose::MainRotate => JobSpec::Rotate {
                group_id: main?.to_vec(),
            },
            CommitPurpose::AddToDm {
                group_id,
                user,
                device,
            } => JobSpec::AddToDm {
                group_id,
                user: parse_user(&user)?,
                device: to_device(&device)?,
            },
            CommitPurpose::CommitServerRemoves { group_id } => {
                JobSpec::CommitServerRemoves { group_id }
            }
            CommitPurpose::Rotate { group_id } => JobSpec::Rotate { group_id },
            CommitPurpose::MembershipUpkeep { group_id } => JobSpec::MembershipUpkeep { group_id },
            CommitPurpose::Rejoin { group_id } => JobSpec::Rejoin { group_id },
            CommitPurpose::AddToGroup { group_id, user } => JobSpec::AddToGroup {
                group_id,
                user: parse_user(&user)?,
            },
            CommitPurpose::RemoveFromGroup {
                group_id,
                user,
                after,
            } => JobSpec::RemoveFromGroup {
                group_id,
                user: parse_user(&user)?,
                after: match after {
                    Some(after) => Some(Box::new(after.into_job(main)?)),
                    None => None,
                },
            },
            CommitPurpose::SetGroupAdmins { group_id, admins } => JobSpec::SetGroupAdmins {
                group_id,
                admins: admins
                    .iter()
                    .map(|admin| parse_user(admin))
                    .collect::<Option<Vec<_>>>()?,
            },
            CommitPurpose::SetAutoReturn { group_id, on } => {
                JobSpec::SetAutoReturn { group_id, on }
            }
            CommitPurpose::RecordRemovals => JobSpec::RecordRemovals,
            CommitPurpose::SetInviters { inviters } => JobSpec::SetInviters {
                inviters: inviters
                    .iter()
                    .map(|inviter| parse_user(inviter))
                    .collect::<Option<Vec<_>>>()?,
            },
        })
    }
}

/// The job behind a stored commit record, `main` being the lobby's group id,
/// or `None` if the record does not parse into a known job.
pub fn recover_job(purpose: &str, main: Option<&[u8]>) -> Option<JobSpec> {
    serde_json::from_str::<CommitPurpose>(purpose)
        .ok()
        .and_then(|purpose| purpose.into_job(main))
}

/// The stored own commit found at start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredCommit<'a> {
    /// Its record.
    pub purpose: &'a str,
    /// Whether its group still holds the staged commit.
    pub staged: bool,
}

/// What a start does with a stored own commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resume {
    /// Resend it and finish this job.
    Resume(JobSpec),
    /// An unrecognised record must never be reinterpreted as a different
    /// commit: drop the staged commit and the row.
    ClearStaged,
    /// Nothing is staged any more: drop the row.
    ClearRow,
}

/// client-runtime: Resume a staged own commit across a restart.
pub fn resume(stored: StoredCommit<'_>, main: Option<&[u8]>) -> Resume {
    if !stored.staged {
        return Resume::ClearRow;
    }
    match recover_job(stored.purpose, main) {
        Some(job) => Resume::Resume(job),
        None => Resume::ClearStaged,
    }
}
