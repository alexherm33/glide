//! Downloads and previews of files shared with the requesting device.

use super::auth::Authed;
use crate::{
    Engine, Error, Result, preview,
    transfers::{
        download::{ByteRange, parse_range},
        upload::blocking,
    },
};
use axum::{
    Json,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, HeaderName, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use std::sync::{Arc, LazyLock};
use tokio::sync::Semaphore;

type App = State<Arc<Engine>>;

static DECODERS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(2));

pub async fn download(
    State(engine): App,
    session: Authed,
    Path(id): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response> {
    let (transfer, _) = engine.offer(&session, &id)?;
    let disposition = disposition("attachment", &transfer.name);
    let fixed = [
        (header::CONTENT_TYPE, "application/octet-stream".to_string()),
        (header::CONTENT_DISPOSITION, disposition),
    ];
    respond(&engine, &session, &id, &method, &headers, fixed, true).await
}

/// Opens a file in the browser. Only types that cannot run code.
pub async fn view(
    State(engine): App,
    session: Authed,
    Path(id): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response> {
    let (transfer, _) = engine.offer(&session, &id)?;
    let mime = viewable(&transfer.name).ok_or(Error::Unsupported)?;
    let fixed = [
        (header::CONTENT_TYPE, mime),
        (
            header::CONTENT_DISPOSITION,
            disposition("inline", &transfer.name),
        ),
    ];
    respond(&engine, &session, &id, &method, &headers, fixed, false).await
}

async fn respond(
    engine: &Arc<Engine>,
    session: &Authed,
    id: &str,
    method: &Method,
    headers: &HeaderMap,
    fixed: [(HeaderName, String); 2],
    track: bool,
) -> Result<Response> {
    let (_, offer) = engine.offer(session, id)?;
    let size = offer.size();
    let etag = offer.etag();
    let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
    // A range only makes sense for the version the browser already has.
    let same_version = text(header::IF_RANGE).is_none_or(|v| v == etag);
    let range = match text(header::RANGE) {
        Some(range) if same_version => parse_range(Some(range), size)?,
        _ => None,
    };
    let part = range.unwrap_or(ByteRange {
        start: 0,
        end: size,
    });
    let mut response = Response::builder()
        .status(if range.is_some() {
            StatusCode::PARTIAL_CONTENT
        } else {
            StatusCode::OK
        })
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, etag)
        .header(header::CONTENT_LENGTH, part.end - part.start);
    if range.is_some() {
        let value = format!("bytes {}-{}/{size}", part.start, part.end - 1);
        response = response.header(header::CONTENT_RANGE, value);
    }
    for (name, value) in fixed {
        response = response.header(name, value);
    }
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from_stream(engine.stream_offer(session, id, part, track).await?)
    };
    response.body(body).map_err(|_| Error::Invalid("header"))
}

pub async fn thumbnail(
    State(engine): App,
    session: Authed,
    Path(id): Path<String>,
) -> Result<Response> {
    let (transfer, offer) = engine.offer(&session, &id)?;
    if !preview::supported(&transfer.name) {
        return Err(Error::Unsupported);
    }
    let _permit = DECODERS.acquire().await.map_err(|_| Error::Interrupted)?;
    let path = offer.path();
    let jpeg = blocking(move || preview::thumbnail(&path)).await?;
    let headers = [
        (header::CONTENT_TYPE, "image/jpeg"),
        (header::CACHE_CONTROL, "private, max-age=3600"),
    ];
    Ok((headers, jpeg).into_response())
}

#[derive(Deserialize)]
pub struct BundleBody {
    ids: Vec<String>,
}

pub async fn create_bundle(
    State(engine): App,
    session: Authed,
    Json(body): Json<BundleBody>,
) -> Result<Json<serde_json::Value>> {
    let id = engine.create_bundle(&session, body.ids)?;
    Ok(Json(serde_json::json!({ "id": id })))
}

pub async fn bundle(
    State(engine): App,
    session: Authed,
    Path(id): Path<String>,
    method: Method,
) -> Result<Response> {
    let date = chrono::Local::now().format("%Y-%m-%d %H.%M");
    let headers = [
        (header::CONTENT_TYPE, "application/zip".to_string()),
        (
            header::CONTENT_DISPOSITION,
            disposition("attachment", &format!("Glide {date}.zip")),
        ),
    ];
    if method == Method::HEAD {
        return Ok(headers.into_response());
    }
    let stream = engine.stream_bundle(&session, &id).await?;
    Ok((headers, Body::from_stream(stream)).into_response())
}

/// SVG, HTML and PDF are left out: a browser may run scripts inside them.
fn viewable(name: &str) -> Option<String> {
    let mime = mime_guess::from_path(name).first()?;
    let plain = mime.type_() == "text" && mime.subtype() == "plain";
    let media = matches!(mime.type_().as_str(), "image" | "video" | "audio")
        && !mime.essence_str().contains("svg")
        && !mime.essence_str().contains("xml");
    (plain || media).then(|| match plain {
        true => "text/plain; charset=utf-8".into(),
        false => mime.essence_str().into(),
    })
}

/// A plain fallback for old browsers and the real name for all others.
fn disposition(kind: &str, name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| match c {
            '"' | '\\' | '%' => '_',
            c if c.is_ascii_graphic() || c == ' ' => c,
            _ => '_',
        })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| match b {
            b if b.is_ascii_alphanumeric() || b"-._~".contains(&b) => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect();
    format!("{kind}; filename=\"{plain}\"; filename*=UTF-8''{encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_break_the_header() {
        let value = disposition("attachment", "a\"\r\nSet-Cookie: x=1;é.txt");
        assert!(!value.contains('\r') && !value.contains('\n'));
        assert_eq!(value.matches('"').count(), 2);
        assert!(value.ends_with("%C3%A9.txt"));
    }

    #[test]
    fn only_passive_types_open_in_the_browser() {
        for name in ["a.jpg", "b.MOV", "c.mp3", "d.txt", "e.heic"] {
            assert!(viewable(name).is_some(), "{name}");
        }
        for name in ["a.svg", "b.html", "c.pdf", "d.xml", "e.js", "f.exe", "g"] {
            assert!(viewable(name).is_none(), "{name}");
        }
    }
}
