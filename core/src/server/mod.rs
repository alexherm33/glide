//! The local web server: connections, limits and encryption.

mod assets;
mod auth;
mod files;
mod line;
mod photos;
mod routes;
mod ws;

use crate::{
    Engine, Error, Result,
    certificate::Slot,
    security::guard::{GuardState, Site, guard},
    settings::Tls,
};
use axum::{Router, extract::ConnectInfo, middleware};
use hyper::server::conn::http1;
use hyper_util::{
    rt::{TokioIo, TokioTimer},
    service::TowerToHyperService,
};
use line::{Cut, Line};
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    task::JoinSet,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{
        self,
        pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
        server::WantsServerCert,
    },
};
use tokio_util::sync::CancellationToken;

/// Tried in order, so a phone's bookmark usually keeps working.
const PORTS: std::ops::Range<u16> = 47800..47810;
const MAX_CONNECTIONS: usize = 256;
const MAX_PER_ADDRESS: usize = 48;

pub struct Bound {
    listener: TcpListener,
    tls: Option<TlsAcceptor>,
    pub port: u16,
    pub origin: String,
    host: String,
}

impl Bound {
    pub fn encrypted(&self) -> bool {
        self.tls.is_some()
    }
}

/// The name in the address, and the proof that this computer may use it.
pub struct Identity {
    name: String,
    acceptor: TlsAcceptor,
}

impl Identity {
    /// A certificate that the user looks after.
    pub fn own(tls: &Tls) -> Result<Self> {
        Ok(Self {
            name: tls.hostname.clone(),
            acceptor: load_tls(tls)?,
        })
    }

    /// A certificate that Glide may replace while the service runs.
    pub fn automatic(name: String, slot: Arc<Slot>) -> Result<Self> {
        let config = server_config()?.with_cert_resolver(slot);
        Ok(Self {
            name,
            acceptor: TlsAcceptor::from(Arc::new(config)),
        })
    }
}

/// Listens on one address only, never on all interfaces.
pub async fn bind(
    ip: IpAddr,
    custom: Option<u16>,
    previous: u16,
    identity: Option<Identity>,
) -> Result<Bound> {
    let candidates: Vec<u16> = match custom {
        Some(port) => vec![port],
        None => Some(previous)
            .filter(|p| *p != 0)
            .into_iter()
            .chain(PORTS)
            .chain([0])
            .collect(),
    };
    let mut listener = None;
    for port in candidates {
        match TcpListener::bind((ip, port)).await {
            Ok(bound) => {
                listener = Some(bound);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AddrNotAvailable => {
                return Err(Error::NoNetwork);
            }
            Err(_) => continue,
        }
    }
    let listener = listener.ok_or(Error::PortInUse)?;
    let port = listener.local_addr()?.port();
    let (scheme, name) = match &identity {
        Some(identity) => ("https", identity.name.clone()),
        None => ("http", SocketAddr::new(ip, 0).ip().to_string()),
    };
    let name = if ip.is_ipv6() && identity.is_none() {
        format!("[{name}]")
    } else {
        name
    };
    // Browsers leave out the default port.
    let default = if identity.is_some() { 443 } else { 80 };
    let host = if port == default {
        name
    } else {
        format!("{name}:{port}")
    };
    Ok(Bound {
        listener,
        tls: identity.map(|i| i.acceptor),
        port,
        origin: format!("{scheme}://{host}"),
        host,
    })
}

fn load_tls(tls: &Tls) -> Result<TlsAcceptor> {
    let certificates = CertificateDer::pem_file_iter(&tls.certificate)
        .and_then(|items| items.collect::<std::result::Result<Vec<_>, _>>())
        .map_err(|_| Error::Certificate)?;
    let key = PrivateKeyDer::from_pem_file(&tls.private_key).map_err(|_| Error::Certificate)?;
    let valid_name = !tls.hostname.is_empty()
        && tls
            .hostname
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    if certificates.is_empty() || !valid_name {
        return Err(Error::Certificate);
    }
    let config = server_config()?
        .with_single_cert(certificates, key)
        .map_err(|_| Error::Certificate)?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

fn server_config() -> Result<rustls::ConfigBuilder<rustls::ServerConfig, WantsServerCert>> {
    // Deprecated for lacking post-quantum key exchange. The alternative needs
    // extra build tools, and a local network is not recorded for later.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| Error::Certificate)?
        .with_no_client_auth())
}

#[derive(Default)]
struct PerAddress(Mutex<HashMap<IpAddr, usize>>);

struct AddressSlot(Arc<PerAddress>, IpAddr);

impl PerAddress {
    fn enter(self: &Arc<Self>, ip: IpAddr) -> Option<AddressSlot> {
        let mut counts = self.0.lock();
        let count = counts.entry(ip).or_default();
        (*count < MAX_PER_ADDRESS).then(|| {
            *count += 1;
            AddressSlot(self.clone(), ip)
        })
    }
}

impl Drop for AddressSlot {
    fn drop(&mut self) {
        let mut counts = self.0.0.lock();
        if let Some(count) = counts.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                counts.remove(&self.1);
            }
        }
    }
}

pub async fn run(engine: Arc<Engine>, bound: Bound, stop: CancellationToken) {
    let site = Site {
        origin: bound.origin.clone(),
        host: bound.host.clone(),
        encrypted: bound.encrypted(),
    };
    let app = routes::router(engine.clone(), site.clone()).layer(middleware::from_fn_with_state(
        GuardState { engine, site },
        guard,
    ));
    let total = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let addresses = Arc::new(PerAddress::default());
    let mut connections = JoinSet::new();
    loop {
        let (socket, peer) = tokio::select! {
            _ = stop.cancelled() => break,
            Some(_) = connections.join_next(), if !connections.is_empty() => continue,
            accepted = bound.listener.accept() => match accepted {
                Ok(connection) => connection,
                Err(_) => {
                    // Out of handles, or the adapter went away.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
        };
        let (Ok(slot), Some(address)) = (
            total.clone().try_acquire_owned(),
            addresses.enter(peer.ip()),
        ) else {
            continue; // Closes the connection.
        };
        let (app, tls, stop) = (app.clone(), bound.tls.clone(), stop.clone());
        connections.spawn(async move {
            let _slots = (slot, address);
            let _ = socket.set_nodelay(true);
            accept(socket, peer, app, tls, stop).await;
        });
    }
    drop(bound.listener);
    connections.shutdown().await;
}

async fn accept(
    socket: TcpStream,
    peer: SocketAddr,
    app: Router,
    tls: Option<TlsAcceptor>,
    stop: CancellationToken,
) {
    let (line, cut) = Line::new(socket);
    match tls {
        None => serve(line, cut, peer, app, stop).await,
        Some(tls) => {
            let handshake = tokio::time::timeout(Duration::from_secs(10), tls.accept(line));
            if let Ok(Ok(stream)) = handshake.await {
                serve(stream, cut, peer, app, stop).await;
            }
        }
    }
}

async fn serve<S>(stream: S, cut: Cut, peer: SocketAddr, app: Router, stop: CancellationToken)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let service = TowerToHyperService::new(app.layer(axum::Extension(ConnectInfo(peer))));
    let mut connection = http1::Builder::new()
        .timer(TokioTimer::new())
        // Slow or silent clients cannot hold a connection open.
        .header_read_timeout(Duration::from_secs(30))
        .max_headers(64)
        .serve_connection(TokioIo::new(stream), service)
        .with_upgrades();
    tokio::select! {
        _ = stop.cancelled() => {}
        result = &mut connection => {
            // Our own stream ended early: the transfer was cancelled, the device
            // was disconnected or the file could not be read.
            if result.is_err_and(|e| e.is_user()) {
                cut.cut();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio_rustls::{TlsConnector, rustls::RootCertStore};

    /// The whole path of an encrypted request, in memory: virus scanners may
    /// replace certificates on real connections, even within one computer.
    #[allow(deprecated)]
    #[tokio::test]
    async fn https_needs_the_right_certificate_and_name() {
        let dir = tempfile::tempdir().unwrap();
        let made = rcgen::generate_simple_self_signed(["glide.test".to_string()]).unwrap();
        let tls = Tls {
            enabled: true,
            automatic: false,
            hostname: "glide.test".into(),
            certificate: dir.path().join("cert.pem"),
            private_key: dir.path().join("key.pem"),
        };
        std::fs::write(&tls.certificate, made.cert.pem()).unwrap();
        std::fs::write(&tls.private_key, made.signing_key.serialize_pem()).unwrap();
        let acceptor = load_tls(&tls).unwrap();

        let request = async |name: &'static str, trusted: bool| -> std::io::Result<String> {
            let (near, far) = tokio::io::duplex(64 * 1024);
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(stream) = acceptor.accept(far).await else {
                    return;
                };
                let app = Router::new().route("/", axum::routing::get(|| async { "hello" }));
                let peer = SocketAddr::from(([127, 0, 0, 1], 1));
                serve(stream, Cut::default(), peer, app, CancellationToken::new()).await;
            });
            let mut roots = RootCertStore::empty();
            if trusted {
                roots.add(made.cert.der().clone()).unwrap();
            }
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_root_certificates(roots)
                .with_no_client_auth();
            let mut stream = TlsConnector::from(Arc::new(config))
                .connect(name.try_into().unwrap(), near)
                .await?;
            stream
                .write_all(b"GET / HTTP/1.1\r\nHost: glide.test\r\nConnection: close\r\n\r\n")
                .await?;
            let mut reply = Vec::new();
            let _ = stream.read_to_end(&mut reply).await;
            Ok(String::from_utf8_lossy(&reply).into_owned())
        };
        assert!(
            request("glide.test", true)
                .await
                .unwrap()
                .ends_with("hello")
        );
        assert!(request("glide.test", false).await.is_err(), "not trusted");
        assert!(request("other.test", true).await.is_err(), "wrong name");
    }
}
