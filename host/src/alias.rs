//! Liens au nom neutre pour PostgreSQL, qui lit les chemins dans l'encodage régional de Windows.
//!
//! Sa création de base échoue dès que le programme est sous `C:\Users\Hélène`, et rien ne marche si le nom n'existe pas
//! dans l'encodage de la machine. Un lien sous `C:\ProgramData`, réservé à ce compte, remplace alors le vrai chemin.

use crate::access;
use crate::language::pick;
use crate::layout::Layout;
use crate::process::{Launch, environment};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn folder(layout: &Layout) -> io::Result<PathBuf> {
  let base = std::env::var_os("ProgramData").ok_or_else(|| io::Error::other(pick(
    "ProgramData absent",
    "ProgramData is missing",
  )))?;
  Ok(Path::new(&base).join(layout.instance()))
}

/// Rend `path` tel quel s'il est lisible par tous les programmes, sinon un lien `name` qui y mène.
pub fn plain(layout: &Layout, path: &Path, name: &str) -> io::Result<PathBuf> {
  if path.to_str().is_some_and(str::is_ascii) {
    return Ok(path.to_owned());
  }
  let folder = folder(layout)?;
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
  // `mklink /J` : une jonction ne demande aucun droit particulier, contrairement à un lien symbolique.
  let shell = std::env::var_os("ComSpec").unwrap_or_else(|| r"C:\Windows\System32\cmd.exe".into());
  let args = ["/d".into(), "/c".into(), "mklink".into(), "/J".into(), link.clone().into(), path.into()];
  Launch { program: shell.into(), args: args.to_vec(), folder: &folder, env: environment(&folder, &[]), jobs: &[], low_priority: false }
    .run(Duration::from_secs(20))?;
  Ok(link)
}

/// Retire les liens de cette installation, sans toucher à ce qu'ils désignent.
pub fn remove(layout: &Layout) -> io::Result<()> {
  let folder = folder(layout)?;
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
    let root = std::env::temp_dir().join(format!("vitrine-lien-{}", std::process::id()));
    let layout = Layout { root: root.clone(), data: root.join("données"), version: "1".into() };
    let (first, second) = (root.join("été ł 1"), root.join("été ł 2"));
    for (path, text) in [(&first, "un"), (&second, "deux")] {
      fs::create_dir_all(path).unwrap();
      fs::write(path.join("contenu"), text).unwrap();
    }
    assert_eq!(plain(&layout, Path::new(r"C:\Windows"), "x").unwrap(), Path::new(r"C:\Windows"));
    for (path, text) in [(&first, "un"), (&first, "un"), (&second, "deux")] {
      let link = plain(&layout, path, "essai").unwrap();
      assert!(link.to_str().unwrap().is_ascii());
      assert_eq!(fs::read_to_string(link.join("contenu")).unwrap(), text);
    }
    remove(&layout).unwrap();
    assert!(first.join("contenu").exists() && second.join("contenu").exists() && !folder(&layout).unwrap().exists());
    fs::remove_dir_all(&root).unwrap();
  }
}