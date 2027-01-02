//! Neutral-name links for PostgreSQL, which reads paths in the regional encoding of Windows.
//!
//! Creating its database fails as soon as the program is under `C:\Users\Hélène`, and nothing works if the name does not
//! exist in the computer's encoding. A link under `C:\ProgramData`, reserved to this account, then replaces the real path.

use crate::access;
use crate::language::pick;
use crate::layout::Layout;
use crate::process::{Launch, environment};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn folder(instance: &str) -> io::Result<PathBuf> {
  let base = std::env::var_os("ProgramData").ok_or_else(|| io::Error::other(pick(
    "ProgramData absent",
    "ProgramData is missing",
  )))?;
  Ok(Path::new(&base).join(instance))
}

/// Returns `path` as is if every program can read it, otherwise a link called `name` that leads to it.
pub fn plain(layout: &Layout, path: &Path, name: &str) -> io::Result<PathBuf> {
  if path.to_str().is_some_and(str::is_ascii) {
    return Ok(path.to_owned());
  }
  let folder = folder(&layout.instance())?;
  if !folder.exists() {
    access::create_private_dir(&folder)?;
  }
  if !access::owned_by_user(&folder)? {
    return Err(io::Error::other(say!(
      "{} appartient à un autre compte",
      "{} belongs to another account",
      folder.display(),
    )));
  }
  let link = folder.join(name);
  if fs::read_link(&link).is_ok_and(|target| target == path) {
    return Ok(link);
  }
  if link.symlink_metadata().is_ok() {
    fs::remove_dir(&link)?;
  }
  // `mklink /J`: a junction needs no special right, unlike a symbolic link.
  let shell = std::env::var_os("ComSpec").unwrap_or_else(|| r"C:\Windows\System32\cmd.exe".into());
  let args = ["/d".into(), "/c".into(), "mklink".into(), "/J".into(), link.clone().into(), path.into()];
  Launch { program: shell.into(), args: args.to_vec(), folder: &folder, env: environment(&folder, &[]), jobs: &[], low_priority: false }
    .run(Duration::from_secs(20))?;
  Ok(link)
}

/// Removes the links of this installation, without touching what they point to.
pub fn remove(instance: &str) -> io::Result<()> {
  let folder = folder(instance)?;
  for link in fs::read_dir(&folder).into_iter().flatten().flatten() {
    fs::remove_dir(link.path())?;
  }
  match fs::remove_dir(&folder) {
    Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
    _ => Ok(()),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_a_path_with_accents_gets_a_link_and_the_link_follows_its_target() {
    let root = std::env::temp_dir().join(format!("iwe-lien-{}", std::process::id()));
    let layout = Layout { root: root.clone(), data: root.join("données"), version: "1".into() };
    let (first, second) = (root.join("été ł 1"), root.join("été ł 2"));
    for (path, text) in [(&first, "one"), (&second, "two")] {
      fs::create_dir_all(path).unwrap();
      fs::write(path.join("contenu"), text).unwrap();
    }
    assert_eq!(plain(&layout, Path::new(r"C:\Windows"), "x").unwrap(), Path::new(r"C:\Windows"));
    for (path, text) in [(&first, "one"), (&first, "one"), (&second, "two")] {
      let link = plain(&layout, path, "test").unwrap();
      assert!(link.to_str().unwrap().is_ascii());
      assert_eq!(fs::read_to_string(link.join("contenu")).unwrap(), text);
    }
    remove(&layout.instance()).unwrap();
    assert!(first.join("contenu").exists() && second.join("contenu").exists() && !folder(&layout.instance()).unwrap().exists());
    fs::remove_dir_all(&root).unwrap();
  }
}