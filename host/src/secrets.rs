//! Internal passwords, drawn at random and encrypted for the Windows account (DPAPI).

use crate::{json, layout::Layout};
use serde::{Deserialize, Serialize};
use std::io;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
  BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
  CryptUnprotectData,
};
use windows::core::w;

/// One secret per service: a leak of one does not open the others.
#[derive(Clone, Serialize, Deserialize)]
pub struct Secrets {
  /// Administrator of PostgreSQL, reserved to the host.
  pub postgres: String,
  /// Unprivileged account used by Immich.
  pub database: String,
  pub valkey: String,
}

impl Secrets {
  /// Nothing if they are missing or can no longer be read. Windows loses their key when an administrator resets the
  /// password of the session, or when the data moves to another account or computer.
  pub fn load(layout: &Layout) -> io::Result<Option<Self>> {
    let stored: Option<Self> = match json::load(&layout.secrets_file()) {
      // A damaged file will not come back. A busy one will: it must not be replaced.
      Err(error) if error.raw_os_error().is_none() => None,
      stored => stored?,
    };
    Ok(stored.and_then(|stored| stored.map(unprotect).ok()))
  }

  pub fn create(layout: &Layout) -> io::Result<Self> {
    let secrets = Self { postgres: random(24)?, database: random(24)?, valkey: random(24)? };
    json::save(&layout.secrets_file(), &secrets.map(protect)?)?;
    Ok(secrets)
  }

  fn map(&self, change: impl Fn(&str) -> io::Result<String>) -> io::Result<Self> {
    Ok(Self { postgres: change(&self.postgres)?, database: change(&self.database)?, valkey: change(&self.valkey)? })
  }
}

/// Unpredictable hexadecimal text.
fn random(bytes: usize) -> io::Result<String> {
  let mut buffer = vec![0; bytes];
  fill(&mut buffer)?;
  Ok(hex(&buffer))
}

pub fn fill(buffer: &mut [u8]) -> io::Result<()> {
  // SAFETY: the buffer is valid for its whole length.
  Ok(unsafe { BCryptGenRandom(None, buffer, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok()?)
}

fn protect(text: &str) -> io::Result<String> {
  let input = blob(text.as_bytes());
  let mut output = CRYPT_INTEGER_BLOB::default();
  // SAFETY: `input` outlives the call and `output` is released by `take`.
  unsafe {
    CryptProtectData(&input, w!("Immich Windows Edition"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
    Ok(hex(&take(output)))
  }
}

fn unprotect(text: &str) -> io::Result<String> {
  let bytes = unhex(text).ok_or(io::ErrorKind::InvalidData)?;
  let input = blob(&bytes);
  let mut output = CRYPT_INTEGER_BLOB::default();
  // SAFETY: `input` outlives the call and `output` is released by `take`.
  unsafe {
    CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
    String::from_utf8(take(output)).map_err(io::Error::other)
  }
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
  CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() }
}

/// # Safety
/// `blob` must come from a successful DPAPI call and be freed nowhere else.
unsafe fn take(blob: CRYPT_INTEGER_BLOB) -> Vec<u8> {
  unsafe {
    let bytes = std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(blob.pbData.cast())));
    bytes
  }
}

pub fn hex(bytes: &[u8]) -> String {
  bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
  if !text.is_ascii() || !text.len().is_multiple_of(2) {
    return None;
  }
  (0..text.len()).step_by(2).map(|index| u8::from_str_radix(&text[index..index + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::fs;

  #[test]
  fn a_protected_secret_comes_back_and_never_shows() {
    let secret = random(24).unwrap();
    assert_eq!(secret.len(), 48);
    assert_ne!(secret, random(24).unwrap());
    let stored = protect(&secret).unwrap();
    assert!(!stored.contains(&secret));
    assert_eq!(unprotect(&stored).unwrap(), secret);
    assert!(unprotect("zz").is_err() && unprotect("é").is_err() && unprotect("00ff").is_err());
  }

  #[test]
  fn unreadable_secrets_count_as_missing_but_a_busy_file_does_not() {
    let root = std::env::temp_dir().join(format!("vitrine-secrets-{}", std::process::id()));
    let layout = Layout { data: root.clone(), root: root.clone(), version: String::new() };
    fs::create_dir_all(layout.dir("config")).unwrap();
    let file = layout.secrets_file();
    assert!(Secrets::load(&layout).unwrap().is_none());
    let created = Secrets::create(&layout).unwrap();
    assert_eq!(Secrets::load(&layout).unwrap().unwrap().database, created.database);
    // A single digit changed, and Windows refuses: this is also what another account sees.
    let mut stored: Secrets = json::load(&file).unwrap().unwrap();
    let last = if stored.valkey.pop() == Some('0') { '1' } else { '0' };
    stored.valkey.push(last);
    json::save(&file, &stored).unwrap();
    assert!(Secrets::load(&layout).unwrap().is_none());
    fs::write(&file, "{").unwrap();
    assert!(Secrets::load(&layout).unwrap().is_none());
    // A folder in place of the file: Windows refuses to open it, like a busy file.
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    assert!(Secrets::load(&layout).is_err());
    fs::remove_dir_all(root).unwrap();
  }
}
