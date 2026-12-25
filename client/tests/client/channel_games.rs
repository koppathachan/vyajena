//! Games in channels on the device (change `channel-games`): which received
//! events a channel keeps, and how the archive and a removal end its games.
//! Fast: the pure rules and the store, no server.

use client::UserId;
use client::engine::step::hidden::{ChannelEventFacts, channel_start_allowed, keeps_channel_event};
use client::games::GameAction;
use client::games::content::{DecodedGameEvent, GameKind};
use client::games::engine::GameResult;
use client::keystore::MemoryKeyStore;
use client::store::{DirectoryEntry, Store};

const MUSIC: [u8; 16] = [1; 16];
const FILMS: [u8; 16] = [2; 16];
const HUB: [u8; 16] = [3; 16];
const FIRST: [u8; 16] = [8; 16];
const SECOND: [u8; 16] = [9; 16];

fn now() -> std::time::SystemTime {
    std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000)
}

fn u(name: &str) -> UserId {
    UserId::new(name, "chat")
}

fn directory(archived: bool) -> Vec<DirectoryEntry> {
    vec![DirectoryEntry {
        channel_id: MUSIC,
        name: "music".into(),
        archived,
    }]
}

struct Fixture {
    store: Store,
    music: i64,
    films: i64,
    hub: i64,
    _dir: tempfile::TempDir,
}

fn fixture() -> Fixture {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let hub = store
        .set_channels_group_joined(&HUB, now(), 0)
        .expect("the channels group");
    store
        .merge_channel_directory(&directory(false), now())
        .expect("directory");
    let chat = |id| store.ensure_channel(id, now()).expect("channel").chat;
    let (music, films) = (chat(&MUSIC), chat(&FILMS));
    Fixture {
        store,
        music,
        films,
        hub,
        _dir: dir,
    }
}

impl Fixture {
    fn record(&self, chat: i64, seq: u64, from: &str, game_id: [u8; 16], action: GameAction) {
        self.store
            .mark_hidden_game(chat, &game_id)
            .expect("mark hidden");
        self.store
            .record_game_event(
                chat,
                seq,
                &u(from).to_string(),
                0,
                &DecodedGameEvent {
                    game_id,
                    kind: GameKind::Pipopipette,
                    action,
                },
            )
            .expect("record");
    }

    /// Alice starts at `seq` with one open seat and Bob claims it at `seq + 1`.
    fn play(&self, chat: i64, seq: u64, game_id: [u8; 16]) {
        let start = GameAction::Start {
            box_rows: 2,
            box_cols: 2,
            players: vec![u("alice")],
            open_seats: 1,
            move_timeout_ms: 0,
        };
        self.record(chat, seq, "alice", game_id, start);
        self.record(chat, seq + 1, "bob", game_id, GameAction::Join);
    }

    fn result(&self, chat: i64, game_id: [u8; 16]) -> Option<GameResult> {
        self.store
            .game(chat, &game_id)
            .expect("read")
            .expect("game")
            .result()
    }
}

// spec: channels/games-in-a-channel
// spec: channels/channel-games-have-open-seats-only
#[test]
fn a_channel_keeps_only_events_that_name_it_and_nobody_else() {
    let kept = ChannelEventFacts {
        names_channel: true,
        start_allowed: true,
        archived_seq: None,
        server_seq: 10,
    };
    assert!(keeps_channel_event(kept));
    assert!(!keeps_channel_event(ChannelEventFacts {
        names_channel: false,
        ..kept
    }));
    assert!(!keeps_channel_event(ChannelEventFacts {
        start_allowed: false,
        ..kept
    }));
    assert!(channel_start_allowed(&[u("alice")], &u("alice")));
    assert!(!channel_start_allowed(
        &[u("alice"), u("carol")],
        &u("alice")
    ));
}

// spec: channels/archiving-a-channel-voids-its-unfinished-games
#[test]
fn an_archive_cancels_what_is_unfinished_at_its_place_in_the_order() {
    let f = fixture();
    f.play(f.music, 10, FIRST);
    f.record(f.music, 12, "bob", FIRST, GameAction::Resign);
    f.play(f.music, 13, SECOND);
    f.play(f.films, 15, SECOND);

    // The admin's own device archives before the server accepted the directory.
    f.store
        .merge_channel_directory(&directory(true), now())
        .expect("archive");
    assert_eq!(f.result(f.music, SECOND), Some(GameResult::Void));

    assert_eq!(
        f.store
            .mark_channels_archived(&directory(true), 20)
            .expect("mark"),
        [f.music]
    );
    assert_eq!(
        f.store
            .mark_channels_archived(&directory(true), 30)
            .expect("mark"),
        Vec::<i64>::new(),
        "the directory is sent again after every add; the first one counts"
    );
    f.record(f.music, 21, "bob", SECOND, GameAction::Resign);
    assert_eq!(
        f.result(f.music, SECOND),
        Some(GameResult::Void),
        "nothing after the archive decides it"
    );
    assert_eq!(
        f.result(f.music, FIRST),
        Some(GameResult::Winner(u("alice"))),
        "a finished game keeps its result"
    );
    assert_eq!(f.result(f.films, SECOND), None, "#films goes on");
    assert!(!keeps_channel_event(ChannelEventFacts {
        names_channel: true,
        start_allowed: true,
        archived_seq: f.store.channel_archive_seq(f.music).expect("seq"),
        server_seq: 21,
    }));
}

// spec: hidden-game-groups/removal-from-a-game-group-never-decides-a-game
// spec: channels/games-in-a-channel
#[test]
fn a_removal_from_the_shared_game_group_cancels_games_in_every_channel() {
    let f = fixture();
    f.play(f.music, 10, FIRST);
    f.play(f.films, 12, SECOND);
    f.store
        .mark_game_removal(f.hub, &u("bob").to_string(), 20)
        .expect("removal");
    assert_eq!(f.result(f.music, FIRST), Some(GameResult::Void));
    assert_eq!(f.result(f.films, SECOND), Some(GameResult::Void));
}

// spec: hidden-game-groups/a-late-link-loses-no-game
#[test]
fn a_removal_recorded_before_the_link_still_cancels_after_it() {
    const UNLINKED: i64 = 77;
    let f = fixture();
    f.play(f.music, 10, FIRST);
    f.store
        .mark_game_removal(UNLINKED, &u("bob").to_string(), 12)
        .expect("removal");
    assert_eq!(f.result(f.music, FIRST), None, "not known in the chat yet");
    f.store.move_game_removals(UNLINKED, f.hub).expect("move");
    assert_eq!(f.result(f.music, FIRST), Some(GameResult::Void));
}

// spec: game-push/a-game-push-opens-its-game-group
#[test]
fn a_game_push_opens_the_channel_of_the_players_newest_game() {
    let f = fixture();
    let latest = |name| f.store.latest_channel_game_chat(&u(name)).expect("latest");
    assert_eq!(latest("bob"), None);
    f.play(f.music, 10, FIRST);
    assert_eq!(latest("bob"), Some(f.music));
    f.play(f.films, 12, SECOND);
    assert_eq!(latest("bob"), Some(f.films));
    f.record(f.music, 20, "bob", FIRST, GameAction::Resign);
    assert_eq!(latest("alice"), Some(f.music));
    assert_eq!(latest("carol"), None, "a spectator has no game push");
}
