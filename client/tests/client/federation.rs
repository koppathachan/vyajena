//! server-federation: two servers joined by a real Federation link, driven
//! through the client harness end to end (task 6.1). The home `chat` dials the
//! peer `game`'s relay with mutual TLS; both pin the other's SPKI.

use crate::support::server::TestServer;

// spec: server-federation/one-bidirectional-link-reusing-existing-relays
#[tokio::test]
async fn two_servers_establish_a_federation_link() {
    let (home, peer) = TestServer::start_federated_pair().await;
    // The pair builder already waited for the link; assert both sides see it.
    assert!(
        home.state.federation_links.is_linked("game"),
        "the home has a link to the peer"
    );
    assert!(
        peer.state.federation_links.is_linked("chat"),
        "the peer has a link to the home"
    );
}
