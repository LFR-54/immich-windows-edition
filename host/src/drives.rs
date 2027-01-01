//! Drives of the computer. Immich goes easy on those read over the network: shares, clouds mounted by RaiDrive…

use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::core::HSTRING;

/// Letters of the physical drives, in a row: `AC`. Any other drive is remote, even if it only shows up later:
/// RaiDrive often mounts its own after sign-in.
///
/// Only the name Windows gives to each letter is looked up: nothing is read on the drives.
pub fn local() -> String {
  letters(device)
}

fn letters(device: impl Fn(char) -> Option<String>) -> String {
  let physical = |name: Option<String>| name.is_some_and(|name| name.starts_with(r"\Device\HarddiskVolume"));
  let is_local = |letter: &char| {
    let name = device(*letter);
    // `subst` gives a letter to a folder: what matters is the drive of that folder.
    let folder = name.as_deref().and_then(|name| name.strip_prefix(r"\??\")?.split_once(r":\"));
    match folder.and_then(|(disk, _)| disk.chars().next()) {
      Some(disk) => physical(device(disk)),
      None => physical(name),
    }
  };
  ('A'..='Z').filter(is_local).collect()
}

fn device(letter: char) -> Option<String> {
  let mut names = [0; 1024];
  // SAFETY: the buffer is passed with its length and the name is a valid null-terminated string.
  let length = unsafe { QueryDosDeviceW(&HSTRING::from(format!("{letter}:")), Some(&mut names)) } as usize;
  // A list of names, each closed by a zero: the first is the one in force.
  let first = names[..length].split(|unit| *unit == 0).next().filter(|name| !name.is_empty())?;
  Some(String::from_utf16_lossy(first))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_physical_disks_are_local() {
    let name = |letter| {
      Some(match letter {
        'A' => r"\Device\HarddiskVolume7",
        'C' => r"\Device\HarddiskVolume3",
        'D' => r"\Device\CdRom0",
        // Network share, drive mounted by RaiDrive.
        'N' => r"\Device\LanmanRedirector\;N:000000000001234a\nas\photos",
        'W' => r"\Device\Volume{21fe326c-03e3-11f2-be9a-e50c4dd59e1c}",
        // Folders shown by `subst`: of a drive, of a remote drive, of a share.
        'R' => r"\??\C:\Photos",
        'S' => r"\??\W:\Photos",
        'T' => r"\??\UNC\nas\photos",
        _ => return None,
      })
      .map(str::to_owned)
    };
    assert_eq!(letters(name), "ACR");
  }

  #[test]
  fn the_disk_of_windows_is_local() {
    let system = std::env::var("SystemDrive").unwrap();
    assert!(local().contains(&system[..1]), "{}", local());
  }
}
