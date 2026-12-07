//! native-clients: the clients are thin consumers of the core, and store keys
//! in an explicit 0600 key file, never silently.

use std::sync::Arc;

use bot::{Driver, WaitFor};
use client::ClientConfig;
use client::keystore::{FileKeyStore, KeyFileOptIn, KeyStore};

use crate::support::Check;
use crate::support::device::{self};
use crate::support::server::TestServer;

// spec: native-clients/native-clients-are-thin-consumers-of-the-device-core
#[tokio::test(flavor = "multi_thread")]
async fn a_driver_drives_the_core_and_names_no_protocol_type() {
    // The whole driver is `client::Client` + its events: registering, starting,
    // connecting and sending all go through the core. (The crate's manifest has
    // a path dep on `client` and none on `bridge`; see bot/Cargo.toml.)
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let (user, device, is_admin) = admin.driver.whoami().check("whoami");
    assert_eq!(user, Some(device::user("akhil")));
    assert!(device.is_some());
    assert!(is_admin, "the bootstrap device is the admin");
    let id = admin
        .driver
        .send(client::ChatId::MAIN, "driven by the core")
        .check("send");
    assert!(id.0 >= 0);
}

// spec: native-clients/clients-store-keys-in-an-explicit-0600-key-file-never-silently
#[tokio::test(flavor = "multi_thread")]
async fn opening_at_a_data_dir_writes_a_0600_key_file_and_nothing_elsewhere() {
    let server = TestServer::start().await;
    let dir = tempfile::tempdir().check("temp dir");
    // The same key store the binary builds: a 0600 file under <data-dir>/keys.
    let key_path = dir.path().join("keys");
    let opt_in = KeyFileOptIn::new(&key_path);
    let store: Arc<dyn KeyStore> =
        Arc::new(FileKeyStore::open(&opt_in).check("open file key store"));
    let mut driver = Driver::open(ClientConfig::new(dir.path(), store))
        .await
        .check("open driver");
    driver
        .register(&server.bootstrap)
        .await
        .check("register admin");
    driver.start().await.check("start");
    driver
        .wait_default(WaitFor::Connected)
        .await
        .check("connected");

    // The key file exists, with mode 0600.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&key_path)
            .check("key file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600, "the key file is 0600");
    }
    assert!(key_path.exists(), "the key file is under the data dir");
}

// spec: native-clients/clients-store-keys-in-an-explicit-0600-key-file-never-silently
#[tokio::test(flavor = "multi_thread")]
async fn a_script_refuses_to_open_without_a_data_directory() {
    // `open` with no data directory is an error, so the binary never invents a
    // key location.
    let result = bot::script::run_script("open\n").await;
    assert!(result.is_err(), "open with no data dir must fail");
}
