//! Pairing links, approval requests and device sessions.

mod agent;
mod links;
mod sessions;

pub use links::{Decision, Links, PairRequest, PairingInfo, PollResult, Qr};
pub use sessions::{Session, Sessions};

use crate::{
    Audience, Engine, Error, Event, Result,
    security::filename::clean_label,
    util::{now_ms, random_id},
};
use serde::{Deserialize, Serialize};
use std::{net::IpAddr, sync::Arc, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceIcon {
    Phone,
    Tablet,
    Computer,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub icon: DeviceIcon,
    /// Whether the page is open right now.
    pub online: bool,
    pub connected_at: u64,
    pub last_seen: u64,
    pub remembered: bool,
}

/// Credentials for a device. Sent once, in cookies.
#[derive(Clone, Debug)]
pub struct Credentials {
    pub session: String,
    pub remember: Option<String>,
}

impl Engine {
    /// Replaces the pairing link. The previous one stops working at once.
    pub fn refresh_pairing(self: &Arc<Self>) {
        let Some(address) = self.server_info().address else {
            self.links.clear();
            self.emit(Audience::Desktop, Event::Pairing { pairing: None });
            return;
        };
        let lifetime = Duration::from_secs(self.settings().pairing_minutes * 60);
        let info = self.links.create(&address, lifetime);
        let expires = info.expires_at;
        self.emit(
            Audience::Desktop,
            Event::Pairing {
                pairing: Some(info),
            },
        );

        let engine = Arc::downgrade(self);
        self.spawn(async move {
            tokio::time::sleep(lifetime).await;
            if let Some(engine) = engine.upgrade()
                && engine
                    .links
                    .current()
                    .is_some_and(|p| p.expires_at == expires)
            {
                engine.links.clear();
                engine.emit(Audience::Desktop, Event::Pairing { pairing: None });
            }
        });
    }

    /// A device scanned the code. Uses up the link and asks the desktop.
    pub fn claim_pairing(
        self: &Arc<Self>,
        ip: IpAddr,
        token: &str,
        user_agent: &str,
        touch: bool,
    ) -> Result<(PairRequest, String)> {
        if !self.pair_limit.allow(ip) {
            return Err(Error::RateLimited);
        }
        let (platform, icon) = agent::describe(user_agent, touch);
        let name = self.sessions.unique_name(&platform);
        let (request, secret) = self.links.claim(token, name, platform, icon)?;
        self.emit(
            Audience::Desktop,
            Event::PairRequest {
                request: request.clone(),
            },
        );
        self.refresh_pairing();

        let (engine, id) = (Arc::downgrade(self), request.id.clone());
        self.spawn(async move {
            tokio::time::sleep(links::REQUEST_LIFETIME).await;
            if let Some(engine) = engine.upgrade()
                && engine.links.remove_request(&id)
            {
                engine.emit(Audience::Desktop, Event::PairRequestClosed { id });
            }
        });
        Ok((request, secret))
    }

    /// The desktop user's answer.
    pub fn decide(self: &Arc<Self>, request_id: &str, approve: bool, remember: bool) -> Result<()> {
        let request = self.links.pending(request_id).ok_or(Error::NotFound)?;
        let decision = if approve {
            let id = random_id();
            let remember = remember.then(|| {
                self.remembered
                    .add(&id, &request.name, &request.platform, request.icon)
            });
            let session = self.open_session(Device {
                id,
                name: request.name,
                platform: request.platform,
                icon: request.icon,
                online: false,
                connected_at: now_ms(),
                last_seen: now_ms(),
                remembered: remember.is_some(),
            });
            Decision::Approved(Credentials { session, remember })
        } else {
            Decision::Denied
        };
        self.links.decide(request_id, decision)?;
        self.emit(
            Audience::Desktop,
            Event::PairRequestClosed {
                id: request_id.into(),
            },
        );
        Ok(())
    }

    /// A remembered device returns. Its old session, if any, is replaced.
    pub fn resume_device(self: &Arc<Self>, ip: IpAddr, token: &str) -> Result<String> {
        if !self.pair_limit.allow(ip) {
            return Err(Error::RateLimited);
        }
        let known = self.remembered.verify(token).ok_or(Error::Unauthorized)?;
        self.sessions.remove(&known.id);
        Ok(self.open_session(Device {
            id: known.id,
            name: known.name,
            platform: known.platform,
            icon: known.icon,
            online: false,
            connected_at: now_ms(),
            last_seen: now_ms(),
            remembered: true,
        }))
    }

    fn open_session(self: &Arc<Self>, device: Device) -> String {
        let token = self.sessions.open(device.clone());
        self.emit(Audience::Desktop, Event::DeviceConnected { device });
        self.emit_devices();
        token
    }

    /// Ends a device's session and everything that depends on it.
    pub fn disconnect(self: &Arc<Self>, device_id: &str) {
        if self.sessions.remove(device_id) {
            self.drop_device_transfers(device_id);
            self.texts.lock().retain(|t| t.device_id != device_id);
            self.emit_devices();
        }
    }

    pub fn disconnect_all(self: &Arc<Self>) {
        for device in self.sessions.devices() {
            self.disconnect(&device.id);
        }
        self.links.clear_requests();
        self.refresh_pairing();
    }

    pub fn forget_device(self: &Arc<Self>, device_id: Option<&str>) {
        self.remembered.forget(device_id);
        // Forgetting a device takes away everything it may still do by itself.
        self.photo_keys.remove(device_id);
        self.sessions.set_forgotten(device_id);
        self.emit_devices();
    }

    pub fn update_device(
        self: &Arc<Self>,
        device_id: &str,
        name: &str,
        icon: Option<DeviceIcon>,
    ) -> Result<()> {
        let name = clean_label(name, 40);
        if name.is_empty() {
            return Err(Error::Invalid("name"));
        }
        self.sessions.update(device_id, &name, icon)?;
        self.remembered.rename(device_id, &name);
        self.emit_devices();
        self.emit(Audience::Device(device_id.into()), Event::Config);
        Ok(())
    }

    pub fn emit_devices(&self) {
        let devices = self.sessions.devices();
        self.emit(Audience::Desktop, Event::Devices { devices });
    }
}
