//! Fichiers que d'autres programmes regardent aussi.

use crate::language::pick;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path};
use std::time::{Duration, Instant};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};

/// Temps laissé à un lecteur de passage pour refermer un fichier.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });
/// « Accès refusé » et « fichier utilisé par un autre processus ».
const BUSY: [i32; 2] = [5, 32];

/// Recommence une opération tant qu'un fichier est tenu ailleurs. Windows refuse de remplacer, de déplacer ou d'effacer ce
/// qu'un antivirus ou une sauvegarde est en train de lire : cela dure un instant, et ne doit pas faire échouer une étape.
pub fn patiently<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
  let end = Instant::now() + PATIENCE;
  loop {
    match action() {
      Err(error) if error.raw_os_error().is_some_and(|code| BUSY.contains(&code)) && Instant::now() < end => {
        std::thread::sleep(Duration::from_millis(50));
      }
      result => return result,
    }
  }
}

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
  patiently(|| fs::rename(from, to))
}

pub fn remove_dir_all(path: &Path) -> io::Result<()> {
  patiently(|| fs::remove_dir_all(path))
}

/// Retire un dossier vide. Un autre reste, et un lien aussi : ce n'est pas une erreur. Windows refuserait de lui-même, mais
/// un cloud efface parfois un dossier avec ce qu'il contient.
pub fn remove_if_empty(path: &Path) -> io::Result<()> {
  let gone = |error: io::Error| if matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::DirectoryNotEmpty) { Ok(()) } else { Err(error) };
  if is_link(path) {
    return Ok(());
  }
  match fs::read_dir(path).map(|mut entries| entries.next().is_none()) {
    Ok(true) => patiently(|| fs::remove_dir(path)).or_else(gone),
    Ok(false) => Ok(()),
    Err(error) => gone(error),
  }
}

/// Vrai pour un lien symbolique ou une jonction. Un fichier que son cloud garde en ligne n'en est pas un.
pub fn is_link(path: &Path) -> bool {
  fs::symlink_metadata(path).is_ok_and(|data| data.is_symlink())
}

/// Vrai pour un fichier que son propriétaire a protégé. Windows, lui, le laisserait remplacer ou effacer.
pub fn is_read_only(path: &Path) -> bool {
  fs::symlink_metadata(path).is_ok_and(|data| data.permissions().readonly())
}

pub fn read_only(path: &Path) -> io::Error {
  io::Error::other(say!("{} est en lecture seule", "{} is read-only", path.display()))
}

/// Copié comme un fichier, un lien perdrait ce qu'il montre ; suivi, il mènerait à des fichiers qui ne sont pas les nôtres.
pub fn a_link() -> io::Error {
  io::Error::other(pick("lien vers un autre endroit, qui n'est pas suivi", "link to another place, which is not followed"))
}

/// Vrai si `path` est `folder` ou se trouve dedans. Windows seul sait quelles lettres se valent sans leur casse.
pub fn within(path: &Path, folder: &Path) -> bool {
  let parts = |path: &Path| path.components().filter(|part| *part != Component::CurDir).map(|part| wide(part.as_os_str())).collect::<Vec<_>>();
  let (path, folder) = (parts(path), parts(folder));
  path.len() >= folder.len() && folder.iter().zip(&path).all(|(a, b)| same(a, b))
}

/// Vrai si ces deux chemins sont écrits pour le même endroit.
pub fn same_path(a: &Path, b: &Path) -> bool {
  within(a, b) && within(b, a)
}

/// Vrai si ces deux noms désignent le même fichier d'un dossier.
pub fn same_name(a: &str, b: &str) -> bool {
  same(&wide(a.as_ref()), &wide(b.as_ref()))
}

fn same(a: &[u16], b: &[u16]) -> bool {
  // SAFETY: both strings are passed with their length.
  unsafe { CompareStringOrdinal(a, b, true) == CSTR_EQUAL }
}

fn wide(text: &OsStr) -> Vec<u16> {
  text.encode_wide().collect()
}

#[cfg(test)]
pub mod tests {
  use super::*;
  use crate::json;
  use std::fs::File;
  use std::sync::mpsc::channel;

  #[test]
  fn a_folder_contains_what_windows_says_it_contains() {
    let within = |path: &str, folder: &str| super::within(Path::new(path), Path::new(folder));
    assert!(within(r"C:\Été\.\ÉCOLE", r"c:\été") && within(r"C:\Été", r"C:\Été\") && within(r"\\NAS\Photos\a", r"\\nas\photos"));
    assert!(!within(r"C:\Été bis", r"C:\Été") && !within(r"C:\", r"C:\Été") && !within(r"D:\Été", r"C:\Été"));
    // Le signe du kelvin n'est pas la lettre K, même si leurs minuscules se confondent.
    assert!(!within("C:\\\u{212A}", r"C:\K") && same_name("Été_QUOTIDIENNE", "été_quotidienne") && !same_name("a", "ab"));
  }

  /// Fait `action` pendant qu'un autre fil garde `path` ouvert, comme le ferait un antivirus.
  fn while_read(path: &Path, action: impl FnOnce()) {
    let (opened, ready) = channel();
    std::thread::scope(|scope| {
      scope.spawn(move || {
        let _file = File::open(path).unwrap();
        opened.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(400));
      });
      ready.recv().unwrap();
      action();
    });
  }

  /// Lance un outil de Windows sans sa fenêtre. Ce programme n'a pas de console : chaque outil en ouvrirait une à l'écran.
  pub fn quiet(program: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut command = std::process::Command::new(program);
    command.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
    command
  }

  /// Crée une jonction.
  pub fn link(from: &Path, to: &Path) {
    // `mklink` prendrait « / » pour le début d'une option.
    let [from, to] = [from, to].map(|path| path.components().collect::<std::path::PathBuf>());
    let done = quiet("cmd").args(["/d", "/c", "mklink", "/J"]).arg(from).arg(to).output().unwrap();
    assert!(done.status.success(), "{done:?}");
  }

  #[test]
  fn a_passing_reader_only_delays_a_change() {
    let folder = std::env::temp_dir().join(format!("vitrine-fichiers-{}", std::process::id()));
    let (inside, moved) = (folder.join("db"), folder.join("db.avant"));
    fs::create_dir_all(&inside).unwrap();
    let file = folder.join("install.json");
    json::save(&file, &1).unwrap();
    while_read(&file, || json::save(&file, &2).unwrap());
    assert_eq!(json::load::<i32>(&file).unwrap(), Some(2));
    fs::write(inside.join("table"), "").unwrap();
    while_read(&inside.join("table"), || rename(&inside, &moved).unwrap());
    assert!(moved.join("table").exists());
    // Une vraie erreur se dit tout de suite.
    let start = Instant::now();
    assert_eq!(rename(&inside, &moved).unwrap_err().kind(), io::ErrorKind::NotFound);
    assert!(start.elapsed() < Duration::from_secs(1));
    while_read(&moved.join("table"), || remove_dir_all(&folder).unwrap());
    assert!(!folder.exists());
  }
}
