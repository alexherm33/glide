//! Everything the desktop window can ask for. Commands that open files take
//! the identifier of a transfer, never a path.

use crate::{App, explorer, strings::text, tray};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use glide_core::{Error, Settings, Snapshot, network::diagnostics::Check, pairing::DeviceIcon};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, LogicalSize, Manager, State, WebviewWindow};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;

/// An error code that the interface translates.
pub type Reply<T> = Result<T, String>;

fn code(error: Error) -> String {
    error.code().into()
}

fn other(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[tauri::command]
pub fn snapshot(app: State<App>) -> Snapshot {
    app.engine.snapshot()
}

// Pairing and devices

#[tauri::command]
pub fn refresh_pairing(app: State<App>) {
    app.engine.refresh_pairing();
}

#[tauri::command]
pub fn decide(app: State<App>, id: String, approve: bool, remember: bool) -> Reply<()> {
    app.engine.decide(&id, approve, remember).map_err(code)
}

#[tauri::command]
pub fn disconnect(app: State<App>, id: String) {
    app.engine.disconnect(&id);
}

#[tauri::command]
pub fn disconnect_all(app: State<App>) {
    app.engine.disconnect_all();
}

#[tauri::command]
pub fn update_device(
    app: State<App>,
    id: String,
    name: String,
    icon: Option<DeviceIcon>,
) -> Reply<()> {
    app.engine.update_device(&id, &name, icon).map_err(code)
}

#[tauri::command]
pub fn forget_device(app: State<App>, id: Option<String>) {
    app.engine.forget_device(id.as_deref());
}

// Sending

#[tauri::command]
pub async fn pick_files(window: WebviewWindow) -> Vec<PathBuf> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let dialog = window.dialog().file().set_parent(&window);
    dialog.pick_files(move |files| drop(tx.send(files)));
    let files = rx.await.ok().flatten().unwrap_or_default();
    files
        .into_iter()
        .filter_map(|f| f.into_path().ok())
        .collect()
}

#[tauri::command]
pub async fn pick_folder(window: WebviewWindow) -> Option<PathBuf> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    let dialog = window.dialog().file().set_parent(&window);
    dialog.pick_folder(move |folder| drop(tx.send(folder)));
    rx.await.ok().flatten()?.into_path().ok()
}

#[tauri::command]
pub async fn share(app: State<'_, App>, device: String, paths: Vec<PathBuf>) -> Reply<usize> {
    app.engine.share(&device, paths).await.map_err(code)
}

#[tauri::command]
pub fn take_pending_files(app: State<App>) -> Vec<PathBuf> {
    app.pending
        .lock()
        .map(|mut pending| std::mem::take(&mut *pending))
        .unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase", tag = "kind", content = "value")]
pub enum Pasted {
    Files(Vec<PathBuf>),
    Text(String),
    Nothing,
}

/// Reads the clipboard once, because the user pressed the paste shortcut.
#[tauri::command]
pub async fn paste(app: AppHandle) -> Reply<Pasted> {
    let files = copied_files();
    if !files.is_empty() {
        return Ok(Pasted::Files(files));
    }
    if let Ok(image) = app.clipboard().read_image() {
        let dir = app.path().app_cache_dir().map_err(other)?.join("pasted");
        let (width, height) = (image.width(), image.height());
        let pixels = image.rgba().to_vec();
        let path = tauri::async_runtime::spawn_blocking(move || {
            glide_core::preview::save_pasted_image(&dir, width, height, pixels)
        })
        .await
        .map_err(other)?
        .map_err(code)?;
        return Ok(Pasted::Files(vec![path]));
    }
    Ok(match app.clipboard().read_text() {
        Ok(text) if !text.trim().is_empty() => Pasted::Text(text),
        _ => Pasted::Nothing,
    })
}

#[cfg(windows)]
fn copied_files() -> Vec<PathBuf> {
    use clipboard_win::{formats, get_clipboard};
    get_clipboard::<Vec<PathBuf>, _>(formats::FileList).unwrap_or_default()
}

#[cfg(not(windows))]
fn copied_files() -> Vec<PathBuf> {
    Vec::new()
}

#[tauri::command]
pub fn send_text(app: State<App>, device: String, text: String) -> Reply<()> {
    app.engine.add_text(&device, text, true).map_err(code)
}

#[tauri::command]
pub fn remove_text(app: State<App>, id: String) {
    app.engine.remove_text(&id);
}

#[tauri::command]
pub fn copy_text(app: AppHandle, text: String) -> Reply<()> {
    app.clipboard().write_text(text).map_err(other)
}

/// Web links only. Other kinds of address could start a program.
#[tauri::command]
pub fn open_link(app: AppHandle, url: String) -> Reply<()> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("invalid".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(other)
}

// Transfers

#[tauri::command]
pub fn transfer_action(app: State<App>, id: String, action: String) -> Reply<()> {
    match action.as_str() {
        "cancel" => app.engine.cancel_transfer(&id),
        "pause" => app.engine.pause_transfer(&id),
        "resume" => app.engine.resume_transfer(&id),
        "retry" => app.engine.retry_transfer(&id),
        _ => return Err("invalid".into()),
    }
    Ok(())
}

#[tauri::command]
pub fn clear_finished(app: State<App>) {
    app.engine.clear_finished(None);
}

#[tauri::command]
pub async fn choose_destination(
    app: State<'_, App>,
    batch: String,
    folder: Option<PathBuf>,
) -> Reply<()> {
    let result = app.engine.choose_destination(&batch, folder).await;
    result.map_err(code)
}

fn received(app: &State<App>, id: &str) -> Reply<PathBuf> {
    app.engine
        .received_path(id)
        .filter(|p| p.exists())
        .ok_or_else(|| "file-gone".into())
}

#[tauri::command]
pub fn open_received(handle: AppHandle, app: State<App>, id: String) -> Reply<()> {
    let path = received(&app, &id)?;
    let opener = handle.opener();
    opener
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(other)
}

#[tauri::command]
pub fn reveal_received(handle: AppHandle, app: State<App>, id: String) -> Reply<()> {
    let path = received(&app, &id)?;
    handle.opener().reveal_item_in_dir(path).map_err(other)
}

#[tauri::command]
pub fn open_download_dir(handle: AppHandle, app: State<App>) -> Reply<()> {
    let dir = app.engine.download_dir();
    std::fs::create_dir_all(&dir).map_err(other)?;
    let opener = handle.opener();
    opener
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(other)
}

#[tauri::command]
pub async fn thumbnail(app: State<'_, App>, id: String) -> Reply<String> {
    let jpeg = app.engine.desktop_thumbnail(&id).await.map_err(code)?;
    Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)))
}

#[tauri::command]
pub fn clear_history(app: State<App>, id: Option<String>) {
    app.engine.clear_history(id.as_deref());
}

// Settings

#[tauri::command]
pub async fn update_settings(
    handle: AppHandle,
    app: State<'_, App>,
    settings: Settings,
) -> Reply<()> {
    let previous = app.engine.settings();
    if previous.launch_at_startup != settings.launch_at_startup {
        let autostart = handle.autolaunch();
        let result = match settings.launch_at_startup {
            true => autostart.enable(),
            false => autostart.disable(),
        };
        result.map_err(other)?;
    }
    let language_changed = previous.language != settings.language;
    if previous.explorer_menu != settings.explorer_menu
        || (settings.explorer_menu && language_changed)
    {
        let label = text(settings.language, "explorerMenuLabel", &[]);
        explorer::set_menu(settings.explorer_menu, &label)?;
    }
    app.engine.update_settings(settings).await.map_err(code)?;
    if language_changed {
        tray::refresh(&handle);
    }
    Ok(())
}

#[tauri::command]
pub async fn pick_certificate(window: WebviewWindow) -> Option<PathBuf> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Option<FilePath>>();
    let dialog = window.dialog().file().set_parent(&window);
    dialog
        .add_filter("PEM", &["pem", "crt", "cer", "key"])
        .pick_file(move |file| drop(tx.send(file)));
    rx.await.ok().flatten()?.into_path().ok()
}

#[tauri::command]
pub async fn setup_certificate(app: State<'_, App>, name: String, token: String) -> Reply<()> {
    let setup = app.engine.setup_certificate(&name, &token);
    setup.await.map_err(code)
}

#[tauri::command]
pub async fn renew_certificate(app: State<'_, App>) -> Reply<()> {
    app.engine.renew_certificate(true).await;
    Ok(())
}

#[tauri::command]
pub async fn remove_certificate(app: State<'_, App>) -> Reply<()> {
    app.engine.remove_certificate().await.map_err(code)
}

#[tauri::command]
pub fn create_photo_key(app: State<App>, device: String, folder: String) -> Reply<()> {
    app.engine.create_photo_key(&device, &folder).map_err(code)
}

#[tauri::command]
pub fn remove_photo_key(app: State<App>, id: String) {
    app.engine.remove_photo_key(&id);
}

#[tauri::command]
pub async fn clear_temp(handle: AppHandle, app: State<'_, App>) -> Reply<u64> {
    let mut freed = app.engine.clear_temp().await.map_err(code)?;
    let Ok(cache) = handle.path().app_cache_dir() else {
        return Ok(freed);
    };
    // Pasted images that are still on offer stay available.
    let transfers = app.engine.list_transfers(None);
    let in_use: Vec<_> = transfers.into_iter().filter_map(|t| t.path).collect();
    let pasted = std::fs::read_dir(cache.join("pasted"));
    for entry in pasted.into_iter().flatten().flatten() {
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if !in_use.contains(&entry.path()) && std::fs::remove_file(entry.path()).is_ok() {
            freed += size;
        }
    }
    Ok(freed)
}

#[tauri::command]
pub async fn diagnose(app: State<'_, App>) -> Reply<Vec<Check>> {
    Ok(app.engine.diagnose().await)
}

#[tauri::command]
pub fn set_compact(window: WebviewWindow, compact: bool) -> Reply<()> {
    let _ = window.unmaximize();
    let (width, height) = if compact {
        (360.0, 520.0)
    } else {
        (920.0, 640.0)
    };
    window
        .set_size(LogicalSize::new(width, height))
        .map_err(other)
}

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    /// Empty until the project has a public address.
    repository: &'static str,
}

pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

#[tauri::command]
pub fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        repository: REPOSITORY,
    }
}

/// Opens the project or its newest release in the browser.
#[tauri::command]
pub fn open_repository(app: AppHandle, releases: bool) -> Reply<()> {
    if REPOSITORY.is_empty() {
        return Err("invalid".into());
    }
    let url = match releases {
        true => format!("{REPOSITORY}/releases/latest"),
        false => REPOSITORY.into(),
    };
    app.opener().open_url(url, None::<&str>).map_err(other)
}

/// The window appears once it has something to show, which avoids a flash.
#[tauri::command]
pub fn window_ready(window: WebviewWindow) {
    if !std::env::args().any(|a| a == "--hidden") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}
