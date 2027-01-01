//! Travaux confiés à un autre processus : copie vers un dossier choisi, recherche d'une nouvelle version.

use super::{Order, Stack, lock};
use crate::copies::{self, Report, State};
use crate::job::Job;
use crate::language::pick;
use crate::process::{Launch, Process, environment};
use crate::status::{CopyState, Phase};
use crate::{backup, json, logs, panel, product};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Un cloud peut garder un gros fichier longtemps avant d'en demander la suite. Au-delà, il ne répond plus.
const SILENCE: Duration = Duration::from_secs(2 * 3600);
/// Délai entre deux recherches d'une nouvelle version, en minutes.
const SEARCH_EVERY: i64 = 1440;
/// Après une recherche manquée, par exemple sans réseau.
const SEARCH_AGAIN: Duration = Duration::from_secs(6 * 3600);
const SEARCH_PATIENCE: Duration = Duration::from_secs(90);

/// Copie en cours. Sa fin emporte son processus.
pub(super) struct Copying {
  launch: u64,
  process: Process,
  job: Job,
  folder: PathBuf,
  complete: bool,
  heard: Arc<Mutex<Instant>>,
}

/// Dernière recherche d'une nouvelle version, gardée dans `config\recherche.json`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Search {
  checked: Option<String>,
  /// Dernière version trouvée, déjà annoncée à l'utilisateur.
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

/// Dernière copie réussie vers le dossier choisi. Celle d'un autre dossier ne dit rien de celui-ci.
pub(super) fn last_copy(layout: &crate::layout::Layout, chosen: Option<&Path>) -> CopyState {
  let State { folder, finished, files, bytes, .. } = State::load(layout);
  if chosen != Some(&folder) {
    return CopyState::default();
  }
  CopyState { last: finished, files, bytes, ..Default::default() }
}

/// Version plus récente déjà trouvée.
pub(super) fn known_version(layout: &crate::layout::Layout) -> Option<String> {
  Search::load(layout).found.filter(|found| super::upkeep::newer(found, &layout.version))
}

impl Stack {
  // ----- Copie -----

  /// Lance la copie quotidienne à l'heure des sauvegardes, une fois celle du jour faite.
  pub(super) fn plan_copy(&mut self) {
    let settings = self.shared.settings();
    let status = self.shared.status();
    if !settings.copy.daily || settings.copy.folder.is_none() || !self.settled(&status) || status.backup.running || self.awaits_backups() {
      return;
    }
    // Après un échec, le prochain essai attend le lendemain ou une demande de l'utilisateur.
    let due = |last: Option<&str>| backup::due(&logs::timestamp(), &settings.backup.time, last);
    if self.copying.is_none() && due(status.copy.last.as_deref()) && due(self.last_copy.as_deref()) {
      self.start_copy(false);
    }
  }

  /// Après un changement de réglages : un autre dossier repart de zéro, et aucune copie ne continue vers l'ancien.
  pub(super) fn follow_folders(&mut self) {
    self.follow_backups();
    let chosen = self.shared.settings().copy.folder;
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

  /// `complete` : relit tout le dossier de la copie, ce qu'une copie ordinaire ne fait qu'une fois par semaine.
  pub(super) fn start_copy(&mut self, complete: bool) {
    if self.copying.is_some() {
      return;
    }
    let Some(folder) = self.shared.settings().copy.folder else {
      self.shared.tell(false, pick("Choisissez d'abord le dossier de la copie.", "Choose the copy folder first."));
      return;
    };
    self.last_copy = Some(logs::timestamp());
    let complete = complete || State::load(&self.layout).stale(&folder, &logs::timestamp());
    match self.launch_copy(folder, complete) {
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

  fn launch_copy(&mut self, folder: PathBuf, complete: bool) -> io::Result<Copying> {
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
    if complete {
      args.push(copies::COMPLETE.into());
    }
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
            // Celle qui a pris la suite a son propre compte.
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
    Ok(Copying { launch, process, job, folder, complete, heard })
  }

  pub(super) fn copied(&mut self, launch: u64, result: Result<Report, String>) {
    // Arrêtée entre-temps : son compte rendu ne dit plus rien.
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
    let now = logs::timestamp();
    let before = State::load(&self.layout);
    let checked = if copying.complete { Some(now.clone()) } else { before.checked };
    let state = State { folder: copying.folder, finished: Some(now), files: report.files, bytes: report.bytes, checked };
    if let Err(error) = state.save(&self.layout) {
      self.shared.log.note(&say!("état de la copie non enregistré : {error}", "copy state not saved: {error}"));
    }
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

  fn copy_failed(&mut self, error: &str) {
    self.shared.tell(false, &say!("Copie incomplète : {error}", "Copy incomplete: {error}"));
    let before = last_copy(&self.layout, self.shared.settings().copy.folder.as_deref());
    self.shared.update(|status| status.copy = CopyState { error: Some(error.to_owned()), ..before });
  }

  /// À la demande de l'utilisateur ou à la fermeture. Les fichiers déjà copiés le restent, la suite reprendra où elle en était.
  pub(super) fn stop_copy(&mut self) {
    let Some(copying) = self.copying.take() else { return };
    copying.job.terminate();
    // Un lecteur bloqué peut retenir son dernier appel : l'hôte ne l'attend pas.
    copying.process.wait(Duration::from_secs(5));
    self.shared.log.note(pick("copie arrêtée", "copy stopped"));
    let before = last_copy(&self.layout, self.shared.settings().copy.folder.as_deref());
    self.shared.update(|status| status.copy = before);
  }

  pub(super) fn check_copy(&mut self) {
    let silent = |copying: &Copying| lock(&copying.heard).elapsed() > SILENCE;
    if self.copying.as_ref().is_some_and(silent) {
      self.stop_copy();
      self.copy_failed(pick("le dossier ne répond plus", "the folder no longer answers"));
    }
  }

  // ----- Nouvelle version -----

  /// Une fois par jour, demande au panneau s'il existe une version plus récente : lui seul sait vérifier la signature.
  pub(super) fn plan_search(&mut self) {
    let settings = self.shared.settings().update;
    if !settings.check || self.next_search.is_some_and(|next| Instant::now() < next) || !self.settled(&self.shared.status()) {
      return;
    }
    self.next_search = Some(Instant::now() + SEARCH_AGAIN);
    let age = Search::load(&self.layout).checked.as_deref().and_then(logs::minutes).zip(logs::minutes(&logs::timestamp()));
    if age.is_some_and(|(then, now)| (0..SEARCH_EVERY).contains(&(now - then))) {
      // La date est connue : inutile de la relire toutes les deux secondes.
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
    // Posée à une autre adresse, ou plus voulue : la réponse ne compte plus.
    let wanted = self.shared.settings().update;
    if !wanted.check || wanted.feed != feed {
      return;
    }
    let version = match result {
      Ok(version) => version,
      Err(error) => {
        // Sans réseau, ou sans version publiée : rien à annoncer, la prochaine recherche dira mieux.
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

  /// Vrai quand le serveur tourne depuis assez longtemps pour commencer un travail de fond.
  pub(super) fn settled(&self, status: &crate::status::Status) -> bool {
    status.phase == Phase::Running
      && !status.setup_needed
      && self.up_since.is_some_and(|start| start.elapsed() >= super::upkeep::SETTLE)
  }
}
