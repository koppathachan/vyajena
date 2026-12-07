//! native-clients: a bot registers from an invite and links further devices.

use bot::WaitFor;

use crate::support::Check;
use crate::support::device::{self, Bot};
use crate::support::server::TestServer;

// spec: native-clients/a-bot-registers-from-an-invite-and-links-further-devices
#[tokio::test(flavor = "multi_thread")]
async fn admin_invites_and_bob_registers() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let bob = device::invited(&admin, "bob").await;

    let (user, device_id, is_admin) = bob.driver.whoami().check("whoami");
    assert_eq!(user, Some(device::user("bob")));
    assert!(device_id.is_some());
    assert!(!is_admin, "bob is not the admin");
}

// spec: native-clients/a-bot-registers-from-an-invite-and-links-further-devices
#[tokio::test(flavor = "multi_thread")]
async fn a_second_device_links_to_an_existing_user() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    // Bob's first device (holds the user identity key) joins the lobby.
    let bob1 = device::member_of_group(&admin, "bob").await;

    // Bob's second device: request on it, approve on the identity device,
    // complete on the second.
    let mut bob2 = Bot::new().await;
    let request = bob2.driver.link_request().await.check("link request");
    let approval = bob1
        .driver
        .approve_link(&request)
        .await
        .check("approve link");
    let linked = bob2
        .driver
        .complete_link(&approval)
        .await
        .check("complete link");
    assert_eq!(
        linked,
        device::user("bob"),
        "the second device is the same user"
    );

    bob2.driver.start().await.check("start");
    bob2.driver
        .wait_default(WaitFor::Connected)
        .await
        .check("connected");
    assert_eq!(bob2.user_id(), device::user("bob"));
}
