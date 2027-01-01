//! Copie des photos et des sauvegardes dans un dossier choisi, par exemple un cloud monté par RaiDrive.
//!
//! Elle ajoute et met à jour. Une photo supprimée dans Immich reste là-bas ; seules les anciennes sauvegardes automatiques
//! s'y effacent. Le travail se fait dans un processus à part, lancé par l'hôte : un lecteur distant qui ne répond plus ne
//! retient que lui.
//!
//! Un fichier déjà copié ne s'ouvre jamais en écriture : son remplaçant s'écrit à côté, puis prend sa place (`swap.rs`).
//! Rien ne s'écrit au travers d'un lien. Un fichier qui change pendant sa copie est refait, et l'ancien reste en attendant.
//! La copie compare les tailles et les dates, pas les contenus, sans quoi il faudrait reprendre toute la photothèque au
//! cloud.

use crate::backup::Listed;
use crate::json::{self, write_line};
use crate::language::pick;
use crate::layout::Layout;
use crate::machine::{stay_behind, tightest};
use crate::settings::Settings;
use crate::swap::{Swaps, pending, taken};
use crate::{backup, drives, files, logs};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Commande interne par laquelle l'hôte lance ce travail.
pub const COMMAND: &str = "copy-files";
/// Relit tout le dossier de la copie, au lieu de se fier à ce qui y a déjà été écrit.
pub const COMPLETE: &str = "--complete";
/// Dossier de la copie, tel que l'hôte l'a retenu en la lançant : les réglages peuvent changer entre-temps.
pub const TARGET: &str = "--to";

const MEDIA: &str = "media";
const BACKUPS: &str = "backups";
/// Ce qu'Immich refait seul, et ses propres exports de la base, que nos sauvegardes remplacent.
const LEFT_OUT: [&str; 3] = ["thumbs", "encoded-video", "backups"];

/// Un cloud perdu entre deux copies se remarque au plus tard après ce délai.
const CHECK_EVERY: i64 = 7 * 1440;
/// Après autant d'échecs à la suite, c'est le dossier entier qui ne répond plus.
const MAX_ROW: u32 = 10;
/// Écart accepté entre deux dates : certains systèmes de fichiers les arrondissent à deux secondes.
const ROUNDING: i64 = 2000;
const BLOCK: usize = 1 << 20;
/// Octets copiés entre deux regards à la place libre.
const GLANCE: u64 = 64 << 20;
/// Temps laissé au cloud pour envoyer ce qu'il garde sur le disque, quand la place manque.
const ROOM: Duration = Duration::from_secs(3600);
/// Temps laissé, à la fin, aux fichiers qui changeaient pendant leur copie : souvent un envoi depuis un téléphone.
const CALM: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 300 });
const CALM_STEP: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 10_000 });
const TELL_EVERY: Duration = Duration::from_secs(2);

/// Dernière copie réussie, gardée dans `config\copie.json`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct State {
  pub folder: PathBuf,
  pub finished: Option<String>,
  /// Fichiers et octets ajoutés par cette copie.
  pub files: u64,
  pub bytes: u64,
  /// Dernière relecture complète du dossier.
  pub checked: Option<String>,
}

impl State {
  fn file(layout: &Layout) -> PathBuf {
    layout.dir("config").join("copie.json")
  }

  /// Un état illisible ne coûte qu'une relecture complète.
  pub fn load(layout: &Layout) -> Self {
    json::load(&Self::file(layout)).ok().flatten().unwrap_or_default()
  }

  pub fn save(&self, layout: &Layout) -> io::Result<()> {
    json::save(&Self::file(layout), self)
  }

  /// Vrai si la prochaine copie doit relire tout le dossier.
  pub fn stale(&self, folder: &Path, now: &str) -> bool {
    let age = logs::minutes(now).zip(self.checked.as_deref().and_then(logs::minutes)).map(|(now, then)| now - then);
    // Une date dans l'avenir vient d'une horloge fausse.
    self.folder != folder || age.is_none_or(|age| !(-1440..CHECK_EVERY).contains(&age))
  }
}

/// Ce que le processus dit à l'hôte, une ligne à la fois.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
  pub files: u64,
  pub bytes: u64,
  /// Fichiers qui n'ont pas pu être copiés.
  pub failed: u64,
  pub error: Option<String>,
  /// Dernière ligne : le travail est fini, bien ou mal.
  pub done: bool,
}

/// Refuse un dossier où la copie se copierait elle-même.
pub fn suitable(layout: &Layout, settings: &Settings) -> Result<(), String> {
  let Some(folder) = &settings.copy.folder else { return Ok(()) };
  if !folder.is_absolute() {
    return Err(pick("Le dossier de la copie doit être un chemin complet.", "The copy folder must be a full path.").into());
  }
  if overlap(folder, &layout.data) {
    return Err(pick(
      "Choisissez un dossier hors de celui des données.",
      "Choose a folder outside the data folder.",
    ).into());
  }
  if overlap(folder, &backup::folder(layout, settings)) {
    return Err(pick(
      "Le dossier de la copie et celui des sauvegardes doivent être séparés.",
      "The copy folder and the backup folder must be separate.",
    ).into());
  }
  Ok(())
}

fn overlap(a: &Path, b: &Path) -> bool {
  files::within(a, b) || files::within(b, a)
}

/// Les mêmes refus, liens suivis : une jonction vers les données se lirait comme un autre dossier. Laissés à la copie, car
/// un lecteur distant peut tarder à répondre. Rend l'endroit où mène vraiment `target`, tel qu'il vient d'être contrôlé.
fn check_links(layout: &Layout, settings: &Settings, target: &Path) -> io::Result<PathBuf> {
  let root = real(target);
  let sources = [layout.data.clone(), layout.dir(MEDIA), backup::folder(layout, settings)].map(|folder| real(&folder));
  for folder in [target.to_owned(), target.join(MEDIA), target.join(BACKUPS)] {
    let there = if folder == target { root.clone() } else { real(&folder) };
    if sources.iter().any(|source| overlap(source, &there)) {
      return Err(io::Error::other(say!(
        "{} mène au dossier des données ou à celui des sauvegardes",
        "{} leads to the data folder or to the backup folder",
        folder.display(),
      )));
    }
  }
  Ok(root)
}

/// Chemin sans lien. Certains lecteurs distants ne savent pas le donner : il reste alors tel qu'il est écrit.
fn real(path: &Path) -> PathBuf {
  let found = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
  let text = found.to_string_lossy();
  match text.strip_prefix(r"\\?\UNC\") {
    Some(share) => format!(r"\\{share}").into(),
    None => text.strip_prefix(r"\\?\").unwrap_or(&text).into(),
  }
}

/// Taille et date d'un fichier, en millisecondes depuis 1970.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Mark {
  size: u64,
  modified: i64,
}

impl Mark {
  /// Aucun fichier n'a cette date : celui qui la porte dans la liste est à refaire.
  const NEVER: Self = Self { size: 0, modified: i64::MIN };

  fn of(data: &fs::Metadata) -> Self {
    let modified = data.modified().map_or(0, |date| match date.duration_since(UNIX_EPOCH) {
      Ok(after) => after.as_millis() as i64,
      Err(before) => -(before.duration().as_millis() as i64),
    });
    Self { size: data.len(), modified }
  }
}

/// Vrai si le fichier manque là-bas ou a changé. `known` : ce qu'il était quand nous l'avons copié.
fn needed(source: Mark, known: Option<Mark>, there: Option<Mark>) -> bool {
  let Some(there) = there.filter(|there| there.size == source.size) else { return true };
  known.map_or(there.modified + ROUNDING < source.modified, |known| known != source)
}

/// Fichiers déjà copiés dans un dossier. Sur un cloud, redemander chaque nuit la liste de milliers de dossiers prendrait
/// des heures : une copie ordinaire se fie à cette liste.
struct Ledger {
  path: PathBuf,
  header: String,
  known: HashMap<String, Mark>,
  /// Ceux que cette copie a retrouvés : les autres ont quitté la photothèque.
  seen: HashMap<String, Mark>,
  /// Complétée au fur et à mesure : une copie interrompue reprend où elle en était.
  file: File,
  /// Une relecture complète a commencé et n'est pas allée au bout : les lignes de cette liste ne prouvent plus rien.
  unfinished: bool,
}

/// Ligne de la liste pendant une relecture complète. Toute autre ligne qui n'est pas celle d'un fichier a le même effet : la
/// liste est abîmée, et ce qui manque ne se devine pas.
const REREADING: &str = "relecture";

impl Ledger {
  fn open(layout: &Layout, folder: &Path) -> io::Result<Self> {
    let path = layout.dir("config").join("copie.liste");
    let header = format!("1 {}", folder.display());
    // Illisible n'est pas absente : elle dit peut-être ce qui reste à refaire.
    let text = match files::patiently(|| fs::read(&path)) {
      Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
      other => String::from_utf8_lossy(&other?).into_owned(),
    };
    let mut lines = text.lines();
    let ours = lines.next() == Some(&header);
    let unfinished = ours && lines.clone().any(|line| Self::parse(line).is_none());
    let known = if ours { lines.filter_map(Self::parse).collect() } else { HashMap::new() };
    if !ours {
      fs::write(&path, format!("{header}\n"))?;
    }
    let mut file = File::options().append(true).open(&path)?;
    // Coupée au milieu d'une ligne, elle avalerait la prochaine.
    if ours && !text.ends_with('\n') {
      file.write_all(b"\n")?;
    }
    Ok(Self { path, header, known, seen: HashMap::new(), file, unfinished })
  }

  /// `taille date chemin`. Une ligne coupée par un arrêt brutal est ignorée, et le fichier revu.
  fn parse(line: &str) -> Option<(String, Mark)> {
    let (size, rest) = line.split_once(' ')?;
    let (modified, name) = rest.split_once(' ')?;
    Some((name.to_owned(), Mark { size: size.parse().ok()?, modified: modified.parse().ok()? }))
  }

  fn line(name: &str, mark: Mark) -> String {
    format!("{} {} {name}\n", mark.size, mark.modified)
  }

  fn keep(&mut self, name: String, mark: Mark) {
    self.known.remove(&name);
    self.seen.insert(name, mark);
  }

  fn add(&mut self, name: String, mark: Mark) {
    let _ = self.file.write_all(Self::line(&name, mark).as_bytes());
    self.keep(name, mark);
  }

  /// À refaire la fois suivante, quoi que disent alors sa taille et sa date.
  fn doubt(&mut self, name: String) {
    self.add(name, Mark::NEVER);
  }

  /// Jusqu'à la fin de la relecture, la liste dit qu'elle est en cours : coupée, elle recommencera.
  fn reread(&mut self) -> io::Result<()> {
    self.file.write_all(format!("{REREADING}\n").as_bytes())
  }

  /// Réécrit la liste, sans les fichiers qui ont quitté la photothèque. Après un échec, rien ne dit lesquels l'ont quittée : les
  /// anciennes lignes restent. `unfinished` : des dossiers entiers n'ont pas pu être relus.
  fn close(self, failed: bool, unfinished: bool) -> io::Result<()> {
    drop(self.file);
    let mut text = format!("{}\n", self.header);
    if unfinished {
      text += &format!("{REREADING}\n");
    }
    for (name, mark) in self.seen.iter().chain(self.known.iter().filter(|_| failed)) {
      text += &Self::line(name, *mark);
    }
    json::replace(&self.path, text.as_bytes())
  }
}

/// Ce qu'est devenu un fichier à copier.
enum Sent {
  Whole(Mark),
  /// Il a changé pendant sa copie, qui ne vaut donc rien. Là-bas, rien n'a bougé.
  Changed,
  Gone,
}

struct Work<'a> {
  layout: &'a Layout,
  settings: &'a Settings,
  target: &'a Path,
  /// Où mène vraiment `target`, au début de la copie.
  real: PathBuf,
  complete: bool,
  /// Un dossier au moins n'a pas pu être vu.
  blind_spot: bool,
  ledger: Ledger,
  swaps: Swaps,
  report: Report,
  /// Échecs à la suite.
  row: u32,
  /// Fichiers qui changeaient pendant leur copie, à reprendre à la fin : d'où, vers où, et leur nom dans la liste.
  later: Vec<(PathBuf, PathBuf, String)>,
  buffer: Vec<u8>,
  /// Octets copiés depuis le dernier regard à la place libre.
  blind: u64,
  /// Le dossier de la copie est sur un disque de cette machine.
  local: bool,
  tell: &'a mut dyn FnMut(&Report),
  told: Instant,
}

/// Point d'entrée du processus : copie, puis rend compte sur la sortie standard.
pub fn run(layout: &Layout, target: Option<PathBuf>, complete: bool) -> io::Result<()> {
  let mut settings = Settings::load(layout)?;
  settings.copy.folder = target.or(settings.copy.folder);
  stay_behind();
  let report = copy(layout, &settings, complete, &mut |report| {
    // Plus personne n'écoute : l'hôte s'est fermé, et ce processus avec lui.
    let _ = write_line(io::stdout(), &serde_json::json!(report));
  });
  write_line(io::stdout(), &serde_json::json!(Report { done: true, ..report }))
}

/// Une seule copie à la fois : celle qu'on vient d'arrêter attend peut-être encore son cloud. Windows referme ce fichier avec
/// le processus, quelle que soit sa fin.
fn alone(layout: &Layout) -> io::Result<File> {
  let path = layout.dir("config").join("copie.verrou");
  files::patiently(|| File::options().write(true).create(true).truncate(false).share_mode(0).open(&path)).map_err(|error| {
    io::Error::new(error.kind(), say!("une autre copie se termine encore ({error})", "another copy is still ending ({error})"))
  })
}

/// Copie tout ce qui manque et rend le compte final.
fn copy(layout: &Layout, settings: &Settings, complete: bool, tell: &mut dyn FnMut(&Report)) -> Report {
  let mut report = Report::default();
  let result = (|| {
    let Some(target) = settings.copy.folder.as_deref() else {
      return Err(io::Error::other(pick("aucun dossier n'est choisi", "no folder is chosen")));
    };
    suitable(layout, settings).map_err(io::Error::other)?;
    let _alone = alone(layout)?;
    // Jamais créé ici : un cloud débranché laisserait ses photos sur le disque de Windows.
    if !target.is_dir() {
      return Err(io::Error::other(say!("{} est introuvable", "{} cannot be found", target.display())));
    }
    let real = check_links(layout, settings, target)?;
    // Choisies d'avance : une sauvegarde faite pendant la copie parlerait de photos qui n'y sont pas encore.
    let backups = backup::read(&backup::folder(layout, settings));
    let mut ledger = Ledger::open(layout, target)?;
    let emptied = !ledger.known.is_empty() && !target.join(MEDIA).is_dir();
    let complete = complete || emptied || ledger.unfinished;
    if complete {
      ledger.reread()?;
    }
    let mut work = Work {
      layout,
      settings,
      target,
      real,
      complete,
      blind_spot: false,
      ledger,
      swaps: Swaps::open(layout)?,
      report: Report::default(),
      row: 0,
      later: Vec::new(),
      buffer: vec![0; BLOCK],
      blind: GLANCE,
      local: target.to_string_lossy().chars().next().is_some_and(|letter| drives::local().contains(letter.to_ascii_uppercase())),
      tell,
      told: Instant::now(),
    };
    // Les sauvegardes en dernier : là-bas, chacune trouve les photos dont elle parle. Une photo qui ne passe pas ne les
    // retient pas : mieux vaut une base loin d'ici, à laquelle manque une photo, que pas de base du tout.
    let waiting = work.swaps.sheltered(target);
    let told = waiting.iter().try_for_each(|old| work.missed(old, pending()));
    let photos = told.and_then(|()| work.folder(&layout.dir(MEDIA), &target.join(MEDIA), "")).and_then(|()| work.catch_up());
    let result = photos.and_then(|()| match backups {
      Ok((backups, unreadable)) => {
        unreadable.iter().try_for_each(|name| work.missed(&backup::folder(layout, settings).join(name), no_manifest()))?;
        work.backups(&backups)
      }
      Err(error) => work.missed(&backup::folder(layout, settings), error),
    });
    report = std::mem::take(&mut work.report);
    result.and_then(|()| work.ledger.close(report.failed > 0, work.complete && work.blind_spot))
  })();
  if let Err(error) = result {
    report.error.get_or_insert(error.to_string());
  }
  report
}

impl Work<'_> {
  /// Copie un dossier et ceux qu'il contient. Une erreur rendue arrête tout ; les autres se comptent.
  fn folder(&mut self, from: &Path, to: &Path, below: &str) -> io::Result<()> {
    // Rien ne dit où mène un lien : ce qu'on y verrait ne serait peut-être pas une copie.
    if self.complete && files::is_link(to) {
      return self.unseen(to, files::a_link());
    }
    let entries = match fs::read_dir(from) {
      Ok(entries) => entries,
      // Un album rangé ailleurs pendant la copie. Le dossier des photos, lui, est toujours là.
      Err(error) if error.kind() == io::ErrorKind::NotFound && !below.is_empty() => return Ok(()),
      Err(error) => return self.unseen(from, error),
    };
    // Ce que contient déjà le dossier de la copie, demandé seulement s'il y a une question à lui poser.
    let mut there: Option<HashMap<String, Mark>> = None;
    for entry in entries {
      let (entry, data) = match entry.and_then(|entry| entry.metadata().map(|data| (entry, data))) {
        Ok(found) => found,
        Err(error) => {
          self.unseen(from, error)?;
          continue;
        }
      };
      let file = entry.file_name();
      let name = file.to_string_lossy();
      let path = if below.is_empty() { name.to_string() } else { format!("{below}/{name}") };
      if below.is_empty() && LEFT_OUT.contains(&&*name) {
        continue;
      }
      if data.is_dir() {
        self.folder(&entry.path(), &to.join(&file), &path)?;
        continue;
      }
      if !data.is_file() {
        self.ledger.doubt(path);
        self.unseen(&entry.path(), files::a_link())?;
        continue;
      }
      self.progress(false);
      let mark = Mark::of(&data);
      let known = self.ledger.known.get(&path).copied();
      if !self.complete && known == Some(mark) {
        self.ledger.keep(path, mark);
        continue;
      }
      if there.is_none() {
        if let Err((path, error)) = self.check_way(to) {
          return self.unseen(&path, error);
        }
        match listing(to) {
          Ok(found) => there = Some(found),
          Err(error) => return self.unseen(to, error),
        }
      }
      if !needed(mark, known, there.as_ref().and_then(|there| there.get(&name.to_ascii_lowercase())).copied()) {
        self.ledger.keep(path, mark);
        self.row = 0;
        continue;
      }
      let (from, to) = (entry.path(), to.join(&file));
      match self.transfer(&from, &to, false) {
        Ok(Sent::Whole(mark)) => self.ledger.add(path, mark),
        Ok(Sent::Changed) => self.later.push((from, to, path)),
        Ok(Sent::Gone) => {}
        Err(error) => {
          self.ledger.doubt(path);
          self.missed(&from, error)?;
        }
      }
    }
    Ok(())
  }

  /// Un dossier entier échappe à cette copie : sa relecture reste à faire.
  fn unseen(&mut self, path: &Path, error: io::Error) -> io::Result<()> {
    self.blind_spot = true;
    self.missed(path, error)
  }

  /// Reprend les fichiers qui changeaient pendant leur copie. Ceux qui changent encore manquent, et se disent.
  fn catch_up(&mut self) -> io::Result<()> {
    let end = Instant::now() + CALM;
    while !self.later.is_empty() {
      let last = Instant::now() >= end;
      std::thread::sleep(CALM_STEP);
      self.progress(true);
      for (from, to, path) in std::mem::take(&mut self.later) {
        match self.transfer(&from, &to, false) {
          Ok(Sent::Whole(mark)) => self.ledger.add(path, mark),
          Ok(Sent::Changed) if !last => self.later.push((from, to, path)),
          Ok(Sent::Gone) => {}
          failed => {
            self.ledger.doubt(path);
            self.missed(&from, failed.err().unwrap_or_else(changed))?;
          }
        }
      }
    }
    Ok(())
  }

  /// Sauvegardes qui n'y sont pas encore, ou pas en entier. La plus récente d'abord.
  fn backups(&mut self, backups: &[Listed]) -> io::Result<()> {
    let (from, to) = (backup::folder(self.layout, self.settings), self.target.join(BACKUPS));
    if let Err((path, error)) = self.check_way(&to) {
      return self.missed(&path, error);
    }
    if let Err(error) = fs::create_dir_all(&to) {
      return self.missed(&to, error);
    }
    let (there, unreadable) = match backup::read(&to) {
      Ok(found) => found,
      Err(error) => return self.missed(&to, error),
    };
    // Nos bordereaux arrivent entiers, et ce qu'une coupure a laissé vient d'être effacé : celles-là se sont abîmées, ou ne
    // sont pas à nous.
    for name in &unreadable {
      self.missed(&to.join(name), no_manifest())?;
    }
    // La dernière arrivée est celle qui servirait : elle doit être entière et, une fois par semaine, se relire jusqu'au bout.
    let damaged = backup::newest(&there).and_then(|known| {
      let read = self.complete || !known.is_whole(&to);
      Some((&known.name, read.then(|| backup::examine(&to, &known.name, &mut || self.progress(false)).err())??))
    });
    let newest = backup::newest(backups).map(|backup| &backup.name);
    for backup in backups {
      let newest = newest == Some(&backup.name);
      if unreadable.iter().any(|name| files::same_name(name, &backup.name)) {
        continue;
      }
      let Some(known) = there.iter().find(|known| files::same_name(&known.name, &backup.name)) else {
        self.backup(&from, &to.join(&backup.name), backup, true, newest)?;
        continue;
      };
      let target = to.join(&known.name);
      if !known.same_as(backup) {
        self.missed(&target, io::Error::other(pick(
          "une autre sauvegarde porte déjà ce nom",
          "another backup already has this name",
        )))?;
        continue;
      }
      if !known.is_whole(&to) || damaged.as_ref().is_some_and(|(name, _)| **name == known.name) {
        self.backup(&from, &target, backup, false, true)?;
      }
    }
    // Abîmée, et plus ici pour être refaite.
    if let Some((name, error)) = damaged && !backups.iter().any(|backup| files::same_name(&backup.name, name)) {
      self.missed(&to.join(name), error)?;
    }
    // Ce qui est parti est-il arrivé, et encore là ? Sans certitude, rien ne s'efface et la copie est incomplète.
    if self.report.failed > 0 || backups.is_empty() {
      return Ok(());
    }
    let there = match backup::read(&to) {
      Ok((there, _)) => there,
      Err(error) => return self.missed(&to, error),
    };
    for backup in backups {
      let arrived = there.iter().any(|known| files::same_name(&known.name, &backup.name) && known.same_as(backup) && known.is_whole(&to));
      if !arrived && from.join(&backup.name).exists() {
        self.missed(&to.join(&backup.name), io::Error::other(pick("incomplète à l'arrivée", "incomplete on arrival")))?;
      }
    }
    // Relire là-bas toutes celles qui comptent coûte cher sur un cloud : les anciennes ne s'effacent qu'une fois par semaine.
    // Celles qui sont encore ici y restent.
    if self.report.failed > 0 || !self.complete {
      return Ok(());
    }
    let here = |name: &str| backups.iter().find(|backup| files::same_name(&backup.name, name));
    let (old, damaged) = backup::outdated(&to, self.settings.backup.keep, |name| here(name).is_some(), &mut || self.progress(false));
    for (name, error) in damaged {
      match here(&name) {
        Some(backup) => self.backup(&from, &to.join(&name), backup, false, true)?,
        None => self.missed(&to.join(name), error)?,
      }
    }
    // Une réparation manquée : les anciennes peuvent encore servir.
    if self.report.failed == 0 {
      for name in old {
        if let Err((path, error)) = self.check_way(&to) {
          return self.missed(&path, error);
        }
        // Tenue ou protégée, elle attendra la semaine suivante.
        let _ = backup::erase(&to.join(name));
      }
    }
    Ok(())
  }

  /// Une sauvegarde à faire parvenir là-bas dans un dossier neuf, ou à y réparer. `due` : sa disparition d'ici est un échec.
  fn backup(&mut self, from: &Path, target: &Path, backup: &Listed, new: bool, due: bool) -> io::Result<()> {
    let source = from.join(&backup.name);
    match self.send(from, target, backup, new) {
      // La rotation d'ici retire les plus anciennes, même pendant une longue copie. La dernière devait arriver, et une abîmée
      // se réparer.
      Ok(false) if due => self.missed(&source, io::Error::other(pick("effacée pendant la copie", "deleted during the copy"))),
      Ok(_) => Ok(()),
      Err(error) if error.kind() == io::ErrorKind::AlreadyExists => self.missed(target, taken()),
      Err(error) => self.missed(&source, error),
    }
  }

  /// Faux si la sauvegarde a disparu d'ici.
  fn send(&mut self, from: &Path, target: &Path, backup: &Listed, new: bool) -> io::Result<bool> {
    let source = from.join(&backup.name);
    // Abîmée ici, elle ne doit pas passer pour saine là-bas.
    if let Err(error) = backup::verify(from, &backup.name) {
      return if source.exists() { Err(error) } else { Ok(false) };
    }
    if !new {
      return self.parts(&source, target, backup);
    }
    self.swaps.make_folder(target)?;
    let result = self.parts(&source, target, backup);
    self.swaps.close_folder();
    result
  }

  /// Le bordereau part en dernier, et d'un bloc : sans lui, une sauvegarde ne compte pas.
  fn parts(&mut self, source: &Path, target: &Path, backup: &Listed) -> io::Result<bool> {
    for (name, size) in backup.parts() {
      match self.transfer(&source.join(&name), &target.join(&name), size.is_none())? {
        Sent::Whole(mark) if size.is_none_or(|size| size == mark.size) => {}
        Sent::Gone => return Ok(false),
        _ => return Err(changed()),
      }
    }
    Ok(true)
  }

  /// Un lien placé dans la copie mène ailleurs, peut-être aux originaux : rien ne se lit ni ne s'écrit au travers. À demander
  /// chaque fois : la copie dure des heures, et le dossier est à portée de tous. Le dossier choisi peut être un lien, mais il
  /// mène toujours au même endroit. Débranché, il ne se recrée pas : la suite irait sur le disque de Windows. Rend l'endroit
  /// qui ne va pas, et pourquoi.
  fn check_way(&self, folder: &Path) -> Result<(), (PathBuf, io::Error)> {
    let mut path = self.target.to_owned();
    if let Err(error) = fs::metadata(&path) {
      return Err((path, error));
    }
    if real(&path) != self.real {
      return Err((path, files::a_link()));
    }
    for part in folder.strip_prefix(self.target).unwrap_or(folder) {
      path.push(part);
      if files::is_link(&path) {
        return Err((path, files::a_link()));
      }
    }
    Ok(())
  }

  /// Copie un fichier. `at_once` : même neuf, il n'apparaît que complet.
  fn transfer(&mut self, from: &Path, to: &Path, at_once: bool) -> io::Result<Sent> {
    let mut source = match File::open(from) {
      Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Sent::Gone),
      other => other?,
    };
    let data = source.metadata()?;
    self.wait_for_room()?;
    self.swaps.check(to)?;
    let folder = to.parent().unwrap_or(self.target);
    self.check_way(folder).map_err(|(path, error)| io::Error::other(format!("{} : {error}", path.display())))?;
    fs::create_dir_all(folder)?;
    let created = if at_once { Err(io::ErrorKind::AlreadyExists.into()) } else { File::create_new(to) };
    let whole = match created {
      Ok(mut target) => {
        let whole = self.fill(&mut source, &data, &mut target);
        drop(target);
        if !matches!(whole, Ok(true)) {
          // Créé à l'instant : il est à nous.
          let _ = files::patiently(|| fs::remove_file(to));
        }
        whole
      }
      Err(error) if error.kind() == io::ErrorKind::AlreadyExists => self.replace(&mut source, &data, to),
      Err(error) => Err(error),
    }?;
    if !whole {
      return Ok(Sent::Changed);
    }
    self.row = 0;
    self.report.files += 1;
    Ok(Sent::Whole(Mark::of(&data)))
  }

  /// Celui qui est déjà là reste entier jusqu'à ce que le nouveau le soit aussi. Faux si la source a changé.
  fn replace(&mut self, source: &mut File, data: &fs::Metadata, to: &Path) -> io::Result<bool> {
    if files::is_read_only(to) {
      return Err(files::read_only(to));
    }
    let whole = match self.swaps.begin(to) {
      Ok(mut target) => self.fill(source, data, &mut target),
      Err(error) => Err(error),
    };
    let result = match whole {
      Ok(true) => self.swaps.publish().map(|()| true),
      other => other,
    };
    self.swaps.tidy();
    result
  }

  /// Verse tout le fichier. Faux si la source n'est plus, à la fin, ce qu'elle était au début.
  fn fill(&mut self, source: &mut File, data: &fs::Metadata, target: &mut File) -> io::Result<bool> {
    let size = self.pour(source, target)?;
    if size != data.len() || Mark::of(&source.metadata()?) != Mark::of(data) {
      return Ok(false);
    }
    // Tous les clouds ne gardent pas la date d'un fichier.
    let _ = data.modified().and_then(|date| target.set_modified(date));
    // Après une coupure de courant, un fichier peut avoir la bonne taille et un contenu vide. Un cloud, lui, a déjà le
    // sien : lui demander d'attendre la fin de l'envoi ferait croire qu'il ne répond plus.
    if self.local {
      target.sync_all()?;
    }
    Ok(true)
  }

  /// Sans réserver d'avance la taille finale : une copie coupée se reconnaît à la sienne.
  fn pour(&mut self, source: &mut File, target: &mut File) -> io::Result<u64> {
    let mut size = 0;
    loop {
      self.wait_for_room()?;
      let count = source.read(&mut self.buffer)?;
      if count == 0 {
        return Ok(size);
      }
      target.write_all(&self.buffer[..count])?;
      size += count as u64;
      self.blind += count as u64;
      self.report.bytes += count as u64;
      self.progress(false);
    }
  }

  /// Un cloud garde sur le disque ce qu'il n'a pas encore envoyé : s'il le remplit, la copie attend.
  fn wait_for_room(&mut self) -> io::Result<()> {
    if self.blind < GLANCE {
      return Ok(());
    }
    let start = Instant::now();
    while tightest(&self.layout.data).is_some_and(|disk| disk.free_mb < self.settings.limits.min_disk_mb) {
      if start.elapsed() > ROOM {
        return Err(io::Error::new(io::ErrorKind::StorageFull, pick(
          "un disque de cette machine est presque plein",
          "a drive of this computer is almost full",
        )));
      }
      self.progress(true);
      std::thread::sleep(Duration::from_secs(10));
    }
    self.blind = 0;
    Ok(())
  }

  /// Compte un échec. Rend une erreur quand il est inutile de continuer.
  fn missed(&mut self, path: &Path, error: io::Error) -> io::Result<()> {
    self.report.failed += 1;
    self.row += 1;
    let text = say!("{} : {error}", "{}: {error}", path.display());
    if error.kind() == io::ErrorKind::StorageFull || self.row >= MAX_ROW {
      self.report.error = Some(text);
      return Err(error);
    }
    self.report.error.get_or_insert(text);
    Ok(())
  }

  /// Dit à l'hôte où en est la copie, de temps en temps : son silence voudrait dire que le dossier ne répond plus.
  fn progress(&mut self, now: bool) {
    if now || self.told.elapsed() >= TELL_EVERY {
      self.told = Instant::now();
      (self.tell)(&self.report);
    }
  }
}

fn changed() -> io::Error {
  io::Error::other(pick("modifié pendant la copie", "changed during the copy"))
}

fn no_manifest() -> io::Error {
  io::Error::other(pick("bordereau absent ou illisible", "missing or unreadable manifest"))
}

/// Fichiers d'un dossier de la copie, par nom. Les majuscules non accentuées sont égales aux minuscules, comme pour
/// Windows ; au-delà, deux noms proches peuvent désigner deux fichiers. Un dossier absent est vide.
fn listing(folder: &Path) -> io::Result<HashMap<String, Mark>> {
  let entries = match fs::read_dir(folder) {
    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(HashMap::new()),
    other => other?,
  };
  entries.map(|entry| {
    let entry = entry?;
    Ok((entry.file_name().to_string_lossy().to_ascii_lowercase(), Mark::of(&entry.metadata()?)))
  }).collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::files::tests::link;
  use std::time::SystemTime;

  struct Bench {
    root: PathBuf,
    layout: Layout,
    settings: Settings,
  }

  impl Bench {
    fn new(name: &str) -> Self {
      let root = std::env::temp_dir().join(format!("vitrine-copie-{name}-{}", std::process::id()));
      let _ = fs::remove_dir_all(&root);
      let layout = Layout { root: root.clone(), data: root.join("données"), version: "4.0.1.1".into() };
      layout.create_dirs().unwrap();
      let mut settings = Settings::default();
      // La machine qui essaie a peut-être un disque presque plein.
      settings.limits.min_disk_mb = 0;
      settings.copy.folder = Some(root.join("cloud"));
      fs::create_dir(root.join("cloud")).unwrap();
      let bench = Self { root, layout, settings };
      bench.photo("upload/camille/ab/été.rw2", "photo brute");
      bench.photo("upload/camille/ab/plage.jpg", "photo");
      bench.photo("library/camille/2026/vidéo.mp4", "vidéo");
      bench.photo("thumbs/camille/ab/plage.webp", "vignette");
      bench.photo("encoded-video/camille/ab/vidéo.mp4", "vidéo convertie");
      bench.photo("backups/immich-db.sql.gz", "export d'Immich");
      bench
    }

    fn photo(&self, name: &str, content: &str) {
      let path = self.layout.dir(MEDIA).join(name);
      fs::create_dir_all(path.parent().unwrap()).unwrap();
      fs::write(path, content).unwrap();
    }

    fn there(&self, name: &str) -> PathBuf {
      self.root.join("cloud").join(MEDIA).join(name)
    }

    /// Dossiers des sauvegardes, ici et là-bas.
    fn backups(&self) -> (PathBuf, PathBuf) {
      (self.layout.dir("backups"), self.root.join("cloud").join(BACKUPS))
    }

    fn copy(&self, complete: bool) -> (u64, u64, Option<String>) {
      let report = copy(&self.layout, &self.settings, complete, &mut |_| {});
      (report.files, report.failed, report.error)
    }
  }

  impl Drop for Bench {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.root);
    }
  }

  #[test]
  fn only_what_cannot_be_rebuilt_is_copied_and_only_once() {
    let bench = Bench::new("une-fois");
    assert_eq!(bench.copy(false), (3, 0, None));
    assert_eq!(fs::read_to_string(bench.there("upload/camille/ab/été.rw2")).unwrap(), "photo brute");
    for left_out in LEFT_OUT {
      assert!(!bench.there(left_out).exists(), "{left_out}");
    }
    assert_eq!(bench.copy(false), (0, 0, None));
    assert_eq!(bench.copy(true), (0, 0, None));
  }

  #[test]
  fn additions_and_changes_follow_and_nothing_is_ever_removed() {
    let bench = Bench::new("suite");
    bench.copy(false);
    bench.photo("upload/camille/cd/neuve.dng", "neuve");
    bench.photo("upload/camille/ab/plage.jpg", "PHOTO");
    let later = SystemTime::now() + Duration::from_secs(60);
    File::options().write(true).open(bench.layout.dir(MEDIA).join("upload/camille/ab/plage.jpg")).unwrap().set_modified(later).unwrap();
    fs::remove_file(bench.layout.dir(MEDIA).join("upload/camille/ab/été.rw2")).unwrap();
    assert_eq!(bench.copy(false), (2, 0, None));
    assert_eq!(fs::read_to_string(bench.there("upload/camille/ab/plage.jpg")).unwrap(), "PHOTO");
    assert!(bench.there("upload/camille/ab/été.rw2").exists());
    assert_eq!(bench.copy(false), (0, 0, None));
  }

  #[test]
  fn what_went_missing_there_comes_back_with_a_complete_check() {
    let bench = Bench::new("perte");
    bench.copy(false);
    fs::remove_file(bench.there("upload/camille/ab/plage.jpg")).unwrap();
    fs::write(bench.there("library/camille/2026/vidéo.mp4"), "vid").unwrap();
    assert_eq!(bench.copy(false), (0, 0, None), "une copie ordinaire se fie à sa liste");
    assert_eq!(bench.copy(true), (2, 0, None));
    // Tout le dossier a disparu : une copie ordinaire le voit aussi.
    fs::remove_dir_all(bench.root.join("cloud").join(MEDIA)).unwrap();
    assert_eq!(bench.copy(false), (3, 0, None));
  }

  #[test]
  fn files_already_there_are_recognised_without_the_list() {
    let bench = Bench::new("liste");
    bench.copy(false);
    let list = bench.layout.dir("config").join("copie.liste");
    fs::remove_file(&list).unwrap();
    assert_eq!(bench.copy(false), (0, 0, None));
    // Coupée en plein milieu d'une ligne : seul ce fichier est revu, et il est déjà là.
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, &text[..text.len() - 20]).unwrap();
    assert_eq!(bench.copy(false), (0, 0, None));
    assert_eq!(fs::read_to_string(&list).unwrap().lines().count(), 4);
  }

  #[test]
  fn a_file_that_resists_does_not_stop_the_others() {
    let bench = Bench::new("tenu");
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(bench.layout.dir(MEDIA).join("upload/camille/ab/plage.jpg")).unwrap();
    let (files, failed, error) = bench.copy(false);
    assert_eq!((files, failed), (2, 1));
    assert!(error.unwrap().contains("plage.jpg"));
    drop(held);
    assert_eq!(bench.copy(false), (1, 0, None));
  }

  #[test]
  fn a_missing_or_unsuitable_folder_is_refused() {
    let mut bench = Bench::new("dossier");
    fs::remove_dir(bench.root.join("cloud")).unwrap();
    assert!(bench.copy(false).2.unwrap().contains("introuvable"));
    assert!(!bench.root.join("cloud").exists(), "un cloud débranché ne se recrée pas sur le disque");
    for folder in ["données", "DONNÉES\\media", "données\\sous\\dossier", "."] {
      bench.settings.copy.folder = Some(bench.root.join(folder));
      assert!(suitable(&bench.layout, &bench.settings).is_err(), "{folder}");
    }
    bench.settings.copy.folder = Some("cloud".into());
    assert!(suitable(&bench.layout, &bench.settings).is_err());
    bench.settings.copy.folder = Some(bench.root.join("données bis"));
    assert_eq!(suitable(&bench.layout, &bench.settings), Ok(()));
    // Les sauvegardes sur un autre disque, et la copie au même endroit : il n'y aurait qu'un exemplaire.
    for (backups, copy) in [("disque", "disque"), ("disque\\backups", "disque"), ("disque", "disque\\copie")] {
      bench.settings.backup.folder = Some(bench.root.join(backups));
      bench.settings.copy.folder = Some(bench.root.join(copy));
      assert!(suitable(&bench.layout, &bench.settings).unwrap_err().contains("séparés"), "{backups} {copy}");
    }
    // La même chose par un lien.
    fs::create_dir_all(bench.root.join("disque")).unwrap();
    fs::create_dir_all(bench.root.join("cloud")).unwrap();
    bench.settings.backup.folder = Some(bench.root.join("disque"));
    bench.settings.copy.folder = Some(bench.root.join("cloud"));
    link(&bench.root.join("cloud").join(BACKUPS), &bench.root.join("disque"));
    assert!(bench.copy(false).2.unwrap().contains("mène au dossier"));
  }

  #[test]
  fn a_change_is_seen_by_size_date_or_absence() {
    let mark = |size, modified| Mark { size, modified };
    let source = mark(10, 1_000_000);
    assert!(needed(source, None, None) && needed(source, Some(source), None) && needed(source, Some(source), Some(mark(9, 2_000_000))));
    assert!(!needed(source, Some(source), Some(mark(10, 0))), "un cloud qui perd les dates ne fait pas tout recopier");
    assert!(needed(source, Some(mark(10, 999_000)), Some(mark(10, 2_000_000))));
    assert!(!needed(source, None, Some(mark(10, 998_500))) && needed(source, None, Some(mark(10, 990_000))));
  }

  #[test]
  fn the_folder_is_read_again_every_week_or_when_it_changes() {
    let state = State { folder: r"W:\Immich".into(), checked: Some("2027-01-01 03:30:00".into()), ..Default::default() };
    assert!(!state.stale(Path::new(r"W:\Immich"), "2027-01-07 03:31:00"));
    assert!(state.stale(Path::new(r"W:\Immich"), "2027-01-08 03:30:00") && state.stale(Path::new(r"X:\Immich"), "2027-01-02 03:30:00"));
    assert!(State::default().stale(Path::new(""), "2027-01-02 03:30:00"));
    // L'horloge avançait de plusieurs années, puis a été remise à l'heure.
    assert!(state.stale(Path::new(r"W:\Immich"), "2025-06-01 03:30:00"));
  }

  /// Une sauvegarde telle que le programme les écrit, datée du jour donné.
  fn backup_of(folder: &Path, day: u32, dump: &str) -> String {
    let name = format!("2026-01-{day:02}_033000_quotidienne");
    let path = folder.join(&name);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("base.dump"), dump).unwrap();
    let (sha256, size) = crate::crypto::digest(dump.as_bytes()).unwrap();
    let manifest = serde_json::json!({
      "format": 1, "created": format!("2026-01-{day:02} 03:30:00"), "reason": "daily", "version": "4.0.1.1",
      "files": [{ "name": "base.dump", "size": size, "sha256": sha256 }],
    });
    json::save(&path.join("sauvegarde.json"), &manifest).unwrap();
    name
  }

  #[test]
  fn a_link_to_the_data_is_refused_and_the_original_survives() {
    let bench = Bench::new("jonction");
    let (media, cloud) = (bench.layout.dir(MEDIA), bench.root.join("cloud"));
    link(&cloud.join(MEDIA), &media);
    assert!(bench.copy(true).2.unwrap().contains("mène au dossier des données"));
    fs::remove_dir(cloud.join(MEDIA)).unwrap();
    // Plus bas, ou par un lien physique : la copie n'écrit jamais par-dessus.
    fs::create_dir_all(cloud.join("media/upload")).unwrap();
    link(&cloud.join("media/upload/camille"), &media.join("upload/camille"));
    fs::create_dir_all(cloud.join("media/library/camille/2026")).unwrap();
    fs::hard_link(media.join("library/camille/2026/vidéo.mp4"), bench.there("library/camille/2026/vidéo.mp4")).unwrap();
    let (_, failed, error) = bench.copy(true);
    assert!(failed > 0 && error.unwrap().contains("lien vers un autre endroit"));
    fs::write(bench.layout.dir("config").join("copie.liste"), format!("1 {}\n1 1 library/camille/2026/vidéo.mp4\n", cloud.display())).unwrap();
    bench.copy(true);
    assert_eq!(fs::read_to_string(media.join("upload/camille/ab/été.rw2")).unwrap(), "photo brute");
    assert_eq!(fs::read_to_string(media.join("library/camille/2026/vidéo.mp4")).unwrap(), "vidéo");
  }

  #[test]
  fn nothing_is_written_through_a_link_even_by_an_ordinary_copy() {
    let bench = Bench::new("jonction-album");
    bench.photo("library/a/p.jpg", "celle de A");
    bench.photo("library/b/p.jpg", "celle de B, à garder");
    bench.copy(true);
    // L'album A de la copie mène maintenant à l'album B d'ici, puis celui de B à un dossier étranger.
    let strange = bench.root.join("ailleurs");
    fs::create_dir(&strange).unwrap();
    fs::write(strange.join("p.jpg"), "à quelqu'un d'autre").unwrap();
    for (album, goal) in [("library/a", bench.layout.dir(MEDIA).join("library/b")), ("library/b", strange.clone())] {
      fs::remove_dir_all(bench.there(album)).unwrap();
      link(&bench.there(album), &goal);
    }
    bench.photo("library/a/p.jpg", "celle de A, retouchée");
    bench.photo("library/a/neuve.jpg", "neuve");
    for complete in [false, true, false] {
      let (_, failed, error) = bench.copy(complete);
      assert!(failed > 0 && error.unwrap().contains("lien vers un autre endroit"), "{complete}");
    }
    assert_eq!(fs::read_to_string(bench.layout.dir(MEDIA).join("library/b/p.jpg")).unwrap(), "celle de B, à garder");
    assert!(!bench.layout.dir(MEDIA).join("library/b/neuve.jpg").exists());
    assert_eq!(fs::read_to_string(strange.join("p.jpg")).unwrap(), "à quelqu'un d'autre");
  }

  #[test]
  fn no_name_of_a_file_makes_it_ours() {
    let bench = Bench::new("noms-proches");
    let photo = "upload/camille/ab/plage.jpg";
    // Des noms qui ressemblent à ceux de nos provisoires, ici et là-bas.
    bench.photo("upload/camille/ab/.iwe-copie", "une vraie photo");
    bench.photo("upload/camille/ab/.iwe-00.nouveau", "une autre");
    bench.copy(false);
    fs::hard_link(bench.layout.dir(MEDIA).join(photo), bench.there("upload/camille/ab/.iwe-01.nouveau")).unwrap();
    bench.photo("upload/camille/ab/été.rw2", "retouchée");
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!(fs::read_to_string(bench.there("upload/camille/ab/.iwe-copie")).unwrap(), "une vraie photo");
    assert_eq!(fs::read_to_string(bench.there("upload/camille/ab/.iwe-00.nouveau")).unwrap(), "une autre");
    assert_eq!(fs::read_to_string(bench.layout.dir(MEDIA).join(photo)).unwrap(), "photo");
  }

  #[test]
  fn a_read_only_copy_is_respected_and_told() {
    let bench = Bench::new("lecture-seule");
    bench.copy(false);
    let (photo, there) = ("upload/camille/ab/plage.jpg", bench.there("upload/camille/ab/plage.jpg"));
    let protect = |on| {
      let mut permissions = fs::metadata(&there).unwrap().permissions();
      permissions.set_readonly(on);
      fs::set_permissions(&there, permissions).unwrap();
    };
    protect(true);
    bench.photo(photo, "photo retouchée");
    assert!(bench.copy(false).2.unwrap().contains("lecture seule"));
    assert_eq!(fs::read_to_string(&there).unwrap(), "photo");
    protect(false);
    assert_eq!(bench.copy(false), (1, 0, None));
    // À taille égale et à une seconde près, seule la liste sait que la photo a changé : un refus ne l'efface pas.
    let here = bench.layout.dir(MEDIA).join(photo);
    let date = fs::metadata(&here).unwrap().modified().unwrap() + Duration::from_secs(1);
    fs::write(&here, "PHOTO RETOUCHÉE").unwrap();
    fs::write(&here, "PHOTO retouchée").unwrap();
    File::options().write(true).open(&here).unwrap().set_modified(date).unwrap();
    protect(true);
    for complete in [false, true] {
      assert_eq!(bench.copy(complete).1, 1);
    }
    protect(false);
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!(fs::read_to_string(&there).unwrap(), "PHOTO retouchée");
  }

  /// Le contenu d'un petit fichier, ou la taille d'un gros.
  fn text(path: &Path) -> String {
    let size = fs::metadata(path).unwrap().len();
    if size > 1000 { format!("{size} octets") } else { fs::read_to_string(path).unwrap() }
  }

  /// Fait `change` dès que le fichier commence à s'écrire là-bas. La liste d'un dossier montre vide un fichier encore ouvert :
  /// chacun est interrogé.
  fn during(folder: PathBuf, change: impl FnOnce() + Send + 'static) -> std::thread::JoinHandle<()> {
    let count = move || fs::read_dir(&folder).map_or(0, |entries| entries.flatten().filter(|entry| fs::metadata(entry.path()).is_ok_and(|data| data.len() > 0)).count());
    let before = count();
    std::thread::spawn(move || {
      while count() == before {
        std::hint::spin_loop();
      }
      change();
    })
  }

  #[test]
  fn a_file_that_changes_during_its_copy_is_done_again() {
    let bench = Bench::new("mouvant");
    let (video, big) = ("library/camille/2026/vidéo.mp4", 256_u64 << 20);
    let here = bench.layout.dir(MEDIA).join(video);
    bench.copy(false);
    let resize = |size| File::options().write(true).open(&here).unwrap().set_len(size).unwrap();
    resize(big);
    // Réduit pendant sa copie : l'ancien reste, et le fichier est repris à la fin.
    let path = here.clone();
    let hand = during(bench.there("library/camille/2026"), move || fs::write(path, "courte").unwrap());
    let report = copy(&bench.layout, &bench.settings, false, &mut |_| {});
    hand.join().unwrap();
    assert!(report.bytes > 6, "le premier essai n'a pas été interrompu");
    assert_eq!((report.files, report.failed, report.error), (1, 0, None));
    assert_eq!(text(&bench.there(video)), "courte");
    assert_eq!(fs::read_dir(bench.there("library/camille/2026")).unwrap().count(), 1);
    assert_eq!(bench.copy(false), (0, 0, None));

    // Il change sans cesse : il manque, et l'utilisateur le sait.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    resize(big);
    // Ouvert une fois pour toutes : à chaque fermeture, l'antivirus relirait le fichier entier.
    let (growing, over) = (File::options().write(true).open(&here).unwrap(), stop.clone());
    let hand = std::thread::spawn(move || {
      for size in big.. {
        if over.load(std::sync::atomic::Ordering::SeqCst) {
          break;
        }
        growing.set_len(size).unwrap();
        // La lecture du même fichier doit pouvoir avancer.
        std::thread::sleep(Duration::from_millis(2));
      }
    });
    let (_, failed, error) = bench.copy(false);
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    hand.join().unwrap();
    assert!(failed == 1 && error.as_ref().is_some_and(|error| error.contains("modifié pendant la copie")), "{failed} {error:?}");
    assert_eq!(text(&bench.there(video)), "courte");
  }

  #[test]
  fn a_link_that_appears_while_the_copy_waits_is_seen() {
    let bench = Bench::new("jonction-reprise");
    bench.photo("library/a/p.jpg", "");
    bench.photo("library/b/p.jpg", "celle de B, à garder");
    let media = bench.layout.dir(MEDIA);
    let here = media.join("library/a/p.jpg");
    File::options().write(true).open(&here).unwrap().set_len(256 << 20).unwrap();
    let path = here.clone();
    let hand = during(bench.there("library/a"), move || fs::write(path, "courte").unwrap());
    // La photo a changé : elle attend d'être reprise. Son dossier, là-bas, devient alors un lien vers l'album B d'ici.
    let (album, goal, mut linked) = (bench.there("library/a"), media.join("library/b"), false);
    let report = copy(&bench.layout, &bench.settings, false, &mut |_| {
      if !linked && fs::metadata(&here).is_ok_and(|data| data.len() < 10) && fs::remove_dir(&album).is_ok() {
        link(&album, &goal);
        linked = true;
      }
    });
    hand.join().unwrap();
    assert!(linked && report.failed == 1 && report.error.unwrap().contains("lien vers un autre endroit"));
    assert_eq!(fs::read_to_string(media.join("library/b/p.jpg")).unwrap(), "celle de B, à garder");
  }

  #[test]
  fn two_cuts_in_a_row_lose_no_version() {
    let bench = Bench::new("deux-coupures");
    bench.copy(false);
    let photo = "upload/camille/ab/plage.jpg";
    let old = bench.there("upload/camille/ab/.iwe-000000000000000000000000.ancien");
    // Première coupure : l'ancienne est à l'abri, et la nouvelle pas encore en place.
    fs::rename(bench.there(photo), &old).unwrap();
    let note = serde_json::json!({ "files": [{ "to": bench.there(photo), "new": old.with_extension("nouveau"), "old": old }] });
    json::save(&bench.layout.dir("config").join("copie.encours"), &note).unwrap();
    bench.photo(photo, "photo retouchée");
    let held = fs::OpenOptions::new().read(true).share_mode(3).open(&old).unwrap();
    assert!(bench.copy(true).2.unwrap().contains("attend encore"));
    assert!(!bench.there(photo).exists() && fs::read_to_string(&old).unwrap() == "photo");
    // La photo a quitté Immich entre-temps : ce qui attend se dit quand même.
    let here = bench.layout.dir(MEDIA).join(photo);
    fs::remove_file(&here).unwrap();
    assert!(bench.copy(false).2.unwrap().contains(".ancien"));
    bench.photo(photo, "photo retouchée");
    drop(held);
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!((fs::read_to_string(bench.there(photo)).unwrap().as_str(), old.exists()), ("photo retouchée", false));
  }

  #[test]
  fn an_interrupted_replacement_leaves_the_previous_copy() {
    let mut bench = Bench::new("coupure");
    bench.copy(false);
    let photo = "upload/camille/ab/plage.jpg";
    bench.photo(photo, "photo retouchée");
    // Le disque est déclaré plein : la copie attend, et l'hôte peut l'arrêter à cet instant.
    bench.settings.limits.min_disk_mb = u64::MAX;
    let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      copy(&bench.layout, &bench.settings, false, &mut |_| panic!("arrêt"));
    }));
    assert!(seen.is_err());
    assert_eq!(fs::read_to_string(bench.there(photo)).unwrap(), "photo");
    bench.settings.limits.min_disk_mb = 0;
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!(fs::read_to_string(bench.there(photo)).unwrap(), "photo retouchée");
    assert_eq!(fs::read_dir(bench.there("upload/camille/ab")).unwrap().count(), 2);
  }

  #[test]
  fn a_replacement_that_fails_leaves_the_previous_copy() {
    let bench = Bench::new("refus");
    bench.copy(false);
    let photo = "upload/camille/ab/plage.jpg";
    bench.photo(photo, "photo retouchée");
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(bench.there(photo)).unwrap();
    assert_eq!(bench.copy(false).1, 1);
    drop(held);
    assert_eq!(fs::read_to_string(bench.there(photo)).unwrap(), "photo");
    assert_eq!(fs::read_dir(bench.there("upload/camille/ab")).unwrap().count(), 2);
    assert_eq!(bench.copy(false), (1, 0, None));
  }

  #[test]
  fn a_backup_arrives_whole_or_drives_nothing_away() {
    let mut bench = Bench::new("sauvegardes");
    bench.settings.backup.keep = 1;
    let (here, there) = bench.backups();
    let old = backup_of(&there, 1, "ancienne et saine");
    let new = backup_of(&here, 2, "nouvelle");
    let sound = |name: &str| backup::verify(&there, name).is_ok();

    // Abîmée ici : elle ne part pas, et l'ancienne reste.
    fs::write(here.join(&new).join("base.dump"), "nouv").unwrap();
    assert!(bench.copy(false).2.unwrap().contains("abîmée"));
    assert!(sound(&old) && !there.join(&new).exists());

    // Incomplète là-bas : elle est refaite. L'ancienne part la semaine venue, une fois la nouvelle relue.
    fs::write(here.join(&new).join("base.dump"), "nouvelle").unwrap();
    backup_of(&there, 2, "nouvelle");
    fs::write(there.join(&new).join("base.dump"), "nouv").unwrap();
    assert_eq!(bench.copy(false).2, None);
    assert!(sound(&new) && sound(&old));
    assert_eq!(bench.copy(true).2, None);
    assert!(sound(&new) && !there.join(&old).exists());

    // Même taille, autre contenu : vu à la relecture complète.
    fs::write(there.join(&new).join("base.dump"), "NOUVELLE").unwrap();
    assert_eq!(bench.copy(false), (0, 0, None));
    assert!(!sound(&new));
    assert_eq!(bench.copy(true).2, None);
    assert!(sound(&new));
  }

  #[test]
  fn the_last_sound_backup_there_outlives_damaged_ones() {
    let mut bench = Bench::new("derniere-saine");
    bench.settings.backup.keep = 1;
    let (here, there) = bench.backups();
    let names = [(1, "saine"), (5, "abîmée")].map(|(day, dump)| backup_of(&there, day, dump));
    fs::write(there.join(&names[1]).join("base.dump"), "ABîMéE").unwrap();
    let sound = |name: &str| backup::verify(&there, name).is_ok();
    // Rien ici pour prendre la relève : rien ne s'efface là-bas, et l'abîmée est signalée.
    let (files, failed, error) = bench.copy(true);
    assert!((files, failed) == (3, 1) && error.unwrap().contains("abîmée"));
    assert!(sound(&names[0]) && there.join(&names[1]).exists());
    // La nôtre est plus ancienne que l'abîmée : elle arrive, reste, et l'abîmée est signalée.
    let ours = backup_of(&here, 3, "la nôtre");
    let (_, failed, error) = bench.copy(true);
    assert!(failed == 1 && error.unwrap().contains("abîmée"));
    assert!(sound(&ours) && there.join(&names[1]).exists());
    // Celle qui s'abîme là-bas alors qu'elle est encore ici est refaite.
    fs::remove_dir_all(there.join(&names[1])).unwrap();
    backup_of(&there, 2, "ancienne");
    fs::write(there.join(&ours).join("base.dump"), "LA NôTRE").unwrap();
    assert_eq!(bench.copy(true).2, None);
    assert!(sound(&ours));
  }

  /// Une grosse sauvegarde vide, dont la copie dure plus longtemps qu'un autre fil ne met à réagir.
  fn big_backup_of(folder: &Path, day: u32) -> String {
    let name = backup_of(folder, day, "");
    let (dump, bill) = (folder.join(&name).join(backup::DUMP), folder.join(&name).join(backup::MANIFEST));
    File::options().write(true).open(&dump).unwrap().set_len(512 << 20).unwrap();
    let (sha256, size) = crate::crypto::digest(File::open(&dump).unwrap()).unwrap();
    let mut manifest: serde_json::Value = json::load(&bill).unwrap().unwrap();
    manifest["files"][0]["size"] = size.into();
    manifest["files"][0]["sha256"] = sha256.into();
    json::save(&bill, &manifest).unwrap();
    name
  }

  #[test]
  fn what_is_damaged_after_it_arrived_is_told_and_drives_nothing_away() {
    for cut in [true, false] {
      let mut bench = Bench::new(if cut { "arrivee-coupee" } else { "arrivee-sans-bordereau" });
      bench.settings.backup.keep = 1;
      let (here, there) = bench.backups();
      let old = backup_of(&there, 1, "ancienne et saine");
      let (second, newest) = (big_backup_of(&here, 2), backup_of(&here, 3, "la dernière"));
      // La dernière est déjà arrivée quand la suivante part : elle s'abîme à cet instant.
      let arrived = there.join(&newest);
      let hand = during(there.join(&second), move || {
        if cut { fs::write(arrived.join("base.dump"), "x").unwrap() } else { fs::remove_file(arrived.join(backup::MANIFEST)).unwrap() }
      });
      let (_, failed, error) = bench.copy(true);
      hand.join().unwrap();
      assert!(failed == 1 && error.as_ref().is_some_and(|error| error.contains("incomplète à l'arrivée")), "{failed} {error:?}");
      assert!(backup::verify(&there, &old).is_ok());
    }
  }

  #[test]
  fn a_folder_already_there_is_never_filled() {
    let bench = Bench::new("dossier-pris");
    let (here, there) = bench.backups();
    let name = backup_of(&here, 1, "la nôtre");
    // Le même nom pour Windows, une autre sauvegarde.
    let other = backup_of(&there, 1, "à une autre machine");
    let shouting = there.join(name.to_uppercase());
    fs::rename(there.join(&other), &shouting).unwrap();
    assert!(bench.copy(true).2.unwrap().contains("porte déjà ce nom"));
    assert_eq!(fs::read_to_string(shouting.join("base.dump")).unwrap(), "à une autre machine");
    // Sans bordereau, rien ne dit à qui elle est.
    fs::remove_file(shouting.join(backup::MANIFEST)).unwrap();
    for complete in [false, true] {
      let (_, failed, error) = bench.copy(complete);
      assert!(failed == 1 && error.unwrap().contains("bordereau absent"));
    }
    assert_eq!(fs::read_to_string(shouting.join("base.dump")).unwrap(), "à une autre machine");
    // La nôtre, renommée en majuscules : c'est toujours elle.
    fs::remove_dir_all(&shouting).unwrap();
    assert_eq!(bench.copy(false).2, None);
    fs::rename(there.join(&name), &shouting).unwrap();
    assert_eq!(bench.copy(true), (0, 0, None));
  }

  #[test]
  fn a_backup_cut_on_its_way_starts_again() {
    let mut bench = Bench::new("sauvegarde-coupee");
    let (here, there) = bench.backups();
    let name = big_backup_of(&here, 1);
    bench.copy(false);
    fs::remove_dir_all(there.join(&name)).unwrap();
    // Le disque est déclaré plein : la copie attend, et l'hôte l'arrête à cet instant.
    bench.settings.limits.min_disk_mb = u64::MAX;
    let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      copy(&bench.layout, &bench.settings, false, &mut |_| panic!("arrêt"));
    }));
    assert!(seen.is_err() && there.join(&name).exists());
    bench.settings.limits.min_disk_mb = 0;
    assert_eq!(bench.copy(false), (2, 0, None));
    assert!(backup::verify(&there, &name).is_ok());
  }

  #[test]
  fn the_newest_backup_is_read_again_even_behind_one_of_the_future() {
    let bench = Bench::new("avenir");
    let (here, there) = bench.backups();
    let [name, future] = [1, 2].map(|day| backup_of(&here, day, "la nôtre"));
    let bill = here.join(&future).join(backup::MANIFEST);
    let mut manifest: serde_json::Value = json::load(&bill).unwrap().unwrap();
    manifest["created"] = "2099-01-01 03:30:00".into();
    json::save(&bill, &manifest).unwrap();
    bench.copy(false);
    fs::write(there.join(&name).join("base.dump"), "LA NôTRE").unwrap();
    assert_eq!(bench.copy(true).2, None);
    assert!(backup::verify(&there, &name).is_ok());
  }

  #[test]
  fn nothing_is_erased_before_every_repair_has_succeeded() {
    let mut bench = Bench::new("reparation");
    bench.settings.backup.keep = 2;
    let (here, there) = bench.backups();
    for day in 1..=4 {
      backup_of(&there, day, "saine");
    }
    let [damaged, _] = [3, 4].map(|day| backup_of(&here, day, "saine"));
    let (old, dump) = (there.join("2026-01-01_033000_quotidienne"), there.join(&damaged).join(backup::DUMP));
    fs::write(&dump, "ABIME").unwrap();
    // Le fichier à réparer est tenu : rien ne part.
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&dump).unwrap();
    assert_eq!(bench.copy(true).1, 1);
    assert!(old.join(backup::DUMP).exists());
    drop(held);
    // Sa source disparaît d'ici pendant la copie des photos : elle ne sera pas réparée, et cela se dit.
    let big = bench.layout.dir(MEDIA).join("library/camille/2026/vidéo.mp4");
    File::options().write(true).open(&big).unwrap().set_len(256 << 20).unwrap();
    let source = here.join(&damaged);
    let hand = during(bench.there("library/camille/2026"), move || backup::erase(&source).unwrap());
    let (_, failed, error) = bench.copy(true);
    hand.join().unwrap();
    assert!(failed == 1 && error.as_ref().is_some_and(|error| error.contains("effacée pendant la copie")), "{failed} {error:?}");
    assert!(old.join(backup::DUMP).exists());
    // Réparée, elle compte de nouveau : les deux plus anciennes partent.
    backup_of(&here, 3, "saine");
    assert_eq!(bench.copy(true).2, None);
    bench.copy(true);
    assert!(backup::verify(&there, &damaged).is_ok() && !old.exists());
    assert_eq!(backup::list(&there).len(), 2);
  }

  #[test]
  fn the_last_backup_there_must_be_whole_even_if_it_is_no_longer_here() {
    let bench = Bench::new("derniere-la-bas");
    let (here, there) = bench.backups();
    let last = there.join(backup_of(&there, 5, "la dernière")).join(backup::DUMP);
    backup_of(&here, 2, "la nôtre");
    for cut in [true, false] {
      if cut { fs::write(&last, "x").unwrap() } else { fs::remove_file(&last).unwrap() }
      for complete in [false, true] {
        let (_, failed, error) = bench.copy(complete);
        assert!(failed == 1 && error.unwrap().contains("base.dump"), "{cut} {complete}");
      }
    }
  }

  #[test]
  fn a_rebuilding_cut_short_starts_again() {
    let mut bench = Bench::new("reconstruction");
    bench.copy(false);
    fs::remove_dir_all(bench.there("")).unwrap();
    // Le dossier a disparu de là-bas. Sa reconstruction est coupée avant la fin.
    bench.settings.limits.min_disk_mb = u64::MAX;
    let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      copy(&bench.layout, &bench.settings, false, &mut |_| panic!("arrêt"));
    }));
    assert!(seen.is_err());
    bench.settings.limits.min_disk_mb = 0;
    fs::create_dir_all(bench.there("")).unwrap();
    assert_eq!(bench.copy(false), (3, 0, None));
    assert_eq!(bench.copy(false), (0, 0, None));
  }

  #[test]
  fn what_could_not_be_repaired_is_tried_again_the_next_day() {
    let bench = Bench::new("reprise");
    bench.copy(false);
    let photo = bench.there("upload/camille/ab/plage.jpg");
    fs::write(&photo, "ph").unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&photo).unwrap();
    assert_eq!(bench.copy(true).1, 1);
    assert_eq!(bench.copy(false).1, 1);
    drop(held);
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!(fs::read_to_string(&photo).unwrap(), "photo");
    // Un dossier entier n'a pas pu être relu : la relecture reste à faire.
    let (album, aside) = (bench.there("upload/camille/ab"), bench.root.join("à côté"));
    fs::rename(&album, &aside).unwrap();
    fs::write(&album, "un fichier à la place du dossier").unwrap();
    assert_eq!(bench.copy(true).1, 1);
    fs::remove_file(&album).unwrap();
    assert_eq!(bench.copy(false), (2, 0, None));
  }

  #[test]
  fn a_line_cut_short_does_not_swallow_the_next_one() {
    let bench = Bench::new("ligne-coupee");
    bench.copy(false);
    let (list, cloud) = (bench.layout.dir("config").join("copie.liste"), bench.root.join("cloud"));
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, &text[..text.len() - 5]).unwrap();
    Ledger::open(&bench.layout, &cloud).unwrap().reread().unwrap();
    assert!(Ledger::open(&bench.layout, &cloud).unwrap().unfinished);
    // Une coupure de courant peut aussi laisser des zéros.
    fs::write(&list, format!("{text}\0\0\0\0")).unwrap();
    assert!(Ledger::open(&bench.layout, &cloud).unwrap().unfinished);
  }

  #[test]
  fn an_unreadable_list_is_not_an_empty_one() {
    let bench = Bench::new("liste-tenue");
    bench.copy(false);
    let list = bench.layout.dir("config").join("copie.liste");
    let before = fs::read_to_string(&list).unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(&list).unwrap();
    assert!(bench.copy(false).2.is_some());
    drop(held);
    assert_eq!(fs::read_to_string(&list).unwrap(), before);
  }

  #[test]
  fn the_chosen_folder_leads_to_the_same_place_until_the_end() {
    let bench = Bench::new("racine");
    let (media, cloud) = (bench.layout.dir(MEDIA), bench.root.join("cloud"));
    bench.photo("z/p.jpg", "");
    bench.photo("album/media/z/p.jpg", "un original, à garder");
    let here = media.join("z/p.jpg");
    File::options().write(true).open(&here).unwrap().set_len(256 << 20).unwrap();
    let path = here.clone();
    let hand = during(bench.there("z"), move || fs::write(path, "courte").unwrap());
    // La photo attend d'être reprise. Le dossier de la copie devient alors un lien vers un album d'ici.
    let mut linked = false;
    let report = copy(&bench.layout, &bench.settings, false, &mut |_| {
      if !linked && fs::metadata(&here).is_ok_and(|data| data.len() < 10) && fs::rename(&cloud, bench.root.join("ancien")).is_ok() {
        link(&cloud, &media.join("album"));
        linked = true;
      }
    });
    hand.join().unwrap();
    assert!(linked && report.failed > 0);
    assert_eq!(fs::read_to_string(media.join("album/media/z/p.jpg")).unwrap(), "un original, à garder");
  }

  #[test]
  fn the_folder_checked_first_is_the_one_used_even_after_a_wait() {
    let bench = Bench::new("racine-attente");
    let (media, cloud) = (bench.layout.dir(MEDIA), bench.root.join("cloud"));
    bench.photo("z/p.jpg", "remplacement");
    bench.photo("album/media/z/p.jpg", "un original, à garder");
    // La liste est tenue : la copie l'attend. Le dossier devient alors un lien vers un album d'ici.
    let list = bench.layout.dir("config").join("copie.liste");
    fs::write(&list, format!("1 {}\n", cloud.display())).unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(&list).unwrap();
    let (lock, root, album) = (bench.layout.dir("config").join("copie.verrou"), bench.root.clone(), media.join("album"));
    let hand = std::thread::spawn(move || {
      while !lock.exists() {
        std::thread::sleep(Duration::from_millis(5));
      }
      std::thread::sleep(Duration::from_millis(300));
      fs::rename(&cloud, root.join("ancien")).unwrap();
      link(&cloud, &album);
      drop(held);
    });
    let (files, failed, error) = bench.copy(true);
    hand.join().unwrap();
    assert!(files == 0 && failed > 0 && error.as_ref().is_some_and(|error| error.contains("lien vers un autre endroit")), "{files} {error:?}");
    assert_eq!(fs::read_to_string(media.join("album/media/z/p.jpg")).unwrap(), "un original, à garder");
  }

  #[test]
  fn a_cloud_unplugged_during_the_copy_is_said_to_be_missing() {
    let bench = Bench::new("debranche");
    bench.photo("z/p.jpg", "");
    let here = bench.layout.dir(MEDIA).join("z/p.jpg");
    File::options().write(true).open(&here).unwrap().set_len(256 << 20).unwrap();
    let path = here.clone();
    let hand = during(bench.there("z"), move || fs::write(path, "courte").unwrap());
    let (cloud, mut away) = (bench.root.join("cloud"), false);
    let report = copy(&bench.layout, &bench.settings, false, &mut |_| {
      away = away || fs::metadata(&here).is_ok_and(|data| data.len() < 10) && fs::rename(&cloud, bench.root.join("débranché")).is_ok();
    });
    hand.join().unwrap();
    let error = report.error.unwrap();
    assert!(away && report.failed > 0 && !error.contains(&files::a_link().to_string()), "{error}");
    assert!(!cloud.exists(), "il ne se recrée pas sur le disque");
  }

  #[test]
  fn only_one_copy_runs_at_a_time() {
    let bench = Bench::new("seule");
    let first = alone(&bench.layout).unwrap();
    assert!(bench.copy(false).2.unwrap().contains("se termine encore"));
    drop(first);
    assert_eq!(bench.copy(false), (3, 0, None));
  }

  #[test]
  fn a_backup_linked_elsewhere_is_neither_written_nor_erased() {
    let mut bench = Bench::new("sauvegarde-liee");
    bench.settings.backup.keep = 1;
    let (here, there) = bench.backups();
    let [old, new] = [1, 2].map(|day| backup_of(&here, day, "la nôtre"));
    fs::create_dir_all(&there).unwrap();
    // Là-bas, l'ancienne mène à celle d'ici, et la nouvelle à un dossier étranger.
    let strange = bench.root.join("ailleurs");
    fs::create_dir(&strange).unwrap();
    fs::write(strange.join("base.dump"), "à quelqu'un d'autre").unwrap();
    link(&there.join(&old), &here.join(&old));
    link(&there.join(&new), &strange);
    for complete in [false, true] {
      assert_eq!(bench.copy(complete).1, 2);
    }
    assert!(backup::verify(&here, &old).is_ok() && backup::verify(&here, &new).is_ok());
    assert_eq!(fs::read_to_string(strange.join("base.dump")).unwrap(), "à quelqu'un d'autre");
    assert_eq!(fs::read_dir(&strange).unwrap().count(), 1);
  }

  #[test]
  fn a_backup_that_vanishes_during_the_copy_is_told_and_leaves_nothing() {
    let bench = Bench::new("sauvegarde-effacee");
    let (here, there) = bench.backups();
    let name = big_backup_of(&here, 1);
    let gone = here.join(&name);
    let hand = during(there.join(&name), move || backup::erase(&gone).unwrap());
    let (_, failed, error) = bench.copy(false);
    hand.join().unwrap();
    assert!(failed == 1 && error.as_ref().is_some_and(|error| error.contains("effacée pendant la copie")), "{failed} {error:?}");
    assert!(!there.join(&name).exists());
  }

  #[test]
  fn an_unreadable_manifest_is_told_and_its_backup_left_alone() {
    let bench = Bench::new("bordereau");
    let (here, there) = bench.backups();
    let [one, two] = [1, 2].map(|day| backup_of(&here, day, "la nôtre"));
    backup_of(&there, 1, "autre chose");
    fs::write(there.join(&one).join(backup::MANIFEST), "{").unwrap();
    let (_, failed, error) = bench.copy(false);
    assert!(failed == 1 && error.unwrap().contains("illisible"));
    assert_eq!(fs::read_to_string(there.join(&one).join("base.dump")).unwrap(), "autre chose");
    assert!(backup::verify(&there, &two).is_ok());
    // Sans bordereau du tout, et en lecture seule.
    let dump = there.join(&one).join("base.dump");
    fs::remove_file(there.join(&one).join(backup::MANIFEST)).unwrap();
    let mut permissions = fs::metadata(&dump).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&dump, permissions.clone()).unwrap();
    assert!(bench.copy(false).2.unwrap().contains("bordereau absent"));
    assert_eq!(fs::read_to_string(&dump).unwrap(), "autre chose");
    assert!(backup::erase(&there.join(&one)).is_err());
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&dump, permissions).unwrap();
    // Ici aussi.
    fs::remove_dir_all(there.join(&one)).unwrap();
    fs::write(here.join(&one).join(backup::MANIFEST), "{").unwrap();
    assert!(bench.copy(false).2.unwrap().contains("illisible"));
    assert!(!there.join(&one).exists());
  }

  #[test]
  fn another_backup_of_the_same_name_is_kept_and_told() {
    let bench = Bench::new("homonyme");
    let there = bench.root.join("cloud").join(BACKUPS);
    let name = backup_of(&there, 1, "celle d'une autre machine");
    backup_of(&bench.layout.dir("backups"), 1, "la nôtre");
    assert!(bench.copy(false).2.unwrap().contains("porte déjà ce nom"));
    assert_eq!(fs::read_to_string(there.join(name).join("base.dump")).unwrap(), "celle d'une autre machine");
  }

  #[test]
  fn what_should_be_there_and_is_not_is_told() {
    let mut bench = Bench::new("absents");
    bench.settings.backup.folder = Some(bench.root.join("disque débranché"));
    let (files, failed, error) = bench.copy(false);
    assert_eq!((files, failed), (3, 1), "les photos partent quand même");
    assert!(error.unwrap().contains("disque débranché"));
    bench.settings.backup.folder = None;
    link(&bench.layout.dir(MEDIA).join("library/ailleurs"), &bench.root.join("cloud"));
    assert!(bench.copy(false).2.unwrap().contains("ailleurs : lien"));
    fs::remove_dir(bench.layout.dir(MEDIA).join("library/ailleurs")).unwrap();
    fs::rename(bench.layout.dir(MEDIA), bench.layout.data.join("photos")).unwrap();
    assert_eq!(bench.copy(false).1, 1);
  }

  #[test]
  fn two_names_close_to_each_other_are_two_files() {
    let bench = Bench::new("noms");
    // Le second est le signe du kelvin, que la mise en minuscules confond avec la lettre.
    bench.photo("upload/camille/K.jpg", "lettre");
    bench.photo("upload/camille/\u{212A}.jpg", "kelvin");
    assert_eq!(bench.copy(false), (5, 0, None));
    fs::remove_file(bench.there("upload/camille/\u{212A}.jpg")).unwrap();
    assert_eq!(bench.copy(true), (1, 0, None));
  }
}
