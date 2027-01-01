//! Update: the new version is tried on the data, the old one comes back by itself if it fails.
//!
//! `install.json` says where things stand. Each step can be cut short without losing or mixing data:
//! 1. `pending`: a version waits next to the current one, nothing has changed;
//! 2. the database is copied to `db.avant`;
//! 3. `trial`: the new version is active, on trial;
//! 4. successful trial: `trial` is removed, then the copy erased. Failed or interrupted trial: the copy takes its place back.

use crate::access::create_private_dir;
use crate::backup::check_space;
use crate::language::pick;
use crate::layout::{Install, Layout};
use crate::process::{FIRST_RUN, Launch, environment};
use crate::{files, json, valkey};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const FILE: &str = "install.json";
const COPY: &str = "db.avant";
const COPYING: &str = "db.avant.partiel";
const FAILED: &str = "db.echec";
const MARGIN: u64 = 500 << 20;

/// Files without which a version cannot start.
const REQUIRED: &[&str] = &[
  "node/node.exe",
  "server/windows/launch.mjs",
  "server/bootstrap.sql",
  "build/www/index.html",
  "postgres/bin/postgres.exe",
  "valkey/valkey-server.exe",
  "ffmpeg/ffmpeg.exe",
];

pub fn load(root: &Path) -> io::Result<Install> {
  Ok(json::load(&root.join(FILE))?.unwrap_or_default())
}

fn save(root: &Path, install: &Install) -> io::Result<()> {
  json::save(&root.join(FILE), install)
}

fn change(root: &Path, change: impl FnOnce(&mut Install)) -> io::Result<()> {
  let mut install = load(root)?;
  change(&mut install);
  save(root, &install)
}

/// Cancels an update request that has changed nothing.
pub fn abandon(root: &Path) -> io::Result<()> {
  change(root, |install| install.pending = None)
}

/// Refuses a version that is incomplete, or whose database could not read the current data.
pub fn check(layout: &Layout, version: &str) -> io::Result<()> {
  if version.is_empty() || version.contains(['/', '\\', ':']) || version.starts_with('.') {
    return Err(io::Error::other(pick("nom de version refusé", "version name rejected")));
  }
  if version == layout.version {
    return Err(io::Error::other(say!(
      "la version {version} est déjà en place",
      "version {version} is already in place",
    )));
  }
  let target = Layout { version: version.into(), ..layout.clone() };
  let folder = target.root.join("versions").join(version);
  if let Some(missing) = REQUIRED.iter().find(|name| !folder.join(name).exists()) {
    return Err(io::Error::other(say!(
      "la version {version} est incomplète : {missing} manque",
      "version {version} is incomplete: {missing} is missing",
    )));
  }
  let Ok(current) = fs::read_to_string(layout.dir("db").join("PG_VERSION")) else { return Ok(()) };
  let answer = Launch {
    program: target.part("postgres").join("bin").join("postgres.exe"),
    args: vec!["--version".into()],
    folder: &layout.data,
    env: environment(&layout.dir("tmp"), &[]),
    jobs: &[],
    low_priority: false,
  }
  .run(FIRST_RUN)?;
  // "postgres (PostgreSQL) 19.0"
  let major = answer.split_whitespace().last().and_then(|text| text.split('.').next()).unwrap_or_default();
  if major != current.trim() {
    return Err(io::Error::other(say!(
      "la version {version} utilise PostgreSQL {major}, vos données PostgreSQL {} : ce passage n'est pas encore automatique",
      "version {version} uses PostgreSQL {major}, your data PostgreSQL {}: this change is not automatic yet",
      current.trim(),
    )));
  }
  Ok(())
}

/// Copies the stopped database. A copy of files goes back to exactly the same state, without rebuilding anything.
pub fn set_aside(layout: &Layout) -> io::Result<()> {
  let (base, copy, copying) = (layout.dir("db"), layout.dir(COPY), layout.dir(COPYING));
  remove(&copying)?;
  remove(&copy)?;
  check_space(&layout.data, size(&base)? + MARGIN)?;
  copy_tree(&base, &copying)?;
  files::rename(&copying, &copy)
}

/// The new version becomes active, on trial.
pub fn begin(root: &Path, version: &str) -> io::Result<()> {
  change(root, |install| {
    install.previous = Some(std::mem::replace(&mut install.current, version.into()));
    install.pending = None;
    install.trial = true;
  })
}

/// The trial has succeeded. On return, the decision is on the drive: the server can accept new photos.
pub fn confirm(root: &Path) -> io::Result<()> {
  change(root, |install| install.trial = false)
}

/// Puts back the version and the database from before the trial. Can be replayed after a cut.
pub fn roll_back(layout: &Layout) -> io::Result<String> {
  let install = load(&layout.root)?;
  let previous = install.previous.filter(|_| install.trial).ok_or_else(|| io::Error::other(pick(
    "aucune version à remettre",
    "no version to go back to",
  )))?;
  let (base, copy, failed) = (layout.dir("db"), layout.dir(COPY), layout.dir(FAILED));
  // Without a copy, the original database has already taken its place back during an interrupted return.
  if copy.exists() {
    if base.exists() {
      remove(&failed)?;
      files::rename(&base, &failed)?;
    }
    files::rename(&copy, &base)?;
  }
  // Jobs written by the other version would not be understood.
  valkey::forget(layout)?;
  change(&layout.root, |install| {
    (install.current, install.previous) = (previous.clone(), None);
    install.trial = false;
  })?;
  let _ = remove(&failed);
  Ok(previous)
}

/// At startup: finishes what a cut left undone. Returns the version put back, if there is one.
pub fn recover(layout: &mut Layout) -> io::Result<Option<String>> {
  if load(&layout.root)?.trial {
    let version = roll_back(layout)?;
    let failed = std::mem::replace(&mut layout.version, version);
    return Ok(Some(failed));
  }
  if [COPY, COPYING, FAILED].iter().any(|name| layout.dir(name).exists()) {
    clean(layout)?;
  }
  Ok(None)
}

/// Erases the copy of the database and the versions that are too old.
pub fn clean(layout: &Layout) -> io::Result<()> {
  for name in [COPY, COPYING, FAILED] {
    remove(&layout.dir(name))?;
  }
  let install = load(&layout.root)?;
  let kept = [Some(&install.current), install.previous.as_ref(), install.pending.as_ref()];
  for entry in fs::read_dir(layout.root.join("versions"))?.flatten() {
    if !kept.iter().flatten().any(|version| entry.file_name() == version.as_str()) {
      remove(&entry.path())?;
    }
  }
  Ok(())
}

/// Erases a folder if it exists, without following the links it contains.
fn remove(path: &Path) -> io::Result<()> {
  match files::remove_dir_all(path) {
    Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
    _ => Ok(()),
  }
}

fn walk(folder: &Path, visit: &mut impl FnMut(PathBuf, bool) -> io::Result<()>) -> io::Result<()> {
  for entry in fs::read_dir(folder)? {
    let entry = entry?;
    let inside = entry.file_type()?.is_dir();
    visit(entry.path(), inside)?;
    if inside {
      walk(&entry.path(), visit)?;
    }
  }
  Ok(())
}

fn size(folder: &Path) -> io::Result<u64> {
  let mut total = 0;
  walk(folder, &mut |path, inside| {
    if !inside {
      total += fs::metadata(path)?.len();
    }
    Ok(())
  })?;
  Ok(total)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
  create_private_dir(to)?;
  walk(from, &mut |path, inside| {
    let target = to.join(path.strip_prefix(from).map_err(io::Error::other)?);
    if inside {
      return fs::create_dir(target);
    }
    fs::copy(&path, &target)?;
    // Written to the drive before being declared usable.
    fs::File::options().write(true).open(&target)?.sync_all()
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  struct Bench(Layout);

  impl Bench {
    /// Version A in place, version B next to it, database with the content "A".
    fn new(name: &str) -> Self {
      let root = std::env::temp_dir().join(format!("vitrine-maj-{name}-{}", std::process::id()));
      let _ = fs::remove_dir_all(&root);
      let layout = Layout { data: root.join("données"), root, version: "A".into() };
      for version in ["A", "B", "ancienne"] {
        fs::create_dir_all(layout.root.join("versions").join(version)).unwrap();
      }
      fs::create_dir_all(layout.dir("db").join("base/1")).unwrap();
      fs::create_dir_all(layout.dir("queue")).unwrap();
      fs::create_dir_all(layout.dir("config")).unwrap();
      fs::write(layout.dir("db").join("base/1/table"), "A").unwrap();
      save(&layout.root, &Install { current: "A".into(), pending: Some("B".into()), ..Default::default() }).unwrap();
      Self(layout)
    }

    fn base(&self) -> String {
      fs::read_to_string(self.0.dir("db").join("base/1/table")).unwrap()
    }

    fn write_base(&self, text: &str) {
      fs::write(self.0.dir("db").join("base/1/table"), text).unwrap();
    }

    fn versions(&self) -> Vec<String> {
      let mut names: Vec<String> =
        fs::read_dir(self.0.root.join("versions")).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
      names.sort();
      names
    }

    fn leftovers(&self) -> bool {
      [COPY, COPYING, FAILED].iter().any(|name| self.0.dir(name).exists())
    }

    fn trial(&mut self) {
      set_aside(&self.0).unwrap();
      begin(&self.0.root, "B").unwrap();
      self.0.version = "B".into();
      self.write_base("B");
    }

    fn relaunch(&mut self) -> Option<String> {
      self.0.version = load(&self.0.root).unwrap().current;
      recover(&mut self.0).unwrap()
    }
  }

  impl Drop for Bench {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0.root);
    }
  }

  #[test]
  fn a_successful_update_keeps_one_previous_version() {
    let mut bench = Bench::new("success");
    bench.trial();
    // Cut right after the confirmation: the cleanup is done at the next start.
    confirm(&bench.0.root).unwrap();
    assert_eq!(bench.relaunch(), None);
    assert_eq!((bench.base().as_str(), bench.0.version.as_str()), ("B", "B"));
    assert_eq!(bench.versions(), ["A", "B"]);
    assert!(!bench.leftovers());
  }

  #[test]
  fn a_failed_or_interrupted_trial_restores_everything() {
    // Cuts in a row: during the trial, then between each step of the return.
    for step in 0..4 {
      let mut bench = Bench::new(&format!("cut-{step}"));
      bench.trial();
      if step >= 1 {
        fs::rename(bench.0.dir("db"), bench.0.dir(FAILED)).unwrap();
      }
      if step >= 2 {
        fs::rename(bench.0.dir(COPY), bench.0.dir("db")).unwrap();
      }
      if step >= 3 {
        fs::remove_dir_all(bench.0.dir("queue")).unwrap();
      }
      assert_eq!(bench.relaunch().as_deref(), Some("B"), "step {step}");
      assert_eq!((bench.base().as_str(), bench.0.version.as_str()), ("A", "A"), "step {step}");
      assert_eq!(bench.relaunch(), None);
      assert!(!bench.leftovers(), "step {step}");
      assert!(!bench.0.dir("queue").exists() && valkey::forgotten(&bench.0).exists(), "step {step}");
    }
  }

  #[test]
  fn a_version_installed_during_a_trial_waits_behind_the_rollback() {
    let mut bench = Bench::new("relay");
    bench.trial();
    // The installer closes the host in the middle of B's trial, then places C.
    fs::create_dir_all(bench.0.root.join("versions").join("C")).unwrap();
    change(&bench.0.root, |install| install.pending = Some("C".into())).unwrap();
    assert_eq!(bench.relaunch().as_deref(), Some("B"));
    assert_eq!((bench.base().as_str(), bench.0.version.as_str()), ("A", "A"));
    assert_eq!(load(&bench.0.root).unwrap().pending.as_deref(), Some("C"));
    clean(&bench.0).unwrap();
    assert_eq!(bench.versions(), ["A", "C"]);
  }

  #[test]
  fn a_cut_before_the_trial_changes_nothing() {
    let mut bench = Bench::new("before");
    fs::create_dir_all(bench.0.dir(COPYING).join("base")).unwrap();
    assert_eq!(bench.relaunch(), None);
    assert!(!bench.leftovers());
    set_aside(&bench.0).unwrap();
    bench.write_base("A2");
    assert_eq!(bench.relaunch(), None);
    // The active database is the one that counts as long as the trial has not started.
    assert_eq!((bench.base().as_str(), bench.0.version.as_str()), ("A2", "A"));
    assert_eq!(load(&bench.0.root).unwrap().pending.as_deref(), Some("B"));
    assert!(bench.versions().contains(&"B".to_owned()));
  }

  #[test]
  fn an_incomplete_or_dangerous_version_is_refused() {
    let bench = Bench::new("refusal");
    for version in ["", "..", r"..\B", "A", "absente", "B"] {
      assert!(check(&bench.0, version).is_err(), "{version}");
    }
    assert!(check(&bench.0, "B").unwrap_err().to_string().contains("incomplète"));
  }

  #[test]
  fn removing_a_version_never_follows_its_links() {
    let bench = Bench::new("links");
    let outside = bench.0.root.join("elsewhere");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("precious"), "x").unwrap();
    let link = bench.0.root.join("versions").join("ancienne").join("node");
    crate::files::tests::link(&link, &outside);
    assert!(link.join("precious").exists());
    clean(&bench.0).unwrap();
    assert!(!link.exists() && outside.join("precious").exists());
  }
}
