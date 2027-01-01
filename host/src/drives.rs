//! Lecteurs de la machine. Immich ménage ceux qui se lisent au travers du réseau : partage, cloud monté par RaiDrive…

use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::core::HSTRING;

/// Lettres des disques physiques, à la suite : `AC`. Tout autre lecteur est distant, même s'il n'apparaît que plus tard :
/// RaiDrive monte souvent les siens après l'ouverture de session.
///
/// Seul le nom que Windows donne à chaque lettre est consulté : rien n'est lu sur les lecteurs.
pub fn local() -> String {
  letters(device)
}

fn letters(device: impl Fn(char) -> Option<String>) -> String {
  let physical = |name: Option<String>| name.is_some_and(|name| name.starts_with(r"\Device\HarddiskVolume"));
  let is_local = |letter: &char| {
    let name = device(*letter);
    // `subst` donne une lettre à un dossier : c'est le disque de ce dossier qui compte.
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
  // Une suite de noms, chacun fermé par un zéro : le premier est celui en vigueur.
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
        // Partage réseau, lecteur monté par RaiDrive.
        'N' => r"\Device\LanmanRedirector\;N:000000000001234a\nas\photos",
        'W' => r"\Device\Volume{21fe326c-03e3-11f2-be9a-e50c4dd59e1c}",
        // Dossiers montrés par `subst` : d'un disque, d'un lecteur distant, d'un partage.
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
