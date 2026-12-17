//! local-notifications: One unread rule (change `notification-fixes`), and the
//! last move a game view reports (app-ui: Last move blinks in the mover's
//! colour), end to end against the real server.
//!
//! Cast: the admin (`akhil`) and Bob, in the lobby.

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::engine::step::{RowKind, UnreadRow, is_unread};
use client::games::{Edge, GameView};
use client::store::{IncomingMessage, InsertOutcome, MAIN_CHAT, OutgoingMessage};
use client::{Chat, ChatId, ChatKind, Event, MessageBody, UserId};

async fn lobby(server: &TestServer) -> (Device, Device) {
    let admin = device::admin_with_group(server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [member(&admin), member(&bob)];
    for device in [&admin, &bob] {
        device.wait_members(&everyone).await;
    }
    (admin, bob)
}

fn lobby_unread(device: &Device) -> u32 {
    device
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| c.id == ChatId::MAIN)
        .check("the lobby")
        .unread
}

/// Waits until `device` has folded `moves` moves of `game_id` in the lobby.
async fn wait_moves(device: &Device, game_id: [u8; 16], moves: usize) {
    device
        .wait_until("the moves", |c| {
            c.game_state(ChatId::MAIN, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.drawn.len() == moves)
        })
        .await;
}

/// Waits until `device` sees `game_id` in the lobby in the state `ready`.
async fn wait_game(device: &Device, what: &str, game_id: [u8; 16], ready: fn(&GameView) -> bool) {
    device
        .wait_until(what, |c| {
            c.game_state(ChatId::MAIN, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| ready(&v))
        })
        .await;
}

// spec: local-notifications/one-unread-rule
// spec: app-ui/last-move-blinks-in-the-movers-colour
#[tokio::test(flavor = "multi_thread")]
async fn a_game_counts_once_while_it_waits_on_you_and_the_view_names_the_last_move() {
    let server = TestServer::start().await;
    let (admin, mut bob) = lobby(&server).await;
    let game_id = admin
        .client
        .start_game(ChatId::MAIN, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    bob.wait_event(
        "the game start card",
        |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Game { .. })),
    )
    .await;
    // The invite waits for Bob: the game counts once, the card itself not at all.
    assert_eq!(lobby_unread(&bob), 1);
    assert_eq!(lobby_unread(&admin), 0);

    bob.client.join_game(ChatId::MAIN, game_id).check("join");
    wait_game(&admin, "the game is active", game_id, |v| v.your_turn).await;
    wait_game(&bob, "the game is active", game_id, |v| v.active).await;
    let before = admin
        .client
        .game_state(ChatId::MAIN, game_id)
        .check("state")
        .check("the game");
    assert_eq!(before.last_move, None, "nothing is drawn yet");
    // The admin is on move; Bob, who joined, is not.
    assert_eq!(lobby_unread(&admin), 1);
    assert_eq!(lobby_unread(&bob), 0);

    admin
        .client
        .play_move(ChatId::MAIN, game_id, Edge::horizontal(0, 0))
        .check("admin moves");
    wait_moves(&bob, game_id, 1).await;
    wait_moves(&admin, game_id, 1).await;
    // A move hands the count over: never one per move.
    assert_eq!(lobby_unread(&admin), 0);
    assert_eq!(lobby_unread(&bob), 1);

    bob.client
        .play_move(ChatId::MAIN, game_id, Edge::horizontal(1, 0))
        .check("bob moves");
    wait_moves(&admin, game_id, 2).await;
    admin
        .client
        .play_move(ChatId::MAIN, game_id, Edge::vertical(0, 2))
        .check("admin moves again");
    wait_moves(&bob, game_id, 3).await;
    assert_eq!(lobby_unread(&bob), 1, "the game still counts once");

    let bob_name = user("bob");
    let seen_by_bob = bob
        .client
        .game_state(ChatId::MAIN, game_id)
        .check("state")
        .check("the game")
        .last_move
        .check("a last move");
    assert_eq!(seen_by_bob.edge, Edge::vertical(0, 2));
    assert!(!seen_by_bob.yours);
    let seen_by_admin = admin
        .client
        .game_state(ChatId::MAIN, game_id)
        .check("state")
        .check("the game")
        .last_move
        .check("a last move");
    assert!(seen_by_admin.yours);
    assert_ne!(seen_by_admin.mover, bob_name);

    // Reading the chat clears the game, as it does messages.
    bob.client.mark_chat_read(ChatId::MAIN).check("read");
    assert_eq!(lobby_unread(&bob), 0);

    bob.client
        .play_move(ChatId::MAIN, game_id, Edge::horizontal(2, 1))
        .check("bob moves");
    wait_moves(&admin, game_id, 4).await;
    assert_eq!(lobby_unread(&admin), 1);
    let last = admin
        .client
        .game_state(ChatId::MAIN, game_id)
        .check("state")
        .check("the game")
        .last_move
        .check("a last move");
    assert_eq!(last.mover, bob_name);

    // A finished game counts nothing.
    admin
        .client
        .resign_game(ChatId::MAIN, game_id)
        .check("resign");
    wait_game(&admin, "the game is over", game_id, |v| v.finished).await;
    wait_game(&bob, "the game is over", game_id, |v| v.finished).await;
    assert_eq!(lobby_unread(&admin), 0);
    assert_eq!(lobby_unread(&bob), 0);
}

// spec: local-notifications/one-unread-rule
#[test]
fn closed_and_muted_chats_never_count_toward_a_total() {
    let chat = |kind: ChatKind, muted: bool| Chat {
        id: ChatId(7),
        kind,
        unread: 3,
        unseen_mentions: 0,
        history_floor: false,
        last_message_at: None,
        muted,
    };
    let dm = |closed: bool| ChatKind::Dm {
        peer: UserId::new("bob", "s"),
        waiting: false,
        closed,
    };
    assert!(chat(dm(false), false).counts_in_total());
    assert!(!chat(dm(false), true).counts_in_total());
    assert!(!chat(dm(true), false).counts_in_total());
    let group = |closed: bool| ChatKind::Group {
        name: Some("Work".into()),
        closed,
    };
    assert!(chat(group(false), false).counts_in_total());
    assert!(!chat(group(true), false).counts_in_total());
    assert!(chat(ChatKind::Lobby, false).counts_in_total());
}

fn row(local_id: i64, kind: RowKind) -> UnreadRow {
    UnreadRow {
        local_id,
        kind,
        outgoing: false,
        quiet: false,
        hidden: false,
        deleted: false,
    }
}

// spec: local-notifications/one-unread-rule
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn only_received_chat_content_after_the_read_mark_is_unread() {
    let text = row(5, RowKind::Chat);
    assert!(is_unread(&text, 0));
    assert!(is_unread(&text, 4));
    assert!(!is_unread(&text, 5), "read up to it");
    assert!(!is_unread(&row(5, RowKind::Profile), 0));
    assert!(!is_unread(&row(5, RowKind::Settings), 0));
    for flag in 0..4 {
        let mut r = text;
        match flag {
            0 => r.outgoing = true,
            1 => r.quiet = true,
            2 => r.hidden = true,
            _ => r.deleted = true,
        }
        assert!(!is_unread(&r, 0), "{r:?}");
    }
}

// spec: local-notifications/one-unread-rule
// spec: test-pyramid/engine-rules-are-tested-without-a-server
#[test]
fn the_stored_unread_count_follows_the_rule() {
    let dir = crate::support::temp_dir();
    let keys = client::keystore::MemoryKeyStore::new();
    let store = crate::support::open_store(dir.path(), &keys);
    let at = crate::support::start_time();
    let text = client::messaging::encode_text("hi", at).check("encode");
    // Field 4 (Profile) and field 7 (Delete) of `Content`, each empty.
    let profile: &[u8] = &[0x22, 0x00];
    let delete: &[u8] = &[0x3a, 0x00];
    let mut rows = Vec::new();
    let mut receive = |seq: u64, content: &[u8], kind: RowKind, quiet: bool| {
        let incoming = IncomingMessage {
            server_seq: seq,
            msg_id: [u8::try_from(seq).check("seq"); 16],
            sender_user: "bob@s",
            sender_device: [2; 16],
            content,
            accepted_at: at,
            received_at: at,
            mentions_me: false,
        };
        let InsertOutcome::Inserted(id) = store.insert_incoming(&incoming).check("insert") else {
            panic!("a duplicate");
        };
        let mut r = row(id.0, kind);
        r.quiet = quiet;
        rows.push(r);
        id
    };
    let read = receive(1, &text, RowKind::Chat, false);
    receive(2, &text, RowKind::Chat, false);
    receive(3, profile, RowKind::Profile, false);
    receive(4, delete, RowKind::Chat, true);
    let hidden = receive(5, &text, RowKind::Chat, false);
    let deleted = receive(6, &text, RowKind::Chat, false);
    receive(7, &text, RowKind::Chat, false);
    store.hide_message(hidden).check("hide");
    store.mark_delete_tombstone(deleted, false).check("delete");
    for r in rows.iter_mut() {
        r.hidden = r.local_id == hidden.0;
        r.deleted = r.local_id == deleted.0;
    }
    let own = store
        .insert_outgoing(&OutgoingMessage {
            msg_id: [99; 16],
            sender_user: "akhil@s",
            sender_device: [1; 16],
            content: &text,
            created_at: at,
        })
        .check("own");
    let mut own_row = row(own.0, RowKind::Chat);
    own_row.outgoing = true;
    rows.push(own_row);
    store.mark_chat_read(MAIN_CHAT, read.0).check("read");

    let expected = rows.iter().filter(|r| is_unread(r, read.0)).count();
    assert_eq!(expected, 2);
    assert_eq!(
        store.unread_in(MAIN_CHAT).check("unread"),
        u32::try_from(expected).check("count")
    );
}
