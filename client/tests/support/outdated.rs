//! A device whose app is from before 1.21.0, the oldest supported one.

use client::identity::DeviceKeys;
use client::membership::device_ref;
use client::mls::group as mls_group;
use client::net::Conn;
use client::net::tls::ServerTrust;
use client::store::Store;
use client::{Clock as _, DATABASE_FILE};
use openmls::prelude::tls_codec::Serialize as _;
use openmls_traits::OpenMlsProvider as _;
use prost::Message as _;

use super::Check;
use super::away::start;
use super::device::{self, Device, TEST_APP_VERSION};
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

/// The admin with a lobby made before a new one named its inviters: it has no
/// inviter list.
pub async fn admin_with_old_lobby(server: &TestServer) -> Device {
    let mut admin = device::admin(server).await;
    admin.client.stop();
    {
        let as_member = mls_member(&admin);
        let store = &as_member.store;
        let account = store.account().check("account").check("registered");
        let signer = as_member.keys.mls_signer();
        let group = mls_group::create(
            store.mls(),
            &signer,
            as_member.credential(),
            mls_group::new_group_id().check("group id"),
            mls_group::server_external_sender(
                &account.pi_sender_key,
                &account.pi_sender_credential,
            )
            .check("the server"),
            &admin.user().to_string(),
        )
        .check("create");
        let info = group
            .export_group_info(store.mls().crypto(), &signer, false)
            .check("GroupInfo");
        let request = server::pb::CreateGroupRequest {
            group_id: group.group_id().as_slice().to_vec(),
            group_info: mls_group::wire(&info).check("wire"),
            ratchet_tree: group
                .export_ratchet_tree()
                .tls_serialize_detached()
                .check("tree"),
        }
        .encode_to_vec();
        let request = prost::Message::decode(request.as_slice()).check("the same message");
        let trust = ServerTrust {
            pin: account.tls_pin,
            authority: account.tls_rotation_authority,
            seq: account.tls_rotation_seq,
            server_id: account.server_id.clone(),
        };
        let conn = Conn::open(&account.relay_address, &trust, Some(TEST_APP_VERSION))
            .await
            .check("connect");
        let now = admin.clock.now();
        let session = conn
            .authenticate(
                as_member.keys.auth(),
                device_ref(&admin.user(), &admin.device_id()),
                now,
            )
            .await
            .check("authenticate");
        conn.admin()
            .create_group(session.request(request).check("request"))
            .await
            .check("CreateGroup");
        store
            .set_group(group.group_id().as_slice(), now, 0)
            .check("keep the lobby");
    }
    start(&mut admin).await;
    assert_eq!(admin.client.inviters().check("inviters"), None);
    admin
}
