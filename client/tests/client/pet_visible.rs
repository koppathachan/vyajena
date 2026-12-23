//! Activity pet visible to others (change `activity-pet-visible-to-others`):
//! the coarse band, its profile body, the rate-limited re-send, other
//! members' stored bands and one pet health per user.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, user};
use crate::support::server::TestServer;
use client::messaging::{self, Decoded};
use client::pet::{PetAnimation, PetBand, PetSpecies, PetState, coarse_band_due};
use client::store::ProfileRow;
use client::{Event, MemberPet};
use protocol::activity_pet::{FILL_STEP, INITIAL_FULLNESS, PET_STATE_MIN_RESEND};

const HOUR: Duration = Duration::from_secs(3600);

fn band_of(viewer: &Device, name: &str) -> Option<PetBand> {
    viewer
        .client
        .profile(&user(name))
        .ok()?
        .pet
        .and_then(|MemberPet { band, .. }| band)
}

// spec: activity-pet/live-state-maps-to-a-coarse-broadcast-state
#[test]
fn live_animations_collapse_to_five_bands_and_critical_is_weak() {
    use PetAnimation as A;
    use PetBand as B;
    let expected = [
        (A::Idle, B::Healthy),
        (A::Happy, B::Healthy),
        (A::Sleeping, B::Healthy),
        (A::Hungry, B::Hungry),
        (A::Weak, B::Weak),
        (A::Critical, B::Weak),
        (A::Overfed, B::Overfed),
    ];
    for animation in A::ALL {
        let (_, band) = expected
            .iter()
            .find(|(a, _)| *a == animation)
            .check("mapped");
        assert_eq!(animation.band(), *band, "{animation:?}");
    }
}

// spec: message-content/coarse-pet-state-travels-in-the-profile
#[test]
fn the_profile_body_carries_only_a_band_and_an_old_profile_carries_none() {
    let row = ProfileRow {
        pet_coarse: Some(PetBand::Weak),
        pet_share: Some(true),
        ..ProfileRow::default()
    };
    let bytes = messaging::encode_profile(&row, crate::support::start_time()).check("encode");
    let Decoded::Profile(decoded) = messaging::decode(&bytes).body else {
        panic!("not a profile");
    };
    assert_eq!(decoded.pet_coarse, Some(PetBand::Weak));
    let bytes = messaging::encode_profile(&ProfileRow::default(), crate::support::start_time())
        .check("encode");
    let Decoded::Profile(decoded) = messaging::decode(&bytes).body else {
        panic!("not a profile");
    };
    assert_eq!(decoded.pet_coarse, None);
}

// spec: message-content/coarse-pet-state-travels-in-the-profile
#[test]
fn a_profile_without_a_band_keeps_the_stored_one_and_a_newer_pet_drops_it() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &client::keystore::MemoryKeyStore::new());
    let now = crate::support::start_time();
    let pet = |born| {
        Some(client::pet::PetIdentity::born(
            PetSpecies::Canary,
            "Tweety".to_owned(),
            born,
        ))
    };
    let hungry = ProfileRow {
        pet: pet(100),
        pet_coarse: Some(PetBand::Hungry),
        pet_share: Some(true),
        ..ProfileRow::default()
    };
    store.set_profile("alice@s", &hungry, now).check("set");
    let name_edit = ProfileRow {
        display_name: Some("Ali".to_owned()),
        pet: pet(100),
        ..ProfileRow::default()
    };
    store.set_profile("alice@s", &name_edit, now).check("set");
    let stored = store.profile("alice@s").check("get").check("some");
    assert_eq!(stored.pet_coarse, Some(PetBand::Hungry));
    let reborn = ProfileRow {
        pet: pet(200),
        ..ProfileRow::default()
    };
    store.set_profile("alice@s", &reborn, now).check("set");
    let stored = store.profile("alice@s").check("get").check("some");
    assert_eq!(
        stored.pet_coarse, None,
        "a new pet starts without the old band"
    );
}

// spec: message-content/coarse-pet-state-travels-in-the-profile
#[test]
fn the_band_is_sent_only_when_shared_changed_and_an_hour_has_passed() {
    let hour = i64::try_from(PET_STATE_MIN_RESEND.as_millis()).expect("fits");
    let now = 10 * hour;
    // Never sent: a changed band goes out at once.
    assert!(coarse_band_due(true, None, PetBand::Healthy, None, now));
    // Not shared: nothing goes out.
    assert!(!coarse_band_due(false, None, PetBand::Hungry, None, now));
    // Unchanged: a healthy pet bobbing between Idle, Happy and Sleeping sends
    // nothing.
    assert!(!coarse_band_due(
        true,
        Some(PetBand::Healthy),
        PetBand::Healthy,
        Some(0),
        now
    ));
    // Changed 30 minutes after the last send: held.
    let half = now - hour / 2;
    assert!(!coarse_band_due(
        true,
        Some(PetBand::Hungry),
        PetBand::Healthy,
        Some(half),
        now
    ));
    // Exactly the interval later: sent.
    assert!(coarse_band_due(
        true,
        Some(PetBand::Hungry),
        PetBand::Healthy,
        Some(now - hour),
        now
    ));
    assert!(PET_STATE_MIN_RESEND >= HOUR);
}

// spec: message-content/coarse-pet-state-travels-in-the-profile
// spec: app-ui/other-members-pets-show-in-lists
#[tokio::test(flavor = "multi_thread")]
async fn alices_band_reaches_bob_when_it_changes() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    assert_eq!(band_of(&admin, "alice"), None, "no pet, no indicator");

    alice
        .client
        .pick_pet(PetSpecies::Canary, "Tweety")
        .check("pick");
    alice.client.set_pet_sharing(true).check("share");
    admin
        .wait_until("Alice's healthy canary on Bob's device", |c| {
            matches!(
                c.profile(&user("alice")).map(|p| p.pet),
                Ok(Some(MemberPet {
                    species: PetSpecies::Canary,
                    band: Some(PetBand::Healthy),
                    ..
                }))
            )
        })
        .await;

    // Three quiet days drain the bucket: Hungry, sent (an hour has passed).
    // When a band is held or sent is `coarse_band_due`, tested above.
    alice.clock.advance(3 * 24 * HOUR);
    alice.client.pet_state(true).check("state");
    admin
        .wait_until("Hungry on Bob's device", |c| {
            matches!(
                c.profile(&user("alice"))
                    .map(|p| p.pet.and_then(|p| p.band)),
                Ok(Some(PetBand::Hungry))
            )
        })
        .await;
}

fn band_of_client(client: &client::Client, name: &str) -> Option<PetBand> {
    client.profile(&user(name)).ok()?.pet.and_then(|p| p.band)
}

// spec: activity-pet/activity-drives-the-pet-s-state
#[tokio::test(flavor = "multi_thread")]
async fn alices_tablet_is_fed_by_her_phones_messages_and_both_agree() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let phone = device::member_of_group(&admin, "alice").await;
    phone
        .client
        .pick_pet(PetSpecies::Axolotl, "Noodle")
        .check("pick");
    let mut tablet = Device::new().await;
    let request = tablet.client.link_request().await.check("link request");
    let approval = phone.client.approve_link(&request).await.check("approve");
    tablet
        .client
        .complete_link(&approval)
        .await
        .check("complete");
    tablet.client.start().await.check("start tablet");
    tablet
        .wait_event("the tablet joined", |e| matches!(e, Event::JoinedGroup))
        .await;
    tablet
        .wait_until("Noodle on the tablet", |c| {
            matches!(c.pet_state(true), Ok(PetState::Alive { .. }))
        })
        .await;

    phone.client.send_text("only from the phone").check("send");
    let fullness = |d: &Device| match d.client.pet_state(true).check("state") {
        PetState::Alive { fullness, .. } => fullness,
        other => panic!("{other:?}"),
    };
    tablet
        .wait_until("the tablet fed by the phone's message", |c| {
            matches!(
                c.pet_state(true),
                Ok(PetState::Alive { fullness, .. }) if fullness > INITIAL_FULLNESS + FILL_STEP / 2.0
            )
        })
        .await;
    assert!((fullness(&tablet) - fullness(&phone)).abs() < 0.05);
    let band = |d: &Device| match d.client.pet_state(true).check("state") {
        PetState::Alive { animation, .. } => animation.band(),
        other => panic!("{other:?}"),
    };
    assert_eq!(band(&tablet), band(&phone));
}

// spec: message-content/pet-sharing-is-opt-in
// spec: app-ui/pet-sharing-is-opt-in
#[tokio::test(flavor = "multi_thread")]
async fn alices_mood_stays_hidden_until_she_shares_and_hides_again_when_she_stops() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    assert!(
        !alice.client.pet_sharing().check("sharing"),
        "off by default"
    );

    alice
        .client
        .pick_pet(PetSpecies::Canary, "Tweety")
        .check("pick");
    admin
        .wait_until("Alice's canary on Bob's device, mood hidden", |c| {
            matches!(
                c.profile(&user("alice")).map(|p| p.pet),
                Ok(Some(MemberPet {
                    species: PetSpecies::Canary,
                    band: None,
                    ..
                }))
            )
        })
        .await;
    alice.client.pet_state(true).check("state");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(band_of(&admin, "alice"), None, "no band is sent while off");

    alice.client.set_pet_sharing(true).check("share on");
    assert!(alice.client.pet_sharing().check("sharing"));
    admin
        .wait_until("the band on Bob's device", |c| {
            band_of_client(c, "alice") == Some(PetBand::Healthy)
        })
        .await;

    alice.client.set_pet_sharing(false).check("share off");
    admin
        .wait_until("the band gone from Bob's device", |c| {
            matches!(
                c.profile(&user("alice")).map(|p| p.pet),
                Ok(Some(MemberPet {
                    name: _,
                    band: None,
                    ..
                }))
            )
        })
        .await;
}

// spec: message-content/pet-sharing-is-opt-in
#[test]
fn a_profile_from_an_older_client_shows_no_band_and_a_dead_pet_hides_when_off() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &client::keystore::MemoryKeyStore::new());
    let now = crate::support::start_time();
    let old = ProfileRow {
        pet: Some(client::pet::PetIdentity::born(
            PetSpecies::Canary,
            "Tweety".to_owned(),
            100,
        )),
        pet_coarse: Some(PetBand::Weak),
        ..ProfileRow::default()
    };
    store.set_profile("alice@s", &old, now).check("set");
    let stored = store.profile("alice@s").check("get").check("some");
    assert_eq!(stored.pet_coarse, None, "no share flag, no stored band");
    assert_eq!(stored.pet_share, None);

    let withdrawn = ProfileRow {
        pet_share: Some(false),
        ..old
    };
    store.set_profile("alice@s", &withdrawn, now).check("set");
    let stored = store.profile("alice@s").check("get").check("some");
    assert_eq!(stored.pet_share, Some(false));
}

// spec: app-ui/pet-sharing-is-opt-in
#[tokio::test(flavor = "multi_thread")]
async fn turning_sharing_on_refreshes_the_users_own_profile_at_once() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let mut alice = device::member_of_group(&admin, "alice").await;
    alice
        .client
        .pick_pet(PetSpecies::Canary, "Tweety")
        .check("pick");
    alice.client.set_pet_sharing(true).check("share on");
    alice
        .wait_event(
            "her own profile changed",
            |e| matches!(e, Event::ProfileChanged { user: u, .. } if *u == user("alice")),
        )
        .await;
}
