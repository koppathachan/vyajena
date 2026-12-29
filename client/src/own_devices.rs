//! app-ui: Your devices. The devices of this user as `Devices.ListMyDevices`
//! lists them, a paused one and one in no group included, joined with the names
//! only this user's devices know (change `quiet-devices-self-rejoin`).

use std::time::SystemTime;

use crate::client::{Client, ClientError};
use crate::events::DeviceId;
use crate::identity::certificate::from_timestamp;
use crate::net::NetError;
use crate::pb;

/// One of this user's devices as the server lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedDevice {
    /// The device.
    pub device: DeviceId,
    /// When it was registered or linked.
    pub created_at: Option<SystemTime>,
    /// When the server last had a connection of it; `None` if never.
    pub last_seen_at: Option<SystemTime>,
    /// Whether it is paused in at least one group.
    pub paused: bool,
}

/// One of this user's devices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnDevice {
    /// The device.
    pub device: DeviceId,
    /// Its name; `None` while this device does not know it.
    pub name: Option<String>,
    /// Whether it is the device in use.
    pub this_device: bool,
    /// When it was registered or linked, if known.
    pub created_at: Option<SystemTime>,
    /// When the server last had a connection of it, if it ever had one.
    pub last_seen_at: Option<SystemTime>,
    /// Whether it is paused in at least one group.
    pub paused: bool,
    /// Whether it holds the user's identity key, of which there is one; `None`
    /// when this device cannot tell.
    pub holds_identity_key: Option<bool>,
}

fn listed(device: &pb::MyDevice) -> Option<ListedDevice> {
    let id = device.device.as_ref()?.device_id.as_slice();
    Some(ListedDevice {
        device: DeviceId::try_from(id).ok()?,
        created_at: device.created_at.as_ref().map(from_timestamp),
        last_seen_at: device.last_seen_at.as_ref().map(from_timestamp),
        paused: device.paused,
    })
}

impl Client {
    /// This user's devices as last listed ([`Client::refresh_own_devices`]), the
    /// device in use first, then the oldest. Needs no connection.
    pub fn own_devices(&self) -> Result<Vec<OwnDevice>, ClientError> {
        let own = self.account()?.device_id;
        let mut names = self.device_names()?;
        let held_here = self.holds_identity_key()?;
        let mut devices = self.shared.store.own_devices()?;
        if !devices.iter().any(|device| device.device == own) {
            devices.push(ListedDevice {
                device: own,
                created_at: None,
                last_seen_at: None,
                paused: false,
            });
        }
        devices.sort_by_key(|listed| listed.device != own);
        Ok(devices
            .into_iter()
            .map(|listed| {
                let this_device = listed.device == own;
                OwnDevice {
                    device: listed.device,
                    name: names.remove(&listed.device),
                    this_device,
                    created_at: listed.created_at,
                    last_seen_at: listed.last_seen_at,
                    paused: listed.paused,
                    holds_identity_key: (this_device || held_here)
                        .then_some(this_device && held_here),
                }
            })
            .collect())
    }

    /// Asks the server for this user's devices and keeps the answer.
    pub async fn refresh_own_devices(&self) -> Result<Vec<OwnDevice>, ClientError> {
        let session = self.session()?;
        let response = session
            .conn()
            .devices()
            .list_my_devices(session.request(pb::ListMyDevicesRequest {})?)
            .await
            .map_err(NetError::from)?
            .into_inner();
        let devices = response
            .devices
            .iter()
            .map(listed)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| NetError::Protocol("ListMyDevices with a bad device".into()))?;
        self.shared.store.set_own_devices(&devices)?;
        self.own_devices()
    }
}
