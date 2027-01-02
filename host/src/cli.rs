//! Command line: the same commands as the icon and the panel, for scripts and tests.

use crate::language::pick;
use crate::layout::Layout;
use crate::settings::Settings;
use crate::{alias, autostart, firewall, panel, pipe, product};
use serde_json::{Value, json};
use std::io;
use std::time::{Duration, Instant};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleOutputCP};

pub fn help() -> &'static str {
  pick(
    "Immich Windows Edition — serveur photo pour Windows, fondé sur Immich

  ImmichWindowsEdition [commande]

  (aucune)                serveur, icône près de l'horloge et panneau de contrôle
  --background            la même chose sans le panneau, comme à l'ouverture de session
  status [--json]         état, mémoire et processeur
  start | stop | restart [--wait]
  pause [minutes]         met les traitements en pause
  resume                  reprend les traitements
  logs [nom] [lignes]     app, api, microservices, postgres, valkey, ml
  settings                affiche les réglages
  set chemin=valeur       par exemple limits.cpuPercent=40, ou language=en
  autostart on|off        démarrage à l'ouverture de session
  firewall                laisse entrer les appareils du même réseau ; Windows demande votre accord
  quit                    arrête le serveur et ferme l'icône
  password [--disconnect]
                          nouveau mot de passe de l'administrateur, lu dans la variable IWE_PASSWORD ;
                          --disconnect : ses appareils devront se reconnecter

  backup                  sauvegarde la base et les réglages
  backups                 liste les sauvegardes
  restore <nom> [--settings | --all] [--replace]
                          remet la base en place, ou les réglages, ou les deux ;
                          --replace : même si la base actuelle ne peut pas être sauvegardée
  copy [--stop]           copie les photos et les sauvegardes dans le dossier copy.folder
  store <dossier> [--adopt]
                          range la photothèque dans ce dossier, par exemple un cloud monté comme un lecteur ;
                          --adopt : reprend celle qui s'y trouve déjà
  store --off [--partial | --lost]
                          ramène tous les fichiers sur ce PC ; --partial : même si certains sont introuvables ;
                          --lost : sans eux, si le dossier est perdu
  store --keep            annule le retour des fichiers
  export <nom> <fichier>  sauvegarde chiffrée, utilisable sur un autre ordinateur
  import <fichier>        phrase secrète lue dans la variable IWE_PASSPHRASE
  update <version>        passe à une version déjà installée, ou revient à la précédente ;
                          si elle ne marche pas, l'actuelle revient d'elle-même
  reset --yes [--erase-photos] [--settings]
                          réinitialise Immich après une sauvegarde : comptes, albums et conversions ;
                          --erase-photos : et les photos envoyées à Immich ; --settings : et les réglages
  cleanup                 avant une désinstallation : retire ce que le programme a posé hors de ses dossiers

  Options : --root <dossier du programme>  --data <dossier des données>",
    "Immich Windows Edition — photo server for Windows, based on Immich

  ImmichWindowsEdition [command]

  (none)                  server, icon near the clock and control panel
  --background            the same without the panel, as when you sign in
  status [--json]         state, memory and processor
  start | stop | restart [--wait]
  pause [minutes]         pauses background work
  resume                  resumes background work
  logs [name] [lines]     app, api, microservices, postgres, valkey, ml
  settings                shows the settings
  set path=value          for example limits.cpuPercent=40, or language=fr
  autostart on|off        start when you sign in
  firewall                lets in the devices of the same network; Windows asks for your permission
  quit                    stops the server and closes the icon
  password [--disconnect]
                          new administrator password, read from the variable IWE_PASSWORD;
                          --disconnect: their devices will have to sign in again

  backup                  backs up the database and the settings
  backups                 lists the backups
  restore <name> [--settings | --all] [--replace]
                          restores the database, or the settings, or both;
                          --replace: even if the current database cannot be backed up
  copy [--stop]           copies the photos and the backups to the folder copy.folder
  store <folder> [--adopt]
                          keeps the library in this folder, for example a cloud mounted as a drive;
                          --adopt: takes over the one already there
  store --off [--partial | --lost]
                          brings all the files back to this computer; --partial: even if some cannot be found;
                          --lost: without them, if the folder is lost
  store --keep            cancels the return of the files
  export <name> <file>    encrypted backup, usable on another computer
  import <file>           passphrase read from the variable IWE_PASSPHRASE
  update <version>        switches to a version already installed, or back to the previous one;
                          if it does not work, the current one comes back by itself
  reset --yes [--erase-photos] [--settings]
                          starts Immich from scratch after a backup: accounts, albums and conversions;
                          --erase-photos: and the photos sent to Immich; --settings: and the settings
  cleanup                 before uninstalling: removes what the program put outside its own folders

  Options: --root <program folder>  --data <data folder>",
  )
}

/// Attaches the output to the terminal that started the program; an output already redirected is respected.
pub fn attach_console() {
  // SAFETY: plain console calls without pointers.
  unsafe {
    let redirected = GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|handle| !handle.is_invalid() && !handle.0.is_null());
    if !redirected && AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
      let _ = SetConsoleOutputCP(65001);
    }
  }
}

pub fn run(layout: &Layout, command: &str, args: &[String]) -> io::Result<()> {
  let instance = layout.instance();
  let ask = |request: Value| {
    pipe::ask(&instance, &request).map_err(|error| match error.kind() {
      io::ErrorKind::NotFound => io::Error::other(say!("{} n'est pas lancé", "{} is not running", product::NAME)),
      _ => error,
    })
  };
  let has = |name: &str| args.iter().any(|arg| arg == name);
  let plain: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();
  match command {
    "status" => {
      let status = ask(json!({ "cmd": "status" }))?;
      if has("--json") {
        println!("{status:#}");
      } else {
        print_status(&status);
      }
    }
    "start" | "stop" | "restart" => {
      ask(json!({ "cmd": command }))?;
      if has("--wait") {
        wait(&ask, if command == "stop" { "stopped" } else { "running" })?;
      }
    }
    "pause" => {
      let minutes = plain.first().map(|text| text.parse::<u32>()).transpose().map_err(io::Error::other)?;
      ask(json!({ "cmd": "pause", "minutes": minutes }))?;
    }
    "resume" => drop(ask(json!({ "cmd": command }))?),
    // On return, no file of the program is in use any more: the installer can replace them.
    "quit" => {
      if !pipe::quit(&instance, Duration::from_secs(180))? {
        println!("{}", say!("{} n'était pas lancé", "{} was not running", product::NAME));
      }
      panel::close(layout);
    }
    "logs" => {
      let name = plain.first().map_or(product::LOG, |name| name.as_str());
      let lines = plain.get(1).and_then(|text| text.parse::<u32>().ok()).unwrap_or(50);
      let answer = ask(json!({ "cmd": "logs", "name": name, "lines": lines }))?;
      for line in answer.as_array().into_iter().flatten().filter_map(Value::as_str) {
        println!("{line}");
      }
    }
    "settings" => println!("{:#}", ask(json!({ "cmd": "settings" }))?),
    "set" => {
      let change = plain.first().and_then(|text| text.split_once('=')).ok_or_else(|| io::Error::other(pick(
        "attendu : chemin=valeur",
        "expected: path=value",
      )))?;
      let value = serde_json::from_str(change.1).unwrap_or_else(|_| json!(change.1));
      let settings = change.0.rsplit('.').fold(value, |value, name| json!({ name: value }));
      ask(json!({ "cmd": "save", "settings": settings }))?;
    }
    "autostart" => {
      let enabled = plain.first().map(|text| text.as_str() == "on");
      let answer = ask(json!({ "cmd": "autostart", "enabled": enabled }))?;
      println!("{}", if answer == true { pick("activé", "on") } else { pick("désactivé", "off") });
    }
    "password" => {
      let password = secret("IWE_PASSWORD")?;
      let email = ask(json!({ "cmd": "password", "password": password, "disconnect": has("--disconnect") }))?;
      let email = email.as_str().unwrap_or_default();
      println!("{}", say!("mot de passe changé pour {email}", "password changed for {email}"));
    }
    "backup" => {
      let backup = finished(&ask, json!({ "cmd": "backup" }), "backup")?;
      let date = backup["last"].as_str().unwrap_or_default();
      println!("{}", say!("sauvegarde terminée le {date}", "backup finished on {date}"));
    }
    "copy" if has("--stop") => drop(ask(json!({ "cmd": "copy-stop" }))?),
    "copy" => {
      let copy = finished(&ask, json!({ "cmd": "copy" }), "copy")?;
      let (files, size) = (&copy["files"], copy["bytes"].as_u64().unwrap_or(0) >> 20);
      println!("{}", say!("copie terminée : {files} fichiers, {size} Mo", "copy finished: {files} files, {size} MB"));
    }
    "store" if has("--off") => drop(ask(json!({ "cmd": "store-off", "force": has("--lost"), "partial": has("--partial") }))?),
    "store" if has("--keep") => drop(ask(json!({ "cmd": "store-keep" }))?),
    "store" => {
      let folder = plain.first().ok_or_else(|| io::Error::other(pick("attendu : un dossier", "expected: a folder")))?;
      let answer = ask(json!({ "cmd": "store", "folder": std::path::absolute(folder)?, "adopt": has("--adopt") }))?;
      if let Some(folder) = answer["occupied"].as_str() {
        return Err(io::Error::other(say!(
          "{folder} contient déjà une photothèque. Pour la reprendre : --adopt",
          "{folder} already holds a library. To take it over: --adopt",
        )));
      }
      println!("{}", answer["folder"].as_str().unwrap_or_default());
    }
    "reset" => {
      if !has("--yes") {
        return Err(io::Error::other(pick(
          "Cette commande efface les comptes, les albums et les conversions. Pour confirmer : --yes",
          "This command erases the accounts, the albums and the conversions. To confirm: --yes",
        )));
      }
      let order = json!({ "cmd": "reset", "keepPhotos": !has("--erase-photos"), "settings": has("--settings") });
      println!("{}", outcome(&ask, order)?);
      wait(&ask, "running")?;
    }
    "backups" => {
      let backups = ask(json!({ "cmd": "backups" }))?;
      println!("{}", backups["folder"].as_str().unwrap_or_default());
      for backup in backups["items"].as_array().into_iter().flatten() {
        let text = |name: &str| backup[name].as_str().unwrap_or_default();
        let size = backup["size"].as_u64().unwrap_or(0) >> 10;
        println!("  {:<42}{size:>7} {}  version {}", text("name"), pick("Ko", "KB"), text("version"));
      }
    }
    "restore" => {
      let settings = has("--settings") || has("--all");
      let (database, replace) = (!has("--settings"), has("--replace"));
      let order = json!({ "cmd": "restore", "name": plain.first(), "settings": settings, "database": database, "replace": replace });
      println!("{}", outcome(&ask, order)?);
      wait(&ask, "running")?;
    }
    "export" | "import" => {
      let passphrase = secret("IWE_PASSPHRASE")?;
      let file = plain.last().map(std::path::absolute).transpose()?;
      let request = json!({ "cmd": command, "name": plain.first(), "file": file, "passphrase": passphrase });
      if let Some(name) = ask(request)?.as_str() {
        println!("{name}");
      }
    }
    "update" => {
      println!("{}", outcome(&ask, json!({ "cmd": "update", "version": plain.first() }))?);
      wait(&ask, "running")?;
    }
    "firewall" => {
      firewall::open(layout, Settings::load(layout)?.web.port)?;
      // The web interface, if it was waiting for this rule, opens now.
      let _ = ask(json!({ "cmd": "save", "settings": {} }));
    }
    "cleanup" => {
      let _claim = pipe::claim(&instance).map_err(|_| io::Error::other(say!(
        "{} tourne encore",
        "{} is still running",
        product::NAME,
      )))?;
      if autostart::registered() {
        autostart::set(false)?;
      }
      alias::remove(&layout.instance())?;
      if let Err(error) = firewall::close(layout) {
        // With no program behind it, this rule opens nothing: keeping it does not prevent the uninstall.
        println!("{}", say!("règle du pare-feu conservée : {error}", "firewall rule kept: {error}"));
      }
    }
    _ => return Err(io::Error::other(say!("commande inconnue : {command}\n\n{}", "unknown command: {command}\n\n{}", help()))),
  }
  Ok(())
}

/// Secret passed through the environment: on the command line, any program of the session could read it.
fn secret(name: &str) -> io::Result<String> {
  std::env::var(name).map_err(|_| io::Error::other(say!("la variable {name} est vide", "the variable {name} is empty")))
}

/// Starts a job that the status shows as "running", waits for its end and returns what it says.
fn finished(ask: &impl Fn(Value) -> io::Result<Value>, order: Value, work: &str) -> io::Result<Value> {
  ask(order)?;
  // The status becomes "running" as soon as the command is accepted.
  std::thread::sleep(Duration::from_millis(300));
  loop {
    let state = ask(json!({ "cmd": "status" }))?[work].take();
    if state["running"] != true {
      return state["error"].as_str().map_or(Ok(state.clone()), |error| Err(io::Error::other(error.to_owned())));
    }
    std::thread::sleep(Duration::from_millis(250));
  }
}

/// Gives a long command and waits for its report: the host always sends one, good or bad.
fn outcome(ask: &impl Fn(Value) -> io::Result<Value>, order: Value) -> io::Result<String> {
  let notice = || ask(json!({ "cmd": "status" })).map(|mut status| status["notice"].take());
  let before = notice()?;
  ask(order)?;
  loop {
    let notice = notice()?;
    if notice != before {
      let text = notice["text"].as_str().unwrap_or_default().to_owned();
      return if notice["good"] == true { Ok(text) } else { Err(io::Error::other(text)) };
    }
    std::thread::sleep(Duration::from_millis(250));
  }
}

fn wait(ask: &impl Fn(Value) -> io::Result<Value>, expected: &str) -> io::Result<()> {
  let start = Instant::now();
  // Leaves the command time to be accepted before reading the status.
  std::thread::sleep(Duration::from_millis(300));
  loop {
    let status = ask(json!({ "cmd": "status" }))?;
    let phase = status["phase"].as_str().unwrap_or_default();
    if phase == expected {
      return Ok(());
    }
    if phase == "failed" {
      return Err(io::Error::other(status["message"].as_str().unwrap_or(pick("échec", "failed")).to_owned()));
    }
    if start.elapsed() > Duration::from_secs(900) {
      return Err(io::Error::other(say!("toujours « {phase} » après 15 minutes", "still “{phase}” after 15 minutes")));
    }
    std::thread::sleep(Duration::from_millis(250));
  }
}

fn print_status(status: &Value) {
  let text = |name: &str| status[name].as_str().unwrap_or_default();
  println!("{:<14}{} {}", pick("État", "State"), text("phase"), text("message"));
  println!("{:<14}{}", pick("Adresse", "Address"), text("url"));
  if let Some(problem) = status["mlProblem"].as_str() {
    println!("{:<14}{problem}", pick("IA", "AI"));
  }
  if let Some(notice) = status["notice"]["text"].as_str() {
    println!("{:<14}{notice}", "Information");
  }
  if let Some(reason) = status["paused"].as_str() {
    println!("{:<14}{reason} {}", pick("En pause", "Paused"), text("pausedUntil"));
  }
  let store = &status["store"];
  if let Some(folder) = store["folder"].as_str() {
    let (waiting, left) = (&store["waiting"], &store["left"]);
    let cache = store["cacheBytes"].as_u64().unwrap_or(0) >> 20;
    println!("{:<14}{folder}", pick("Stockage", "Storage"));
    println!("{:<14}{}", "", say!(
      "à envoyer : {waiting}, à ramener : {left}, cache : {cache} Mo",
      "to send: {waiting}, to bring back: {left}, cache: {cache} MB",
    ));
    if let Some(error) = store["error"].as_str() {
      println!("{:<14}{error}", "");
    }
  }
  let machine = &status["machine"];
  let (free, total) = (&machine["freeMb"], &machine["totalMb"]);
  let cpu = machine["cpuPercent"].as_f64().unwrap_or(0.0);
  println!(
    "{:<14}{}",
    pick("Machine", "Computer"),
    say!(
      "{free} Mo libres sur {total} Mo, processeur {cpu:.0} %",
      "{free} MB free of {total} MB, processor {cpu:.0}%",
    ),
  );
  for component in status["components"].as_array().into_iter().flatten() {
    println!(
      "  {:<18}{:>6} {} {:>6.2} %  {} {}",
      component["label"].as_str().unwrap_or_default(),
      component["privateMb"],
      pick("Mo", "MB"),
      component["cpuPercent"].as_f64().unwrap_or(0.0),
      component["processes"],
      pick("processus", "processes"),
    );
  }
}