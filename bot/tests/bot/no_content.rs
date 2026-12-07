//! native-clients: clients never store or log decrypted content. The bot writes
//! no plaintext sidecar of its own — its data directory holds only the core's
//! own files (the local database and the media cache; this bot's keys are in an
//! in-memory store). Message plaintext lives only inside the core's SQLite
//! store (an invariant: "messages are not encrypted at rest"), which is the
//! core's, not a file the client wrote.

use bot::DEFAULT_TIMEOUT;
use client::ChatId;

use crate::support::Check;
use crate::support::device::{self, member};
use crate::support::server::TestServer;

/// The names the core itself may create in the data directory.
fn is_core_file(name: &str) -> bool {
    name == "vyajena2.sqlite"
        || name == "vyajena2.sqlite-wal"
        || name == "vyajena2.sqlite-shm"
        || name == "vyajena2.sqlite-journal"
        || name == "engine.lock"
        || name == "media"
}

// spec: native-clients/clients-never-store-or-log-decrypted-content
#[tokio::test(flavor = "multi_thread")]
async fn a_bot_run_leaves_no_plaintext_file_of_its_own() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    admin.wait_members(&[member(&admin), member(&bob)]).await;

    admin
        .driver
        .send(ChatId::MAIN, "secret sauce recipe")
        .check("send");
    bob.driver
        .wait_message("secret sauce recipe", DEFAULT_TIMEOUT)
        .await
        .check("bob receives");

    // The receiving bot's data directory holds only the core's own files; the
    // bot wrote no sidecar of its own.
    for entry in std::fs::read_dir(bob.data_dir()).check("read data dir") {
        let name = entry
            .check("entry")
            .file_name()
            .to_string_lossy()
            .into_owned();
        assert!(
            is_core_file(&name),
            "unexpected file {name:?} in the bot's data dir — the bot must not write content"
        );
    }
}
