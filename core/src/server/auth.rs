use crate::{Engine, Error, pairing::Session};
use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, Method, header, request::Parts},
};
use std::{ops::Deref, sync::Arc};

pub const SESSION_COOKIE: &str = "glide_session";
pub const DEVICE_COOKIE: &str = "glide_device";
pub const CSRF_HEADER: &str = "x-glide-csrf";

/// A request from a paired device. Routes that take this parameter cannot be
/// reached without a valid session.
pub struct Authed(pub Arc<Session>);

impl Deref for Authed {
    type Target = Session;

    fn deref(&self) -> &Session {
        &self.0
    }
}

impl FromRequestParts<Arc<Engine>> for Authed {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, engine: &Arc<Engine>) -> Result<Self, Error> {
        let token = cookie(&parts.headers, SESSION_COOKIE).ok_or(Error::Unauthorized)?;
        let session = engine.session(token)?;
        if !matches!(parts.method, Method::GET | Method::HEAD) {
            let sent = parts.headers.get(CSRF_HEADER).and_then(|v| v.to_str().ok());
            if !sent.is_some_and(|value| session.csrf_matches(value)) {
                return Err(Error::Forbidden);
            }
        }
        Ok(Authed(session))
    }
}

pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}
