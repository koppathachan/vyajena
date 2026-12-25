//! vyrds-games: the few things the device core reads from `vyrds.v1` bytes,
//! and the rules built on them, fast (no server).

use client::engine::step::vyrds::{Table, unfinished, watcher_sync_answered, watcher_sync_due};
use client::vyrds::view::{has_ended, preview, public_view_is_clean, resignation};
use protocol::vyrds_games::{SeatEvent, Seats, VyrdsStart};
use vyrds_proto::{Message as _, v1};

const GAME: [u8; 16] = [7; 16];

fn tile() -> v1::Tile {
    v1::Tile {
        letter: "A".to_owned(),
        blank: false,
    }
}

/// A two-seat game on move 0, as seat 0 sees it with `rack`.
fn view(state: v1::GameState, rack: Vec<v1::Tile>) -> v1::GameView {
    v1::GameView {
        game_id: GAME.to_vec(),
        state: state.into(),
        seats: vec![
            v1::Seat {
                joined: true,
                ..Default::default()
            };
            2
        ],
        rack,
        bag_count: 34,
        word_list: Some(v1::WordListId {
            version: 1,
            hash: vec![0; 32],
        }),
        result: (state == v1::GameState::Ended).then(|| v1::GameResult {
            final_scores: vec![0, 0],
            winners: vec![0, 1],
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A 7×7 board with no bonus cell, forty `A` tiles and racks of three.
fn ruleset() -> Vec<u8> {
    v1::Ruleset {
        board: vec![
            v1::BoardRow {
                cells: vec![v1::CellBonus { letter: 1, word: 1 }; 7],
            };
            7
        ],
        letters: vec![v1::LetterSpec {
            letter: "A".to_owned(),
            count: 40,
            points: 1,
        }],
        blanks: 0,
        rack_size: 3,
        all_tiles_bonus: 0,
    }
    .encode_to_vec()
}

fn place(cells: &[(u32, u32)]) -> Vec<u8> {
    v1::Move {
        kind: Some(v1::r#move::Kind::Place(v1::PlaceMove {
            placements: cells
                .iter()
                .map(|&(row, col)| v1::Placement {
                    row,
                    col,
                    letter: "A".to_owned(),
                    blank: false,
                })
                .collect(),
        })),
    }
    .encode_to_vec()
}

// spec: vyrds-games/the-public-view-carries-no-rack
#[test]
fn a_public_view_is_kept_only_when_it_reads_and_holds_no_rack() {
    let clean = view(v1::GameState::Active, Vec::new()).encode_to_vec();
    let with_rack = view(v1::GameState::Active, vec![tile()]).encode_to_vec();
    assert!(public_view_is_clean(&clean));
    assert!(!public_view_is_clean(&with_rack), "one tile is a rack");
    assert!(
        !public_view_is_clean(&[0xFF, 0xFF, 0xFF]),
        "bytes that are no view are never \"no rack\""
    );
}

// spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
#[test]
fn a_resignation_is_a_vyrds_move_and_an_ended_view_says_so() {
    let sent = v1::Move::decode(resignation().as_slice()).expect("a move");
    assert_eq!(sent.kind, Some(v1::r#move::Kind::Resign(v1::ResignMove {})));

    assert!(has_ended(
        &view(v1::GameState::Ended, Vec::new()).encode_to_vec()
    ));
    assert!(!has_ended(
        &view(v1::GameState::Active, Vec::new()).encode_to_vec()
    ));
    assert!(!has_ended(b""), "no view yet: not ended");
    assert!(!has_ended(&[0xFF, 0xFF]));
}

// spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
#[test]
fn a_game_is_unfinished_while_its_user_takes_part_and_it_has_not_ended() {
    let users = ["akira", "bob", "carol"];
    let start = VyrdsStart {
        players: &users[..2],
        open_seats: 0,
        box_rows: 0,
        box_cols: 0,
        move_timeout_ms: 0,
    };
    let mut seats = Seats::open(&"akira", &start).expect("a valid start");
    assert!(unfinished(&"akira", &seats, false), "the starter, waiting");
    assert!(
        !unfinished(&"bob", &seats, false),
        "an invitee who has not joined"
    );
    assert!(!unfinished(&"carol", &seats, false), "not named");

    assert!(seats.apply(&"bob", &SeatEvent::Join));
    assert!(
        unfinished(&"bob", &seats, false),
        "seated in an active game"
    );
    assert!(!unfinished(&"bob", &seats, true), "the referee ended it");
    assert!(!unfinished(&"carol", &seats, false));
}

// spec: vyrds-games/a-late-device-gets-its-view-by-asking
#[test]
fn the_table_answers_the_sync_request_of_a_device_with_no_seat() {
    assert!(watcher_sync_answered(false, true));
    assert!(
        !watcher_sync_answered(true, true),
        "a player waits for its part"
    );
    assert!(
        !watcher_sync_answered(false, false),
        "no table in the answer"
    );

    assert!(
        watcher_sync_due(true, false, false),
        "no table or no ruleset"
    );
    assert!(!watcher_sync_due(true, true, false), "it holds both");
    assert!(!watcher_sync_due(true, false, true), "it asked already");
    assert!(!watcher_sync_due(false, false, false), "Vyrds is off");

    let mut table = Table::default();
    table.take_public_ruleset(b"");
    assert!(table.ruleset.is_empty());
    table.take_public_ruleset(b"rules");
    assert_eq!(table.ruleset, b"rules");
    table.take_public_ruleset(b"");
    assert_eq!(table.ruleset, b"rules", "an answer without one keeps it");
}

// spec: vyrds-games/racks-stay-in-the-core-and-on-their-owner-s-screen
#[test]
fn the_newest_view_is_the_own_one_only_while_it_is_current() {
    let mut table = Table {
        move_number: 2,
        public_view: b"table-2".to_vec(),
        own_view: b"rack-2".to_vec(),
        own_move_number: 2,
        ..Table::default()
    };
    assert_eq!(table.newest_view(), b"rack-2");
    table.move_number = 3;
    table.public_view = b"table-3".to_vec();
    assert_eq!(
        table.newest_view(),
        b"table-3",
        "the own view is a move behind"
    );
}

// spec: game-referee/referee-folds-game-events-with-the-shared-engine
#[test]
fn a_placement_is_previewed_with_the_rules_the_referee_judges_by() {
    let own = view(v1::GameState::Active, vec![tile(), tile(), tile()]).encode_to_vec();
    let bytes = preview(&GAME, &own, &ruleset(), &place(&[(3, 3), (3, 4)])).expect("a preview");
    let shown = v1::MovePreview::decode(bytes.as_slice()).expect("a preview message");
    assert_eq!(shown.refusal, None);
    assert_eq!(shown.score, 2);
    assert!(!shown.words_checked, "the device holds no word list");

    let off_centre =
        preview(&GAME, &own, &ruleset(), &place(&[(0, 0), (0, 1)])).expect("a preview");
    let refused = v1::MovePreview::decode(off_centre.as_slice()).expect("a preview message");
    assert_eq!(
        refused.refusal.expect("a refusal").reason(),
        v1::MoveRefusalReason::MissesCentre
    );

    assert_eq!(
        preview(&GAME, &own, b"", &place(&[(3, 3)])),
        None,
        "no ruleset yet"
    );
    assert_eq!(
        preview(&[9; 16], &own, &ruleset(), &place(&[(3, 3)])),
        None,
        "another game"
    );
}
