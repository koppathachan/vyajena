//! vyrds-games: the game kinds a server offers, the sizes and padding of the
//! sealed bodies, the two HPKE `info` builders and the seat rule.

use protocol::vyrds_games::{
    GAME_KIND_PIPOPIPETTE, GAME_KIND_VYRDS, GameKindsError, SeatEvent, SeatPhase, Seats,
    VYRDS_FROM_REFEREE_LABEL, VYRDS_REQUEST_PADDED_BYTES, VYRDS_TO_REFEREE_LABEL,
    VYRDS_VIEW_BUCKET_BYTES, VYRDS_VIEW_MAX_PADDED_BYTES, VyrdsStart, configured_game_kinds,
    from_referee_info, offered_game_kinds, pad_request, pad_view, start_is_valid, to_referee_info,
    unpad_request, unpad_view,
};

const GROUP: &[u8] = b"game-group-weekend";
const GAME: &[u8] = &[7u8; 16];
const DEVICE: &[u8] = &[1u8; 16];
const KEY_ID: &[u8] = &[9u8; 8];

fn start<'a>(players: &'a [&'static str]) -> VyrdsStart<'a, &'static str> {
    VyrdsStart {
        players,
        open_seats: 0,
        box_rows: 0,
        box_cols: 0,
        move_timeout_ms: 0,
    }
}

fn opened(players: &[&'static str]) -> Seats<&'static str> {
    Seats::open(&players[0], &start(players)).expect("a valid start")
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[test]
fn a_server_lists_the_kinds_its_config_names() {
    let names = ["pipopipette", "vyrds"];
    assert_eq!(
        configured_game_kinds(true, Some(names.as_slice())),
        Ok(vec![GAME_KIND_PIPOPIPETTE, GAME_KIND_VYRDS])
    );
    assert_eq!(
        configured_game_kinds(true, Some(["vyrds", "vyrds"].as_slice())),
        Ok(vec![GAME_KIND_VYRDS])
    );
    assert_eq!(configured_game_kinds::<&str>(true, None), Ok(Vec::new()));
    assert_eq!(configured_game_kinds::<&str>(false, None), Ok(Vec::new()));
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[test]
fn an_unknown_kind_or_kinds_without_a_referee_is_refused() {
    assert_eq!(
        configured_game_kinds(true, Some(["chess"].as_slice())),
        Err(GameKindsError::Unknown("chess".to_owned()))
    );
    assert_eq!(
        configured_game_kinds(false, Some(["vyrds"].as_slice())),
        Err(GameKindsError::NoReferee)
    );
    assert_eq!(
        configured_game_kinds::<&str>(false, Some([].as_slice())),
        Err(GameKindsError::NoReferee)
    );
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[test]
fn a_device_offers_what_the_server_lists() {
    assert_eq!(
        offered_game_kinds(true, &[GAME_KIND_PIPOPIPETTE, GAME_KIND_VYRDS]),
        vec![GAME_KIND_PIPOPIPETTE, GAME_KIND_VYRDS]
    );
    assert_eq!(
        offered_game_kinds(true, &[GAME_KIND_VYRDS]),
        vec![GAME_KIND_VYRDS]
    );
    assert_eq!(offered_game_kinds(true, &[]), vec![GAME_KIND_PIPOPIPETTE]);
    assert_eq!(
        offered_game_kinds(true, &[GAME_KIND_VYRDS, 77, 0, GAME_KIND_VYRDS]),
        vec![GAME_KIND_VYRDS]
    );
    assert!(offered_game_kinds(false, &[GAME_KIND_VYRDS]).is_empty());
    assert!(offered_game_kinds(false, &[]).is_empty());
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn every_request_pads_to_one_size() {
    let short = pad_request(b"pass").expect("fits");
    let long = pad_request(&[5u8; 300]).expect("fits");
    assert_eq!(short.len(), VYRDS_REQUEST_PADDED_BYTES);
    assert_eq!(long.len(), VYRDS_REQUEST_PADDED_BYTES);
    assert_eq!(unpad_request(&short), Some(b"pass".as_slice()));
    assert_eq!(unpad_request(&long), Some([5u8; 300].as_slice()));
    assert_eq!(
        unpad_request(&pad_request(b"").expect("fits")),
        Some(&[][..])
    );
    let largest = VYRDS_REQUEST_PADDED_BYTES - 2;
    assert!(pad_request(&vec![1u8; largest]).is_some());
    assert!(pad_request(&vec![1u8; largest + 1]).is_none());
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn a_request_of_another_size_or_with_a_dirty_fill_is_refused() {
    let padded = pad_request(b"pass").expect("fits");
    assert!(unpad_request(&padded[..padded.len() - 1]).is_none());
    let mut longer = padded.clone();
    longer.push(0);
    assert!(unpad_request(&longer).is_none());
    let mut dirty = padded.clone();
    *dirty.last_mut().expect("not empty") = 1;
    assert!(unpad_request(&dirty).is_none());
    let mut overlong = padded;
    overlong[0] = 0xFF;
    overlong[1] = 0xFF;
    assert!(unpad_request(&overlong).is_none());
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn a_view_pads_to_whole_buckets() {
    for len in [
        0,
        1,
        VYRDS_VIEW_BUCKET_BYTES - 5,
        VYRDS_VIEW_BUCKET_BYTES - 4,
        VYRDS_VIEW_BUCKET_BYTES - 3,
        VYRDS_VIEW_BUCKET_BYTES,
        3 * VYRDS_VIEW_BUCKET_BYTES + 17,
    ] {
        let body = vec![3u8; len];
        let padded = pad_view(&body).expect("fits");
        assert_eq!(padded.len() % VYRDS_VIEW_BUCKET_BYTES, 0, "len {len}");
        assert!(padded.len() >= len + 4, "len {len}");
        assert!(
            padded.len() < len + 4 + VYRDS_VIEW_BUCKET_BYTES,
            "len {len}"
        );
        assert_eq!(unpad_view(&padded), Some(body.as_slice()), "len {len}");
    }
    let seven_tiles = pad_view(&[1u8; 700]).expect("fits");
    let one_tile = pad_view(&[1u8; 640]).expect("fits");
    assert_eq!(seven_tiles.len(), one_tile.len());
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn a_view_that_is_too_large_or_badly_padded_is_refused() {
    assert!(pad_view(&vec![0u8; VYRDS_VIEW_MAX_PADDED_BYTES - 4]).is_some());
    assert!(pad_view(&vec![0u8; VYRDS_VIEW_MAX_PADDED_BYTES - 3]).is_none());

    let padded = pad_view(b"view").expect("fits");
    assert!(unpad_view(&[]).is_none());
    assert!(unpad_view(&padded[..padded.len() - 1]).is_none());
    let mut dirty = padded.clone();
    *dirty.last_mut().expect("not empty") = 1;
    assert!(unpad_view(&dirty).is_none());
    let mut overlong = padded.clone();
    overlong[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(unpad_view(&overlong).is_none());
    let mut loose = padded;
    loose.resize(2 * VYRDS_VIEW_BUCKET_BYTES, 0);
    assert!(unpad_view(&loose).is_none());
    assert!(
        unpad_view(&vec![
            0u8;
            VYRDS_VIEW_MAX_PADDED_BYTES + VYRDS_VIEW_BUCKET_BYTES
        ])
        .is_none()
    );
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
#[test]
fn the_info_of_a_request_binds_group_game_sender_and_key() {
    let info = to_referee_info(GROUP, GAME, "bob@chat", DEVICE, KEY_ID);
    assert!(
        info.windows(VYRDS_TO_REFEREE_LABEL.len())
            .any(|w| w == VYRDS_TO_REFEREE_LABEL)
    );
    let others = [
        to_referee_info(b"game-group-other", GAME, "bob@chat", DEVICE, KEY_ID),
        to_referee_info(GROUP, &[8u8; 16], "bob@chat", DEVICE, KEY_ID),
        to_referee_info(GROUP, GAME, "carol@chat", DEVICE, KEY_ID),
        to_referee_info(GROUP, GAME, "bob@chat", &[2u8; 16], KEY_ID),
        to_referee_info(GROUP, GAME, "bob@chat", DEVICE, &[10u8; 8]),
    ];
    for other in &others {
        assert_ne!(&info, other);
    }
    assert_ne!(
        to_referee_info(b"ab", b"c", "u", DEVICE, KEY_ID),
        to_referee_info(b"a", b"bc", "u", DEVICE, KEY_ID)
    );
}

// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
#[test]
fn the_info_of_a_part_binds_group_game_user_and_device() {
    let info = from_referee_info(GROUP, GAME, "bob@chat", DEVICE);
    assert!(
        info.windows(VYRDS_FROM_REFEREE_LABEL.len())
            .any(|w| w == VYRDS_FROM_REFEREE_LABEL)
    );
    let others = [
        from_referee_info(b"game-group-other", GAME, "bob@chat", DEVICE),
        from_referee_info(GROUP, &[8u8; 16], "bob@chat", DEVICE),
        from_referee_info(GROUP, GAME, "alice@chat", DEVICE),
        from_referee_info(GROUP, GAME, "bob@chat", &[2u8; 16]),
    ];
    for other in &others {
        assert_ne!(&info, other);
    }
    assert_ne!(
        info,
        to_referee_info(GROUP, GAME, "bob@chat", DEVICE, &[]),
        "a part and a request never share an info"
    );
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn a_start_names_the_starter_and_one_to_three_invitees() {
    assert!(start_is_valid(&"alice", &start(&["alice", "bob"])));
    assert!(start_is_valid(
        &"alice",
        &start(&["alice", "bob", "carol", "dave"])
    ));
    assert!(!start_is_valid(&"alice", &start(&["alice"])));
    assert!(!start_is_valid(&"alice", &start(&[])));
    assert!(!start_is_valid(
        &"alice",
        &start(&["alice", "bob", "carol", "dave", "erin"])
    ));
    assert!(!start_is_valid(&"bob", &start(&["alice", "bob"])));
    assert!(!start_is_valid(&"alice", &start(&["alice", "bob", "bob"])));
    assert!(!start_is_valid(&"alice", &start(&["alice", "alice"])));
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn a_start_with_an_open_seat_a_board_or_a_clock_is_ignored() {
    let players = ["alice", "bob"];
    let open_seat = VyrdsStart {
        open_seats: 1,
        ..start(&players)
    };
    let board = VyrdsStart {
        box_rows: 3,
        box_cols: 3,
        ..start(&players)
    };
    let clock = VyrdsStart {
        move_timeout_ms: 60_000,
        ..start(&players)
    };
    for bad in [open_seat, board, clock] {
        assert!(!start_is_valid(&"alice", &bad));
        assert!(Seats::open(&"alice", &bad).is_none());
    }
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn the_game_is_active_when_every_invitee_has_joined() {
    let mut seats = opened(&["alice", "bob", "carol"]);
    assert_eq!(seats.phase(), SeatPhase::Waiting);
    assert_eq!(seats.waiting_for(), vec!["bob", "carol"]);
    assert!(seats.order().is_empty());
    assert!(!seats.is_player(&"alice"));

    assert!(seats.apply(&"carol", &SeatEvent::Join));
    assert_eq!(seats.phase(), SeatPhase::Waiting);
    assert!(!seats.apply(&"carol", &SeatEvent::Join));
    assert!(!seats.apply(&"dave", &SeatEvent::Join));
    assert!(!seats.apply(&"alice", &SeatEvent::Join));

    assert!(seats.apply(&"bob", &SeatEvent::Join));
    assert_eq!(seats.phase(), SeatPhase::Active);
    assert_eq!(seats.order(), vec!["alice", "bob", "carol"]);
    assert!(seats.is_player(&"carol"));
    assert!(!seats.is_player(&"dave"));
    assert!(seats.waiting_for().is_empty());
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn the_starter_begins_with_the_players_who_joined() {
    let mut seats = opened(&["alice", "bob", "carol", "dave"]);
    assert!(!seats.can_begin(&"alice"));
    assert!(!seats.apply(&"alice", &SeatEvent::Begin));

    assert!(seats.apply(&"carol", &SeatEvent::Join));
    assert!(!seats.can_begin(&"carol"));
    assert!(!seats.apply(&"carol", &SeatEvent::Begin));
    assert!(seats.can_begin(&"alice"));
    assert!(seats.apply(&"alice", &SeatEvent::Begin));

    assert_eq!(seats.phase(), SeatPhase::Active);
    assert_eq!(seats.order(), vec!["alice", "carol"]);
    assert!(!seats.is_player(&"bob"));
    assert!(!seats.can_join(&"bob"));
    assert!(!seats.apply(&"bob", &SeatEvent::Join));
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn an_invitee_who_declines_leaves_the_seats() {
    let mut seats = opened(&["alice", "bob", "carol"]);
    assert!(seats.apply(&"bob", &SeatEvent::Resign));
    assert_eq!(seats.declined(), ["bob"]);
    assert_eq!(seats.phase(), SeatPhase::Waiting);
    assert!(!seats.can_join(&"bob"));
    assert!(!seats.apply(&"bob", &SeatEvent::Join));
    assert!(!seats.apply(&"dave", &SeatEvent::Resign));

    assert!(seats.apply(&"carol", &SeatEvent::Join));
    assert_eq!(seats.phase(), SeatPhase::Active);
    assert_eq!(seats.order(), vec!["alice", "carol"]);
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn a_decline_after_the_others_joined_activates_the_game() {
    let mut seats = opened(&["alice", "bob", "carol"]);
    assert!(seats.apply(&"carol", &SeatEvent::Join));
    assert!(seats.apply(&"bob", &SeatEvent::Resign));
    assert_eq!(seats.phase(), SeatPhase::Active);
    assert_eq!(seats.order(), vec!["alice", "carol"]);
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn the_game_is_cancelled_when_too_few_can_play_or_the_starter_resigns() {
    let mut alone = opened(&["alice", "bob"]);
    assert!(alone.apply(&"bob", &SeatEvent::Resign));
    assert_eq!(alone.phase(), SeatPhase::Cancelled);
    assert!(alone.order().is_empty());
    assert!(!alone.apply(&"alice", &SeatEvent::Begin));

    let mut cancelled = opened(&["alice", "bob", "carol"]);
    assert!(cancelled.apply(&"bob", &SeatEvent::Join));
    assert!(cancelled.apply(&"alice", &SeatEvent::Resign));
    assert_eq!(cancelled.phase(), SeatPhase::Cancelled);
    assert!(!cancelled.apply(&"carol", &SeatEvent::Join));
    assert!(!cancelled.is_player(&"alice"));
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn game_events_are_ignored_once_the_game_is_active() {
    let mut seats = opened(&["alice", "bob"]);
    assert!(!seats.apply(&"alice", &SeatEvent::Move));
    assert!(!seats.apply(&"alice", &SeatEvent::Timeout));
    assert!(seats.apply(&"bob", &SeatEvent::Join));
    let active = seats.clone();
    let players = ["bob", "alice"];
    for event in [
        SeatEvent::Move,
        SeatEvent::Timeout,
        SeatEvent::Join,
        SeatEvent::Begin,
        SeatEvent::Start(start(&players)),
    ] {
        assert!(!seats.apply(&"alice", &event));
        assert!(!seats.apply(&"bob", &event));
    }
    assert_eq!(seats, active);
    assert_eq!(seats.order(), vec!["alice", "bob"]);
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
// spec: game-exit/a-game-the-referee-never-opened-can-be-cancelled
#[test]
fn only_a_players_resign_after_activation_calls_the_game_off() {
    let mut seats = opened(&["alice", "bob"]);
    assert!(seats.apply(&"bob", &SeatEvent::Join));
    assert!(!seats.called_off());
    assert!(!seats.apply(&"carol", &SeatEvent::Resign), "holds no seat");
    assert!(!seats.called_off());
    assert!(seats.apply(&"bob", &SeatEvent::Resign));
    assert!(seats.called_off());
    assert!(!seats.apply(&"alice", &SeatEvent::Resign), "once is enough");
    assert_eq!(
        seats.phase(),
        SeatPhase::Active,
        "a game the referee opened plays on"
    );
    assert_eq!(seats.order(), vec!["alice", "bob"]);

    let mut waiting = opened(&["alice", "bob"]);
    assert!(waiting.apply(&"alice", &SeatEvent::Resign));
    assert!(!waiting.called_off(), "cancelled by the seats themselves");
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn the_first_valid_start_of_a_log_defines_the_game() {
    let bad = ["bob", "alice", "alice"];
    let first = ["alice", "bob", "carol"];
    let second = ["bob", "alice"];
    let (alice, bob, carol) = ("alice", "bob", "carol");
    let log = [
        (&bob, SeatEvent::Join),
        (&bob, SeatEvent::Start(start(&bad))),
        (&alice, SeatEvent::Start(start(&first))),
        (&bob, SeatEvent::Start(start(&second))),
        (&bob, SeatEvent::Join),
        (&carol, SeatEvent::Join),
        (&bob, SeatEvent::Move),
    ];
    let seats = Seats::fold(log).expect("a valid start");
    assert_eq!(seats.phase(), SeatPhase::Active);
    assert_eq!(seats.starter(), Some(&"alice"));
    assert_eq!(seats.order(), vec!["alice", "bob", "carol"]);
    assert_eq!(seats.joined(), vec!["alice", "bob", "carol"]);

    let none: [(&&str, SeatEvent<'_, &str>); 1] = [(&bob, SeatEvent::Join)];
    assert!(Seats::fold(none).is_none());
}
