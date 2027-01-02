//! Work given to another process: copy to a chosen folder, search for a new version.

use super::{Order, Stack, lock};
use crate::copies::{self, Report, Scope, State};
use crate::job::Job;
use crate::language::pick;
use crate::layout::slashed;
use crate::process::{Launch, Process, environment};
use crate::status::{CopyState, Phase};
use crate::store::{self, Kind, MEDIA};
use crate::{backup, json, logs, panel, product};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A cloud can keep a large file for a long time before asking for the rest. Beyond this, it no longer answers.
const SILENCE: Duration = Duration::from_secs(2 * 3600);
/// Delay between two searches for a new version, in minutes.
const SEARCH_EVERY: i64 = 1440;
/// After a failed search, for example without a network.
const SEARCH_AGAIN: Duration = Duration::from_secs(6 * 3600);
const SEARCH_PATIENCE: Duration = Duration::from_secs(90);

/// Copy under way. Its end takes its process with it.
pub(super) struct Copying {
  launch: u64,
  process: Process,
  job: Job,
  folder: PathBuf,
  complete: bool,
  scope: Scope,
  /// What was copied just before, when this one only takes up what was missing.
  earlier: Option<Report>,
  heard: Arc<Mutex<Instant>>,
}

/// Last search for a new version, kept in `config\recherche.json`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Search {
  checked: Option<String>,
  /// Last version found, already announced to the user.
  found: Option<String>,
}

impl Search {
  fn file(layout: &crate::layout::Layout) -> PathBuf {
    layout.dir("config").join("recherche.json")
  }

  fn load(layout: &crate::layout::Layout) -> Self {
    json::load(&Self::file(layout)).ok().flatten().unwrap_or_default()
  }
}

/// Last successful copy to the chosen folder. One to another folder says nothing about this one.
pub(super) fn last_copy(layout: &crate::layout::Layout, chosen: Option<&Path>) -> CopyState {
  let State { folder, finished, files, bytes, .. } = State::load(layout);
  if chosen != Some(&folder) {
    return CopyState::default();
  }
  CopyState { last: finished, files, bytes, ..Default::default() }
}

/// More recent version already found.
pub(super) fn known_version(layout: &crate::layout::Layout) -> Option<String> {
  Search::load(layout).found.filter(|found| super::upkeep::newer(found, &layout.version))
}

impl Stack {
  // ----- Copy -----

  /// Starts the daily copy at the time of the backups, once the one of the day is done.
  pub(super) fn plan_copy(&mut self) {
    let settings = self.shared.settings();
    let status = self.shared.status();
    let daily = settings.copy_goal().is_some_and(|(_, only_backups)| only_backups || settings.copy.daily);
    if !daily || !self.settled(&status) || status.backup.running || self.awaits_backups() || self.owes_backup(&status) {
      return;
    }
    // After a failure, the next try waits for the next day or for a request from the user.
    let due = |last: Option<&str>| backup::due(&logs::timestamp(), &settings.backup.time, last);
    let due = self.copy_again || due(status.copy.last.as_deref()) && due(self.last_copy.as_deref());
    if self.copying.is_none() && due {
      self.start_copy(false);
    }
  }

  /// After a change of settings: another folder starts from zero, and no copy goes on to the old one.
  pub(super) fn follow_folders(&mut self) {
    self.follow_backups();
    let chosen = self.shared.settings().copy_goal().map(|(folder, _)| folder);
    if self.copying.as_ref().is_some_and(|copying| chosen.as_ref() != Some(&copying.folder)) {
      self.stop_copy();
    }
    if self.copying.is_none() && self.copied_to != chosen {
      self.last_copy = None;
      let known = last_copy(&self.layout, chosen.as_deref());
      self.shared.update(|status| status.copy = known);
    }
    self.copied_to = chosen;
  }

  /// `complete`: reads the whole copy folder again, which an ordinary copy does only once a week.
  pub(super) fn start_copy(&mut self, complete: bool) {
    if self.copying.is_some() {
      return;
    }
    let settings = self.shared.settings();
    let Some((folder, only_backups)) = settings.copy_goal() else {
      self.shared.tell(false, pick("Choisissez d'abord le dossier de la copie.", "Choose the copy folder first."));
      return;
    };
    let scope = if only_backups { Scope::Backups } else if settings.store.folder.is_some() { Scope::Everywhere } else { Scope::Here };
    if scope == Scope::Everywhere && self.running.is_none() {
      // The list of the originals comes from the database.
      self.shared.tell(false, pick("Immich doit être en marche.", "Immich must be running."));
      return;
    }
    (self.last_copy, self.copy_again) = (Some(logs::timestamp()), false);
    let complete = complete || State::load(&self.layout).stale(&folder, &logs::timestamp());
    match self.launch_copy(folder, complete, scope, None) {
      Ok(copying) => {
        self.copying = Some(copying);
        self.shared.log.note(pick("copie commencée", "copy started"));
        self.shared.update(|status| {
          status.copy = CopyState { running: true, last: status.copy.last.take(), ..Default::default() };
        });
      }
      Err(error) => self.copy_failed(&error.to_string()),
    }
  }

  fn launch_copy(&mut self, folder: PathBuf, complete: bool, scope: Scope, earlier: Option<Report>) -> io::Result<Copying> {
    if scope == Scope::Everywhere {
      let mut list = String::new();
      self.each_original(&mut |owner, name| {
        if let Ok(name) = name {
          list.extend([owner, "\t", name, "\n"]);
        }
      })?;
      json::replace(&copies::originals(&self.layout), list.as_bytes())?;
    }
    self.launches += 1;
    let launch = self.launches;
    let job = Job::new()?;
    let mut args = vec![
      copies::COMMAND.into(),
      "--root".into(),
      self.layout.root.clone().into(),
      "--data".into(),
      self.layout.data.clone().into(),
      copies::TARGET.into(),
      folder.clone().into(),
    ];
    if complete && earlier.is_none() {
      args.push(copies::COMPLETE.into());
    }
    args.extend(scope.flag().map(Into::into));
    let (process, streams) = Launch {
      program: std::env::current_exe()?,
      args,
      folder: &self.layout.data,
      env: environment(&self.layout.dir("tmp"), &[]),
      jobs: &[&job],
      low_priority: true,
    }
    .spawn()?;
    let heard = Arc::new(Mutex::new(Instant::now()));
    let (shared, news) = (self.shared.clone(), heard.clone());
    std::thread::Builder::new().name("copie".into()).stack_size(256 << 10).spawn(move || {
      let (mut last, mut said) = (None, String::new());
      logs::each_line(streams.output, |line| match serde_json::from_str::<Report>(line) {
        Ok(report) => {
          *lock(&news) = Instant::now();
          shared.update(|status| {
            // The one that took over has its own account.
            if status.copy.running {
              (status.copy.files, status.copy.bytes) = (report.files, report.bytes);
            }
          });
          last = report.done.then_some(report);
        }
        Err(_) => said = line.to_owned(),
      });
      shared.send(Order::CopyDone(launch, last.ok_or(said)));
    })?;
    Ok(Copying { launch, process, job, folder, complete, scope, earlier, heard })
  }

  /// Reads the originals: the photo, then its path in `media`, or its whole path if it is somewhere else.
  fn each_original(&self, read: &mut dyn FnMut(&str, Result<&str, &str>)) -> io::Result<()> {
    let media = slashed(&self.layout.dir(MEDIA));
    self.with_base(|postgres| postgres.each_file(&mut |owner, path| match store::inside(path, &media) {
      Some(name) if store::kind(name) == Some(Kind::Original) => read(owner.id, Ok(name)),
      None if owner.original => read(owner.id, Err(path)),
      _ => {}
    }))
  }

  /// Originals that are not in the copy and nowhere to be found, then those still on this computer. Immich may have renamed
  /// them while the copy was under way.
  fn uncopied(&self, folder: &Path) -> io::Result<(Vec<String>, usize)> {
    let (media, copied) = (self.layout.dir(MEDIA), copies::known(&self.layout, folder));
    let (mut missing, mut here) = (Vec::new(), 0);
    self.each_original(&mut |owner, name| match name {
      Ok(name) if copied.get(name).is_some_and(|copied| copied.belongs_to(owner)) => {}
      Ok(name) if media.join(name).is_file() => here += 1,
      Ok(name) | Err(name) => missing.push(name.to_owned()),
    })?;
    Ok((missing, here))
  }

  pub(super) fn copied(&mut self, launch: u64, result: Result<Report, String>) {
    // Stopped in the meantime: its report no longer says anything.
    let Some(copying) = self.copying.take_if(|copying| copying.launch == launch) else { return };
    let report = match result {
      Ok(report) => report,
      Err(said) => {
        let code = copying.process.wait(Duration::from_secs(1)).unwrap_or_default();
        return self.copy_failed(&say!("le programme s'est arrêté (code {code}) {said}", "the program stopped (code {code}) {said}"));
      }
    };
    if let Some(error) = report.error {
      let error = if report.failed > 1 {
        say!("{} fichiers manquent, dont {error}", "{} files are missing, including {error}", report.failed)
      } else {
        error
      };
      return self.copy_failed(&error);
    }
    let Copying { folder, complete, scope, earlier, .. } = copying;
    let now = logs::timestamp();
    let before = Some(State::load(&self.layout)).filter(|before| before.folder == folder).unwrap_or_default();
    let checked = if complete { Some(now.clone()) } else { before.checked.clone() };
    if scope == Scope::Everywhere {
      match self.uncopied(&folder) {
        // After the second pass, those still here have just arrived: they are for the next copy.
        Ok((missing, here)) if missing.is_empty() && (here == 0 || earlier.is_some()) => {}
        Ok(_) if earlier.is_none() => match self.launch_copy(folder, complete, scope, Some(report)) {
          Ok(copying) => {
            self.copying = Some(copying);
            return;
          }
          Err(error) => return self.copy_failed(&error.to_string()),
        },
        Ok((missing, _)) => {
          // Everything else is there: the folder was read, and does not have to be again every day.
          self.keep_copy_state(&State { folder, checked, ..before });
          return self.copy_failed(&say!(
            "introuvables sur ce PC et dans le stockage distant : {}, dont {}",
            "not found on this computer or in the remote storage: {}, including {}",
            missing.len(),
            missing[0],
          ));
        }
        Err(error) => return self.copy_failed(&say!("vérification impossible ({error})", "cannot be checked ({error})")),
      }
    }
    // The backup of the day came too late for this copy.
    let status = self.shared.status();
    self.copy_again |= status.backup.running || self.owes_backup(&status);
    let earlier = earlier.unwrap_or_default();
    let (files, bytes) = (earlier.files + report.files, earlier.bytes + report.bytes);
    let state = State { folder, finished: Some(now), files, bytes, checked, again: self.copy_again };
    self.keep_copy_state(&state);
    self.shared.log.note(&say!(
      "copie terminée : {} fichiers, {} Mo",
      "copy finished: {} files, {} MB",
      state.files,
      state.bytes >> 20,
    ));
    self.shared.update(|status| {
      status.copy = CopyState { last: state.finished.clone(), files: state.files, bytes: state.bytes, ..Default::default() };
    });
  }

  fn keep_copy_state(&self, state: &State) {
    if let Err(error) = state.save(&self.layout) {
      self.shared.log.note(&say!("état de la copie non enregistré : {error}", "copy state not saved: {error}"));
    }
  }

  fn copy_failed(&mut self, error: &str) {
    self.copy_again = false;
    self.shared.tell(false, &say!("Copie incomplète : {error}", "Copy incomplete: {error}"));
    let before = last_copy(&self.layout, self.copied_to.as_deref());
    self.shared.update(|status| status.copy = CopyState { error: Some(error.to_owned()), ..before });
  }

  /// The user stopped the copy that was to take the last backup: it does not start again at the next opening.
  pub(super) fn forget_catching_up(&mut self) {
    let state = State::load(&self.layout);
    if state.again {
      self.keep_copy_state(&State { again: false, ..state });
    }
  }

  /// At the user's request or at closing. Files already copied stay so, and the rest will resume where it was.
  pub(super) fn stop_copy(&mut self) {
    let Some(copying) = self.copying.take() else { return };
    self.copy_again = false;
    copying.job.terminate();
    // A stuck drive can hold its last call: the host does not wait for it.
    copying.process.wait(Duration::from_secs(5));
    self.shared.log.note(pick("copie arrêtée", "copy stopped"));
    let before = last_copy(&self.layout, self.copied_to.as_deref());
    self.shared.update(|status| status.copy = before);
  }

  pub(super) fn check_copy(&mut self) {
    let silent = |copying: &Copying| lock(&copying.heard).elapsed() > SILENCE;
    if self.copying.as_ref().is_some_and(silent) {
      self.stop_copy();
      self.copy_failed(pick("le dossier ne répond plus", "the folder no longer answers"));
    }
  }

  // ----- New version -----

  /// Once a day, asks the panel whether a more recent version exists: only the panel can check the signature.
  pub(super) fn plan_search(&mut self) {
    let settings = self.shared.settings().update;
    if !settings.check || self.next_search.is_some_and(|next| Instant::now() < next) || !self.settled(&self.shared.status()) {
      return;
    }
    self.next_search = Some(Instant::now() + SEARCH_AGAIN);
    let age = Search::load(&self.layout).checked.as_deref().and_then(logs::minutes).zip(logs::minutes(&logs::timestamp()));
    if age.is_some_and(|(then, now)| (0..SEARCH_EVERY).contains(&(now - then))) {
      // The date is known: no need to read it again every two seconds.
      self.next_search = Some(Instant::now() + Duration::from_secs(1800));
      return;
    }
    let (shared, layout, feed) = (self.shared.clone(), self.layout.clone(), settings.feed);
    let work = move || {
      let found = Job::new().and_then(|job| {
        Launch {
          program: panel::program(&layout),
          args: [&["--latest".into()][..], &[feed.clone().into()]].concat(),
          folder: &layout.data,
          env: environment(&layout.dir("tmp"), &[]),
          jobs: &[&job],
          low_priority: true,
        }
        .run(SEARCH_PATIENCE)
      });
      shared.send(Order::Found(feed, found.map(|text| text.trim().to_owned()).map_err(|error| error.to_string())));
    };
    let _ = std::thread::Builder::new().name("recherche".into()).stack_size(256 << 10).spawn(work);
  }

  pub(super) fn found(&mut self, feed: &str, result: Result<String, String>) {
    // Asked of another address, or no longer wanted: the answer does not count any more.
    let wanted = self.shared.settings().update;
    if !wanted.check || wanted.feed != feed {
      return;
    }
    let version = match result {
      Ok(version) => version,
      Err(error) => {
        // Without a network, or without a published version: nothing to announce, the next search will tell more.
        self.shared.log.note(&say!("recherche d'une nouvelle version : {error}", "looking for a new version: {error}"));
        return;
      }
    };
    let before = Search::load(&self.layout).found;
    let newer = super::upkeep::newer(&version, &self.layout.version);
    let search = Search { checked: Some(logs::timestamp()), found: newer.then(|| version.clone()) };
    if let Err(error) = json::save(&Search::file(&self.layout), &search) {
      self.shared.log.note(&format!("recherche.json : {error}"));
    }
    self.shared.update(|status| status.available = search.found.clone());
    if newer && before.as_ref() != Some(&version) {
      self.shared.tell(true, &say!("{} {version} est disponible.", "{} {version} is available.", product::NAME));
    }
  }

  /// True when the server has been running long enough to start background work.
  pub(super) fn settled(&self, status: &crate::status::Status) -> bool {
    status.phase == Phase::Running
      && !status.setup_needed
      && self.up_since.is_some_and(|start| start.elapsed() >= super::upkeep::SETTLE)
  }
}
