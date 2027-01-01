//! Démarrage à l'ouverture de session, sans droits d'administrateur.

use crate::product;
use std::io;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows::Win32::System::Registry::{
  HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Choix de l'utilisateur dans le Gestionnaire des tâches ou les Paramètres de Windows.
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

fn command() -> io::Result<String> {
  Ok(format!("\"{}\" --background", std::env::current_exe()?.display()))
}

/// Vrai si ce programme-ci est inscrit. Une autre copie peut occuper la place.
pub fn registered() -> bool {
  let mut text = [0u16; 1024];
  let mut size = std::mem::size_of_val(&text) as u32;
  // SAFETY: the size matches the buffer, and Windows always ends the text with a null character.
  let read = unsafe {
    RegGetValueW(HKEY_CURRENT_USER, RUN, &HSTRING::from(product::NAME), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size))
  };
  let end = text.iter().position(|unit| *unit == 0).unwrap_or(text.len());
  read.is_ok() && command().is_ok_and(|command| command.to_lowercase() == String::from_utf16_lossy(&text[..end]).to_lowercase())
}

/// Vrai si Windows lance ce programme : son Gestionnaire des tâches désactive sans désinscrire.
pub fn enabled() -> bool {
  let mut choice = [0u8; 64];
  let mut size = choice.len() as u32;
  // SAFETY: the size matches the buffer.
  let read = unsafe {
    RegGetValueW(
      HKEY_CURRENT_USER,
      APPROVED,
      &HSTRING::from(product::NAME),
      RRF_RT_REG_BINARY,
      None,
      Some(choice.as_mut_ptr().cast()),
      Some(&mut size),
    )
  };
  registered() && !(read.is_ok() && is_refused(&choice[..size as usize]))
}

/// Un premier octet impair veut dire « désactivé ».
fn is_refused(choice: &[u8]) -> bool {
  choice.first().is_some_and(|state| state & 1 == 1)
}

pub fn set(enabled: bool) -> io::Result<()> {
  // Un ancien « désactivé » l'emporterait sur l'inscription, et n'a plus d'objet sans elle.
  forget(APPROVED)?;
  if !enabled {
    return forget(RUN);
  }
  let wide: Vec<u16> = command()?.encode_utf16().chain([0]).collect();
  // SAFETY: the size covers the string and its terminator.
  unsafe {
    let name = HSTRING::from(product::NAME);
    RegSetKeyValueW(HKEY_CURRENT_USER, RUN, &name, REG_SZ.0, Some(wide.as_ptr().cast()), (wide.len() * 2) as u32)
  }
  .ok()
  .map_err(Into::into)
}

fn forget(key: PCWSTR) -> io::Result<()> {
  // SAFETY: both names are valid null-terminated strings.
  let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, &HSTRING::from(product::NAME)) };
  if [ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND].contains(&result) { Ok(()) } else { result.ok().map_err(Into::into) }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn an_odd_first_byte_means_disabled() {
    assert!(is_refused(&[3, 0, 0, 0, 0x10, 0x20, 0, 0, 0, 0, 0, 0]));
    assert!(!is_refused(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    assert!(!is_refused(&[]));
  }
}
