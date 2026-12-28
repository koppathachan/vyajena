//! The referee's side of Vyrds end to end: the chat server and the game
//! server in-process and linked, the players' devices, and `refereed`'s
//! sweeps (the push policy, the Vyrds judge and the pushes for its moves)
//! over a referee store in a temp folder.

mod support;
#[path = "support/vyrds_rules.rs"]
mod vyrds_rules;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use client::games::GameKind;
use client::{
    ChatId, Client, ClientError, Event, GameSwitch, MessageBody, PushPlatform, PushToken,
};
use parking_lot::Mutex;
use protocol::game_push::{
    GamePushKind, REFEREE_FRESH_KEY_MIN_INTERVAL, REFEREE_HELLO_REPEAT_DELAYS,
};
use protocol::vyrds_games::SeatPhase;
use push::{Notifier, Payload, SendResult, Target};
use push_open::GamePushKeys as _;
use referee::{Outcome, Store};
use refereed::game_push::{GamePush, GamePushConfig};
use refereed::vyrds::Rules;
use vyrds_proto::v1;

use support::Check;
use support::away;
use support::device::{self, Device, PUSH_APP_ID};
use support::server::TestServer;
use vyrds_rules::{CENTRE, pass, place, refusal, resign, view};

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

/// The kinds of the sealed pushes to `token`, opened with `device`'s keys.
fn pushes_to(sent: &Sent, token: &str, device: &Device) -> Vec<GamePushKind> {
    sent.iter()
        .filter_map(|(target, payload)| match (target, payload) {
            (Target::Token(t), Payload::Sealed { kid, ciphertext }) if t.token == token => {
                let key = device
                    .push_keys
                    .get(kid)
                    .check("read the push key")
                    .check("the device holds the push key");
                Some(
                    push_open::open(&key, kid, ciphertext)
                        .check("open the game push")
                        .kind,
                )
            }
            _ => None,
        })
        .collect()
}

/// `refereed` as the daemon runs it: the referee's device core, its store,
/// the push policy and the Vyrds rules read from data files.
struct Referee {
    device: Device,
    store: Store,
    store_path: PathBuf,
    push: GamePush,
    notifier: Arc<Recorder>,
    rules: Rules,
    _dirs: (tempfile::TempDir, tempfile::TempDir),
}

fn game_push(notifier: &Arc<Recorder>) -> GamePush {
    GamePush::new(
        GamePushConfig {
            enabled: true,
            app_ids: vec![PUSH_APP_ID.to_owned()],
        },
        notifier.clone(),
    )
}

impl Referee {
    fn new(device: Device) -> Self {
        let store_dir = support::temp_dir();
        let rules_dir = support::temp_dir();
        let store_path = store_dir.path().join("referee.sqlite");
        let notifier = Arc::new(Recorder::default());
        Self {
            store: Store::open(&store_path).check("referee store"),
            store_path,
            push: game_push(&notifier),
            notifier,
            rules: vyrds_rules::all_a(rules_dir.path()),
            device,
            _dirs: (store_dir, rules_dir),
        }
    }

    /// One pass, as `refereed` makes after each event of its core.
    async fn sweep(&mut self) {
        let now = self.device.client.now();
        self.push
            .sweep(&self.device.client, &self.store, now)
            .await
            .check("the push sweep");
        let turned =
            refereed::vyrds::sweep(&self.device.client, &self.store, Some(&self.rules), now)
                .check("the Vyrds sweep");
        refereed::vyrds::push_turns(&mut self.push, &self.store, &turned, now).await;
    }

    /// Sweeps until `f` holds, or panics naming `what`.
    async fn sweep_until(&mut self, what: &str, mut f: impl FnMut(&Store) -> bool) {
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

    /// The id of its one game group, once it joined it.
    async fn game_group(&self) -> Vec<u8> {
        self.device
            .wait_until("the referee joins the game group", |c: &Client| {
                c.game_group_chats().is_ok_and(|chats| !chats.is_empty())
            })
            .await;
        let client = &self.device.client;
        let chat = client.game_group_chats().check("game groups")[0];
        client.chat_group_id(chat).check("group id")
    }

    /// The id of the key its last hello to `group_id` named.
    fn announced(&self, group_id: &[u8]) -> Vec<u8> {
        self.store
            .push_hello(group_id)
            .check("the hello")
            .check("a hello was sent")
            .key_id
    }

    /// One pass of the judge alone: what a daemon from before the fresh keys
    /// did for a group whose hello it had sent already.
    fn judge(&self) {
        let now = self.device.client.now();
        refereed::vyrds::sweep(&self.device.client, &self.store, Some(&self.rules), now)
            .check("the Vyrds sweep");
    }

    /// The daemon stops and starts again: its core, its store and its push
    /// policy are opened anew from what is on disk.
    async fn restart(&mut self) {
        self.device.restart().await;
        self.store = Store::open(&self.store_path).check("reopen the referee store");
        self.push = game_push(&self.notifier);
    }
}

/// Runs `f` on the database of `device`'s core.
fn core_db<T>(device: &Device, f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>) -> T {
    let path = device.data_dir().join("vyajena2.sqlite");
    f(&rusqlite::Connection::open(path).check("open the core's database"))
        .check("the core's database")
}

/// Whether `device` waits for no answer of the referee.
fn nothing_waits(device: &Device) -> bool {
    core_db(device, |db| {
        db.query_row("SELECT count(*) = 0 FROM vyrds_requests", [], |row| {
            row.get(0)
        })
    })
}

/// The game `game_id` of `chat` as `device` holds it: the number of accepted
/// moves, whether the view is its own, and the view.
fn held(device: &Device, chat: ChatId, game_id: [u8; 16]) -> Option<(u32, bool, v1::GameView)> {
    let table = device.client.vyrds_table(chat, game_id).ok().flatten()?;
    if table.view.is_empty() {
        return None;
    }
    Some((table.move_number, table.own, view(&table.view)))
}

/// Whether `device` holds its own view, with a rack, of the game after
/// `moves` accepted moves.
fn holds_own(device: &Device, chat: ChatId, game_id: [u8; 16], moves: u32) -> bool {
    held(device, chat, game_id)
        .is_some_and(|(number, own, view)| number == moves && own && !view.rack.is_empty())
}

/// Three members of the lobby with Vyrds on, Akira and Bob with push tokens,
/// the game server's referee, and Akira's game with Bob dealt by the referee.
struct Lobby {
    akira: Device,
    bob: Device,
    carol: Device,
    game_id: [u8; 16],
    group_id: Vec<u8>,
    referee: Referee,
    _servers: (TestServer, TestServer),
}

/// The players and the referee before any game, all with Vyrds on.
struct Players {
    akira: Device,
    bob: Device,
    carol: Device,
    referee: Referee,
    servers: (TestServer, TestServer),
}

async fn players() -> Players {
    support::init_logging();
    let referee_device = Device::new().await;
    let identity = support::referee::identity_public(&referee_device.keys);
    let servers = TestServer::start_game_pair_playing(&identity, &["pipopipette", "vyrds"]).await;
    support::referee::register(
        &referee_device.client,
        &servers.1,
        &support::referee::referee_user(),
    )
    .await;
    let referee = Referee::new(referee_device);

    let akira = device::admin_with_group(&servers.0).await;
    let bob = device::member_of_group(&akira, "bob").await;
    let carol = device::member_of_group(&akira, "carol").await;
    for d in [&akira, &bob, &carol] {
        d.wait_until("the chat server lists Vyrds", |c: &Client| {
            c.offered_referee().ok().flatten() == Some(support::referee::referee_user())
                && c.game_offered(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;
        d.client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    for (d, token) in [(&akira, AKIRA_TOKEN), (&bob, BOB_TOKEN)] {
        d.client
            .set_push_token(Some(apns(token)))
            .await
            .check("a push token");
    }
    for d in [&akira, &bob] {
        d.wait_until("the others have Vyrds on", |c: &Client| {
            [&akira, &bob].iter().all(|other| {
                c.user_plays(&other.user(), GameSwitch::Vyrds)
                    .unwrap_or(false)
            })
        })
        .await;
    }
    Players {
        akira,
        bob,
        carol,
        referee,
        servers,
    }
}

async fn dealt_game() -> Lobby {
    let Players {
        akira,
        bob,
        carol,
        mut referee,
        servers,
    } = players().await;
    let game_id = akira
        .client
        .start_vyrds_game(ChatId::MAIN, &[bob.user()])
        .check("start");
    let group_id = referee.game_group().await;
    referee
        .sweep_until("the invite reaches bob after the hello", |_| {
            bob.client
                .vyrds_referee_ready(ChatId::MAIN)
                .unwrap_or(false)
                && bob
                    .client
                    .vyrds_game(ChatId::MAIN, game_id)
                    .ok()
                    .flatten()
                    .is_some_and(|seats| seats.you_can_join)
        })
        .await;
    bob.client
        .join_vyrds_game(ChatId::MAIN, game_id)
        .check("join");
    referee
        .sweep_until(
            "both players hold their racks and are registered",
            |store| {
                holds_own(&akira, ChatId::MAIN, game_id, 0)
                    && holds_own(&bob, ChatId::MAIN, game_id, 0)
                    && store
                        .registrations_in(&group_id)
                        .is_ok_and(|regs| regs.len() >= 2)
            },
        )
        .await;
    Lobby {
        akira,
        bob,
        carol,
        game_id,
        group_id,
        referee,
        _servers: servers,
    }
}

/// Sends `mv` from `device` and sweeps until every device in `watchers` holds
/// the game after `moves` accepted moves.
async fn play(
    referee: &mut Referee,
    device: &Device,
    game_id: [u8; 16],
    mv: &[u8],
    moves: u32,
    watchers: &[&Device],
) {
    device
        .client
        .send_vyrds_move(ChatId::MAIN, game_id, mv)
        .check("send the move");
    referee
        .sweep_until("the move is judged and seen", |_| {
            watchers.iter().all(|watcher| {
                held(watcher, ChatId::MAIN, game_id).is_some_and(|(number, _, _)| number == moves)
            })
        })
        .await;
}

/// What the lobby's history on `device` shows of the game `game_id` and of the
/// text "tea?", in order: "start", "tea?" and "result".
fn lobby_entries(device: &Device, game_id: [u8; 16]) -> Vec<&'static str> {
    device
        .client
        .history_in(ChatId::MAIN, 500)
        .check("history")
        .into_iter()
        .filter_map(|message| match message.body {
            MessageBody::Game {
                game_id: id,
                result,
                kind,
            } if id == game_id => {
                assert_eq!(kind, GameKind::Vyrds);
                Some(if result { "result" } else { "start" })
            }
            MessageBody::Text(text) if text == "tea?" => Some("tea?"),
            _ => None,
        })
        .collect()
}

/// The lobby's unread count on `device`.
fn lobby_unread(device: &Device) -> u32 {
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|chat| chat.id == ChatId::MAIN)
        .check("the lobby")
        .unread
}

fn apns(token: &str) -> PushToken {
    PushToken {
        platform: PushPlatform::Apns,
        token: token.to_owned(),
    }
}

/// Polls `f` until it holds, or panics naming `what`.
async fn until(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while !f() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

const AKIRA_TOKEN: &str = "aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01aa01";
const BOB_TOKEN: &str = "bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02bb02";

// spec: vyrds-games/a-device-announces-its-vyrds-key
// spec: game-referee/referee-sends-only-its-push-key-announcement
#[tokio::test(flavor = "multi_thread")]
async fn with_game_push_off_a_vyrds_game_gets_the_hello_and_the_referee_keeps_the_keys() {
    support::init_logging();
    let referee = Device::new().await;
    let identity = support::referee::identity_public(&referee.keys);
    let (chat, game) =
        TestServer::start_game_pair_playing(&identity, &["pipopipette", "vyrds"]).await;
    support::referee::register(&referee.client, &game, &support::referee::referee_user()).await;

    let akira = device::admin_with_group(&chat).await;
    let bob = device::member_of_group(&akira, "bob").await;
    for d in [&akira, &bob] {
        d.wait_until("the chat server lists Vyrds", |c: &Client| {
            c.offered_referee().ok().flatten() == Some(support::referee::referee_user())
                && c.game_offered(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;
    }
    for (d, token) in [(&akira, AKIRA_TOKEN), (&bob, BOB_TOKEN)] {
        d.client
            .set_push_token(Some(apns(token)))
            .await
            .check("a push token");
        d.client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");

    let notifier = Arc::new(Recorder::default());
    let store_dir = support::temp_dir();
    let store = Store::open(&store_dir.path().join("referee.sqlite")).check("referee store");
    let mut push = GamePush::new(
        GamePushConfig {
            enabled: false,
            app_ids: vec![PUSH_APP_ID.to_owned()],
        },
        notifier.clone(),
    );

    let game_id = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    referee
        .wait_until("the referee joins the game group", |c: &Client| {
            c.game_group_chats().is_ok_and(|chats| !chats.is_empty())
        })
        .await;
    let referee_chat = referee.client.game_group_chats().check("game groups")[0];
    let group_id = referee.client.chat_group_id(referee_chat).check("group id");
    referee
        .wait_until("the referee sees the Vyrds game", |c: &Client| {
            c.vyrds_games(referee_chat).is_ok_and(|g| !g.is_empty())
        })
        .await;

    push.sweep(&referee.client, &store, referee.client.now())
        .await
        .check("the sweep that says hello");
    for (d, dm) in [(&akira, akira_dm), (&bob, bob_dm)] {
        d.wait_until("the referee's hello", |c: &Client| {
            c.vyrds_referee_ready(dm).unwrap_or(false)
        })
        .await;
    }
    bob.wait_until("the invite reaches bob", |c: &Client| {
        c.vyrds_game(bob_dm, game_id)
            .ok()
            .flatten()
            .is_some_and(|seats| seats.you_can_join)
    })
    .await;
    bob.client.join_vyrds_game(bob_dm, game_id).check("join");

    until("both keys and both registrations reach the referee", || {
        referee.client.vyrds_key_inbox(10).check("keys").len() == 2
            && referee.client.referee_inbox(10).check("inbox").len() == 2
    })
    .await;
    let now = referee.client.now();
    push.sweep(&referee.client, &store, now)
        .await
        .check("the push sweep");
    let turned =
        refereed::vyrds::sweep(&referee.client, &store, None, now).check("the Vyrds sweep");
    assert!(
        turned.is_empty(),
        "a referee with no [vyrds] settings judges nothing"
    );
    assert!(
        store.vyrds_game(&game_id).check("games").is_none(),
        "and opens no game"
    );

    let keys = store.vyrds_device_keys_in(&group_id).check("device keys");
    let mut expected = vec![
        (akira.user().to_string(), akira.device_id().to_vec()),
        (bob.user().to_string(), bob.device_id().to_vec()),
    ];
    expected.sort();
    assert_eq!(
        keys.iter()
            .map(|key| (key.user.clone(), key.device.clone()))
            .collect::<Vec<_>>(),
        expected
    );
    assert!(keys.iter().all(|key| key.public_key.len() == 32));
    assert_ne!(keys[0].public_key, keys[1].public_key);
    assert!(
        referee.client.vyrds_key_inbox(10).check("keys").is_empty(),
        "the stored keys left the inbox"
    );

    assert!(
        referee.client.referee_inbox(10).check("inbox").is_empty(),
        "the registrations were read"
    );
    assert!(
        store
            .registrations_in(&group_id)
            .check("registrations")
            .is_empty(),
        "game push is off: no registration is stored"
    );
    assert!(notifier.take().is_empty(), "game push is off: no push");
    drop((chat, game));
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: vyrds-games/a-refused-move-stays-between-the-player-and-the-referee
// spec: vyrds-games/vyrds-turns-alert-through-the-game-push
// spec: game-referee/referee-keeps-vyrds-games-private
// spec: game-referee/referee-sends-only-its-push-key-announcement
//
// Akira and Bob play a game to its end through the real referee; Carol, a
// member with no seat, receives every message and opens neither rack.
#[tokio::test(flavor = "multi_thread")]
async fn two_players_play_to_the_end_and_a_member_with_no_seat_sees_no_rack() {
    let Lobby {
        akira,
        mut bob,
        carol,
        game_id,
        group_id: _,
        mut referee,
        _servers,
    } = dealt_game().await;
    let all = [&akira, &bob, &carol];
    let game = |device: &Device| held(device, ChatId::MAIN, game_id).check("the game");

    // The deal: a rack each for the players, the table and the ruleset for
    // Carol.
    referee
        .sweep_until("carol holds the table and the ruleset", |_| {
            carol
                .client
                .vyrds_table(ChatId::MAIN, game_id)
                .ok()
                .flatten()
                .is_some_and(|table| !table.view.is_empty() && !table.ruleset.is_empty())
        })
        .await;
    for player in [&akira, &bob] {
        let (_, own, seen) = game(player);
        assert!(own);
        assert_eq!(seen.rack.len(), 3);
        assert_eq!(seen.bag_count, 34);
    }
    let (_, own, seen) = game(&carol);
    assert!(!own, "carol holds no seat");
    assert!(seen.rack.is_empty(), "and sees no rack");
    assert_eq!(seen.seats.len(), 2);
    assert!(matches!(
        carol.client.send_vyrds_move(ChatId::MAIN, game_id, &pass()),
        Err(ClientError::InvalidGame(_))
    ));
    referee.notifier.take();

    // The game is a line in the lobby's history, where it was started; what
    // is said later stands below it.
    akira.client.send_text("tea?").check("send");
    for device in all {
        device
            .wait_until("the start line, then the text", |_| {
                lobby_entries(device, game_id) == ["start", "tea?"]
            })
            .await;
    }
    let unread_before = [&bob, &carol].map(lobby_unread);

    // Akira's first word: everyone sees it, Bob alone is pushed.
    let first = place(&[(CENTRE, CENTRE), (CENTRE, CENTRE + 1)]);
    play(&mut referee, &akira, game_id, &first, 1, &all).await;
    referee
        .sweep_until("the players hold their new views", |_| {
            holds_own(&akira, ChatId::MAIN, game_id, 1) && holds_own(&bob, ChatId::MAIN, game_id, 1)
        })
        .await;
    let (_, _, seen) = game(&bob);
    assert_eq!(seen.board.len(), 2);
    assert_eq!((seen.to_move, seen.seats[0].score), (1, 2));
    let (_, own, seen) = game(&carol);
    assert!(!own && seen.rack.is_empty() && seen.board.len() == 2);
    let sent = referee.notifier.take();
    assert_eq!(pushes_to(&sent, BOB_TOKEN, &bob), [GamePushKind::YourTurn]);
    assert!(
        pushes_to(&sent, AKIRA_TOKEN, &akira).is_empty(),
        "the mover gets no push"
    );

    // Akira moves again, out of turn: she alone learns why, nothing changes
    // and nobody is pushed.
    akira
        .client
        .send_vyrds_move(ChatId::MAIN, game_id, &pass())
        .check("send out of turn");
    referee
        .sweep_until("akira's move is refused", |_| {
            akira
                .client
                .vyrds_table(ChatId::MAIN, game_id)
                .ok()
                .flatten()
                .is_some_and(|table| !table.refusal.is_empty() && !table.move_waiting)
        })
        .await;
    let refused = akira
        .client
        .vyrds_table(ChatId::MAIN, game_id)
        .check("table")
        .check("the game");
    assert_eq!(
        refusal(&refused.refusal).reason(),
        v1::MoveRefusalReason::NotYourTurn
    );
    assert_eq!(refused.move_number, 1);
    for other in [&bob, &carol] {
        let table = other
            .client
            .vyrds_table(ChatId::MAIN, game_id)
            .check("table")
            .check("the game");
        assert_eq!(table.move_number, 1);
        assert!(
            table.refusal.is_empty(),
            "a refusal reaches its player alone"
        );
    }
    assert!(
        referee.notifier.take().is_empty(),
        "a refusal pushes nobody"
    );

    // Bob completes the word, Akira passes, Bob resigns: the game ends.
    let third = place(&[(CENTRE, CENTRE + 2)]);
    play(&mut referee, &bob, game_id, &third, 2, &all).await;
    referee
        .sweep_until("akira holds her view of move 2", |_| {
            holds_own(&akira, ChatId::MAIN, game_id, 2)
        })
        .await;
    play(&mut referee, &akira, game_id, &pass(), 3, &all).await;
    referee
        .sweep_until("bob holds his view of move 3", |_| {
            holds_own(&bob, ChatId::MAIN, game_id, 3)
        })
        .await;
    referee.notifier.take();
    play(&mut referee, &bob, game_id, &resign(), 4, &all).await;

    for device in all {
        let (number, _, seen) = game(device);
        assert_eq!(number, 4);
        assert_eq!(seen.state(), v1::GameState::Ended);
        assert_eq!(seen.board.len(), 3);
    }
    let (_, _, seen) = game(&carol);
    assert!(
        seen.rack.is_empty(),
        "no rack is shown after the end either"
    );
    let sent = referee.notifier.take();
    assert_eq!(
        pushes_to(&sent, AKIRA_TOKEN, &akira),
        [GamePushKind::GameOver]
    );
    assert!(pushes_to(&sent, BOB_TOKEN, &bob).is_empty());

    // One result row per player: the score the final view shows (never below
    // zero) and the outcome, and no tile.
    let ended = seen.result.check("the result");
    assert_eq!(ended.winners, [0], "bob resigned");
    let results = referee.store.result_for_game(&game_id).check("results");
    let row = |user: String| {
        results
            .iter()
            .find(|row| row.player == user)
            .map(|row| (row.score, row.outcome))
    };
    let stored = |seat: usize| u32::try_from(ended.final_scores[seat]).unwrap_or(0);
    assert_eq!(
        row(akira.user().to_string()),
        Some((stored(0), Outcome::Win))
    );
    assert_eq!(
        row(bob.user().to_string()),
        Some((stored(1), Outcome::Loss))
    );
    assert!(
        bob.client
            .unfinished_vyrds_games()
            .check("unfinished")
            .is_empty(),
        "an ended game is not resigned when Vyrds is turned off"
    );

    // The result stands where the game ended, once, on every phone alike; it
    // is the only row of the referee the lobby shows, and it counts as unread
    // for nobody.
    let referee_user = referee.device.user();
    for device in all {
        assert_eq!(
            lobby_entries(device, game_id),
            ["start", "tea?", "result"],
            "the start line stays and the result is the newest entry"
        );
        let shown = device
            .client
            .history_in(ChatId::MAIN, 500)
            .check("lobby messages")
            .into_iter()
            .filter(|m| m.sender == referee_user)
            .count();
        assert_eq!(shown, 1, "the referee shows the result and nothing else");
    }
    assert_eq!([&bob, &carol].map(lobby_unread), unread_before);
    assert!(bob.events().iter().any(|event| matches!(
        event,
        Event::Message(message)
            if matches!(message.body, MessageBody::Game { result: true, .. })
    )));

    // A restart keeps both places.
    bob.restart().await;
    assert_eq!(lobby_entries(&bob, game_id), ["start", "tea?", "result"]);

    // A game that ended on a build that kept no place for its result (the
    // answer's row hidden, no row in `vyrds_results`) is not lost: its start
    // entry is its result card.
    let database = rusqlite::Connection::open(bob.data_dir().join(client::DATABASE_FILE))
        .check("bob's database");
    let hidden = database
        .execute(
            "UPDATE messages SET hidden = 1
             WHERE server_seq IN (SELECT server_seq FROM vyrds_results)",
            [],
        )
        .check("hide the answer");
    assert_eq!(hidden, 1);
    database
        .execute("DELETE FROM vyrds_results", [])
        .check("forget the place");
    drop(database);
    bob.restart().await;
    assert_eq!(lobby_entries(&bob, game_id), ["result", "tea?"]);
}

/// A second device of `identity`'s user, linked, started and in the lobby.
async fn linked(identity: &Device) -> Device {
    let mut second = Device::new().await;
    let request = second.client.link_request().await.check("link request");
    let approval = identity
        .client
        .approve_link(&request)
        .await
        .check("approve");
    second
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    second.client.start().await.check("start");
    second
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    second
}

// spec: vyrds-games/a-late-device-gets-its-view-by-asking
// spec: game-referee/referee-keeps-vyrds-games-private
//
// Bob's second device joins mid-game and gets his rack by asking; `refereed`
// restarts mid-game and the game goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_linked_mid_game_gets_its_rack_and_the_game_survives_a_restart() {
    let Lobby {
        akira,
        bob,
        carol: _carol,
        game_id,
        group_id,
        mut referee,
        _servers,
    } = dealt_game().await;
    let first = place(&[(CENTRE, CENTRE), (CENTRE, CENTRE + 1)]);
    play(&mut referee, &akira, game_id, &first, 1, &[&akira, &bob]).await;

    let tablet = linked(&bob).await;
    referee
        .sweep_until("bob's tablet learns of the game", |_| {
            tablet
                .client
                .vyrds_game(ChatId::MAIN, game_id)
                .ok()
                .flatten()
                .is_some()
        })
        .await;
    // The hello sent when the tablet joined can reach it before the settings
    // that name the referee; the referee repeats it (game-push: The referee
    // announces its push key).
    let tablet_id = tablet.device_id();
    referee
        .device
        .wait_until("the referee sees the tablet join", |c: &Client| {
            c.game_group_chats().is_ok_and(|chats| {
                chats.iter().any(|chat| {
                    c.group_members(*chat)
                        .is_ok_and(|members| members.iter().any(|m| m.device == tablet_id))
                })
            })
        })
        .await;
    referee.sweep().await;
    let referee_user = referee.device.user();
    tablet
        .wait_until("the tablet's game group names the referee", |c: &Client| {
            c.game_group_chats().is_ok_and(|chats| {
                chats.iter().any(|chat| {
                    c.group_referee(*chat).ok().flatten().as_ref() == Some(&referee_user)
                })
            })
        })
        .await;
    referee.device.clock.advance(REFEREE_HELLO_REPEAT_DELAYS[0]);
    referee
        .sweep_until("bob's tablet knows the referee's key", |_| {
            tablet
                .client
                .vyrds_referee_ready(ChatId::MAIN)
                .unwrap_or(false)
        })
        .await;
    referee
        .sweep_until("bob's tablet holds his rack", |_| {
            holds_own(&tablet, ChatId::MAIN, game_id, 1)
        })
        .await;
    let (_, _, on_tablet) = held(&tablet, ChatId::MAIN, game_id).check("the game");
    let (_, _, on_phone) = held(&bob, ChatId::MAIN, game_id).check("the game");
    assert_eq!(
        on_tablet, on_phone,
        "both of bob's devices hold the same view"
    );
    assert!(
        tablet
            .client
            .vyrds_game(ChatId::MAIN, game_id)
            .check("seats")
            .is_some_and(|seats| seats.phase == SeatPhase::Active && seats.you_are_player)
    );
    let keys = referee.store.vyrds_device_keys_in(&group_id).check("keys");
    assert!(
        keys.iter().any(|key| key.device == tablet.device_id()),
        "the referee holds the tablet's key"
    );

    // The daemon restarts: the game is read back from its store, and the next
    // move is judged on the same board, bag and racks.
    let before = referee
        .store
        .vyrds_game(&game_id)
        .check("the stored game")
        .check("the game");
    assert_eq!(before.moves.len(), 1);
    referee.restart().await;
    let third = place(&[(CENTRE, CENTRE + 2)]);
    tablet
        .client
        .send_vyrds_move(ChatId::MAIN, game_id, &third)
        .check("bob moves from the tablet");
    referee
        .sweep_until("the move made after the restart is seen", |_| {
            holds_own(&akira, ChatId::MAIN, game_id, 2)
                && holds_own(&bob, ChatId::MAIN, game_id, 2)
                && holds_own(&tablet, ChatId::MAIN, game_id, 2)
        })
        .await;
    let (_, _, seen) = held(&akira, ChatId::MAIN, game_id).check("the game");
    assert_eq!(seen.board.len(), 3);
    assert_eq!((seen.seats[0].score, seen.seats[1].score), (2, 3));
    assert_eq!(seen.bag_count, 31);
    let after = referee
        .store
        .vyrds_game(&game_id)
        .check("the stored game")
        .check("the game");
    assert_eq!(after.seed, before.seed);
    assert_eq!(after.moves.len(), 2);
}

/// Akira starts a Vyrds game in the lobby, Bob takes his seat, and both see it
/// active.
async fn seated_game(akira: &Device, bob: &Device) -> [u8; 16] {
    let game_id = akira
        .client
        .start_vyrds_game(ChatId::MAIN, &[bob.user()])
        .check("start");
    bob.wait_until("the invite reaches bob", |c: &Client| {
        c.vyrds_game(ChatId::MAIN, game_id)
            .ok()
            .flatten()
            .is_some_and(|seats| seats.you_can_join)
    })
    .await;
    bob.client
        .join_vyrds_game(ChatId::MAIN, game_id)
        .check("join");
    for d in [akira, bob] {
        d.wait_until("the game is active", |c: &Client| {
            c.vyrds_game(ChatId::MAIN, game_id)
                .ok()
                .flatten()
                .is_some_and(|seats| seats.phase == SeatPhase::Active)
        })
        .await;
    }
    game_id
}

const BOB_NEW_TOKEN: &str = "cc03cc03cc03cc03cc03cc03cc03cc03cc03cc03cc03cc03cc03cc03cc03cc03";

// spec: game-push/the-referee-announces-its-push-key
// spec: vyrds-games/a-device-announces-its-vyrds-key
//
// The players post their keys while the referee is stalled, and it is added
// again by a daemon that keeps its key: it opens the next game and seals nobody
// a rack. Once the daemon is updated and starts, that same game goes on, and
// Bob's lost registration arrives, with nothing done on either phone.
#[tokio::test(flavor = "multi_thread")]
async fn a_game_that_waits_for_a_referee_added_again_goes_on_after_the_update() {
    let Players {
        akira,
        bob,
        carol: _carol,
        mut referee,
        servers: _servers,
    } = players().await;
    akira
        .client
        .start_game(ChatId::MAIN, 2, 2, &[bob.user()], 0, 0)
        .check("a game before Vyrds");
    let group_id = referee.game_group().await;
    referee
        .sweep_until("both players hold the hello and are registered", |store| {
            [&akira, &bob]
                .iter()
                .all(|d| d.client.vyrds_referee_ready(ChatId::MAIN).unwrap_or(false))
                && store
                    .registrations_in(&group_id)
                    .is_ok_and(|regs| regs.len() >= 2)
        })
        .await;
    let first_key = referee.announced(&group_id);

    referee.device.client.stop();
    core_db(&referee.device, |db| {
        db.execute(
            "UPDATE dm_groups SET stalled = 'a lost proposal' WHERE group_id = ?1",
            [&group_id],
        )
    });
    seated_game(&akira, &bob).await;
    bob.client
        .set_push_token(Some(apns(BOB_NEW_TOKEN)))
        .await
        .check("bob's new token");
    referee.device.restart().await;
    until("the referee is added again", || {
        core_db(&referee.device, |db| {
            db.query_row(
                "SELECT stalled IS NULL FROM dm_groups WHERE group_id = ?1",
                [&group_id],
                |row| row.get(0),
            )
        })
    })
    .await;

    let game_id = seated_game(&akira, &bob).await;
    until("the players see a table and no rack", || {
        referee.judge();
        [&akira, &bob].iter().all(|d| {
            held(d, ChatId::MAIN, game_id).is_some_and(|(number, own, _)| number == 0 && !own)
        })
    })
    .await;
    assert!(
        referee
            .store
            .vyrds_device_keys_in(&group_id)
            .check("keys")
            .is_empty(),
        "the referee never read the players' keys"
    );
    let stuck = referee
        .store
        .vyrds_game(&game_id)
        .check("the stored game")
        .check("the referee holds the game");

    referee.restart().await;
    referee
        .sweep_until("both players hold their racks, bob's token came", |store| {
            holds_own(&akira, ChatId::MAIN, game_id, 0)
                && holds_own(&bob, ChatId::MAIN, game_id, 0)
                && store
                    .registrations_in(&group_id)
                    .is_ok_and(|regs| regs.iter().any(|reg| reg.token == BOB_NEW_TOKEN))
        })
        .await;
    let fresh_key = referee.announced(&group_id);
    assert_ne!(fresh_key, first_key, "the group got a fresh key");
    let healed = referee
        .store
        .vyrds_game(&game_id)
        .check("the stored game")
        .check("the referee holds the game");
    assert_eq!(healed.seed, stuck.seed, "the same game goes on");
    let first = place(&[(CENTRE, CENTRE), (CENTRE, CENTRE + 1)]);
    play(&mut referee, &akira, game_id, &first, 1, &[&akira, &bob]).await;
    let second = place(&[(CENTRE, CENTRE + 2)]);
    referee
        .sweep_until("bob holds his new view", |_| {
            holds_own(&bob, ChatId::MAIN, game_id, 1)
        })
        .await;
    play(&mut referee, &bob, game_id, &second, 2, &[&akira, &bob]).await;

    for _ in 0..3 {
        referee.restart().await;
        referee
            .device
            .clock
            .advance(Duration::from_secs(24 * 60 * 60));
        referee.sweep().await;
        assert_eq!(
            referee.announced(&group_id),
            fresh_key,
            "a restart makes no key"
        );
    }
}

// spec: game-push/the-referee-announces-its-push-key
//
// The referee holds no key of Bob's phone. While the phone asks for nothing the
// group keeps its key, over days and restarts; one ask gives one fresh key, and
// the next one waits for the interval.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_device_key_gets_one_fresh_referee_key_and_a_silent_device_none() {
    let Lobby {
        akira,
        bob,
        carol: _carol,
        game_id: _,
        group_id,
        mut referee,
        _servers,
    } = dealt_game().await;
    referee
        .sweep_until("no request waits", |_| {
            nothing_waits(&akira) && nothing_waits(&bob)
        })
        .await;
    let lose_bobs_key = |store: &Store| {
        store
            .delete_vyrds_device_key(&group_id, &bob.user().to_string(), &bob.device_id())
            .check("lose bob's key");
    };
    let first_key = referee.announced(&group_id);

    lose_bobs_key(&referee.store);
    for _ in 0..3 {
        referee
            .device
            .clock
            .advance(Duration::from_secs(24 * 60 * 60));
        referee.restart().await;
        referee.sweep().await;
        assert_eq!(referee.announced(&group_id), first_key, "nobody asked");
    }

    let game_id = seated_game(&akira, &bob).await;
    referee
        .sweep_until("bob gets his rack", |_| {
            holds_own(&akira, ChatId::MAIN, game_id, 0) && holds_own(&bob, ChatId::MAIN, game_id, 0)
        })
        .await;
    referee
        .sweep_until("no request waits", |_| {
            nothing_waits(&akira) && nothing_waits(&bob)
        })
        .await;
    let second_key = referee.announced(&group_id);
    assert_ne!(second_key, first_key);

    lose_bobs_key(&referee.store);
    let game_id = seated_game(&akira, &bob).await;
    referee
        .sweep_until("bob asks in vain", |store| {
            store
                .vyrds_key_missing_at(&group_id)
                .is_ok_and(|at| at.is_some())
        })
        .await;
    referee.restart().await;
    referee.sweep().await;
    assert_eq!(referee.announced(&group_id), second_key, "too soon");
    referee.device.clock.advance(REFEREE_FRESH_KEY_MIN_INTERVAL);
    referee
        .sweep_until("bob gets his rack", |_| {
            holds_own(&bob, ChatId::MAIN, game_id, 0)
        })
        .await;
    assert_ne!(referee.announced(&group_id), second_key);
}

// spec: device-pause/a-quiet-device-is-paused
// spec: device-pause/a-paused-device-stays-a-member
// spec: self-rejoin/a-device-returns-without-help
// spec: vyrds-games/a-late-device-gets-its-view-by-asking
//
// Bob's phone is paused in the lobby and its game group. Akira moves and the
// referee takes a new key meanwhile. Bob's phone returns, gets the board and
// his rack from the referee, and the game goes on in the same seats.
#[tokio::test(flavor = "multi_thread")]
async fn a_paused_player_returns_to_the_running_game() {
    let Lobby {
        mut akira,
        mut bob,
        mut carol,
        game_id,
        group_id,
        mut referee,
        _servers: (chat, _game),
    } = dealt_game().await;
    let referee_id = referee.device.device_id();
    let bobs_key = |store: &Store| {
        store
            .vyrds_device_keys_in(&group_id)
            .check("keys")
            .iter()
            .any(|key| key.device == bob.device_id())
    };
    let before = referee
        .store
        .vyrds_game(&game_id)
        .check("the stored game")
        .check("the game");

    away::go_offline(&chat, &bob).await;
    away::pass(&chat, away::AWAY, &mut [&mut akira, &mut carol]).await;
    away::wait_paused(&chat, &bob, 2).await;
    let first = place(&[(CENTRE, CENTRE), (CENTRE, CENTRE + 1)]);
    play(&mut referee, &akira, game_id, &first, 1, &[&akira, &carol]).await;
    assert!(bobs_key(&referee.store), "a paused player has not left");
    let old_key = referee.announced(&group_id);
    referee.device.clock.advance(REFEREE_FRESH_KEY_MIN_INTERVAL);
    let now = referee.device.client.now();
    referee
        .store
        .delete_vyrds_device_key(&group_id, &akira.user().to_string(), &akira.device_id())
        .check("lose akira's key");
    referee
        .store
        .note_vyrds_key_missing(
            &group_id,
            &akira.user().to_string(),
            &akira.device_id(),
            unix_ms(now),
        )
        .check("akira asked in vain");
    referee.sweep().await;
    assert_ne!(referee.announced(&group_id), old_key);
    assert!(
        holds_own(&bob, ChatId::MAIN, game_id, 0),
        "he missed it all"
    );

    away::start(&mut bob).await;
    referee
        .sweep_until("bob holds the board as it stands", |_| {
            holds_own(&bob, ChatId::MAIN, game_id, 1)
        })
        .await;
    referee
        .sweep_until("bob has the key announced while he was away", |store| {
            let announced = store.push_hello(&group_id).ok().flatten();
            let known: Vec<u8> = core_db(&bob, |db| {
                db.query_row(
                    "SELECT hello_key_id FROM game_push_groups WHERE group_id = ?1",
                    [&group_id],
                    |row| row.get(0),
                )
            });
            announced.is_some_and(|hello| hello.key_id == known)
        })
        .await;
    assert_eq!(away::leaves(&chat, &bob).await, 2);
    let seats = bob
        .client
        .vyrds_game(ChatId::MAIN, game_id)
        .check("seats")
        .check("the game");
    assert!(seats.phase == SeatPhase::Active && seats.you_are_player);
    let second = place(&[(CENTRE, CENTRE + 2)]);
    play(
        &mut referee,
        &bob,
        game_id,
        &second,
        2,
        &[&akira, &bob, &carol],
    )
    .await;

    let after = referee
        .store
        .vyrds_game(&game_id)
        .check("the stored game")
        .check("the game");
    assert_eq!((after.seed, after.moves.len()), (before.seed, 2));
    assert_eq!(
        away::count(
            &chat,
            "SELECT count(*) FROM paused_devices WHERE device_id = ?1",
            referee_id
        )
        .await,
        0
    );
    assert!(!away::prompted(&akira) && !away::prompted(&carol));
}

fn unix_ms(at: std::time::SystemTime) -> i64 {
    at.duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64)
}
