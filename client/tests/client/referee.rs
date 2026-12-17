//! The headless game referee end to end against the real server (change
//! `game-referee`): a third `client::Client`, built on a file-backed keystore so
//! it is the same member across a restart, joins the lobby as an ordinary,
//! non-playing MLS member. Two players play a full `GAME_KIND_DOTS_AND_BOXES`
//! game; the referee folds their `GameEvent`s through the device core's own fold
//! (the shared `games-engine`), and persists the result and the running player
//! statistics to its own `referee::Store` — surviving both a process restart and
//! playing while it was offline.
//!
//! The group is the existing lobby, not a dedicated game-group kind: the
//! `GroupKind::Game` variant and its marker are a deferred post-federation
//! follow-up (design D5), so these tests exercise only the referee-as-member
//! logic, which is transport-agnostic.
//!
//! Observing a finished game is done through the device core's public game API
//! (`games_in_chat` / `game_state` → `GameView`); the one client-coupled hop,
//! mapping that view into a `referee::FinishedGame`, lives here rather than in the
//! `referee` library so the library keeps no hard dependency on the device core or
//! any transport (design D1/D3). The engine-level glue it does reuse —
//! `FinishedGame::from_engine` — is in the library and shared with the referee's
//! own fold path (`FinishedGame::from_game`).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use crate::support::device::{self, Device, user};
use crate::support::server::TestServer;
use crate::support::{Check, manual_clock};
use client::games::{GameOutcome, GameView};
use client::keystore::{FileKeyStore, KeyFileOptIn};
use client::{
    ChatId, ChatKind, Client, ClientConfig, Event, ManualClock, Member, MessageBody, UserId,
};
use games_engine::GameResult;
use referee::{FinishedGame, Store};

/// The `vyajena.v1.GameKind` value for Dots and Boxes.
const DOTS_AND_BOXES: i64 = 1;

/// A headless referee: an ordinary device core on a file-backed keystore (so its
/// MLS identity persists across a restart), plus the temp homes of its data
/// directory, its keystore file and its own score store.
struct Referee {
    client: Client,
    data_dir: tempfile::TempDir,
    key_dir: tempfile::TempDir,
    store_dir: tempfile::TempDir,
    clock: ManualClock,
}

impl Referee {
    /// The file-backed keystore path, stable across restarts.
    fn key_file(&self) -> PathBuf {
        self.key_dir.path().join("referee.keys")
    }

    /// The referee's own score store, stable across restarts.
    fn store_path(&self) -> PathBuf {
        self.store_dir.path().join("referee.sqlite")
    }

    /// Opens the referee's score store.
    fn store(&self) -> Store {
        Store::open(&self.store_path()).check("open referee store")
    }

    /// Stops the process and starts it again on the same data directory and the
    /// same keystore file, re-reading the identity from disk (design D7).
    async fn restart(&mut self) {
        let client = open_referee_client(self.data_dir.path(), &self.key_file(), &self.clock).await;
        self.client = client;
        self.client
            .start()
            .await
            .check("start referee after restart");
    }

    /// This referee as a roster [`Member`].
    fn as_member(&self) -> Member {
        Member {
            user: self
                .client
                .user_id()
                .check("referee user")
                .check("registered"),
            device: self
                .client
                .device_id()
                .check("referee device")
                .check("registered"),
        }
    }
}

/// Opens a device core backed by the file keystore at `key_file` (no OS keychain,
/// design D2), reading an existing identity when the file is already there.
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

/// Waits for `device` to see `game_id`'s start card (not an earlier game's result card).
async fn wait_game_start(device: &mut Device, game_id: [u8; 16]) {
    device
        .wait_event("the game start tile", |e| {
            matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Game { game_id: id, result: false } if id == game_id))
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

/// The admin's lobby with Bob and a headless referee all joined, each seeing the
/// three-member roster.
async fn lobby_with_referee(server: &TestServer) -> (Device, Device, Referee) {
    let admin = device::admin_with_group(server).await;
    let bob = device::member_of_group(&admin, "bob").await;

    let invite = admin
        .client
        .create_invite("referee")
        .await
        .check("invite the referee");
    let clock = manual_clock();
    let data_dir = crate::support::temp_dir();
    let key_dir = crate::support::temp_dir();
    let store_dir = crate::support::temp_dir();
    let client = open_referee_client(
        data_dir.path(),
        &key_dir.path().join("referee.keys"),
        &clock,
    )
    .await;
    let id = client
        .register(&invite.payload)
        .await
        .check("register the referee");
    assert_eq!(id, user("referee"));
    client.start().await.check("start the referee");
    poll_until("the referee connects", || client.is_connected()).await;
    poll_until("the referee joins the group", || {
        client.epoch().ok().flatten().is_some()
    })
    .await;

    let referee = Referee {
        client,
        data_dir,
        key_dir,
        store_dir,
        clock,
    };

    let everyone = [
        device::member(&admin),
        device::member(&bob),
        referee.as_member(),
    ];
    admin.wait_members(&everyone).await;
    bob.wait_members(&everyone).await;
    poll_until("the referee sees the whole roster", || {
        let mut got = referee.client.members().unwrap_or_default();
        got.sort();
        let mut want = everyone.to_vec();
        want.sort();
        got == want
    })
    .await;

    (admin, bob, referee)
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

/// Waits until the referee has folded `game_id` to completion and returns its
/// finished view.
async fn wait_referee_finished(referee: &Referee, game_id: [u8; 16]) -> GameView {
    poll_until("the referee folds the game to a finish", || {
        referee
            .client
            .game_state(ChatId::MAIN, game_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.finished)
    })
    .await;
    referee
        .client
        .game_state(ChatId::MAIN, game_id)
        .check("referee state")
        .expect("the referee holds the game")
}

/// Maps the device core's finished-game view into the referee's persisted form —
/// the one client-coupled step, deliberately outside the `referee` library.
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
    };
    FinishedGame::from_engine(view.game_id.to_vec(), DOTS_AND_BOXES, &scores, &result)
}

// spec: game-referee/referee-joins-a-game-group-as-a-member
#[tokio::test(flavor = "multi_thread")]
async fn referee_joins_as_a_visible_non_playing_member() {
    let server = TestServer::start().await;
    let (admin, mut bob, referee) = lobby_with_referee(&server).await;

    let group_epoch = admin.epoch().check("admin is in the group");
    assert_eq!(
        referee.client.epoch().check("referee epoch"),
        Some(group_epoch),
        "the referee is a member at the current epoch",
    );
    assert!(
        referee
            .client
            .members()
            .check("members")
            .iter()
            .any(|m| m.user == user("referee")),
        "the referee appears in the roster as a visible member",
    );

    // The players start and run a game; the referee is named in no roster and
    // claims no seat, so it only ever spectates and sends no game event.
    let game_id = admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    wait_game_start(&mut bob, game_id).await;
    bob.client.join_game(ChatId::MAIN, game_id).check("join");
    wait_active(&admin, ChatId::MAIN, game_id).await;

    poll_until("the referee observes the game", || {
        referee
            .client
            .game_state(ChatId::MAIN, game_id)
            .ok()
            .flatten()
            .is_some()
    })
    .await;
    let view = referee
        .client
        .game_state(ChatId::MAIN, game_id)
        .check("referee view")
        .expect("the referee sees the game");
    assert!(!view.you_are_player, "the referee is not a player");
    assert!(
        !view.players.contains(&user("referee")),
        "the referee is in no game roster",
    );
}

// spec: game-referee/referee-folds-game-events-with-the-shared-engine
#[tokio::test(flavor = "multi_thread")]
async fn referee_fold_matches_the_players() {
    let server = TestServer::start().await;
    let (admin, mut bob, referee) = lobby_with_referee(&server).await;

    let game_id = admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    wait_game_start(&mut bob, game_id).await;
    bob.client.join_game(ChatId::MAIN, game_id).check("join");
    wait_active(&admin, ChatId::MAIN, game_id).await;
    wait_active(&bob, ChatId::MAIN, game_id).await;

    play_to_finish(game_id, &[(&admin, ChatId::MAIN), (&bob, ChatId::MAIN)]).await;
    let referee_view = wait_referee_finished(&referee, game_id).await;

    let admin_view = admin
        .client
        .game_state(ChatId::MAIN, game_id)
        .check("admin view")
        .expect("game");
    let bob_view = bob
        .client
        .game_state(ChatId::MAIN, game_id)
        .check("bob view")
        .expect("game");

    assert_eq!(
        referee_view.scores, admin_view.scores,
        "the referee's per-player box counts match the admin's fold",
    );
    assert_eq!(
        referee_view.scores, bob_view.scores,
        "the referee's per-player box counts match Bob's fold",
    );
    assert_eq!(
        referee_view.outcome, admin_view.outcome,
        "the referee's outcome matches the players' outcome",
    );
    assert!(
        matches!(
            referee_view.outcome,
            Some(GameOutcome::Winner(_)) | Some(GameOutcome::Tie(_))
        ),
        "a completed 2×2 game is a win or a tie",
    );
}

// spec: game-referee/referee-persists-an-authoritative-result
#[tokio::test(flavor = "multi_thread")]
async fn referee_persists_one_result_row_per_player() {
    let server = TestServer::start().await;
    let (admin, mut bob, referee) = lobby_with_referee(&server).await;

    let game_id = admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    wait_game_start(&mut bob, game_id).await;
    bob.client.join_game(ChatId::MAIN, game_id).check("join");
    wait_active(&admin, ChatId::MAIN, game_id).await;
    wait_active(&bob, ChatId::MAIN, game_id).await;

    play_to_finish(game_id, &[(&admin, ChatId::MAIN), (&bob, ChatId::MAIN)]).await;
    let view = wait_referee_finished(&referee, game_id).await;

    let store = referee.store();
    assert!(
        store
            .record_finished_game(&finished_from_view(&view))
            .check("record the finished game"),
        "the finished game is newly recorded",
    );

    let rows = store.result_for_game(&game_id).check("result rows");
    assert_eq!(rows.len(), 2, "one result row per player");
    for score in &view.scores {
        let row = rows
            .iter()
            .find(|r| r.player == score.user.to_string())
            .unwrap_or_else(|| panic!("a result row for {}", score.user));
        assert_eq!(row.score, score.boxes, "the stored score is the fold's");
    }
}

// spec: game-referee/referee-maintains-player-statistics
#[tokio::test(flavor = "multi_thread")]
async fn referee_tallies_a_win_and_a_loss() {
    let server = TestServer::start().await;
    let (admin, mut bob, referee) = lobby_with_referee(&server).await;

    // A resign gives a decisive result: the admin outlasts Bob and wins.
    let game_id = admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    wait_game_start(&mut bob, game_id).await;
    bob.client.join_game(ChatId::MAIN, game_id).check("join");
    wait_active(&admin, ChatId::MAIN, game_id).await;
    wait_active(&bob, ChatId::MAIN, game_id).await;
    bob.client
        .resign_game(ChatId::MAIN, game_id)
        .check("bob resigns");

    let view = wait_referee_finished(&referee, game_id).await;

    let store = referee.store();
    store
        .record_finished_game(&finished_from_view(&view))
        .check("record");

    let winner = match view.outcome.clone().expect("an outcome") {
        GameOutcome::Winner(u) => u,
        other => panic!("a resigned two-player game has a winner, got {other:?}"),
    };
    let loser = view
        .players
        .iter()
        .find(|p| **p != winner)
        .expect("the other player")
        .clone();

    let winner_stats = store
        .player_stats(&winner.to_string(), DOTS_AND_BOXES)
        .check("winner stats")
        .expect("the winner has stats");
    assert_eq!(
        (winner_stats.wins, winner_stats.losses, winner_stats.ties),
        (1, 0, 0),
        "the winner's win is tallied",
    );
    let loser_stats = store
        .player_stats(&loser.to_string(), DOTS_AND_BOXES)
        .check("loser stats")
        .expect("the loser has stats");
    assert_eq!(
        (loser_stats.wins, loser_stats.losses, loser_stats.ties),
        (0, 1, 0),
        "the loser's loss is tallied",
    );
}

// spec: game-referee/referee-identity-persists-across-restart
#[tokio::test(flavor = "multi_thread")]
async fn referee_is_the_same_member_after_a_restart() {
    let server = TestServer::start().await;
    let (admin, _bob, mut referee) = lobby_with_referee(&server).await;

    let device_before = referee
        .client
        .device_id()
        .check("device")
        .check("registered");
    let epoch_before = referee.client.epoch().check("epoch").expect("in the group");

    referee.restart().await;
    poll_until("the referee reconnects", || referee.client.is_connected()).await;
    poll_until("the referee is in the group again", || {
        referee.client.epoch().ok().flatten().is_some()
    })
    .await;

    assert_eq!(
        referee
            .client
            .device_id()
            .check("device")
            .check("registered"),
        device_before,
        "the referee keeps its leaf identity from the keystore file",
    );
    assert_eq!(
        referee.client.epoch().check("epoch").expect("in the group"),
        epoch_before,
        "no membership change, so the epoch is unchanged",
    );
    assert!(
        referee
            .client
            .members()
            .check("members")
            .contains(&device::member(&admin)),
        "the referee still shares the group with the admin",
    );
}

// spec: game-referee/referee-score-survives-restart
#[tokio::test(flavor = "multi_thread")]
async fn referee_score_and_refold_survive_a_restart() {
    let server = TestServer::start().await;
    let (admin, mut bob, mut referee) = lobby_with_referee(&server).await;

    // A finished game: recorded to the score store.
    let finished_id = admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start finished game");
    wait_game_start(&mut bob, finished_id).await;
    bob.client
        .join_game(ChatId::MAIN, finished_id)
        .check("join");
    wait_active(&admin, ChatId::MAIN, finished_id).await;
    wait_active(&bob, ChatId::MAIN, finished_id).await;
    play_to_finish(finished_id, &[(&admin, ChatId::MAIN), (&bob, ChatId::MAIN)]).await;
    let finished_view = wait_referee_finished(&referee, finished_id).await;
    {
        let store = referee.store();
        store
            .record_finished_game(&finished_from_view(&finished_view))
            .check("record");
    }

    // A second game left unfinished: two moves played, no capture possible yet.
    let open_id = admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start open game");
    wait_game_start(&mut bob, open_id).await;
    bob.client.join_game(ChatId::MAIN, open_id).check("join");
    wait_active(&admin, ChatId::MAIN, open_id).await;
    wait_active(&bob, ChatId::MAIN, open_id).await;
    for (index, (mover, mover_chat)) in [(&admin, ChatId::MAIN), (&bob, ChatId::MAIN)]
        .into_iter()
        .enumerate()
    {
        let expected = index + 1;
        let edge = mover
            .client
            .game_state(mover_chat, open_id)
            .check("state")
            .expect("game")
            .legal_moves
            .first()
            .copied()
            .expect("a legal move");
        mover
            .client
            .play_move(mover_chat, open_id, edge)
            .check("play move");
        for d in [&admin, &bob] {
            d.wait_until("the move folds", |c| {
                c.game_state(ChatId::MAIN, open_id)
                    .ok()
                    .flatten()
                    .is_some_and(|v| v.drawn.len() >= expected)
            })
            .await;
        }
    }
    poll_until("the referee folds both open moves", || {
        referee
            .client
            .game_state(ChatId::MAIN, open_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.drawn.len() == 2 && !v.finished)
    })
    .await;
    let mut open_before = referee
        .client
        .game_state(ChatId::MAIN, open_id)
        .check("open view")
        .expect("game")
        .drawn;
    open_before.sort();

    referee.restart().await;
    poll_until("the referee reconnects", || referee.client.is_connected()).await;

    // The score store reopens with the finished game's rows intact.
    let store = referee.store();
    let rows = store
        .result_for_game(&finished_id)
        .check("rows after restart");
    assert_eq!(rows.len(), 2, "both result rows survive the restart");
    let winner = match finished_view.outcome.clone().expect("outcome") {
        GameOutcome::Winner(u) => Some(u.to_string()),
        _ => None,
    };
    if let Some(winner) = winner {
        let stats = store
            .player_stats(&winner, DOTS_AND_BOXES)
            .check("stats")
            .expect("winner stats survive");
        assert_eq!(stats.wins, 1, "the winner's tally survives the restart");
    }

    // The unfinished game re-folds from the persisted event log to the same board.
    poll_until("the referee re-folds the open game", || {
        referee
            .client
            .game_state(ChatId::MAIN, open_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.drawn.len() == open_before.len())
    })
    .await;
    let mut open_after = referee
        .client
        .game_state(ChatId::MAIN, open_id)
        .check("open view after restart")
        .expect("game")
        .drawn;
    open_after.sort();
    assert_eq!(
        open_after, open_before,
        "the re-folded board equals the pre-restart board",
    );
}

// spec: game-referee/referee-is-additive-not-authoritative
#[tokio::test(flavor = "multi_thread")]
async fn play_completes_with_the_referee_offline_then_it_catches_up() {
    let server = TestServer::start().await;
    let (admin, mut bob, mut referee) = lobby_with_referee(&server).await;

    // The referee goes offline before any move is played.
    referee.client.stop();
    poll_until("the referee disconnects", || !referee.client.is_connected()).await;

    let game_id = admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    wait_game_start(&mut bob, game_id).await;
    bob.client.join_game(ChatId::MAIN, game_id).check("join");
    wait_active(&admin, ChatId::MAIN, game_id).await;
    wait_active(&bob, ChatId::MAIN, game_id).await;

    // The players finish from their own folds, not waiting on the referee.
    play_to_finish(game_id, &[(&admin, ChatId::MAIN), (&bob, ChatId::MAIN)]).await;
    for d in [&admin, &bob] {
        assert!(
            d.client
                .game_state(ChatId::MAIN, game_id)
                .check("state")
                .is_some_and(|v| v.finished),
            "a player finished without the referee",
        );
    }

    // The referee comes back, catches up the whole game and records it.
    referee.restart().await;
    let view = wait_referee_finished(&referee, game_id).await;
    let store = referee.store();
    assert!(
        store
            .record_finished_game(&finished_from_view(&view))
            .check("record after catch-up"),
        "the referee records the result it missed",
    );
    assert_eq!(
        store.result_for_game(&game_id).check("rows").len(),
        2,
        "the caught-up result is persisted",
    );
}

/// Builds a headless referee registered on `server` via `inviter`'s invite,
/// started and connected, on a file-backed keystore. The 2b transport proof: the
/// referee lives on its own federated instance (`server` = the `game` peer), not
/// the chat server the game group is homed on.
async fn federated_referee(inviter: &Device) -> Referee {
    let invite = inviter
        .client
        .create_invite("referee")
        .await
        .check("invite the referee on its own server");
    let clock = manual_clock();
    let data_dir = crate::support::temp_dir();
    let key_dir = crate::support::temp_dir();
    let store_dir = crate::support::temp_dir();
    let client = open_referee_client(
        data_dir.path(),
        &key_dir.path().join("referee.keys"),
        &clock,
    )
    .await;
    let id = client
        .register(&invite.payload)
        .await
        .check("register the referee on the game server");
    assert_eq!(id, UserId::new("referee", "game"));
    client.start().await.check("start the referee");
    poll_until("the referee connects to its own server", || {
        client.is_connected()
    })
    .await;
    // Settle on its own server's lobby (it is a member of the game server),
    // mirroring a normal @peer user, so its key packages are available for the
    // home's cross-server fetch when the game group adds it.
    poll_until("the referee joins its own server's lobby", || {
        client.epoch().ok().flatten().is_some()
    })
    .await;
    Referee {
        client,
        data_dir,
        key_dir,
        store_dir,
        clock,
    }
}

/// Waits until `referee` sees a shared named group and returns its chat id on the
/// referee's own server.
async fn wait_referee_group(referee: &Referee) -> ChatId {
    poll_until("the referee joins the cross-server game group", || {
        referee.client.chats().is_ok_and(|chats| {
            chats
                .iter()
                .any(|ch| matches!(ch.kind, ChatKind::Group { .. }))
        })
    })
    .await;
    referee
        .client
        .chats()
        .check("referee chats")
        .into_iter()
        .find(|c| matches!(c.kind, ChatKind::Group { .. }))
        .check("the cross-server game group")
        .id
}

// spec: game-referee/referee-folds-game-events-with-the-shared-engine
//
// Transport 2b (design D1): the referee runs its OWN federated vyajena instance
// (`game`), separate from the chat server (`chat`) that homes the game group, and
// joins that group as a remote `@peer` member over a server-federation link. Two
// players on the chat server play a full Dots and Boxes game; every `GameEvent`
// is ordered by the home (`chat`) and forwarded across the link to the referee on
// `game`, which folds them with the shared `games-engine` to the identical
// outcome and persists the authoritative result — proving the microservice
// separation end to end, not co-located (2a).
#[tokio::test(flavor = "multi_thread")]
async fn referee_on_its_own_server_folds_a_cross_server_game() {
    let (home, peer) = TestServer::start_federated_pair().await;

    // The referee is a user on its OWN server (the game peer), reachable from the
    // chat server only over the federation link.
    let game_admin = device::admin_with_group_on(&peer, "game").await;
    let referee = federated_referee(&game_admin).await;
    let referee_user = UserId::new("referee", "game");

    // The game group is homed on the chat server; both players are local there.
    let akhil = device::admin_with_group(&home).await;
    let mut bob = device::member_of_group(&akhil, "bob").await;
    let group = akhil
        .client
        .create_game_group(Some("Game"))
        .await
        .check("create the game group");
    assert!(
        akhil.client.is_game_chat(group).check("is a game chat"),
        "the created group carries the game marker",
    );
    akhil
        .client
        .add_to_group(group, &bob.user())
        .await
        .check("add bob@chat (local player)");
    // The cross-server add drives the federated JOIN (#148): the home relays the
    // KeyPackage fetch to the peer, vouches the identity, and forwards the Welcome.
    akhil
        .client
        .add_to_group(group, &referee_user)
        .await
        .check("add referee@game over the federation link");

    // The admin's own roster lists the cross-server referee once the federated
    // add lands (the home fetched + vouched its identity over the link).
    let mut wanted = vec![
        device::member(&akhil),
        device::member(&bob),
        referee.as_member(),
    ];
    wanted.sort();
    akhil
        .wait_until("referee@game in the game group", |c| {
            c.group_members(group).is_ok_and(|mut m| {
                m.sort();
                m == wanted
            })
        })
        .await;
    let referee_group = wait_referee_group(&referee).await;
    assert!(
        referee
            .client
            .is_game_chat(referee_group)
            .check("referee game chat"),
        "the referee sees a game group over the link, not a chat group",
    );

    // The players (both on the chat server) play a full game.
    let game_id = akhil
        .client
        .start_game(group, 2, 2, &[bob.user()], 0, 0)
        .check("start the game");
    wait_game_start(&mut bob, game_id).await;
    bob.client.join_game(group, game_id).check("bob joins");
    wait_active(&akhil, group, game_id).await;
    wait_active(&bob, group, game_id).await;
    play_to_finish(game_id, &[(&akhil, group), (&bob, group)]).await;

    // The referee — on its own server, a forwarded @peer member — folded every
    // GameEvent that crossed the link to the identical finished outcome.
    poll_until(
        "the referee folds the cross-server game to a finish",
        || {
            referee
                .client
                .game_state(referee_group, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.finished)
        },
    )
    .await;
    let referee_view = referee
        .client
        .game_state(referee_group, game_id)
        .check("referee view")
        .expect("the referee holds the cross-server game");
    let akhil_view = akhil
        .client
        .game_state(group, game_id)
        .check("player view")
        .expect("the player holds the game");
    assert_eq!(
        referee_view.outcome, akhil_view.outcome,
        "the referee's fold matches the players' over the federation link",
    );
    assert!(
        !referee_view.you_are_player && !referee_view.players.contains(&referee_user),
        "the referee is a non-playing member",
    );

    // It persists the authoritative result to its own store on the game server.
    let store = referee.store();
    assert!(
        store
            .record_finished_game(&finished_from_view(&referee_view))
            .check("record the cross-server result"),
        "the referee records the result it folded over the link",
    );
    assert_eq!(
        store.result_for_game(&game_id).check("rows").len(),
        2,
        "one authoritative result row per player",
    );
}

// spec: game-referee/game-groups-are-a-distinct-kind
//
// A game group is a distinct kind (design D5): created via `create_game_group`,
// it carries the game marker `0xF0A4` beside the named marker, so the blind server
// stores it as a named group while clients recognise it as a game chat. The
// referee folds and scores game groups; the lobby (and any chat group) is NOT a
// game chat, which is how the referee daemon skips chat groups (task 3.2).
#[tokio::test(flavor = "multi_thread")]
async fn a_game_group_is_a_distinct_kind_the_referee_folds_a_game_in_it() {
    let server = TestServer::start().await;
    let (admin, mut bob, referee) = lobby_with_referee(&server).await;

    // The lobby is not a game group.
    assert!(
        !admin.client.is_game_chat(ChatId::MAIN).check("lobby kind"),
        "the lobby is not a game group, so the referee would skip it",
    );

    // The admin creates a dedicated game group and adds bob and the referee.
    let game = admin
        .client
        .create_game_group(Some("Arcade"))
        .await
        .check("create a game group");
    assert!(
        admin.client.is_game_chat(game).check("game kind"),
        "a created game group carries the game marker",
    );
    admin
        .client
        .add_to_group(game, &bob.user())
        .await
        .check("add bob to the game group");
    admin
        .client
        .add_to_group(game, &user("referee"))
        .await
        .check("add the referee to the game group");

    let mut wanted = vec![
        device::member(&admin),
        device::member(&bob),
        referee.as_member(),
    ];
    wanted.sort();
    admin
        .wait_until("the whole game-group roster", |c| {
            c.group_members(game).is_ok_and(|mut m| {
                m.sort();
                m == wanted
            })
        })
        .await;
    let referee_game = wait_referee_group(&referee).await;
    assert!(
        referee
            .client
            .is_game_chat(referee_game)
            .check("referee game kind"),
        "the referee recognises the game group as a game chat",
    );

    // A game played in the game group folds on the referee.
    let game_id = admin
        .client
        .start_game(game, 2, 2, &[bob.user()], 0, 0)
        .check("start the game");
    wait_game_start(&mut bob, game_id).await;
    bob.client.join_game(game, game_id).check("bob joins");
    wait_active(&admin, game, game_id).await;
    wait_active(&bob, game, game_id).await;
    play_to_finish(game_id, &[(&admin, game), (&bob, game)]).await;

    poll_until("the referee folds the game-group game", || {
        referee
            .client
            .game_state(referee_game, game_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.finished)
    })
    .await;
    let view = referee
        .client
        .game_state(referee_game, game_id)
        .check("referee view")
        .expect("the referee holds the game-group game");
    let store = referee.store();
    assert!(
        store
            .record_finished_game(&finished_from_view(&view))
            .check("record the game-group result"),
        "the referee records a result for a game played in a game group",
    );
}
