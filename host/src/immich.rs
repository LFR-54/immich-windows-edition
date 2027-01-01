//! Processus Immich : variables d'environnement, ordres et événements (contrat décrit dans server/README.md).

use crate::layout::{Layout, slashed};
use crate::postgres::{DATABASE, ROLE};
use crate::process::{Environment, environment};
use crate::secrets::Secrets;
use crate::settings::Settings;
use crate::{alias, drives, firewall};
use serde::Deserialize;
use std::ffi::OsString;
use std::path::PathBuf;

/// Immich demande lui-même son redémarrage (réglages, maintenance).
pub const EXIT_RESTART: u32 = 7;
/// Les traitements s'écartent pendant une maintenance.
pub const EXIT_MAINTENANCE: u32 = 75;

/// Début des lignes de sortie qui portent un événement.
pub const EVENT_MARK: &str = "@vitrine ";
/// Archive de nos sources, posée à côté du site. Le second nom est celui des versions jusqu'à 4.0.1.3.
const SOURCES: [&str; 2] = ["immich-windows-edition-sources.zip", "vitrine-sources.zip"];

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Event {
  /// Son code est chargé : il ouvre ses connexions. Jusque-là, il n'y a rien à refermer.
  Opening,
  Ready {
    #[serde(default)]
    maintenance: bool,
  },
  Queues {
    #[serde(flatten)]
    counts: serde_json::Map<String, serde_json::Value>,
  },
  Suspend {
    pid: u32,
  },
  Resume {
    pid: u32,
  },
  /// Adresse qui ouvre la maintenance : gardée en mémoire, jamais écrite sur le disque.
  Maintenance {
    url: Option<String>,
  },
  /// La base change de version : à ne pas interrompre sans raison.
  Migration {
    active: bool,
  },
  /// Quelqu'un regarde une vidéo convertie au vol, ou a fini.
  Playback {
    active: bool,
  },
  /// Réponse à la demande de retrouver les tâches perdues.
  Requeued {
    error: Option<String>,
  },
  /// Réponse à un changement de mot de passe : le compte concerné, et s'il peut maintenant servir à se connecter.
  Password {
    email: Option<String>,
    #[serde(default)]
    login: bool,
    error: Option<String>,
  },
  #[serde(other)]
  Unknown,
}

pub fn parse_event(line: &str) -> Option<Event> {
  serde_json::from_str(line.strip_prefix(EVENT_MARK)?).ok()
}

pub fn args(role: &str) -> Vec<OsString> {
  // Relatifs au dossier `server`, qui est le dossier courant du processus.
  ["--import", "./windows/preload.mjs", "./windows/launch.mjs", role].map(OsString::from).to_vec()
}

/// Où l'interface écoute.
#[derive(Clone, Copy)]
pub struct Door {
  pub port: u16,
  /// Ouverte au réseau local : à n'accorder qu'une fois l'administrateur créé.
  pub lan: bool,
}

/// `ml` : notre relais tient bien le port de l'IA ; sinon Immich confierait ses aperçus à un programme inconnu.
pub fn env(layout: &Layout, settings: &Settings, secrets: &Secrets, role: &str, door: Door, ml: bool) -> Environment {
  let (postgres, ffmpeg) = (layout.part("postgres"), layout.part("ffmpeg"));
  let postgres = alias::plain(layout, &postgres, "postgres").unwrap_or(postgres).join("bin");
  let folders: [PathBuf; 2] = [layout.part("node"), ffmpeg.clone()];
  let mut env = environment(&layout.dir("tmp"), &folders);
  let api = role == "api";
  let host = if api && door.lan { "0.0.0.0" } else { "127.0.0.1" };
  // Le tas de l'interface web est borné plus bas : elle ne traite jamais d'image.
  let heap = if api { 384 } else { 768 };
  // Code déjà compilé, livré avec la version. Sans lui, Node l'écrit à son premier arrêt, qui prend alors dix secondes.
  let compiled = Some(layout.part("v8")).filter(|folder| folder.exists()).unwrap_or_else(|| layout.dir("tmp").join("v8"));
  for (name, value) in [
    ("NODE_OPTIONS", format!("--max-old-space-size={heap} --v8-pool-size=2")),
    ("NODE_COMPILE_CACHE", compiled.to_string_lossy().into_owned()),
    ("NODE_COMPILE_CACHE_PORTABLE", "1".into()),
    // Une lecture sur un lecteur distant occupe un fil le temps du réseau : avec les quatre fils d'origine, quelques
    // photos ouvertes en même temps feraient attendre toutes les vignettes.
    ("UV_THREADPOOL_SIZE", "8".into()),
    ("IMMICH_HOST", host.into()),
    ("IMMICH_PORT", door.port.to_string()),
    ("IMMICH_BUILD_DATA", slashed(&layout.part("build"))),
    ("IMMICH_MEDIA_LOCATION", slashed(&layout.dir("media"))),
    ("IMMICH_MACHINE_LEARNING_URL", format!("http://127.0.0.1:{}", settings.ports.ml)),
    ("DB_PORT", settings.ports.postgres.to_string()),
    ("DB_USERNAME", ROLE.into()),
    ("DB_PASSWORD", secrets.database.clone()),
    ("DB_DATABASE_NAME", DATABASE.into()),
    // Une connexion oisive retient environ 24 Mo côté PostgreSQL.
    ("PGIDLE_TIMEOUT", "30".into()),
    ("REDIS_PORT", settings.ports.valkey.to_string()),
    ("REDIS_PASSWORD", secrets.valkey.clone()),
    ("VIPS_CONCURRENCY", "2".into()),
    ("FFMPEG_PATH", slashed(&ffmpeg.join("ffmpeg.exe"))),
    ("FFPROBE_PATH", slashed(&ffmpeg.join("ffprobe.exe"))),
    ("PG_BIN", slashed(&postgres)),
    ("VITRINE_ML", u8::from(ml).to_string()),
    // Le serveur coupe toute connexion venue d'ailleurs que de ces réseaux ou de cette machine.
    ("VITRINE_NEAR", firewall::near()),
    ("VITRINE_PUBLIC_URL", settings.web.public_url.trim_end_matches('/').into()),
    // Ailleurs que sur ces lecteurs, le serveur lit au plus juste et ne modifie ni n'efface jamais un original.
    ("VITRINE_LOCAL_DRIVES", drives::local()),
  ] {
    env.insert(name.into(), value.into());
  }
  // Facultatif, pour qui préfère figer la configuration d'Immich dans un fichier.
  let fixed = layout.dir("config").join("immich.json");
  if fixed.exists() {
    env.insert("IMMICH_CONFIG_FILE".into(), slashed(&fixed).into());
  }
  // Immich est modifié : sa licence demande d'en offrir les sources à chaque visiteur. Sa page d'aide y conduit, et
  // n'envoie plus aux auteurs d'Immich des pannes qui pourraient venir de nous.
  let served = layout.part("build").join("www");
  if let Some(sources) = SOURCES.into_iter().find(|name| served.join(name).exists()) {
    env.insert("IMMICH_THIRD_PARTY_SOURCE_URL".into(), format!("/{sources}").into());
  }
  env
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn events_are_told_apart_from_log_lines() {
    let ready = r#"@vitrine {"event":"ready","role":"api","port":2283,"maintenance":true}"#;
    assert_eq!(parse_event(ready), Some(Event::Ready { maintenance: true }));
    assert_eq!(parse_event(r#"@vitrine {"event":"ready"}"#), Some(Event::Ready { maintenance: false }));
    assert_eq!(parse_event(r#"@vitrine {"event":"opening","role":"api"}"#), Some(Event::Opening));
    assert_eq!(parse_event(r#"@vitrine {"event":"suspend","pid":12}"#), Some(Event::Suspend { pid: 12 }));
    let migration = r#"@vitrine {"event":"migration","role":"api","active":true}"#;
    assert_eq!(parse_event(migration), Some(Event::Migration { active: true }));
    assert_eq!(parse_event(r#"@vitrine {"event":"nouveau","x":1}"#), Some(Event::Unknown));
    assert_eq!(parse_event(r#"@vitrine {"event":"playback","active":true,"sessions":1}"#), Some(Event::Playback { active: true }));
    assert_eq!(parse_event(r#"@vitrine {"event":"requeued","count":3}"#), Some(Event::Requeued { error: None }));
    let changed = Event::Password { email: Some("a@b.fr".into()), login: true, error: None };
    assert_eq!(parse_event(r#"@vitrine {"event":"password","role":"api","email":"a@b.fr","login":true}"#), Some(changed));
    let refused = Event::Password { email: None, login: false, error: Some("no-admin".into()) };
    assert_eq!(parse_event(r#"@vitrine {"event":"password","role":"api","error":"no-admin"}"#), Some(refused));
    let Some(Event::Queues { counts }) = parse_event(r#"@vitrine {"event":"queues","active":2,"waiting":5}"#) else {
      panic!("événement non reconnu")
    };
    assert_eq!((counts["active"].as_u64(), counts["waiting"].as_u64()), (Some(2), Some(5)));
    let url = Some("http://127.0.0.1:2283/maintenance?token=abc".to_owned());
    let line = r#"@vitrine {"event":"maintenance","active":true,"url":"http://127.0.0.1:2283/maintenance?token=abc"}"#;
    assert_eq!(parse_event(line), Some(Event::Maintenance { url }));
    assert_eq!(parse_event(r#"[Nest] LOG {"event":"ready"}"#), None);
    assert_eq!(parse_event("@vitrine abîmé"), None);
  }
}