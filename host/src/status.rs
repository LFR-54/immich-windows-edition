//! What the icon, the panel and the command line see.

use crate::language::{Language, pick};
use crate::machine::{Disk, Machine};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Instant;

/// Measurements kept for the panel's graphs: ten minutes, one every two seconds.
const HISTORY: usize = 300;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Phase {
  #[default]
  Stopped,
  Starting,
  Running,
  Maintenance,
  Stopping,
  Failed,
}

impl Phase {
  pub fn label(self) -> &'static str {
    match self {
      Phase::Stopped => pick("Arrêté", "Stopped"),
      Phase::Starting => pick("Démarrage", "Starting"),
      Phase::Running => pick("En marche", "Running"),
      Phase::Maintenance => "Maintenance",
      Phase::Stopping => pick("Arrêt en cours", "Stopping"),
      Phase::Failed => pick("En panne", "Failed"),
    }
  }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
  User,
  Schedule,
  Memory,
  Disk,
  /// Someone is watching a video converted on the fly.
  Playback,
  /// A new version is proving itself.
  Trial,
}

impl Reason {
  pub fn label(self) -> &'static str {
    match self {
      Reason::User => pick("à votre demande", "at your request"),
      Reason::Schedule => pick("hors de la plage horaire choisie", "outside the chosen hours"),
      Reason::Memory => pick("la machine manque de mémoire", "the computer is short of memory"),
      Reason::Disk => pick("un disque est presque plein", "a drive is almost full"),
      Reason::Playback => pick("une vidéo est en cours de lecture", "a video is playing"),
      Reason::Trial => pick("essai de la nouvelle version", "the new version is being tried"),
    }
  }

  pub fn id(self) -> &'static str {
    match self {
      Reason::User => "user",
      Reason::Schedule => "schedule",
      Reason::Memory => "memory",
      Reason::Disk => "disk",
      Reason::Playback => "playback",
      Reason::Trial => "trial",
    }
  }
}

/// Displayed name of a service.
pub fn service(name: &str) -> &'static str {
  match name {
    "api" => "Immich",
    "microservices" => pick("Traitements", "Background work"),
    "postgres" => pick("Base de données", "Database"),
    "valkey" => pick("File des tâches", "Job queue"),
    _ => pick("IA", "AI"),
  }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Component {
  pub name: &'static str,
  pub label: &'static str,
  pub running: bool,
  pub processes: usize,
  pub private_mb: u64,
  pub cpu_percent: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum StepState {
  Waiting,
  Running,
  Done,
  Failed,
}

/// Part of a start, of a stop or of a longer operation, in the order the panel shows them.
#[derive(Clone, Serialize)]
pub struct Step {
  pub name: &'static str,
  pub label: &'static str,
  pub state: StepState,
  /// Time it took, or has taken so far.
  pub seconds: f32,
  #[serde(skip)]
  since: Option<Instant>,
}

/// What the steps shown belong to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plan {
  Start,
  Stop,
  Update,
  Restore,
  Reset,
}

impl Plan {
  fn steps(self) -> &'static [&'static str] {
    match self {
      Plan::Start => &["checks", "database", "queue", "loading", "library", "web"],
      Plan::Stop => &["jobs", "close-web", "close-queue", "close-database"],
      Plan::Update => &["backup", "copy"],
      Plan::Restore => &["backup", "restore"],
      Plan::Reset => &["backup", "reset"],
    }
  }
}

fn step(name: &str) -> &'static str {
  match name {
    "checks" => pick("Vérifications", "Checks"),
    "database" => pick("Base de données", "Database"),
    "creation" => pick("Création de la base de données", "Creating the database"),
    "queue" => pick("File des tâches", "Job queue"),
    "loading" => pick("Chargement d'Immich", "Loading Immich"),
    "library" => pick("Préparation de la bibliothèque", "Preparing the library"),
    "web" => pick("Interface web", "Web interface"),
    "jobs" => pick("Fin des traitements en cours", "Finishing background work"),
    "close-web" => pick("Fermeture de l'interface web", "Closing the web interface"),
    "close-queue" => pick("Enregistrement de la file des tâches", "Saving the job queue"),
    "close-database" => pick("Enregistrement de la base de données", "Saving the database"),
    "backup" => pick("Sauvegarde de la base de données", "Backing up the database"),
    "copy" => pick("Copie de la base de données", "Copying the database"),
    "restore" => pick("Restauration de la sauvegarde", "Restoring the backup"),
    _ => pick("Réinitialisation", "Reset"),
  }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
  pub phase: Phase,
  /// Current step or cause of the failure, in plain words.
  pub message: String,
  /// Steps of the start or of the stop under way, or of the last one.
  pub steps: Vec<Step>,
  /// Chosen language, or that of Windows: the panel follows it.
  pub language: Language,
  pub url: String,
  pub public_url: String,
  /// Addresses that can be reached from the local network, empty if access is reserved to this computer.
  pub addresses: Vec<String>,
  /// The opening to the local network is asked for, but Windows Firewall does not allow it yet.
  pub lan_blocked: bool,
  pub version: String,
  pub host_version: String,
  pub started_at: Option<String>,
  pub paused: Option<Reason>,
  /// Time at which a limited pause ends.
  pub paused_until: Option<String>,
  /// Saved settings are waiting for a restart.
  pub restart_needed: bool,
  /// How many times the settings have changed: the panel reads its own again when this number moves.
  pub settings_changes: u32,
  pub machine: Machine,
  /// Data drive and Windows drive.
  pub disks: Vec<Disk>,
  pub components: Vec<Component>,
  pub queues: Map<String, Value>,
  pub backup: BackupState,
  pub copy: CopyState,
  pub store: StoreState,
  /// More recent version, if the daily search found one.
  pub available: Option<String>,
  /// No account exists yet: the server stays closed to the local network.
  pub setup_needed: bool,
  /// Backup whose restore is waiting for consent: the current database could not be copied first.
  pub blocked_restore: Option<String>,
  /// The settings were asked for too.
  pub blocked_settings: bool,
  /// The AI cannot work, for example because its port is taken.
  pub ml_problem: Option<String>,
  /// The cause is the absence of Visual C++: the panel offers to download it.
  pub ml_runtime_missing: bool,
  /// Last event the user must be told about.
  pub notice: Option<Notice>,
}

#[derive(Clone, Default, Serialize)]
pub struct BackupState {
  pub running: bool,
  /// Date of the last successful backup.
  pub last: Option<String>,
  pub error: Option<String>,
}

#[derive(Clone, Default, Serialize)]
pub struct CopyState {
  pub running: bool,
  /// Date of the last successful copy.
  pub last: Option<String>,
  /// Files and bytes added by the copy under way, otherwise by the last one.
  pub files: u64,
  pub bytes: u64,
  pub error: Option<String>,
}

/// Remote storage, as `mover.rs` last described it.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreState {
  /// Chosen folder; absent, everything stays in the data folder.
  pub folder: Option<PathBuf>,
  /// The files are coming back to this computer.
  pub returning: bool,
  /// The folder does not answer.
  pub away: bool,
  /// Files and bytes still to be sent.
  pub waiting: u64,
  pub waiting_bytes: u64,
  pub cache_bytes: u64,
  /// Files the cache keeps until they are in the copy.
  pub held: u64,
  /// Files still to be brought back.
  pub left: u64,
  /// Photos and videos that the last return did not find anywhere.
  pub lost: u64,
  pub error: Option<String>,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Notice {
  pub date: String,
  pub good: bool,
  pub text: String,
}

/// Immich's share and the whole computer's share at a given moment.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
  /// Milliseconds since 1970.
  pub time: i64,
  pub cpu: f32,
  pub own_cpu: f32,
  pub own_mb: u64,
  pub free_mb: u64,
}

/// Last measurements, from the oldest to the most recent.
#[derive(Default)]
pub struct History(VecDeque<Sample>);

impl History {
  pub fn push(&mut self, sample: Sample) {
    if self.0.len() == HISTORY {
      self.0.pop_front();
    }
    self.0.push_back(sample);
  }

  pub fn after(&self, time: i64) -> Vec<Sample> {
    self.0.iter().filter(|sample| sample.time > time).copied().collect()
  }
}

impl Step {
  fn measure(&mut self) {
    if let Some(since) = self.since {
      self.seconds = since.elapsed().as_secs_f32();
    }
  }

  fn close(&mut self, state: StepState) {
    self.measure();
    (self.state, self.since) = (state, None);
  }
}

impl Status {
  pub fn private_mb(&self) -> u64 {
    self.components.iter().map(|component| component.private_mb).sum()
  }

  pub fn cpu_percent(&self) -> f32 {
    self.components.iter().map(|component| component.cpu_percent).sum()
  }

  pub fn sample(&self, time: i64) -> Sample {
    let Machine { cpu_percent: cpu, free_mb, .. } = self.machine;
    Sample { time, cpu, own_cpu: self.cpu_percent(), own_mb: self.private_mb(), free_mb }
  }

  pub fn plan(&mut self, plan: Plan) {
    let new = |name: &&'static str| Step { name, label: step(name), state: StepState::Waiting, seconds: 0.0, since: None };
    self.steps = plan.steps().iter().map(new).collect();
  }

  /// Begins a step. One that is not in the list shown is part of a longer operation: nothing changes.
  pub fn begin(&mut self, name: &str) {
    if let Some(step) = self.steps.iter_mut().find(|step| step.name == name && step.state == StepState::Waiting) {
      (step.state, step.since) = (StepState::Running, Some(Instant::now()));
    }
  }

  /// The step under way turns out to be another one, longer.
  pub fn turn(&mut self, from: &str, to: &'static str) {
    if let Some(step) = self.steps.iter_mut().find(|step| step.name == from) {
      (step.name, step.label) = (to, self::step(to));
    }
  }

  /// Ends a step, even if it had no time to begin.
  pub fn end(&mut self, name: &str) {
    if let Some(step) = self.steps.iter_mut().find(|step| step.name == name && step.state != StepState::Done) {
      step.close(StepState::Done);
    }
  }

  /// Ends the steps under way and those before this one, then begins it.
  pub fn reach(&mut self, name: &str) {
    let Some(index) = self.steps.iter().position(|step| step.name == name) else { return };
    for step in self.steps[..index].iter_mut().filter(|step| step.state != StepState::Done) {
      step.close(StepState::Done);
    }
    self.begin(name);
  }

  /// The operation has ended, well or badly: no step stays under way.
  pub fn conclude(&mut self, well: bool) {
    let over = if well { StepState::Done } else { StepState::Failed };
    for step in self.steps.iter_mut().filter(|step| step.state == StepState::Running || well && step.state == StepState::Waiting) {
      step.close(over);
    }
  }

  /// Brings the texts up to date with the language, and the times with the clock.
  pub fn refresh(&mut self) {
    for step in &mut self.steps {
      step.label = self::step(step.name);
      step.measure();
    }
  }

  /// Single sentence for the tooltip and the first line of the menu.
  pub fn summary(&self) -> String {
    match (self.phase, self.paused) {
      (Phase::Running, Some(reason)) => say!(
        "En marche, traitements en pause ({})",
        "Running, background work paused ({})",
        reason.label(),
      ),
      (Phase::Starting | Phase::Failed, _) if !self.message.is_empty() => {
        say!("{} : {}", "{}: {}", self.phase.label(), self.message)
      }
      _ => self.phase.label().into(),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn steps_follow_one_another_and_none_stays_under_way() {
    let mut status = Status::default();
    let states = |status: &Status| status.steps.iter().map(|step| step.state).collect::<Vec<_>>();
    use StepState::{Done, Failed, Running, Waiting};
    status.plan(Plan::Stop);
    // Two processes stop at the same time, in any order.
    status.begin("jobs");
    status.begin("close-web");
    status.end("close-web");
    assert_eq!(states(&status), [Running, Done, Waiting, Waiting]);
    status.reach("close-queue");
    assert_eq!(states(&status), [Done, Done, Running, Waiting]);
    status.conclude(true);
    assert_eq!(states(&status), [Done; 4]);

    status.plan(Plan::Start);
    status.reach("queue");
    // Part of another operation: the list shown does not change.
    status.reach("backup");
    status.conclude(false);
    assert_eq!(states(&status), [Done, Done, Failed, Waiting, Waiting, Waiting]);
    status.begin("queue");
    assert_eq!(states(&status)[2], Failed);
  }

  #[test]
  fn only_the_last_minutes_are_kept_and_only_the_new_ones_are_given() {
    let mut history = History::default();
    let last = HISTORY as i64 + 5;
    for time in 1..=last {
      history.push(Status::default().sample(time));
    }
    let times = |after| history.after(after).iter().map(|sample| sample.time).collect::<Vec<_>>();
    assert_eq!((times(0).len(), times(0)[0]), (HISTORY, 6));
    assert_eq!(times(last - 2), [last - 1, last]);
    assert!(times(last).is_empty());
  }
}