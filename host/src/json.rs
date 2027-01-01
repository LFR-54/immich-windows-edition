//! JSON files written without ever leaving a half-written version.

use crate::files::patiently;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;
use std::sync::Mutex;
use windows::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW};
use windows::core::HSTRING;

pub fn load<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
  match fs::read(path) {
    Ok(bytes) => {
      let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
      serde_json::from_slice(text)
        .map(Some)
        .map_err(|error| io::Error::other(say!(
          "{} est illisible : {error}",
          "{} cannot be read: {error}",
          path.display(),
        )))
    }
    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
    Err(error) => Err(error),
  }
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
  let mut bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
  bytes.push(b'\n');
  replace(path, &bytes)
}

/// Sends a value and its line ending in one go. Written directly to a pipe, it would leave in small pieces, with
/// one system call per number and per quotation mark.
pub fn write_line(mut target: impl Write, value: &Value) -> io::Result<()> {
  target.write_all(format!("{value}\n").as_bytes())
}

/// Replaces a file in a single step: after a cut, either the old one or the new one is there, never a mix.
/// On return, the new one is on the drive.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
  // The temporary file always has the same name: one write at a time.
  static WRITING: Mutex<()> = Mutex::new(());
  let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
  let temporary = path.with_extension("tmp");
  let mut file = File::create(&temporary)?;
  file.write_all(bytes)?;
  file.sync_all()?;
  drop(file);
  let (from, to) = (HSTRING::from(temporary.as_path()), HSTRING::from(path));
  patiently(|| {
    // SAFETY: both names are valid null-terminated strings.
    let moved = unsafe { MoveFileExW(&from, &to, MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) };
    // The Win32 code, the only one `io::Error` recognizes, takes the sixteen low bits.
    moved.map_err(|error| io::Error::from_raw_os_error(error.code().0 & 0xffff))
  })
}