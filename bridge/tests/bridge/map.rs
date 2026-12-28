//! The bridge's mapping of core values to what Dart holds (test-pyramid design
//! D7), over values with no server: error kinds, message and media states,
//! UTF-16 caption and mention ranges, notices and the game view. The full path
//! (join, send, receive) is the smoke test in `chat.rs`.

use std::time::{Duration, UNIX_EPOCH};

use bridge::api::error::CoreErrorKind;
use bridge::api::types::{
    AccountClassView, ChatBody, CoreEvent, GameOutcomeView, ImageView, MediaStatus, MemberDevice,
    MentionSpan, MentionTarget,
};
use bridge::map;
use client::games::{Event as GameEvent, EventKind, Game, GameOutcome, GameView};
use client::media::{AudioError, ImageError, MediaError};
use client::net::NetError;
use client::{
    AccountClass, ChatId, ClientError, Event, ImageBody, MediaState, Member, Mention, Message,
    MessageBody, MessageId, UserId,
};

use crate::support::device::user;

fn core_user(name: &str) -> UserId {
    map::user_id(&user(name))
}

fn kind(error: ClientError) -> CoreErrorKind {
    map::error(error).kind
}

fn text_message(text: &str, own_user: bool, outgoing: bool) -> Message {
    Message {
        id: MessageId(7),
        chat: ChatId::MAIN,
        sender: core_user("alice"),
        sender_device: [3; 16],
        outgoing,
        own_user,
        body: MessageBody::Text(text.to_owned()),
        mentions: Vec::new(),
        mentions_me: false,
        reply: None,
        sent_at: Some(UNIX_EPOCH + Duration::from_millis(1_000)),
        accepted_at: None,
        status: None,
        reactions: Vec::new(),
    }
}

fn image_message(caption: &str, mentions: Vec<Mention>, state: MediaState) -> Message {
    Message {
        body: MessageBody::Image(Box::new(ImageBody {
            blob_id: [9; 16],
            width: 80,
            height: 60,
            thumbhash: vec![1, 2, 3],
            size: 4_096,
            caption: Some(caption.to_owned()),
            state,
            card: None,
        })),
        mentions,
        mentions_me: true,
        ..text_message("", false, false)
    }
}

fn image_of(body: &ChatBody) -> &ImageView {
    match body {
        ChatBody::Image { image } => image,
        other => panic!("expected an image, got {other:?}"),
    }
}

// spec: self-rejoin/a-device-returns-without-help
// spec: group-membership/approved-devices-return-without-a-person
// spec: device-pause/quiet-devices-list
#[test]
fn the_events_of_a_return_reach_the_app() {
    assert_eq!(
        map::event(Event::PeopleJoined {
            chat: ChatId(4),
            users: vec![core_user("carol")],
        }),
        CoreEvent::PeopleJoined {
            chat_id: 4,
            users: vec![user("carol")],
        }
    );
    for (event, wanted) in [
        (
            Event::ReaddQuestionsChanged,
            CoreEvent::ReaddQuestionsChanged,
        ),
        (Event::DeviceNamesChanged, CoreEvent::DeviceNamesChanged),
        (Event::QuietDevicesChanged, CoreEvent::QuietDevicesChanged),
    ] {
        assert_eq!(map::event(event), wanted);
    }
}

// spec: group-membership/approved-devices-return-without-a-person
#[test]
fn a_question_keeps_its_chat_device_and_answer() {
    let shown = map::readd_question(&client::ReaddQuestion {
        chat: ChatId(4),
        user: core_user("bob"),
        device: [0xab; 16],
        agreed: true,
        asked_at: UNIX_EPOCH + Duration::from_millis(1_500),
    });
    assert_eq!((shown.chat_id, shown.user), (4, user("bob")));
    assert_eq!(shown.device, "ab".repeat(16));
    assert_eq!((shown.agreed, shown.asked_at_ms), (true, 1_500));
}

// spec: app-ui/join-from-an-invite
#[test]
fn a_tls_key_that_does_not_match_the_pin_is_a_server_identity_error() {
    assert_eq!(
        kind(ClientError::Net(NetError::ServerIdentity)),
        CoreErrorKind::ServerIdentity
    );
    assert_eq!(
        map::event(Event::ServerIdentityError),
        CoreEvent::ServerIdentityError
    );
}

// spec: app-ui/send-an-image
// spec: app-ui/send-a-video
#[test]
fn each_media_refusal_has_its_own_kind() {
    assert_eq!(
        kind(ClientError::Media(MediaError::Image(
            ImageError::Unsupported
        ))),
        CoreErrorKind::ImageUnsupported
    );
    assert_eq!(
        kind(ClientError::Media(MediaError::Image(ImageError::TooLarge))),
        CoreErrorKind::ImageTooLarge
    );
    assert_eq!(
        kind(ClientError::Media(MediaError::Audio(AudioError::TooLong))),
        CoreErrorKind::AudioTooLong
    );
    assert_eq!(kind(ClientError::VideoTooLong), CoreErrorKind::VideoTooLong);
    assert_eq!(kind(ClientError::NotAVideo), CoreErrorKind::NotAVideo);
    assert_eq!(
        kind(ClientError::InvalidMention),
        CoreErrorKind::InvalidMention
    );
}

// spec: app-ui/image-bubble-and-viewer
#[test]
fn an_expired_picture_is_its_own_error_and_state() {
    assert_eq!(kind(ClientError::MediaExpired), CoreErrorKind::MediaExpired);
    assert_eq!(
        kind(ClientError::NoSuchMessage),
        CoreErrorKind::NoSuchMessage
    );
    for (state, status) in [
        (MediaState::Expired, MediaStatus::Expired),
        (MediaState::Available, MediaStatus::Available),
        (MediaState::NotDownloaded, MediaStatus::NotDownloaded),
    ] {
        let message = map::message(image_message("hi", Vec::new(), state));
        assert_eq!(image_of(&message.body).state, status);
    }
}

// spec: app-ui/send-an-image
#[test]
fn a_caption_with_an_emoji_keeps_its_utf16_ranges_both_ways() {
    // "👋 @Bobby": the mention starts at UTF-16 unit 3 (the emoji is 2) and at
    // UTF-8 byte 5 (the emoji is 4).
    let caption = "👋 @Bobby look";
    let at_bob = MentionSpan {
        target: MentionTarget::User { user: user("bob") },
        start: 3,
        length: 6,
    };
    let mentions = map::mentions(caption, std::slice::from_ref(&at_bob))
        .unwrap_or_else(|e| panic!("mentions: {e:?}"));
    assert_eq!(
        mentions,
        [Mention {
            target: client::MentionTarget::User(core_user("bob")),
            start: 5,
            len: 6,
        }]
    );

    let message = map::message(image_message(caption, mentions, MediaState::NotDownloaded));
    assert_eq!(message.mentions, [at_bob]);
    assert!(message.mentions_me);
    let image = image_of(&message.body);
    assert_eq!(image.caption.as_deref(), Some(caption));
    assert_eq!((image.width, image.height), (80, 60));
    assert_eq!(image.thumbhash, [1, 2, 3]);

    // A range that splits the emoji is refused before anything is sent.
    let split = MentionSpan {
        target: MentionTarget::Everyone,
        start: 1,
        length: 2,
    };
    assert_eq!(
        map::mentions(caption, &[split]).err().map(|e| e.kind),
        Some(CoreErrorKind::InvalidMention)
    );
}

// spec: message-content/mentions
#[test]
fn a_channel_mention_keeps_its_id_both_ways() {
    let span = |channel_id: &str| MentionSpan {
        target: MentionTarget::Channel {
            channel_id: channel_id.to_owned(),
        },
        start: 0,
        length: 6,
    };
    let at_music = span(&"0a".repeat(16));
    let mentions = map::mentions("#music", std::slice::from_ref(&at_music))
        .unwrap_or_else(|e| panic!("mentions: {e:?}"));
    assert_eq!(
        mentions[0].target,
        client::MentionTarget::Channel([0x0a; 16])
    );
    let message = map::message(image_message("#music", mentions, MediaState::Available));
    assert_eq!(message.mentions, [at_music]);

    for bad in ["", "0a", &"zz".repeat(16)] {
        assert_eq!(
            map::mentions("#music", &[span(bad)]).err().map(|e| e.kind),
            Some(CoreErrorKind::InvalidMention)
        );
    }
}

// spec: app-ui/chat-screen
#[test]
fn own_user_and_outgoing_are_copied_as_the_core_set_them() {
    for (own_user, outgoing) in [(true, true), (true, false), (false, false)] {
        let message = map::message(text_message("hi", own_user, outgoing));
        assert_eq!((message.own_user, message.outgoing), (own_user, outgoing));
        assert_eq!(message.body, ChatBody::Text { text: "hi".into() });
        assert_eq!(message.sender, user("alice"));
        assert_eq!(message.sent_at_ms, Some(1_000));
    }
}

// spec: client-runtime/events-in-order
#[test]
fn members_changed_names_the_devices_and_the_committer() {
    let bob = Member {
        user: core_user("bob"),
        device: [4; 16],
    };
    let bob_view = MemberDevice {
        user: user("bob"),
        device: "04".repeat(16),
    };
    assert_eq!(
        map::event(Event::MembersChanged {
            added: vec![bob.clone()],
            removed: Vec::new(),
            by: Some(core_user("akira")),
            automatic: Vec::new(),
        }),
        CoreEvent::MembersChanged {
            added: vec![bob_view.clone()],
            removed: Vec::new(),
            by: Some(user("akira")),
            automatic: Vec::new(),
        }
    );
    assert_eq!(
        map::event(Event::MembersChanged {
            added: Vec::new(),
            removed: vec![bob.clone()],
            by: None,
            automatic: vec![bob],
        }),
        CoreEvent::MembersChanged {
            added: Vec::new(),
            removed: vec![bob_view.clone()],
            by: None,
            automatic: vec![bob_view],
        }
    );
    assert_eq!(map::event(Event::Removed), CoreEvent::Removed);
}

// spec: la-pipopipette/finishing-a-game-and-declaring-the-result
#[test]
fn a_finished_game_view_names_the_outcome_and_the_scores() {
    let event = |actor: &UserId, kind: EventKind| GameEvent {
        actor: actor.clone(),
        kind,
        accepted_at_ms: 0,
    };
    let (alice, bob) = (core_user("alice"), core_user("bob"));
    let mut events = vec![
        event(
            &alice,
            EventKind::Start {
                box_rows: 2,
                box_cols: 2,
                players: vec![alice.clone(), bob.clone()],
                open_seats: 0,
                move_timeout_ms: 0,
            },
        ),
        event(&bob, EventKind::Join),
    ];
    // Whoever is on turn draws the first legal edge, until the board is full.
    let core = loop {
        let game = Game::fold(&events);
        let view = GameView::from_game([5; 16], &game, &bob);
        if view.finished {
            break view;
        }
        let mover = view
            .player_on_turn
            .clone()
            .unwrap_or_else(|| panic!("on turn"));
        let edge = *view.legal_moves.first().unwrap_or_else(|| panic!("a move"));
        let move_number = game.next_move_number();
        events.push(event(&mover, EventKind::Move { move_number, edge }));
    };

    let view = map::game_view(core.clone());
    assert_eq!(view.game_id, vec![5; 16]);
    assert_eq!((view.box_rows, view.box_cols), (2, 2));
    assert_eq!(view.players, [user("alice"), user("bob")]);
    assert!(view.finished && view.you_are_player && !view.your_turn);
    assert_eq!(view.drawn.len(), 12);
    assert_eq!(view.boxes.len(), 4);
    let scores: Vec<_> = view
        .scores
        .iter()
        .map(|s| (map::user_id(&s.user), s.boxes))
        .collect();
    let core_scores: Vec<_> = core
        .scores
        .iter()
        .map(|s| (s.user.clone(), s.boxes))
        .collect();
    assert_eq!(scores, core_scores);
    let expected = match core.outcome {
        Some(GameOutcome::Winner(winner)) => GameOutcomeView::Winner {
            user: map::user(&winner),
        },
        Some(GameOutcome::Tie(users)) => GameOutcomeView::Tie {
            users: users.iter().map(map::user).collect(),
        },
        other => panic!("a full board is a win or a tie, got {other:?}"),
    };
    assert_eq!(view.outcome, Some(expected));
    let last = view.last_move.unwrap_or_else(|| panic!("a last move"));
    let core_last = core.last_move.unwrap_or_else(|| panic!("a core last move"));
    assert_eq!(last.mover, map::user(&core_last.mover));
    assert_eq!(last.yours, core_last.yours);
}

// spec: service-accounts/clients-learn-the-account-class-with-the-identity-key
#[test]
fn the_pinned_account_class_reaches_the_app() {
    assert_eq!(
        map::account_class(AccountClass::User),
        AccountClassView::User
    );
    assert_eq!(
        map::account_class(AccountClass::Referee),
        AccountClassView::Referee
    );
    assert_eq!(
        map::account_class(AccountClass::Unknown(9)),
        AccountClassView::Unknown
    );
}

// spec: service-accounts/server-refuses-service-accounts-outside-game-play
// spec: admin-roles/admin-sets-reach-only-version-6-apps
#[test]
fn a_service_account_and_an_old_app_have_their_own_kinds() {
    assert_eq!(
        kind(ClientError::ServiceAccount(core_user("referee"))),
        CoreErrorKind::ServiceAccount
    );
    assert_eq!(
        kind(ClientError::MemberAppTooOld),
        CoreErrorKind::MemberAppTooOld
    );
}

// spec: wire-transport/minimum-app-version-is-enforced
// spec: app-ui/update-nudge
#[test]
fn the_servers_update_refusal_has_its_own_kind_and_event() {
    let mut metadata = tonic::metadata::MetadataMap::new();
    metadata.insert(
        protocol::wire_transport::app_version::MIN_APP_VERSION_METADATA_KEY,
        "1.15.0".parse().expect("metadata value"),
    );
    let refusal = tonic::Status::with_metadata(tonic::Code::FailedPrecondition, "update", metadata);
    assert_eq!(
        kind(ClientError::Net(NetError::Rpc(refusal))),
        CoreErrorKind::UpdateRequired
    );
    assert_eq!(
        kind(ClientError::Net(NetError::Rpc(
            tonic::Status::failed_precondition("something else")
        ))),
        CoreErrorKind::Refused,
        "only the refusal that names the minimum"
    );
    assert_eq!(
        map::event(Event::UpdateRequired {
            min_app_version: "1.15.0".into()
        }),
        CoreEvent::UpdateRequired {
            min_app_version: "1.15.0".into()
        }
    );
}

// spec: polaroid-cards/a-card-flips-and-opens-its-link
// spec: polaroid-cards/every-card-has-its-own-tilt
#[test]
fn a_card_keeps_its_link_note_and_tilt() {
    let mut message = image_message("a song", Vec::new(), MediaState::Available);
    if let MessageBody::Image(image) = &mut message.body {
        image.card = Some(client::CardBody {
            link: Some(client::CardLink {
                url: "https://open.spotify.com/track/1".into(),
                host: "open.spotify.com".into(),
                plays: true,
            }),
            note: Some("for the drive home".into()),
            tilt_millidegrees: -2_500,
        });
    }
    let shown = map::message(message);
    let card = image_of(&shown.body).card.as_ref().expect("a card");
    let link = card.link.as_ref().expect("a link");
    assert_eq!(link.url, "https://open.spotify.com/track/1");
    assert_eq!(link.host, "open.spotify.com");
    assert!(link.plays);
    assert_eq!(card.note.as_deref(), Some("for the drive home"));
    assert_eq!(card.tilt_millidegrees, -2_500);
    assert_eq!(
        kind(ClientError::InvalidCardLink),
        CoreErrorKind::InvalidCardLink
    );
}

// spec: polaroid-cards/the-link-fills-in-the-card
#[test]
fn a_new_card_has_its_link_also_when_the_page_gave_nothing() {
    let song = "https://open.spotify.com/track/1";
    let shown = map::card_defaults(song, client::CardDefaults::default());
    assert_eq!((shown.caption, shown.picture), (None, None));
    let link = shown.link.expect("a link");
    assert_eq!(link.url, song);
    assert_eq!(link.host, "open.spotify.com");
    assert!(link.plays);

    let found = client::CardDefaults {
        caption: Some("A page".into()),
        picture: Some(vec![1]),
    };
    let shown = map::card_defaults("https://example.com/a", found);
    assert_eq!(shown.caption.as_deref(), Some("A page"));
    assert_eq!(shown.picture, Some(vec![1]));
    assert!(!shown.link.expect("a link").plays);
}

// spec: pet-reactions/the-reactor-s-own-pet
#[test]
fn reactions_carry_who_which_pose_and_which_pet() {
    use bridge::api::types::{PetSpecies, ReactionPose};
    let mut message = text_message("We got the tickets!", false, false);
    message.reactions = vec![
        client::Reaction {
            user: core_user("bob"),
            own: false,
            pose: client::pet::ReactionPose::ThumbsUp,
            species: Some(client::pet::PetSpecies::Raccoon),
        },
        client::Reaction {
            user: core_user("alice"),
            own: true,
            pose: client::pet::ReactionPose::Heart,
            species: None,
        },
    ];
    let shown = map::message(message).reactions;
    assert_eq!(shown[0].user.username, "bob");
    assert_eq!(shown[0].pose, ReactionPose::ThumbsUp);
    assert_eq!(shown[0].species, Some(PetSpecies::Raccoon));
    assert!(!shown[0].own);
    assert_eq!(shown[1].pose, ReactionPose::Heart);
    assert_eq!(shown[1].species, None);
    assert!(shown[1].own);
}

// spec: no-games/each-game-has-its-own-switch
#[test]
fn each_game_maps_to_its_own_switch() {
    use bridge::api::types::GameName;
    use client::GameSwitch;
    assert_eq!(
        map::game_switch(GameName::Pipopipette),
        GameSwitch::Pipopipette
    );
    assert_eq!(map::game_switch(GameName::Vyrds), GameSwitch::Vyrds);
}

// spec: vyrds-games/vyrds-payloads-are-bytes-to-vyajena
#[test]
fn a_vyrds_table_crosses_the_bridge_byte_for_byte() {
    use client::vyrds::table::VyrdsTableView;
    let view: Vec<u8> = (0..=255).collect();
    let table = map::vyrds_table(VyrdsTableView {
        move_number: 7,
        view: view.clone(),
        own: true,
        ruleset: vec![0, 255, 0],
        refusal: vec![9; 3],
        move_waiting: true,
    });
    assert_eq!(table.move_number, 7);
    assert_eq!(table.view, view);
    assert!(table.own);
    assert_eq!(table.ruleset, [0, 255, 0]);
    assert_eq!(table.refusal, [9; 3]);
    assert!(table.move_waiting);
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
#[test]
fn vyrds_seats_cross_the_bridge_with_their_users_in_order() {
    use bridge::api::types::VyrdsSeatPhase;
    use client::engine::step::game_exit::GameExit;
    use client::vyrds::seats::{SeatPhase, VyrdsSeatsView};
    let empty = |phase| VyrdsSeatsView {
        game_id: [5; 16],
        phase,
        starter: None,
        joined: Vec::new(),
        waiting_for: Vec::new(),
        declined: Vec::new(),
        order: Vec::new(),
        you_can_join: false,
        you_can_begin: false,
        you_are_player: false,
        exit: GameExit::None,
        cleared: false,
        you_left: false,
    };
    let seats = map::vyrds_seats(VyrdsSeatsView {
        starter: Some(core_user("alice")),
        joined: vec![core_user("alice"), core_user("bob")],
        waiting_for: vec![core_user("carol")],
        declined: vec![core_user("dave")],
        you_can_begin: true,
        ..empty(SeatPhase::Waiting)
    });
    assert_eq!(seats.game_id, [5; 16]);
    assert_eq!(seats.phase, VyrdsSeatPhase::Waiting);
    assert_eq!(seats.starter, Some(user("alice")));
    assert_eq!(seats.joined, [user("alice"), user("bob")]);
    assert_eq!(seats.waiting_for, [user("carol")]);
    assert_eq!(seats.declined, [user("dave")]);
    assert!(seats.order.is_empty());
    assert!(seats.you_can_begin);
    assert!(!seats.you_can_join);
    assert_eq!(
        map::vyrds_seats(empty(SeatPhase::Active)).phase,
        VyrdsSeatPhase::Active
    );
    assert_eq!(
        map::vyrds_seats(empty(SeatPhase::Cancelled)).phase,
        VyrdsSeatPhase::Cancelled
    );
}

// spec: game-exit/every-game-has-a-way-out-on-this-device
#[test]
fn a_games_way_out_crosses_the_bridge() {
    use bridge::api::types::GameExitView;
    use client::engine::step::game_exit::{ClearedAs, GameExit, VyrdsFacts};
    use client::vyrds::seats::VyrdsSeatsView;
    use protocol::vyrds_games::{Seats, VyrdsStart};
    let players = [core_user("alice"), core_user("bob")];
    let Some(seats) = Seats::open(
        &players[0],
        &VyrdsStart {
            players: &players,
            open_seats: 0,
            box_rows: 0,
            box_cols: 0,
            move_timeout_ms: 0,
        },
    ) else {
        panic!("the seats open");
    };
    let facts = VyrdsFacts {
        opened: false,
        ended: false,
        cleared: None,
    };
    let view = |facts| {
        map::vyrds_seats(VyrdsSeatsView::from_seats(
            [5; 16],
            &seats,
            &players[1],
            facts,
        ))
    };
    let invited = view(facts);
    assert_eq!(invited.exit, GameExitView::Decline);
    assert!(!invited.cleared && !invited.you_left);
    let left = view(VyrdsFacts {
        cleared: Some(ClearedAs::LeftUnopened),
        ..facts
    });
    assert_eq!(left.exit, GameExitView::None);
    assert!(left.cleared && left.you_left);
    for (core, dart) in [
        (GameExit::Cancel, GameExitView::Cancel),
        (GameExit::Leave, GameExitView::Leave),
        (GameExit::Resign, GameExitView::Resign),
        (GameExit::Hide, GameExitView::HideGame),
    ] {
        let seats = VyrdsSeatsView {
            exit: core,
            ..VyrdsSeatsView::from_seats([5; 16], &seats, &players[1], facts)
        };
        assert_eq!(map::vyrds_seats(seats).exit, dart);
    }
}

// spec: vyrds-games/racks-stay-in-the-core-and-on-their-owner-s-screen
#[test]
fn the_bridge_s_api_hands_out_no_key_and_no_referee_call() {
    let api = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/api");
    let mut read = 0;
    for entry in std::fs::read_dir(&api).expect("the api folder") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let source = std::fs::read_to_string(&path).expect("a source file");
        for forbidden in [
            "private_key",
            "DeviceKeyPair",
            "device_key",
            "vyrds_inbox",
            "send_vyrds_answer",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} names `{forbidden}`",
                path.display()
            );
        }
        read += 1;
    }
    assert!(read > 0, "no api source was read");
}
