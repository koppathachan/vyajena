//! vyrds-games: the referee's decisions about one Vyrds game, fast (no
//! server, no store): a request and the stored game give what to store, what
//! to send and to whom, and what a push needs.

#[path = "support/vyrds_rules.rs"]
mod vyrds_rules;

use refereed::vyrds::Rules;
use refereed::vyrds::judge::{Ask, Asked, Drawn, Ending, Game, To, Verdict, deal, judge, open};
use vyrds_proto::v1;
use vyrds_rules::{CENTRE, all_a, exchange, place, refusal, resign, view};

const GAME: [u8; 16] = [7; 16];
const ALICE: &str = "alice@chat";
const BOB: &str = "bob@chat";
const CAROL: &str = "carol@chat";
const PHONE: &[u8] = &[1; 16];
const TABLET: &[u8] = &[2; 16];

fn rules() -> (tempfile::TempDir, Rules) {
    let dir = tempfile::tempdir().expect("temp dir");
    let rules = all_a(dir.path());
    (dir, rules)
}

fn two_seats(rules: &Rules) -> Game {
    let drawn = Drawn {
        join_secret: [0x6C; 32],
        seed: [0x5E; 32],
        seat_keys: vec![[0x31; 32], [0x32; 32]],
    };
    open(rules, GAME, &[ALICE.to_owned(), BOB.to_owned()], &drawn).expect("the game opens")
}

fn asked<'a>(user: &'a str, id: &'a [u8], move_number: u32, ask: Ask<'a>) -> Asked<'a> {
    Asked {
        user,
        device: PHONE,
        request_id: id,
        move_number,
        ask,
    }
}

fn play(rules: &Rules, game: &mut Game, user: &str, id: u8, number: u32, mv: &[u8]) -> Verdict {
    judge(
        rules,
        game,
        &asked(user, &[id; 16], number, Ask::Move(mv)),
        None,
    )
    .expect("a verdict")
}

fn first_word() -> Vec<u8> {
    place(&[(CENTRE, CENTRE), (CENTRE, CENTRE + 1)])
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn the_deal_gives_each_player_a_rack_and_everyone_the_table_and_the_ruleset() {
    let (_dir, rules) = rules();
    let game = two_seats(&rules);
    let answer = deal(&rules, &game).expect("the deal");

    assert_eq!(answer.move_number, 0);
    assert!(!answer.ruleset.is_empty(), "everyone gets the ruleset");
    let table = view(&answer.public_view);
    assert_eq!(table.state(), v1::GameState::Active);
    assert!(table.rack.is_empty());
    assert_eq!(table.bag_count, 34);
    assert_eq!(table.seats.len(), 2);
    assert_eq!(table.seats[0].name, ALICE.as_bytes());

    let users: Vec<&str> = answer.parts.iter().map(|part| part.user.as_str()).collect();
    assert_eq!(users, [ALICE, BOB]);
    for (seat, part) in answer.parts.iter().enumerate() {
        assert_eq!(part.to, To::AllDevices);
        assert!(part.request_id.is_empty(), "nobody asked for the deal");
        assert!(part.refusal.is_empty());
        assert_eq!(part.ruleset, answer.ruleset);
        let own = view(&part.view);
        assert_eq!(own.seat as usize, seat);
        assert_eq!(own.rack.len(), 3);
    }
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: game-referee/referee-folds-game-events-with-the-shared-engine
#[test]
fn a_valid_move_is_stored_and_goes_to_everyone() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let verdict = play(&rules, &mut game, ALICE, 9, 0, &first_word());

    let accepted = verdict.accepted.expect("the move is stored");
    assert_eq!((verdict.number, accepted.seat), (0, 0));
    assert_eq!(accepted.message, first_word());
    assert_eq!(verdict.refusal, None);
    assert!(verdict.standings.is_empty());

    let answer = verdict.answer.expect("an answer");
    assert_eq!(answer.move_number, 1);
    assert!(
        answer.ruleset.is_empty(),
        "the ruleset went out with the deal"
    );
    let table = view(&answer.public_view);
    assert_eq!(table.board.len(), 2);
    assert_eq!(table.to_move, 1);
    assert_eq!(table.seats[0].score, 2);
    assert!(table.rack.is_empty());
    assert_eq!(answer.parts.len(), 2);
    assert_eq!(answer.parts[0].request_id, [9; 16], "the mover's request");
    assert!(answer.parts[1].request_id.is_empty());
    assert_eq!(view(&answer.parts[0].view).rack.len(), 3, "new tiles drawn");

    let turn = verdict.turn.expect("a turn for the push policy");
    assert_eq!(turn.mover, ALICE);
    assert_eq!(turn.players, [ALICE, BOB]);
    assert_eq!(turn.before.on_turn.as_deref(), Some(ALICE));
    assert_eq!(turn.after.on_turn.as_deref(), Some(BOB));
    assert!(!turn.after.finished);
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: vyrds-games/a-refused-move-stays-between-the-player-and-the-referee
#[test]
fn a_move_out_of_turn_is_refused_to_its_player_alone_and_changes_nothing() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let verdict = play(&rules, &mut game, BOB, 4, 0, &first_word());

    assert_eq!(verdict.accepted, None);
    assert_eq!(verdict.turn, None, "a refusal pushes nobody");
    let refused = refusal(&verdict.refusal.expect("a refusal to remember"));
    assert_eq!(refused.reason(), v1::MoveRefusalReason::NotYourTurn);

    let answer = verdict.answer.expect("an answer");
    assert!(answer.public_view.is_empty(), "no table for a refusal");
    assert!(answer.ruleset.is_empty());
    assert_eq!(answer.move_number, 0);
    assert_eq!(answer.parts.len(), 1);
    let part = &answer.parts[0];
    assert_eq!((part.user.as_str(), &part.to), (BOB, &To::AllDevices));
    assert_eq!(part.request_id, [4; 16]);
    assert_eq!(
        refusal(&part.refusal).reason(),
        v1::MoveRefusalReason::NotYourTurn
    );
    assert_eq!(view(&part.view).move_number, 0);

    let next = play(&rules, &mut game, ALICE, 5, 0, &first_word());
    assert!(next.accepted.is_some(), "the game is as it was");
}

// spec: vyrds-games/a-refused-move-stays-between-the-player-and-the-referee
#[test]
fn a_word_that_is_none_is_refused_with_its_reason() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    play(&rules, &mut game, ALICE, 1, 0, &first_word());
    play(
        &rules,
        &mut game,
        BOB,
        2,
        1,
        &place(&[(CENTRE, CENTRE + 2)]),
    );
    let four = place(&[(CENTRE, CENTRE - 1)]);
    let verdict = play(&rules, &mut game, ALICE, 3, 2, &four);

    assert_eq!(verdict.accepted, None);
    let refused = refusal(&verdict.refusal.expect("a refusal"));
    assert_eq!(refused.reason(), v1::MoveRefusalReason::NotAWord);
    assert_eq!(refused.word, "AAAA");
    assert!(verdict.answer.expect("an answer").public_view.is_empty());
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn a_move_with_a_stale_number_is_refused_as_stale() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    play(&rules, &mut game, ALICE, 1, 0, &first_word());
    let late = play(
        &rules,
        &mut game,
        BOB,
        2,
        0,
        &place(&[(CENTRE, CENTRE + 2)]),
    );

    assert_eq!(late.accepted, None);
    let refused = refusal(&late.refusal.expect("a refusal"));
    assert_eq!(refused.reason(), v1::MoveRefusalReason::Stale);
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn a_repeated_request_is_answered_again_and_changes_nothing() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    play(&rules, &mut game, ALICE, 1, 0, &first_word());

    let again = judge(
        &rules,
        &mut game,
        &asked(ALICE, &[1; 16], 0, Ask::Move(&first_word())),
        Some(&[]),
    )
    .expect("a verdict");
    assert_eq!(again.accepted, None, "nothing is stored twice");
    assert_eq!(again.refusal, None);
    assert_eq!(again.turn, None);
    let answer = again.answer.expect("the answer again");
    assert_eq!(answer.move_number, 1);
    assert!(!answer.public_view.is_empty());
    assert_eq!(answer.parts[0].request_id, [1; 16]);

    let refused = play(&rules, &mut game, ALICE, 2, 1, &first_word());
    let kept = refused.refusal.expect("out of turn");
    let again = judge(
        &rules,
        &mut game,
        &asked(ALICE, &[2; 16], 1, Ask::Move(&first_word())),
        Some(&kept),
    )
    .expect("a verdict");
    assert_eq!(again.refusal, None, "nothing new to remember");
    let answer = again.answer.expect("the refusal again");
    assert!(answer.public_view.is_empty());
    assert_eq!(answer.parts.len(), 1);
    assert_eq!(answer.parts[0].refusal, kept);
}

// spec: vyrds-games/the-public-view-carries-no-rack
#[test]
fn the_public_view_holds_no_rack_also_when_the_game_has_ended() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let moved = play(&rules, &mut game, ALICE, 1, 0, &first_word());
    assert!(
        view(&moved.answer.expect("an answer").public_view)
            .rack
            .is_empty()
    );

    let ended = play(&rules, &mut game, BOB, 2, 1, &resign());
    let answer = ended.answer.expect("an answer");
    let table = view(&answer.public_view);
    assert_eq!(table.state(), v1::GameState::Ended);
    assert!(table.result.is_some());
    assert!(table.rack.is_empty(), "racks stay hidden after the end");
    assert!(
        answer
            .parts
            .iter()
            .all(|part| !view(&part.view).rack.is_empty()),
        "each player still holds tiles"
    );
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: vyrds-games/vyrds-turns-alert-through-the-game-push
#[test]
fn a_resignation_ends_the_game_with_a_standing_per_player() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    play(&rules, &mut game, ALICE, 1, 0, &first_word());
    let ended = play(&rules, &mut game, ALICE, 2, 1, &resign());

    assert!(ended.accepted.is_some(), "a player may resign off turn");
    let turn = ended.turn.expect("a turn");
    assert!(turn.after.finished);
    assert_eq!(turn.after.on_turn, None);
    let standings: Vec<(&str, Ending)> = ended
        .standings
        .iter()
        .map(|standing| (standing.user.as_str(), standing.ending))
        .collect();
    assert_eq!(standings, [(ALICE, Ending::Lost), (BOB, Ending::Won)]);

    let after = play(&rules, &mut game, BOB, 3, 2, &first_word());
    let refused = refusal(&after.refusal.expect("the game is over"));
    assert_eq!(refused.reason(), v1::MoveRefusalReason::GameOver);
}

// spec: vyrds-games/a-refused-move-stays-between-the-player-and-the-referee
#[test]
fn an_exchange_shows_a_count_and_not_the_tiles() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let verdict = play(&rules, &mut game, ALICE, 1, 0, &exchange(2));
    assert!(verdict.accepted.is_some());

    let answer = verdict.answer.expect("an answer");
    let table = view(&answer.public_view);
    let last = table
        .history
        .last()
        .expect("the exchange is in the history");
    assert_eq!(
        last.kind,
        Some(v1::move_record::Kind::Exchange(v1::ExchangeRecord {
            count: 2
        }))
    );
    assert!(table.rack.is_empty());
    assert_eq!(
        view(&answer.parts[0].view).rack.len(),
        3,
        "only Alice sees her new rack"
    );
}

// spec: vyrds-games/a-late-device-gets-its-view-by-asking
#[test]
fn a_sync_request_of_a_player_s_device_is_answered_to_that_device_alone() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    play(&rules, &mut game, ALICE, 1, 0, &first_word());
    let verdict = judge(
        &rules,
        &mut game,
        &Asked {
            user: BOB,
            device: TABLET,
            request_id: &[8; 16],
            move_number: 0,
            ask: Ask::Sync,
        },
        None,
    )
    .expect("a verdict");

    assert_eq!(
        (verdict.accepted, verdict.refusal, verdict.turn),
        (None, None, None)
    );
    let answer = verdict.answer.expect("an answer");
    assert!(answer.public_view.is_empty());
    assert!(answer.ruleset.is_empty());
    assert_eq!(answer.move_number, 1);
    assert_eq!(answer.parts.len(), 1);
    let part = &answer.parts[0];
    assert_eq!(
        (part.user.as_str(), &part.to),
        (BOB, &To::Device(TABLET.to_vec()))
    );
    assert_eq!(part.request_id, [8; 16]);
    assert!(
        !part.ruleset.is_empty(),
        "a sync answer carries the ruleset"
    );
    let own = view(&part.view);
    assert_eq!((own.seat, own.rack.len()), (1, 3));
}

// spec: vyrds-games/a-late-device-gets-its-view-by-asking
#[test]
fn a_sync_request_of_someone_with_no_seat_gets_the_table_and_the_ruleset_and_no_part() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let verdict = judge(
        &rules,
        &mut game,
        &asked(CAROL, &[8; 16], 0, Ask::Sync),
        None,
    )
    .expect("a verdict");

    let answer = verdict.answer.expect("an answer");
    assert!(answer.parts.is_empty());
    assert!(!answer.ruleset.is_empty());
    assert!(view(&answer.public_view).rack.is_empty());
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn a_move_of_someone_with_no_seat_is_not_answered() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let verdict = play(&rules, &mut game, CAROL, 1, 0, &first_word());
    assert_eq!(verdict, Verdict::default());
}

// spec: vyrds-games/vyrds-payloads-are-bytes-to-vyajena
#[test]
fn bytes_that_are_no_move_are_refused_as_malformed() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let verdict = play(&rules, &mut game, ALICE, 1, 0, &[0xFF, 0xFF, 0xFF]);
    assert_eq!(verdict.accepted, None);
    let refused = refusal(&verdict.refusal.expect("a refusal"));
    assert_eq!(refused.reason(), v1::MoveRefusalReason::Malformed);
}

// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn a_game_rebuilt_from_its_stored_row_judges_the_same() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let mut row = game.to_row(b"group", 1);
    let first = play(&rules, &mut game, ALICE, 1, 0, &first_word());
    row.moves.push(first.accepted.expect("stored"));

    let mut rebuilt = Game::from_row(&row).expect("the row is a game");
    assert_eq!(rebuilt.players(), [ALICE, BOB]);
    let next = place(&[(CENTRE, CENTRE + 2)]);
    let here = play(&rules, &mut game, BOB, 2, 1, &next);
    let there = play(&rules, &mut rebuilt, BOB, 2, 1, &next);
    assert!(here.accepted.is_some());
    assert_eq!(here, there, "the same bag, racks, score and answer");
}

// spec: game-referee/referee-keeps-vyrds-games-private
#[test]
fn what_the_judge_prints_holds_no_tile_no_move_and_no_key() {
    let (_dir, rules) = rules();
    let mut game = two_seats(&rules);
    let verdict = play(&rules, &mut game, ALICE, 1, 0, &first_word());
    let row = game.to_row(b"group", 1);
    let printed = format!("{rules:?} {game:?} {verdict:?} {row:?}");

    assert!(
        !printed.contains("0x31") && !printed.contains("49, 49, 49"),
        "no seat key"
    );
    assert!(!printed.contains("94, 94, 94"), "no seed");
    assert!(
        !printed.contains("\"A\"") && !printed.contains("letter"),
        "no tile"
    );
    assert!(!printed.contains("message: ["), "no move");
    assert!(printed.contains("message_bytes"));
}
