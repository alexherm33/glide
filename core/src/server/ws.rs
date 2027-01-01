//! Live updates for one device. Commands go through the normal routes.

use super::auth::Authed;
use crate::{Engine, Event, pairing::Session};
use axum::{
    extract::{
        State,
        ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade},
    },
    response::Response,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::broadcast::error::RecvError;

const PING: Duration = Duration::from_secs(15);
const GOODBYE: Duration = Duration::from_secs(2);
const SILENCE: Duration = Duration::from_secs(40);
/// Tells the page that the computer ended the session.
const CLOSE_ENDED: u16 = 4001;

pub async fn connect(
    State(engine): State<Arc<Engine>>,
    session: Authed,
    upgrade: WebSocketUpgrade,
) -> Response {
    upgrade
        .max_message_size(4096)
        .max_frame_size(4096)
        .on_upgrade(move |socket| async move {
            let session = session.0;
            let Ok(came_online) = session.socket_opened() else {
                return;
            };
            if came_online {
                engine.emit_devices();
            }
            let _ = follow(&engine, &session, socket).await;
            if session.socket_closed() {
                engine.emit_devices();
            }
        })
}

async fn follow(
    engine: &Arc<Engine>,
    session: &Session,
    mut socket: WebSocket,
) -> Result<(), axum::Error> {
    let mut events = engine.subscribe();
    // The page may have missed events before this subscription.
    send(&mut socket, &Event::Resync).await?;
    let mut ping = tokio::time::interval(PING);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            _ = session.cancel.cancelled() => {
                let frame = CloseFrame { code: CLOSE_ENDED, reason: "ended".into() };
                return say_goodbye(&mut socket, frame).await;
            }
            event = events.recv() => match event {
                Ok(envelope) if envelope.audience.device(&session.device_id) => {
                    send(&mut socket, &envelope.event).await?;
                }
                Ok(_) => {}
                Err(RecvError::Lagged(_)) => send(&mut socket, &Event::Resync).await?,
                Err(RecvError::Closed) => return Ok(()),
            },
            _ = ping.tick() => {
                if heard.elapsed() > SILENCE {
                    return Ok(());
                }
                socket.send(Message::Ping(Default::default())).await?;
            }
            message = socket.recv() => match message {
                Some(Ok(Message::Close(_))) | None => return Ok(()),
                Some(Ok(_)) => heard = Instant::now(),
                Some(Err(error)) => return Err(error),
            },
        }
    }
}

/// Waits for the answer. Closing while something from the phone is still unread
/// resets the connection, and the phone would never learn why it ended.
async fn say_goodbye(socket: &mut WebSocket, frame: CloseFrame) -> Result<(), axum::Error> {
    let goodbye = async {
        socket.send(Message::Close(Some(frame))).await?;
        while let Some(Ok(message)) = socket.recv().await {
            if matches!(message, Message::Close(_)) {
                break;
            }
        }
        Ok(())
    };
    tokio::time::timeout(GOODBYE, goodbye)
        .await
        .unwrap_or(Ok(()))
}

async fn send(socket: &mut WebSocket, event: &Event) -> Result<(), axum::Error> {
    let text = serde_json::to_string(event).map_err(axum::Error::new)?;
    // A phone that stopped reading must not keep this task alive.
    tokio::time::timeout(
        Duration::from_secs(10),
        socket.send(Message::Text(text.into())),
    )
    .await
    .map_err(axum::Error::new)?
}
