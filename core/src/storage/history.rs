//! Finished transfers, on this computer only.

use crate::{
    transfers::{Direction, State},
    util::{now_ms, read_json, write_json},
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_ENTRIES: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub direction: Direction,
    pub device_name: String,
    pub name: String,
    pub size: u64,
    pub state: State,
    pub finished_at: u64,
    /// Only for received files.
    pub path: Option<PathBuf>,
}

pub struct History {
    path: PathBuf,
    entries: Mutex<Vec<HistoryEntry>>,
    private: AtomicBool,
    dirty: AtomicBool,
}

impl History {
    pub fn load(path: PathBuf, private: bool, days: u64) -> Self {
        let history = Self {
            entries: Mutex::new(if private {
                Vec::new()
            } else {
                read_json(&path)
            }),
            path,
            private: AtomicBool::new(private),
            dirty: AtomicBool::new(false),
        };
        if private {
            let _ = std::fs::remove_file(&history.path);
        }
        history.expire(days);
        history
    }

    /// Newest first.
    pub fn list(&self) -> Vec<HistoryEntry> {
        self.entries.lock().clone()
    }

    pub fn get(&self, id: &str) -> Option<HistoryEntry> {
        self.entries.lock().iter().find(|e| e.id == id).cloned()
    }

    pub fn add(&self, entry: HistoryEntry) {
        let mut entries = self.entries.lock();
        entries.retain(|e| e.id != entry.id);
        entries.insert(0, entry);
        entries.truncate(MAX_ENTRIES);
        self.dirty.store(true, Ordering::Relaxed);
    }

    /// Removes one entry, or everything. Never touches the files themselves.
    pub fn clear(&self, id: Option<&str>) {
        self.entries
            .lock()
            .retain(|e| id.is_some_and(|id| e.id != id));
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn expire(&self, days: u64) {
        if days == 0 {
            return;
        }
        let oldest = now_ms().saturating_sub(days * 86_400_000);
        let mut entries = self.entries.lock();
        let before = entries.len();
        entries.retain(|e| e.finished_at >= oldest);
        if entries.len() != before {
            self.dirty.store(true, Ordering::Relaxed);
        }
    }

    /// In private mode the list lives in memory and disappears on exit.
    pub fn set_private(&self, private: bool) {
        if self.private.swap(private, Ordering::Relaxed) == private {
            return;
        }
        if private {
            self.entries.lock().clear();
            let _ = std::fs::remove_file(&self.path);
        }
        self.dirty.store(!private, Ordering::Relaxed);
    }

    /// Writes pending changes. Blocking.
    pub fn flush(&self) {
        if self.dirty.swap(false, Ordering::Relaxed) && !self.private.load(Ordering::Relaxed) {
            let _ = write_json(&self.path, &self.list());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, finished_at: u64) -> HistoryEntry {
        HistoryEntry {
            id: id.into(),
            direction: Direction::Receive,
            device_name: "iPhone".into(),
            name: "a.jpg".into(),
            size: 1,
            state: State::Completed,
            finished_at,
            path: None,
        }
    }

    #[test]
    fn private_mode_leaves_nothing_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.json");
        let history = History::load(path.clone(), false, 0);
        history.add(entry("a", now_ms()));
        history.flush();
        assert!(path.exists());
        history.set_private(true);
        history.add(entry("b", now_ms()));
        history.flush();
        assert!(!path.exists());
        assert_eq!(history.list().len(), 1);
    }

    #[test]
    fn old_entries_expire() {
        let dir = tempfile::tempdir().unwrap();
        let history = History::load(dir.path().join("h.json"), false, 0);
        history.add(entry("old", now_ms() - 3 * 86_400_000));
        history.add(entry("new", now_ms()));
        history.expire(2);
        assert_eq!(history.list().len(), 1);
        history.clear(Some("new"));
        assert!(history.list().is_empty());
    }
}
