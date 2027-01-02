//! Notifications, sleep and the computer's name.

use crate::strings::text;
use glide_core::{
    Engine, Event,
    transfers::{Direction, State},
};
use std::sync::Arc;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

pub fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Computer".into())
}

/// Keeps the computer awake only while data is moving.
pub fn prevent_sleep(engine: &Arc<Engine>) {
    let mut busy = engine.busy.subscribe();
    // Windows ties the request to the thread that made it, so this needs a
    // thread of its own. It sleeps until something changes.
    std::thread::spawn(move || {
        let mut awake = None;
        while tauri::async_runtime::block_on(busy.changed()).is_ok() {
            awake = if *busy.borrow_and_update() {
                // Keep the existing request while transfers follow each other.
                awake.or_else(|| {
                    keepawake::Builder::default()
                        .idle(true)
                        .reason("File transfer")
                        .app_name("Glide")
                        .app_reverse_domain("app.glide.desktop")
                        .create()
                        .ok()
                })
            } else {
                None
            };
        }
    });
}

/// Only for events the user cannot already see in the window.
pub fn notify(app: &AppHandle, engine: &Engine, event: &Event) {
    let settings = engine.settings();
    let focused = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_focused().unwrap_or(false));
    if !settings.notifications || focused {
        return;
    }
    let lang = settings.language;
    let body = match event {
        Event::PairRequest { request } => text(lang, "notifyPair", &[("name", &request.name)]),
        Event::PhotosReceived { device_name, count } => {
            let count = count.to_string();
            let values = [("count", count.as_str()), ("name", device_name)];
            text(lang, "notifyPhotos", &values)
        }
        Event::AskDestination { device_name, .. } => {
            text(lang, "notifyDestination", &[("name", device_name)])
        }
        Event::Text { message } if !message.from_desktop => {
            text(lang, "notifyText", &[("name", &message.device_name)])
        }
        // One message when everything is done, not one for each file.
        Event::Transfers { transfers } => {
            let Some(done) = transfers.iter().find(|t| {
                t.direction == Direction::Receive && t.state == State::Completed && !t.quiet
            }) else {
                return;
            };
            let more = engine
                .list_transfers(Some(&done.device_id))
                .iter()
                .any(|t| {
                    t.direction == Direction::Receive
                        && matches!(t.state, State::Queued | State::Active | State::Verifying)
                });
            if more {
                return;
            }
            let values = [("file", done.name.as_str()), ("name", &done.device_name)];
            text(lang, "notifyReceived", &values)
        }
        _ => return,
    };
    let _ = app
        .notification()
        .builder()
        .title("Glide")
        .body(body)
        .show();
}
