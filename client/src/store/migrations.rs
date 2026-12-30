//! Schema migrations, embedded in the library and applied in order on open.
//! `PRAGMA user_version` records how many have been applied. Later task groups
//! add files; an applied migration is never edited.

use rusqlite::Connection;

use super::StoreError;

/// The migrations, in order. Migration `n` (1-based) moves the schema from
/// version `n - 1` to `n`.
const MIGRATIONS: &[&str] = &[
    include_str!("migrations/0001_local_store.sql"),
    include_str!("migrations/0002_device_state.sql"),
    include_str!("migrations/0003_messaging.sql"),
    include_str!("migrations/0004_inactive_devices.sql"),
    include_str!("migrations/0005_mentions.sql"),
    include_str!("migrations/0006_dms.sql"),
    include_str!("migrations/0007_media.sql"),
    include_str!("migrations/0008_blob_pending.sql"),
    include_str!("migrations/0009_named_groups.sql"),
    include_str!("migrations/0010_identity_retrust.sql"),
    include_str!("migrations/0011_deleted_messages.sql"),
    include_str!("migrations/0012_mute_prefs.sql"),
    include_str!("migrations/0013_presence.sql"),
    include_str!("migrations/0014_blocked_users.sql"),
    include_str!("migrations/0015_notifications.sql"),
    include_str!("migrations/0016_pet.sql"),
    include_str!("migrations/0017_self_presence_updated_at.sql"),
    include_str!("migrations/0018_sticker_library.sql"),
    include_str!("migrations/0019_history_floor.sql"),
    include_str!("migrations/0020_attestations.sql"),
    include_str!("migrations/0021_pet_feed_cooldown.sql"),
    include_str!("migrations/0022_chat_list_indexes.sql"),
    include_str!("migrations/0023_pet_overfeed_clear.sql"),
    include_str!("migrations/0024_games.sql"),
    include_str!("migrations/0025_game_groups.sql"),
    include_str!("migrations/0026_game_notified.sql"),
    include_str!("migrations/0027_message_quiet.sql"),
    include_str!("migrations/0028_game_start_quiet.sql"),
    include_str!("migrations/0029_channels.sql"),
    include_str!("migrations/0030_pet_coarse.sql"),
    include_str!("migrations/0031_pet_share.sql"),
    include_str!("migrations/0032_tls_rotation.sql"),
    include_str!("migrations/0033_owner.sql"),
    include_str!("migrations/0034_games_off.sql"),
    include_str!("migrations/0035_game_push.sql"),
    include_str!("migrations/0036_service_class_referee.sql"),
    include_str!("migrations/0037_game_removals.sql"),
    include_str!("migrations/0038_pet_half_life.sql"),
    include_str!("migrations/0039_channels_seen.sql"),
    include_str!("migrations/0040_channel_archives.sql"),
    include_str!("migrations/0041_reactions.sql"),
    include_str!("migrations/0042_game_settings.sql"),
    include_str!("migrations/0043_vyrds.sql"),
    include_str!("migrations/0044_vyrds_results.sql"),
    include_str!("migrations/0045_game_exits.sql"),
    include_str!("migrations/0046_staged_rejoin.sql"),
    include_str!("migrations/0047_readd_questions.sql"),
    include_str!("migrations/0048_device_names.sql"),
    include_str!("migrations/0049_vyrds_behind.sql"),
    include_str!("migrations/0050_quiet_devices.sql"),
    include_str!("migrations/0051_failed_tombstones.sql"),
    include_str!("migrations/0052_invite_proof.sql"),
];

/// The migration that adds `messages.quiet`, after which existing rows are
/// backfilled from their content.
const QUIET_MIGRATION: usize = 27;

/// The migration after which a game's start card is quiet too, so every row
/// is backfilled again.
const START_QUIET_MIGRATION: usize = 28;

/// The migration that adds the coarse pet state columns (change
/// `activity-pet-visible-to-others`).
const PET_COARSE_MIGRATION: usize = 30;

/// The migration that adds `profiles.pet_share`.
const PET_SHARE_MIGRATION: usize = 31;

/// The migration that adds the TLS rotation authority and sequence to
/// `account` (change `tls-key-rotation`).
const TLS_ROTATION_MIGRATION: usize = 32;

/// The migration that adds `account.owner_user_id` (change `co-admins`).
const OWNER_MIGRATION: usize = 33;

/// The migration that adds `profiles.games_off` (change `no-games-switch`).
const GAMES_OFF_MIGRATION: usize = 34;

/// The migration that adds the pinned account class and the hidden game group
/// tables (change `service-class-referee`).
const SERVICE_CLASS_MIGRATION: usize = 36;

/// The migration that adds `reactions`, after which the reactions stored
/// before are read from their content (change `pet-reactions`).
const REACTIONS_MIGRATION: usize = 41;

/// The migration that adds `profiles.vyrds_on` and `profiles.pipopipette_off`
/// (change `vyrds-games`).
const GAME_SETTINGS_MIGRATION: usize = 42;

/// The migration after which the stuck failed tombstones are hidden (change
/// `clear-failed-deletes`).
const FAILED_TOMBSTONES_MIGRATION: usize = 51;

/// The schema version this library writes.
pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

pub(super) fn apply(conn: &mut Connection) -> Result<(), StoreError> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if current > SCHEMA_VERSION {
        return Err(StoreError::NewerSchema {
            found: current,
            supported: SCHEMA_VERSION,
        });
    }
    let start = usize::try_from(current).unwrap_or(0);
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(start) {
        let version = index + 1;
        let tx = conn.transaction()?;
        if version == QUIET_MIGRATION {
            // `ADD COLUMN` has no `IF NOT EXISTS`: skip it on a re-apply (the
            // store's upgrade tests roll `user_version` back and reopen).
            if !has_column(&tx, "messages", "quiet")? {
                tx.execute_batch(sql)?;
            }
            super::messages::backfill_quiet(&tx)?;
        } else if version == PET_COARSE_MIGRATION {
            // Same re-apply guard as above.
            if !has_column(&tx, "profiles", "pet_coarse")? {
                tx.execute_batch(sql)?;
            }
        } else if version == PET_SHARE_MIGRATION {
            // Same re-apply guard as above.
            if !has_column(&tx, "profiles", "pet_share")? {
                tx.execute_batch(sql)?;
            }
        } else if version == TLS_ROTATION_MIGRATION {
            // Same re-apply guard as above.
            if !has_column(&tx, "account", "tls_rotation_seq")? {
                tx.execute_batch(sql)?;
            }
        } else if version == OWNER_MIGRATION {
            // Same re-apply guard as above.
            if !has_column(&tx, "account", "owner_user_id")? {
                tx.execute_batch(sql)?;
            }
        } else if version == GAMES_OFF_MIGRATION {
            // Same re-apply guard as above.
            if !has_column(&tx, "profiles", "games_off")? {
                tx.execute_batch(sql)?;
            }
        } else if version == SERVICE_CLASS_MIGRATION {
            // Same re-apply guard as above.
            if !has_column(&tx, "identity_keys", "account_class")? {
                tx.execute_batch(sql)?;
            }
        } else if version == GAME_SETTINGS_MIGRATION {
            // Same re-apply guard as above.
            if !has_column(&tx, "profiles", "vyrds_on")? {
                tx.execute_batch(sql)?;
            }
        } else if version == START_QUIET_MIGRATION {
            tx.execute_batch(sql)?;
            super::messages::backfill_quiet(&tx)?;
        } else if version == REACTIONS_MIGRATION {
            tx.execute_batch(sql)?;
            super::reactions::backfill(&tx)?;
        } else if version == FAILED_TOMBSTONES_MIGRATION {
            tx.execute_batch(sql)?;
            super::messages::hide_failed_tombstones(&tx)?;
        } else {
            tx.execute_batch(sql)?;
        }
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
        tracing::info!(version, "applied database migration");
    }
    Ok(())
}

fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, StoreError> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
    for name in names {
        if name? == column {
            return Ok(true);
        }
    }
    Ok(false)
}
