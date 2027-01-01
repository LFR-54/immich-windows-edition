//! Emplacement du programme et des données.
//!
//! ```text
//! <programme>\  ImmichWindowsEdition.exe  install.json  versions\4.0.1.1\{node,server,build,postgres,…}
//! <données>\    config\ db\ queue\ media\ logs\ backups\ tmp\
//! ```

use crate::language::pick;
use crate::{access, digest, json, product};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Install {
  /// Version active, nom d'un sous-dossier de `versions`.
  pub current: String,
  /// Version précédente, gardée au cas où.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub previous: Option<String>,
  /// Version posée par l'installateur, à essayer au prochain lancement.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub pending: Option<String>,
  /// La version active est à l'essai : sans confirmation, la précédente revient.
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub trial: bool,
  /// Dossier de données choisi à l'installation.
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

  /// Dossier d'un composant de la version active.
  pub fn part(&self, name: &str) -> PathBuf {
    self.root.join("versions").join(&self.version).join(name)
  }

  pub fn dir(&self, name: &str) -> PathBuf {
    self.data.join(name)
  }

  pub fn config_file(&self) -> PathBuf {
    self.dir("config").join(format!("{}.json", product::ID))
  }

  pub fn secrets_file(&self) -> PathBuf {
    self.dir("config").join("secrets.json")
  }

  /// Chaque dossier est privé, même quand celui des données existait déjà et que d'autres comptes le lisent.
  pub fn create_dirs(&self) -> io::Result<()> {
    access::private_dir(&self.data)?;
    for name in ["config", "queue", "media", "logs", "backups", "tmp"] {
      access::private_dir(&self.dir(name))?;
    }
    Ok(())
  }

  /// Identifiant court et stable d'une installation : deux dossiers de données ne se gênent jamais.
  pub fn instance(&self) -> String {
    let text = self.data.to_string_lossy().to_lowercase().replace('/', "\\");
    format!("{}-{:016x}", product::ID, digest::of(text.trim_end_matches('\\').as_bytes()))
  }
}

/// Chemin au format attendu par Immich, PostgreSQL et Valkey.
pub fn slashed(path: &Path) -> String {
  path.to_string_lossy().replace('\\', "/")
}