//! The engine's timer as a pure step: heartbeats, the idle timeout, token
//! renewal, the timed checks, wedged groups and upload retries, with time
//! given in the input and no server.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::support::step::{DM, Env, LOBBY, Step, connected, env, own_commit, wall};
use client::engine::step::{
    DmUpkeep, Effect, EnvelopeKind, Input, JobSpec, LobbyUpkeep, MAX_BLOB_EXHAUSTED_RETRIES,
    MAX_BLOB_UNAVAILABLE_RETRIES, PENDING_LINK_POLL, Surface, Timers, UPLOAD_RETRY_DELAY, Upkeep,
    Upload, UploadEnd, UploadStart, UploadVerdict, WEDGE_GRACE,
};
use client::{ChatId, Event, MessageId, SendStatus};
use protocol::group_membership::ROTATION_CHECK_INTERVAL;
use protocol::wire_transport::{
    HEARTBEAT_INTERVAL, LINK_PROBE_TIMEOUT, SEND_ANSWER_WAIT, STREAM_IDLE_TIMEOUT,
};

type Effects = Vec<Effect<&'static str, Env>>;

const DAY: Duration = Duration::from_secs(86_400);

fn link_tick(state: &mut Step, now: Instant) -> Effects {
    state.step(Input::LinkTick { now, wall: wall() })
}

fn timers(now: Instant, upkeep: Option<Upkeep>) -> Timers {
    Timers {
        now,
        wall: wall(),
        main_id: Some(LOBBY.to_vec()),
        upkeep,
        local_epochs: BTreeMap::new(),
        stalled: Vec::new(),
    }
}

fn upkeep() -> Upkeep {
    Upkeep {
        jitter: Duration::from_secs(30),
        lobby: Some(LobbyUpkeep {
            stalled: false,
            own_leaf_updated_at: wall() - Duration::from_secs(3600),
            leaf_pads: true,
        }),
        last_resort_uploaded_at: Some(wall() - Duration::from_secs(3600)),
        is_admin: false,
        lobby_has_server_removes: false,
        dms: Vec::new(),
    }
}

fn queued(effects: &Effects) -> Vec<JobSpec> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Queue(job) => Some(job.clone()),
            _ => None,
        })
        .collect()
}

// spec: wire-transport/heartbeats
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_quiet_link_sends_a_heartbeat_and_one_that_just_sent_does_not() {
    let start = Instant::now();
    let mut state = connected(start);
    let now = start + HEARTBEAT_INTERVAL;
    state.received(now);
    let effects = link_tick(&mut state, now);
    assert_eq!(effects.first(), Some(&Effect::Heartbeat));
    state.sent(now);
    assert!(!link_tick(&mut state, now).contains(&Effect::Heartbeat));
    // With no link there is nothing to check.
    state.step(Input::LinkLost);
    assert!(link_tick(&mut state, now).is_empty());
}

// spec: client-runtime/connection-lifecycle
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_server_quiet_past_the_idle_timeout_drops_the_link_and_ends_the_tick() {
    let start = Instant::now();
    let mut state = connected(start);
    let now = start + STREAM_IDLE_TIMEOUT + Duration::from_millis(1);
    state.sent(now);
    assert_eq!(
        link_tick(&mut state, now),
        vec![Effect::DropLink("the server went quiet")]
    );
    // Within the timeout the tick goes on to its checks.
    state.received(now);
    assert_eq!(
        link_tick(&mut state, now),
        vec![Effect::RetryHistory, Effect::Timers, Effect::FlushOutbox]
    );
}

// spec: client-runtime/connection-lifecycle
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_probe_drops_a_link_that_does_not_answer_and_keeps_one_that_does() {
    let start = Instant::now();
    let mut state = connected(start);
    assert_eq!(
        state.step(Input::Probe { now: start }),
        vec![Effect::Heartbeat]
    );
    let late = start + LINK_PROBE_TIMEOUT;
    // A second change meanwhile does not push the deadline back.
    state.step(Input::Probe {
        now: start + LINK_PROBE_TIMEOUT / 2,
    });
    let dropped = Effect::DropLink("no answer to a heartbeat");
    assert!(!link_tick(&mut state, late - Duration::from_millis(1)).contains(&dropped));
    assert_eq!(link_tick(&mut state, late), vec![dropped.clone()]);
    // Any frame answers it.
    state.received(late);
    assert!(!link_tick(&mut state, late).contains(&dropped));
    // With no link there is nothing to probe.
    state.step(Input::LinkLost);
    assert!(state.step(Input::Probe { now: late }).is_empty());
}

// spec: client-runtime/connection-lifecycle
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_unanswered_envelope_probes_the_link_once() {
    let start = Instant::now();
    let mut state = connected(start);
    state.sent_envelope(start);
    // A second envelope does not push the check back.
    state.sent_envelope(start + SEND_ANSWER_WAIT / 2);
    let early = start + SEND_ANSWER_WAIT - Duration::from_millis(1);
    let due = start + SEND_ANSWER_WAIT;
    assert!(!link_tick(&mut state, early).contains(&Effect::Heartbeat));
    // An upload can delay the answer.
    let id = MessageId(7);
    state.uploads.insert(id, Upload::Running { unavailable: 0 });
    assert!(!link_tick(&mut state, due).contains(&Effect::Heartbeat));
    state.uploads.remove(&id);

    assert!(link_tick(&mut state, due).contains(&Effect::Heartbeat));
    assert!(!link_tick(&mut state, due).contains(&Effect::Heartbeat));
    assert_eq!(
        link_tick(&mut state, due + LINK_PROBE_TIMEOUT),
        vec![Effect::DropLink("no answer to a heartbeat")]
    );

    // Any frame settles it until the next envelope.
    state.received(due);
    let quiet = due + LINK_PROBE_TIMEOUT;
    assert!(!link_tick(&mut state, quiet).contains(&Effect::Heartbeat));
}

// spec: client-runtime/connection-lifecycle
// spec: wire-transport/session-authentication
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn the_token_is_renewed_once_due_and_not_again_after_renewal() {
    let start = Instant::now();
    let mut state = Step::new(start);
    state.step(Input::LinkUp {
        now: start,
        renew_at: wall(),
    });
    let effects = link_tick(&mut state, start);
    assert_eq!(
        effects,
        vec![
            Effect::RenewToken,
            Effect::RetryHistory,
            Effect::Timers,
            Effect::FlushOutbox
        ]
    );
    state.step(Input::Renewed {
        renew_at: wall() + DAY,
    });
    assert!(!link_tick(&mut state, start).contains(&Effect::RenewToken));
}

// spec: message-delivery/ordered-delivery-and-catch-up
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn held_envelopes_are_retried_on_the_tick_unless_the_own_commit_still_waits() {
    let now = Instant::now();
    let mut state = connected(now);
    state
        .deferred
        .push_back(env(LOBBY, 4, EnvelopeKind::Application));
    assert_eq!(
        state.step(Input::Tick { now }),
        vec![Effect::ProcessDeferred, Effect::LinkChecks]
    );
    state.own_commit = Some(own_commit("rotate", LOBBY));
    assert_eq!(state.step(Input::Tick { now }), vec![Effect::LinkChecks]);
    if let Some(own) = state.own_commit.as_mut() {
        own.accepted = Some(5);
    }
    assert_eq!(
        state.step(Input::Tick { now }),
        vec![Effect::ProcessDeferred, Effect::LinkChecks]
    );
}

// spec: client-runtime/blob-crypto-and-send-order
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_upload_due_for_retry_flushes_the_outbox_and_a_new_link_retries_at_once() {
    let now = Instant::now();
    let mut state = connected(now);
    let id = MessageId(9);
    state.uploads.insert(id, Upload::Running { unavailable: 0 });
    let verdict = state.upload_ended(
        id,
        UploadEnd::Retry {
            why: "timeout".into(),
        },
        now,
    );
    assert_eq!(verdict, UploadVerdict::Waiting);
    assert_eq!(state.upload_start(id, now), UploadStart::Busy);
    assert_eq!(state.step(Input::Tick { now }), vec![Effect::LinkChecks]);
    let later = now + UPLOAD_RETRY_DELAY;
    assert_eq!(
        state.step(Input::Tick { now: later }),
        vec![Effect::FlushOutbox, Effect::LinkChecks]
    );
    assert_eq!(
        state.upload_start(id, later),
        UploadStart::Start { unavailable: 0 }
    );
    // A new link does not wait for the retry.
    state.step(Input::LinkLost);
    state.step(Input::LinkUp {
        now,
        renew_at: wall() + DAY,
    });
    assert!(state.uploads.is_empty());
}

// spec: client-runtime/refused-uploads-fail-promptly
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_refused_upload_fails_with_the_servers_reason_after_the_bounded_tries() {
    let now = Instant::now();
    let mut state = connected(now);
    let id = MessageId(3);
    let reason = "the server refused the picture (too many uploads from this device)";
    for _ in 1..MAX_BLOB_EXHAUSTED_RETRIES {
        let UploadStart::Start { unavailable } = state.upload_start(id, now + DAY) else {
            panic!("the retry is due");
        };
        state.uploads.insert(id, Upload::Running { unavailable });
        let verdict = state.upload_ended(
            id,
            UploadEnd::Exhausted {
                reason: reason.into(),
            },
            now,
        );
        assert_eq!(verdict, UploadVerdict::Waiting);
    }
    let UploadStart::Start { unavailable } = state.upload_start(id, now + DAY) else {
        panic!("the last retry is due");
    };
    assert_eq!(unavailable, MAX_BLOB_EXHAUSTED_RETRIES - 1);
    state.uploads.insert(id, Upload::Running { unavailable });
    assert_eq!(
        state.upload_ended(
            id,
            UploadEnd::Exhausted {
                reason: reason.into()
            },
            now
        ),
        UploadVerdict::Fail {
            reason: reason.into()
        }
    );
    assert!(state.uploads.is_empty());
}

// spec: client-runtime/blob-crypto-and-send-order
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_blob_store_that_stays_away_fails_the_message_only_if_it_is_still_stored() {
    let now = Instant::now();
    let mut state = connected(now);
    let id = MessageId(4);
    state.uploads.insert(
        id,
        Upload::Running {
            unavailable: MAX_BLOB_UNAVAILABLE_RETRIES - 2,
        },
    );
    let away = || UploadEnd::Unavailable {
        noun: "picture".into(),
    };
    assert_eq!(state.upload_ended(id, away(), now), UploadVerdict::Waiting);
    state.uploads.insert(
        id,
        Upload::Running {
            unavailable: MAX_BLOB_UNAVAILABLE_RETRIES - 1,
        },
    );
    assert_eq!(
        state.upload_ended(id, away(), now),
        UploadVerdict::FailIfStored {
            reason: "the server is not storing pictures right now".into()
        }
    );
    // A blob the server took is uploaded, whatever came before.
    state.uploads.insert(id, Upload::Running { unavailable: 5 });
    assert_eq!(
        state.upload_ended(id, UploadEnd::Done, now),
        UploadVerdict::Uploaded
    );
}

// spec: group-membership/own-leaf-rotation
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_due_lobby_rotation_waits_its_jitter_then_is_queued_once() {
    let now = Instant::now();
    let mut state = connected(now);
    let mut due = upkeep();
    due.lobby = Some(LobbyUpkeep {
        stalled: false,
        own_leaf_updated_at: wall() - 8 * DAY,
        leaf_pads: true,
    });
    assert!(state.upkeep_due(wall()));
    let effects = state.step(Input::Timers(timers(now, Some(due))));
    assert!(queued(&effects).is_empty());
    assert_eq!(state.rotation_at, Some(wall() + Duration::from_secs(30)));
    assert!(!state.upkeep_due(wall()));

    let mut later = timers(now, None);
    later.wall = wall() + Duration::from_secs(30);
    let effects = state.step(Input::Timers(later.clone()));
    assert_eq!(
        queued(&effects),
        vec![JobSpec::Rotate {
            group_id: LOBBY.to_vec()
        }]
    );
    assert!(queued(&state.step(Input::Timers(later))).is_empty());
}

// spec: group-membership/own-leaf-rotation
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn the_upkeep_runs_only_when_idle_once_per_interval_and_skips_a_stalled_lobby() {
    let now = Instant::now();
    let mut state = connected(now);
    state.own_commit = Some(own_commit("add_user", LOBBY));
    assert!(!state.upkeep_due(wall()));
    state.own_commit = None;
    let mut stalled = upkeep();
    stalled.lobby = Some(LobbyUpkeep {
        stalled: true,
        own_leaf_updated_at: wall() - 30 * DAY,
        leaf_pads: true,
    });
    state.step(Input::Timers(timers(now, Some(stalled))));
    assert_eq!(state.rotation_at, None);
    assert!(!state.upkeep_due(wall() + ROTATION_CHECK_INTERVAL - Duration::from_secs(1)));
    assert!(state.upkeep_due(wall() + ROTATION_CHECK_INTERVAL));
}

// spec: key-directory/last-resort-keypackage-refresh
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_week_old_last_resort_key_package_is_refreshed() {
    let now = Instant::now();
    let mut state = connected(now);
    let mut old = upkeep();
    old.last_resort_uploaded_at = Some(wall() - 8 * DAY);
    let effects = state.step(Input::Timers(timers(now, Some(old))));
    assert_eq!(
        queued(&effects),
        vec![JobSpec::UploadKeyPackages { remaining: None }]
    );
}

// spec: group-membership/revoked-devices-leave-every-group
// spec: direct-messages/inactivity-across-groups
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn server_removes_are_committed_by_an_admin_in_the_lobby_and_by_any_dm_member() {
    let now = Instant::now();
    let mut member = upkeep();
    member.lobby_has_server_removes = true;
    member.dms = vec![DmUpkeep {
        group_id: DM.to_vec(),
        own_leaf_updated_at: wall() - 8 * DAY,
        leaf_pads: true,
        has_server_removes: true,
    }];
    let mut state = connected(now);
    let effects = state.step(Input::Timers(timers(now, Some(member.clone()))));
    assert_eq!(
        queued(&effects),
        vec![
            JobSpec::Rotate {
                group_id: DM.to_vec()
            },
            JobSpec::CommitServerRemoves {
                group_id: DM.to_vec()
            },
        ]
    );
    let mut admin = member;
    admin.is_admin = true;
    admin.dms.clear();
    let mut state = connected(now);
    let effects = state.step(Input::Timers(timers(now, Some(admin))));
    assert_eq!(
        queued(&effects),
        vec![JobSpec::CommitServerRemoves {
            group_id: LOBBY.to_vec()
        }]
    );
}

// spec: device-identity/device-linking
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn linked_devices_waiting_to_be_added_are_polled_every_second() {
    let now = Instant::now();
    let mut state = connected(now);
    assert!(
        !state
            .step(Input::Timers(timers(now, None)))
            .contains(&Effect::PollLinks)
    );
    let later = now + PENDING_LINK_POLL;
    assert!(
        state
            .step(Input::Timers(timers(later, None)))
            .contains(&Effect::PollLinks)
    );
    assert!(
        !state
            .step(Input::Timers(timers(later, None)))
            .contains(&Effect::PollLinks)
    );
}

// spec: group-membership/orphaned-device-self-recovery
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_device_left_behind_the_servers_epoch_is_wedged_after_the_grace_and_surfaced_once() {
    let start = Instant::now();
    let mut state = connected(start);
    state.server_epochs.insert(DM.to_vec(), 5);
    let behind = |now| {
        let mut t = timers(now, None);
        t.local_epochs.insert(DM.to_vec(), 3);
        t
    };
    // Within the grace, the commit may still be coming.
    let effects = state.step(Input::Timers(behind(start + Duration::from_secs(1))));
    assert!(!effects.iter().any(|e| matches!(e, Effect::Surface { .. })));

    let reason = "behind the group: at epoch 3, the server is at 5".to_owned();
    let effects = state.step(Input::Timers(behind(start + WEDGE_GRACE)));
    assert!(effects.contains(&Effect::Surface {
        group_id: DM.to_vec(),
        reason: reason.clone(),
    }));

    let sent_now = [9; 16];
    state.apps_in_flight.insert(sent_now, MessageId(2));
    let surface = || {
        Input::Surface(Surface {
            group_id: DM.to_vec(),
            reason: reason.clone(),
            is_main: false,
            chat: 12,
            held: vec![(MessageId(1), [1; 16]), (MessageId(2), sent_now)],
        })
    };
    assert_eq!(
        state.step(surface()),
        vec![
            Effect::Queue(JobSpec::RequestReadd {
                refused_seq: 0,
                reason: reason.clone(),
                wedged: true,
                group_id: DM.to_vec(),
            }),
            Effect::Emit(Event::OutOfSync { chat: ChatId(12) }),
            Effect::Emit(Event::SendStatus {
                id: MessageId(1),
                status: SendStatus::OutOfSync,
            }),
        ]
    );
    assert!(state.step(surface()).is_empty());
    // A new link asks again, without telling the UI twice.
    state.step(Input::LinkLost);
    state.step(Input::LinkUp {
        now: start,
        renew_at: wall() + DAY,
    });
    assert_eq!(queued(&state.step(surface())).len(), 1);
}

// spec: group-membership/orphaned-device-self-recovery
// spec: message-delivery/strict-epoch-rule
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn jobs_wait_for_the_named_epoch_unless_the_group_is_wedged_or_not_followed() {
    let now = Instant::now();
    let mut state = connected(now);
    state.server_epochs.insert(DM.to_vec(), 5);
    let at = |epoch: u64| move |_: &[u8]| Some(epoch);
    assert!(!state.can_run_job(true, at(4), |_| true));
    assert!(state.can_run_job(true, at(5), |_| true));
    assert!(state.can_run_job(true, at(4), |_| false));
    assert!(!state.can_run_job(false, at(5), |_| true));
    state.mark_wedged(DM, "behind".into());
    assert!(state.can_run_job(true, at(4), |_| true));
}

// spec: message-padding/the-own-leaf-lists-the-core-s-current-capabilities
// spec: group-membership/own-leaf-rotation
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_upgraded_leaf_re_announces_at_once_everywhere() {
    let now = Instant::now();
    let mut state = connected(now);
    let mut upgraded = upkeep();
    upgraded.lobby = Some(LobbyUpkeep {
        stalled: false,
        own_leaf_updated_at: wall() - Duration::from_secs(60),
        leaf_pads: false,
    });
    upgraded.dms = vec![
        DmUpkeep {
            group_id: DM.to_vec(),
            own_leaf_updated_at: wall() - Duration::from_secs(60),
            leaf_pads: false,
            has_server_removes: false,
        },
        DmUpkeep {
            group_id: b"listed".to_vec(),
            own_leaf_updated_at: wall() - Duration::from_secs(60),
            leaf_pads: true,
            has_server_removes: false,
        },
    ];
    let effects = state.step(Input::Timers(timers(now, Some(upgraded))));
    // No jitter after an upgrade: the lobby and the DM rotate on this connect,
    // the current leaf does not.
    assert_eq!(state.rotation_at, None);
    assert_eq!(
        queued(&effects),
        vec![
            JobSpec::Rotate {
                group_id: LOBBY.to_vec()
            },
            JobSpec::Rotate {
                group_id: DM.to_vec()
            }
        ]
    );
}

// spec: message-padding/the-own-leaf-lists-the-core-s-current-capabilities
// spec: group-membership/own-leaf-rotation
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn the_rotate_job_commits_a_fresh_leaf_that_lacks_the_current_markers() {
    use client::keys::own_leaf_due;
    let fresh = wall() - Duration::from_secs(60);
    let week_old = wall() - protocol::group_membership::OWN_LEAF_MAX_AGE;
    // The rule the upkeep queues a rotation by is the one the job commits by.
    assert!(
        own_leaf_due(fresh, wall(), false),
        "an upgraded core's old leaf"
    );
    assert!(!own_leaf_due(fresh, wall(), true));
    assert!(own_leaf_due(week_old, wall(), true));
    assert!(own_leaf_due(week_old, wall(), false));
}
