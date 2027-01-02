//! Photos from an iPhone shortcut. The shortcut sends each photo in one
//! request and cannot resume, so this is simpler than an ordinary upload.

use super::{
    Direction, Job, State, Transfer,
    upload::{self, BLOCK, BODY_TIMEOUT, Place, QUEUE, Upload, blocking},
};
use crate::{
    Audience, Engine, Error, Event, Result, preview,
    security::{filename::sanitise, paths::display_path},
    settings::Duplicates,
    storage::photo_keys::{PhotoKey, Tally},
    util::{hex, now_ms, random_id},
};
use bytes::{Bytes, BytesMut};
use futures_util::{Stream, StreamExt};
use sha2::Digest;
use std::sync::{Arc, atomic::AtomicU64};
use tokio::sync::mpsc;

/// Smaller photos are only shown when they have arrived. By then it is known
/// whether they are new.
const SHOW_AFTER: u64 = 8 * 1024 * 1024;

/// Removes what an unfinished photo left behind, also when the connection
/// drops and the request is simply discarded.
struct Cleanup<'a> {
    engine: &'a Arc<Engine>,
    upload: Arc<Upload>,
    id: String,
    finished: bool,
}

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.engine.discard_upload(self.upload.clone());
            self.engine.remove_unfinished(&self.id);
        }
    }
}

/// Only photos and videos: that is all this key was given for.
fn is_media(name: &str) -> bool {
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let raw = name.to_ascii_lowercase().ends_with(".dng");
    raw || (matches!(mime.type_().as_str(), "image" | "video") && mime.subtype() != "svg")
}

fn media_name(name: &str, content_type: Option<&str>) -> Result<String> {
    let name = sanitise(name);
    if is_media(&name) {
        return Ok(name);
    }
    // Some versions of iOS leave out the extension.
    let kind = content_type.and_then(|t| t.split(';').next()).unwrap_or("");
    let extension = match kind.trim() {
        "image/heic" | "image/heif" => "heic",
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "video/quicktime" => "mov",
        "video/mp4" => "mp4",
        _ => return Err(Error::Unsupported),
    };
    Ok(sanitise(&format!("{name}.{extension}")))
}

impl Engine {
    /// Makes a key for a connected device and sends it there as a text. The
    /// key is never shown again. Needs encryption, because whoever reads the
    /// address can use it.
    pub fn create_photo_key(self: &Arc<Self>, device_id: &str, folder: &str) -> Result<()> {
        let server = self.server_info();
        let origin = server
            .address
            .filter(|_| server.encrypted)
            .ok_or(Error::Forbidden)?;
        let session = self.sessions.by_device(device_id).ok_or(Error::NotFound)?;
        let name = session.device().name;
        let token = self.photo_keys.add(device_id, &name, &sanitise(folder));
        self.emit(Audience::Desktop, Event::Config);
        self.add_text(device_id, format!("{origin}/api/photos/{token}"), true)
    }

    pub fn remove_photo_key(self: &Arc<Self>, id: &str) {
        self.photo_keys.remove(Some(id));
        for (transfer, _) in self.jobs(|t| t.device_id == row_owner(id) && !t.state.finished()) {
            self.cancel_transfer(&transfer.id);
        }
        self.emit(Audience::Desktop, Event::Config);
    }

    /// The end of a run: tells the desktop, and returns what to tell the phone.
    pub fn finish_photos(self: &Arc<Self>, key: &PhotoKey) -> Tally {
        let tally = self.photo_keys.finish(&key.id);
        if tally.new > 0 {
            self.emit(
                Audience::Desktop,
                Event::PhotosReceived {
                    device_name: key.name.clone(),
                    count: tally.new,
                },
            );
        }
        self.emit(Audience::Desktop, Event::Config);
        tally
    }

    /// Stores one photo unless it arrived before. Returns whether it was new.
    pub async fn receive_photo(
        self: &Arc<Self>,
        key: &PhotoKey,
        name: &str,
        content_type: Option<&str>,
        length: Option<u64>,
        data: impl Stream<Item = Result<Bytes>> + Unpin,
    ) -> Result<bool> {
        let result = self
            .store_photo(key, name, content_type, length, data)
            .await;
        match &result {
            Ok(true) => {}
            Ok(false) => self.photo_keys.record_known(&key.id),
            Err(error) => self.photo_keys.record_failed(&key.id, error.code()),
        }
        result
    }

    async fn store_photo(
        self: &Arc<Self>,
        key: &PhotoKey,
        name: &str,
        content_type: Option<&str>,
        length: Option<u64>,
        mut data: impl Stream<Item = Result<Bytes>> + Unpin,
    ) -> Result<bool> {
        let name = media_name(name, content_type)?;
        let slots = self.receive_slots();
        let _slot = slots
            .acquire_owned()
            .await
            .map_err(|_| Error::Interrupted)?;

        let id = random_id();
        let root = self.download_dir();
        let place = self.prepare_place(root, length.unwrap_or(0)).await?;
        let place = upload::place_for(&place, &id);
        let upload = Arc::new(Upload::single(&name, place.clone()));
        let token = upload.begin();
        let progress = upload.progress.clone().lock_owned().await;
        let mut cleanup = Cleanup {
            engine: self,
            upload: upload.clone(),
            id: id.clone(),
            finished: false,
        };

        let (tx, rx) = mpsc::channel(QUEUE);
        let done = upload.done.clone();
        let temp = place.temp.clone();
        let writer = tokio::task::spawn_blocking(move || {
            let mut progress = progress;
            let written = upload::write_blocks(&temp, &mut progress, rx, &done);
            (progress, written)
        });

        let show = |size: u64| {
            let transfer = Transfer {
                id: id.clone(),
                direction: Direction::Receive,
                device_id: row_owner(&key.id),
                device_name: key.name.clone(),
                name: name.clone(),
                folder: key.folder.clone(),
                size,
                done: 0,
                state: State::Queued,
                speed: 0,
                eta: None,
                error: None,
                verified: false,
                quiet: true,
                created_at: now_ms(),
                finished_at: None,
                path: None,
            };
            let owner = transfer.device_id.clone();
            let job = Job::Upload(upload.clone());
            self.add_transfers(&owner, vec![(transfer, upload.done.clone(), job)]);
            self.set_state(&id, State::Active);
        };
        let mut shown = false;
        let mut received = 0u64;
        let mut block = BytesMut::with_capacity(BLOCK);
        let sent = loop {
            let next = tokio::select! {
                _ = token.cancelled() => break Err(Error::Cancelled),
                next = tokio::time::timeout(BODY_TIMEOUT, data.next()) => next,
            };
            match next {
                Ok(Some(Ok(bytes))) => {
                    received += bytes.len() as u64;
                    block.extend_from_slice(&bytes);
                    if block.len() >= BLOCK && tx.send(block.split().freeze()).await.is_err() {
                        break Ok(()); // The writer stopped and reports why.
                    }
                }
                Ok(None) => break Ok(()),
                _ => break Err(Error::Interrupted),
            }
            if let Some(size) = length.filter(|_| !shown && received >= SHOW_AFTER) {
                show(size);
                shown = true;
            }
        };
        if !block.is_empty() {
            let _ = tx.send(block.freeze()).await;
        }
        drop(tx);
        let (mut progress, written) = writer.await.map_err(|_| Error::Interrupted)?;
        written?;
        sent?;
        let size = progress.bytes;
        if size == 0 {
            return Err(Error::Invalid("empty"));
        }
        let hash = hex(&progress.hash.clone().finalize());
        if self.photo_keys.knows(&key.id, &hash) {
            return Ok(false);
        }
        if !shown {
            show(size);
        }
        // The key may have been removed while the photo was on its way.
        if !self.photo_keys.is_valid(&key.id) {
            return Err(Error::Unauthorized);
        }

        let mut settings = self.settings();
        // Different photos often have the same name.
        settings.duplicates = Duplicates::Rename;
        let (device, folder, file_name) = (key.name.clone(), key.folder.clone(), name.clone());
        let path = blocking(move || {
            upload::seal(progress.file.take(), &place.temp, size, None)?;
            let path = upload::store(&place, &settings, &device, &[folder], &file_name)?;
            if settings.convert_heic && preview::is_heic(&path) {
                upload::convert(&path);
            }
            Ok(path)
        })
        .await?;
        cleanup.finished = true;
        self.photo_keys.record_new(&key.id, &hash);
        self.update_transfer(&id, |t| {
            if let Some(name) = path.file_name() {
                t.name = name.to_string_lossy().into_owned();
            }
            t.path = Some(display_path(path));
            t.size = size;
            t.state = State::Completed;
            true
        });
        Ok(true)
    }

    /// Takes a photo that did not arrive off the list, unless the user stopped it.
    fn remove_unfinished(&self, id: &str) {
        let removed = {
            let mut entries = self.transfers.entries.lock();
            let unfinished = entries
                .get(id)
                .is_some_and(|e| !e.transfer.state.finished());
            unfinished.then(|| entries.remove(id)).flatten()
        };
        if removed.is_some() {
            let ids = vec![id.to_string()];
            self.emit(Audience::Desktop, Event::TransfersRemoved { ids });
        }
    }
}

/// Keeps the rows apart from those of the phone's web page, which could not
/// pause or retry them.
fn row_owner(key_id: &str) -> String {
    format!("photos:{key_id}")
}

impl Upload {
    fn single(name: &str, place: Place) -> Self {
        Self::new(
            name.into(),
            None,
            vec![],
            random_id(),
            Some(place),
            Arc::new(AtomicU64::new(0)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_photos_and_videos_are_accepted() {
        for name in ["IMG_1.HEIC", "a.jpg", "b.MOV", "c.dng", "d.png"] {
            assert_eq!(media_name(name, None).unwrap(), name);
        }
        for name in ["a.exe", "b", "c.lnk", "d.html", "e.jpg.exe", "f.svg"] {
            assert!(media_name(name, Some("text/plain")).is_err(), "{name}");
        }
        assert_eq!(
            media_name("IMG_1", Some("image/heic")).unwrap(),
            "IMG_1.heic"
        );
        assert_eq!(
            media_name("../../x.jpg", None)
                .unwrap()
                .matches(['/', '\\'])
                .count(),
            0
        );
    }

    #[test]
    fn the_counter_starts_at_zero() {
        let dir = tempfile::tempdir().unwrap();
        let place = Place {
            root: dir.path().into(),
            temp: dir.path().join("x.part"),
        };
        assert_eq!(
            Upload::single("a", place)
                .done
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
    }
}
