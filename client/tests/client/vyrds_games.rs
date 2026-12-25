//! vyrds-games: the seats of a Vyrds game and the device key end to end: two
//! servers joined by a federation link, the chat server listing the kinds its
//! referee plays, two players and the connected referee account (change
//! `vyrds-games`).

use crate::referee::players_on_a_server_playing;
use crate::support::Check;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;
use client::games::content::{GameAction, GameKind};
use client::messaging::{self, Decoded};
use client::store::Store;
use client::{ChatId, ClientError, Event, GameSwitch, MessageBody};
use protocol::vyrds_games::SeatPhase;

const BOTH_GAMES: &[&str] = &["pipopipette", "vyrds"];

async fn wait_vyrds_offered(device: &Device) {
    device
        .wait_until("the server lists Vyrds", |c| {
            c.game_offered(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;
}

async fn wait_outbox_empty(device: &Device) {
    device
        .wait_until("the outbox is empty", |c| {
            c.has_unsent().is_ok_and(|unsent| !unsent)
        })
        .await;
}

/// The `server_seq` of each accepted own message of `device` in `chat` whose
/// body `pick` takes, read from a second handle on its database.
fn own_seqs(device: &Device, chat: ChatId, pick: impl Fn(&Decoded) -> bool) -> Vec<u64> {
    Store::open(&device.data_dir().join(client::DATABASE_FILE), &device.keys)
        .check("open the device's store")
        .history_page_in(chat.0, 0, usize::MAX)
        .check("rows")
        .into_iter()
        .filter(|row| row.outgoing && pick(&messaging::decode(&row.content).body))
        .filter_map(|row| row.server_seq)
        .collect()
}

fn is_device_key(body: &Decoded) -> bool {
    matches!(body, Decoded::VyrdsDeviceKey(_))
}

fn is_vyrds(action: GameAction) -> impl Fn(&Decoded) -> bool {
    move |body| {
        matches!(body, Decoded::GameEvent(event)
            if event.kind == GameKind::Vyrds && event.action == action)
    }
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

/// The hidden game group of `parent` on `device`, once it joined it.
async fn game_group_of(device: &Device, parent: ChatId) -> ChatId {
    let find = |c: &client::Client| {
        c.game_group_chats().ok().and_then(|chats| {
            chats
                .into_iter()
                .find(|chat| c.game_group_parent(*chat).ok().flatten() == Some(parent))
        })
    };
    device
        .wait_until("the chat's hidden game group", |c| find(c).is_some())
        .await;
    find(&device.client).expect("the hidden game group")
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
// spec: vyrds-games/a-device-announces-its-vyrds-key
// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[tokio::test(flavor = "multi_thread")]
async fn a_vyrds_game_fills_its_seats_and_each_device_posts_its_key() {
    let (_chat, _game, akira, bob, _referee) = players_on_a_server_playing(BOTH_GAMES).await;
    for device in [&akira, &bob] {
        wait_vyrds_offered(device).await;
        assert!(
            device
                .client
                .game_offered(GameSwitch::Pipopipette)
                .check("Pipopipette"),
        );
    }
    let tablet = linked(&bob).await;
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");
    for device in [&akira, &bob] {
        device
            .client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    tablet
        .wait_until("bob's tablet adopts Vyrds as on", |c| {
            c.plays(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;

    let game_id = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    bob.wait_until("the invite reaches bob", |c| {
        c.vyrds_game(bob_dm, game_id)
            .ok()
            .flatten()
            .is_some_and(|seats| seats.you_can_join)
    })
    .await;
    assert!(
        bob.client
            .game_state(bob_dm, game_id)
            .check("state")
            .is_none(),
        "a Vyrds start defines no Pipopipette game",
    );
    assert!(
        !bob.client
            .games_in_chat(bob_dm)
            .check("games")
            .contains(&game_id),
    );

    bob.client.join_vyrds_game(bob_dm, game_id).check("join");
    let order = vec![akira.user(), bob.user()];
    for (device, chat) in [(&akira, akira_dm), (&bob, bob_dm)] {
        device
            .wait_until("the game is active", |c| {
                c.vyrds_game(chat, game_id)
                    .ok()
                    .flatten()
                    .is_some_and(|seats| {
                        seats.phase == SeatPhase::Active
                            && seats.order == order
                            && seats.you_are_player
                    })
            })
            .await;
    }
    assert!(
        matches!(
            bob.client.decline_vyrds_game(bob_dm, game_id),
            Err(ClientError::InvalidGame(_))
        ),
        "after activation a resignation is a sealed move",
    );
    for device in [&akira, &bob] {
        assert!(
            device.events().iter().all(|event| !matches!(
                event,
                Event::Message(message) if matches!(message.body, MessageBody::Game { .. })
            )),
            "a Vyrds seat event is no Pipopipette card",
        );
    }

    // Bob's phone was in the game group when he joined: its key went first.
    wait_outbox_empty(&bob).await;
    let bob_group = game_group_of(&bob, bob_dm).await;
    let keys = own_seqs(&bob, bob_group, is_device_key);
    let joins = own_seqs(&bob, bob_dm, is_vyrds(GameAction::Join));
    assert_eq!(keys.len(), 1, "one key");
    assert_eq!(joins.len(), 1, "one join");
    assert!(keys[0] < joins[0], "the key goes before the join");

    // Bob's tablet saw his phone's join: it posts its own key.
    let tablet_dm = tablet
        .client
        .open_dm(&akira.user())
        .await
        .check("the tablet's dm");
    let tablet_group = game_group_of(&tablet, tablet_dm).await;
    tablet
        .wait_until("the tablet's key is posted", |_| {
            own_seqs(&tablet, tablet_group, is_device_key).len() == 1
        })
        .await;
    assert!(
        own_seqs(&tablet, tablet_dm, is_vyrds(GameAction::Join)).is_empty(),
        "the tablet sends no second join",
    );

    // Akira's chat had no game group when she started: her key follows it.
    let akira_group = game_group_of(&akira, akira_dm).await;
    akira
        .wait_until("akira's key is posted", |_| {
            own_seqs(&akira, akira_group, is_device_key).len() == 1
        })
        .await;
    wait_outbox_empty(&akira).await;
    assert_eq!(own_seqs(&akira, akira_group, is_device_key).len(), 1);
}

// spec: vyrds-games/only-vyrds-players-are-offered-and-invited
#[tokio::test(flavor = "multi_thread")]
async fn an_invitee_with_vyrds_off_declines_once_and_cannot_start() {
    let (_chat, _game, akira, bob, _referee) = players_on_a_server_playing(BOTH_GAMES).await;
    wait_vyrds_offered(&akira).await;
    wait_vyrds_offered(&bob).await;
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");
    akira
        .client
        .set_game_on(GameSwitch::Vyrds, true)
        .check("akira turns Vyrds on");
    assert!(
        matches!(
            bob.client.start_vyrds_game(bob_dm, &[akira.user()]),
            Err(ClientError::GamesOff)
        ),
        "Bob never turned Vyrds on",
    );

    // Akira's device names Bob anyway, as an older picker would.
    let game_id = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    akira
        .wait_until("bob's device declined", |c| {
            c.vyrds_game(akira_dm, game_id)
                .ok()
                .flatten()
                .is_some_and(|seats| {
                    seats.phase == SeatPhase::Cancelled && seats.declined == vec![bob.user()]
                })
        })
        .await;
    wait_outbox_empty(&bob).await;
    assert_eq!(
        own_seqs(&bob, bob_dm, is_vyrds(GameAction::Resign)).len(),
        1,
        "one resign",
    );
    let bob_group = game_group_of(&bob, bob_dm).await;
    assert!(
        own_seqs(&bob, bob_group, is_device_key).is_empty(),
        "no key from a device whose user does not play Vyrds",
    );
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[tokio::test(flavor = "multi_thread")]
async fn a_referee_that_lists_no_kinds_plays_pipopipette_alone() {
    let (_chat, _game, akira, bob, _referee) = players_on_a_server_playing(&[]).await;
    assert!(
        akira
            .client
            .game_offered(GameSwitch::Pipopipette)
            .check("Pipopipette"),
    );
    assert!(!akira.client.game_offered(GameSwitch::Vyrds).check("Vyrds"));
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    akira
        .client
        .set_game_on(GameSwitch::Vyrds, true)
        .check("the setting itself is the user's");
    assert!(matches!(
        akira.client.start_vyrds_game(akira_dm, &[bob.user()]),
        Err(ClientError::InvalidGame(_))
    ));
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[tokio::test(flavor = "multi_thread")]
async fn a_server_with_no_referee_offers_no_game() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    assert!(
        !admin
            .client
            .game_offered(GameSwitch::Pipopipette)
            .check("Pipopipette"),
    );
    assert!(!admin.client.game_offered(GameSwitch::Vyrds).check("Vyrds"));
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[tokio::test(flavor = "multi_thread")]
async fn logout_deletes_the_device_key() {
    use client::keystore::{KeyName, KeyStore};
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    client::vyrds::device_key::device_key(&bob.keys).check("made on first use");
    assert!(
        bob.keys
            .get(KeyName::VyrdsDeviceKey)
            .check("key store")
            .is_some(),
    );

    bob.client.logout().await.check("logout");
    assert!(
        bob.keys
            .get(KeyName::VyrdsDeviceKey)
            .check("key store")
            .is_none(),
        "logout deletes the private key",
    );
}
