use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub type Hash = [u8; 32];

/// 256 bits from the operating system's random generator.
pub fn random_token() -> String {
    URL_SAFE_NO_PAD.encode(random_bytes::<32>())
}

/// Identifier for records. Not a secret, but not guessable either.
pub fn random_id() -> String {
    URL_SAFE_NO_PAD.encode(random_bytes::<12>())
}

pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the operating system must provide random numbers");
    bytes
}

/// The version in `tag` (such as `v1.2.3`) if it is newer than `current`.
/// Anything that is not three plain numbers is ignored.
pub fn is_newer(tag: &str, current: &str) -> Option<String> {
    let parse = |version: &str| -> Option<[u32; 3]> {
        let parts: Vec<u32> = version
            .split('.')
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        parts.try_into().ok()
    };
    let version = tag.strip_prefix('v').unwrap_or(tag);
    (parse(version)? > parse(current)?).then(|| version.to_string())
}

/// Four digits, without bias.
pub fn random_code() -> String {
    loop {
        let n = u16::from_le_bytes(random_bytes::<2>());
        if n < 60_000 {
            return format!("{:04}", n % 10_000);
        }
    }
}

pub fn hash_secret(secret: &str) -> Hash {
    Sha256::digest(secret.as_bytes()).into()
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

pub fn now_ms() -> u64 {
    to_ms(SystemTime::now())
}

pub fn to_ms(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Replaces the file in one step, so a crash never leaves half a file behind.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("{}.tmp", random_id()));
    let result = (|| {
        let mut file = fs::File::create(&temp)?;
        file.write_all(&serde_json::to_vec_pretty(value)?)?;
        file.sync_all()?;
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_higher_version_numbers_count_as_new() {
        assert_eq!(is_newer("v0.2.0", "0.1.9").as_deref(), Some("0.2.0"));
        assert_eq!(is_newer("0.10.0", "0.9.0").as_deref(), Some("0.10.0"));
        for tag in ["v0.1.0", "v0.0.9", "v1", "v1.0.0-beta", "<b>9.9.9</b>", ""] {
            assert_eq!(is_newer(tag, "0.1.0"), None, "{tag}");
        }
    }

    #[test]
    fn tokens_are_long_and_unique() {
        let a = random_token();
        assert_eq!(a.len(), 43);
        assert_ne!(a, random_token());
    }

    #[test]
    fn codes_have_four_digits() {
        for _ in 0..200 {
            let code = random_code();
            assert!(code.len() == 4 && code.bytes().all(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn json_survives_a_round_trip_and_bad_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub/value.json");
        write_json(&path, &vec![1, 2, 3]).unwrap();
        assert_eq!(read_json::<Vec<i32>>(&path), vec![1, 2, 3]);
        fs::write(&path, b"{broken").unwrap();
        assert!(read_json::<Vec<i32>>(&path).is_empty());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }
}
