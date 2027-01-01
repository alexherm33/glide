//! Where settings and received files go.

use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// A file with this name next to the program makes it portable: settings
/// then stay in the same folder.
const PORTABLE_MARKER: &str = "glide-portable.txt";

pub struct Locations {
    pub data: PathBuf,
    pub downloads: PathBuf,
}

pub fn find(app: &AppHandle) -> tauri::Result<Locations> {
    let portable = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .filter(|dir| dir.join(PORTABLE_MARKER).is_file())
        .map(|dir| dir.join("Glide data"));
    Ok(Locations {
        data: match portable {
            Some(dir) => dir,
            None => app.path().app_config_dir()?,
        },
        downloads: app
            .path()
            .download_dir()
            .or_else(|_| app.path().home_dir())?
            .join("Glide"),
    })
}
