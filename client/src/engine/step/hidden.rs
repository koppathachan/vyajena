//! service-accounts and hidden-game-groups on the device (change
//! `service-class-referee`): the decisions the core takes about the referee's
//! service account and a chat's hidden game group, as pure functions over
//! facts the shell reads. The shared rules (the account class, the sync plan,
//! the parent's commit authority) live in `protocol`; these decide what this
//! device does with them.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use protocol::group_membership::GroupKind;
use protocol::hidden_game_groups::{SyncAction, sync_plan};
use protocol::service_accounts::{AccountClass, client_allows_add, may_be_referee};

/// How long a device that asked the parent's admins for a chat's hidden game
/// group waits before it asks again (hidden-game-groups: Games in a chat are
/// played in its hidden game group).
pub const REQUEST_RETRY: Duration = Duration::from_secs(60);

/// How long a sync action that did not land waits before it is queued again
/// (hidden-game-groups: The system keeps the game group in sync). The same wait
/// as the no-games removal pass.
pub const SYNC_RETRY: Duration = crate::games::opt_out::REMOVAL_RETRY;

/// The rule a chat's hidden game group follows, by the chat's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentRule {
    /// A DM: either user's device creates and keeps it.
    Dm,
    /// A named group, the lobby or the channels group: its admin devices create
    /// and keep it.
    Admin,
}

/// The rule of a chat of `kind`, or `None` for a chat that has no hidden game
/// group (a game group).
pub fn parent_rule(kind: GroupKind) -> Option<ParentRule> {
    match kind {
        GroupKind::Dm => Some(ParentRule::Dm),
        GroupKind::Named | GroupKind::System | GroupKind::Channels => Some(ParentRule::Admin),
        GroupKind::Game => None,
    }
}

/// What a device does to have a chat's hidden game group to play in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setup {
    /// It holds the group and its link: play.
    Ready,
    /// Create it with `GameGroups.CreateGameGroup`.
    Create,
    /// Ask the parent's admin devices with a silent `GameGroupRequest`.
    Request,
    /// It asked a moment ago: wait for an admin device.
    Wait,
}

/// What [`setup`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupFacts {
    /// The parent chat's rule.
    pub rule: ParentRule,
    /// Whether this user is in the parent's admin set (named group, lobby).
    pub parent_admin: bool,
    /// Whether this device holds the chat's hidden game group and its link.
    pub linked: bool,
    /// How long ago this device last asked for it, if it did.
    pub requested_since: Option<Duration>,
}

/// hidden-game-groups: Games in a chat are played in its hidden game group;
/// Hidden game groups need every member's app. How this device gets the chat's
/// hidden game group: a DM member or a parent admin creates it, and anyone else
/// asks the admins (again after [`REQUEST_RETRY`]), whatever the chat's leaves
/// list: the server's enforced minimum app version stands for every member's
/// app (change `referee-always-on`, D2).
pub fn setup(facts: SetupFacts) -> Setup {
    if facts.linked {
        return Setup::Ready;
    }
    match facts.rule {
        ParentRule::Dm => Setup::Create,
        ParentRule::Admin if facts.parent_admin => Setup::Create,
        ParentRule::Admin => {
            if facts
                .requested_since
                .is_none_or(|since| since >= REQUEST_RETRY)
            {
                Setup::Request
            } else {
                Setup::Wait
            }
        }
    }
}

/// Whether a device that received a `GameGroupRequest` in a chat creates the
/// chat's hidden game group: an admin device of a named group or the lobby,
/// while the chat has none.
pub fn answers_request(rule: Option<ParentRule>, parent_admin: bool, linked: bool) -> bool {
    rule == Some(ParentRule::Admin) && parent_admin && !linked
}

/// Where an own game event of a chat goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Through the chat's hidden game group (shown and folded in the chat).
    HiddenGroup,
    /// Into the group itself: a game group's own games.
    InGroup,
    /// Nowhere: the game started in the chat itself before hidden game groups
    /// and is void ("Cancelled").
    Refused,
}

/// la-pipopipette: Starting a game; hidden-game-groups: Games in a chat are
/// played in its hidden game group. In a chat that can have a hidden game group
/// (`rule` is the chat's [`parent_rule`]), every own game event goes through it,
/// never into the chat itself: an event of a game that started in the chat
/// itself before hidden game groups (`legacy_game`) is refused, since that game
/// is void. A game group's own games stay in it.
pub fn route(rule: Option<ParentRule>, legacy_game: bool) -> Route {
    match (rule, legacy_game) {
        (None, _) => Route::InGroup,
        (Some(_), true) => Route::Refused,
        (Some(_), false) => Route::HiddenGroup,
    }
}

/// hidden-game-groups: Games in a chat are played in its hidden game group. A
/// game event received in a group of `kind`, outside any game group, is kept
/// only where no hidden game group can exist: a game event in a DM, a named
/// group, the lobby or the channels group itself is dropped.
pub fn keeps_game_in(kind: GroupKind) -> bool {
    parent_rule(kind).is_none()
}

/// channels: Channel games have open seats only. Whether a received start by
/// `sender` naming `players` is kept in a channel: it names nobody else, since
/// no device knows who joined a channel.
pub fn channel_start_allowed<U: PartialEq>(players: &[U], sender: &U) -> bool {
    players.iter().all(|player| player == sender)
}

/// What [`keeps_channel_event`] reads about a game event received in the game
/// group the channels share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelEventFacts {
    /// Whether its encrypted content names a channel with a well-formed id.
    pub names_channel: bool,
    /// Whether it is no start, or a start [`channel_start_allowed`] allows.
    pub start_allowed: bool,
    /// Where the channel was archived in the server's order, if it was.
    pub archived_seq: Option<u64>,
    /// Where the event is in that order.
    pub server_seq: u64,
}

/// channels: Games in a channel; Archiving a channel voids its unfinished games.
/// Whether a received channel game event is kept; any other is dropped unseen.
pub fn keeps_channel_event(facts: ChannelEventFacts) -> bool {
    facts.names_channel
        && facts.start_allowed
        && facts
            .archived_seq
            .is_none_or(|archived| facts.server_seq <= archived)
}

/// How long an own game start waits for the chat's hidden game group to hold
/// every user the sync wants in it before it goes without them (never in a DM).
pub const START_WAIT: Duration = Duration::from_secs(30);

/// How long, in connected time, an own game event waits for the chat's hidden
/// game group and its referee before it fails with [`GAME_SETUP_FAILED`]
/// (hidden-game-groups: Games in a chat are played in its hidden game group).
pub const GAME_SETUP_TIMEOUT: Duration = Duration::from_secs(120);

/// The failure an own game event that timed out waiting for its hidden game
/// group records; the app shows "Couldn't set up the game".
pub const GAME_SETUP_FAILED: &str = "the game could not be set up";

/// la-pipopipette: Starting a game; hidden-game-groups: Games in a chat are
/// played in its hidden game group; The system keeps the game group in sync.
/// An own game start goes into the chat's hidden game group once the group holds
/// the referee the server offers (`referee_in`; true when it offers none),
/// which is never waived: a game is never played without the offered referee. It also waits for every other user the sync wants in the group
/// (`missing` of them have no leaf yet), so no member is added after the start
/// they need to see the game, but only for [`START_WAIT`], so a user who cannot
/// be added (an app that cannot connect) holds nothing back.
///
/// In a DM the other user is never waived either: they are the only opponent,
/// and could never read a start sent before they were added.
pub fn start_ready(rule: ParentRule, referee_in: bool, missing: usize, waited: Duration) -> bool {
    let waived = match rule {
        ParentRule::Dm => false,
        ParentRule::Admin => waited >= START_WAIT,
    };
    referee_in && (missing == 0 || waived)
}

/// hidden-game-groups: Games in a chat are played in its hidden game group. The
/// users an own game start waits for in a chat with `members`: them, and both
/// users of a DM (`dm_users`). The peer of a DM just opened has no device in it
/// yet, and one added to the game group after the start could never read it.
pub fn start_audience<'a>(
    members: &'a BTreeSet<String>,
    dm_users: &'a Option<(String, String)>,
) -> BTreeSet<&'a str> {
    let dm = dm_users.iter().flat_map(|(a, b)| [a, b]);
    members.iter().chain(dm).map(String::as_str).collect()
}

/// hidden-game-groups: Games in a chat are played in its hidden game group.
/// Whether an own game event that cannot go out yet has waited too long: for
/// [`GAME_SETUP_TIMEOUT`] since the later of its creation and the current
/// connection, so one queued offline gets the full wait once connected.
pub fn setup_timed_out(
    created_at: std::time::SystemTime,
    connected_at: std::time::SystemTime,
    now: std::time::SystemTime,
) -> bool {
    let since = created_at.max(connected_at);
    now.duration_since(since).unwrap_or_default() >= GAME_SETUP_TIMEOUT
}

/// What a message in a hidden game group carries, as far as keeping it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiddenContent {
    /// A game event.
    Game,
    /// A `RefereeHello` or a `SealedToReferee`.
    Referee,
    /// A `VyrdsDeviceKey`, a `VyrdsToReferee` or a `VyrdsFromReferee`.
    Vyrds,
    /// `GroupSettings`: the parent link and the referee.
    Settings,
    /// Anything else: text, media, a profile, a delete, a request.
    Other,
}

/// hidden-game-groups: Games in a chat are played in its hidden game group. A
/// hidden game group carries game events, the referee's messages, the Vyrds
/// bodies and the settings that link it and name its referee; anything else is
/// dropped unseen.
pub fn keeps(content: HiddenContent) -> bool {
    content != HiddenContent::Other
}

/// What [`link_valid`] reads about a `GroupSettings.parent_group_id` received in
/// a game group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkFacts {
    /// The named chat's rule, `None` if this device does not hold it or it
    /// cannot have a hidden game group.
    pub rule: Option<ParentRule>,
    /// Whether the sender may manage the chat's game group: a user of the DM,
    /// or in the parent's current admin set.
    pub sender_authorised: bool,
    /// Whether the chat is linked to another game group already.
    pub parent_taken: bool,
    /// Whether every user with a leaf in the game group, but the referee, is a
    /// member of the chat.
    pub members_in_parent: bool,
}

/// hidden-game-groups: Hidden game groups never appear in any list. A parent
/// link is honoured only from a device with commit authority in the chat,
/// naming a chat this device holds that has no other game group, and only while
/// the game group holds nobody from outside the chat.
pub fn link_valid(facts: LinkFacts) -> bool {
    facts.rule.is_some()
        && facts.sender_authorised
        && !facts.parent_taken
        && facts.members_in_parent
}

/// hidden-game-groups: Hidden game group commit authority follows its parent.
/// In a DM's game group, whether the member Removes `removed` (their target
/// users) from a device of `committer` are accepted: a Remove of the other DM
/// user's devices only while that user's pinned `Profile` has games off
/// (`games_off`), since it only finishes their own games-off flow and never
/// drops an opponent at will.
pub fn dm_removes_allowed<'a>(
    committer: &str,
    removed: impl IntoIterator<Item = &'a str>,
    games_off: impl Fn(&str) -> bool,
) -> bool {
    removed
        .into_iter()
        .all(|target| target == committer || games_off(target))
}

/// service-accounts: Clients accept only referee messages from a service
/// account. Whether a message from a sender of `class` is read: anything from a
/// user, and only a referee's own body (a `RefereeHello` or a
/// `VyrdsFromReferee`) from a service account.
pub fn accepts_from(class: AccountClass, is_referee_body: bool) -> bool {
    !class.is_service() || is_referee_body
}

/// service-accounts: Only a service referee can be named referee; The referee
/// lives on its own game server. Whether `GroupSettings.referee_user_id` naming
/// `referee`, whose pinned class is `class`, is applied on a device of
/// `own_user` on `own_server`: a referee-class account on another server, or
/// (on the referee's own core) this device's own user.
pub fn referee_applies(
    class: AccountClass,
    referee: &str,
    own_user: &str,
    own_server: &str,
) -> bool {
    referee == own_user || may_be_referee(class, referee, own_server)
}

/// service-accounts: Clients add the referee only to game groups. Whether a
/// device may add, or accept an Add of, a device of `class` into a group
/// that carries the game marker or not.
pub fn add_allowed(class: AccountClass, has_game_marker: bool) -> bool {
    client_allows_add(class, has_game_marker)
}

/// service-accounts: Service accounts are never listed. The users of `members`
/// that may appear in a list, by their pinned class.
pub fn listed<T>(
    members: impl IntoIterator<Item = T>,
    class_of: impl Fn(&T) -> AccountClass,
) -> Vec<T> {
    members
        .into_iter()
        .filter(|member| protocol::service_accounts::is_listed(class_of(member)))
        .collect()
}

/// What [`sync`] reads about one hidden game group.
#[derive(Debug, Clone)]
pub struct SyncFacts<'a> {
    /// The users the group should hold
    /// ([`protocol::hidden_game_groups::desired_members`]).
    pub desired: BTreeSet<String>,
    /// The users with a leaf in it.
    pub actual: BTreeSet<String>,
    /// This device's user.
    pub own_user: &'a str,
    /// The parent's rule: in a DM's game group a device removes only the
    /// other DM user's devices, never the referee's.
    pub rule: ParentRule,
    /// A DM's two users.
    pub dm_users: Option<(&'a str, &'a str)>,
    /// The actions this device queued and did not see land, with how long ago.
    pub pending: BTreeMap<SyncAction, Duration>,
    /// The pending actions whose job is queued or committing now.
    pub busy: BTreeSet<SyncAction>,
}

/// What a sync pass does in one hidden game group.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncDecision {
    /// Queue a commit for each, and keep it pending from now.
    pub queue: Vec<SyncAction>,
    /// Keep pending as they were.
    pub keep: Vec<SyncAction>,
    /// Drop: landed, made unneeded by another device's commit, or no longer
    /// wanted.
    pub done: Vec<SyncAction>,
}

/// hidden-game-groups: The system keeps the game group in sync; no-games: Admin
/// devices remove opted-out members from game groups. The diff of the desired
/// set against the group's leaves, without the own user, and in a DM's game
/// group without Removes of anyone but the other DM user (a user who turned
/// games off cannot remove their own last leaf, so the other user's device
/// does). An action already pending is queued
/// again only when its job is neither queued nor committing and it was queued
/// [`SYNC_RETRY`] or more ago; a pending action no longer in the diff is done.
pub fn sync(facts: &SyncFacts<'_>) -> SyncDecision {
    let wanted: Vec<SyncAction> = sync_plan(
        &facts.desired,
        &facts.actual,
        &BTreeSet::new(),
        facts.own_user,
    )
    .into_iter()
    .filter(|action| match (facts.rule, action) {
        (ParentRule::Dm, SyncAction::Remove(user)) => {
            facts.dm_users.is_some_and(|(a, b)| user == a || user == b)
        }
        _ => true,
    })
    .collect();
    let mut decision = SyncDecision::default();
    for action in &wanted {
        match facts.pending.get(action) {
            None => decision.queue.push(action.clone()),
            Some(since) => {
                let busy = facts.busy.contains(action);
                if crate::games::opt_out::removal_due(busy, Some(*since)) {
                    decision.queue.push(action.clone());
                } else {
                    decision.keep.push(action.clone());
                }
            }
        }
    }
    decision.done = facts
        .pending
        .keys()
        .filter(|action| !wanted.contains(action))
        .cloned()
        .collect();
    decision
}
