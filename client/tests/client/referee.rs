//! The headless game referee end to end (changes `game-referee` and
//! `service-class-referee`): two servers joined by a federation link, the chat
//! server `chat` with two players and the game server `game` holding the
//! referee's service account. A game started in the players' DM goes into the
//! DM's hidden game group; the device that keeps it in sync adds the offered
//! `referee@game` over the link. The referee, a `client::Client` on a
//! file-backed keystore registered with `Devices.RegisterService`, folds the
//! game through the device core's fold (the shared `games-engine`) and records
//! the result and the player statistics in its own `referee::Store`.
//!
//! Mapping the core's finished-game view into a `referee::FinishedGame` lives
//! here, as in `refereed`, so the `referee` library keeps no dependency on the
//! device core (design D1/D3).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::support::device::{self, Device};
use crate::support::referee::{self as service, referee_user};
use crate::support::server::TestServer;
use crate::support::{Check, manual_clock};
use client::engine::step::hidden::{GAME_SETUP_TIMEOUT, START_WAIT};
use client::games::{GameOutcome, GameView};
use client::keystore::{FileKeyStore, KeyFileOptIn};
use client::{
    AccountClass, ChatId, Client, ClientConfig, Event, GameSetup, ManualClock, MessageBody,
};
use games_engine::GameResult;
use referee::{FinishedGame, Store};

/// The `vyajena.v1.GameKind` value for Dots and Boxes.
const DOTS_AND_BOXES: i64 = 1;

/// A headless referee: a device core on a file-backed keystore (so its
/// identity persists across a restart), plus the temp homes of its data
/// directory, its keystore file and its own score store.
pub(crate) struct Referee {
    pub(crate) client: Client,
    data_dir: tempfile::TempDir,
    key_dir: tempfile::TempDir,
    store_dir: tempfile::TempDir,
    clock: ManualClock,
}

impl Referee {
    /// The file-backed keystore path, stable across restarts.
    fn key_file(&self) -> PathBuf {
        key_file(&self.key_dir)
    }

    /// Opens the referee's score store.
    fn store(&self) -> Store {
        Store::open(&self.store_dir.path().join("referee.sqlite")).check("open referee store")
    }

    /// Stops the process and starts it again on the same data directory and
    /// the same keystore file, re-reading the identity from disk (design D7).
    async fn restart(&mut self) {
        self.client =
            open_referee_client(self.data_dir.path(), &self.key_file(), &self.clock).await;
        self.client
            .start()
            .await
            .check("start referee after restart");
    }

    /// The referee's one game group, once it joined it.
    pub(crate) async fn game_group(&self) -> ChatId {
        poll_until("the referee joins the game group", || {
            self.client
                .game_group_chats()
                .is_ok_and(|chats| !chats.is_empty())
        })
        .await;
        let chats = self.client.game_group_chats().check("referee game groups");
        assert_eq!(chats.len(), 1, "the DM has one hidden game group");
        chats[0]
    }

    /// Waits until the referee has folded `game_id` to completion in its game
    /// group and returns its finished view.
    async fn finished(&self, game_id: [u8; 16]) -> GameView {
        let chat = self.game_group().await;
        poll_until("the referee folds the game to a finish", || {
            self.client
                .game_state(chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.finished)
        })
        .await;
        self.client
            .game_state(chat, game_id)
            .check("referee state")
            .expect("the referee holds the game")
    }
}

fn key_file(key_dir: &tempfile::TempDir) -> PathBuf {
    key_dir.path().join("referee.keys")
}

/// Opens a device core backed by the file keystore at `key_file` (no OS
/// keychain, design D2), reading an existing identity when the file is there.
async fn open_referee_client(data_dir: &Path, key_file: &Path, clock: &ManualClock) -> Client {
    let keys = FileKeyStore::open(&KeyFileOptIn::new(key_file.to_path_buf()))
        .check("open referee keystore");
    Client::open(
        ClientConfig::new(data_dir.to_path_buf(), Arc::new(keys))
            .with_clock(Arc::new(clock.clone())),
    )
    .await
    .check("open referee client")
}

/// Waits until `f` holds, or panics after [`device::WAIT`].
async fn poll_until(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + device::WAIT;
    loop {
        if f() {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("timed out waiting for {what}");
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// The chat server with Akira and Bob in a DM, and the game server holding
/// the referee, registered from its config and connected.
struct World {
    chat: TestServer,
    game: TestServer,
    akira: Device,
    bob: Device,
    akira_dm: ChatId,
    bob_dm: ChatId,
    referee: Referee,
}

async fn world() -> World {
    let (chat, game, akira, bob, referee) = players().await;
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");
    World {
        chat,
        game,
        akira,
        bob,
        akira_dm,
        bob_dm,
        referee,
    }
}

/// The two servers, then Akira and Bob in the lobby with no DM yet, and the
/// connected referee.
async fn players() -> (TestServer, TestServer, Device, Device, Referee) {
    players_on_a_server_playing(&[]).await
}

/// [`players`] on a chat server whose referee plays the game `kinds`.
pub(crate) async fn players_on_a_server_playing(
    kinds: &[&str],
) -> (TestServer, TestServer, Device, Device, Referee) {
    let key_dir = crate::support::temp_dir();
    let identity = {
        let keys = FileKeyStore::open(&KeyFileOptIn::new(key_file(&key_dir)))
            .check("open referee keystore");
        service::identity_public(&keys)
    };
    let (chat, game) = TestServer::start_game_pair_playing(&identity, kinds).await;

    let clock = manual_clock();
    let data_dir = crate::support::temp_dir();
    let store_dir = crate::support::temp_dir();
    let client = open_referee_client(data_dir.path(), &key_file(&key_dir), &clock).await;
    service::register(&client, &game, &referee_user()).await;
    poll_until("the referee connects to its own server", || {
        client.is_connected()
    })
    .await;
    let referee = Referee {
        client,
        data_dir,
        key_dir,
        store_dir,
        clock,
    };

    let akira = device::admin_with_group(&chat).await;
    let bob = device::member_of_group(&akira, "bob").await;
    let everyone = [device::member(&akira), device::member(&bob)];
    akira.wait_members(&everyone).await;
    bob.wait_members(&everyone).await;
    for d in [&akira, &bob] {
        d.wait_until("the chat server offers referee@game", |c| {
            c.offered_referee().ok().flatten() == Some(referee_user())
        })
        .await;
    }
    (chat, game, akira, bob, referee)
}

/// Waits for `device` to see `game_id`'s start card.
async fn wait_game_start(device: &mut Device, game_id: [u8; 16]) {
    device
        .wait_event("the game start tile", |e| {
            matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Game { game_id: id, result: false, .. } if id == game_id))
        })
        .await;
}

/// Waits until `device` holds `game_id` in `chat` and it is active.
async fn wait_active(device: &Device, chat: ChatId, game_id: [u8; 16]) {
    device
        .wait_until("the game is active", |c| {
            c.game_state(chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.active)
        })
        .await;
}

/// Akira starts a 2×2 game in the DM inviting Bob, Bob joins, and both see it
/// active.
async fn start_and_join(w: &mut World) -> [u8; 16] {
    let game_id = w
        .akira
        .client
        .start_game(w.akira_dm, 2, 2, &[w.bob.user()], 0, 0)
        .check("start game");
    wait_game_start(&mut w.bob, game_id).await;
    w.bob.client.join_game(w.bob_dm, game_id).check("bob joins");
    wait_active(&w.akira, w.akira_dm, game_id).await;
    wait_active(&w.bob, w.bob_dm, game_id).await;
    game_id
}

/// Plays the game to completion: on each turn the on-turn player's device plays
/// its first legal move, and every listed device folds it before the next turn.
async fn play_to_finish(game_id: [u8; 16], players: &[(&Device, ChatId)]) {
    let (lead, lead_chat) = players[0];
    for _ in 0..512 {
        let view = lead
            .client
            .game_state(lead_chat, game_id)
            .check("state")
            .expect("the game exists");
        if view.finished {
            return;
        }
        let on_turn = view.player_on_turn.clone().expect("a player is on turn");
        let (dev, dev_chat) = players
            .iter()
            .copied()
            .find(|(d, _)| d.user() == on_turn)
            .expect("the on-turn player is one of these devices");
        let before = view.drawn.len();
        let edge = dev
            .client
            .game_state(dev_chat, game_id)
            .check("turn state")
            .expect("the game exists")
            .legal_moves
            .first()
            .copied()
            .expect("an on-turn player has a legal move");
        dev.client
            .play_move(dev_chat, game_id, edge)
            .check("play move");
        for (d, c) in players {
            d.wait_until("the move is folded everywhere", |cl| {
                cl.game_state(*c, game_id)
                    .ok()
                    .flatten()
                    .is_some_and(|v| v.finished || v.drawn.len() > before)
            })
            .await;
        }
    }
    panic!("the game did not finish within the move cap");
}

/// Maps the device core's finished-game view into the referee's persisted form.
fn finished_from_view(view: &GameView) -> FinishedGame {
    let scores: Vec<(String, u32)> = view
        .scores
        .iter()
        .map(|s| (s.user.to_string(), s.boxes))
        .collect();
    let result = match view
        .outcome
        .clone()
        .expect("a finished game has an outcome")
    {
        GameOutcome::Winner(user) => GameResult::Winner(user.to_string()),
        GameOutcome::Tie(users) => GameResult::Tie(users.iter().map(|u| u.to_string()).collect()),
        GameOutcome::NoContest => GameResult::NoContest,
        GameOutcome::Void => GameResult::Void,
    };
    FinishedGame::from_engine(view.game_id.to_vec(), DOTS_AND_BOXES, &scores, &result)
}

// spec: service-accounts/account-class-travels-over-federation
// spec: game-referee/referee-joins-a-game-group-as-a-member
// spec: key-directory/identity-key-lookup
// spec: hidden-game-groups/each-chat-has-at-most-one-hidden-game-group
// spec: game-referee/game-groups-are-a-distinct-kind
// spec: game-referee/referee-folds-game-events-with-the-shared-engine
// spec: game-referee/referee-persists-an-authoritative-result
//
// Flow 3 of design D12: a game started in a DM creates the DM's hidden game
// group, the referee on the game server is added by the system over the link,
// the players' lookups pin it as a referee, and it records the finished game.
#[tokio::test(flavor = "multi_thread")]
async fn a_dm_game_is_refereed_by_the_game_servers_referee_over_the_link() {
    let mut w = world().await;
    let chats_before = w.akira.client.chats().check("chats").len();

    let game_id = start_and_join(&mut w).await;
    let referee_chat = w.referee.game_group().await;
    assert!(
        w.referee
            .client
            .is_game_chat(referee_chat)
            .check("referee game chat"),
        "the referee folds a group whose context carries the game marker",
    );
    let akira_game_group = w
        .akira
        .client
        .game_group_chats()
        .check("akira's game groups")
        .into_iter()
        .find(|chat| w.akira.client.game_group_parent(*chat).ok().flatten() == Some(w.akira_dm))
        .check("the DM's hidden game group");
    assert!(
        w.akira
            .client
            .group_members(akira_game_group)
            .check("members")
            .iter()
            .all(|m| m.user != referee_user()),
        "the referee is a member but in no member list",
    );
    for d in [&w.akira, &w.bob] {
        assert_eq!(
            d.client.account_class(&referee_user()).check("class"),
            AccountClass::Referee,
            "the lookup over the link carries the referee class",
        );
    }
    assert_eq!(
        w.akira.client.game_referee(w.akira_dm).check("referee"),
        Some(referee_user()),
        "the DM's games are refereed by the offered referee",
    );
    assert_eq!(
        w.akira.client.chats().check("chats").len(),
        chats_before,
        "the hidden game group is in no list",
    );

    play_to_finish(game_id, &[(&w.akira, w.akira_dm), (&w.bob, w.bob_dm)]).await;
    let referee_view = w.referee.finished(game_id).await;
    let akira_view = w
        .akira
        .client
        .game_state(w.akira_dm, game_id)
        .check("akira view")
        .expect("game");
    assert_eq!(referee_view.scores, akira_view.scores);
    assert_eq!(referee_view.outcome, akira_view.outcome);
    assert!(
        !referee_view.you_are_player && !referee_view.players.contains(&referee_user()),
        "the referee never plays",
    );

    let store = w.referee.store();
    assert!(
        store
            .record_finished_game(&finished_from_view(&referee_view))
            .check("record the result"),
        "the finished game is newly recorded",
    );
    let rows = store.result_for_game(&game_id).check("result rows");
    assert_eq!(rows.len(), 2, "one result row per player");
    for score in &referee_view.scores {
        let row = rows
            .iter()
            .find(|r| r.player == score.user.to_string())
            .unwrap_or_else(|| panic!("a result row for {}", score.user));
        assert_eq!(row.score, score.boxes, "the stored score is the fold's");
    }

    // Bob starts the next game from his side: the DM's game group is reused.
    let second = w
        .bob
        .client
        .start_game(w.bob_dm, 2, 2, &[w.akira.user()], 0, 0)
        .check("bob starts a second game");
    poll_until("the referee sees the second game", || {
        w.referee
            .client
            .game_state(referee_chat, second)
            .ok()
            .flatten()
            .is_some()
    })
    .await;
    assert_eq!(
        w.referee.client.game_group_chats().check("game groups"),
        [referee_chat],
        "a chat has at most one hidden game group",
    );
}

/// Akira opens a DM with Bob, whose phone cannot be added to any group until it
/// connects again, and starts a game in it. Returns once the referee is in the
/// DM's game group, so only Bob is missing.
async fn start_without_bob(
    chat: &TestServer,
    akira: &Device,
    bob: &Device,
    referee: &Referee,
) -> (ChatId, [u8; 16]) {
    let bob_id = bob.device_id();
    chat.query(move |conn| {
        conn.execute(
            "DELETE FROM key_packages WHERE device_id = ?1",
            [bob_id.as_slice()],
        )
    })
    .await;
    let dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let game_id = akira
        .client
        .start_game(dm, 2, 2, &[bob.user()], 0, 0)
        .check("start game");
    referee.game_group().await;
    (dm, game_id)
}

/// Lets `akira`'s engine act on her moved clock (it checks waiting games once a
/// second), then expects the game in `dm` to be still setting up.
async fn still_setting_up(akira: &Device, dm: ChatId) {
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(
        akira.client.game_setup(dm).check("setup"),
        GameSetup::SettingUp,
        "nothing goes out without Bob"
    );
}

/// Bob's phone connects again, uploads KeyPackages and is added to the DM.
async fn bob_arrives(akira: &Device, bob: &mut Device) -> ChatId {
    bob.restart().await;
    bob.wait_connected().await;
    bob.client.open_dm(&akira.user()).await.check("bob's dm")
}

async fn play_begins(
    (akira, dm): (&Device, ChatId),
    (bob, bob_dm): (&Device, ChatId),
    game_id: [u8; 16],
) {
    bob.wait_until("Bob sees the game", |c| {
        c.game_state(bob_dm, game_id).ok().flatten().is_some()
    })
    .await;
    bob.client.join_game(bob_dm, game_id).check("bob joins");
    wait_active(akira, dm, game_id).await;
    wait_active(bob, bob_dm, game_id).await;
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
// spec: la-pipopipette/starting-a-game
#[tokio::test(flavor = "multi_thread")]
async fn a_game_in_a_new_dm_waits_for_a_peer_who_joins_late() {
    let (chat, _game, akira, mut bob, referee) = players().await;
    let (dm, game_id) = start_without_bob(&chat, &akira, &bob, &referee).await;
    akira.clock.advance(START_WAIT * 2);
    still_setting_up(&akira, dm).await;

    let bob_dm = bob_arrives(&akira, &mut bob).await;
    play_begins((&akira, dm), (&bob, bob_dm), game_id).await;
}

// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
#[tokio::test(flavor = "multi_thread")]
async fn a_game_in_a_dm_the_peer_never_joins_fails_and_a_retry_works() {
    let (chat, _game, akira, mut bob, referee) = players().await;
    let (dm, game_id) = start_without_bob(&chat, &akira, &bob, &referee).await;
    akira.clock.advance(GAME_SETUP_TIMEOUT);
    akira
        .wait_until("the setup failed", |c| {
            c.game_setup(dm).is_ok_and(|s| s == GameSetup::Failed)
        })
        .await;

    akira.client.retry_game_setup(dm).check("retry too early");
    still_setting_up(&akira, dm).await;
    akira.clock.advance(GAME_SETUP_TIMEOUT);
    akira
        .wait_until("the setup failed again", |c| {
            c.game_setup(dm).is_ok_and(|s| s == GameSetup::Failed)
        })
        .await;

    let bob_dm = bob_arrives(&akira, &mut bob).await;
    akira.client.retry_game_setup(dm).check("retry");
    play_begins((&akira, dm), (&bob, bob_dm), game_id).await;
}

// spec: game-referee/referee-identity-persists-across-restart
// spec: game-referee/referee-score-survives-restart
// spec: game-referee/referee-maintains-player-statistics
#[tokio::test(flavor = "multi_thread")]
async fn the_referee_keeps_its_identity_score_and_open_game_across_a_restart() {
    let mut w = world().await;

    // A resigned game gives a decisive result: Akira wins.
    let finished_id = start_and_join(&mut w).await;
    w.bob
        .client
        .resign_game(w.bob_dm, finished_id)
        .check("bob resigns");
    let finished_view = w.referee.finished(finished_id).await;
    w.referee
        .store()
        .record_finished_game(&finished_from_view(&finished_view))
        .check("record");
    assert_eq!(
        finished_view.outcome,
        Some(GameOutcome::Winner(w.akira.user()))
    );
    let stats = |store: &Store, user: &client::UserId| {
        let s = store
            .player_stats(&user.to_string(), DOTS_AND_BOXES)
            .check("stats")
            .expect("the player has stats");
        (s.wins, s.losses, s.ties)
    };
    assert_eq!(stats(&w.referee.store(), &w.akira.user()), (1, 0, 0));
    assert_eq!(stats(&w.referee.store(), &w.bob.user()), (0, 1, 0));

    // A second game left open after two moves.
    let open_id = start_and_join(&mut w).await;
    for (index, (mover, chat)) in [(&w.akira, w.akira_dm), (&w.bob, w.bob_dm)]
        .into_iter()
        .enumerate()
    {
        let edge = *mover
            .client
            .game_state(chat, open_id)
            .check("state")
            .expect("game")
            .legal_moves
            .first()
            .expect("a legal move");
        mover
            .client
            .play_move(chat, open_id, edge)
            .check("play move");
        for (d, c) in [(&w.akira, w.akira_dm), (&w.bob, w.bob_dm)] {
            d.wait_until("the move folds", |cl| {
                cl.game_state(c, open_id)
                    .ok()
                    .flatten()
                    .is_some_and(|v| v.drawn.len() > index)
            })
            .await;
        }
    }
    let referee_chat = w.referee.game_group().await;
    poll_until("the referee folds both open moves", || {
        w.referee
            .client
            .game_state(referee_chat, open_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.drawn.len() == 2 && !v.finished)
    })
    .await;
    let mut open_before = w
        .referee
        .client
        .game_state(referee_chat, open_id)
        .check("open view")
        .expect("game")
        .drawn;
    open_before.sort();
    let device_before = w.referee.client.device_id().check("device");
    let mut members_before = w
        .referee
        .client
        .group_members(referee_chat)
        .check("members");
    members_before.sort();

    w.referee.restart().await;
    poll_until("the referee reconnects", || w.referee.client.is_connected()).await;

    assert_eq!(
        w.referee.client.device_id().check("device"),
        device_before,
        "the referee keeps its leaf identity from the keystore file",
    );
    assert_eq!(
        w.referee.game_group().await,
        referee_chat,
        "it is still in the same game group"
    );
    let mut members_after = w
        .referee
        .client
        .group_members(referee_chat)
        .check("members");
    members_after.sort();
    assert_eq!(members_after, members_before, "no membership change");

    let store = w.referee.store();
    assert_eq!(
        store.result_for_game(&finished_id).check("rows").len(),
        2,
        "both result rows survive the restart",
    );
    assert_eq!(stats(&store, &w.akira.user()), (1, 0, 0), "the tally too");

    poll_until("the referee re-folds the open game", || {
        w.referee
            .client
            .game_state(referee_chat, open_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.drawn.len() == open_before.len())
    })
    .await;
    let mut open_after = w
        .referee
        .client
        .game_state(referee_chat, open_id)
        .check("open view after restart")
        .expect("game")
        .drawn;
    open_after.sort();
    assert_eq!(open_after, open_before, "the same board after a restart");
}

// spec: game-referee/referee-is-additive-not-authoritative
#[tokio::test(flavor = "multi_thread")]
async fn play_completes_with_the_referee_offline_then_it_catches_up() {
    let mut w = world().await;
    w.referee.client.stop();
    poll_until("the referee disconnects", || {
        !w.referee.client.is_connected()
    })
    .await;

    let game_id = start_and_join(&mut w).await;
    play_to_finish(game_id, &[(&w.akira, w.akira_dm), (&w.bob, w.bob_dm)]).await;
    for (d, chat) in [(&w.akira, w.akira_dm), (&w.bob, w.bob_dm)] {
        assert!(
            d.client
                .game_state(chat, game_id)
                .check("state")
                .is_some_and(|v| v.finished),
            "a player finished without the referee",
        );
    }

    w.referee.restart().await;
    let view = w.referee.finished(game_id).await;
    let store = w.referee.store();
    assert!(
        store
            .record_finished_game(&finished_from_view(&view))
            .check("record after catch-up"),
        "the referee records the result it missed",
    );
    assert_eq!(store.result_for_game(&game_id).check("rows").len(), 2);
}

// spec: channels/games-in-a-channel
// spec: game-referee/referee-folds-game-events-with-the-shared-engine
#[tokio::test(flavor = "multi_thread")]
async fn a_channel_game_is_refereed_like_any_other() {
    let w = world().await;
    let akira_music = w
        .akira
        .client
        .create_channel("music")
        .await
        .check("create the channel");
    let music = |c: &Client| {
        c.channels()
            .ok()?
            .into_iter()
            .find(|channel| channel.name == "music")
            .map(|channel| channel.id)
    };
    w.bob
        .wait_until("bob knows #music", |c| music(c).is_some())
        .await;
    let bob_music = music(&w.bob.client).check("bob's #music");
    assert!(
        w.bob
            .client
            .channel_games_offered()
            .check("games in channels"),
        "the server names a referee and takes channel games"
    );

    let game_id = w
        .akira
        .client
        .start_game(akira_music, 2, 2, &[], 1, 0)
        .check("start in #music");
    w.bob
        .wait_until("the open seat", |c| {
            c.game_state(bob_music, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.you_can_join)
        })
        .await;
    w.bob
        .client
        .join_game(bob_music, game_id)
        .check("bob takes the seat");
    wait_active(&w.akira, akira_music, game_id).await;
    wait_active(&w.bob, bob_music, game_id).await;
    assert_eq!(
        w.bob.client.game_referee(bob_music).check("referee"),
        Some(referee_user())
    );
    play_to_finish(game_id, &[(&w.akira, akira_music), (&w.bob, bob_music)]).await;

    let referee_view = w.referee.finished(game_id).await;
    let akira_view = w
        .akira
        .client
        .game_state(akira_music, game_id)
        .check("akira's view")
        .expect("game");
    assert_eq!(referee_view.scores, akira_view.scores);
    assert_eq!(referee_view.outcome, akira_view.outcome);
}

/// Links a tablet to Bob and waits until it is in the DM's hidden game group
/// on every player's device, where the referee already is.
async fn bobs_tablet_in_the_game_group(w: &World) -> Device {
    let tablet = Device::new().await;
    let request = tablet.client.link_request().await.check("link request");
    let approval = w.bob.client.approve_link(&request).await.check("approve");
    tablet
        .client
        .complete_link(&approval)
        .await
        .check("complete link");
    tablet.client.start().await.check("start the tablet");
    wait_in_game_group(w, tablet.device_id(), true).await;
    tablet
}

/// Waits until Akira and Bob both see `device` in (`present`) or out of the
/// DM's hidden game group.
async fn wait_in_game_group(w: &World, device: [u8; 16], present: bool) {
    for (player, dm) in [(&w.akira, w.akira_dm), (&w.bob, w.bob_dm)] {
        player
            .wait_until("the game group follows Bob's devices", |c| {
                let Some(group) = c
                    .game_group_chats()
                    .unwrap_or_default()
                    .into_iter()
                    .find(|chat| c.game_group_parent(*chat).ok().flatten() == Some(dm))
                else {
                    return false;
                };
                c.group_members(group)
                    .is_ok_and(|m| m.iter().any(|m| m.device == device) == present)
            })
            .await;
    }
}

/// Bob logs his tablet out, which revokes it; the chat server issues its Remove
/// and a remaining player's device commits it.
async fn revoke_and_remove(w: &World, tablet: &Device) {
    let id = tablet.device_id();
    tablet.client.logout().await.check("log the tablet out");
    w.chat.wait_disconnected(&id).await;
    w.chat.sweep().await;
    wait_in_game_group(w, id, false).await;
}

/// Bob starts a game, and the referee follows it.
async fn the_referee_sees_a_new_game(w: &World) {
    let game_id = w
        .bob
        .client
        .start_game(w.bob_dm, 2, 2, &[w.akira.user()], 0, 0)
        .check("start a game");
    let chat = w.referee.game_group().await;
    poll_until("the referee sees the new game", || {
        w.referee
            .client
            .game_state(chat, game_id)
            .ok()
            .flatten()
            .is_some()
    })
    .await;
}

// spec: server-federation/the-homes-own-proposals-reach-its-peers
#[tokio::test(flavor = "multi_thread")]
async fn the_referee_follows_the_game_group_after_a_device_is_revoked() {
    let mut w = world().await;
    start_and_join(&mut w).await;
    w.referee.game_group().await;
    let tablet = bobs_tablet_in_the_game_group(&w).await;

    revoke_and_remove(&w, &tablet).await;

    the_referee_sees_a_new_game(&w).await;
}

/// Runs `sql` on `server`'s database.
async fn execute(server: &TestServer, sql: &'static str) {
    server.query(move |conn| conn.execute_batch(sql)).await;
}

/// Brings the referee into the state servers from before this change left it in:
/// the chat server forwards the commit but not its own proposal, and the game
/// server ignores the referee's acknowledgements, so its first Welcome still looks
/// queued. Returns the revoked tablet, which the stalled referee still counts as a
/// member, once the commit reached the game server.
async fn stall_the_referee(w: &mut World) -> [u8; 16] {
    execute(
        &w.chat,
        "CREATE TRIGGER old_home AFTER INSERT ON federation_outbox
         WHEN (SELECT kind FROM envelopes WHERE server_seq = NEW.server_seq) = 4
         BEGIN
             DELETE FROM federation_outbox
             WHERE peer_server_id = NEW.peer_server_id AND server_seq = NEW.server_seq;
         END;",
    )
    .await;
    execute(
        &w.game,
        "CREATE TRIGGER old_owner BEFORE DELETE ON deliveries
         BEGIN SELECT RAISE(IGNORE); END;
         CREATE TRIGGER old_owner_cursor BEFORE INSERT ON cursors
         BEGIN SELECT RAISE(IGNORE); END;",
    )
    .await;
    start_and_join(w).await;
    w.referee.game_group().await;
    let tablet = bobs_tablet_in_the_game_group(w).await;
    let tablet_id = tablet.device_id();
    revoke_and_remove(w, &tablet).await;
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while w
        .chat
        .query(|conn| {
            conn.query_row("SELECT count(*) FROM federation_outbox", [], |r| {
                r.get::<_, i64>(0)
            })
        })
        .await
        > 0
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for the game server to get the commit"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    tablet_id
}

/// The servers are updated: both forward everything from now on.
async fn update_the_servers(w: &World) {
    execute(&w.chat, "DROP TRIGGER old_home;").await;
    execute(
        &w.game,
        "DROP TRIGGER old_owner; DROP TRIGGER old_owner_cursor;",
    )
    .await;
}

// The referee stalled under the old servers. After the update it only restarts:
// it asks again, the home removes its stuck leaf, a player's device commits that
// and adds it back, and it follows the next game. No player does anything, and
// the players' chats and the game group stay as they were.
//
// spec: server-federation/a-stuck-peer-member-is-added-again
#[tokio::test(flavor = "multi_thread")]
async fn a_referee_that_already_stalled_is_added_again_after_the_update() {
    let mut w = world().await;
    let tablet = stall_the_referee(&mut w).await;
    let group = w.akira.client.game_group_chats().check("game groups");
    let chats = w.akira.client.chats().check("chats").len();

    update_the_servers(&w).await;
    w.referee.restart().await;
    let referee_chat = w.referee.game_group().await;
    poll_until("the referee is added again", || {
        w.referee
            .client
            .group_members(referee_chat)
            .is_ok_and(|members| members.iter().all(|m| m.device != tablet))
    })
    .await;

    the_referee_sees_a_new_game(&w).await;
    assert_eq!(
        w.akira.client.game_group_chats().check("game groups"),
        group
    );
    assert_eq!(w.akira.client.chats().check("chats").len(), chats);
}
