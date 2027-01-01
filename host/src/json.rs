//! Fichiers JSON écrits sans jamais laisser une version à moitié écrite.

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

/// Envoie une valeur et sa fin de ligne en une fois. Écrite directement dans un canal, elle partirait par bribes, à
/// raison d'un appel système par nombre et par guillemet.
pub fn write_line(mut target: impl Write, value: &Value) -> io::Result<()> {
  target.write_all(format!("{value}\n").as_bytes())
}

/// Remplace un fichier d'un seul geste : après une coupure, on trouve l'ancien ou le nouveau, jamais un mélange.
/// Au retour, le nouveau est sur le disque.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
  // Le fichier provisoire porte toujours le même nom : une écriture à la fois.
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
    // Le code Win32, seul reconnu par `io::Error`, occupe les seize bits du bas.
    moved.map_err(|error| io::Error::from_raw_os_error(error.code().0 & 0xffff))
  })
}