//! Game pushes through the bridge (change `referee-game-push`): opening a push
//! with no core open, the setting, and naming a referee.

use crate::support::Check;
use crate::support::device::{self, user};
use crate::support::server::TestServer;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bridge::api::core::open_game_push;
use bridge::api::types::{CoreEvent, GamePushSetting};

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
// spec: game-push/a-group-admin-names-the-referee
#[tokio::test(flavor = "multi_thread")]
async fn the_setting_and_the_referee_through_the_bridge() {
    let server = TestServer::start().await;
    let mut alice = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&alice, "bob").await;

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

    let group = alice
        .core
        .create_game_group(Some("Room".into()))
        .await
        .check("game group");
    alice
        .wait_event("the game group", |e| matches!(e, CoreEvent::ChatsChanged))
        .await;
    alice
        .core
        .add_to_group(group, user("bob"))
        .await
        .check("add bob");
    assert_eq!(alice.core.group_referee(group).check("referee"), None);
    alice
        .core
        .set_group_referee(group, Some(user("bob")))
        .check("name the referee");
    assert_eq!(
        alice.core.group_referee(group).check("referee"),
        Some(user("bob")),
    );
    let group_id = alice
        .core
        .chat_for_group_id(vec![0; 16])
        .check("unknown group");
    assert_eq!(group_id, None);
    bob.wait_until("bob sees the referee", |core| {
        core.chats().is_ok_and(|chats| {
            chats
                .iter()
                .any(|c| core.group_referee(c.chat_id).ok().flatten() == Some(user("bob")))
        })
    })
    .await;
    assert!(
        alice.core.game_push_gate_open(group).check("gate"),
        "every member runs this build",
    );
}
