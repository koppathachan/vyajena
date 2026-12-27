//! vyrds-games: the seats of a Vyrds game and the device key end to end: two
//! servers joined by a federation link, the chat server listing the kinds its
//! referee plays, two players and the connected referee account (change
//! `vyrds-games`).

use std::time::Duration;

use crate::referee::{Referee, players_on_a_server_playing};
use crate::support::Check;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;
use client::engine::step::game_exit::GameExit;
use client::games::content::{GameAction, GameKind};
use client::messaging::{self, Decoded};
use client::store::{Store, VyrdsInboxBody};
use client::vyrds::seal::{
    Ask, DeviceKeyPair, FromReferee, Party, Reply, Request, new_device_key, open_request,
    seal_reply,
};
use client::vyrds::seats::VyrdsSeatsView;
use client::{ChatId, ClientError, Event, GameSetup, GameSwitch, MessageBody, UserId};
use protocol::vyrds_games::{SeatPhase, VYRDS_REQUEST_PADDED_BYTES};
use vyrds_proto::{Message as _, v1};
use zeroize::Zeroizing;

const BOTH_GAMES: &[&str] = &["pipopipette", "vyrds"];

async fn wait_vyrds_offered(device: &Device) {
    device
        .wait_until("the server lists Vyrds", |c| {
            c.game_offered(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;
}

async fn wait_outbox_empty(device: &Device) {
    device
        .wait_until("the outbox is empty", |c| {
            c.has_unsent().is_ok_and(|unsent| !unsent)
        })
        .await;
}

async fn until(what: &str, mut f: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while !f() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for {what}"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

/// The test's stand-in for the referee daemon on the referee's core: it
/// announces a key, reads the keys and requests the players send, and answers
/// with whatever views the test names. It knows nothing of Vyrds itself: the
/// views are bytes the test makes up.
struct Judge<'a> {
    referee: &'a Referee,
    key: DeviceKeyPair,
    chat: ChatId,
    group_id: Vec<u8>,
    device_keys: Vec<(UserId, Vec<u8>, Vec<u8>)>,
    requests: Vec<(UserId, Vec<u8>, Request)>,
    unreadable: usize,
}

impl<'a> Judge<'a> {
    /// The referee in the DM's game group, its hello sent.
    async fn seated(referee: &'a Referee) -> Self {
        let chat = referee.game_group().await;
        let key = new_device_key().check("the referee's key");
        until("the referee is named and says hello", || {
            referee
                .client
                .send_referee_hello(chat, &key.public_key, &[7u8; 8])
                .check("hello")
        })
        .await;
        Self {
            referee,
            key,
            chat,
            group_id: referee.client.chat_group_id(chat).check("group id"),
            device_keys: Vec::new(),
            requests: Vec::new(),
            unreadable: 0,
        }
    }

    /// Takes what arrived in the inbox.
    fn read(&mut self) {
        let inbox = self.referee.client.vyrds_inbox(100).check("inbox");
        let Some(last) = inbox.last().map(|item| item.id) else {
            return;
        };
        for item in inbox {
            let user = UserId::parse(&item.sender_user).expect("a user id");
            match item.body {
                VyrdsInboxBody::DeviceKey(key) => {
                    self.device_keys
                        .retain(|(_, device, _)| *device != item.sender_device);
                    self.device_keys.push((user, item.sender_device, key));
                }
                VyrdsInboxBody::Request(sealed) => {
                    let sender = Party {
                        group_id: &self.group_id,
                        user: &user,
                        device: &item.sender_device,
                    };
                    match open_request(&self.key.private_key, &sender, &sealed) {
                        Ok(request) => self.requests.push((user, item.sender_device, request)),
                        Err(_) => self.unreadable += 1,
                    }
                }
            }
        }
        self.referee.client.take_vyrds_inbox(last).check("take");
    }

    async fn wait_keys(&mut self, count: usize) {
        until("the players' device keys", || {
            self.read();
            self.device_keys.len() >= count
        })
        .await;
    }

    async fn next_request(&mut self) -> (UserId, Vec<u8>, Request) {
        until("a request to the referee", || {
            self.read();
            !self.requests.is_empty()
        })
        .await;
        self.requests.remove(0)
    }

    /// The next move asked for. A device that has no view of its own asks for
    /// one too; such a sync request is no move.
    async fn next_move(&mut self) -> (UserId, Vec<u8>, Request) {
        loop {
            let next = self.next_request().await;
            if next.2.ask != Ask::Sync {
                return next;
            }
        }
    }

    /// Sends one answer: the table with no rack and one part per named
    /// device, each sealed to the key that device posted.
    fn answer(
        &self,
        game_id: [u8; 16],
        move_number: u32,
        public_view: &[u8],
        parts: &[(&Device, Reply)],
    ) {
        let sealed = parts
            .iter()
            .map(|(device, reply)| {
                let id = device.device_id();
                let (user, _, key) = self
                    .device_keys
                    .iter()
                    .find(|(_, device, _)| *device == id)
                    .expect("the device posted its key");
                let to = Party {
                    group_id: &self.group_id,
                    user,
                    device: &id,
                };
                seal_reply(key, &to, &game_id, reply).check("seal a part")
            })
            .collect();
        let answer = FromReferee {
            game_id: game_id.to_vec(),
            move_number,
            public_view: public_view.to_vec(),
            sealed,
            ruleset: Vec::new(),
        };
        assert!(
            self.referee
                .client
                .send_vyrds_answer(self.chat, &answer)
                .check("answer")
        );
    }
}

/// A `vyrds.v1` view of a two-seat game with `moves` accepted moves and
/// `rack` as its rack: the table for everyone when `rack` is empty.
fn table(game_id: [u8; 16], moves: u32, rack: &[&str]) -> Vec<u8> {
    v1::GameView {
        game_id: game_id.to_vec(),
        state: v1::GameState::Active.into(),
        seats: vec![
            v1::Seat {
                joined: true,
                ..Default::default()
            };
            2
        ],
        rack: rack
            .iter()
            .map(|letter| v1::Tile {
                letter: (*letter).to_owned(),
                blank: false,
            })
            .collect(),
        move_number: moves,
        ..Default::default()
    }
    .encode_to_vec()
}

fn reply(request_id: &[u8], view: &[u8], refusal: &[u8], ruleset: &[u8]) -> Reply {
    Reply {
        request_id: request_id.to_vec(),
        view: Zeroizing::new(view.to_vec()),
        refusal: refusal.to_vec(),
        ruleset: ruleset.to_vec(),
    }
}

async fn wait_referee_ready(device: &Device, chat: ChatId) {
    device
        .wait_until("the referee's hello", |c| {
            c.vyrds_referee_ready(chat).unwrap_or(false)
        })
        .await;
}

/// Waits until `device` holds `view` as the game's view at `move_number`.
async fn wait_view(
    device: &Device,
    chat: ChatId,
    game_id: [u8; 16],
    move_number: u32,
    view: &[u8],
) {
    device
        .wait_until("the referee's answer", |c| {
            c.vyrds_table(chat, game_id)
                .ok()
                .flatten()
                .is_some_and(|table| table.move_number == move_number && table.view == view)
        })
        .await;
}

/// The `server_seq` of each accepted own message of `device` in `chat` whose
/// body `pick` takes, read from a second handle on its database.
fn own_seqs(device: &Device, chat: ChatId, pick: impl Fn(&Decoded) -> bool) -> Vec<u64> {
    Store::open(&device.data_dir().join(client::DATABASE_FILE), &device.keys)
        .check("open the device's store")
        .history_page_in(chat.0, 0, usize::MAX)
        .check("rows")
        .into_iter()
        .filter(|row| row.outgoing && pick(&messaging::decode(&row.content).body))
        .filter_map(|row| row.server_seq)
        .collect()
}

fn is_device_key(body: &Decoded) -> bool {
    matches!(body, Decoded::VyrdsDeviceKey(_))
}

fn is_vyrds(action: GameAction) -> impl Fn(&Decoded) -> bool {
    move |body| {
        matches!(body, Decoded::GameEvent(event)
            if event.kind == GameKind::Vyrds && event.action == action)
    }
}

/// A second device of `identity`'s user, linked, started and in the lobby.
async fn linked(identity: &Device) -> Device {
    let mut second = Device::new().await;
    let request = second.client.link_request().await.check("link request");
    let approval = identity
        .client
        .approve_link(&request)
        .await
        .check("approve");
    second
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    second.client.start().await.check("start");
    second
        .wait_event("joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    second
}

/// The hidden game group of `parent` on `device`, once it joined it.
async fn game_group_of(device: &Device, parent: ChatId) -> ChatId {
    let find = |c: &client::Client| {
        c.game_group_chats().ok().and_then(|chats| {
            chats
                .into_iter()
                .find(|chat| c.game_group_parent(*chat).ok().flatten() == Some(parent))
        })
    };
    device
        .wait_until("the chat's hidden game group", |c| find(c).is_some())
        .await;
    find(&device.client).expect("the hidden game group")
}

// spec: vyrds-games/seats-are-filled-with-the-game-events
// spec: vyrds-games/a-device-announces-its-vyrds-key
// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[tokio::test(flavor = "multi_thread")]
async fn a_vyrds_game_fills_its_seats_and_each_device_posts_its_key() {
    let (_chat, _game, akira, bob, referee) = players_on_a_server_playing(BOTH_GAMES).await;
    for device in [&akira, &bob] {
        wait_vyrds_offered(device).await;
        assert!(
            device
                .client
                .game_offered(GameSwitch::Pipopipette)
                .check("Pipopipette"),
        );
    }
    let tablet = linked(&bob).await;
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");
    for device in [&akira, &bob] {
        device
            .client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    tablet
        .wait_until("bob's tablet adopts Vyrds as on", |c| {
            c.plays(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;

    let game_id = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    let _judge = Judge::seated(&referee).await;
    bob.wait_until("the invite reaches bob", |c| {
        c.vyrds_game(bob_dm, game_id)
            .ok()
            .flatten()
            .is_some_and(|seats| seats.you_can_join)
    })
    .await;
    wait_referee_ready(&bob, bob_dm).await;
    let bob_group = game_group_of(&bob, bob_dm).await;
    assert!(
        own_seqs(&bob, bob_group, is_device_key).is_empty(),
        "an invitee who has not answered posts no key",
    );
    assert!(
        bob.client
            .game_state(bob_dm, game_id)
            .check("state")
            .is_none(),
        "a Vyrds start defines no Pipopipette game",
    );
    assert!(
        !bob.client
            .games_in_chat(bob_dm)
            .check("games")
            .contains(&game_id),
    );

    bob.client.join_vyrds_game(bob_dm, game_id).check("join");
    let order = vec![akira.user(), bob.user()];
    for (device, chat) in [(&akira, akira_dm), (&bob, bob_dm)] {
        device
            .wait_until("the game is active", |c| {
                c.vyrds_game(chat, game_id)
                    .ok()
                    .flatten()
                    .is_some_and(|seats| {
                        seats.phase == SeatPhase::Active
                            && seats.order == order
                            && seats.you_are_player
                    })
            })
            .await;
    }
    // vyrds-games: A Vyrds game shows like any game and opens its own board.
    // The start is the game's one entry in the chat; a join or a begin is none.
    for (device, chat) in [(&akira, akira_dm), (&bob, bob_dm)] {
        let cards: Vec<_> = device
            .client
            .history_in(chat, 50)
            .check("history")
            .into_iter()
            .filter_map(|message| match message.body {
                MessageBody::Game {
                    game_id: id,
                    result,
                    kind,
                } => Some((id, result, kind)),
                _ => None,
            })
            .collect();
        assert_eq!(
            cards,
            [(game_id, false, client::games::GameKind::Vyrds)],
            "one start entry and nothing for the other seat events",
        );
    }
    // The start reached the invited device as that entry and as a change of
    // the game, which is what the app lists its Vyrds games by.
    let events = bob.events();
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Message(message) if matches!(
            message.body,
            MessageBody::Game { game_id: id, result: false, .. } if id == game_id
        )
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::GameChanged { game_id: id, .. } if *id == game_id
    )));

    // Bob's phone knew the referee's key when he joined: its key went first.
    wait_outbox_empty(&bob).await;
    let keys = own_seqs(&bob, bob_group, is_device_key);
    let joins = own_seqs(&bob, bob_dm, is_vyrds(GameAction::Join));
    assert_eq!(keys.len(), 1, "one key");
    assert_eq!(joins.len(), 1, "one join");
    assert!(keys[0] < joins[0], "the key goes before the join");

    // Bob's tablet saw his phone's join: it posts its own key.
    let tablet_dm = tablet
        .client
        .open_dm(&akira.user())
        .await
        .check("the tablet's dm");
    let tablet_group = game_group_of(&tablet, tablet_dm).await;
    tablet
        .wait_until("the tablet's key is posted", |_| {
            own_seqs(&tablet, tablet_group, is_device_key).len() == 1
        })
        .await;
    assert!(
        own_seqs(&tablet, tablet_dm, is_vyrds(GameAction::Join)).is_empty(),
        "the tablet sends no second join",
    );

    // Akira's chat had no game group, and so no referee, when she started:
    // her key follows the referee's hello.
    let akira_group = game_group_of(&akira, akira_dm).await;
    akira
        .wait_until("akira's key is posted", |_| {
            own_seqs(&akira, akira_group, is_device_key).len() == 1
        })
        .await;
    wait_outbox_empty(&akira).await;
    assert_eq!(own_seqs(&akira, akira_group, is_device_key).len(), 1);
}

// spec: vyrds-games/only-vyrds-players-are-offered-and-invited
#[tokio::test(flavor = "multi_thread")]
async fn an_invitee_with_vyrds_off_declines_once_and_cannot_start() {
    let (_chat, _game, akira, bob, _referee) = players_on_a_server_playing(BOTH_GAMES).await;
    wait_vyrds_offered(&akira).await;
    wait_vyrds_offered(&bob).await;
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");
    akira
        .client
        .set_game_on(GameSwitch::Vyrds, true)
        .check("akira turns Vyrds on");
    assert!(
        matches!(
            bob.client.start_vyrds_game(bob_dm, &[akira.user()]),
            Err(ClientError::GamesOff)
        ),
        "Bob never turned Vyrds on",
    );

    // Akira's device names Bob anyway, as an older picker would.
    let game_id = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    akira
        .wait_until("bob's device declined", |c| {
            c.vyrds_game(akira_dm, game_id)
                .ok()
                .flatten()
                .is_some_and(|seats| {
                    seats.phase == SeatPhase::Cancelled && seats.declined == vec![bob.user()]
                })
        })
        .await;
    wait_outbox_empty(&bob).await;
    assert_eq!(
        own_seqs(&bob, bob_dm, is_vyrds(GameAction::Resign)).len(),
        1,
        "one resign",
    );
    let bob_group = game_group_of(&bob, bob_dm).await;
    assert!(
        own_seqs(&bob, bob_group, is_device_key).is_empty(),
        "no key from a device whose user does not play Vyrds",
    );
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[tokio::test(flavor = "multi_thread")]
async fn a_referee_that_lists_no_kinds_plays_pipopipette_alone() {
    let (_chat, _game, akira, bob, _referee) = players_on_a_server_playing(&[]).await;
    assert!(
        akira
            .client
            .game_offered(GameSwitch::Pipopipette)
            .check("Pipopipette"),
    );
    assert!(!akira.client.game_offered(GameSwitch::Vyrds).check("Vyrds"));
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    akira
        .client
        .set_game_on(GameSwitch::Vyrds, true)
        .check("the setting itself is the user's");
    assert!(matches!(
        akira.client.start_vyrds_game(akira_dm, &[bob.user()]),
        Err(ClientError::InvalidGame(_))
    ));
}

// spec: vyrds-games/vyrds-is-offered-only-when-the-referee-plays-it
#[tokio::test(flavor = "multi_thread")]
async fn a_server_with_no_referee_offers_no_game() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    assert!(
        !admin
            .client
            .game_offered(GameSwitch::Pipopipette)
            .check("Pipopipette"),
    );
    assert!(!admin.client.game_offered(GameSwitch::Vyrds).check("Vyrds"));
}

// spec: vyrds-games/a-device-announces-its-vyrds-key
#[tokio::test(flavor = "multi_thread")]
async fn logout_deletes_the_device_key() {
    use client::keystore::{KeyName, KeyStore};
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    client::vyrds::device_key::device_key(&bob.keys).check("made on first use");
    assert!(
        bob.keys
            .get(KeyName::VyrdsDeviceKey)
            .check("key store")
            .is_some(),
    );

    bob.client.logout().await.check("logout");
    assert!(
        bob.keys
            .get(KeyName::VyrdsDeviceKey)
            .check("key store")
            .is_none(),
        "logout deletes the private key",
    );
}

// spec: vyrds-games/moves-go-sealed-to-the-referee
// spec: vyrds-games/the-game-waits-for-the-referee
// spec: vyrds-games/the-referee-is-the-judge-of-a-vyrds-game
// spec: vyrds-games/a-rack-reaches-only-its-player-s-devices
// spec: vyrds-games/a-refused-move-stays-between-the-player-and-the-referee
// spec: vyrds-games/a-late-device-gets-its-view-by-asking
#[tokio::test(flavor = "multi_thread")]
async fn a_move_counts_only_after_the_referee_answers() {
    let (_chat, _game, akira, bob, referee) = players_on_a_server_playing(BOTH_GAMES).await;
    wait_vyrds_offered(&akira).await;
    wait_vyrds_offered(&bob).await;
    let tablet = linked(&bob).await;
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");
    for device in [&akira, &bob] {
        device
            .client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    tablet
        .wait_until("bob's tablet adopts Vyrds as on", |c| {
            c.plays(GameSwitch::Vyrds).unwrap_or(false)
        })
        .await;
    let tablet_dm = tablet
        .client
        .open_dm(&akira.user())
        .await
        .check("the tablet's dm");

    let game = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    let mut judge = Judge::seated(&referee).await;
    bob.wait_until("the invite reaches bob", |c| {
        c.vyrds_game(bob_dm, game)
            .ok()
            .flatten()
            .is_some_and(|seats| seats.you_can_join)
    })
    .await;
    wait_referee_ready(&bob, bob_dm).await;
    bob.client.join_vyrds_game(bob_dm, game).check("join");
    akira
        .wait_until("the game is active", |c| {
            c.vyrds_game(akira_dm, game)
                .ok()
                .flatten()
                .is_some_and(|seats| seats.phase == SeatPhase::Active)
        })
        .await;
    assert!(
        matches!(
            akira.client.send_vyrds_move(akira_dm, game, b"too early"),
            Err(ClientError::InvalidGame(_))
        ),
        "no move before the referee dealt",
    );

    // The deal: a part for Akira's phone and for Bob's phone, none for his
    // tablet.
    judge.wait_keys(3).await;
    judge.answer(
        game,
        0,
        &table(game, 0, &[]),
        &[
            (&akira, reply(b"", b"akira-rack-0", b"", b"rules")),
            (&bob, reply(b"", b"bob-rack-0", b"", b"rules")),
        ],
    );
    wait_view(&akira, akira_dm, game, 0, b"akira-rack-0").await;
    wait_view(&bob, bob_dm, game, 0, b"bob-rack-0").await;
    let dealt = akira
        .client
        .vyrds_table(akira_dm, game)
        .check("table")
        .expect("the game");
    assert!(dealt.own);
    assert_eq!(dealt.ruleset, b"rules");
    assert!(!dealt.move_waiting);

    // The tablet got the table and no rack, so it asks; the answer is sealed
    // to it alone.
    let (asker, asker_device, sync) = judge.next_request().await;
    assert_eq!(asker, bob.user());
    assert_eq!(asker_device, tablet.device_id());
    assert!(sync.ask == Ask::Sync);
    judge.answer(
        game,
        0,
        b"",
        &[(
            &tablet,
            reply(&sync.request_id, b"bob-rack-0", b"", b"rules"),
        )],
    );
    wait_view(&tablet, tablet_dm, game, 0, b"bob-rack-0").await;
    assert_eq!(
        akira
            .client
            .vyrds_table(akira_dm, game)
            .check("table")
            .expect("the game")
            .view,
        b"akira-rack-0",
        "an answer to Bob's tablet changes nothing for Akira",
    );

    // Akira moves: nothing counts until the referee answers.
    akira
        .client
        .send_vyrds_move(akira_dm, game, b"place cat")
        .check("move");
    let waiting = akira
        .client
        .vyrds_table(akira_dm, game)
        .check("table")
        .expect("the game");
    assert!(waiting.move_waiting);
    assert_eq!(waiting.move_number, 0);
    assert_eq!(waiting.view, b"akira-rack-0");
    assert!(
        matches!(
            akira.client.send_vyrds_move(akira_dm, game, b"place dog"),
            Err(ClientError::InvalidGame(_))
        ),
        "no second move for the turn",
    );
    assert!(
        matches!(
            tablet.client.send_vyrds_move(tablet_dm, game, &[0u8; 600]),
            Err(ClientError::Vyrds(_))
        ),
        "a move that does not fit the padded request is not sent",
    );
    let (mover, _, request) = judge.next_request().await;
    assert_eq!(mover, akira.user());
    assert_eq!(request.move_number, 0);
    assert!(request.ask == Ask::Move(b"place cat".to_vec()));
    judge.answer(
        game,
        1,
        &table(game, 1, &[]),
        &[
            (
                &akira,
                reply(&request.request_id, b"akira-rack-1", b"", b""),
            ),
            (&bob, reply(b"", b"bob-rack-1", b"", b"")),
            (&tablet, reply(b"", b"bob-rack-1", b"", b"")),
        ],
    );
    wait_view(&akira, akira_dm, game, 1, b"akira-rack-1").await;
    wait_view(&bob, bob_dm, game, 1, b"bob-rack-1").await;
    wait_view(&tablet, tablet_dm, game, 1, b"bob-rack-1").await;
    assert!(
        !akira
            .client
            .vyrds_table(akira_dm, game)
            .check("table")
            .expect("the game")
            .move_waiting
    );

    // Bob's move is refused: only his devices hear of it.
    bob.client
        .send_vyrds_move(bob_dm, game, b"place zzz")
        .check("move");
    let (mover, _, request) = judge.next_request().await;
    assert_eq!(mover, bob.user());
    assert_eq!(request.move_number, 1);
    judge.answer(
        game,
        1,
        b"",
        &[(
            &bob,
            reply(&request.request_id, b"bob-rack-1", b"not a word", b""),
        )],
    );
    bob.wait_until("the refusal", |c| {
        c.vyrds_table(bob_dm, game)
            .ok()
            .flatten()
            .is_some_and(|table| table.refusal == b"not a word" && !table.move_waiting)
    })
    .await;
    let after = akira
        .client
        .vyrds_table(akira_dm, game)
        .check("table")
        .expect("the game");
    assert_eq!(after.move_number, 1);
    assert_eq!(after.view, b"akira-rack-1");
    assert!(after.refusal.is_empty());
    assert_eq!(judge.unreadable, 0);

    // Every request has one size, whatever it asks.
    wait_outbox_empty(&akira).await;
    wait_outbox_empty(&tablet).await;
    let sizes = |device: &Device, group: ChatId| -> Vec<usize> {
        Store::open(&device.data_dir().join(client::DATABASE_FILE), &device.keys)
            .check("open the device's store")
            .history_page_in(group.0, 0, usize::MAX)
            .check("rows")
            .into_iter()
            .filter_map(|row| match messaging::decode(&row.content).body {
                Decoded::VyrdsToReferee(sealed) if row.outgoing => Some(sealed.ciphertext.len()),
                _ => None,
            })
            .collect()
    };
    let akira_group = game_group_of(&akira, akira_dm).await;
    let tablet_group = game_group_of(&tablet, tablet_dm).await;
    let move_sizes = sizes(&akira, akira_group);
    let sync_sizes = sizes(&tablet, tablet_group);
    assert_eq!(move_sizes.len(), 1);
    assert_eq!(sync_sizes.len(), 1);
    assert_eq!(move_sizes, sync_sizes);
    assert!(move_sizes[0] > VYRDS_REQUEST_PADDED_BYTES);
}

/// Akira and Bob with Vyrds on, Akira's game with Bob active, and the referee
/// in its game group with both device keys.
async fn an_active_game<'a>(
    akira: &Device,
    bob: &Device,
    referee: &'a Referee,
) -> (ChatId, ChatId, [u8; 16], Judge<'a>) {
    wait_vyrds_offered(akira).await;
    wait_vyrds_offered(bob).await;
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");
    for device in [akira, bob] {
        device
            .client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    let game = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    let mut judge = Judge::seated(referee).await;
    bob.wait_until("the invite reaches bob", |c| {
        c.vyrds_game(bob_dm, game)
            .ok()
            .flatten()
            .is_some_and(|seats| seats.you_can_join)
    })
    .await;
    wait_referee_ready(bob, bob_dm).await;
    bob.client.join_vyrds_game(bob_dm, game).check("join");
    akira
        .wait_until("the game is active", |c| {
            c.vyrds_game(akira_dm, game)
                .ok()
                .flatten()
                .is_some_and(|seats| seats.phase == SeatPhase::Active)
        })
        .await;
    judge.wait_keys(2).await;
    (akira_dm, bob_dm, game, judge)
}

// spec: vyrds-games/the-public-view-carries-no-rack
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_whose_public_view_holds_a_rack_is_dropped_whole() {
    let (_chat, _game, akira, bob, referee) = players_on_a_server_playing(BOTH_GAMES).await;
    let (akira_dm, _bob_dm, game, judge) = an_active_game(&akira, &bob, &referee).await;

    // A later move number, a rack in the table for everyone, and a part for
    // Akira: had any of it been kept, the honest answer below would be older
    // and dropped.
    judge.answer(
        game,
        5,
        &table(game, 5, &["Q", "Z"]),
        &[(&akira, reply(b"", b"akira-rack-5", b"", b"rules"))],
    );
    judge.answer(
        game,
        5,
        b"not a view at all",
        &[(&akira, reply(b"", b"akira-rack-5", b"", b"rules"))],
    );
    judge.answer(
        game,
        0,
        &table(game, 0, &[]),
        &[(&akira, reply(b"", b"akira-rack-0", b"", b"rules"))],
    );
    wait_view(&akira, akira_dm, game, 0, b"akira-rack-0").await;
    let kept = akira
        .client
        .vyrds_table(akira_dm, game)
        .check("table")
        .expect("the game");
    assert_eq!(kept.move_number, 0, "nothing of the bad answers was kept");
}

// spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
#[tokio::test(flavor = "multi_thread")]
async fn turning_vyrds_off_sends_a_sealed_resignation_and_then_the_profile() {
    let (_chat, _game, akira, bob, referee) = players_on_a_server_playing(BOTH_GAMES).await;
    let (_akira_dm, bob_dm, game, mut judge) = an_active_game(&akira, &bob, &referee).await;
    judge.answer(
        game,
        3,
        &table(game, 3, &[]),
        &[
            (&akira, reply(b"", b"akira-rack-3", b"", b"rules")),
            (&bob, reply(b"", b"bob-rack-3", b"", b"rules")),
        ],
    );
    wait_view(&bob, bob_dm, game, 3, b"bob-rack-3").await;
    assert_eq!(
        bob.client.unfinished_vyrds_games().check("unfinished"),
        [(bob_dm, game)]
    );

    bob.client
        .set_game_on(GameSwitch::Vyrds, false)
        .check("Vyrds off");
    let (sender, _device, request) = judge.next_request().await;
    assert_eq!(sender, bob.user());
    assert_eq!(request.move_number, 3, "made at the newest move he saw");
    let Ask::Move(sent) = &request.ask else {
        panic!("a move, not a sync request");
    };
    assert_eq!(
        v1::Move::decode(sent.as_slice()).check("a move").kind,
        Some(v1::r#move::Kind::Resign(v1::ResignMove {}))
    );
    akira
        .wait_until("bob's profile says Vyrds is off", |c| {
            !c.user_plays(&bob.user(), GameSwitch::Vyrds).unwrap_or(true)
        })
        .await;
    assert!(!bob.client.plays(GameSwitch::Vyrds).check("plays"));
}

// spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
// spec: vyrds-games/a-vyrds-game-shows-like-any-game-and-opens-its-own-board
#[tokio::test(flavor = "multi_thread")]
async fn turning_vyrds_off_cancels_a_game_still_waiting_for_players() {
    let (_chat, _game, akira, bob, _referee) = players_on_a_server_playing(BOTH_GAMES).await;
    wait_vyrds_offered(&akira).await;
    wait_vyrds_offered(&bob).await;
    let akira_dm = akira.client.open_dm(&bob.user()).await.check("open dm");
    let bob_dm = bob.client.open_dm(&akira.user()).await.check("bob's dm");
    for device in [&akira, &bob] {
        device
            .client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    let game = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    bob.wait_until("the invite reaches bob", |c| {
        c.vyrds_game(bob_dm, game).ok().flatten().is_some()
    })
    .await;
    akira
        .wait_until("akira's own start comes back", |c| {
            c.vyrds_game(akira_dm, game).ok().flatten().is_some()
        })
        .await;
    assert_eq!(
        akira.client.unfinished_vyrds_games().check("unfinished"),
        [(akira_dm, game)]
    );

    akira
        .client
        .set_game_on(GameSwitch::Vyrds, false)
        .check("Vyrds off");
    for (device, dm) in [(&akira, akira_dm), (&bob, bob_dm)] {
        device
            .wait_until("the game is cancelled", |c| {
                c.vyrds_game(dm, game)
                    .ok()
                    .flatten()
                    .is_some_and(|seats| seats.phase == SeatPhase::Cancelled)
            })
            .await;
    }
    assert!(
        akira
            .client
            .unfinished_vyrds_games()
            .check("unfinished")
            .is_empty()
    );

    // With Vyrds off the game has no entry in akira's history; bob, who
    // plays, keeps the line of the cancelled game.
    let entries = |device: &Device, dm: ChatId| {
        device
            .client
            .history_in(dm, 50)
            .check("history")
            .into_iter()
            .filter(|message| matches!(message.body, MessageBody::Game { .. }))
            .count()
    };
    assert_eq!(entries(&akira, akira_dm), 0);
    assert_eq!(entries(&bob, bob_dm), 1);
}

fn seats_of(device: &Device, chat: ChatId, game: [u8; 16]) -> VyrdsSeatsView {
    device
        .client
        .vyrds_game(chat, game)
        .check("seats")
        .check("the game")
}

/// Akira and Bob, each with Vyrds on, in their DM.
async fn vyrds_pair<'a>(akira: &'a Device, bob: &'a Device) -> (ChatId, ChatId) {
    for device in [akira, bob] {
        wait_vyrds_offered(device).await;
        device
            .client
            .set_game_on(GameSwitch::Vyrds, true)
            .check("Vyrds on");
    }
    (
        akira.client.open_dm(&bob.user()).await.check("open dm"),
        bob.client.open_dm(&akira.user()).await.check("bob's dm"),
    )
}

/// A game Akira started and Bob joined, active on both phones. No referee
/// daemon runs unless the test seats a [`Judge`], so nothing opens it.
async fn an_unopened_game(
    akira: &Device,
    bob: &Device,
    (akira_dm, bob_dm): (ChatId, ChatId),
) -> [u8; 16] {
    let game = akira
        .client
        .start_vyrds_game(akira_dm, &[bob.user()])
        .check("start");
    bob.wait_until("the invite reaches bob", |c| {
        c.vyrds_game(bob_dm, game)
            .ok()
            .flatten()
            .is_some_and(|seats| seats.you_can_join)
    })
    .await;
    bob.client.join_vyrds_game(bob_dm, game).check("join");
    for (device, dm) in [(akira, akira_dm), (bob, bob_dm)] {
        device
            .wait_until("the game is active", |c| {
                c.vyrds_game(dm, game)
                    .ok()
                    .flatten()
                    .is_some_and(|seats| seats.phase == SeatPhase::Active)
            })
            .await;
    }
    game
}

// spec: game-exit/a-game-the-referee-never-opened-can-be-cancelled
// spec: game-exit/every-game-has-a-way-out-on-this-device
// spec: game-exit/turning-a-game-off-never-waits
// spec: vyrds-games/turning-vyrds-off-resigns-unfinished-games
#[tokio::test(flavor = "multi_thread")]
async fn a_game_the_referee_never_opened_is_cancelled_offline_and_for_everyone() {
    let (_chat, _game, akira, mut bob, _referee) = players_on_a_server_playing(BOTH_GAMES).await;
    let dms = vyrds_pair(&akira, &bob).await;
    let (akira_dm, bob_dm) = dms;
    let game = an_unopened_game(&akira, &bob, dms).await;
    let second = an_unopened_game(&akira, &bob, dms).await;
    assert_eq!(seats_of(&bob, bob_dm, game).exit, GameExit::Cancel);
    wait_outbox_empty(&bob).await;

    bob.client.stop();
    bob.client.exit_game(bob_dm, game).check("cancel offline");
    let seats = seats_of(&bob, bob_dm, game);
    assert_eq!(seats.phase, SeatPhase::Cancelled);
    assert_eq!((seats.exit, seats.cleared), (GameExit::None, true));
    assert_eq!(
        bob.client.game_setup(bob_dm).check("setup"),
        GameSetup::None,
        "a cancel sets no game up"
    );
    assert_eq!(
        seats_of(&akira, akira_dm, game).phase,
        SeatPhase::Active,
        "akira was not told yet"
    );

    bob.restart().await;
    assert_eq!(seats_of(&bob, bob_dm, game).phase, SeatPhase::Cancelled);
    akira
        .wait_until("bob's cancel reaches akira", |c| {
            c.vyrds_game(akira_dm, game)
                .ok()
                .flatten()
                .is_some_and(|seats| seats.phase == SeatPhase::Cancelled)
        })
        .await;

    assert!(!bob.client.vyrds_referee_ready(bob_dm).check("ready"));
    assert_eq!(
        bob.client.unfinished_vyrds_games().check("unfinished"),
        [(bob_dm, second)]
    );
    bob.client
        .set_game_on(GameSwitch::Vyrds, false)
        .check("Vyrds off without a referee");
    akira
        .wait_until("the second game is cancelled and the profile is out", |c| {
            c.vyrds_game(akira_dm, second)
                .ok()
                .flatten()
                .is_some_and(|seats| seats.phase == SeatPhase::Cancelled)
                && !c.user_plays(&bob.user(), GameSwitch::Vyrds).unwrap_or(true)
        })
        .await;
}

// spec: game-exit/an-answer-of-the-referee-beats-a-cancel
// spec: game-exit/a-played-game-can-be-left-while-the-referee-is-away
#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_meets_the_deal_and_a_left_game_owes_its_resignation() {
    let (_chat, _game, akira, bob, referee) = players_on_a_server_playing(BOTH_GAMES).await;
    let dms = vyrds_pair(&akira, &bob).await;
    let (akira_dm, bob_dm) = dms;
    let game = an_unopened_game(&akira, &bob, dms).await;
    let mut judge = Judge::seated(&referee).await;
    judge.wait_keys(2).await;
    let deal = |judge: &Judge<'_>, moves: u32| {
        judge.answer(
            game,
            moves,
            &table(game, moves, &[]),
            &[
                (&akira, reply(b"", b"akira-rack", b"", b"rules")),
                (&bob, reply(b"", b"bob-rack", b"", b"rules")),
            ],
        );
    };

    // The deal crosses bob's cancel: he resigns at move 0, akira plays on.
    bob.client.exit_game(bob_dm, game).check("cancel");
    akira
        .wait_until("the cancel reaches akira", |c| {
            c.vyrds_game(akira_dm, game)
                .ok()
                .flatten()
                .is_some_and(|seats| seats.phase == SeatPhase::Cancelled)
        })
        .await;
    judge.requests.clear();
    deal(&judge, 0);
    let resigned = |request: &Request, at: u32| {
        assert_eq!(request.move_number, at);
        let Ask::Move(sent) = &request.ask else {
            panic!("a move, not a sync request");
        };
        assert_eq!(
            v1::Move::decode(sent.as_slice()).check("a move").kind,
            Some(v1::r#move::Kind::Resign(v1::ResignMove {}))
        );
    };
    let (sender, _, request) = judge.next_move().await;
    assert_eq!(sender, bob.user());
    resigned(&request, 0);
    akira
        .wait_until("the referee's deal beats the cancel", |c| {
            c.vyrds_game(akira_dm, game)
                .ok()
                .flatten()
                .is_some_and(|seats| {
                    seats.phase == SeatPhase::Active && seats.exit == GameExit::Resign
                })
        })
        .await;
    let left = seats_of(&bob, bob_dm, game);
    assert!(left.cleared && left.you_left);

    // Akira had moved first: the game is played, so bob's cancel is void.
    deal(&judge, 1);
    bob.wait_until("the game is live again for bob", |c| {
        c.vyrds_game(bob_dm, game)
            .ok()
            .flatten()
            .is_some_and(|seats| !seats.cleared && seats.exit == GameExit::Resign)
    })
    .await;

    // Bob leaves while a move of his waits. The referee accepts the move, so
    // the resignation is made again at the new move number, once.
    bob.client
        .send_vyrds_move(bob_dm, game, b"a-move")
        .check("move");
    judge.next_move().await;
    bob.client.exit_game(bob_dm, game).check("leave");
    let left = seats_of(&bob, bob_dm, game);
    assert!(left.cleared && left.you_left && left.phase == SeatPhase::Active);
    assert!(matches!(
        bob.client.send_vyrds_move(bob_dm, game, b"again"),
        Err(ClientError::InvalidGame(_))
    ));
    let (_, _, request) = judge.next_move().await;
    resigned(&request, 1);
    deal(&judge, 2);
    let (_, _, request) = judge.next_move().await;
    resigned(&request, 2);
    deal(&judge, 2);
    wait_view(&bob, bob_dm, game, 2, b"bob-rack").await;
    wait_outbox_empty(&bob).await;
    judge.read();
    assert!(
        judge
            .requests
            .iter()
            .all(|(_, _, request)| request.ask == Ask::Sync),
        "one resignation per move number"
    );
    assert!(seats_of(&bob, bob_dm, game).cleared);
}
