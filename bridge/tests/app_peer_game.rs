//! The host side of the app's La Pipopipette integration test (change
//! `la-pipopipette`, task 7.1): the admin's device, driven through the bridge's
//! `Core` against the temp server that `app/integration_test/run.sh game`
//! starts (with a small advertised board cap). Ignored by `cargo test`.
//!
//! With the app (Bob) on the other side it:
//!
//! 1. registers the admin, creates the group, publishes Bob's invite;
//! 2. waits for Bob's phone, then for his game in the lobby, and joins it as
//!    the named invitee;
//! 3. plays the first legal line whenever it is on turn, until the game ends;
//! 4. writes `done` once the game is finished.

mod support;

use std::time::Duration;

use support::Check;
use support::device::{Device, user};
use support::server::ADMIN;

const APP_WAIT: Duration = Duration::from_secs(15 * 60);
const POLL: Duration = Duration::from_millis(200);
const LOBBY: i64 = 0;

fn env(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_else(|_| panic!("{name} is not set (run app/integration_test/run.sh)"))
}

fn publish(path: &std::path::Path, text: &str) {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).check("write");
    std::fs::rename(&tmp, path).check("rename");
}

// spec: la-pipopipette/starting-a-game
// spec: la-pipopipette/joining-and-activation
// spec: la-pipopipette/finishing-a-game-and-declaring-the-result
// spec: la-pipopipette/board-size-and-player-count-bounds
#[tokio::test(flavor = "multi_thread")]
#[ignore = "the host side of app/integration_test; run by app/integration_test/run.sh"]
async fn app_peer_game() {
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
        .wait_until_for("bob's phone added", APP_WAIT, |c| {
            c.members()
                .is_ok_and(|m| m.iter().any(|d| d.user == user("bob")))
        })
        .await;
    admin
        .wait_until_for("bob's game in the lobby", APP_WAIT, |c| {
            c.games_in_chat(LOBBY).is_ok_and(|g| !g.is_empty())
        })
        .await;
    let game = admin.core.games_in_chat(LOBBY).check("games").remove(0);
    admin
        .wait_until("the game reaches the admin", |c| {
            c.game_state(LOBBY, game.clone())
                .is_ok_and(|v| v.is_some_and(|v| v.you_can_join))
        })
        .await;
    admin.core.join_game(LOBBY, game.clone()).check("join game");
    eprintln!("app_peer: joined bob's game");

    let deadline = tokio::time::Instant::now() + APP_WAIT;
    let mut played = 0;
    loop {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the game never finished"
        );
        let view = admin
            .core
            .game_state(LOBBY, game.clone())
            .check("game state")
            .check("the game");
        if view.finished {
            break;
        }
        if view.your_turn
            && let Some(edge) = view.legal_moves.first()
        {
            admin
                .core
                .play_move(LOBBY, game.clone(), edge.orientation, edge.row, edge.col)
                .check("play move");
            played += 1;
        }
        tokio::time::sleep(POLL).await;
    }
    eprintln!("app_peer: the game finished after {played} admin moves");
    publish(&out.join("done"), "done");

    // Stay connected until the script stops us.
    tokio::time::sleep(APP_WAIT).await;
}
