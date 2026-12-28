//! activity-pet: the shared activity numbers (change `activity-pet-health`).

use std::time::Duration;

use protocol::activity_pet::*;
use protocol::group_membership::INACTIVITY_TIMEOUT;

// spec: activity-pet/activity-drives-the-pet-s-state
#[test]
fn locked_defaults_are_the_owner_approved_numbers() {
    assert_eq!(FILL_STEP, 0.16);
    assert_eq!(FEED_COOLDOWN, Duration::from_secs(6 * 3600));
    assert_eq!(DRAIN_HALF_LIFE, Duration::from_secs(24 * 3600));
    assert_eq!(HUNGRY_BELOW, 0.10);
    assert_eq!(OVERFED_AT, 0.85);
    assert_eq!(OVERFEED_CAP, 0.95);
    assert_eq!(OVERFEED_LIMIT, Duration::from_secs(48 * 3600));
    assert_eq!(IDLE_HUNGRY_AFTER, Duration::from_secs(2 * 86_400));
    assert_eq!(IDLE_WEAK_AFTER, Duration::from_secs(3 * 86_400));
    assert_eq!(IDLE_CRITICAL_AFTER, Duration::from_secs(4 * 86_400));
    assert_eq!(IDLE_DEATH_AFTER, Duration::from_secs(5 * 86_400));
    assert_eq!(INACTIVITY_TIMEOUT, Duration::from_secs(30 * 86_400));
    assert_eq!(INITIAL_FULLNESS, 0.5);
    assert_eq!(HAPPY_WINDOW, Duration::from_secs(3600));
}

// spec: activity-pet/activity-drives-the-pet-s-state
#[test]
fn healthy_band_is_inside_the_bucket_and_cutoffs_precede_the_removal() {
    assert!(idle_cutoffs_are_ordered());
    const {
        assert!(0.0 < HUNGRY_BELOW && HUNGRY_BELOW < INITIAL_FULLNESS);
        assert!(INITIAL_FULLNESS < OVERFED_AT && OVERFED_AT < OVERFEED_CAP && OVERFEED_CAP <= 1.0);
    }
}

// spec: message-content/coarse-pet-state-travels-in-the-profile
#[test]
fn the_coarse_state_is_five_bands_re_sent_at_most_hourly() {
    assert_eq!(PET_STATE_MIN_RESEND, Duration::from_secs(3600));
    assert_eq!(PetBand::ALL.len(), 5);
    for band in PetBand::ALL {
        assert_eq!(PetBand::from_wire(band.to_wire()), Some(band));
    }
    assert_eq!(PetBand::from_wire(0), None);
    assert_eq!(PetBand::from_wire(6), None);
}
