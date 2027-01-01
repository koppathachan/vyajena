//! Incoming order around the own commit as a pure step: held envelopes, the
//! commit's result, redelivery and stalling, with no server.

use std::time::Instant;

use crate::support::step::{DM, Env, LOBBY, Step, connected, env, own_commit};
use client::Event;
use client::engine::step::{
    Effect, EnvelopeKind, Failure, GroupRow, Input, JobFailure, JobSpec, MAX_COMMIT_APPLY_FAILURES,
    OwnOutcome, Rejection,
};

type Effects = Vec<Effect<&'static str, Env>>;

const FOLLOWED: Option<GroupRow> = Some(GroupRow {
    processed_seq: 3,
    stalled: false,
});

fn route(state: &mut Step, envelope: Env, group: Option<GroupRow>) -> Effects {
    state.step(Input::Envelope { envelope, group })
}

fn applied(state: &mut Step, seq: u64, welcome: bool, outcome: Result<(), String>) -> Effects {
    state.step(Input::Applied {
        group_id: LOBBY.to_vec(),
        server_seq: seq,
        welcome,
        outcome: outcome.map_err(refused),
    })
}

fn refused(reason: String) -> Failure {
    Failure {
        reason,
        store_unavailable: false,
    }
}

fn unavailable() -> Failure {
    Failure {
        reason: "locked".into(),
        store_unavailable: true,
    }
}

// spec: message-delivery/ordered-delivery-and-catch-up
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn envelopes_wait_behind_the_own_commit_then_old_epoch_merge_and_new_epoch_follow() {
    let mut state = connected(Instant::now());
    state.own_commit = Some(own_commit("rotate", LOBBY));
    let before = env(LOBBY, 5, EnvelopeKind::Application);
    let after = env(LOBBY, 7, EnvelopeKind::Application);
    assert_eq!(
        route(&mut state, before.clone(), FOLLOWED),
        vec![Effect::Hold(before.clone())]
    );
    // Once one is held, the rest queue behind it.
    state.deferred.push_back(before.clone());
    assert_eq!(
        route(&mut state, after.clone(), FOLLOWED),
        vec![Effect::Hold(after.clone())]
    );
    state.deferred.push_back(after.clone());

    let effects = state.step(Input::OwnResult {
        msg_id: [7; 16],
        outcome: OwnOutcome::Accepted { server_seq: 6 },
    });
    assert_eq!(
        effects,
        vec![
            Effect::ProcessDeferred,
            Effect::MergeOwn,
            Effect::ProcessDeferred
        ]
    );
    // Draining: below the commit it is read in the old epoch; above it the
    // commit merges first.
    state.draining = true;
    assert_eq!(
        route(&mut state, before.clone(), FOLLOWED),
        vec![Effect::Process(before)]
    );
    assert_eq!(
        route(&mut state, after.clone(), FOLLOWED),
        vec![Effect::MergeOwn, Effect::Process(after)]
    );
    // Another device's result is not ours.
    assert!(
        state
            .step(Input::OwnResult {
                msg_id: [8; 16],
                outcome: OwnOutcome::Accepted { server_seq: 9 },
            })
            .is_empty()
    );
}

// spec: message-delivery/ordered-delivery-and-catch-up
// spec: client-runtime/connection-lifecycle
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_dropped_link_leaves_held_envelopes_to_the_server_and_resends_the_commit() {
    let now = Instant::now();
    let mut state = connected(now);
    let mut own = own_commit("rotate", LOBBY);
    own.sent = true;
    state.own_commit = Some(own);
    state
        .deferred
        .push_back(env(LOBBY, 5, EnvelopeKind::Commit));
    state.apps_in_flight.insert([1; 16], client::MessageId(1));
    state.step(Input::LinkLost);
    assert!(state.deferred.is_empty());
    assert!(state.apps_in_flight.is_empty());
    assert_eq!(state.resend_own(), None, "no link, nothing to send");
    let effects = state.step(Input::LinkUp {
        now,
        renew_at: crate::support::step::wall(),
    });
    assert_eq!(effects, vec![Effect::SendOwn]);
    // An accepted one is merged instead.
    if let Some(own) = state.own_commit.as_mut() {
        own.accepted = Some(9);
        own.sent = false;
    }
    assert_eq!(state.resend_own(), Some(Effect::MergeOwn));
}

// spec: message-delivery/strict-epoch-rule
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_stale_commit_goes_back_to_the_front_and_another_rejection_fails_its_job() {
    let mut state = connected(Instant::now());
    state.own_commit = Some(own_commit("rotate", DM));
    let rejection = Rejection::StaleEpoch { current_epoch: 9 };
    let effects = state.step(Input::OwnResult {
        msg_id: [7; 16],
        outcome: OwnOutcome::Rejected(rejection.clone()),
    });
    assert_eq!(
        effects,
        vec![
            Effect::ClearPending {
                group_id: DM.to_vec()
            },
            Effect::Reject(rejection.clone()),
        ]
    );
    assert_eq!(
        state.step(Input::OwnRejected(rejection)),
        vec![Effect::QueueFront("rotate"), Effect::ProcessDeferred]
    );
    assert_eq!(state.server_epochs.get(DM), Some(&9));
    assert!(state.own_commit.is_none());
    assert!(!state.can_run_job(true, |_| Some(8), |_| true));
    assert!(state.can_run_job(true, |_| Some(9), |_| true));

    state.own_commit = Some(own_commit("add_user", LOBBY));
    let effects = state.step(Input::OwnRejected(Rejection::Other(
        "REJECTION_REASON_POLICY".into(),
    )));
    assert_eq!(
        effects,
        vec![
            Effect::FailJob {
                job: "add_user",
                failure: JobFailure::Rejected("REJECTION_REASON_POLICY".into()),
            },
            Effect::ProcessDeferred,
        ]
    );
}

// spec: client-runtime/local-message-store
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_welcome_delivered_again_after_a_crash_is_acked_not_refused() {
    let mut state = connected(Instant::now());
    let welcome = env(LOBBY, 3, EnvelopeKind::Welcome);
    assert_eq!(
        route(&mut state, welcome.clone(), FOLLOWED),
        vec![Effect::Ack {
            group_id: LOBBY.to_vec(),
            server_seq: 3
        }]
    );
    let new = env(LOBBY, 4, EnvelopeKind::Welcome);
    assert_eq!(
        route(&mut state, new.clone(), FOLLOWED),
        vec![Effect::Welcome(new.clone())]
    );
    assert_eq!(
        route(&mut state, new.clone(), None),
        vec![Effect::Welcome(new.clone())]
    );
    state.own_commit = Some(own_commit("rotate", LOBBY));
    assert_eq!(
        route(&mut state, new.clone(), None),
        vec![Effect::Hold(new)]
    );
}

// spec: client-runtime/local-message-store
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_envelope_already_processed_or_for_no_group_is_only_acked() {
    let mut state = connected(Instant::now());
    let ack = |seq| Effect::Ack {
        group_id: LOBBY.to_vec(),
        server_seq: seq,
    };
    let old = env(LOBBY, 2, EnvelopeKind::Commit);
    assert_eq!(route(&mut state, old, FOLLOWED), vec![ack(2)]);
    let elsewhere = env(LOBBY, 9, EnvelopeKind::Application);
    assert_eq!(route(&mut state, elsewhere, None), vec![ack(9)]);
    let unknown = env(LOBBY, 9, EnvelopeKind::Other);
    assert_eq!(
        route(&mut state, unknown.clone(), FOLLOWED),
        vec![Effect::Skip(unknown)]
    );
}

// spec: client-runtime/no-commit-is-skipped
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_failing_envelope_is_delivered_again_then_its_group_stalls() {
    let mut state = connected(Instant::now());
    for _ in 1..MAX_COMMIT_APPLY_FAILURES {
        assert_eq!(
            applied(&mut state, 4, false, Err("disk full".into())),
            vec![Effect::Redeliver]
        );
    }
    assert_eq!(
        applied(&mut state, 4, false, Err("disk full".into())),
        vec![Effect::Stall {
            group_id: LOBBY.to_vec(),
            server_seq: 4,
            reason: "could not apply an update: disk full".into(),
        }]
    );
    assert!(state.apply_failures.is_empty());
    // A success clears the count.
    applied(&mut state, 5, false, Err("busy".into()));
    assert!(applied(&mut state, 5, false, Ok(())).is_empty());
    assert!(state.apply_failures.is_empty());
    // Once stalled, the group's envelopes are recorded and acked unread.
    let stalled = Some(GroupRow {
        processed_seq: 4,
        stalled: true,
    });
    let next = env(LOBBY, 6, EnvelopeKind::Commit);
    assert_eq!(
        route(&mut state, next.clone(), stalled),
        vec![Effect::Skip(next)]
    );
}

// spec: group-membership/re-add-after-an-unusable-welcome
// spec: client-runtime/no-commit-is-skipped
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_welcome_that_keeps_failing_is_refused_and_a_re_add_asked_for() {
    let mut state = connected(Instant::now());
    for _ in 1..MAX_COMMIT_APPLY_FAILURES {
        applied(&mut state, 8, true, Err("bad key".into()));
    }
    let reason = "could not apply an update: bad key".to_owned();
    assert_eq!(
        applied(&mut state, 8, true, Err("bad key".into())),
        vec![
            Effect::Emit(Event::CommitRefused {
                reason: reason.clone()
            }),
            Effect::Ack {
                group_id: LOBBY.to_vec(),
                server_seq: 8
            },
            Effect::Queue(JobSpec::RequestReadd {
                refused_seq: 8,
                reason,
                wedged: false,
                group_id: LOBBY.to_vec(),
            }),
        ]
    );
}

// spec: client-runtime/no-commit-is-skipped
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_own_commit_that_will_not_merge_is_retried_after_a_reconnect_then_stalls() {
    let mut state = connected(Instant::now());
    let mut own = own_commit("rotate", LOBBY);
    own.sent = true;
    own.accepted = Some(6);
    state.own_commit = Some(own);
    for _ in 1..MAX_COMMIT_APPLY_FAILURES {
        assert_eq!(
            state.step(Input::OwnMergeFailed {
                failure: refused("locked".into())
            }),
            vec![Effect::Redeliver]
        );
        assert_eq!(state.own_commit.as_ref().map(|own| own.sent), Some(false));
    }
    let reason = "could not apply an own update: locked".to_owned();
    assert_eq!(
        state.step(Input::OwnMergeFailed {
            failure: refused("locked".into())
        }),
        vec![
            Effect::ClearPending {
                group_id: LOBBY.to_vec()
            },
            Effect::SetStalled {
                group_id: LOBBY.to_vec(),
                reason: reason.clone()
            },
            Effect::Emit(Event::CommitRefused {
                reason: reason.clone()
            }),
            Effect::FailJob {
                job: "rotate",
                failure: JobFailure::Stalled(reason),
            },
        ]
    );
    assert!(state.own_commit.is_none());
}

// spec: client-runtime/no-envelope-is-skipped
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn tries_while_the_database_is_unavailable_never_count() {
    let mut state = connected(Instant::now());
    for welcome in [false, true] {
        for _ in 0..MAX_COMMIT_APPLY_FAILURES * 2 {
            let effects = state.step(Input::Applied {
                group_id: LOBBY.to_vec(),
                server_seq: 4,
                welcome,
                outcome: Err(unavailable()),
            });
            assert_eq!(effects, vec![Effect::Redeliver]);
        }
    }
    assert!(state.apply_failures.is_empty());

    let mut own = own_commit("rotate", LOBBY);
    own.accepted = Some(6);
    state.own_commit = Some(own);
    for _ in 0..MAX_COMMIT_APPLY_FAILURES * 2 {
        let effects = state.step(Input::OwnMergeFailed {
            failure: unavailable(),
        });
        assert_eq!(effects, vec![Effect::Redeliver]);
    }
    assert!(state.own_commit.is_some());
}
