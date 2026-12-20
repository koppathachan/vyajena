//! The referee's game pushes end to end: the real chat server in-process, two
//! players and a referee device, and the refereed push policy sending through a
//! recording notifier in place of `vyajena-notify`.

mod support;

use std::sync::Arc;
use std::time::Duration;

use client::{ChatId, Client, PushPlatform, PushToken};
use parking_lot::Mutex;
use push::{Notifier, Payload, SendResult, Target};
use push_open::GamePushKeys as _;
use referee::Store;
use refereed::game_push::{GamePush, GamePushConfig};

use support::Check;
use support::device::{self, Device, PUSH_APP_ID};
use support::server::TestServer;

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

const AKHIL_TOKEN: &str = "aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01";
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

// spec: game-push/game-pushes-come-only-from-the-referee
// spec: game-referee/referee-sends-only-its-push-key-announcement
//
// A player's move reaches the other player as one push sealed to their own
// device key, sent by the referee; the referee itself writes nothing to the
// group but its push key announcement.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_pushes_the_next_player_through_the_referee() {
    let server = TestServer::start().await;
    let akhil = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&akhil, "bob").await;
    let referee_device = device::member_of_group(&akhil, "referee").await;

    let group = akhil
        .client
        .create_game_group(Some("Room"))
        .await
        .check("create the game group");
    for user in [bob.user(), referee_device.user()] {
        akhil
            .client
            .add_to_group(group, &user)
            .await
            .check("add to the game group");
    }
    akhil
        .client
        .set_group_referee(group, Some(&referee_device.user()))
        .check("name the referee");
    akhil
        .client
        .set_push_token(Some(apns(AKHIL_TOKEN)))
        .await
        .check("akhil's token");
    bob.client
        .set_push_token(Some(apns(BOB_TOKEN)))
        .await
        .check("bob's token");
    bob.wait_until("bob sees the referee", |c: &Client| {
        c.chats().is_ok_and(|chats| {
            chats
                .iter()
                .any(|chat| c.group_referee(chat.id).ok().flatten().is_some())
        })
    })
    .await;
    let bob_group = bob
        .client
        .chats()
        .check("bob's chats")
        .into_iter()
        .find(|chat| bob.client.is_game_chat(chat.id).unwrap_or(false))
        .check("bob's game group")
        .id;

    let notifier = Arc::new(Recorder::default());
    let store_dir = support::temp_dir();
    let mut referee = Referee {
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
    let group_id = akhil.client.chat_group_id(group).check("group id");
    referee
        .sweep_until("both players register", |store| {
            store
                .registrations_in(&group_id)
                .is_ok_and(|regs| regs.len() == 2)
        })
        .await;

    let game_id = akhil
        .client
        .start_game(group, 2, 2, &[bob.user()], 0, 0)
        .check("start the game");
    bob.wait_until("bob sees the game", |c: &Client| {
        c.game_state(bob_group, game_id).ok().flatten().is_some()
    })
    .await;
    bob.client.join_game(bob_group, game_id).check("bob joins");
    akhil
        .wait_until("the game is active", |c: &Client| {
            c.game_state(group, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.active)
        })
        .await;
    let referee_chat = referee
        .device
        .client
        .chats()
        .check("referee chats")
        .into_iter()
        .find(|chat| referee.device.client.is_game_chat(chat.id).unwrap_or(false))
        .check("referee's game group")
        .id;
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

    let view = akhil
        .client
        .game_state(group, game_id)
        .check("state")
        .check("the game");
    assert_eq!(view.player_on_turn, Some(akhil.user()), "akhil moves first");
    let edge = *view.legal_moves.first().check("a legal move");
    akhil
        .client
        .play_move(group, game_id, edge)
        .check("akhil moves");
    wait_folded(&referee.device, referee_chat, game_id, view.drawn.len() + 1).await;
    referee.sweep().await;

    let sent = notifier.take();
    assert!(
        sealed_to(&sent, AKHIL_TOKEN).is_empty(),
        "the mover gets no push"
    );
    let to_bob = sealed_to(&sent, BOB_TOKEN);
    assert_eq!(to_bob.len(), 1, "one push to the next player: {sent:?}");
    let (kid, ciphertext) = &to_bob[0];
    let opened = open_push(&bob, kid, ciphertext);
    assert_eq!(opened.kind, protocol::game_push::GamePushKind::YourTurn);
    assert_eq!(opened.room_name, "Room");
    assert!(
        akhil.push_keys.get(kid).check("akhil's keys").is_none(),
        "the push is sealed to bob's device key only"
    );

    let referee_user = referee.device.user();
    let written = akhil
        .client
        .history_in(group, 500)
        .check("group messages")
        .into_iter()
        .filter(|m| m.sender == referee_user)
        .count();
    assert_eq!(written, 0, "the referee shows nothing in the group");
}
