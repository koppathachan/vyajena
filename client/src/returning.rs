//! self-rejoin on the user's side: the return setting of a group, and the banner
//! of a chat this device waits to be back in (change
//! `quiet-devices-self-rejoin`).

use std::collections::BTreeSet;

use openmls::prelude::LeafNodeIndex;
use protocol::group_membership::GroupKind;

use crate::client::{Client, ClientError};
use crate::engine::Job;
use crate::events::{ChatId, UserId};
use crate::mls::{MlsError, group as mls_group, verify};

/// "Let paused devices return by themselves" in one group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnSetting {
    /// Whether they do.
    pub auto_return: bool,
    /// Whether this user is an admin of the group, who may change it.
    pub is_admin: bool,
    /// The members whose app is too old for it. While there is one, nobody can
    /// change the setting.
    pub needs_update: Vec<UserId>,
}

/// This device waits to be back in a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingReturn {
    /// A person has to agree first; otherwise it comes back by itself.
    pub needs_approval: bool,
}

impl Client {
    /// The group behind `chat`: a channel answers for the channels group. `None`
    /// for a channel while this device has no channels group.
    pub(crate) fn group_behind(&self, chat: ChatId) -> Result<Option<Vec<u8>>, ClientError> {
        let store = &self.shared.store;
        if store.channel_by_chat(chat.0)?.is_some() {
            return Ok(store.channels_group()?.map(|row| row.group_id));
        }
        self.chat_group_id(chat).map(Some)
    }

    /// The return setting of the lobby, a named group or, for a channel, the
    /// channels group, as this device last saw it. `None` for a DM, which has
    /// none.
    pub fn return_setting(&self, chat: ChatId) -> Result<Option<ReturnSetting>, ClientError> {
        let store = &self.shared.store;
        let Some(group_id) = self.group_behind(chat)? else {
            return Ok(None);
        };
        let group = store
            .transaction(|| -> Result<_, ClientError> {
                Ok(mls_group::load(store.mls(), &group_id)?)
            })?
            .ok_or(ClientError::NoGroup)?;
        if mls_group::kind_of(group.extensions()) == GroupKind::Dm {
            return Ok(None);
        }
        let paused = mls_group::paused_set(group.extensions())
            .map_err(|e| MlsError::new("the paused list", e))?;
        let own = self.own_user()?.to_string();
        let needs_update: BTreeSet<UserId> = verify::members(&group)
            .into_iter()
            .filter(|(leaf, _)| {
                !group
                    .public_group()
                    .leaf(LeafNodeIndex::new(*leaf))
                    .is_some_and(mls_group::leaf_pauses)
            })
            .map(|(_, claim)| claim.claimed.user)
            .collect();
        Ok(Some(ReturnSetting {
            auto_return: paused.auto_return,
            is_admin: mls_group::admin_set(group.extensions())
                .is_some_and(|admins| admins.contains(&own)),
            needs_update: needs_update.into_iter().collect(),
        }))
    }

    /// An admin of the group behind `chat` turns the return setting on or off.
    /// Fails with [`ClientError::Offline`] without a connection, or when it is
    /// lost before the server answered: nothing stays queued.
    /// [`ClientError::MemberAppTooOld`] while [`ReturnSetting::needs_update`]
    /// names someone.
    pub async fn set_auto_return(&self, chat: ChatId, on: bool) -> Result<(), ClientError> {
        let group_id = self.group_behind(chat)?.ok_or(ClientError::NoSuchChat)?;
        self.session()?;
        self.job(move |reply| Job::SetAutoReturn {
            group_id,
            on,
            reply,
        })
        .await
    }

    /// Whether this device waits to be back in `chat`, for its banner. `None`
    /// once it is back, when the chat is closed, or after
    /// [`Client::dismiss_waiting_return`]. Read it anew on
    /// [`crate::Event::OutOfSync`], [`crate::Event::ReaddRequested`],
    /// [`crate::Event::Rejoined`] and [`crate::Event::ChatsChanged`]. Needs no
    /// connection.
    pub fn waiting_return(&self, chat: ChatId) -> Result<Option<WaitingReturn>, ClientError> {
        let store = &self.shared.store;
        let Some(group_id) = self.group_behind(chat)? else {
            return Ok(None);
        };
        if store
            .dm_by_group(&group_id)?
            .is_some_and(|row| row.closed_at.is_some())
        {
            return Ok(None);
        }
        Ok(store
            .waiting_return(&group_id)?
            .filter(|row| !row.dismissed)
            .map(|row| WaitingReturn {
                needs_approval: row.needs_approval,
            }))
    }

    /// The user puts the banner of `chat` away until the next absence. The device
    /// still comes back. Needs no connection.
    pub fn dismiss_waiting_return(&self, chat: ChatId) -> Result<(), ClientError> {
        if let Some(group_id) = self.group_behind(chat)? {
            self.shared.store.dismiss_waiting_return(&group_id)?;
        }
        Ok(())
    }
}
