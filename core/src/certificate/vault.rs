//! Encrypts secrets with the Windows account of the user (DPAPI), so a copied
//! settings folder is useless to somebody else.

use crate::{Error, Result};

#[cfg(windows)]
mod system {
    use windows::Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };

    fn blob(data: &[u8]) -> Option<CRYPT_INTEGER_BLOB> {
        Some(CRYPT_INTEGER_BLOB {
            cbData: data.len().try_into().ok()?,
            pbData: data.as_ptr().cast_mut(),
        })
    }

    /// Copies the result and gives the memory back to Windows.
    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        unsafe {
            let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
            LocalFree(Some(HLOCAL(out.pbData.cast())));
            data
        }
    }

    pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
        let input = blob(data)?;
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
            .ok()?;
            Some(take(out))
        }
    }

    pub fn open(data: &[u8]) -> Option<Vec<u8>> {
        let input = blob(data)?;
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
            .ok()?;
            Some(take(out))
        }
    }
}

/// Other systems have no equivalent here yet. Refusing is better than storing
/// a key that anyone can read.
#[cfg(not(windows))]
mod system {
    pub fn seal(_: &[u8]) -> Option<Vec<u8>> {
        None
    }

    pub fn open(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

pub fn seal(data: &[u8]) -> Result<String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    system::seal(data)
        .map(|sealed| STANDARD.encode(sealed))
        .ok_or(Error::Unsupported)
}

pub fn open(sealed: &str) -> Result<Vec<u8>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    STANDARD
        .decode(sealed)
        .ok()
        .and_then(|data| system::open(&data))
        .ok_or(Error::NoCertificate)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_unreadable_until_opened() {
        let sealed = seal(b"my secret token").unwrap();
        assert!(!sealed.contains("secret"));
        assert_eq!(open(&sealed).unwrap(), b"my secret token");
        assert!(open("AAAA").is_err());
        assert!(open("not base64!").is_err());
        let changed = format!("{}AAAA", &sealed[..sealed.len() - 4]);
        assert!(open(&changed).is_err());
    }
}
