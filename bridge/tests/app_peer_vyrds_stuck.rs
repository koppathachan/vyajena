//! The host side of `app/integration_test/run.sh <device> vyrdsstuck` (change
//! `clear-stuck-games`): the admin's device, driven through the bridge's
//! `Core`. Ignored by `cargo test`.
//!
//! With the app (Bob) on the other side it joins Bob's first game only once
//! the script has stopped the referee, sees Bob's cancel, has the script
//! resume the referee, and joins Bob's second game, which the referee deals.

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use bridge::api::types::{GameName, VyrdsSeatPhase};
use support::Check;
use support::device::{Device, user};
use support::server::ADMIN;

/// Long enough for a cold simulator build of the app, which starts after
/// this peer.
const APP_WAIT: Duration = Duration::from_secs(45 * 60);
const LOBBY: i64 = 0;

fn env(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_else(|_| panic!("{name} is not set (run app/integration_test/run.sh)"))
}

fn publish(path: &Path, text: &str) {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).check("write");
    std::fs::rename(&tmp, path).check("rename");
}

/// Waits for a Vyrds game of Bob's other than `known` that the admin can join.
async fn invited(admin: &Device, known: Option<&[u8]>) -> Vec<u8> {
    let open = |c: &bridge::api::core::Core| {
        c.vyrds_games(LOBBY).ok().and_then(|games| {
            games
                .into_iter()
                .find(|g| g.you_can_join && Some(g.game_id.as_slice()) != known)
        })
    };
    admin
        .wait_until_for("bob's invite", APP_WAIT, |c| open(c).is_some())
        .await;
    open(&admin.core).check("the game").game_id
}

// spec: game-exit/a-game-the-referee-never-opened-can-be-cancelled
#[tokio::test(flavor = "multi_thread")]
#[ignore = "the host side of app/integration_test; run by app/integration_test/run.sh"]
async fn app_peer_vyrds_stuck() {
    support::init_logging();
    let bootstrap = env("VYAJENA_PEER_BOOTSTRAP");
    let out = PathBuf::from(env("VYAJENA_PEER_DIR"));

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

    let stuck = invited(&admin, None).await;
    publish(&out.join("stop-referee"), "stop");
    let stopped = out.join("referee-stopped");
    admin
        .wait_until_for("the referee stopped", APP_WAIT, |_| stopped.exists())
        .await;
    admin
        .core
        .join_vyrds_game(LOBBY, stuck.clone())
        .check("join the stuck game");
    eprintln!("app_peer: joined a game with the referee stopped");
    admin
        .wait_until_for("bob's cancel", APP_WAIT, |c| {
            c.vyrds_game(LOBBY, stuck.clone())
                .is_ok_and(|s| s.is_some_and(|s| s.phase == VyrdsSeatPhase::Cancelled))
        })
        .await;
    eprintln!("app_peer: the stuck game is cancelled here too");
    publish(&out.join("resume-referee"), "resume");

    let next = invited(&admin, Some(&stuck)).await;
    admin
        .core
        .join_vyrds_game(LOBBY, next.clone())
        .check("join the next game");
    admin
        .wait_until_for("the referee's deal", APP_WAIT, |c| {
            c.vyrds_table(LOBBY, next.clone())
                .is_ok_and(|t| t.is_some_and(|t| t.own && !t.view.is_empty()))
        })
        .await;
    let first = admin
        .core
        .vyrds_game(LOBBY, stuck)
        .check("read the stuck game")
        .check("the stuck game");
    assert_eq!(first.phase, VyrdsSeatPhase::Cancelled, "it stays cancelled");
    eprintln!("app_peer: the referee dealt the next game");
    publish(&out.join("done"), "done");

    // Stay connected until the script stops us.
    tokio::time::sleep(APP_WAIT).await;
}
