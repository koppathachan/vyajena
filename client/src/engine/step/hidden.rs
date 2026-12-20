//! service-accounts and hidden-game-groups on the device (change
//! `service-class-referee`): the decisions the core takes about the referee's
//! service account and a chat's hidden game group, as pure functions over
//! facts the shell reads. The shared rules (the account class, the sync plan,
//! the parent's commit authority) live in `protocol`; these decide what this
//! device does with them.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use protocol::group_membership::GroupKind;
use protocol::hidden_game_groups::{HIDDEN_GAME_GROUP_CAPABILITY, SyncAction, sync_plan};
use protocol::service_accounts::{AccountClass, client_allows_add, may_be_referee};

/// How long a device that asked the parent's admins for a chat's hidden game
/// group waits before it asks again (hidden-game-groups: Games in a chat are
/// played in its hidden game group).
pub const REQUEST_RETRY: Duration = Duration::from_secs(60);

/// How long a sync action that did not land waits before it is queued again
/// (hidden-game-groups: The system keeps the game group in sync). The same wait
/// as the no-games removal pass.
pub const SYNC_RETRY: Duration = crate::games::opt_out::REMOVAL_RETRY;

/// hidden-game-groups: Hidden game groups need every member's app. Whether
/// every leaf of a chat lists `0xF0A9`: `leaves` holds each leaf's private
/// capability codes. A chat with no leaf is closed.
pub fn gate_open<'a>(leaves: impl IntoIterator<Item = &'a [u16]>) -> bool {
    let mut any = false;
    for capabilities in leaves {
        if !capabilities.contains(&HIDDEN_GAME_GROUP_CAPABILITY) {
            return false;
        }
        any = true;
    }
    any
}

/// The rule a chat's hidden game group follows, by the chat's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentRule {
    /// A DM: either user's device creates and keeps it.
    Dm,
    /// A named group or the lobby: its admin devices create and keep it.
    Admin,
}

/// The rule of a chat of `kind`, or `None` for a chat that has no hidden game
/// group (the channels group, a game group).
pub fn parent_rule(kind: GroupKind) -> Option<ParentRule> {
    match kind {
        GroupKind::Dm => Some(ParentRule::Dm),
        GroupKind::Named | GroupKind::System => Some(ParentRule::Admin),
        GroupKind::Channels | GroupKind::Game => None,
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
    /// A member's app does not list `0xF0A9`: "Everyone here needs the latest
    /// app to play".
    AppTooOld,
}

/// What [`setup`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupFacts {
    /// The parent chat's rule.
    pub rule: ParentRule,
    /// Whether this user is in the parent's admin set (named group, lobby).
    pub parent_admin: bool,
    /// Whether every leaf of the parent lists `0xF0A9`.
    pub gate_open: bool,
    /// Whether this device holds the chat's hidden game group and its link.
    pub linked: bool,
    /// How long ago this device last asked for it, if it did.
    pub requested_since: Option<Duration>,
}

/// hidden-game-groups: Games in a chat are played in its hidden game group;
/// Hidden game groups need every member's app. How this device gets the chat's
/// hidden game group: a DM member or a parent admin creates it, anyone else asks
/// the admins (again after [`REQUEST_RETRY`]), and nobody creates one or adds to
/// one while a member's app is too old.
pub fn setup(facts: SetupFacts) -> Setup {
    if facts.linked {
        return Setup::Ready;
    }
    if !facts.gate_open {
        return Setup::AppTooOld;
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
/// with the gate open, while the chat has none.
pub fn answers_request(
    rule: Option<ParentRule>,
    parent_admin: bool,
    gate_open: bool,
    linked: bool,
) -> bool {
    rule == Some(ParentRule::Admin) && parent_admin && gate_open && !linked
}

/// Where an own game event of a chat goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    /// Through the chat's hidden game group (shown and folded in the chat).
    HiddenGroup,
    /// Into the chat itself, as before hidden game groups.
    InChat,
}

/// la-pipopipette: Starting a game; hidden-game-groups: Games in a chat are
/// played in its hidden game group. A new game and every event of a game that
/// started in the hidden group go there; an event of a game that started in
/// the chat itself before hidden game groups keeps folding there. `rule` is the
/// chat's ([`parent_rule`]), `None` for a chat without a hidden game group.
pub fn route(
    rule: Option<ParentRule>,
    is_start: bool,
    hidden_game: bool,
    game_in_chat: bool,
) -> Route {
    if rule.is_none() {
        return Route::InChat;
    }
    if is_start || hidden_game || !game_in_chat {
        Route::HiddenGroup
    } else {
        Route::InChat
    }
}

/// How long an own game start waits for the chat's hidden game group to hold
/// every user the sync wants in it before it goes anyway.
pub const START_WAIT: Duration = Duration::from_secs(30);

/// la-pipopipette: Starting a game; hidden-game-groups: The system keeps the
/// game group in sync. An own game start goes into the chat's hidden game group
/// once the group holds every user the sync wants in it (`missing` of them do
/// not have a leaf yet), so no member is added after the start they need to
/// see the game; after [`START_WAIT`] it goes anyway, so a user who cannot be
/// added does not hold the game back. The sync adds users one commit at a time,
/// and a device that asked for the group may be welcomed before the others.
pub fn start_ready(missing: usize, waited: Duration) -> bool {
    missing == 0 || waited >= START_WAIT
}

/// What a message in a hidden game group carries, as far as keeping it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiddenContent {
    /// A game event.
    Game,
    /// A `RefereeHello` or a `SealedToReferee`.
    Referee,
    /// `GroupSettings`: the parent link and the referee.
    Settings,
    /// Anything else: text, media, a profile, a delete, a request.
    Other,
}

/// hidden-game-groups: Games in a chat are played in its hidden game group. A
/// hidden game group carries game events, the referee's messages and the
/// settings that link it and name its referee; anything else is dropped unseen.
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
/// user, and only a `RefereeHello` from a service account.
pub fn accepts_from(class: AccountClass, is_referee_hello: bool) -> bool {
    !class.is_service() || is_referee_hello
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
