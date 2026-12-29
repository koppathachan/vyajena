//! Own devices, the return setting and the quiet devices as the app calls them
//! (change `quiet-devices-self-rejoin`). What the core decides is tested in
//! `client/tests/client/{quiet_devices,returning,self_rejoin}.rs`.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, user};
use crate::support::server::TestServer;
use bridge::api::error::CoreErrorKind;
use bridge::api::types::{ConnectionStatus, CoreEvent, NudgeResult, ReturnSettingView};

const LOBBY: i64 = 0;

// spec: app-ui/your-devices
// spec: app-ui/return-setting-in-group-info
// spec: device-pause/quiet-devices-list
// spec: device-pause/nudge-a-quiet-device
// spec: device-pause/evict-a-device
#[tokio::test(flavor = "multi_thread")]
async fn the_app_reads_and_changes_all_of_it_through_the_bridge() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let bob = device::member_of_group(&admin, "bob").await;
    let bobs = bob.core.device_id().check("id").check("bob's id");

    let renamed = bob.core.rename_device(bobs.clone(), " ".into());
    assert_eq!(
        renamed.map_err(|e| e.kind),
        Err(CoreErrorKind::InvalidDeviceName)
    );
    let stranger = admin.core.rename_device(bobs.clone(), "Mine".into());
    assert_eq!(
        stranger.map_err(|e| e.kind),
        Err(CoreErrorKind::NotOwnDevice)
    );
    bob.core
        .rename_device(bobs.clone(), "Kitchen".into())
        .check("rename");
    let devices = bob.core.refresh_own_devices().await.check("own devices");
    assert_eq!(devices.len(), 1);
    let own = devices.first().check("the phone");
    assert_eq!((&own.device, own.name.as_deref()), (&bobs, Some("Kitchen")));
    assert!(own.this_device && !own.paused && own.created_at_ms.is_some());
    assert_eq!(own.holds_identity_key, Some(true));
    let names = bob.core.device_names().check("names");
    assert!(names.iter().any(|name| name.name == "Kitchen"));

    admin
        .core
        .set_auto_return(LOBBY, false)
        .await
        .check("turn it off");
    assert_eq!(
        admin.core.return_setting(LOBBY).check("the setting"),
        Some(ReturnSettingView {
            auto_return: false,
            is_admin: true,
            needs_update: Vec::new(),
        })
    );
    let by_bob = bob.core.set_auto_return(LOBBY, true).await;
    assert_eq!(by_bob.map_err(|e| e.kind), Err(CoreErrorKind::NotAdmin));

    bob.core.stop();
    assert_eq!(bob.core.own_devices().check("offline"), devices);
    let offline = bob.core.set_auto_return(LOBBY, true).await;
    assert_eq!(offline.map_err(|e| e.kind), Err(CoreErrorKind::Offline));
    assert_eq!(bob.core.waiting_return(LOBBY).check("no banner"), None);

    let id = <[u8; 16]>::try_from(hex(&bobs)).check("16 bytes");
    server.wait_offline_recorded(&id).await;
    server.clock.advance(Duration::from_secs(31 * 24 * 60 * 60));
    server.relay.cut();
    server.relay.restore();
    admin
        .wait_event("the stream to be closed", |e| {
            matches!(
                e,
                CoreEvent::Connection {
                    status: ConnectionStatus::Connecting
                }
            )
        })
        .await;
    admin.wait_connected().await;
    admin
        .wait_event("the quiet phone", |e| {
            matches!(e, CoreEvent::QuietDevicesChanged)
        })
        .await;
    assert_eq!(admin.core.new_quiet_devices().check("new"), 1);
    let quiet = admin.core.quiet_devices().check("the list");
    let entry = quiet.first().check("bob");
    assert_eq!(
        (&entry.user, entry.quiet_count, entry.device_count),
        (&user("bob"), 1, 1)
    );
    let phone = entry.devices.first().check("the phone");
    assert_eq!(phone.device, bobs);
    assert!(phone.last_seen_at_ms.is_some() && !phone.holds_groups_back);
    assert_eq!(
        admin
            .core
            .nudge_device(user("bob"), bobs.clone())
            .await
            .check("nudge"),
        NudgeResult::NoPushToken
    );

    server.sweep().await;
    admin
        .wait_until("bob is away", |c| {
            c.away_members(LOBBY)
                .is_ok_and(|away| away == [user("bob")])
        })
        .await;
    admin
        .core
        .evict_device(user("bob"), bobs.clone())
        .await
        .check("evict");
    assert!(admin.core.quiet_devices().check("the list").is_empty());
    admin
        .core
        .dismiss_quiet_device(bobs)
        .check("nothing to dismiss");
}

fn hex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .filter_map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}
