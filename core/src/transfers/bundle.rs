//! Several files as one ZIP, written while it is being sent.

use super::{State, download::Offer};
use crate::{
    Engine, Error, Result,
    pairing::Session,
    util::{now_ms, random_id},
};
use bytes::{Bytes, BytesMut};
use futures_util::{Stream, stream};
use std::{
    collections::HashSet,
    io::{self, Read, Write},
    sync::Arc,
};
use tokio::sync::mpsc;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

const BLOCK: usize = 512 * 1024;
const LIFETIME_MS: u64 = 10 * 60_000;
const MAX_BUNDLES: usize = 100;

pub struct Bundle {
    id: String,
    device_id: String,
    transfers: Vec<String>,
    created_at: u64,
}

struct Item {
    id: String,
    name: String,
    offer: Arc<Offer>,
}

impl Engine {
    /// Prepares a download link for several files. Every file must have been
    /// shared with this device.
    pub fn create_bundle(&self, session: &Session, ids: Vec<String>) -> Result<String> {
        if ids.is_empty() || ids.len() > 20_000 {
            return Err(Error::Invalid("ids"));
        }
        for id in &ids {
            self.offer(session, id)?;
        }
        let mut bundles = self.bundles.lock();
        bundles.retain(|b| now_ms().saturating_sub(b.created_at) < LIFETIME_MS);
        if bundles.len() >= MAX_BUNDLES {
            return Err(Error::RateLimited);
        }
        let id = random_id();
        bundles.push(Bundle {
            id: id.clone(),
            device_id: session.device_id.clone(),
            transfers: ids,
            created_at: now_ms(),
        });
        Ok(id)
    }

    pub async fn stream_bundle(
        self: &Arc<Self>,
        session: &Session,
        id: &str,
    ) -> Result<impl Stream<Item = io::Result<Bytes>> + Send + use<>> {
        let ids = self
            .bundles
            .lock()
            .iter()
            .find(|b| b.id == id && b.device_id == session.device_id)
            .map(|b| b.transfers.clone())
            .ok_or(Error::NotFound)?;
        let mut names = HashSet::new();
        let mut items = Vec::new();
        for id in ids {
            // A file that was withdrawn in the meantime is left out.
            let Ok((transfer, offer)) = self.offer(session, &id) else {
                continue;
            };
            let path = match transfer.folder.as_str() {
                "" => transfer.name.clone(),
                folder => format!("{folder}/{}", transfer.name),
            };
            let mut name = path.clone();
            let mut n = 1;
            while !names.insert(name.to_lowercase()) {
                name = crate::security::filename::numbered(&path, n);
                n += 1;
            }
            items.push(Item { id, name, offer });
        }
        if items.is_empty() {
            return Err(Error::NotFound);
        }

        let slot = self
            .send_slots()
            .acquire_owned()
            .await
            .map_err(|_| Error::Interrupted)?;
        let (tx, rx) = mpsc::channel(4);
        let engine = self.clone();
        let ended = session.cancel.clone();
        tokio::task::spawn_blocking(move || {
            let _slot = slot;
            let sink = Sink {
                tx: tx.clone(),
                block: BytesMut::with_capacity(BLOCK),
            };
            if let Err(error) = write_zip(&engine, items, sink) {
                // An error ends the response early, so that the browser sees
                // a failed download and not a damaged archive.
                let _ = tx.blocking_send(Err(error));
            }
        });
        Ok(stream::unfold(rx, move |mut rx| {
            let ended = ended.clone();
            async move {
                tokio::select! {
                    biased;
                    _ = ended.cancelled() => None,
                    next = rx.recv() => next.map(|block| (block, rx)),
                }
            }
        }))
    }
}

fn write_zip(engine: &Arc<Engine>, items: Vec<Item>, sink: Sink) -> io::Result<()> {
    let mut zip = ZipWriter::new_stream(sink);
    for item in items {
        item.offer.reset();
        engine.set_state(&item.id, State::Active);
        match add(&mut zip, &item) {
            Ok(()) => engine.set_state(&item.id, State::Sent),
            Err(error) => {
                let reason = match error {
                    Error::Io(ref e) if e.kind() == io::ErrorKind::BrokenPipe => {
                        &Error::Interrupted
                    }
                    ref error => error,
                };
                engine.fail(&item.id, reason);
                return Err(io::Error::other(error.code()));
            }
        }
    }
    zip.finish()?.into_inner().flush()
}

fn add(zip: &mut ZipWriter<zip::write::StreamWriter<Sink>>, item: &Item) -> Result<()> {
    let cancelled = item.offer.token();
    let mut file = item.offer.open()?;
    // Stored, not compressed: photos and videos do not get smaller.
    // Files over 4 GB need the larger record format; others stay compatible
    // with older unzip programs.
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .large_file(item.offer.size() >= u64::from(u32::MAX));
    zip.start_file(&item.name, options)
        .map_err(io::Error::from)?;
    let mut block = vec![0; BLOCK];
    loop {
        if cancelled.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let read = file.read(&mut block)?;
        if read == 0 {
            return Ok(());
        }
        zip.write_all(&block[..read])?;
        item.offer.add_done(read as u64);
    }
}

/// Hands blocks to the response and waits when the network is slower.
struct Sink {
    tx: mpsc::Sender<io::Result<Bytes>>,
    block: BytesMut,
}

impl Write for Sink {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.block.extend_from_slice(data);
        if self.block.len() >= BLOCK {
            self.flush()?;
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.block.is_empty() {
            return Ok(());
        }
        self.tx
            .blocking_send(Ok(self.block.split().freeze()))
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}
