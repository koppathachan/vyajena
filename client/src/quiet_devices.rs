//! device-pause: what a server admin sees and does about quiet devices: the list
//! from `Admin.ListQuietDevices`, a nudge, an eviction (change
//! `quiet-devices-self-rejoin`). Nothing here carries a device name: the server
//! never learns one.

use std::time::SystemTime;

use crate::client::{Client, ClientError};
use crate::events::{DeviceId, Event, UserId};
use crate::identity::certificate::from_timestamp;
use crate::membership::device_ref;
use crate::net::{NetError, Session};
use crate::pb;

/// A user with at least one quiet device the admin did not dismiss.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuietUser {
    /// The user.
    pub user: UserId,
    /// How many devices the user has in all.
    pub device_count: u32,
    /// How many of them are quiet, the dismissed ones included.
    pub quiet_count: u32,
    /// The quiet devices to show, the longest quiet first.
    pub devices: Vec<QuietDevice>,
}

/// A device that has not connected for the server's inactivity timeout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuietDevice {
    /// The device.
    pub device: DeviceId,
    /// When the server last had a connection of it; `None` if never.
    pub last_seen_at: Option<SystemTime>,
    /// Its app is too old for pausing, so no device is paused in its groups.
    pub holds_groups_back: bool,
}

/// What came of a nudge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NudgeOutcome {
    /// The wake was sent.
    Sent,
    /// The device has no push token: it cannot be reached.
    NoPushToken,
    /// The device was nudged in the last 24 hours already.
    LimitReached,
}

/// `Admin.ListQuietDevices`.
pub(crate) async fn fetch(session: &Session) -> Result<Vec<QuietUser>, NetError> {
    let response = session
        .conn()
        .admin()
        .list_quiet_devices(session.request(pb::ListQuietDevicesRequest {})?)
        .await?
        .into_inner();
    response
        .users
        .iter()
        .map(quiet_user)
        .collect::<Option<_>>()
        .ok_or_else(|| NetError::Protocol("ListQuietDevices with a bad entry".into()))
}

fn quiet_user(user: &pb::QuietUser) -> Option<QuietUser> {
    let devices = user
        .devices
        .iter()
        .map(|device| {
            let id = device.device.as_ref()?.device_id.as_slice();
            Some(QuietDevice {
                device: DeviceId::try_from(id).ok()?,
                last_seen_at: device.last_seen_at.as_ref().map(from_timestamp),
                holds_groups_back: device.holds_groups_back,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(QuietUser {
        user: UserId::from_pb(user.user_id.as_ref()?),
        device_count: user.device_count,
        quiet_count: u32::try_from(devices.len()).ok()?,
        devices,
    })
}

impl Client {
    /// The quiet devices as last listed, without those the admin dismissed. The
    /// core lists them anew on every connect and once a day
    /// ([`Event::QuietDevicesChanged`]); empty on a device of anyone but a
    /// server admin. Needs no connection.
    pub fn quiet_devices(&self) -> Result<Vec<QuietUser>, ClientError> {
        Ok(self.shared.store.quiet_devices()?)
    }

    /// Hides `device` from the list until it was seen again and goes quiet anew.
    /// Needs no connection.
    pub fn dismiss_quiet_device(&self, device: &DeviceId) -> Result<(), ClientError> {
        if self.shared.store.dismiss_quiet_device(device)? {
            self.shared.events.emit(Event::QuietDevicesChanged);
        }
        Ok(())
    }

    /// How many entries of [`Client::quiet_devices`] the admin was not notified
    /// of yet.
    pub fn new_quiet_devices(&self) -> Result<u32, ClientError> {
        Ok(self.shared.store.unannounced_quiet_devices()?)
    }

    /// The admin was notified of every entry, or is looking at the list.
    pub fn quiet_devices_announced(&self) -> Result<(), ClientError> {
        Ok(self.shared.store.announce_quiet_devices()?)
    }

    /// A server admin sends `device` of `user` one content-free wake.
    pub async fn nudge_device(
        &self,
        user: &UserId,
        device: &DeviceId,
    ) -> Result<NudgeOutcome, ClientError> {
        let session = self.session()?;
        let response = session
            .conn()
            .admin()
            .nudge_device(session.request(pb::NudgeDeviceRequest {
                device: Some(device_ref(user, device)),
            })?)
            .await
            .map_err(NetError::from)?
            .into_inner();
        match pb::NudgeOutcome::try_from(response.outcome) {
            Ok(pb::NudgeOutcome::Sent) => Ok(NudgeOutcome::Sent),
            Ok(pb::NudgeOutcome::NoPushToken) => Ok(NudgeOutcome::NoPushToken),
            Ok(pb::NudgeOutcome::LimitReached) => Ok(NudgeOutcome::LimitReached),
            Ok(pb::NudgeOutcome::Unspecified) | Err(_) => {
                Err(NetError::Protocol("NudgeDevice without an outcome".into()).into())
            }
        }
    }

    /// A server admin revokes `device` of `user`, anyone but the owner-admin. It
    /// leaves every group and cannot return.
    pub async fn evict_device(&self, user: &UserId, device: &DeviceId) -> Result<(), ClientError> {
        let session = self.session()?;
        session
            .conn()
            .admin()
            .evict_device(session.request(pb::EvictDeviceRequest {
                device: Some(device_ref(user, device)),
            })?)
            .await
            .map_err(NetError::from)?;
        self.shared.store.drop_quiet_device(device)?;
        self.shared.events.emit(Event::QuietDevicesChanged);
        Ok(())
    }
}
