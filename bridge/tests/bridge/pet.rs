//! The activity pet through the bridge (change `activity-pet-health`): the
//! core derives the state; the bridge only forwards it.

use crate::support::Check;
use crate::support::device;
use crate::support::server::TestServer;
use bridge::api::error::CoreErrorKind;
use bridge::api::types::{PetAnimation, PetSpecies, PetStatus};

// spec: activity-pet/pick-a-pet-once
// spec: activity-pet/canary-species
// spec: app-ui/pet-nudges-are-opt-in
#[tokio::test(flavor = "multi_thread")]
async fn pick_a_canary_once_see_its_state_and_toggle_nudges() {
    let server = TestServer::start().await;
    let alice = device::admin_with_group(&server).await;

    assert_eq!(
        alice.core.pet_state(true).check("state").status,
        PetStatus::None
    );
    assert!(!alice.core.pet_notifications().check("nudges"));

    alice
        .core
        .pick_pet(PetSpecies::Canary, "Tweety".to_owned())
        .check("pick");
    let view = alice.core.pet_state(true).check("state");
    assert_eq!(view.status, PetStatus::Alive);
    assert_eq!(view.species, Some(PetSpecies::Canary));
    assert_eq!(view.name.as_deref(), Some("Tweety"));
    assert_eq!(view.animation, Some(PetAnimation::Idle));

    let again = alice.core.pick_pet(PetSpecies::Raccoon, "Pip".to_owned());
    assert_eq!(again.err().map(|e| e.kind), Some(CoreErrorKind::PetAlive));
    let empty = alice.core.pick_pet(PetSpecies::Raccoon, " ".to_owned());
    assert!(empty.is_err());

    alice.core.set_pet_notifications(true).check("on");
    assert!(alice.core.pet_notifications().check("nudges"));
    assert!(alice.core.pet_hungry_at_ms().check("at").is_some());
}
