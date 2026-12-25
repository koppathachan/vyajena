//! Activity pet sprites (change `activity-pet-sprites`): the species'
//! indexed 32x32 frames and palettes, embedded from `client/assets/pet/`.
//!
//! The core owns the art and each animation's frame timing; a UI only paints
//! the palette indices it is given (Flutter with a painter, the TUI with
//! half-blocks), so every client draws the same pixels. The sheets are made by
//! `tools/pet-art/build.py` and checked by `tools/pet-art/check.py`.

use std::sync::LazyLock;

mod health;
mod reaction;

pub use protocol::activity_pet::PetBand;

pub use health::{
    Bucket, DeathCause, PetIdentity, PetState, Signals, clean_name, derive_animation,
    idle_death_due, ms,
};

pub use reaction::{ReactionPose, reaction_sprite};

/// Whether this device sends the user's coarse pet band now (message-content:
/// Coarse pet state travels in the profile): only while the user shares the
/// pet (`sharing`), only when `band` differs from the band last stored
/// (`stored`), and at most once per `PET_STATE_MIN_RESEND` since the last
/// band sent (`last_sent_ms`; `None`: never sent). Times are Unix
/// milliseconds.
pub fn coarse_band_due(
    sharing: bool,
    stored: Option<PetBand>,
    band: PetBand,
    last_sent_ms: Option<i64>,
    now_ms: i64,
) -> bool {
    if !sharing || stored == Some(band) {
        return false;
    }
    let min_resend =
        i64::try_from(protocol::activity_pet::PET_STATE_MIN_RESEND.as_millis()).unwrap_or(i64::MAX);
    last_sent_ms.is_none_or(|at| now_ms - at >= min_resend)
}

/// Width and height of every frame, in pixels.
pub const SPRITE_SIZE: usize = 32;

/// Bytes in one frame: one palette index per pixel, row-major.
pub const FRAME_BYTES: usize = SPRITE_SIZE * SPRITE_SIZE;

/// The palette's glyphs in index order; index 0 (`.`) is transparent.
const GLYPHS: &[u8; 13] = b".ODPLSBKAWMCY";

/// Palette entries per species, transparent included.
pub const PALETTE_LEN: usize = GLYPHS.len();

/// A pet species.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PetSpecies {
    /// Mischievous, curious, playful.
    Raccoon,
    /// Quirky, cheerful, unusual.
    Axolotl,
    /// Bright, chatty, a little anxious (change `activity-pet-health`).
    Canary,
}

impl PetSpecies {
    /// Every species.
    pub const ALL: [PetSpecies; 3] = [PetSpecies::Raccoon, PetSpecies::Axolotl, PetSpecies::Canary];

    fn sheet(self) -> &'static Option<Sheet> {
        static RACCOON: LazyLock<Option<Sheet>> =
            LazyLock::new(|| Sheet::parse(include_str!("../../assets/pet/raccoon.txt")));
        static AXOLOTL: LazyLock<Option<Sheet>> =
            LazyLock::new(|| Sheet::parse(include_str!("../../assets/pet/axolotl.txt")));
        static CANARY: LazyLock<Option<Sheet>> =
            LazyLock::new(|| Sheet::parse(include_str!("../../assets/pet/canary.txt")));
        match self {
            PetSpecies::Raccoon => &RACCOON,
            PetSpecies::Axolotl => &AXOLOTL,
            PetSpecies::Canary => &CANARY,
        }
    }
}

/// What the pet is showing; every species has every animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PetAnimation {
    /// Balanced use: bob, tail wag, blink (4 frames).
    Idle,
    /// Fit and cheerful (2 frames).
    Happy,
    /// Inactive for a while (2 frames).
    Hungry,
    /// The inactivity removal is getting close (2 frames).
    Weak,
    /// The inactivity removal is imminent: shivering (2 frames).
    Critical,
    /// Overuse: wide and sluggish (2 frames).
    Overfed,
    /// Asleep (2 frames).
    Sleeping,
}

impl PetAnimation {
    /// Every animation, in sheet order.
    pub const ALL: [PetAnimation; 7] = [
        PetAnimation::Idle,
        PetAnimation::Happy,
        PetAnimation::Hungry,
        PetAnimation::Weak,
        PetAnimation::Critical,
        PetAnimation::Overfed,
        PetAnimation::Sleeping,
    ];

    fn sheet_name(self) -> &'static str {
        match self {
            PetAnimation::Idle => "idle",
            PetAnimation::Happy => "happy",
            PetAnimation::Hungry => "hungry",
            PetAnimation::Weak => "weak",
            PetAnimation::Critical => "critical",
            PetAnimation::Overfed => "overfed",
            PetAnimation::Sleeping => "sleeping",
        }
    }

    /// The coarse band others see for this live animation (change
    /// `activity-pet-visible-to-others`, design D1).
    pub fn band(self) -> PetBand {
        match self {
            PetAnimation::Idle | PetAnimation::Happy | PetAnimation::Sleeping => PetBand::Healthy,
            PetAnimation::Hungry => PetBand::Hungry,
            PetAnimation::Weak | PetAnimation::Critical => PetBand::Weak,
            PetAnimation::Overfed => PetBand::Overfed,
        }
    }

    /// How long each frame shows, in milliseconds: slow when weak, overfed
    /// or asleep, fast for the critical shiver.
    pub fn frame_ms(self) -> u32 {
        match self {
            PetAnimation::Idle => 333,
            PetAnimation::Happy => 250,
            PetAnimation::Hungry => 500,
            PetAnimation::Weak => 667,
            PetAnimation::Critical => 125,
            PetAnimation::Overfed => 667,
            PetAnimation::Sleeping => 1000,
        }
    }
}

/// One animation of one species, ready to paint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PetSprite {
    /// Width and height of each frame, in pixels.
    pub size: u32,
    /// `0xAARRGGBB` per palette index; index 0 is transparent (`0`).
    pub palette: Vec<u32>,
    /// The frames in play order: [`FRAME_BYTES`] palette indices each,
    /// row-major from the top-left pixel.
    pub frames: Vec<Vec<u8>>,
    /// How long each frame shows, in milliseconds.
    pub frame_ms: u32,
}

impl PetSprite {
    /// The frame to show `elapsed_ms` after the animation started; `None`
    /// only if the sprite has no frames.
    pub fn frame_at(&self, elapsed_ms: u64) -> Option<&[u8]> {
        let count = u64::try_from(self.frames.len()).ok().filter(|n| *n > 0)?;
        let step = elapsed_ms / u64::from(self.frame_ms.max(1));
        let index = usize::try_from(step % count).ok()?;
        self.frames.get(index).map(Vec::as_slice)
    }
}

/// The sprite for `species` showing `animation`.
pub fn sprite(species: PetSpecies, animation: PetAnimation) -> PetSprite {
    sheet_frames(species, animation.sheet_name(), animation.frame_ms())
}

/// The frames `name` of `species`' sheet.
fn sheet_frames(species: PetSpecies, name: &str, frame_ms: u32) -> PetSprite {
    let (palette, frames) = match species.sheet() {
        Some(sheet) => (
            sheet.palette.to_vec(),
            sheet
                .frames
                .iter()
                .filter(|(frame, _)| frame == name)
                .map(|(_, pixels)| pixels.clone())
                .collect(),
        ),
        None => (vec![0; PALETTE_LEN], Vec::new()),
    };
    PetSprite {
        size: SPRITE_SIZE as u32,
        palette,
        frames,
        frame_ms,
    }
}

/// A parsed `<species>.txt` sheet.
struct Sheet {
    palette: [u32; PALETTE_LEN],
    frames: Vec<(String, Vec<u8>)>,
}

impl Sheet {
    /// Parses a sheet; `None` if any line is malformed.
    fn parse(text: &str) -> Option<Sheet> {
        let mut palette = [0u32; PALETTE_LEN];
        let mut frames: Vec<(String, Vec<u8>)> = Vec::new();
        for line in text.lines() {
            if line.is_empty() || line.starts_with('#') || line.starts_with("size ") {
                continue;
            }
            let mut words = line.split_whitespace();
            match words.next() {
                Some("palette") => {
                    let index: usize = words.next()?.parse().ok()?;
                    let glyph = words.next()?;
                    let colour = words.next()?;
                    if GLYPHS.get(index).copied() != glyph.bytes().next() {
                        return None;
                    }
                    if index > 0 {
                        let rgb = u32::from_str_radix(colour.strip_prefix('#')?, 16).ok()?;
                        *palette.get_mut(index)? = 0xFF00_0000 | rgb;
                    }
                }
                Some("frame") => {
                    frames.push((words.next()?.to_owned(), Vec::with_capacity(FRAME_BYTES)))
                }
                _ => {
                    let (_, pixels) = frames.last_mut()?;
                    if line.len() != SPRITE_SIZE {
                        return None;
                    }
                    for glyph in line.bytes() {
                        let index = GLYPHS.iter().position(|g| *g == glyph)?;
                        pixels.push(u8::try_from(index).ok()?);
                    }
                }
            }
        }
        frames
            .iter()
            .all(|(_, pixels)| pixels.len() == FRAME_BYTES)
            .then_some(Sheet { palette, frames })
    }
}

/// Records the inactivity death of `user`'s pet (activity-pet: The pet can die
/// and be chosen again): marks it dead of hunger unless it was born after
/// `missed_since_ms`, when the user went away, so a repeated notice cannot
/// kill a pet picked since. The death is sent in a `Profile` once this device
/// is back in the group.
pub(crate) fn record_inactivity_death(
    store: &crate::store::Store,
    user: &str,
    missed_since_ms: i64,
    now_ms: i64,
) -> Result<(), crate::store::StoreError> {
    let mut row = store.profile(user)?.unwrap_or_default();
    let Some(pet) = row.pet.as_ref() else {
        return Ok(());
    };
    if !pet.is_alive() || pet.born_at_ms > missed_since_ms {
        return Ok(());
    }
    row.pet = Some(pet.died_at(now_ms, DeathCause::Hunger));
    store.set_profile(user, &row, crate::clock::from_unix_millis(now_ms))?;
    store.set_pet_published(false, now_ms)
}
