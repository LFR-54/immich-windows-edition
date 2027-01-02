//! Upkeep: backups, restores and updates.

use super::storage::{call_back_notes, is_idle};
use super::{IMPATIENCE, Order, PATIENCE, Shared, Stack, lock};
use crate::backup::{self, Reason};
use crate::language::pick;
use crate::postgres::Postgres;
use crate::settings::{Copy, Settings, Store};
use crate::status::{Phase, Plan, Status};
use crate::{copies, files, former, logs, machine, reset, store, update, valkey};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The migrations of a large library can be long.
const TRIAL: Duration = Duration::from_secs(1800);
/// Nothing heavy in the minutes after sign-in.
pub(super) const SETTLE: Duration = Duration::from_secs(600);
/// Time left for the backup folder to answer, when the server is waiting for what comes next.
const ANSWER: Duration = Duration::from_secs(60);
/// A photo just sent may still be changing folders: a backup lets Immich finish, if that is quick.
const CALM: Duration = Duration::from_secs(60);
/// The daily backup can wait longer, in minutes.
const LATE: i64 = 120;
/// First version whose server looks for its files in the remote storage.
const WITH_STORE: &str = "4.0.1.1";

impl Stack {
  // ----- Backups -----

  /// Asks for the date of the last backup. The folder may be on a drive that no longer answers: the icon and the
  /// server do not wait for it.
  pub(super) fn ask_backups(&mut self) {
    self.asked = Some(Instant::now());
    let (shared, folder) = (self.shared.clone(), self.backed_to.clone());
    let work = move || {
      let last = backup::last(&folder);
      shared.send(Order::BackupKnown(folder, last));
    };
    let _ = std::thread::Builder::new().name("liste".into()).stack_size(256 << 10).spawn(work);
  }

  pub(super) fn backup_known(&mut self, folder: &Path, last: Option<String>) {
    if folder == self.backed_to {
      self.asked = None;
      // A backup may have finished in the meantime.
      self.shared.update(|status| status.backup.last = status.backup.last.take().or(last));
    }
  }

  /// After a change of settings: what we knew of the old folder says nothing about the new one.
  pub(super) fn follow_backups(&mut self) {
    let chosen = backup::folder(&self.layout, &self.shared.settings());
    if self.backed_to != chosen {
      (self.backed_to, self.last_attempt) = (chosen, None);
      self.shared.update(|status| (status.backup.last, status.backup.error) = (None, None));
      self.ask_backups();
    }
  }

  /// True while the date of the last backup is awaited: neither the next one nor the copy can be decided.
  pub(super) fn awaits_backups(&self) -> bool {
    self.asked.is_some_and(|asked| asked.elapsed() < ANSWER)
  }

  /// True if the backup of the day is still to be made. After a failure, the next try waits for the next day or for a request
  /// from the user.
  pub(super) fn owes_backup(&self, status: &Status) -> bool {
    let settings = self.shared.settings().backup;
    let due = |last: Option<&str>| backup::due(&logs::timestamp(), &settings.time, last);
    settings.daily && due(status.backup.last.as_deref()) && due(self.last_attempt.as_deref())
  }

  /// Starts the daily backup at its time.
  pub(super) fn plan_backup(&mut self) {
    let status = self.shared.status();
    if !self.settled(&status) || status.backup.running || self.awaits_backups() || !self.owes_backup(&status) {
      return;
    }
    let time = self.shared.settings().backup.time;
    if status.paused.is_some() || is_idle(&status) || backup::lateness(&logs::timestamp(), &time).is_none_or(|late| late >= LATE) {
      self.back_up(Reason::Daily);
    }
  }

  /// Exports the database without stopping the server, on a separate thread.
  pub(super) fn back_up(&mut self, reason: Reason) {
    let Some(running) = self.running.as_mut().filter(|running| running.api.is_some()) else {
      self.shared.tell(false, pick(
        "Démarrez le serveur avant de sauvegarder.",
        "Start the server before making a backup.",
      ));
      return;
    };
    if std::mem::replace(&mut running.backing_up, true) {
      return;
    }
    self.last_attempt = Some(logs::timestamp());
    let (shared, layout, root) = (self.shared.clone(), self.layout.clone(), running.root.clone());
    let (secrets, settings) = (running.secrets.clone(), self.shared.settings());
    let port = running.settings.ports.postgres;
    self.shared.update(|status| status.backup.running = true);
    let folder = backup::folder(&layout, &settings);
    let target = folder.clone();
    let work = move || {
      let (end, busy) = (Instant::now() + CALM, |status: Status| status.paused.is_none() && !is_idle(&status));
      while Instant::now() < end && busy(shared.status()) {
        std::thread::sleep(Duration::from_secs(1));
      }
      let alone = lock(&shared.backups);
      let result = Postgres::new(&layout, port, &secrets, &[&root])
        .and_then(|postgres| backup::create(&postgres, &folder, reason))
        .and_then(|name| rotate(&shared, &folder, settings.backup.keep, &name).map(|()| name));
      drop(alone);
      shared.send(Order::BackupDone(folder, result.map_err(|error| error.to_string())));
    };
    if let Err(error) = std::thread::Builder::new().name("sauvegarde".into()).spawn(work) {
      self.backed_up(&target, Err(error.to_string()));
    }
  }

  pub(super) fn backed_up(&mut self, folder: &Path, result: Result<String, String>) {
    if let Some(running) = self.running.as_mut() {
      running.backing_up = false;
    }
    self.copy_again |= self.copying.is_some();
    if folder != self.backed_to {
      // The folder changed during the backup: the next one will go to the new folder.
      self.shared.log.note(&say!("sauvegarde faite dans l'ancien dossier, {}", "backup made in the previous folder, {}", folder.display()));
      self.shared.update(|status| status.backup.running = false);
      return;
    }
    if let Err(error) = &result {
      self.shared.tell(false, &say!("Sauvegarde impossible : {error}", "Backup failed: {error}"));
    }
    self.shared.update(|status| {
      status.backup.running = false;
      match result {
        Ok(name) => {
          self.shared.log.note(&say!("sauvegarde terminée : {name}", "backup finished: {name}"));
          (status.backup.last, status.backup.error) = (Some(logs::timestamp()), None);
        }
        Err(error) => status.backup.error = Some(error),
      }
    });
  }

  // ----- Restore -----

  pub(super) fn restore(&mut self, name: &str, database: bool, settings: bool, replace: bool) {
    let shared = self.shared.clone();
    let Ok(alone) = shared.backups.try_lock() else {
      shared.tell(false, pick(
        "Une autre opération sur les sauvegardes est en cours : attendez qu'elle finisse.",
        "Another backup operation is in progress: wait for it to finish.",
      ));
      return;
    };
    shared.update(|status| (status.blocked_restore, status.blocked_settings) = (None, settings));
    let folder = backup::folder(&self.layout, &shared.settings());
    let failed = |error: io::Error| shared.tell(false, &say!(
      "Restauration impossible : {error}. Vos données sont inchangées.",
      "Restore failed: {error}. Your data is unchanged.",
    ));
    let (path, wanted) = match self.usable(name, database, settings) {
      Ok(chosen) => chosen,
      // Refused beforehand: the server, if it is running, goes on.
      Err(error) => return failed(error),
    };
    match self.try_restore(name, &path, database, wanted, replace) {
      Ok(text) => shared.tell(true, &text),
      Err(error) => {
        self.stop(IMPATIENCE);
        failed(error);
      }
    }
    drop(alone);
    self.tidy_safety(folder, name);
    self.follow_folders();
    self.start();
  }

  /// Removes the extra safety copies, except `name`, which has just been used. They are read first: the server does not wait.
  fn tidy_safety(&self, folder: PathBuf, name: &str) {
    let (shared, name) = (self.shared.clone(), name.to_owned());
    let work = move || {
      let _alone = lock(&shared.backups);
      let _ = rotate(&shared, &folder, usize::MAX, &name);
    };
    let _ = std::thread::Builder::new().name("rangement".into()).spawn(work);
  }

  /// Folder of a backup that is intact and readable by this version, and its settings if they are asked for.
  fn usable(&self, name: &str, database: bool, settings: bool) -> io::Result<(PathBuf, Option<Settings>)> {
    let folder = backup::folder(&self.layout, &self.shared.settings());
    backup::check_answer(&folder, ANSWER)?;
    let (path, manifest) = backup::verify(&folder, name)?;
    if database && newer(&manifest.version, &self.layout.version) {
      return Err(io::Error::other(say!(
        "cette sauvegarde vient de la version {}, plus récente que celle-ci",
        "this backup comes from version {}, newer than this one",
        manifest.version,
      )));
    }
    let wanted = if settings { Some(backup::settings(&path)?) } else { None };
    Ok((path, wanted.map(|wanted| self.fitted(wanted))))
  }

  /// Settings of a backup, perhaps made on another computer: a folder that does not suit this one is not taken over.
  fn fitted(&self, mut wanted: Settings) -> Settings {
    // A backup without a language does not change the one being read.
    wanted.language = wanted.language.or(self.shared.settings().language);
    if backup::suitable(wanted.backup.folder.as_deref()).is_err() {
      wanted.backup.folder = None;
    }
    // The photos are where they are: a backup made before or after the choice of a remote storage does not move them.
    let current = self.shared.settings().store;
    wanted.store.returning = false;
    if current.folder.is_some() {
      wanted.store = current;
    } else if wanted.store.folder.as_ref().is_some_and(|folder| store::suitable(&self.layout, &wanted, folder).is_err()) {
      wanted.store = Store::default();
    }
    if copies::suitable(&self.layout, &wanted).is_err() {
      wanted.copy = Copy::default();
    }
    wanted
  }

  /// Returns the report to show. If something fails, the data is as it was before.
  fn try_restore(&mut self, name: &str, path: &Path, database: bool, wanted: Option<Settings>, replace: bool) -> io::Result<String> {
    self.stop(PATIENCE);
    let mut without_media = false;
    if database {
      self.plan(Plan::Restore, "backup");
      let aside = self.protect_base(name, replace)?;
      self.reach("restore");
      self.step(Phase::Starting, pick("restauration de la sauvegarde", "restoring the backup"));
      // Waiting jobs are erased first: one of them could delete a file that the backup knows.
      let restored = valkey::forget(&self.layout).and_then(|()| {
        let (finder, log) = (self.finder(), &self.shared.log);
        self.with_base(|postgres| postgres.restore(&path.join(backup::DUMP), &finder, &|text| log.note(text)))
      });
      self.stop(PATIENCE);
      if let Err(error) = restored {
        aside.map_or(Ok(()), |aside| self.put_base_back(&aside))?;
        return Err(error);
      }
      without_media = mark_media(&self.layout.dir("media"))?;
    }
    let mut unchanged = None;
    if let Some(wanted) = wanted {
      let _changing = lock(&self.shared.changing);
      match backup::restore_settings(&self.layout, path, &wanted) {
        Ok(()) => self.shared.adopt(wanted),
        Err(error) if database => unchanged = Some(error),
        Err(error) => return Err(error),
      }
    }
    if database && self.shared.settings().store.folder.is_some() {
      // The photos are in the remote storage, and not in the old data folder.
      without_media = false;
      call_back_notes(&self.layout)?;
    }
    // Written last: the settings put back may have changed the language.
    let mut text = String::from(pick("La sauvegarde a été remise en place.", "The backup has been restored."));
    if without_media {
      text += pick(
        " Les photos envoyées à Immich n'en font pas partie : recopiez le dossier « media » de l'ancienne installation.",
        " Photos uploaded to Immich are not part of it: copy the “media” folder from the old installation.",
      );
    }
    if let Some(error) = unchanged {
      text += &say!(" Les réglages, eux, sont restés les mêmes : {error}.", " The settings, however, are unchanged: {error}.");
    }
    Ok(text)
  }

  /// Puts the current database in a safe place before replacing it.
  ///
  /// If it cannot be backed up, nothing happens without the user's explicit consent (`replace`):
  /// it is then kept in a neighboring folder, whose name is returned.
  fn protect_base(&mut self, name: &str, replace: bool) -> io::Result<Option<String>> {
    self.step(Phase::Starting, pick("sauvegarde de la base actuelle", "backing up the current database"));
    let Err(error) = self.open_base().and_then(|()| self.safety_copy()) else { return Ok(None) };
    if self.cancelled() {
      return Err(io::Error::other(pick("opération interrompue", "operation interrupted")));
    }
    if !replace {
      self.shared.update(|status| status.blocked_restore = Some(name.into()));
      return Err(io::Error::other(say!(
        "la base actuelle ne peut pas être sauvegardée avant d'être remplacée ({error})",
        "the current database cannot be backed up before being replaced ({error})",
      )));
    }
    backup::check_space(&self.layout.data, 2 << 30)?;
    self.stop(IMPATIENCE);
    let aside = unreadable_name();
    self.shared.log.note(&say!(
      "base actuelle non sauvegardée ({error}), gardée dans {aside}",
      "current database not backed up ({error}), kept in {aside}",
    ));
    if self.layout.dir("db").exists() {
      files::rename(&self.layout.dir("db"), &self.layout.dir(&aside))?;
    }
    let opened = fs::remove_file(self.created_file()).or_else(|error| match error.kind() {
      io::ErrorKind::NotFound => Ok(()),
      _ => Err(error),
    });
    if let Err(error) = opened.and_then(|()| self.open_base()) {
      self.stop(IMPATIENCE);
      self.put_base_back(&aside)?;
      return Err(error);
    }
    Ok(Some(aside))
  }

  /// Cancels `protect_base`: the temporary database, just created, gives way to the old one.
  fn put_base_back(&self, aside: &str) -> io::Result<()> {
    let (base, aside) = (self.layout.dir("db"), self.layout.dir(aside));
    if base.exists() {
      files::remove_dir_all(&base)?;
    }
    fs::write(self.created_file(), "")?;
    if aside.exists() { files::rename(&aside, &base) } else { Ok(()) }
  }

  pub(super) fn with_base<T>(&self, action: impl FnOnce(&Postgres) -> io::Result<T>) -> io::Result<T> {
    let running = self.running.as_ref().ok_or_else(|| io::Error::other(pick(
      "la base n'est pas ouverte",
      "the database is not open",
    )))?;
    let (port, jobs) = (running.settings.ports.postgres, [&*running.root]);
    action(&Postgres::new(&self.layout, port, &running.secrets, &jobs)?)
  }

  /// Backup taken before an operation that replaces the database. A new database has nothing to save.
  /// To be called while holding `Shared::backups`.
  fn safety_copy(&self) -> io::Result<()> {
    if self.with_base(|postgres| postgres.is_new())? {
      return Ok(());
    }
    let folder = backup::folder(&self.layout, &self.shared.settings());
    backup::check_answer(&folder, ANSWER)?;
    self.with_base(|postgres| backup::create(postgres, &folder, Reason::Safety)).map(drop)
  }

  // ----- Reset -----

  /// Erases what Immich made, after a last backup. A database that cannot be backed up is kept next to the new one.
  pub(super) fn reset(&mut self, keep_photos: bool, settings: bool) {
    let shared = self.shared.clone();
    let failed = |error: &dyn std::fmt::Display| shared.tell(false, &say!(
      "Réinitialisation impossible : {error}. Rien n'a changé.",
      "Reset failed: {error}. Nothing has changed.",
    ));
    if self.trial.is_some() {
      return failed(&pick("une nouvelle version est à l'essai", "a new version is being tried"));
    }
    let Ok(alone) = shared.backups.try_lock() else {
      return failed(&pick("une autre opération sur les sauvegardes est en cours", "another backup operation is in progress"));
    };
    let store = shared.settings().store;
    if store.folder.is_some() && let Err(error) = store::check(&store) {
      return failed(&error);
    }
    self.stop(PATIENCE);
    self.plan(Plan::Reset, "backup");
    self.step(Phase::Starting, pick("sauvegarde de la base actuelle", "backing up the current database"));
    let result = self.save_or_keep_base().and_then(|()| reset::begin(&self.layout, keep_photos, settings));
    self.stop(PATIENCE);
    drop(alone);
    if let Err(error) = result {
      failed(&error);
    }
    // The start goes to the end of what was begun.
    self.start();
  }

  fn save_or_keep_base(&mut self) -> io::Result<()> {
    if !self.layout.dir("db").exists() {
      return Ok(());
    }
    let Err(error) = self.open_base().and_then(|()| self.safety_copy()) else { return Ok(()) };
    if self.cancelled() {
      return Err(io::Error::other(pick("opération interrompue", "operation interrupted")));
    }
    self.stop(IMPATIENCE);
    let aside = unreadable_name();
    self.shared.log.note(&say!(
      "base actuelle non sauvegardée ({error}), gardée dans {aside}",
      "current database not backed up ({error}), kept in {aside}",
    ));
    files::rename(&self.layout.dir("db"), &self.layout.dir(&aside))
  }

  /// Before any start: a reset begun must be finished, otherwise the new library would mix with the old one.
  pub(super) fn finish_reset(&mut self) -> io::Result<()> {
    if !reset::pending(&self.layout) {
      return Ok(());
    }
    self.shared.update(|status| {
      status.plan(Plan::Reset);
      status.reach("reset");
    });
    self.step(Phase::Starting, pick("réinitialisation", "resetting"));
    let kept = reset::finish(&self.layout)?;
    self.shared.adopt(Settings::load(&self.layout)?);
    self.follow_folders();
    self.shared.update(|status| {
      status.plan(Plan::Start);
      status.begin("checks");
    });
    self.shared.tell(true, &kept.unwrap_or_default().tell());
    Ok(())
  }

  // ----- Update -----

  /// Tries a version on the data, out of reach of visitors. `confirm_update` or `cancel_update` concludes.
  pub(super) fn update(&mut self, version: &str) {
    if self.trial.is_some() {
      return;
    }
    let shared = self.shared.clone();
    // The first start of a program just installed can take a while: the log says what is going on.
    shared.log.note(&say!("mise à jour, vérification de la version {version}", "update, checking version {version}"));
    let refusal = match shared.backups.try_lock() {
      _ if shared.status().phase == Phase::Maintenance => Some(pick(
        "une maintenance d'Immich est en cours, terminez-la d'abord",
        "an Immich maintenance is in progress, finish it first",
      ).into()),
      _ if shared.settings().store.folder.is_some() && newer(WITH_STORE, version) => Some(pick(
        "elle ne connaît pas le stockage distant, faites d'abord revenir ses fichiers sur ce PC",
        "it does not know the remote storage, bring its files back to this computer first",
      ).into()),
      Err(_) => Some(pick(
        "une opération sur les sauvegardes est en cours, attendez qu'elle finisse",
        "a backup operation is in progress, wait for it to finish",
      ).into()),
      Ok(_alone) => match update::check(&self.layout, version) {
        Err(error) => Some(error.to_string()),
        Ok(()) => {
          if let Err(error) = self.try_update(version) {
            let _ = update::abandon(&self.layout.root);
            self.stop(IMPATIENCE);
            shared.tell(false, &say!(
              "Passage à la version {version} impossible : {error}. Rien n'a changé.",
              "Switching to version {version} failed: {error}. Nothing has changed.",
            ));
          } else {
            self.set_version(version);
            self.trial = Some(Instant::now() + TRIAL);
          }
          None
        }
      },
    };
    match refusal {
      // Refused beforehand: the server, if it is running, goes on.
      Some(cause) => {
        let _ = update::abandon(&self.layout.root);
        shared.tell(false, &say!(
          "Passage à la version {version} impossible : {cause}.",
          "Switching to version {version} failed: {cause}.",
        ));
      }
      None => self.start(),
    }
  }

  fn try_update(&mut self, version: &str) -> io::Result<()> {
    self.stop(PATIENCE);
    if self.layout.dir("db").exists() {
      self.plan(Plan::Update, "backup");
      self.step(Phase::Starting, pick(
        "changement de version, sauvegarde de la base",
        "changing version, backing up the database",
      ));
      self.open_base()?;
      self.safety_copy()?;
      self.stop(PATIENCE);
      self.reach("copy");
      self.step(Phase::Starting, pick(
        "changement de version, copie de la base",
        "changing version, copying the database",
      ));
      update::set_aside(&self.layout)?;
    }
    if newer(&self.layout.version, version) {
      // Jobs written by a more recent version would not be understood: they will be found another way.
      valkey::forget(&self.layout)?;
    }
    update::begin(&self.layout.root, version)
  }

  /// The new version has started completely: it becomes final, then opens again at its usual address.
  pub(super) fn confirm_update(&mut self) {
    // Nothing has come from visitors yet: if the decision cannot be written, going back loses nothing.
    if let Err(error) = update::confirm(&self.layout.root) {
      self.fail(&say!(
        "la réussite de l'essai n'a pas pu être enregistrée : {error}",
        "the success of the trial could not be recorded: {error}",
      ));
      return;
    }
    self.trial = None;
    if let Err(error) = update::clean(&self.layout) {
      self.shared.log.note(&say!("mise à jour : nettoyage incomplet, {error}", "update: incomplete clean-up, {error}"));
    }
    self.tidy_safety(backup::folder(&self.layout, &self.shared.settings()), "");
    self.shared.tell(true, &say!("La version {} est en place.", "Version {} is in place.", self.layout.version));
    self.reopen_api();
  }

  /// Puts the previous version and its database back. Called once everything has stopped.
  pub(super) fn cancel_update(&mut self, cause: &str) {
    self.trial = None;
    let failed = self.layout.version.clone();
    match update::roll_back(&self.layout) {
      Ok(previous) => {
        self.set_version(&previous);
        self.shared.tell(false, &say!(
          "Le passage à la version {failed} a échoué : {cause}. La version {previous} est revenue avec vos données.",
          "Switching to version {failed} failed: {cause}. Version {previous} is back with your data.",
        ));
        self.start();
      }
      Err(error) => {
        self.step(Phase::Failed, &say!(
          "retour à la version précédente impossible : {error}. Relancez le programme pour réessayer.",
          "going back to the previous version failed: {error}. Start the program again to retry.",
        ));
      }
    }
  }

  fn set_version(&mut self, version: &str) {
    self.layout.version = version.into();
    // The one just installed no longer has to be announced.
    let available = super::errands::known_version(&self.layout);
    self.shared.update(|status| (status.version, status.available) = (version.into(), available));
  }
}

/// Name given to a database that could not be backed up.
fn unreadable_name() -> String {
  format!("db.illisible-{}", logs::timestamp().replace([':', ' '], "-"))
}

/// Removes the old backups, keeping `name`, and reports those that turn out to be damaged. An error if `name` is one of
/// them: it has just been made, and cannot pass for a success.
fn rotate(shared: &Shared, folder: &Path, keep: usize, name: &str) -> io::Result<()> {
  machine::stay_behind();
  let mut result = Ok(());
  for (other, error) in backup::rotate(folder, keep, |other| other == name) {
    if other == name {
      result = Err(error);
    } else {
      shared.tell(false, &say!("Sauvegarde à refaire, {other} : {error}", "Backup to make again, {other}: {error}"));
    }
  }
  result
}

/// Immich refuses to start if its folders have lost their mark, so as not to write next to an unplugged drive.
/// After a restore on another computer, this absence is normal: the mark is put back.
fn mark_media(media: &Path) -> io::Result<bool> {
  let mut missing = false;
  for name in ["encoded-video", "library", "upload", "profile", "thumbs", "backups"] {
    let mark = media.join(name).join(".immich");
    if !mark.exists() {
      fs::create_dir_all(media.join(name))?;
      fs::write(mark, crate::product::ID)?;
      missing = true;
    }
  }
  Ok(missing)
}

/// Compares two versions such as `4.0.1.2` number by number.
pub(super) fn newer(version: &str, than: &str) -> bool {
  former::rank(version) > former::rank(than)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn versions_are_compared_by_number() {
    for (version, than) in [("4.0.10.1", "4.0.9.3"), ("4.0.1.10", "4.0.1.9"), ("4.1.0.1", "4.0.9.9"), ("4.0.2.1", "4.0.1.14")] {
      assert!(newer(version, than) && !newer(than, version), "{version} {than}");
    }
    // The count started again once, when the program took its present name.
    let order = ["4.0.1-1", "4.0.1-5", "4.0.1.6", "4.0.1.1", "4.0.1.2", "4.0.1.7", "4.0.2.1"];
    for (index, version) in order.iter().enumerate() {
      assert!(!newer(version, version) && order[..index].iter().all(|than| newer(version, than) && !newer(than, version)), "{version}");
    }
  }
}