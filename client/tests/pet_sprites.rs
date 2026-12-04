//! Activity pet sprites (change `activity-pet-sprites`).

use client::pet::{FRAME_BYTES, PALETTE_LEN, PetAnimation, PetSpecies, SPRITE_SIZE, sprite};

fn frame_count(animation: PetAnimation) -> usize {
    match animation {
        PetAnimation::Idle => 4,
        _ => 2,
    }
}

// spec: activity-pet/sprites-come-from-the-core
#[test]
fn every_species_has_every_animation_as_32x32_frames() {
    for species in PetSpecies::ALL {
        for animation in PetAnimation::ALL {
            let s = sprite(species, animation);
            assert_eq!(s.size as usize, SPRITE_SIZE, "{species:?} {animation:?}");
            assert_eq!(
                s.frames.len(),
                frame_count(animation),
                "{species:?} {animation:?}"
            );
            for frame in &s.frames {
                assert_eq!(frame.len(), FRAME_BYTES, "{species:?} {animation:?}");
                assert!(frame.iter().all(|i| (*i as usize) < PALETTE_LEN));
            }
            assert!(s.frame_ms > 0);
        }
    }
}

// spec: activity-pet/sprites-come-from-the-core
#[test]
fn palettes_are_opaque_except_transparent_index_zero() {
    for species in PetSpecies::ALL {
        let s = sprite(species, PetAnimation::Idle);
        assert_eq!(s.palette.len(), PALETTE_LEN);
        assert_eq!(s.palette[0], 0);
        assert!(
            s.palette[1..].iter().all(|c| c >> 24 == 0xFF),
            "{species:?}"
        );
    }
}

// spec: activity-pet/sprites-come-from-the-core
#[test]
fn feet_stand_on_one_baseline_in_every_frame() {
    const FX: [u8; 2] = [11, 12];
    for species in PetSpecies::ALL {
        for animation in PetAnimation::ALL {
            for frame in sprite(species, animation).frames {
                let rows: Vec<&[u8]> = frame.chunks(SPRITE_SIZE).collect();
                let lowest = rows
                    .iter()
                    .rposition(|row| row.iter().any(|i| *i != 0 && !FX.contains(i)));
                assert_eq!(lowest, Some(30), "{species:?} {animation:?}");
            }
        }
    }
}

// spec: activity-pet/the-core-times-the-animation
#[test]
fn frame_at_cycles_by_the_animations_frame_time() {
    let s = sprite(PetSpecies::Raccoon, PetAnimation::Idle);
    let ms = u64::from(s.frame_ms);
    assert_eq!(s.frame_at(0), Some(s.frames[0].as_slice()));
    assert_eq!(s.frame_at(ms - 1), Some(s.frames[0].as_slice()));
    assert_eq!(s.frame_at(ms), Some(s.frames[1].as_slice()));
    assert_eq!(s.frame_at(4 * ms), Some(s.frames[0].as_slice()));
    assert!(
        sprite(PetSpecies::Axolotl, PetAnimation::Critical).frame_ms
            < sprite(PetSpecies::Axolotl, PetAnimation::Overfed).frame_ms
    );
}

// spec: activity-pet/canary-species
#[test]
fn the_canary_has_two_sleeping_frames_and_thirteen_colours() {
    let s = sprite(PetSpecies::Canary, PetAnimation::Sleeping);
    assert_eq!(s.frames.len(), 2);
    assert!(s.frames.iter().all(|f| f.len() == 1024));
    assert_eq!(s.palette.len(), 13);
    assert!(PetSpecies::ALL.contains(&PetSpecies::Canary));
}
