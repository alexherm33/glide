//! Keys with which an iPhone shortcut may add photos, and nothing else. Only
//! a hash of each key is stored.

use crate::{
    storage::remembered::MAX_AGE_DAYS,
    util::{hash_secret, hex, now_ms, random_token, read_json, write_json},
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};
use subtle::ConstantTimeEq;

/// Enough for years of photos, in about 2 MB.
const MAX_SEEN: usize = 50_000;
/// Photos between two writes to the disk. The end of a run also writes.
const SAVE_EVERY: u32 = 50;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    /// The device that the key was made for.
    id: String,
    name: String,
    /// Folder for the photos, inside the download folder.
    folder: String,
    token_hash: String,
    last_used: u64,
    /// Photos that arrived before, as shortened SHA-256. Oldest first.
    #[serde(default)]
    seen: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PhotoKey {
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub folder: String,
    pub last_used: u64,
}

/// What happened since the shortcut last asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub new: u32,
    pub known: u32,
    pub failed: u32,
    pub error: Option<&'static str>,
}

#[derive(Default)]
struct Inner {
    items: Vec<Stored>,
    /// The same as `seen`, for quick lookups.
    index: HashMap<String, HashSet<String>>,
    tallies: HashMap<String, Tally>,
    unsaved: u32,
}

pub struct PhotoKeys {
    path: PathBuf,
    inner: Mutex<Inner>,
}

fn shorten(sha256: &str) -> String {
    sha256.chars().take(32).collect()
}

impl PhotoKeys {
    pub fn load(path: PathBuf) -> Self {
        let mut items: Vec<Stored> = read_json(&path);
        let oldest = now_ms().saturating_sub(MAX_AGE_DAYS * 86_400_000);
        items.retain(|k| k.last_used >= oldest);
        let index = items
            .iter()
            .map(|k| (k.id.clone(), k.seen.iter().cloned().collect()))
            .collect();
        Self {
            path,
            inner: Mutex::new(Inner {
                items,
                index,
                ..Default::default()
            }),
        }
    }

    /// Replaces an earlier key of the same device, but remembers its photos.
    pub fn add(&self, id: &str, name: &str, folder: &str) -> String {
        let token = random_token();
        let mut inner = self.inner.lock();
        let earlier = inner.items.iter().position(|k| k.id == id);
        let seen = earlier.map(|at| inner.items.remove(at).seen);
        inner.items.push(Stored {
            id: id.into(),
            name: name.into(),
            folder: folder.into(),
            token_hash: hex(&hash_secret(&token)),
            last_used: now_ms(),
            seen: seen.unwrap_or_default(),
        });
        inner.tallies.remove(id);
        self.save(&mut inner);
        token
    }

    pub fn verify(&self, token: &str) -> Option<PhotoKey> {
        let hash = hex(&hash_secret(token));
        let mut inner = self.inner.lock();
        let found = inner
            .items
            .iter_mut()
            .find(|k| bool::from(k.token_hash.as_bytes().ct_eq(hash.as_bytes())))?;
        found.last_used = now_ms();
        Some(found.public())
    }

    pub fn is_valid(&self, id: &str) -> bool {
        self.inner.lock().items.iter().any(|k| k.id == id)
    }

    pub fn knows(&self, id: &str, sha256: &str) -> bool {
        let inner = self.inner.lock();
        inner
            .index
            .get(id)
            .is_some_and(|seen| seen.contains(&shorten(sha256)))
    }

    pub fn record_new(&self, id: &str, sha256: &str) {
        let mut inner = self.inner.lock();
        let hash = shorten(sha256);
        let mut dropped = None;
        if let Some(key) = inner.items.iter_mut().find(|k| k.id == id) {
            key.seen.push(hash.clone());
            if key.seen.len() > MAX_SEEN {
                dropped = Some(key.seen.remove(0));
            }
        }
        let index = inner.index.entry(id.into()).or_default();
        index.insert(hash);
        if let Some(old) = dropped {
            index.remove(&old);
        }
        inner.tallies.entry(id.into()).or_default().new += 1;
        inner.unsaved += 1;
        if inner.unsaved >= SAVE_EVERY {
            self.save(&mut inner);
        }
    }

    pub fn record_known(&self, id: &str) {
        self.inner
            .lock()
            .tallies
            .entry(id.into())
            .or_default()
            .known += 1;
    }

    pub fn record_failed(&self, id: &str, error: &'static str) {
        let mut inner = self.inner.lock();
        let tally = inner.tallies.entry(id.into()).or_default();
        tally.failed += 1;
        tally.error = Some(error);
    }

    /// Returns the results so far and starts counting again.
    pub fn finish(&self, id: &str) -> Tally {
        let mut inner = self.inner.lock();
        let tally = inner.tallies.remove(id).unwrap_or_default();
        self.save(&mut inner);
        tally
    }

    /// `None` removes all of them.
    pub fn remove(&self, id: Option<&str>) {
        let mut inner = self.inner.lock();
        let before = inner.items.len();
        inner.items.retain(|k| id.is_some_and(|id| k.id != id));
        if inner.items.len() == before {
            return;
        }
        let left: HashSet<String> = inner.items.iter().map(|k| k.id.clone()).collect();
        inner.index.retain(|id, _| left.contains(id));
        inner.tallies.retain(|id, _| left.contains(id));
        self.save(&mut inner);
    }

    pub fn list(&self) -> Vec<PhotoKey> {
        self.inner.lock().items.iter().map(Stored::public).collect()
    }

    pub fn flush(&self) {
        let mut inner = self.inner.lock();
        if inner.unsaved > 0 {
            self.save(&mut inner);
        }
    }

    fn save(&self, inner: &mut Inner) {
        inner.unsaved = 0;
        let _ = write_json(&self.path, &inner.items);
    }
}

impl Stored {
    fn public(&self) -> PhotoKey {
        PhotoKey {
            id: self.id.clone(),
            name: self.name.clone(),
            folder: self.folder.clone(),
            last_used: self.last_used,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_hashed_replaced_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photos.json");
        let keys = PhotoKeys::load(path.clone());
        let first = keys.add("a", "iPhone", "Photos");
        keys.record_new("a", &"1".repeat(64));
        assert_eq!(keys.finish("a").new, 1);
        assert_eq!(keys.finish("a"), Tally::default());
        assert!(!std::fs::read_to_string(&path).unwrap().contains(&first));

        let second = keys.add("a", "iPhone", "Photos");
        assert!(keys.verify(&first).is_none());
        let again = PhotoKeys::load(path.clone());
        assert_eq!(again.verify(&second).unwrap().id, "a");
        assert!(again.knows("a", &"1".repeat(64)));
        assert!(!again.knows("b", &"1".repeat(64)));

        again.remove(Some("a"));
        assert!(!again.knows("a", &"1".repeat(64)));
        assert!(PhotoKeys::load(path).verify(&second).is_none());
    }
}
