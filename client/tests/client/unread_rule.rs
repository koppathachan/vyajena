//! local-notifications: One unread rule (change `notification-fixes`), and the
//! last move a game view reports (app-ui: Last move blinks in the mover's
//! colour), end to end against the real server.
//!
//! Cast: the admin (`akhil`) and Bob, in the lobby.

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::games::{Edge, GameView};
use client::{Chat, ChatId, ChatKind, Event, MessageBody, MuteTarget, UserId};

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
#[tokio::test(flavor = "multi_thread")]
async fn a_muted_chat_keeps_its_row_count_but_leaves_the_totals() {
    let server = TestServer::start().await;
    let (admin, mut bob) = lobby(&server).await;
    admin.client.send_text("one").check("send");
    admin.client.send_text("two").check("send");
    bob.wait_until("two unread", |c| {
        c.chats().is_ok_and(|chats| {
            chats
                .iter()
                .any(|ch| ch.id == ChatId::MAIN && ch.unread == 2)
        })
    })
    .await;
    assert_eq!(
        bob.client
            .notification_summary()
            .check("summary")
            .total_unread,
        2
    );
    bob.client
        .set_mute_pref(MuteTarget::Conversation(ChatId::MAIN), true)
        .await
        .check("mute the lobby");
    let lobby = bob
        .client
        .chats()
        .check("chats")
        .into_iter()
        .find(|c| c.id == ChatId::MAIN)
        .check("the lobby");
    assert_eq!(lobby.unread, 2, "the row keeps its own count");
    assert!(!lobby.counts_in_total());
    assert_eq!(
        bob.client
            .notification_summary()
            .check("summary")
            .total_unread,
        0
    );
    let _ = &mut bob;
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
