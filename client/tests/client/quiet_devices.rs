//! What a server admin sees and does about quiet devices, and what a user sees of
//! their own (change `quiet-devices-self-rejoin`). What is dismissed or announced
//! are fast tests over the store; two flows against the real server.

use std::time::{Duration, SystemTime};

use crate::support::away::{AWAY, go_offline, linked, linked_as, pass, start, three, wait_paused};
use crate::support::device::{self, Device, user};
use crate::support::server::TestServer;
use crate::support::{Check, open_store, start_time, temp_dir};
use client::keystore::MemoryKeyStore;
use client::{
    ClientError, Event, NudgeOutcome, OwnDevice, PushPlatform, PushToken, QuietDevice, QuietUser,
};

fn quiet(device: u8, last_seen_at: SystemTime) -> QuietDevice {
    QuietDevice {
        device: [device; 16],
        last_seen_at: Some(last_seen_at),
        holds_groups_back: false,
    }
}

fn of(name: &str, devices: Vec<QuietDevice>) -> QuietUser {
    QuietUser {
        user: user(name),
        device_count: 3,
        quiet_count: u32::try_from(devices.len()).check("few"),
        devices,
    }
}

fn shown(users: &[QuietUser]) -> Vec<[u8; 16]> {
    users
        .iter()
        .flat_map(|user| user.devices.iter().map(|device| device.device))
        .collect()
}

// spec: device-pause/quiet-devices-list
#[test]
fn a_dismissed_entry_stays_away_until_the_device_goes_quiet_anew() {
    let dir = temp_dir();
    let store = open_store(dir.path(), &MemoryKeyStore::new());
    let then = start_time();
    let set = |users: &[QuietUser]| store.set_quiet_devices(users).check("set");
    let listed = || store.quiet_devices().check("the list");
    let new = || store.unannounced_quiet_devices().check("the count");
    let both = [
        of("bob", vec![quiet(1, then), quiet(2, then)]),
        of("carol", vec![quiet(3, then)]),
    ];

    assert!(set(&both));
    assert_eq!(listed(), both);
    assert!(!set(&both), "nothing changed");
    assert_eq!(new(), 3);
    store.announce_quiet_devices().check("told");
    assert!(store.dismiss_quiet_device(&[1; 16]).check("dismiss"));
    assert!(!store.dismiss_quiet_device(&[1; 16]).check("dismiss"));
    assert!(!set(&both), "the refresh brings nothing back");
    assert_eq!(shown(&listed()), [[2; 16], [3; 16]]);
    assert_eq!(
        listed()
            .first()
            .map(|bob| (bob.quiet_count, bob.device_count)),
        Some((2, 3)),
        "a dismissed device is still quiet"
    );
    assert_eq!(new(), 0, "told once");

    let later = then + Duration::from_secs(1);
    assert!(set(&[of("bob", vec![quiet(1, later), quiet(2, then)])]));
    assert_eq!(shown(&listed()), [[2; 16], [1; 16]]);
    assert_eq!(new(), 1);

    assert!(set(&[]));
    assert!(set(&both), "seen again, then quiet anew");
    assert_eq!(new(), 3);

    store.drop_quiet_device(&[1; 16]).check("evicted");
    assert_eq!(shown(&listed()), [[2; 16], [3; 16]]);
    assert_eq!(listed().first().map(|bob| bob.device_count), Some(2));
}

async fn wait_quiet(admin: &Device, wanted: &[[u8; 16]]) {
    admin
        .wait_until("the quiet devices", |c| {
            c.quiet_devices().is_ok_and(|users| shown(&users) == wanted)
        })
        .await;
}

// spec: device-pause/quiet-devices-list
// spec: device-pause/nudge-a-quiet-device
// spec: device-pause/evict-a-device
#[tokio::test(flavor = "multi_thread")]
async fn an_admin_lists_dismisses_nudges_and_evicts() {
    let server = TestServer::start().await;
    let (mut admin, mut bob, mut carol) = three(&server).await;
    let tablet = linked(&bob).await;
    carol
        .client
        .set_push_token(Some(PushToken {
            platform: PushPlatform::Fcm,
            token: "carol-token".into(),
        }))
        .await
        .check("a push token");
    go_offline(&server, &tablet).await;
    go_offline(&server, &carol).await;
    assert!(admin.client.quiet_devices().check("none yet").is_empty());

    pass(&server, AWAY, &mut [&mut admin, &mut bob]).await;
    wait_quiet(&admin, &[tablet.device_id(), carol.device_id()]).await;
    let listed = admin.client.quiet_devices().check("the list");
    let counts: Vec<_> = listed
        .iter()
        .map(|entry| (entry.user.clone(), entry.quiet_count, entry.device_count))
        .collect();
    assert_eq!(counts, [(user("bob"), 1, 2), (user("carol"), 1, 1)]);
    // The core stores the list before it tells the app.
    admin
        .wait_event("the list changed", |e| {
            matches!(e, Event::QuietDevicesChanged)
        })
        .await;
    assert_eq!(admin.client.new_quiet_devices().check("new"), 2);
    admin.client.quiet_devices_announced().check("told");
    assert!(bob.client.quiet_devices().check("no admin").is_empty());
    let by_bob = bob
        .client
        .nudge_device(&user("carol"), &carol.device_id())
        .await;
    assert!(matches!(by_bob, Err(ClientError::Net(_))), "{by_bob:?}");

    go_offline(&server, &admin).await;
    admin
        .client
        .dismiss_quiet_device(&tablet.device_id())
        .check("dismiss offline");
    assert_eq!(
        shown(&admin.client.quiet_devices().check("the list")),
        [carol.device_id()]
    );
    start(&mut admin).await;
    server.wait_connected(&admin.device_id()).await;

    let nudge = |user, device: &Device| {
        let device = device.device_id();
        let client = &admin.client;
        async move { client.nudge_device(&user, &device).await.check("nudge") }
    };
    assert_eq!(nudge(user("bob"), &tablet).await, NudgeOutcome::NoPushToken);
    assert_eq!(nudge(user("carol"), &carol).await, NudgeOutcome::Sent);
    assert_eq!(
        nudge(user("carol"), &carol).await,
        NudgeOutcome::LimitReached
    );
    assert_eq!(admin.client.new_quiet_devices().check("new"), 0);

    admin
        .client
        .evict_device(&user("carol"), &carol.device_id())
        .await
        .check("evict");
    assert!(admin.client.quiet_devices().check("the list").is_empty());
    carol.client.start().await.check("start");
    carol
        .wait_event("carol's phone is out", |e| matches!(e, Event::Removed))
        .await;
}

// spec: app-ui/your-devices
// spec: read-state-sync/device-names-stay-between-a-users-own-devices
#[tokio::test(flavor = "multi_thread")]
async fn a_user_sees_every_own_device_also_offline_and_revokes_a_paused_one() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    let mut tablet = linked_as(&bob, "iPad14,1").await;
    let (phone_id, tablet_id) = (bob.device_id(), tablet.device_id());
    let shows = |device: &OwnDevice| (device.device, device.this_device, device.paused);
    let before = bob.client.own_devices().check("before any answer");
    assert_eq!(
        before.iter().map(shows).collect::<Vec<_>>(),
        [(phone_id, true, false)]
    );
    bob.wait_until("the tablet's name", |c| {
        c.device_names()
            .is_ok_and(|names| names.get(&tablet_id).is_some_and(|name| name == "iPad"))
    })
    .await;
    go_offline(&server, &tablet).await;
    let last_seen = server.now();
    let mut admin = admin;
    pass(&server, AWAY, &mut [&mut admin, &mut bob]).await;
    wait_paused(&server, &tablet, 1).await;

    let devices = bob.client.refresh_own_devices().await.check("the list");
    assert_eq!(
        devices.iter().map(shows).collect::<Vec<_>>(),
        [(phone_id, true, false), (tablet_id, false, true)]
    );
    let on_list = devices.last().check("the tablet");
    assert_eq!(on_list.name.as_deref(), Some("iPad"));
    assert!(on_list.last_seen_at.is_some_and(|at| at <= last_seen));
    assert!(devices.iter().all(|device| device.created_at.is_some()));
    assert_eq!(
        devices
            .iter()
            .map(|device| device.holds_identity_key)
            .collect::<Vec<_>>(),
        [Some(true), Some(false)]
    );

    go_offline(&server, &bob).await;
    assert!(matches!(
        bob.client.refresh_own_devices().await,
        Err(ClientError::Offline)
    ));
    assert_eq!(bob.client.own_devices().check("offline"), devices);
    bob.client
        .rename_device(&tablet_id, "Kitchen")
        .check("rename offline");
    let names: Vec<_> = bob
        .client
        .own_devices()
        .check("offline")
        .into_iter()
        .map(|device| device.name)
        .collect();
    assert_eq!(names.last(), Some(&Some("Kitchen".to_owned())));

    start(&mut bob).await;
    bob.client.revoke_device(&tablet_id).await.check("revoke");
    let left = bob.client.own_devices().check("the list");
    assert_eq!(
        left.iter().map(shows).collect::<Vec<_>>(),
        [(phone_id, true, false)]
    );
    let asked = bob.client.refresh_own_devices().await.check("the list");
    assert_eq!(asked.len(), 1);
    wait_paused(&server, &tablet, 0).await;
    tablet.client.start().await.check("start");
    tablet
        .wait_event("the tablet is out", |e| matches!(e, Event::Removed))
        .await;
}
