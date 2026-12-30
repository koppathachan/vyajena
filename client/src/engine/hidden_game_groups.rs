//! hidden-game-groups and service-accounts in the engine (change
//! `service-class-referee`): the I/O around a chat's hidden game group. It
//! reads the facts, asks `step::hidden` and `protocol::hidden_game_groups` what
//! to do, and does it: `GameGroups.CreateGameGroup`, the silent
//! `GameGroupRequest`, the parent link settings and the sync pass's commits.

use std::collections::{BTreeMap, BTreeSet};
use std::time::SystemTime;

use openmls::prelude::tls_codec::Serialize as _;
use openmls_traits::OpenMlsProvider as _;
use protocol::hidden_game_groups::{Parent, SyncAction, desired_members};
use protocol::service_accounts::{AccountClass, server_of};

use super::step::hidden::{self as rule, ParentRule, Setup, SetupFacts, SyncFacts};
use super::{Engine, EngineError, Job};
use crate::client::ClientError;
use crate::events::{Event, UserId};
use crate::membership::pause;
use crate::mls::group as mls_group;
use crate::net::NetError;
use crate::pb;
use crate::store::{MAIN_CHAT, OutgoingMessage, Store};

/// What the engine knows about a chat that can have a hidden game group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParentFacts {
    /// The chat's group id.
    pub group_id: Vec<u8>,
    /// Its chat id.
    pub chat: i64,
    /// Its rule.
    pub rule: ParentRule,
    /// A DM's two users.
    pub dm_users: Option<(String, String)>,
    /// A named group's, the lobby's or the channels group's current admin set.
    pub admins: Vec<String>,
    /// The users in it, those who are away included.
    pub members: BTreeSet<String>,
    /// The members whose every device is paused.
    pub away: BTreeSet<String>,
    /// The referee this device's server offers, if it may be one.
    pub referee: Option<String>,
}

/// hidden-game-groups: Removal from a game group never decides a game. Each of
/// `removed` left with no member device in `group` is recorded as removed at
/// `server_seq` of the log of `chat`, where the group's games are stored, so the
/// fold voids the games they still take part in. Runs in the transaction that
/// merges the commit: a merged commit is never handled again. Returns whether
/// it recorded any.
pub(super) fn record_game_removals(
    store: &Store,
    chat: i64,
    group: &openmls::prelude::MlsGroup,
    removed: &[UserId],
    server_seq: u64,
) -> Result<bool, EngineError> {
    let members = pause::member_users(group);
    let mut any = false;
    for user in removed.iter().filter(|user| !members.contains(user)) {
        store.mark_game_removal(chat, &user.to_string(), server_seq)?;
        any = true;
    }
    if any {
        tracing::info!(chat, server_seq, "a user left a game group");
    }
    Ok(any)
}

impl ParentFacts {
    /// Whether `user` may manage the chat's hidden game group: a user of the
    /// DM, or in the chat's admin set.
    pub(crate) fn authorised(&self, user: &str) -> bool {
        match (&self.rule, &self.dm_users) {
            (ParentRule::Dm, Some((a, b))) => a == user || b == user,
            (ParentRule::Dm, None) => false,
            (ParentRule::Admin, _) => self.admins.iter().any(|admin| admin == user),
        }
    }

    /// The chat as `protocol::hidden_game_groups` reads it.
    pub(crate) fn rule_for_check(&self) -> Parent<'_> {
        match (&self.rule, &self.dm_users) {
            (ParentRule::Dm, Some((a, b))) => Parent::Dm {
                users: (a.as_str(), b.as_str()),
            },
            _ => Parent::Admin,
        }
    }

    /// The admin set a new hidden game group of this chat starts with.
    fn game_group_admins(&self) -> Vec<String> {
        match (&self.rule, &self.dm_users) {
            (ParentRule::Dm, Some((a, b))) => vec![a.clone(), b.clone()],
            _ => self.admins.clone(),
        }
    }
}

impl Engine {
    /// The pinned account class of each of `users`.
    pub(super) fn classes_of<'a>(
        &self,
        users: impl Iterator<Item = &'a UserId>,
    ) -> BTreeMap<UserId, AccountClass> {
        users
            .map(|user| {
                let class = self
                    .store()
                    .pinned_class(&user.to_string())
                    .unwrap_or(AccountClass::User);
                (user.clone(), class)
            })
            .collect()
    }

    /// service-accounts: The server offers one referee to its clients; The
    /// referee lives on its own game server. The offered referee, if it is on
    /// another server and not pinned as anything but a referee (its class is
    /// checked again on the KeyPackage fetch that adds it).
    pub(super) fn offered_referee(&self) -> Option<String> {
        let referee = self.store().offered_referee().ok()??;
        if server_of(&referee).is_none_or(|server| server == self.account.server_id) {
            return None;
        }
        match self.store().pinned_identity_key(&referee).ok()? {
            Some(pinned) if pinned.class != AccountClass::Referee => None,
            _ => Some(referee),
        }
    }

    /// The facts of the chat whose group id is `group_id`, if this device holds
    /// it open and it can have a hidden game group.
    pub(super) fn chat_facts(&self, group_id: &[u8]) -> Option<ParentFacts> {
        let group = self.groups.get(group_id)?;
        let rule = rule::parent_rule(mls_group::kind_of(group.extensions()))?;
        let chat = if self.is_main(group_id) {
            MAIN_CHAT
        } else {
            let row = self.store().dm_by_group(group_id).ok()??;
            if row.closed_at.is_some() || row.channel.is_some() {
                return None;
            }
            row.chat
        };
        let away = pause::away_users(group);
        Some(ParentFacts {
            group_id: group_id.to_vec(),
            chat,
            rule,
            dm_users: mls_group::dm_users(group.extensions()),
            admins: mls_group::admin_set(group.extensions()).unwrap_or_default(),
            members: group_users(group),
            away: away.iter().map(ToString::to_string).collect(),
            referee: self.offered_referee(),
        })
    }

    /// The facts of the chat the hidden game group `group_id` is linked to.
    pub(super) fn parent_facts(&self, group_id: &[u8]) -> Option<ParentFacts> {
        let parent = self.store().game_group_parent(group_id).ok()??;
        self.chat_facts(&parent)
    }

    /// What receiving an application message in `group_id` reads about hidden
    /// game groups.
    pub(super) fn hidden_context(&self, group_id: &[u8]) -> crate::messaging::HiddenContext {
        let mut context = crate::messaging::HiddenContext {
            own_server: self.account.server_id.clone(),
            ..Default::default()
        };
        let is_game = self
            .groups
            .get(group_id)
            .is_some_and(|group| mls_group::is_game(group.extensions()));
        if !is_game {
            return context;
        }
        if let Some(facts) = self.parent_facts(group_id) {
            context.linked_chat = Some(facts.chat);
            context.linked_to_channels = self
                .store()
                .is_channels_group(&facts.group_id)
                .unwrap_or(false);
        }
        context.parents = self
            .groups
            .keys()
            .filter_map(|id| self.chat_facts(id).map(|facts| (id.clone(), facts)))
            .collect();
        context
    }

    /// hidden-game-groups: A late link loses no game. Links each open game group
    /// that has no chat yet from the settings it already received, if they
    /// check out now.
    pub(super) fn retry_game_group_links(&self) -> Result<(), EngineError> {
        let store = self.store();
        for row in store.dms()? {
            if !row.game
                || !row.joined
                || row.closed_at.is_some()
                || store.game_group_parent(&row.group_id)?.is_some()
                || store.settings_in(row.chat)?.is_empty()
            {
                continue;
            }
            let Some(group) = self.side_group(&row.group_id) else {
                continue;
            };
            let link = crate::messaging::Link {
                group,
                group_id: &row.group_id,
                hidden: &self.hidden_context(&row.group_id),
            };
            let admins = mls_group::admin_set(group.extensions()).unwrap_or_default();
            let games = store.transaction(|| {
                crate::messaging::retry_link(store, &link, &admins, &self.user(), self.now())
            })?;
            if let Some(games) = games {
                self.emit_received(crate::messaging::Received::GameGroupLinked { games });
            }
        }
        Ok(())
    }

    /// Whether this user may manage the hidden game group `group_id`, by its
    /// chat's rule; `None` when it is not a linked hidden game group.
    pub(super) fn manages_hidden(&self, group_id: &[u8]) -> Option<bool> {
        self.parent_facts(group_id)
            .map(|facts| facts.authorised(&self.user().to_string()))
    }

    /// hidden-game-groups: Games in a chat are played in its hidden game group.
    /// For every chat with own game events waiting for its hidden game group,
    /// queue what gets it one.
    pub(super) fn ensure_game_groups(&mut self) -> Result<(), EngineError> {
        for chat in self.store().chats_waiting_for_game_group()? {
            let group_id = if chat == MAIN_CHAT {
                self.main_id()
            } else {
                self.store().dm_by_chat(chat)?.map(|row| row.group_id)
            };
            let Some(group_id) = group_id else {
                continue;
            };
            if self.store().game_group_of_parent(&group_id)?.is_some() {
                continue;
            }
            self.push_job(Job::CreateGameGroup {
                parent_group_id: group_id,
                reply: None,
            });
        }
        Ok(())
    }

    /// hidden-game-groups: Each chat has at most one hidden game group. Gets the
    /// hidden game group of the chat `parent_group_id`: creates it with
    /// `GameGroups.CreateGameGroup`, asks the chat's admins for it, or waits.
    pub(super) async fn create_game_group(
        &mut self,
        parent_group_id: &[u8],
    ) -> Result<(), ClientError> {
        let facts = self
            .chat_facts(parent_group_id)
            .ok_or(ClientError::NoSuchChat)?;
        let linked = self
            .store()
            .game_group_of_parent(parent_group_id)?
            .is_some();
        let now = self.now();
        let requested_since = self
            .game_group_requested
            .get(parent_group_id)
            .map(|at| now.duration_since(*at).unwrap_or_default());
        let own = self.user().to_string();
        let setup = rule::setup(SetupFacts {
            rule: facts.rule,
            parent_admin: facts.admins.contains(&own),
            linked,
            requested_since,
        });
        match setup {
            Setup::Ready | Setup::Wait => Ok(()),
            Setup::Request => {
                let content = crate::messaging::encode_game_group_request(now)
                    .map_err(|_| ClientError::TooLong)?;
                self.queue_own(facts.chat, &content)
                    .map_err(ClientError::from)?;
                self.game_group_requested
                    .insert(parent_group_id.to_vec(), now);
                tracing::info!(chat = facts.chat, "asked for a chat's hidden game group");
                Ok(())
            }
            Setup::Create => self.create_hidden_group(&facts).await,
        }
    }

    /// Creates the hidden game group of the chat `facts` names, links it, and
    /// runs its first sync.
    async fn create_hidden_group(&mut self, facts: &ParentFacts) -> Result<(), ClientError> {
        let session = self.session().map_err(ClientError::from)?;
        let signer = self.keys.mls_signer();
        let group_id = mls_group::new_group_id()?;
        let mut admins = facts.game_group_admins();
        if admins.is_empty() {
            admins.push(self.user().to_string());
        }
        let mut group = mls_group::create_hidden_game(
            self.store().mls(),
            &signer,
            self.credential(),
            group_id,
            self.server.clone(),
            &admins,
        )?;
        let group_info = group
            .export_group_info(self.store().mls().crypto(), &signer, false)
            .map_err(|e| crate::mls::MlsError::new("exporting the GroupInfo", e))?;
        let request = pb::CreateGameGroupRequest {
            parent_group_id: facts.group_id.clone(),
            group_id: group.group_id().as_slice().to_vec(),
            group_info: mls_group::wire(&group_info)?,
            ratchet_tree: group
                .export_ratchet_tree()
                .tls_serialize_detached()
                .map_err(|e| crate::mls::MlsError::new("serializing the ratchet tree", e))?,
        };
        let created = session
            .conn()
            .game_groups()
            .create_game_group(session.request(request)?)
            .await;
        let response = match created {
            Ok(response) => response.into_inner(),
            Err(status) => {
                let _ = group.delete(self.store().mls().storage());
                return Err(NetError::from(status).into());
            }
        };
        if !response.created {
            // hidden-game-groups: Two creates race. The other device's group
            // stands; this device joins it from its Welcome.
            let _ = group.delete(self.store().mls().storage());
            tracing::info!(
                chat = facts.chat,
                "the chat's hidden game group exists already"
            );
            return Ok(());
        }
        let now = self.now();
        let new_id = group.group_id().as_slice().to_vec();
        self.store().set_game_joined(&new_id, now, 0)?;
        self.store().link_game_group(&new_id, &facts.group_id)?;
        self.groups.insert(new_id.clone(), group);
        tracing::info!(chat = facts.chat, "created a chat's hidden game group");
        self.queue_hidden_settings(&new_id)
            .map_err(ClientError::from)?;
        self.game_sync_pass().map_err(ClientError::from)?;
        self.emit(Event::ChatsChanged);
        Ok(())
    }

    /// hidden-game-groups: Hidden game groups never appear in any list. Queues
    /// the `GroupSettings` that link the hidden game group `group_id` to its
    /// chat and name its referee once it is a member, so devices just added
    /// learn both; the referee is named here too.
    pub(super) fn queue_hidden_settings(&self, group_id: &[u8]) -> Result<(), EngineError> {
        let Some(parent) = self.store().game_group_parent(group_id)? else {
            return Ok(());
        };
        let Some(row) = self.store().dm_by_group(group_id)? else {
            return Ok(());
        };
        let referee = self
            .offered_referee()
            .filter(|referee| self.referee_in_group(group_id, referee));
        let now = self.now();
        let content =
            match crate::messaging::encode_hidden_settings(&parent, referee.as_deref(), now) {
                Ok(content) => content,
                Err(error) => {
                    tracing::warn!(%error, "cannot encode a game group's settings");
                    return Ok(());
                }
            };
        if let Some(referee) = referee.as_deref()
            && self.store().set_group_referee(group_id, referee)?
        {
            self.mark_game_push_dirty();
        }
        self.queue_own(row.chat, &content)
    }

    /// Whether `referee` is a member of the game group `group_id`. A group is
    /// out of the map while a commit of it is merged; then the referee the
    /// group already names answers, which was a member when it was named.
    fn referee_in_group(&self, group_id: &[u8], referee: &str) -> bool {
        match self.groups.get(group_id) {
            Some(group) => UserId::parse(referee)
                .is_some_and(|user| !crate::membership::leaves_of_user(group, &user).is_empty()),
            None => self
                .store()
                .game_push_group(group_id)
                .ok()
                .flatten()
                .is_some_and(|row| row.referee == referee),
        }
    }

    /// Stores own `content` in chat `chat` to send.
    pub(super) fn queue_own(&self, chat: i64, content: &[u8]) -> Result<(), EngineError> {
        let user = self.user().to_string();
        self.store().insert_outgoing_in(
            chat,
            &OutgoingMessage {
                msg_id: super::random_msg_id()?,
                sender_user: &user,
                sender_device: self.account.device_id,
                content,
                created_at: self.now(),
            },
        )?;
        Ok(())
    }

    /// hidden-game-groups: Games in a chat are played in its hidden game group.
    /// A `GameGroupRequest` arrived in the chat `group_id`: an admin device
    /// creates the chat's hidden game group.
    pub(super) fn on_game_group_request(&mut self, group_id: &[u8]) -> Result<(), EngineError> {
        let Some(facts) = self.chat_facts(group_id) else {
            return Ok(());
        };
        let linked = self.store().game_group_of_parent(group_id)?.is_some();
        let own = self.user().to_string();
        if rule::answers_request(Some(facts.rule), facts.admins.contains(&own), linked) {
            self.push_job(Job::CreateGameGroup {
                parent_group_id: group_id.to_vec(),
                reply: None,
            });
        }
        Ok(())
    }

    /// hidden-game-groups: The system keeps the game group in sync. For every
    /// linked hidden game group this device holds and may manage, commits the
    /// Adds and Removes that make it mirror its chat, keeping a pending entry
    /// per (group, action) until it lands or another device's commit made it
    /// unneeded.
    pub(super) fn game_sync_pass(&mut self) -> Result<(), EngineError> {
        let own = self.user().to_string();
        let now = self.now();
        let mut pending: BTreeMap<(Vec<u8>, SyncAction), SystemTime> = BTreeMap::new();
        for (group_id, parent_group_id) in self.store().game_group_links()? {
            let Some(group) = self.side_group(&group_id) else {
                continue;
            };
            let Some(facts) = self.chat_facts(&parent_group_id) else {
                continue;
            };
            if !facts.authorised(&own) {
                continue;
            }
            let actual = group_users(group);
            // device-pause: A paused device stays a member. Nobody is added while
            // away; the sync on their return adds them.
            let desired = self
                .desired_of(&facts)
                .into_iter()
                .filter(|user| actual.contains(user) || !facts.away.contains(user))
                .collect();
            let group_pending: BTreeMap<SyncAction, std::time::Duration> = self
                .game_sync_pending
                .iter()
                .filter(|((id, _), _)| *id == group_id)
                .map(|((_, action), at)| {
                    (action.clone(), now.duration_since(*at).unwrap_or_default())
                })
                .collect();
            let busy: BTreeSet<SyncAction> = group_pending
                .keys()
                .filter(|action| self.sync_busy(&group_id, action))
                .cloned()
                .collect();
            let decision = rule::sync(&SyncFacts {
                desired,
                actual,
                own_user: &own,
                rule: facts.rule,
                dm_users: facts
                    .dm_users
                    .as_ref()
                    .map(|(a, b)| (a.as_str(), b.as_str())),
                pending: group_pending,
                busy,
            });
            for action in decision.keep {
                if let Some(at) = self
                    .game_sync_pending
                    .get(&(group_id.clone(), action.clone()))
                {
                    pending.insert((group_id.clone(), action), *at);
                }
            }
            for action in decision.queue {
                let (SyncAction::Add(user) | SyncAction::Remove(user)) = &action;
                let Some(user) = UserId::parse(user) else {
                    continue;
                };
                tracing::info!(chat = facts.chat, "syncing a chat's hidden game group");
                self.push_job(match action {
                    SyncAction::Add(_) => Job::AddToGroup {
                        group_id: group_id.clone(),
                        user,
                        reply: None,
                    },
                    SyncAction::Remove(_) => Job::RemoveFromGroup {
                        group_id: group_id.clone(),
                        user,
                        reply: None,
                        after: None,
                    },
                });
                pending.insert((group_id.clone(), action), now);
            }
        }
        self.game_sync_pending = pending;
        Ok(())
    }

    /// The users the chat `facts` names wants in its hidden game group: its
    /// members with games on, and the offered referee.
    fn desired_of(&self, facts: &ParentFacts) -> BTreeSet<String> {
        self.with_games_on(facts.members.iter().map(String::as_str), facts)
    }

    /// Those of `users` with games on, and the referee offered to the chat
    /// `facts` names.
    fn with_games_on<'a>(
        &self,
        users: impl IntoIterator<Item = &'a str>,
        facts: &ParentFacts,
    ) -> BTreeSet<String> {
        let store = self.store();
        desired_members(
            users,
            |user| {
                store
                    .profile(user)
                    .ok()
                    .flatten()
                    .and_then(|profile| profile.games_off)
                    .unwrap_or(false)
            },
            facts.referee.as_deref(),
        )
    }

    /// la-pipopipette: Starting a game. Whether the own game start `message`,
    /// held for the hidden game group `game_group` of the chat `parent`, may
    /// go out now ([`rule::start_ready`]). Any other message may.
    pub(super) fn game_start_ready(
        &self,
        message: &crate::store::StoredMessage,
        parent: &[u8],
        game_group: &[u8],
    ) -> bool {
        let is_start = matches!(
            crate::messaging::decode(&message.content).body,
            crate::messaging::Decoded::GameEvent(crate::games::content::DecodedGameEvent {
                action: crate::games::content::GameAction::Start { .. },
                ..
            })
        );
        if !is_start {
            return true;
        }
        let (Some(facts), Some(group)) = (self.chat_facts(parent), self.side_group(game_group))
        else {
            return true;
        };
        // A start reaches only who has a leaf now: it waits for a DM's peer, and
        // for nobody else who is away.
        let away: BTreeSet<String> = pause::away_users(group)
            .iter()
            .map(ToString::to_string)
            .collect();
        let actual: BTreeSet<String> = group_users(group).difference(&away).cloned().collect();
        let referee_in = facts
            .referee
            .as_ref()
            .is_none_or(|referee| actual.contains(referee));
        let missing = self
            .with_games_on(
                rule::start_audience(&facts.members, &facts.dm_users),
                &facts,
            )
            .difference(&actual)
            .filter(|user| Some(*user) != facts.referee.as_ref())
            .filter(|user| facts.rule == ParentRule::Dm || !facts.away.contains(*user))
            .count();
        let waited = self
            .now()
            .duration_since(message.created_at)
            .unwrap_or_default();
        rule::start_ready(facts.rule, referee_in, missing, waited)
    }

    /// hidden-game-groups: Games in a chat are played in its hidden game group.
    /// Fails each own game event that has waited [`rule::GAME_SETUP_TIMEOUT`]
    /// of connected time for its chat's hidden game group or referee; the app
    /// shows "Couldn't set up the game" and may queue it again. Returns whether
    /// own game events still wait for a hidden game group.
    pub(super) fn fail_stale_game_setups(&mut self) -> Result<bool, EngineError> {
        let Some(connected_at) = self.connected_at else {
            return Ok(false);
        };
        if self.store().chats_waiting_for_game_group()?.is_empty() {
            return Ok(false);
        }
        let now = self.now();
        let waiting: Vec<_> = self
            .store()
            .outgoing_in_flight()?
            .into_iter()
            .filter(|m| m.via_game_group && m.sent_epoch.is_none())
            .filter(|m| !crate::messaging::is_game_resign(&m.content))
            .filter(|m| !self.step.apps_in_flight.contains_key(&m.msg_id))
            .collect();
        let mut still_waiting = false;
        for message in waiting {
            if !rule::setup_timed_out(message.created_at, connected_at, now) {
                still_waiting = true;
            } else if self.send_group_of(&message)?.is_none() {
                tracing::info!(chat = message.chat, "a game could not be set up in time");
                self.fail(message.id, rule::GAME_SETUP_FAILED)?;
            }
        }
        Ok(still_waiting)
    }

    /// The chat the games of `group` are stored in, if it is a game group.
    pub(super) fn chat_of_game_group(
        &self,
        group: &openmls::prelude::MlsGroup,
    ) -> Result<Option<i64>, EngineError> {
        if !mls_group::is_game(group.extensions()) {
            return Ok(None);
        }
        let group_id = group.group_id().as_slice();
        if let Some(facts) = self.parent_facts(group_id) {
            return Ok(Some(facts.chat));
        }
        Ok(self.store().dm_by_group(group_id)?.map(|row| row.chat))
    }

    /// Tells the app about the games in `chat` that the removals
    /// [`record_game_removals`] recorded there may have ended.
    pub(super) fn game_removals_recorded(&self, chat: i64) -> Result<(), EngineError> {
        let is_channels = self
            .store()
            .channels_group()?
            .is_some_and(|row| row.chat == chat);
        if !is_channels {
            return self.emit_games_changed(chat);
        }
        for channel in self.store().channels()? {
            self.emit_games_changed(channel.chat)?;
        }
        Ok(())
    }

    /// Tells the app that every game of `chat` may have changed.
    pub(super) fn emit_games_changed(&self, chat: i64) -> Result<(), EngineError> {
        for game_id in self.store().games_in_chat(chat)? {
            self.emit(Event::GameChanged {
                chat: crate::events::ChatId(chat),
                game_id,
            });
        }
        Ok(())
    }

    /// Whether a job for the sync action `action` in `group_id` is queued or
    /// committing.
    fn sync_busy(&self, group_id: &[u8], action: &SyncAction) -> bool {
        let matches = |job: &Job| match (job, action) {
            (
                Job::AddToGroup {
                    group_id: g, user, ..
                },
                SyncAction::Add(target),
            )
            | (
                Job::RemoveFromGroup {
                    group_id: g, user, ..
                },
                SyncAction::Remove(target),
            ) => g.as_slice() == group_id && user.to_string() == *target,
            _ => false,
        };
        self.jobs.iter().any(matches)
            || self
                .step
                .own_commit
                .as_ref()
                .is_some_and(|own| matches(&own.job))
    }

    /// Whether a pending sync action may be due again. Cheap enough for every
    /// tick.
    pub(super) fn game_sync_retry_due(&self) -> bool {
        let now = self.now();
        self.game_sync_pending
            .iter()
            .any(|((group_id, action), at)| {
                let since = now.duration_since(*at).unwrap_or_default();
                crate::games::opt_out::removal_due(self.sync_busy(group_id, action), Some(since))
            })
    }
}

/// The users in `group`, those who are away included (device-pause: A paused
/// device stays a member).
fn group_users(group: &openmls::prelude::MlsGroup) -> BTreeSet<String> {
    pause::member_users(group)
        .iter()
        .map(ToString::to_string)
        .collect()
}
