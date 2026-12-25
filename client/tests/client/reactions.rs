//! Reactions with pet poses (change `pet-reactions`): the content on the wire,
//! what the local store keeps, and the whole path against the real server.

use std::time::Duration;

use client::keystore::MemoryKeyStore;
use client::messaging::{Decoded, ReactionContent, decode, encode_reaction, encode_text};
use client::pet::{
    FRAME_BYTES, PetAnimation, PetSpecies, PetState, ReactionPose, reaction_sprite, sprite,
};
use client::store::{
    IncomingMessage, InsertOutcome, OutgoingMessage, ReactionRow, SCHEMA_VERSION, Store, counting,
};
use client::{
    ChatId, ChatKind, ClientError, Event, Message, MessageBody, MessageId, PushPlatform, PushToken,
    SendStatus,
};
use prost::Message as _;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;

const ALICE: &str = "alice@chat";
const BOB: &str = "bob@chat";
const ALICE_PHONE: [u8; 16] = [0xA1; 16];
const BOB_PHONE: [u8; 16] = [0xB0; 16];
const TICKETS: [u8; 16] = [7; 16];

/// `Content` as an app that predates `reaction` knows it.
#[derive(Clone, PartialEq, prost::Message)]
struct OlderContent {
    #[prost(bytes = "vec", optional, tag = "11")]
    channel_directory: Option<Vec<u8>>,
}

fn to_tickets(pose: i32) -> Vec<u8> {
    let target = ReactionContent {
        target_user: client::UserId::new("alice", "chat"),
        target_device: ALICE_PHONE,
        target_msg_id: TICKETS,
        pose,
    };
    encode_reaction(&target, crate::support::start_time())
}

fn incoming<'a>(
    server_seq: u64,
    msg_id: [u8; 16],
    sender_user: &'a str,
    content: &'a [u8],
) -> IncomingMessage<'a> {
    let at = crate::support::start_time() + Duration::from_secs(server_seq);
    IncomingMessage {
        server_seq,
        msg_id,
        sender_user,
        sender_device: if sender_user == ALICE {
            ALICE_PHONE
        } else {
            BOB_PHONE
        },
        content,
        accepted_at: at,
        received_at: at,
        mentions_me: false,
    }
}

fn poses(store: &Store) -> Vec<(String, i32)> {
    store
        .reactions_in(0)
        .check("reactions")
        .remove(&(ALICE_PHONE, TICKETS))
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.user, r.pose))
        .collect()
}

// spec: pet-reactions/reaction-art-comes-from-the-core
#[test]
fn every_species_has_one_still_frame_for_every_pose() {
    for species in PetSpecies::ALL {
        for pose in ReactionPose::ALL {
            let art = reaction_sprite(species, pose);
            assert_eq!(art.frames.len(), 1, "{species:?} {pose:?}");
            assert_eq!(art.frames[0].len(), FRAME_BYTES, "{species:?} {pose:?}");
        }
        let mut seen: Vec<Vec<u8>> = PetAnimation::ALL
            .into_iter()
            .flat_map(|animation| sprite(species, animation).frames)
            .collect();
        for pose in ReactionPose::ALL {
            let frame = reaction_sprite(species, pose).frames[0].clone();
            assert!(!seen.contains(&frame), "{species:?} {pose:?}");
            seen.push(frame);
        }
    }
    assert_eq!(PetAnimation::ALL.len(), 7);
}

// spec: pet-reactions/react-with-a-pet-pose
// spec: pet-reactions/order-and-deletion
#[test]
fn a_wire_number_never_changes_its_meaning() {
    let wire = ReactionPose::ALL.map(|pose| (pose, pose.to_wire()));
    assert_eq!(
        wire,
        [
            (ReactionPose::ThumbsUp, 8),
            (ReactionPose::Heart, 1),
            (ReactionPose::Laughing, 3),
            (ReactionPose::Surprised, 9),
            (ReactionPose::Sad, 4),
            (ReactionPose::PrayingHands, 10),
            (ReactionPose::Angry, 11),
        ]
    );
    // Yay, Hmm, Argh and Zzz left the set.
    for retired in [2, 5, 6, 7] {
        assert_eq!(ReactionPose::from_wire(retired), None);
    }
}

// spec: message-content/inner-content-format
// spec: pet-reactions/older-apps-show-nothing
#[test]
fn a_reaction_travels_beside_an_empty_directory() {
    let bytes = to_tickets(ReactionPose::ThumbsUp.to_wire());
    let Decoded::Reaction(Some(reaction)) = decode(&bytes).body else {
        panic!("not a reaction");
    };
    assert_eq!(reaction.target_device, ALICE_PHONE);
    assert_eq!(reaction.target_msg_id, TICKETS);
    assert_eq!(
        ReactionPose::from_wire(reaction.pose),
        Some(ReactionPose::ThumbsUp)
    );

    // What an app that predates the field reads: a directory naming nothing.
    let older = OlderContent::decode(bytes.as_slice()).check("decode");
    assert_eq!(older.channel_directory, Some(Vec::new()));
    let Decoded::ChannelDirectory(entries) = decode(&older.encode_to_vec()).body else {
        panic!("an older app would show a placeholder");
    };
    assert!(entries.is_empty());
}

// spec: pet-reactions/order-and-deletion
#[test]
fn a_malformed_reaction_is_ignored_and_an_unknown_pose_is_kept() {
    // Field 21, an empty `Reaction`: it names no target.
    let bytes = [0xAA, 0x01, 0x00];
    assert_eq!(decode(&bytes).body, Decoded::Reaction(None));

    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    store
        .insert_incoming(&incoming(1, [1; 16], BOB, &bytes))
        .check("malformed");
    assert!(poses(&store).is_empty());

    let from_the_future = to_tickets(99);
    store
        .insert_incoming(&incoming(2, [2; 16], BOB, &from_the_future))
        .check("unknown pose");
    assert_eq!(poses(&store), [(BOB.to_owned(), 99)]);
    assert_eq!(ReactionPose::from_wire(99), None);
    assert!(store.history(10).check("history").is_empty());

    // So is a pose that left the set, until Bob picks another.
    store
        .insert_incoming(&incoming(3, [3; 16], BOB, &to_tickets(7)))
        .check("retired pose");
    assert_eq!(poses(&store), [(BOB.to_owned(), 7)]);
    let heart = ReactionPose::Heart.to_wire();
    store
        .insert_incoming(&incoming(4, [4; 16], BOB, &to_tickets(heart)))
        .check("heart");
    assert_eq!(poses(&store), [(BOB.to_owned(), heart)]);
}

// spec: pet-reactions/one-reaction-per-person
#[test]
fn the_newest_reaction_counts_and_a_failed_one_does_not() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let (thumb, heart, none) = (
        to_tickets(ReactionPose::ThumbsUp.to_wire()),
        to_tickets(ReactionPose::Heart.to_wire()),
        to_tickets(0),
    );
    // Out of order: the higher server_seq counts, not the later arrival.
    store
        .insert_incoming(&incoming(9, [9; 16], BOB, &heart))
        .check("heart");
    store
        .insert_incoming(&incoming(5, [5; 16], BOB, &thumb))
        .check("thumb");
    let heart = ReactionPose::Heart.to_wire();
    assert_eq!(poses(&store), [(BOB.to_owned(), heart)]);

    // An own one shows while it is sent and goes back when that fails.
    let own = |msg_id, content| OutgoingMessage {
        msg_id: [msg_id; 16],
        sender_user: BOB,
        sender_device: BOB_PHONE,
        content,
        created_at: crate::support::start_time(),
    };
    let id = store.insert_outgoing(&own(20, &none)).check("remove");
    assert!(poses(&store).is_empty());
    store.mark_failed(id, "refused").check("fail");
    assert_eq!(poses(&store), [(BOB.to_owned(), heart)]);

    let id = store.insert_outgoing(&own(21, &none)).check("remove");
    store
        .mark_accepted(id, 30, crate::support::start_time())
        .check("accept");
    assert!(poses(&store).is_empty());
}

// spec: pet-reactions/one-reaction-per-person
#[test]
fn a_change_keeps_the_reactors_place_and_reacting_again_goes_last() {
    let row = |id, user: &str, pose| ReactionRow {
        id: MessageId(id),
        target: (ALICE_PHONE, TICKETS),
        user: user.to_owned(),
        pose,
    };
    let order = |rows| -> Vec<(String, i32)> {
        counting(rows)
            .remove(&(ALICE_PHONE, TICKETS))
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.user, r.pose))
            .collect()
    };
    let changed = order(vec![row(1, "a", 1), row(2, "b", 2), row(3, "a", 3)]);
    assert_eq!(changed, [("a".to_owned(), 3), ("b".to_owned(), 2)]);
    let again = order(vec![
        row(1, "a", 1),
        row(2, "b", 2),
        row(3, "a", 0),
        row(4, "a", 1),
    ]);
    assert_eq!(again, [("b".to_owned(), 2), ("a".to_owned(), 1)]);
}

// spec: pet-reactions/order-and-deletion
#[test]
fn a_reaction_waits_for_its_message_and_goes_with_it() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let thumb = to_tickets(ReactionPose::ThumbsUp.to_wire());
    store
        .insert_incoming(&incoming(5, [5; 16], BOB, &thumb))
        .check("reaction first");
    let text = encode_text("We got the tickets!", crate::support::start_time()).check("encode");
    let outcome = store
        .insert_incoming(&incoming(3, TICKETS, ALICE, &text))
        .check("the message");
    assert!(matches!(outcome, InsertOutcome::Inserted(_)));
    assert_eq!(poses(&store).len(), 1);

    store
        .mark_deleted_by_ref(&ALICE_PHONE, &TICKETS, false, b"")
        .check("delete");
    assert!(poses(&store).is_empty());
}

// spec: pet-reactions/older-apps-show-nothing
#[test]
fn the_update_shows_the_reactions_stored_before_it() {
    const REACTIONS_MIGRATION: i64 = 41;
    let dir = crate::support::temp_dir();
    let keys = MemoryKeyStore::new();
    let path = dir.path().join("local.sqlite");
    {
        let store = crate::support::open_store(dir.path(), &keys);
        let thumb = to_tickets(ReactionPose::ThumbsUp.to_wire());
        store
            .insert_incoming(&incoming(5, [5; 16], BOB, &thumb))
            .check("reaction");
    }
    {
        let conn = rusqlite::Connection::open(&path).check("raw open");
        conn.execute_batch("DROP TABLE reactions;")
            .check("the store as an older app left it");
        conn.pragma_update(None, "user_version", REACTIONS_MIGRATION - 1)
            .check("roll back");
    }
    let store = crate::support::open_store(dir.path(), &keys);
    assert_eq!(
        poses(&store),
        [(BOB.to_owned(), ReactionPose::ThumbsUp.to_wire())]
    );
    const { assert!(SCHEMA_VERSION >= REACTIONS_MIGRATION) };
}

fn fullness(device: &Device) -> f32 {
    match device.client.pet_state(false).check("pet") {
        PetState::Alive { fullness, .. } => fullness,
        other => panic!("no living pet: {other:?}"),
    }
}

async fn group(server: &TestServer) -> (Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&alice), member(&bob)];
    for device in [&admin, &alice, &bob] {
        device.wait_members(&everyone).await;
    }
    (admin, alice, bob)
}

async fn wait_text(device: &mut Device, text: &str) -> Message {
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
            "accepted",
            |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
        )
        .await;
}

/// Who reacted to `text` in `chat`, as the client shows it.
fn shown(c: &client::Client, chat: ChatId, text: &str) -> Vec<(String, ReactionPose)> {
    c.history_in(chat, 50)
        .unwrap_or_default()
        .into_iter()
        .find(|m| m.body == MessageBody::Text(text.to_owned()))
        .map(|m| {
            m.reactions
                .into_iter()
                .map(|r| (r.user.username, r.pose))
                .collect()
        })
        .unwrap_or_default()
}

async fn wait_shown(device: &Device, chat: ChatId, text: &str, want: &[(&str, ReactionPose)]) {
    let want: Vec<(String, ReactionPose)> =
        want.iter().map(|(u, p)| ((*u).to_owned(), *p)).collect();
    device
        .wait_until(&format!("{want:?} on {text:?}"), |c| {
            shown(c, chat, text) == want
        })
        .await;
}

/// `(silent, has a channel, size)` of each stored application envelope.
async fn envelopes(server: &TestServer) -> Vec<(bool, bool, i64)> {
    server
        .query(|db| {
            let mut stmt = db.prepare(
                "SELECT silent, channel_id IS NOT NULL AND length(channel_id) > 0,
                        length(ciphertext)
                 FROM envelopes WHERE kind = 1 ORDER BY server_seq",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect()
        })
        .await
}

/// The stored application envelopes, once there are at least `count`.
async fn wait_envelopes(server: &TestServer, count: usize) -> Vec<(bool, bool, i64)> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let stored = envelopes(server).await;
        if stored.len() >= count {
            return stored;
        }
        assert!(tokio::time::Instant::now() < deadline, "{stored:?}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

// spec: pet-reactions/react-with-a-pet-pose
// spec: pet-reactions/one-reaction-per-person
// spec: pet-reactions/the-reactor-s-own-pet
// spec: pet-reactions/reactions-are-quiet
// spec: pet-reactions/reactions-stay-end-to-end-encrypted
// spec: pet-reactions/order-and-deletion
// spec: pet-reactions/reactions-reach-a-new-device
// spec: pet-reactions/blocked-users-reactions-are-hidden
#[tokio::test(flavor = "multi_thread")]
async fn bob_reacts_in_a_dm_and_alices_new_laptop_sees_it() {
    let server = TestServer::start().await;
    let (_admin, mut alice, mut bob) = group(&server).await;
    bob.client
        .pick_pet(PetSpecies::Raccoon, "Rocky")
        .check("pick");
    alice
        .wait_until("bob's pet", |c| {
            c.profile(&user("bob")).is_ok_and(|p| p.pet.is_some())
        })
        .await;

    let alice_dm = alice.client.open_dm(&user("bob")).await.check("open");
    let text = "We got the tickets!";
    let id = alice
        .client
        .send_message_in(alice_dm, text, &[], None)
        .check("send");
    wait_accepted(&mut alice, id).await;
    let got = wait_text(&mut bob, text).await;
    let bob_dm = got.chat;
    let fed = fullness(&bob);

    // A wrong chat names no message.
    assert!(matches!(
        bob.client
            .react(ChatId::MAIN, got.id, ReactionPose::ThumbsUp),
        Err(ClientError::NoSuchMessage)
    ));
    bob.client
        .react(bob_dm, got.id, ReactionPose::ThumbsUp)
        .check("react");
    // Shown at once, before the server answers.
    assert_eq!(
        shown(&bob.client, bob_dm, text),
        [("bob".to_owned(), ReactionPose::ThumbsUp)]
    );
    wait_shown(&alice, alice_dm, text, &[("bob", ReactionPose::ThumbsUp)]).await;
    let seen = alice
        .client
        .message(id)
        .check("message")
        .check("still there");
    assert_eq!(seen.reactions[0].species, Some(PetSpecies::Raccoon));
    assert!(!seen.reactions[0].own);
    let unread: u32 = alice
        .client
        .chats()
        .check("chats")
        .iter()
        .map(|c| c.unread)
        .sum();
    assert_eq!(unread, 0);
    assert!(fullness(&bob) <= fed, "a reaction fed the pet");

    // Changed, then removed by the same pose.
    bob.client
        .react(bob_dm, got.id, ReactionPose::Heart)
        .check("change");
    wait_shown(&alice, alice_dm, text, &[("bob", ReactionPose::Heart)]).await;
    bob.client
        .react(bob_dm, got.id, ReactionPose::Heart)
        .check("remove");
    wait_shown(&alice, alice_dm, text, &[]).await;

    // Alice's phone is offline: the reaction waits as a silent envelope the size
    // of a short text, and only the text wakes the phone.
    alice
        .client
        .set_push_token(Some(PushToken {
            platform: PushPlatform::Fcm,
            token: "alice-token".into(),
        }))
        .await
        .check("push token");
    let alice_device = alice.device_id();
    alice.client.stop();
    server.wait_offline_recorded(&alice_device).await;
    bob.client
        .react(bob_dm, got.id, ReactionPose::Surprised)
        .check("again");
    let reaction = wait_envelopes(&server, 1).await[0];
    assert!(reaction.0 && !reaction.1, "{reaction:?}");
    let ok = bob
        .client
        .send_message_in(bob_dm, "ok", &[], None)
        .check("ok");
    wait_accepted(&mut bob, ok).await;
    let short = wait_envelopes(&server, 2).await[1];
    assert!(!short.0);
    assert!((reaction.2 - short.2).abs() <= 4, "{reaction:?} {short:?}");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    while server.pushes.count(&alice_device) == 0 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "no push for the text"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(server.pushes.count(&alice_device), 1);

    alice.client.start().await.check("start alice");
    wait_shown(&alice, alice_dm, text, &[("bob", ReactionPose::Surprised)]).await;
    alice
        .client
        .react(alice_dm, id, ReactionPose::PrayingHands)
        .check("own message");
    let both = [
        ("bob", ReactionPose::Surprised),
        ("alice", ReactionPose::PrayingHands),
    ];
    wait_shown(&alice, alice_dm, text, &both).await;
    wait_shown(&bob, bob_dm, text, &both).await;

    // Alice's new laptop gets the reactions with the history.
    let mut laptop = Device::new().await;
    let request = laptop.client.link_request().await.check("link request");
    let approval = alice.client.approve_link(&request).await.check("approve");
    laptop
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    laptop.client.start().await.check("start");
    laptop
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    laptop
        .wait_until("the reactions on the laptop", |c| {
            c.chats().is_ok_and(|chats| {
                chats.iter().any(|chat| {
                    matches!(chat.kind, ChatKind::Dm { .. }) && shown(c, chat.id, text).len() == 2
                })
            })
        })
        .await;

    // Blocking hides Bob's, on this device only; unblocking brings it back.
    alice.client.block_user(&user("bob")).check("block");
    wait_shown(&alice, alice_dm, text, &both[1..]).await;
    wait_shown(&bob, bob_dm, text, &both).await;
    alice.client.unblock_user(&user("bob")).check("unblock");
    wait_shown(&alice, alice_dm, text, &both).await;

    // A deleted message has none and takes none.
    alice.client.delete_message(alice_dm, id).check("delete");
    bob.wait_until("the tombstone", |c| {
        c.message(got.id).is_ok_and(|m| {
            m.is_some_and(|m| {
                matches!(m.body, MessageBody::Deleted { .. }) && m.reactions.is_empty()
            })
        })
    })
    .await;
    assert!(matches!(
        bob.client.react(bob_dm, got.id, ReactionPose::ThumbsUp),
        Err(ClientError::NoSuchMessage)
    ));
}

// spec: pet-reactions/reactions-are-quiet
// spec: pet-reactions/react-with-a-pet-pose
#[tokio::test(flavor = "multi_thread")]
async fn a_reaction_in_a_channel_names_no_channel_and_joins_nobody() {
    let server = TestServer::start().await;
    let (mut admin, mut alice, bob) = group(&server).await;
    let admin_chat = admin.client.create_channel("music").await.check("create");
    let channel = |c: &client::Client| {
        c.channels()
            .ok()?
            .into_iter()
            .find(|channel| channel.name == "music")
    };
    for device in [&alice, &bob] {
        device
            .wait_until("the channel", |c| channel(c).is_some())
            .await;
    }
    let bob_chat = channel(&bob.client).check("bob's channel").id;
    let text = "new album out";
    let id = admin
        .client
        .send_message_in(admin_chat, text, &[], None)
        .check("post");
    wait_accepted(&mut admin, id).await;
    let got = wait_text(&mut alice, text).await;
    bob.client.stop();
    server.wait_offline_recorded(&bob.device_id()).await;

    alice
        .client
        .react(got.chat, got.id, ReactionPose::Laughing)
        .check("react");
    wait_shown(
        &admin,
        admin_chat,
        text,
        &[("alice", ReactionPose::Laughing)],
    )
    .await;
    assert!(!channel(&alice.client).check("channel").joined);
    // The post may still be stored too; the reaction is the silent one.
    let stored = envelopes(&server).await;
    let silent: Vec<_> = stored.iter().filter(|e| e.0).collect();
    assert_eq!(silent.len(), 1, "{stored:?}");
    assert!(!silent[0].1, "{stored:?}");
    bob.client.start().await.check("start bob");
    wait_shown(&bob, bob_chat, text, &[("alice", ReactionPose::Laughing)]).await;

    admin
        .client
        .start_game(admin_chat, 2, 2, &[], 1, 0)
        .check("start a game");
    let card = admin
        .client
        .history_in(admin_chat, 10)
        .check("history")
        .into_iter()
        .find(|m| matches!(m.body, MessageBody::Game { .. }))
        .check("the game card");
    assert!(matches!(
        admin
            .client
            .react(admin_chat, card.id, ReactionPose::ThumbsUp),
        Err(ClientError::NoSuchMessage)
    ));

    admin
        .client
        .archive_channel(admin_chat)
        .await
        .check("archive");
    assert!(matches!(
        admin.client.react(admin_chat, id, ReactionPose::ThumbsUp),
        Err(ClientError::ChatClosed)
    ));
}
