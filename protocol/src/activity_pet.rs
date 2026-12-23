//! activity-pet: the activity numbers the device core's pet runs on (change
//! `activity-pet-health`, design D2, D3, D7, D8).
//!
//! Only the device core reads them (the pet is derived on the device and never
//! sent), but they live here, once, with the other timings; the idle-age cutoffs
//! all fall before [`INACTIVITY_TIMEOUT`], when the server stops queueing for the
//! device, so a returning device still hears what the user's others did.

use std::time::Duration;

use crate::DAY;
use crate::group_membership::INACTIVITY_TIMEOUT;

/// How much one feed fills the leaky bucket (fullness is 0..=1). Feeding is
/// throttled to one feed per [`FEED_COOLDOWN`] (a burst of messages counts
/// once), so at most ~4 feeds a day. Against [`DRAIN_HALF_LIFE`] one feed a day
/// settles between 0.16 and 0.32 and a waking day of use below [`OVERFED_AT`];
/// only feeding around the clock overfeeds (change `daily-use-fixes`, D1).
pub const FILL_STEP: f32 = 0.16;

/// The least time between two feeds: a message feeds the bucket only when this
/// long has passed since the last feed, so an active user cannot pin the bucket
/// at its cap with a burst. ~4 feeds a day.
pub const FEED_COOLDOWN: Duration = Duration::from_secs(6 * 60 * 60);

/// How long the bucket takes to drain to half with nothing sent.
pub const DRAIN_HALF_LIFE: Duration = Duration::from_secs(DAY);

/// The fullness a new bucket starts at: the middle of the healthy band, so a
/// new pet is not born hungry.
pub const INITIAL_FULLNESS: f32 = 0.5;

/// Below this fullness the volume axis reads `Hungry`.
pub const HUNGRY_BELOW: f32 = 0.10;

/// At or above this fullness the pet is `Overfed`.
pub const OVERFED_AT: f32 = 0.85;

/// Fullness at or above this counts toward overfeed death.
pub const OVERFEED_CAP: f32 = 0.95;

/// Fullness held at or above [`OVERFEED_CAP`] this long kills the pet.
pub const OVERFEED_LIMIT: Duration = Duration::from_secs(2 * DAY);

/// A device idle (no connect) this long reads `Hungry`.
pub const IDLE_HUNGRY_AFTER: Duration = Duration::from_secs(2 * DAY);

/// A device idle this long reads `Weak`.
pub const IDLE_WEAK_AFTER: Duration = Duration::from_secs(3 * DAY);

/// A device idle this long reads `Critical`: death is imminent.
pub const IDLE_CRITICAL_AFTER: Duration = Duration::from_secs(4 * DAY);

/// The pet of a user idle this long on every device dies of hunger (change
/// `daily-use-fixes`, D4).
pub const IDLE_DEATH_AFTER: Duration = Duration::from_secs(5 * DAY);

/// With the app active, a message sent within this window reads `Happy`.
pub const HAPPY_WINDOW: Duration = Duration::from_secs(60 * 60);

/// The least time between two re-sends of the `Profile` that carry a changed
/// coarse pet state (change `activity-pet-visible-to-others`, design D2).
pub const PET_STATE_MIN_RESEND: Duration = Duration::from_secs(60 * 60);

/// The coarse state of a pet that other members see (change
/// `activity-pet-visible-to-others`, design D1): a band, never the live
/// animation, the fullness or any count or timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PetBand {
    /// Fit: the live animation is idle, happy or asleep.
    Healthy,
    /// Hungry from inactivity or an empty bucket.
    Hungry,
    /// Weak or critical: death from inactivity is near.
    Weak,
    /// Overfed.
    Overfed,
    /// Dead.
    Dead,
}

impl PetBand {
    /// Every band.
    pub const ALL: [PetBand; 5] = [
        PetBand::Healthy,
        PetBand::Hungry,
        PetBand::Weak,
        PetBand::Overfed,
        PetBand::Dead,
    ];

    /// The wire value (`vyajena.v1.PetCoarseState`).
    pub fn to_wire(self) -> i32 {
        match self {
            PetBand::Healthy => 1,
            PetBand::Hungry => 2,
            PetBand::Weak => 3,
            PetBand::Overfed => 4,
            PetBand::Dead => 5,
        }
    }

    /// The band for a wire value; `None` for unspecified or one this version
    /// does not know.
    pub fn from_wire(value: i32) -> Option<PetBand> {
        PetBand::ALL.into_iter().find(|b| b.to_wire() == value)
    }
}

/// The longest pet name, in characters.
pub const MAX_PET_NAME_CHARS: usize = 20;

/// The idle cutoffs are ordered and all before the server's inactivity timeout.
pub const fn idle_cutoffs_are_ordered() -> bool {
    IDLE_HUNGRY_AFTER.as_secs() < IDLE_WEAK_AFTER.as_secs()
        && IDLE_WEAK_AFTER.as_secs() < IDLE_CRITICAL_AFTER.as_secs()
        && IDLE_CRITICAL_AFTER.as_secs() < IDLE_DEATH_AFTER.as_secs()
        && IDLE_DEATH_AFTER.as_secs() < INACTIVITY_TIMEOUT.as_secs()
}
