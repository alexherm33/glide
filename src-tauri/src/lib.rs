//! The desktop shell: window, tray and system integration around `glide-core`.

mod commands;
mod explorer;
mod locations;
mod strings;
mod system;
mod tray;
mod updates;

use glide_core::{Engine, EngineOptions};
use std::{path::PathBuf, sync::Arc};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

pub struct App {
    pub engine: Arc<Engine>,
    /// Files from Explorer that arrived before the interface was ready.
    pub pending: std::sync::Mutex<Vec<PathBuf>>,
}

pub fn run() {
    let app = tauri::Builder::default()
        // Must come first: a second start only hands its files to the first.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            let files = explorer::files_from(&args);
            if !files.is_empty() {
                receive_files(app, files);
            }
            show_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::SIZE
                        | tauri_plugin_window_state::StateFlags::POSITION
                        | tauri_plugin_window_state::StateFlags::MAXIMIZED,
                )
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::refresh_pairing,
            commands::decide,
            commands::disconnect,
            commands::disconnect_all,
            commands::update_device,
            commands::forget_device,
            commands::pick_files,
            commands::pick_folder,
            commands::share,
            commands::take_pending_files,
            commands::paste,
            commands::send_text,
            commands::remove_text,
            commands::copy_text,
            commands::open_link,
            commands::transfer_action,
            commands::clear_finished,
            commands::choose_destination,
            commands::open_received,
            commands::reveal_received,
            commands::open_download_dir,
            commands::thumbnail,
            commands::clear_history,
            commands::update_settings,
            commands::pick_certificate,
            commands::setup_certificate,
            commands::renew_certificate,
            commands::remove_certificate,
            commands::create_photo_key,
            commands::remove_photo_key,
            commands::clear_temp,
            commands::diagnose,
            commands::set_compact,
            commands::app_info,
            commands::open_repository,
            commands::window_ready,
            updates::check_update,
        ])
        .setup(|app| {
            let places = locations::find(app.handle())?;
            let options =
                EngineOptions::new(places.data, places.downloads, system::computer_name());
            let engine = tauri::async_runtime::block_on(Engine::start(options));
            forward_events(app.handle(), &engine);
            system::prevent_sleep(&engine);
            let args: Vec<String> = std::env::args().collect();
            app.manage(App {
                engine: engine.clone(),
                pending: std::sync::Mutex::new(explorer::files_from(&args)),
            });
            tray::create(app.handle())?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let engine = &window.state::<App>().engine;
                if engine.settings().minimise_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("Glide could not start");

    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            // Ends every session and removes partial files.
            let engine = app.state::<App>().engine.clone();
            tauri::async_runtime::block_on(engine.stop());
        }
    });
}

/// Passes engine events to the window and turns some into notifications.
fn forward_events(app: &AppHandle, engine: &Arc<Engine>) {
    let (app, engine) = (app.clone(), engine.clone());
    let mut events = engine.subscribe();
    tauri::async_runtime::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match events.recv().await {
                Ok(envelope) if envelope.audience.desktop() => {
                    system::notify(&app, &engine, &envelope.event);
                    let _ = app.emit_to("main", "engine", &envelope.event);
                }
                Ok(_) => {}
                Err(RecvError::Lagged(_)) => {
                    let _ = app.emit_to("main", "engine", &glide_core::Event::Resync);
                }
                Err(RecvError::Closed) => return,
            }
        }
    });
}

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn receive_files(app: &AppHandle, files: Vec<PathBuf>) {
    if let Ok(mut pending) = app.state::<App>().pending.lock() {
        pending.extend(files);
    }
    let _ = app.emit_to("main", "pending-files", ());
}
