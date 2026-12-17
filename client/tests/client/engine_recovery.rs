//! client-runtime: Resume a staged own commit across a restart, as a pure
//! decision over the stored record, with no server.

use std::time::Instant;

use crate::support::step::{LOBBY, connected, own_commit, wall};
use client::engine::step::{Effect, Input, JobSpec, Resume, StoredCommit, recover_job, resume};
use client::{DeviceId, UserId};

const TABLET: DeviceId = [3; 16];

fn bob() -> UserId {
    UserId::new("bob", "s")
}

fn staged(purpose: &str) -> StoredCommit<'_> {
    StoredCommit {
        purpose,
        staged: true,
    }
}

// spec: client-runtime/resume-a-staged-own-commit-across-a-restart
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_staged_re_add_resumes_after_a_restart_and_goes_out_on_the_next_link() {
    let readd = JobSpec::Readd {
        user: bob(),
        device: TABLET,
        seen: Some(vec![9, 9]),
    };
    let purpose = readd.stored_purpose().expect("a re-add stages a commit");
    assert_eq!(resume(staged(&purpose), Some(LOBBY)), Resume::Resume(readd));
    // The resumed commit is sent as soon as a link is up.
    let now = Instant::now();
    let mut state = crate::support::step::Step::new(now);
    state.own_commit = Some(own_commit("readd", LOBBY));
    let effects = state.step(Input::LinkUp {
        now,
        renew_at: wall(),
    });
    assert_eq!(effects, vec![Effect::SendOwn]);
    assert_eq!(connected(now).resend_own(), None);
}

// spec: client-runtime/resume-a-staged-own-commit-across-a-restart
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn every_commit_job_round_trips_its_record_and_a_group_removal_keeps_its_follow_up() {
    let group = b"weekend".to_vec();
    let jobs = [
        JobSpec::AddUser { user: bob() },
        JobSpec::RemoveUser { user: bob() },
        JobSpec::RemoveDevice { device: TABLET },
        JobSpec::Readd {
            user: bob(),
            device: TABLET,
            seen: None,
        },
        JobSpec::AddNew {
            user: bob(),
            device: TABLET,
        },
        JobSpec::AddLinked { device: TABLET },
        JobSpec::CommitServerRemoves {
            group_id: group.clone(),
        },
        JobSpec::Rotate {
            group_id: group.clone(),
        },
        JobSpec::AddToDm {
            group_id: group.clone(),
            user: bob(),
            device: TABLET,
        },
        JobSpec::AddToGroup {
            group_id: group.clone(),
            user: bob(),
        },
        JobSpec::RemoveFromGroup {
            group_id: group,
            user: bob(),
            after: Some(Box::new(JobSpec::RemoveUser { user: bob() })),
        },
    ];
    for job in jobs {
        let purpose = job.stored_purpose().expect("a commit job has a record");
        assert_eq!(recover_job(&purpose, Some(LOBBY)), Some(job));
    }
    assert_eq!(
        JobSpec::UploadKeyPackages { remaining: None }.stored_purpose(),
        None
    );
}

// spec: client-runtime/resume-a-staged-own-commit-across-a-restart
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn records_stored_before_the_lobby_joined_the_group_map_resume_in_the_lobby() {
    assert_eq!(
        recover_job("\"Rotate\"", Some(LOBBY)),
        Some(JobSpec::Rotate {
            group_id: LOBBY.to_vec()
        })
    );
    assert_eq!(
        recover_job("\"CommitServerRemoves\"", Some(LOBBY)),
        Some(JobSpec::CommitServerRemoves {
            group_id: LOBBY.to_vec()
        })
    );
    assert_eq!(
        recover_job(r#"{"RotateIn":{"group_id":[1,2]}}"#, Some(LOBBY)),
        Some(JobSpec::Rotate {
            group_id: vec![1, 2]
        })
    );
    assert_eq!(
        recover_job(r#"{"CommitServerRemovesIn":{"group_id":[1,2]}}"#, None),
        Some(JobSpec::CommitServerRemoves {
            group_id: vec![1, 2]
        })
    );
    // A lobby record with no lobby is not resumed.
    assert_eq!(recover_job("\"Rotate\"", None), None);
}

// spec: client-runtime/resume-a-staged-own-commit-across-a-restart
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_unreadable_stored_commit_is_cleared_not_reinterpreted() {
    for purpose in ["", "garbage", r#"{"RemoveUser":{"user":"no-at-sign"}}"#] {
        assert_eq!(resume(staged(purpose), Some(LOBBY)), Resume::ClearStaged);
    }
    let stale = StoredCommit {
        purpose: "\"Rotate\"",
        staged: false,
    };
    assert_eq!(resume(stale, Some(LOBBY)), Resume::ClearRow);
}
