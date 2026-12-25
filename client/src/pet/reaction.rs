//! The poses of a reaction (pet-reactions: React with a pet pose; Reaction art
//! comes from the core): the classic chat reactions as the pet's face. A pose
//! is what a user picked, never the pet's live state, so it is not a
//! [`super::PetAnimation`].

use super::{PetSpecies, PetSprite, sheet_frames};
use crate::pb;

/// A pose a user reacts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReactionPose {
    /// A raised thumb.
    ThumbsUp,
    /// A heart.
    Heart,
    /// Laughing with tears of joy.
    Laughing,
    /// Wide eyes and an open mouth.
    Surprised,
    /// A tear and a frown.
    Sad,
    /// Praying hands.
    PrayingHands,
    /// Lowered brows and a frown.
    Angry,
}

impl ReactionPose {
    /// Every pose, in the order the picker shows them.
    pub const ALL: [ReactionPose; 7] = [
        ReactionPose::ThumbsUp,
        ReactionPose::Heart,
        ReactionPose::Laughing,
        ReactionPose::Surprised,
        ReactionPose::Sad,
        ReactionPose::PrayingHands,
        ReactionPose::Angry,
    ];

    /// The `ReactionPose` value on the wire.
    pub fn to_wire(self) -> i32 {
        let pose = match self {
            ReactionPose::ThumbsUp => pb::ReactionPose::ThumbsUp,
            ReactionPose::Heart => pb::ReactionPose::Love,
            ReactionPose::Laughing => pb::ReactionPose::Haha,
            ReactionPose::Surprised => pb::ReactionPose::Surprised,
            ReactionPose::Sad => pb::ReactionPose::Aww,
            ReactionPose::PrayingHands => pb::ReactionPose::PrayingHands,
            ReactionPose::Angry => pb::ReactionPose::Angry,
        };
        pose as i32
    }

    /// The pose a wire value names; `None` for unspecified, for a pose this
    /// version does not know and for one that left the set.
    pub fn from_wire(value: i32) -> Option<ReactionPose> {
        ReactionPose::ALL
            .into_iter()
            .find(|pose| pose.to_wire() == value)
    }

    fn sheet_name(self) -> &'static str {
        match self {
            ReactionPose::ThumbsUp => "react-thumbs-up",
            ReactionPose::Heart => "react-heart",
            ReactionPose::Laughing => "react-laughing",
            ReactionPose::Surprised => "react-surprised",
            ReactionPose::Sad => "react-sad",
            ReactionPose::PrayingHands => "react-praying-hands",
            ReactionPose::Angry => "react-angry",
        }
    }
}

/// The still picture of `species` in `pose`: one frame.
pub fn reaction_sprite(species: PetSpecies, pose: ReactionPose) -> PetSprite {
    sheet_frames(species, pose.sheet_name(), 1000)
}
