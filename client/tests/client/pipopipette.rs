//! La Pipopipette end to end against the real server (change `la-pipopipette`):
//! a full two-player DM game, a three-player group game, a resign, silent
//! delivery of a move, an open-seat lobby game begun early, and a per-move clock
//! expiring into an auto-resign. Each game action rides the ordinary encrypted
//! message pipeline; the board is the deterministic fold of the event log.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, user};
use crate::support::server::TestServer;
use client::games::GameOutcome;
use client::{ChatId, Event, MessageBody, PushPlatform, PushToken, UserId};

/// Waits for the inbound `GameStart` tile: a game surfaces as one card anchored
/// at its start message (later join/move/resign events arrive as `GameChanged`).
async fn wait_game_start(device: &mut Device) {
    device
        .wait_event(
            "the game start tile",
            |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Game { .. })),
        )
        .await;
}

/// The admin, Alice and Bob, all in the lobby group and seeing each other.
async fn group(server: &TestServer) -> (Device, Device, Device) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    let bob = device::member_of_group(&admin, "bob").await;
    let everyone = [
        device::member(&admin),
        device::member(&alice),
        device::member(&bob),
    ];
    for d in [&admin, &alice, &bob] {
        d.wait_members(&everyone).await;
    }
    (admin, alice, bob)
}

/// Waits until `device` holds game `game_id` in `chat` and it is active.
async fn wait_active(device: &Device, chat: ChatId, game_id: [u8; 16]) {
    device
        .wait_until("the game is active", |c| {
            c.game_state(chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.active)
        })
        .await;
}

/// Waits until `device` holds game `game_id` in `chat` at all.
async fn wait_game(device: &Device, chat: ChatId, game_id: [u8; 16]) {
    device
        .wait_until("the game exists", |c| {
            c.game_state(chat, game_id).ok().flatten().is_some()
        })
        .await;
}

/// The outcome `device` sees for game `game_id` in `chat`.
fn outcome(device: &Device, chat: ChatId, game_id: [u8; 16]) -> Option<GameOutcome> {
    device
        .client
        .game_state(chat, game_id)
        .check("game state")
        .and_then(|v| v.outcome)
}

/// Plays the game to completion: on each turn the on-turn player's device plays
/// its first legal move, then every device folds it before the next turn. Box
/// capture keeps the turn, so the loop simply re-reads whose turn it is.
async fn play_to_finish(game_id: [u8; 16], players: &[(&Device, ChatId)]) {
    let (lead, lead_chat) = players[0];
    for _ in 0..512 {
        let view = lead
            .client
            .game_state(lead_chat, game_id)
            .check("state")
            .expect("the game exists");
        if view.finished {
            return;
        }
        let on_turn = view.player_on_turn.clone().expect("a player is on turn");
        let (dev, dev_chat) = players
            .iter()
            .copied()
            .find(|(d, _)| d.user() == on_turn)
            .expect("the on-turn player is one of these devices");
        let before = view.drawn.len();
        let edge = dev
            .client
            .game_state(dev_chat, game_id)
            .check("turn state")
            .expect("the game exists")
            .legal_moves
            .first()
            .copied()
            .expect("an on-turn player has a legal move");
        dev.client
            .play_move(dev_chat, game_id, edge)
            .check("play move");
        for (d, c) in players {
            d.wait_until("the move is folded everywhere", |cl| {
                cl.game_state(*c, game_id)
                    .ok()
                    .flatten()
                    .is_some_and(|v| v.finished || v.drawn.len() > before)
            })
            .await;
        }
    }
    panic!("the game did not finish within the move cap");
}

// spec: la-pipopipette/making-a-move-and-capturing-boxes
// spec: la-pipopipette/finishing-a-game-and-declaring-the-result
#[tokio::test(flavor = "multi_thread")]
async fn alice_and_bob_play_a_full_game_in_a_dm() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob) = group(&server).await;
    let a_chat = alice.client.open_dm(&user("bob")).await.check("open dm");
    let game_id = alice
        .client
        .start_game(a_chat, 2, 2, &[user("bob")], 0, 0)
        .check("start game");

    wait_game_start(&mut bob).await;
    let b_chat = bob.client.open_dm(&user("alice")).await.check("open dm");
    bob.client.join_game(b_chat, game_id).check("join");
    wait_active(&alice, a_chat, game_id).await;
    wait_active(&bob, b_chat, game_id).await;

    play_to_finish(game_id, &[(&alice, a_chat), (&bob, b_chat)]).await;

    let a_outcome = outcome(&alice, a_chat, game_id).expect("alice sees an outcome");
    let b_outcome = outcome(&bob, b_chat, game_id).expect("bob sees an outcome");
    assert_eq!(a_outcome, b_outcome, "both devices agree on the result");
    assert!(
        matches!(a_outcome, GameOutcome::Winner(_) | GameOutcome::Tie(_)),
        "a completed 2×2 game is a win or a tie, got {a_outcome:?}",
    );
}

// spec: la-pipopipette/turn-order-across-two-or-more-players
#[tokio::test(flavor = "multi_thread")]
async fn three_players_finish_a_group_game() {
    let server = TestServer::start().await;
    let (admin, mut alice, mut bob) = group(&server).await;
    let chat = ChatId::MAIN;
    let game_id = admin
        .client
        .start_game(chat, 2, 3, &[user("alice"), user("bob")], 0, 0)
        .check("start game");

    for d in [&mut alice, &mut bob] {
        wait_game_start(d).await;
    }
    alice.client.join_game(chat, game_id).check("alice joins");
    bob.client.join_game(chat, game_id).check("bob joins");
    for d in [&admin, &alice, &bob] {
        wait_active(d, chat, game_id).await;
    }

    play_to_finish(game_id, &[(&admin, chat), (&alice, chat), (&bob, chat)]).await;

    let result = outcome(&admin, chat, game_id).expect("a result");
    assert_eq!(result, outcome(&alice, chat, game_id).expect("alice"));
    assert_eq!(result, outcome(&bob, chat, game_id).expect("bob"));
}

// spec: la-pipopipette/resigning-removal-and-closed-conversations
#[tokio::test(flavor = "multi_thread")]
async fn a_resign_ends_the_game_for_the_other_player() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob) = group(&server).await;
    let a_chat = alice.client.open_dm(&user("bob")).await.check("open dm");
    let game_id = alice
        .client
        .start_game(a_chat, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    wait_game_start(&mut bob).await;
    let b_chat = bob.client.open_dm(&user("alice")).await.check("open dm");
    bob.client.join_game(b_chat, game_id).check("join");
    wait_active(&alice, a_chat, game_id).await;
    wait_active(&bob, b_chat, game_id).await;

    alice.client.resign_game(a_chat, game_id).check("resign");
    bob.wait_event("the resign folded", |e| {
        matches!(e, Event::GameChanged { .. })
    })
    .await;
    bob.wait_until("the game is over", |c| {
        c.game_state(b_chat, game_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.finished)
    })
    .await;
    assert_eq!(
        outcome(&bob, b_chat, game_id),
        Some(GameOutcome::Winner(user("bob"))),
        "the last player standing wins",
    );
}

// spec: la-pipopipette/game-events-do-not-wake-offline-devices
#[tokio::test(flavor = "multi_thread")]
async fn a_move_wakes_no_one() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob) = group(&server).await;
    let a_chat = alice.client.open_dm(&user("bob")).await.check("open dm");
    let game_id = alice
        .client
        .start_game(a_chat, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    wait_game_start(&mut bob).await;
    let b_chat = bob.client.open_dm(&user("alice")).await.check("open dm");
    bob.client.join_game(b_chat, game_id).check("join");
    wait_active(&alice, a_chat, game_id).await;
    wait_active(&bob, b_chat, game_id).await;

    // Bob goes dark; a message to an offline device would wake it with a ping.
    bob.client
        .set_push_token(Some(PushToken {
            platform: PushPlatform::Fcm,
            token: "bob-token".into(),
        }))
        .await
        .check("push token");
    let bob_device = bob.device_id();
    bob.client.stop();
    server.wait_disconnected(&bob_device).await;

    let edge = alice
        .client
        .game_state(a_chat, game_id)
        .check("state")
        .expect("game")
        .legal_moves
        .first()
        .copied()
        .expect("alice is on turn");
    alice.client.play_move(a_chat, game_id, edge).check("move");

    // The move is a silent envelope: no wake ping is sent, even though Bob is
    // offline and would be pinged for a normal message.
    tokio::time::sleep(Duration::from_millis(750)).await;
    assert_eq!(
        server.pushes.count(&bob_device),
        0,
        "a game move must not wake an offline player",
    );
}

// spec: la-pipopipette/joining-and-activation
#[tokio::test(flavor = "multi_thread")]
async fn an_open_seat_lobby_game_is_begun_early() {
    let server = TestServer::start().await;
    let (admin, mut alice, mut bob) = group(&server).await;
    let chat = ChatId::MAIN;
    // Two open seats in the lobby; anyone in it may claim one.
    let game_id = admin
        .client
        .start_game(chat, 2, 2, &[], 2, 0)
        .check("start game");
    for d in [&mut alice, &mut bob] {
        wait_game_start(d).await;
    }
    wait_game(&alice, chat, game_id).await;
    alice
        .client
        .join_game(chat, game_id)
        .check("alice claims a seat");

    // The starter closes the remaining seat and begins once two have joined.
    admin
        .wait_until("the starter may begin early", |c| {
            c.game_state(chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|v| v.you_can_begin)
        })
        .await;
    admin.client.begin_game(chat, game_id).check("begin early");
    wait_active(&admin, chat, game_id).await;
    wait_active(&alice, chat, game_id).await;

    let view = admin
        .client
        .game_state(chat, game_id)
        .check("state")
        .expect("game");
    assert_eq!(
        view.players.len(),
        2,
        "the early start closed the open seat"
    );
    assert!(
        !view.players.contains(&user("bob")),
        "bob never claimed a seat, so he is not a player",
    );
}

// spec: la-pipopipette/optional-per-move-clock
#[tokio::test(flavor = "multi_thread")]
async fn a_move_clock_expires_into_an_auto_resign() {
    let server = TestServer::start().await;
    let (_admin, alice, mut bob) = group(&server).await;
    let a_chat = alice.client.open_dm(&user("bob")).await.check("open dm");
    let game_id = alice
        .client
        .start_game(a_chat, 2, 2, &[user("bob")], 0, 1000)
        .check("start timed game");
    wait_game_start(&mut bob).await;
    let b_chat = bob.client.open_dm(&user("alice")).await.check("open dm");
    bob.client.join_game(b_chat, game_id).check("join");
    wait_active(&alice, a_chat, game_id).await;
    wait_active(&bob, b_chat, game_id).await;

    // Alice (on turn) sits idle past the deadline, measured by server accept
    // times, not any device's local clock.
    server.clock.advance(Duration::from_secs(2));
    bob.client
        .claim_timeout(b_chat, game_id)
        .check("claim timeout");
    bob.wait_event("the timeout folded", |e| {
        matches!(e, Event::GameChanged { .. })
    })
    .await;
    bob.wait_until("the game is over", |c| {
        c.game_state(b_chat, game_id)
            .ok()
            .flatten()
            .is_some_and(|v| v.finished)
    })
    .await;

    let resigned: Vec<UserId> = bob
        .client
        .game_state(b_chat, game_id)
        .check("state")
        .expect("game")
        .resigned;
    assert!(
        resigned.contains(&user("alice")),
        "the idle on-turn player auto-resigns",
    );
    assert_eq!(
        outcome(&bob, b_chat, game_id),
        Some(GameOutcome::Winner(user("bob"))),
    );
}

/// The id of the newest game card in `device`'s history of `chat` whose
/// `result` flag is `result`.
fn game_card(device: &Device, chat: ChatId, result: bool) -> Option<client::MessageId> {
    device
        .client
        .history_in(chat, 50)
        .check("history")
        .into_iter()
        .rev()
        .find(|m| matches!(m.body, MessageBody::Game { result: r, .. } if r == result))
        .map(|m| m.id)
}

// spec: la-pipopipette/a-game-card-can-be-replied-to
// spec: la-pipopipette/a-finished-game-re-posts-its-result-card
#[tokio::test(flavor = "multi_thread")]
async fn a_finished_game_reposts_its_card_and_both_cards_take_replies() {
    let server = TestServer::start().await;
    let (_admin, mut alice, mut bob) = group(&server).await;
    let a_chat = alice.client.open_dm(&user("bob")).await.check("open dm");
    let game_id = alice
        .client
        .start_game(a_chat, 2, 2, &[user("bob")], 0, 0)
        .check("start game");
    wait_game_start(&mut bob).await;
    let b_chat = bob.client.open_dm(&user("alice")).await.check("open dm");
    bob.client.join_game(b_chat, game_id).check("join");
    wait_active(&alice, a_chat, game_id).await;
    wait_active(&bob, b_chat, game_id).await;

    let start_card = game_card(&bob, b_chat, false).expect("bob holds the start card");
    bob.client
        .send_message_in(b_chat, "good luck", &[], Some(start_card))
        .check("reply to the start card");
    let reply = alice
        .wait_event(
            "the reply to the card",
            |e| matches!(e, Event::Message(m) if m.reply.is_some()),
        )
        .await;
    let Event::Message(reply) = reply else {
        unreachable!()
    };
    let quote = reply.reply.expect("a reply");
    assert_eq!(quote.quote, "Dots and Boxes", "the quote names the game");
    assert!(quote.original.is_some(), "the quote links to the card");
    assert_eq!(
        game_card(&bob, b_chat, true),
        None,
        "no result while the game is live"
    );

    alice.client.resign_game(a_chat, game_id).check("resign");
    bob.wait_event("the result card", |e| {
        matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Game { result: true, .. }))
    })
    .await;
    alice
        .wait_event("the own result card", |e| {
            matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Game { result: true, .. }))
        })
        .await;
    for (device, chat) in [(&alice, a_chat), (&bob, b_chat)] {
        let history = device.client.history_in(chat, 50).check("history");
        let last = history.last().expect("a history");
        assert!(
            matches!(last.body, MessageBody::Game { result: true, game_id: id } if id == game_id),
            "the result card is the newest entry, got {:?}",
            last.body,
        );
        let cards = history
            .iter()
            .filter(|m| matches!(m.body, MessageBody::Game { .. }))
            .count();
        assert_eq!(cards, 2, "the start anchor and one result card");
    }
    let result_card = game_card(&bob, b_chat, true).expect("bob holds the result card");
    bob.client
        .send_message_in(b_chat, "gg", &[], Some(result_card))
        .check("reply to the result card");
    let alice_result = game_card(&alice, a_chat, true);
    alice
        .wait_event("the reply to the result card", |e| {
            matches!(e, Event::Message(m)
                if m.reply.as_ref().is_some_and(|r| r.quote == "Dots and Boxes"
                    && r.original == alice_result))
        })
        .await;
    alice
        .client
        .send_message_in(a_chat, "rematch?", &[], None)
        .check("a later message");
    bob.wait_until("the later message arrives", |c| {
        c.history_in(b_chat, 50)
            .ok()
            .and_then(|h| h.last().cloned())
            .is_some_and(|m| matches!(&m.body, MessageBody::Text(t) if t == "rematch?"))
    })
    .await;
    for (device, chat) in [(&alice, a_chat), (&bob, b_chat)] {
        let history = device.client.history_in(chat, 50).check("history");
        let at = |pred: &dyn Fn(&client::Message) -> bool| {
            history.iter().position(pred).expect("in the history")
        };
        let result = at(&|m| matches!(m.body, MessageBody::Game { result: true, .. }));
        let gg = at(&|m| matches!(&m.body, MessageBody::Text(t) if t == "gg"));
        let later = at(&|m| matches!(&m.body, MessageBody::Text(t) if t == "rematch?"));
        assert!(
            result < gg && gg < later && later == history.len() - 1,
            "the result card stays where the game ended; newer messages land below it",
        );
    }
}
