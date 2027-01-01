//! Looks for a new version. The only connection Glide makes to the internet.

use crate::commands::{REPOSITORY, Reply};
use glide_core::util::is_newer;
use serde::Deserialize;
use std::time::Duration;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// Returns the version number if there is a newer one. Nothing is downloaded
/// or installed, and the request says nothing about the user or this computer.
#[tauri::command]
pub async fn check_update() -> Reply<Option<String>> {
    newest()
        .await
        .map(|tag| is_newer(&tag, env!("CARGO_PKG_VERSION")))
        .ok_or_else(|| "update-check".into())
}

async fn newest() -> Option<String> {
    let project = REPOSITORY.strip_prefix("https://github.com/")?;
    let client = reqwest::Client::builder()
        .user_agent("Glide")
        .https_only(true)
        .timeout(Duration::from_secs(15))
        .build()
        .ok()?;
    let reply = client
        .get(format!(
            "https://api.github.com/repos/{project}/releases/latest"
        ))
        .header("accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let release: Release = serde_json::from_slice(&reply.bytes().await.ok()?).ok()?;
    Some(release.tag_name)
}
