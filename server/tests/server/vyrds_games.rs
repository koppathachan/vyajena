//! vyrds-games on the chat server (change `vyrds-games`): the `[game] kinds`
//! setting and the game kinds `Devices.GetSelf` lists.

use server::runtime::Config;

use crate::support::harness::{TestServer, authed};
use crate::support::{Check, bootstrap_admin, config_text, pb};

const REFEREE: &str = "referee = \"referee@game\"\n";

fn config(extra: &str) -> Result<Config, server::runtime::ConfigError> {
    Config::from_toml(
        &format!("{}\n{extra}\n", config_text()),
        std::path::Path::new("/tmp"),
    )
}

async fn listed_kinds(extra: &str) -> pb::GetSelfResponse {
    let server = TestServer::start_with_config(extra).await;
    let conn = server.connect().await;
    let (_, admin) = bootstrap_admin(&server, &conn).await;
    conn.devices()
        .get_self(authed(admin.token(), pb::GetSelfRequest {}))
        .await
        .check("GetSelf")
        .into_inner()
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[test]
fn the_config_names_the_games_the_referee_plays() {
    let both = config(&format!(
        "[game]\n{REFEREE}kinds = [\"pipopipette\", \"vyrds\"]\n"
    ))
    .check("both games");
    assert_eq!(
        both.game.kinds,
        vec![
            pb::GameKind::DotsAndBoxes as u32,
            pb::GameKind::Vyrds as u32
        ]
    );

    let absent = config(&format!("[game]\n{REFEREE}")).check("no kinds");
    assert!(absent.game.kinds.is_empty());
    let empty = config(&format!("[game]\n{REFEREE}kinds = []\n")).check("empty kinds");
    assert!(empty.game.kinds.is_empty());
    let none = config("").check("no game section");
    assert!(none.game.kinds.is_empty());
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[test]
fn a_kind_the_server_does_not_know_refuses_to_start() {
    let chess = config(&format!("[game]\n{REFEREE}kinds = [\"chess\"]\n")).err();
    let chess = chess.check("an unknown kind");
    assert_eq!(chess.field(), Some("game.kinds"));
    assert!(chess.to_string().contains("chess"));

    let number = config(&format!("[game]\n{REFEREE}kinds = [2]\n")).err();
    assert_eq!(number.check("a number").field(), Some("game.kinds"));
    let text = config(&format!("[game]\n{REFEREE}kinds = \"vyrds\"\n")).err();
    assert_eq!(text.check("not an array").field(), Some("game.kinds"));
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[test]
fn kinds_without_a_referee_refuses_to_start() {
    let no_referee = config("[game]\nkinds = [\"vyrds\"]\n").err();
    assert_eq!(no_referee.check("no referee").field(), Some("game.kinds"));
    let empty = config("[game]\nkinds = []\n").err();
    assert_eq!(empty.check("empty, no referee").field(), Some("game.kinds"));
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[tokio::test]
async fn get_self_lists_the_games_the_referee_plays() {
    let me = listed_kinds(&format!(
        "[game]\n{REFEREE}kinds = [\"pipopipette\", \"vyrds\"]\n"
    ))
    .await;
    assert_eq!(
        me.referee_game_kinds,
        vec![
            pb::GameKind::DotsAndBoxes as u32,
            pb::GameKind::Vyrds as u32
        ]
    );
    assert_eq!(
        me.referee.map(|referee| referee.username),
        Some("referee".to_owned())
    );
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[tokio::test]
async fn a_server_without_kinds_lists_none() {
    let offered = listed_kinds(&format!("[game]\n{REFEREE}")).await;
    assert!(offered.referee.is_some());
    assert!(offered.referee_game_kinds.is_empty());

    let plain = listed_kinds("").await;
    assert!(plain.referee.is_none());
    assert!(plain.referee_game_kinds.is_empty());
}
