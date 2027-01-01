//! Unfinished uploads.

use crate::security::paths::TEMP_DIR;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Creates the folder for unfinished uploads inside `root`.
pub fn prepare(root: &Path) -> io::Result<PathBuf> {
    let dir = root.join(TEMP_DIR);
    fs::create_dir_all(&dir)?;
    // A link here would send file contents somewhere else.
    if !fs::canonicalize(&dir)?.starts_with(fs::canonicalize(root)?) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    hide(&dir);
    Ok(dir)
}

/// Removes leftovers, except uploads that are still in use. Only touches
/// files that Glide named itself. Returns the number of bytes freed.
pub fn clean(root: &Path, in_use: &[PathBuf]) -> u64 {
    let dir = root.join(TEMP_DIR);
    let Ok(entries) = fs::read_dir(&dir) else {
        return 0;
    };
    let mut freed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "part") && !in_use.contains(&path) {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if fs::remove_file(&path).is_ok() {
                freed += size;
            }
        }
    }
    let _ = fs::remove_dir(&dir); // Succeeds only when empty.
    freed
}

fn hide(dir: &Path) {
    #[cfg(windows)]
    {
        use windows::{
            Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW},
            core::HSTRING,
        };
        let _ =
            unsafe { SetFileAttributesW(&HSTRING::from(dir.as_os_str()), FILE_ATTRIBUTE_HIDDEN) };
    }
    #[cfg(not(windows))]
    let _ = dir;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_only_its_own_unused_files() {
        let root = tempfile::tempdir().unwrap();
        let dir = prepare(root.path()).unwrap();
        for name in ["a.part", "b.part", "notes.txt"] {
            fs::write(dir.join(name), "1234").unwrap();
        }
        assert_eq!(clean(root.path(), &[dir.join("a.part")]), 4);
        assert!(dir.join("a.part").exists() && dir.join("notes.txt").exists());
        assert!(!dir.join("b.part").exists());
    }
}
