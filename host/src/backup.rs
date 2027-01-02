//! Backups: the database and the settings, in a dated folder, checked then published in one go.
//!
//! The photos are not in them: they stay in `media` and in the user's libraries.

use crate::access::private_dir;
use crate::crypto::{Decrypt, Encrypt, digest};
use crate::language::pick;
use crate::layout::{Layout, SETTINGS};
use crate::machine::free_space;
use crate::postgres::Postgres;
use crate::settings::{Settings, minutes};
use crate::{drives, files, former, json, logs};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MANIFEST: &str = "sauvegarde.json";
/// Manifest being written, left behind by a sudden stop.
const MANIFEST_DRAFT: &str = "sauvegarde.tmp";
pub const DUMP: &str = "base.dump";
const PARTIAL: &str = ".partiel-";
/// Past this age, a temporary folder is abandoned. Before it, another computer may still be writing it.
const ABANDONED: Duration = Duration::from_secs(48 * 3600);
const FORMAT: u32 = 1;
/// Files of `config` copied as they are. The internal passwords are not among them: they are made again.
const CONFIG: &[&str] = &[SETTINGS, IMMICH_CONFIG];
/// Immich settings fixed by hand, if there are any.
const IMMICH_CONFIG: &str = "immich.json";
/// Backups kept before each update or restore.
const KEEP_SAFETY: usize = 3;
const MIN_FREE: u64 = 500 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
  Daily,
  Manual,
  /// Before an update or a restore.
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
  /// Installed version, which sets Immich's own.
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

/// The server waits for these files before a restore or an update: a drive that stops answering would freeze it.
/// A cloud or a share gets the backups through the copy, which has its own process.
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

/// Writes a complete backup. Nothing shows in the list before the last step.
///
/// Like every function that changes the backup folder, to be called while holding `Shared::backups`.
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

/// Puts the manifest in place, which makes the backup checkable.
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

/// True for a name such as `new_name` makes them.
fn is_ours(name: &str) -> bool {
  let Some((date, rest)) = name.split_at_checked(18) else { return false };
  let reasons = [Reason::Daily, Reason::Manual, Reason::Safety, Reason::Imported];
  logs::has_shape(date, b"0000-00-00_000000_") && reasons.iter().any(|reason| rest.split('-').next().is_some_and(|kind| kind.eq_ignore_ascii_case(reason.suffix())))
}

/// Finished backups, most recent first. A folder that does not answer counts as an empty one.
pub fn list(folder: &Path) -> Vec<Listed> {
  read(folder).map(|(backups, _)| backups).unwrap_or_default()
}

/// The same list, then the backups whose manifest is missing or unreadable, or the error of the folder.
///
/// A link is not in it: what it shows is not ours, and yet would be erased in its turn.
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
      // Without a manifest, a database and a name like ours say that the backup was once complete.
      Ok(None) if !is_ours(&name) || matches!(entry.path().join(DUMP).try_exists(), Ok(false)) => {}
      _ => unreadable.push(name),
    }
  }
  backups.sort_by(|a, b| (&b.manifest.created, &b.name).cmp(&(&a.manifest.created, &a.name)));
  Ok((backups, unreadable))
}

/// The most recent of a list, leaving out those misdated by a wrong clock.
pub fn newest(backups: &[Listed]) -> Option<&Listed> {
  let now = logs::timestamp();
  backups.iter().find(|backup| !is_misdated(&backup.manifest.created, &now))
}

/// Date of the last backup. Being listed is not enough: its files are there.
pub fn last(folder: &Path) -> Option<String> {
  let mut backups = list(folder);
  backups.retain(|backup| backup.is_whole(folder));
  newest(&backups).map(|backup| backup.manifest.created.clone())
}

/// True for a date that cannot be read, or is more than a day in the future: it comes from a wrong clock.
fn is_misdated(date: &str, now: &str) -> bool {
  logs::minutes(date).is_none_or(|date| logs::minutes(now).is_some_and(|now| date > now + 1440))
}

impl Listed {
  /// Its files, the manifest last. Empty if another version of the program wrote it.
  pub fn parts(&self) -> Vec<(String, Option<u64>)> {
    let names: BTreeSet<&str> = self.manifest.files.iter().map(|file| file.name.as_str()).collect();
    if self.manifest.format != FORMAT || names.len() != self.manifest.files.len() || names.iter().any(|name| check_name(name).is_err()) {
      return Vec::new();
    }
    let files = self.manifest.files.iter().map(|file| (file.name.clone(), Some(file.size)));
    files.chain([(MANIFEST.to_owned(), None)]).collect()
  }

  /// True if everything the manifest lists is there, with the right size. Reads no content: see `verify`.
  pub fn is_whole(&self, folder: &Path) -> bool {
    let path = folder.join(&self.name);
    let size = |name: &str| fs::symlink_metadata(path.join(name)).ok().filter(fs::Metadata::is_file).map(|data| data.len());
    let parts = self.parts();
    parts.iter().any(|(name, _)| name == DUMP)
      && !files::is_link(&path.join("config"))
      && parts.iter().filter_map(|(name, known)| Some((name, (*known)?))).all(|(name, known)| size(name) == Some(known))
  }

  /// True if both manifests say the same thing.
  pub fn same_as(&self, other: &Self) -> bool {
    self.manifest == other.manifest
  }
}

/// Erases the folder of a backup and nothing else: what someone put there stays, no link is followed, and a read-only
/// backup is kept. The manifest goes last: if interrupted, the removal can be taken up again.
pub fn erase(path: &Path) -> io::Result<()> {
  let config = path.join("config");
  if files::is_link(path) || files::is_link(&config) {
    return Err(files::a_link());
  }
  let content: Vec<PathBuf> = [path.join(DUMP)].into_iter().chain(known_config().map(|name| config.join(name))).collect();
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
  // Empty, it is in nobody's way.
  let _ = files::remove_if_empty(path);
  Ok(())
}

/// Removes the oldest automatic backups. Those the user asked for stay, and so do those `held`
/// points to. Returns those that turned out to be incomplete or damaged.
///
/// Nothing is erased before `keep` more recent backups have been read through: neither their place nor their size proves
/// their content. A backup in another format, or misdated, does not count and is not erased.
pub fn rotate(folder: &Path, keep: usize, held: impl Fn(&str) -> bool) -> Vec<(String, io::Error)> {
  let (old, damaged) = outdated(folder, keep, held, &mut || ());
  for name in old {
    let _ = erase(&folder.join(name));
  }
  damaged
}

/// What `rotate` would erase, then the damaged backups it found. `beat`: see `examine`.
pub fn outdated(folder: &Path, keep: usize, held: impl Fn(&str) -> bool, beat: &mut dyn FnMut()) -> (Vec<String>, Vec<(String, io::Error)>) {
  let (backups, now) = (list(folder), logs::timestamp());
  let (mut old, mut damaged) = (Vec::new(), Vec::new());
  for (reason, keep) in [(Reason::Daily, keep.max(1)), (Reason::Safety, KEEP_SAFETY)] {
    let counts = |backup: &&Listed| {
      let Manifest { format, created, reason: its, .. } = &backup.manifest;
      *its == reason && *format == FORMAT && !is_misdated(created, &now)
    };
    let mut rest = backups.iter().filter(counts);
    // Nothing to erase: no need to read again.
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

/// A backup from the list, never a path given by the caller.
fn find(folder: &Path, name: &str) -> io::Result<Listed> {
  let missing = || io::Error::other(pick("sauvegarde introuvable", "backup not found"));
  list(folder).into_iter().find(|backup| backup.name == name).ok_or_else(missing)
}

pub fn delete(folder: &Path, name: &str) -> io::Result<()> {
  find(folder, name).and_then(|backup| erase(&folder.join(backup.name)))
}

/// Reads every file again before using it: a damaged backup never replaces healthy data.
pub fn verify(folder: &Path, name: &str) -> io::Result<(PathBuf, Manifest)> {
  examine(folder, name, &mut || ())
}

/// A file that gives a sign at each read.
struct Beating<'a>(File, &'a mut dyn FnMut());

impl Read for Beating<'_> {
  fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
    (self.1)();
    self.0.read(buffer)
  }
}

/// `verify`, calling `beat` as long as reading makes progress: on a slow cloud, a large database takes hours.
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

/// Settings of a backup, if they are usable.
pub fn settings(path: &Path) -> io::Result<Settings> {
  let config = path.join("config");
  let settings: Settings = match json::load(&config.join(SETTINGS))? {
    Some(settings) => settings,
    None => json::load(&config.join(former::SETTINGS))?.unwrap_or_default(),
  };
  settings.check().map_err(io::Error::other)?;
  Ok(settings)
}

/// Puts the settings of the backup back: Immich's as they are, and `wanted`, ours. A backup without any stands for the
/// original settings: these are written too, otherwise the old ones would come back at the next
/// start. If something fails, both files are those from before.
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

/// True if the time of the daily backup has passed since the last successful one.
pub fn due(now: &str, time: &str, last: Option<&str>) -> bool {
  let (Some(now), Some(time)) = (logs::minutes(now), minutes(time)) else { return false };
  // A backup missed while the computer was off is made up for when it comes back.
  let expected = now - (now - i64::from(time)).rem_euclid(1440);
  // Dated in the future, the last one was made with a wrong clock: it does not count.
  last.and_then(logs::minutes).is_none_or(|last| last < expected || last > now + 1440)
}

/// Minutes since the last time the daily backup should have been made.
pub fn lateness(now: &str, time: &str) -> Option<i64> {
  Some((logs::minutes(now)? - i64::from(minutes(time)?)).rem_euclid(1440))
}

/// The chosen folder may be on a drive that no longer answers. Nothing essential must wait for it forever.
pub fn check_answer(folder: &Path, limit: Duration) -> io::Result<()> {
  let (sender, answer) = std::sync::mpsc::channel();
  let asked = folder.to_owned();
  std::thread::Builder::new().name("folder".into()).stack_size(256 << 10).spawn(move || {
    let _ = fs::metadata(asked);
    let _ = sender.send(());
  })?;
  answer.recv_timeout(limit).map_err(|_| io::Error::other(say!("{} ne répond pas", "{} does not answer", folder.display())))
}

/// Erases what an interrupted backup left behind.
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

/// Files of `config` that a backup may hold, whatever its age.
fn known_config() -> impl Iterator<Item = &'static str> {
  CONFIG.iter().copied().chain([former::SETTINGS])
}

fn check_name(name: &str) -> io::Result<()> {
  let config = name.strip_prefix("config/").is_some_and(|name| known_config().any(|known| known == name));
  if config || name == DUMP || name == MANIFEST {
    return Ok(());
  }
  Err(io::Error::other(say!("fichier inattendu dans la sauvegarde : {name}", "unexpected file in the backup: {name}")))
}

// ----- Portable export -----

/// Writes the backup to a single file encrypted with a passphrase, which can be used on another computer.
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
  // Never over an existing file, whoever it belongs to.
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

/// Files an export in the list of backups, where it can be restored like the others.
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
    // The last encrypted block is only checked once read to the end.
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
  use crate::files::tests::Folder;
  use std::os::windows::fs::OpenOptionsExt;

  fn sample(folder: &Path, reason: Reason, day: u32) -> String {
    let name = format!("2026-01-{day:02}_033000_{}", reason.suffix());
    let path = folder.join(&name);
    fs::create_dir_all(path.join("config")).unwrap();
    fs::write(path.join(DUMP), format!("base {day}")).unwrap();
    fs::write(path.join("config/settings.json"), r#"{"web":{"port":9000}}"#).unwrap();
    let files = [DUMP, "config/settings.json"].map(str::to_owned).to_vec();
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
    fs::create_dir_all(folder.0.join("holiday photos")).unwrap();
    // The oldest safety copy is being restored: it must not disappear.
    let pinned = "2026-01-01_033000_securite";
    assert!(rotate(&folder.0, 2, |name| name == pinned).is_empty());
    assert!(verify(&folder.0, pinned).is_ok());
    let left = list(&folder.0);
    let count = |reason| left.iter().filter(|backup| backup.manifest.reason == reason).count();
    assert_eq!((count(Reason::Daily), count(Reason::Safety), count(Reason::Manual)), (2, 4, 1));
    assert_eq!(left[0].manifest.created, "2026-01-05 03:30:00");
    assert!(folder.0.join("holiday photos").exists());
  }

  #[test]
  fn a_broken_backup_never_drives_a_sound_one_away() {
    let folder = Folder::new("healthy");
    let names: Vec<String> = (1..=4).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    fs::remove_file(folder.0.join(&names[3]).join(DUMP)).unwrap();
    fs::write(folder.0.join(&names[2]).join(DUMP), "ba").unwrap();
    rotate(&folder.0, 1, |_| false);
    assert!(verify(&folder.0, &names[1]).is_ok(), "the last healthy one stays");
    assert!(!folder.0.join(&names[0]).exists(), "the one before can go");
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
    // With the next one, two healthy ones are more recent: neither the old one nor the damaged one is needed.
    sample(&folder.0, Reason::Daily, 4);
    assert_eq!(damaged(), Vec::<String>::new());
    assert!(list(&folder.0).iter().all(|backup| backup.name > names[1]) && list(&folder.0).len() == 2);
  }

  #[test]
  fn an_erasure_cut_short_is_taken_up_again() {
    let folder = Folder::new("erasing");
    let names: Vec<String> = (1..=2).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    let old = folder.0.join(&names[0]);
    for held in [DUMP, "config/settings.json"] {
      let reader = fs::OpenOptions::new().read(true).share_mode(1).open(old.join(held)).unwrap();
      assert!(rotate(&folder.0, 1, |_| false).is_empty());
      assert!(old.join(MANIFEST).exists() && read(&folder.0).unwrap().1.is_empty(), "{held}");
      drop(reader);
    }
    rotate(&folder.0, 1, |_| false);
    assert!(!old.exists());
    // What someone had put there keeps the folder, which is no longer a backup.
    fs::create_dir(&old).unwrap();
    fs::write(old.join("desktop.ini"), "").unwrap();
    assert!(read(&folder.0).unwrap().1.is_empty());
  }

  #[test]
  fn a_long_reading_gives_signs_of_life() {
    let folder = Folder::new("signs");
    let name = sample(&folder.0, Reason::Daily, 1);
    let mut beats = 0;
    examine(&folder.0, &name, &mut || beats += 1).unwrap();
    assert!(beats >= 2);
    // The right digest with another size: the manifest contradicts itself.
    let bill = folder.0.join(&name).join(MANIFEST);
    let mut manifest: Manifest = json::load(&bill).unwrap().unwrap();
    manifest.files[0].size += 1;
    json::save(&bill, &manifest).unwrap();
    assert!(verify(&folder.0, &name).is_err());
  }

  #[test]
  fn a_backup_without_its_files_is_not_the_last_one() {
    let folder = Folder::new("last");
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    fs::write(folder.0.join(&names[2]).join(DUMP), "").unwrap();
    assert_eq!(last(&folder.0).unwrap(), "2026-01-02 03:30:00");
    fs::create_dir(folder.0.join("holiday photos")).unwrap();
    fs::remove_file(folder.0.join(&names[1]).join(MANIFEST)).unwrap();
    assert_eq!(read(&folder.0).unwrap().1, [names[1].as_str()]);
    assert_eq!(last(&folder.0).unwrap(), "2026-01-01 03:30:00");
  }

  #[test]
  fn the_right_size_does_not_prove_the_content() {
    let folder = Folder::new("content");
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    fs::write(folder.0.join(&names[2]).join(DUMP), "base 9").unwrap();
    // A manifest that names the database twice.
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
    let folder = Folder::new("clock");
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
    // The clock went back: the latest one looks like the oldest.
    rotate(&folder.0, 1, |name| name == names[1]);
    assert!(folder.0.join(&names[1]).exists());
  }

  #[test]
  fn nothing_is_read_or_erased_through_a_link() {
    let (folder, other) = (Folder::new("links"), Folder::new("links-target"));
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    let moved = other.0.join(&names[0]);
    fs::rename(folder.0.join(&names[0]), &moved).unwrap();
    files::tests::link(&folder.0.join(&names[0]), &moved);
    // In the second one, only the settings folder is a link.
    fs::rename(folder.0.join(&names[1]).join("config"), other.0.join("config")).unwrap();
    files::tests::link(&folder.0.join(&names[1]).join("config"), &other.0.join("config"));
    assert_eq!(list(&folder.0).len(), 2);
    rotate(&folder.0, 1, |_| false);
    assert!(moved.join(DUMP).exists() && moved.join(MANIFEST).exists() && other.0.join("config/settings.json").exists());
    assert!(delete(&folder.0, &names[0]).is_err() && delete(&folder.0, &names[1]).is_err());
    assert!(moved.join(DUMP).exists() && other.0.join("config/settings.json").exists());
  }

  #[test]
  fn what_was_left_in_an_old_backup_survives_it() {
    let folder = Folder::new("intruder");
    let names: Vec<String> = (1..=3).map(|day| sample(&folder.0, Reason::Daily, day)).collect();
    let photo = folder.0.join(&names[0]).join("photo.jpg");
    fs::write(&photo, "someone else's").unwrap();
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
    let folder = Folder::new("check");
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
    let folder = Folder::new("neighbor");
    fs::create_dir_all(folder.0.join(".partiel-2026-01-01_033000_quotidienne")).unwrap();
    clean(&folder.0);
    assert!(folder.0.join(".partiel-2026-01-01_033000_quotidienne").exists());
    assert!(["2026-01-01_033000_quotidienne", "2026-12-31_235959_manuelle-12"].iter().all(|name| is_ours(name)));
    assert!(!["vacances", "2026-01-01_033000_vacances", "2026-01-01 033000_manuelle", "2026-01-01_033000é"].iter().any(|name| is_ours(name)));
    // Abandoned for three days: ours is erased, except what someone put in it; another's stays whole.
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
    fs::write(folder.0.join("albums.partiel"), "someone else's").unwrap();
    export(&folder.0, &name, &target, "a long enough passphrase").unwrap();
    assert_eq!(fs::read_to_string(folder.0.join("albums.partiel")).unwrap(), "someone else's");
  }

  #[test]
  fn settings_come_back_from_a_backup() {
    let folder = Folder::new("settings");
    let path = folder.0.join(sample(&folder.0, Reason::Manual, 1));
    let layout = Layout { root: folder.0.clone(), data: folder.0.join("données"), version: "4.0.1.1".into() };
    layout.create_dirs().unwrap();
    Settings::default().save(&layout).unwrap();
    let wanted = settings(&path).unwrap();
    assert_eq!(wanted.web.port, 9000);
    restore_settings(&layout, &path, &wanted).unwrap();
    assert_eq!(Settings::load(&layout).unwrap().web.port, 9000);

    // Taken before any setting, it has none: the original ones come back.
    fs::remove_file(path.join("config/settings.json")).unwrap();
    restore_settings(&layout, &path, &settings(&path).unwrap()).unwrap();
    assert_eq!(Settings::load(&layout).unwrap().web.port, Settings::default().web.port);
  }

  #[test]
  fn settings_come_back_together_or_not_at_all() {
    let folder = Folder::new("whole");
    let path = folder.0.join(sample(&folder.0, Reason::Manual, 1));
    let layout = Layout { root: folder.0.clone(), data: folder.0.join("données"), version: "4.0.1.1".into() };
    layout.create_dirs().unwrap();
    Settings::default().save(&layout).unwrap();
    fs::write(path.join("config").join(IMMICH_CONFIG), "nouveau").unwrap();
    let (immich, wanted) = (layout.dir("config").join(IMMICH_CONFIG), settings(&path).unwrap());

    // Held by another program, our file cannot be replaced.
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
    export(&folder.0, &name, &file, "a long enough passphrase").unwrap();
    let raw = fs::read(&file).unwrap();
    assert!(!raw.windows(6).any(|window| window == b"config"));

    let other = Folder::new("import");
    assert!(import(&other.0, &file, "another long passphrase").is_err());
    assert_eq!(fs::read_dir(&other.0).unwrap().count(), 0);
    let imported = import(&other.0, &file, "a long enough passphrase").unwrap();
    let (path, manifest) = verify(&other.0, &imported).unwrap();
    assert_eq!(manifest.version, "4.0.1.1");
    assert_eq!(fs::read_to_string(path.join(DUMP)).unwrap(), "base 1");
    assert_eq!(settings(&path).unwrap().web.port, 9000);
    for foreign in ["config/secrets.json", "config/../settings.json", "settings.json", "../base.dump"] {
      assert!(check_name(foreign).is_err(), "{foreign}");
    }
  }

  #[test]
  fn a_daily_backup_is_due_once_and_catches_up() {
    let due = |now: &str, last: &str| due(now, "03:30", Some(last));
    assert!(!due("2026-03-01 03:29:00", "2026-02-28 03:30:10"));
    assert!(due("2026-03-01 03:30:00", "2026-02-28 03:30:10"));
    assert!(!due("2026-01-02 12:00:00", "2026-01-02 03:31:00"));
    // Computer off for several nights: caught up on its return, then the daily one at its time.
    assert!(due("2026-01-05 01:00:00", "2026-01-02 03:31:00"));
    assert!(!due("2026-01-05 01:10:00", "2026-01-05 01:00:00"));
    assert!(due("2026-01-05 03:30:00", "2026-01-05 01:00:00"));
    assert!(super::due("2026-01-05 01:00:00", "03:30", None));
    assert_eq!((lateness("2026-01-05 05:40:00", "03:30"), lateness("2026-01-05 03:29:00", "03:30")), (Some(130), Some(1439)));
    // The clock was a year ahead, then was set right.
    assert!(due("2026-01-05 01:00:00", "2027-01-04 03:31:00"));
    assert!(!due("2026-01-05 01:00:00", "2026-01-05 01:40:00"));
  }
}
