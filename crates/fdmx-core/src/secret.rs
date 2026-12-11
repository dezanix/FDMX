//! Secure storage for credentials (passwords, cookies) at rest.
//!
//! On Windows this uses DPAPI (user scope) so secrets are encrypted with the
//! logged-in user's profile key. On other platforms it falls back to
//! obfuscation only, which is reported to the caller.

use base64::{engine::general_purpose::STANDARD, Engine as _};

#[cfg(windows)]
pub fn protect(plain: &str) -> String {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB};

    if plain.is_empty() {
        return String::new();
    }
    let mut data = plain.as_bytes().to_vec();
    let blob_in = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_mut_ptr(),
    };
    let mut blob_out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &blob_in,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null::<c_void>(),
            std::ptr::null_mut(),
            0,
            &mut blob_out,
        )
    };
    if ok == 0 || blob_out.pbData.is_null() {
        tracing::warn!("DPAPI protect failed, storing obfuscated secret");
        return format!("plain:{}", STANDARD.encode(plain.as_bytes()));
    }
    let encrypted =
        unsafe { std::slice::from_raw_parts(blob_out.pbData, blob_out.cbData as usize).to_vec() };
    unsafe {
        LocalFree(blob_out.pbData as *mut c_void);
    }
    format!("dpapi:{}", STANDARD.encode(encrypted))
}

#[cfg(windows)]
pub fn unprotect(stored: &str) -> Option<String> {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

    if stored.is_empty() {
        return None;
    }
    if let Some(rest) = stored.strip_prefix("plain:") {
        return STANDARD
            .decode(rest)
            .ok()
            .and_then(|b| String::from_utf8(b).ok());
    }
    let encoded = stored.strip_prefix("dpapi:")?;
    let mut encrypted = STANDARD.decode(encoded).ok()?;
    let blob_in = CRYPT_INTEGER_BLOB {
        cbData: encrypted.len() as u32,
        pbData: encrypted.as_mut_ptr(),
    };
    let mut blob_out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &blob_in,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null::<c_void>(),
            std::ptr::null_mut(),
            0,
            &mut blob_out,
        )
    };
    if ok == 0 || blob_out.pbData.is_null() {
        return None;
    }
    let decrypted =
        unsafe { std::slice::from_raw_parts(blob_out.pbData, blob_out.cbData as usize).to_vec() };
    unsafe {
        LocalFree(blob_out.pbData as *mut c_void);
    }
    String::from_utf8(decrypted).ok()
}

#[cfg(not(windows))]
pub fn protect(plain: &str) -> String {
    if plain.is_empty() {
        return String::new();
    }
    format!("plain:{}", STANDARD.encode(plain.as_bytes()))
}

#[cfg(not(windows))]
pub fn unprotect(stored: &str) -> Option<String> {
    let rest = stored.strip_prefix("plain:")?;
    STANDARD
        .decode(rest)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip() {
        let secret = "correct horse battery staple";
        let stored = protect(secret);
        assert!(stored.starts_with("dpapi:"));
        assert!(!stored.contains(secret));
        assert_eq!(unprotect(&stored).as_deref(), Some(secret));
    }

    #[test]
    fn empty_secret_is_empty() {
        assert_eq!(protect(""), "");
        assert_eq!(unprotect(""), None);
    }
}
