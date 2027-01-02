//! Copy of the photos and backups to a chosen folder, for example a cloud mounted by RaiDrive.
//!
//! It adds and updates. A photo deleted in Immich stays in the copy; only the old automatic backups
//! are erased there. The work is done in a separate process, started by the host: a remote drive that stops answering
//! holds back nothing else.
//!
//! A file already copied is never opened for writing: its replacement is written next to it, then takes its place
//! (`swap.rs`). Nothing is written through a link. A file that changes while being copied is done again, and the old one
//! stays meanwhile. The copy compares sizes and dates, not contents, otherwise it would have to fetch the whole library
//! back from the cloud.
//!
//! With a remote storage, most originals are no longer on this computer. They only leave it after being copied (`mover.rs`),
//! except those that left before this copy was chosen. The host gives the list of all the originals, from the database: what
//! is not in the copy yet is fetched from there, and the host looks at the end whether anything is missing.

use crate::backup::Listed;
use crate::json::{self, write_line};
use crate::language::pick;
use crate::layout::Layout;
use crate::machine::{stay_behind, tightest};
use crate::settings::Settings;
use crate::files::{Mark, overlap};
use crate::swap::{Swaps, pending, taken};
use crate::{backup, drives, files, logs, store};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Internal command with which the host starts this work.
pub const COMMAND: &str = "copy-files";
/// Reads the whole copy folder again, instead of trusting what was already written there.
pub const COMPLETE: &str = "--complete";
/// Folder of the copy, as the host noted it when starting it: the settings can change in the meantime.
pub const TARGET: &str = "--to";

/// What a copy takes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
  /// The backups only: the photos already live in the remote storage.
  Backups,
  /// And the photos of this computer.
  Here,
  /// And the originals the host listed, wherever they are.
  Everywhere,
}

impl Scope {
  /// How the host asks for it.
  pub fn flag(self) -> Option<&'static str> {
    match self {
      Self::Backups => Some("--backups-only"),
      Self::Here => None,
      Self::Everywhere => Some("--everywhere"),
    }
  }

  pub fn asked(has: impl Fn(&str) -> bool) -> Self {
    [Self::Backups, Self::Everywhere].into_iter().find(|scope| scope.flag().is_some_and(&has)).unwrap_or(Self::Here)
  }
}

const MEDIA: &str = "media";
const BACKUPS: &str = "backups";
/// What Immich makes again by itself, and its own database dumps, which our backups replace.
const LEFT_OUT: [&str; 3] = ["thumbs", "encoded-video", "backups"];

/// A cloud lost between two copies is noticed after this delay at the latest.
const CHECK_EVERY: i64 = 7 * 1440;
/// After this many failures in a row, the whole folder has stopped answering.
const MAX_ROW: u32 = 10;
/// Accepted gap between two dates: some file systems round them to two seconds.
const ROUNDING: i64 = 2000;
const BLOCK: usize = 1 << 20;
/// Bytes copied between two looks at the free space.
const GLANCE: u64 = 64 << 20;
/// Time left for the cloud to send what it keeps on the drive, when space runs short.
const ROOM: Duration = Duration::from_secs(3600);
/// Time left, at the end, for files that were changing while being copied: often an upload from a phone.
const CALM: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 300 });
const CALM_STEP: Duration = Duration::from_millis(if cfg!(test) { 100 } else { 10_000 });
const TELL_EVERY: Duration = Duration::from_secs(2);
/// Gathering a large library takes days: what arrives on this computer meanwhile is copied in between.
const ROUND: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 3600 });

/// Last successful copy, kept in `config\copie.json`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct State {
  pub folder: PathBuf,
  pub finished: Option<String>,
  /// Files and bytes added by this copy.
  pub files: u64,
  pub bytes: u64,
  /// Last complete reading of the folder.
  pub checked: Option<String>,
  /// A backup came too late for it: another copy is due.
  pub again: bool,
}

impl State {
  fn file(layout: &Layout) -> PathBuf {
    layout.dir("config").join("copie.json")
  }

  /// An unreadable state only costs a complete reading.
  pub fn load(layout: &Layout) -> Self {
    json::load(&Self::file(layout)).ok().flatten().unwrap_or_default()
  }

  pub fn save(&self, layout: &Layout) -> io::Result<()> {
    json::save(&Self::file(layout), self)
  }

  /// True if the next copy must read the whole folder again.
  pub fn stale(&self, folder: &Path, now: &str) -> bool {
    let age = logs::minutes(now).zip(self.checked.as_deref().and_then(logs::minutes)).map(|(now, then)| now - then);
    // A date in the future comes from a wrong clock.
    self.folder != folder || age.is_none_or(|age| !(-1440..CHECK_EVERY).contains(&age))
  }

}

/// What the process tells the host, one line at a time.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
  pub files: u64,
  pub bytes: u64,
  /// Files that could not be copied.
  pub failed: u64,
  pub error: Option<String>,
  /// Last line: the work is over, well or badly.
  pub done: bool,
}

/// Refuses a folder where the copy would copy itself.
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
  if settings.store.folder.as_ref().is_some_and(|store| overlap(folder, store)) {
    return Err(pick(
      "Le dossier de la copie et le stockage distant doivent être séparés.",
      "The copy folder and the remote storage must be separate.",
    ).into());
  }
  Ok(())
}

/// The same refusals, with links followed: a junction to the data would read like another folder. Left to the copy,
/// because a remote drive can be slow to answer. Returns where `target` really leads, as it was just checked.
fn check_links(layout: &Layout, settings: &Settings, target: &Path, scope: Scope) -> io::Result<PathBuf> {
  let root = real(target);
  let store = settings.store.folder.clone().filter(|_| scope != Scope::Backups);
  let sources: Vec<_> = [layout.data.clone(), layout.dir(MEDIA), backup::folder(layout, settings)].iter().chain(&store).map(|folder| real(folder)).collect();
  for folder in [target.to_owned(), target.join(MEDIA), target.join(BACKUPS)] {
    let there = if folder == target { root.clone() } else { real(&folder) };
    if sources.iter().any(|source| overlap(source, &there)) {
      return Err(io::Error::other(say!(
        "{} mène au dossier des données, à celui des sauvegardes ou au stockage distant",
        "{} leads to the data folder, to the backup folder or to the remote storage",
        folder.display(),
      )));
    }
  }
  Ok(root)
}

/// Path without links. Some remote drives cannot give it: it then stays as it is written.
fn real(path: &Path) -> PathBuf {
  let found = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
  let text = found.to_string_lossy();
  match text.strip_prefix(r"\\?\UNC\") {
    Some(share) => format!(r"\\{share}").into(),
    None => text.strip_prefix(r"\\?\").unwrap_or(&text).into(),
  }
}

/// True if the file is missing from the copy or has changed. `known`: what it was when we copied it.
fn needed(source: Mark, known: Option<Mark>, there: Option<Mark>) -> bool {
  let Some(there) = there.filter(|there| there.size == source.size) else { return true };
  known.map_or(there.modified + ROUNDING < source.modified, |known| known != source)
}

fn list(layout: &Layout) -> PathBuf {
  layout.dir("config").join("copie.liste")
}

/// Every original Immich knows: the photo, a tab, and its path in `media`. Written by the host before it asks for
/// `Scope::Everywhere`.
pub fn originals(layout: &Layout) -> PathBuf {
  layout.dir("tmp").join("originals.txt")
}

/// Forgets what was copied: the next copy will recognise each file by its size and its two ends.
pub fn forget(layout: &Layout) -> io::Result<()> {
  match files::patiently(|| fs::remove_file(list(layout))) {
    Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
    _ => Ok(()),
  }
}

/// A file of the copy.
#[derive(Clone)]
pub struct Copied {
  /// What it was here when it was copied.
  pub mark: Mark,
  /// Photo it belonged to. Immich can give its name to another one later.
  owner: Option<String>,
}

impl Copied {
  /// Line of the list: that of the mark, then a tab and the photo if it is known.
  fn parse(line: &str) -> Option<(String, Self)> {
    let (name, mark) = Mark::parse(line)?;
    Some(match name.split_once('\t') {
      Some((name, owner)) => (name.to_owned(), Self { mark, owner: Some(owner.to_owned()) }),
      None => (name, Self { mark, owner: None }),
    })
  }

  fn line(&self, name: &str) -> String {
    match &self.owner {
      Some(owner) => self.mark.line(&format!("{name}\t{owner}")),
      None => self.mark.line(name),
    }
  }

  pub fn belongs_to(&self, owner: &str) -> bool {
    self.owner.as_deref() == Some(owner)
  }
}

/// Files the copy to this folder already has. Empty without a list.
pub fn known(layout: &Layout, folder: &Path) -> HashMap<String, Copied> {
  let text = fs::read(list(layout)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()).unwrap_or_default();
  let mut lines = text.lines();
  let ours = lines.next() == Some(&format!("1 {}", folder.display()));
  let mut known: HashMap<_, _> = lines.filter(|_| ours).filter_map(Copied::parse).collect();
  // The last line of a file is the one that counts.
  known.retain(|_, copied| copied.mark != Mark::NEVER);
  known
}

/// Files already copied to a folder. On a cloud, asking every night for the list of thousands of folders would take
/// hours: an ordinary copy trusts this list.
struct Ledger {
  path: PathBuf,
  header: String,
  known: HashMap<String, Copied>,
  /// Those this copy has found again: the others have left the library.
  seen: HashMap<String, Copied>,
  /// Photo to which each original belongs today, when the host gave the list.
  owners: HashMap<String, String>,
  /// Completed along the way: an interrupted copy resumes where it was.
  file: File,
  /// A complete reading has started and did not reach the end: the lines of this list no longer prove anything.
  unfinished: bool,
}

/// Line of the list during a complete reading. Any other line that is not a file has the same effect: the
/// list is damaged, and what is missing cannot be guessed.
const REREADING: &str = "relecture";

impl Ledger {
  fn open(layout: &Layout, folder: &Path) -> io::Result<Self> {
    let path = list(layout);
    let header = format!("1 {}", folder.display());
    // Unreadable is not absent: it may say what is left to do again.
    let text = match files::patiently(|| fs::read(&path)) {
      Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
      other => String::from_utf8_lossy(&other?).into_owned(),
    };
    let mut lines = text.lines();
    let ours = lines.next() == Some(&header);
    let unfinished = ours && lines.clone().any(|line| Mark::parse(line).is_none());
    let known = if ours { lines.filter_map(Copied::parse).collect() } else { HashMap::new() };
    if !ours {
      fs::write(&path, format!("{header}\n"))?;
    }
    let mut file = File::options().append(true).open(&path)?;
    // Cut in the middle of a line, it would swallow the next one.
    if ours && !text.ends_with('\n') {
      file.write_all(b"\n")?;
    }
    Ok(Self { path, header, known, seen: HashMap::new(), owners: HashMap::new(), file, unfinished })
  }

  /// What this file was when it was copied. Under the name of another photo, it must be copied again.
  fn find(&self, name: &str) -> Option<Mark> {
    let copied = self.seen.get(name).or_else(|| self.known.get(name))?;
    let other = copied.owner.as_ref().zip(self.owners.get(name)).is_some_and(|(before, now)| before != now);
    Some(if other { Mark::NEVER } else { copied.mark })
  }

  /// True if the list says whose file it is. Otherwise, only the file of this computer proves that the one of the copy is right.
  fn names_owner(&self, name: &str) -> bool {
    self.seen.get(name).or_else(|| self.known.get(name)).is_some_and(|copied| copied.owner.is_some())
  }

  /// True if this copy has already seen to this file.
  fn is_done(&self, name: &str) -> bool {
    self.seen.get(name).is_some_and(|copied| copied.mark != Mark::NEVER)
  }

  fn keep(&mut self, name: String, mark: Mark) {
    self.known.remove(&name);
    let owner = self.owners.get(&name).cloned();
    self.seen.insert(name, Copied { mark, owner });
  }

  fn add(&mut self, name: String, mark: Mark) {
    let owner = self.owners.get(&name).cloned();
    let _ = self.file.write_all(Copied { mark, owner }.line(&name).as_bytes());
    self.keep(name, mark);
  }

  /// To be done again next time, whatever its size and date say then.
  fn doubt(&mut self, name: String) {
    self.add(name, Mark::NEVER);
  }

  /// Until the reading ends, the list says that it is under way: if cut, it will start over.
  fn reread(&mut self) -> io::Result<()> {
    self.file.write_all(format!("{REREADING}\n").as_bytes())
  }

  /// Writes the list again, without the files that have left the library. After a failure, nothing says which ones have left:
  /// the old lines stay. `unfinished`: whole folders could not be read again.
  fn close(self, failed: bool, unfinished: bool) -> io::Result<()> {
    drop(self.file);
    let mut text = format!("{}\n", self.header);
    if unfinished {
      text += &format!("{REREADING}\n");
    }
    for (name, copied) in self.seen.iter().chain(self.known.iter().filter(|_| failed)) {
      text += &copied.line(name);
    }
    json::replace(&self.path, text.as_bytes())
  }
}

/// What became of a file to copy.
enum Sent {
  Whole(Mark),
  /// It changed while being copied, so this copy is worth nothing. In the copy folder, nothing has moved.
  Changed,
  Gone,
}

struct Failure {
  text: String,
  apart: bool,
}

struct Work<'a> {
  layout: &'a Layout,
  settings: &'a Settings,
  scope: Scope,
  target: &'a Path,
  /// Where `target` really leads, when the copy starts.
  real: PathBuf,
  complete: bool,
  /// At least one folder could not be seen.
  blind_spot: bool,
  ledger: Ledger,
  swaps: Swaps,
  report: Report,
  failures: BTreeMap<PathBuf, Failure>,
  /// The next round will not look at it again: a failure stays until the end.
  apart: bool,
  /// Failures in a row.
  row: u32,
  /// End of the last round.
  rounded: Instant,
  /// Files that were changing while being copied, to take up at the end: from where, to where, and their name in the list.
  later: Vec<(PathBuf, PathBuf, String)>,
  buffer: Vec<u8>,
  /// Bytes copied since the last look at the free space.
  blind: u64,
  /// The copy folder is on a drive of this computer.
  local: bool,
  tell: &'a mut dyn FnMut(&Report),
  told: Instant,
}

/// Entry point of the process: copies, then reports on the standard output.
pub fn run(layout: &Layout, target: Option<PathBuf>, complete: bool, scope: Scope) -> io::Result<()> {
  let mut settings = Settings::load(layout)?;
  settings.copy.folder = target.or(settings.copy.folder);
  stay_behind();
  let report = copy(layout, &settings, complete, scope, &mut |report| {
    // Nobody is listening any more: the host has closed, and this process with it.
    let _ = write_line(io::stdout(), &serde_json::json!(report));
  });
  write_line(io::stdout(), &serde_json::json!(Report { done: true, ..report }))
}

/// Only one copy at a time: the one just stopped may still be waiting for its cloud. Windows closes this file with
/// the process, however it ends.
fn alone(layout: &Layout) -> io::Result<File> {
  let path = layout.dir("config").join("copie.verrou");
  files::patiently(|| File::options().write(true).create(true).truncate(false).share_mode(0).open(&path)).map_err(|error| {
    io::Error::new(error.kind(), say!("une autre copie se termine encore ({error})", "another copy is still ending ({error})"))
  })
}

/// Copies everything that is missing and returns the final count.
fn copy(layout: &Layout, settings: &Settings, complete: bool, scope: Scope, tell: &mut dyn FnMut(&Report)) -> Report {
  let mut report = Report::default();
  let result = (|| {
    let Some(target) = settings.copy.folder.as_deref() else {
      return Err(io::Error::other(pick("aucun dossier n'est choisi", "no folder is chosen")));
    };
    if scope == Scope::Backups {
      // Another drive may have taken its letter.
      store::check(&settings.store)?;
    } else {
      suitable(layout, settings).map_err(io::Error::other)?;
    }
    let _alone = alone(layout)?;
    // Never created here: an unplugged cloud would leave its photos on the Windows drive.
    if !target.is_dir() {
      return Err(io::Error::other(say!("{} est introuvable", "{} cannot be found", target.display())));
    }
    let real = check_links(layout, settings, target, scope)?;
    let mut ledger = Ledger::open(layout, target)?;
    let emptied = !ledger.known.is_empty() && !target.join(MEDIA).is_dir();
    let complete = complete || emptied || ledger.unfinished;
    if complete {
      ledger.reread()?;
    }
    if scope == Scope::Everywhere {
      let text = fs::read_to_string(originals(layout))?;
      ledger.owners = text.lines().filter_map(|line| line.split_once('\t')).map(|(owner, name)| (name.to_owned(), owner.to_owned())).collect();
    }
    let mut work = Work {
      layout,
      settings,
      scope,
      target,
      real,
      complete,
      blind_spot: false,
      ledger,
      swaps: Swaps::open(layout)?,
      report: Report::default(),
      failures: BTreeMap::new(),
      apart: true,
      row: 0,
      rounded: Instant::now(),
      later: Vec::new(),
      buffer: vec![0; BLOCK],
      blind: GLANCE,
      local: target.to_string_lossy().chars().next().is_some_and(|letter| drives::local().contains(letter.to_ascii_uppercase())),
      tell,
      told: Instant::now(),
    };
    let waiting = work.swaps.sheltered(target);
    let told = waiting.iter().try_for_each(|old| work.missed(old, pending()));
    let result = told.and_then(|()| work.round(complete)).and_then(|()| work.gather());
    report = std::mem::take(&mut work.report);
    result.and_then(|()| work.ledger.close(report.failed > 0, work.complete && work.blind_spot))
  })();
  if let Err(error) = result {
    report.error.get_or_insert(error.to_string());
  }
  report
}

impl Work<'_> {
  /// Copies what is on this computer. Backups last: in the copy, each one finds the photos it speaks of. A photo that does
  /// not go through does not hold them back: better a database far from here with one photo missing than no database at all.
  fn round(&mut self, complete: bool) -> io::Result<()> {
    self.apart = false;
    // What failed in the last round is tried again.
    self.failures.retain(|_, failure| failure.apart);
    self.count();
    let folder = backup::folder(self.layout, self.settings);
    // Chosen beforehand: a backup made during the copy would speak of photos that are not there yet.
    let backups = backup::read(&folder);
    if self.scope != Scope::Backups {
      self.folder(&self.layout.dir(MEDIA), &self.target.join(MEDIA), "")?;
      self.catch_up()?;
    }
    // Only a complete reading sees all that is wrong there.
    self.apart = complete;
    match backups {
      Ok((backups, unreadable)) => {
        unreadable.iter().try_for_each(|name| self.missed(&folder.join(name), no_manifest()))?;
        self.backups(&backups, complete)?;
      }
      Err(error) => self.missed(&folder, error)?,
    }
    (self.rounded, self.apart) = (Instant::now(), true);
    Ok(())
  }

  /// Copies the originals the rounds have not seen: most of them are only in the remote storage. Those that cannot be found
  /// are not failures here. They may have just been erased or renamed: the host asks the database again at the end.
  fn gather(&mut self) -> io::Result<()> {
    if self.scope != Scope::Everywhere {
      return Ok(());
    }
    let store = store::check(&self.settings.store)?;
    // Folder by folder: each one of the copy is read once.
    let mut names: Vec<String> = self.ledger.owners.keys().filter(|name| name.contains('/')).cloned().collect();
    names.sort_unstable_by(|a, b| a.rsplit_once('/').cmp(&b.rsplit_once('/')));
    let mut there: Option<(&str, Option<HashMap<String, Mark>>)> = None;
    for name in names.iter().map(String::as_str) {
      self.progress(false);
      if self.rounded.elapsed() > ROUND {
        self.round(false)?;
      }
      if self.ledger.is_done(name) {
        continue;
      }
      let known = self.ledger.find(name).filter(|mark| *mark == Mark::NEVER || self.ledger.names_owner(name));
      if let Some(mark) = known.filter(|mark| *mark != Mark::NEVER && !self.complete) {
        self.ledger.keep(name.to_owned(), mark);
        continue;
      }
      let (below, file) = name.rsplit_once('/').unwrap_or_default();
      let folder = self.target.join(MEDIA).join(below);
      if there.as_ref().is_none_or(|(known, _)| *known != below) {
        let found = self.check_way(&folder).and_then(|()| listing(&folder).map_err(|error| (folder.clone(), error)));
        there = Some((below, match found {
          Ok(found) => Some(found),
          Err((path, error)) => {
            self.unseen(&path, error)?;
            None
          }
        }));
      }
      let Some((_, Some(found))) = &there else { continue };
      let arrived = found.get(&file.to_ascii_lowercase()).copied();
      // It may have come back to this computer since the last round.
      let (here, to) = (self.layout.dir(MEDIA).join(name), folder.join(file));
      let from = if here.is_file() { here } else { store.join(name) };
      match (known, arrived) {
        (Some(mark), Some(there)) if mark != Mark::NEVER && mark.size == there.size => {
          self.ledger.keep(name.to_owned(), mark);
          self.row = 0;
          continue;
        }
        (None, Some(there)) => if let Some(mark) = alike(&from, &to, there.size) {
          self.ledger.add(name.to_owned(), mark);
          self.row = 0;
          continue;
        },
        _ => {}
      }
      match self.transfer(&from, &to, false) {
        Ok(Sent::Whole(mark)) => self.ledger.add(name.to_owned(), mark),
        Ok(Sent::Changed) => self.later.push((from, to, name.to_owned())),
        Ok(Sent::Gone) if self.has_left(&from) => self.ledger.doubt(name.to_owned()),
        failed => {
          self.ledger.doubt(name.to_owned());
          self.missed(&from, failed.err().unwrap_or_else(|| io::ErrorKind::NotFound.into()))?;
        }
      }
    }
    self.catch_up()
  }

  /// True if Immich has removed or renamed this. An absent drive gives the same answer, and proves nothing.
  fn has_left(&self, path: &Path) -> bool {
    store::check(&self.settings.store).is_ok() && matches!(path.try_exists(), Ok(false))
  }

  /// Copies a folder and those inside it. A returned error stops everything; the others are counted.
  fn folder(&mut self, from: &Path, to: &Path, below: &str) -> io::Result<()> {
    // Nothing says where a link leads: what would be seen there might not be a copy.
    if self.complete && files::is_link(to) {
      return self.unseen(to, files::a_link());
    }
    let entries = match fs::read_dir(from) {
      Ok(entries) => entries,
      // An album filed elsewhere during the copy. The photo folder itself is always there.
      Err(error) if error.kind() == io::ErrorKind::NotFound && !below.is_empty() => return Ok(()),
      Err(error) => return self.unseen(from, error),
    };
    // What the copy folder already holds, asked for only if there is a question for it.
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
      // The database and the cache write the first folder in small letters.
      let path = if below.is_empty() { name.to_ascii_lowercase() } else { format!("{below}/{name}") };
      if below.is_empty() && LEFT_OUT.contains(&&*path) {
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
      let known = self.ledger.find(&path);
      if known == Some(mark) && (!self.complete || self.ledger.is_done(&path)) {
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
      let arrived = there.as_ref().and_then(|there| there.get(&name.to_ascii_lowercase())).copied();
      // Never copied by us, a file of the same name and size may still be another one.
      if !needed(mark, known, arrived) && (known.is_some() || alike(&entry.path(), &to.join(&file), mark.size).is_some()) {
        self.ledger.keep(path, mark);
        self.row = 0;
        continue;
      }
      let (from, to) = (entry.path(), to.join(&file));
      match self.transfer(&from, &to, false) {
        Ok(Sent::Whole(mark)) => self.ledger.add(path, mark),
        Ok(Sent::Changed) => self.later.push((from, to, path)),
        Ok(Sent::Gone) => self.ledger.doubt(path),
        Err(error) => {
          self.ledger.doubt(path);
          self.missed(&from, error)?;
        }
      }
    }
    Ok(())
  }

  /// A whole folder escapes this copy: its reading is still to be done.
  fn unseen(&mut self, path: &Path, error: io::Error) -> io::Result<()> {
    self.blind_spot = true;
    self.missed(path, error)
  }

  /// Takes up the files that were changing while being copied. Those still changing are missing, and this is said.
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
          Ok(Sent::Gone) => self.ledger.doubt(path),
          failed => {
            self.ledger.doubt(path);
            self.missed(&from, failed.err().unwrap_or_else(changed))?;
          }
        }
      }
    }
    Ok(())
  }

  /// Backups that are not there yet, or not in full. Most recent first.
  fn backups(&mut self, backups: &[Listed], complete: bool) -> io::Result<()> {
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
    // Our manifests arrive whole, and what a cut left behind has just been erased: these got damaged, or are
    // not ours.
    for name in &unreadable {
      self.missed(&to.join(name), no_manifest())?;
    }
    // The last one to arrive is the one that would be used: it must be whole and, once a week, be read to the end.
    let damaged = backup::newest(&there).and_then(|known| {
      let read = complete || !known.is_whole(&to);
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
    // Damaged, and no longer here to be made again.
    if let Some((name, error)) = damaged && !backups.iter().any(|backup| files::same_name(&backup.name, name)) {
      self.missed(&to.join(name), error)?;
    }
    // Has what was sent arrived, and is it still there? Without certainty, nothing is erased and the copy is incomplete.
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
    // Reading again all those that count is expensive on a cloud: the old ones are erased only once a week.
    // Those that are still here stay there.
    if self.report.failed > 0 || !complete {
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
    // A failed repair: the old ones may still be needed.
    if self.report.failed == 0 {
      for name in old {
        if let Err((path, error)) = self.check_way(&to) {
          return self.missed(&path, error);
        }
        // Held or protected, it will wait for the next week.
        let _ = backup::erase(&to.join(name));
      }
    }
    Ok(())
  }

  /// A backup to send there in a new folder, or to repair there. `due`: its disappearance from here is a failure.
  fn backup(&mut self, from: &Path, target: &Path, backup: &Listed, new: bool, due: bool) -> io::Result<()> {
    let source = from.join(&backup.name);
    match self.send(from, target, backup, new) {
      // The rotation here removes the oldest ones, even during a long copy. The last one had to arrive, and a damaged one
      // had to be repaired.
      Ok(false) if due => self.missed(&source, io::Error::other(pick("effacée pendant la copie", "deleted during the copy"))),
      Ok(_) => Ok(()),
      Err(error) if error.kind() == io::ErrorKind::AlreadyExists => self.missed(target, taken()),
      Err(error) => self.missed(&source, error),
    }
  }

  /// False if the backup has disappeared from here.
  fn send(&mut self, from: &Path, target: &Path, backup: &Listed, new: bool) -> io::Result<bool> {
    let source = from.join(&backup.name);
    // Damaged here, it must not pass for a healthy one there.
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

  /// The manifest goes last, and in one go: without it, a backup does not count.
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

  /// A link placed in the copy leads elsewhere, perhaps to the originals: nothing is read or written through it. To be asked
  /// every time: the copy lasts for hours, and the folder is within everyone's reach. The chosen folder can be a link, but it
  /// always leads to the same place. Unplugged, it is not created again: the rest would go to the Windows drive. Returns the
  /// place that is wrong, and why.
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

  /// Copies a file. `at_once`: even new, it only appears when complete.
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
          // Created just now: it is ours.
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
    if self.failures.remove(from).is_some() {
      self.count();
    }
    Ok(Sent::Whole(Mark::of(&data)))
  }

  /// The one already there stays whole until the new one is whole too. False if the source has changed.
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

  /// Pours the whole file. False if the source is no longer, at the end, what it was at the start.
  fn fill(&mut self, source: &mut File, data: &fs::Metadata, target: &mut File) -> io::Result<bool> {
    let size = self.pour(source, target)?;
    if size != data.len() || Mark::of(&source.metadata()?) != Mark::of(data) {
      return Ok(false);
    }
    // Not every cloud keeps the date of a file.
    let _ = data.modified().and_then(|date| target.set_modified(date));
    // After a power cut, a file can have the right size and an empty content. A cloud already has its own
    // copy: asking it to wait for the end of the upload would make it look as if it no longer answered.
    if self.local {
      target.sync_all()?;
    }
    Ok(true)
  }

  /// Without reserving the final size beforehand: an interrupted copy is recognized by its size.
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

  /// A cloud keeps on the drive what it has not sent yet: if it fills it, the copy waits.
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

  /// Counts a failure. Returns an error when there is no point in going on.
  fn missed(&mut self, path: &Path, error: io::Error) -> io::Result<()> {
    self.row += 1;
    let text = say!("{} : {error}", "{}: {error}", path.display());
    let apart = self.apart || self.failures.get(path).is_some_and(|failure| failure.apart);
    self.failures.insert(path.to_owned(), Failure { text: text.clone(), apart });
    self.count();
    if error.kind() == io::ErrorKind::StorageFull || self.row >= MAX_ROW {
      self.report.error = Some(text);
      return Err(error);
    }
    Ok(())
  }

  fn count(&mut self) {
    self.report.failed = self.failures.len() as u64;
    self.report.error = self.failures.values().next().map(|failure| failure.text.clone());
  }

  /// Tells the host where the copy is, now and then: silence would mean that the folder no longer answers.
  fn progress(&mut self, now: bool) {
    if now || self.told.elapsed() >= TELL_EVERY {
      self.told = Instant::now();
      (self.tell)(&self.report);
    }
  }
}

/// What the file is now, if the one already in the copy is the same: same size and same two ends. Reading both in full would
/// take as long as copying everything again.
fn alike(from: &Path, there: &Path, size: u64) -> Option<Mark> {
  let mark = fs::metadata(from).ok().map(|data| Mark::of(&data)).filter(|mark| mark.size == size)?;
  let same = files::edges(from, size).and_then(|ends| Ok(ends == files::edges(there, size)?));
  same.unwrap_or(false).then_some(mark)
}

fn changed() -> io::Error {
  io::Error::other(pick("modifié pendant la copie", "changed during the copy"))
}

fn no_manifest() -> io::Error {
  io::Error::other(pick("bordereau absent ou illisible", "missing or unreadable manifest"))
}

/// Files of a folder of the copy, by name. Unaccented capitals equal small letters, as they do for
/// Windows; beyond that, two close names may mean two files. An absent folder is empty.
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
      let root = std::env::temp_dir().join(format!("iwe-copie-{name}-{}", std::process::id()));
      let _ = fs::remove_dir_all(&root);
      let layout = Layout { root: root.clone(), data: root.join("données"), version: "4.0.1.1".into() };
      layout.create_dirs().unwrap();
      let mut settings = Settings::default();
      // The computer running the test may have an almost full drive.
      settings.limits.min_disk_mb = 0;
      settings.copy.folder = Some(root.join("cloud"));
      fs::create_dir(root.join("cloud")).unwrap();
      let bench = Self { root, layout, settings };
      bench.photo("upload/camille/ab/été.rw2", "raw photo");
      bench.photo("upload/camille/ab/plage.jpg", "photo");
      bench.photo("library/camille/2026/vidéo.mp4", "vidéo");
      bench.photo("thumbs/camille/ab/plage.webp", "vignette");
      bench.photo("encoded-video/camille/ab/vidéo.mp4", "converted video");
      bench.photo("backups/immich-db.sql.gz", "Immich dump");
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

    /// Backup folders, here and in the copy.
    fn backups(&self) -> (PathBuf, PathBuf) {
      (self.layout.dir("backups"), self.root.join("cloud").join(BACKUPS))
    }

    fn copy(&self, complete: bool) -> (u64, u64, Option<String>) {
      let report = copy(&self.layout, &self.settings, complete, Scope::Here, &mut |_| {});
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
    let bench = Bench::new("once");
    assert_eq!(bench.copy(false), (3, 0, None));
    assert_eq!(fs::read_to_string(bench.there("upload/camille/ab/été.rw2")).unwrap(), "raw photo");
    for left_out in LEFT_OUT {
      assert!(!bench.there(left_out).exists(), "{left_out}");
    }
    assert_eq!(bench.copy(false), (0, 0, None));
    assert_eq!(bench.copy(true), (0, 0, None));
  }

  #[test]
  fn additions_and_changes_follow_and_nothing_is_ever_removed() {
    let bench = Bench::new("next");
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
    let bench = Bench::new("loss");
    bench.copy(false);
    fs::remove_file(bench.there("upload/camille/ab/plage.jpg")).unwrap();
    fs::write(bench.there("library/camille/2026/vidéo.mp4"), "vid").unwrap();
    assert_eq!(bench.copy(false), (0, 0, None), "an ordinary copy trusts its list");
    assert_eq!(bench.copy(true), (2, 0, None));
    // The whole folder has disappeared: an ordinary copy sees it too.
    fs::remove_dir_all(bench.root.join("cloud").join(MEDIA)).unwrap();
    assert_eq!(bench.copy(false), (3, 0, None));
  }

  #[test]
  fn files_already_there_are_recognised_without_the_list() {
    let bench = Bench::new("list");
    bench.copy(false);
    let list = bench.layout.dir("config").join("copie.liste");
    fs::remove_file(&list).unwrap();
    assert_eq!(bench.copy(false), (0, 0, None));
    // Cut in the middle of a line: only this file is looked at again, and it is already there.
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, &text[..text.len() - 20]).unwrap();
    assert_eq!(bench.copy(false), (0, 0, None));
    assert_eq!(fs::read_to_string(&list).unwrap().lines().count(), 4);
  }

  #[test]
  fn a_file_that_resists_does_not_stop_the_others() {
    let bench = Bench::new("held");
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(bench.layout.dir(MEDIA).join("upload/camille/ab/plage.jpg")).unwrap();
    let (files, failed, error) = bench.copy(false);
    assert_eq!((files, failed), (2, 1));
    assert!(error.unwrap().contains("plage.jpg"));
    drop(held);
    assert_eq!(bench.copy(false), (1, 0, None));
  }

  #[test]
  fn a_missing_or_unsuitable_folder_is_refused() {
    let mut bench = Bench::new("folder");
    fs::remove_dir(bench.root.join("cloud")).unwrap();
    assert!(bench.copy(false).2.unwrap().contains("introuvable"));
    assert!(!bench.root.join("cloud").exists(), "an unplugged cloud is not created again on the drive");
    for folder in ["données", "DONNÉES\\media", "données\\sous\\dossier", "."] {
      bench.settings.copy.folder = Some(bench.root.join(folder));
      assert!(suitable(&bench.layout, &bench.settings).is_err(), "{folder}");
    }
    bench.settings.copy.folder = Some("cloud".into());
    assert!(suitable(&bench.layout, &bench.settings).is_err());
    bench.settings.copy.folder = Some(bench.root.join("données bis"));
    assert_eq!(suitable(&bench.layout, &bench.settings), Ok(()));
    // Backups on another drive, and the copy in the same place: there would be only one copy.
    for (backups, copy) in [("disque", "disque"), ("disque\\backups", "disque"), ("disque", "disque\\copie")] {
      bench.settings.backup.folder = Some(bench.root.join(backups));
      bench.settings.copy.folder = Some(bench.root.join(copy));
      assert!(suitable(&bench.layout, &bench.settings).unwrap_err().contains("séparés"), "{backups} {copy}");
    }
    // The same thing through a link.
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
    assert!(!needed(source, Some(source), Some(mark(10, 0))), "a cloud that loses dates does not cause everything to be copied again");
    assert!(needed(source, Some(mark(10, 999_000)), Some(mark(10, 2_000_000))));
    assert!(!needed(source, None, Some(mark(10, 998_500))) && needed(source, None, Some(mark(10, 990_000))));
  }

  #[test]
  fn the_folder_is_read_again_every_week_or_when_it_changes() {
    let state = State { folder: r"W:\Immich".into(), checked: Some("2027-01-01 03:30:00".into()), ..Default::default() };
    assert!(!state.stale(Path::new(r"W:\Immich"), "2027-01-07 03:31:00"));
    assert!(state.stale(Path::new(r"W:\Immich"), "2027-01-08 03:30:00") && state.stale(Path::new(r"X:\Immich"), "2027-01-02 03:30:00"));
    assert!(State::default().stale(Path::new(""), "2027-01-02 03:30:00"));
    // The clock was several years ahead, then was set right.
    assert!(state.stale(Path::new(r"W:\Immich"), "2025-06-01 03:30:00"));
  }

  /// A backup as the program writes them, dated on the given day.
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
    let bench = Bench::new("junction");
    let (media, cloud) = (bench.layout.dir(MEDIA), bench.root.join("cloud"));
    link(&cloud.join(MEDIA), &media);
    assert!(bench.copy(true).2.unwrap().contains("mène au dossier des données"));
    fs::remove_dir(cloud.join(MEDIA)).unwrap();
    // Further down, or through a hard link: the copy never writes over it.
    fs::create_dir_all(cloud.join("media/upload")).unwrap();
    link(&cloud.join("media/upload/camille"), &media.join("upload/camille"));
    fs::create_dir_all(cloud.join("media/library/camille/2026")).unwrap();
    fs::hard_link(media.join("library/camille/2026/vidéo.mp4"), bench.there("library/camille/2026/vidéo.mp4")).unwrap();
    let (_, failed, error) = bench.copy(true);
    assert!(failed > 0 && error.unwrap().contains("lien vers un autre endroit"));
    fs::write(bench.layout.dir("config").join("copie.liste"), format!("1 {}\n1 1 library/camille/2026/vidéo.mp4\n", cloud.display())).unwrap();
    bench.copy(true);
    assert_eq!(fs::read_to_string(media.join("upload/camille/ab/été.rw2")).unwrap(), "raw photo");
    assert_eq!(fs::read_to_string(media.join("library/camille/2026/vidéo.mp4")).unwrap(), "vidéo");
  }

  #[test]
  fn nothing_is_written_through_a_link_even_by_an_ordinary_copy() {
    let bench = Bench::new("junction-album");
    bench.photo("library/a/p.jpg", "A's");
    bench.photo("library/b/p.jpg", "B's, to keep");
    bench.copy(true);
    // Album A of the copy now leads to album B from here, then B's to a foreign folder.
    let strange = bench.root.join("elsewhere");
    fs::create_dir(&strange).unwrap();
    fs::write(strange.join("p.jpg"), "someone else's").unwrap();
    for (album, goal) in [("library/a", bench.layout.dir(MEDIA).join("library/b")), ("library/b", strange.clone())] {
      fs::remove_dir_all(bench.there(album)).unwrap();
      link(&bench.there(album), &goal);
    }
    bench.photo("library/a/p.jpg", "A's, edited");
    bench.photo("library/a/neuve.jpg", "neuve");
    for complete in [false, true, false] {
      let (_, failed, error) = bench.copy(complete);
      assert!(failed > 0 && error.unwrap().contains("lien vers un autre endroit"), "{complete}");
    }
    assert_eq!(fs::read_to_string(bench.layout.dir(MEDIA).join("library/b/p.jpg")).unwrap(), "B's, to keep");
    assert!(!bench.layout.dir(MEDIA).join("library/b/neuve.jpg").exists());
    assert_eq!(fs::read_to_string(strange.join("p.jpg")).unwrap(), "someone else's");
  }

  #[test]
  fn no_name_of_a_file_makes_it_ours() {
    let bench = Bench::new("close-names");
    let photo = "upload/camille/ab/plage.jpg";
    // Names that look like those of our temporary files, here and in the copy.
    bench.photo("upload/camille/ab/.iwe-copie", "a real photo");
    bench.photo("upload/camille/ab/.iwe-00.nouveau", "another");
    bench.copy(false);
    fs::hard_link(bench.layout.dir(MEDIA).join(photo), bench.there("upload/camille/ab/.iwe-01.nouveau")).unwrap();
    bench.photo("upload/camille/ab/été.rw2", "edited");
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!(fs::read_to_string(bench.there("upload/camille/ab/.iwe-copie")).unwrap(), "a real photo");
    assert_eq!(fs::read_to_string(bench.there("upload/camille/ab/.iwe-00.nouveau")).unwrap(), "another");
    assert_eq!(fs::read_to_string(bench.layout.dir(MEDIA).join(photo)).unwrap(), "photo");
  }

  #[test]
  fn a_read_only_copy_is_respected_and_told() {
    let bench = Bench::new("read-only");
    bench.copy(false);
    let (photo, there) = ("upload/camille/ab/plage.jpg", bench.there("upload/camille/ab/plage.jpg"));
    let protect = |on| {
      let mut permissions = fs::metadata(&there).unwrap().permissions();
      permissions.set_readonly(on);
      fs::set_permissions(&there, permissions).unwrap();
    };
    protect(true);
    bench.photo(photo, "photo edited");
    assert!(bench.copy(false).2.unwrap().contains("lecture seule"));
    assert_eq!(fs::read_to_string(&there).unwrap(), "photo");
    protect(false);
    assert_eq!(bench.copy(false), (1, 0, None));
    // With the same size and within a second, only the list knows that the photo changed: a refusal does not erase it.
    let here = bench.layout.dir(MEDIA).join(photo);
    let date = fs::metadata(&here).unwrap().modified().unwrap() + Duration::from_secs(1);
    fs::write(&here, "PHOTO EDITED").unwrap();
    fs::write(&here, "PHOTO edited").unwrap();
    File::options().write(true).open(&here).unwrap().set_modified(date).unwrap();
    protect(true);
    for complete in [false, true] {
      assert_eq!(bench.copy(complete).1, 1);
    }
    protect(false);
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!(fs::read_to_string(&there).unwrap(), "PHOTO edited");
  }

  /// The content of a small file, or the size of a large one.
  fn text(path: &Path) -> String {
    let size = fs::metadata(path).unwrap().len();
    if size > 1000 { format!("{size} octets") } else { fs::read_to_string(path).unwrap() }
  }

  /// Makes `change` as soon as the file starts being written there. The list of a folder shows a file still open as empty:
  /// each one is asked.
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
    let bench = Bench::new("moving");
    let (video, big) = ("library/camille/2026/vidéo.mp4", 256_u64 << 20);
    let here = bench.layout.dir(MEDIA).join(video);
    bench.copy(false);
    let resize = |size| File::options().write(true).open(&here).unwrap().set_len(size).unwrap();
    resize(big);
    // Shrunk while being copied: the old one stays, and the file is taken up at the end.
    let path = here.clone();
    let hand = during(bench.there("library/camille/2026"), move || fs::write(path, "courte").unwrap());
    let report = copy(&bench.layout, &bench.settings, false, Scope::Here, &mut |_| {});
    hand.join().unwrap();
    assert!(report.bytes > 6, "the first try was not interrupted");
    assert_eq!((report.files, report.failed, report.error), (1, 0, None));
    assert_eq!(text(&bench.there(video)), "courte");
    assert_eq!(fs::read_dir(bench.there("library/camille/2026")).unwrap().count(), 1);
    assert_eq!(bench.copy(false), (0, 0, None));

    // It keeps changing: it is missing, and the user knows it.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    resize(big);
    // Opened once and for all: at each closing, the antivirus would read the whole file again.
    let (growing, over) = (File::options().write(true).open(&here).unwrap(), stop.clone());
    let hand = std::thread::spawn(move || {
      for size in big.. {
        if over.load(std::sync::atomic::Ordering::SeqCst) {
          break;
        }
        growing.set_len(size).unwrap();
        // Reading the same file must be able to go on.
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
    let bench = Bench::new("junction-resume");
    bench.photo("library/a/p.jpg", "");
    bench.photo("library/b/p.jpg", "B's, to keep");
    let media = bench.layout.dir(MEDIA);
    let here = media.join("library/a/p.jpg");
    File::options().write(true).open(&here).unwrap().set_len(256 << 20).unwrap();
    let path = here.clone();
    let hand = during(bench.there("library/a"), move || fs::write(path, "courte").unwrap());
    // The photo has changed: it waits to be taken up. Its folder, in the copy, then becomes a link to album B from here.
    let (album, goal, mut linked) = (bench.there("library/a"), media.join("library/b"), false);
    let report = copy(&bench.layout, &bench.settings, false, Scope::Here, &mut |_| {
      if !linked && fs::metadata(&here).is_ok_and(|data| data.len() < 10) && fs::remove_dir(&album).is_ok() {
        link(&album, &goal);
        linked = true;
      }
    });
    hand.join().unwrap();
    assert!(linked && report.failed == 1 && report.error.unwrap().contains("lien vers un autre endroit"));
    assert_eq!(fs::read_to_string(media.join("library/b/p.jpg")).unwrap(), "B's, to keep");
  }

  #[test]
  fn two_cuts_in_a_row_lose_no_version() {
    let bench = Bench::new("two-cuts");
    bench.copy(false);
    let photo = "upload/camille/ab/plage.jpg";
    let old = bench.there("upload/camille/ab/.iwe-000000000000000000000000.ancien");
    // First cut: the old one is safe, and the new one not yet in place.
    fs::rename(bench.there(photo), &old).unwrap();
    let note = serde_json::json!({ "files": [{ "to": bench.there(photo), "new": old.with_extension("nouveau"), "old": old }] });
    json::save(&bench.layout.dir("config").join("copie.encours"), &note).unwrap();
    bench.photo(photo, "photo edited");
    let held = fs::OpenOptions::new().read(true).share_mode(3).open(&old).unwrap();
    assert!(bench.copy(true).2.unwrap().contains("attend encore"));
    assert!(!bench.there(photo).exists() && fs::read_to_string(&old).unwrap() == "photo");
    // The photo has left Immich in the meantime: what is waiting is still said.
    let here = bench.layout.dir(MEDIA).join(photo);
    fs::remove_file(&here).unwrap();
    assert!(bench.copy(false).2.unwrap().contains(".ancien"));
    bench.photo(photo, "photo edited");
    drop(held);
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!((fs::read_to_string(bench.there(photo)).unwrap().as_str(), old.exists()), ("photo edited", false));
  }

  #[test]
  fn an_interrupted_replacement_leaves_the_previous_copy() {
    let mut bench = Bench::new("cut");
    bench.copy(false);
    let photo = "upload/camille/ab/plage.jpg";
    bench.photo(photo, "photo edited");
    // The drive is declared full: the copy waits, and the host can stop it at that moment.
    bench.settings.limits.min_disk_mb = u64::MAX;
    let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      copy(&bench.layout, &bench.settings, false, Scope::Here, &mut |_| panic!("stop"));
    }));
    assert!(seen.is_err());
    assert_eq!(fs::read_to_string(bench.there(photo)).unwrap(), "photo");
    bench.settings.limits.min_disk_mb = 0;
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!(fs::read_to_string(bench.there(photo)).unwrap(), "photo edited");
    assert_eq!(fs::read_dir(bench.there("upload/camille/ab")).unwrap().count(), 2);
  }

  #[test]
  fn a_replacement_that_fails_leaves_the_previous_copy() {
    let bench = Bench::new("refusal");
    bench.copy(false);
    let photo = "upload/camille/ab/plage.jpg";
    bench.photo(photo, "photo edited");
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(bench.there(photo)).unwrap();
    assert_eq!(bench.copy(false).1, 1);
    drop(held);
    assert_eq!(fs::read_to_string(bench.there(photo)).unwrap(), "photo");
    assert_eq!(fs::read_dir(bench.there("upload/camille/ab")).unwrap().count(), 2);
    assert_eq!(bench.copy(false), (1, 0, None));
  }

  #[test]
  fn a_backup_arrives_whole_or_drives_nothing_away() {
    let mut bench = Bench::new("backups");
    bench.settings.backup.keep = 1;
    let (here, there) = bench.backups();
    let old = backup_of(&there, 1, "old and healthy");
    let new = backup_of(&here, 2, "nouvelle");
    let sound = |name: &str| backup::verify(&there, name).is_ok();

    // Damaged here: it does not leave, and the old one stays.
    fs::write(here.join(&new).join("base.dump"), "nouv").unwrap();
    assert!(bench.copy(false).2.unwrap().contains("abîmée"));
    assert!(sound(&old) && !there.join(&new).exists());

    // Incomplete there: it is made again. The old one goes the next week, once the new one has been read.
    fs::write(here.join(&new).join("base.dump"), "nouvelle").unwrap();
    backup_of(&there, 2, "nouvelle");
    fs::write(there.join(&new).join("base.dump"), "nouv").unwrap();
    assert_eq!(bench.copy(false).2, None);
    assert!(sound(&new) && sound(&old));
    assert_eq!(bench.copy(true).2, None);
    assert!(sound(&new) && !there.join(&old).exists());

    // Same size, other content: seen at the complete reading.
    fs::write(there.join(&new).join("base.dump"), "NOUVELLE").unwrap();
    assert_eq!(bench.copy(false), (0, 0, None));
    assert!(!sound(&new));
    assert_eq!(bench.copy(true).2, None);
    assert!(sound(&new));
  }

  #[test]
  fn the_last_sound_backup_there_outlives_damaged_ones() {
    let mut bench = Bench::new("last-healthy");
    bench.settings.backup.keep = 1;
    let (here, there) = bench.backups();
    let names = [(1, "healthy"), (5, "damaged")].map(|(day, dump)| backup_of(&there, day, dump));
    fs::write(there.join(&names[1]).join("base.dump"), "DAMAGED").unwrap();
    let sound = |name: &str| backup::verify(&there, name).is_ok();
    // Nothing here to take over: nothing is erased there, and the damaged one is reported.
    let (files, failed, error) = bench.copy(true);
    assert!((files, failed) == (3, 1) && error.unwrap().contains("abîmée"));
    assert!(sound(&names[0]) && there.join(&names[1]).exists());
    // Ours is older than the damaged one: it arrives, stays, and the damaged one is reported.
    let ours = backup_of(&here, 3, "ours one");
    let (_, failed, error) = bench.copy(true);
    assert!(failed == 1 && error.unwrap().contains("abîmée"));
    assert!(sound(&ours) && there.join(&names[1]).exists());
    // The one that gets damaged there while still here is made again.
    fs::remove_dir_all(there.join(&names[1])).unwrap();
    backup_of(&there, 2, "ancienne");
    fs::write(there.join(&ours).join("base.dump"), "OURS ONE").unwrap();
    assert_eq!(bench.copy(true).2, None);
    assert!(sound(&ours));
  }

  /// A large empty backup, whose copy lasts longer than another thread takes to react.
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
      let mut bench = Bench::new(if cut { "arrival-cut" } else { "arrival-no-manifest" });
      bench.settings.backup.keep = 1;
      let (here, there) = bench.backups();
      let old = backup_of(&there, 1, "old and healthy");
      let (second, newest) = (big_backup_of(&here, 2), backup_of(&here, 3, "the last one"));
      // The last one has already arrived when the next one leaves: it gets damaged at that moment.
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
    let bench = Bench::new("folder-taken");
    let (here, there) = bench.backups();
    let name = backup_of(&here, 1, "ours one");
    // The same name for Windows, another backup.
    let other = backup_of(&there, 1, "another computer's");
    let shouting = there.join(name.to_uppercase());
    fs::rename(there.join(&other), &shouting).unwrap();
    assert!(bench.copy(true).2.unwrap().contains("porte déjà ce nom"));
    assert_eq!(fs::read_to_string(shouting.join("base.dump")).unwrap(), "another computer's");
    // Without a manifest, nothing says whose it is.
    fs::remove_file(shouting.join(backup::MANIFEST)).unwrap();
    for complete in [false, true] {
      let (_, failed, error) = bench.copy(complete);
      assert!(failed == 1 && error.unwrap().contains("bordereau absent"));
    }
    assert_eq!(fs::read_to_string(shouting.join("base.dump")).unwrap(), "another computer's");
    // Ours, renamed in capitals: it is still the same one.
    fs::remove_dir_all(&shouting).unwrap();
    assert_eq!(bench.copy(false).2, None);
    fs::rename(there.join(&name), &shouting).unwrap();
    assert_eq!(bench.copy(true), (0, 0, None));
  }

  #[test]
  fn a_backup_cut_on_its_way_starts_again() {
    let mut bench = Bench::new("backup-cut");
    let (here, there) = bench.backups();
    let name = big_backup_of(&here, 1);
    bench.copy(false);
    fs::remove_dir_all(there.join(&name)).unwrap();
    // The drive is declared full: the copy waits, and the host stops it at that moment.
    bench.settings.limits.min_disk_mb = u64::MAX;
    let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      copy(&bench.layout, &bench.settings, false, Scope::Here, &mut |_| panic!("stop"));
    }));
    assert!(seen.is_err() && there.join(&name).exists());
    bench.settings.limits.min_disk_mb = 0;
    assert_eq!(bench.copy(false), (2, 0, None));
    assert!(backup::verify(&there, &name).is_ok());
  }

  #[test]
  fn the_newest_backup_is_read_again_even_behind_one_of_the_future() {
    let bench = Bench::new("future");
    let (here, there) = bench.backups();
    let [name, future] = [1, 2].map(|day| backup_of(&here, day, "ours one"));
    let bill = here.join(&future).join(backup::MANIFEST);
    let mut manifest: serde_json::Value = json::load(&bill).unwrap().unwrap();
    manifest["created"] = "2099-01-01 03:30:00".into();
    json::save(&bill, &manifest).unwrap();
    bench.copy(false);
    fs::write(there.join(&name).join("base.dump"), "OURS ONE").unwrap();
    assert_eq!(bench.copy(true).2, None);
    assert!(backup::verify(&there, &name).is_ok());
  }

  #[test]
  fn nothing_is_erased_before_every_repair_has_succeeded() {
    let mut bench = Bench::new("repair");
    bench.settings.backup.keep = 2;
    let (here, there) = bench.backups();
    for day in 1..=4 {
      backup_of(&there, day, "saine");
    }
    let [damaged, _] = [3, 4].map(|day| backup_of(&here, day, "saine"));
    let (old, dump) = (there.join("2026-01-01_033000_quotidienne"), there.join(&damaged).join(backup::DUMP));
    fs::write(&dump, "ABIME").unwrap();
    // The file to repair is held: nothing leaves.
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&dump).unwrap();
    assert_eq!(bench.copy(true).1, 1);
    assert!(old.join(backup::DUMP).exists());
    drop(held);
    // Its source disappears from here while the photos are copied: it will not be repaired, and this is said.
    let big = bench.layout.dir(MEDIA).join("library/camille/2026/vidéo.mp4");
    File::options().write(true).open(&big).unwrap().set_len(256 << 20).unwrap();
    let source = here.join(&damaged);
    let hand = during(bench.there("library/camille/2026"), move || backup::erase(&source).unwrap());
    let (_, failed, error) = bench.copy(true);
    hand.join().unwrap();
    assert!(failed == 1 && error.as_ref().is_some_and(|error| error.contains("effacée pendant la copie")), "{failed} {error:?}");
    assert!(old.join(backup::DUMP).exists());
    // Repaired, it counts again: the two oldest ones go.
    backup_of(&here, 3, "saine");
    assert_eq!(bench.copy(true).2, None);
    bench.copy(true);
    assert!(backup::verify(&there, &damaged).is_ok() && !old.exists());
    assert_eq!(backup::list(&there).len(), 2);
  }

  #[test]
  fn the_last_backup_there_must_be_whole_even_if_it_is_no_longer_here() {
    let bench = Bench::new("last-there");
    let (here, there) = bench.backups();
    let last = there.join(backup_of(&there, 5, "the last one")).join(backup::DUMP);
    backup_of(&here, 2, "ours one");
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
    let mut bench = Bench::new("rebuild");
    bench.copy(false);
    fs::remove_dir_all(bench.there("")).unwrap();
    // The folder has disappeared from the copy. Its rebuilding is cut before the end.
    bench.settings.limits.min_disk_mb = u64::MAX;
    let seen = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
      copy(&bench.layout, &bench.settings, false, Scope::Here, &mut |_| panic!("stop"));
    }));
    assert!(seen.is_err());
    bench.settings.limits.min_disk_mb = 0;
    fs::create_dir_all(bench.there("")).unwrap();
    assert_eq!(bench.copy(false), (3, 0, None));
    assert_eq!(bench.copy(false), (0, 0, None));
  }

  #[test]
  fn what_could_not_be_repaired_is_tried_again_the_next_day() {
    let bench = Bench::new("resume");
    bench.copy(false);
    let photo = bench.there("upload/camille/ab/plage.jpg");
    fs::write(&photo, "ph").unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&photo).unwrap();
    assert_eq!(bench.copy(true).1, 1);
    assert_eq!(bench.copy(false).1, 1);
    drop(held);
    assert_eq!(bench.copy(false), (1, 0, None));
    assert_eq!(fs::read_to_string(&photo).unwrap(), "photo");
    // A whole folder could not be read again: the reading is still to be done.
    let (album, aside) = (bench.there("upload/camille/ab"), bench.root.join("aside"));
    fs::rename(&album, &aside).unwrap();
    fs::write(&album, "a file in place of the folder").unwrap();
    assert_eq!(bench.copy(true).1, 1);
    fs::remove_file(&album).unwrap();
    assert_eq!(bench.copy(false), (2, 0, None));
  }

  #[test]
  fn a_line_cut_short_does_not_swallow_the_next_one() {
    let bench = Bench::new("line-cut");
    bench.copy(false);
    let (list, cloud) = (bench.layout.dir("config").join("copie.liste"), bench.root.join("cloud"));
    let text = fs::read_to_string(&list).unwrap();
    fs::write(&list, &text[..text.len() - 5]).unwrap();
    Ledger::open(&bench.layout, &cloud).unwrap().reread().unwrap();
    assert!(Ledger::open(&bench.layout, &cloud).unwrap().unfinished);
    // A power cut can also leave zeros.
    fs::write(&list, format!("{text}\0\0\0\0")).unwrap();
    assert!(Ledger::open(&bench.layout, &cloud).unwrap().unfinished);
  }

  #[test]
  fn an_unreadable_list_is_not_an_empty_one() {
    let bench = Bench::new("list-held");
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
    let bench = Bench::new("root");
    let (media, cloud) = (bench.layout.dir(MEDIA), bench.root.join("cloud"));
    bench.photo("z/p.jpg", "");
    bench.photo("album/media/z/p.jpg", "an original, to keep");
    let here = media.join("z/p.jpg");
    File::options().write(true).open(&here).unwrap().set_len(256 << 20).unwrap();
    let path = here.clone();
    let hand = during(bench.there("z"), move || fs::write(path, "courte").unwrap());
    // The photo waits to be taken up. The copy folder then becomes a link to an album from here.
    let mut linked = false;
    let report = copy(&bench.layout, &bench.settings, false, Scope::Here, &mut |_| {
      if !linked && fs::metadata(&here).is_ok_and(|data| data.len() < 10) && fs::rename(&cloud, bench.root.join("ancien")).is_ok() {
        link(&cloud, &media.join("album"));
        linked = true;
      }
    });
    hand.join().unwrap();
    assert!(linked && report.failed > 0);
    assert_eq!(fs::read_to_string(media.join("album/media/z/p.jpg")).unwrap(), "an original, to keep");
  }

  #[test]
  fn the_folder_checked_first_is_the_one_used_even_after_a_wait() {
    let bench = Bench::new("root-wait");
    let (media, cloud) = (bench.layout.dir(MEDIA), bench.root.join("cloud"));
    bench.photo("z/p.jpg", "remplacement");
    bench.photo("album/media/z/p.jpg", "an original, to keep");
    // The list is held: the copy waits for it. The folder then becomes a link to an album from here.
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
    assert_eq!(fs::read_to_string(media.join("album/media/z/p.jpg")).unwrap(), "an original, to keep");
  }

  #[test]
  fn a_cloud_unplugged_during_the_copy_is_said_to_be_missing() {
    let bench = Bench::new("unplugged");
    bench.photo("z/p.jpg", "");
    let here = bench.layout.dir(MEDIA).join("z/p.jpg");
    File::options().write(true).open(&here).unwrap().set_len(256 << 20).unwrap();
    let path = here.clone();
    let hand = during(bench.there("z"), move || fs::write(path, "courte").unwrap());
    let (cloud, mut away) = (bench.root.join("cloud"), false);
    let report = copy(&bench.layout, &bench.settings, false, Scope::Here, &mut |_| {
      away = away || fs::metadata(&here).is_ok_and(|data| data.len() < 10) && fs::rename(&cloud, bench.root.join("débranché")).is_ok();
    });
    hand.join().unwrap();
    let error = report.error.unwrap();
    assert!(away && report.failed > 0 && !error.contains(&files::a_link().to_string()), "{error}");
    assert!(!cloud.exists(), "it is not created again on the drive");
  }

  #[test]
  fn with_a_remote_storage_only_the_backups_are_copied() {
    let mut bench = Bench::new("store");
    bench.layout.root = bench.root.join("program");
    let cloud = bench.settings.copy.folder.take().unwrap();
    bench.settings.store = store::choose(&bench.layout, &bench.settings, &cloud, false).unwrap();
    assert_eq!(bench.settings.copy_goal(), Some((cloud.clone(), true)));
    let (here, there) = bench.backups();
    let name = backup_of(&here, 1, "ours one");
    let send = |bench: &Bench| {
      let settings = Settings { copy: crate::settings::Copy { folder: Some(cloud.clone()), ..Default::default() }, ..bench.settings.clone() };
      let report = copy(&bench.layout, &settings, false, Scope::Backups, &mut |_| {});
      (report.files, report.failed, report.error)
    };
    assert_eq!(send(&bench), (2, 0, None));
    assert!(backup::verify(&there, &name).is_ok() && !cloud.join(MEDIA).exists());
    assert_eq!(send(&bench), (0, 0, None));
    // The copy of the photos cannot go there as well.
    bench.settings.copy.folder = Some(cloud.join("copie"));
    assert!(suitable(&bench.layout, &bench.settings).unwrap_err().contains("stockage distant"));
    fs::write(cloud.join(".immich-windows-edition-store.json"), r#"{"id":"another"}"#).unwrap();
    assert!(send(&bench).2.unwrap().contains("autre installation"));
  }

  /// A library whose originals live in a remote storage, and the list the host would give.
  fn bench_with_store(name: &str) -> (Bench, PathBuf) {
    let mut bench = Bench::new(name);
    bench.layout.root = bench.root.join("program");
    let far = bench.root.join("storage");
    fs::create_dir(&far).unwrap();
    bench.settings.store = store::choose(&bench.layout, &bench.settings, &far, false).unwrap();
    for (name, content) in [("upload/camille/cd/partie.rw2", "only there"), ("library/camille/2026/partie.mp4", "only there too")] {
      bench.far(name, content);
    }
    bench.list(&["upload/camille/ab/été.rw2", "upload/camille/ab/plage.jpg", "library/camille/2026/vidéo.mp4", "upload/camille/cd/partie.rw2", "library/camille/2026/partie.mp4"]);
    (bench, far)
  }

  impl Bench {
    fn far(&self, name: &str, content: &str) {
      let path = self.root.join("storage").join(name);
      fs::create_dir_all(path.parent().unwrap()).unwrap();
      fs::write(path, content).unwrap();
    }

    /// The list of the host: each photo is named after its place in it.
    fn list(&self, names: &[&str]) {
      let lines: String = names.iter().enumerate().map(|(id, name)| format!("{id}\t{name}\n")).collect();
      fs::write(originals(&self.layout), lines).unwrap();
    }

    fn gather(&self, complete: bool) -> (u64, u64, Option<String>) {
      let report = copy(&self.layout, &self.settings, complete, Scope::Everywhere, &mut |_| {});
      (report.files, report.failed, report.error)
    }
  }

  #[test]
  fn originals_that_already_left_this_computer_are_gathered() {
    let (bench, far) = bench_with_store("gather");
    bench.far("library/camille/2026/vidéo.mp4", "also here");
    bench.far("library/camille/2026/inconnue.jpg", "Immich does not know it");
    let (here, there) = bench.backups();
    let name = backup_of(&here, 1, "ours one");
    let (photo, video) = (bench.there("upload/camille/cd/partie.rw2"), bench.there("library/camille/2026/partie.mp4"));
    assert_eq!(bench.copy(false), (5, 0, None));
    assert!(!video.exists());
    assert_eq!(bench.gather(false), (2, 0, None));
    assert_eq!((text(&video), text(&bench.there("library/camille/2026/vidéo.mp4"))), ("only there too".into(), "vidéo".into()));
    assert!(!bench.there("library/camille/2026/inconnue.jpg").exists() && backup::verify(&there, &name).is_ok());
    assert_eq!(known(&bench.layout, &bench.root.join("cloud")).len(), 5);
    assert_eq!(bench.gather(false), (0, 0, None));
    // Damaged there, then the whole folder lost.
    fs::write(&video, "cut").unwrap();
    assert_eq!(bench.gather(false), (0, 0, None), "an ordinary copy trusts its list");
    assert_eq!(bench.gather(true), (1, 0, None));
    fs::remove_dir_all(bench.there("")).unwrap();
    assert_eq!(bench.gather(false), (5, 0, None));
    assert_eq!((text(&video), text(&photo)), ("only there too".into(), "only there".into()));
    // Renamed in the meantime: what is there follows, and what is nowhere is left to the host.
    fs::rename(far.join("library/camille/2026/partie.mp4"), far.join("library/camille/2026/juin.mp4")).unwrap();
    bench.list(&["library/camille/2026/juin.mp4", "library/camille/2026/perdue.mp4"]);
    assert_eq!(bench.gather(false), (1, 0, None));
    let known = known(&bench.layout, &bench.root.join("cloud"));
    assert!(known.contains_key("library/camille/2026/juin.mp4") && !known.contains_key("library/camille/2026/perdue.mp4") && !known.contains_key("library/camille/2026/partie.mp4"));
    // An absent drive is not an empty library.
    fs::remove_dir_all(&far).unwrap();
    assert!(bench.gather(false).2.unwrap().contains("introuvable"));
  }

  #[test]
  fn a_name_given_to_another_photo_is_copied_again() {
    let (bench, _far) = bench_with_store("taken-name");
    let [first, second] = ["library/camille/2026/P1.rw2", "library/camille/2026/P1+1.rw2"];
    bench.far(first, "first camera");
    bench.far(second, "other camera");
    bench.list(&[first, second]);
    assert_eq!(bench.gather(false), (5, 0, None));
    // The first one is deleted, and Immich gives its name to the second one: same name, same size, another photo.
    bench.far(first, "other camera");
    fs::remove_file(bench.root.join("storage").join(second)).unwrap();
    fs::write(originals(&bench.layout), format!("1\t{first}\n")).unwrap();
    assert_eq!(bench.gather(false), (1, 0, None));
    assert_eq!(text(&bench.there(first)), "other camera");
    assert!(known(&bench.layout, &bench.root.join("cloud"))[first].belongs_to("1"));
    assert_eq!(bench.gather(false), (0, 0, None));
    // The same on this computer, up to the date of the file.
    let (photo, here) = ("upload/camille/ab/plage.jpg", bench.layout.dir(MEDIA).join("upload/camille/ab/plage.jpg"));
    bench.list(&[photo]);
    bench.gather(false);
    let date = fs::metadata(&here).unwrap().modified().unwrap();
    fs::write(&here, "PHOTO").unwrap();
    File::options().write(true).open(&here).unwrap().set_modified(date).unwrap();
    assert_eq!(bench.gather(false), (0, 0, None));
    fs::write(originals(&bench.layout), format!("7\t{photo}\n")).unwrap();
    assert_eq!(bench.gather(false), (1, 0, None));
    assert_eq!(text(&bench.there(photo)), "PHOTO");
  }

  #[test]
  fn a_list_that_does_not_name_the_photos_is_checked_once() {
    let (bench, _far) = bench_with_store("no-owner");
    let (right, wrong) = ("upload/camille/cd/partie.rw2", "library/camille/2026/partie.mp4");
    bench.gather(false);
    // As an earlier version wrote it. One of the two was replaced since then, over there.
    let (list, cloud) = (list(&bench.layout), bench.root.join("cloud"));
    let bare: String = fs::read_to_string(&list).unwrap().lines().map(|line| format!("{}\n", line.split('\t').next().unwrap())).collect();
    fs::write(&list, bare).unwrap();
    bench.far(wrong, "ONLY THERE TOO");
    assert_eq!(bench.gather(false), (1, 0, None));
    assert_eq!((text(&bench.there(right)), text(&bench.there(wrong))), ("only there".into(), "ONLY THERE TOO".into()));
    let known = known(&bench.layout, &cloud);
    assert!(known.len() == 5 && known.values().all(|copied| copied.owner.is_some()));
  }

  #[test]
  fn a_photo_found_nowhere_is_no_longer_said_to_be_copied() {
    let (bench, far) = bench_with_store("nowhere");
    let video = "library/camille/2026/partie.mp4";
    bench.gather(false);
    let cloud = bench.root.join("cloud");
    assert!(known(&bench.layout, &cloud).contains_key(video));
    // Lost on both sides, while something else fails.
    fs::remove_file(far.join(video)).unwrap();
    fs::remove_file(bench.there(video)).unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(bench.layout.dir(MEDIA).join("upload/camille/ab/plage.jpg")).unwrap();
    fs::remove_file(bench.there("upload/camille/ab/plage.jpg")).unwrap();
    assert_eq!(bench.gather(true).1, 1);
    assert!(!known(&bench.layout, &cloud).contains_key(video));
    drop(held);
    bench.far(video, "found again");
    assert_eq!(bench.gather(false), (2, 0, None));
    assert_eq!(text(&bench.there(video)), "found again");
  }

  #[test]
  fn the_last_line_of_a_file_is_the_one_that_counts() {
    let bench = Bench::new("last-line");
    let (cloud, mark) = (bench.root.join("cloud"), Mark { size: 1, modified: 1 });
    fs::write(list(&bench.layout), format!("1 {}\n{}{}{}", cloud.display(), mark.line("a"), mark.line("b"), Mark::NEVER.line("a"))).unwrap();
    assert_eq!(known(&bench.layout, &cloud).into_keys().collect::<Vec<_>>(), ["b"]);
  }

  #[test]
  fn a_damaged_backup_is_still_told_after_the_next_rounds() {
    let (bench, _far) = bench_with_store("damaged-backup");
    let (_, there) = bench.backups();
    let name = backup_of(&there, 5, "the last one");
    fs::write(there.join(&name).join("base.dump"), "THE LAST ONE").unwrap();
    // Here, another round follows each file.
    let (_, failed, error) = bench.gather(true);
    assert!(failed == 1 && error.as_ref().is_some_and(|error| error.contains("abîmée")), "{failed} {error:?}");
  }

  #[test]
  fn what_was_already_in_the_folder_is_only_trusted_if_it_is_the_same() {
    let (bench, _far) = bench_with_store("already-there");
    let (left, here) = ("upload/camille/cd/partie.rw2", "upload/camille/ab/plage.jpg");
    for (name, content) in [(left, "ONLY THERE"), (here, "PHOTO"), ("library/camille/2026/partie.mp4", "only there too")] {
      fs::create_dir_all(bench.there(name).parent().unwrap()).unwrap();
      fs::write(bench.there(name), content).unwrap();
    }
    assert_eq!(bench.gather(false), (4, 0, None));
    assert_eq!((text(&bench.there(left)), text(&bench.there(here))), ("only there".into(), "photo".into()));
    // Our list is lost: everything is recognised.
    forget(&bench.layout).unwrap();
    assert!(forget(&bench.layout).is_ok());
    assert_eq!(bench.gather(false), (0, 0, None));
    assert_eq!(known(&bench.layout, &bench.root.join("cloud")).len(), 5);
  }

  #[test]
  fn the_remote_storage_is_never_taken_for_the_copy() {
    let (bench, far) = bench_with_store("junction-store");
    link(&bench.there(""), &far);
    for complete in [false, true] {
      assert!(bench.gather(complete).2.unwrap().contains("stockage distant"));
    }
    assert_eq!(text(&far.join("upload/camille/cd/partie.rw2")), "only there");
  }

  #[test]
  fn a_failure_repaired_along_the_way_is_forgotten() {
    let (bench, far) = bench_with_store("repaired");
    let first = "library/camille/2027/longue.mp4";
    bench.far(first, "");
    File::options().write(true).open(far.join(first)).unwrap().set_len(64 << 20).unwrap();
    bench.list(&[first, "upload/camille/ab/plage.jpg", "upload/camille/cd/partie.rw2"]);
    // Held during the first round, free during the next one: here, another round follows each file.
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(bench.layout.dir(MEDIA).join("upload/camille/ab/plage.jpg")).unwrap();
    let hand = during(bench.there("library/camille/2027"), move || drop(held));
    assert_eq!(bench.gather(false), (5, 0, None));
    hand.join().unwrap();
    assert_eq!(text(&bench.there("upload/camille/ab/plage.jpg")), "photo");
  }

  #[test]
  fn a_copy_is_asked_for_by_its_scope() {
    for scope in [Scope::Backups, Scope::Here, Scope::Everywhere] {
      assert_eq!(Scope::asked(|flag| scope.flag() == Some(flag)), scope);
    }
  }

  #[test]
  fn only_one_copy_runs_at_a_time() {
    let bench = Bench::new("alone");
    let first = alone(&bench.layout).unwrap();
    assert!(bench.copy(false).2.unwrap().contains("se termine encore"));
    drop(first);
    assert_eq!(bench.copy(false), (3, 0, None));
  }

  #[test]
  fn a_backup_linked_elsewhere_is_neither_written_nor_erased() {
    let mut bench = Bench::new("backup-linked");
    bench.settings.backup.keep = 1;
    let (here, there) = bench.backups();
    let [old, new] = [1, 2].map(|day| backup_of(&here, day, "ours one"));
    fs::create_dir_all(&there).unwrap();
    // There, the old one leads to the one from here, and the new one to a foreign folder.
    let strange = bench.root.join("elsewhere");
    fs::create_dir(&strange).unwrap();
    fs::write(strange.join("base.dump"), "someone else's").unwrap();
    link(&there.join(&old), &here.join(&old));
    link(&there.join(&new), &strange);
    for complete in [false, true] {
      assert_eq!(bench.copy(complete).1, 2);
    }
    assert!(backup::verify(&here, &old).is_ok() && backup::verify(&here, &new).is_ok());
    assert_eq!(fs::read_to_string(strange.join("base.dump")).unwrap(), "someone else's");
    assert_eq!(fs::read_dir(&strange).unwrap().count(), 1);
  }

  #[test]
  fn a_backup_that_vanishes_during_the_copy_is_told_and_leaves_nothing() {
    let bench = Bench::new("backup-erased");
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
    let bench = Bench::new("manifest");
    let (here, there) = bench.backups();
    let [one, two] = [1, 2].map(|day| backup_of(&here, day, "ours one"));
    backup_of(&there, 1, "autre chose");
    fs::write(there.join(&one).join(backup::MANIFEST), "{").unwrap();
    let (_, failed, error) = bench.copy(false);
    assert!(failed == 1 && error.unwrap().contains("illisible"));
    assert_eq!(fs::read_to_string(there.join(&one).join("base.dump")).unwrap(), "autre chose");
    assert!(backup::verify(&there, &two).is_ok());
    // Without any manifest, and read-only.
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
    // Here too.
    fs::remove_dir_all(there.join(&one)).unwrap();
    fs::write(here.join(&one).join(backup::MANIFEST), "{").unwrap();
    assert!(bench.copy(false).2.unwrap().contains("illisible"));
    assert!(!there.join(&one).exists());
  }

  #[test]
  fn another_backup_of_the_same_name_is_kept_and_told() {
    let bench = Bench::new("same-name");
    let there = bench.root.join("cloud").join(BACKUPS);
    let name = backup_of(&there, 1, "another computer's");
    backup_of(&bench.layout.dir("backups"), 1, "ours one");
    assert!(bench.copy(false).2.unwrap().contains("porte déjà ce nom"));
    assert_eq!(fs::read_to_string(there.join(name).join("base.dump")).unwrap(), "another computer's");
  }

  #[test]
  fn what_should_be_there_and_is_not_is_told() {
    let mut bench = Bench::new("missing");
    bench.settings.backup.folder = Some(bench.root.join("disque débranché"));
    let (files, failed, error) = bench.copy(false);
    assert_eq!((files, failed), (3, 1), "the photos go all the same");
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
    let bench = Bench::new("names");
    // The second one is the Kelvin sign, which lower-casing confuses with the letter.
    bench.photo("upload/camille/K.jpg", "lettre");
    bench.photo("upload/camille/\u{212A}.jpg", "kelvin");
    assert_eq!(bench.copy(false), (5, 0, None));
    fs::remove_file(bench.there("upload/camille/\u{212A}.jpg")).unwrap();
    assert_eq!(bench.copy(true), (1, 0, None));
  }
}
