//! Remote storage: a folder of the user's choice, often a cloud mounted by RaiDrive, where the library lives. This
//! computer only keeps a cache of it.
//!
//! Immich always writes here, in `media`. A finished file is sent to the same place in the chosen folder and read again
//! there (`mover.rs`); only then may it leave the cache. The database does not know it: Immich looks for a file here
//! first, then there (`server/src/utils/windows-store.ts`).
//!
//! A mark in the chosen folder carries the identifier of this library. Without it, a cloud that is not mounted, or a
//! letter given to another drive, would look like a library without photos.

use crate::language::pick;
use crate::layout::Layout;
use crate::settings::{Settings, Store};
use crate::{backup, files, json, product, secrets};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const MEDIA: &str = "media";
const MARK: &str = ".immich-windows-edition-store.json";
/// Folders of `media` that live in the remote storage, in whole or in part.
pub const FOLDERS: [&str; 4] = ["upload", "library", "encoded-video", "thumbs"];

/// What a file is for Immich. Small thumbnails, faces, profiles and live playback stay on this computer.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind {
  /// Photo or video sent to Immich, or its sidecar.
  Original,
  /// Converted video.
  Video,
  /// Large preview. The last to leave the cache: it is what one looks at.
  Preview,
}

/// Kind of a file of `media`, given by its path with `/`. The same rules as `STORED` in `windows-store.ts`.
pub fn kind(name: &str) -> Option<Kind> {
  let parts: Vec<&str> = name.split('/').collect();
  if parts.len() < 3 || parts.iter().any(|part| part.is_empty() || *part == "..") {
    return None;
  }
  let (top, file) = (parts[0].to_ascii_lowercase(), parts[parts.len() - 1].to_ascii_lowercase());
  // Being written by the server.
  if file.ends_with(".partiel") {
    return None;
  }
  let sharded = || parts.len() == 5 && parts[2].chars().count() == 2 && parts[3].chars().count() == 2;
  match top.as_str() {
    "upload" | "library" => Some(Kind::Original),
    "encoded-video" if sharded() && file.ends_with(".mp4") && file.len() > 4 => Some(Kind::Video),
    "thumbs" if sharded() => {
      let (stem, end) = file.rsplit_once('.')?;
      let stem = stem.strip_suffix("_edited").unwrap_or(stem);
      let large = ["_preview", "_fullsize"].iter().any(|size| stem.strip_suffix(size).is_some_and(|id| !id.is_empty()));
      (large && !end.is_empty() && end.bytes().all(|byte| byte.is_ascii_alphanumeric())).then_some(Kind::Preview)
    }
    _ => None,
  }
}

/// True for the notes Immich keeps next to a photo. They are sent, but never leave this computer: Immich writes in them.
pub fn is_sidecar(name: &str) -> bool {
  name.len() > 4 && name.as_bytes()[name.len() - 4..].eq_ignore_ascii_case(b".xmp")
}

/// Path of a file of `media`, with `/`, as the database writes it: `C:/…/media/upload/…`.
pub fn inside<'a>(path: &'a str, media: &str) -> Option<&'a str> {
  let (start, rest) = path.split_at_checked(media.len())?;
  let rest = rest.strip_prefix('/')?;
  (start.eq_ignore_ascii_case(media)).then_some(rest)
}

#[derive(Serialize, Deserialize)]
struct Mark {
  id: String,
}

fn read_mark(folder: &Path) -> io::Result<Option<String>> {
  Ok(json::load::<Mark>(&folder.join(MARK))?.map(|mark| mark.id))
}

/// An error if this folder is not there, or is not the one of this library.
pub fn check(store: &Store) -> io::Result<PathBuf> {
  let folder = store.folder.clone().ok_or_else(|| io::Error::other(pick("aucun dossier n'est choisi", "no folder is chosen")))?;
  match read_mark(&folder) {
    Ok(Some(id)) if id == store.id => Ok(folder),
    Ok(Some(_)) => Err(unreachable(say!(
      "{} contient la photothèque d'une autre installation",
      "{} holds the library of another installation",
      folder.display(),
    ))),
    Ok(None) => Err(unreachable(say!("{} est introuvable", "{} cannot be found", folder.display()))),
    Err(error) => Err(unreachable(say!("{} ne répond pas ({error})", "{} does not answer ({error})", folder.display()))),
  }
}

/// The folder is free again. A mark that stays only leads to a question.
pub fn forget(folder: &Path) {
  let _ = fs::remove_file(folder.join(MARK));
}

fn unreachable(text: String) -> io::Error {
  io::Error::new(io::ErrorKind::NotConnected, text)
}

/// Why a folder is not taken at once.
#[derive(Debug, PartialEq)]
pub enum Refusal {
  /// It holds the library of an installation: the user says whether it is theirs.
  Occupied(PathBuf),
  Other(String),
}

impl From<io::Error> for Refusal {
  fn from(error: io::Error) -> Self {
    Refusal::Other(error.to_string())
  }
}

/// Prepares the chosen folder and returns what to write in the settings. Next to other files, the library gets a folder of
/// its own. `adopt`: take over the library already there, after a reinstallation.
pub fn choose(layout: &Layout, settings: &Settings, chosen: &Path, adopt: bool) -> Result<Store, Refusal> {
  suitable(layout, settings, chosen).map_err(Refusal::Other)?;
  if !chosen.is_dir() {
    return Err(Refusal::Other(say!("{} est introuvable.", "{} cannot be found.", chosen.display())));
  }
  let mut folder = chosen.to_owned();
  let mut mark = read_mark(&folder)?;
  if mark.is_none() && !is_free(&folder)? {
    folder.push(product::NAME);
    if folder.is_dir() {
      mark = read_mark(&folder)?;
      if mark.is_none() && !is_free(&folder)? {
        return Err(Refusal::Other(say!(
          "{} contient déjà d'autres fichiers. Choisissez un dossier vide.",
          "{} already holds other files. Choose an empty folder.",
          folder.display(),
        )));
      }
    }
  }
  let id = match mark {
    Some(id) if adopt || id == settings.store.id => id,
    Some(_) => return Err(Refusal::Occupied(folder)),
    None => {
      let mut random = [0; 16];
      secrets::fill(&mut random)?;
      let id = secrets::hex(&random);
      fs::create_dir_all(&folder)?;
      // Not through a temporary file: some clouds cannot replace one by another.
      fs::write(folder.join(MARK), format!("{}\n", serde_json::json!(Mark { id: id.clone() })))?;
      id
    }
  };
  let store = Store { folder: Some(folder), id, returning: false, ..settings.store.clone() };
  check(&store)?;
  Ok(store)
}

/// Refuses a folder that would contain what it is meant to shelter.
pub fn suitable(layout: &Layout, settings: &Settings, folder: &Path) -> Result<(), String> {
  if !folder.is_absolute() {
    return Err(pick("Le dossier doit être un chemin complet.", "The folder must be a full path.").into());
  }
  let others = [Some(layout.data.clone()), Some(layout.root.clone()), Some(backup::folder(layout, settings)), settings.copy.folder.clone()];
  if others.iter().flatten().any(|other| files::overlap(folder, other)) {
    return Err(pick(
      "Choisissez un dossier séparé de ceux du programme, des données, des sauvegardes et de la copie.",
      "Choose a folder separate from those of the program, the data, the backups and the copy.",
    ).into());
  }
  Ok(())
}

/// True for a folder that holds nothing of the user. Windows and some clouds put their own files in it.
fn is_free(folder: &Path) -> io::Result<bool> {
  const OTHERS: [&str; 4] = ["desktop.ini", "$recycle.bin", "system volume information", ".ds_store"];
  for entry in fs::read_dir(folder)? {
    if !OTHERS.contains(&entry?.file_name().to_string_lossy().to_lowercase().as_str()) {
      return Ok(false);
    }
  }
  // The root of a drive is everyone's.
  Ok(folder.parent().is_some())
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::files::tests::Folder;

  #[test]
  fn only_what_is_heavy_and_finished_leaves_this_computer() {
    for (name, expected) in [
      ("upload/camille/ab/cd/photo.rw2", Some(Kind::Original)),
      ("upload/camille/ab/cd/photo.rw2.xmp", Some(Kind::Original)),
      ("library/camille/2026/été.jpg", Some(Kind::Original)),
      ("encoded-video/camille/ab/cd/vidéo.MP4", Some(Kind::Video)),
      ("thumbs/camille/ab/cd/id_preview.jpeg", Some(Kind::Preview)),
      ("thumbs/camille/ab/cd/id_fullsize_edited.webp", Some(Kind::Preview)),
      ("thumbs/camille/ab/cd/id_thumbnail.webp", None),
      ("thumbs/camille/ab/cd/id.jpeg", None),
      ("encoded-video/camille/ab/cd/live/0/segment.m4s", None),
      ("encoded-video/camille/ab/cd/vidéo.mp4.partiel", None),
      ("library/camille/2026/été.jpg.partiel", None),
      ("profile/camille/photo.jpg", None),
      ("backups/base.sql.gz", None),
      ("upload/.immich", None),
      ("upload/../library/x.jpg", None),
    ] {
      assert_eq!(kind(name), expected, "{name}");
    }
    assert!(is_sidecar("upload/a/b.XMP") && !is_sidecar("a.jpg") && !is_sidecar("é"));
    assert_eq!(inside("c:/Données/media/upload/a/b.jpg", "C:/Données/media"), Some("upload/a/b.jpg"));
    assert!(inside("C:/Données/media2/a", "C:/Données/media").is_none() && inside("é", "C:/a").is_none());
  }

  fn bench(folder: &Folder) -> (Layout, Settings) {
    let root = &folder.0;
    let layout = Layout { root: root.join("program"), data: root.join("données"), version: "4.0.1.1".into() };
    layout.create_dirs().unwrap();
    fs::create_dir(root.join("cloud")).unwrap();
    (layout, Settings::default())
  }

  #[test]
  fn an_empty_folder_is_taken_and_recognised() {
    let folder = Folder::new("store-empty");
    let (layout, settings) = bench(&folder);
    let store = choose(&layout, &settings, &folder.0.join("cloud"), false).unwrap();
    assert_eq!(check(&store).unwrap(), folder.0.join("cloud"));
    // Chosen again by the same installation, then seen by another one.
    let mine = Settings { store: store.clone(), ..Settings::default() };
    assert!(choose(&layout, &mine, &folder.0.join("cloud"), false).unwrap() == store);
    assert_eq!(choose(&layout, &settings, &folder.0.join("cloud"), false).err(), Some(Refusal::Occupied(folder.0.join("cloud"))));
    assert_eq!(choose(&layout, &settings, &folder.0.join("cloud"), true).unwrap().id, store.id);
    // Another library under the same letter, then no cloud at all.
    fs::write(folder.0.join("cloud").join(MARK), r#"{"id":"another"}"#).unwrap();
    assert_eq!(check(&store).unwrap_err().kind(), io::ErrorKind::NotConnected);
    fs::remove_dir_all(folder.0.join("cloud")).unwrap();
    assert!(check(&store).unwrap_err().to_string().contains("introuvable"));
  }

  #[test]
  fn next_to_other_files_the_library_gets_its_own_folder() {
    let folder = Folder::new("store-shared");
    let (layout, settings) = bench(&folder);
    let cloud = folder.0.join("cloud");
    fs::write(cloud.join("desktop.ini"), "").unwrap();
    fs::write(cloud.join("holidays.jpg"), "someone else's").unwrap();
    let store = choose(&layout, &settings, &cloud, false).unwrap();
    assert_eq!(store.folder.as_deref(), Some(cloud.join(product::NAME).as_path()));
    assert!(!cloud.join(MARK).exists());
    // That name is taken by something else.
    fs::remove_file(cloud.join(product::NAME).join(MARK)).unwrap();
    fs::write(cloud.join(product::NAME).join("note.txt"), "").unwrap();
    assert!(matches!(choose(&layout, &settings, &cloud, true), Err(Refusal::Other(_))));
  }

  #[test]
  fn a_folder_that_overlaps_ours_is_refused() {
    let folder = Folder::new("store-overlap");
    let (layout, mut settings) = bench(&folder);
    settings.copy.folder = Some(folder.0.join("copie"));
    for name in ["données", "DONNÉES\\media", ".", "copie\\ici"] {
      assert!(suitable(&layout, &settings, &folder.0.join(name)).is_err(), "{name}");
    }
    assert!(suitable(&layout, &settings, Path::new("cloud")).is_err());
    assert_eq!(suitable(&layout, &settings, &folder.0.join("cloud")), Ok(()));
  }
}
