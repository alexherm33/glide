//! Owns all state. Both interfaces are thin layers on top of this.

use crate::{
    Audience, Error, Event, Result, Settings,
    certificate::{CertificateInfo, Certificates, Services},
    events::{Envelope, TextMessage},
    network::{
        self, ServerInfo, ServerStatus,
        diagnostics::{self, Check, Facts},
    },
    pairing::{Device, Links, PairRequest, PairingInfo, Session, Sessions},
    preview,
    security::ratelimit::RateLimit,
    server,
    settings::Tls,
    storage::{
        history::{History, HistoryEntry},
        photo_keys::{PhotoKey, PhotoKeys},
        remembered::{Remembered, RememberedStore},
        temp,
    },
    transfers::{Transfer, Transfers, bundle::Bundle, upload::blocking},
    util::{now_ms, random_id, read_json, write_json},
};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::{
    future::Future,
    io,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    runtime::Handle,
    sync::{Mutex as AsyncMutex, Semaphore, broadcast, watch},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

pub const MAX_TEXT: usize = 256 * 1024;
const MAX_TEXTS: usize = 100;
const HOUSEKEEPING: Duration = Duration::from_secs(600);
const CONFIRMATIONS: u32 = 3;
const CONFIRM_AFTER: Duration = Duration::from_millis(700);
/// Only while there is no network: an incomplete reading may be the last one.
const OFFLINE_RETRY: Duration = Duration::from_secs(10);

pub struct EngineOptions {
    /// Settings, history and remembered devices.
    pub data_dir: PathBuf,
    pub download_dir: PathBuf,
    pub computer_name: String,
    /// Skips adapter detection and uses this address. For tests.
    pub bind: Option<IpAddr>,
    /// Replaceable, so that a full disk can be tested.
    pub free_space: fn(&Path) -> io::Result<u64>,
    pub services: Services,
}

impl EngineOptions {
    pub fn new(data_dir: PathBuf, download_dir: PathBuf, computer_name: String) -> Self {
        Self {
            data_dir,
            download_dir,
            computer_name,
            bind: None,
            free_space: |path| fs4::available_space(path),
            services: Services::default(),
        }
    }
}

struct Running {
    stop: CancellationToken,
    task: JoinHandle<()>,
}

struct Slots {
    receive: Arc<Semaphore>,
    send: Arc<Semaphore>,
}

impl Slots {
    fn new(n: usize) -> Self {
        Self {
            receive: Arc::new(Semaphore::new(n)),
            send: Arc::new(Semaphore::new(n)),
        }
    }
}

pub struct Engine {
    pub options: EngineOptions,
    runtime: Handle,
    settings: RwLock<Settings>,
    events: broadcast::Sender<Envelope>,
    pub(crate) server: Mutex<ServerInfo>,
    pub(crate) certificates: Certificates,
    running: AsyncMutex<Option<Running>>,
    slots: RwLock<Slots>,
    saving: AtomicBool,
    pub(crate) pair_limit: RateLimit,
    pub(crate) links: Links,
    pub(crate) sessions: Sessions,
    pub(crate) remembered: RememberedStore,
    pub(crate) photo_keys: PhotoKeys,
    pub(crate) transfers: Transfers,
    pub(crate) bundles: Mutex<Vec<Bundle>>,
    pub(crate) history: History,
    pub(crate) texts: Mutex<Vec<TextMessage>>,
    pub(crate) remote_requests: AtomicU64,
    /// True while data is moving. The desktop uses it to prevent sleep.
    pub busy: watch::Sender<bool>,
    shutdown: CancellationToken,
}

/// Everything the desktop interface needs to draw itself.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub computer_name: String,
    pub server: ServerInfo,
    pub pairing: Option<PairingInfo>,
    pub requests: Vec<PairRequest>,
    pub devices: Vec<Device>,
    pub remembered: Vec<Remembered>,
    pub photo_keys: Vec<PhotoKey>,
    pub transfers: Vec<Transfer>,
    pub texts: Vec<TextMessage>,
    pub history: Vec<HistoryEntry>,
    pub settings: Settings,
    pub certificate: Option<CertificateInfo>,
    pub download_dir: PathBuf,
    pub heic_supported: bool,
}

impl Engine {
    /// Must be called within a Tokio runtime.
    pub async fn start(options: EngineOptions) -> Arc<Self> {
        let settings: Settings =
            read_json::<Settings>(&options.data_dir.join("settings.json")).normalised();
        let engine = Arc::new(Self {
            runtime: Handle::current(),
            events: broadcast::channel(1024).0,
            server: Mutex::default(),
            certificates: Certificates::load(
                options.data_dir.join("certificate.json"),
                options.services.clone(),
            ),
            running: AsyncMutex::new(None),
            slots: RwLock::new(Slots::new(settings.max_concurrent)),
            saving: AtomicBool::new(false),
            pair_limit: RateLimit::new(12, Duration::from_secs(60)),
            links: Links::default(),
            sessions: Sessions::default(),
            remembered: RememberedStore::load(options.data_dir.join("devices.json")),
            photo_keys: PhotoKeys::load(options.data_dir.join("photos.json")),
            transfers: Transfers::default(),
            bundles: Mutex::default(),
            history: History::load(
                options.data_dir.join("history.json"),
                settings.private_mode,
                settings.history_days,
            ),
            texts: Mutex::default(),
            remote_requests: AtomicU64::new(0),
            busy: watch::channel(false).0,
            shutdown: CancellationToken::new(),
            settings: RwLock::new(settings),
            options,
        });
        // Sessions do not survive a restart, so neither do partial uploads.
        temp::clean(&engine.download_dir(), &[]);
        engine.restart_server().await;
        engine.watch_network();
        engine.keep_house();
        engine
    }

    pub(crate) fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        let stop = self.shutdown.clone();
        self.runtime.spawn(async move {
            tokio::select! {
                _ = stop.cancelled() => {}
                _ = task => {}
            }
        });
    }

    // Events

    pub fn subscribe(&self) -> broadcast::Receiver<Envelope> {
        self.events.subscribe()
    }

    pub(crate) fn emit(&self, audience: Audience, event: Event) {
        let _ = self.events.send(Envelope { audience, event });
    }

    // State

    pub fn settings(&self) -> Settings {
        self.settings.read().clone()
    }

    pub fn server_info(&self) -> ServerInfo {
        self.server.lock().clone()
    }

    pub fn computer_name(&self) -> String {
        self.settings
            .read()
            .device_name
            .clone()
            .unwrap_or_else(|| self.options.computer_name.clone())
    }

    pub fn download_dir(&self) -> PathBuf {
        self.settings
            .read()
            .download_dir
            .clone()
            .unwrap_or_else(|| self.options.download_dir.clone())
    }

    pub(crate) fn receive_slots(&self) -> Arc<Semaphore> {
        self.slots.read().receive.clone()
    }

    pub(crate) fn send_slots(&self) -> Arc<Semaphore> {
        self.slots.read().send.clone()
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            computer_name: self.computer_name(),
            server: self.server_info(),
            pairing: self.links.current(),
            requests: self.links.requests(),
            devices: self.sessions.devices(),
            remembered: self.remembered.list(),
            photo_keys: self.photo_keys.list(),
            transfers: self.list_transfers(None),
            texts: self.texts.lock().clone(),
            history: self.history.list(),
            settings: self.settings(),
            certificate: self.certificates.info(),
            download_dir: self.download_dir(),
            heic_supported: preview::heic_supported(),
        }
    }

    pub async fn update_settings(self: &Arc<Self>, next: Settings) -> Result<()> {
        let next = next.normalised();
        let previous = std::mem::replace(&mut *self.settings.write(), next.clone());
        self.history.set_private(next.private_mode);
        self.history.expire(next.history_days);
        self.history_changed();
        if previous.max_concurrent != next.max_concurrent {
            // Running transfers keep their old slot until they finish.
            *self.slots.write() = Slots::new(next.max_concurrent);
        }
        let path = self.options.data_dir.join("settings.json");
        let saved = next.clone();
        blocking(move || Ok(write_json(&path, &saved)?)).await?;
        if previous.needs_restart(&next) {
            self.restart_server().await;
        } else if previous.pairing_minutes != next.pairing_minutes {
            self.refresh_pairing();
        }
        self.emit(Audience::Everyone, Event::Config);
        Ok(())
    }

    // Text

    /// `to` is the device that receives or sent the text.
    pub fn add_text(
        self: &Arc<Self>,
        device_id: &str,
        text: String,
        from_desktop: bool,
    ) -> Result<()> {
        if text.trim().is_empty() || text.len() > MAX_TEXT {
            return Err(Error::Invalid("text"));
        }
        let device = self
            .sessions
            .by_device(device_id)
            .ok_or(Error::NotFound)?
            .device();
        let message = TextMessage {
            id: random_id(),
            device_id: device.id.clone(),
            device_name: device.name,
            from_desktop,
            text,
            at: now_ms(),
        };
        let mut texts = self.texts.lock();
        texts.push(message.clone());
        if texts.len() > MAX_TEXTS {
            texts.remove(0);
        }
        drop(texts);
        self.emit(Audience::Both(device.id), Event::Text { message });
        Ok(())
    }

    pub fn device_texts(&self, device_id: &str) -> Vec<TextMessage> {
        let texts = self.texts.lock();
        texts
            .iter()
            .filter(|t| t.device_id == device_id)
            .cloned()
            .collect()
    }

    pub fn remove_text(&self, id: &str) {
        self.texts.lock().retain(|t| t.id != id);
    }

    // History

    pub(crate) fn history_changed(self: &Arc<Self>) {
        // Groups the many changes of a large folder into one write.
        if self.saving.swap(true, Ordering::SeqCst) {
            return;
        }
        let engine = self.clone();
        self.spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            engine.saving.store(false, Ordering::SeqCst);
            engine.emit(
                Audience::Desktop,
                Event::History {
                    entries: engine.history.list(),
                },
            );
            let _ = tokio::task::spawn_blocking(move || engine.history.flush()).await;
        });
    }

    pub fn clear_history(self: &Arc<Self>, id: Option<&str>) {
        self.history.clear(id);
        self.history_changed();
    }

    /// Where a received file is stored. Only known transfers have a path, so
    /// the interface can never ask for an arbitrary one.
    pub fn received_path(&self, id: &str) -> Option<PathBuf> {
        self.transfer(id)
            .filter(|t| t.direction == crate::transfers::Direction::Receive)
            .and_then(|t| t.path)
            .or_else(|| self.history.get(id).and_then(|e| e.path))
    }

    /// Preview of a received or shared file for the desktop interface.
    pub async fn desktop_thumbnail(&self, id: &str) -> Result<Vec<u8>> {
        let path = self
            .received_path(id)
            .or_else(|| self.transfer(id).and_then(|t| t.path))
            .ok_or(Error::NotFound)?;
        blocking(move || preview::thumbnail(&path)).await
    }

    /// Removes leftovers that no transfer uses. Returns the bytes freed.
    pub async fn clear_temp(&self) -> Result<u64> {
        let (root, in_use) = (self.download_dir(), self.open_temp_files());
        blocking(move || Ok(temp::clean(&root, &in_use))).await
    }

    // Network

    pub async fn diagnose(&self) -> Vec<Check> {
        let server = self.server_info();
        let address = server
            .adapter
            .as_ref()
            .map(|a| SocketAddr::new(a.ip, server.port));
        let reachable_locally = match address {
            Some(address) => diagnostics::can_connect(address).await,
            None => false,
        };
        let for_system = server.clone();
        let (firewall, profile) =
            tokio::task::spawn_blocking(move || diagnostics::system_facts(&for_system))
                .await
                .unwrap_or((
                    diagnostics::Firewall::Unknown,
                    diagnostics::NetworkProfile::Unknown,
                ));
        diagnostics::evaluate(&Facts {
            server,
            reachable_locally,
            remote_requests: self.remote_requests.load(Ordering::Relaxed),
            firewall,
            profile,
            pairing_valid: self.links.current().is_some(),
        })
    }

    async fn adapters(&self) -> Vec<network::Adapter> {
        if let Some(ip) = self.options.bind {
            return vec![network::Adapter {
                id: "fixed".into(),
                name: "Fixed".into(),
                description: String::new(),
                kind: network::AdapterKind::Other,
                ip,
                has_gateway: false,
                is_default: true,
            }];
        }
        tokio::task::spawn_blocking(network::adapters)
            .await
            .unwrap_or_default()
    }

    /// Stops the service if it runs and starts it on the current network.
    pub async fn restart_server(self: &Arc<Self>) {
        let mut running = self.running.lock().await;
        if let Some(old) = running.take() {
            old.stop.cancel();
            let _ = old.task.await;
        }
        let previous_port = self.server_info().port;
        let adapters = self.adapters().await;
        let settings = self.settings();
        let selected = network::select(&adapters, settings.adapter.as_deref()).cloned();
        let mut info = ServerInfo {
            adapters,
            ..Default::default()
        };

        let Some(adapter) = selected else {
            info.status = ServerStatus::Offline;
            info.error = Some(Error::NoNetwork.code());
            self.publish_server(info);
            return;
        };
        info.adapter = Some(adapter.clone());

        let bound = match self.identity(&settings.tls) {
            Ok(identity) => server::bind(adapter.ip, settings.port, previous_port, identity).await,
            // Never without encryption instead: the user asked for it.
            Err(error) => Err(error),
        };
        let automatic = settings.tls.enabled && settings.tls.automatic;
        match bound {
            Ok(bound) => {
                let stop = self.shutdown.child_token();
                info.status = ServerStatus::Running;
                info.port = bound.port;
                info.address = Some(bound.origin.clone());
                info.encrypted = bound.encrypted();
                let task = self
                    .runtime
                    .spawn(server::run(self.clone(), bound, stop.clone()));
                *running = Some(Running { stop, task });
            }
            Err(error) => {
                info.status = ServerStatus::Failed;
                info.error = Some(error.code());
            }
        }
        let running = info.status == ServerStatus::Running;
        self.publish_server(info);
        if automatic && running {
            self.announce_address(adapter.ip);
        }
    }

    fn identity(&self, tls: &Tls) -> Result<Option<server::Identity>> {
        Ok(match (tls.enabled, tls.automatic) {
            (false, _) => None,
            (true, false) => Some(server::Identity::own(tls)?),
            (true, true) => {
                let (name, slot) = self.certificates.identity()?;
                Some(server::Identity::automatic(name, slot)?)
            }
        })
    }

    fn publish_server(self: &Arc<Self>, info: ServerInfo) {
        *self.server.lock() = info.clone();
        self.emit(Audience::Desktop, Event::Server { server: info });
        // Old links point to an address that may no longer exist.
        self.refresh_pairing();
    }

    /// Reacts to the operating system's notifications; does not poll.
    fn watch_network(self: &Arc<Self>) {
        if self.options.bind.is_some() {
            return;
        }
        let engine = self.clone();
        self.spawn(async move {
            let Ok(mut watcher) = if_watch::tokio::IfWatcher::new() else {
                return;
            };
            loop {
                let next = std::future::poll_fn(|cx| watcher.poll_if_event(cx));
                if engine.server_info().status == ServerStatus::Running {
                    if next.await.is_err() {
                        return;
                    }
                } else if let Ok(Err(_)) = tokio::time::timeout(OFFLINE_RETRY, next).await {
                    return;
                }
                // Changes come in bursts. Wait until it has been quiet.
                while tokio::time::timeout(
                    Duration::from_millis(1200),
                    std::future::poll_fn(|cx| watcher.poll_if_event(cx)),
                )
                .await
                .is_ok_and(|event| event.is_ok())
                {}
                engine.recheck_network().await;
            }
        });
    }

    /// Sessions survive a short loss of Wi-Fi: only the service restarts.
    pub async fn recheck_network(self: &Arc<Self>) {
        for attempt in 0..CONFIRMATIONS {
            if attempt > 0 {
                tokio::time::sleep(CONFIRM_AFTER).await;
            }
            let adapters = self.adapters().await;
            let current = self.server_info();
            let preferred = self.settings().adapter;
            let fits = current.status == ServerStatus::Running
                && current
                    .adapter
                    .as_ref()
                    .is_some_and(|a| network::still_fits(a, &adapters, preferred.as_deref()));
            if fits {
                if current.adapters != adapters {
                    let info = ServerInfo {
                        adapters,
                        ..current
                    };
                    *self.server.lock() = info.clone();
                    self.emit(Audience::Desktop, Event::Server { server: info });
                }
                return;
            }
            // While Windows is still changing things, a working adapter can be
            // missing from one reading. Only a repeated absence counts.
        }
        self.restart_server().await;
    }

    fn keep_house(self: &Arc<Self>) {
        let engine = self.clone();
        self.spawn(async move {
            loop {
                // Also right after the start: the computer may have been off for long.
                engine.renew_certificate(false).await;
                let server = engine.server_info();
                if let (Some(false), Some(adapter)) = (server.name_found, server.adapter) {
                    engine.announce_address(adapter.ip); // The internet may be back.
                }
                tokio::time::sleep(HOUSEKEEPING).await;
                for device in engine.sessions.idle() {
                    engine.disconnect(&device);
                }
                engine.history.expire(engine.settings().history_days);
                let engine = engine.clone();
                let _ = tokio::task::spawn_blocking(move || engine.history.flush()).await;
            }
        });
    }

    /// Finds the session for a request.
    pub(crate) fn session(&self, token: &str) -> Result<Arc<Session>> {
        self.sessions.find(token).ok_or(Error::Unauthorized)
    }

    /// Ends all sessions, stops the service and removes partial files.
    pub async fn stop(self: &Arc<Self>) {
        for device in self.sessions.devices() {
            self.sessions.remove(&device.id);
            self.drop_device_transfers(&device.id);
        }
        self.links.clear();
        self.links.clear_requests();
        if let Some(running) = self.running.lock().await.take() {
            running.stop.cancel();
            let _ = running.task.await;
        }
        // Writers let go of their files as soon as their request is gone.
        tokio::time::sleep(Duration::from_millis(100)).await;
        let engine = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            engine.history.flush();
            engine.photo_keys.flush();
            temp::clean(&engine.download_dir(), &[]);
        })
        .await;
        self.shutdown.cancel();
    }
}
