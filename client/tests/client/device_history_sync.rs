//! device-history-sync: peer-to-peer, E2EE history backfill to a freshly linked
//! device, end to end against the real server (change `device-history-sync`). A
//! device of a user that joins a group with no earlier local history asks its own
//! online devices for a bounded window; a source device seals it to the joiner
//! and the server relays ciphertext only.

use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use crate::support::{Check, contains, database_bytes};
use client::{ChatId, Event, MessageBody};

/// Waits until any chat on `device` holds the text `text`.
async fn wait_text(device: &Device, text: &str) {
    let wanted = MessageBody::Text(text.to_owned());
    device
        .wait_until(&format!("the message {text:?}"), |c| {
            c.chats().is_ok_and(|chats| {
                chats.iter().any(|chat| {
                    c.history_in(chat.id, 500)
                        .is_ok_and(|h| h.iter().any(|m| m.body == wanted))
                })
            })
        })
        .await;
}

/// Whether `device` currently holds the text `text` in any chat.
fn has_text(device: &Device, text: &str) -> bool {
    let wanted = MessageBody::Text(text.to_owned());
    device.client.chats().is_ok_and(|chats| {
        chats.iter().any(|chat| {
            device
                .client
                .history_in(chat.id, 500)
                .is_ok_and(|h| h.iter().any(|m| m.body == wanted))
        })
    })
}

async fn wait_accepted(device: &Device, id: client::MessageId) {
    device
        .wait_until("the message accepted", |c| {
            c.message(id)
                .ok()
                .flatten()
                .is_some_and(|m| m.accepted_at.is_some())
        })
        .await;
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

/// The server's on-disk database file (same directory as the blob store).
fn server_database(server: &TestServer) -> std::path::PathBuf {
    server
        .blob_dir()
        .parent()
        .check("the server directory")
        .join("server.sqlite")
}

// device-history-sync: An online source device serves a bounded E2EE bundle.
// device-history-sync: A joining device requests history for groups it lacks.
// spec: device-history-sync/online-source-serves-a-bounded-bundle
// spec: device-history-sync/a-joining-device-requests-and-merges-history
#[tokio::test(flavor = "multi_thread")]
async fn a_linked_device_backfills_history_from_an_online_own_device() {
    let server = TestServer::start().await;
    let phone = device::admin_with_group(&server).await;

    // Build some lobby history on the phone before any second device exists.
    for i in 0..3 {
        let id = phone.client.send_text(&format!("before {i}")).check("send");
        wait_accepted(&phone, id).await;
    }

    // A second device links and joins the lobby at the current epoch, with no
    // earlier local history. It requests a backfill, which the phone serves.
    let jelly = linked(&phone).await;
    for i in 0..3 {
        wait_text(&jelly, &format!("before {i}")).await;
    }

    // The server never saw the plaintext: the backfilled text is not in its
    // database (the bundle is relayed as HPKE ciphertext and not retained).
    let db = database_bytes(&server_database(&server));
    for i in 0..3 {
        assert!(
            !contains(&db, format!("before {i}").as_bytes()),
            "the plaintext of 'before {i}' reached the server database"
        );
    }
}

// device-history-sync: A joining device requests history for groups it lacks,
// and the join never blocks on the backfill; it retries when a source reconnects.
// spec: device-history-sync/backfill-never-blocks-the-join
#[tokio::test(flavor = "multi_thread")]
async fn backfill_never_blocks_the_join_and_retries_when_a_source_reconnects() {
    let server = TestServer::start().await;
    let mut phone = device::admin_with_group(&server).await;
    for i in 0..2 {
        let id = phone.client.send_text(&format!("h{i}")).check("send");
        wait_accepted(&phone, id).await;
    }

    // Approve the link while the phone is online and wait until the add-commit
    // has landed (the phone sees the new device as a member), so the Welcome is
    // queued on the server. Then take the phone offline before the second device
    // starts, so no source can answer its history request.
    let mut second = Device::new().await;
    let request = second.client.link_request().await.check("link request");
    let approval = phone.client.approve_link(&request).await.check("approve");
    second
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    phone.wait_members(&[member(&phone), member(&second)]).await;
    phone.client.stop();
    server.wait_offline_recorded(&phone.device_id()).await;

    // The join completes from the queued Welcome and is not blocked on history.
    second.client.start().await.check("start");
    second
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    // The lobby is usable at once: a message the second device sends is accepted.
    let id = second.client.send_text("from the new device").check("send");
    wait_accepted(&second, id).await;
    // No source was online, so no earlier history has arrived yet.
    assert!(
        !has_text(&second, "h0"),
        "history arrived with no source online"
    );

    // The source comes back online. The joiner persisted a history floor, so
    // when it next connects it re-requests the backfill — even across a restart,
    // when the in-memory ephemeral keypair is gone — and the phone now serves it.
    phone.client.start().await.check("restart phone");
    phone.wait_connected().await;
    second.restart().await;
    second.wait_connected().await;
    for i in 0..2 {
        wait_text(&second, &format!("h{i}")).await;
    }
}

/// Waits until `device` holds `count` chat messages in the lobby.
async fn wait_lobby_count(device: &Device, count: usize) {
    device
        .wait_until(&format!("{count} lobby messages"), |c| {
            c.history_in(ChatId::MAIN, count + 100)
                .is_ok_and(|h| h.len() >= count)
        })
        .await;
}

// device-history-sync: An online source device serves a bounded E2EE bundle.
// A long history crosses both the chunk cap and the old recent-window cap; the
// new device still ends up with every message.
// spec: device-history-sync/online-source-serves-a-bounded-bundle
#[tokio::test(flavor = "multi_thread")]
async fn a_long_history_arrives_whole_in_several_chunks() {
    let server = TestServer::start().await;
    let phone = device::admin_with_group(&server).await;

    // More messages than the old 500-message window, and enough bytes for
    // several chunks: a few large texts on top of many short ones.
    let big = "x".repeat(40 * 1024);
    let mut last = None;
    for i in 0..8 {
        last = Some(
            phone
                .client
                .send_text(&format!("big {i} {big}"))
                .check("send"),
        );
    }
    for i in 0..520 {
        last = Some(phone.client.send_text(&format!("short {i}")).check("send"));
    }
    wait_accepted(&phone, last.check("a message was sent")).await;
    let total = phone
        .client
        .history_in(ChatId::MAIN, 2000)
        .check("history")
        .len();
    assert!(total >= 528, "the phone holds the whole history");

    let jelly = linked(&phone).await;
    wait_lobby_count(&jelly, total).await;
    let history = jelly.client.history_in(ChatId::MAIN, 2000).check("history");
    for i in [0, 259, 519] {
        let wanted = MessageBody::Text(format!("short {i}"));
        assert!(
            history.iter().any(|m| m.body == wanted),
            "'short {i}' is missing on the new device"
        );
    }
    assert!(
        history
            .iter()
            .any(|m| matches!(&m.body, MessageBody::Text(t) if t.starts_with("big 0 "))),
        "the oldest large message is missing on the new device"
    );
}

// device-history-sync: Backfilled history arrives as read as it was on the source.
// spec: device-history-sync/backfilled-history-arrives-as-read-as-it-was-on-the-source
#[tokio::test(flavor = "multi_thread")]
async fn backfilled_history_arrives_as_read_as_it_was_on_the_source() {
    let server = TestServer::start().await;
    let phone = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&phone, "alice").await;

    // Alice writes four messages; the phone reads them all.
    for i in 0..4 {
        let id = alice.client.send_text(&format!("read {i}")).check("send");
        wait_accepted(&alice, id).await;
    }
    wait_text(&phone, "read 3").await;
    phone.client.mark_chat_read(ChatId::MAIN).check("mark read");

    // Then two more the phone has not read.
    for i in 0..2 {
        let id = alice.client.send_text(&format!("unread {i}")).check("send");
        wait_accepted(&alice, id).await;
    }
    wait_text(&phone, "unread 1").await;
    let lobby_unread = |d: &Device| {
        d.client
            .chats()
            .check("chats")
            .into_iter()
            .find(|c| c.id == ChatId::MAIN)
            .check("the lobby")
            .unread
    };
    assert_eq!(lobby_unread(&phone), 2, "the phone has two unread");

    // The new device merges the backfill and shows the same two unread, not six.
    let jelly = linked(&phone).await;
    wait_text(&jelly, "unread 1").await;
    jelly
        .wait_until("the backfilled read mark", |c| {
            c.chats().is_ok_and(|chats| {
                chats
                    .iter()
                    .any(|chat| chat.id == ChatId::MAIN && chat.unread == 2)
            })
        })
        .await;
}

// device-history-sync: Backfilled game events join the game log.
// spec: device-history-sync/backfilled-game-events-join-the-game-log
#[tokio::test(flavor = "multi_thread")]
async fn a_game_started_before_the_device_linked_is_joinable_from_it() {
    let server = TestServer::start().await;
    let phone = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&phone, "alice").await;
    phone.wait_members(&[member(&phone), member(&alice)]).await;

    // Alice invites the phone's user to a lobby game before the new device exists.
    let game_id = alice
        .client
        .start_game(ChatId::MAIN, 2, 2, &[phone.user()], 0, 0)
        .check("start game");
    phone
        .wait_until("the game reached the phone", |c| {
            c.game_state(ChatId::MAIN, game_id).ok().flatten().is_some()
        })
        .await;

    // The new device backfills the lobby, game events included: it shows the
    // game's board and the user can join it from there.
    let jelly = linked(&phone).await;
    jelly
        .wait_until("the backfilled game can be joined", |c| {
            c.game_state(ChatId::MAIN, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.you_can_join)
        })
        .await;
    jelly
        .client
        .join_game(ChatId::MAIN, game_id)
        .check("join from the new device");

    // Alice's game goes on: it is active for her.
    alice
        .wait_until("the game is active", |c| {
            c.game_state(ChatId::MAIN, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.active)
        })
        .await;
}

/// The texts `device` holds in the channel `name`, oldest first (empty while
/// it does not list that channel).
fn channel_texts(c: &client::Client, name: &str) -> Vec<String> {
    let Some(channel) = c
        .channels()
        .ok()
        .and_then(|list| list.into_iter().find(|ch| ch.name == name))
    else {
        return Vec::new();
    };
    c.history_in(channel.id, 100)
        .map(|h| {
            h.into_iter()
                .filter_map(|m| match m.body {
                    MessageBody::Text(text) => Some(text),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The unread count of the channel `name` on `c`, if listed.
fn channel_unread(c: &client::Client, name: &str) -> Option<u32> {
    c.channels()
        .ok()
        .and_then(|list| list.into_iter().find(|ch| ch.name == name))
        .map(|ch| ch.unread)
}

// device-history-sync: Channel posts travel in the channels group's backfill.
// spec: device-history-sync/channel-posts-travel-in-the-channels-group-backfill
#[tokio::test(flavor = "multi_thread")]
async fn a_linked_device_backfills_channel_posts_under_their_channels() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    admin.wait_members(&[member(&admin), member(&alice)]).await;

    let games = admin.client.create_channel("games").await.check("games");
    let books = admin.client.create_channel("books").await.check("books");
    for name in ["games", "books"] {
        alice
            .wait_until("the channel", |c| {
                c.channels()
                    .is_ok_and(|list| list.iter().any(|ch| ch.name == name))
            })
            .await;
    }
    let alice_games = alice
        .client
        .channels()
        .check("channels")
        .into_iter()
        .find(|ch| ch.name == "games")
        .check("games on alice")
        .id;
    alice.client.join_channel(alice_games).await.check("join");

    // Posts in both channels; Alice's phone reads #games, then one more comes.
    for (chat, text) in [(games, "g1"), (games, "g2"), (books, "b1")] {
        let id = admin
            .client
            .send_message_in(chat, text, &[], None)
            .check("post");
        wait_accepted(&admin, id).await;
    }
    alice
        .wait_until("the posts on the phone", |c| {
            channel_texts(c, "games").len() == 2 && channel_texts(c, "books").len() == 1
        })
        .await;
    alice.client.mark_chat_read(alice_games).check("read");
    let id = admin
        .client
        .send_message_in(games, "g3", &[], None)
        .check("post");
    wait_accepted(&admin, id).await;
    alice
        .wait_until("g3 on the phone", |c| channel_texts(c, "games").len() == 3)
        .await;

    // The tablet gets every post under its channel, and #games is unread only
    // from where the phone left it; unjoined #books never counts.
    let tablet = linked(&alice).await;
    tablet
        .wait_until("the channel posts on the tablet", |c| {
            channel_texts(c, "games") == ["g1", "g2", "g3"]
                && channel_texts(c, "books") == ["b1"]
                && channel_unread(c, "games") == Some(1)
        })
        .await;
    assert_eq!(channel_unread(&tablet.client, "books"), Some(0));
    let lobby = tablet.client.history_in(ChatId::MAIN, 100).check("lobby");
    assert!(
        lobby
            .iter()
            .all(|m| m.body != MessageBody::Text("g1".into())),
        "a channel post landed in the lobby"
    );
}

// spec: device-history-sync/profiles-reach-a-new-device-from-its-own
#[tokio::test(flavor = "multi_thread")]
async fn a_linked_device_learns_names_and_pets_from_its_own_device() {
    use client::MemberPet;
    use client::pet::{PetBand, PetSpecies};

    let server = TestServer::start().await;
    let phone = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&phone, "alice").await;
    alice.client.set_profile(Some("Ali"), None).check("name");
    alice
        .client
        .pick_pet(PetSpecies::Canary, "Tweety")
        .check("pick");
    alice.client.set_pet_sharing(true).check("share");
    let shared = |c: &client::Client| {
        c.profile(&device::user("alice")).is_ok_and(|p| {
            p.display_name.as_deref() == Some("Ali")
                && matches!(
                    p.pet,
                    Some(MemberPet {
                        species: PetSpecies::Canary,
                        band: Some(PetBand::Healthy),
                        ..
                    })
                )
        })
    };
    phone
        .wait_until("Alice's name and canary on the phone", shared)
        .await;

    // Alice is offline, so her devices cannot re-send her profile to the new
    // device: it learns it from the phone's lobby backfill.
    alice.client.stop();
    let laptop = linked(&phone).await;
    laptop
        .wait_until("Alice's name and canary on the laptop", shared)
        .await;
}
