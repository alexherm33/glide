//! Device to computer: resumable chunks, written straight to disk.

use super::{Direction, Job, State, Transfer};
use crate::{
    Audience, Engine, Error, Event, Result,
    pairing::Session,
    preview,
    security::{
        filename::{sanitise, sanitise_path, split_extension},
        paths::{display_path, finalise, mark_as_received, safe_subdir},
    },
    settings::{Duplicates, Language, Organise, Settings},
    storage::temp,
    util::{hex, now_ms, random_id},
};
use axum::body::BodyDataStream;
use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, UNIX_EPOCH},
};
use tokio::sync::{Mutex as AsyncMutex, mpsc};
use tokio_util::sync::CancellationToken;

pub const MAX_FILES_PER_REQUEST: usize = 2_000;
const MAX_OPEN_UPLOADS: usize = 10_000;
/// Data is written and hashed in blocks of this size.
pub(super) const BLOCK: usize = 1024 * 1024;
/// Blocks between the network and the disk. Bounds memory and slows the
/// sender down when the disk cannot keep up.
pub(super) const QUEUE: usize = 4;
pub(super) const BODY_TIMEOUT: Duration = Duration::from_secs(30);
/// Never fill a disk completely.
const SPACE_MARGIN: u64 = 64 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct NewFile {
    /// File name, or a relative path when a folder is sent.
    pub path: String,
    pub size: u64,
    /// Milliseconds since 1970.
    pub modified: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Accepted {
    pub id: String,
    pub received: u64,
    pub state: State,
}

pub struct Upload {
    source: String,
    modified: Option<u64>,
    folder: Vec<String>,
    batch: String,
    place: Mutex<Option<Place>>,
    /// Held while a chunk is written, and by the writer itself. A request
    /// that disappears can therefore never leave the two out of step.
    pub(super) progress: Arc<AsyncMutex<Received>>,
    pub(super) done: Arc<AtomicU64>,
    attempt: Mutex<CancellationToken>,
}

#[derive(Clone)]
pub(super) struct Place {
    pub(super) root: PathBuf,
    pub(super) temp: PathBuf,
}

#[derive(Default)]
pub(super) struct Received {
    pub(super) bytes: u64,
    pub(super) hash: Sha256,
    /// Stays open between chunks. Virus scanners check a file every time it is
    /// closed, which takes longer and longer while it grows.
    pub(super) file: Option<File>,
}

impl Upload {
    pub(super) fn new(
        source: String,
        modified: Option<u64>,
        folder: Vec<String>,
        batch: String,
        place: Option<Place>,
        done: Arc<AtomicU64>,
    ) -> Self {
        Self {
            source,
            modified,
            folder,
            batch,
            place: Mutex::new(place),
            progress: Arc::default(),
            done,
            attempt: Mutex::new(CancellationToken::new()),
        }
    }

    /// Ends the previous request, which may still wait for a phone that is gone.
    pub(super) fn begin(&self) -> CancellationToken {
        let token = CancellationToken::new();
        std::mem::replace(&mut *self.attempt.lock(), token.clone()).cancel();
        token
    }

    pub(super) fn stop(&self) {
        self.attempt.lock().cancel();
    }

    pub(super) fn busy(&self) -> bool {
        self.progress.try_lock().is_err()
    }

    fn place(&self) -> Result<Place> {
        self.place.lock().clone().ok_or(Error::Paused)
    }
}

/// Marks the transfer as interrupted unless the request ended normally.
/// Also runs when the connection drops and the handler is simply discarded.
struct Attempt<'a> {
    engine: &'a Arc<Engine>,
    id: &'a str,
    token: CancellationToken,
    finished: bool,
}

impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        // A newer request has taken over if this one was cancelled.
        if !self.finished && !self.token.is_cancelled() {
            self.engine.fail(self.id, &Error::Interrupted);
        }
    }
}

impl Engine {
    /// Registers files before any data is sent. Files that were interrupted
    /// earlier continue where they stopped.
    pub async fn create_uploads(
        self: &Arc<Self>,
        session: &Session,
        files: Vec<NewFile>,
    ) -> Result<Vec<Accepted>> {
        if files.is_empty() || files.len() > MAX_FILES_PER_REQUEST {
            return Err(Error::Invalid("files"));
        }
        let device = session.device();
        let settings = self.settings();
        let ask = settings.ask_destination;
        let root = self.download_dir();
        let batch = random_id();

        let mut resumable = self.jobs(|t| {
            t.device_id == device.id && matches!(t.state, State::Interrupted | State::Failed)
        });
        let open = self
            .jobs(|t| t.device_id == device.id && !t.state.finished())
            .len();
        if open + files.len() > MAX_OPEN_UPLOADS {
            return Err(Error::RateLimited);
        }

        let mut accepted = Vec::with_capacity(files.len());
        let mut resumed = Vec::new();
        let mut new = Vec::new();
        for file in files {
            let found = resumable.iter().position(|(t, job)| {
                matches!(job, Job::Upload(u) if u.source == file.path
                    && u.modified == file.modified && file.modified.is_some())
                    && t.size == file.size
            });
            if let Some(index) = found {
                let (t, _) = resumable.swap_remove(index);
                accepted.push(Accepted {
                    id: t.id.clone(),
                    received: t.done,
                    state: State::Queued,
                });
                resumed.push(t.id);
                continue;
            }
            let mut folder = sanitise_path(&file.path)?;
            let name = folder.pop().ok_or(Error::Invalid("path"))?;
            let id = random_id();
            let state = if ask {
                State::Waiting
            } else if settings.duplicates == Duplicates::Skip
                && already_present(&root, &settings, &device.name, &folder, &name, file.size)
            {
                State::Skipped
            } else {
                State::Queued
            };
            let done = Arc::new(AtomicU64::new(0));
            let transfer = Transfer {
                id: id.clone(),
                direction: Direction::Receive,
                device_id: device.id.clone(),
                device_name: device.name.clone(),
                name,
                folder: folder.join("/"),
                size: file.size,
                done: 0,
                state,
                speed: 0,
                eta: None,
                error: None,
                verified: false,
                quiet: false,
                created_at: now_ms(),
                finished_at: (state == State::Skipped).then(now_ms),
                path: None,
            };
            let upload = Upload::new(
                file.path,
                file.modified,
                folder,
                batch.clone(),
                None,
                done.clone(),
            );
            accepted.push(Accepted {
                id,
                received: 0,
                state,
            });
            new.push((transfer, done, Job::Upload(Arc::new(upload))));
        }

        let size: u64 = new
            .iter()
            .filter(|(t, _, _)| t.state != State::Skipped)
            .fold(0, |sum, (t, _, _)| sum.saturating_add(t.size));
        let count = new.len();
        if !ask && count > 0 {
            let place = self.prepare_place(root, size).await?;
            for (t, _, job) in &new {
                if let Job::Upload(upload) = job {
                    *upload.place.lock() = Some(place_for(&place, &t.id));
                }
            }
        }
        for id in resumed {
            self.set_state(&id, State::Queued);
        }
        if count > 0 {
            self.add_transfers(&device.id, new);
            if ask {
                self.emit(
                    Audience::Desktop,
                    Event::AskDestination {
                        batch,
                        device_name: device.name,
                        count,
                        size,
                    },
                );
            }
        }
        Ok(accepted)
    }

    /// The desktop user's answer to `AskDestination`. `None` declines.
    pub async fn choose_destination(
        self: &Arc<Self>,
        batch: &str,
        folder: Option<PathBuf>,
    ) -> Result<()> {
        let waiting: Vec<_> = self
            .jobs(|t| t.state == State::Waiting)
            .into_iter()
            .filter_map(|(t, job)| match job {
                Job::Upload(u) if u.batch == batch => Some((t, u)),
                _ => None,
            })
            .collect();
        let Some(folder) = folder else {
            for (t, _) in waiting {
                self.cancel_transfer(&t.id);
            }
            return Ok(());
        };
        let size = waiting
            .iter()
            .fold(0u64, |sum, (t, _)| sum.saturating_add(t.size));
        match self.prepare_place(folder, size).await {
            Ok(place) => {
                for (t, upload) in waiting {
                    *upload.place.lock() = Some(place_for(&place, &t.id));
                    self.set_state(&t.id, State::Queued);
                }
                Ok(())
            }
            Err(error) => {
                for (t, _) in waiting {
                    self.fail(&t.id, &error);
                }
                Err(error)
            }
        }
    }

    /// Checks the free space and creates the folder for unfinished files.
    pub(super) async fn prepare_place(self: &Arc<Self>, root: PathBuf, size: u64) -> Result<Place> {
        let pending = self
            .jobs(|t| t.direction == Direction::Receive && !t.state.finished())
            .iter()
            .filter(|(_, job)| {
                matches!(job, Job::Upload(u) if u.place.lock().as_ref().is_some_and(|p| p.root == root))
            })
            .fold(0u64, |sum, (t, _)| sum.saturating_add(t.size.saturating_sub(t.done)));
        let free_space = self.options.free_space;
        blocking(move || {
            fs::create_dir_all(&root)?;
            let needed = size.saturating_add(pending).saturating_add(SPACE_MARGIN);
            if size > 0 && free_space(&root)? < needed {
                return Err(Error::NoSpace);
            }
            let temp = temp::prepare(&root)?;
            Ok(Place { root, temp })
        })
        .await
    }

    fn upload(&self, session: &Session, id: &str) -> Result<(Transfer, Arc<Upload>)> {
        match self.job(&session.device_id, id)? {
            (transfer, Job::Upload(upload)) => Ok((transfer, upload)),
            _ => Err(Error::NotFound),
        }
    }

    /// Receives one chunk and returns the number of bytes stored so far.
    pub async fn receive_chunk(
        self: &Arc<Self>,
        session: &Session,
        id: &str,
        offset: u64,
        length: Option<u64>,
        body: &mut BodyDataStream,
    ) -> Result<u64> {
        let (transfer, upload) = self.upload(session, id)?;
        check_writable(transfer.state)?;
        let length = length.filter(|l| *l > 0).ok_or(Error::Invalid("length"))?;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > transfer.size)
        {
            return Err(Error::Invalid("range"));
        }
        let place = upload.place()?;

        let token = upload.begin();
        let lock = upload.progress.clone().lock_owned();
        let progress = tokio::time::timeout(Duration::from_secs(10), lock)
            .await
            .map_err(|_| Error::Interrupted)?;
        if progress.bytes != offset {
            return Err(Error::Offset(progress.bytes));
        }
        let slots = self.receive_slots();
        let _slot = tokio::select! {
            slot = slots.acquire_owned() => slot.map_err(|_| Error::Interrupted)?,
            _ = token.cancelled() => return Err(Error::Interrupted),
        };
        // The user may have paused or cancelled while this waited.
        let current = self.transfer(id).ok_or(Error::NotFound)?.state;
        check_writable(current)?;
        self.set_state(id, State::Active);
        let mut attempt = Attempt {
            engine: self,
            id,
            token: token.clone(),
            finished: false,
        };

        let (tx, rx) = mpsc::channel(QUEUE);
        let done = upload.done.clone();
        let writer = tokio::task::spawn_blocking(move || {
            let mut progress = progress;
            let result = write_blocks(&place.temp, &mut progress, rx, &done);
            (progress.bytes, result)
        });
        let sent = forward(body, length, tx, &token).await;
        let (received, written) = writer.await.map_err(|_| Error::Interrupted)?;

        attempt.finished = true;
        if token.is_cancelled() || written.is_err() || sent.is_err() {
            // It may take long before this file continues, if it ever does.
            if let Ok(mut progress) = upload.progress.try_lock() {
                progress.file = None;
            }
        }
        if token.is_cancelled() {
            return Err(match self.transfer(id).map(|t| t.state) {
                Some(State::Paused) => Error::Paused,
                Some(State::Cancelled) | None => Error::Cancelled,
                _ => Error::Interrupted,
            });
        }
        // A full disk explains a broken stream, not the other way around.
        if let Err(error) = written.map_err(Error::from).and(sent) {
            self.fail(id, &error);
            return Err(error);
        }
        Ok(received)
    }

    /// Checks the file and gives it its final name. Safe to repeat.
    pub async fn complete_upload(
        self: &Arc<Self>,
        session: &Session,
        id: &str,
        expected: Option<String>,
    ) -> Result<Transfer> {
        let (transfer, upload) = self.upload(session, id)?;
        if matches!(transfer.state, State::Completed | State::Skipped) {
            return Ok(transfer);
        }
        check_writable(transfer.state)?;
        let place = upload.place()?;
        let mut progress = upload.progress.clone().lock_owned().await;
        if let Some(done) = self.transfer(id).filter(|t| t.state == State::Completed) {
            return Ok(done);
        }
        if progress.bytes != transfer.size {
            return Err(Error::Offset(progress.bytes));
        }
        self.set_state(id, State::Verifying);

        let verified = expected.is_some();
        let settings = self.settings();
        let device_name = transfer.device_name.clone();
        let name = transfer.name.clone();
        let size = transfer.size;
        let (folder, modified, done) =
            (upload.folder.clone(), upload.modified, upload.done.clone());
        let result = blocking(move || {
            let actual = hex(&progress.hash.clone().finalize());
            if expected.is_some_and(|e| !e.eq_ignore_ascii_case(&actual)) {
                // Nothing in this file can be trusted, so a retry starts over.
                *progress = Received::default();
                done.store(0, Ordering::Relaxed);
                let _ = fs::remove_file(&place.temp);
                return Err(Error::Checksum);
            }
            seal(progress.file.take(), &place.temp, size, modified)?;
            let path = store(&place, &settings, &device_name, &folder, &name)?;
            if settings.convert_heic && preview::is_heic(&path) {
                convert(&path);
            }
            Ok(path)
        })
        .await;

        match result {
            Ok(path) => self
                .update_transfer(id, |t| {
                    if let Some(name) = path.file_name() {
                        t.name = name.to_string_lossy().into_owned();
                    }
                    t.path = Some(display_path(path));
                    t.state = State::Completed;
                    t.verified = verified;
                    true
                })
                .ok_or(Error::NotFound),
            Err(error) => {
                self.fail(id, &error);
                Err(error)
            }
        }
    }

    /// Deletes the partial file as soon as the writer lets go of it.
    pub(super) fn discard_upload(self: &Arc<Self>, upload: Arc<Upload>) {
        upload.stop();
        let Some(place) = upload.place.lock().take() else {
            return;
        };
        self.spawn(async move {
            let mut guard = upload.progress.clone().lock_owned().await;
            let _ = tokio::task::spawn_blocking(move || {
                guard.file = None;
                let _ = fs::remove_file(&place.temp);
                if let Some(dir) = place.temp.parent() {
                    let _ = fs::remove_dir(dir); // Succeeds only when empty.
                }
                drop(guard);
            })
            .await;
        });
    }

    pub(crate) fn open_temp_files(&self) -> Vec<PathBuf> {
        self.jobs(|t| {
            !matches!(
                t.state,
                State::Completed | State::Cancelled | State::Skipped
            )
        })
        .into_iter()
        .filter_map(|(_, job)| match job {
            Job::Upload(u) => u.place.lock().as_ref().map(|p| p.temp.clone()),
            Job::Offer(_) => None,
        })
        .collect()
    }
}

fn check_writable(state: State) -> Result<()> {
    match state {
        State::Queued | State::Active | State::Interrupted | State::Failed => Ok(()),
        State::Paused | State::Waiting => Err(Error::Paused),
        State::Cancelled => Err(Error::Cancelled),
        _ => Err(Error::Invalid("state")),
    }
}

pub(super) fn place_for(place: &Place, id: &str) -> Place {
    Place {
        root: place.root.clone(),
        temp: place.temp.join(format!("{id}.part")),
    }
}

/// Collects network data into blocks. Data that arrived before a failure is
/// still passed on, so a resumed upload repeats as little as possible.
async fn forward(
    stream: &mut BodyDataStream,
    length: u64,
    tx: mpsc::Sender<Bytes>,
    token: &CancellationToken,
) -> Result<()> {
    let mut block = BytesMut::with_capacity(BLOCK);
    let mut left = length;
    let result = loop {
        let next = tokio::select! {
            _ = token.cancelled() => break Err(Error::Interrupted),
            next = tokio::time::timeout(BODY_TIMEOUT, stream.next()) => next,
        };
        match next {
            Ok(Some(Ok(data))) => {
                if data.len() as u64 > left {
                    break Err(Error::Invalid("length"));
                }
                left -= data.len() as u64;
                block.extend_from_slice(&data);
                if block.len() >= BLOCK && tx.send(block.split().freeze()).await.is_err() {
                    return Ok(()); // The writer stopped and reports why.
                }
            }
            Ok(None) if left == 0 => break Ok(()),
            _ => break Err(Error::Interrupted),
        }
    };
    if !block.is_empty() {
        let _ = tx.send(block.freeze()).await;
    }
    result
}

pub(super) fn write_blocks(
    path: &Path,
    progress: &mut Received,
    mut blocks: mpsc::Receiver<Bytes>,
    done: &AtomicU64,
) -> std::io::Result<()> {
    let mut file = match progress.file.take() {
        Some(file) => file,
        None => open_partial(path)?,
    };
    file.seek(SeekFrom::Start(progress.bytes))?;
    while let Some(block) = blocks.blocking_recv() {
        file.write_all(&block)?;
        progress.hash.update(&block);
        progress.bytes += block.len() as u64;
        done.store(progress.bytes, Ordering::Relaxed);
    }
    progress.file = Some(file);
    Ok(())
}

fn open_partial(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// Makes sure that everything is on the disk, and restores the file's date.
pub(super) fn seal(
    file: Option<File>,
    temp: &Path,
    size: u64,
    modified: Option<u64>,
) -> Result<()> {
    // An empty file had no chunks, so it does not exist yet.
    let file = match file {
        Some(file) => file,
        None => open_partial(temp)?,
    };
    file.set_len(size)?;
    file.sync_all()?;
    mark_as_received(temp);
    if let Some(time) = modified.and_then(|ms| UNIX_EPOCH.checked_add(Duration::from_millis(ms))) {
        let _ = file.set_modified(time);
    }
    Ok(())
}

pub(super) fn store(
    place: &Place,
    settings: &Settings,
    device: &str,
    folder: &[String],
    name: &str,
) -> Result<PathBuf> {
    let mut parts = organised(settings, device, name);
    parts.extend_from_slice(folder);
    let dir = safe_subdir(&place.root, &parts)?;
    let path = finalise(&place.temp, &dir, name, settings.duplicates)?;
    if let Some(dir) = place.temp.parent() {
        let _ = fs::remove_dir(dir); // Succeeds only when empty.
    }
    Ok(path)
}

fn already_present(
    root: &Path,
    settings: &Settings,
    device: &str,
    folder: &[String],
    name: &str,
    size: u64,
) -> bool {
    let mut path = root.to_path_buf();
    path.extend(organised(settings, device, name));
    path.extend(folder);
    path.push(name);
    fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() == size)
}

/// Subfolders for automatic organisation.
fn organised(settings: &Settings, device: &str, name: &str) -> Vec<String> {
    match settings.organise {
        Organise::None => vec![],
        Organise::Device => vec![sanitise(device)],
        Organise::Date => vec![chrono::Local::now().format("%Y-%m-%d").to_string()],
        Organise::Type => {
            let dutch = settings.language == Language::Nl;
            let mime = mime_guess::from_path(name).first_or_octet_stream();
            let ext = split_extension(name).1.to_lowercase();
            let (en, nl) = match (mime.type_().as_str(), ext.as_str()) {
                (_, ".zip" | ".rar" | ".7z" | ".tar" | ".gz") => ("Archives", "Archieven"),
                ("image", _) => ("Images", "Afbeeldingen"),
                ("video", _) => ("Videos", "Video's"),
                ("audio", _) => ("Audio", "Audio"),
                ("text", _)
                | (
                    _,
                    ".pdf" | ".doc" | ".docx" | ".xls" | ".xlsx" | ".ppt" | ".pptx" | ".odt"
                    | ".ods" | ".odp" | ".epub" | ".pages" | ".numbers" | ".key",
                ) => ("Documents", "Documenten"),
                _ => ("Other", "Overig"),
            };
            vec![if dutch { nl } else { en }.into()]
        }
    }
}

/// Adds a JPEG next to the original, which always stays.
pub(super) fn convert(path: &Path) {
    let (Some(dir), Some(stem)) = (path.parent(), path.file_stem()) else {
        return;
    };
    let temp = dir.join(format!(".{}.jpg.part", random_id()));
    let result = preview::heic_to_jpeg(path, &temp).and_then(|()| {
        let name = format!("{}.jpg", stem.to_string_lossy());
        finalise(&temp, dir, &name, Duplicates::Rename)
    });
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or(Err(Error::Interrupted))
}
