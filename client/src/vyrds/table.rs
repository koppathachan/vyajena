//! vyrds-games: The referee is the judge of a Vyrds game. The game as the
//! referee last described it to this device, for the app's board.

use crate::engine::step::vyrds::Table;
use crate::store::VyrdsRequestRow;

/// The state of one Vyrds game as this device holds it. The view, the ruleset
/// and the refusal are `vyrds.v1` bytes, passed on untouched.
#[derive(Clone, PartialEq, Eq)]
pub struct VyrdsTableView {
    /// The number of accepted moves.
    pub move_number: u32,
    /// The device's own view, with its user's rack, when it holds a current
    /// one; otherwise the table with no rack. Empty before the referee's
    /// first answer.
    pub view: Vec<u8>,
    /// Whether `view` is the device's own view.
    pub own: bool,
    /// The game's ruleset; empty until the referee sent it.
    pub ruleset: Vec<u8>,
    /// The refusal of this device's last move; empty when there is none.
    pub refusal: Vec<u8>,
    /// A move of this device waits for the referee's answer (vyrds-games: The
    /// game waits for the referee).
    pub move_waiting: bool,
}

impl std::fmt::Debug for VyrdsTableView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VyrdsTableView")
            .field("move_number", &self.move_number)
            .field("view_bytes", &self.view.len())
            .field("own", &self.own)
            .field("refused", &!self.refusal.is_empty())
            .field("move_waiting", &self.move_waiting)
            .finish_non_exhaustive()
    }
}

impl VyrdsTableView {
    /// The view of a game from what the device keeps of it.
    pub fn new(table: Option<Table>, requests: &[VyrdsRequestRow]) -> Self {
        let table = table.unwrap_or_default();
        let own = table.own_is_current();
        Self {
            move_number: table.move_number,
            view: if own {
                table.own_view
            } else {
                table.public_view
            },
            own,
            ruleset: table.ruleset,
            refusal: table.refusal,
            move_waiting: requests.iter().any(|request| request.is_move),
        }
    }
}
