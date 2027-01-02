//! Settings that can be read and changed by hand. An absent field takes its default value.

use crate::language::pick;
use crate::{json, language::Language, layout::Layout};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
  /// Language of the icon, the panel and the messages; that of Windows if absent.
  pub language: Option<Language>,
  pub web: Web,
  pub ports: Ports,
  pub limits: Limits,
  pub startup: Startup,
  pub ml: Ml,
  pub backup: Backup,
  pub copy: Copy,
  pub store: Store,
  pub update: Update,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Web {
  pub port: u16,
  /// Listens on the local network, and no longer only on this computer.
  pub lan: bool,
  /// Opens to the local network only if our rule allows it in Windows Firewall. To be turned off only
  /// when another program, or an administrator, manages the firewall.
  pub check_firewall: bool,
  /// Public address, shown in the panel where it can be copied.
  pub public_url: String,
}

/// Internal ports, always on 127.0.0.1.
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
  /// Share of the computer that background work never exceeds: thumbnails, videos, AI.
  pub cpu_percent: u32,
  /// Same ceiling while someone is watching a video that has to be converted on the fly; the rest waits.
  pub playback_percent: u32,
  /// Below this amount of free memory, background work pauses.
  pub min_free_mb: u64,
  /// Same rule for the memory that can still be committed (page file included).
  pub min_commit_mb: u64,
  /// Same rule for free space, on the data drive and on the Windows drive. Full, it would stop the database and everything
  /// that lives on the computer; and a tool like RaiDrive keeps a copy there of what is read, with no size limit.
  pub min_disk_mb: u64,
  /// Safety ceiling of the whole background group.
  pub max_heavy_mb: u64,
  /// Time range for background work, for example `["22:00", "07:00"]`.
  pub window: Option<[String; 2]>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Startup {
  /// Starts the server as soon as the icon appears.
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
  /// Backup folder; `backups` in the data folder if empty.
  pub folder: Option<PathBuf>,
}

/// Copy of the photos and backups to another folder, often a cloud mounted by RaiDrive.
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Copy {
  /// Every day, at the time of the backup.
  pub daily: bool,
  pub folder: Option<PathBuf>,
}

/// Folder, often a cloud mounted by RaiDrive, where the library lives. This computer only keeps a cache of it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Store {
  /// Chosen with the `store` command, which prepares it. Empty: everything stays in the data folder.
  pub folder: Option<PathBuf>,
  /// Identifier written in this folder: the same letter can one day be given to another drive.
  pub id: String,
  /// Everything is coming back to this computer, before the folder is given up.
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub returning: bool,
  /// Beyond this size, what has been sent and checked leaves the cache.
  pub cache_mb: u64,
  /// A file is sent once nothing has changed in it for this long.
  pub settle_seconds: u32,
  /// A file stays in the cache at least this long.
  pub keep_minutes: u32,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Update {
  /// Looks once a day for a new version, and announces it.
  pub check: bool,
  /// Address or folder where to look for it; the publisher's if empty.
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
      store: Store::default(),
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

impl Default for Store {
  fn default() -> Self {
    Self { folder: None, id: String::new(), returning: false, cache_mb: 5120, settle_seconds: 120, keep_minutes: 60 }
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

  /// All the ports in use, always in the same order.
  pub fn all_ports(&self) -> [u16; 4] {
    [self.web.port, self.ports.postgres, self.ports.valkey, self.ports.ml]
  }

  /// Where the copy goes, and whether it only takes the backups: with a remote storage and no other folder, the photos are
  /// already far from here.
  pub fn copy_goal(&self) -> Option<(PathBuf, bool)> {
    match (&self.copy.folder, &self.store.folder) {
      (Some(folder), _) => Some((folder.clone(), false)),
      (None, Some(folder)) if !self.store.returning => Some((folder.clone(), true)),
      _ => None,
    }
  }

  /// Refuses a value that would prevent the server from starting or would choke the computer.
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
    // Measured: 1,240 MB for the AI alone, 830 MB for a video conversion.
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
    if self.store.cache_mb > 1 << 24 || self.store.settle_seconds > 86_400 || self.store.keep_minutes > 525_600 {
      return Err(pick("La taille ou les délais du cache sont trop grands.", "The size or the delays of the cache are too large.").into());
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

/// True for `https://name[:port]`, with or without a final slash.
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

/// Minutes since midnight for a time such as `HH:MM`.
pub fn minutes(time: &str) -> Option<u32> {
  let (hours, minutes) = time.split_once(':')?;
  if hours.len() != 2 || minutes.len() != 2 {
    return None;
  }
  let (hours, minutes): (u32, u32) = (hours.parse().ok()?, minutes.parse().ok()?);
  (hours < 24 && minutes < 60).then_some(hours * 60 + minutes)
}

/// True if `now` falls within the range, which can cross midnight.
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