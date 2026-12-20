//! Game pushes and hidden game groups through the bridge: opening a push with
//! no core open, the setting, the offered referee and the update gate.

use crate::support::Check;
use crate::support::device::{self, user};
use crate::support::server::TestServer;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bridge::api::core::open_game_push;
use bridge::api::types::{AccountClassView, GamePushSetting};

// spec: game-push/android-opens-a-game-push-without-catching-up
//
// The headless entry opens a push with no core and no server: a push that is
// not base64url, or sealed to a key this device does not hold, gives `None`
// and the app shows "Game update".
#[test]
fn a_game_push_opens_without_a_core_or_falls_back() {
    assert_eq!(open_game_push("not base64!".into(), "x".into()), None);

    let (kid, key) = push_open::new_key().check("new key");
    let body = push_open::pb::GamePushBody {
        kind: push_open::pb::GamePushKind::YourTurn as i32,
        group_id: vec![1; 16],
        room_name: "Room".into(),
        game_id: vec![2; 16],
        sent_at: None,
    };
    let ciphertext = push_open::seal(&key, &kid, &body).check("seal");
    assert_eq!(
        open_game_push(
            URL_SAFE_NO_PAD.encode(kid),
            URL_SAFE_NO_PAD.encode(ciphertext)
        ),
        None,
        "a key this device does not hold opens nothing",
    );
}

// spec: game-push/each-user-chooses-every-move-or-my-turn
// spec: service-accounts/the-server-offers-one-referee-to-its-clients
// spec: hidden-game-groups/hidden-game-groups-need-every-members-app
#[tokio::test(flavor = "multi_thread")]
async fn the_setting_the_referee_and_the_gate_through_the_bridge() {
    let server = TestServer::start().await;
    let alice = device::admin_with_group(&server).await;
    let _bob = device::member_of_group(&alice, "bob").await;
    let lobby = 0;

    assert_eq!(
        alice.core.game_push_setting().check("setting"),
        GamePushSetting::MyTurn,
        "my turn until the user picks",
    );
    alice
        .core
        .set_game_push_setting(GamePushSetting::EveryMove)
        .check("set");
    assert_eq!(
        alice.core.game_push_setting().check("setting"),
        GamePushSetting::EveryMove,
    );

    assert_eq!(
        alice.core.offered_referee().check("offered"),
        None,
        "a server with no [game] referee offers none",
    );
    assert_eq!(alice.core.game_referee(lobby).check("referee"), None);
    assert_eq!(
        alice.core.account_class(user("bob")).check("class"),
        AccountClassView::User,
    );
    assert_eq!(alice.core.game_group_parent(lobby).check("parent"), None);
    assert!(!alice.core.game_setting_up(lobby).check("setting up"));
    assert_eq!(
        alice
            .core
            .chat_for_group_id(vec![0; 16])
            .check("unknown group"),
        None,
    );
    alice
        .wait_until("every member's app lists 0xF0A9", |core| {
            core.hidden_game_gate_open(lobby).unwrap_or(false)
        })
        .await;
}
