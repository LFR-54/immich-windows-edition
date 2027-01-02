//! Sends the finished files of the library to the remote storage, and keeps the cache of this computer within its size.
//!
//! The work is done in a separate process, started by the host: a drive that stops answering holds back nothing else. It
//! sleeps until Windows reports a change in `media`.
//!
//! A file is sent once nobody has touched it for a while. It is written in its final place, where Immich does not look as
//! long as the local one exists, then read again there and compared. `config\store.list` remembers those that are safe. A
//! file leaves the cache only if it is in this list, unchanged, and if both ends of its remote copy are still right.

use crate::crypto::{Sha256, digest};
use crate::files::{self, Mark, millis};
use crate::json::write_line;
use crate::language::pick;
use crate::layout::{Layout, slashed};
use crate::machine::{disks, free_space, stay_behind, tightest};
use crate::settings::{Settings, Store};
use crate::store::{self, FOLDERS, Kind, MEDIA, kind};
use crate::{copies, drives};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;

/// Internal command with which the host starts this work.
pub const COMMAND: &str = "store-files";

/// Files handled at the same time: a cloud answers slowly, but several questions at once.
const LANES: usize = 3;
const BLOCK: usize = 1 << 20;
const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
const TELL_EVERY: i64 = 2 * SECOND;
/// Delay between two looks at the size of the cache and at the free space.
const WEIGH_EVERY: i64 = 5 * SECOND;
/// Delay before asking an absent drive again, and one that answered.
const AWAY: i64 = if cfg!(test) { 0 } else { 30 * SECOND };
const PROBE_EVERY: i64 = 5 * MINUTE;
const LONGEST_WAIT: i64 = 60 * MINUTE;
/// A cloud can keep a large file for a long time before answering. Beyond the first delay, the user is told; beyond the
/// second, this process gives up, and the host starts another one.
const SILENT: i64 = 10 * MINUTE;
const LOST: i64 = 120 * MINUTE;
/// A cloud keeps on the Windows drive what it has not sent yet: besides the file, this much stays free.
const SPARE: u64 = 1 << 30;
/// Above the free space at which Immich pauses, the cache makes room without waiting.
const PRESSURE_MB: u64 = 2048;
/// During a long import, Immich is never done: the cache stops growing at twice its size, or at twice this one.
const SMALLEST: u64 = 1 << 30;

/// What the process tells the host, one line at a time.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Report {
  /// Files still to be sent, and their size.
  pub waiting: u64,
  pub waiting_bytes: u64,
  /// What the cache holds: files to be sent, and others kept for a while.
  pub cache_bytes: u64,
  /// Files that should leave the cache but are not in the copy yet.
  pub held: u64,
  /// Files still to be brought back.
  pub left: u64,
  /// The chosen folder does not answer, or is not the right one.
  pub away: bool,
  pub error: Option<String>,
  /// The list of the uploads under way is needed.
  pub ask: bool,
  /// Everything found there is here.
  pub returned: bool,
}

/// What the host tells this process, one line at a time.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Word {
  /// Files Immich is still receiving, as the database names them.
  pub uploads: Option<Vec<String>>,
  /// Immich has nothing left to do.
  pub idle: Option<bool>,
}

/// Files the host wants back in the cache, one path of `media` per line.
pub fn wanted(layout: &Layout) -> PathBuf {
  layout.dir("config").join("store.back")
}

/// Files whose remote copy has been checked.
pub fn safe_list(layout: &Layout) -> PathBuf {
  layout.dir("config").join("store.list")
}

enum Fact {
  Changed(String),
  /// Windows could not tell everything: the folders must be read again.
  Lost,
  Host(Word),
  HostGone,
  Done(Task, io::Result<Mark>),
}

#[derive(Clone, Debug)]
enum Task {
  Send(Arc<str>),
  Release(Arc<str>, Mark),
  Bring(Arc<str>),
  /// Is the chosen folder still there?
  Probe,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
  /// To be sent, not before this moment.
  Waiting(i64),
  Busy,
  /// Its remote copy has been checked.
  Safe,
  /// It is being removed from the cache.
  Leaving,
}

impl State {
  /// True as long as this file is only here.
  fn alone(self) -> bool {
    matches!(self, State::Waiting(_) | State::Busy)
  }
}

#[derive(Clone, Copy, Debug)]
struct Entry {
  mark: Mark,
  /// Last time something changed in it.
  seen: i64,
  state: State,
  tries: u32,
}

struct Mover {
  place: Arc<Place>,
  settings: Settings,
  layout: Layout,
  files: HashMap<Arc<str>, Entry>,
  /// Files to be sent, in the order of their moment.
  queue: BTreeSet<(i64, Arc<str>)>,
  waiting_bytes: u64,
  cache_bytes: u64,
  /// Files known to be safe, as they were.
  safe: HashMap<String, Mark>,
  list: File,
  touched: HashSet<String>,
  reread: bool,
  leaving: VecDeque<(Arc<str>, Mark)>,
  /// Files the lanes are sending, and those they are removing from the cache.
  sending: usize,
  removing: usize,
  bring: VecDeque<Arc<str>>,
  /// The list of `wanted` was read at the start. One written since then is for the next process.
  listed: bool,
  /// Could not be brought back: another try later.
  postponed: Vec<Arc<str>>,
  bring_again: i64,
  uploads: HashSet<String>,
  /// When the list of the uploads was asked for, and when the one we have was true.
  asked: Option<i64>,
  uploads_at: i64,
  idle: bool,
  next_weighing: i64,
  away: bool,
  next_probe: i64,
  troubles: HashMap<Arc<str>, String>,
  busy: usize,
  tasks: Sender<Task>,
  facts: Receiver<Fact>,
  report: Report,
  told: (i64, Report),
  tell: Box<dyn FnMut(&Report)>,
}

/// What the lanes share.
struct Place {
  media: PathBuf,
  data: PathBuf,
  far: PathBuf,
  store: Store,
  /// The chosen folder is on a drive of this computer.
  local: bool,
  floor: u64,
  beat: AtomicI64,
}

/// Entry point of the process.
pub fn run(layout: &Layout) -> io::Result<()> {
  let settings = Settings::load(layout)?;
  stay_behind();
  let path = layout.dir("config").join("store.lock");
  // The one just stopped may still be waiting for its drive. Windows closes this file with the process.
  let _alone = files::patiently(|| File::options().write(true).create(true).truncate(false).share_mode(0).open(&path))?;
  let (news, facts) = channel();
  let host = news.clone();
  std::thread::spawn(move || {
    for line in io::stdin().lock().lines().map_while(Result::ok) {
      if let Ok(word) = serde_json::from_str(&line) {
        let _ = host.send(Fact::Host(word));
      }
    }
    let _ = host.send(Fact::HostGone);
  });
  watch(&layout.dir(MEDIA), news.clone())?;
  let tell = Box::new(|report: &Report| {
    let _ = write_line(io::stdout(), &serde_json::json!(report));
  });
  Mover::new(layout, settings, news, facts, tell)?.work()
}

/// Reports every change of the folder, until the end of the process.
fn watch(folder: &Path, news: Sender<Fact>) -> io::Result<()> {
  let opened = File::options().access_mode(FILE_LIST_DIRECTORY.0).share_mode(7).custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0).open(folder)?;
  std::thread::Builder::new().name("changes".into()).spawn(move || {
    let mut buffer = vec![0u32; 16 << 10];
    loop {
      let mut count = 0;
      let what = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE;
      // SAFETY: the buffer is aligned, passed with its size, and outlives the call, which waits for its end.
      let read = unsafe {
        ReadDirectoryChangesW(HANDLE(opened.as_raw_handle()), buffer.as_mut_ptr().cast(), size_of_val(&buffer[..]) as u32, true, what, Some(&mut count), None, None)
      };
      if read.is_err() {
        // Without news, the folders are read again from time to time.
        std::thread::sleep(Duration::from_secs(60));
      }
      if read.is_err() || count == 0 {
        if news.send(Fact::Lost).is_err() {
          return;
        }
        continue;
      }
      // SAFETY: Windows has filled `count` bytes.
      let bytes = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), count as usize) };
      for mut name in names(bytes) {
        // As `read_folders` and the copy name it, whatever the folder is called on the drive.
        let top = name.find('/').unwrap_or(0);
        name[..top].make_ascii_lowercase();
        if kind(&name).is_some() && news.send(Fact::Changed(name)).is_err() {
          return;
        }
      }
    }
  })?;
  Ok(())
}

/// Names of a series of `FILE_NOTIFY_INFORMATION`: next, action, length, then the name.
fn names(mut bytes: &[u8]) -> Vec<String> {
  let mut all = Vec::new();
  let number = |bytes: &[u8], at: usize| bytes.get(at..at + 4).map(|four| u32::from_le_bytes([four[0], four[1], four[2], four[3]]) as usize);
  while let (Some(next), Some(length)) = (number(bytes, 0), number(bytes, 8)) {
    let units: Vec<u16> = bytes.get(12..12 + length).unwrap_or_default().chunks_exact(2).map(|two| u16::from_le_bytes([two[0], two[1]])).collect();
    all.push(String::from_utf16_lossy(&units).replace('\\', "/"));
    match bytes.get(next..) {
      Some(rest) if next > 0 => bytes = rest,
      _ => break,
    }
  }
  all
}

fn now() -> i64 {
  millis(SystemTime::now())
}

fn gone(error: &io::Error) -> bool {
  matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory)
}

/// The file is not finished: another try later, without a word.
fn moving() -> io::Error {
  io::Error::new(io::ErrorKind::WouldBlock, pick("en cours d'écriture", "being written"))
}

fn different() -> io::Error {
  io::Error::new(io::ErrorKind::InvalidData, pick("différent après l'envoi", "different after being sent"))
}

impl Mover {
  fn new(layout: &Layout, settings: Settings, news: Sender<Fact>, facts: Receiver<Fact>, tell: Box<dyn FnMut(&Report)>) -> io::Result<Self> {
    let store = settings.store.clone();
    let far = store.folder.clone().unwrap_or_default();
    let letter = far.to_string_lossy().chars().next().unwrap_or_default().to_ascii_uppercase();
    let place = Arc::new(Place {
      media: layout.dir(MEDIA),
      data: layout.data.clone(),
      local: drives::local().contains(letter),
      far,
      floor: settings.limits.min_disk_mb << 20,
      store,
      beat: AtomicI64::new(now()),
    });
    let (tasks, queue) = channel::<Task>();
    let queue = Arc::new(Mutex::new(queue));
    for _ in 0..LANES {
      let (place, queue, news) = (place.clone(), queue.clone(), news.clone());
      std::thread::Builder::new().name("lane".into()).stack_size(256 << 10).spawn(move || {
        stay_behind();
        let mut buffer = vec![0; BLOCK];
        loop {
          let next = queue.lock().map(|queue| queue.recv());
          let Ok(Ok(task)) = next else { return };
          let result = place.perform(&task, &mut buffer);
          if news.send(Fact::Done(task, result)).is_err() {
            return;
          }
        }
      })?;
    }
    let (safe, list) = open_list(layout, &place.store)?;
    let (bring, listed) = match fs::read_to_string(wanted(layout)) {
      Ok(text) => (text.lines().filter(|name| kind(name).is_some()).map(Arc::from).collect(), true),
      Err(error) if gone(&error) => (VecDeque::new(), false),
      Err(error) => return Err(error),
    };
    Ok(Self {
      place,
      settings,
      layout: layout.clone(),
      files: HashMap::new(),
      queue: BTreeSet::new(),
      waiting_bytes: 0,
      cache_bytes: 0,
      safe,
      list,
      touched: HashSet::new(),
      reread: true,
      leaving: VecDeque::new(),
      sending: 0,
      removing: 0,
      bring,
      listed,
      postponed: Vec::new(),
      bring_again: 0,
      uploads: HashSet::new(),
      asked: None,
      uploads_at: 0,
      idle: false,
      next_weighing: 0,
      away: false,
      next_probe: now() + PROBE_EVERY,
      troubles: HashMap::new(),
      busy: 0,
      tasks,
      facts,
      report: Report::default(),
      told: (0, Report::default()),
      tell,
    })
  }

  fn work(mut self) -> io::Result<()> {
    loop {
      if self.turn(now())? {
        return Ok(());
      }
      let quiet = self.busy == 0 && self.queue.is_empty() && self.touched.is_empty() && self.bring.is_empty() && self.postponed.is_empty();
      let full = self.cache_bytes > self.settings.store.cache_mb << 20;
      match self.facts.recv_timeout(Duration::from_secs(if !quiet { 1 } else if full { 5 } else { 30 })) {
        Ok(Fact::HostGone) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
        Ok(fact) => self.learn(fact),
        Err(RecvTimeoutError::Timeout) => {}
      }
      // A conversion writes many times a second: one look afterwards is enough.
      while let Ok(fact) = self.facts.try_recv() {
        if matches!(fact, Fact::HostGone) {
          return Ok(());
        }
        self.learn(fact);
      }
    }
  }

  /// One round: looks at what changed, gives work to the lanes, reports. True once there is nothing left to do, ever.
  fn turn(&mut self, now: i64) -> io::Result<bool> {
    if std::mem::take(&mut self.reread) {
      self.read_folders(now);
    }
    for name in std::mem::take(&mut self.touched) {
      let data = fs::metadata(self.place.media.join(&name));
      self.look(&name, data, now, true);
    }
    if self.bring.is_empty() && !self.postponed.is_empty() && now >= self.bring_again {
      self.bring = std::mem::take(&mut self.postponed).into();
    }
    self.weigh(now);
    self.hand_out(now);
    let silence = now - self.place.beat.load(Ordering::Relaxed);
    if self.busy == 0 {
      self.place.beat.store(now, Ordering::Relaxed);
    } else if silence > LOST {
      return Err(io::Error::other(pick("le stockage distant ne répond plus", "the remote storage no longer answers")));
    }
    let back = self.bring.is_empty() && self.postponed.is_empty() && self.busy == 0;
    if back && self.listed {
      files::patiently(|| fs::remove_file(wanted(&self.layout))).or_else(|error| if gone(&error) { Ok(()) } else { Err(error) })?;
      self.listed = false;
    }
    self.say(now, silence > SILENT, back && self.place.store.returning);
    Ok(self.report.returned)
  }

  fn say(&mut self, now: i64, silent: bool, returned: bool) {
    let away = self.away || silent;
    let error = if silent {
      Some(say!("{} ne répond plus", "{} no longer answers", self.place.far.display()))
    } else if away {
      self.report.error.clone()
    } else {
      // Always the same one, as long as it lasts.
      self.troubles.iter().min_by(|a, b| a.0.cmp(b.0)).map(|(name, error)| say!("{name} : {error}", "{name}: {error}"))
    };
    self.report = Report {
      waiting: (self.queue.len() + self.sending) as u64,
      waiting_bytes: self.waiting_bytes,
      cache_bytes: self.cache_bytes,
      held: self.report.held,
      left: (self.bring.len() + self.postponed.len()) as u64,
      away,
      error,
      ask: self.asked.is_some(),
      returned,
    };
    if returned || self.report != self.told.1 && (now - self.told.0 >= TELL_EVERY || self.report.ask && !self.told.1.ask) {
      self.told = (now, self.report.clone());
      (self.tell)(&self.report);
    }
  }

  fn learn(&mut self, fact: Fact) {
    match fact {
      Fact::Changed(name) => drop(self.touched.insert(name)),
      Fact::Lost => self.reread = true,
      Fact::Host(word) => {
        if let Some(uploads) = word.uploads {
          let media = slashed(&self.place.media);
          self.uploads = uploads.iter().filter_map(|path| store::inside(path, &media)).map(str::to_lowercase).collect();
          self.uploads_at = self.asked.take().unwrap_or(0);
        }
        self.idle = word.idle.unwrap_or(self.idle);
      }
      Fact::HostGone => {}
      Fact::Done(task, result) => {
        self.busy -= 1;
        self.done(task, result, now());
      }
    }
  }

  // ----- What the cache holds -----

  fn link(&mut self, name: Arc<str>, entry: Entry) {
    self.unlink(&name);
    self.cache_bytes += entry.mark.size;
    if entry.state.alone() {
      self.waiting_bytes += entry.mark.size;
    }
    if let State::Waiting(moment) = entry.state {
      self.queue.insert((moment, name.clone()));
    }
    self.files.insert(name, entry);
  }

  fn unlink(&mut self, name: &Arc<str>) {
    let Some(entry) = self.files.remove(name) else { return };
    self.cache_bytes -= entry.mark.size;
    if entry.state.alone() {
      self.waiting_bytes -= entry.mark.size;
    }
    if let State::Waiting(moment) = entry.state {
      self.queue.remove(&(moment, name.clone()));
    }
  }

  fn settle(&self) -> i64 {
    i64::from(self.settings.store.settle_seconds) * SECOND
  }

  /// Takes note of a file as it is now, or of its absence. `moving`: Windows has just reported it. Immich may still be
  /// renaming its remote copy, and the date of the file does not say so.
  fn look(&mut self, name: &str, data: io::Result<fs::Metadata>, now: i64, moving: bool) {
    let known = self.files.get_key_value(name).map(|(name, entry)| (name.clone(), *entry));
    let data = match data {
      Ok(data) if data.is_file() => data,
      // Unreadable for a moment: the next look will tell.
      Err(error) if !gone(&error) => return,
      _ => {
        if let Some((name, _)) = known {
          self.unlink(&name);
          self.troubles.remove(&name);
        }
        return;
      }
    };
    let mark = Mark::of(&data);
    if known.as_ref().is_some_and(|(_, entry)| entry.mark == mark || matches!(entry.state, State::Busy | State::Leaving)) {
      return;
    }
    // In the future, a date comes from a wrong clock.
    let born = data.created().map_or(now, millis).min(now);
    let seen = if known.is_some() || moving { now } else { born };
    let state = if self.safe.get(name) == Some(&mark) { State::Safe } else { State::Waiting(seen + self.settle()) };
    let name = known.map_or_else(|| Arc::from(name), |(name, _)| name);
    self.link(name, Entry { mark, seen, state, tries: 0 });
  }

  /// Reads every folder again. Only at the start, or when Windows could not report everything.
  fn read_folders(&mut self, now: i64) {
    let mut found = HashSet::new();
    let mut folders: Vec<(PathBuf, String)> = FOLDERS.iter().map(|name| (self.place.media.join(name), (*name).to_owned())).collect();
    let mut whole = true;
    while let Some((folder, below)) = folders.pop() {
      let Ok(entries) = fs::read_dir(&folder) else {
        whole &= !folder.exists();
        continue;
      };
      for entry in entries {
        let Ok((entry, data)) = entry.and_then(|entry| entry.metadata().map(|data| (entry, data))) else {
          whole = false;
          continue;
        };
        let name = format!("{below}/{}", entry.file_name().to_string_lossy());
        // Neither followed nor sent, a link stays what it is: `is_dir` and `is_file` are both false for it.
        if data.is_dir() {
          folders.push((entry.path(), name));
        } else if kind(&name).is_some() {
          self.look(&name, Ok(data), now, false);
          found.insert(name);
        }
      }
    }
    if whole {
      let absent: Vec<Arc<str>> = self.files.iter().filter(|(name, entry)| !matches!(entry.state, State::Busy | State::Leaving) && !found.contains(&***name)).map(|(name, _)| name.clone()).collect();
      for name in absent {
        self.unlink(&name);
      }
    }
  }

  // ----- Work -----

  /// Chooses what may leave the cache, when it is too large or when a drive is almost full.
  fn weigh(&mut self, now: i64) {
    if now < self.next_weighing || !self.leaving.is_empty() || self.removing > 0 || self.place.store.returning {
      return;
    }
    self.next_weighing = now + WEIGH_EVERY;
    self.report.held = 0;
    let Settings { store, limits, copy, .. } = &self.settings;
    let (limit, floor) = (store.cache_mb << 20, limits.min_disk_mb + PRESSURE_MB);
    // Only the drive that holds the cache gains from it.
    let missing = disks(&self.place.data).first().map_or(0, |disk| floor.saturating_sub(disk.free_mb)) << 20;
    let pressed = missing > 0 && limits.min_disk_mb > 0;
    let excess = if self.cache_bytes > limit { self.cache_bytes - limit / 10 * 9 } else { 0 };
    // What Immich still has to read is better left here, unless space runs short.
    if !pressed && (excess == 0 || !self.idle && self.cache_bytes < 2 * limit.max(SMALLEST)) {
      return;
    }
    let keep = i64::from(store.keep_minutes) * MINUTE / if pressed { 6 } else { 1 };
    let copied = copy.folder.as_ref().map(|folder| copies::known(&self.layout, folder));
    let mut held = 0;
    let mut candidates: Vec<(bool, i64, &Arc<str>, Mark)> = Vec::new();
    for (name, entry) in &self.files {
      if entry.state != State::Safe || store::is_sidecar(name) || entry.seen + keep > now {
        continue;
      }
      let kind = kind(name);
      if kind == Some(Kind::Original) && copied.as_ref().is_some_and(|copied| copied.get(&**name).map(|copied| copied.mark) != Some(entry.mark)) {
        held += 1;
        continue;
      }
      candidates.push((kind == Some(Kind::Preview), entry.seen, name, entry.mark));
    }
    candidates.sort_unstable_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
    let (goal, mut sum) = (excess.max(if pressed { missing } else { 0 }), 0);
    for (preview, _, name, mark) in candidates {
      // What is still to be sent will leave in its turn: previews do not make room for it.
      if sum >= goal || preview && !pressed && sum + self.waiting_bytes >= goal {
        break;
      }
      sum += mark.size;
      self.leaving.push_back((name.clone(), mark));
    }
    self.report.held = if sum < goal { held } else { 0 };
    // Without a copy to wait for, its list no longer proves what is in it.
    if copied.is_none() && self.leaving.iter().any(|(name, _)| kind(name) == Some(Kind::Original)) && copies::forget(&self.layout).is_err() {
      self.leaving.clear();
    }
    if sum == 0 {
      self.next_weighing = now + MINUTE;
    }
  }

  fn hand_out(&mut self, now: i64) {
    while self.busy < LANES {
      let probe = now >= self.next_probe;
      if self.away && (self.busy > 0 || !probe) {
        return;
      }
      if probe {
        self.next_probe = now + PROBE_EVERY;
      }
      let Some(task) = (if probe { Some(Task::Probe) } else { self.next(now) }) else { return };
      self.busy += 1;
      let _ = self.tasks.send(task);
    }
  }

  fn next(&mut self, now: i64) -> Option<Task> {
    while let Some((name, mark)) = self.leaving.pop_front() {
      // Changed or erased since it was chosen, it stays.
      if let Some(entry) = self.files.get(&name).copied().filter(|entry| entry.state == State::Safe && entry.mark == mark) {
        self.link(name.clone(), Entry { state: State::Leaving, ..entry });
        self.removing += 1;
        return Some(Task::Release(name, mark));
      }
    }
    if let Some(name) = self.bring.pop_front() {
      return Some(Task::Bring(name));
    }
    if self.place.store.returning {
      return None;
    }
    let mut receiving = Vec::new();
    let mut found = None;
    for (_, name) in self.queue.iter().take_while(|(moment, _)| *moment <= now) {
      if !name.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("upload/")) {
        found = Some(name.clone());
      } else if self.files.get(name).is_none_or(|entry| entry.seen >= self.uploads_at) {
        // A phone may have stopped halfway: only the database knows. The list must be more recent than the file.
        self.asked.get_or_insert(now);
      } else if self.uploads.contains(&name.to_lowercase()) {
        receiving.push(name.clone());
      } else {
        found = Some(name.clone());
      }
      if found.is_some() || receiving.len() > 50 {
        break;
      }
    }
    for name in receiving {
      if let Some(entry) = self.files.get(&name).copied() {
        self.link(name, Entry { seen: now, state: State::Waiting(now + self.settle().max(SECOND)), ..entry });
      }
    }
    let name = found?;
    let entry = *self.files.get(&name)?;
    self.link(name.clone(), Entry { state: State::Busy, ..entry });
    self.sending += 1;
    Some(Task::Send(name))
  }

  fn done(&mut self, task: Task, result: io::Result<Mark>, now: i64) {
    // Whatever failed, an absent drive explains it.
    let away = match &result {
      Err(error) if !matches!(error.kind(), io::ErrorKind::WouldBlock) && !gone(error) => store::check(&self.place.store).err(),
      _ => None,
    };
    if let Some(error) = &away {
      (self.away, self.next_probe) = (true, now + AWAY);
      self.report.error = Some(error.to_string());
    } else if result.is_ok() {
      self.away = false;
    }
    match task {
      Task::Send(name) => {
        self.sending -= 1;
        self.sent(name, result, away.is_some(), now);
      }
      Task::Probe => {}
      Task::Release(name, _) => match result {
        Ok(_) => {
          self.removing -= 1;
          self.unlink(&name);
        }
        Err(error) => {
          self.removing -= 1;
          let Some(entry) = self.files.get(&name).copied() else { return };
          if error.kind() == io::ErrorKind::InvalidData {
            // What is there is no longer what was sent.
            self.safe.remove(&*name);
            self.troubles.insert(name.clone(), error.to_string());
            self.link(name, Entry { state: State::Waiting(now), ..entry });
          } else {
            self.link(name.clone(), Entry { seen: now, state: State::Safe, ..entry });
            self.touched.insert(name.to_string());
          }
        }
      },
      Task::Bring(name) => {
        if let Err(error) = result {
          if away.is_none() {
            self.troubles.insert(name.clone(), error.to_string());
          }
          self.postponed.push(name);
          self.bring_again = now + if cfg!(test) { 0 } else { 5 * MINUTE };
        } else {
          self.troubles.remove(&name);
        }
      }
    }
  }

  fn sent(&mut self, name: Arc<str>, result: io::Result<Mark>, away: bool, now: i64) {
    let Some(entry) = self.files.get(&name).copied() else { return };
    let wait = |delay: i64, tries: u32| Entry { state: State::Waiting(now + delay), tries, ..entry };
    let next = match result {
      Ok(mark) => {
        self.troubles.remove(&name);
        // Lost at the next power cut, a line only costs another comparison.
        let _ = self.list.write_all(mark.line(&name).as_bytes());
        self.safe.insert(name.to_string(), mark);
        Entry { mark, state: State::Safe, tries: 0, ..entry }
      }
      Err(error) if gone(&error) => {
        self.link(name.clone(), wait(0, 0));
        self.touched.insert(name.to_string());
        return;
      }
      Err(error) if error.kind() == io::ErrorKind::WouldBlock => Entry { seen: now, ..wait(self.settle().max(SECOND), 0) },
      Err(_) if away => wait(0, entry.tries),
      Err(error) => {
        self.troubles.insert(name.clone(), error.to_string());
        wait((30 * SECOND << entry.tries.min(7)).min(LONGEST_WAIT), entry.tries + 1)
      }
    };
    self.link(name.clone(), next);
    // It may have changed while it was being sent.
    self.touched.insert(name.to_string());
  }
}

/// Files known to be safe in this storage, and where to add the next ones. Those no longer here have left the cache or the
/// library: the list forgets them.
fn open_list(layout: &Layout, store: &Store) -> io::Result<(HashMap<String, Mark>, File)> {
  let (path, media) = (safe_list(layout), layout.dir(MEDIA));
  let header = format!("1 {}", store.id);
  let text = match files::patiently(|| fs::read(&path)) {
    Err(error) if gone(&error) => String::new(),
    other => String::from_utf8_lossy(&other?).into_owned(),
  };
  let mut lines = text.lines();
  let mut safe = HashMap::new();
  if lines.next() == Some(&header) {
    safe.extend(lines.filter_map(Mark::parse));
    safe.retain(|name, mark| fs::metadata(media.join(name)).is_ok_and(|data| Mark::of(&data) == *mark));
  }
  let kept: String = safe.iter().map(|(name, mark)| mark.line(name)).collect();
  crate::json::replace(&path, format!("{header}\n{kept}").as_bytes())?;
  Ok((safe, File::options().append(true).open(&path)?))
}

// ----- Lanes -----

impl Place {
  fn alive(&self) {
    self.beat.store(now(), Ordering::Relaxed);
  }

  fn perform(&self, task: &Task, buffer: &mut [u8]) -> io::Result<Mark> {
    self.alive();
    match task {
      Task::Send(name) => self.send(name, buffer),
      Task::Release(name, mark) => self.release(name, *mark).map(|()| *mark),
      Task::Bring(name) => self.bring(name, buffer).map(|()| Mark::NEVER),
      Task::Probe => store::check(&self.store).map(|_| Mark::NEVER),
    }
  }

  /// Sends a file, or checks the one already there. Returns what is now safe.
  fn send(&self, name: &str, buffer: &mut [u8]) -> io::Result<Mark> {
    let (from, to) = (self.media.join(name), self.far.join(name));
    unused(&from)?;
    let mut source = File::open(&from)?;
    let data = source.metadata()?;
    let mark = Mark::of(&data);
    store::check(&self.store)?;
    let there = match fs::metadata(&to) {
      Ok(data) => data.len() == mark.size,
      Err(error) if gone(&error) => false,
      Err(error) => return Err(error),
    };
    // Left by a sudden stop, or by this library before a reinstallation: the content decides.
    let same = there && {
      let wanted = digest(Beating(self, &source))?;
      source.seek(SeekFrom::Start(0))?;
      digest(Beating(self, File::open(&to)?))? == wanted
    };
    if !same {
      self.room(mark.size)?;
      fs::create_dir_all(to.parent().unwrap_or(&self.far))?;
      let mut target = File::create(&to)?;
      let sent = self.pour(&mut source, &mut target, buffer)?;
      // Not every cloud keeps the date of a file.
      let _ = data.modified().and_then(|date| target.set_modified(date));
      if self.local {
        target.sync_all()?;
      }
      drop(target);
      if sent.1 != mark.size {
        return Err(moving());
      }
      if digest(Beating(self, File::open(&to)?))? != sent {
        return Err(different());
      }
    }
    match fs::metadata(&from) {
      Ok(data) if Mark::of(&data) == mark => Ok(mark),
      Ok(_) => Err(moving()),
      Err(error) => {
        if gone(&error) {
          // Immich erased or renamed it in the meantime, and could not see the file being written.
          let _ = fs::remove_file(&to);
        }
        Err(error)
      }
    }
  }

  /// Removes a file from the cache, if its remote copy is still right. Someone who is reading it reads to the end.
  fn release(&self, name: &str, mark: Mark) -> io::Result<()> {
    let (here, there) = (self.media.join(name), self.far.join(name));
    store::check(&self.store)?;
    let data = match fs::metadata(&there) {
      Err(error) if gone(&error) => return Err(different()),
      other => other?,
    };
    if data.len() != mark.size || files::edges(&here, mark.size)? != files::edges(&there, mark.size)? {
      return Err(different());
    }
    // As long as this is open, nobody can start writing in it; if someone already is, this fails.
    let file = File::options().access_mode(DELETE.0 | FILE_READ_ATTRIBUTES.0).share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0).open(&here)?;
    if Mark::of(&file.metadata()?) != mark {
      return Err(moving());
    }
    erase(&file)
  }

  /// Brings a file back. One that is already here is the right one.
  fn bring(&self, name: &str, buffer: &mut [u8]) -> io::Result<()> {
    let (from, to) = (self.far.join(name), self.media.join(name));
    if to.try_exists()? {
      return Ok(());
    }
    store::check(&self.store)?;
    let mut source = match File::open(&from) {
      // Neither here nor there. Immich may have erased it: the host asks the database in the end (`store_returned`).
      Err(error) if gone(&error) => return Ok(()),
      other => other?,
    };
    let data = source.metadata()?;
    if free_space(&self.media)? < data.len() + self.floor {
      return Err(full());
    }
    fs::create_dir_all(to.parent().unwrap_or(&self.media))?;
    let partial = PathBuf::from(format!("{}.partiel", to.display()));
    let fill = || -> io::Result<()> {
      let mut target = File::create(&partial)?;
      let brought = self.pour(&mut source, &mut target, buffer)?;
      let _ = data.modified().and_then(|date| target.set_modified(date));
      target.sync_all()?;
      drop(target);
      if brought.1 != data.len() || digest(Beating(self, File::open(&partial)?))? != brought {
        return Err(different());
      }
      // Unlike a change of name, this never replaces a file that has just arrived.
      match fs::hard_link(&partial, &to) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        other => other,
      }
    };
    let result = { fill }();
    let _ = files::patiently(|| fs::remove_file(&partial));
    result?;
    // Erased by Immich while it was coming back.
    if matches!(from.try_exists(), Ok(false)) && store::check(&self.store).is_ok() {
      let _ = fs::remove_file(&to);
    }
    Ok(())
  }

  fn pour(&self, source: &mut File, target: &mut File, buffer: &mut [u8]) -> io::Result<(String, u64)> {
    let (mut hash, mut size) = (Sha256::new()?, 0);
    loop {
      let count = source.read(buffer)?;
      if count == 0 {
        return Ok((hash.finish()?, size));
      }
      hash.update(&buffer[..count])?;
      target.write_all(&buffer[..count])?;
      size += count as u64;
      self.alive();
    }
  }

  fn room(&self, size: u64) -> io::Result<()> {
    if free_space(&self.far)? < size + (SPARE >> 3) {
      return Err(io::Error::new(io::ErrorKind::StorageFull, say!("plus de place dans {}", "no space left in {}", self.far.display())));
    }
    if !self.local && tightest(&self.data).is_some_and(|disk| (disk.free_mb << 20) < size + SPARE) {
      return Err(full());
    }
    Ok(())
  }
}

fn full() -> io::Error {
  io::Error::new(io::ErrorKind::StorageFull, pick("un disque de cette machine est presque plein", "a drive of this computer is almost full"))
}

/// Gives a sign of life at each read.
struct Beating<'a, R>(&'a Place, R);

impl<R: Read> Read for Beating<'_, R> {
  fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
    self.0.alive();
    self.1.read(buffer)
  }
}

/// An error while someone is writing in this file.
fn unused(path: &Path) -> io::Result<()> {
  match File::options().read(true).share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0).open(path) {
    Err(error) if error.raw_os_error() == Some(32) => Err(moving()),
    other => other.map(drop),
  }
}

/// Erases an open file. Its name disappears at once, even if others are still reading it.
fn erase(file: &File) -> io::Result<()> {
  let handle = HANDLE(file.as_raw_handle());
  let modern = FILE_DISPOSITION_INFO_EX { Flags: FILE_DISPOSITION_INFO_EX_FLAGS(FILE_DISPOSITION_FLAG_DELETE.0 | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0) };
  let plain = FILE_DISPOSITION_INFO { DeleteFile: true };
  // SAFETY: both structures outlive the call and are passed with their size.
  unsafe {
    SetFileInformationByHandle(handle, FileDispositionInfoEx, (&raw const modern).cast(), size_of_val(&modern) as u32)
      .or_else(|_| SetFileInformationByHandle(handle, FileDispositionInfo, (&raw const plain).cast(), size_of_val(&plain) as u32))?;
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::files::tests::Folder;

  const PHOTO: &str = "upload/camille/ab/cd/été.rw2";
  const VIDEO: &str = "encoded-video/camille/ab/cd/vidéo.mp4";
  const PREVIEW: &str = "thumbs/camille/ab/cd/id_preview.jpeg";
  const SMALL: &str = "thumbs/camille/ab/cd/id_thumbnail.webp";

  struct Bench {
    layout: Layout,
    settings: Settings,
    cloud: PathBuf,
    folder: Folder,
  }

  impl Bench {
    fn new(name: &str) -> Self {
      let folder = Folder::new(&format!("mover-{name}"));
      let root = &folder.0;
      let layout = Layout { root: root.join("program"), data: root.join("données"), version: "4.0.1.1".into() };
      layout.create_dirs().unwrap();
      let cloud = root.join("cloud");
      fs::create_dir(&cloud).unwrap();
      let mut settings = Settings::default();
      // The computer running the test may have an almost full drive.
      settings.limits.min_disk_mb = 0;
      (settings.store.settle_seconds, settings.store.keep_minutes, settings.store.cache_mb) = (0, 0, 0);
      settings.store = store::choose(&layout, &settings, &cloud, false).unwrap();
      let bench = Self { layout, settings, cloud, folder };
      for name in [PHOTO, VIDEO, PREVIEW, SMALL] {
        bench.write(name, &format!("content of {name}"));
      }
      bench
    }

    fn here(&self, name: &str) -> PathBuf {
      self.layout.dir(MEDIA).join(name)
    }

    fn there(&self, name: &str) -> PathBuf {
      self.cloud.join(name)
    }

    fn write(&self, name: &str, content: &str) {
      let path = self.here(name);
      fs::create_dir_all(path.parent().unwrap()).unwrap();
      fs::write(path, content).unwrap();
    }

    fn mover(&self) -> (Mover, Sender<Fact>) {
      let (news, facts) = channel();
      (Mover::new(&self.layout, self.settings.clone(), news.clone(), facts, Box::new(|_| {})).unwrap(), news)
    }

    /// Works as the process does until nothing moves any more, and returns the last report. `uploads`: what the host answers.
    fn run(&self, uploads: &[&str], idle: bool) -> Report {
      self.run_while(uploads, idle, |_| {})
    }

    fn run_while(&self, uploads: &[&str], idle: bool, mut action: impl FnMut(usize)) -> Report {
      let (mut mover, news) = self.mover();
      let media = slashed(&self.layout.dir(MEDIA));
      news.send(Fact::Host(Word { uploads: None, idle: Some(idle) })).unwrap();
      let (mut calm, mut round) = (0, 0);
      while calm < 5 {
        mover.next_weighing = 0;
        if mover.turn(now()).unwrap() {
          break;
        }
        action(round);
        round += 1;
        if mover.report.ask {
          let uploads = uploads.iter().map(|name| format!("{media}/{name}")).collect();
          news.send(Fact::Host(Word { uploads: Some(uploads), idle: None })).unwrap();
        }
        calm = if mover.busy == 0 { calm + 1 } else { 0 };
        while let Ok(fact) = mover.facts.recv_timeout(Duration::from_millis(30)) {
          mover.learn(fact);
        }
        assert!(round < 500, "{:?}", mover.report);
      }
      let sum: u64 = mover.files.values().map(|entry| entry.mark.size).sum();
      assert_eq!(sum, mover.cache_bytes, "the size of the cache is counted right");
      mover.report
    }
  }

  fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
  }

  #[test]
  fn finished_files_go_there_and_only_then_leave_the_cache() {
    let bench = Bench::new("sent");
    // Immich is at work: everything is sent, nothing leaves.
    let report = bench.run(&[], false);
    assert_eq!((report.waiting, report.error), (0, None));
    for name in [PHOTO, VIDEO, PREVIEW] {
      assert_eq!(text(&bench.there(name)), format!("content of {name}"));
      assert!(bench.here(name).exists(), "{name}");
    }
    assert!(!bench.there(SMALL).exists());
    // Left by a copy the user gave up: what leaves without it must not pass for copied if it is chosen again.
    let list = bench.layout.dir("config").join("copie.liste");
    fs::write(&list, "1 W:\\copie\n").unwrap();
    let report = bench.run(&[], true);
    assert!(report.cache_bytes == 0 && !list.exists());
    assert!([PHOTO, VIDEO, PREVIEW].iter().all(|name| !bench.here(name).exists() && bench.there(name).exists()));
    assert!(bench.here(SMALL).exists(), "small thumbnails stay");
  }

  #[test]
  fn the_oldest_leave_first_and_previews_last() {
    let mut bench = Bench::new("order");
    bench.settings.store.cache_mb = 1;
    let big = "x".repeat(700 << 10);
    bench.write(PREVIEW, &big);
    std::thread::sleep(Duration::from_millis(20));
    bench.write(PHOTO, &big);
    bench.write("upload/camille/ab/cd/été.rw2.xmp", "notes");
    bench.run(&[], true);
    assert!(!bench.here(PHOTO).exists() && bench.here(PREVIEW).exists());
    assert!(bench.here("upload/camille/ab/cd/été.rw2.xmp").exists(), "Immich writes in the notes: they stay");
    assert!(bench.there("upload/camille/ab/cd/été.rw2.xmp").exists());
  }

  #[test]
  fn an_upload_under_way_is_neither_sent_nor_removed() {
    let bench = Bench::new("upload");
    let report = bench.run(&[&PHOTO.to_uppercase()], true);
    assert!(bench.here(PHOTO).exists() && !bench.there(PHOTO).exists() && report.error.is_none());
    assert!(bench.there(VIDEO).exists(), "the others do not wait for it");
    // It ends: the database no longer knows it.
    bench.write(PHOTO, "complete photo");
    bench.run(&[], true);
    assert_eq!((text(&bench.there(PHOTO)).as_str(), bench.here(PHOTO).exists()), ("complete photo", false));
  }

  #[test]
  fn a_file_being_written_waits() {
    let bench = Bench::new("writing");
    let mut writer = File::options().append(true).open(bench.here(VIDEO)).unwrap();
    let report = bench.run_while(&[], true, |round| {
      if round == 3 {
        writer.write_all(b", and its end").unwrap();
      }
      std::thread::sleep(Duration::from_millis(5));
    });
    assert!(!bench.there(VIDEO).exists() && report.error.is_none(), "{report:?}");
    drop(writer);
    bench.run(&[], true);
    assert!(text(&bench.there(VIDEO)).ends_with(", and its end") && !bench.here(VIDEO).exists());
  }

  #[test]
  fn a_changed_file_is_sent_again() {
    let bench = Bench::new("changed");
    bench.run(&[], false);
    bench.write(VIDEO, "converted again, otherwise");
    bench.run(&[], false);
    assert_eq!(text(&bench.there(VIDEO)), "converted again, otherwise");
  }

  #[test]
  fn what_was_damaged_there_is_sent_again_before_leaving() {
    let bench = Bench::new("damaged");
    bench.run(&[], false);
    fs::write(bench.there(VIDEO), "x".repeat(text(&bench.here(VIDEO)).len())).unwrap();
    fs::remove_file(bench.there(PHOTO)).unwrap();
    bench.run(&[], true);
    for name in [PHOTO, VIDEO] {
      assert_eq!(text(&bench.there(name)), format!("content of {name}"));
      assert!(!bench.here(name).exists());
    }
  }

  #[test]
  fn nothing_leaves_while_the_cloud_is_away() {
    let bench = Bench::new("away");
    bench.run(&[], false);
    let late = "library/camille/2026/new.jpg";
    bench.write(late, "new");
    let aside = bench.folder.0.join("unplugged");
    fs::rename(&bench.cloud, &aside).unwrap();
    let (mut mover, _news) = bench.mover();
    (mover.uploads_at, mover.idle) = (i64::MAX, true);
    let rounds = |mover: &mut Mover, count: usize| {
      for _ in 0..count {
        (mover.next_weighing, mover.next_probe) = (0, if mover.away { 0 } else { mover.next_probe });
        mover.turn(now()).unwrap();
        while let Ok(fact) = mover.facts.recv_timeout(Duration::from_millis(30)) {
          mover.learn(fact);
        }
      }
    };
    rounds(&mut mover, 10);
    assert!(mover.report.away && mover.report.error.as_ref().is_some_and(|error| error.contains("introuvable")), "{:?}", mover.report);
    assert!(!bench.cloud.exists(), "an unplugged cloud is not created again on the drive");
    assert!(bench.here(PHOTO).exists() && bench.here(late).exists());
    // Another drive under the same letter: nothing is written there.
    fs::create_dir(&bench.cloud).unwrap();
    rounds(&mut mover, 10);
    assert!(mover.report.away && fs::read_dir(&bench.cloud).unwrap().next().is_none() && bench.here(PHOTO).exists());
    // Back at last.
    fs::remove_dir(&bench.cloud).unwrap();
    fs::rename(&aside, &bench.cloud).unwrap();
    rounds(&mut mover, 20);
    assert!(!mover.report.away && mover.report.error.is_none(), "{:?}", mover.report);
    assert!(!bench.here(PHOTO).exists() && !bench.here(late).exists() && text(&bench.there(late)) == "new");
  }

  #[test]
  fn what_is_not_in_the_copy_yet_stays() {
    let mut bench = Bench::new("copy");
    let copy = bench.folder.0.join("copy");
    bench.settings.copy.folder = Some(copy.clone());
    let report = bench.run(&[], true);
    assert_eq!(report.held, 1);
    assert!(bench.here(PHOTO).exists() && !bench.here(VIDEO).exists(), "a conversion can be made again");
    let mark = Mark::of(&fs::metadata(bench.here(PHOTO)).unwrap());
    fs::write(bench.layout.dir("config").join("copie.liste"), format!("1 {}\n{}", copy.display(), mark.line(PHOTO))).unwrap();
    assert_eq!(bench.run(&[], true).held, 0);
    assert!(!bench.here(PHOTO).exists());
  }

  #[test]
  fn someone_reading_a_file_reads_it_to_the_end() {
    let bench = Bench::new("reading");
    let mut reader = File::open(bench.here(PHOTO)).unwrap();
    bench.run(&[], true);
    assert!(!bench.here(PHOTO).exists());
    let mut content = String::new();
    reader.read_to_string(&mut content).unwrap();
    assert_eq!(content, format!("content of {PHOTO}"));
  }

  #[test]
  fn a_file_no_longer_here_does_not_erase_the_one_there() {
    let bench = Bench::new("erased");
    bench.run(&[], false);
    fs::remove_file(bench.here(PHOTO)).unwrap();
    let place = bench.mover().0.place;
    assert!(gone(&place.send(PHOTO, &mut [0; 16]).unwrap_err()));
    assert!(gone(&place.release(PHOTO, Mark::NEVER).unwrap_err()) || bench.there(PHOTO).exists());
    assert!(bench.there(PHOTO).exists(), "it may be the only one");
  }

  #[test]
  fn everything_comes_back_on_request_and_is_kept_there() {
    let mut bench = Bench::new("back");
    bench.run(&[], true);
    assert!(!bench.here(PHOTO).exists());
    let list = [PHOTO, VIDEO, PREVIEW, SMALL, "upload/camille/ab/cd/erased.jpg", "profile/outside.jpg"].map(|name| format!("{name}\n"));
    fs::write(wanted(&bench.layout), list.concat()).unwrap();
    bench.settings.store.returning = true;
    let report = bench.run(&[], true);
    assert!(report.returned && report.left == 0 && !wanted(&bench.layout).exists(), "{report:?}");
    for name in [PHOTO, VIDEO, PREVIEW] {
      assert_eq!(text(&bench.here(name)), format!("content of {name}"));
      assert!(bench.there(name).exists());
    }
    assert_eq!(fs::read_dir(bench.here(PHOTO).parent().unwrap()).unwrap().count(), 1, "no temporary file stays");
  }

  #[test]
  fn a_list_written_for_the_next_process_stays() {
    let bench = Bench::new("next-list");
    let (mut mover, _news) = bench.mover();
    fs::write(wanted(&bench.layout), format!("{PHOTO}\n")).unwrap();
    mover.turn(now()).unwrap();
    assert!(wanted(&bench.layout).exists(), "otherwise everything would pass for back");
  }

  #[test]
  fn what_was_already_there_is_compared_and_not_sent_again() {
    let bench = Bench::new("adopted");
    bench.run(&[], false);
    let old = SystemTime::now() - Duration::from_secs(86_400);
    File::options().write(true).open(bench.there(PHOTO)).unwrap().set_modified(old).unwrap();
    fs::remove_file(safe_list(&bench.layout)).unwrap();
    bench.run(&[], true);
    assert_eq!(fs::metadata(bench.there(PHOTO)).unwrap().modified().unwrap(), old, "it was not written again");
    assert!(!bench.here(PHOTO).exists());
  }

  #[test]
  fn windows_tells_what_changes() {
    let bench = Bench::new("watch");
    let (news, facts) = channel();
    watch(&bench.layout.dir(MEDIA), news).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let late = "library/camille/été 2026/neuve.jpg";
    bench.write(late, "neuve");
    bench.write(SMALL, "no longer the same");
    let names: Vec<String> = std::iter::from_fn(|| facts.recv_timeout(Duration::from_millis(500)).ok())
      .filter_map(|fact| if let Fact::Changed(name) = fact { Some(name) } else { None })
      .collect();
    assert!(!names.is_empty() && names.iter().all(|name| name == late), "{names:?}");
  }
}
