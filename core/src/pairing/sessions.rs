use super::{Device, DeviceIcon};
use crate::{
    Error, Result,
    util::{Hash, hash_secret, now_ms, random_token},
};
use parking_lot::Mutex;
use std::{collections::HashMap, sync::Arc};
use subtle::ConstantTimeEq;
use tokio_util::sync::CancellationToken;

/// A page that has been closed for this long must pair again.
const IDLE_MS: u64 = 12 * 3_600_000;

pub struct Session {
    pub device_id: String,
    pub csrf: String,
    /// Ends every stream and socket of this device.
    pub cancel: CancellationToken,
    device: Mutex<Device>,
    sockets: Mutex<usize>,
}

impl Session {
    pub fn device(&self) -> Device {
        self.device.lock().clone()
    }

    pub fn csrf_matches(&self, value: &str) -> bool {
        self.csrf.as_bytes().ct_eq(value.as_bytes()).into()
    }

    /// Returns true when the device came online.
    pub fn socket_opened(&self) -> Result<bool> {
        let mut sockets = self.sockets.lock();
        if *sockets >= 8 {
            return Err(Error::RateLimited);
        }
        *sockets += 1;
        let mut device = self.device.lock();
        device.last_seen = now_ms();
        Ok(!std::mem::replace(&mut device.online, true))
    }

    /// Returns true when the device went offline.
    pub fn socket_closed(&self) -> bool {
        let mut sockets = self.sockets.lock();
        *sockets = sockets.saturating_sub(1);
        let mut device = self.device.lock();
        device.last_seen = now_ms();
        device.online = *sockets > 0;
        !device.online
    }
}

/// Lives in memory only, so closing the application ends every session.
#[derive(Default)]
pub struct Sessions(Mutex<HashMap<Hash, Arc<Session>>>);

impl Sessions {
    pub fn open(&self, device: Device) -> String {
        let token = random_token();
        let session = Session {
            device_id: device.id.clone(),
            csrf: random_token(),
            cancel: CancellationToken::new(),
            device: Mutex::new(device),
            sockets: Mutex::new(0),
        };
        self.0.lock().insert(hash_secret(&token), Arc::new(session));
        token
    }

    pub fn find(&self, token: &str) -> Option<Arc<Session>> {
        let session = self.0.lock().get(&hash_secret(token)).cloned()?;
        let mut device = session.device.lock();
        if !device.online && now_ms().saturating_sub(device.last_seen) > IDLE_MS {
            return None;
        }
        device.last_seen = now_ms();
        drop(device);
        Some(session)
    }

    pub fn by_device(&self, id: &str) -> Option<Arc<Session>> {
        self.0.lock().values().find(|s| s.device_id == id).cloned()
    }

    pub fn devices(&self) -> Vec<Device> {
        let mut devices: Vec<_> = self.0.lock().values().map(|s| s.device()).collect();
        devices.sort_by_key(|d| d.connected_at);
        devices
    }

    pub fn idle(&self) -> Vec<String> {
        let now = now_ms();
        self.devices()
            .into_iter()
            .filter(|d| !d.online && now.saturating_sub(d.last_seen) > IDLE_MS)
            .map(|d| d.id)
            .collect()
    }

    pub fn remove(&self, device_id: &str) -> bool {
        let mut removed = false;
        self.0.lock().retain(|_, s| {
            let keep = s.device_id != device_id;
            if !keep {
                s.cancel.cancel();
                removed = true;
            }
            keep
        });
        removed
    }

    pub fn update(&self, id: &str, name: &str, icon: Option<DeviceIcon>) -> Result<()> {
        let session = self.by_device(id).ok_or(Error::NotFound)?;
        let mut device = session.device.lock();
        device.name = name.into();
        device.icon = icon.unwrap_or(device.icon);
        Ok(())
    }

    pub fn set_forgotten(&self, id: Option<&str>) {
        for session in self.0.lock().values() {
            if id.is_none_or(|id| id == session.device_id) {
                session.device.lock().remembered = false;
            }
        }
    }

    pub fn unique_name(&self, base: &str) -> String {
        let names: Vec<_> = self.devices().into_iter().map(|d| d.name).collect();
        if !names.iter().any(|n| n == base) {
            return base.into();
        }
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|n| !names.contains(n))
            .expect("the range is endless")
    }
}
