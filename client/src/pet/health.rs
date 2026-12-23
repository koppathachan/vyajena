//! The pet's health (change `activity-pet-health`): the leaky bucket, the
//! danger-first state mapping, the pet identity that rides the profile and
//! the death rules. Pure functions on plain values; the store keeps the
//! state and the [`Client`](crate::Client) glues them to the send path.

use std::time::{Duration, SystemTime};

use protocol::activity_pet::{
    DRAIN_HALF_LIFE, FEED_COOLDOWN, FILL_STEP, HAPPY_WINDOW, HUNGRY_BELOW, IDLE_CRITICAL_AFTER,
    IDLE_DEATH_AFTER, IDLE_HUNGRY_AFTER, IDLE_WEAK_AFTER, INITIAL_FULLNESS, MAX_PET_NAME_CHARS,
    OVERFED_AT, OVERFEED_CAP, OVERFEED_LIMIT,
};

use super::{PetAnimation, PetSpecies};

/// How a pet died.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeathCause {
    /// The user was away from every device past [`IDLE_DEATH_AFTER`].
    Hunger,
    /// The bucket stayed at its cap past the overfeed limit.
    Overfeeding,
}

/// A user's pet as the `Profile` carries it: identity and death only, never
/// the live mood. Times are Unix milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PetIdentity {
    /// The species the user picked.
    pub species: PetSpecies,
    /// The name the user gave it.
    pub name: String,
    /// When it was picked.
    pub born_at_ms: i64,
    /// When it died, and of what, once dead.
    pub died: Option<(i64, DeathCause)>,
}

impl PetIdentity {
    /// A new, living pet.
    pub fn born(species: PetSpecies, name: String, born_at_ms: i64) -> Self {
        Self {
            species,
            name,
            born_at_ms,
            died: None,
        }
    }

    /// Alive: no death time, or born after it.
    pub fn is_alive(&self) -> bool {
        self.died.is_none_or(|(at, _)| self.born_at_ms > at)
    }

    /// The same pet, dead at `at_ms` of `cause`; unchanged if already dead.
    pub fn died_at(&self, at_ms: i64, cause: DeathCause) -> Self {
        if !self.is_alive() {
            return self.clone();
        }
        Self {
            died: Some((at_ms, cause)),
            ..self.clone()
        }
    }

    /// Whether `self` should replace `stored` (message-content: Pet identity
    /// merges, never replaces): a later birth, or the same birth with a death
    /// marker the stored one lacks.
    pub fn supersedes(&self, stored: &PetIdentity) -> bool {
        self.born_at_ms > stored.born_at_ms
            || (self.born_at_ms == stored.born_at_ms
                && self.died.is_some()
                && stored.died.is_none())
    }

    /// `incoming` merged into `stored`, either possibly absent.
    pub fn merge(
        stored: Option<PetIdentity>,
        incoming: Option<PetIdentity>,
    ) -> Option<PetIdentity> {
        match (stored, incoming) {
            (Some(stored), Some(incoming)) if incoming.supersedes(&stored) => Some(incoming),
            (Some(stored), _) => Some(stored),
            (None, incoming) => incoming,
        }
    }
}

/// A valid pet name: trimmed, 1 to [`MAX_PET_NAME_CHARS`] characters, none
/// a control character. `None` if it is not.
pub fn clean_name(name: &str) -> Option<String> {
    let name = name.trim();
    let chars = name.chars().count();
    ((1..=MAX_PET_NAME_CHARS).contains(&chars) && !name.chars().any(char::is_control))
        .then(|| name.to_owned())
}

/// The share of a level left `elapsed_ms` later.
fn left_after(elapsed_ms: i64) -> f32 {
    let half_lives = elapsed_ms.max(0) as f64 / DRAIN_HALF_LIFE.as_millis() as f64;
    (-half_lives).exp2() as f32
}

/// The leaky bucket: fullness 0..=1 and when it was last settled.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bucket {
    /// Fullness at `updated_at`, before any further drain.
    pub fullness: f32,
    /// When `fullness` was last settled, Unix milliseconds.
    pub updated_at_ms: i64,
    /// Since when fullness has stayed at or above the overfeed cap.
    pub overfed_since_ms: Option<i64>,
    /// When the user last sent a message (drives the Happy window; updated on
    /// every send).
    pub last_sent_ms: Option<i64>,
    /// When the bucket was last fed (raised by [`FILL_STEP`]); gates the feed
    /// cooldown. `None` until the first feed.
    pub last_fed_ms: Option<i64>,
}

impl Bucket {
    /// A new bucket, in the middle of the healthy band.
    pub fn new(now_ms: i64) -> Self {
        Self {
            fullness: INITIAL_FULLNESS,
            updated_at_ms: now_ms,
            overfed_since_ms: None,
            last_sent_ms: None,
            last_fed_ms: None,
        }
    }

    /// Fullness at `now_ms`: the stored value drained for the time since.
    pub fn fullness_at(&self, now_ms: i64) -> f32 {
        (self.fullness * left_after(now_ms - self.updated_at_ms)).clamp(0.0, 1.0)
    }

    /// The bucket settled at `now_ms` with nothing added.
    pub fn settled(&self, now_ms: i64) -> Self {
        self.step(now_ms, 0.0)
    }

    /// The bucket after the user sent a message at `now_ms`. The send always
    /// updates `last_sent_ms` (the Happy window), but it raises fullness by
    /// [`FILL_STEP`] only when at least [`FEED_COOLDOWN`] has passed since the
    /// last feed — so a burst of messages feeds the bucket once, not once each.
    pub fn fed(&self, now_ms: i64) -> Self {
        self.fed_late(now_ms, now_ms)
    }

    /// The bucket at `now_ms` after hearing that the user sent a message at
    /// `sent_ms`, from another device: as [`Bucket::fed`] at `sent_ms`, drained
    /// since. A `sent_ms` in the future counts as now.
    pub fn fed_late(&self, sent_ms: i64, now_ms: i64) -> Self {
        let now_ms = now_ms.max(self.updated_at_ms);
        let sent_ms = sent_ms.min(now_ms);
        let cooldown = i64::try_from(FEED_COOLDOWN.as_millis()).unwrap_or(i64::MAX);
        let due = self.last_fed_ms.is_none_or(|at| sent_ms - at >= cooldown);
        let fill = if due {
            FILL_STEP * left_after(now_ms - sent_ms)
        } else {
            0.0
        };
        let mut next = self.step(now_ms, fill);
        next.last_sent_ms = self.last_sent_ms.max(Some(sent_ms));
        if due {
            next.last_fed_ms = Some(sent_ms);
        }
        next
    }

    fn step(&self, now_ms: i64, fill: f32) -> Self {
        let now_ms = now_ms.max(self.updated_at_ms);
        let drained = self.fullness_at(now_ms);
        let held = drained >= OVERFEED_CAP;
        let fullness = (drained + fill).clamp(0.0, 1.0);
        let overfed_since_ms = if fullness >= OVERFEED_CAP {
            Some(if held {
                self.overfed_since_ms.unwrap_or(self.updated_at_ms)
            } else {
                now_ms
            })
        } else {
            None
        };
        Self {
            fullness,
            updated_at_ms: now_ms,
            overfed_since_ms,
            last_sent_ms: self.last_sent_ms,
            last_fed_ms: self.last_fed_ms,
        }
    }

    /// Whether, settled at `now_ms`, the bucket has been at the cap past the
    /// overfeed limit.
    pub fn overfeed_death_due(&self, now_ms: i64) -> bool {
        let settled = self.settled(now_ms);
        settled.overfed_since_ms.is_some_and(|since| {
            now_ms - since >= i64::try_from(OVERFEED_LIMIT.as_millis()).unwrap_or(i64::MAX)
        })
    }
}

/// Whether a user last active at `active_ms` has been away long enough at
/// `now_ms` for the pet to die of hunger.
pub fn idle_death_due(active_ms: i64, now_ms: i64) -> bool {
    now_ms.saturating_sub(active_ms)
        >= i64::try_from(IDLE_DEATH_AFTER.as_millis()).unwrap_or(i64::MAX)
}

/// What the activity mapping reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Signals {
    /// Time since the device last connected.
    pub idle_age: Duration,
    /// Bucket fullness now.
    pub fullness: f32,
    /// Whether the app is in the foreground.
    pub app_active: bool,
    /// Time since the user last sent a message, if ever.
    pub since_last_sent: Option<Duration>,
}

/// The animation for `signals`, danger first (design D3, D7).
pub fn derive_animation(signals: Signals) -> PetAnimation {
    if signals.idle_age >= IDLE_CRITICAL_AFTER {
        PetAnimation::Critical
    } else if signals.idle_age >= IDLE_WEAK_AFTER {
        PetAnimation::Weak
    } else if signals.idle_age >= IDLE_HUNGRY_AFTER || signals.fullness < HUNGRY_BELOW {
        PetAnimation::Hungry
    } else if signals.fullness >= OVERFED_AT {
        PetAnimation::Overfed
    } else if !signals.app_active {
        PetAnimation::Sleeping
    } else if signals.since_last_sent.is_some_and(|d| d <= HAPPY_WINDOW) {
        PetAnimation::Happy
    } else {
        PetAnimation::Idle
    }
}

/// The pet as the UI shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum PetState {
    /// No pet yet: the user must pick one.
    None,
    /// A living pet and what it is doing.
    Alive {
        /// Its identity.
        species: PetSpecies,
        /// Its name.
        name: String,
        /// What it shows.
        animation: PetAnimation,
        /// Bucket fullness, 0..=1.
        fullness: f32,
    },
    /// A dead pet: the user must pick again.
    Dead {
        /// Its species.
        species: PetSpecies,
        /// Its name.
        name: String,
        /// How it died.
        cause: DeathCause,
    },
}

/// A time as Unix milliseconds, for callers outside the store.
pub fn ms(time: SystemTime) -> i64 {
    crate::clock::unix_millis(time)
}

impl PetSpecies {
    /// The wire value of this species (`vyajena.v1.PetSpecies`).
    pub fn to_wire(self) -> i32 {
        match self {
            PetSpecies::Raccoon => 1,
            PetSpecies::Axolotl => 2,
            PetSpecies::Canary => 3,
        }
    }

    /// The species for a wire value; `None` for unspecified or one this
    /// version does not know.
    pub fn from_wire(value: i32) -> Option<PetSpecies> {
        match value {
            1 => Some(PetSpecies::Raccoon),
            2 => Some(PetSpecies::Axolotl),
            3 => Some(PetSpecies::Canary),
            _ => None,
        }
    }
}

impl DeathCause {
    /// The wire value (`vyajena.v1.PetDeathCause`).
    pub fn to_wire(self) -> i32 {
        match self {
            DeathCause::Hunger => 1,
            DeathCause::Overfeeding => 2,
        }
    }

    /// The cause for a wire value, if known.
    pub fn from_wire(value: i32) -> Option<DeathCause> {
        match value {
            1 => Some(DeathCause::Hunger),
            2 => Some(DeathCause::Overfeeding),
            _ => None,
        }
    }
}
