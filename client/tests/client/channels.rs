//! Channels end to end against the real server (change `channels`): the one
//! hidden channels group everyone is in, the admin's directory, reading without
//! joining, joining by posting, leaving, and archiving.
//!
//! Cast: the admin (`akira`), Alice and Bob, all in the lobby.

use crate::support::Check;
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use client::games::{GameOutcome, GameView};
use client::{
    Channel, ChatId, ChatKind, ClientError, Event, GameSetup, Mention, MentionTarget, MessageBody,
    MessageId, MuteTarget, PushPlatform, PushToken, SendStatus,
};

async fn lobby(server: &TestServer) -> (Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for device in [&admin, &alice, &bob] {
        device.wait_members(&everyone).await;
    }
    (admin, alice, bob)
}

fn channel_named(device: &Device, name: &str) -> Option<Channel> {
    device
        .client
        .channels()
        .check("channels")
        .into_iter()
        .find(|c| c.name == name)
}

/// Waits until `device` lists the channel `name` and returns it.
async fn wait_channel(device: &Device, name: &str) -> Channel {
    device
        .wait_until("the channel", |c| {
            c.channels()
                .is_ok_and(|list| list.iter().any(|ch| ch.name == name))
        })
        .await;
    channel_named(device, name).check("the channel")
}

fn in_chat_list(device: &Device, chat: ChatId) -> bool {
    device
        .client
        .chats()
        .check("chats")
        .iter()
        .any(|c| c.id == chat)
}

async fn wait_text(device: &mut Device, text: &str) -> client::Message {
    let wanted = MessageBody::Text(text.to_owned());
    match device
        .wait_event(
            &format!("the message {text:?}"),
            |e| matches!(e, Event::Message(m) if m.body == wanted),
        )
        .await
    {
        Event::Message(message) => message,
        _ => unreachable!(),
    }
}

async fn wait_accepted(device: &mut Device, id: MessageId) {
    device
        .wait_event(
            "the message accepted",
            |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
        )
        .await;
}

// spec: channels/the-channels-group
// spec: channels/everyone-is-in-the-channels-group
// spec: channels/admin-creates-a-channel
// spec: channels/the-channel-directory
// spec: channels/joined-channels-in-the-chat-list
// spec: channels/the-lobby-is-the-first-channel
#[tokio::test(flavor = "multi_thread")]
async fn the_admin_creates_a_channel_and_everyone_can_see_it() {
    let server = TestServer::start().await;
    let (admin, alice, bob) = lobby(&server).await;
    assert!(admin.client.channels_available());

    let chat = admin
        .client
        .create_channel("music")
        .await
        .check("create the channel");
    assert!(chat.0 < 0);
    let mine = channel_named(&admin, "music").check("the admin's channel");
    assert!(mine.joined, "the creator joins it");
    let chats = admin.client.chats().check("chats");
    assert_eq!(chats[0].kind, ChatKind::Lobby);
    assert!(chats.iter().any(|c| c.id == chat
        && c.kind
            == ChatKind::Channel {
                name: Some("music".into()),
                archived: false
            }));

    // Every member is added to the channels group with no action and learns
    // the directory; the channel starts unjoined and stays out of the list.
    for device in [&alice, &bob] {
        let channel = wait_channel(device, "music").await;
        assert!(!channel.joined);
        assert!(!in_chat_list(device, channel.id));
        assert!(
            device
                .client
                .chats()
                .check("chats")
                .iter()
                .all(|c| !matches!(c.kind, ChatKind::Group { .. })),
            "the channels group is hidden"
        );
    }

    // A member added later learns the directory too.
    let carol = device::member_of_group(&admin, "carol").await;
    wait_channel(&carol, "music").await;
}

// spec: channels/the-channel-directory
#[tokio::test(flavor = "multi_thread")]
async fn a_device_another_member_adds_learns_the_directory_from_the_admin() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    admin.wait_members(&[member(&admin), member(&alice)]).await;
    admin
        .client
        .create_channel("music")
        .await
        .check("create the channel");
    wait_channel(&alice, "music").await;

    // With the admin away, Alice's phone adds her new tablet to the lobby and
    // to the channels group; the admin merges that commit when it is back.
    admin.client.stop();
    server.wait_offline_recorded(&admin.device_id()).await;
    let mut tablet = Device::new().await;
    let request = tablet.client.link_request().await.check("link request");
    let approval = alice.client.approve_link(&request).await.check("approve");
    tablet
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    tablet.client.start().await.check("start");
    tablet
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    let device = tablet.device_id().to_vec();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        let id = device.clone();
        let added: bool = server
            .query(move |conn| {
                conn.query_row(
                    "SELECT EXISTS (SELECT 1 FROM mls_members m
                     JOIN mls_groups g ON g.group_id = m.group_id
                     WHERE g.kind = 'channels' AND m.device_id = ?1)",
                    [id],
                    |row| row.get(0),
                )
            })
            .await;
        if added {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "Alice's phone never added the tablet to the channels group"
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(channel_named(&tablet, "music").is_none());
    admin.client.start().await.check("restart the admin");
    wait_channel(&tablet, "music").await;
}

// spec: channels/admin-creates-a-channel
#[tokio::test(flavor = "multi_thread")]
async fn only_the_admin_creates_valid_channels() {
    let server = TestServer::start().await;
    let (admin, alice, _bob) = lobby(&server).await;
    let refused = alice.client.create_channel("music").await;
    assert!(matches!(refused, Err(ClientError::NotAdmin)), "{refused:?}");
    for bad in ["", "Music", "lobby", "has space", &"a".repeat(33)] {
        let refused = admin.client.create_channel(bad).await;
        assert!(
            matches!(refused, Err(ClientError::InvalidChannelName)),
            "{bad:?}: {refused:?}"
        );
    }
    admin.client.create_channel("music").await.check("create");
    let again = admin.client.create_channel("music").await;
    assert!(
        matches!(again, Err(ClientError::ChannelExists)),
        "{again:?}"
    );
}

// spec: channels/a-new-channel-is-announced-in-lobby
#[tokio::test(flavor = "multi_thread")]
async fn a_new_channel_is_announced_in_the_lobby_and_wakes_who_did_not_mute_it() {
    const ANNOUNCEMENT: &str = "New channel #music";
    let server = TestServer::start().await;
    let (admin, mut alice, bob) = lobby(&server).await;
    for (device, token) in [(&alice, "alice-token"), (&bob, "bob-token")] {
        device
            .client
            .set_push_token(Some(PushToken {
                platform: PushPlatform::Fcm,
                token: token.into(),
            }))
            .await
            .check("token");
    }
    alice
        .client
        .set_mute_pref(MuteTarget::Conversation(ChatId::MAIN), true)
        .await
        .check("mute the lobby");
    for device in [&alice, &bob] {
        device.client.stop();
        server.wait_offline_recorded(&device.device_id()).await;
    }

    admin.client.create_channel("music").await.check("create");
    let again = admin.client.create_channel("music").await;
    assert!(
        matches!(again, Err(ClientError::ChannelExists)),
        "{again:?}"
    );

    let bob_id = bob.device_id();
    let deadline = tokio::time::Instant::now() + crate::support::server::WAIT;
    while server.pushes.count(&bob_id) == 0 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "no wake ping for Bob"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    alice.client.start().await.check("start alice");
    let message = wait_text(&mut alice, ANNOUNCEMENT).await;
    assert_eq!(message.chat, ChatId::MAIN);
    assert_eq!(message.sender, admin.user());
    assert!(!message.mentions_me);
    let music = wait_channel(&alice, "music").await;
    assert_eq!(
        message.mentions,
        [Mention {
            target: MentionTarget::Channel(music.channel_id),
            start: 12,
            len: 6,
        }]
    );
    assert_eq!(server.pushes.count(&alice.device_id()), 0, "she muted it");
    let announcements = admin
        .client
        .history(50)
        .check("history")
        .into_iter()
        .filter(|m| m.body == MessageBody::Text(ANNOUNCEMENT.to_owned()))
        .count();
    assert_eq!(announcements, 1, "the refused create announced nothing");
}

// spec: channels/browse-and-read-without-joining
// spec: channels/channel-posts-carry-the-channel-id
// spec: channels/unjoined-channels-never-count
// spec: channels/posting-joins-you
// spec: channels/join-and-leave-a-channel
#[tokio::test(flavor = "multi_thread")]
async fn read_without_joining_post_to_join_then_leave() {
    let server = TestServer::start().await;
    let (mut admin, mut alice, bob) = lobby(&server).await;
    let admin_chat = admin.client.create_channel("music").await.check("create");
    let alice_chat = wait_channel(&alice, "music").await.id;
    wait_channel(&bob, "music").await;

    // Alice reads the post without joining; it never counts.
    let id = admin
        .client
        .send_message_in(admin_chat, "new album out", &[], None)
        .check("post");
    wait_accepted(&mut admin, id).await;
    let got = wait_text(&mut alice, "new album out").await;
    assert_eq!(got.chat, alice_chat);
    assert_eq!(
        alice
            .client
            .history_in(alice_chat, 10)
            .check("history")
            .len(),
        1
    );
    assert_eq!(channel_named(&alice, "music").check("channel").unread, 0);
    assert!(!in_chat_list(&alice, alice_chat));
    assert!(
        alice
            .client
            .chats()
            .check("chats")
            .iter()
            .filter(|c| c.id != ChatId::MAIN)
            .all(|c| c.unread == 0),
        "only the lobby's announcement counts"
    );

    // Posting joins her.
    let id = alice
        .client
        .send_message_in(alice_chat, "love it", &[], None)
        .check("reply");
    wait_accepted(&mut alice, id).await;
    alice
        .wait_until("joined by posting", |c| {
            c.channels()
                .is_ok_and(|l| l.iter().any(|ch| ch.name == "music" && ch.joined))
        })
        .await;
    assert!(in_chat_list(&alice, alice_chat));
    let got = wait_text(&mut admin, "love it").await;
    assert_eq!(got.chat, admin_chat);

    // Leaving takes it out of the list; it stays readable.
    alice.client.leave_channel(alice_chat).await.check("leave");
    assert!(!in_chat_list(&alice, alice_chat));
    assert!(!channel_named(&alice, "music").check("channel").joined);
    assert_eq!(
        alice
            .client
            .history_in(alice_chat, 10)
            .check("history")
            .len(),
        2
    );
    alice.client.join_channel(alice_chat).await.check("join");
    assert!(in_chat_list(&alice, alice_chat));

    // A channel has no mute of its own: leaving silences it.
    let muted = alice
        .client
        .set_mute_pref(MuteTarget::Conversation(alice_chat), true)
        .await;
    assert!(matches!(muted, Err(ClientError::NoSuchChat)), "{muted:?}");
}

// spec: channels/admin-archives-a-channel
#[tokio::test(flavor = "multi_thread")]
async fn the_admin_archives_a_channel() {
    let server = TestServer::start().await;
    let (admin, alice, bob) = lobby(&server).await;
    let admin_chat = admin.client.create_channel("music").await.check("create");
    let alice_chat = wait_channel(&alice, "music").await.id;
    wait_channel(&bob, "music").await;
    alice.client.join_channel(alice_chat).await.check("join");

    let refused = alice.client.archive_channel(alice_chat).await;
    assert!(matches!(refused, Err(ClientError::NotAdmin)), "{refused:?}");
    admin
        .client
        .archive_channel(admin_chat)
        .await
        .check("archive");

    // Alice joined: she keeps it, read-only. Bob did not: it is gone for him.
    alice
        .wait_until("archived", |c| {
            c.channels()
                .is_ok_and(|l| l.iter().any(|ch| ch.name == "music" && ch.archived))
        })
        .await;
    let sent = alice
        .client
        .send_message_in(alice_chat, "hello?", &[], None);
    assert!(matches!(sent, Err(ClientError::ChatClosed)), "{sent:?}");
    bob.wait_until("gone from the list", |c| {
        c.channels().is_ok_and(|l| l.is_empty())
    })
    .await;
}

fn game(device: &Device, chat: ChatId, game_id: [u8; 16]) -> Option<GameView> {
    device
        .client
        .game_state(chat, game_id)
        .check("the game's state")
}

async fn wait_game(
    device: &Device,
    what: &str,
    chat: ChatId,
    game_id: [u8; 16],
    ready: impl Fn(&GameView) -> bool,
) {
    device
        .wait_until(what, |c| {
            c.game_state(chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|view| ready(&view))
        })
        .await;
}

// spec: channels/games-in-a-channel
// spec: channels/channel-games-have-open-seats-only
// spec: channels/playing-joins-the-channel
// spec: channels/leaving-a-channel-resigns-its-games
// spec: channels/archiving-a-channel-voids-its-unfinished-games
// spec: hidden-game-groups/games-in-a-chat-are-played-in-its-hidden-game-group
// spec: game-push/a-game-push-opens-its-game-group
#[tokio::test(flavor = "multi_thread")]
async fn a_game_in_a_channel_from_its_open_seat_to_the_archive() {
    let server = TestServer::start().await;
    let (admin, alice, bob) = lobby(&server).await;
    let admin_music = admin.client.create_channel("music").await.check("create");
    admin.client.create_channel("films").await.check("create");
    let alice_music = wait_channel(&alice, "music").await.id;
    let alice_films = wait_channel(&alice, "films").await.id;
    let bob_music = wait_channel(&bob, "music").await.id;

    let named = alice
        .client
        .start_game(alice_music, 2, 2, &[bob.user()], 0, 0);
    assert!(
        matches!(named, Err(ClientError::InvalidGame(_))),
        "nobody is invited by name in a channel: {named:?}"
    );

    // Alice is no admin: her device asks, the admin's creates the game group.
    let first = alice
        .client
        .start_game(alice_music, 2, 2, &[], 1, 0)
        .check("start in #music");
    assert!(
        in_chat_list(&alice, alice_music),
        "starting a game joins her"
    );
    wait_game(&bob, "the game in #music", bob_music, first, |v| {
        v.you_can_join
    })
    .await;
    assert!(
        !in_chat_list(&bob, bob_music),
        "watching a game joins nobody"
    );
    assert!(
        bob.client
            .chats()
            .check("chats")
            .iter()
            .filter(|c| c.id != ChatId::MAIN)
            .all(|c| c.unread == 0),
        "a game in an unjoined channel counts nowhere"
    );
    assert!(
        game(&alice, alice_films, first).is_none() && game(&alice, ChatId::MAIN, first).is_none(),
        "the game is in #music only"
    );

    bob.client
        .join_game(bob_music, first)
        .check("bob takes the seat");
    assert!(in_chat_list(&bob, bob_music), "taking a seat joins him");
    wait_game(&alice, "the game is on", alice_music, first, |v| v.active).await;
    wait_game(&bob, "the game is on", bob_music, first, |v| v.active).await;

    let game_group = bob
        .client
        .game_group_chats()
        .check("game groups")
        .into_iter()
        .next()
        .check("the channels' game group");
    assert_eq!(
        bob.client.game_group_chats().check("game groups").len(),
        1,
        "the channels share one"
    );
    let wire = bob.client.chat_group_id(game_group).check("its group id");
    assert_eq!(
        bob.client.chat_for_group_id(&wire).check("the push's chat"),
        Some(bob_music),
        "a game push opens the channel"
    );

    bob.client.leave_channel(bob_music).await.check("leave");
    assert!(!in_chat_list(&bob, bob_music));
    let alice_wins = Some(GameOutcome::Winner(alice.user()));
    wait_game(&alice, "bob resigned", alice_music, first, |v| v.finished).await;
    assert_eq!(
        game(&alice, alice_music, first).and_then(|v| v.outcome),
        alice_wins
    );
    assert!(!in_chat_list(&bob, bob_music), "resigning joins nobody");

    let second = alice
        .client
        .start_game(alice_music, 2, 2, &[], 1, 0)
        .check("start again");
    wait_game(&admin, "the second game", admin_music, second, |v| {
        v.you_can_join
    })
    .await;
    admin
        .client
        .join_game(admin_music, second)
        .check("the admin takes the seat");
    wait_game(&alice, "the second game is on", alice_music, second, |v| {
        v.active
    })
    .await;
    admin
        .client
        .archive_channel(admin_music)
        .await
        .check("archive");
    for (device, chat) in [(&alice, alice_music), (&admin, admin_music)] {
        wait_game(device, "the archive cancels it", chat, second, |v| {
            v.outcome == Some(GameOutcome::Void)
        })
        .await;
        assert_eq!(
            game(device, chat, first).and_then(|v| v.outcome),
            alice_wins.clone(),
            "a finished game keeps its result"
        );
        let refused = device.client.resign_game(chat, second);
        assert!(
            matches!(refused, Err(ClientError::ChatClosed)),
            "{refused:?}"
        );
    }
}

/// Puts a stopped device's database where an app that did not know the
/// channels' game group left it: the link ignored, the games filed under the
/// game group itself.
fn forget_channel_game_link(device: &Device) {
    let conn =
        rusqlite::Connection::open(device.data_dir().join(client::DATABASE_FILE)).check("open");
    conn.execute_batch(
        "CREATE TEMP TABLE linked AS
             SELECT d.chat_id AS chat FROM game_group_parent p
             JOIN dm_groups d ON d.group_id = p.group_id;
         UPDATE messages SET chat_id = (SELECT chat FROM linked)
             WHERE server_seq IN (SELECT server_seq FROM game_events);
         UPDATE game_events SET chat = (SELECT chat FROM linked);
         DELETE FROM hidden_games;
         DELETE FROM game_group_parent;",
    )
    .check("rewind");
}

// spec: hidden-game-groups/a-late-link-loses-no-game
#[tokio::test(flavor = "multi_thread")]
async fn an_updated_app_finds_the_channel_games_it_could_not_link() {
    let server = TestServer::start().await;
    let (admin, alice, mut bob) = lobby(&server).await;
    admin.client.create_channel("music").await.check("create");
    let alice_music = wait_channel(&alice, "music").await.id;
    let bob_music = wait_channel(&bob, "music").await.id;
    let first = alice
        .client
        .start_game(alice_music, 2, 2, &[], 1, 0)
        .check("start in #music");
    wait_game(&bob, "the game", bob_music, first, |v| v.you_can_join).await;

    bob.client.stop();
    forget_channel_game_link(&bob);
    assert!(game(&bob, bob_music, first).is_none(), "out of sight");
    bob.restart().await;

    wait_game(&bob, "the game after the update", bob_music, first, |v| {
        v.you_can_join
    })
    .await;
    bob.client
        .join_game(bob_music, first)
        .check("bob takes the seat");
    wait_game(&alice, "the game is on", alice_music, first, |v| v.active).await;
    let second = bob
        .client
        .start_game(bob_music, 2, 2, &[], 1, 0)
        .check("bob starts one");
    wait_game(&alice, "bob's game", alice_music, second, |v| {
        v.you_can_join
    })
    .await;
}

// spec: channels/archiving-a-channel-voids-its-unfinished-games
// spec: channels/leaving-a-channel-resigns-its-games
#[tokio::test(flavor = "multi_thread")]
async fn a_queued_channel_game_ends_with_the_channel() {
    // The offered referee is never reachable, so a start stays queued.
    let server = TestServer::start_with("[game]\nreferee = \"referee@game\"\n").await;
    let (admin, alice, _bob) = lobby(&server).await;
    let admin_music = admin.client.create_channel("music").await.check("create");
    admin.client.create_channel("films").await.check("create");
    let music = wait_channel(&alice, "music").await.id;
    let films = wait_channel(&alice, "films").await.id;
    let setup = |chat| alice.client.game_setup(chat).check("setup");

    alice
        .client
        .start_game(films, 2, 2, &[], 1, 0)
        .check("start in #films");
    alice.client.leave_channel(films).await.check("leave");
    assert!(
        !in_chat_list(&alice, films),
        "the queued start does not join her again"
    );

    alice
        .client
        .start_game(music, 2, 2, &[], 1, 0)
        .check("start in #music");
    assert_eq!(setup(music), GameSetup::SettingUp);
    admin
        .client
        .archive_channel(admin_music)
        .await
        .check("archive");
    alice
        .wait_until("the queued game is dropped", |c| {
            c.game_setup(music).is_ok_and(|s| s == GameSetup::None)
        })
        .await;
}

// spec: channels/admin-creates-a-channel
// spec: channels/the-channel-directory
#[tokio::test(flavor = "multi_thread")]
async fn an_archived_channels_name_is_used_again() {
    let server = TestServer::start().await;
    let (mut admin, mut alice, bob) = lobby(&server).await;
    let old = admin.client.create_channel("music").await.check("create");
    let alice_old = wait_channel(&alice, "music").await.id;
    alice.client.join_channel(alice_old).await.check("join");
    let id = admin
        .client
        .send_message_in(old, "old post", &[], None)
        .check("post");
    wait_accepted(&mut admin, id).await;
    wait_text(&mut alice, "old post").await;
    admin.client.archive_channel(old).await.check("archive");

    let new = admin
        .client
        .create_channel("music")
        .await
        .check("the archived name is free");
    assert_ne!(new, old);
    let again = admin.client.create_channel("music").await;
    assert!(
        matches!(again, Err(ClientError::ChannelExists)),
        "{again:?}"
    );

    // Alice, who joined the old one, has both; Bob only the new one.
    alice
        .wait_until("both channels", |c| {
            c.channels().is_ok_and(|l| {
                l.iter().any(|ch| ch.id == alice_old && ch.archived)
                    && l.iter().any(|ch| ch.name == "music" && !ch.archived)
            })
        })
        .await;
    let channels = alice.client.channels().check("channels");
    assert_eq!(channels.len(), 2);
    let fresh = channels
        .into_iter()
        .find(|c| !c.archived)
        .check("the new channel");
    assert_ne!(fresh.id, alice_old);
    assert!(!fresh.joined);
    bob.wait_until("only the new channel", |c| {
        c.channels()
            .is_ok_and(|l| l.len() == 1 && l.iter().all(|ch| !ch.archived))
    })
    .await;

    // The new one starts empty, and its posts stay out of the old one.
    let texts = |device: &Device, chat| {
        device
            .client
            .history_in(chat, 10)
            .check("history")
            .into_iter()
            .map(|m| m.body)
            .collect::<Vec<_>>()
    };
    assert!(texts(&alice, fresh.id).is_empty());
    let id = admin
        .client
        .send_message_in(new, "new post", &[], None)
        .check("post");
    wait_accepted(&mut admin, id).await;
    assert_eq!(wait_text(&mut alice, "new post").await.chat, fresh.id);
    let text = |t: &str| MessageBody::Text(t.to_owned());
    for (device, old, new) in [(&admin, old, new), (&alice, alice_old, fresh.id)] {
        assert_eq!(texts(device, old), [text("old post")]);
        assert_eq!(texts(device, new), [text("new post")]);
    }
    let sent = alice.client.send_message_in(alice_old, "hello?", &[], None);
    assert!(matches!(sent, Err(ClientError::ChatClosed)), "{sent:?}");
}
