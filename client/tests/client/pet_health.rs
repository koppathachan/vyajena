//! Activity pet health (change `activity-pet-health`): the leaky bucket, the
//! state mapping, pet identity in the profile and the two deaths.

use std::time::Duration;

use crate::support::Check;
use crate::support::device::{self, Device, member, user};
use crate::support::server::TestServer;
use client::keystore::MemoryKeyStore;
use client::messaging::{self, Decoded};
use client::pet::{
    Bucket, DeathCause, PetAnimation, PetIdentity, PetSpecies, PetState, Signals, clean_name,
    derive_animation,
};
use client::store::ProfileRow;
use client::{Event, MessageId, SendStatus};
use protocol::activity_pet::*;

const HOUR_MS: i64 = 3_600_000;
const DAY_MS: i64 = 24 * HOUR_MS;

fn signals(idle_days: f64, fullness: f32, app_active: bool, sent_mins_ago: Option<u64>) -> Signals {
    Signals {
        idle_age: Duration::from_secs_f64(idle_days * 86_400.0),
        fullness,
        app_active,
        since_last_sent: sent_mins_ago.map(|m| Duration::from_secs(m * 60)),
    }
}

// --- the bucket ---

// spec: activity-pet/activity-drives-the-pet-s-state
#[test]
fn a_burst_feeds_once_and_feeds_across_cooldowns_fill_the_bucket() {
    const COOLDOWN_MS: i64 = 6 * HOUR_MS;
    let mut bucket = Bucket::new(0);
    assert_eq!(bucket.fullness, INITIAL_FULLNESS);
    // pet-feed-cadence: a burst at one sitting counts as a single feed — the
    // cooldown throttles it, so active use no longer pins the bucket.
    for _ in 0..8 {
        bucket = bucket.fed(0);
    }
    assert!(
        (bucket.fullness - (INITIAL_FULLNESS + FILL_STEP)).abs() < 1e-6,
        "a burst is one feed, not many"
    );
    // Feeds a cooldown apart each add a step (net of the drain between them),
    // climbing to the top over a couple of days of steady use.
    let mut t = COOLDOWN_MS;
    for _ in 0..8 {
        bucket = bucket.fed(t);
        t += COOLDOWN_MS;
    }
    assert!(bucket.fullness >= OVERFEED_CAP, "steady feeding fills it");
    // A quiet stretch drains it: the one-day drain empties even a full bucket.
    let full = bucket.fullness;
    let quiet_at = bucket.updated_at_ms;
    assert_eq!(
        bucket.fullness_at(quiet_at + 2 * DAY_MS),
        0.0,
        "a quiet stretch empties it"
    );
    // Reading applies the drain: half a day leaves half a bucket less.
    assert!((bucket.fullness_at(quiet_at + 12 * HOUR_MS) - (full - 0.5)).abs() < 1e-3);
}

// spec: activity-pet/the-pet-can-die-and-be-chosen-again
#[test]
fn the_feed_cadence_never_overfeeds_to_death_though_the_mechanic_stays_dormant() {
    // pet-feed-cadence (owner, 2026-12-08): overfeed-death is retired as a
    // normal-use outcome. Feeding is capped at ~4/day, so the bucket sawtooths
    // (peaks after a feed, drains ~0.25 before the next) and never stays at the
    // 0.95 cap for the 2-day limit — the user cannot overfeed the pet to death.
    const COOLDOWN_MS: i64 = 6 * HOUR_MS;
    let mut bucket = Bucket::new(0);
    let mut t = 0;
    for _ in 0..40 {
        bucket = bucket.fed(t);
        assert!(
            !bucket.overfeed_death_due(t),
            "feeding at the cadence never reaches overfeed death (t={t})"
        );
        t += COOLDOWN_MS;
    }
    // The death mechanic itself is kept as a dormant backstop: a bucket somehow
    // held at the cap past the limit still reports death, and one just short of
    // the limit does not.
    let now = 10 * DAY_MS;
    let limit = i64::try_from(OVERFEED_LIMIT.as_millis()).unwrap();
    let held = Bucket {
        fullness: 1.0,
        updated_at_ms: now,
        overfed_since_ms: Some(now - limit),
        last_sent_ms: Some(now),
        last_fed_ms: Some(now),
    };
    assert!(
        held.overfeed_death_due(now),
        "the dormant backstop still fires"
    );
    let not_yet = Bucket {
        overfed_since_ms: Some(now - limit + 1),
        ..held
    };
    assert!(!not_yet.overfeed_death_due(now));
}

// --- the state mapping ---

// spec: activity-pet/activity-drives-the-pet-s-state
#[test]
fn balanced_use_idles_or_is_happy_never_hungry_or_overfed() {
    use PetAnimation::*;
    assert_eq!(derive_animation(signals(0.0, 0.5, true, None)), Idle);
    assert_eq!(derive_animation(signals(0.2, 0.5, true, Some(30))), Happy);
    assert_eq!(derive_animation(signals(0.2, 0.5, true, Some(61))), Idle);
    assert_eq!(
        derive_animation(signals(0.2, 0.5, false, Some(5))),
        Sleeping
    );
}

// spec: activity-pet/activity-drives-the-pet-s-state
#[test]
fn going_quiet_gets_hungry_then_weak_then_critical_danger_over_volume() {
    use PetAnimation::*;
    // Overfed volume does not hide danger.
    assert_eq!(derive_animation(signals(1.9, 0.9, true, None)), Overfed);
    assert_eq!(derive_animation(signals(2.0, 0.9, true, None)), Hungry);
    assert_eq!(derive_animation(signals(3.9, 0.5, true, None)), Hungry);
    assert_eq!(derive_animation(signals(4.0, 0.9, true, None)), Weak);
    assert_eq!(derive_animation(signals(5.9, 0.5, true, None)), Weak);
    assert_eq!(derive_animation(signals(6.0, 0.9, true, Some(1))), Critical);
    // Too little volume reads hungry on its own.
    assert_eq!(derive_animation(signals(0.0, 0.14, true, None)), Hungry);
}

// spec: activity-pet/activity-drives-the-pet-s-state
#[test]
fn flooding_overfeeds_until_the_bucket_drains_back() {
    use PetAnimation::*;
    assert_eq!(derive_animation(signals(0.0, 0.85, true, Some(1))), Overfed);
    assert_eq!(derive_animation(signals(0.0, 0.84, true, Some(1))), Happy);
}

// --- identity ---

// spec: activity-pet/pick-a-pet-once
#[test]
fn a_name_is_trimmed_and_must_be_one_to_twenty_characters() {
    assert_eq!(clean_name("  Noodle "), Some("Noodle".to_owned()));
    assert_eq!(clean_name("   "), None);
    assert_eq!(clean_name(&"x".repeat(21)), None);
    assert!(clean_name(&"x".repeat(20)).is_some());
    assert_eq!(clean_name("a\nb"), None);
}

fn pet(name: &str, born: i64) -> PetIdentity {
    PetIdentity::born(PetSpecies::Axolotl, name.to_owned(), born)
}

// spec: message-content/pet-identity-merges-never-replaces
#[test]
fn identity_merges_the_newer_wins_and_a_profile_without_a_pet_changes_nothing() {
    let noodle = pet("Noodle", 100);
    // An older client's profile (no pet) keeps the stored one.
    assert_eq!(
        PetIdentity::merge(Some(noodle.clone()), None),
        Some(noodle.clone())
    );
    // A delayed older pick does not overwrite a newer one.
    assert_eq!(
        PetIdentity::merge(Some(noodle.clone()), Some(pet("Pip", 50))),
        Some(noodle.clone())
    );
    // The same pet with a death marker supersedes the living one.
    let dead = noodle.died_at(200, DeathCause::Overfeeding);
    assert_eq!(
        PetIdentity::merge(Some(noodle.clone()), Some(dead.clone())),
        Some(dead.clone())
    );
    // …but not the other way round.
    assert_eq!(
        PetIdentity::merge(Some(dead.clone()), Some(noodle.clone())),
        Some(dead.clone())
    );
    assert!(!dead.is_alive());
    // A re-pick after death (a later birth) revives.
    let renoodle = pet("Noodle", 300);
    assert_eq!(
        PetIdentity::merge(Some(dead), Some(renoodle.clone())),
        Some(renoodle.clone())
    );
    assert!(renoodle.is_alive());
}

// spec: message-content/pet-identity-travels-in-the-profile
#[test]
fn the_profile_body_carries_the_pet_and_an_old_profile_carries_none() {
    let with_pet = ProfileRow {
        display_name: Some("Ali".to_owned()),
        about: None,
        pet: Some(pet("Noodle", 1_000).died_at(2_000, DeathCause::Hunger)),
        pet_coarse: None,
        pet_share: None,
    };
    let bytes = messaging::encode_profile(&with_pet, crate::support::start_time()).check("encode");
    let Decoded::Profile(decoded) = messaging::decode(&bytes).body else {
        panic!("not a profile");
    };
    assert_eq!(decoded, with_pet);

    let without = ProfileRow {
        display_name: Some("Ali".to_owned()),
        ..ProfileRow::default()
    };
    let bytes = messaging::encode_profile(&without, crate::support::start_time()).check("encode");
    let Decoded::Profile(decoded) = messaging::decode(&bytes).body else {
        panic!("not a profile");
    };
    assert_eq!(decoded.pet, None);
    assert_eq!(decoded.display_name.as_deref(), Some("Ali"));
}

// spec: message-content/pet-identity-merges-never-replaces
#[test]
fn the_store_keeps_the_pet_when_an_older_clients_profile_edits_the_display_name() {
    let dir = crate::support::temp_dir();
    let store = crate::support::open_store(dir.path(), &MemoryKeyStore::new());
    let now = crate::support::start_time();
    let picked = ProfileRow {
        display_name: Some("Ali".to_owned()),
        about: None,
        pet: Some(pet("Noodle", 100)),
        pet_coarse: None,
        pet_share: None,
    };
    store.set_profile("alice@s", &picked, now).check("set");
    // The old tablet changes only the display name and carries no pet.
    let old = ProfileRow {
        display_name: Some("Alice".to_owned()),
        about: None,
        pet: None,
        pet_coarse: None,
        pet_share: None,
    };
    store.set_profile("alice@s", &old, now).check("set");
    let stored = store.profile("alice@s").check("get").check("some");
    assert_eq!(stored.display_name.as_deref(), Some("Alice"));
    assert_eq!(stored.pet, Some(pet("Noodle", 100)));
    // A delayed older pick is ignored; a later birth after death revives.
    let delayed = ProfileRow {
        pet: Some(pet("Pip", 50)),
        ..old.clone()
    };
    store.set_profile("alice@s", &delayed, now).check("set");
    assert_eq!(
        store.profile("alice@s").check("get").check("some").pet,
        Some(pet("Noodle", 100))
    );
    let dead = ProfileRow {
        pet: Some(pet("Noodle", 100).died_at(200, DeathCause::Overfeeding)),
        ..old.clone()
    };
    store.set_profile("alice@s", &dead, now).check("set");
    let stored = store.profile("alice@s").check("get").check("some");
    assert!(!stored.pet.check("pet").is_alive());
    let again = ProfileRow {
        pet: Some(pet("Noodle", 300)),
        ..old
    };
    store.set_profile("alice@s", &again, now).check("set");
    assert!(
        store
            .profile("alice@s")
            .check("get")
            .check("some")
            .pet
            .check("pet")
            .is_alive()
    );
}

async fn wait_accepted(device: &mut Device, id: MessageId) {
    device
        .wait_event(
            "the message accepted",
            |e| matches!(e, Event::SendStatus { id: i, status: SendStatus::Accepted } if *i == id),
        )
        .await;
}

fn state(device: &Device) -> PetState {
    device.client.pet_state(true).check("pet state")
}

// spec: activity-pet/pick-a-pet-once
// spec: message-content/pet-identity-travels-in-the-profile
#[tokio::test(flavor = "multi_thread")]
async fn alice_picks_once_and_her_tablet_shows_the_same_pet_without_asking_again() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let phone = device::member_of_group(&admin, "alice").await;
    assert_eq!(state(&phone), PetState::None, "no pet yet: the app asks");

    // The name is checked; the first pick works and locks.
    assert!(phone.client.pick_pet(PetSpecies::Axolotl, "   ").is_err());
    phone
        .client
        .pick_pet(PetSpecies::Axolotl, " Noodle ")
        .check("pick");
    assert!(
        phone.client.pick_pet(PetSpecies::Raccoon, "Pip").is_err(),
        "the choice is locked while the pet is alive"
    );
    match state(&phone) {
        PetState::Alive { species, name, .. } => {
            assert_eq!((species, name.as_str()), (PetSpecies::Axolotl, "Noodle"));
        }
        other => panic!("{other:?}"),
    }

    // Alice links a tablet.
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
    // The phone re-sends the profile, pet included, to the added device: the
    // tablet shows Noodle and never prompts.
    tablet
        .wait_until("Noodle on the tablet", |c| {
            matches!(c.pet_state(true), Ok(PetState::Alive { ref name, .. }) if name == "Noodle")
        })
        .await;
    let _ = (member(&admin), user("alice"));
}

// spec: activity-pet/activity-drives-the-pet-s-state
#[tokio::test(flavor = "multi_thread")]
async fn sending_feeds_the_pet_and_it_is_happy_while_the_app_is_active() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    admin
        .client
        .pick_pet(PetSpecies::Canary, "Tweety")
        .check("pick");
    match state(&admin) {
        PetState::Alive {
            animation,
            fullness,
            ..
        } => {
            assert_eq!(animation, PetAnimation::Idle);
            assert!((fullness - INITIAL_FULLNESS).abs() < 1e-3);
        }
        other => panic!("{other:?}"),
    }
    admin.client.send_text("hello").check("send");
    match state(&admin) {
        PetState::Alive {
            animation,
            fullness,
            ..
        } => {
            assert_eq!(animation, PetAnimation::Happy);
            assert!((fullness - (INITIAL_FULLNESS + FILL_STEP)).abs() < 1e-3);
        }
        other => panic!("{other:?}"),
    }
    // The app in the background: the pet sleeps.
    assert!(matches!(
        admin.client.pet_state(false).check("state"),
        PetState::Alive {
            animation: PetAnimation::Sleeping,
            ..
        }
    ));
}

// spec: activity-pet/activity-drives-the-pet-s-state
// pet-feed-cadence (owner, 2026-12-08): overfeed-death is retired as a
// normal-use outcome — the feed cadence (~4/day) holds fullness off the
// overfeed-death threshold, so relentless sending feeds the pet but never
// overfeeds it to death. (Death by inactivity is covered by the starvation
// test below; a fresh pet being born healthy is covered there too.)
#[tokio::test(flavor = "multi_thread")]
async fn relentless_sending_feeds_the_pet_but_never_overfeeds_it_to_death() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    let alice = device::member_of_group(&admin, "alice").await;
    alice
        .client
        .pick_pet(PetSpecies::Raccoon, "Pip")
        .check("pick");
    // A flood at one sitting is a single feed: the pet is fed, not overfed.
    for _ in 0..8 {
        alice.client.send_text("a").check("send");
    }
    assert!(matches!(state(&alice), PetState::Alive { .. }));
    // Three days of relentless sending at the max cadence — well past the
    // two-day overfeed limit — still never kills the pet.
    for _ in 0..(4 * 3) {
        alice.clock.advance(Duration::from_secs(6 * 3600));
        alice.client.send_text("a").check("send");
        assert!(
            matches!(state(&alice), PetState::Alive { .. }),
            "the cadence never overfeeds the pet to death"
        );
    }
    // She is still a member: no removal.
    admin.wait_members(&[member(&admin), member(&alice)]).await;
    let _ = wait_accepted;
}

// spec: activity-pet/the-pet-can-die-and-be-chosen-again
#[tokio::test(flavor = "multi_thread")]
async fn removed_for_inactivity_the_pet_starves_and_she_picks_again_after_the_re_add() {
    let server = TestServer::start().await;
    let mut admin = device::admin_with_group(&server).await;
    let mut bob = device::member_of_group(&admin, "bob").await;
    bob.wait_epoch(1).await;
    bob.client
        .pick_pet(PetSpecies::Axolotl, "Noodle")
        .check("pick");
    assert!(matches!(state(&bob), PetState::Alive { .. }));
    bob.client.stop();
    server.wait_offline_recorded(&bob.device_id()).await;

    // Cut the relay to drop the admin's stream deterministically rather than
    // relying on the server's idle timeout, which races the client heartbeat
    // and hangs under CI load once the clock is frozen (see
    // `inactivity::advance_server`).
    server.clock.advance(Duration::from_secs(10 * 86_400));
    server.relay.cut();
    server.relay.restore();
    admin
        .wait_event("the stream to be closed", |e| {
            matches!(e, Event::Connection(client::ConnectionState::Connecting))
        })
        .await;
    admin.wait_connected().await;
    server.sweep().await;
    // Liveness never shrinks a group: Bob stays a member. The admin is prompted
    // and confirms the re-add (membership-liveness-split).
    let prompt = admin
        .wait_event("a re-add prompt", |e| {
            matches!(e, Event::ReaddPrompt { .. })
        })
        .await;
    let Event::ReaddPrompt { chat, device, .. } = prompt else {
        unreachable!()
    };
    admin
        .client
        .confirm_readd(chat, device)
        .check("confirm re-add");

    // Bob's clock moves too; he reconnects, hears he was undeliverable (which
    // starves the pet) and is re-added.
    bob.clock.advance(Duration::from_secs(10 * 86_400));
    bob.client.start().await.check("start bob");
    bob.wait_event("removed for inactivity", |e| {
        matches!(e, Event::RemovedForInactivity { .. })
    })
    .await;
    match state(&bob) {
        PetState::Dead { cause, name, .. } => {
            assert_eq!((cause, name.as_str()), (DeathCause::Hunger, "Noodle"));
        }
        other => panic!("{other:?}"),
    }
    bob.wait_event("rejoined", |e| matches!(e, Event::Rejoined))
        .await;
    bob.client
        .pick_pet(PetSpecies::Raccoon, "Pip")
        .check("pick again");
    // A repeated notice does not kill the new pet.
    assert!(matches!(state(&bob), PetState::Alive { ref name, .. } if name == "Pip"));
    // The new pet's idle age starts from the reconnect.
    assert!(matches!(
        state(&bob),
        PetState::Alive {
            animation: PetAnimation::Idle | PetAnimation::Happy,
            ..
        }
    ));
    let _ = wait_accepted;
}

// spec: app-ui/pet-nudges-are-opt-in
#[tokio::test(flavor = "multi_thread")]
async fn pet_nudges_are_off_until_the_user_turns_them_on_and_the_hungry_time_follows_the_connect() {
    let server = TestServer::start().await;
    let admin = device::admin_with_group(&server).await;
    assert!(!admin.client.pet_notifications().check("pref"));
    admin.client.set_pet_notifications(true).check("on");
    assert!(admin.client.pet_notifications().check("pref"));
    let at = admin
        .client
        .pet_hungry_at()
        .check("at")
        .check("connected before");
    assert!(at > admin.client.now(), "two days after the last connect");
}
