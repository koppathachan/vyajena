//! The state that message bodies change (message-content: User-owned
//! profiles; Group settings travel encrypted): each user's last profile and
//! the group's settings.

use std::time::SystemTime;

use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::clock::unix_millis;
use crate::pet::{DeathCause, PetBand, PetIdentity, PetSpecies};

/// A user's profile as their devices last set it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileRow {
    /// The display name, if set.
    pub display_name: Option<String>,
    /// The "about" text, if set.
    pub about: Option<String>,
    /// The user's pet identity, if they have picked one (change
    /// `activity-pet-health`). Merged on apply, never replaced.
    pub pet: Option<PetIdentity>,
    /// The coarse band of the user's living pet as they last sent it (change
    /// `activity-pet-visible-to-others`). A newer pet drops the old one's band;
    /// otherwise an incoming profile without one leaves it alone.
    pub pet_coarse: Option<PetBand>,
    /// Whether the user lets others see their pet's mood (change
    /// `pet-optin-sharing`). `None` is not known, which shows as not shared; an
    /// incoming profile without it leaves the stored choice alone.
    pub pet_share: Option<bool>,
    /// Whether the user turned games off (change `no-games-switch`). `None` is
    /// not known, which means games on; an incoming profile without it leaves
    /// the stored value alone.
    pub games_off: Option<bool>,
    /// The `Content.sent_at` (Unix ms) of the profile that set `games_off`, so
    /// an older profile never overrides a newer one (message-content: No-games
    /// setting travels in the profile). `None` on a local edit means now.
    pub games_off_at: Option<i64>,
    /// Whether the user plays Vyrds (change `vyrds-games`). `None` is not
    /// known, which means no; an incoming profile without it leaves the stored
    /// value alone (message-content: Per-game settings travel in the profile).
    pub vyrds_on: Option<bool>,
    /// The `Content.sent_at` (Unix ms) of the profile that set `vyrds_on`.
    /// `None` on a local edit means now.
    pub vyrds_on_at: Option<i64>,
    /// Whether the user does not play Pipopipette while another game is on
    /// (change `vyrds-games`). `None` is not known, which means they play it;
    /// an incoming profile without it leaves the stored value alone.
    pub pipopipette_off: Option<bool>,
    /// The `Content.sent_at` (Unix ms) of the profile that set
    /// `pipopipette_off`. `None` on a local edit means now.
    pub pipopipette_off_at: Option<i64>,
}

/// The setting to keep of a stored and an incoming one, each with the
/// `sent_at` that set it: absent keeps the stored value, and the newest wins.
fn newest_setting(
    stored: Option<(bool, i64)>,
    incoming: Option<(bool, i64)>,
) -> (Option<bool>, Option<i64>) {
    match (stored, incoming) {
        (Some(stored), Some(incoming)) if incoming.1 < stored.1 => Some(stored),
        (stored, None) => stored,
        (_, incoming) => incoming,
    }
    .unzip()
}

impl ProfileRow {
    /// Whether the displayed part (name and about) is the same as `other`'s.
    pub fn same_shown(&self, other: &ProfileRow) -> bool {
        self.display_name == other.display_name && self.about == other.about
    }
}

impl Store {
    /// Sets the profile of `user_id`, `<username>@<server_id>`: the user
    /// whose device sent it, never another one.
    pub fn set_profile(
        &self,
        user_id: &str,
        profile: &ProfileRow,
        now: SystemTime,
    ) -> Result<(), StoreError> {
        // message-content: Pet identity merges, never replaces: the display
        // fields replace wholesale, the pet only when the incoming one is newer.
        let stored = self.profile(user_id)?;
        let stored_pet = stored.as_ref().and_then(|p| p.pet.clone());
        let pet = PetIdentity::merge(stored_pet.clone(), profile.pet.clone());
        let same_pet =
            pet.as_ref().map(|p| p.born_at_ms) == stored_pet.as_ref().map(|p| p.born_at_ms);
        let share = profile
            .pet_share
            .or_else(|| stored.as_ref().and_then(|p| p.pet_share));
        // message-content: No-games setting travels in the profile. Absent
        // keeps the stored value; the newest `sent_at` wins.
        let now_ms = unix_millis(now);
        let (games_off, games_off_at) = newest_setting(
            stored
                .as_ref()
                .and_then(|p| p.games_off.zip(p.games_off_at)),
            profile
                .games_off
                .map(|off| (off, profile.games_off_at.unwrap_or(now_ms))),
        );
        // message-content: Per-game settings travel in the profile. The same
        // rule, for each setting on its own.
        let (vyrds_on, vyrds_on_at) = newest_setting(
            stored.as_ref().and_then(|p| p.vyrds_on.zip(p.vyrds_on_at)),
            profile
                .vyrds_on
                .map(|on| (on, profile.vyrds_on_at.unwrap_or(now_ms))),
        );
        let (pipopipette_off, pipopipette_off_at) = newest_setting(
            stored
                .as_ref()
                .and_then(|p| p.pipopipette_off.zip(p.pipopipette_off_at)),
            profile
                .pipopipette_off
                .map(|off| (off, profile.pipopipette_off_at.unwrap_or(now_ms))),
        );
        let coarse = if same_pet {
            profile.pet_coarse.or(stored.and_then(|p| p.pet_coarse))
        } else {
            profile.pet_coarse
        }
        .filter(|_| share == Some(true))
        .map(PetBand::to_wire);
        let (species, name, born, died, cause) = match &pet {
            Some(p) => (
                Some(p.species.to_wire()),
                Some(p.name.clone()),
                Some(p.born_at_ms),
                p.died.map(|(at, _)| at),
                p.died.map(|(_, c)| c.to_wire()),
            ),
            None => (None, None, None, None, None),
        };
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO profiles (user_id, display_name, about, updated_at,
                                       pet_species, pet_name, pet_born_at, pet_died_at,
                                       pet_death_cause, pet_coarse, pet_share, games_off,
                                       games_off_at, vyrds_on, vyrds_on_at,
                                       pipopipette_off, pipopipette_off_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                         ?16, ?17)
                 ON CONFLICT (user_id) DO UPDATE
                 SET display_name = excluded.display_name, about = excluded.about,
                     updated_at = excluded.updated_at,
                     pet_species = excluded.pet_species, pet_name = excluded.pet_name,
                     pet_born_at = excluded.pet_born_at, pet_died_at = excluded.pet_died_at,
                     pet_death_cause = excluded.pet_death_cause,
                     pet_coarse = excluded.pet_coarse,
                     pet_share = excluded.pet_share,
                     games_off = excluded.games_off, games_off_at = excluded.games_off_at,
                     vyrds_on = excluded.vyrds_on, vyrds_on_at = excluded.vyrds_on_at,
                     pipopipette_off = excluded.pipopipette_off,
                     pipopipette_off_at = excluded.pipopipette_off_at",
                params![
                    user_id,
                    profile.display_name,
                    profile.about,
                    unix_millis(now),
                    species,
                    name,
                    born,
                    died,
                    cause,
                    coarse,
                    share,
                    games_off,
                    games_off_at,
                    vyrds_on,
                    vyrds_on_at,
                    pipopipette_off,
                    pipopipette_off_at,
                ],
            )
        })?;
        Ok(())
    }

    /// Drops the stored profile of `user_id` (message-content: User-owned
    /// profiles: their identity key changed). Returns whether one was stored.
    pub fn delete_profile(&self, user_id: &str) -> Result<bool, StoreError> {
        let deleted = self.db.with(|conn| {
            conn.execute("DELETE FROM profiles WHERE user_id = ?1", params![user_id])
        })?;
        Ok(deleted > 0)
    }

    /// Records that the server's inactivity Remove took `device_id` out of the
    /// group (qa-fixes D5).
    pub fn mark_inactive(&self, device_id: &[u8], now: SystemTime) -> Result<(), StoreError> {
        self.db.with(|conn| {
            conn.execute(
                "INSERT INTO inactive_devices (device_id, removed_at) VALUES (?1, ?2)
                 ON CONFLICT (device_id) DO UPDATE SET removed_at = excluded.removed_at",
                params![device_id, unix_millis(now)],
            )
        })?;
        Ok(())
    }

    /// `device_id` is in the group again: forgets its inactivity Remove and
    /// returns whether there was one (its add is then a re-add).
    pub fn take_inactive(&self, device_id: &[u8]) -> Result<bool, StoreError> {
        let deleted = self.db.with(|conn| {
            conn.execute(
                "DELETE FROM inactive_devices WHERE device_id = ?1",
                params![device_id],
            )
        })?;
        Ok(deleted > 0)
    }

    /// Every stored profile, by `<username>@<server_id>` (device-history-sync:
    /// Profiles reach a new device from its own).
    pub fn profiles(&self) -> Result<Vec<(String, ProfileRow)>, StoreError> {
        let users: Vec<String> = self.db.with(|conn| {
            let mut stmt = conn.prepare("SELECT user_id FROM profiles ORDER BY user_id")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()
        })?;
        let mut out = Vec::with_capacity(users.len());
        for user in users {
            if let Some(profile) = self.profile(&user)? {
                out.push((user, profile));
            }
        }
        Ok(out)
    }

    /// The profile of `user_id`, if their devices ever sent one.
    pub fn profile(&self, user_id: &str) -> Result<Option<ProfileRow>, StoreError> {
        Ok(self.db.with(|conn| {
            conn.query_row(
                "SELECT display_name, about, pet_species, pet_name, pet_born_at,
                        pet_died_at, pet_death_cause, pet_coarse, pet_share, games_off,
                        games_off_at, vyrds_on, vyrds_on_at, pipopipette_off,
                        pipopipette_off_at
                 FROM profiles WHERE user_id = ?1",
                params![user_id],
                |row| {
                    let species: Option<i32> = row.get(2)?;
                    let name: Option<String> = row.get(3)?;
                    let born: Option<i64> = row.get(4)?;
                    let died: Option<i64> = row.get(5)?;
                    let cause: Option<i32> = row.get(6)?;
                    let coarse: Option<i32> = row.get(7)?;
                    let share: Option<bool> = row.get(8)?;
                    let pet = match (species.and_then(PetSpecies::from_wire), name, born) {
                        (Some(species), Some(name), Some(born)) => Some(PetIdentity {
                            species,
                            name,
                            born_at_ms: born,
                            died: died.map(|at| {
                                (
                                    at,
                                    cause
                                        .and_then(DeathCause::from_wire)
                                        .unwrap_or(DeathCause::Hunger),
                                )
                            }),
                        }),
                        _ => None,
                    };
                    Ok(ProfileRow {
                        display_name: row.get(0)?,
                        about: row.get(1)?,
                        pet,
                        pet_coarse: coarse.and_then(PetBand::from_wire),
                        pet_share: share,
                        games_off: row.get(9)?,
                        games_off_at: row.get(10)?,
                        vyrds_on: row.get(11)?,
                        vyrds_on_at: row.get(12)?,
                        pipopipette_off: row.get(13)?,
                        pipopipette_off_at: row.get(14)?,
                    })
                },
            )
            .optional()
        })?)
    }
}
