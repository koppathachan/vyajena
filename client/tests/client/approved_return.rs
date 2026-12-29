//! group-membership: Approved devices return without a person, and self-rejoin:
//! Return limit, end to end against the real server: when a member's core adds
//! another device back by itself, when it asks its user, and how the user
//! answers. What a helper's own copy vouches for is tested in `pause_commits.rs`,
//! the decision in `engine_membership.rs`.

use std::time::Duration;

use crate::support::away::{
    AWAY, bob_paused, dm_with, go_offline, group_chat, has_text, leaves, linked, lobby_epoch,
    months_pass, pass, prompted, says, start, start_and_ask, three, wait_accepted,
    wait_needs_approval, wait_paused, wait_text,
};
use crate::support::device::{self, Device, member, user};
use crate::support::server::{ADMIN, TestServer};
use crate::support::{Check, open_store, temp_dir};
use client::keystore::MemoryKeyStore;
use client::store::DISMISSED_FOR;
use client::{ChatId, Event};
use server::pb;

/// Long enough for an add that is coming to have come.
const SETTLED: Duration = Duration::from_secs(3);

/// A dishonest server tells `to` that `about` asks to be back in `group_id`.
fn claim_it_asks(server: &TestServer, to: &Device, group_id: &[u8], about: &Device) {
    let user_id = about.user();
    let frame = pb::server_frame::Frame::RejoinNotice(pb::RejoinNotice {
        group_id: group_id.to_vec(),
        device: Some(pb::DeviceRef {
            user_id: Some(pb::UserId {
                username: user_id.username,
                server_id: user_id.server_id,
            }),
            device_id: about.device_id().to_vec(),
        }),
    });
    let sent = server
        .state
        .hub
        .send_frame(&to.device_id(), pb::ServerFrame { frame: Some(frame) });
    assert!(sent, "the device is not connected");
}

fn picture() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(32, 32)
        .write_to(&mut out, image::ImageFormat::Png)
        .check("encode");
    out.into_inner()
}

fn questions(device: &Device) -> Vec<(ChatId, [u8; 16], bool)> {
    device
        .client
        .readd_questions()
        .check("questions")
        .into_iter()
        .map(|q| (q.chat, q.device, q.agreed))
        .collect()
}

async fn wait_question(device: &Device) -> (ChatId, [u8; 16]) {
    device
        .wait_until("a question", |c| {
            c.readd_questions().is_ok_and(|q| !q.is_empty())
        })
        .await;
    let first = questions(device).into_iter().next().check("a question");
    (first.0, first.1)
}

// spec: group-membership/approved-devices-return-without-a-person
#[tokio::test(flavor = "multi_thread")]
async fn the_servers_word_alone_adds_nobody_and_the_question_goes_offline() {
    let server = TestServer::start().await;
    let (mut admin, bob, carol) = three(&server).await;
    let trip = admin
        .client
        .create_named_group(Some("Trip"), &[user("bob"), user("carol")])
        .await
        .check("create Trip");
    group_chat(&bob, "Trip").await;
    group_chat(&carol, "Trip").await;
    let group_id = admin.client.chat_group_id(trip).check("the group's id");
    admin
        .client
        .remove_from_group(trip, &user("bob"))
        .await
        .check("remove bob");
    let left = [member(&admin), member(&carol)];
    let holds_two = |c: &client::Client| c.group_members(trip).is_ok_and(|m| m.len() == left.len());
    admin.wait_until("bob is out", holds_two).await;

    claim_it_asks(&server, &admin, &group_id, &bob);
    assert_eq!(wait_question(&admin).await, (trip, bob.device_id()));
    // Asked again, or for a join: still one question and no commit.
    claim_it_asks(&server, &admin, &group_id, &bob);
    tokio::time::sleep(SETTLED).await;
    assert!(holds_two(&admin.client));
    let told = admin
        .events()
        .iter()
        .filter(|e| matches!(e, Event::ReaddPrompt { .. }))
        .count();
    assert_eq!(told, 1);

    // It survives a restart, and goes offline.
    admin.restart().await;
    assert_eq!(questions(&admin), [(trip, bob.device_id(), false)]);
    go_offline(&server, &admin).await;
    admin
        .client
        .dismiss_readd(trip, bob.device_id())
        .check("dismiss");
    assert!(questions(&admin).is_empty());
    start(&mut admin).await;
    claim_it_asks(&server, &admin, &group_id, &bob);
    tokio::time::sleep(SETTLED).await;
    assert!(questions(&admin).is_empty(), "it came back");
    assert!(holds_two(&admin.client));
}

// spec: group-membership/approved-devices-return-without-a-person
#[test]
fn a_question_is_asked_once_and_only_an_open_one_is_agreed_to() {
    let keys = MemoryKeyStore::new();
    let dir = temp_dir();
    let store = open_store(dir.path(), &keys);
    let now = crate::support::start_time();
    let (trip, phone, bob) = (b"trip".as_slice(), [2; 16], user("bob"));
    let ask = |at| store.ask_readd(trip, &bob, &phone, false, at).check("ask");

    assert!(!store.agree_readd(trip, &phone).check("agree"));
    assert!(!store.readd_agreed(trip, &phone).check("agreed"));
    assert!(ask(now));
    assert!(!ask(now), "asked already");
    assert!(store.agree_readd(trip, &phone).check("agree"));
    assert!(!ask(now), "agreed already");
    assert!(store.readd_agreed(trip, &phone).check("agreed"));

    // An agreement is taken back, and the server repeats itself.
    assert!(store.dismiss_readd(trip, &phone, now).check("dismiss"));
    assert!(!store.readd_agreed(trip, &phone).check("agreed"));
    assert!(!store.agree_readd(trip, &phone).check("agree"));
    assert!(store.readd_questions().check("questions").is_empty());
    assert!(!ask(now + DISMISSED_FOR - Duration::from_secs(1)));
    assert!(ask(now + DISMISSED_FOR), "a new ask");
    assert!(store.settle_readd(trip, &phone).check("settle"));
    assert!(ask(now), "settled: the next one is new");
}

// spec: group-membership/approved-devices-return-without-a-person
#[tokio::test(flavor = "multi_thread")]
async fn several_helpers_add_a_device_back_once() {
    let server = TestServer::start().await;
    let (admin, mut bob, carol) = three(&server).await;
    let laptop = linked(&admin).await;
    let everyone = [
        member(&admin),
        member(&laptop),
        member(&bob),
        member(&carol),
    ];
    for device in [&admin, &laptop, &bob, &carol] {
        device.wait_members(&everyone).await;
    }
    let before = lobby_epoch(&server).await;
    server.relay.delay(Duration::from_millis(300));
    bob.client.request_resync();
    bob.wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    tokio::time::sleep(SETTLED).await;
    server.relay.delay(Duration::ZERO);
    assert_eq!(lobby_epoch(&server).await, before + 1, "added twice");
    assert_eq!(leaves(&server, &bob).await, 1);
    says(&bob, "here I am", &[&admin, &laptop, &carol]).await;
    assert!(!prompted(&admin) && !prompted(&laptop));
}

// spec: self-rejoin/return-limit
// spec: group-membership/approved-devices-return-without-a-person
#[tokio::test(flavor = "multi_thread")]
async fn bob_agrees_on_his_phone_that_his_old_tablet_is_back() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, carol) = three(&server).await;
    let mut tablet = linked(&bob).await;
    drop(carol);
    go_offline(&server, &tablet).await;
    pass(&server, AWAY, &mut [&mut admin, &mut bob]).await;
    wait_paused(&server, &tablet, 1).await;
    months_pass(&server, 7, &mut [&mut admin, &mut bob]).await;
    wait_needs_approval(&server, &tablet, 1).await;

    start_and_ask(&mut tablet).await;
    let (chat, device) = wait_question(&bob).await;
    assert_eq!((chat, device), (ChatId::MAIN, tablet.device_id()));
    tokio::time::sleep(SETTLED).await;
    assert_eq!(leaves(&server, &tablet).await, 0, "back without a person");

    // Agreed offline, carried out on the next connection.
    go_offline(&server, &bob).await;
    bob.client.confirm_readd(chat, device).check("agree");
    assert_eq!(questions(&bob), [(chat, device, true)]);
    start(&mut bob).await;
    tablet
        .wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    says(&tablet, "back from the drawer", &[&bob, &admin]).await;
    for device in [&bob, &admin] {
        device
            .wait_until("the question settled", |c| {
                c.readd_questions().is_ok_and(|q| q.is_empty())
            })
            .await;
    }
    let settled = admin
        .events()
        .iter()
        .any(|e| matches!(e, Event::ReaddQuestionsChanged));
    assert!(settled, "{:?}", admin.events());
}

// spec: self-rejoin/a-device-returns-without-help
// spec: device-pause/a-paused-device-stays-a-member
#[tokio::test(flavor = "multi_thread")]
async fn a_chat_of_two_stays_whole_and_its_messages_wait_for_bob() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let both = [member(&admin), member(&bob)];
    admin.wait_members(&both).await;
    let dm = admin.client.open_dm(&user("bob")).await.check("open");
    let trip = admin
        .client
        .create_named_group(Some("Trip"), &[user("bob")])
        .await
        .check("create Trip");
    group_chat(&bob, "Trip").await;
    let first = admin
        .client
        .send_message_in(dm, "just us", &[], None)
        .check("send");
    wait_accepted(&admin, first).await;
    wait_text(&bob, "just us").await;
    go_offline(&server, &bob).await;
    let before = admin.events().len();
    pass(&server, AWAY, &mut [&mut admin]).await;
    wait_paused(&server, &bob, 3).await;
    admin
        .wait_until("bob is away", |c| {
            [ChatId::MAIN, dm, trip].iter().all(|chat| {
                c.away_members(*chat)
                    .is_ok_and(|away| away == [user("bob")])
            })
        })
        .await;
    assert_eq!(admin.members().len(), 2);
    assert_eq!(admin.client.group_members(trip).check("members").len(), 2);
    assert_eq!(
        admin.client.open_dm(&user("bob")).await.check("open again"),
        dm
    );

    let send = |chat, text: &str| {
        admin
            .client
            .send_message_in(chat, text, &[], None)
            .check("send")
    };
    let waiting = [
        send(ChatId::MAIN, "lobby?"),
        send(dm, "call me"),
        send(trip, "packed?"),
    ];
    let picture = admin
        .client
        .send_image_in(dm, &picture(), None, &[])
        .await
        .check("send a picture");
    let regretted = send(dm, "never mind");
    tokio::time::sleep(SETTLED).await;
    let unsent = |device: &Device, id| {
        let message = device.client.message(id).check("message").check("some");
        message.accepted_at.is_none()
    };
    assert!(waiting.iter().all(|id| unsent(&admin, *id)));
    // A picture's 30 days at the server start once somebody can fetch it.
    let blobs = server
        .query(|db| db.query_row("SELECT count(*) FROM blobs", [], |row| row.get::<_, i64>(0)))
        .await;
    assert_eq!(blobs, 0);
    admin.restart().await;
    admin.wait_connected().await;
    assert!(waiting.iter().all(|id| unsent(&admin, *id)));
    go_offline(&server, &admin).await;
    admin
        .client
        .delete_message(dm, regretted)
        .check("delete a waiting message");

    // Bob is back while nobody is online; Alice's messages go once she is.
    start(&mut bob).await;
    bob.wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    let deadline = tokio::time::Instant::now() + device::WAIT;
    while leaves(&server, &bob).await < 3 {
        assert!(tokio::time::Instant::now() < deadline, "not back");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    start(&mut admin).await;
    for id in waiting.into_iter().chain([picture]) {
        wait_accepted(&admin, id).await;
    }
    for text in ["lobby?", "call me", "packed?"] {
        wait_text(&bob, text).await;
    }
    assert!(!has_text(&bob, "never mind"));
    assert!(dm_with(&bob, ADMIN).is_some());
    assert!(admin.client.away_members(dm).check("away").is_empty());
    let shown = admin.events().into_iter().skip(before).any(|e| {
        matches!(&e, Event::MembersChanged { added, removed, .. }
            if !added.is_empty() || !removed.is_empty())
    });
    assert!(!shown, "bob left or joined: {:?}", admin.events());
}

// spec: self-rejoin/return-limit
#[tokio::test(flavor = "multi_thread")]
async fn a_paused_phone_is_not_added_by_any_other_way() {
    let server = TestServer::start().await;
    let (mut admin, bob, mut carol) = bob_paused(&server).await;
    months_pass(&server, 7, &mut [&mut admin, &mut carol]).await;
    wait_needs_approval(&server, &bob, 1).await;
    admin
        .client
        .add_user(&user("bob"))
        .await
        .check("nothing to add");
    let group_id = admin.client.chat_group_id(ChatId::MAIN).check("lobby");
    claim_it_asks(&server, &admin, &group_id, &bob);
    wait_question(&admin).await;
    tokio::time::sleep(SETTLED).await;
    assert_eq!(leaves(&server, &bob).await, 0);
}
