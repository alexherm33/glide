//! Optional HTTPS with a certificate that Glide requests and renews itself.
//!
//! The user owns a free name such as `anna.duckdns.org`. Glide points it at
//! this computer's local address and proves to Let's Encrypt, through a DNS
//! record, that the name is theirs. Files never pass through either service.

mod acme;
mod duckdns;
mod vault;

use crate::{
    Audience, Engine, Error, Event, Result,
    network::ServerStatus,
    util::{now_ms, read_json, write_json},
};
use duckdns::DuckDns;
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::{
    fmt,
    net::IpAddr,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex as AsyncMutex;
use tokio_rustls::rustls::{
    self,
    crypto::ring::sign::any_supported_type,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    server::{ClientHello, ResolvesServerCert},
    sign::CertifiedKey,
};

const DOMAIN: &str = ".duckdns.org";
const RENEWAL_PAUSE: Duration = Duration::from_secs(6 * 3600);
/// Changes of a name take up to a minute to reach everyone.
const NAME_CHECKS: u32 = 7;
const NAME_PAUSE: Duration = Duration::from_secs(15);

/// The outside services. Replaceable, so that tests need no real account.
#[derive(Clone)]
pub struct Services {
    pub directory: String,
    pub duckdns: String,
    /// How long a new DNS record gets before it is checked.
    pub propagation: Duration,
    pub client: fn() -> Option<reqwest::Client>,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            directory: "https://acme-v02.api.letsencrypt.org/directory".into(),
            duckdns: "https://www.duckdns.org/update".into(),
            propagation: Duration::from_secs(25),
            client: || {
                // The certificate store of Windows, so that company networks
                // and virus scanners that inspect traffic keep working.
                reqwest::Client::builder()
                    .https_only(true)
                    .user_agent("Glide")
                    .timeout(Duration::from_secs(30))
                    .build()
                    .ok()
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Name,
    Proof,
    Issue,
}

/// What the interface may know. Never contains a key.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CertificateInfo {
    pub name: String,
    pub expires_at: u64,
    /// Why the last renewal failed.
    pub problem: Option<&'static str>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Stored {
    name: String,
    issued_at: u64,
    expires_at: u64,
    chain: String,
    /// [`Secrets`], encrypted by Windows for this user account.
    secrets: String,
}

#[derive(Clone, Serialize, Deserialize)]
struct Secrets {
    token: String,
    key: String,
    account: serde_json::Value,
}

/// Hands out the newest certificate, so a renewal interrupts nobody.
#[derive(Default)]
pub struct Slot(RwLock<Option<Arc<CertifiedKey>>>);

impl fmt::Debug for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Slot")
    }
}

impl ResolvesServerCert for Slot {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.read().clone()
    }
}

pub struct Certificates {
    path: PathBuf,
    services: Services,
    stored: Mutex<Option<Stored>>,
    slot: Arc<Slot>,
    /// One request at a time.
    working: AsyncMutex<()>,
    last_attempt: Mutex<Option<Instant>>,
    problem: Mutex<Option<&'static str>>,
    /// Kept after a failure: new accounts are limited.
    account: Mutex<Option<serde_json::Value>>,
}

impl Certificates {
    pub fn load(path: PathBuf, services: Services) -> Self {
        let stored = Some(read_json::<Stored>(&path)).filter(|s| !s.name.is_empty());
        Self {
            path,
            services,
            stored: Mutex::new(stored),
            slot: Arc::default(),
            working: AsyncMutex::default(),
            last_attempt: Mutex::default(),
            problem: Mutex::default(),
            account: Mutex::default(),
        }
    }

    pub fn info(&self) -> Option<CertificateInfo> {
        self.stored.lock().as_ref().map(|s| CertificateInfo {
            name: s.name.clone(),
            expires_at: s.expires_at,
            problem: *self.problem.lock(),
        })
    }

    /// The name and certificate to serve, if they can be used right now.
    pub fn identity(&self) -> Result<(String, Arc<Slot>)> {
        let stored = self.stored.lock().clone().ok_or(Error::NoCertificate)?;
        if stored.expires_at <= now_ms() {
            return Err(Error::CertificateExpired);
        }
        let secrets = stored.secrets()?;
        *self.slot.0.write() = Some(certified(&stored.chain, &secrets.key)?);
        Ok((stored.name, self.slot.clone()))
    }

    fn save(&self, stored: Stored) -> Result<()> {
        write_json(&self.path, &stored)?;
        *self.stored.lock() = Some(stored);
        *self.problem.lock() = None;
        Ok(())
    }

    fn duckdns(&self, name: &str, token: &str) -> Result<DuckDns> {
        let client = (self.services.client)().ok_or(Error::NoInternet)?;
        Ok(DuckDns::new(client, &self.services.duckdns, name, token))
    }

    /// Requests a certificate and stores it.
    async fn obtain(
        &self,
        name: &str,
        token: &str,
        account: Option<serde_json::Value>,
        address: IpAddr,
        step: impl Fn(Step),
    ) -> Result<()> {
        step(Step::Name);
        let dns = self.duckdns(name, token)?;
        dns.set_address(address).await?;
        let client = (self.services.client)().ok_or(Error::NoInternet)?;
        let account = account.or_else(|| self.account.lock().clone());
        let (account, credentials) =
            acme::account(client, &self.services.directory, account).await?;
        *self.account.lock() = Some(credentials.clone());

        let wait = self.services.propagation;
        let mut issued = acme::obtain(&account, name, &dns, wait, &step).await;
        if matches!(issued, Err(Error::CertificateRefused)) {
            // Most often the new record had not arrived everywhere yet.
            issued = acme::obtain(&account, name, &dns, wait * 3, &step).await;
        }
        let issued = issued?;
        certified(&issued.chain, &issued.key)?;
        let (issued_at, expires_at) = validity(&issued.chain)?;
        let secrets = Secrets {
            token: token.into(),
            key: issued.key,
            account: credentials,
        };
        self.save(Stored {
            name: name.into(),
            issued_at,
            expires_at,
            chain: issued.chain,
            secrets: vault::seal(&serde_json::to_vec(&secrets).map_err(std::io::Error::from)?)?,
        })
    }

    fn due(&self) -> Option<Stored> {
        let stored = self.stored.lock().clone()?;
        // Without internet nobody was bothered, so the next round may try again.
        let pause = match *self.problem.lock() {
            Some("no-internet") => Duration::ZERO,
            _ => RENEWAL_PAUSE,
        };
        let waited = self
            .last_attempt
            .lock()
            .is_none_or(|at| at.elapsed() >= pause);
        let lifetime = stored.expires_at.saturating_sub(stored.issued_at);
        let left = stored.expires_at.saturating_sub(now_ms());
        (waited && left < lifetime / 3).then_some(stored)
    }
}

impl Stored {
    fn secrets(&self) -> Result<Secrets> {
        // Another Windows user or computer cannot open them, which is the point.
        serde_json::from_slice(&vault::open(&self.secrets)?).map_err(|_| Error::NoCertificate)
    }
}

fn certified(chain: &str, key: &str) -> Result<Arc<CertifiedKey>> {
    let chain = CertificateDer::pem_slice_iter(chain.as_bytes())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| Error::Certificate)?;
    let key = PrivateKeyDer::from_pem_slice(key.as_bytes()).map_err(|_| Error::Certificate)?;
    let key = any_supported_type(&key).map_err(|_| Error::Certificate)?;
    let certified = CertifiedKey::new(chain, key);
    match certified.keys_match() {
        Ok(()) | Err(rustls::Error::InconsistentKeys(rustls::InconsistentKeys::Unknown)) => {
            Ok(Arc::new(certified))
        }
        Err(_) => Err(Error::Certificate),
    }
}

/// Start and end of the first certificate, in milliseconds.
fn validity(chain: &str) -> Result<(u64, u64)> {
    let first = CertificateDer::from_pem_slice(chain.as_bytes()).map_err(|_| Error::Certificate)?;
    let (_, parsed) =
        x509_parser::parse_x509_certificate(&first).map_err(|_| Error::Certificate)?;
    let ms = |time: x509_parser::time::ASN1Time| {
        u64::try_from(time.timestamp())
            .map(|s| s * 1000)
            .map_err(|_| Error::Certificate)
    };
    Ok((
        ms(parsed.validity().not_before)?,
        ms(parsed.validity().not_after)?,
    ))
}

/// Accepts `anna` and `anna.duckdns.org`.
fn full_name(input: &str) -> Result<String> {
    let lower = input.trim().to_ascii_lowercase();
    let label = lower.strip_suffix(DOMAIN).unwrap_or(&lower);
    let valid = (1..=63).contains(&label.len())
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    valid
        .then(|| format!("{label}{DOMAIN}"))
        .ok_or(Error::NameRefused)
}

impl Engine {
    /// Gets a certificate and turns encryption on. Changes nothing on failure.
    pub async fn setup_certificate(self: &Arc<Self>, name: &str, token: &str) -> Result<()> {
        let name = full_name(name)?;
        let token = token.trim();
        if token.is_empty()
            || token.len() > 64
            || !token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(Error::NameRefused);
        }
        let _one = self
            .certificates
            .working
            .try_lock()
            .map_err(|_| Error::Busy)?;
        let address = self.server_info().adapter.ok_or(Error::NoNetwork)?.ip;
        self.certificates
            .obtain(&name, token, None, address, |step| {
                self.emit(Audience::Desktop, Event::Certificate { step });
            })
            .await?;
        let mut settings = self.settings();
        let already = settings.tls.enabled && settings.tls.automatic;
        settings.tls.enabled = true;
        settings.tls.automatic = true;
        self.update_settings(settings).await?;
        if already {
            self.restart_server().await; // The name may be a different one.
        }
        Ok(())
    }

    /// Forgets the certificate and everything that belongs to it.
    pub async fn remove_certificate(self: &Arc<Self>) -> Result<()> {
        let _one = self.certificates.working.lock().await;
        let stored = self.certificates.stored.lock().take();
        *self.certificates.account.lock() = None;
        *self.certificates.problem.lock() = None;
        match std::fs::remove_file(&self.certificates.path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
        let mut settings = self.settings();
        if settings.tls.automatic {
            settings.tls.enabled = false;
            settings.tls.automatic = false;
        }
        self.update_settings(settings).await?;
        *self.certificates.slot.0.write() = None;
        if let Some(stored) = stored
            && let Ok(secrets) = stored.secrets()
            && let Ok(dns) = self.certificates.duckdns(&stored.name, &secrets.token)
        {
            // The local address has no business there any more.
            self.spawn(async move {
                let _ = dns.clear_address().await;
            });
        }
        Ok(())
    }

    /// Renews in the last third of the certificate's life.
    pub async fn renew_certificate(self: &Arc<Self>, force: bool) {
        let tls = self.settings().tls;
        if !(tls.enabled && tls.automatic) {
            return;
        }
        let stored = match force {
            true => self.certificates.stored.lock().clone(),
            false => self.certificates.due(),
        };
        let (Some(stored), Some(adapter)) = (stored, self.server_info().adapter) else {
            return;
        };
        let (Ok(secrets), Ok(_one)) = (stored.secrets(), self.certificates.working.try_lock())
        else {
            return;
        };
        *self.certificates.last_attempt.lock() = Some(Instant::now());
        let account = Some(secrets.account);
        let result = self
            .certificates
            .obtain(&stored.name, &secrets.token, account, adapter.ip, |_| {})
            .await;
        match result {
            Ok(()) if self.server_info().status == ServerStatus::Running => {
                // Loads the new certificate for the next connections.
                let _ = self.certificates.identity();
            }
            Ok(()) => self.restart_server().await,
            Err(error) => *self.certificates.problem.lock() = Some(error.code()),
        }
        self.emit(Audience::Desktop, Event::Config);
    }

    /// Points the name at this computer, and finds out whether it can be looked
    /// up here. Some routers refuse names that lead to a local address.
    pub(crate) fn announce_address(self: &Arc<Self>, address: IpAddr) {
        let Some(stored) = self.certificates.stored.lock().clone() else {
            return;
        };
        let engine = self.clone();
        self.spawn(async move {
            if let Ok(secrets) = stored.secrets()
                && let Ok(dns) = engine.certificates.duckdns(&stored.name, &secrets.token)
            {
                // Without internet the name may still be right from last time.
                let _ = dns.set_address(address).await;
            }
            for check in 0..NAME_CHECKS {
                if check > 0 {
                    tokio::time::sleep(NAME_PAUSE).await;
                }
                let found = points_to(&stored.name, address).await;
                if !engine.set_name_found(address, found) {
                    return; // The address changed; another task has taken over.
                }
                if found {
                    return;
                }
            }
        });
    }

    fn set_name_found(&self, address: IpAddr, found: bool) -> bool {
        let info = {
            let mut server = self.server.lock();
            let current = server.encrypted
                && server.status == ServerStatus::Running
                && server.adapter.as_ref().is_some_and(|a| a.ip == address);
            if !current {
                return false;
            }
            if server.name_found == Some(found) {
                return true;
            }
            server.name_found = Some(found);
            server.clone()
        };
        self.emit(Audience::Desktop, Event::Server { server: info });
        true
    }
}

async fn points_to(name: &str, address: IpAddr) -> bool {
    let lookup = tokio::net::lookup_host((name, 0));
    match tokio::time::timeout(Duration::from_secs(5), lookup).await {
        Ok(Ok(found)) => found.into_iter().any(|a| a.ip() == address),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_completed_and_checked() {
        for good in ["anna", " Anna.duckdns.org ", "ANNA"] {
            assert_eq!(full_name(good).unwrap(), "anna.duckdns.org");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "a.b",
            "a&token=x",
            "é",
            "a.example.com",
            "a/b",
        ] {
            assert!(full_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn renewal_starts_in_the_last_third() {
        let dir = tempfile::tempdir().unwrap();
        let day = 86_400_000;
        let due = |left: u64| {
            let all = Certificates::load(dir.path().join("none.json"), Services::default());
            *all.stored.lock() = Some(Stored {
                name: "a".into(),
                issued_at: now_ms() + left * day - 90 * day,
                expires_at: now_ms() + left * day,
                ..Default::default()
            });
            all.due().is_some()
        };
        assert!(!due(60));
        assert!(!due(31));
        assert!(due(29));
    }

    #[test]
    fn an_expired_or_missing_certificate_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let all = Certificates::load(dir.path().join("none.json"), Services::default());
        assert!(matches!(all.identity(), Err(Error::NoCertificate)));
        *all.stored.lock() = Some(Stored {
            name: "a".into(),
            expires_at: 1,
            ..Default::default()
        });
        assert!(matches!(all.identity(), Err(Error::CertificateExpired)));
    }
}
