//! The referee's game pushes end to end: the chat server and the game server
//! in-process and linked, two players in a DM whose hidden game group holds the
//! game server's referee, and the refereed push policy sending through a
//! recording notifier in place of `vyajena-notify`.

mod support;

use std::sync::Arc;
use std::time::Duration;

use client::{
    ChatId, Client, ConnectionState, Event, GamePushSetting, MuteTarget, PushPlatform, PushToken,
};
use parking_lot::Mutex;
use protocol::game_push::{REFEREE_FRESH_KEY_MIN_INTERVAL, REFEREE_HELLO_REPEAT_DELAYS};
use push::{Notifier, Payload, SendResult, Target};
use push_open::GamePushKeys as _;
use referee::Store;
use refereed::game_push::{GamePush, GamePushConfig};

use support::Check;
use support::away;
use support::device::{self, Device, PUSH_APP_ID, user};
use support::server::{ADMIN, TestServer};

/// What the recording notifier was asked to send.
type Sent = Vec<(Target, Payload)>;

/// Stands in for `vyajena-notify`: records every send and reports it sent.
#[derive(Default)]
struct Recorder {
    sent: Mutex<Sent>,
}

#[tonic::async_trait]
impl Notifier for Recorder {
    async fn send(&self, target: Target, payload: Payload) -> SendResult {
        self.sent.lock().push((target, payload));
        SendResult::Sent
    }
}

impl Recorder {
    fn take(&self) -> Sent {
        std::mem::take(&mut *self.sent.lock())
    }
}

/// The referee device with its push policy and store.
struct Referee {
    device: Device,
    store: Store,
    _store_dir: tempfile::TempDir,
    push: GamePush,
}

impl Referee {
    async fn sweep(&mut self) {
        let now = self.device.client.now();
        self.push
            .sweep(&self.device.client, &self.store, now)
            .await
            .check("sweep");
    }

    /// Sweeps until `f` holds over the store, or panics.
    async fn sweep_until(&mut self, what: &str, f: impl Fn(&Store) -> bool) {
        let deadline = tokio::time::Instant::now() + device::WAIT;
        loop {
            self.sweep().await;
            if f(&self.store) {
                return;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for {what}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

const AKIRA_TOKEN: &str = "aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01";
const BOB_TOKEN: &str = "bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02";

fn apns(token: &str) -> PushToken {
    PushToken {
        platform: PushPlatform::Apns,
        token: token.to_owned(),
    }
}

/// The sealed pushes to `token`, as (kid, ciphertext).
fn sealed_to(sent: &Sent, token: &str) -> Vec<(Vec<u8>, Vec<u8>)> {
    sent.iter()
        .filter_map(|(target, payload)| match (target, payload) {
            (Target::Token(t), Payload::Sealed { kid, ciphertext }) if t.token == token => {
                Some((kid.clone(), ciphertext.clone()))
            }
            _ => None,
        })
        .collect()
}

/// Opens one sealed push with `device`'s own game push keys.
fn open_push(device: &Device, kid: &[u8], ciphertext: &[u8]) -> push_open::GamePushView {
    let key = device
        .push_keys
        .get(kid)
        .check("read the push key")
        .check("the device holds the push key");
    push_open::open(&key, kid, ciphertext).check("open the game push")
}

async fn wait_folded(device: &Device, chat: ChatId, game_id: [u8; 16], drawn: usize) {
    device
        .wait_until("the move is folded", |c: &Client| {
            c.game_state(chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.drawn.len() >= drawn)
        })
        .await;
}

/// Two players with a DM and push tokens on the chat server, and the game
/// server's referee; no game yet.
struct Seated {
    akira: Device,
    bob: Device,
    group: ChatId,
    bob_group: ChatId,
    referee: Referee,
    notifier: Arc<Recorder>,
    servers: (TestServer, TestServer),
}

/// `peer` is the name of the second player.
async fn seated(peer: &str) -> Seated {
    let referee_device = Device::new().await;
    let identity = support::referee::identity_public(&referee_device.keys);
    let (chat, game) = TestServer::start_game_pair(&identity).await;
    support::referee::register(
        &referee_device.client,
        &game,
        &support::referee::referee_user(),
    )
    .await;

    let akira = device::admin_with_group(&chat).await;
    let bob = device::member_of_group(&akira, peer).await;
    for d in [&akira, &bob] {
        d.wait_until("the chat server offers the referee", |c: &Client| {
            c.offered_referee().ok().flatten() == Some(support::referee::referee_user())
        })
        .await;
    }
    akira
        .client
        .set_push_token(Some(apns(AKIRA_TOKEN)))
        .await
        .check("akira's token");
    bob.client
        .set_push_token(Some(apns(BOB_TOKEN)))
        .await
        .check("bob's token");
    let group = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_group = bob.client.open_dm(&akira.user()).await.check("bob's dm");

    let notifier = Arc::new(Recorder::default());
    let store_dir = support::temp_dir();
    let referee = Referee {
        store: Store::open(&store_dir.path().join("referee.sqlite")).check("referee store"),
        _store_dir: store_dir,
        push: GamePush::new(
            GamePushConfig {
                enabled: true,
                app_ids: vec![PUSH_APP_ID.to_owned()],
            },
            notifier.clone(),
        ),
        device: referee_device,
    };

    Seated {
        akira,
        bob,
        group,
        bob_group,
        referee,
        notifier,
        servers: (chat, game),
    }
}

/// Two players in a DM on the chat server, the game server's referee in its
/// hidden game group, a game between them active, and both players
/// registered with the referee.
struct Table {
    akira: Device,
    bob: Device,
    group: ChatId,
    bob_group: ChatId,
    game_id: [u8; 16],
    referee: Referee,
    referee_chat: ChatId,
    group_id: Vec<u8>,
    notifier: Arc<Recorder>,
    _servers: (TestServer, TestServer),
}

async fn table() -> Table {
    let Seated {
        akira,
        bob,
        group,
        bob_group,
        mut referee,
        notifier,
        servers,
    } = seated("bob").await;

    let game_id = akira
        .client
        .start_game(group, 2, 2, &[bob.user()], 0, 0)
        .check("start the game");
    bob.wait_until("bob sees the game", |c: &Client| {
        c.game_state(bob_group, game_id).ok().flatten().is_some()
    })
    .await;
    bob.client.join_game(bob_group, game_id).check("bob joins");
    akira
        .wait_until("the game is active", |c: &Client| {
            c.game_state(group, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.active)
        })
        .await;
    referee
        .device
        .wait_until("the referee joins the game group", |c: &Client| {
            c.game_group_chats().is_ok_and(|chats| !chats.is_empty())
        })
        .await;
    let referee_chat = referee
        .device
        .client
        .game_group_chats()
        .check("referee game groups")[0];
    let group_id = referee
        .device
        .client
        .chat_group_id(referee_chat)
        .check("group id");
    referee
        .sweep_until("both players register", |store| {
            store
                .registrations_in(&group_id)
                .is_ok_and(|regs| regs.len() == 2)
        })
        .await;
    Table {
        akira,
        bob,
        group,
        bob_group,
        game_id,
        referee,
        referee_chat,
        group_id,
        notifier,
        _servers: servers,
    }
}

// spec: game-push/game-pushes-come-only-from-the-referee
// spec: game-referee/referee-sends-only-its-push-key-announcement
// spec: game-push/devices-register-sealed-to-the-referee
//
// A player's move reaches the other player as one push sealed to their own
// device key, sent by the referee; the referee itself writes nothing to the
// group but its push key announcement.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_pushes_the_next_player_through_the_referee() {
    let Table {
        akira,
        bob,
        group,
        bob_group,
        game_id,
        mut referee,
        referee_chat,
        group_id,
        notifier,
        _servers,
    } = table().await;
    referee
        .device
        .wait_until("the referee sees the game active", |c: &Client| {
            c.game_state(referee_chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.active)
        })
        .await;
    referee.sweep().await;
    notifier.take();

    let view = akira
        .client
        .game_state(group, game_id)
        .check("state")
        .check("the game");
    assert_eq!(view.player_on_turn, Some(akira.user()), "akira moves first");
    let edge = *view.legal_moves.first().check("a legal move");
    akira
        .client
        .play_move(group, game_id, edge)
        .check("akira moves");
    wait_folded(&referee.device, referee_chat, game_id, view.drawn.len() + 1).await;
    referee.sweep().await;

    let sent = notifier.take();
    assert!(
        sealed_to(&sent, AKIRA_TOKEN).is_empty(),
        "the mover gets no push"
    );
    let to_bob = sealed_to(&sent, BOB_TOKEN);
    assert_eq!(to_bob.len(), 1, "one push to the next player: {sent:?}");
    let (kid, ciphertext) = &to_bob[0];
    let opened = open_push(&bob, kid, ciphertext);
    assert_eq!(opened.kind, protocol::game_push::GamePushKind::YourTurn);
    assert!(
        akira.push_keys.get(kid).check("akira's keys").is_none(),
        "the push is sealed to bob's device key only"
    );

    let referee_user = referee.device.user();
    let written = akira
        .client
        .history_in(group, 500)
        .check("group messages")
        .into_iter()
        .filter(|m| m.sender == referee_user)
        .count();
    assert_eq!(written, 0, "the referee shows nothing in the group");

    // Bob mutes the DM, not its hidden game group: his registration carries
    // the DM's mute, so the referee stops pushing him there.
    let bob_user = bob.user().to_string();
    assert!(
        !referee
            .store
            .push_muted(&group_id, &bob_user)
            .check("muted")
    );
    bob.client
        .set_mute_pref(MuteTarget::Conversation(bob_group), true)
        .await
        .check("bob mutes the dm");
    referee
        .sweep_until("bob's registration says muted", |store| {
            store.push_muted(&group_id, &bob_user).unwrap_or(false)
        })
        .await;
}

/// `vyajena.v1.GamePushSetting.GAME_PUSH_SETTING_EVERY_MOVE`.
const EVERY_MOVE: i32 = 2;

// spec: game-push/devices-register-sealed-to-the-referee
//
// A registration the outbox fails (here: before it could go out, Bob's phone
// learns that he turned games off, stamped earlier as on his other phone)
// counts as not sent, so it goes out once games are back on.
#[tokio::test(flavor = "multi_thread")]
async fn a_failed_registration_goes_out_again() {
    let Table {
        mut bob,
        mut referee,
        _servers,
        ..
    } = table().await;
    let bob_user = bob.user().to_string();
    let relay = &_servers.0.relay;

    relay.cut();
    bob.wait_event("the drop", |e| {
        matches!(e, Event::Connection(ConnectionState::Connecting))
    })
    .await;
    bob.client
        .set_game_push_setting(GamePushSetting::EveryMove)
        .check("every move");
    bob.wait_until("the registration is queued", |c: &Client| {
        c.has_unsent().unwrap_or(false)
    })
    .await;
    let queued_at = bob.client.now();
    bob.clock.set(queued_at - Duration::from_secs(1));
    bob.client.set_games_off(true).check("games off");
    bob.clock.set(queued_at + Duration::from_secs(1));
    relay.restore();
    bob.wait_connected().await;
    bob.wait_until("the outbox is done", |c: &Client| {
        !c.has_unsent().unwrap_or(true)
    })
    .await;
    referee.sweep().await;
    assert_ne!(
        referee.store.push_setting(&bob_user).check("setting"),
        Some(EVERY_MOVE),
        "nothing goes out while games are off"
    );

    bob.clock.advance(Duration::from_secs(5));
    bob.client.set_games_off(false).check("games on");
    referee
        .sweep_until("bob's registration goes out again", |store| {
            store.push_setting(&bob_user).ok().flatten() == Some(EVERY_MOVE)
        })
        .await;
}

// spec: game-push/the-referee-announces-its-push-key
//
// Zoe sorts after the referee, so she joins the game group after it, and on a
// slow connection its hello reaches her before the settings that name it. She
// registers from the repeated hello.
#[tokio::test(flavor = "multi_thread")]
async fn a_player_added_after_the_referee_registers_from_a_repeated_hello() {
    let Seated {
        akira,
        bob: zoe,
        group,
        bob_group: zoe_group,
        mut referee,
        servers,
        ..
    } = seated("zoe").await;
    assert!(zoe.user().to_string() > support::referee::referee_user().to_string());
    servers.0.relay.delay(Duration::from_millis(60));
    let game_id = akira
        .client
        .start_game(group, 2, 2, &[zoe.user()], 0, 0)
        .check("start the game");
    let registered = |store: &Store, device: &Device| {
        store.registered_groups().is_ok_and(|groups| {
            groups.iter().any(|group| {
                store
                    .registrations_in(group)
                    .is_ok_and(|regs| regs.iter().any(|r| r.device == device.device_id()))
            })
        })
    };
    referee
        .sweep_until("akira registers and zoe sees the game", |store| {
            registered(store, &akira)
                && zoe
                    .client
                    .game_state(zoe_group, game_id)
                    .ok()
                    .flatten()
                    .is_some()
        })
        .await;

    referee
        .device
        .wait_until("the referee sees zoe join", |c: &Client| {
            c.game_group_chats().is_ok_and(|chats| {
                chats.iter().any(|chat| {
                    c.group_members(*chat)
                        .is_ok_and(|members| members.iter().any(|m| m.user == zoe.user()))
                })
            })
        })
        .await;
    referee.sweep().await;
    referee.device.clock.advance(REFEREE_HELLO_REPEAT_DELAYS[0]);
    referee
        .sweep_until("zoe registers", |store| registered(store, &zoe))
        .await;
}

// spec: game-push/the-referee-announces-its-push-key
//
// Bob's phone is off when the group gets a fresh key. His earlier registration
// does not end the repeats: the hello goes out again until he registers under
// the new key.
#[tokio::test(flavor = "multi_thread")]
async fn a_fresh_key_is_repeated_until_every_device_registers_again() {
    let Table {
        akira,
        mut bob,
        mut referee,
        group_id,
        _servers,
        ..
    } = table().await;
    referee.sweep().await;
    assert_eq!(referee.push.next_due(), None, "everybody is registered");
    let announced = |store: &Store| {
        store
            .push_hello(&group_id)
            .check("the hello")
            .check("a hello was sent")
            .key_id
    };
    let first_key = announced(&referee.store);
    let akira_reg = |store: &Store| {
        store
            .registrations_in(&group_id)
            .check("registrations")
            .into_iter()
            .find(|reg| reg.device == akira.device_id())
            .check("akira's registration")
            .updated_at_ms
    };
    let first_reg = akira_reg(&referee.store);

    bob.client.stop();
    let asked = referee.device.client.now();
    let asked_ms = asked
        .duration_since(std::time::UNIX_EPOCH)
        .check("a time")
        .as_millis();
    referee
        .store
        .note_vyrds_key_missing(
            &group_id,
            &bob.user().to_string(),
            &bob.device_id(),
            i64::try_from(asked_ms).check("a time"),
        )
        .check("a lost key");
    referee.device.clock.advance(REFEREE_FRESH_KEY_MIN_INTERVAL);
    referee
        .sweep_until("akira registers again", |store| {
            akira_reg(store) > first_reg
        })
        .await;
    assert_ne!(announced(&referee.store), first_key);
    assert!(
        referee.push.next_due().is_some(),
        "the hello is repeated for bob"
    );

    bob.restart().await;
    let bob_id = bob.device_id();
    referee
        .sweep_until("bob registers again", |store| {
            store
                .registrations_in(&group_id)
                .is_ok_and(|regs| regs.iter().all(|reg| reg.updated_at_ms > first_reg))
        })
        .await;
    assert!(
        referee
            .store
            .registrations_in(&group_id)
            .check("registrations")
            .iter()
            .any(|reg| reg.device == bob_id)
    );
    referee.sweep().await;
    assert_eq!(referee.push.next_due(), None, "the repeats ended");
}

// spec: device-pause/a-quiet-device-is-paused
// spec: device-pause/a-paused-device-stays-a-member
// spec: self-rejoin/a-device-returns-without-help
//
// It is Bob's turn when his phone goes quiet, and the referee is away as long.
// Bob's phone is paused and the referee is not; Bob keeps his seat, returns to
// the game group and moves, and the referee pushes Akira.
#[tokio::test(flavor = "multi_thread")]
async fn a_paused_player_returns_and_makes_his_move() {
    let Table {
        mut akira,
        mut bob,
        group,
        bob_group,
        game_id,
        mut referee,
        referee_chat,
        group_id,
        notifier,
        _servers: (chat, _game),
    } = table().await;
    let edge = |device: &Device, chat| {
        let view = device
            .client
            .game_state(chat, game_id)
            .check("state")
            .check("the game");
        assert!(view.active && view.outcome.is_none() && view.your_turn);
        assert_eq!(view.players, [user(ADMIN), user("bob")]);
        *view.legal_moves.first().check("a legal move")
    };
    akira
        .client
        .play_move(group, game_id, edge(&akira, group))
        .check("akira moves");
    wait_folded(&bob, bob_group, game_id, 1).await;
    wait_folded(&referee.device, referee_chat, game_id, 1).await;
    referee.sweep().await;

    away::go_offline(&chat, &bob).await;
    referee.device.client.stop();
    away::pass(&chat, away::AWAY, &mut [&mut akira]).await;
    away::wait_paused(&chat, &bob, 3).await;
    away::start(&mut referee.device).await;
    referee.sweep().await;
    let paused_referee = away::count(
        &chat,
        "SELECT count(*) FROM paused_devices WHERE device_id = ?1",
        referee.device.device_id(),
    );
    assert_eq!(paused_referee.await, 0);
    referee
        .device
        .wait_until("the referee sees the pause", |c: &Client| {
            c.present_members(referee_chat)
                .is_ok_and(|present| present.iter().all(|m| m.device != bob.device_id()))
        })
        .await;
    referee.sweep().await;
    assert_eq!(
        referee
            .device
            .client
            .group_members(referee_chat)
            .check("members")
            .len(),
        2,
        "a paused player stays a member"
    );
    assert_eq!(
        referee
            .store
            .registrations_in(&group_id)
            .check("registrations")
            .len(),
        2
    );
    for (device, chat) in [(&akira, group), (&referee.device, referee_chat)] {
        let view = device
            .client
            .game_state(chat, game_id)
            .check("state")
            .check("the game");
        assert!(view.active && view.outcome.is_none() && view.resigned.is_empty());
        assert_eq!(view.player_on_turn, Some(user("bob")));
    }
    notifier.take();

    away::start(&mut bob).await;
    referee
        .device
        .wait_until("the referee takes bob's return", |c: &Client| {
            c.present_members(referee_chat)
                .is_ok_and(|present| present.iter().any(|m| m.device == bob.device_id()))
        })
        .await;
    bob.client
        .play_move(bob_group, game_id, edge(&bob, bob_group))
        .check("bob moves");
    for (device, chat) in [(&akira, group), (&referee.device, referee_chat)] {
        wait_folded(device, chat, game_id, 2).await;
    }
    referee.sweep().await;
    assert_eq!(sealed_to(&notifier.take(), AKIRA_TOKEN).len(), 1);
}
