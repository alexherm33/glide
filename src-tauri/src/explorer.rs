//! "Send with Glide" in the Windows Explorer context menu. Uses the current
//! user's registry only, so it needs no administrator rights.

use std::path::PathBuf;

const SEND: &str = "--send";

/// Files passed on the command line by the context menu.
pub fn files_from(args: &[String]) -> Vec<PathBuf> {
    args.iter()
        .skip_while(|a| *a != SEND)
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.exists())
        .collect()
}

#[cfg(windows)]
pub fn set_menu(enabled: bool, label: &str) -> Result<(), String> {
    use windows_registry::CURRENT_USER;
    const KEYS: [&str; 2] = [
        r"Software\Classes\*\shell\Glide",
        r"Software\Classes\Directory\shell\Glide",
    ];
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    for path in KEYS {
        if enabled {
            let write = || -> windows_registry::Result<()> {
                let key = CURRENT_USER.create(path)?;
                key.set_string("", label)?;
                key.set_string("Icon", format!("\"{exe}\""))?;
                key.create("command")?
                    .set_string("", format!("\"{exe}\" {SEND} \"%1\""))
            };
            write().map_err(|e| e.to_string())?;
        } else {
            // Missing already is fine.
            let _ = CURRENT_USER.remove_tree(path);
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_menu(_: bool, _: &str) -> Result<(), String> {
    Err("unsupported".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_existing_absolute_paths_after_the_flag() {
        let exe = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let args = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(files_from(&args(&["glide", "--send", &exe])).len(), 1);
        assert!(files_from(&args(&["glide", &exe])).is_empty());
        assert!(files_from(&args(&["glide", "--send", "relative.txt", "--hidden"])).is_empty());
    }
}
