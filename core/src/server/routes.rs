use super::{
    assets,
    auth::{Authed, DEVICE_COOKIE, SESSION_COOKIE, cookie},
    files, photos, ws,
};
use crate::{
    Engine, Error, Result,
    engine::MAX_TEXT,
    events::TextMessage,
    pairing::{Credentials, Device, PollResult},
    security::guard::Site,
    storage::remembered::MAX_AGE_DAYS,
    transfers::{
        Direction, Transfer,
        upload::{Accepted, NewFile},
    },
};
use axum::{
    Extension, Json, Router,
    body::{Body, BodyDataStream},
    extract::{ConnectInfo, DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::{net::SocketAddr, sync::Arc, time::Duration};

type App = State<Arc<Engine>>;

const POLL_WAIT: Duration = Duration::from_secs(20);

pub fn router(engine: Arc<Engine>, site: Site) -> Router {
    Router::new()
        .route("/api/pair", post(pair))
        .route("/api/pair/{id}", get(poll))
        .route("/api/resume", post(resume))
        .route("/api/session", get(session).delete(leave))
        .route("/api/ws", get(ws::connect))
        .route("/api/texts", post(text))
        .route("/api/uploads", post(create_uploads))
        .route(
            "/api/uploads/{id}",
            // Chunks are streamed and checked against the announced size.
            put(chunk).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/uploads/{id}/complete", post(complete))
        .route("/api/transfers/finished", delete(clear_finished))
        .route("/api/transfers/{id}/{action}", post(act))
        .route("/api/files/{id}", get(files::download))
        .route("/api/files/{id}/view", get(files::view))
        .route("/api/files/{id}/thumbnail", get(files::thumbnail))
        .route(
            "/api/photos/{key}",
            get(photos::finish)
                .post(photos::add)
                .layer(DefaultBodyLimit::disable()),
        )
        .route("/api/bundles", post(files::create_bundle))
        .route("/api/bundles/{id}", get(files::bundle))
        .fallback(get(assets::serve))
        .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
        .layer(Extension(site))
        .with_state(engine)
}

// Pairing

#[derive(Deserialize)]
struct PairBody {
    token: String,
    #[serde(default)]
    touch: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PairReply {
    id: String,
    secret: String,
    code: String,
    computer: String,
    expires_at: u64,
}

async fn pair(
    State(engine): App,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<PairBody>,
) -> Result<Json<PairReply>> {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let (request, secret) = engine.claim_pairing(peer.ip(), &body.token, agent, body.touch)?;
    Ok(Json(PairReply {
        id: request.id,
        secret,
        code: request.code,
        computer: engine.computer_name(),
        expires_at: request.expires_at,
    }))
}

async fn poll(
    State(engine): App,
    Extension(site): Extension<Site>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let secret = headers
        .get("x-glide-pairing")
        .and_then(|v| v.to_str().ok())
        .ok_or(Error::NotFound)?;
    let state = |name: &str| Json(serde_json::json!({ "state": name }));
    Ok(match engine.links.poll(&id, secret, POLL_WAIT).await? {
        PollResult::Waiting => state("waiting").into_response(),
        PollResult::Denied => state("denied").into_response(),
        PollResult::Approved(credentials) => {
            (cookies(&credentials, &site), state("approved")).into_response()
        }
    })
}

async fn resume(
    State(engine): App,
    Extension(site): Extension<Site>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Result<Response> {
    let token = cookie(&headers, DEVICE_COOKIE).ok_or(Error::Unauthorized)?;
    let session = engine.resume_device(peer.ip(), token)?;
    let credentials = Credentials {
        session,
        remember: None,
    };
    Ok((cookies(&credentials, &site), StatusCode::NO_CONTENT).into_response())
}

fn cookies(credentials: &Credentials, site: &Site) -> HeaderMap {
    let secure = if site.encrypted { "; Secure" } else { "" };
    let mut headers = HeaderMap::new();
    let mut add = |value: String| {
        if let Ok(value) = HeaderValue::from_str(&value) {
            headers.append(header::SET_COOKIE, value);
        }
    };
    add(format!(
        "{SESSION_COOKIE}={}; Path=/; HttpOnly; SameSite=Strict{secure}",
        credentials.session
    ));
    if let Some(token) = &credentials.remember {
        // Only ever sent to the one route that needs it.
        add(format!(
            "{DEVICE_COOKIE}={token}; Path=/api/resume; Max-Age={}; HttpOnly; SameSite=Strict{secure}",
            MAX_AGE_DAYS * 86_400
        ));
    }
    headers
}

// Session

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionReply {
    computer: String,
    device: Device,
    csrf: String,
    encrypted: bool,
    max_concurrent: usize,
    transfers: Vec<Transfer>,
    texts: Vec<TextMessage>,
}

async fn session(
    State(engine): App,
    Extension(site): Extension<Site>,
    session: Authed,
) -> Json<SessionReply> {
    Json(SessionReply {
        computer: engine.computer_name(),
        device: session.device(),
        csrf: session.csrf.clone(),
        encrypted: site.encrypted,
        max_concurrent: engine.settings().max_concurrent,
        transfers: engine.list_transfers(Some(&session.device_id)),
        texts: engine.device_texts(&session.device_id),
    })
}

/// Disconnecting on the device also makes the computer forget it.
async fn leave(State(engine): App, session: Authed) -> StatusCode {
    engine.forget_device(Some(&session.device_id));
    engine.disconnect(&session.device_id);
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
struct TextBody {
    text: String,
}

async fn text(
    State(engine): App,
    session: Authed,
    Json(body): Json<TextBody>,
) -> Result<StatusCode> {
    if body.text.len() > MAX_TEXT {
        return Err(Error::Invalid("text"));
    }
    engine.add_text(&session.device_id, body.text, false)?;
    Ok(StatusCode::NO_CONTENT)
}

// Uploads

#[derive(Deserialize)]
struct UploadsBody {
    files: Vec<NewFile>,
}

async fn create_uploads(
    State(engine): App,
    session: Authed,
    Json(body): Json<UploadsBody>,
) -> Result<Json<Vec<Accepted>>> {
    Ok(Json(engine.create_uploads(&session, body.files).await?))
}

#[derive(Deserialize)]
struct Offset {
    offset: u64,
}

async fn chunk(
    State(engine): App,
    session: Authed,
    Path(id): Path<String>,
    Query(Offset { offset }): Query<Offset>,
    headers: HeaderMap,
    body: Body,
) -> Result<Json<serde_json::Value>> {
    let length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok());
    let mut stream = body.into_data_stream();
    let result = engine
        .receive_chunk(&session, &id, offset, length, &mut stream)
        .await;
    if result.is_err() {
        drain(stream).await;
    }
    let received = result?;
    Ok(Json(serde_json::json!({ "received": received })))
}

/// Closing a connection with unread data resets it, and the client would see a
/// network error in place of the answer. Limited in size and time.
async fn drain(mut stream: BodyDataStream) {
    let mut left = 32 * 1024 * 1024usize;
    let read = async {
        while let Some(Ok(data)) = stream.next().await {
            left = left.saturating_sub(data.len());
            if left == 0 {
                return;
            }
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(10), read).await;
}

#[derive(Deserialize)]
struct CompleteBody {
    sha256: Option<String>,
}

async fn complete(
    State(engine): App,
    session: Authed,
    Path(id): Path<String>,
    Json(body): Json<CompleteBody>,
) -> Result<Json<Transfer>> {
    let transfer = engine.complete_upload(&session, &id, body.sha256).await?;
    Ok(Json(transfer))
}

// Control

async fn act(
    State(engine): App,
    session: Authed,
    Path((id, action)): Path<(String, String)>,
) -> Result<StatusCode> {
    let (transfer, _) = engine.job(&session.device_id, &id)?;
    match action.as_str() {
        "cancel" => engine.cancel_transfer(&id),
        // A device decides about its own uploads only.
        "pause" if transfer.direction == Direction::Receive => engine.pause_transfer(&id),
        "resume" if transfer.direction == Direction::Receive => engine.resume_transfer(&id),
        "retry" if transfer.direction == Direction::Receive => engine.retry_transfer(&id),
        _ => return Err(Error::NotFound),
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn clear_finished(State(engine): App, session: Authed) -> StatusCode {
    engine.clear_finished(Some(&session.device_id));
    StatusCode::NO_CONTENT
}
