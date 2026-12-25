//! vyrds-games: the seats of a Vyrds game and the device key end to end: two
//! servers joined by a federation link, the chat server listing the kinds its
//! referee plays, two players and the connected referee account (change
//! `vyrds-games`).

use std::time::Duration;

use crate::referee::{Referee, players_on_a_server_playing};
use crate::support::Check;
use crate::support::device::{self, Device};
use crate::support::server::TestServer;
use client::games::content::{GameAction, GameKind};
use client::messaging::{self, Decoded};
use client::store::{Store, VyrdsInboxBody};
use client::vyrds::seal::{
    Ask, DeviceKeyPair, FromReferee, Party, Reply, Request, new_device_key, open_request,
    seal_reply,
};
use client::{ChatId, ClientError, Event, GameSwitch, MessageBody, UserId};
use protocol::vyrds_games::{SeatPhase, VYRDS_REQUEST_PADDED_BYTES};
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
        };
        assert!(
            self.referee
                .client
                .send_vyrds_answer(self.chat, &answer)
                .check("answer")
        );
    }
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
    assert!(
        matches!(
            bob.client.decline_vyrds_game(bob_dm, game_id),
            Err(ClientError::InvalidGame(_))
        ),
        "after activation a resignation is a sealed move",
    );
    for device in [&akira, &bob] {
        assert!(
            device.events().iter().all(|event| !matches!(
                event,
                Event::Message(message) if matches!(message.body, MessageBody::Game { .. })
            )),
            "a Vyrds seat event is no Pipopipette card",
        );
    }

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
        b"table-0",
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
        b"table-1",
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
