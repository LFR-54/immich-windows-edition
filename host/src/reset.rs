//! Starting Immich again from scratch: accounts, albums, faces, thumbnails and conversions are erased.
//!
//! The photos sent to Immich go to a dated folder, unless the user wanted to erase them too. The external libraries and the
//! backups are never touched. What has to be done is written in `config\reset.json` first: after a power cut, the next start
//! takes it up where it was.

use crate::files;
use crate::json;
use crate::language::pick;
use crate::layout::Layout;
use crate::settings::{Settings, Web};
use crate::store::{self, FOLDERS, MEDIA};
use crate::{logs, mover};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Folders of `media` whose content Immich cannot make again.
const PHOTOS: [&str; 2] = ["upload", "library"];

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Order {
  /// Name of the folder where the old files go.
  aside: String,
  keep_photos: bool,
  settings: bool,
}

/// Where the old files are now.
#[derive(Debug, Default, PartialEq)]
pub struct Kept {
  pub photos: Option<PathBuf>,
  /// In the remote storage, where nothing is erased.
  pub far: Option<PathBuf>,
}

fn note(layout: &Layout) -> PathBuf {
  layout.dir("config").join("reset.json")
}

pub fn pending(layout: &Layout) -> bool {
  note(layout).exists()
}

/// Commits to starting again. From here on, `finish` goes to the end, whatever happens.
pub fn begin(layout: &Layout, keep_photos: bool, settings: bool) -> io::Result<()> {
  let aside = format!("photos-{}", logs::timestamp().replace(':', "").replace(' ', "_"));
  json::save(&note(layout), &Order { aside, keep_photos, settings })
}

/// Does what is left to do, and nothing if nothing was asked for. Can be replayed.
pub fn finish(layout: &Layout) -> io::Result<Option<Kept>> {
  let Some(Order { aside, keep_photos, settings }) = json::load(&note(layout))? else { return Ok(None) };
  let current = Settings::load(layout)?;
  let mut kept = Kept::default();
  // First, because it is the only part that depends on a drive that may be absent. A change of name is immediate there,
  // where erasing thousands of files would take hours.
  if current.store.folder.is_some() {
    let folder = store::check(&current.store)?;
    let target = folder.join(&aside);
    for name in FOLDERS {
      set_aside(&folder.join(name), &target.join(name))?;
    }
    kept.far = target.exists().then_some(target);
  }
  let (media, target) = (layout.dir(MEDIA), layout.dir(&aside));
  if keep_photos {
    for name in PHOTOS {
      if holds_files(&media.join(name)) {
        set_aside(&media.join(name), &target.join(name))?;
      }
    }
    kept.photos = target.exists().then_some(target);
  }
  for folder in [layout.dir("db"), layout.dir("queue"), media] {
    if folder.exists() {
      files::remove_dir_all(&folder)?;
    }
  }
  let config = layout.dir("config");
  let mut old = vec![config.join("base.creee"), mover::safe_list(layout), mover::wanted(layout), config.join("store.adopted")];
  if settings {
    old.push(config.join("immich.json"));
    // The language, the folder where the backup that precedes this operation is, and the ports: the usual ones may belong
    // to another program of this computer.
    let web = Web { port: current.web.port, ..Web::default() };
    let fresh = Settings { language: current.language, backup: current.backup, ports: current.ports, web, ..Settings::default() };
    fresh.save(layout)?;
    if let Some(folder) = current.store.folder {
      store::forget(&folder);
    }
  }
  for file in old {
    match files::patiently(|| fs::remove_file(&file)) {
      Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
      _ => {}
    }
  }
  layout.create_dirs()?;
  fs::remove_file(note(layout))?;
  Ok(Some(kept))
}

/// Moves a folder, unless this was already done before a cut.
fn set_aside(from: &Path, to: &Path) -> io::Result<()> {
  if !from.try_exists()? || to.try_exists()? {
    return Ok(());
  }
  fs::create_dir_all(to.parent().unwrap_or(to))?;
  files::rename(from, to)
}

/// True if a folder holds more than the marks Immich leaves in it.
fn holds_files(folder: &Path) -> bool {
  let mut folders = vec![folder.to_owned()];
  while let Some(folder) = folders.pop() {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
      match entry.file_type() {
        Ok(kind) if kind.is_dir() => folders.push(entry.path()),
        _ if entry.file_name() != ".immich" => return true,
        _ => {}
      }
    }
  }
  false
}

impl Kept {
  /// What the user should know about their old photos.
  pub fn tell(&self) -> String {
    let mut text = match &self.photos {
      Some(folder) => say!(" Les photos envoyées sont dans {}.", " The photos sent to it are in {}.", folder.display()),
      None => String::new(),
    };
    if let Some(folder) = &self.far {
      text += &say!(
        " Les fichiers du stockage distant sont dans {} : supprimez ce dossier s'il ne vous sert plus.",
        " The files of the remote storage are in {}: delete this folder if you no longer need it.",
        folder.display(),
      );
    }
    format!("{}{text}", pick("Immich repart de zéro.", "Immich starts again from scratch."))
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::files::tests::Folder;

  fn bench(name: &str) -> (Folder, Layout) {
    let folder = Folder::new(&format!("reset-{name}"));
    let layout = Layout { root: folder.0.join("program"), data: folder.0.join("données"), version: "4.0.1.1".into() };
    layout.create_dirs().unwrap();
    for (file, text) in [
      ("db/PG_VERSION", "19"),
      ("queue/appendonly.aof", "jobs"),
      ("media/upload/.immich", ""),
      ("media/upload/camille/ab/photo.jpg", "photo"),
      ("media/library/.immich", ""),
      ("media/thumbs/camille/ab/cd/x_preview.jpeg", "preview"),
      ("config/base.creee", ""),
      ("config/immich.json", "{}"),
      ("backups/2026-01-01_033000_securite/base.dump", "base"),
    ] {
      let path = layout.data.join(file);
      fs::create_dir_all(path.parent().unwrap()).unwrap();
      fs::write(path, text).unwrap();
    }
    let mut settings = Settings::default();
    (settings.web.port, settings.limits.cpu_percent) = (9000, 12);
    settings.backup.keep = 30;
    settings.save(&layout).unwrap();
    (folder, layout)
  }

  #[test]
  fn photos_are_kept_aside_and_the_rest_goes() {
    let (_folder, layout) = bench("keep");
    assert_eq!(finish(&layout).unwrap(), None, "nothing was asked for");
    begin(&layout, true, false).unwrap();
    let kept = finish(&layout).unwrap().unwrap();
    let photos = kept.photos.unwrap();
    assert_eq!(fs::read_to_string(photos.join("upload/camille/ab/photo.jpg")).unwrap(), "photo");
    assert!(!photos.join("library").exists(), "an empty library leaves no folder");
    assert!(!layout.dir("db").exists() && !layout.dir("media").join("thumbs").exists() && !layout.data.join("config/base.creee").exists());
    assert!(layout.data.join("backups/2026-01-01_033000_securite/base.dump").exists());
    assert!(layout.data.join("config/immich.json").exists() && Settings::load(&layout).unwrap().web.port == 9000);
    assert!(!pending(&layout) && finish(&layout).unwrap().is_none());
  }

  #[test]
  fn photos_and_settings_go_only_if_asked() {
    let (_folder, layout) = bench("erase");
    begin(&layout, false, true).unwrap();
    assert_eq!(finish(&layout).unwrap(), Some(Kept::default()));
    assert!(!layout.data.join("media/upload").exists() && !layout.data.join("config/immich.json").exists());
    let settings = Settings::load(&layout).unwrap();
    assert_eq!((settings.web.port, settings.backup.keep), (9000, 30));
    assert_ne!(settings.limits.cpu_percent, 12);
  }

  #[test]
  fn a_reset_cut_short_goes_to_the_end() {
    let (_folder, layout) = bench("cut");
    begin(&layout, true, false).unwrap();
    let held = {
      use std::os::windows::fs::OpenOptionsExt;
      fs::OpenOptions::new().read(true).share_mode(1).open(layout.data.join("db/PG_VERSION")).unwrap()
    };
    assert!(finish(&layout).is_err() && pending(&layout));
    drop(held);
    let kept = finish(&layout).unwrap().unwrap();
    assert!(kept.photos.unwrap().join("upload/camille/ab/photo.jpg").exists());
  }

  #[test]
  fn nothing_starts_while_the_remote_storage_is_absent() {
    let (folder, layout) = bench("far");
    let cloud = folder.0.join("cloud");
    fs::create_dir(&cloud).unwrap();
    let mut settings = Settings::load(&layout).unwrap();
    settings.store = store::choose(&layout, &settings, &cloud, false).unwrap();
    settings.save(&layout).unwrap();
    fs::create_dir_all(cloud.join("upload/camille")).unwrap();
    fs::write(cloud.join("upload/camille/far.jpg"), "far").unwrap();
    let aside = folder.0.join("unplugged");
    fs::rename(&cloud, &aside).unwrap();
    begin(&layout, false, false).unwrap();
    assert!(finish(&layout).unwrap_err().to_string().contains("introuvable"));
    assert!(layout.dir("db").exists() && layout.data.join("media/upload/camille/ab/photo.jpg").exists());
    fs::rename(&aside, &cloud).unwrap();
    let kept = finish(&layout).unwrap().unwrap();
    assert_eq!(fs::read_to_string(kept.far.unwrap().join("upload/camille/far.jpg")).unwrap(), "far");
    assert!(!cloud.join("upload").exists());
    // Still chosen, and ready for the new library.
    assert!(store::check(&Settings::load(&layout).unwrap().store).is_ok());
  }
}
