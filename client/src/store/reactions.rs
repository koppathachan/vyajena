//! pet-reactions: which reactions each message has. The reaction messages
//! themselves are ordinary stored messages; this table names their targets.

use std::collections::HashMap;

use rusqlite::{Connection, params};

use super::{Store, StoreError, StoredMessage};
use crate::events::{DeviceId, MessageId};
use crate::messaging::{Decoded, ReactionContent, decode};

/// A message as a reaction names it: its sender device and `msg_id`.
pub type ReactionTarget = (DeviceId, [u8; protocol::message_delivery::MSG_ID_LEN]);

/// One stored reaction message, in the order it counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionRow {
    /// The reaction message's local id.
    pub id: MessageId,
    /// What it answers.
    pub target: ReactionTarget,
    /// Who reacted, `<username>@<server_id>`.
    pub user: String,
    /// The `ReactionPose` on the wire; 0 removes.
    pub pose: i32,
}

/// The reactions that count, by target (pet-reactions: One reaction per
/// person): for each user the last of `rows`, in the place of that user's first
/// one, and none when the last one removes it.
pub fn counting(
    rows: impl IntoIterator<Item = ReactionRow>,
) -> HashMap<ReactionTarget, Vec<ReactionRow>> {
    let mut by_target: HashMap<ReactionTarget, Vec<ReactionRow>> = HashMap::new();
    for row in rows {
        let reactions = by_target.entry(row.target).or_default();
        let place = reactions.iter().position(|r| r.user == row.user);
        match (place, row.pose) {
            (Some(at), 0) => {
                reactions.remove(at);
            }
            (Some(at), _) => {
                if let Some(slot) = reactions.get_mut(at) {
                    *slot = row;
                }
            }
            (None, 0) => {}
            (None, _) => reactions.push(row),
        }
    }
    by_target.retain(|_, reactions| !reactions.is_empty());
    by_target
}

/// Records the reaction `content` carries, if it is a well-formed one, for the
/// message row `id` just stored.
pub(super) fn record(
    conn: &Connection,
    id: i64,
    chat: i64,
    user: &str,
    content: &[u8],
) -> Result<(), StoreError> {
    let Decoded::Reaction(Some(ReactionContent {
        target_device,
        target_msg_id,
        pose,
        ..
    })) = decode(content).body
    else {
        return Ok(());
    };
    conn.execute(
        "INSERT OR REPLACE INTO reactions
             (local_id, chat_id, user_id, target_device, target_msg_id, pose)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id, chat, user, target_device, target_msg_id, pose],
    )?;
    Ok(())
}

/// Records the reactions an earlier version stored without knowing them
/// (pet-reactions: Older apps show nothing), run once by the migration.
pub(super) fn backfill(conn: &Connection) -> Result<(), StoreError> {
    let mut stmt = conn.prepare(
        "SELECT local_id, chat_id, sender_user, content FROM messages WHERE kind = 'settings'",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, chat, user, content) in rows {
        record(conn, id, chat, &user, &content)?;
    }
    Ok(())
}

impl Store {
    /// The reactions that count in `chat`, by target, oldest reactor first
    /// (pet-reactions: One reaction per person): by `server_seq`, an own one
    /// still sending as the newest, a failed one not at all.
    pub fn reactions_in(
        &self,
        chat: i64,
    ) -> Result<HashMap<ReactionTarget, Vec<ReactionRow>>, StoreError> {
        self.reaction_rows(chat, "m.status <> 'failed'")
    }

    /// The server-accepted reactions that count in `chat`, as stored messages
    /// (pet-reactions: Reactions reach a new device).
    pub fn accepted_reactions_in(&self, chat: i64) -> Result<Vec<StoredMessage>, StoreError> {
        let mut out = Vec::new();
        for (_, rows) in self.reaction_rows(chat, "m.server_seq IS NOT NULL")? {
            for row in rows {
                out.extend(self.message(row.id)?);
            }
        }
        out.sort_by_key(|m| m.server_seq);
        Ok(out)
    }

    fn reaction_rows(
        &self,
        chat: i64,
        which: &str,
    ) -> Result<HashMap<ReactionTarget, Vec<ReactionRow>>, StoreError> {
        let rows = self.db.with(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT r.local_id, r.target_device, r.target_msg_id, r.user_id, r.pose
                 FROM reactions r JOIN messages m ON m.local_id = r.local_id
                 WHERE r.chat_id = ?1 AND {which}
                 ORDER BY m.server_seq IS NULL, m.server_seq, m.local_id"
            ))?;
            let rows = stmt.query_map(params![chat], |row| {
                Ok(ReactionRow {
                    id: MessageId(row.get(0)?),
                    target: (row.get(1)?, row.get(2)?),
                    user: row.get(3)?,
                    pose: row.get(4)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        Ok(counting(rows))
    }
}
