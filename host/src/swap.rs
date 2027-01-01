//! Writing on a drive that may not be a disk, without ever losing what was there.
//!
//! A replacement file is written next to the old one, under a name drawn at random, then takes its place. A folder is created
//! new, or not at all. Both are noted in `config\copie.encours` before starting: after a sudden stop, the
//! next copy puts the old file back, or erases the unfinished folder. A name drawn at random proves that they are ours;
//! nothing else is erased.

use crate::backup::{self, MANIFEST};
use crate::files::{patiently, remove_if_empty, rename, same_path, within};
use crate::json;
use crate::language::pick;
use crate::layout::Layout;
use crate::secrets;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub struct Swaps {
  path: PathBuf,
  notes: Notes,
}

/// The last one of each list may be under way. The others wait for a disconnected cloud to come back.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Notes {
  files: Vec<Swap>,
  folders: Vec<Made>,
}

#[derive(Serialize, Deserialize)]
struct Swap {
  to: PathBuf,
  new: PathBuf,
  /// Shelter of the old file, on clouds that do not replace in a single step.
  old: PathBuf,
}

/// Folder of a backup, to be erased if it is left without a manifest.
#[derive(Serialize, Deserialize)]
struct Made {
  path: PathBuf,
  /// File with a name drawn at random, placed in the folder until it is complete: another folder would not have it.
  proof: PathBuf,
}

impl Swaps {
  /// First finishes what a sudden stop left behind. An unreadable note is not an absent one: it may say where the
  /// only copy of a photo is.
  pub fn open(layout: &Layout) -> io::Result<Self> {
    let path = layout.dir("config").join("copie.encours");
    let notes = patiently(|| json::load(&path))
      .map_err(|error| io::Error::new(error.kind(), format!("{} : {error}", path.display())))?
      .unwrap_or_default();
    let mut swaps = Self { path, notes };
    swaps.notes.files.retain(|swap| swap.settle().is_err());
    swaps.notes.folders.retain(|made| made.settle().is_err());
    let _ = swaps.write();
    Ok(swaps)
  }

  fn write(&self) -> io::Result<()> {
    if self.notes.files.is_empty() && self.notes.folders.is_empty() {
      return fs::remove_file(&self.path).or_else(|error| if error.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(error) });
    }
    json::save(&self.path, &self.notes)
  }

  // ----- Files -----

  /// Refuses to write in a place where a replacement is still waiting: the only whole copy may be sheltered next to it.
  pub fn check(&self, to: &Path) -> io::Result<()> {
    if self.notes.files.iter().any(|swap| same_path(&swap.to, to)) { Err(pending()) } else { Ok(()) }
  }

  /// Old files of this folder that are still sheltered: only they matter, a forgotten temporary file is just lost space.
  pub fn sheltered(&self, folder: &Path) -> Vec<PathBuf> {
    let waiting = self.notes.files.iter().filter(|swap| within(&swap.to, folder) && !matches!(swap.old.try_exists(), Ok(false)));
    waiting.map(|swap| swap.old.clone()).collect()
  }

  /// Temporary file that will replace `to`. To be concluded with `publish`, then `tidy` in every case.
  pub fn begin(&mut self, to: &Path) -> io::Result<File> {
    self.check(to)?;
    let name = unique()?;
    let beside = |end: &str| to.with_file_name(format!("{name}.{end}"));
    let (new, old) = (beside("nouveau"), beside("ancien"));
    self.notes.files.push(Swap { to: to.to_owned(), new: new.clone(), old });
    self.write()?;
    File::create_new(new)
  }

  /// Gives the temporary file, complete and closed, the name of the file to replace.
  pub fn publish(&self) -> io::Result<()> {
    self.notes.files.last().map_or(Ok(()), Swap::publish)
  }

  /// Concludes the last replacement. If this is not possible, it waits for the next copy.
  pub fn tidy(&mut self) {
    if self.notes.files.last().is_some_and(|swap| swap.settle().is_ok()) {
      self.notes.files.pop();
      let _ = self.write();
    }
  }

  // ----- Folders -----

  /// Creates the folder of a backup, to be concluded with `close_folder`. An error if it already exists, whoever it belongs
  /// to. Empty, it is nobody's: a cut left it behind, and it would block this backup forever.
  pub fn make_folder(&mut self, path: &Path) -> io::Result<()> {
    let _ = remove_if_empty(path);
    let made = Made { path: path.to_owned(), proof: path.join(format!("{}.encours", unique()?)) };
    let proof = made.proof.clone();
    self.notes.folders.push(made);
    let result = self.write().and_then(|()| fs::create_dir(path)).and_then(|()| {
      // Never empty: some clouds do not upload a file without content.
      File::create_new(&proof).and_then(|mut file| file.write_all(b"Copie en cours. Copy in progress.\n")).inspect_err(|_| {
        let _ = fs::remove_file(&proof);
        let _ = fs::remove_dir(path);
      })
    });
    if result.is_err() {
      self.notes.folders.pop();
      let _ = self.write();
    }
    result
  }

  /// Complete, it keeps only the backup; unfinished, it is erased. What could not be waits for the next copy.
  pub fn close_folder(&mut self) {
    if self.notes.folders.last().is_some_and(|made| made.settle().is_ok()) {
      self.notes.folders.pop();
      let _ = self.write();
    }
  }
}

impl Swap {
  fn publish(&self) -> io::Result<()> {
    rename(&self.new, &self.to).or_else(|error| {
      if !self.to.try_exists()? {
        return Err(error);
      }
      // The old one waits next to it: if the new one still does not go through, `settle` puts it back.
      rename(&self.to, &self.old)?;
      rename(&self.new, &self.to)
    })
  }

  /// Leaves only the wanted file, the old one or the new one. An error: this will have to be taken up again.
  /// A cloud that does not answer is not an absent file, hence `try_exists`.
  fn settle(&self) -> io::Result<()> {
    answers(&self.to)?;
    let remove = |path: &Path| patiently(|| fs::remove_file(path));
    match (self.to.try_exists()?, self.old.try_exists()?, self.new.try_exists()?) {
      // Someone else took the place while the old one was sheltered. Nothing says which one to keep.
      (true, true, true) => return Err(io::ErrorKind::AlreadyExists.into()),
      // The new one is in place.
      (true, true, false) => remove(&self.old)?,
      (false, true, _) => rename(&self.old, &self.to)?,
      _ => {}
    }
    if self.new.try_exists()? { remove(&self.new) } else { Ok(()) }
  }
}

impl Made {
  fn settle(&self) -> io::Result<()> {
    answers(&self.path)?;
    if self.proof.try_exists()? {
      // The manifest arrives last: with it, the backup is whole.
      if !self.path.join(MANIFEST).try_exists()? {
        backup::erase(&self.path)?;
      }
      patiently(|| fs::remove_file(&self.proof))?;
    }
    // Created just before the stop, or emptied just now, it is erased. Otherwise it is complete, or someone else's.
    remove_if_empty(&self.path)
  }
}

/// Name that nobody else can have chosen.
fn unique() -> io::Result<String> {
  let mut random = [0; 12];
  secrets::fill(&mut random)?;
  Ok(format!(".iwe-{}", secrets::hex(&random)))
}

/// An error if the folder that holds `path` does not answer.
fn answers(path: &Path) -> io::Result<()> {
  path.parent().map_or(Ok(()), |folder| fs::read_dir(folder).map(drop))
}

/// What prevents writing where `Swaps::check` refuses.
pub fn pending() -> io::Error {
  io::Error::other(pick("un remplacement interrompu attend encore", "an interrupted replacement is still pending"))
}

/// What prevents a backup from arriving when its folder is already taken.
pub fn taken() -> io::Error {
  io::Error::other(pick(
    "un dossier de ce nom est déjà là, sans bordereau lisible",
    "a folder with this name is already there, without a readable manifest",
  ))
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::os::windows::fs::OpenOptionsExt;

  struct Bench {
    root: PathBuf,
    layout: Layout,
    photo: PathBuf,
  }

  impl Bench {
    fn new(name: &str) -> Self {
      let root = std::env::temp_dir().join(format!("vitrine-remplacement-{name}-{}", std::process::id()));
      let _ = fs::remove_dir_all(&root);
      let layout = Layout { root: root.clone(), data: root.join("données"), version: "4.0.1.1".into() };
      layout.create_dirs().unwrap();
      fs::create_dir(root.join("cloud")).unwrap();
      let photo = root.join("cloud/photo.jpg");
      fs::write(&photo, "ancienne").unwrap();
      Self { root, layout, photo }
    }

    fn begin(&self) -> Swaps {
      let mut swaps = Swaps::open(&self.layout).unwrap();
      swaps.begin(&self.photo).unwrap().write_all(b"nouvelle").unwrap();
      swaps
    }

    /// What the folder shows: the content of the photo, and the number of files.
    fn seen(&self) -> (String, usize) {
      (fs::read_to_string(&self.photo).unwrap_or_default(), fs::read_dir(self.root.join("cloud")).unwrap().count())
    }

    fn noted(&self) -> bool {
      self.layout.dir("config").join("copie.encours").exists()
    }
  }

  impl Drop for Bench {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.root);
    }
  }

  #[test]
  fn the_new_file_takes_the_place_of_the_old_one() {
    let bench = Bench::new("simple");
    let mut swaps = bench.begin();
    assert_eq!(bench.seen(), ("ancienne".into(), 2));
    swaps.publish().unwrap();
    swaps.tidy();
    assert_eq!((bench.seen(), bench.noted()), (("nouvelle".into(), 1), false));
  }

  #[test]
  fn a_new_file_that_cannot_be_moved_leaves_the_old_one() {
    let bench = Bench::new("refusal");
    let mut swaps = bench.begin();
    let new = swaps.notes.files[0].new.clone();
    // A cloud that accepts writing and refuses moving.
    let held = fs::OpenOptions::new().read(true).share_mode(3).open(&new).unwrap();
    assert!(swaps.publish().is_err());
    swaps.tidy();
    assert_eq!(bench.seen().0, "ancienne");
    assert!(bench.noted(), "the temporary file is still to be removed");
    drop(held);
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
  }

  #[test]
  fn what_a_power_cut_leaves_is_put_in_order() {
    let bench = Bench::new("cut");
    // Cut while writing.
    drop(bench.begin());
    assert_eq!(bench.seen(), ("ancienne".into(), 2));
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
    // Cut between the two moves of a cloud that does not replace in a single step.
    let swaps = bench.begin();
    fs::rename(&bench.photo, &swaps.notes.files[0].old).unwrap();
    drop(swaps);
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
    // The cloud is disconnected on return: it will be put in order when it comes back.
    drop(bench.begin());
    let (cloud, away) = (bench.root.join("cloud"), bench.root.join("elsewhere"));
    fs::rename(&cloud, &away).unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert!(bench.noted());
    fs::rename(&away, &cloud).unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
  }

  #[test]
  fn nothing_is_written_where_the_old_file_is_still_sheltered() {
    let bench = Bench::new("shelter");
    let swaps = bench.begin();
    let old = swaps.notes.files[0].old.clone();
    fs::rename(&bench.photo, &old).unwrap();
    drop(swaps);
    // When taken up again, the old one is held: it cannot go back to its place.
    let held = fs::OpenOptions::new().read(true).share_mode(3).open(&old).unwrap();
    let mut swaps = Swaps::open(&bench.layout).unwrap();
    assert!(swaps.check(&bench.photo).is_err() && swaps.begin(&bench.photo).is_err() && bench.noted());
    assert!(swaps.check(&bench.root.join("CLOUD/Photo.JPG")).is_err(), "the same file for Windows");
    swaps.tidy();
    drop((swaps, held));
    // Another hand puts a file in this place: none of the three is lost.
    fs::write(&bench.photo, "another's").unwrap();
    assert!(Swaps::open(&bench.layout).unwrap().check(&bench.photo).is_err());
    assert_eq!((bench.seen(), fs::read_to_string(&old).unwrap()), (("another's".into(), 3), "ancienne".into()));
    fs::remove_file(&bench.photo).unwrap();
    assert!(Swaps::open(&bench.layout).unwrap().check(&bench.photo).is_ok());
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
  }

  #[test]
  fn an_unreadable_note_is_not_an_empty_one() {
    let bench = Bench::new("note");
    let swaps = bench.begin();
    fs::rename(&bench.photo, &swaps.notes.files[0].old).unwrap();
    drop(swaps);
    let note = bench.layout.dir("config").join("copie.encours");
    let text = fs::read_to_string(&note).unwrap();
    for share in [0, 4] {
      let held = fs::OpenOptions::new().read(true).share_mode(share).open(&note).unwrap();
      assert!(Swaps::open(&bench.layout).err().unwrap().to_string().contains("copie.encours"));
      drop(held);
    }
    fs::write(&note, "{").unwrap();
    assert!(Swaps::open(&bench.layout).is_err() && note.exists());
    fs::write(&note, text).unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
  }

  #[test]
  fn only_a_folder_we_made_is_erased() {
    let bench = Bench::new("folder");
    let path = bench.root.join("cloud/sauvegarde");
    let started = || {
      let mut swaps = Swaps::open(&bench.layout).unwrap();
      swaps.make_folder(&path).unwrap();
      fs::write(path.join(backup::DUMP), "début").unwrap();
      assert!(swaps.make_folder(&path).is_err(), "it already exists");
      assert!(fs::metadata(&swaps.notes.folders[0].proof).unwrap().len() > 0, "a cloud can ignore an empty file");
      swaps
    };
    let count = || fs::read_dir(&path).map_or(0, Iterator::count);
    // Cut on the way, then concluded without a manifest.
    drop(started());
    Swaps::open(&bench.layout).unwrap();
    assert!(!path.exists() && !bench.noted());
    started().close_folder();
    assert!(!path.exists() && !bench.noted());
    // Another folder has taken its place: it does not have the proof, so it stays.
    drop(started());
    fs::remove_dir_all(&path).unwrap();
    fs::create_dir(&path).unwrap();
    fs::write(path.join(backup::DUMP), "someone else's").unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((count(), bench.noted()), (1, false));
    fs::remove_dir_all(&path).unwrap();
    // A held file: the removal is taken up the next time, and leaves what another hand has put there.
    drop(started());
    fs::write(path.join("desktop.ini"), "").unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(path.join(backup::DUMP)).unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((count(), bench.noted()), (3, true));
    drop(held);
    Swaps::open(&bench.layout).unwrap();
    assert!(count() == 1 && path.join("desktop.ini").exists() && !bench.noted());
    fs::remove_dir_all(&path).unwrap();
    // The folder itself is held, or that of the settings: emptied, it waits, then is erased.
    for (folder, left) in [(path.clone(), 0), (path.join("config"), 2)] {
      drop(started());
      fs::create_dir(path.join("config")).unwrap();
      let held = fs::OpenOptions::new().read(true).share_mode(3).custom_flags(0x0200_0000).open(folder).unwrap();
      Swaps::open(&bench.layout).unwrap();
      assert_eq!((count(), bench.noted()), (left, true));
      drop(held);
      Swaps::open(&bench.layout).unwrap();
      assert!(!path.exists() && !bench.noted());
    }
    // An empty folder left there, which nothing mentions any more, blocks nobody.
    fs::create_dir(&path).unwrap();
    started().close_folder();
    assert!(!path.exists() && !bench.noted());
    // Arrived whole, but the stop came before it was noted.
    drop(started());
    fs::write(path.join(MANIFEST), "{}").unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((count(), bench.noted()), (2, false));
  }
}
