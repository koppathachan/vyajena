//! invite-proof on the user's side: invites this device authorizes, joining with
//! one, the people who wait for the admin, and comparing safety numbers (change
//! `invite-proof`).
//!
//! ```text
//! inviting phone:  secret -> code, invite key; signs the authorization
//! invite (QR, text, paper):  secret, owner's id and key
//! joining phone:   signs its claim with the invite key
//! ```

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use openmls_traits::signatures::Signer as _;
use prost::Message as _;
use protocol::device_identity::{ED25519_PUBLIC_KEY_LEN, INVITE_TTL};
use protocol::invite_proof::{
    INVITE_SECRET_LEN, InviteAuthorization, InviteClaim, InviteSecret, PickedGroups,
    SAFETY_QR_PREFIX, SafetyNumber, SignedAuthorization, SignedClaim, TYPED_GROUPS,
    paper_fingerprint, paper_fingerprint_matches,
};

use crate::client::{Client, ClientError, PaperInvite, blocking, invite_info};
use crate::engine::{Command, Job, admission};
use crate::events::{
    ChatId, Comparison, DeviceId, Event, InviteInfo, UserId, WaitingPerson, WaitingReason,
};
use crate::identity::{DeviceKeys, Invite, Owner};
use crate::mls::{MlsError, group as mls_group, invited, welcome};
use crate::net::tls::ServerTrust;
use crate::net::{Conn, NetError};
use crate::pb;
use crate::store::OpenInviteRow;

/// Wrong entries in a comparison after which only scanning is left.
const MAX_WRONG_ENTRIES: u32 = 3;

/// A comparison of safety numbers that is open on this device.
#[derive(Debug, Clone)]
pub(crate) struct OpenComparison {
    key: [u8; ED25519_PUBLIC_KEY_LEN],
    picked: Option<PickedGroups>,
}

/// Whom a comparison is about.
enum Compared {
    /// The admin of a lobby this device holds back.
    HeldAdmin,
    /// Somebody else.
    Person,
}

fn unix_ms(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

fn random<const N: usize>() -> Result<[u8; N], ClientError> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| MlsError::new("randomness", e))?;
    Ok(bytes)
}

fn key_32(key: &[u8]) -> Result<[u8; ED25519_PUBLIC_KEY_LEN], ClientError> {
    key.try_into()
        .map_err(|_| ClientError::Certificate("an identity key is not 32 bytes".into()))
}

/// What an invite code stands for on the server; `None` if it knows no usable
/// invite with this code, or no such call.
pub(crate) async fn fetch_invite(
    conn: &Conn,
    code: &str,
) -> Result<Option<pb::GetInviteResponse>, ClientError> {
    match conn
        .devices()
        .get_invite(pb::GetInviteRequest {
            invite_code: code.to_owned(),
        })
        .await
    {
        Ok(response) => Ok(Some(response.into_inner())),
        Err(status)
            if matches!(
                status.code(),
                tonic::Code::NotFound | tonic::Code::Unimplemented
            ) =>
        {
            Ok(None)
        }
        Err(status) => Err(NetError::from(status).into()),
    }
}

/// The claim a joining device registers with (invite-proof: The joining device
/// proves it holds the invite). Empty if `authorization` is not the one of this
/// invite: the person then waits for the admin.
pub(crate) fn claim(
    secret: &InviteSecret,
    authorization: &[u8],
    user: &UserId,
    identity_public_key: [u8; ED25519_PUBLIC_KEY_LEN],
    device_id: DeviceId,
) -> Vec<u8> {
    let user = user.to_string();
    let authorization = SignedAuthorization::parse(authorization)
        .ok()
        .filter(|signed| {
            let invite = signed.fields();
            invite.invite_public_key == secret.invite_public_key() && invite.invited == user
        });
    let Some(authorization) = authorization else {
        tracing::warn!("the server has no authorization for this invite");
        return Vec::new();
    };
    SignedClaim::sign(
        InviteClaim {
            authorization_digest: authorization.digest(),
            user,
            identity_public_key,
            device_id,
        },
        secret,
    )
    .to_bytes()
}

impl Client {
    // --- Inviting ---

    /// Creates an invite for `username`, or shows the open one again. `replace`
    /// revokes an open invite another device made.
    pub(crate) async fn invite(
        &self,
        username: &str,
        challenge_question: &str,
        replace: bool,
    ) -> Result<InviteInfo, ClientError> {
        let account = self.account()?;
        let store = &self.shared.store;
        let user = UserId::new(username.to_owned(), account.server_id.clone());
        let lobby = store.group()?.ok_or(ClientError::NoGroup)?.group_id;
        let owner = self.known_owner()?.ok_or(ClientError::NotYet)?;
        let open = store
            .open_invites(self.now())?
            .into_iter()
            .find(|open| open.user_id == user.to_string());
        // Somebody invited again may have left a moment ago, by another phone's
        // clock: the new invite is younger than that, and an open one that is not
        // is replaced.
        let left_at = self
            .lobby_group()?
            .and_then(|group| invited::inviter_list(group.extensions()))
            .and_then(|list| list.removed.get(&user.to_string()).copied())
            .max(store.owed_removals()?.get(&user.to_string()).copied())
            .map(|at| SystemTime::UNIX_EPOCH + Duration::from_millis(at));
        let ended = |open: &OpenInviteRow| {
            left_at.is_some_and(|left_at| open.expires_at <= left_at + INVITE_TTL)
        };
        let replace = replace || open.as_ref().is_some_and(ended);
        let reused = match open {
            Some(open) if !replace => Invite::decode(&open.payload)?.secret,
            _ => None,
        };
        let secret = match reused {
            Some(secret) => secret,
            None => InviteSecret::from_bytes(random::<INVITE_SECRET_LEN>()?),
        };
        let now = left_at
            .map(|left_at| left_at + Duration::from_millis(1))
            .map_or(self.now(), |after| after.max(self.now()));
        let expires_at = now + INVITE_TTL;
        let authorization = InviteAuthorization {
            server_id: account.server_id.clone(),
            lobby_group_id: lobby,
            inviter: UserId::new(account.username.clone(), account.server_id.clone()).to_string(),
            inviter_device_id: account.device_id,
            invited: user.to_string(),
            invite_public_key: secret.invite_public_key(),
            created_at: unix_ms(now),
            expires_at: unix_ms(expires_at),
        };
        let key_store = Arc::clone(&self.shared.key_store);
        let authorization = blocking(move || {
            let keys = DeviceKeys::load(key_store.as_ref())?.ok_or(ClientError::NotRegistered)?;
            SignedAuthorization::sign(authorization, |body| -> Result<_, ClientError> {
                let signature = keys
                    .mls_signer()
                    .sign(body)
                    .map_err(|e| MlsError::new("signing an invite", e))?;
                signature
                    .try_into()
                    .map_err(|_| MlsError::new("signing an invite", "wrong length").into())
            })
        })
        .await?;

        let session = self.session()?;
        let answer = session
            .conn()
            .admin()
            .create_invite(session.request(pb::CreateInviteRequest {
                username: username.to_owned(),
                challenge_question: challenge_question.to_owned(),
                code: secret.code(),
                authorization: authorization.to_bytes(),
                replace,
            })?)
            .await;
        let response = match answer {
            Ok(response) => response.into_inner(),
            Err(status) if status.code() == tonic::Code::AlreadyExists => {
                store.forget_open_invites_for(&user.to_string())?;
                return Err(ClientError::InviteOnAnotherDevice);
            }
            Err(status) => return Err(NetError::from(status).into()),
        };
        let made = response
            .invite
            .ok_or_else(|| NetError::Protocol("CreateInvite without invite".into()))?;
        let mut info = invite_info(&made)?;
        if info.user != user {
            return Err(NetError::Protocol("an invite for somebody else".into()).into());
        }
        if info.code != secret.code() {
            // An older server made its own code: an invite without a proof.
            info.payload = response
                .payload
                .ok_or_else(|| NetError::Protocol("CreateInvite without payload".into()))?
                .encode_to_vec();
            return Ok(info);
        }
        let relay_address = response
            .payload
            .map(|payload| payload.relay_address)
            .filter(|address| !address.is_empty())
            .unwrap_or(account.relay_address);
        info.payload = Invite {
            relay_address,
            tls_pin: account.tls_pin,
            tls_rotation_authority: account.tls_rotation_authority,
            code: secret.code(),
            user: user.clone(),
            secret: Some(secret.clone()),
            owner: Some(owner),
        }
        .encode();
        store.keep_open_invite(&OpenInviteRow {
            code: info.code.clone(),
            user_id: user.to_string(),
            invite_public_key: secret.invite_public_key().to_vec(),
            payload: info.payload.clone(),
            expires_at: info.expires_at,
        })?;
        Ok(info)
    }

    /// Admin: replaces the open invite for `username`, whichever device made it,
    /// with a new one. The old one stops working (invite-proof: Invites are
    /// authorized by an admin's device).
    pub async fn replace_invite(&self, username: &str) -> Result<InviteInfo, ClientError> {
        let user = UserId::new(username.to_owned(), self.account()?.server_id);
        let replaced: Vec<OpenInviteRow> = self
            .shared
            .store
            .open_invites(self.now())?
            .into_iter()
            .filter(|open| open.user_id == user.to_string())
            .collect();
        let info = self.invite(username, "", true).await?;
        for old in replaced {
            self.shared
                .store
                .revoke_invite_key(&old.invite_public_key)?;
        }
        Ok(info)
    }

    /// Admin: revokes an unused invite.
    pub async fn revoke_invite(&self, code: &str) -> Result<(), ClientError> {
        let store = &self.shared.store;
        if let Some(open) = store
            .open_invites(self.now())?
            .into_iter()
            .find(|open| open.code == code)
        {
            store.revoke_invite_key(&open.invite_public_key)?;
        }
        let session = self.session()?;
        session
            .conn()
            .admin()
            .revoke_invite(session.request(pb::RevokeInviteRequest {
                code: code.to_owned(),
            })?)
            .await
            .map_err(NetError::from)?;
        store.forget_open_invite(code)?;
        Ok(())
    }

    /// Admin: the typeable "paper invite" fields for an invite `code` that
    /// creates `user`: the relay address, the user id, the invite secret and the
    /// short fingerprint of the server's TLS key and the owner's key, to write
    /// down, print or read aloud (invite-verified-identity: Paper invite is
    /// typeable and preserves pinned TLS). The joiner enters them with
    /// [`Client::register_paper`]. An invite without a secret is shown with its
    /// code and the fingerprint of the TLS key alone.
    pub fn paper_invite(&self, code: &str, user: &UserId) -> Result<PaperInvite, ClientError> {
        let account = self.account()?;
        let open = self
            .shared
            .store
            .open_invites(self.now())?
            .into_iter()
            .find(|open| open.code == code)
            .map(|open| Invite::decode(&open.payload))
            .transpose()?;
        let (typed, fingerprint) = match open {
            Some(Invite {
                secret: Some(secret),
                owner: Some(owner),
                ..
            }) => (
                secret.to_paper(),
                paper_fingerprint(
                    &account.tls_pin,
                    &owner.user.to_string(),
                    &owner.identity_key,
                ),
            ),
            _ => (
                code.to_owned(),
                protocol::invite_verified_identity::pin_fingerprint_grouped(&account.tls_pin),
            ),
        };
        Ok(PaperInvite {
            relay_address: account.relay_address,
            user_id: user.clone(),
            code: typed,
            fingerprint,
        })
    }

    /// The owner-admin and their key, as this device has them pinned.
    pub(crate) fn known_owner(&self) -> Result<Option<Owner>, ClientError> {
        let Some(user) = self.admin_user()? else {
            return Ok(None);
        };
        let Some(pinned) = self.shared.store.pinned_identity_key(&user.to_string())? else {
            return Ok(None);
        };
        Ok(Some(Owner {
            user,
            identity_key: key_32(&pinned.key)?,
        }))
    }

    // --- Joining ---

    /// Finds the server and the owner behind a paper invite with a secret, and
    /// checks both against the typed `fingerprint` before anything is trusted.
    /// Returns the server's TLS pin, the authorization and the owner.
    pub(crate) async fn open_paper_invite(
        &self,
        relay_address: &str,
        user: &UserId,
        secret: &InviteSecret,
        fingerprint: &str,
    ) -> Result<(ServerTrust, Vec<u8>, Owner), ClientError> {
        let trust = ServerTrust {
            pin: crate::net::tls::presented_pin(relay_address).await?,
            authority: None,
            seq: 0,
            server_id: user.server_id.clone(),
        };
        let conn = self.open_conn(relay_address, &trust).await?;
        let found = fetch_invite(&conn, &secret.code())
            .await?
            .ok_or(ClientError::InviteExpired)?;
        let owner = Owner::read(found.owner.as_ref(), &found.owner_identity_public_key)?;
        let owner = owner.filter(|owner| {
            paper_fingerprint_matches(
                &trust.pin,
                &owner.user.to_string(),
                &owner.identity_key,
                fingerprint,
            )
        });
        let Some(owner) = owner else {
            tracing::warn!("the server or the owner does not match the paper invite");
            self.shared.events.emit(Event::ServerIdentityError);
            return Err(NetError::ServerIdentity.into());
        };
        Ok((trust, found.authorization, owner))
    }

    // --- Who may invite ---

    /// The people whose invites every device honours besides the lobby admins';
    /// `None` until a lobby admin confirmed them, and then only lobby admins let
    /// people in (invite-proof: Any member's device lets in an invited person).
    pub fn inviters(&self) -> Result<Option<Vec<UserId>>, ClientError> {
        Ok(self
            .lobby_group()?
            .and_then(|group| invited::inviter_list(group.extensions()))
            .map(|list| {
                list.inviters
                    .iter()
                    .filter_map(|id| UserId::parse(id))
                    .collect()
            }))
    }

    /// The lobby members whose app must update before the inviters can be
    /// confirmed.
    pub fn people_with_old_apps(&self) -> Result<Vec<UserId>, ClientError> {
        Ok(self
            .lobby_group()?
            .map(|group| admission::people_with_old_apps(&group))
            .unwrap_or_default())
    }

    /// Lobby admin: confirms `people` as the ones who may invite.
    /// [`ClientError::AppsTooOld`] names the members whose app must update first.
    pub async fn set_inviters(&self, people: &[UserId]) -> Result<(), ClientError> {
        let inviters = people.to_vec();
        self.job(|reply| Job::SetInviters { inviters, reply }).await
    }

    /// Adds `user` to the confirmed inviters, or takes them out. Nothing before
    /// they were confirmed.
    pub(crate) async fn change_inviters(
        &self,
        user: &UserId,
        may_invite: bool,
    ) -> Result<(), ClientError> {
        let Some(mut inviters) = self.inviters()? else {
            return Ok(());
        };
        inviters.retain(|inviter| inviter != user);
        if may_invite {
            inviters.push(user.clone());
        }
        self.set_inviters(&inviters).await
    }

    fn lobby_group(&self) -> Result<Option<openmls::prelude::MlsGroup>, ClientError> {
        let store = &self.shared.store;
        let Some(row) = store.group()? else {
            return Ok(None);
        };
        store.transaction(|| -> Result<_, ClientError> {
            Ok(mls_group::load(store.mls(), &row.group_id)?)
        })
    }

    // --- People who wait, and safety numbers ---

    /// Admin: the people who wait because nothing proves their invite
    /// (invite-proof: People without a valid proof wait for the admin), the
    /// longest waiting first.
    pub fn waiting_people(&self) -> Result<Vec<WaitingPerson>, ClientError> {
        let mut people: Vec<WaitingPerson> = Vec::new();
        for row in self.shared.store.newcomers()? {
            let (Some(reason), Some(user)) = (row.reason, UserId::parse(&row.user_id)) else {
                continue;
            };
            match people.iter_mut().find(|person| person.user == user) {
                Some(person) if person.reason == WaitingReason::NoProof => person.reason = reason,
                Some(_) => {}
                None => people.push(WaitingPerson {
                    user,
                    reason,
                    since: row.since,
                }),
            }
        }
        Ok(people)
    }

    /// Admin: turns a waiting person away: their account and devices are removed
    /// from the server.
    pub async fn refuse_waiting(&self, user: &UserId) -> Result<(), ClientError> {
        self.remove_user(user).await?;
        if self.shared.store.drop_newcomers_of(&user.to_string())? {
            self.shared.events.emit(Event::WaitingPeopleChanged);
        }
        Ok(())
    }

    /// The safety number of this user or of a person whose key this device has
    /// pinned (invite-proof: Safety numbers can be compared).
    pub fn safety_number(&self, user: &UserId) -> Result<Option<SafetyNumber>, ClientError> {
        let name = user.to_string();
        self.shared
            .store
            .pinned_identity_key(&name)?
            .map(|pinned| Ok(SafetyNumber::new(&name, &key_32(&pinned.key)?)))
            .transpose()
    }

    /// The admin whose lobby this device holds back, because their identity key
    /// changed (admin-recovery: Admin re-key forces peer re-trust).
    pub fn held_admin(&self) -> Result<Option<UserId>, ClientError> {
        Ok(self
            .shared
            .store
            .held_lobbies()?
            .into_iter()
            .filter(|held| !held.refused)
            .find_map(|held| UserId::parse(&held.user_id)))
    }

    /// Begins comparing the safety number of `user`: somebody who waits, a held
    /// lobby's admin, or a member. The number itself is not shown: it is read
    /// from the other person's phone, scanned or typed.
    pub async fn begin_comparison(&self, user: &UserId) -> Result<Comparison, ClientError> {
        let (key, _) = self.key_to_compare(user).await?;
        let wrong = self
            .shared
            .store
            .comparison(&user.to_string())?
            .wrong_entries;
        let picked = if wrong < MAX_WRONG_ENTRIES {
            let bytes = random::<{ TYPED_GROUPS * 4 }>()?;
            Some(PickedGroups::new(std::array::from_fn(|i| {
                u32::from_le_bytes(std::array::from_fn(|j| bytes[i * 4 + j]))
            })))
        } else {
            None
        };
        self.comparisons
            .lock()
            .insert(user.clone(), OpenComparison { key, picked });
        Ok(Comparison {
            groups: picked.map(|picked| picked.positions()),
        })
    }

    /// Ends a comparison with the scanned QR code of the other person's safety
    /// number. `true`: it matches, and they are let in or trusted.
    pub async fn confirm_scanned(&self, user: &UserId, scanned: &str) -> Result<bool, ClientError> {
        let open = self.open_comparison(user)?;
        let matches = SafetyNumber::new(&user.to_string(), &open.key).matches_scan(scanned);
        self.end_comparison(user, &open, matches).await
    }

    /// Ends a comparison with the whole number typed, spaces or not: as good as a
    /// scan, and all that is left after too many wrong entries.
    pub async fn confirm_whole(&self, user: &UserId, typed: &str) -> Result<bool, ClientError> {
        let digits: String = typed.split_whitespace().collect();
        self.confirm_scanned(user, &format!("{SAFETY_QR_PREFIX}{digits}"))
            .await
    }

    /// Ends a comparison with the typed groups [`Client::begin_comparison`] asked
    /// for.
    pub async fn confirm_typed(
        &self,
        user: &UserId,
        typed: &[String; TYPED_GROUPS],
    ) -> Result<bool, ClientError> {
        let open = self.open_comparison(user)?;
        let picked = open.picked.ok_or(ClientError::NoComparison)?;
        let matches = SafetyNumber::new(&user.to_string(), &open.key).matches_typed(&picked, typed);
        if !matches {
            self.shared.store.comparison_failed(&user.to_string())?;
        }
        self.end_comparison(user, &open, matches).await
    }

    /// The user does not recognise the changed key of a held lobby's admin: this
    /// device stays out of that lobby.
    pub async fn refuse_held_admin(&self, user: &UserId) -> Result<(), ClientError> {
        if welcome::refuse_held(&self.shared.store, &user.to_string())? {
            self.lobby_decided().await;
        }
        Ok(())
    }

    fn open_comparison(&self, user: &UserId) -> Result<OpenComparison, ClientError> {
        self.comparisons
            .lock()
            .remove(user)
            .ok_or(ClientError::NoComparison)
    }

    async fn end_comparison(
        &self,
        user: &UserId,
        open: &OpenComparison,
        matches: bool,
    ) -> Result<bool, ClientError> {
        if !matches {
            return Ok(false);
        }
        let store = &self.shared.store;
        let name = user.to_string();
        // The key may have changed since the comparison began.
        let (key, compared) = self.key_to_compare(user).await?;
        if key != open.key {
            return Ok(false);
        }
        match compared {
            Compared::HeldAdmin => {
                store.confirm_held_lobbies(&name, &key, self.now())?;
                self.lobby_decided().await;
            }
            Compared::Person => {
                store.confirm_identity_key(&name, &key, self.now())?;
                if self.account()?.is_admin {
                    store.owe_badge(&name, false)?;
                }
                if self.is_group_admin(ChatId::MAIN)? {
                    self.job(|reply| Job::AddUser {
                        user: user.clone(),
                        reply,
                    })
                    .await?;
                }
            }
        }
        Ok(true)
    }

    async fn lobby_decided(&self) {
        let commands = self
            .running
            .lock()
            .as_ref()
            .map(|running| running.commands.clone());
        if let Some(commands) = commands {
            let _ = commands.send(Command::LobbyDecided).await;
        }
    }

    /// The key a comparison with `user` is about: the changed one that waits for
    /// a decision, the one the server names for somebody not in the lobby, or
    /// else the pinned one.
    async fn key_to_compare(
        &self,
        user: &UserId,
    ) -> Result<([u8; ED25519_PUBLIC_KEY_LEN], Compared), ClientError> {
        let store = &self.shared.store;
        let name = user.to_string();
        let held = store
            .held_lobbies()?
            .into_iter()
            .find(|held| held.user_id == name && !held.refused);
        if let Some(held) = held {
            return Ok((key_32(&held.identity_key)?, Compared::HeldAdmin));
        }
        let waits = store.newcomers()?.iter().any(|row| row.user_id == name);
        let pinned = store.pinned_identity_key(&name)?;
        let changed = pinned.as_ref().and_then(|pinned| pinned.pending.clone());
        let key = match (waits || changed.is_some(), pinned) {
            (true, _) => {
                let session = self.session()?;
                crate::keys::identity_keys(&session, std::slice::from_ref(user))
                    .await?
                    .remove(user)
                    .map(|(key, _)| key)
            }
            (false, pinned) => pinned.map(|pinned| pinned.key),
        };
        let key = key.ok_or(ClientError::NoComparison)?;
        Ok((key_32(&key)?, Compared::Person))
    }
}
