//! A device whose app is from before 1.21.0, the oldest supported one.

use client::DATABASE_FILE;
use client::identity::DeviceKeys;
use client::store::Store;
use openmls::prelude::tls_codec::Serialize as _;

use super::Check;
use super::device::Device;
use super::members::Member as MlsMember;
use super::server::TestServer;

/// Makes the stopped `device` one whose app is from before 1.21.0: its
/// KeyPackages at the server list neither `0xF0AA` nor `0xF0AC`, and its core has not noted
/// that it uploaded better ones.
pub async fn old_install(server: &TestServer, device: &Device) {
    let packages = {
        let as_member = mls_member(device);
        let package = || {
            as_member
                .old_key_package()
                .tls_serialize_detached()
                .check("KeyPackage")
        };
        rusqlite::Connection::open(device.data_dir().join(DATABASE_FILE))
            .check("open the database")
            .execute(
                "DELETE FROM core_flags WHERE name = 'invite_proof_key_packages'",
                [],
            )
            .check("forget the upload");
        (package(), package())
    };
    let id = device.device_id();
    server
        .query(move |db| {
            db.execute("DELETE FROM key_packages WHERE device_id = ?1", [&id[..]])?;
            for (last_resort, bytes) in [(0, packages.0), (1, packages.1)] {
                db.execute(
                    "INSERT INTO key_packages (device_id, key_package, last_resort, uploaded_at,
                                               dm_capable, named_group_capable, channels_capable,
                                               admin_set_capable, pause_capable)
                     VALUES (?1, ?2, ?3, 0, 1, 1, 1, 1, 0)",
                    rusqlite::params![&id[..], bytes, last_resort],
                )?;
            }
            Ok(())
        })
        .await;
}

/// The store of the stopped `device`.
pub fn core_store(device: &Device) -> Store {
    Store::open(&device.data_dir().join(DATABASE_FILE), &device.keys).check("open the store")
}

/// The stopped `device` as OpenMLS sees it: its store, keys and certificate.
pub fn mls_member(device: &Device) -> MlsMember {
    let store = core_store(device);
    let account = store.account().check("account").check("registered");
    MlsMember::installed(
        device.user(),
        store,
        DeviceKeys::load_or_create(&device.keys).check("keys"),
        (account.certificate, account.certificate_signature),
    )
}
