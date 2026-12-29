//! When this device puts itself back into a group, asks for help, or does what
//! the server asks of a member: the step, without a server (self-rejoin: A
//! device returns without help; A waiting return never blocks the user;
//! device-pause: A quiet device is paused).

use std::time::{Duration, Instant};

use crate::support::step::{DM, Env, LOBBY, Step, connected, own_commit, wall};
use client::engine::step::pause::MAX_UPKEEP_DELAY;
use client::engine::step::rejoin::{External, RejoinFailure, people_joined, refusal};
use client::engine::step::{
    Effect, Input, JobSpec, OwnOutcome, Rejection, Surface, Timers, recover_job,
};
use client::membership::pause::Owed;
use client::{ChatId, Event, Member, UserId};
use protocol::self_rejoin::MAX_REJOIN_ATTEMPTS;

type Effects = Vec<Effect<&'static str, Env>>;

fn surface(state: &mut Step, group: &[u8], reason: &str) -> Effects {
    state.step(Input::Surface(Surface {
        group_id: group.to_vec(),
        reason: reason.into(),
        is_main: group == LOBBY,
        chat: 12,
        held: Vec::new(),
    }))
}

fn rejoin(group: &[u8]) -> Effect<&'static str, Env> {
    Effect::Queue(JobSpec::Rejoin {
        group_id: group.to_vec(),
    })
}

fn readd(group_id: &[u8], reason: &str) -> Effect<&'static str, Env> {
    Effect::Queue(JobSpec::RequestReadd {
        refused_seq: 0,
        reason: reason.into(),
        wedged: true,
        group_id: group_id.to_vec(),
    })
}

fn failed(state: &mut Step, group: &[u8], failure: RejoinFailure) -> Effects {
    state.step(Input::RejoinFailed {
        group_id: group.to_vec(),
        is_main: group == LOBBY,
        failure,
    })
}

// spec: self-rejoin/a-device-returns-without-help
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_waiting_group_is_returned_to_only_after_the_backlog() {
    let mut state = connected(Instant::now());
    assert_eq!(
        surface(&mut state, DM, "paused"),
        vec![
            Effect::Heartbeat,
            Effect::Emit(Event::OutOfSync { chat: ChatId(12) }),
        ]
    );
    assert!(surface(&mut state, DM, "paused").is_empty());
    state.step(Input::BacklogRead);
    assert_eq!(surface(&mut state, DM, "paused"), vec![rejoin(DM)]);
    assert!(
        surface(&mut state, DM, "paused").is_empty(),
        "once per link"
    );
    // The next link asks for its own backlog first.
    state.step(Input::LinkLost);
    state.step(Input::LinkUp {
        now: Instant::now(),
        renew_at: wall(),
    });
    assert_eq!(surface(&mut state, DM, "paused"), vec![Effect::Heartbeat]);
}

// spec: self-rejoin/a-waiting-return-never-blocks-the-user
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn refused_returns_end_in_a_re_add_request() {
    let mut state = connected(Instant::now());
    let refused = || RejoinFailure::Refused("bad state".into());
    for _ in 1..MAX_REJOIN_ATTEMPTS {
        assert_eq!(failed(&mut state, DM, refused()), vec![rejoin(DM)]);
    }
    assert_eq!(
        failed(&mut state, DM, refused()),
        vec![readd(DM, "bad state")]
    );
    // Asked again on this link (a re-sync): no fourth external commit.
    state.step(Input::BacklogRead);
    assert!(surface(&mut state, DM, "paused").contains(&readd(DM, "paused")));
    // Another group has its own count, and so has the next link.
    assert_eq!(failed(&mut state, LOBBY, refused()), vec![rejoin(LOBBY)]);
    state.step(Input::LinkLost);
    assert_eq!(failed(&mut state, DM, refused()), vec![rejoin(DM)]);
}

// spec: self-rejoin/return-setting
// spec: self-rejoin/return-limit
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_device_that_may_not_return_alone_asks_at_once() {
    let mut state = connected(Instant::now());
    let not_allowed = || RejoinFailure::NotAllowed("the setting is off".into());
    assert_eq!(
        failed(&mut state, DM, not_allowed()),
        vec![readd(DM, "the setting is off")]
    );
    assert_eq!(
        failed(&mut state, LOBBY, not_allowed()),
        vec![readd(b"", "the setting is off")],
        "the lobby is named by no id"
    );
}

// spec: self-rejoin/who-may-rejoin
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_group_left_over_a_refused_commit_is_not_entered_alone() {
    let mut state = connected(Instant::now());
    state.step(Input::BacklogRead);
    let reason = refusal("a stranger's external commit");
    // A wedge found on the way does not hide the refusal.
    state.mark_wedged(DM, "behind".into());
    let waiting = state.wedged_groups(vec![(DM.to_vec(), reason.clone())]);
    assert_eq!(waiting, vec![(DM.to_vec(), reason.clone())]);
    let effects = surface(&mut state, DM, &reason);
    assert!(effects.contains(&readd(DM, &reason)), "{effects:?}");
    assert!(!effects.contains(&rejoin(DM)));
}

fn returning(state: &mut Step, epoch: u64) {
    let mut own = own_commit("rejoin", DM);
    own.external = Some(External {
        epoch,
        is_main: false,
    });
    own.sent = true;
    state.own_commit = Some(own);
}

// spec: self-rejoin/a-device-returns-without-help
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_stale_return_fetches_again_and_holds_up_no_other_job() {
    let mut state = connected(Instant::now());
    // Many devices returning at once: each stale answer names a newer epoch.
    for epoch in 7..20 {
        returning(&mut state, epoch);
        let effects = state.step(Input::OwnRejected(Rejection::StaleEpoch {
            current_epoch: epoch + 1,
        }));
        assert_eq!(effects, vec![rejoin(DM), Effect::ProcessDeferred]);
    }
    assert!(state.server_epochs.is_empty(), "nothing to catch up on");
    // A server that hands out a state it calls stale itself is refusing.
    for _ in 1..MAX_REJOIN_ATTEMPTS {
        returning(&mut state, 20);
        let stale = Rejection::StaleEpoch { current_epoch: 20 };
        assert!(state.step(Input::OwnRejected(stale)).contains(&rejoin(DM)));
    }
    returning(&mut state, 20);
    let effects = state.step(Input::OwnRejected(Rejection::Other(
        "REJECTION_REASON_POLICY_VIOLATION".into(),
    )));
    assert_eq!(
        effects,
        vec![
            readd(DM, "REJECTION_REASON_POLICY_VIOLATION"),
            Effect::ProcessDeferred
        ]
    );
}

// spec: self-rejoin/a-device-returns-without-help
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_rejected_return_drops_only_its_staged_group() {
    let mut state = connected(Instant::now());
    returning(&mut state, 7);
    let rejection = Rejection::StaleEpoch { current_epoch: 8 };
    assert_eq!(
        state.step(Input::OwnResult {
            msg_id: [7; 16],
            outcome: OwnOutcome::Rejected(rejection.clone()),
        }),
        vec![
            Effect::ClearPending {
                group_id: DM.to_vec()
            },
            Effect::Reject(rejection),
        ]
    );
}

// spec: self-rejoin/a-device-returns-without-help
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_return_asks_for_history_and_announces_no_add() {
    let mut state = connected(Instant::now());
    state.mark_wedged(DM, "behind".into());
    surface(&mut state, DM, "behind");
    let effects = state.step(Input::Returned {
        group_id: DM.to_vec(),
        is_main: false,
    });
    assert_eq!(
        effects,
        vec![
            Effect::Emit(Event::Rejoined),
            Effect::Emit(Event::ChatsChanged),
            Effect::RequestHistory {
                group_id: DM.to_vec()
            },
        ]
    );
    assert!(state.wedged_groups(Vec::new()).is_empty());
}

// spec: self-rejoin/a-device-returns-without-help
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn who_joined_meanwhile_is_shown_as_any_person_joining() {
    let member = |name: &str, device: u8| Member {
        user: UserId::new(name, "s"),
        device: [device; 16],
    };
    let newcomers = [member("dora", 1), member("carol", 2), member("dora", 3)];
    let joined = |added: Vec<Member>, name: &str| Event::MembersChanged {
        added,
        removed: Vec::new(),
        by: Some(UserId::new(name, "s")),
        automatic: Vec::new(),
    };
    assert_eq!(
        people_joined(true, None, &newcomers),
        vec![
            joined(vec![member("carol", 2)], "carol"),
            joined(vec![member("dora", 1), member("dora", 3)], "dora"),
        ]
    );
    assert_eq!(
        people_joined(false, Some(ChatId(12)), &newcomers),
        vec![Event::PeopleJoined {
            chat: ChatId(12),
            users: vec![UserId::new("carol", "s"), UserId::new("dora", "s")],
        }]
    );
    assert!(people_joined(true, None, &[]).is_empty());
    assert!(people_joined(false, Some(ChatId(12)), &[]).is_empty());
}

fn timers(now: Instant) -> Input<Env> {
    Input::Timers(Timers {
        now,
        wall: wall(),
        main_id: Some(LOBBY.to_vec()),
        upkeep: None,
        local_epochs: Default::default(),
        stalled: Vec::new(),
    })
}

// spec: device-pause/a-quiet-device-is-paused
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_upkeep_waits_its_moment_and_is_queued_once() {
    let now = Instant::now();
    let mut state = connected(now);
    let owed = |device: u8| Owed {
        quiet: vec![([device; 16], vec![device])],
        ..Owed::default()
    };
    let job = Effect::Queue(JobSpec::MembershipUpkeep {
        group_id: DM.to_vec(),
    });
    state.step(Input::MembershipUpkeep {
        group_id: DM.to_vec(),
        owed: owed(1),
        due: now + Duration::from_secs(1),
    });
    // The server repeats itself: the newest work counts, the wait goes on.
    state.step(Input::MembershipUpkeep {
        group_id: DM.to_vec(),
        owed: owed(2),
        due: now + MAX_UPKEEP_DELAY,
    });
    assert!(!state.step(timers(now)).contains(&job));
    let effects = state.step(timers(now + Duration::from_secs(1)));
    assert!(effects.contains(&job));
    assert_eq!(state.owed_upkeep[DM].owed, owed(2));
    assert!(!state.step(timers(now + MAX_UPKEEP_DELAY)).contains(&job));
    state.step(Input::LinkLost);
    assert!(state.owed_upkeep.is_empty(), "the server asks again");
}

// spec: client-runtime/resume-a-staged-own-commit-across-a-restart
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_upkeep_and_a_return_are_recovered_as_what_they_were() {
    for job in [
        JobSpec::MembershipUpkeep {
            group_id: DM.to_vec(),
        },
        JobSpec::Rejoin {
            group_id: LOBBY.to_vec(),
        },
    ] {
        let record = job.stored_purpose().expect("a commit job");
        assert_eq!(recover_job(&record, None), Some(job));
    }
}

// spec: self-rejoin/a-device-returns-without-help
#[test]
fn a_pause_the_server_only_tells_of_is_forgotten_once_back() {
    let mut state = connected(Instant::now());
    let told: Effects = state.step(Input::PausedUnseen {
        group_id: LOBBY.to_vec(),
    });
    assert!(told.is_empty());
    assert!(state.unseen_pauses.contains(LOBBY));
    let _: Effects = state.step(Input::Returned {
        group_id: LOBBY.to_vec(),
        is_main: true,
    });
    assert!(state.unseen_pauses.is_empty());
}
