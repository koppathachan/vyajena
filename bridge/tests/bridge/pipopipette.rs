//! la-pipopipette: one full game end to end through the bridge Core (change
//! `la-pipopipette`). Two devices start, join and play a 2×2 game to completion
//! over the real server, driving everything through the bridge view model the
//! app uses.

use crate::support::Check;
use crate::support::device::{self, Device, user};
use crate::support::server::TestServer;
use bridge::api::types::{ChatBody, CoreEvent, GameOrientation, GameOutcomeView};

/// Plays the game to the finish through the bridge, one device per turn, folding
/// each move everywhere before the next. `players` maps a username to its device
/// and that device's local chat id.
async fn play_to_finish(game_id: Vec<u8>, players: &[(&Device, i64, &str)]) {
    let (lead, lead_chat, _) = players[0];
    for _ in 0..512 {
        let view = lead
            .core
            .game_state(lead_chat, game_id.clone())
            .check("state")
            .expect("the game exists");
        if view.finished {
            return;
        }
        let on_turn = view
            .player_on_turn
            .clone()
            .expect("a player on turn")
            .username;
        let (dev, chat, _) = players
            .iter()
            .copied()
            .find(|(_, _, name)| *name == on_turn)
            .expect("the on-turn player is one of these devices");
        let before = view.drawn.len();
        let turn = dev
            .core
            .game_state(chat, game_id.clone())
            .check("turn state")
            .expect("the game exists");
        let edge = turn.legal_moves.first().expect("a legal move");
        let orientation = match edge.orientation {
            GameOrientation::Horizontal => GameOrientation::Horizontal,
            GameOrientation::Vertical => GameOrientation::Vertical,
        };
        let (row, col) = (edge.row, edge.col);
        dev.core
            .play_move(chat, game_id.clone(), orientation, row, col)
            .check("play move");
        for (d, c, _) in players {
            let game_id = game_id.clone();
            d.wait_until("the move is folded everywhere", move |core| {
                core.game_state(*c, game_id.clone())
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
async fn two_devices_play_a_full_game_through_the_bridge() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    let mut bob = device::member_of_group(&admin, "bob").await;

    let a_chat = alice.core.open_dm(user("bob")).await.check("open dm");
    let game_id = alice
        .core
        .start_game(a_chat, 2, 2, vec![user("bob")], 0, 0)
        .check("start game");

    bob.wait_event("the game start tile", |e| {
        matches!(e, CoreEvent::Message { message } if matches!(message.body, ChatBody::Game { .. }))
    })
    .await;
    let b_chat = bob.core.open_dm(user("alice")).await.check("open dm");
    bob.core.join_game(b_chat, game_id.clone()).check("join");

    for (d, chat) in [(&alice, a_chat), (&bob, b_chat)] {
        let game_id = game_id.clone();
        d.wait_until("the game is active", move |c| {
            c.game_state(chat, game_id.clone())
                .ok()
                .flatten()
                .is_some_and(|v| v.active)
        })
        .await;
    }

    play_to_finish(
        game_id.clone(),
        &[(&alice, a_chat, "alice"), (&bob, b_chat, "bob")],
    )
    .await;

    let outcome = alice
        .core
        .game_state(a_chat, game_id.clone())
        .check("alice state")
        .expect("game")
        .outcome
        .expect("a finished game has an outcome");
    let bob_outcome = bob
        .core
        .game_state(b_chat, game_id)
        .check("bob state")
        .expect("game")
        .outcome
        .expect("a finished game has an outcome");
    assert_eq!(outcome, bob_outcome, "both devices agree on the result");
    assert!(
        matches!(
            outcome,
            GameOutcomeView::Winner { .. } | GameOutcomeView::Tie { .. }
        ),
        "a completed 2×2 game is a win or a tie, got {outcome:?}",
    );
}
