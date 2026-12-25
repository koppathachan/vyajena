//! The host side of the app's Vyrds integration test (change `vyrds-games`,
//! task 10.3): the admin's device, driven through the bridge's `Core` against
//! the temp chat server, game server and `refereed` that
//! `app/integration_test/run.sh <device> vyrds` starts. Ignored by `cargo test`.
//!
//! With the app (Bob) on the other side it:
//!
//! 1. registers the admin, creates the group, publishes Bob's invite and
//!    turns Vyrds on once the chat server offers it;
//! 2. waits for Bob's game in the lobby and joins it;
//! 3. waits for the referee's deal, passes after Bob's first move and resigns
//!    after his second;
//! 4. writes `done` once the referee has answered the resignation.
//!
//! A Vyrds move is `vyrds.v1` bytes to the bridge. The two moves sent here
//! have no content, so each is the two bytes of its empty message.

mod support;

use std::time::Duration;

use bridge::api::types::{GameName, VyrdsSeatPhase};
use support::Check;
use support::device::{Device, user};
use support::server::ADMIN;

/// Long enough for a cold simulator build of the app, which starts after
/// this peer.
const APP_WAIT: Duration = Duration::from_secs(45 * 60);

/// How long the admin leaves bob's invitation unanswered.
const INVITED_FOR: Duration = Duration::from_secs(10);
const LOBBY: i64 = 0;

/// `vyrds.v1.Move { pass {} }`: field 3, length 0.
const PASS: [u8; 2] = [0x1a, 0x00];
/// `vyrds.v1.Move { resign {} }`: field 4, length 0.
const RESIGN: [u8; 2] = [0x22, 0x00];

fn env(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_else(|_| panic!("{name} is not set (run app/integration_test/run.sh)"))
}

fn publish(path: &std::path::Path, text: &str) {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).check("write");
    std::fs::rename(&tmp, path).check("rename");
}

/// Sends `vyrds_move` once `moves` moves have been accepted, and waits for
/// the referee to accept it.
async fn play_after(admin: &Device, game: &[u8], moves: u32, vyrds_move: &[u8], what: &str) {
    admin
        .wait_until_for(&format!("{moves} accepted moves"), APP_WAIT, |c| {
            c.vyrds_table(LOBBY, game.to_vec())
                .is_ok_and(|t| t.is_some_and(|t| t.move_number >= moves && !t.move_waiting))
        })
        .await;
    admin
        .core
        .send_vyrds_move(LOBBY, game.to_vec(), vyrds_move.to_vec())
        .check(what);
    admin
        .wait_until_for(&format!("the referee's answer to {what}"), APP_WAIT, |c| {
            c.vyrds_table(LOBBY, game.to_vec())
                .is_ok_and(|t| t.is_some_and(|t| !t.move_waiting))
        })
        .await;
    let table = admin
        .core
        .vyrds_table(LOBBY, game.to_vec())
        .check("table")
        .check("the game");
    assert!(table.refusal.is_empty(), "the referee refused {what}");
    assert!(table.move_number > moves, "{what} was not counted");
    eprintln!("app_peer: {what} accepted, {} moves", table.move_number);
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
// spec: vyrds-games/moves-go-sealed-to-the-referee
// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
#[tokio::test(flavor = "multi_thread")]
#[ignore = "the host side of app/integration_test; run by app/integration_test/run.sh"]
async fn app_peer_vyrds() {
    support::init_logging();
    let bootstrap = env("VYAJENA_PEER_BOOTSTRAP");
    let out = std::path::PathBuf::from(env("VYAJENA_PEER_DIR"));

    let mut admin = Device::on_system_clock().await;
    let id = admin.core.register(bootstrap).await.check("register admin");
    assert_eq!(id, user(ADMIN));
    admin.core.start().await.check("start admin");
    admin.wait_connected().await;
    admin.core.create_group().await.check("create group");
    let invite = admin
        .core
        .create_invite("bob".to_owned())
        .await
        .check("create invite");
    publish(&out.join("invite.txt"), &invite.text.check("invite text"));

    admin
        .wait_until_for("the chat server offers Vyrds", APP_WAIT, |c| {
            c.game_offered(GameName::Vyrds).unwrap_or(false)
        })
        .await;
    admin
        .core
        .set_game_on(GameName::Vyrds, true)
        .check("Vyrds on");
    eprintln!("app_peer: Vyrds is on");

    admin
        .wait_until_for("bob's phone added", APP_WAIT, |c| {
            c.members()
                .is_ok_and(|m| m.iter().any(|d| d.user == user("bob")))
        })
        .await;
    admin
        .wait_until_for("bob's Vyrds game in the lobby", APP_WAIT, |c| {
            c.vyrds_games(LOBBY).is_ok_and(|g| !g.is_empty())
        })
        .await;
    let game = admin
        .core
        .vyrds_games(LOBBY)
        .check("games")
        .remove(0)
        .game_id;
    admin
        .wait_until_for("the invite", APP_WAIT, |c| {
            c.vyrds_game(LOBBY, game.clone())
                .is_ok_and(|s| s.is_some_and(|s| s.you_can_join))
        })
        .await;
    // The app checks the waiting game first: its line in the history and its
    // opened screen.
    tokio::time::sleep(INVITED_FOR).await;
    admin
        .core
        .join_vyrds_game(LOBBY, game.clone())
        .check("join");
    eprintln!("app_peer: joined bob's Vyrds game");

    admin
        .wait_until_for("the game is active", APP_WAIT, |c| {
            c.vyrds_game(LOBBY, game.clone())
                .is_ok_and(|s| s.is_some_and(|s| s.phase == VyrdsSeatPhase::Active))
        })
        .await;
    admin
        .wait_until_for("the referee's deal", APP_WAIT, |c| {
            c.vyrds_table(LOBBY, game.clone())
                .is_ok_and(|t| t.is_some_and(|t| t.own && !t.view.is_empty()))
        })
        .await;
    eprintln!("app_peer: the referee dealt");

    play_after(&admin, &game, 1, &PASS, "the pass").await;
    play_after(&admin, &game, 3, &RESIGN, "the resignation").await;
    publish(&out.join("done"), "done");

    // Stay connected until the script stops us.
    tokio::time::sleep(APP_WAIT).await;
}
