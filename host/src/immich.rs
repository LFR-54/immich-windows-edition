//! Immich processes: environment variables, commands and events (contract described in server/README.md).

use crate::layout::{Layout, slashed};
use crate::postgres::{self, DATABASE};
use crate::process::{Environment, environment};
use crate::secrets::Secrets;
use crate::settings::Settings;
use crate::{alias, drives, firewall, former};
use serde::Deserialize;
use std::ffi::OsString;
use std::path::PathBuf;

/// Immich itself asks to be restarted (settings, maintenance).
pub const EXIT_RESTART: u32 = 7;
/// Background jobs step aside during maintenance.
pub const EXIT_MAINTENANCE: u32 = 75;

/// Start of the output lines that carry an event.
pub const EVENT_MARK: &str = "@iwe ";
/// Archive of our sources, placed next to the website. The second name is that of the first versions.
const SOURCES: [&str; 2] = ["immich-windows-edition-sources.zip", former::SOURCES];

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "event", rename_all = "lowercase")]
pub enum Event {
  /// Its code is loaded: it opens its connections. Until then, there is nothing to close.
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
  /// Address that opens maintenance: kept in memory, never written to the drive.
  Maintenance {
    url: Option<String>,
  },
  /// The database changes version: not to be interrupted without a reason.
  Migration {
    active: bool,
  },
  /// Someone is watching a video converted on the fly, or has finished.
  Playback {
    active: bool,
  },
  /// Answer to the request to find lost jobs.
  Requeued {
    error: Option<String>,
  },
  /// Answer to a password change: the account, and whether it can now be used to sign in.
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
  serde_json::from_str(line.strip_prefix(EVENT_MARK).or_else(|| line.strip_prefix(former::EVENT_MARK))?).ok()
}

pub fn args(role: &str) -> Vec<OsString> {
  // Relative to the `server` folder, which is the current folder of the process.
  ["--import", "./windows/preload.mjs", "./windows/launch.mjs", role].map(OsString::from).to_vec()
}

/// Where the web interface listens.
#[derive(Clone, Copy)]
pub struct Door {
  pub port: u16,
  /// Open to the local network: to be granted only once the administrator has been created.
  pub lan: bool,
}

/// `ml`: our relay does hold the AI port; otherwise Immich would hand its previews to an unknown program.
pub fn env(layout: &Layout, settings: &Settings, secrets: &Secrets, role: &str, door: Door, ml: bool) -> Environment {
  let (binaries, ffmpeg) = (layout.part("postgres"), layout.part("ffmpeg"));
  let binaries = alias::plain(layout, &binaries, "postgres").unwrap_or(binaries).join("bin");
  let folders: [PathBuf; 2] = [layout.part("node"), ffmpeg.clone()];
  let mut env = environment(&layout.dir("tmp"), &folders);
  let api = role == "api";
  let host = if api && door.lan { "0.0.0.0" } else { "127.0.0.1" };
  // The heap of the web interface is bounded further down: it never processes images.
  let heap = if api { 384 } else { 768 };
  // Code already compiled, shipped with the version. Without it, Node writes it at its first stop, which then takes ten seconds.
  let compiled = Some(layout.part("v8")).filter(|folder| folder.exists()).unwrap_or_else(|| layout.dir("tmp").join("v8"));
  for (name, value) in [
    ("NODE_OPTIONS", format!("--max-old-space-size={heap} --v8-pool-size=2")),
    ("NODE_COMPILE_CACHE", compiled.to_string_lossy().into_owned()),
    ("NODE_COMPILE_CACHE_PORTABLE", "1".into()),
    // Reading on a remote drive holds a thread for as long as the network takes: with the four original threads, a few
    // photos opened at the same time would make every thumbnail wait.
    ("UV_THREADPOOL_SIZE", "8".into()),
    ("IMMICH_HOST", host.into()),
    ("IMMICH_PORT", door.port.to_string()),
    ("IMMICH_BUILD_DATA", slashed(&layout.part("build"))),
    ("IMMICH_MEDIA_LOCATION", slashed(&layout.dir("media"))),
    ("IMMICH_MACHINE_LEARNING_URL", format!("http://127.0.0.1:{}", settings.ports.ml)),
    ("DB_PORT", settings.ports.postgres.to_string()),
    ("DB_USERNAME", postgres::role(&layout.version).into()),
    ("DB_PASSWORD", secrets.database.clone()),
    ("DB_DATABASE_NAME", DATABASE.into()),
    // An idle connection holds about 24 MB on the PostgreSQL side.
    ("PGIDLE_TIMEOUT", "30".into()),
    ("REDIS_PORT", settings.ports.valkey.to_string()),
    ("REDIS_PASSWORD", secrets.valkey.clone()),
    ("VIPS_CONCURRENCY", "2".into()),
    ("FFMPEG_PATH", slashed(&ffmpeg.join("ffmpeg.exe"))),
    ("FFPROBE_PATH", slashed(&ffmpeg.join("ffprobe.exe"))),
    ("PG_BIN", slashed(&binaries)),
    ("IWE_ML", u8::from(ml).to_string()),
    // The server cuts any connection that comes from elsewhere than these networks or this computer.
    ("IWE_NEAR", firewall::near()),
    ("IWE_PUBLIC_URL", settings.web.public_url.trim_end_matches('/').into()),
    // Anywhere but on these drives, the server reads as little as it can and never changes or erases an original.
    ("IWE_LOCAL_DRIVES", drives::local()),
  ] {
    env.insert(name.into(), value.into());
  }
  // Half of the space at which Immich pauses: beyond, a photo is refused rather than stopping the database.
  env.insert("IWE_RESERVE_MB".into(), (settings.limits.min_disk_mb / 2).to_string().into());
  if let Some(folder) = &settings.store.folder {
    env.insert("IWE_STORE".into(), slashed(folder).into());
    env.insert("IWE_STORE_ID".into(), (&settings.store.id).into());
  }
  // Optional, for those who prefer to fix Immich's configuration in a file.
  let fixed = layout.dir("config").join("immich.json");
  if fixed.exists() {
    env.insert("IMMICH_CONFIG_FILE".into(), slashed(&fixed).into());
  }
  // Immich is modified: its license asks to offer its sources to every visitor. Its help page leads there, and
  // no longer sends Immich's authors failures that could come from us.
  let served = layout.part("build").join("www");
  if let Some(sources) = SOURCES.into_iter().find(|name| served.join(name).exists()) {
    env.insert("IMMICH_THIRD_PARTY_SOURCE_URL".into(), format!("/{sources}").into());
  }
  if former::spoken_by(&layout.version) {
    former::translate(&mut env);
  }
  env
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn events_are_told_apart_from_log_lines() {
    let ready = r#"@iwe {"event":"ready","role":"api","port":2283,"maintenance":true}"#;
    assert_eq!(parse_event(ready), Some(Event::Ready { maintenance: true }));
    assert_eq!(parse_event(r#"@iwe {"event":"ready"}"#), Some(Event::Ready { maintenance: false }));
    assert_eq!(parse_event(r#"@iwe {"event":"opening","role":"api"}"#), Some(Event::Opening));
    assert_eq!(parse_event(r#"@iwe {"event":"suspend","pid":12}"#), Some(Event::Suspend { pid: 12 }));
    let migration = r#"@iwe {"event":"migration","role":"api","active":true}"#;
    assert_eq!(parse_event(migration), Some(Event::Migration { active: true }));
    assert_eq!(parse_event(r#"@iwe {"event":"nouveau","x":1}"#), Some(Event::Unknown));
    assert_eq!(parse_event(r#"@iwe {"event":"playback","active":true,"sessions":1}"#), Some(Event::Playback { active: true }));
    assert_eq!(parse_event(r#"@iwe {"event":"requeued","count":3}"#), Some(Event::Requeued { error: None }));
    let changed = Event::Password { email: Some("a@b.fr".into()), login: true, error: None };
    assert_eq!(parse_event(r#"@iwe {"event":"password","role":"api","email":"a@b.fr","login":true}"#), Some(changed));
    let refused = Event::Password { email: None, login: false, error: Some("no-admin".into()) };
    assert_eq!(parse_event(r#"@iwe {"event":"password","role":"api","error":"no-admin"}"#), Some(refused));
    let Some(Event::Queues { counts }) = parse_event(r#"@iwe {"event":"queues","active":2,"waiting":5}"#) else {
      panic!("event not recognized")
    };
    assert_eq!((counts["active"].as_u64(), counts["waiting"].as_u64()), (Some(2), Some(5)));
    let url = Some("http://127.0.0.1:2283/maintenance?token=abc".to_owned());
    let line = r#"@iwe {"event":"maintenance","active":true,"url":"http://127.0.0.1:2283/maintenance?token=abc"}"#;
    assert_eq!(parse_event(line), Some(Event::Maintenance { url }));
    assert_eq!(parse_event(r#"[Nest] LOG {"event":"ready"}"#), None);
    assert_eq!(parse_event("@iwe abîmé"), None);
    assert_eq!(parse_event(r#"@vitrine {"event":"opening","role":"api"}"#), Some(Event::Opening));
  }
}