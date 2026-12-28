//! self-rejoin on the user's side: the banner of a chat a device waits to be back
//! in, and its held messages (change `quiet-devices-self-rejoin`), end to end
//! against the real server.

use crate::support::Check;
use crate::support::away::{
    AWAY, go_offline, has_text, linked, pass, says, start, three, wait_paused, wait_text,
};
use crate::support::server::TestServer;
use client::{ChatId, Event, WaitingReturn};

// spec: self-rejoin/a-waiting-return-never-blocks-the-user
// spec: self-rejoin/return-setting
#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_return_is_dismissed_and_its_held_message_deleted_offline() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = three(&server).await;
    says(&admin, "before", &[&bob]).await;
    admin
        .client
        .set_auto_return(ChatId::MAIN, false)
        .await
        .check("turn it off");
    bob.wait_until("bob has the setting", |c| {
        c.return_setting(ChatId::MAIN)
            .is_ok_and(|s| s.is_some_and(|s| !s.auto_return))
    })
    .await;
    go_offline(&server, &bob).await;
    pass(&server, AWAY, &mut [&mut admin, &mut carol]).await;
    wait_paused(&server, &bob, 1).await;
    assert_eq!(bob.client.waiting_return(ChatId::MAIN).check("wait"), None);

    start(&mut bob).await;
    bob.wait_until("the banner", |c| {
        c.waiting_return(ChatId::MAIN).ok().flatten()
            == Some(WaitingReturn {
                needs_approval: true,
            })
    })
    .await;
    let dropped = bob.client.send_text("see you").check("held");
    let kept = bob.client.send_text("back soon").check("held");

    go_offline(&server, &bob).await;
    bob.client
        .delete_message(ChatId::MAIN, dropped)
        .check("delete a held message offline");
    bob.client
        .dismiss_waiting_return(ChatId::MAIN)
        .check("dismiss offline");
    assert_eq!(bob.client.waiting_return(ChatId::MAIN).check("wait"), None);
    assert!(bob.client.message(dropped).check("read").is_none());
    assert!(has_text(&bob, "before"), "old messages stay readable");

    bob.restart().await;
    bob.wait_event("asked again", |e| matches!(e, Event::OutOfSync { .. }))
        .await;
    assert_eq!(
        bob.client.waiting_return(ChatId::MAIN).check("wait"),
        None,
        "it stays away"
    );
    admin
        .wait_until("the question", |c| {
            c.readd_questions().is_ok_and(|q| !q.is_empty())
        })
        .await;
    admin
        .client
        .confirm_readd(ChatId::MAIN, bob.device_id())
        .check("agree");
    wait_text(&admin, "back soon").await;
    assert!(bob.client.message(kept).check("read").is_some());
    says(&bob, "here", &[&admin, &carol]).await;
    assert!(!has_text(&admin, "see you") && !has_text(&carol, "see you"));
}

// spec: self-rejoin/a-waiting-return-never-blocks-the-user
#[tokio::test(flavor = "multi_thread")]
async fn the_banner_goes_once_the_device_is_back() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = three(&server).await;
    let mut tablet = linked(&bob).await;
    go_offline(&server, &tablet).await;
    pass(&server, AWAY, &mut [&mut admin, &mut bob, &mut carol]).await;
    wait_paused(&server, &tablet, 1).await;
    start(&mut tablet).await;
    tablet
        .wait_event("the wait", |e| matches!(e, Event::OutOfSync { .. }))
        .await;
    tablet
        .wait_event("back", |e| matches!(e, Event::Rejoined))
        .await;
    assert_eq!(
        tablet.client.waiting_return(ChatId::MAIN).check("wait"),
        None
    );
}
