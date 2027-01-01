//! Ce qui s'écrit sur un lecteur qui n'est peut-être pas un disque, sans jamais perdre ce qui y était.
//!
//! Un fichier de remplacement s'écrit à côté de l'ancien, sous un nom tiré au hasard, puis prend sa place. Un dossier se crée
//! neuf, ou pas du tout. Les deux sont notés dans `config\copie.encours` avant de commencer : après un arrêt brutal, la
//! copie suivante remet l'ancien fichier, ou efface le dossier inachevé. Un nom tiré au hasard prouve qu'ils sont à nous ; rien
//! d'autre n'est effacé.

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

/// Le dernier de chaque liste est peut-être en cours. Les autres attendent qu'un cloud déconnecté revienne.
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
  /// Abri de l'ancien fichier, sur les clouds qui ne remplacent pas en un geste.
  old: PathBuf,
}

/// Dossier d'une sauvegarde, à effacer s'il reste sans bordereau.
#[derive(Serialize, Deserialize)]
struct Made {
  path: PathBuf,
  /// Fichier au nom tiré au hasard, posé dans le dossier tant qu'il n'est pas complet : un autre dossier ne l'aurait pas.
  proof: PathBuf,
}

impl Swaps {
  /// Termine d'abord ce qu'un arrêt brutal a laissé. Une note illisible n'est pas une note absente : elle dit peut-être où se
  /// trouve la seule copie d'une photo.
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

  // ----- Fichiers -----

  /// Refuse d'écrire à une place où un remplacement attend encore : la seule copie entière est peut-être à l'abri, à côté.
  pub fn check(&self, to: &Path) -> io::Result<()> {
    if self.notes.files.iter().any(|swap| same_path(&swap.to, to)) { Err(pending()) } else { Ok(()) }
  }

  /// Anciens fichiers de ce dossier encore à l'abri : eux seuls comptent, un provisoire oublié n'est que de la place perdue.
  pub fn sheltered(&self, folder: &Path) -> Vec<PathBuf> {
    let waiting = self.notes.files.iter().filter(|swap| within(&swap.to, folder) && !matches!(swap.old.try_exists(), Ok(false)));
    waiting.map(|swap| swap.old.clone()).collect()
  }

  /// Fichier provisoire qui remplacera `to`. À conclure par `publish`, puis `tidy` dans tous les cas.
  pub fn begin(&mut self, to: &Path) -> io::Result<File> {
    self.check(to)?;
    let name = unique()?;
    let beside = |end: &str| to.with_file_name(format!("{name}.{end}"));
    let (new, old) = (beside("nouveau"), beside("ancien"));
    self.notes.files.push(Swap { to: to.to_owned(), new: new.clone(), old });
    self.write()?;
    File::create_new(new)
  }

  /// Donne au provisoire, complet et refermé, le nom du fichier à remplacer.
  pub fn publish(&self) -> io::Result<()> {
    self.notes.files.last().map_or(Ok(()), Swap::publish)
  }

  /// Conclut le dernier remplacement. S'il ne peut pas l'être, il attend la prochaine copie.
  pub fn tidy(&mut self) {
    if self.notes.files.last().is_some_and(|swap| swap.settle().is_ok()) {
      self.notes.files.pop();
      let _ = self.write();
    }
  }

  // ----- Dossiers -----

  /// Crée le dossier d'une sauvegarde, à conclure par `close_folder`. Une erreur s'il existe déjà, à qui qu'il soit. Vide, il
  /// n'est à personne : une coupure l'a laissé, et il bloquerait cette sauvegarde pour toujours.
  pub fn make_folder(&mut self, path: &Path) -> io::Result<()> {
    let _ = remove_if_empty(path);
    let made = Made { path: path.to_owned(), proof: path.join(format!("{}.encours", unique()?)) };
    let proof = made.proof.clone();
    self.notes.folders.push(made);
    let result = self.write().and_then(|()| fs::create_dir(path)).and_then(|()| {
      // Jamais vide : certains clouds n'envoient pas un fichier sans contenu.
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

  /// Complet, il ne garde que la sauvegarde ; inachevé, il s'efface. Ce qui n'a pas pu l'être attend la prochaine copie.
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
      // L'ancien attend à côté : si le nouveau ne passe toujours pas, `settle` le remet.
      rename(&self.to, &self.old)?;
      rename(&self.new, &self.to)
    })
  }

  /// Ne laisse que le fichier voulu, l'ancien ou le nouveau. Une erreur : il faudra y revenir.
  /// Un cloud qui ne répond pas n'est pas un fichier absent, d'où `try_exists`.
  fn settle(&self) -> io::Result<()> {
    answers(&self.to)?;
    let remove = |path: &Path| patiently(|| fs::remove_file(path));
    match (self.to.try_exists()?, self.old.try_exists()?, self.new.try_exists()?) {
      // Quelqu'un d'autre a pris la place pendant que l'ancien était à l'abri. Rien ne dit lequel garder.
      (true, true, true) => return Err(io::ErrorKind::AlreadyExists.into()),
      // Le nouveau est en place.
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
      // Le bordereau arrive en dernier : avec lui, la sauvegarde est entière.
      if !self.path.join(MANIFEST).try_exists()? {
        backup::erase(&self.path)?;
      }
      patiently(|| fs::remove_file(&self.proof))?;
    }
    // Créé juste avant l'arrêt, ou vidé à l'instant, il s'efface. Sinon il est complet, ou à quelqu'un d'autre.
    remove_if_empty(&self.path)
  }
}

/// Nom que personne d'autre ne peut avoir choisi.
fn unique() -> io::Result<String> {
  let mut random = [0; 12];
  secrets::fill(&mut random)?;
  Ok(format!(".iwe-{}", secrets::hex(&random)))
}

/// Une erreur si le dossier où se trouve `path` ne répond pas.
fn answers(path: &Path) -> io::Result<()> {
  path.parent().map_or(Ok(()), |folder| fs::read_dir(folder).map(drop))
}

/// Ce qui empêche d'écrire là où `Swaps::check` refuse.
pub fn pending() -> io::Error {
  io::Error::other(pick("un remplacement interrompu attend encore", "an interrupted replacement is still pending"))
}

/// Ce qui empêche une sauvegarde d'arriver quand son dossier est déjà pris.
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

    /// Ce que montre le dossier : le contenu de la photo, et le nombre de fichiers.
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
    let bench = Bench::new("refus");
    let mut swaps = bench.begin();
    let new = swaps.notes.files[0].new.clone();
    // Un cloud qui accepte d'écrire et refuse de déplacer.
    let held = fs::OpenOptions::new().read(true).share_mode(3).open(&new).unwrap();
    assert!(swaps.publish().is_err());
    swaps.tidy();
    assert_eq!(bench.seen().0, "ancienne");
    assert!(bench.noted(), "le provisoire reste à retirer");
    drop(held);
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
  }

  #[test]
  fn what_a_power_cut_leaves_is_put_in_order() {
    let bench = Bench::new("coupure");
    // Coupé pendant l'écriture.
    drop(bench.begin());
    assert_eq!(bench.seen(), ("ancienne".into(), 2));
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
    // Coupé entre les deux déplacements d'un cloud qui ne remplace pas en un geste.
    let swaps = bench.begin();
    fs::rename(&bench.photo, &swaps.notes.files[0].old).unwrap();
    drop(swaps);
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
    // Le cloud est déconnecté au retour : il sera remis en ordre quand il reviendra.
    drop(bench.begin());
    let (cloud, away) = (bench.root.join("cloud"), bench.root.join("ailleurs"));
    fs::rename(&cloud, &away).unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert!(bench.noted());
    fs::rename(&away, &cloud).unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((bench.seen(), bench.noted()), (("ancienne".into(), 1), false));
  }

  #[test]
  fn nothing_is_written_where_the_old_file_is_still_sheltered() {
    let bench = Bench::new("abri");
    let swaps = bench.begin();
    let old = swaps.notes.files[0].old.clone();
    fs::rename(&bench.photo, &old).unwrap();
    drop(swaps);
    // À la reprise, l'ancien est tenu : il ne peut pas revenir à sa place.
    let held = fs::OpenOptions::new().read(true).share_mode(3).open(&old).unwrap();
    let mut swaps = Swaps::open(&bench.layout).unwrap();
    assert!(swaps.check(&bench.photo).is_err() && swaps.begin(&bench.photo).is_err() && bench.noted());
    assert!(swaps.check(&bench.root.join("CLOUD/Photo.JPG")).is_err(), "le même fichier pour Windows");
    swaps.tidy();
    drop((swaps, held));
    // Une autre main pose un fichier à cette place : aucun des trois ne se perd.
    fs::write(&bench.photo, "d'un autre").unwrap();
    assert!(Swaps::open(&bench.layout).unwrap().check(&bench.photo).is_err());
    assert_eq!((bench.seen(), fs::read_to_string(&old).unwrap()), (("d'un autre".into(), 3), "ancienne".into()));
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
    let bench = Bench::new("dossier");
    let path = bench.root.join("cloud/sauvegarde");
    let started = || {
      let mut swaps = Swaps::open(&bench.layout).unwrap();
      swaps.make_folder(&path).unwrap();
      fs::write(path.join(backup::DUMP), "début").unwrap();
      assert!(swaps.make_folder(&path).is_err(), "il existe déjà");
      assert!(fs::metadata(&swaps.notes.folders[0].proof).unwrap().len() > 0, "un cloud peut ignorer un fichier vide");
      swaps
    };
    let count = || fs::read_dir(&path).map_or(0, Iterator::count);
    // Coupé en route, puis conclu sans bordereau.
    drop(started());
    Swaps::open(&bench.layout).unwrap();
    assert!(!path.exists() && !bench.noted());
    started().close_folder();
    assert!(!path.exists() && !bench.noted());
    // Un autre dossier a pris sa place : il n'a pas la preuve, donc il reste.
    drop(started());
    fs::remove_dir_all(&path).unwrap();
    fs::create_dir(&path).unwrap();
    fs::write(path.join(backup::DUMP), "à quelqu'un d'autre").unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((count(), bench.noted()), (1, false));
    fs::remove_dir_all(&path).unwrap();
    // Un fichier tenu : l'effacement se reprend la fois suivante, et laisse ce qu'une autre main a posé.
    drop(started());
    fs::write(path.join("desktop.ini"), "").unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(path.join(backup::DUMP)).unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((count(), bench.noted()), (3, true));
    drop(held);
    Swaps::open(&bench.layout).unwrap();
    assert!(count() == 1 && path.join("desktop.ini").exists() && !bench.noted());
    fs::remove_dir_all(&path).unwrap();
    // Le dossier lui-même est tenu, ou celui des réglages : vidé, il attend, puis s'efface.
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
    // Un dossier vide laissé là, dont plus rien ne parle, ne bloque personne.
    fs::create_dir(&path).unwrap();
    started().close_folder();
    assert!(!path.exists() && !bench.noted());
    // Arrivée entière, mais l'arrêt est venu avant de le noter.
    drop(started());
    fs::write(path.join(MANIFEST), "{}").unwrap();
    Swaps::open(&bench.layout).unwrap();
    assert_eq!((count(), bench.noted()), (2, false));
  }
}
