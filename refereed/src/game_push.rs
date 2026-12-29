//! game-push: the referee's side of referee game pushes (change
//! `referee-game-push`, design D4, D6-D8, D14, D15).
//!
//! One [`GamePush::sweep`] after each client event:
//! 1. in each game group that names this referee: announce the group's key pair
//!    with a `RefereeHello` (a fresh one each time the referee was added, and
//!    when a player's Vyrds key got lost; the same one again for new member
//!    devices or after an unknown key id), and forget departed devices;
//! 2. open the sealed registrations its core received, bound to their MLS
//!    sender, and store them;
//! 3. fold each new game event, work out who wants a push
//!    ([`protocol::game_push::recipients`]), seal one push per device
//!    ([`push_open::seal`]) and send it through the notifier on `game.sock`,
//!    coalescing `MOVE` and retrying `YOUR_TURN`/`GAME_OVER`.
//!
//! It sends nothing into a group but `RefereeHello`, and logs only a redacted
//! device id, the kind and the outcome.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use client::game_push::{
    RegistrationSender, SealedRegistration, new_referee_key, open_registration,
};
use client::{ChatId, Client, ClientError, GamePushSetting, PushPlatform, UserId};
use protocol::game_push::{
    Coalesce, FoldedEvent, GamePushKind, REFEREE_OLD_KEY_GRACE, coalesce, fresh_key_due,
    hello_repeat_after, hello_resend_due, recipients, retry_after,
};
use push::{Notifier, Payload, SendResult, Target};
use referee::{PushRegistration, RefereeKeyRow, Store, StoreError};
use sha2::{Digest as _, Sha256};
use tracing::{info, warn};

/// Why a sweep stopped.
#[derive(Debug, thiserror::Error)]
pub enum GamePushError {
    /// The device core failed.
    #[error(transparent)]
    Client(#[from] ClientError),
    /// The push store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Making a key pair failed.
    #[error("referee key: {0}")]
    Key(String),
}

/// The referee's game push settings (`refereed.toml`, design D16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePushConfig {
    /// Whether hellos go out (the rollback switch, `game_push.enabled`).
    pub enabled: bool,
    /// The app ids the notifier serves; other apps' registrations are ignored
    /// (design D15).
    pub app_ids: Vec<String>,
}

impl Default for GamePushConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            app_ids: Vec::new(),
        }
    }
}

/// How many inbox rows one sweep takes.
const INBOX_BATCH: usize = 100;

/// One device a push goes to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DeviceKey {
    group_id: Vec<u8>,
    user: String,
    device: Vec<u8>,
}

/// A push waiting: a held `MOVE` or a turn push to retry.
#[derive(Debug, Clone)]
struct Waiting {
    due: SystemTime,
    kind: GamePushKind,
    body: push_open::pb::GamePushBody,
    first_try: SystemTime,
    attempt: u32,
}

/// The repeats of one group's hello while a member device has not registered.
#[derive(Debug, Clone)]
struct HelloRepeat {
    /// The key and the member devices the schedule is for.
    key_id: Vec<u8>,
    members: Vec<u8>,
    /// How many repeats went out.
    sent: usize,
    /// When the next one goes out, if any is left.
    due: Option<SystemTime>,
}

/// The referee's push policy and its in-memory queues (dropped on restart,
/// design D8).
pub struct GamePush {
    config: GamePushConfig,
    notifier: Arc<dyn Notifier>,
    last_move: HashMap<DeviceKey, SystemTime>,
    held: HashMap<DeviceKey, Waiting>,
    retries: Vec<(DeviceKey, Waiting)>,
    /// When an unknown key id last made a group's hello go out again.
    hello_resent: HashMap<Vec<u8>, SystemTime>,
    /// The groups with a member device that has not registered.
    hello_repeats: HashMap<Vec<u8>, HelloRepeat>,
}

impl std::fmt::Debug for GamePush {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GamePush")
            .field("config", &self.config)
            .field("held", &self.held.len())
            .field("retries", &self.retries.len())
            .finish_non_exhaustive()
    }
}

/// One game group this referee serves.
#[derive(Debug, Clone)]
struct Group {
    chat: ChatId,
    group_id: Vec<u8>,
    room: String,
}

impl GamePush {
    /// A push policy sending through `notifier`.
    pub fn new(config: GamePushConfig, notifier: Arc<dyn Notifier>) -> Self {
        Self {
            config,
            notifier,
            last_move: HashMap::new(),
            held: HashMap::new(),
            retries: Vec::new(),
            hello_resent: HashMap::new(),
            hello_repeats: HashMap::new(),
        }
    }

    /// When the next held or retried push or repeated hello is due, if any.
    pub fn next_due(&self) -> Option<SystemTime> {
        self.held
            .values()
            .map(|w| w.due)
            .chain(self.retries.iter().map(|(_, w)| w.due))
            .chain(self.hello_repeats.values().filter_map(|r| r.due))
            .min()
    }

    /// One pass: hellos, registrations, repeated hellos, pushes, then whatever
    /// held or retried push is due.
    pub async fn sweep(
        &mut self,
        client: &Client,
        store: &Store,
        now: SystemTime,
    ) -> Result<(), GamePushError> {
        let Some(own) = client.user_id()? else {
            return Ok(());
        };
        let groups = self.groups(client, store, &own)?;
        for group in groups.values() {
            self.announce(client, store, group, now)?;
        }
        self.open_inbox(client, store, &groups, now)?;
        self.hello_repeats.retain(|id, _| groups.contains_key(id));
        for group in groups.values() {
            self.repeat_hello(client, store, group, &own, now)?;
        }
        for group in groups.values() {
            self.forget_departed(client, store, group)?;
            self.push_events(client, store, group, now).await?;
        }
        self.send_due(store, now).await?;
        Ok(())
    }

    /// The game groups naming this referee, by group id. A game group that
    /// stopped naming it is forgotten (The referee forgets departed devices).
    fn groups(
        &self,
        client: &Client,
        store: &Store,
        own: &UserId,
    ) -> Result<HashMap<Vec<u8>, Group>, GamePushError> {
        let mut out = HashMap::new();
        for chat in client.game_group_chats()? {
            let group_id = client.chat_group_id(chat)?;
            if client.group_referee(chat)?.as_ref() != Some(own) {
                store.forget_push_group(&group_id)?;
                continue;
            }
            out.insert(
                group_id.clone(),
                Group {
                    chat,
                    group_id,
                    room: String::new(),
                },
            );
        }
        Ok(out)
    }

    /// game-push: The referee announces its push key. Sends a hello when the
    /// group has none from this stay of the referee or none for these member
    /// devices. A device posts its Vyrds key and its registration once per
    /// referee key, so what it posted while the referee could not read it comes
    /// again only for a fresh one ([`group_key`]). With game push
    /// switched off it still goes to a group that holds a Vyrds game, whose
    /// players seal their moves to the key it carries (game-referee: Referee
    /// sends only its push key announcement).
    fn announce(
        &self,
        client: &Client,
        store: &Store,
        group: &Group,
        now: SystemTime,
    ) -> Result<(), GamePushError> {
        if !self.config.enabled && client.vyrds_games(group.chat)?.is_empty() {
            return Ok(());
        }
        let members = member_digest(client, group.chat)?;
        if let Some((key, told)) = group_key(client, store, group, now)? {
            if told != members
                && client.send_referee_hello(group.chat, &key.public_key, &key.key_id)?
            {
                store.set_push_hello(&group.group_id, &key.key_id, &members)?;
                info!(chat = group.chat.0, "sent a referee hello");
            }
            return Ok(());
        }
        let key = new_key(now)?;
        store.add_referee_key(&key)?;
        match client.send_referee_hello(group.chat, &key.public_key, &key.key_id) {
            Ok(true) => {
                store.set_push_hello(&group.group_id, &key.key_id, &members)?;
                store.retire_unused_referee_keys(ms(now), ms_of(REFEREE_OLD_KEY_GRACE))?;
                info!(chat = group.chat.0, "sent a referee hello with a fresh key");
                Ok(())
            }
            unsent => {
                store.delete_referee_key(&key.key_id)?;
                unsent?;
                Ok(())
            }
        }
    }

    /// game-push: The referee announces its push key. Repeats the hello, on the
    /// schedule of [`hello_repeat_after`], while a member device has not
    /// registered since the group's key was made: it may have dropped the first
    /// one, which can reach a device before the settings that name the referee.
    fn repeat_hello(
        &mut self,
        client: &Client,
        store: &Store,
        group: &Group,
        own: &UserId,
        now: SystemTime,
    ) -> Result<(), GamePushError> {
        if !self.config.enabled {
            return Ok(());
        }
        let Some((key, _)) = group_key(client, store, group, now)? else {
            return Ok(());
        };
        let registered: BTreeSet<(String, Vec<u8>)> = store
            .registrations_in(&group.group_id)?
            .into_iter()
            .filter(|reg| reg.updated_at_ms >= key.created_at_ms)
            .map(|reg| (reg.user, reg.device))
            .collect();
        let missing = client
            .present_members(group.chat)?
            .into_iter()
            .filter(|m| m.user != *own)
            .any(|m| !registered.contains(&(m.user.to_string(), m.device.to_vec())));
        if !missing {
            self.hello_repeats.remove(&group.group_id);
            return Ok(());
        }
        let members = member_digest(client, group.chat)?;
        let sent = match self.hello_repeats.get(&group.group_id) {
            Some(repeat) if repeat.key_id == key.key_id && repeat.members == members => {
                if repeat.due.is_none_or(|due| now < due) {
                    return Ok(());
                }
                if client.send_referee_hello(group.chat, &key.public_key, &key.key_id)? {
                    info!(chat = group.chat.0, "repeated a referee hello");
                }
                repeat.sent + 1
            }
            _ => 0,
        };
        self.hello_repeats.insert(
            group.group_id.clone(),
            HelloRepeat {
                key_id: key.key_id.clone(),
                members,
                sent,
                due: hello_repeat_after(sent).map(|delay| now + delay),
            },
        );
        Ok(())
    }

    /// game-push: Only the referee can read a registration.
    fn open_inbox(
        &mut self,
        client: &Client,
        store: &Store,
        groups: &HashMap<Vec<u8>, Group>,
        now: SystemTime,
    ) -> Result<(), GamePushError> {
        let items = client.referee_inbox(INBOX_BATCH)?;
        let Some(last) = items.last().map(|item| item.id) else {
            return Ok(());
        };
        for item in items {
            if !groups.contains_key(&item.group_id) {
                continue;
            }
            let Some(user) = UserId::parse(&item.sender_user) else {
                continue;
            };
            let key = store.referee_key(&item.key_id)?.filter(|key| {
                key.retired_at_ms.is_none_or(|retired| {
                    ms(now).saturating_sub(retired) <= ms_of(REFEREE_OLD_KEY_GRACE)
                })
            });
            let Some(key) = key else {
                // An unknown key id: the device missed the current hello. Bogus
                // key ids resend it at most once per interval.
                info!(device = %redact(&item.sender_device), "a registration names an unknown key");
                if hello_resend_due(self.hello_resent.get(&item.group_id).copied(), now)
                    && let Some(hello) = store.push_hello(&item.group_id)?
                {
                    store.set_push_hello(&item.group_id, &hello.key_id, &[])?;
                    self.hello_resent.insert(item.group_id.clone(), now);
                }
                continue;
            };
            let sender = RegistrationSender {
                group_id: &item.group_id,
                user: &user,
                device: &item.sender_device,
            };
            let sealed = SealedRegistration {
                key_id: item.key_id.clone(),
                enc: item.enc,
                ciphertext: item.ciphertext,
            };
            let registration = match open_registration(&key.private_key, &sender, &sealed) {
                Ok(registration) => registration,
                Err(error) => {
                    warn!(device = %redact(&item.sender_device), %error, "a registration did not open");
                    continue;
                }
            };
            let user_text = user.to_string();
            if registration.unregister {
                store.delete_registration(&item.group_id, &user_text, &item.sender_device)?;
                info!(device = %redact(&item.sender_device), "a device unregistered");
                continue;
            }
            if !self.config.enabled {
                info!(device = %redact(&item.sender_device), "ignored a registration: game push is off");
                continue;
            }
            if !self.config.app_ids.contains(&registration.app_id) {
                info!(device = %redact(&item.sender_device), "ignored a registration for another app");
                continue;
            }
            store.put_registration(&PushRegistration {
                group_id: item.group_id.clone(),
                user: user_text.clone(),
                device: item.sender_device.clone(),
                platform: match registration.platform {
                    PushPlatform::Fcm => push::pb::PushPlatform::Fcm,
                    PushPlatform::Apns => push::pb::PushPlatform::Apns,
                } as i32,
                token: registration.token.clone(),
                app_id: registration.app_id.clone(),
                kid: registration.kid.clone(),
                key: registration.key.to_vec(),
                updated_at_ms: ms(now),
            })?;
            store.merge_push_setting(
                &user_text,
                setting_value(registration.setting),
                ms(registration.setting_set_at),
            )?;
            store.set_push_mute(&item.group_id, &user_text, registration.muted)?;
            info!(device = %redact(&item.sender_device), "stored a registration");
        }
        client.take_referee_inbox(last)?;
        Ok(())
    }

    /// game-push: The referee forgets departed devices.
    fn forget_departed(
        &self,
        client: &Client,
        store: &Store,
        group: &Group,
    ) -> Result<(), GamePushError> {
        let members: BTreeSet<(String, Vec<u8>)> = client
            .group_members(group.chat)?
            .into_iter()
            .map(|m| (m.user.to_string(), m.device.to_vec()))
            .collect();
        for reg in store.registrations_in(&group.group_id)? {
            if !members.contains(&(reg.user.clone(), reg.device.clone())) {
                store.delete_registration(&group.group_id, &reg.user, &reg.device)?;
                info!(device = %redact(&reg.device), "forgot a departed device");
            }
        }
        Ok(())
    }

    /// game-push: The referee pushes only what each player chose.
    async fn push_events(
        &mut self,
        client: &Client,
        store: &Store,
        group: &Group,
        now: SystemTime,
    ) -> Result<(), GamePushError> {
        for game_id in client.games_in_chat(group.chat)? {
            let cursor = store.push_cursor(&group.group_id, &game_id)?;
            let transitions = client.game_transitions(group.chat, game_id, cursor.unwrap_or(0))?;
            let Some(last) = transitions.last().map(|t| t.server_seq) else {
                continue;
            };
            // A game first seen with history (a restart or a new deployment)
            // pushes only its newest event.
            let start = match cursor {
                Some(_) => 0,
                None => transitions.len().saturating_sub(1),
            };
            for transition in transitions.iter().skip(start) {
                let event = FoldedEvent {
                    before: &transition.before,
                    after: &transition.after,
                    players: &transition.players,
                    mover: &transition.mover,
                    is_move: transition.is_move,
                };
                let wanted = recipients(
                    &event,
                    |user| setting_of(store, user),
                    |user| {
                        store
                            .push_muted(&group.group_id, &user.to_string())
                            .unwrap_or(false)
                    },
                );
                self.queue(store, group, &game_id, wanted, now).await?;
            }
            store.set_push_cursor(&group.group_id, &game_id, last)?;
        }
        Ok(())
    }

    /// vyrds-games: Vyrds turns alert through the game push. Pushes for one
    /// move the referee accepted in a Vyrds game, by the rule every game push
    /// follows; nothing while game push is switched off.
    pub async fn push_turn(
        &mut self,
        store: &Store,
        group_id: &[u8],
        game_id: &[u8],
        event: &FoldedEvent<'_, UserId>,
        now: SystemTime,
    ) -> Result<(), GamePushError> {
        if !self.config.enabled {
            return Ok(());
        }
        let wanted = recipients(
            event,
            |user| setting_of(store, user),
            |user| {
                store
                    .push_muted(group_id, &user.to_string())
                    .unwrap_or(false)
            },
        );
        let group = Group {
            chat: ChatId(0),
            group_id: group_id.to_vec(),
            room: String::new(),
        };
        self.queue(store, &group, game_id, wanted, now).await
    }

    /// Sends, holds or coalesces one push per registered device of each user
    /// in `wanted`.
    async fn queue(
        &mut self,
        store: &Store,
        group: &Group,
        game_id: &[u8],
        wanted: Vec<(UserId, GamePushKind)>,
        now: SystemTime,
    ) -> Result<(), GamePushError> {
        for (user, kind) in wanted {
            let body = push_open::pb::GamePushBody {
                kind: kind_value(kind),
                group_id: group.group_id.clone(),
                room_name: group.room.clone(),
                game_id: game_id.to_vec(),
                sent_at: Some(timestamp(now)),
            };
            let user_text = user.to_string();
            for reg in store
                .registrations_in(&group.group_id)?
                .into_iter()
                .filter(|reg| reg.user == user_text)
            {
                let device = DeviceKey {
                    group_id: group.group_id.clone(),
                    user: reg.user.clone(),
                    device: reg.device.clone(),
                };
                let waiting = Waiting {
                    due: now,
                    kind,
                    body: body.clone(),
                    first_try: now,
                    attempt: 0,
                };
                if kind.coalesced() {
                    match coalesce(self.last_move.get(&device).copied(), now) {
                        Coalesce::SendNow => {}
                        Coalesce::HoldUntil(due) => {
                            self.held.insert(device, Waiting { due, ..waiting });
                            continue;
                        }
                    }
                }
                self.deliver(store, device, waiting, now).await?;
            }
        }
        Ok(())
    }

    /// Sends the held `MOVE` pushes and the retries that are due.
    async fn send_due(&mut self, store: &Store, now: SystemTime) -> Result<(), GamePushError> {
        let due: Vec<DeviceKey> = self
            .held
            .iter()
            .filter(|(_, w)| w.due <= now)
            .map(|(k, _)| k.clone())
            .collect();
        for device in due {
            if let Some(waiting) = self.held.remove(&device) {
                self.deliver(store, device, waiting, now).await?;
            }
        }
        let (ready, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.retries)
            .into_iter()
            .partition(|(_, w)| w.due <= now);
        self.retries = later;
        for (device, waiting) in ready {
            self.deliver(store, device, waiting, now).await?;
        }
        Ok(())
    }

    /// Seals and sends one push to one device and reacts to the outcome
    /// (design D8).
    async fn deliver(
        &mut self,
        store: &Store,
        device: DeviceKey,
        waiting: Waiting,
        now: SystemTime,
    ) -> Result<(), GamePushError> {
        let Some(reg) = store
            .registrations_in(&device.group_id)?
            .into_iter()
            .find(|reg| reg.user == device.user && reg.device == device.device)
        else {
            return Ok(());
        };
        let ciphertext = match push_open::seal(&reg.key, &reg.kid, &waiting.body) {
            Ok(ciphertext) => ciphertext,
            Err(error) => {
                warn!(device = %redact(&reg.device), %error, "sealing a game push failed");
                return Ok(());
            }
        };
        if waiting.kind.coalesced() {
            self.last_move.insert(device.clone(), now);
        }
        let target = Target::Token(push::pb::PushToken {
            platform: reg.platform,
            token: reg.token.clone(),
        });
        let payload = Payload::Sealed {
            kid: reg.kid.clone(),
            ciphertext,
        };
        let result = self.notifier.send(target, payload).await;
        info!(
            device = %redact(&reg.device),
            kind = kind_label(waiting.kind),
            outcome = result.as_str(),
            "game push",
        );
        match result {
            SendResult::Sent => {}
            SendResult::TokenInvalid => store.delete_registrations_by_kid(&reg.kid)?,
            SendResult::Rejected(_) => {}
            SendResult::RetryLater(_) | SendResult::NotSent if waiting.kind.retried() => {
                let attempt = waiting.attempt.saturating_add(1);
                let wait = match result {
                    SendResult::RetryLater(after) => {
                        retry_after(waiting.first_try, attempt, now).map(|delay| delay.max(after))
                    }
                    _ => retry_after(waiting.first_try, attempt, now),
                };
                match wait {
                    Some(delay) => self.retries.push((
                        device,
                        Waiting {
                            due: now + delay,
                            attempt,
                            ..waiting
                        },
                    )),
                    None => {
                        info!(device = %redact(&reg.device), "dropped a game push after the retry window")
                    }
                }
            }
            SendResult::RetryLater(_) | SendResult::NotSent => {}
        }
        Ok(())
    }
}

/// The key pair of a game group, with the digest of the member devices its
/// last hello went to; `None` when the group needs a fresh key: the referee sent
/// no hello since it was last added there, or a player's device whose Vyrds key
/// is not held asked for its view under this key ([`fresh_key_due`]).
fn group_key(
    client: &Client,
    store: &Store,
    group: &Group,
    now: SystemTime,
) -> Result<Option<(RefereeKeyRow, Vec<u8>)>, GamePushError> {
    let Some(hello) = store.push_hello(&group.group_id)? else {
        return Ok(None);
    };
    if client.referee_hello_sent(group.chat)?.as_ref() != Some(&hello.key_id) {
        return Ok(None);
    }
    let Some(key) = store.referee_key(&hello.key_id)? else {
        return Ok(None);
    };
    let missing_at = store.vyrds_key_missing_at(&group.group_id)?;
    if missing_at.is_some_and(|at| fresh_key_due(time(key.created_at_ms), time(at), now)) {
        return Ok(None);
    }
    Ok(Some((key, hello.members)))
}

/// A fresh key pair.
fn new_key(now: SystemTime) -> Result<RefereeKeyRow, GamePushError> {
    let pair = new_referee_key().map_err(|e| GamePushError::Key(e.to_string()))?;
    Ok(RefereeKeyRow {
        key_id: pair.key_id.clone(),
        public_key: pair.public_key.clone(),
        private_key: pair.private_key.to_vec(),
        created_at_ms: ms(now),
        retired_at_ms: None,
    })
}

/// A digest of the devices a hello to the group reaches: a new device gets a new
/// hello, and so does one that was paused and is back (device-pause: A paused
/// device stays a member).
fn member_digest(client: &Client, chat: ChatId) -> Result<Vec<u8>, GamePushError> {
    let mut members: Vec<(String, Vec<u8>)> = client
        .present_members(chat)?
        .into_iter()
        .map(|m| (m.user.to_string(), m.device.to_vec()))
        .collect();
    members.sort();
    let mut hash = Sha256::new();
    for (user, device) in members {
        hash.update((user.len() as u32).to_be_bytes());
        hash.update(user.as_bytes());
        hash.update(device);
    }
    Ok(hash.finalize().to_vec())
}

fn setting_of(store: &Store, user: &UserId) -> GamePushSetting {
    match store.push_setting(&user.to_string()) {
        Ok(Some(value)) if value == push_open::pb::GamePushSetting::EveryMove as i32 => {
            GamePushSetting::EveryMove
        }
        _ => GamePushSetting::MyTurn,
    }
}

fn setting_value(setting: GamePushSetting) -> i32 {
    match setting {
        GamePushSetting::MyTurn => push_open::pb::GamePushSetting::MyTurn as i32,
        GamePushSetting::EveryMove => push_open::pb::GamePushSetting::EveryMove as i32,
    }
}

fn kind_value(kind: GamePushKind) -> i32 {
    match kind {
        GamePushKind::YourTurn => push_open::pb::GamePushKind::YourTurn as i32,
        GamePushKind::Move => push_open::pb::GamePushKind::Move as i32,
        GamePushKind::GameOver => push_open::pb::GamePushKind::GameOver as i32,
    }
}

fn kind_label(kind: GamePushKind) -> &'static str {
    match kind {
        GamePushKind::YourTurn => "your_turn",
        GamePushKind::Move => "move",
        GamePushKind::GameOver => "game_over",
    }
}

/// A redacted device id for logs: a short digest, never the id.
pub fn redact(device: &[u8]) -> String {
    let digest = Sha256::digest(device);
    digest.iter().take(3).map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn ms(at: SystemTime) -> i64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn time(ms: i64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(u64::try_from(ms).unwrap_or(0))
}

fn ms_of(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

fn timestamp(at: SystemTime) -> prost_types::Timestamp {
    let since = at
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    prost_types::Timestamp {
        seconds: i64::try_from(since.as_secs()).unwrap_or(i64::MAX),
        nanos: i32::try_from(since.subsec_nanos()).unwrap_or(0),
    }
}
