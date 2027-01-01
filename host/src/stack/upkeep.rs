//! Entretien : sauvegardes, restaurations et mises à jour.

use super::{IMPATIENCE, Order, PATIENCE, Shared, Stack, lock};
use crate::backup::{self, Reason};
use crate::language::pick;
use crate::postgres::Postgres;
use crate::settings::{Copy, Settings};
use crate::status::Phase;
use crate::{copies, files, logs, machine, update, valkey};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Les migrations d'une grande photothèque peuvent être longues.
const TRIAL: Duration = Duration::from_secs(1800);
/// Rien de lourd dans les minutes qui suivent l'ouverture de session.
pub(super) const SETTLE: Duration = Duration::from_secs(600);
/// Temps laissé au dossier des sauvegardes pour répondre, quand le serveur attend la suite.
const ANSWER: Duration = Duration::from_secs(60);

impl Stack {
  // ----- Sauvegardes -----

  /// Demande la date de la dernière sauvegarde. Le dossier est peut-être sur un lecteur qui ne répond plus : l'icône et le
  /// serveur ne l'attendent pas.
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
      // Une sauvegarde a pu finir entre-temps.
      self.shared.update(|status| status.backup.last = status.backup.last.take().or(last));
    }
  }

  /// Après un changement de réglages : ce que l'on savait de l'ancien dossier ne dit rien du nouveau.
  pub(super) fn follow_backups(&mut self) {
    let chosen = backup::folder(&self.layout, &self.shared.settings());
    if self.backed_to != chosen {
      (self.backed_to, self.last_attempt) = (chosen, None);
      self.shared.update(|status| (status.backup.last, status.backup.error) = (None, None));
      self.ask_backups();
    }
  }

  /// Vrai tant que la date de la dernière sauvegarde est attendue : ni la suivante ni la copie ne peuvent se décider.
  pub(super) fn awaits_backups(&self) -> bool {
    self.asked.is_some_and(|asked| asked.elapsed() < ANSWER)
  }

  /// Lance la sauvegarde quotidienne à son heure.
  pub(super) fn plan_backup(&mut self) {
    let settings = self.shared.settings().backup;
    let status = self.shared.status();
    let ready = self.settled(&status) && !status.backup.running && !self.awaits_backups();
    // Après un échec, le prochain essai attend le lendemain ou une demande de l'utilisateur.
    let due = |last: Option<&str>| backup::due(&logs::timestamp(), &settings.time, last);
    if settings.daily && ready && due(status.backup.last.as_deref()) && due(self.last_attempt.as_deref()) {
      self.back_up(Reason::Daily);
    }
  }

  /// Exporte la base sans arrêter le serveur, sur un fil à part.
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
    if folder != self.backed_to {
      // Le dossier a changé pendant la sauvegarde : la suivante se fera dans le nouveau.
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

  // ----- Restauration -----

  pub(super) fn restore(&mut self, name: &str, database: bool, settings: bool, replace: bool) {
    let shared = self.shared.clone();
    let Ok(alone) = shared.backups.try_lock() else {
      shared.tell(false, pick(
        "Une autre opération sur les sauvegardes est en cours : attendez qu'elle finisse.",
        "Another backup operation is in progress: wait for it to finish.",
      ));
      return;
    };
    shared.update(|status| status.blocked_restore = None);
    let folder = backup::folder(&self.layout, &shared.settings());
    let failed = |error: io::Error| shared.tell(false, &say!(
      "Restauration impossible : {error}. Vos données sont inchangées.",
      "Restore failed: {error}. Your data is unchanged.",
    ));
    let (path, wanted) = match self.usable(name, database, settings) {
      Ok(chosen) => chosen,
      // Refusée d'avance : le serveur, s'il tourne, continue.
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

  /// Retire les copies de sécurité de trop, sauf `name`, qui vient de servir. Elles se relisent d'abord : le serveur n'attend pas.
  fn tidy_safety(&self, folder: PathBuf, name: &str) {
    let (shared, name) = (self.shared.clone(), name.to_owned());
    let work = move || {
      let _alone = lock(&shared.backups);
      let _ = rotate(&shared, &folder, usize::MAX, &name);
    };
    let _ = std::thread::Builder::new().name("rangement".into()).spawn(work);
  }

  /// Dossier d'une sauvegarde intacte et lisible par cette version, et ses réglages s'ils sont demandés.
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

  /// Réglages d'une sauvegarde, faits peut-être sur une autre machine : un dossier qui ne convient pas ici n'est pas repris.
  fn fitted(&self, mut wanted: Settings) -> Settings {
    // Une sauvegarde sans langue ne change pas celle qu'on lit.
    wanted.language = wanted.language.or(self.shared.settings().language);
    if backup::suitable(wanted.backup.folder.as_deref()).is_err() {
      wanted.backup.folder = None;
    }
    if copies::suitable(&self.layout, &wanted).is_err() {
      wanted.copy = Copy::default();
    }
    wanted
  }

  /// Rend le compte rendu à montrer. En cas d'erreur, les données sont telles qu'avant.
  fn try_restore(&mut self, name: &str, path: &Path, database: bool, wanted: Option<Settings>, replace: bool) -> io::Result<String> {
    self.stop(PATIENCE);
    let mut without_media = false;
    if database {
      let aside = self.protect_base(name, replace)?;
      self.step(Phase::Starting, pick("restauration de la sauvegarde", "restoring the backup"));
      // Les tâches en attente s'effacent d'abord : l'une d'elles pourrait supprimer un fichier que la sauvegarde connaît.
      let restored = valkey::forget(&self.layout).and_then(|()| self.with_base(|postgres| postgres.restore(&path.join(backup::DUMP))));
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
    // Écrit en dernier : les réglages remis en place ont pu changer la langue.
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

  /// Met la base actuelle à l'abri avant de la remplacer.
  ///
  /// Si elle ne peut pas être sauvegardée, rien ne se passe sans l'accord explicite de l'utilisateur (`replace`) :
  /// elle est alors gardée dans un dossier voisin, dont le nom est rendu.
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
    let aside = format!("db.illisible-{}", logs::timestamp().replace([':', ' '], "-"));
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

  /// Annule `protect_base` : la base provisoire, tout juste créée, laisse la place à l'ancienne.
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

  /// Sauvegarde prise avant une opération qui remplace la base. Une base neuve n'a rien à sauver.
  /// À appeler en tenant `Shared::backups`.
  fn safety_copy(&self) -> io::Result<()> {
    if self.with_base(|postgres| postgres.is_new())? {
      return Ok(());
    }
    let folder = backup::folder(&self.layout, &self.shared.settings());
    backup::check_answer(&folder, ANSWER)?;
    self.with_base(|postgres| backup::create(postgres, &folder, Reason::Safety)).map(drop)
  }

  // ----- Mise à jour -----

  /// Essaie une version sur les données, à l'abri des visiteurs. `confirm_update` ou `cancel_update` conclut.
  pub(super) fn update(&mut self, version: &str) {
    if self.trial.is_some() {
      return;
    }
    let shared = self.shared.clone();
    // Le premier lancement d'un programme tout juste installé peut durer : le journal dit ce qui se passe.
    shared.log.note(&say!("mise à jour, vérification de la version {version}", "update, checking version {version}"));
    let refusal = match shared.backups.try_lock() {
      _ if shared.status().phase == Phase::Maintenance => Some(pick(
        "une maintenance d'Immich est en cours, terminez-la d'abord",
        "an Immich maintenance is in progress, finish it first",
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
      // Refusée d'avance : le serveur, s'il tourne, continue.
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
      self.step(Phase::Starting, pick(
        "changement de version, sauvegarde de la base",
        "changing version, backing up the database",
      ));
      self.open_base()?;
      self.safety_copy()?;
      self.stop(PATIENCE);
      self.step(Phase::Starting, pick(
        "changement de version, copie de la base",
        "changing version, copying the database",
      ));
      update::set_aside(&self.layout)?;
    }
    if newer(&self.layout.version, version) {
      // Des tâches écrites par une version plus récente ne seraient pas comprises : elles seront retrouvées autrement.
      valkey::forget(&self.layout)?;
    }
    update::begin(&self.layout.root, version)
  }

  /// La nouvelle version a démarré en entier : elle devient définitive, puis rouvre à son adresse habituelle.
  pub(super) fn confirm_update(&mut self) {
    // Rien n'est encore venu des visiteurs : si la décision ne peut pas être écrite, revenir en arrière ne perd rien.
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

  /// Remet la version précédente et sa base. Appelé une fois tout arrêté.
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
    // Celle qui vient d'être installée n'est plus à annoncer.
    let available = super::errands::known_version(&self.layout);
    self.shared.update(|status| (status.version, status.available) = (version.into(), available));
  }
}

/// Retire les anciennes sauvegardes, en gardant `name`, et signale celles qui se révèlent abîmées. Une erreur si `name` en est :
/// elle vient d'être faite, et ne peut pas passer pour une réussite.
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

/// Immich refuse de démarrer si ses dossiers ont perdu leur marque, pour ne pas écrire à côté d'un disque débranché.
/// Après une restauration sur une autre machine, cette absence est normale : la marque est reposée.
fn mark_media(media: &Path) -> io::Result<bool> {
  let mut missing = false;
  for name in ["encoded-video", "library", "upload", "profile", "thumbs", "backups"] {
    let mark = media.join(name).join(".immich");
    if !mark.exists() {
      fs::create_dir_all(media.join(name))?;
      fs::write(mark, "vitrine")?;
      missing = true;
    }
  }
  Ok(missing)
}

/// Compare deux versions `4.0.1.6` nombre par nombre. Les cinq premières se sont écrites `4.0.1-5`.
pub(super) fn newer(version: &str, than: &str) -> bool {
  let numbers = |text: &str| text.split(['.', '-']).map(|part| part.parse().unwrap_or(0)).collect::<Vec<u32>>();
  numbers(version) > numbers(than)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn versions_are_compared_by_number() {
    for (version, than) in [("4.0.10.1", "4.0.9.3"), ("4.0.1.6", "4.0.1-5"), ("4.0.1.10", "4.0.1.9"), ("4.1.0.1", "4.0.9.9"), ("4.0.2.1", "4.0.1.14")] {
      assert!(newer(version, than) && !newer(than, version), "{version} {than}");
    }
    assert!(!newer("4.0.1.6", "4.0.1.6") && !newer("4.0.1.6", "4.0.1-6"));
  }
}