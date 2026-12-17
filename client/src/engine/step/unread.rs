//! local-notifications: One unread rule, over one stored message's fields.
//! `Store::unread_in` counts the same rows in SQL.

/// What a stored row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// Shown in the history.
    Chat,
    /// A profile update.
    Profile,
    /// Group settings or a channel directory.
    Settings,
}

/// The fields of a stored message the rule reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnreadRow {
    /// Its local id, in arrival order.
    pub local_id: i64,
    pub kind: RowKind,
    /// Sent by this user.
    pub outgoing: bool,
    /// A game event or a delete tombstone: never new content.
    pub quiet: bool,
    /// Hidden from the history.
    pub hidden: bool,
    /// Deleted.
    pub deleted: bool,
}

/// Whether `row` counts as unread in a chat read up to `read_up_to` (0: never
/// read): a received chat message after the read mark that shows as new
/// content.
pub fn is_unread(row: &UnreadRow, read_up_to: i64) -> bool {
    row.kind == RowKind::Chat
        && !row.outgoing
        && !row.quiet
        && !row.hidden
        && !row.deleted
        && row.local_id > read_up_to
}
