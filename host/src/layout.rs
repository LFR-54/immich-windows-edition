//! Location of the program and the data.
//!
//! ```text
//! <program>\  ImmichWindowsEdition.exe  install.json  versions\4.0.1.1\{node,server,build,postgres,…}
//! <data>\     config\ db\ queue\ media\ logs\ backups\ tmp\
//! ```

use crate::language::pick;
use crate::{access, digest, json, product};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

/// Settings of the program, in `config`.
pub const SETTINGS: &str = "settings.json";

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Install {
  /// Active version, name of a subfolder of `versions`.
  pub current: String,
  /// Previous version, kept just in case.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub previous: Option<String>,
  /// Version placed by the installer, to try at the next start.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub pending: Option<String>,
  /// The active version is on trial: without confirmation, the previous one comes back.
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub trial: bool,
  /// Data folder chosen at installation.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub data: Option<PathBuf>,
}

#[derive(Clone)]
pub struct Layout {
  pub root: PathBuf,
  pub data: PathBuf,
  pub version: String,
}

impl Layout {
  pub fn find(root: Option<PathBuf>, data: Option<PathBuf>) -> io::Result<Self> {
    let root = match root {
      Some(root) => std::path::absolute(root)?,
      None => std::env::current_exe()?.parent().unwrap_or(Path::new(".")).to_owned(),
    };
    let install: Install = json::load(&root.join("install.json"))?.unwrap_or_default();
    let data = match data.or(install.data) {
      Some(data) => std::path::absolute(data)?,
      None => {
        let base = std::env::var_os("LOCALAPPDATA").ok_or_else(|| io::Error::other(pick(
          "LOCALAPPDATA absent",
          "LOCALAPPDATA is missing",
        )))?;
        Path::new(&base).join(product::NAME)
      }
    };
    Ok(Self { root, data, version: install.current })
  }

  /// Folder of a component of the active version.
  pub fn part(&self, name: &str) -> PathBuf {
    self.root.join("versions").join(&self.version).join(name)
  }

  pub fn dir(&self, name: &str) -> PathBuf {
    self.data.join(name)
  }

  pub fn config_file(&self) -> PathBuf {
    self.dir("config").join(SETTINGS)
  }

  pub fn secrets_file(&self) -> PathBuf {
    self.dir("config").join("secrets.json")
  }

  /// Each folder is private, even when the data folder already existed and other accounts can read it.
  pub fn create_dirs(&self) -> io::Result<()> {
    access::private_dir(&self.data)?;
    for name in ["config", "queue", "media", "logs", "backups", "tmp"] {
      access::private_dir(&self.dir(name))?;
    }
    Ok(())
  }

  /// Short and stable identifier of an installation: two data folders never get in each other's way.
  pub fn instance(&self) -> String {
    instance_of(product::ID, &self.data)
  }
}

/// Identifier of a data folder, after `name`.
pub fn instance_of(name: &str, data: &Path) -> String {
  let text = data.to_string_lossy().to_lowercase().replace('/', "\\");
  format!("{name}-{:016x}", digest::of(text.trim_end_matches('\\').as_bytes()))
}

/// Path in the form Immich, PostgreSQL and Valkey expect.
pub fn slashed(path: &Path) -> String {
  path.to_string_lossy().replace('\\', "/")
}