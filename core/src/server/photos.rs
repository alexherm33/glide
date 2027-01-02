//! For Apple's Shortcuts app. The key in the address is the only credential,
//! so this works on encrypted connections only.

use crate::{
    Engine, Error, Result,
    security::guard::Site,
    storage::photo_keys::{PhotoKey, Tally},
};
use axum::{
    Extension,
    extract::{FromRequest, Multipart, Path, Request, State},
    http::{HeaderMap, HeaderName, StatusCode, header},
};
use futures_util::TryStreamExt;
use std::sync::Arc;

fn verify(engine: &Engine, site: &Site, token: &str) -> Result<PhotoKey> {
    if !site.encrypted {
        return Err(Error::NotFound);
    }
    engine.photo_keys.verify(token).ok_or(Error::NotFound)
}

fn text(headers: &HeaderMap, name: HeaderName) -> Option<String> {
    headers.get(name)?.to_str().ok().map(String::from)
}

/// Accepts a form with photos, or a photo as the body itself.
pub async fn add(
    State(engine): State<Arc<Engine>>,
    Extension(site): Extension<Site>,
    Path(token): Path<String>,
    request: Request,
) -> Result<StatusCode> {
    // Before anything of the body is read.
    let key = verify(&engine, &site, &token)?;
    let length = text(request.headers(), header::CONTENT_LENGTH).and_then(|v| v.parse().ok());
    let kind = text(request.headers(), header::CONTENT_TYPE).unwrap_or_default();
    if !kind.starts_with("multipart/") {
        let data = request
            .into_body()
            .into_data_stream()
            .map_err(|_| Error::Interrupted);
        engine
            .receive_photo(&key, "photo", Some(&kind), length, data)
            .await?;
        return Ok(StatusCode::NO_CONTENT);
    }
    let mut form = Multipart::from_request(request, &())
        .await
        .map_err(|_| Error::Invalid("form"))?;
    while let Some(field) = form.next_field().await.map_err(|_| Error::Interrupted)? {
        let kind = field.content_type().map(String::from);
        let Some(name) = field.file_name().map(String::from) else {
            continue; // Plain text.
        };
        let data = field.map_err(|_| Error::Interrupted);
        let stored = engine
            .receive_photo(&key, &name, kind.as_deref(), length, data)
            .await;
        // One strange file must not stop the others.
        if !matches!(stored, Err(Error::Unsupported)) {
            stored?;
        }
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A sentence for the notification at the end of the shortcut.
pub async fn finish(
    State(engine): State<Arc<Engine>>,
    Extension(site): Extension<Site>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Result<String> {
    let key = verify(&engine, &site, &token)?;
    let dutch = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().starts_with("nl"));
    let tally = engine.finish_photos(&key);
    Ok(summary(&tally, &engine.computer_name(), dutch))
}

fn summary(tally: &Tally, computer: &str, dutch: bool) -> String {
    let pick = |en: String, nl: String| if dutch { nl } else { en };
    let mut parts = vec![match tally.new {
        0 => pick("No new photos.".into(), "Geen nieuwe foto's.".into()),
        1 => pick(
            format!("1 new photo is on {computer}."),
            format!("1 nieuwe foto staat op {computer}."),
        ),
        n => pick(
            format!("{n} new photos are on {computer}."),
            format!("{n} nieuwe foto's staan op {computer}."),
        ),
    }];
    if tally.known > 0 {
        let n = tally.known;
        parts.push(pick(
            format!("Already there: {n}."),
            format!("Stonden er al: {n}."),
        ));
    }
    if tally.failed > 0 {
        let n = tally.failed;
        parts.push(pick(format!("Failed: {n}."), format!("Mislukt: {n}.")));
        parts.push(match tally.error {
            Some("no-space") => pick(
                "The computer's disk is full.".into(),
                "De schijf van de computer is vol.".into(),
            ),
            _ => pick("Run it again.".into(), "Voer het opnieuw uit.".into()),
        });
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_never_hides_a_failure() {
        let tally = Tally {
            new: 2,
            known: 3,
            failed: 1,
            error: Some("no-space"),
        };
        assert_eq!(
            summary(&tally, "PC", true),
            "2 nieuwe foto's staan op PC. Stonden er al: 3. Mislukt: 1. De schijf van de computer is vol."
        );
        assert_eq!(summary(&Tally::default(), "PC", false), "No new photos.");
    }
}
