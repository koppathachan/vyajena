//! The poses of a reaction (pet-reactions: React with a pet pose; Reaction art
//! comes from the core). A pose is what a user picked, never the pet's live
//! state, so it is not a [`PetAnimation`].

use super::{PetAnimation, PetSpecies, PetSprite, sheet_frames};
use crate::pb;

/// A pose a user reacts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReactionPose {
    /// The happy pet with a heart.
    Love,
    /// Cheerful.
    Yay,
    /// Laughing until the belly hurts.
    Haha,
    /// Sad for you.
    Aww,
    /// Not convinced.
    Hmm,
    /// Eyes squeezed shut.
    Argh,
    /// Asleep.
    Zzz,
}

impl ReactionPose {
    /// Every pose, in the order the picker shows them.
    pub const ALL: [ReactionPose; 7] = [
        ReactionPose::Love,
        ReactionPose::Yay,
        ReactionPose::Haha,
        ReactionPose::Aww,
        ReactionPose::Hmm,
        ReactionPose::Argh,
        ReactionPose::Zzz,
    ];

    /// The `ReactionPose` value on the wire.
    pub fn to_wire(self) -> i32 {
        let pose = match self {
            ReactionPose::Love => pb::ReactionPose::Love,
            ReactionPose::Yay => pb::ReactionPose::Yay,
            ReactionPose::Haha => pb::ReactionPose::Haha,
            ReactionPose::Aww => pb::ReactionPose::Aww,
            ReactionPose::Hmm => pb::ReactionPose::Hmm,
            ReactionPose::Argh => pb::ReactionPose::Argh,
            ReactionPose::Zzz => pb::ReactionPose::Zzz,
        };
        pose as i32
    }

    /// The pose a wire value names; `None` for unspecified and for a pose this
    /// version does not know.
    pub fn from_wire(value: i32) -> Option<ReactionPose> {
        ReactionPose::ALL
            .into_iter()
            .find(|pose| pose.to_wire() == value)
    }

    fn sheet_name(self) -> &'static str {
        match self {
            ReactionPose::Love => "love",
            ReactionPose::Yay => PetAnimation::Happy.sheet_name(),
            ReactionPose::Haha => PetAnimation::Overfed.sheet_name(),
            ReactionPose::Aww => PetAnimation::Hungry.sheet_name(),
            ReactionPose::Hmm => PetAnimation::Weak.sheet_name(),
            ReactionPose::Argh => PetAnimation::Critical.sheet_name(),
            ReactionPose::Zzz => PetAnimation::Sleeping.sheet_name(),
        }
    }
}

/// The still picture of `species` in `pose`: one frame.
pub fn reaction_sprite(species: PetSpecies, pose: ReactionPose) -> PetSprite {
    let mut sprite = sheet_frames(species, pose.sheet_name(), 1000);
    sprite.frames.truncate(1);
    sprite
}
