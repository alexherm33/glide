//! Keeps every received file inside the folder the user chose.

use super::filename::numbered;
use crate::{Error, Result, settings::Duplicates};
use std::{
    fs::{self, OpenOptions},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

/// Unfinished uploads live here, on the same volume as their destination.
pub const TEMP_DIR: &str = ".glide-partial";

/// Creates `parts` below `root` and verifies that no link or junction leads
/// outside it.
pub fn safe_subdir(root: &Path, parts: &[String]) -> Result<PathBuf> {
    fs::create_dir_all(root)?;
    let root = fs::canonicalize(root)?;
    let mut dir = root.clone();
    for part in parts {
        dir.push(part);
        match fs::create_dir(&dir) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e.into()),
            _ => {}
        }
        if !fs::canonicalize(&dir)?.starts_with(&root) || !fs::metadata(&dir)?.is_dir() {
            return Err(Error::UnsafePath);
        }
    }
    Ok(dir)
}

/// Moves a finished upload to its final name in one step.
pub fn finalise(temp: &Path, dir: &Path, name: &str, duplicates: Duplicates) -> Result<PathBuf> {
    if duplicates == Duplicates::Replace {
        let target = dir.join(name);
        // Renaming over a link would replace the link itself, never its target.
        if fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir()) {
            return Err(Error::UnsafePath);
        }
        fs::rename(temp, &target)?;
        return Ok(target);
    }
    for n in 0..10_000 {
        let candidate = if n == 0 {
            name.to_string()
        } else {
            numbered(name, n)
        };
        let target = dir.join(candidate);
        // `create_new` fails if anything exists under this name, links included.
        // It reserves the name, so two uploads can never pick the same one.
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(reserved) => drop(reserved),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            // Windows reports a folder with this name as "access denied".
            Err(e) if e.kind() == ErrorKind::PermissionDenied && target.exists() => continue,
            Err(e) => return Err(e.into()),
        }
        if let Err(e) = fs::rename(temp, &target) {
            let _ = fs::remove_file(&target);
            return Err(e.into());
        }
        return Ok(target);
    }
    Err(Error::Io(io::Error::from(ErrorKind::AlreadyExists)))
}

/// Marks the file as coming from another computer, as browsers do. Windows
/// then applies its own checks when the user opens a program or document.
pub fn mark_as_received(path: &Path) {
    #[cfg(windows)]
    {
        let mut stream = path.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        // Fails on file systems without alternate streams, such as exFAT.
        let _ = fs::write(stream, b"[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// Canonical Windows paths start with `\\?\`, which other programs and
/// people do not expect to see.
pub fn display_path(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(dir: &Path, content: &str) -> PathBuf {
        let path = dir.join(crate::util::random_id());
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a.txt"), "old").unwrap();
        fs::create_dir(root.join("a (1).txt")).unwrap();
        let path = finalise(&temp_file(root, "new"), root, "a.txt", Duplicates::Rename).unwrap();
        assert_eq!(path.file_name().unwrap(), "a (2).txt");
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "old");
        assert_eq!(fs::read_to_string(path).unwrap(), "new");
    }

    #[test]
    fn replaces_only_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("a.txt"), "old").unwrap();
        finalise(&temp_file(root, "new"), root, "a.txt", Duplicates::Replace).unwrap();
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "new");
    }

    #[test]
    fn simultaneous_files_get_different_names() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let temps: Vec<_> = (0..16).map(|i| temp_file(&root, &i.to_string())).collect();
        let threads: Vec<_> = temps
            .into_iter()
            .map(|t| {
                let root = root.clone();
                std::thread::spawn(move || {
                    finalise(&t, &root, "x.bin", Duplicates::Rename).unwrap()
                })
            })
            .collect();
        let mut names: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 16);
    }

    #[test]
    fn links_cannot_leave_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("in"), dir.path().join("out"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let link = root.join("link");
        // Junctions need no special rights on Windows, unlike symbolic links.
        #[cfg(windows)]
        assert!(
            std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(&link)
                .arg(&outside)
                .output()
                .unwrap()
                .status
                .success()
        );
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let result = safe_subdir(&root, &["link".into(), "sub".into()]);
        assert!(matches!(result, Err(Error::UnsafePath)));
        assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
        assert!(
            safe_subdir(&root, &["a".into(), "b".into()])
                .unwrap()
                .is_dir()
        );
    }
}
