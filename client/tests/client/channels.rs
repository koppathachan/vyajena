//! Channels end to end against the real server (change `channels`): the one
//! hidden channels group everyone is in, the admin's directory, reading without
//! joining, joining by posting, leaving, and archiving.
//!
//! Cast: the admin (`akira`), Alice and Bob, all in the lobby.

use crate::support::Check;
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use client::{
    Channel, ChatId, ChatKind, ClientError, Event, MessageBody, MessageId, MuteTarget, SendStatus,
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
            .all(|c| c.unread == 0)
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
