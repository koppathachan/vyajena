//! Membership decisions after MLS processing, given as data to the pure step:
//! prompts, automatic adds, server Removes, merged commits and Welcomes, with
//! no server.

use std::time::{Duration, Instant};

use crate::support::step::{DM, Env, LOBBY, Step, connected, wall};
use client::engine::step::{
    DeviceNotice, Effect, Input, JobSpec, JoinNotice, Joined, JoinedKind, Merged, RemovedNotice,
    ServerRemoves, Standing, server_removes,
};
use client::{AdminEventKind, ChatId, DeviceId, Event, Member, UserId};
use protocol::group_membership::GroupKind;

type Effects = Vec<Effect<&'static str, Env>>;

const ADMIN_DEVICE: DeviceId = [1; 16];
const BOB_PHONE: DeviceId = [2; 16];
const BOB_TABLET: DeviceId = [3; 16];

fn user(name: &str) -> UserId {
    UserId::new(name, "s")
}

fn notice(is_admin: bool, is_dm: bool, device: DeviceId) -> DeviceNotice {
    DeviceNotice {
        group_id: if is_dm { DM.to_vec() } else { LOBBY.to_vec() },
        user: user("bob"),
        device,
        own_device: ADMIN_DEVICE,
        own_user: user("akira"),
        is_dm,
        is_admin,
        chat: Some(ChatId(5)),
    }
}

fn merged(side: bool, added: &[DeviceId], removed: &[DeviceId], by: &str) -> Merged {
    let list = |devices: &[DeviceId]| devices.iter().map(|d| (user("bob"), *d)).collect();
    Merged {
        group_id: LOBBY.to_vec(),
        side,
        named_like: side,
        added: list(added),
        removed: list(removed),
        by: Some(user(by)),
        automatic: Vec::new(),
        stayed: Vec::new(),
        own_user: user("bob"),
        own_device: BOB_PHONE,
        is_admin: false,
    }
}

fn asks(notice: DeviceNotice, standing: Standing) -> Effects {
    connected(Instant::now()).step(Input::RejoinNotice {
        notice,
        standing,
        seen: Some(vec![4]),
    })
}

// spec: group-membership/approved-devices-return-without-a-person
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_device_the_own_copy_vouches_for_is_added_without_a_question() {
    let added = |group_id: &[u8]| {
        vec![Effect::Queue(JobSpec::Readd {
            group_id: group_id.to_vec(),
            user: user("bob"),
            device: BOB_PHONE,
            seen: Some(vec![4]),
        })]
    };
    let approved = |notice| asks(notice, Standing::Approved);
    assert_eq!(approved(notice(true, false, BOB_PHONE)), added(LOBBY));
    assert_eq!(approved(notice(false, true, BOB_PHONE)), added(DM));
    let mut own = notice(false, false, BOB_PHONE);
    own.own_user = user("bob");
    assert_eq!(approved(own), added(LOBBY));
    let mut hidden = notice(true, false, BOB_PHONE);
    hidden.chat = None;
    assert_eq!(approved(hidden), added(LOBBY));

    assert!(approved(notice(false, false, BOB_PHONE)).is_empty());
    assert!(approved(notice(true, false, ADMIN_DEVICE)).is_empty());
}

// spec: group-membership/approved-devices-return-without-a-person
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn any_other_device_is_a_question_for_who_may_add_it_and_commits_nothing() {
    let question = |group_id: &[u8]| {
        vec![Effect::AskReadd {
            group_id: group_id.to_vec(),
            user: user("bob"),
            device: BOB_PHONE,
        }]
    };
    let unknown = |notice| asks(notice, Standing::Unknown);
    assert_eq!(unknown(notice(true, false, BOB_PHONE)), question(LOBBY));
    assert_eq!(unknown(notice(false, true, BOB_PHONE)), question(DM));
    let mut own = notice(false, false, BOB_PHONE);
    own.own_user = user("bob");
    assert_eq!(unknown(own), question(LOBBY));

    assert!(unknown(notice(false, false, BOB_PHONE)).is_empty());
    assert!(unknown(notice(true, false, ADMIN_DEVICE)).is_empty());
    let mut no_chat = notice(true, false, BOB_PHONE);
    no_chat.chat = None;
    assert!(unknown(no_chat).is_empty());
    assert!(asks(notice(true, false, BOB_PHONE), Standing::FollowsChat).is_empty());
}

// spec: group-membership/approved-devices-return-without-a-person
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_remove_prompt_surfaces_an_extra_device_and_changes_nothing() {
    let mut state = connected(Instant::now());
    assert_eq!(
        state.step(Input::RemovePrompt(notice(true, false, BOB_TABLET))),
        vec![Effect::Emit(Event::RemovePrompt {
            chat: ChatId(5),
            user: user("bob"),
            device: BOB_TABLET,
        })]
    );
    assert!(
        state
            .step(Input::RemovePrompt(notice(false, false, BOB_TABLET)))
            .is_empty()
    );
}

// spec: group-membership/automatic-add-of-new-users
// spec: direct-messages/dm-members-kept-complete
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn join_notices_add_new_lobby_devices_on_admins_and_any_other_dm_device() {
    let mut state = connected(Instant::now());
    let join = |side: bool, is_admin: bool, in_lobby: bool, device: DeviceId| {
        Input::JoinNotice(JoinNotice {
            group_id: if side { DM.to_vec() } else { LOBBY.to_vec() },
            user: user("bob"),
            device,
            side,
            is_admin,
            own_device: ADMIN_DEVICE,
            in_lobby,
        })
    };
    assert_eq!(
        state.step(join(false, true, false, BOB_PHONE)),
        vec![Effect::Queue(JobSpec::AddNew {
            user: user("bob"),
            device: BOB_PHONE,
        })]
    );
    assert!(state.step(join(false, false, false, BOB_PHONE)).is_empty());
    assert!(state.step(join(false, true, true, BOB_PHONE)).is_empty());
    assert_eq!(
        state.step(join(true, false, false, BOB_TABLET)),
        vec![Effect::Queue(JobSpec::AddToDm {
            group_id: DM.to_vec(),
            user: user("bob"),
            device: BOB_TABLET,
        })]
    );
    assert!(
        state
            .step(join(true, false, false, ADMIN_DEVICE))
            .is_empty()
    );
}

// spec: group-membership/inactive-devices-are-kept-out
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn server_proposals_are_committed_by_admins_and_dm_members_and_always_acked() {
    let mut state = connected(Instant::now());
    let stored = |from_server: bool, is_dm: bool, is_admin: bool| Input::ProposalStored {
        group_id: LOBBY.to_vec(),
        server_seq: 4,
        from_server,
        is_dm,
        is_admin,
    };
    let ack = Effect::Ack {
        group_id: LOBBY.to_vec(),
        server_seq: 4,
    };
    let commit = Effect::Queue(JobSpec::CommitServerRemoves {
        group_id: LOBBY.to_vec(),
    });
    assert_eq!(
        state.step(stored(true, false, true)),
        vec![commit.clone(), ack.clone()]
    );
    assert_eq!(
        state.step(stored(true, true, false)),
        vec![commit, ack.clone()]
    );
    assert_eq!(state.step(stored(true, false, false)), vec![ack.clone()]);
    assert_eq!(state.step(stored(false, true, true)), vec![ack]);
}

// spec: group-membership/liveness-never-ends-a-membership
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_server_remove_of_the_own_leaf_is_refused_and_others_are_committed() {
    assert_eq!(server_removes(false, &[], 2), ServerRemoves::Nothing);
    assert_eq!(server_removes(true, &[4, 7], 2), ServerRemoves::Commit);
    assert_eq!(
        server_removes(true, &[4, 2], 2),
        ServerRemoves::RefuseOwnLeaf
    );
}

// spec: activity-pet/the-pet-can-die-and-be-chosen-again
// spec: group-membership/liveness-never-ends-a-membership
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn being_unreachable_starves_the_pet_and_wedges_nothing() {
    let mut state = connected(Instant::now());
    let missed_since = wall() - Duration::from_secs(10 * 86_400);
    let effects = state.step(Input::RemovedNotice(RemovedNotice {
        in_dm: false,
        has_group: true,
        missed_since: Some(missed_since),
        wall: wall(),
    }));
    assert_eq!(
        effects,
        vec![
            Effect::PetStarved {
                missed_ms: client::pet::ms(missed_since),
                now_ms: client::pet::ms(wall()),
            },
            Effect::Emit(Event::RemovedForInactivity { missed_since }),
        ]
    );
    assert!(state.wedged.is_empty());
    let in_dm = RemovedNotice {
        in_dm: true,
        has_group: true,
        missed_since: None,
        wall: wall(),
    };
    assert!(state.step(Input::RemovedNotice(in_dm)).is_empty());
}

// spec: client-runtime/events-in-order
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_lobby_commit_tells_the_ui_who_changed_what_and_re_sends_to_added_devices() {
    let mut state = connected(Instant::now());
    let effects: Effects = state.step(Input::CommitMerged(merged(
        false,
        &[BOB_TABLET],
        &[],
        "bob",
    )));
    assert_eq!(
        effects,
        vec![
            Effect::Emit(Event::MembersChanged {
                added: vec![Member {
                    user: user("bob"),
                    device: BOB_TABLET
                }],
                removed: Vec::new(),
                by: Some(user("bob")),
                automatic: Vec::new(),
            }),
            Effect::ResendState,
        ]
    );
    let effects: Effects = state.step(Input::CommitMerged(merged(
        false,
        &[],
        &[BOB_TABLET],
        "bob",
    )));
    assert_eq!(effects.len(), 1);
}

// spec: device-pause/a-paused-device-stays-a-member
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_pause_and_a_return_are_nobody_leaving_or_joining() {
    let mut state = connected(Instant::now());
    let quiet = Event::MembersChanged {
        added: Vec::new(),
        removed: Vec::new(),
        by: Some(user("alice")),
        automatic: Vec::new(),
    };
    let automatic = vec![Member {
        user: user("bob"),
        device: BOB_TABLET,
    }];
    let mut pause = merged(false, &[], &[BOB_TABLET], "alice");
    pause.stayed = vec![BOB_TABLET];
    pause.automatic = automatic.clone();
    assert_eq!(
        state.step(Input::CommitMerged(pause)),
        vec![Effect::Emit(quiet.clone())]
    );
    // A returned device still needs the state it missed.
    let mut back = merged(false, &[BOB_TABLET], &[], "alice");
    back.stayed = vec![BOB_TABLET];
    back.automatic = automatic;
    assert_eq!(
        state.step(Input::CommitMerged(back)),
        vec![Effect::Emit(quiet), Effect::ResendState]
    );
    let mut own_pause = merged(true, &[], &[BOB_PHONE], "alice");
    own_pause.stayed = vec![BOB_PHONE];
    assert_eq!(
        state.step(Input::CommitMerged(own_pause)),
        vec![Effect::Emit(Event::ChatsChanged)]
    );
}

// spec: local-notifications/admin-event-notifications-are-fixed-content-free-phrases
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn being_removed_from_a_named_group_by_another_user_is_an_admin_event() {
    let mut state = connected(Instant::now());
    let removed_event = Effect::AdminEvent {
        kind: AdminEventKind::Removed,
        group_id: LOBBY.to_vec(),
    };
    let effects: Effects = state.step(Input::CommitMerged(merged(
        true,
        &[],
        &[BOB_PHONE],
        "akira",
    )));
    assert_eq!(
        effects,
        vec![removed_event.clone(), Effect::Emit(Event::ChatsChanged)]
    );
    // Not when this user unlinked its own device, nor for the server's
    // inactivity Remove.
    let effects: Effects = state.step(Input::CommitMerged(merged(true, &[], &[BOB_PHONE], "bob")));
    assert!(!effects.contains(&removed_event));
    let mut automatic = merged(true, &[], &[BOB_PHONE], "akira");
    automatic.automatic = vec![Member {
        user: user("bob"),
        device: BOB_PHONE,
    }];
    let effects: Effects = state.step(Input::CommitMerged(automatic));
    assert!(!effects.contains(&removed_event));
    // An admin re-sends the group's state to devices it added.
    let mut added = merged(true, &[BOB_TABLET], &[], "bob");
    added.is_admin = true;
    let effects: Effects = state.step(Input::CommitMerged(added));
    assert_eq!(
        effects,
        vec![
            Effect::Emit(Event::ChatsChanged),
            Effect::ResendNamedState {
                group_id: LOBBY.to_vec()
            }
        ]
    );
}

// spec: group-membership/re-add-after-an-unusable-welcome
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn an_unusable_lobby_welcome_asks_to_be_re_added_and_a_dm_one_is_only_acked() {
    let mut state = connected(Instant::now());
    let unusable = |kind| Input::WelcomeUnusable {
        group_id: LOBBY.to_vec(),
        server_seq: 6,
        reason: "unverified leaf".into(),
        kind,
    };
    let ack = Effect::Ack {
        group_id: LOBBY.to_vec(),
        server_seq: 6,
    };
    for kind in [Some(GroupKind::Dm), Some(GroupKind::Named)] {
        assert_eq!(state.step(unusable(kind)), vec![ack.clone()]);
    }
    for kind in [None, Some(GroupKind::System)] {
        let effects: Effects = state.step(unusable(kind));
        assert_eq!(
            effects,
            vec![
                Effect::Emit(Event::CommitRefused {
                    reason: "unverified leaf".into()
                }),
                ack.clone(),
                Effect::Queue(JobSpec::RequestReadd {
                    refused_seq: 6,
                    reason: "unverified leaf".into(),
                    wedged: false,
                    group_id: LOBBY.to_vec(),
                }),
            ]
        );
    }
}

// spec: group-membership/orphaned-device-self-recovery
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn joining_again_from_a_welcome_ends_the_wedge() {
    let mut state: Step = connected(Instant::now());
    state.mark_wedged(DM, "a message at epoch 9 while this device is at 3".into());
    state.server_epochs.insert(DM.to_vec(), 9);
    state.out_of_sync.insert(DM.to_vec());
    state.wedged_readd_asked.insert(DM.to_vec());
    let effects = state.step(Input::Joined(Joined {
        group_id: DM.to_vec(),
        server_seq: 11,
        kind: JoinedKind::Dm,
        repinned: vec![user("carol")],
    }));
    assert_eq!(
        effects,
        vec![
            Effect::Emit(Event::Rejoined),
            Effect::IdentityKeyChanged(user("carol")),
            Effect::Emit(Event::ChatsChanged),
            Effect::RequestHistory {
                group_id: DM.to_vec()
            },
            Effect::Ack {
                group_id: DM.to_vec(),
                server_seq: 11
            },
        ]
    );
    assert!(state.wedged.is_empty() && state.server_epochs.is_empty());
    assert!(state.out_of_sync.is_empty() && state.wedged_readd_asked.is_empty());
    let lobby: Effects = state.step(Input::Joined(Joined {
        group_id: LOBBY.to_vec(),
        server_seq: 2,
        kind: JoinedKind::Lobby { rejoined: false },
        repinned: Vec::new(),
    }));
    assert_eq!(lobby.get(1), Some(&Effect::Emit(Event::JoinedGroup)));
}

// spec: group-membership/orphaned-device-self-recovery
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn a_re_sync_asks_again_for_each_wedged_group_or_else_the_lobby() {
    let mut state = connected(Instant::now());
    assert_eq!(
        state.step(Input::Resync {
            stalled: Vec::new()
        }),
        vec![Effect::Queue(JobSpec::RequestReadd {
            refused_seq: 0,
            reason: "re-sync".into(),
            wedged: true,
            group_id: Vec::new(),
        })]
    );
    state.wedged_readd_asked.insert(DM.to_vec());
    let effects: Effects = state.step(Input::Resync {
        stalled: vec![(DM.to_vec(), "refused".into())],
    });
    assert!(effects.is_empty());
    assert!(state.wedged_readd_asked.is_empty());
}

// spec: device-history-sync/channel-posts-travel-in-the-channels-group-backfill
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn joining_the_channels_group_requests_its_history_and_is_no_admin_event() {
    const CHANNELS: &[u8] = b"channels";
    let mut state: Step = connected(Instant::now());
    let effects: Effects = state.step(Input::Joined(Joined {
        group_id: CHANNELS.to_vec(),
        server_seq: 4,
        kind: JoinedKind::Named { channels: true },
        repinned: Vec::new(),
    }));
    assert_eq!(
        effects,
        vec![
            Effect::Emit(Event::ChatsChanged),
            Effect::RequestHistory {
                group_id: CHANNELS.to_vec()
            },
            Effect::Ack {
                group_id: CHANNELS.to_vec(),
                server_seq: 4
            },
        ]
    );
}
