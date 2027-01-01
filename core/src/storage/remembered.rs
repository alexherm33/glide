//! Devices that may reconnect without approval. Only a hash of each
//! credential is stored, so this file cannot be used to sign in.

use crate::{
    pairing::DeviceIcon,
    util::{Hash, hash_secret, hex, now_ms, random_token, read_json, write_json},
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use subtle::ConstantTimeEq;

pub const MAX_AGE_DAYS: u64 = 90;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    id: String,
    name: String,
    platform: String,
    icon: DeviceIcon,
    last_connected: u64,
    token_hash: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remembered {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub icon: DeviceIcon,
    pub last_connected: u64,
}

pub struct RememberedStore {
    path: PathBuf,
    items: Mutex<Vec<Stored>>,
}

impl RememberedStore {
    pub fn load(path: PathBuf) -> Self {
        let mut items: Vec<Stored> = read_json(&path);
        let oldest = now_ms().saturating_sub(MAX_AGE_DAYS * 86_400_000);
        items.retain(|d| d.last_connected >= oldest);
        Self {
            path,
            items: Mutex::new(items),
        }
    }

    /// Stores the device and returns its credential. It cannot be read back.
    pub fn add(&self, id: &str, name: &str, platform: &str, icon: DeviceIcon) -> String {
        let token = random_token();
        let mut items = self.items.lock();
        items.retain(|d| d.id != id);
        items.push(Stored {
            id: id.into(),
            name: name.into(),
            platform: platform.into(),
            icon,
            last_connected: now_ms(),
            token_hash: hex(&hash_secret(&token)),
        });
        self.save(&items);
        token
    }

    pub fn verify(&self, token: &str) -> Option<Remembered> {
        let hash: Hash = hash_secret(token);
        let hash = hex(&hash);
        let mut items = self.items.lock();
        let found = items
            .iter_mut()
            .find(|d| bool::from(d.token_hash.as_bytes().ct_eq(hash.as_bytes())))?;
        found.last_connected = now_ms();
        let public = found.public();
        self.save(&items);
        Some(public)
    }

    pub fn rename(&self, id: &str, name: &str) {
        let mut items = self.items.lock();
        if let Some(device) = items.iter_mut().find(|d| d.id == id) {
            device.name = name.into();
            self.save(&items);
        }
    }

    pub fn forget(&self, id: Option<&str>) {
        let mut items = self.items.lock();
        items.retain(|d| id.is_some_and(|id| d.id != id));
        self.save(&items);
    }

    pub fn list(&self) -> Vec<Remembered> {
        self.items.lock().iter().map(Stored::public).collect()
    }

    fn save(&self, items: &[Stored]) {
        let _ = write_json(&self.path, &items);
    }
}

impl Stored {
    fn public(&self) -> Remembered {
        Remembered {
            id: self.id.clone(),
            name: self.name.clone(),
            platform: self.platform.clone(),
            icon: self.icon,
            last_connected: self.last_connected,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_work_after_restart_and_stop_when_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("devices.json");
        let token =
            RememberedStore::load(path.clone()).add("a", "iPhone", "iPhone", DeviceIcon::Phone);
        assert!(!std::fs::read_to_string(&path).unwrap().contains(&token));

        let store = RememberedStore::load(path.clone());
        assert_eq!(store.verify(&token).unwrap().id, "a");
        assert!(store.verify("wrong").is_none());
        store.forget(Some("a"));
        assert!(RememberedStore::load(path).verify(&token).is_none());
    }
}
