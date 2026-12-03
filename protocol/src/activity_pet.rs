//! activity-pet: the activity numbers the device core's pet runs on (change
//! `activity-pet-health`, design D2, D3, D7, D8).
//!
//! Only the device core reads them (the pet is derived on the device and never
//! sent), but they live here, once, with the other timings; the idle-age cutoffs
//! are fractions of [`INACTIVITY_TIMEOUT`] the server removes at.

use std::time::Duration;

use crate::DAY;
use crate::group_membership::INACTIVITY_TIMEOUT;

/// How much one sent message fills the leaky bucket (fullness is 0..=1):
/// about 13 messages in a burst fill an empty bucket.
pub const FILL_STEP: f32 = 0.08;

/// How long a full bucket takes to drain to empty with nothing sent.
pub const DRAIN_PERIOD: Duration = Duration::from_secs(DAY);

/// The fullness a new bucket starts at: the middle of the healthy band, so a
/// new pet is not born hungry.
pub const INITIAL_FULLNESS: f32 = 0.5;

/// Below this fullness the volume axis reads `Hungry`.
pub const HUNGRY_BELOW: f32 = 0.15;

/// At or above this fullness the pet is `Overfed`.
pub const OVERFED_AT: f32 = 0.85;

/// Fullness at or above this counts toward overfeed death.
pub const OVERFEED_CAP: f32 = 0.95;

/// Fullness held at or above [`OVERFEED_CAP`] this long kills the pet.
pub const OVERFEED_LIMIT: Duration = Duration::from_secs(2 * DAY);

/// A device idle (no connect) this long reads `Hungry`.
pub const IDLE_HUNGRY_AFTER: Duration = Duration::from_secs(2 * DAY);

/// A device idle this long reads `Weak`.
pub const IDLE_WEAK_AFTER: Duration = Duration::from_secs(4 * DAY);

/// A device idle this long reads `Critical`: the removal is imminent.
pub const IDLE_CRITICAL_AFTER: Duration = Duration::from_secs(6 * DAY);

/// With the app active, a message sent within this window reads `Happy`.
pub const HAPPY_WINDOW: Duration = Duration::from_secs(60 * 60);

/// The longest pet name, in characters.
pub const MAX_PET_NAME_CHARS: usize = 20;

/// The idle cutoffs are ordered and all before the real removal.
pub const fn idle_cutoffs_are_ordered() -> bool {
    IDLE_HUNGRY_AFTER.as_secs() < IDLE_WEAK_AFTER.as_secs()
        && IDLE_WEAK_AFTER.as_secs() < IDLE_CRITICAL_AFTER.as_secs()
        && IDLE_CRITICAL_AFTER.as_secs() < INACTIVITY_TIMEOUT.as_secs()
}
