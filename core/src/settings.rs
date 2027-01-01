use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    System,
    En,
    Nl,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Duplicates {
    /// Keep both: the new file gets a number.
    #[default]
    Rename,
    /// Do not receive a file with the same name and size again.
    Skip,
    Replace,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Organise {
    #[default]
    None,
    Device,
    Type,
    Date,
}

/// Encryption with a certificate the user's devices already trust.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Tls {
    pub enabled: bool,
    /// Glide requests and renews the certificate. The fields below are for
    /// people who bring their own.
    pub automatic: bool,
    pub hostname: String,
    pub certificate: PathBuf,
    pub private_key: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub language: Language,
    pub theme: Theme,
    pub launch_at_startup: bool,
    pub minimise_to_tray: bool,
    pub notifications: bool,
    pub sounds: bool,
    pub compact: bool,
    pub explorer_menu: bool,
    pub check_updates: bool,
    pub shortcuts: BTreeMap<String, String>,

    pub download_dir: Option<PathBuf>,
    pub ask_destination: bool,
    pub max_concurrent: usize,
    pub duplicates: Duplicates,
    pub organise: Organise,
    pub convert_heic: bool,

    pub adapter: Option<String>,
    pub port: Option<u16>,
    pub device_name: Option<String>,
    pub tls: Tls,

    pub pairing_minutes: u64,
    /// Days to keep history. `0` keeps it until it is cleared.
    pub history_days: u64,
    pub private_mode: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            theme: Theme::System,
            launch_at_startup: false,
            minimise_to_tray: false,
            notifications: true,
            sounds: true,
            compact: false,
            explorer_menu: false,
            check_updates: true,
            shortcuts: BTreeMap::new(),
            download_dir: None,
            ask_destination: false,
            max_concurrent: 3,
            duplicates: Duplicates::Rename,
            organise: Organise::None,
            convert_heic: false,
            adapter: None,
            port: None,
            device_name: None,
            tls: Tls::default(),
            pairing_minutes: 10,
            history_days: 30,
            private_mode: false,
        }
    }
}

impl Settings {
    /// Brings hand-edited or outdated files back within supported limits.
    pub fn normalised(mut self) -> Self {
        self.max_concurrent = self.max_concurrent.clamp(1, 16);
        self.pairing_minutes = self.pairing_minutes.clamp(1, 60);
        self.history_days = self.history_days.min(3650);
        self.port = self.port.filter(|p| *p >= 1024);
        self.device_name = self
            .device_name
            .map(|n| crate::security::filename::clean_label(&n, 40))
            .filter(|n| !n.is_empty());
        self.tls.hostname = self.tls.hostname.trim().to_ascii_lowercase();
        self.shortcuts.truncate_to(32);
        self
    }

    /// Whether the server has to be restarted to apply `next`.
    pub fn needs_restart(&self, next: &Settings) -> bool {
        self.adapter != next.adapter || self.port != next.port || self.tls != next.tls
    }
}

trait TruncateTo {
    fn truncate_to(&mut self, max: usize);
}

impl TruncateTo for BTreeMap<String, String> {
    fn truncate_to(&mut self, max: usize) {
        while self.len() > max {
            self.pop_last();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_applied() {
        let s = Settings {
            max_concurrent: 900,
            pairing_minutes: 0,
            port: Some(80),
            device_name: Some("  \u{202e}  ".into()),
            ..Default::default()
        }
        .normalised();
        assert_eq!((s.max_concurrent, s.pairing_minutes), (16, 1));
        assert_eq!((s.port, s.device_name), (None, None));
    }

    #[test]
    fn missing_fields_get_defaults() {
        let s: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.max_concurrent, 3);
    }
}
