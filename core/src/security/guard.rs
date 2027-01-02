//! Checks that run before any route, and headers on every response.

use crate::{Engine, Error};
use axum::{
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::{
    net::SocketAddr,
    sync::{Arc, atomic::Ordering},
};

/// The one address this service answers to.
#[derive(Clone)]
pub struct Site {
    /// For example `http://192.168.1.20:47800`.
    pub origin: String,
    /// The origin without scheme, as it appears in `Host`.
    pub host: String,
    pub encrypted: bool,
}

#[derive(Clone)]
pub struct GuardState {
    pub engine: Arc<Engine>,
    pub site: Site,
}

pub async fn guard(
    State(state): State<GuardState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let local = state
        .engine
        .server_info()
        .adapter
        .is_some_and(|a| a.ip == peer.ip());
    if !local {
        state.engine.remote_requests.fetch_add(1, Ordering::Relaxed);
    }
    let mut response = match check(
        request.method(),
        request.uri().path(),
        request.headers(),
        &state.site,
    ) {
        Ok(()) => next.run(request).await,
        Err(error) => error.into_response(),
    };
    secure(response.headers_mut(), &state.site);
    response
}

fn check(method: &Method, path: &str, headers: &HeaderMap, site: &Site) -> Result<(), Error> {
    // A hostile website can point its own name at this address. Its requests
    // then carry that name, and stop here (DNS rebinding).
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = hosts.next().and_then(|h| h.to_str().ok());
    if hosts.next().is_some() || !host.is_some_and(|h| h.eq_ignore_ascii_case(&site.host)) {
        return Err(Error::Forbidden);
    }
    let origin = headers
        .get(header::ORIGIN)
        .map(|o| o.to_str().unwrap_or(""));
    let changes = !matches!(*method, Method::GET | Method::HEAD);
    let socket = headers.contains_key(header::UPGRADE);
    match origin {
        Some(origin) if origin.eq_ignore_ascii_case(&site.origin) => Ok(()),
        None if !changes && !socket => Ok(()),
        // The Shortcuts app sends no origin. Browsers always do for changes, and
        // the secret in this address is not something a website can know.
        None if path.starts_with("/api/photos/") && !socket => Ok(()),
        _ => Err(Error::Forbidden),
    }
}

fn secure(headers: &mut HeaderMap, site: &Site) {
    let socket = site.origin.replacen("http", "ws", 1);
    // Only Glide's own files. No inline code, no plugins, no other servers.
    let policy = format!(
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' blob: data:; \
         media-src 'self' blob:; connect-src 'self' {socket}; worker-src 'self'; \
         manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    let fixed = [
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-resource-policy", "same-origin"),
        (
            "permissions-policy",
            "geolocation=(), microphone=(), usb=(), payment=()",
        ),
    ];
    for (name, value) in fixed {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    if let Ok(value) = HeaderValue::from_str(&policy) {
        headers
            .entry(header::CONTENT_SECURITY_POLICY)
            .or_insert(value);
    }
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(method: Method, headers: &[(&str, &str)]) -> bool {
        run_at("/api/texts", method, headers)
    }

    fn run_at(path: &str, method: Method, headers: &[(&str, &str)]) -> bool {
        let site = Site {
            origin: "http://192.168.1.2:47800".into(),
            host: "192.168.1.2:47800".into(),
            encrypted: false,
        };
        let mut map = HeaderMap::new();
        for (name, value) in headers {
            map.append(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        check(&method, path, &map, &site).is_ok()
    }

    #[test]
    fn host_must_be_exact() {
        assert!(run(Method::GET, &[("host", "192.168.1.2:47800")]));
        for host in [
            "evil.test:47800",
            "192.168.1.2",
            "localhost:47800",
            "192.168.1.2:47800.evil.test",
        ] {
            assert!(!run(Method::GET, &[("host", host)]), "{host}");
        }
        assert!(!run(Method::GET, &[]));
        assert!(!run(
            Method::GET,
            &[("host", "192.168.1.2:47800"), ("host", "evil.test")]
        ));
    }

    #[test]
    fn changes_and_sockets_need_our_origin() {
        let host = ("host", "192.168.1.2:47800");
        let ours = ("origin", "http://192.168.1.2:47800");
        assert!(run(Method::POST, &[host, ours]));
        assert!(!run(Method::POST, &[host]));
        assert!(!run(Method::POST, &[host, ("origin", "null")]));
        assert!(!run(Method::GET, &[host, ("origin", "http://evil.test")]));
        assert!(!run(Method::GET, &[host, ("upgrade", "websocket")]));
        assert!(run(Method::GET, &[host, ours, ("upgrade", "websocket")]));
    }

    #[test]
    fn shortcuts_need_no_origin_but_websites_stay_out() {
        let host = ("host", "192.168.1.2:47800");
        let path = "/api/photos/key";
        assert!(run_at(path, Method::POST, &[host]));
        assert!(!run_at(
            path,
            Method::POST,
            &[host, ("origin", "http://evil.test")]
        ));
        assert!(!run_at(path, Method::POST, &[("host", "evil.test")]));
    }
}
