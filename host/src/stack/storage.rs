//! Remote storage: starts the process that sends the files (`mover.rs`), answers its questions, and follows what it says.

use super::{Order, Stack, lock};
use crate::job::Job;
use crate::json::write_line;
use crate::language::pick;
use crate::layout::slashed;
use crate::mover::{self, Report, Word};
use crate::process::{Launch, Process, environment};
use crate::settings::{Settings, Store};
use crate::status::{Phase, Status, StoreState};
use crate::store::{self, Kind, MEDIA};
use crate::{json, logs, machine};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Delay before starting again a process that stopped by itself.
const AGAIN: Duration = Duration::from_secs(60);
/// At sign-in, a cloud takes a while to appear: the user is told only after this delay.
const ABSENT: Duration = Duration::from_secs(600);
/// Delay between two copies asked for by a cache that waits for them.
const COPY_EVERY: Duration = Duration::from_secs(3600);

/// Missing files named in the log.
const NAMED: usize = 200;

/// What the process depends on: it starts again when one of them changes.
type Terms = (Store, Option<PathBuf>, u64);

fn terms(settings: &Settings) -> Terms {
  (settings.store.clone(), settings.copy.folder.clone(), settings.limits.min_disk_mb)
}

/// Process under way. Its end takes the files it was sending with it: they will be sent again.
pub(super) struct Moving {
  launch: u64,
  process: Process,
  input: File,
  job: Job,
  terms: Terms,
  idle: bool,
}

/// What the supervisor remembers between two processes.
#[derive(Default)]
pub(super) struct Storage {
  moving: Option<Moving>,
  next: Option<Instant>,
  absent: Option<Instant>,
  /// The user knows that the storage is absent.
  told: bool,
  copied: Option<Instant>,
  /// The return ends even if files are nowhere: the user knows it.
  partial: bool,
}

/// Written after a restore or a reinstallation: the notes of the photos, which Immich reads here, must come back.
fn adopted(layout: &crate::layout::Layout) -> PathBuf {
  layout.dir("config").join("store.adopted")
}

/// Asks for the notes of the photos at the next start of the process.
pub fn call_back_notes(layout: &crate::layout::Layout) -> io::Result<()> {
  fs::write(adopted(layout), "")
}

impl StoreState {
  pub fn of(settings: &Settings) -> Self {
    Self { folder: settings.store.folder.clone(), returning: settings.store.returning, ..Self::default() }
  }

  fn hear(&mut self, report: &Report) {
    let Self { folder, returning, lost, .. } = self;
    let Report { waiting, waiting_bytes, cache_bytes, held, left, away, error, .. } = report.clone();
    *self = Self { folder: folder.take(), returning: *returning, lost: *lost, waiting, waiting_bytes, cache_bytes, held, left, away, error };
  }
}

impl Stack {
  /// Starts the process when it is needed, and tells it whether Immich has anything left to do.
  pub(super) fn plan_store(&mut self) {
    let (settings, status) = (self.shared.settings(), self.shared.status());
    let changed = self.storage.moving.as_ref().is_some_and(|moving| moving.terms != terms(&settings));
    if changed {
      self.stop_moving();
    }
    if settings.store.folder.is_none() || status.phase != Phase::Running || self.trial.is_some() {
      return;
    }
    self.watch_absence(&status);
    let waited = self.storage.copied.is_none_or(|last| last.elapsed() > COPY_EVERY);
    if status.store.held > 0 && waited && self.copying.is_none() {
      self.storage.copied = Some(Instant::now());
      self.start_copy(false);
    }
    let idle = is_idle(&status);
    if let Some(moving) = &mut self.storage.moving {
      if moving.idle != idle {
        moving.idle = idle;
        tell(moving, &Word { idle: Some(idle), ..Word::default() });
      }
      return;
    }
    if self.storage.next.is_some_and(|next| Instant::now() < next) {
      return;
    }
    self.storage.next = Some(Instant::now() + AGAIN);
    match self.launch_moving(&settings) {
      Ok(mut moving) => {
        tell(&mut moving, &Word { idle: Some(idle), ..Word::default() });
        moving.idle = idle;
        self.storage.moving = Some(moving);
      }
      Err(error) => self.moving_failed(&error.to_string()),
    }
  }

  fn watch_absence(&mut self, status: &Status) {
    if !status.store.away {
      if std::mem::take(&mut self.storage.told) {
        self.shared.tell(true, pick("Le stockage distant est de retour.", "The remote storage is back."));
      }
      self.storage.absent = None;
      return;
    }
    let since = *self.storage.absent.get_or_insert_with(Instant::now);
    if !self.storage.told && since.elapsed() > ABSENT {
      self.storage.told = true;
      let error = status.store.error.clone().unwrap_or_default();
      self.shared.tell(false, &say!(
        "Stockage distant absent : {error}. Les nouvelles photos attendent sur ce PC.",
        "Remote storage missing: {error}. New photos wait on this computer.",
      ));
    }
  }

  fn launch_moving(&mut self, settings: &Settings) -> io::Result<Moving> {
    if adopted(&self.layout).exists() {
      self.list_files(store::is_sidecar)?;
      fs::remove_file(adopted(&self.layout))?;
    }
    self.launches += 1;
    let launch = self.launches;
    let job = Job::new()?;
    let (process, streams) = Launch {
      program: std::env::current_exe()?,
      args: vec![mover::COMMAND.into(), "--root".into(), self.layout.root.clone().into(), "--data".into(), self.layout.data.clone().into()],
      folder: &self.layout.data,
      env: environment(&self.layout.dir("tmp"), &[]),
      jobs: &[&job],
      low_priority: true,
    }
    .spawn()?;
    let shared = self.shared.clone();
    std::thread::Builder::new().name("storage".into()).stack_size(256 << 10).spawn(move || {
      let mut said = String::new();
      logs::each_line(streams.output, |line| match serde_json::from_str::<Report>(line) {
        Ok(report) => {
          shared.update(|status| status.store.hear(&report));
          if report.ask {
            shared.send(Order::StoreAsks(launch));
          }
          if report.returned {
            shared.send(Order::StoreReturned(launch));
          }
        }
        Err(_) => said = line.to_owned(),
      });
      shared.send(Order::StoreEnded(launch, said));
    })?;
    self.shared.log.note(pick("stockage distant : envoi des fichiers en marche", "remote storage: sending files"));
    Ok(Moving { launch, process, input: streams.input, job, terms: terms(settings), idle: false })
  }

  fn moving_failed(&mut self, error: &str) {
    self.shared.log.note(&say!("stockage distant : {error}", "remote storage: {error}"));
    self.shared.update(|status| status.store.error = Some(error.to_owned()));
  }

  /// It asks which files Immich is still receiving.
  pub(super) fn store_asks(&mut self, launch: u64) {
    if self.storage.moving.as_ref().is_none_or(|moving| moving.launch != launch) {
      return;
    }
    let uploads = self.with_base(|postgres| postgres.uploads());
    match uploads {
      Ok(uploads) => {
        if let Some(moving) = &mut self.storage.moving {
          tell(moving, &Word { uploads: Some(uploads), ..Word::default() });
        }
      }
      // It will ask again with its next report.
      Err(error) => self.shared.log.note(&say!("stockage distant, envois en cours : {error}", "remote storage, uploads under way: {error}")),
    }
  }

  pub(super) fn store_ended(&mut self, launch: u64, said: &str) {
    // Stopped by us: its last words no longer matter.
    let Some(moving) = self.storage.moving.take_if(|moving| moving.launch == launch) else { return };
    let code = moving.process.wait(Duration::from_secs(1)).unwrap_or_default();
    self.moving_failed(&say!("le programme d'envoi s'est arrêté (code {code}) {said}", "the sending program stopped (code {code}) {said}"));
  }

  pub(super) fn stop_moving(&mut self) {
    let Some(moving) = self.storage.moving.take() else { return };
    self.storage.next = None;
    moving.job.terminate();
    // A stuck drive can hold its last call: the host does not wait for it.
    moving.process.wait(Duration::from_secs(5));
  }

  // ----- Giving up the remote storage -----

  /// Everything comes back to this computer. Immich keeps running meanwhile.
  pub(super) fn bring_back(&mut self, partial: bool) {
    self.storage.partial = partial;
    // The present process would take the list for its own, and erase it once done.
    self.stop_moving();
    let result = self.room_for_all().and_then(|()| self.list_files(|_| true)).and_then(|()| {
      self.shared.change_settings(|settings| {
        settings.store.returning = true;
        Ok(())
      })
      .map_err(io::Error::other)
    });
    if let Err(error) = result {
      self.shared.tell(false, &say!("Retour des fichiers impossible : {error}", "The files cannot come back: {error}"));
    }
  }

  /// An estimate: the database only knows the size of the originals.
  fn room_for_all(&self) -> io::Result<()> {
    let total = self.with_base(|postgres| postgres.library_size())?;
    let needed = total.saturating_sub(self.shared.status().store.cache_bytes) + (self.shared.settings().limits.min_disk_mb << 20);
    let free = machine::free_space(&self.layout.data)?;
    if free < needed {
      return Err(io::Error::other(say!(
        "il faut environ {} libres sur le disque des données, il en reste {}",
        "about {} of free space are needed on the data drive, {} are left",
        logs::gigabytes(needed >> 20),
        logs::gigabytes(free >> 20),
      )));
    }
    Ok(())
  }

  /// Writes the list of the files the process must bring back.
  fn list_files(&self, wanted: impl Fn(&str) -> bool) -> io::Result<()> {
    let media = slashed(&self.layout.dir(MEDIA));
    let mut list = String::new();
    self.with_base(|postgres| postgres.each_file(&mut |_, path| {
      if let Some(name) = store::inside(path, &media).filter(|name| store::kind(name).is_some() && wanted(name)) {
        list += name;
        list.push('\n');
      }
    }))?;
    json::replace(&mover::wanted(&self.layout), list.as_bytes())
  }

  /// Photos and videos that Immich knows and that are not on this computer.
  fn lost(&self) -> io::Result<Vec<String>> {
    let media = self.layout.dir(MEDIA);
    let start = slashed(&media);
    let mut lost = Vec::new();
    self.with_base(|postgres| postgres.each_file(&mut |_, path| {
      let original = store::inside(path, &start).filter(|name| store::kind(name) == Some(Kind::Original));
      lost.extend(original.filter(|name| !media.join(name).exists()).map(str::to_owned));
    }))?;
    Ok(lost)
  }

  /// Everything found there is here. If nothing is missing, the chosen folder is no longer used. What it holds stays there.
  pub(super) fn store_returned(&mut self, launch: u64) {
    if self.storage.moving.as_ref().is_none_or(|moving| moving.launch != launch) {
      return;
    }
    let folder = self.shared.settings().store.folder.unwrap_or_default();
    self.stop_moving();
    // A file erased in the cloud looks like a file erased in Immich: only the database tells them apart.
    let lost = match self.lost() {
      Ok(lost) => lost,
      Err(error) => {
        self.storage.next = Some(Instant::now() + AGAIN);
        return self.moving_failed(&error.to_string());
      }
    };
    for name in lost.iter().take(NAMED) {
      self.shared.log.note(&say!("stockage distant : {name} est introuvable", "remote storage: {name} cannot be found"));
    }
    if let Some(name) = lost.first().filter(|_| !self.storage.partial) {
      if let Err(error) = self.shared.keep_store() {
        return self.moving_failed(&error);
      }
      let count = lost.len();
      self.shared.update(|status| status.store.lost = count as u64);
      self.shared.tell(false, &say!(
        "Retour incomplet. Introuvables dans {} : {count}, dont {name}. Le stockage distant reste en service. Regardez dans la corbeille du cloud, puis recommencez.",
        "Return incomplete. Not found in {}: {count}, including {name}. The remote storage stays in use. Look in the trash of the cloud, then try again.",
        folder.display(),
      ));
      return;
    }
    let all = lost.is_empty();
    match self.shared.change_settings(|settings| {
      settings.store = Store { folder: None, id: String::new(), returning: false, ..settings.store.clone() };
      Ok(())
    }) {
      Ok(()) => {
        let _ = fs::remove_file(mover::safe_list(&self.layout));
        self.shared.tell(all, &if all {
          say!(
            "Tous les fichiers sont revenus sur ce PC. Ceux de {} y sont encore : vous pouvez les supprimer.",
            "All the files are back on this computer. Those in {} are still there: you can delete them.",
            folder.display(),
          )
        } else {
          say!(
            "Les fichiers sont revenus sur ce PC. Introuvables : {}, leurs noms sont dans le journal. Ceux de {} y sont encore.",
            "The files are back on this computer. Not found: {}, their names are in the log. Those in {} are still there.",
            lost.len(),
            folder.display(),
          )
        });
        // Immich still has the old folder in its settings.
        self.stop(super::PATIENCE);
        self.start();
      }
      Err(error) => self.moving_failed(&error),
    }
  }

  /// Whether a file of Immich is somewhere, here or in the remote storage.
  pub(super) fn finder(&self) -> impl Fn(&str) -> bool + use<> {
    let (media, folder) = (slashed(&self.layout.dir(MEDIA)), self.shared.settings().store.folder);
    move |path| {
      let far = folder.as_ref().zip(store::inside(path, &media)).map(|(folder, name)| folder.join(name));
      Path::new(path).exists() || far.is_some_and(|far| far.exists())
    }
  }
}

fn tell(moving: &mut Moving, word: &Word) {
  let _ = write_line(&moving.input, &serde_json::json!(word));
}

/// True when every queue of Immich is empty. Before its first count, nothing says so.
pub(super) fn is_idle(status: &Status) -> bool {
  let count = |name: &str| status.queues.get(name).and_then(serde_json::Value::as_u64);
  count("active") == Some(0) && count("waiting") == Some(0)
}

impl super::Shared {
  /// Chooses the folder of the remote storage. Returns the folder kept, or the one that already holds a library when the user
  /// must say whether it is theirs.
  pub fn set_store(&self, folder: &Path, adopt: bool) -> Result<Result<PathBuf, PathBuf>, String> {
    let settings = self.settings();
    if settings.store.folder.as_deref().is_some_and(|current| !crate::files::overlap(current, folder)) {
      return Err(pick(
        "Un stockage distant est déjà en service : faites d'abord revenir ses fichiers.",
        "A remote storage is already in use: bring its files back first.",
      ).into());
    }
    let chosen = match store::choose(&self.layout, &settings, folder, adopt) {
      Ok(chosen) => chosen,
      Err(store::Refusal::Occupied(folder)) => return Ok(Err(folder)),
      Err(store::Refusal::Other(text)) => return Err(text),
    };
    if adopt {
      call_back_notes(&self.layout).map_err(|error| error.to_string())?;
    }
    let kept = chosen.folder.clone().unwrap_or_default();
    self.change_settings(|settings| {
      settings.store = chosen;
      Ok(())
    })?;
    self.restart_if_running();
    Ok(Ok(kept))
  }

  /// Stops using the remote storage. `force`: without bringing its files back, when it is lost for good. `partial`: even
  /// if some of them cannot be found.
  pub fn leave_store(&self, force: bool, partial: bool) -> Result<(), String> {
    if self.settings().store.folder.is_none() {
      return Ok(());
    }
    if !force {
      if lock(&self.status).phase != Phase::Running {
        return Err(pick("Immich doit être en marche.", "Immich must be running.").into());
      }
      self.send(Order::BringBack(partial));
      return Ok(());
    }
    self.change_settings(|settings| {
      settings.store = Store { folder: None, id: String::new(), returning: false, ..settings.store.clone() };
      Ok(())
    })?;
    for file in [mover::safe_list(&self.layout), mover::wanted(&self.layout)] {
      let _ = fs::remove_file(file);
    }
    self.restart_if_running();
    Ok(())
  }

  /// The files stay in the remote storage after all.
  pub fn keep_store(&self) -> Result<(), String> {
    self.change_settings(|settings| {
      settings.store.returning = false;
      Ok(())
    })?;
    let _ = fs::remove_file(mover::wanted(&self.layout));
    Ok(())
  }

  /// Immich reads the place of its files when it starts.
  fn restart_if_running(&self) {
    if matches!(lock(&self.status).phase, Phase::Running | Phase::Maintenance | Phase::Starting) {
      self.send(Order::Restart);
    }
  }
}
