//! Transfer records and everything both directions have in common.

pub mod bundle;
pub mod download;
pub mod photos;
pub mod share;
pub mod upload;

use crate::{
    Audience, Engine, Error, Event, Result, events::Control, storage::history::HistoryEntry,
    util::now_ms,
};
use download::Offer;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use upload::Upload;

const TICK: Duration = Duration::from_millis(250);
/// An upload without data for this long counts as interrupted.
const STALL: Duration = Duration::from_secs(12);
const MAX_FINISHED: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// From a device to this computer.
    Receive,
    /// From this computer to a device.
    Send,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Shared with the device, not downloaded yet.
    Ready,
    /// The desktop user still has to pick a folder.
    Waiting,
    Queued,
    Active,
    Paused,
    Verifying,
    /// Received, checked and stored.
    Completed,
    /// Every byte was handed to the browser. Whether it was saved is unknown.
    Sent,
    /// Already present on this computer.
    Skipped,
    Interrupted,
    Failed,
    Cancelled,
}

impl State {
    pub fn finished(self) -> bool {
        use State::*;
        matches!(self, Completed | Sent | Skipped | Failed | Cancelled)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub id: String,
    pub direction: Direction,
    pub device_id: String,
    pub device_name: String,
    pub name: String,
    /// Folder inside a shared folder, with `/` between the parts.
    pub folder: String,
    pub size: u64,
    pub done: u64,
    pub state: State,
    /// Bytes per second.
    pub speed: u64,
    /// Seconds.
    pub eta: Option<u64>,
    pub error: Option<String>,
    /// The sender's SHA-256 matched what was written to disk.
    pub verified: bool,
    /// Part of a larger run that is announced once, at its end.
    pub quiet: bool,
    pub created_at: u64,
    pub finished_at: Option<u64>,
    /// Never leaves this process.
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub id: String,
    pub done: u64,
    pub speed: u64,
    pub eta: Option<u64>,
}

#[derive(Clone)]
pub(crate) enum Job {
    Upload(Arc<Upload>),
    Offer(Arc<Offer>),
}

struct Entry {
    transfer: Transfer,
    done: Arc<AtomicU64>,
    job: Job,
    measured: u64,
    speed: f64,
    last_change: Instant,
}

impl Entry {
    fn view(&self) -> Transfer {
        let mut t = self.transfer.clone();
        t.done = self.done.load(Ordering::Relaxed);
        if t.state == State::Active {
            t.speed = self.speed as u64;
            t.eta = self.eta();
        }
        t
    }

    fn eta(&self) -> Option<u64> {
        let left = self
            .transfer
            .size
            .saturating_sub(self.done.load(Ordering::Relaxed));
        (self.speed > 1.0).then(|| (left as f64 / self.speed).ceil() as u64)
    }

    fn measure(&mut self, elapsed: Duration) {
        let done = self.done.load(Ordering::Relaxed);
        let moved = done.saturating_sub(self.measured) as f64 / elapsed.as_secs_f64();
        self.speed = if self.speed == 0.0 {
            moved
        } else {
            self.speed * 0.75 + moved * 0.25
        };
        if done != self.measured {
            self.last_change = Instant::now();
        }
        self.measured = done;
    }
}

#[derive(Default)]
pub struct Transfers {
    entries: Mutex<HashMap<String, Entry>>,
    ticking: AtomicBool,
}

impl Engine {
    pub(crate) fn add_transfers(
        &self,
        device_id: &str,
        items: Vec<(Transfer, Arc<AtomicU64>, Job)>,
    ) {
        let transfers: Vec<_> = items.iter().map(|(t, _, _)| t.clone()).collect();
        let mut entries = self.transfers.entries.lock();
        for (transfer, done, job) in items {
            entries.insert(
                transfer.id.clone(),
                Entry {
                    transfer,
                    measured: done.load(Ordering::Relaxed),
                    done,
                    job,
                    speed: 0.0,
                    last_change: Instant::now(),
                },
            );
        }
        // Forget the oldest finished records, so memory stays bounded.
        let mut finished: Vec<_> = entries
            .values()
            .filter(|e| e.transfer.state.finished())
            .map(|e| (e.transfer.finished_at, e.transfer.id.clone()))
            .collect();
        if finished.len() > MAX_FINISHED {
            finished.sort();
            for (_, id) in finished.drain(..finished.len() - MAX_FINISHED) {
                entries.remove(&id);
            }
        }
        drop(entries);
        self.emit(
            Audience::Both(device_id.into()),
            Event::Transfers { transfers },
        );
    }

    pub fn list_transfers(&self, device_id: Option<&str>) -> Vec<Transfer> {
        let entries = self.transfers.entries.lock();
        let mut list: Vec<_> = entries
            .values()
            .filter(|e| device_id.is_none_or(|id| e.transfer.device_id == id))
            .map(Entry::view)
            .collect();
        list.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        list
    }

    pub fn transfer(&self, id: &str) -> Option<Transfer> {
        self.transfers.entries.lock().get(id).map(Entry::view)
    }

    /// Looks up a transfer on behalf of a device. Another device's transfer
    /// gives the same answer as one that does not exist.
    pub(crate) fn job(&self, device_id: &str, id: &str) -> Result<(Transfer, Job)> {
        let entries = self.transfers.entries.lock();
        entries
            .get(id)
            .filter(|e| e.transfer.device_id == device_id)
            .map(|e| (e.view(), e.job.clone()))
            .ok_or(Error::NotFound)
    }

    pub(crate) fn jobs(&self, filter: impl Fn(&Transfer) -> bool) -> Vec<(Transfer, Job)> {
        let entries = self.transfers.entries.lock();
        entries
            .values()
            .filter(|e| filter(&e.transfer))
            .map(|e| (e.view(), e.job.clone()))
            .collect()
    }

    /// Changes a record under the lock and announces the result. `change`
    /// returns false to leave everything as it is.
    pub(crate) fn update_transfer(
        self: &Arc<Self>,
        id: &str,
        change: impl FnOnce(&mut Transfer) -> bool,
    ) -> Option<Transfer> {
        let (view, old) = {
            let mut entries = self.transfers.entries.lock();
            let entry = entries.get_mut(id)?;
            let old = entry.transfer.state;
            if !change(&mut entry.transfer) {
                return None;
            }
            let new = entry.transfer.state;
            if new == State::Active && old != State::Active {
                entry.measured = entry.done.load(Ordering::Relaxed);
                entry.speed = 0.0;
                entry.last_change = Instant::now();
            }
            entry.transfer.finished_at = new.finished().then(now_ms);
            (entry.view(), old)
        };
        self.emit(
            Audience::Both(view.device_id.clone()),
            Event::Transfers {
                transfers: vec![view.clone()],
            },
        );
        if view.state == State::Active && old != State::Active {
            self.start_ticker();
        }
        if view.state.finished() && old != view.state {
            self.history.add(HistoryEntry {
                id: view.id.clone(),
                direction: view.direction,
                device_name: view.device_name.clone(),
                name: view.name.clone(),
                size: view.size,
                state: view.state,
                finished_at: view.finished_at.unwrap_or_else(now_ms),
                path: view
                    .path
                    .clone()
                    .filter(|_| view.direction == Direction::Receive),
            });
            self.history_changed();
        }
        Some(view)
    }

    pub(crate) fn set_state(self: &Arc<Self>, id: &str, state: State) {
        self.update_transfer(id, |t| {
            let changed = t.state != state;
            t.state = state;
            t.error = None;
            changed
        });
    }

    pub(crate) fn fail(self: &Arc<Self>, id: &str, error: &Error) {
        self.update_transfer(id, |t| {
            // Keep what the user decided; the error is only its consequence.
            if matches!(t.state, State::Cancelled | State::Paused) {
                return false;
            }
            t.state = match error {
                Error::Interrupted => State::Interrupted,
                _ => State::Failed,
            };
            t.error = Some(error.code().into());
            true
        });
    }

    /// Reports progress while something is moving, and stops by itself.
    fn start_ticker(self: &Arc<Self>) {
        if self.transfers.ticking.swap(true, Ordering::SeqCst) {
            return;
        }
        self.busy.send_replace(true);
        let engine = self.clone();
        self.spawn(async move {
            let mut last = Instant::now();
            loop {
                tokio::time::sleep(TICK).await;
                let elapsed = last.elapsed();
                last = Instant::now();
                if !engine.tick(elapsed) {
                    engine.transfers.ticking.store(false, Ordering::SeqCst);
                    // Something may have started between the check and the store.
                    let again = engine.any_active()
                        && !engine.transfers.ticking.swap(true, Ordering::SeqCst);
                    if !again {
                        engine.busy.send_replace(engine.any_active());
                        return;
                    }
                }
            }
        });
    }

    fn any_active(&self) -> bool {
        let entries = self.transfers.entries.lock();
        entries.values().any(|e| e.transfer.state == State::Active)
    }

    fn tick(self: &Arc<Self>, elapsed: Duration) -> bool {
        let mut by_device: HashMap<String, Vec<Progress>> = HashMap::new();
        let mut stalled = Vec::new();
        {
            let mut entries = self.transfers.entries.lock();
            for entry in entries
                .values_mut()
                .filter(|e| e.transfer.state == State::Active)
            {
                entry.measure(elapsed);
                if let Job::Upload(upload) = &entry.job
                    && entry.last_change.elapsed() > STALL
                    && !upload.busy()
                {
                    stalled.push(entry.transfer.id.clone());
                }
                by_device
                    .entry(entry.transfer.device_id.clone())
                    .or_default()
                    .push(Progress {
                        id: entry.transfer.id.clone(),
                        done: entry.done.load(Ordering::Relaxed),
                        speed: entry.speed as u64,
                        eta: entry.eta(),
                    });
            }
        }
        for id in stalled {
            self.fail(&id, &Error::Interrupted);
        }
        let active = !by_device.is_empty();
        for (device, items) in by_device {
            self.emit(Audience::Both(device), Event::Progress { items });
        }
        active
    }

    /// Stops a transfer and removes what it left behind.
    pub fn cancel_transfer(self: &Arc<Self>, id: &str) {
        let Some((transfer, job)) = self.jobs(|t| t.id == id).pop() else {
            return;
        };
        if matches!(
            transfer.state,
            State::Completed | State::Sent | State::Skipped | State::Verifying
        ) {
            return;
        }
        self.set_state(id, State::Cancelled);
        match job {
            Job::Upload(upload) => self.discard_upload(upload),
            Job::Offer(offer) => offer.stop(),
        }
    }

    pub fn pause_transfer(self: &Arc<Self>, id: &str) {
        // Only uploads can be paused: a browser controls its own downloads.
        let Some((transfer, Job::Upload(upload))) = self.jobs(|t| t.id == id).pop() else {
            return;
        };
        let paused = self.update_transfer(id, |t| {
            let can = matches!(t.state, State::Active | State::Queued | State::Interrupted);
            if can {
                t.state = State::Paused;
            }
            can
        });
        if paused.is_some() {
            upload.stop();
            self.control(&transfer, Control::Pause);
        }
    }

    pub fn resume_transfer(self: &Arc<Self>, id: &str) {
        let resumed = self.update_transfer(id, |t| {
            let can = t.state == State::Paused;
            if can {
                t.state = State::Queued;
            }
            can
        });
        if let Some(transfer) = resumed {
            self.control(&transfer, Control::Resume);
        }
    }

    /// Received files restart on the device, which still has the source file.
    /// Sent files are offered again.
    pub fn retry_transfer(self: &Arc<Self>, id: &str) {
        let Some((_, job)) = self.jobs(|t| t.id == id).pop() else {
            return;
        };
        let retried = self.update_transfer(id, |t| {
            let can = match job {
                Job::Upload(_) => matches!(t.state, State::Failed | State::Interrupted),
                Job::Offer(_) => t.state.finished() || t.state == State::Interrupted,
            };
            if can {
                t.error = None;
                t.state = match job {
                    Job::Upload(_) => State::Queued,
                    Job::Offer(_) => State::Ready,
                };
            }
            can
        });
        match (retried, job) {
            (Some(transfer), Job::Upload(_)) => self.control(&transfer, Control::Retry),
            (Some(_), Job::Offer(offer)) => offer.renew(),
            _ => {}
        }
    }

    fn control(&self, transfer: &Transfer, action: Control) {
        self.emit(
            Audience::Device(transfer.device_id.clone()),
            Event::Control {
                id: transfer.id.clone(),
                action,
            },
        );
    }

    /// Removes finished transfers from the list. History is separate.
    pub fn clear_finished(self: &Arc<Self>, device_id: Option<&str>) {
        let mut removed: HashMap<String, Vec<String>> = HashMap::new();
        self.transfers.entries.lock().retain(|id, e| {
            let clear =
                e.transfer.state.finished() && device_id.is_none_or(|d| d == e.transfer.device_id);
            if clear {
                // A failed upload may still have a partial file.
                if let Job::Upload(upload) = &e.job {
                    self.discard_upload(upload.clone());
                }
                removed
                    .entry(e.transfer.device_id.clone())
                    .or_default()
                    .push(id.clone());
            }
            !clear
        });
        for (device, ids) in removed {
            self.emit(Audience::Both(device), Event::TransfersRemoved { ids });
        }
    }

    pub(crate) fn drop_device_transfers(self: &Arc<Self>, device_id: &str) {
        for (transfer, _) in self.jobs(|t| t.device_id == device_id && !t.state.finished()) {
            self.cancel_transfer(&transfer.id);
        }
    }
}
