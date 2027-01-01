//! Computer to device: streamed from disk, with `Range` support.

use super::{Job, State, Transfer, upload::blocking};
use crate::{Engine, Error, Result, pairing::Session, util::to_ms};
use bytes::Bytes;
use futures_util::{Stream, stream};
use parking_lot::Mutex;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use tokio::sync::{OwnedSemaphorePermit, mpsc};
use tokio_util::sync::CancellationToken;

const BLOCK: usize = 512 * 1024;
const QUEUE: usize = 4;

/// A file the desktop user shared with one device.
pub struct Offer {
    path: PathBuf,
    size: u64,
    modified: u64,
    done: Arc<AtomicU64>,
    cancel: Mutex<CancellationToken>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub start: u64,
    /// Exclusive.
    pub end: u64,
}

impl Offer {
    pub fn new(path: PathBuf, size: u64, modified: u64, done: Arc<AtomicU64>) -> Self {
        Self {
            path,
            size,
            modified,
            done,
            cancel: Mutex::default(),
        }
    }

    pub(super) fn stop(&self) {
        self.cancel.lock().cancel();
    }

    /// Makes a finished or cancelled offer available again.
    pub(super) fn renew(&self) {
        self.done.store(0, Ordering::Relaxed);
        *self.cancel.lock() = CancellationToken::new();
    }

    pub(super) fn token(&self) -> CancellationToken {
        self.cancel.lock().clone()
    }

    pub fn path(&self) -> PathBuf {
        self.path.clone()
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    /// Identifies this exact version of the file.
    pub fn etag(&self) -> String {
        format!("\"{:x}-{:x}\"", self.size, self.modified)
    }

    /// Blocking. Refuses a file that is no longer what the user shared.
    pub(super) fn open(&self) -> Result<File> {
        let file = File::open(&self.path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::Changed,
            _ => e.into(),
        })?;
        let meta = file.metadata()?;
        if !meta.is_file()
            || meta.len() != self.size
            || meta.modified().map(to_ms).unwrap_or(0) != self.modified
        {
            return Err(Error::Changed);
        }
        Ok(file)
    }

    pub(super) fn add_done(&self, bytes: u64) {
        self.done.fetch_add(bytes, Ordering::Relaxed);
    }

    pub(super) fn reset(&self) {
        self.done.store(0, Ordering::Relaxed);
    }
}

/// Follows one response. Dropped when the browser has everything or leaves.
struct Delivery {
    engine: Arc<Engine>,
    id: String,
    offer: Arc<Offer>,
    position: u64,
    cancelled: CancellationToken,
    _slot: OwnedSemaphorePermit,
}

impl Delivery {
    fn advance(&mut self, bytes: u64) {
        // Browsers may ask for ranges out of order; only count new bytes at
        // the front, so progress never claims more than was sent.
        let start = self.position;
        self.position += bytes;
        let done = self.offer.done.load(Ordering::Relaxed);
        if start <= done && self.position > done {
            self.offer.done.store(self.position, Ordering::Relaxed);
        }
    }
}

impl Drop for Delivery {
    fn drop(&mut self) {
        if self.cancelled.is_cancelled() {
            return;
        }
        if self.offer.done.load(Ordering::Relaxed) >= self.offer.size {
            self.engine.set_state(&self.id, State::Sent);
        } else {
            self.engine.fail(&self.id, &Error::Interrupted);
        }
    }
}

impl Engine {
    pub fn offer(&self, session: &Session, id: &str) -> Result<(Transfer, Arc<Offer>)> {
        match self.job(&session.device_id, id)? {
            (t, _) if t.state == State::Cancelled => Err(Error::Cancelled),
            (t, Job::Offer(offer)) => Ok((t, offer)),
            _ => Err(Error::NotFound),
        }
    }

    /// Streams a file. `track` is false for previews, which must not count
    /// as a download.
    pub async fn stream_offer(
        self: &Arc<Self>,
        session: &Session,
        id: &str,
        range: ByteRange,
        track: bool,
    ) -> Result<impl Stream<Item = std::io::Result<Bytes>> + Send + use<>> {
        let (_, offer) = self.offer(session, id)?;
        let opened = {
            let offer = offer.clone();
            blocking(move || offer.open()).await
        };
        let file = match opened {
            Ok(file) => file,
            Err(error) => {
                if track {
                    self.fail(id, &error);
                }
                return Err(error);
            }
        };
        let cancelled = offer.token();
        let ended = session.cancel.clone();
        let delivery = if track {
            let slots = self.send_slots();
            let slot = tokio::select! {
                slot = slots.acquire_owned() => slot.map_err(|_| Error::Interrupted)?,
                _ = cancelled.cancelled() => return Err(Error::Cancelled),
                _ = ended.cancelled() => return Err(Error::Unauthorized),
            };
            if range.start == 0 {
                offer.reset();
            }
            self.set_state(id, State::Active);
            Some(Delivery {
                engine: self.clone(),
                id: id.into(),
                offer: offer.clone(),
                position: range.start,
                cancelled: cancelled.clone(),
                _slot: slot,
            })
        } else {
            None
        };

        let (tx, rx) = mpsc::channel(QUEUE);
        tokio::task::spawn_blocking(move || read_blocks(file, range, tx));
        Ok(stream::unfold(
            (rx, delivery),
            move |(mut rx, mut delivery)| {
                let (cancelled, ended) = (cancelled.clone(), ended.clone());
                async move {
                    let next = tokio::select! {
                        biased;
                        _ = cancelled.cancelled() => Some(Err(std::io::ErrorKind::ConnectionAborted.into())),
                        _ = ended.cancelled() => Some(Err(std::io::ErrorKind::ConnectionAborted.into())),
                        next = rx.recv() => next,
                    }?;
                    if let (Some(delivery), Ok(block)) = (&mut delivery, &next) {
                        let block: &Bytes = block;
                        delivery.advance(block.len() as u64);
                    }
                    Some((next, (rx, delivery)))
                }
            },
        ))
    }
}

fn read_blocks(mut file: File, range: ByteRange, tx: mpsc::Sender<std::io::Result<Bytes>>) {
    let mut left = range.end - range.start;
    let mut read = || -> std::io::Result<()> {
        file.seek(SeekFrom::Start(range.start))?;
        while left > 0 {
            let mut block = vec![0; left.min(BLOCK as u64) as usize];
            file.read_exact(&mut block)?;
            left -= block.len() as u64;
            if tx.blocking_send(Ok(block.into())).is_err() {
                return Ok(()); // The browser left.
            }
        }
        Ok(())
    };
    if let Err(error) = read() {
        let _ = tx.blocking_send(Err(error));
    }
}

/// Parses a `Range` header. `None` means: send the whole file, which is
/// always a correct answer to a header that is not understood.
pub fn parse_range(header: Option<&str>, size: u64) -> Result<Option<ByteRange>> {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Ok(None);
    };
    let Some((start, end)) = spec.split_once('-').filter(|_| !spec.contains(',')) else {
        return Ok(None);
    };
    let number = |s: &str| s.trim().parse::<u64>();
    let range = match (start.trim().is_empty(), end.trim().is_empty()) {
        (true, true) => return Ok(None),
        (true, false) => match number(end) {
            Ok(last) => ByteRange {
                start: size.saturating_sub(last),
                end: size,
            },
            Err(_) => return Ok(None),
        },
        (false, open) => match (number(start), if open { Ok(u64::MAX) } else { number(end) }) {
            (Ok(start), Ok(end)) => ByteRange {
                start,
                end: end.saturating_add(1).min(size),
            },
            _ => return Ok(None),
        },
    };
    if range.start >= range.end {
        return Err(Error::Range(size));
    }
    Ok(Some(range))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        let r = |s, size| parse_range(Some(s), size);
        let some = |start, end| Some(ByteRange { start, end });
        assert_eq!(r("bytes=0-0", 10).unwrap(), some(0, 1));
        assert_eq!(r("bytes=5-", 10).unwrap(), some(5, 10));
        assert_eq!(r("bytes=5-999", 10).unwrap(), some(5, 10));
        assert_eq!(r("bytes=-3", 10).unwrap(), some(7, 10));
        assert_eq!(r("bytes=-99", 10).unwrap(), some(0, 10));
        for ignored in [
            "bytes=0-1,4-5",
            "items=0-1",
            "bytes=x-",
            "bytes=-",
            "bytes=--1",
        ] {
            assert_eq!(r(ignored, 10).unwrap(), None, "{ignored}");
        }
        for invalid in ["bytes=10-", "bytes=7-3", "bytes=-0"] {
            assert!(matches!(r(invalid, 10), Err(Error::Range(10))), "{invalid}");
        }
        assert!(r("bytes=0-", 0).is_err());
        assert_eq!(parse_range(None, 10).unwrap(), None);
    }
}
