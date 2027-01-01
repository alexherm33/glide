//! Text outside the window: tray, notifications and the Explorer menu. Reads
//! the same translation files as the interface.

use glide_core::settings::Language;
use std::{collections::HashMap, sync::LazyLock};

type Catalog = HashMap<String, String>;

static EN: LazyLock<Catalog> = LazyLock::new(|| load(include_str!("../../src/locales/en.json")));
static NL: LazyLock<Catalog> = LazyLock::new(|| load(include_str!("../../src/locales/nl.json")));

fn load(json: &str) -> Catalog {
    serde_json::from_str(json).expect("translation files are checked by the tests")
}

pub fn text(language: Language, key: &str, values: &[(&str, &str)]) -> String {
    let catalog = if is_dutch(language) { &NL } else { &EN };
    let mut text = catalog.get(key).cloned().unwrap_or_else(|| key.into());
    for (name, value) in values {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

fn is_dutch(language: Language) -> bool {
    match language {
        Language::Nl => true,
        Language::En => false,
        Language::System => system_language().starts_with("nl"),
    }
}

#[cfg(windows)]
fn system_language() -> String {
    windows_registry::CURRENT_USER
        .open(r"Control Panel\International")
        .and_then(|key| key.get_string("LocaleName"))
        .unwrap_or_default()
        .to_lowercase()
}

#[cfg(not(windows))]
fn system_language() -> String {
    std::env::var("LANG").unwrap_or_default().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_languages_have_the_same_texts() {
        let missing: Vec<_> = EN
            .keys()
            .filter(|k| !NL.contains_key(*k))
            .chain(NL.keys().filter(|k| !EN.contains_key(*k)))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn values_are_filled_in() {
        let result = text(Language::En, "notifyPair", &[("name", "iPhone")]);
        assert!(result.contains("iPhone") && !result.contains('{'));
    }
}
