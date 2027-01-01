//! Sauvegardes : la base et les réglages, dans un dossier daté, vérifié puis publié d'un bloc.
//!
//! Les photos n'y sont pas : elles restent dans `media` et dans les bibliothèques de l'utilisateur.

use crate::access::private_dir;
use crate::crypto::{Decrypt, Encrypt, digest};
use crate::language::pick;
use crate::layout::Layout;
use crate::machine::free_space;
use crate::postgres::Postgres;
use crate::settings::{Settings, minutes};
use crate::{drives, files, json, logs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MANIFEST: &str = "sauvegarde.json";
/// Bordereau en cours d'écriture, laissé par un arrêt brutal.
const MANIFEST_DRAFT: &str = "sauvegarde.tmp";
pub const DUMP: &str = "base.dump";
const PARTIAL: &str = ".partiel-";
/// Au-delà, un dossier provisoire est abandonné. En deçà, un autre ordinateur l'écrit peut-être encore.
const ABANDONED: Duration = Duration::from_secs(48 * 3600);
const FORMAT: u32 = 1;
/// Fichiers de `config` copiés tels quels. Les mots de passe internes n'y sont pas : ils se refont.
const CONFIG: &[&str] = &["vitrine.json", IMMICH_CONFIG];
/// Réglages d'Immich fixés à la main, s'il y en a.
const IMMICH_CONFIG: &str = "immich.json";
/// Sauvegardes gardées avant chaque mise à jour ou restauration.
const KEEP_SAFETY: usize = 3;
const MIN_FREE: u64 = 500 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
  Daily,
  Manual,
  /// Avant une mise à jour ou une restauration.
  Safety,
  Imported,
}

impl Reason {
  fn suffix(self) -> &'static str {
    match self {
      Reason::Daily => "quotidienne",
      Reason::Manual => "manuelle",
      Reason::Safety => "securite",
      Reason::Imported => "importee",
    }
  }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
  pub format: u32,
  pub created: String,
  pub reason: Reason,
  /// Version installée, qui fixe celle d'Immich.
  pub version: String,
  pub files: Vec<Entry>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
  pub name: String,
  pub size: u64,
  pub sha256: String,
}

#[derive(Clone, Serialize)]
pub struct Listed {
  pub name: String,
  pub size: u64,
  #[serde(flatten)]
  pub manifest: Manifest,
}

pub fn folder(layout: &Layout, settings: &Settings) -> PathBuf {
  settings.backup.folder.clone().unwrap_or_else(|| layout.dir("backups"))
}

/// Le serveur attend ces fichiers avant une restauration ou une mise à jour : un lecteur qui ne répond plus le figerait.
/// Un cloud ou un partage reçoit les sauvegardes par la copie, qui a son propre processus.
pub fn suitable(folder: Option<&Path>) -> Result<(), String> {
  let letter = |folder: &Path| folder.to_string_lossy().chars().next().unwrap_or_default().to_ascii_uppercase();
  if folder.is_none_or(|folder| folder.is_absolute() && drives::local().contains(letter(folder))) {
    return Ok(());
  }
  Err(pick(
    "Choisissez un dossier sur un disque de ce PC. Pour un cloud, utilisez la copie.",
    "Choose a folder on a drive of this computer. For a cloud, use the copy.",
  ).into())
}

/// Écrit une sauvegarde complète. Rien n'apparaît dans la liste avant la dernière étape.
///
/// Comme toutes les fonctions qui changent le dossier des sauvegardes, à appeler en tenant `Shared::backups`.
pub fn create(postgres: &Postgres, folder: &Path, reason: Reason) -> io::Result<String> {
  private_dir(folder)?;
  clean(folder);
  let last = list(folder).first().map_or(0, |backup| backup.size);
  check_space(folder, MIN_FREE + 2 * last)?;
  let name = new_name(folder, reason);
  let partial = folder.join(format!("{PARTIAL}{name}"));
  private_dir(&partial)?;
  let result = write(postgres, &partial, reason).and_then(|()| files::rename(&partial, &folder.join(&name)));
  if result.is_err() {
    let _ = fs::remove_dir_all(&partial);
  }
  result.map(|()| name)
}

fn write(postgres: &Postgres, partial: &Path, reason: Reason) -> io::Result<()> {
  let mut files = vec![DUMP.to_owned()];
  postgres.dump(&partial.join(DUMP))?;
  fs::create_dir(partial.join("config"))?;
  for name in CONFIG.iter().map(|name| format!("config/{name}")) {
    match fs::copy(postgres.layout.data.join(&name), partial.join(&name)) {
      Ok(_) => files.push(name),
      Err(error) if error.kind() == io::ErrorKind::NotFound => {}
      Err(error) => return Err(error),
    }
  }
  seal(partial, files, reason, &postgres.layout.version)
}

/// Pose le bordereau, qui rend la sauvegarde vérifiable.
fn seal(partial: &Path, names: Vec<String>, reason: Reason, version: &str) -> io::Result<()> {
  let mut files = Vec::new();
  for name in names {
    let file = File::options().read(true).write(true).open(partial.join(&name))?;
    file.sync_all()?;
    let (sha256, size) = digest(file)?;
    files.push(Entry { name, size, sha256 });
  }
  let manifest = Manifest { format: FORMAT, created: logs::timestamp(), reason, version: version.into(), files };
  json::save(&partial.join(MANIFEST), &manifest)
}

fn new_name(folder: &Path, reason: Reason) -> String {
  let base = format!("{}_{}", logs::timestamp().replace(':', "").replace(' ', "_"), reason.suffix());
  let free = |name: &String| [name.clone(), format!("{PARTIAL}{name}")].iter().all(|name| fs::symlink_metadata(folder.join(name)).is_err());
  (1..).map(|index| if index == 1 { base.clone() } else { format!("{base}-{index}") }).find(free).unwrap_or(base)
}

/// Vrai pour un nom tel que `new_name` les compose.
fn is_ours(name: &str) -> bool {
  let Some((date, rest)) = name.split_at_checked(18) else { return false };
  let reasons = [Reason::Daily, Reason::Manual, Reason::Safety, Reason::Imported];
  logs::has_shape(date, b"0000-00-00_000000_") && reasons.iter().any(|reason| rest.split('-').next().is_some_and(|kind| kind.eq_ignore_ascii_case(reason.suffix())))
}

/// Sauvegardes terminées, la plus récente d'abord. Un dossier qui ne répond pas vaut un dossier vide.
pub fn list(folder: &Path) -> Vec<Listed> {
  read(folder).map(|(backups, _)| backups).unwrap_or_default()
}

/// La même liste, puis les sauvegardes dont le bordereau manque ou ne se lit pas, ou l'erreur du dossier.
///
/// Un lien n'y figure pas : ce qu'il montre n'est pas à nous, et serait pourtant effacé à son tour.
pub fn read(folder: &Path) -> io::Result<(Vec<Listed>, Vec<String>)> {
  let (mut backups, mut unreadable) = (Vec::new(), Vec::new());
  for entry in fs::read_dir(folder)? {
    let entry = entry?;
    let Ok(name) = entry.file_name().into_string() else { continue };
    if name.starts_with('.') || !entry.file_type()?.is_dir() {
      continue;
    }
    match json::load::<Manifest>(&entry.path().join(MANIFEST)) {
      Ok(Some(manifest)) => backups.push(Listed { name, size: manifest.files.iter().map(|file| file.size).sum(), manifest }),
      // Sans bordereau, une base et un nom comme les nôtres disent que la sauvegarde a été entière.
      Ok(None) if !is_ours(&name) || matches!(entry.path().join(DUMP).try_exists(), Ok(false)) => {}
      _ => unreadable.push(name),
    }
  }
  backups.sort_by(|a, b| (&b.manifest.created, &b.name).cmp(&(&a.manifest.created, &a.name)));
  Ok((backups, unreadable))
}

/// La plus récente d'une liste, sans celles qu'une horloge fausse a mal datées.
pub fn newest(backups: &[Listed]) -> Option<&Listed> {
  let now = logs::timestamp();
  backups.iter().find(|backup| !is_misdated(&backup.manifest.created, &now))
}

/// Date de la dernière sauvegarde. Il ne suffit pas qu'elle soit annoncée : ses fichiers sont là.
pub fn last(folder: &Path) -> Option<String> {
  let mut backups = list(folder);
  backups.retain(|backup| backup.is_whole(folder));
  newest(&backups).map(|backup| backup.manifest.created.clone())
}

/// Vrai pour une date illisible, ou de plus d'un jour dans l'avenir : elle vient d'une horloge fausse.
fn is_misdated(date: &str, now: &str) -> bool {
  logs::minutes(date).is_none_or(|date| logs::minutes(now).is_some_and(|now| date > now + 1440))
}

impl Listed {
  /// Ses fichiers, le bordereau en dernier. Vide si une autre version du programme l'a écrite.
  pub fn parts(&self) -> Vec<(String, Option<u64>)> {
    let names: BTreeSet<&str> = self.manifest.files.iter().map(|file| file.name.as_str()).collect();
    if self.manifest.format != FORMAT || names.len() != self.manifest.files.len() || names.iter().any(|name| check_name(name).is_err()) {
      return Vec::new();
    }
    let files = self.manifest.files.iter().map(|file| (file.name.clone(), Some(file.size)));
    files.chain([(MANIFEST.to_owned(), None)]).collect()
  }

  /// Vrai si tout ce que le bordereau annonce est là, à la bonne taille. Ne lit aucun contenu : voir `verify`.
  pub fn is_whole(&self, folder: &Path) -> bool {
    let path = folder.join(&self.name);
    let size = |name: &str| fs::symlink_metadata(path.join(name)).ok().filter(fs::Metadata::is_file).map(|data| data.len());
    let parts = self.parts();
    parts.iter().any(|(name, _)| name == DUMP)
      && !files::is_link(&path.join("config"))
      && parts.iter().filter_map(|(name, known)| Some((name, (*known)?))).all(|(name, known)| size(name) == Some(known))
  }

  /// Vrai si les deux bordereaux disent la même chose.
  pub fn same_as(&self, other: &Self) -> bool {
    self.manifest == other.manifest
  }
}

/// Efface le dossier d'une sauvegarde et rien d'autre : ce que quelqu'un y a rangé reste, aucun lien n'est suivi, et une
/// sauvegarde en lecture seule est gardée. Le bordereau part en dernier : interrompu, l'effacement se reprend.
pub fn erase(path: &Path) -> io::Result<()> {
  let config = path.join("config");
  if files::is_link(path) || files::is_link(&config) {
    return Err(files::a_link());
  }
  let content: Vec<PathBuf> = [path.join(DUMP)].into_iter().chain(CONFIG.iter().map(|name| config.join(name))).collect();
  let manifest = [MANIFEST_DRAFT, MANIFEST].map(|name| path.join(name));
  if let Some(file) = content.iter().chain(&manifest).find(|file| files::is_read_only(file)) {
    return Err(files::read_only(file));
  }
  let remove = |file: &PathBuf| match files::patiently(|| fs::remove_file(file)) {
    Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
    _ => Ok(()),
  };
  content.iter().try_for_each(remove)?;
  files::remove_if_empty(&config)?;
  manifest.iter().try_for_each(remove)?;
  // Vide, il ne gêne plus personne.
  let _ = files::remove_if_empty(path);
  Ok(())
}

/// Retire les plus anciennes sauvegardes automatiques. Celles demandées par l'utilisateur restent, et celles que `held`
/// désigne aussi. Rend celles qui se sont révélées incomplètes ou abîmées.
///
/// Rien ne s'efface avant que `keep` sauvegardes plus récentes aient été relues en entier : ni leur place ni leur taille ne
/// prouvent leur contenu. Une sauvegarde d'un autre format, ou mal datée, ne compte pas et ne s'efface pas.
pub fn rotate(folder: &Path, keep: usize, held: impl Fn(&str) -> bool) -> Vec<(String, io::Error)> {
  let (old, damaged) = outdated(folder, keep, held, &mut || ());
  for name in old {
    let _ = erase(&folder.join(name));
  }
  damaged
}

/// Ce que `rotate` effacerait, puis les sauvegardes abîmées qu'il a trouvées. `beat` : voir `examine`.
pub fn outdated(folder: &Path, keep: usize, held: impl Fn(&str) -> bool, beat: &mut dyn FnMut()) -> (Vec<String>, Vec<(String, io::Error)>) {
  let (backups, now) = (list(folder), logs::timestamp());
  let (mut old, mut damaged) = (Vec::new(), Vec::new());
  for (reason, keep) in [(Reason::Daily, keep.max(1)), (Reason::Safety, KEEP_SAFETY)] {
    let counts = |backup: &&Listed| {
      let Manifest { format, created, reason: its, .. } = &backup.manifest;
      *its == reason && *format == FORMAT && !is_misdated(created, &now)
    };
    let mut rest = backups.iter().filter(counts);
    // Rien à effacer : inutile de relire.
    if rest.clone().skip(keep).all(|backup| held(&backup.name)) {
      continue;
    }
    let mut sound = 0;
    while sound < keep {
      let Some(backup) = rest.next() else { break };
      match examine(folder, &backup.name, beat) {
        Ok(_) => sound += 1,
        Err(error) => damaged.push((backup.name.clone(), error)),
      }
    }
    old.extend(rest.filter(|backup| !held(&backup.name)).map(|backup| backup.name.clone()));
  }
  (old, damaged)
}

/// Une sauvegarde de la liste, jamais un chemin fourni par l'appelant.
fn find(folder: &Path, name: &str) -> io::Result<Listed> {
  let missing = || io::Error::other(pick("sauvegarde introuvable", "backup not found"));
  list(folder).into_iter().find(|backup| backup.name == name).ok_or_else(missing)
}

pub fn delete(folder: &Path, name: &str) -> io::Result<()> {
  find(folder, name).and_then(|backup| erase(&folder.join(backup.name)))
}

/// Relit tous les fichiers avant de s'en servir : une sauvegarde abîmée ne remplace jamais des données saines.
pub fn verify(folder: &Path, name: &str) -> io::Result<(PathBuf, Manifest)> {
  examine(folder, name, &mut || ())
}

/// Un fichier dont chaque lecture fait signe.
struct Beating<'a>(File, &'a mut dyn FnMut());

impl Read for Beating<'_> {
  fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
    (self.1)();
    self.0.read(buffer)
  }
}

/// `verify`, en appelant `beat` tant que la lecture avance : sur un cloud lent, une grosse base demande des heures.
pub fn examine(folder: &Path, name: &str, beat: &mut dyn FnMut()) -> io::Result<(PathBuf, Manifest)> {
  let Listed { manifest, .. } = find(folder, name)?;
  let path = folder.join(name);
  if manifest.format != FORMAT {
    return Err(io::Error::other(pick(
      "cette sauvegarde vient d'une version plus récente du programme",
      "this backup was made by a newer version of the program",
    )));
  }
  let names: BTreeSet<&str> = manifest.files.iter().map(|file| file.name.as_str()).collect();
  if names.len() != manifest.files.len() || !names.contains(DUMP) {
    return Err(io::Error::other(pick(
      "sauvegarde incomplète : la base n'y figure pas",
      "incomplete backup: it does not contain the database",
    )));
  }
  if files::is_link(&path.join("config")) {
    return Err(files::a_link());
  }
  for file in &manifest.files {
    check_name(&file.name)?;
    let named = |error: io::Error| io::Error::new(error.kind(), say!("{} : {error}", "{}: {error}", file.name));
    let (sha256, size) = File::open(path.join(&file.name)).and_then(|opened| digest(Beating(opened, beat))).map_err(named)?;
    if sha256 != file.sha256 || size != file.size {
      return Err(io::Error::other(say!("sauvegarde abîmée : {}", "damaged backup: {}", file.name)));
    }
  }
  Ok((path, manifest))
}

/// Réglages d'une sauvegarde, s'ils sont utilisables.
pub fn settings(path: &Path) -> io::Result<Settings> {
  let settings: Settings = json::load(&path.join("config/vitrine.json"))?.unwrap_or_default();
  settings.check().map_err(io::Error::other)?;
  Ok(settings)
}

/// Remet en place les réglages de la sauvegarde : ceux d'Immich tels quels, et `wanted`, les nôtres. Une sauvegarde
/// qui n'en contient pas vaut les réglages d'origine : ils s'écrivent aussi, sinon les anciens reviendraient au prochain
/// lancement. En cas d'erreur, les deux fichiers sont ceux d'avant.
pub fn restore_settings(layout: &Layout, path: &Path, wanted: &Settings) -> io::Result<()> {
  let Some(bytes) = read_if_present(&path.join("config").join(IMMICH_CONFIG))? else { return wanted.save(layout) };
  let target = layout.dir("config").join(IMMICH_CONFIG);
  let before = read_if_present(&target)?;
  json::replace(&target, &bytes)?;
  wanted.save(layout).inspect_err(|_| {
    let _ = before.map_or_else(|| fs::remove_file(&target), |before| json::replace(&target, &before));
  })
}

fn read_if_present(path: &Path) -> io::Result<Option<Vec<u8>>> {
  match fs::read(path) {
    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
    read => read.map(Some),
  }
}

/// Vrai si l'heure de la sauvegarde quotidienne est passée depuis la dernière réussie.
pub fn due(now: &str, time: &str, last: Option<&str>) -> bool {
  let (Some(now), Some(time)) = (logs::minutes(now), minutes(time)) else { return false };
  // Une sauvegarde manquée pendant que la machine était éteinte se rattrape à son retour.
  let expected = now - (now - i64::from(time)).rem_euclid(1440);
  // Datée de l'avenir, la dernière a été faite avec une horloge fausse : elle ne compte pas.
  last.and_then(logs::minutes).is_none_or(|last| last < expected || last > now + 1440)
}

/// Le dossier choisi est peut-être sur un lecteur qui ne répond plus. Rien d'essentiel ne doit l'attendre sans fin.
pub fn check_answer(folder: &Path, limit: Duration) -> io::Result<()> {
  let (sender, answer) = std::sync::mpsc::channel();
  let asked = folder.to_owned();
  std::thread::Builder::new().name("dossier".into()).stack_size(256 << 10).spawn(move || {
    let _ = fs::metadata(asked);
    let _ = sender.send(());
  })?;
  answer.recv_timeout(limit).map_err(|_| io::Error::other(say!("{} ne répond pas", "{} does not answer", folder.display())))
}

/// Efface ce qu'une sauvegarde interrompue a laissé.
fn clean(folder: &Path) {
  for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
    let age = entry.metadata().and_then(|data| data.modified()).ok().and_then(|date| date.elapsed().ok());
    if entry.file_name().to_string_lossy().strip_prefix(PARTIAL).is_some_and(is_ours) && age.is_some_and(|age| age > ABANDONED) {
      let _ = erase(&entry.path());
    }
  }
}

pub fn check_space(folder: &Path, needed: u64) -> io::Result<()> {
  let free = free_space(folder)?;
  if free < needed {
    return Err(io::Error::other(say!(
      "il faut {} Mo libres, il en reste {}",
      "{} MB of free space are needed, only {} are left",
      needed >> 20,
      free >> 20,
    )));
  }
  Ok(())
}

fn check_name(name: &str) -> io::Result<()> {
  let config = name.strip_prefix("config/").is_some_and(|name| CONFIG.contains(&name));
  if config || name == DUMP || name == MANIFEST {
    return Ok(());
  }
  Err(io::Error::other(say!("fichier inattendu dans la sauvegarde : {name}", "unexpected file in the backup: {name}")))
}

// ----- Export transportable -----

/// Écrit la sauvegarde dans un seul fichier chiffré par une phrase secrète, utilisable sur un autre ordinateur.
pub fn export(folder: &Path, name: &str, target: &Path, passphrase: &str) -> io::Result<()> {
  if passphrase.chars().count() < 10 {
    return Err(io::Error::other(pick(
      "la phrase secrète doit compter au moins 10 caractères",
      "the passphrase must have at least 10 characters",
    )));
  }
  let (path, manifest) = verify(folder, name)?;
  let mut temporary = target.as_os_str().to_owned();
  temporary.push(format!("{PARTIAL}{}", std::process::id()));
  let temporary = PathBuf::from(temporary);
  // Jamais par-dessus un fichier existant, à qui qu'il soit.
  let file = File::create_new(&temporary)?;
  let write = || -> io::Result<()> {
    let mut output = Encrypt::new(passphrase, file)?;
    let names = manifest.files.iter().map(|file| file.name.as_str()).chain([MANIFEST]);
    for name in names {
      let opened = File::open(path.join(name))?;
      put(&mut output, name, opened.metadata()?.len(), opened)?;
    }
    output.write_all(&0u16.to_le_bytes())?;
    output.finish()?.sync_all()
  };
  let result = write().and_then(|()| files::rename(&temporary, target));
  if result.is_err() {
    let _ = fs::remove_file(&temporary);
  }
  result
}

/// Range un export dans la liste des sauvegardes, d'où il se restaure comme les autres.
pub fn import(folder: &Path, source: &Path, passphrase: &str) -> io::Result<String> {
  private_dir(folder)?;
  clean(folder);
  check_space(folder, MIN_FREE + 2 * fs::metadata(source)?.len())?;
  let name = new_name(folder, Reason::Imported);
  let partial = folder.join(format!("{PARTIAL}{name}"));
  let read = || -> io::Result<()> {
    let mut input = Decrypt::new(passphrase, File::open(source)?)?;
    private_dir(&partial)?;
    fs::create_dir(partial.join("config"))?;
    let mut files = Vec::new();
    while let Some((name, size)) = next(&mut input)? {
      check_name(&name)?;
      if io::copy(&mut (&mut input).take(size), &mut File::create(partial.join(&name))?)? != size {
        return Err(io::Error::other(pick("export tronqué", "truncated export")));
      }
      files.push(name);
    }
    let missing = || io::Error::other(pick("export sans bordereau", "export without a manifest"));
    let manifest: Manifest = json::load(&partial.join(MANIFEST))?.ok_or_else(missing)?;
    files.retain(|name| name != MANIFEST);
    for file in &manifest.files {
      if digest(File::open(partial.join(&file.name))?)?.0 != file.sha256 {
        return Err(io::Error::other(say!("export abîmé : {}", "damaged export: {}", file.name)));
      }
    }
    seal(&partial, files, Reason::Imported, &manifest.version)
  };
  let result = read().and_then(|()| files::rename(&partial, &folder.join(&name)));
  if result.is_err() {
    let _ = fs::remove_dir_all(&partial);
  }
  result.map(|()| name)
}

fn put(output: &mut impl Write, name: &str, size: u64, content: impl Read) -> io::Result<()> {
  output.write_all(&(name.len() as u16).to_le_bytes())?;
  output.write_all(name.as_bytes())?;
  output.write_all(&size.to_le_bytes())?;
  if io::copy(&mut content.take(size), output)? == size {
    return Ok(());
  }
  Err(io::Error::other(pick("fichier modifié pendant l'export", "a file changed during the export")))
}

fn next(input: &mut impl Read) -> io::Result<Option<(String, u64)>> {
  let mut length = [0; 2];
  input.read_exact(&mut length)?;
  let length = u16::from_le_bytes(length) as usize;
  if length == 0 {
    // Le dernier bloc chiffré n'est vérifié qu'une fois lu jusqu'au bout.
    let rest = io::copy(input, &mut io::sink())?;
    return if rest == 0 { Ok(None) } else { Err(io::Error::other(pick("export illisible", "unreadable export"))) };
  }
  let mut name = vec![0; length];
  input.read_exact(&mut name)?;
  let mut size = [0; 8];
  input.read_exact(&mut size)?;
  Ok(Some((String::from_utf8(name).map_err(io::Error::other)?, u64::from_le_bytes(size))))
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::os::windows::fs::OpenOptionsExt;

  struct Folder(PathBuf);

  impl Folder {
    fn new(name: &str) -> Self {
      let path = std::env::temp_dir().join(format!("vitrine-{name}-{}", std::process::id()));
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

  fn sample(folder: &Path, reason: Reason, day: u32) -> String {
    let name = format!("2026-01-{day:02}_033000_{}", reason.suffix());
    let path = folder.join(&name);
    fs::create_dir_all(path.join("config")).unwrap();
    fs::write(path.join(DUMP), format!("base {day}")).unwrap();
    fs::write(path.join("config/vitrine.json"), r#"{"web":{"port":9000}}"#).unwrap();
    let files = [DUMP, "config/vitrine.json"].map(str::to_owned).to_vec();
    seal(&path, files, reason, "4.0.1.1").unwrap();
    let mut manifest: Manifest = json::load(&path.join(MANIFEST)).unwrap().unwrap();
    manifest.created = format!("2026-01-{day:02} 03:30:00");
    json::save(&path.join(MANIFEST), &manifest).unwrap();
    name
  }

  #[test]
  fn only_old_automatic_backups_are_removed() {
    let folder = Folder::new("rotation");
    for day in 1..=5 {
      sample(&folder.0, Reason::Daily, day);
      sample(&folder.0, Reason::Safety, day);
    }
    sample(&folder.0, Reason::Manual, 1);
    fs::create_dir_all(folder.0.join("photos de vacances")).unwrap();
    // La plus ancienne copie de sûreté est en cours de restauration : elle ne doit pas disparaître.
    let pinned = "2026-01-01_033000_securite";
    assert!(rotate(&folder.0, 2, |name| name == pinned).is_empty());
    assert!(verify(&folder.0, pinned).is_ok());
    let left = list(&folder.0);
    let count = |reason| left.iter().filter(|backup| backup.manifest.reason == reason).count();
    assert_eq!((count(Reason::Daily), count(Reason::Safety), count(Reason::Manual)), (2, 4, 1));
    assert_eq!(left[0].manifest.created, "2026-01-05 03:30:00");
    assert!(folder.0.join("photos de vacances").exists());
  }

  #[test]
  fn a_broken_backup_never_drives_a_sound_one_away() {
    let folder = Folder::new("saine");
    let names: Vec<String> = (1..=4).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    fs::remove_file(folder.0.join(&names[3]).join(DUMP)).unwrap();
    fs::write(folder.0.join(&names[2]).join(DUMP), "ba").unwrap();
    rotate(&folder.0, 1, |_| false);
    assert!(verify(&folder.0, &names[1]).is_ok(), "la dernière saine reste");
    assert!(!folder.0.join(&names[0]).exists(), "celle d'avant peut partir");
    assert!(folder.0.join(&names[2]).exists() && folder.0.join(&names[3]).exists());
  }

  #[test]
  fn every_backup_that_counts_has_been_read() {
    let folder = Folder::new("quota");
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    fs::write(folder.0.join(&names[1]).join(DUMP), "base 9").unwrap();
    let damaged = || rotate(&folder.0, 2, |_| false).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
    assert_eq!(damaged(), [names[1].as_str()]);
    assert!(verify(&folder.0, &names[0]).is_ok() && folder.0.join(&names[1]).exists());
    // Avec la suivante, deux saines sont plus récentes : ni l'ancienne ni l'abîmée ne servent plus.
    sample(&folder.0, Reason::Daily, 4);
    assert_eq!(damaged(), Vec::<String>::new());
    assert!(list(&folder.0).iter().all(|backup| backup.name > names[1]) && list(&folder.0).len() == 2);
  }

  #[test]
  fn an_erasure_cut_short_is_taken_up_again() {
    let folder = Folder::new("effacement");
    let names: Vec<String> = (1..=2).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    let old = folder.0.join(&names[0]);
    for held in [DUMP, "config/vitrine.json"] {
      let reader = fs::OpenOptions::new().read(true).share_mode(1).open(old.join(held)).unwrap();
      assert!(rotate(&folder.0, 1, |_| false).is_empty());
      assert!(old.join(MANIFEST).exists() && read(&folder.0).unwrap().1.is_empty(), "{held}");
      drop(reader);
    }
    rotate(&folder.0, 1, |_| false);
    assert!(!old.exists());
    // Ce que quelqu'un y avait rangé garde le dossier, qui n'est plus une sauvegarde.
    fs::create_dir(&old).unwrap();
    fs::write(old.join("desktop.ini"), "").unwrap();
    assert!(read(&folder.0).unwrap().1.is_empty());
  }

  #[test]
  fn a_long_reading_gives_signs_of_life() {
    let folder = Folder::new("signes");
    let name = sample(&folder.0, Reason::Daily, 1);
    let mut beats = 0;
    examine(&folder.0, &name, &mut || beats += 1).unwrap();
    assert!(beats >= 2);
    // La bonne empreinte avec une autre taille : le bordereau se contredit.
    let bill = folder.0.join(&name).join(MANIFEST);
    let mut manifest: Manifest = json::load(&bill).unwrap().unwrap();
    manifest.files[0].size += 1;
    json::save(&bill, &manifest).unwrap();
    assert!(verify(&folder.0, &name).is_err());
  }

  #[test]
  fn a_backup_without_its_files_is_not_the_last_one() {
    let folder = Folder::new("derniere");
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    fs::write(folder.0.join(&names[2]).join(DUMP), "").unwrap();
    assert_eq!(last(&folder.0).unwrap(), "2026-01-02 03:30:00");
    fs::create_dir(folder.0.join("photos de vacances")).unwrap();
    fs::remove_file(folder.0.join(&names[1]).join(MANIFEST)).unwrap();
    assert_eq!(read(&folder.0).unwrap().1, [names[1].as_str()]);
    assert_eq!(last(&folder.0).unwrap(), "2026-01-01 03:30:00");
  }

  #[test]
  fn the_right_size_does_not_prove_the_content() {
    let folder = Folder::new("contenu");
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    fs::write(folder.0.join(&names[2]).join(DUMP), "base 9").unwrap();
    // Un bordereau qui nomme deux fois la base.
    let twice = sample(&folder.0, Reason::Daily, 4);
    let bill = folder.0.join(&twice).join(MANIFEST);
    let mut manifest: Manifest = json::load(&bill).unwrap().unwrap();
    manifest.files.push(manifest.files[0].clone());
    json::save(&bill, &manifest).unwrap();

    let damaged = rotate(&folder.0, 1, |_| false);
    assert_eq!(damaged.iter().map(|(name, _)| name).collect::<Vec<_>>(), [&twice, &names[2]]);
    assert!(verify(&folder.0, &names[1]).is_ok() && !folder.0.join(&names[0]).exists());
    assert!(folder.0.join(&names[2]).exists() && folder.0.join(&twice).exists());
  }

  #[test]
  fn a_wrong_clock_drives_no_backup_away() {
    let folder = Folder::new("horloge");
    let names: Vec<String> = (1..=2).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    let future = sample(&folder.0, Reason::Daily, 3);
    for (name, date) in [(&future, "2099-01-01 03:30:00"), (&sample(&folder.0, Reason::Daily, 4), "XXXX")] {
      let bill = folder.0.join(name).join(MANIFEST);
      let mut manifest: Manifest = json::load(&bill).unwrap().unwrap();
      manifest.created = date.into();
      json::save(&bill, &manifest).unwrap();
    }
    assert_eq!(last(&folder.0).unwrap(), "2026-01-02 03:30:00");
    rotate(&folder.0, 1, |_| false);
    assert!(folder.0.join(&names[1]).exists() && folder.0.join(&future).exists() && !folder.0.join(&names[0]).exists());
    // L'horloge a reculé : la dernière faite paraît la plus ancienne.
    rotate(&folder.0, 1, |name| name == names[1]);
    assert!(folder.0.join(&names[1]).exists());
  }

  #[test]
  fn nothing_is_read_or_erased_through_a_link() {
    let (folder, other) = (Folder::new("liens"), Folder::new("liens-cible"));
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    let moved = other.0.join(&names[0]);
    fs::rename(folder.0.join(&names[0]), &moved).unwrap();
    files::tests::link(&folder.0.join(&names[0]), &moved);
    // Dans la deuxième, seul le dossier des réglages est un lien.
    fs::rename(folder.0.join(&names[1]).join("config"), other.0.join("config")).unwrap();
    files::tests::link(&folder.0.join(&names[1]).join("config"), &other.0.join("config"));
    assert_eq!(list(&folder.0).len(), 2);
    rotate(&folder.0, 1, |_| false);
    assert!(moved.join(DUMP).exists() && moved.join(MANIFEST).exists() && other.0.join("config/vitrine.json").exists());
    assert!(delete(&folder.0, &names[0]).is_err() && delete(&folder.0, &names[1]).is_err());
    assert!(moved.join(DUMP).exists() && other.0.join("config/vitrine.json").exists());
  }

  #[test]
  fn what_was_left_in_an_old_backup_survives_it() {
    let folder = Folder::new("intrus");
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    let photo = folder.0.join(&names[0]).join("photo.jpg");
    fs::write(&photo, "à quelqu'un").unwrap();
    rotate(&folder.0, 1, |_| false);
    assert_eq!(list(&folder.0).len(), 1);
    assert!(photo.exists() && !folder.0.join(&names[0]).join(DUMP).exists());
    assert!(!folder.0.join(&names[1]).exists());
  }

  #[test]
  fn a_backup_of_another_format_is_neither_read_nor_removed() {
    let folder = Folder::new("format");
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    let bill = folder.0.join(&names[0]).join(MANIFEST);
    let mut manifest: Manifest = json::load(&bill).unwrap().unwrap();
    manifest.format = FORMAT + 1;
    json::save(&bill, &manifest).unwrap();
    rotate(&folder.0, 1, |_| false);
    let left = list(&folder.0);
    assert_eq!(left.iter().map(|backup| backup.name.as_str()).collect::<Vec<_>>(), [names[2].as_str(), &names[0]]);
    assert!(left[1].parts().is_empty() && !left[1].is_whole(&folder.0) && left[0].is_whole(&folder.0));
  }

  #[test]
  fn a_damaged_or_foreign_backup_is_refused() {
    let folder = Folder::new("verification");
    let name = sample(&folder.0, Reason::Daily, 1);
    assert!(verify(&folder.0, &name).is_ok());
    fs::write(folder.0.join(&name).join(DUMP), "base 2").unwrap();
    assert!(verify(&folder.0, &name).err().unwrap().to_string().contains("abîmée"));
    assert!(delete(&folder.0, "..").is_err() && verify(&folder.0, r"..\autre").is_err());
    let name = sample(&folder.0, Reason::Daily, 2);
    let bill = folder.0.join(&name).join(MANIFEST);
    let mut manifest: Manifest = json::load(&bill).unwrap().unwrap();
    manifest.files.retain(|file| file.name != DUMP);
    json::save(&bill, &manifest).unwrap();
    assert!(verify(&folder.0, &name).err().unwrap().to_string().contains("incomplète"));
  }

  #[test]
  fn what_someone_else_is_writing_is_left_alone() {
    let folder = Folder::new("voisin");
    fs::create_dir_all(folder.0.join(".partiel-2026-01-01_033000_quotidienne")).unwrap();
    clean(&folder.0);
    assert!(folder.0.join(".partiel-2026-01-01_033000_quotidienne").exists());
    assert!(["2026-01-01_033000_quotidienne", "2026-12-31_235959_manuelle-12"].iter().all(|name| is_ours(name)));
    assert!(!["vacances", "2026-01-01_033000_vacances", "2026-01-01 033000_manuelle", "2026-01-01_033000é"].iter().any(|name| is_ours(name)));
    // Abandonnés depuis trois jours : le nôtre s'efface, sauf ce que quelqu'un y a mis ; celui d'un autre reste entier.
    let old = std::time::SystemTime::now() - Duration::from_secs(72 * 3600);
    for (name, file) in [("2026-01-02_033000_manuelle", DUMP), ("2026-01-03_033000_manuelle", "photo.jpg"), ("vacances", DUMP)] {
      let path = folder.0.join(format!("{PARTIAL}{name}"));
      fs::create_dir_all(&path).unwrap();
      fs::write(path.join(file), "").unwrap();
      File::options().access_mode(0x100).custom_flags(0x0200_0000).open(&path).unwrap().set_modified(old).unwrap();
    }
    clean(&folder.0);
    assert!(!folder.0.join(".partiel-2026-01-02_033000_manuelle").exists());
    assert!(folder.0.join(".partiel-2026-01-03_033000_manuelle/photo.jpg").exists() && folder.0.join(".partiel-vacances").join(DUMP).exists());
    let name = sample(&folder.0, Reason::Manual, 1);
    let target = folder.0.join("albums.iwe");
    fs::write(folder.0.join("albums.partiel"), "à quelqu'un d'autre").unwrap();
    export(&folder.0, &name, &target, "une phrase assez longue").unwrap();
    assert_eq!(fs::read_to_string(folder.0.join("albums.partiel")).unwrap(), "à quelqu'un d'autre");
  }

  #[test]
  fn settings_come_back_from_a_backup() {
    let folder = Folder::new("reglages");
    let path = folder.0.join(sample(&folder.0, Reason::Manual, 1));
    let layout = Layout { root: folder.0.clone(), data: folder.0.join("données"), version: "4.0.1.1".into() };
    layout.create_dirs().unwrap();
    Settings::default().save(&layout).unwrap();
    let wanted = settings(&path).unwrap();
    assert_eq!(wanted.web.port, 9000);
    restore_settings(&layout, &path, &wanted).unwrap();
    assert_eq!(Settings::load(&layout).unwrap().web.port, 9000);

    // Prise avant tout réglage, elle n'en contient pas : ce sont ceux d'origine qui reviennent.
    fs::remove_file(path.join("config/vitrine.json")).unwrap();
    restore_settings(&layout, &path, &settings(&path).unwrap()).unwrap();
    assert_eq!(Settings::load(&layout).unwrap().web.port, Settings::default().web.port);
  }

  #[test]
  fn settings_come_back_together_or_not_at_all() {
    let folder = Folder::new("ensemble");
    let path = folder.0.join(sample(&folder.0, Reason::Manual, 1));
    let layout = Layout { root: folder.0.clone(), data: folder.0.join("données"), version: "4.0.1.1".into() };
    layout.create_dirs().unwrap();
    Settings::default().save(&layout).unwrap();
    fs::write(path.join("config").join(IMMICH_CONFIG), "nouveau").unwrap();
    let (immich, wanted) = (layout.dir("config").join(IMMICH_CONFIG), settings(&path).unwrap());

    // Tenu par un autre programme, notre fichier ne peut pas être remplacé.
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(layout.config_file()).unwrap();
    restore_settings(&layout, &path, &wanted).unwrap_err();
    assert!(!immich.exists());
    fs::write(&immich, "ancien").unwrap();
    restore_settings(&layout, &path, &wanted).unwrap_err();
    assert_eq!(fs::read_to_string(&immich).unwrap(), "ancien");

    drop(held);
    restore_settings(&layout, &path, &wanted).unwrap();
    assert_eq!((fs::read_to_string(&immich).unwrap().as_str(), Settings::load(&layout).unwrap().web.port), ("nouveau", 9000));
  }

  #[test]
  fn an_export_travels_and_opens_only_with_its_passphrase() {
    let folder = Folder::new("export");
    let name = sample(&folder.0, Reason::Manual, 1);
    let file = folder.0.join("transport.iwe");
    assert!(export(&folder.0, &name, &file, "court").is_err());
    export(&folder.0, &name, &file, "une phrase assez longue").unwrap();
    let raw = fs::read(&file).unwrap();
    assert!(!raw.windows(6).any(|window| window == b"config"));

    let other = Folder::new("import");
    assert!(import(&other.0, &file, "une autre phrase longue").is_err());
    assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0);
    let imported = import(&other.0, &file, "une phrase assez longue").unwrap();
    let (path, manifest) = verify(&other.0, &imported).unwrap();
    assert_eq!(manifest.version, "4.0.1.1");
    assert_eq!(fs::read_to_string(path.join(DUMP)).unwrap(), "base 1");
    assert_eq!(settings(&path).unwrap().web.port, 9000);
    for foreign in ["config/secrets.json", "config/../vitrine.json", "vitrine.json", "../base.dump"] {
      assert!(check_name(foreign).is_err(), "{foreign}");
    }
  }

  #[test]
  fn a_daily_backup_is_due_once_and_catches_up() {
    let due = |now: &str, last: &str| due(now, "03:30", Some(last));
    assert!(!due("2026-03-01 03:29:00", "2026-02-28 03:30:10"));
    assert!(due("2026-03-01 03:30:00", "2026-02-28 03:30:10"));
    assert!(!due("2026-01-02 12:00:00", "2026-01-02 03:31:00"));
    // Machine éteinte plusieurs nuits : rattrapage au retour, puis celle du jour à son heure.
    assert!(due("2026-01-05 01:00:00", "2026-01-02 03:31:00"));
    assert!(!due("2026-01-05 01:10:00", "2026-01-05 01:00:00"));
    assert!(due("2026-01-05 03:30:00", "2026-01-05 01:00:00"));
    assert!(super::due("2026-01-05 01:00:00", "03:30", None));
    // L'horloge avançait d'un an, puis a été remise à l'heure.
    assert!(due("2026-01-05 01:00:00", "2027-01-04 03:31:00"));
    assert!(!due("2026-01-05 01:00:00", "2026-01-05 01:40:00"));
  }
}
