//! Réglages lisibles et modifiables à la main. Un champ absent prend sa valeur par défaut.

use crate::language::pick;
use crate::{json, language::Language, layout::Layout};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
  /// Langue de l'icône, du panneau et des messages ; celle de Windows si absente.
  pub language: Option<Language>,
  pub web: Web,
  pub ports: Ports,
  pub limits: Limits,
  pub startup: Startup,
  pub ml: Ml,
  pub backup: Backup,
  pub copy: Copy,
  pub update: Update,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Web {
  pub port: u16,
  /// Écoute sur le réseau local, et plus seulement sur cette machine.
  pub lan: bool,
  /// N'ouvre au réseau local que si notre règle l'autorise dans le pare-feu de Windows. À couper seulement
  /// quand un autre programme, ou un administrateur, tient le pare-feu.
  pub check_firewall: bool,
  /// Adresse publique, affichée et copiable depuis le panneau.
  pub public_url: String,
}

/// Ports internes, toujours sur 127.0.0.1.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Ports {
  pub postgres: u16,
  pub valkey: u16,
  pub ml: u16,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Limits {
  /// Part de la machine que les traitements de fond ne dépassent jamais : vignettes, vidéos, IA.
  pub cpu_percent: u32,
  /// Même plafond pendant que quelqu'un regarde une vidéo à convertir au vol ; le reste attend.
  pub playback_percent: u32,
  /// Sous ce seuil de mémoire libre, les traitements se mettent en pause.
  pub min_free_mb: u64,
  /// Même règle pour la mémoire encore engageable (fichier d'échange compris).
  pub min_commit_mb: u64,
  /// Même règle pour la place libre, sur le disque des données et sur celui de Windows. Plein, il arrêterait la base et
  /// tout ce qui vit sur la machine ; or un outil comme RaiDrive y garde une copie de ce qu'on lit, sans limite de taille.
  pub min_disk_mb: u64,
  /// Plafond de sûreté de tout le groupe des traitements.
  pub max_heavy_mb: u64,
  /// Plage horaire des traitements, par exemple `["22:00", "07:00"]`.
  pub window: Option<[String; 2]>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Startup {
  /// Démarre le serveur dès que l'icône apparaît.
  pub start_server: bool,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Ml {
  pub enabled: bool,
  pub idle_minutes: u32,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Backup {
  pub daily: bool,
  pub time: String,
  pub keep: usize,
  /// Dossier des sauvegardes ; `backups` du dossier de données si vide.
  pub folder: Option<PathBuf>,
}

/// Copie des photos et des sauvegardes dans un autre dossier, souvent un cloud monté par RaiDrive.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Copy {
  /// Chaque jour, à l'heure de la sauvegarde.
  pub daily: bool,
  pub folder: Option<PathBuf>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Update {
  /// Cherche une fois par jour s'il existe une nouvelle version, et l'annonce.
  pub check: bool,
  /// Adresse ou dossier où la chercher ; celle de l'éditeur si vide.
  pub feed: String,
}

impl Default for Settings {
  fn default() -> Self {
    Self {
      language: None,
      web: Web::default(),
      ports: Ports::default(),
      limits: Limits::default(),
      startup: Startup::default(),
      ml: Ml::default(),
      backup: Backup::default(),
      copy: Copy::default(),
      update: Update::default(),
    }
  }
}

impl Default for Web {
  fn default() -> Self {
    Self { port: 2283, lan: false, check_firewall: true, public_url: String::new() }
  }
}

impl Default for Ports {
  fn default() -> Self {
    Self { postgres: 22832, valkey: 22833, ml: 22834 }
  }
}

impl Default for Limits {
  fn default() -> Self {
    Self {
      cpu_percent: 25,
      playback_percent: 60,
      min_free_mb: 1536,
      min_commit_mb: 2048,
      min_disk_mb: 5120,
      max_heavy_mb: 4096,
      window: None,
    }
  }
}

impl Default for Startup {
  fn default() -> Self {
    Self { start_server: true }
  }
}

impl Default for Ml {
  fn default() -> Self {
    Self { enabled: false, idle_minutes: 5 }
  }
}

impl Default for Backup {
  fn default() -> Self {
    Self { daily: true, time: "03:30".into(), keep: 7, folder: None }
  }
}

impl Default for Copy {
  fn default() -> Self {
    Self { daily: false, folder: None }
  }
}

impl Default for Update {
  fn default() -> Self {
    Self { check: true, feed: String::new() }
  }
}

impl Settings {
  pub fn load(layout: &Layout) -> io::Result<Self> {
    let settings: Self = json::load(&layout.config_file())?.unwrap_or_default();
    settings.check().map_err(io::Error::other)?;
    Ok(settings)
  }

  pub fn save(&self, layout: &Layout) -> io::Result<()> {
    self.check().map_err(io::Error::other)?;
    json::save(&layout.config_file(), self)
  }

  /// Tous les ports utilisés, toujours dans le même ordre.
  pub fn all_ports(&self) -> [u16; 4] {
    [self.web.port, self.ports.postgres, self.ports.valkey, self.ports.ml]
  }

  /// Refuse une valeur qui empêcherait le serveur de démarrer ou qui étoufferait la machine.
  pub fn check(&self) -> Result<(), String> {
    let ports = self.all_ports();
    if ports.iter().any(|port| *port < 1024) {
      return Err(pick(
        "Les ports doivent être compris entre 1024 et 65535.",
        "Ports must be between 1024 and 65535.",
      ).into());
    }
    if (1..ports.len()).any(|index| ports[..index].contains(&ports[index])) {
      return Err(pick(
        "Deux services ne peuvent pas partager le même port.",
        "Two services cannot share the same port.",
      ).into());
    }
    if ![self.limits.cpu_percent, self.limits.playback_percent].iter().all(|percent| (5..=100).contains(percent)) {
      return Err(pick(
        "Le plafond de processeur doit être compris entre 5 et 100 %.",
        "The processor limit must be between 5 and 100%.",
      ).into());
    }
    // Mesuré : 1 240 Mo pour l'IA seule, 830 Mo pour une conversion vidéo.
    let (needed, what) = if self.ml.enabled { (2048, pick(
      "Les traitements et l'IA ont",
      "Background work and AI need",
    )) } else { (1024, pick("Les traitements ont", "Background work needs")) };
    if self.limits.max_heavy_mb < needed {
      return Err(say!("{what} besoin d'au moins {needed} Mo.", "{what} at least {needed} MB."));
    }
    if let Some(window) = &self.limits.window
      && window.iter().any(|time| minutes(time).is_none())
    {
      return Err(pick("La plage horaire doit s'écrire HH:MM.", "Times must be written HH:MM.").into());
    }
    if minutes(&self.backup.time).is_none() {
      return Err(pick("L'heure de sauvegarde doit s'écrire HH:MM.", "The backup time must be written HH:MM.").into());
    }
    if !(1..=365).contains(&self.backup.keep) {
      return Err(pick(
        "Le nombre de sauvegardes conservées doit être compris entre 1 et 365.",
        "The number of backups kept must be between 1 and 365.",
      ).into());
    }
    if !(1..=1440).contains(&self.ml.idle_minutes) {
      return Err(pick(
        "Le délai d'arrêt de l'IA doit être compris entre 1 et 1440 minutes.",
        "The AI stop delay must be between 1 and 1440 minutes.",
      ).into());
    }
    if !(self.web.public_url.is_empty() || is_origin(&self.web.public_url)) {
      return Err(pick(
        "L'adresse publique doit ressembler à https://photos.exemple.fr, sans identifiant ni chemin.",
        "The public address must look like https://photos.example.com, without a user name or a path.",
      ).into());
    }
    Ok(())
  }
}

/// Vrai pour `https://nom[:port]`, avec ou sans barre finale.
fn is_origin(url: &str) -> bool {
  let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return false };
  let place = rest.strip_suffix('/').unwrap_or(rest);
  let (name, port) = match place.rsplit_once(':') {
    Some((name, port)) if !port.ends_with(']') => (name, Some(port)),
    _ => (place, None),
  };
  let inside = name.strip_prefix('[').and_then(|name| name.strip_suffix(']'));
  let named = match inside {
    Some(address) => address.parse::<std::net::Ipv6Addr>().is_ok(),
    None => !name.is_empty() && name.split('.').all(|part| !part.is_empty() && part.chars().all(|c| c.is_alphanumeric() || c == '-')),
  };
  named && port.is_none_or(|port| port.parse::<u16>().is_ok_and(|port| port > 0))
}

/// Minutes depuis minuit pour une heure `HH:MM`.
pub fn minutes(time: &str) -> Option<u32> {
  let (hours, minutes) = time.split_once(':')?;
  if hours.len() != 2 || minutes.len() != 2 {
    return None;
  }
  let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
  (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// Vrai si `now` tombe dans la plage, qui peut passer minuit.
pub fn in_window(window: &Option<[String; 2]>, now: u32) -> bool {
  let Some([start, end]) = window else { return true };
  match (minutes(start), minutes(end)) {
    (Some(start), Some(end)) if start < end => (start..end).contains(&now),
    (Some(start), Some(end)) if start > end => now >= start || now < end,
    _ => true,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn defaults_are_valid_and_partial_files_are_completed() {
    assert_eq!(Settings::default().check(), Ok(()));
    let settings: Settings = serde_json::from_str(r#"{"web":{"port":9000},"inconnu":1}"#).unwrap();
    assert_eq!(settings.web.port, 9000);
    assert_eq!(settings.limits.cpu_percent, 25);
  }

  #[test]
  fn dangerous_values_are_refused() {
    let refuse = |change: fn(&mut Settings)| {
      let mut settings = Settings::default();
      change(&mut settings);
      assert!(settings.check().is_err());
    };
    refuse(|settings| settings.web.port = settings.ports.postgres);
    refuse(|settings| settings.web.port = 80);
    refuse(|settings| settings.limits.cpu_percent = 0);
    refuse(|settings| settings.limits.window = Some(["22h".into(), "07:00".into()]));
    refuse(|settings| settings.backup.time = "24:00".into());
    refuse(|settings| settings.limits.playback_percent = 0);
    refuse(|settings| (settings.ml.enabled, settings.limits.max_heavy_mb) = (true, 1024));
  }

  #[test]
  fn a_public_address_is_an_origin_and_nothing_more() {
    for url in ["https://photos.exemple.fr", "https://photos.exemple.fr/", "http://nas:2283", "https://[fd7a::1]:8443", "https://été.fr", "http://100.64.0.1"] {
      assert!(is_origin(url), "{url}");
    }
    for url in [
      "https://", "https:///", "photos.exemple.fr", "ftp://nas", "https://moi:secret@nas", "https://nas/photos", "https://nas?x=1",
      "https://nas:0", "https://nas:port", "https://a..b", "https://nas .fr", "https://[nas]", "javascript:alert(1)",
    ] {
      assert!(!is_origin(url), "{url}");
    }
  }

  #[test]
  fn a_window_may_cross_midnight() {
    let night = Some(["22:00".to_string(), "07:00".to_string()]);
    assert!(in_window(&night, 23 * 60) && in_window(&night, 6 * 60 + 59));
    assert!(!in_window(&night, 7 * 60) && !in_window(&night, 12 * 60));
    let day = Some(["09:00".to_string(), "12:00".to_string()]);
    assert!(in_window(&day, 9 * 60) && !in_window(&day, 12 * 60));
    assert!(in_window(&None, 0));
  }
}