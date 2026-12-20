//! The game referee as the game server's service account (change
//! `service-class-referee`): its identity key made before the servers start, so
//! the game server's `[referee_account]` can name it, and its device registered
//! with `Devices.RegisterService`.

use client::keystore::KeyStore;
use client::{Client, UserId};

use super::Check;
use super::server::{REFEREE, TestServer};

/// The game server's id in a federated pair.
pub const GAME_SERVER: &str = "game";

/// `referee@game`, the service account a [`TestServer::start_game_pair`]
/// provisions and offers.
pub fn referee_user() -> UserId {
    UserId::new(REFEREE, GAME_SERVER)
}

/// The public half of the service identity key in `keys`, created on first
/// use (what `refereed identity` prints for the deploy).
pub fn identity_public(keys: &dyn KeyStore) -> [u8; 32] {
    client::identity::keys::service_identity_key(keys)
        .check("the service identity key")
        .verifying_key()
        .to_bytes()
}

/// Registers `client` as the service account `user` on `game` with
/// `Devices.RegisterService`, then starts it.
pub async fn register(client: &Client, game: &TestServer, user: &UserId) {
    let registered = client
        .register_service(&game.relay.addr.to_string(), game.tls_pin(), user)
        .await
        .check("register the referee's device");
    assert_eq!(registered, *user);
    client.start().await.check("start the referee");
}
