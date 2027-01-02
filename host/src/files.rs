//! Files that other programs look at too.

use crate::language::pick;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, Path};
use std::time::{Duration, Instant, UNIX_EPOCH};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};

/// Time left for a passing reader to close a file.
const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 5 });
/// "Access denied" and "file in use by another process".
const BUSY: [i32; 2] = [5, 32];
/// Part read at each end of a file to recognise it, without fetching all of it from a cloud.
const EDGE: u64 = 64 << 10;

/// Tries an operation again as long as a file is held elsewhere. Windows refuses to replace, move or erase what an
/// antivirus or a backup is reading: this lasts a moment, and must not make a step fail.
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

/// Removes an empty folder. Any other stays, and so does a link: this is not an error. Windows would refuse by itself, but
/// a cloud sometimes erases a folder with what it contains.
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

/// True for a symbolic link or a junction. A file that its cloud keeps online is not one.
pub fn is_link(path: &Path) -> bool {
  fs::symlink_metadata(path).is_ok_and(|data| data.is_symlink())
}

/// True for a file its owner has protected. Windows would let it be replaced or erased.
pub fn is_read_only(path: &Path) -> bool {
  fs::symlink_metadata(path).is_ok_and(|data| data.permissions().readonly())
}

pub fn read_only(path: &Path) -> io::Error {
  io::Error::other(say!("{} est en lecture seule", "{} is read-only", path.display()))
}

/// Copied like a file, a link would lose what it shows; followed, it would lead to files that are not ours.
pub fn a_link() -> io::Error {
  io::Error::other(pick("lien vers un autre endroit, qui n'est pas suivi", "link to another place, which is not followed"))
}

/// True if `path` is `folder` or is inside it. Only Windows knows which letters are equal regardless of case.
pub fn within(path: &Path, folder: &Path) -> bool {
  let parts = |path: &Path| path.components().filter(|part| *part != Component::CurDir).map(|part| wide(part.as_os_str())).collect::<Vec<_>>();
  let (path, folder) = (parts(path), parts(folder));
  path.len() >= folder.len() && folder.iter().zip(&path).all(|(a, b)| same(a, b))
}

/// True if these two paths are written for the same place.
pub fn same_path(a: &Path, b: &Path) -> bool {
  within(a, b) && within(b, a)
}

/// True if one of these folders is the other or is inside it.
pub fn overlap(a: &Path, b: &Path) -> bool {
  within(a, b) || within(b, a)
}

/// Size and date of a file, in milliseconds since 1970.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mark {
  pub size: u64,
  pub modified: i64,
}

impl Mark {
  /// No file has this date: the one that carries it in a list must be done again.
  pub const NEVER: Self = Self { size: 0, modified: i64::MIN };

  pub fn of(data: &fs::Metadata) -> Self {
    Self { size: data.len(), modified: data.modified().map_or(0, millis) }
  }

  /// Line of a list: `size date path`.
  pub fn line(self, name: &str) -> String {
    format!("{} {} {name}\n", self.size, self.modified)
  }

  /// Reads such a line. One cut by a sudden stop gives nothing.
  pub fn parse(line: &str) -> Option<(String, Self)> {
    let (size, rest) = line.split_once(' ')?;
    let (modified, name) = rest.split_once(' ')?;
    Some((name.to_owned(), Self { size: size.parse().ok()?, modified: modified.parse().ok()? }))
  }
}

/// Start and end of a file of this size.
pub fn edges(path: &Path, size: u64) -> io::Result<(Vec<u8>, Vec<u8>)> {
  let mut file = File::open(path)?;
  let (mut start, mut end) = (Vec::new(), Vec::new());
  (&mut file).take(EDGE).read_to_end(&mut start)?;
  file.seek(SeekFrom::Start(size.saturating_sub(EDGE)))?;
  (&mut file).take(EDGE).read_to_end(&mut end)?;
  Ok((start, end))
}

/// Milliseconds since 1970.
pub fn millis(date: std::time::SystemTime) -> i64 {
  match date.duration_since(UNIX_EPOCH) {
    Ok(after) => after.as_millis() as i64,
    Err(before) => -(before.duration().as_millis() as i64),
  }
}

/// True if these two names mean the same file of a folder.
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
  use std::path::PathBuf;
  use std::sync::mpsc::channel;

  /// New folder, erased at the end of the test.
  pub struct Folder(pub PathBuf);

  impl Folder {
    pub fn new(name: &str) -> Self {
      let path = std::env::temp_dir().join(format!("iwe-{name}-{}", std::process::id()));
      let _ = fs::remove_dir_all(&path);
      fs::create_dir_all(&path).unwrap();
      Self(path)
    }
  }

  impl Drop for Folder {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
    }
  }

  #[test]
  fn a_folder_contains_what_windows_says_it_contains() {
    let within = |path: &str, folder: &str| super::within(Path::new(path), Path::new(folder));
    assert!(within(r"C:\Été\.\ÉCOLE", r"c:\été") && within(r"C:\Été", r"C:\Été\") && within(r"\\NAS\Photos\a", r"\\nas\photos"));
    assert!(!within(r"C:\Été bis", r"C:\Été") && !within(r"C:\", r"C:\Été") && !within(r"D:\Été", r"C:\Été"));
    // The Kelvin sign is not the letter K, even if their small letters are the same.
    assert!(!within("C:\\\u{212A}", r"C:\K") && same_name("Été_QUOTIDIENNE", "été_quotidienne") && !same_name("a", "ab"));
  }

  /// Does `action` while another thread keeps `path` open, as an antivirus would.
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

  /// Starts a Windows tool without its window. This program has no console: each tool would open one on the screen.
  pub fn quiet(program: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let mut command = std::process::Command::new(program);
    command.creation_flags(windows::Win32::System::Threading::CREATE_NO_WINDOW.0);
    command
  }

  /// Creates a junction.
  pub fn link(from: &Path, to: &Path) {
    // `mklink` would take "/" for the start of an option.
    let [from, to] = [from, to].map(|path| path.components().collect::<std::path::PathBuf>());
    let done = quiet("cmd").args(["/d", "/c", "mklink", "/J"]).arg(from).arg(to).output().unwrap();
    assert!(done.status.success(), "{done:?}");
  }

  #[test]
  fn a_passing_reader_only_delays_a_change() {
    let folder = std::env::temp_dir().join(format!("iwe-files-{}", std::process::id()));
    let (inside, moved) = (folder.join("db"), folder.join("db.avant"));
    fs::create_dir_all(&inside).unwrap();
    let file = folder.join("install.json");
    json::save(&file, &1).unwrap();
    while_read(&file, || json::save(&file, &2).unwrap());
    assert_eq!(json::load::<i32>(&file).unwrap(), Some(2));
    fs::write(inside.join("table"), "").unwrap();
    while_read(&inside.join("table"), || rename(&inside, &moved).unwrap());
    assert!(moved.join("table").exists());
    // A real error is reported at once.
    let start = Instant::now();
    assert_eq!(rename(&inside, &moved).unwrap_err().kind(), io::ErrorKind::NotFound);
    assert!(start.elapsed() < Duration::from_secs(1));
    while_read(&moved.join("table"), || remove_dir_all(&folder).unwrap());
    assert!(!folder.exists());
  }
}
