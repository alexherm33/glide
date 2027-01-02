//! Files the desktop user shares with one particular device.

use super::{Direction, Job, State, Transfer, download::Offer, upload::blocking};
use crate::{
    Engine, Error, Result,
    util::{now_ms, random_id, to_ms},
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicU64},
};

const MAX_FILES: usize = 20_000;

struct Found {
    path: PathBuf,
    folder: String,
    size: u64,
    modified: u64,
}

impl Engine {
    /// Shares files, and folders with everything in them, with one device.
    /// Returns the number of files.
    pub async fn share(self: &Arc<Self>, device_id: &str, paths: Vec<PathBuf>) -> Result<usize> {
        let device = self
            .sessions
            .by_device(device_id)
            .ok_or(Error::NotFound)?
            .device();
        let found = blocking(move || {
            let mut found = Vec::new();
            for path in paths {
                collect(&path, String::new(), &mut found)?;
            }
            Ok(found)
        })
        .await?;
        let count = found.len();
        if count == 0 {
            return Err(Error::Invalid("empty"));
        }
        let items = found
            .into_iter()
            .map(|file| {
                let done = Arc::new(AtomicU64::new(0));
                let transfer = Transfer {
                    id: random_id(),
                    direction: Direction::Send,
                    device_id: device.id.clone(),
                    device_name: device.name.clone(),
                    name: file_name(&file.path),
                    folder: file.folder,
                    size: file.size,
                    done: 0,
                    state: State::Ready,
                    speed: 0,
                    eta: None,
                    error: None,
                    verified: false,
                    quiet: false,
                    created_at: now_ms(),
                    finished_at: None,
                    path: Some(file.path.clone()),
                };
                let offer = Offer::new(file.path, file.size, file.modified, done.clone());
                (transfer, done, Job::Offer(Arc::new(offer)))
            })
            .collect();
        // The device may have been disconnected while a large folder was read.
        if self.sessions.by_device(device_id).is_none() {
            return Err(Error::NotFound);
        }
        self.add_transfers(device_id, items);
        Ok(count)
    }
}

fn collect(path: &Path, folder: String, found: &mut Vec<Found>) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    // Links inside a folder could point anywhere, so they are not followed.
    // `is_symlink` also covers junctions.
    if meta.is_symlink() {
        return Ok(());
    }
    if meta.is_file() {
        if found.len() >= MAX_FILES {
            return Err(Error::Invalid("too-many"));
        }
        found.push(Found {
            path: path.to_path_buf(),
            folder,
            size: meta.len(),
            modified: meta.modified().map(to_ms).unwrap_or(0),
        });
    } else if meta.is_dir() {
        let name = file_name(path);
        let folder = if folder.is_empty() {
            name
        } else {
            format!("{folder}/{name}")
        };
        let mut entries: Vec<_> = fs::read_dir(path)?.flatten().map(|e| e.path()).collect();
        entries.sort();
        for entry in entries {
            // One unreadable file must not prevent the rest from being shared.
            match collect(&entry, folder.clone(), found) {
                Err(Error::Io(_)) => continue,
                result => result?,
            }
        }
    }
    Ok(())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "files".into())
}
