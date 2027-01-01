//! Names from other devices are untrusted input.

use crate::{Error, Result};

const MAX_UNITS: usize = 200;
const MAX_DEPTH: usize = 32;

/// Turns any string into a name that is safe on Windows and elsewhere.
pub fn sanitise(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !is_hidden(*c))
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c => c,
        })
        .collect();
    let mut name = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if name.is_empty() {
        name = "file".into();
    }
    if is_reserved(&name) || name.eq_ignore_ascii_case(super::paths::TEMP_DIR) {
        name.insert(0, '_');
    }
    shorten(&name)
}

/// Splits a browser-supplied relative path into safe components.
/// The last component is the file name.
pub fn sanitise_path(path: &str) -> Result<Vec<String>> {
    let mut parts = Vec::new();
    for part in path.split(['/', '\\']) {
        match part.trim() {
            "" | "." => continue,
            p if p.chars().all(|c| c == '.') => return Err(Error::UnsafePath),
            p => parts.push(sanitise(p)),
        }
    }
    if parts.is_empty() || parts.len() > MAX_DEPTH {
        return Err(Error::Invalid("path"));
    }
    Ok(parts)
}

/// Text that is shown in the interface, such as a device name.
pub fn clean_label(text: &str, max: usize) -> String {
    let cleaned: String = text.chars().filter(|c| !is_hidden(*c)).collect();
    cleaned.trim().chars().take(max).collect()
}

/// `photo.jpg` with number 2 becomes `photo (2).jpg`.
pub fn numbered(name: &str, n: u32) -> String {
    let (stem, ext) = split_extension(name);
    format!("{stem} ({n}){ext}")
}

pub fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// Control characters, and the direction overrides that can make
/// `exe.jpg` out of `gpj.exe`.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let stem = stem.to_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) {
        return true;
    }
    ["COM", "LPT"].iter().any(|port| {
        stem.strip_prefix(port).is_some_and(|rest| {
            let mut chars = rest.chars();
            matches!(chars.next(), Some('0'..='9' | '¹' | '²' | '³')) && chars.next().is_none()
        })
    })
}

fn shorten(name: &str) -> String {
    if name.encode_utf16().count() <= MAX_UNITS {
        return name.to_string();
    }
    let (stem, ext) = split_extension(name);
    let ext = if ext.encode_utf16().count() <= 20 {
        ext
    } else {
        ""
    };
    let mut room = MAX_UNITS - ext.encode_utf16().count();
    let stem: String = stem
        .chars()
        .take_while(|c| {
            let fits = c.len_utf16() <= room;
            room = room.saturating_sub(c.len_utf16());
            fits
        })
        .collect();
    format!("{}{ext}", stem.trim_end_matches(['.', ' ']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_normal_and_unicode_names() {
        for name in [
            "IMG_0042.HEIC",
            "été à Liège.pdf",
            "写真.png",
            "👨‍👩‍👧 thuis.mov",
            ".gitignore",
        ] {
            assert_eq!(sanitise(name), name);
        }
    }

    #[test]
    fn neutralises_dangerous_names() {
        assert_eq!(sanitise("a/b\\c:d.txt"), "a_b_c_d.txt");
        assert_eq!(sanitise("name. . ."), "name");
        assert_eq!(sanitise("\0\u{1f}"), "file");
        assert_eq!(sanitise(""), "file");
        assert_eq!(sanitise("photo\u{202e}gpj.exe"), "photogpj.exe");
        assert_eq!(sanitise("file.txt:stream"), "file.txt_stream");
        assert_eq!(sanitise(".GLIDE-partial"), "_.GLIDE-partial");
    }

    #[test]
    fn avoids_windows_device_names() {
        for name in [
            "CON",
            "nul.txt",
            "Com1",
            "LPT9.tar.gz",
            "COM¹",
            "aux .txt",
            "conout$",
        ] {
            assert!(sanitise(name).starts_with('_'), "{name}");
        }
        for name in ["CONTENT", "COM10", "console.log", "null"] {
            assert_eq!(sanitise(name), name);
        }
    }

    #[test]
    fn shortens_long_names_but_keeps_the_extension() {
        let name = sanitise(&format!("{}.jpeg", "é😀".repeat(200)));
        assert!(name.encode_utf16().count() <= MAX_UNITS);
        assert!(name.ends_with(".jpeg"));
    }

    #[test]
    fn rejects_traversal() {
        for path in ["../x", "a/../../x", "..\\x", "a/.../x", "a/.. /x"] {
            assert!(
                matches!(sanitise_path(path), Err(Error::UnsafePath)),
                "{path}"
            );
        }
        assert_eq!(
            sanitise_path("/C:/x//./y.txt").unwrap(),
            ["C_", "x", "y.txt"]
        );
        assert!(sanitise_path(&"a/".repeat(40)).is_err());
        assert!(sanitise_path("").is_err());
    }

    #[test]
    fn numbers_go_before_the_extension() {
        assert_eq!(numbered("a.tar.gz", 1), "a.tar (1).gz");
        assert_eq!(numbered(".env", 2), ".env (2)");
    }
}
