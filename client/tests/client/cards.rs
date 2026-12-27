//! Polaroid cards end to end against the real server (change
//! `channels-tab-and-cards`): posting in a channel, what a reader sees, the
//! limits, the plain picture, and the new-channel dot.

use crate::support::Check;
use crate::support::device::{self, Device, member};
use crate::support::server::TestServer;
use client::media::encode::webp_size;
use client::{
    CardBody, CardDraft, CardLink, ChatId, ClientError, Event, ImageBody, Message, MessageBody,
};
use tokio::net::TcpListener;

async fn lobby(server: &TestServer) -> (Device, Device) {
    let admin = device::admin_with_group(server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    for device in [&admin, &alice] {
        device.wait_members(&[member(&admin), member(&alice)]).await;
    }
    (admin, alice)
}

async fn wait_channel(device: &Device, name: &str) -> ChatId {
    device
        .wait_until("the channel", |c| {
            c.channels()
                .is_ok_and(|list| list.iter().any(|ch| ch.name == name))
        })
        .await;
    let channels = device.client.channels().check("channels");
    channels
        .iter()
        .find(|c| c.name == name)
        .check("the channel")
        .id
}

fn image_of(message: &Message) -> &ImageBody {
    match &message.body {
        MessageBody::Image(image) => image,
        other => panic!("expected an image, got {other:?}"),
    }
}

async fn wait_image(device: &mut Device) -> Message {
    match device
        .wait_event(
            "an image message",
            |e| matches!(e, Event::Message(m) if matches!(m.body, MessageBody::Image(_))),
        )
        .await
    {
        Event::Message(message) => message,
        _ => unreachable!(),
    }
}

// spec: polaroid-cards/post-a-card-in-a-channel
// spec: polaroid-cards/only-the-authors-device-fetches-a-link
// spec: polaroid-cards/every-card-has-its-own-tilt
// spec: message-content/image-cards
#[tokio::test(flavor = "multi_thread")]
async fn a_card_reaches_a_channel_and_its_reader_contacts_no_other_host() {
    let server = TestServer::start().await;
    let (mut admin, alice) = lobby(&server).await;
    admin
        .client
        .create_channel("music")
        .await
        .check("create the channel");
    let music = wait_channel(&alice, "music").await;

    let site = TcpListener::bind("127.0.0.1:0").await.check("a site");
    let link = format!(
        "https://127.0.0.1:{}/song",
        site.local_addr().check("its address").port()
    );
    let id = alice
        .client
        .send_card_in(
            music,
            CardDraft {
                picture: None,
                caption: Some(" Night & Day ".into()),
                link: Some(link.clone()),
                note: Some("for the drive home".into()),
            },
        )
        .await
        .check("post the card");
    let own = alice
        .client
        .message(id)
        .check("read it back")
        .check("the message");

    let got = wait_image(&mut admin).await;
    let image = image_of(&got);
    assert_eq!(image.caption.as_deref(), Some("Night & Day"));
    let card = image.card.clone().check("a card");
    assert_eq!(
        card,
        CardBody {
            link: Some(CardLink {
                url: link,
                host: "127.0.0.1".into(),
                plays: false,
            }),
            note: Some("for the drive home".into()),
            tilt_millidegrees: card.tilt_millidegrees,
        }
    );
    assert_ne!(card.tilt_millidegrees, 0);
    assert_eq!(
        image_of(&own).card.as_ref(),
        Some(&card),
        "the author sees the same card and tilt"
    );
    let stored = admin
        .client
        .message(got.id)
        .check("read it back")
        .check("the message");
    assert_eq!(image_of(&stored).card.as_ref(), Some(&card));

    let picture = admin
        .client
        .download_image(got.id)
        .await
        .check("the plain picture");
    assert_eq!(webp_size(&picture), Some((512, 512)));
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(300), site.accept())
            .await
            .is_err(),
        "nobody contacted the linked site"
    );
}

// spec: polaroid-cards/post-a-card-in-a-channel
#[tokio::test(flavor = "multi_thread")]
async fn a_card_that_breaks_the_rules_is_refused() {
    let server = TestServer::start().await;
    let (mut admin, alice) = lobby(&server).await;
    for link in ["http://example.com", "javascript:alert(1)"] {
        let draft = CardDraft {
            link: Some(link.into()),
            ..CardDraft::default()
        };
        assert!(matches!(
            alice.client.send_card_in(ChatId::MAIN, draft).await,
            Err(ClientError::InvalidCardLink)
        ));
        assert!(matches!(
            alice.client.card_from_link(link).await,
            Err(ClientError::InvalidCardLink)
        ));
    }
    for draft in [
        CardDraft {
            caption: Some("a".repeat(protocol::cards::MAX_CARD_CAPTION_CHARS + 1)),
            ..CardDraft::default()
        },
        CardDraft {
            note: Some("a".repeat(protocol::cards::MAX_CARD_NOTE_CHARS + 1)),
            ..CardDraft::default()
        },
    ] {
        assert!(matches!(
            alice.client.send_card_in(ChatId::MAIN, draft).await,
            Err(ClientError::TooLong)
        ));
    }
    let dm = alice
        .client
        .open_dm(&admin.user())
        .await
        .check("a DM with the admin");
    assert!(matches!(
        alice
            .client
            .send_card_in(ChatId(dm.0 + 1000), CardDraft::default())
            .await,
        Err(ClientError::NoSuchChat)
    ));
    alice
        .client
        .send_card_in(
            dm,
            CardDraft {
                link: Some("https://example.com/a".into()),
                ..CardDraft::default()
            },
        )
        .await
        .check("a DM takes cards");
    let got = wait_image(&mut admin).await;
    let card = image_of(&got).card.clone().check("a card in the DM");
    assert_eq!(card.link.check("its link").host, "example.com");
    alice
        .client
        .send_card_in(ChatId::MAIN, CardDraft::default())
        .await
        .check("the lobby takes cards");
}

// spec: app-shell/a-new-channel-shows-a-dot
// spec: app-shell/bottom-navigation
#[tokio::test(flavor = "multi_thread")]
async fn a_new_channel_shows_a_dot_until_the_list_was_in_view() {
    let server = TestServer::start().await;
    let (admin, alice) = lobby(&server).await;
    let dot = |device: &Device| device.client.has_unseen_channel().check("the dot");
    let shown = |device: &Device| device.client.shows_channels().check("the tab");
    assert!(!dot(&alice));
    assert!(shown(&admin), "the admin can create the first channel");
    assert!(!shown(&alice));
    admin
        .client
        .create_channel("films")
        .await
        .check("create the channel");
    wait_channel(&alice, "films").await;
    assert!(shown(&alice));
    assert!(dot(&alice));
    assert!(!dot(&admin), "the creator joined it");
    let unread: u32 = alice
        .client
        .chats()
        .check("chats")
        .iter()
        .filter(|chat| chat.id != ChatId::MAIN)
        .map(|chat| chat.unread)
        .sum();
    assert_eq!(unread, 0, "only the lobby's announcement counts");
    alice.client.mark_channels_seen().check("the list in view");
    assert!(!dot(&alice));
    admin
        .client
        .create_channel("books")
        .await
        .check("create another");
    wait_channel(&alice, "books").await;
    assert!(dot(&alice));
}
