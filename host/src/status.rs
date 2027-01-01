//! Ce que voient l'icône, le panneau et la ligne de commande.

use crate::language::{Language, pick};
use crate::machine::{Disk, Machine};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::VecDeque;

/// Mesures gardées pour les graphiques du panneau : dix minutes, à raison d'une toutes les deux secondes.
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
  /// Quelqu'un regarde une vidéo convertie au vol.
  Playback,
  /// Une nouvelle version fait ses preuves.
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

/// Nom montré d'un service.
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

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
  pub phase: Phase,
  /// Étape en cours ou cause de la panne, en clair.
  pub message: String,
  /// Langue choisie, ou celle de Windows : le panneau la suit.
  pub language: Language,
  pub url: String,
  pub public_url: String,
  /// Adresses joignables depuis le réseau local, vides si l'accès est réservé à cette machine.
  pub addresses: Vec<String>,
  /// L'ouverture au réseau local est demandée, mais le pare-feu de Windows ne la permet pas encore.
  pub lan_blocked: bool,
  pub version: String,
  pub host_version: String,
  pub started_at: Option<String>,
  pub paused: Option<Reason>,
  /// Heure de reprise d'une pause limitée dans le temps.
  pub paused_until: Option<String>,
  /// Des réglages enregistrés attendent un redémarrage.
  pub restart_needed: bool,
  /// Combien de fois les réglages ont changé : le panneau relit les siens quand ce nombre bouge.
  pub settings_changes: u32,
  pub machine: Machine,
  /// Disque des données et disque de Windows.
  pub disks: Vec<Disk>,
  pub components: Vec<Component>,
  pub queues: Map<String, Value>,
  pub backup: BackupState,
  pub copy: CopyState,
  /// Version plus récente, si la recherche quotidienne en a trouvé une.
  pub available: Option<String>,
  /// Aucun compte n'existe encore : le serveur reste fermé au réseau local.
  pub setup_needed: bool,
  /// Sauvegarde dont la restauration attend un accord : la base actuelle n'a pas pu être copiée avant.
  pub blocked_restore: Option<String>,
  /// L'IA ne peut pas servir, par exemple parce que son port est pris.
  pub ml_problem: Option<String>,
  /// La cause est l'absence de Visual C++ : le panneau propose de le télécharger.
  pub ml_runtime_missing: bool,
  /// Dernier événement dont l'utilisateur doit être informé.
  pub notice: Option<Notice>,
}

#[derive(Clone, Default, Serialize)]
pub struct BackupState {
  pub running: bool,
  /// Date de la dernière sauvegarde réussie.
  pub last: Option<String>,
  pub error: Option<String>,
}

#[derive(Clone, Default, Serialize)]
pub struct CopyState {
  pub running: bool,
  /// Date de la dernière copie réussie.
  pub last: Option<String>,
  /// Fichiers et octets ajoutés par la copie en cours, sinon par la dernière.
  pub files: u64,
  pub bytes: u64,
  pub error: Option<String>,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Notice {
  pub date: String,
  pub good: bool,
  pub text: String,
}

/// Part d'Immich et part de toute la machine à un instant donné.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
  /// Millisecondes depuis 1970.
  pub time: i64,
  pub cpu: f32,
  pub own_cpu: f32,
  pub own_mb: u64,
  pub free_mb: u64,
}

/// Dernières mesures, de la plus ancienne à la plus récente.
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

  /// Phrase unique pour l'infobulle et la première ligne du menu.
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