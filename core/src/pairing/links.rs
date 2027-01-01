use super::{Credentials, DeviceIcon};
use crate::{
    Error, Result,
    util::{Hash, hash_secret, now_ms, random_bytes, random_code, random_id, random_token},
};
use parking_lot::Mutex;
use qrcode::{Color, EcLevel, QrCode};
use serde::Serialize;
use std::{collections::HashMap, time::Duration};
use subtle::ConstantTimeEq;
use tokio::sync::watch;

pub const REQUEST_LIFETIME: Duration = Duration::from_secs(120);
const MAX_REQUESTS: usize = 5;
/// The typed code is much shorter than the scanned token, so guessing has to
/// stop early. The scanned token keeps working.
const MAX_WRONG_CODES: u32 = 20;
const CODE_LENGTH: usize = 8;
/// No I, L, O or U, which are easily misread.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Clone, Debug, Serialize)]
pub struct Qr {
    pub size: usize,
    /// Row by row, `1` for a dark module.
    pub modules: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInfo {
    pub url: String,
    /// For devices without a camera: typed in after opening the address.
    pub code: String,
    pub expires_at: u64,
    pub qr: Qr,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairRequest {
    pub id: String,
    /// Shown on both screens so the user can compare them.
    pub code: String,
    pub name: String,
    pub platform: String,
    pub icon: DeviceIcon,
    pub expires_at: u64,
}

#[derive(Clone, Debug)]
pub enum Decision {
    Waiting,
    Denied,
    Approved(Credentials),
}

pub enum PollResult {
    Waiting,
    Denied,
    Approved(Credentials),
}

struct Current {
    token_hash: Hash,
    wrong_codes: u32,
    info: PairingInfo,
}

struct Pending {
    request: PairRequest,
    secret_hash: Hash,
    decision: watch::Sender<Decision>,
}

#[derive(Default)]
pub struct Links {
    current: Mutex<Option<Current>>,
    requests: Mutex<HashMap<String, Pending>>,
}

impl Links {
    pub fn create(&self, address: &str, lifetime: Duration) -> PairingInfo {
        let token = random_token();
        // The fragment stays in the browser: it is never part of a request.
        let url = format!("{address}/#{token}");
        let info = PairingInfo {
            qr: qr(&url),
            url,
            code: typed_code(),
            expires_at: now_ms() + lifetime.as_millis() as u64,
        };
        *self.current.lock() = Some(Current {
            token_hash: hash_secret(&token),
            wrong_codes: 0,
            info: info.clone(),
        });
        info
    }

    pub fn current(&self) -> Option<PairingInfo> {
        let current = self.current.lock();
        current
            .as_ref()
            .map(|c| c.info.clone())
            .filter(|i| i.expires_at > now_ms())
    }

    pub fn clear(&self) {
        *self.current.lock() = None;
    }

    /// Exchanges the single-use token for a pending request.
    pub fn claim(
        &self,
        token: &str,
        name: String,
        platform: String,
        icon: DeviceIcon,
    ) -> Result<(PairRequest, String)> {
        let mut requests = self.requests.lock();
        let waiting = requests
            .values()
            .filter(|p| matches!(*p.decision.borrow(), Decision::Waiting))
            .count();
        if waiting >= MAX_REQUESTS {
            return Err(Error::RateLimited);
        }
        {
            let mut current = self.current.lock();
            let valid = current.as_mut().is_some_and(|c| c.accepts(token));
            if !valid {
                return Err(Error::PairingInvalid);
            }
            *current = None;
        }
        let secret = random_token();
        let request = PairRequest {
            id: random_id(),
            code: random_code(),
            name,
            platform,
            icon,
            expires_at: now_ms() + REQUEST_LIFETIME.as_millis() as u64,
        };
        requests.insert(
            request.id.clone(),
            Pending {
                request: request.clone(),
                secret_hash: hash_secret(&secret),
                decision: watch::channel(Decision::Waiting).0,
            },
        );
        Ok((request, secret))
    }

    /// Requests the desktop has not answered yet.
    pub fn requests(&self) -> Vec<PairRequest> {
        let requests = self.requests.lock();
        requests
            .values()
            .filter(|p| matches!(*p.decision.borrow(), Decision::Waiting))
            .map(|p| p.request.clone())
            .collect()
    }

    pub fn pending(&self, id: &str) -> Option<PairRequest> {
        self.requests().into_iter().find(|r| r.id == id)
    }

    pub fn decide(&self, id: &str, decision: Decision) -> Result<()> {
        let requests = self.requests.lock();
        let pending = requests.get(id).ok_or(Error::NotFound)?;
        pending.decision.send_replace(decision);
        Ok(())
    }

    /// Returns whether the request was still unanswered.
    pub fn remove_request(&self, id: &str) -> bool {
        self.requests
            .lock()
            .remove(id)
            .is_some_and(|p| matches!(*p.decision.borrow(), Decision::Waiting))
    }

    pub fn clear_requests(&self) {
        self.requests.lock().clear();
    }

    /// Waits for an answer. The caller must know the secret from `claim`.
    pub async fn poll(&self, id: &str, secret: &str, wait: Duration) -> Result<PollResult> {
        let mut decision = {
            let requests = self.requests.lock();
            let pending = requests.get(id).ok_or(Error::NotFound)?;
            if !bool::from(pending.secret_hash.ct_eq(&hash_secret(secret))) {
                return Err(Error::NotFound);
            }
            pending.decision.subscribe()
        };
        let answered = decision.wait_for(|d| !matches!(d, Decision::Waiting));
        match tokio::time::timeout(wait, answered).await {
            Err(_) => Ok(PollResult::Waiting),
            Ok(Err(_)) => Err(Error::NotFound),
            Ok(Ok(value)) => Ok(match &*value {
                Decision::Approved(c) => PollResult::Approved(c.clone()),
                _ => PollResult::Denied,
            }),
        }
    }
}

impl Current {
    fn accepts(&mut self, entered: &str) -> bool {
        if self.info.expires_at <= now_ms() {
            return false;
        }
        if self.token_hash.ct_eq(&hash_secret(entered)).into() {
            return true;
        }
        let code = normalise_code(entered);
        if code.len() != CODE_LENGTH || self.wrong_codes >= MAX_WRONG_CODES {
            return false;
        }
        let matches = code.as_bytes().ct_eq(self.info.code.as_bytes()).into();
        if !matches {
            self.wrong_codes += 1;
        }
        matches
    }
}

/// 40 random bits. Every symbol is equally likely: 256 is a multiple of 32.
fn typed_code() -> String {
    random_bytes::<CODE_LENGTH>()
        .iter()
        .map(|b| char::from(ALPHABET[usize::from(b % 32)]))
        .collect()
}

/// Accepts lower case, separators and the letters people confuse.
fn normalise_code(entered: &str) -> String {
    entered
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(CODE_LENGTH + 1)
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect()
}

fn qr(text: &str) -> Qr {
    let code = QrCode::with_error_correction_level(text, EcLevel::M)
        .expect("a pairing link always fits in a QR code");
    Qr {
        size: code.width(),
        modules: code
            .to_colors()
            .iter()
            .map(|c| if *c == Color::Dark { '1' } else { '0' })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn token(info: &PairingInfo) -> String {
        info.url.split_once('#').unwrap().1.into()
    }

    fn claim(links: &Links, token: &str) -> Result<(PairRequest, String)> {
        links.claim(token, "iPhone".into(), "iPhone".into(), DeviceIcon::Phone)
    }

    #[test]
    fn a_link_works_once() {
        let links = Links::default();
        let token = token(&links.create("http://10.0.0.2:1", MINUTE));
        assert!(claim(&links, "guess").is_err());
        assert!(claim(&links, &token).is_ok());
        assert!(matches!(claim(&links, &token), Err(Error::PairingInvalid)));
    }

    #[test]
    fn a_typed_code_works_until_someone_guesses() {
        let links = Links::default();
        let info = links.create("http://10.0.0.2:1", MINUTE);
        let typed = format!("{}-{}", info.code[..4].to_lowercase(), &info.code[4..]);
        assert!(claim(&links, &typed).is_ok());
        assert!(claim(&links, &typed).is_err());

        let info = links.create("http://10.0.0.2:1", MINUTE);
        let wrong = if info.code == "00000000" {
            "11111111"
        } else {
            "00000000"
        };
        for _ in 0..MAX_WRONG_CODES {
            assert!(claim(&links, wrong).is_err());
        }
        assert!(claim(&links, &info.code).is_err());
        assert!(claim(&links, &token(&info)).is_ok());
    }

    #[test]
    fn expired_and_replaced_links_fail() {
        let links = Links::default();
        let expired = token(&links.create("http://10.0.0.2:1", Duration::ZERO));
        assert!(links.current().is_none());
        assert!(claim(&links, &expired).is_err());
        let old = token(&links.create("http://10.0.0.2:1", MINUTE));
        let new = token(&links.create("http://10.0.0.2:1", MINUTE));
        assert!(claim(&links, &old).is_err());
        assert!(claim(&links, &new).is_ok());
    }

    #[tokio::test]
    async fn only_the_requesting_device_gets_the_answer() {
        let links = Links::default();
        let token = token(&links.create("http://10.0.0.2:1", MINUTE));
        let (request, secret) = claim(&links, &token).unwrap();
        let short = Duration::from_millis(10);
        assert!(links.poll(&request.id, "wrong", short).await.is_err());
        assert!(matches!(
            links.poll(&request.id, &secret, short).await,
            Ok(PollResult::Waiting)
        ));
        links.decide(&request.id, Decision::Denied).unwrap();
        assert!(links.pending(&request.id).is_none());
        assert!(matches!(
            links.poll(&request.id, &secret, short).await,
            Ok(PollResult::Denied)
        ));
    }

    #[test]
    fn waiting_requests_are_limited() {
        let links = Links::default();
        for _ in 0..MAX_REQUESTS {
            let token = token(&links.create("http://10.0.0.2:1", MINUTE));
            claim(&links, &token).unwrap();
        }
        let token = token(&links.create("http://10.0.0.2:1", MINUTE));
        assert!(matches!(claim(&links, &token), Err(Error::RateLimited)));
    }
}
