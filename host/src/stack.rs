//! Superviseur : démarre, surveille, régule et arrête toute la pile, sur un seul fil d'exécution.

mod errands;
mod upkeep;

use crate::backup::{self, Reason as BackupReason};
use crate::copies;
use crate::immich::{self, Door, Event};
use crate::job::Job;
use crate::json::write_line;
use crate::language::{self, pick};
use crate::layout::Layout;
use crate::logs::{self, Log};
use crate::machine::{Meter, disks, tightest};
use crate::postgres::{self, Postgres};
use crate::process::{FIRST_RUN, Launch, Process};
use crate::secrets::Secrets;
use crate::settings::{Limits, Settings, Web, in_window};
use crate::status::{self, Component, History, Notice, Phase, Reason, Sample, Status};
use crate::{firewall, http, ml, product, update, valkey};
use serde_json::{Value, json};
use std::fs::{self, File};
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TICK: Duration = Duration::from_secs(2);
/// Marges avant de reprendre après une pause faute de mémoire ou de place : évitent d'alterner sans fin.
const MEMORY_MARGIN_MB: u64 = 512;
const DISK_MARGIN_MB: u64 = 2048;
const HEALTH_EVERY: Duration = Duration::from_secs(15);
const PORT_PATIENCE: Duration = Duration::from_secs(8);
const MAX_FAILURES: u32 = 5;
const FAILURE_WINDOW: Duration = Duration::from_secs(600);
/// Temps laissé à Immich pour finir ses tâches en cours lors d'un arrêt ordinaire.
pub const PATIENCE: Duration = Duration::from_secs(20);
/// Couper une migration n'abîme rien, mais tout serait à refaire au prochain démarrage.
const MIGRATION: Duration = Duration::from_secs(1800);
/// Sans base ou sans file, il ne peut plus rien finir : inutile d'attendre.
const IMPATIENCE: Duration = Duration::from_secs(2);
/// Temps laissé à la base pour écrire sur le disque ce qu'elle garde en mémoire.
const CLOSING: Duration = Duration::from_secs(60);
/// Temps laissé à Immich pour changer un mot de passe.
const ANSWER: Duration = Duration::from_secs(30);
const SHORTEST_PASSWORD: usize = 8;

/// Où rendre le résultat d'un changement de mot de passe : l'adresse du compte, ou la raison d'un refus.
type PasswordAnswer = Sender<Result<String, String>>;

pub enum Order {
  Start,
  Stop,
  Restart,
  /// Pause des traitements, limitée à un nombre de minutes ou jusqu'à nouvel ordre.
  Pause(Option<u32>),
  Resume,
  /// Les réglages enregistrés ont changé.
  Apply,
  Backup(BackupReason),
  /// Dossier de la sauvegarde, puis son nom ou la raison de l'échec.
  BackupDone(PathBuf, Result<String, String>),
  /// Date de la dernière sauvegarde trouvée dans un dossier.
  BackupKnown(PathBuf, Option<String>),
  /// Copie des photos et des sauvegardes. Vrai : en relisant tout le dossier de la copie.
  Copy(bool),
  StopCopy,
  CopyDone(u64, Result<copies::Report, String>),
  /// Dernière version publiée, ou la raison pour laquelle on ne la connaît pas.
  /// Adresse demandée, et ce qu'elle a répondu.
  Found(String, Result<String, String>),
  /// Remet une sauvegarde en place : la base, les réglages, ou les deux.
  /// `replace` : même si la base actuelle ne peut pas être sauvegardée avant.
  Restore { name: String, database: bool, settings: bool, replace: bool },
  /// Passe à une version déjà posée à côté de l'actuelle.
  Update(String),
  /// Changement de mot de passe à transmettre à Immich.
  Password(Value, PasswordAnswer),
  Event(&'static str, u64, Event),
  /// Un flux s'est fermé : un processus vient sans doute de s'arrêter.
  Closed,
  /// Arrêt complet ; la durée borne l'attente quand Windows se ferme.
  Quit(Duration),
}

pub struct Shared {
  pub layout: Layout,
  pub log: Log,
  orders: Sender<Order>,
  /// Arrêts demandés et pas encore traités : interrompent un démarrage en cours.
  stops: AtomicU32,
  /// Immich transforme sa base : un arrêt ordinaire attend la fin.
  migrating: AtomicBool,
  status: Mutex<Status>,
  history: Mutex<History>,
  settings: Mutex<Settings>,
  maintenance_url: Mutex<Option<String>>,
  /// Tenu pendant qu'un réglage change : deux demandes simultanées ne s'effacent pas l'une l'autre.
  changing: Mutex<()>,
  /// Tenu par toute opération qui écrit dans le dossier des sauvegardes.
  pub backups: Mutex<()>,
  finished: (Mutex<bool>, Condvar),
  notify: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
  mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Shared {
  pub fn send(&self, order: Order) {
    if matches!(order, Order::Stop | Order::Restart | Order::Quit(_)) {
      self.stops.fetch_add(1, Ordering::SeqCst);
    }
    let _ = self.orders.send(order);
  }

  pub fn status(&self) -> Status {
    lock(&self.status).clone()
  }

  /// Mesures prises après cet instant, en millisecondes depuis 1970.
  pub fn history(&self, after: i64) -> Vec<Sample> {
    lock(&self.history).after(after)
  }

  pub fn settings(&self) -> Settings {
    lock(&self.settings).clone()
  }

  pub fn change_settings(&self, change: impl FnOnce(&mut Settings) -> Result<(), String>) -> Result<(), String> {
    let _changing = lock(&self.changing);
    let mut settings = self.settings();
    change(&mut settings)?;
    settings.save(&self.layout).map_err(|error| error.to_string())?;
    self.adopt(settings);
    self.send(Order::Apply);
    Ok(())
  }

  /// Met en service des réglages déjà enregistrés. À appeler en tenant `changing`.
  ///
  /// Ce qui est affiché dans l'autre langue, comme une panne, y reste jusqu'au prochain changement d'état.
  fn adopt(&self, settings: Settings) {
    language::apply(settings.language);
    *lock(&self.settings) = settings;
    self.update(|status| {
      status.settings_changes += 1;
      status.language = language::current();
      for component in &mut status.components {
        component.label = status::service(component.name);
      }
    });
  }

  /// Adresse à ouvrir : celle de la maintenance quand Immich y est.
  pub fn open_url(&self) -> String {
    let status = self.status();
    let maintenance = lock(&self.maintenance_url).clone().filter(|_| status.phase == Phase::Maintenance);
    maintenance.unwrap_or(status.url)
  }

  /// Appelé à chaque changement visible.
  pub fn on_change(&self, notify: impl Fn() + Send + Sync + 'static) {
    let _ = self.notify.set(Box::new(notify));
  }

  pub fn wait_finished(&self, timeout: Duration) -> bool {
    let guard = lock(&self.finished.0);
    self.finished.1.wait_timeout_while(guard, timeout, |finished| !*finished).is_ok_and(|(finished, _)| *finished)
  }

  /// L'utilisateur renonce à la restauration qui attendait son accord.
  pub fn keep_base(&self) {
    self.update(|status| status.blocked_restore = None);
  }

  /// Donne un nouveau mot de passe à l'administrateur, qui a oublié le sien, et rend son adresse de connexion.
  /// `disconnect` : ses appareils devront se reconnecter.
  pub fn change_password(&self, password: &str, disconnect: bool) -> Result<String, String> {
    if password.chars().count() < SHORTEST_PASSWORD {
      return Err(say!(
        "Il faut au moins {SHORTEST_PASSWORD} caractères.",
        "At least {SHORTEST_PASSWORD} characters are needed.",
      ));
    }
    let (answer, result) = channel();
    self.send(Order::Password(json!({ "op": "password", "password": password, "disconnect": disconnect }), answer));
    result.recv_timeout(ANSWER).unwrap_or_else(|_| Err(pick(
      "Immich n'a pas répondu.",
      "Immich did not answer.",
    ).into()))
  }

  /// Informe l'utilisateur, par l'icône et dans le panneau.
  fn tell(&self, good: bool, text: &str) {
    self.log.note(text);
    let notice = Notice { date: logs::timestamp(), good, text: text.into() };
    self.update(|status| status.notice = Some(notice));
  }

  fn update(&self, change: impl FnOnce(&mut Status)) {
    let changed = {
      let mut status = lock(&self.status);
      let seen = |status: &Status| (status.phase, status.summary(), status.notice.clone(), status.language);
      let before = seen(&status);
      change(&mut status);
      before != seen(&status)
    };
    if changed && let Some(notify) = self.notify.get() {
      notify();
    }
  }
}

struct Service {
  name: &'static str,
  /// Numéro de lancement : un événement tardif de l'ancien processus ne vaut pas pour le nouveau.
  launch: u64,
  /// Pour Immich : il a fini de charger son code, et a donc quelque chose à refermer.
  opened: Arc<AtomicBool>,
  process: Process,
  input: File,
  job: Job,
  cpu: u64,
}

impl Service {
  fn tell(&mut self, order: Value) {
    let _ = write_line(&self.input, &order);
  }
}

/// Reprises automatiques d'un processus qui s'arrête de lui-même.
#[derive(Default)]
struct Retry {
  failures: u32,
  first: Option<Instant>,
  at: Option<Instant>,
}

impl Retry {
  /// Programme une reprise, ou renonce après trop d'échecs rapprochés.
  fn failed(&mut self, now: Instant) -> bool {
    if self.first.is_none_or(|first| now.duration_since(first) > FAILURE_WINDOW) {
      (self.failures, self.first) = (0, Some(now));
    }
    self.failures += 1;
    self.at = (self.failures <= MAX_FAILURES).then(|| now + Duration::from_secs(1 << self.failures.min(6)));
    self.at.is_some()
  }

  fn due(&mut self, now: Instant) -> bool {
    let due = self.at.is_some_and(|at| at <= now);
    if due {
      self.at = None;
    }
    due
  }
}

struct Running {
  api: Option<Service>,
  worker: Option<Service>,
  valkey: Option<Service>,
  postgres: Service,
  ml: Option<ml::Relay>,
  ml_cpu: u64,
  heavy: Arc<Job>,
  /// En dernier : sa fermeture met fin à tout ce qui resterait.
  root: Arc<Job>,
  secrets: Secrets,
  settings: Settings,
  api_retry: Retry,
  worker_retry: Retry,
  health: (Instant, u32),
  /// Où l'interface écoute en ce moment.
  door: Door,
  /// Un administrateur existe et l'ouverture au réseau local a suivi.
  owned: bool,
  /// L'interface s'arrête à notre demande pour rouvrir avec d'autres réglages.
  reopening: bool,
  backing_up: bool,
  /// Qui attend de savoir si le mot de passe est changé.
  password: Option<PasswordAnswer>,
}

impl Running {
  /// Ce qu'utilise chaque service. `elapsed` : temps écoulé depuis la dernière mesure, additionné sur tous les cœurs.
  fn measure(&mut self, elapsed: f32) -> Vec<Component> {
    let services = [self.api.as_mut(), self.worker.as_mut(), Some(&mut self.postgres), self.valkey.as_mut()];
    let mut components = services
      .into_iter()
      .flatten()
      .map(|service| {
        let usage = service.job.usage();
        let spent = if service.cpu == 0 { 0 } else { usage.cpu.saturating_sub(service.cpu) };
        service.cpu = usage.cpu;
        Component {
          name: service.name,
          label: status::service(service.name),
          running: usage.processes > 0,
          processes: usage.processes,
          private_mb: usage.private >> 20,
          cpu_percent: 100.0 * spent as f32 / elapsed,
        }
      })
      .collect::<Vec<_>>();
    if let Some(relay) = &self.ml {
      let usage = relay.usage();
      let spent = if self.ml_cpu == 0 || usage.cpu < self.ml_cpu { 0 } else { usage.cpu - self.ml_cpu };
      self.ml_cpu = usage.cpu;
      components.push(Component {
        name: "ml",
        label: status::service("ml"),
        running: usage.processes > 0,
        processes: usage.processes,
        private_mb: usage.private >> 20,
        cpu_percent: 100.0 * spent as f32 / elapsed,
      });
    }
    components
  }
}

/// Ce qui manque à la machine. Suivi à part de la pause affichée, qui peut avoir une autre raison plus importante.
#[derive(Default)]
struct Shortages {
  memory: bool,
  disk: bool,
}

impl Shortages {
  /// Un manque constaté ne cesse qu'une fois sa marge retrouvée.
  fn update(&mut self, limits: &Limits, free_mb: u64, commit_free_mb: u64, disk_mb: u64) {
    let margin = if self.memory { MEMORY_MARGIN_MB } else { 0 };
    self.memory = free_mb < limits.min_free_mb + margin || commit_free_mb < limits.min_commit_mb + margin;
    let margin = if self.disk { DISK_MARGIN_MB } else { 0 };
    self.disk = disk_mb < limits.min_disk_mb + margin;
  }
}

struct Stack {
  shared: Arc<Shared>,
  /// Version en service, qui change lors d'une mise à jour.
  layout: Layout,
  /// Fin du délai laissé à une nouvelle version pour faire ses preuves.
  trial: Option<Instant>,
  orders: Receiver<Order>,
  running: Option<Running>,
  meter: Meter,
  user_pause: Option<Option<Instant>>,
  /// Dernière pause demandée aux traitements.
  paused: Option<Reason>,
  shortages: Shortages,
  /// Quelqu'un regarde une vidéo convertie au vol.
  watching: bool,
  /// Nombre de processus lancés.
  launches: u64,
  /// Dernière sauvegarde tentée, réussie ou non.
  last_attempt: Option<String>,
  /// Dossier dont la dernière sauvegarde est affichée.
  backed_to: PathBuf,
  /// Depuis quand on attend la réponse de ce dossier.
  asked: Option<Instant>,
  /// Mise en marche du serveur. L'heure de Windows peut changer, pas cette durée.
  up_since: Option<Instant>,
  copying: Option<errands::Copying>,
  /// Dernière copie tentée, réussie ou non.
  last_copy: Option<String>,
  /// Dossier dont l'état de la copie est affiché.
  copied_to: Option<PathBuf>,
  /// Pas de recherche d'une nouvelle version avant cet instant.
  next_search: Option<Instant>,
}

/// Lance le superviseur. Il attend des ordres, sauf pour terminer une mise à jour en cours.
pub fn spawn(mut layout: Layout) -> io::Result<Arc<Shared>> {
  layout.create_dirs()?;
  let failed = update::recover(&mut layout)?;
  let settings = Settings::load(&layout)?;
  language::apply(settings.language);
  // Jusqu'à la 4.0.1.3, le journal portait le nom interne.
  logs::carry(&layout.dir("logs"), product::ID, product::LOG);
  let (orders, receiver) = channel();
  let status = Status {
    language: language::current(),
    url: format!("http://127.0.0.1:{}", settings.web.port),
    public_url: settings.web.public_url.clone(),
    version: layout.version.clone(),
    host_version: product::VERSION.into(),
    ..Default::default()
  };
  let shared = Arc::new(Shared {
    log: Log::new(&layout.dir("logs"), product::LOG),
    layout: layout.clone(),
    orders,
    stops: AtomicU32::new(0),
    migrating: AtomicBool::new(false),
    status: Mutex::new(status),
    history: Mutex::default(),
    settings: Mutex::new(settings),
    maintenance_url: Mutex::new(None),
    changing: Mutex::new(()),
    backups: Mutex::new(()),
    finished: (Mutex::new(false), Condvar::new()),
    notify: OnceLock::new(),
  });
  let settings = shared.settings();
  shared.update(|status| {
    status.copy = errands::last_copy(&layout, settings.copy.folder.as_deref());
    status.available = errands::known_version(&layout);
  });
  if let Some(failed) = failed {
    shared.tell(false, &say!(
      "L'essai de la version {failed} a été interrompu : la version {} est revenue.",
      "The trial of version {failed} was interrupted: version {} is back.",
      layout.version,
    ));
  }
  if let Some(version) = update::load(&layout.root)?.pending {
    shared.send(Order::Update(version));
  }
  let mut stack = Stack {
    shared: shared.clone(),
    backed_to: backup::folder(&layout, &settings),
    asked: None,
    up_since: None,
    layout,
    trial: None,
    orders: receiver,
    running: None,
    meter: Meter::default(),
    user_pause: None,
    paused: None,
    shortages: Shortages::default(),
    watching: false,
    launches: 0,
    last_attempt: None,
    copying: None,
    last_copy: None,
    copied_to: settings.copy.folder,
    next_search: None,
  };
  stack.ask_backups();
  std::thread::Builder::new().name("superviseur".into()).spawn(move || stack.run())?;
  Ok(shared)
}

impl Stack {
  fn run(mut self) {
    let mut last = Instant::now();
    let patience = loop {
      match self.orders.recv_timeout(TICK) {
        Ok(Order::Quit(patience)) => break patience,
        Ok(order) => self.handle(order),
        Err(RecvTimeoutError::Timeout) => {}
        Err(RecvTimeoutError::Disconnected) => break PATIENCE,
      }
      if last.elapsed() >= TICK {
        last = Instant::now();
        self.tick();
      }
    };
    self.stop_copy();
    self.stop(patience);
    *lock(&self.shared.finished.0) = true;
    self.shared.finished.1.notify_all();
  }

  fn handle(&mut self, order: Order) {
    match order {
      Order::Start => self.start(),
      Order::Stop => {
        self.stop(PATIENCE);
        self.shared.stops.fetch_sub(1, Ordering::SeqCst);
      }
      Order::Restart => {
        self.stop(PATIENCE);
        self.shared.stops.fetch_sub(1, Ordering::SeqCst);
        self.start();
      }
      Order::Pause(minutes) => {
        self.user_pause = Some(minutes.map(|minutes| Instant::now() + Duration::from_secs(u64::from(minutes) * 60)));
        let until = minutes.map(|minutes| clock_in(minutes));
        self.shared.update(|status| status.paused_until = until);
        self.regulate();
      }
      Order::Resume => {
        self.user_pause = None;
        self.regulate();
      }
      Order::Apply => self.apply(),
      Order::Backup(reason) => self.back_up(reason),
      Order::BackupDone(folder, result) => self.backed_up(&folder, result),
      Order::BackupKnown(folder, last) => self.backup_known(&folder, last),
      Order::Copy(complete) => self.start_copy(complete),
      Order::StopCopy => self.stop_copy(),
      Order::CopyDone(launch, result) => self.copied(launch, result),
      Order::Found(feed, result) => self.found(&feed, result),
      Order::Restore { name, database, settings, replace } => self.restore(&name, database, settings, replace),
      Order::Update(version) => self.update(&version),
      Order::Password(order, answer) => self.change_password(order, answer),
      Order::Event(name, launch, event) => self.event(name, launch, event),
      Order::Closed => self.check_services(),
      Order::Quit(_) => {}
    }
  }

  fn cancelled(&self) -> bool {
    self.shared.stops.load(Ordering::SeqCst) > 0
  }

  fn step(&self, phase: Phase, message: &str) {
    self.shared.log.note(&format!("{} {message}", phase.label()));
    self.shared.update(|status| {
      status.phase = phase;
      status.message = message.into();
    });
  }

  fn fail(&mut self, message: &str) {
    self.stop(IMPATIENCE);
    if self.trial.is_some() {
      self.cancel_update(message);
    } else {
      self.step(Phase::Failed, message);
    }
  }

  // ----- Démarrage -----

  fn start(&mut self) {
    if self.running.is_some() || self.cancelled() {
      return;
    }
    self.step(Phase::Starting, pick("préparation", "preparing"));
    if let Err(error) = self.try_start() {
      if self.cancelled() {
        self.stop(IMPATIENCE);
      } else {
        self.fail(&error.to_string());
      }
    }
  }

  fn try_start(&mut self) -> io::Result<()> {
    self.open_base()?;
    self.start_valkey()?;
    self.start_ml();
    self.step(Phase::Starting, "Immich");
    // Les traitements suivent quand l'interface est prête : une seule application prépare la base.
    self.start_role("api")
  }

  /// Démarre la base seule : premier temps d'un démarrage, suffisant pour une restauration.
  fn open_base(&mut self) -> io::Result<()> {
    let layout = &self.layout.clone();
    let settings = self.shared.settings();
    let server = layout.part("server");
    if layout.version.is_empty() || !server.exists() {
      return Err(io::Error::other(say!(
        "installation incomplète, dossier introuvable : {}",
        "incomplete installation, folder not found: {}",
        server.display(),
      )));
    }
    layout.create_dirs()?;
    for (port, name) in [
      (settings.web.port, pick("l'interface web", "the web interface")),
      (settings.ports.postgres, pick("la base de données", "the database")),
      (settings.ports.valkey, pick("la file des tâches", "the job queue")),
    ] {
      // Après un arrêt brutal, Windows met un instant à fermer les anciens processus et leurs ports.
      let start = Instant::now();
      while is_taken(port) {
        if start.elapsed() > PORT_PATIENCE || self.cancelled() {
          return Err(io::Error::other(say!(
            "le port {port}, prévu pour {name}, est déjà pris par un autre programme",
            "port {port}, meant for {name}, is already used by another program",
          )));
        }
        std::thread::sleep(Duration::from_millis(200));
      }
    }
    // Présente quand la base est prête pour cette version et connaît nos mots de passe.
    let marker = layout.dir("db").join("vitrine.prepared");
    let secrets = match Secrets::load(layout)? {
      Some(secrets) => secrets,
      None => {
        // Retirée d'abord : même après une coupure, on saura que la base ne connaît pas les nouveaux.
        match fs::remove_file(&marker) {
          Ok(()) => self.shared.log.note(pick(
            "mots de passe internes illisibles : ils sont remplacés",
            "the internal passwords cannot be read: they are being replaced",
          )),
          Err(error) if error.kind() == io::ErrorKind::NotFound => {}
          Err(error) => return Err(error),
        }
        Secrets::create(layout)?
      }
    };
    let (root, heavy) = (Arc::new(Job::new()?), Arc::new(Job::new()?));
    heavy.limit_cpu(settings.limits.cpu_percent)?;
    heavy.limit_memory(Some(settings.limits.max_heavy_mb))?;

    let job = Job::new()?;
    let jobs = [&*root, &job];
    let postgres = Postgres::new(layout, settings.ports.postgres, &secrets, &jobs)?;
    let created = self.created_file();
    if !postgres.exists() {
      if created.exists() {
        // Repartir d'une base vide donnerait l'illusion que toutes les photos ont disparu.
        let folder = layout.dir("db");
        return Err(io::Error::other(say!(
          "la base de données a disparu de {}. Remettez ce dossier en place ou restaurez une sauvegarde",
          "the database has disappeared from {}. Put this folder back or restore a backup",
          folder.display(),
        )));
      }
      self.step(Phase::Starting, pick(
        "création de la base de données, quelques minutes la première fois",
        "creating the database, a few minutes the first time",
      ));
      postgres.create()?;
    } else if !marker.exists() {
      postgres.renew_password()?;
    }
    if !created.exists() {
      fs::write(&created, "")?;
    }
    postgres.configure()?;
    self.step(Phase::Starting, pick("base de données", "database"));
    let (process, streams) = postgres.server().spawn()?;
    let (launch, opened) = self.follow("postgres", streams.output);
    let id = process.id;
    // Après une coupure, PostgreSQL rejoue son journal : laisser le temps qu'il faut.
    let ready = self.wait(&process, "postgres", FIRST_RUN, || postgres.ready(id));
    let database = ready.and_then(|()| {
      if postgres.settle()? {
        self.shared.log.note(pick(
          "restauration interrompue : la base d'origine a repris sa place",
          "interrupted restore: the original database is back in place",
        ));
      }
      if fs::read_to_string(&marker).is_ok_and(|version| version == layout.version) {
        return Ok(());
      }
      postgres.prepare()?;
      fs::write(&marker, &layout.version)
    });
    let service = Service { name: "postgres", launch, opened, process, input: streams.input, job, cpu: 0 };
    let door = Door { port: settings.web.port, lan: false };
    self.running = Some(Running {
      api: None,
      worker: None,
      valkey: None,
      postgres: service,
      ml: None,
      ml_cpu: 0,
      heavy,
      root,
      secrets,
      settings,
      api_retry: Retry::default(),
      worker_retry: Retry::default(),
      health: (Instant::now(), 0),
      door,
      owned: false,
      reopening: false,
      backing_up: false,
      password: None,
    });
    // À partir d'ici, un échec passe par `stop`, qui referme proprement la base.
    database
  }

  /// Présent dès qu'une base a été créée ici une première fois.
  fn created_file(&self) -> PathBuf {
    self.layout.dir("config").join("base.creee")
  }

  fn start_valkey(&mut self) -> io::Result<()> {
    self.step(Phase::Starting, pick("file des tâches", "job queue"));
    let Some(running) = self.running.as_ref() else { return Ok(()) };
    let (port, password) = (running.settings.ports.valkey, running.secrets.valkey.clone());
    let folder = self.layout.dir("queue");
    let job = Job::new()?;
    let jobs = [&*running.root, &job];
    let (process, streams) = valkey::launch(&self.layout, &folder, port, &password, &jobs)?.spawn()?;
    let (launch, opened) = self.follow("valkey", streams.output);
    let ready = self.wait(&process, "valkey", FIRST_RUN, || valkey::ping(port, &password));
    if let Some(running) = self.running.as_mut() {
      running.valkey = Some(Service { name: "valkey", launch, opened, process, input: streams.input, job, cpu: 0 });
    }
    ready
  }

  /// L'absence d'IA n'empêche jamais Immich de démarrer.
  fn start_ml(&mut self) {
    let layout = &self.layout;
    let Some(running) = self.running.as_mut() else { return };
    let (settings, port) = (&running.settings.ml, running.settings.ports.ml);
    if !settings.enabled || !ml::installed(layout) {
      return;
    }
    let idle = Duration::from_secs(u64::from(settings.idle_minutes) * 60);
    match ml::Relay::start(layout, port, idle, running.root.clone(), running.heavy.clone()) {
      Ok(relay) => running.ml = Some(relay),
      Err(error) => {
        let problem = say!(
          "IA indisponible jusqu'au prochain démarrage : port {port} : {error}",
          "AI unavailable until the next start: port {port}: {error}",
        );
        self.shared.log.note(&problem);
        self.shared.update(|status| status.ml_problem = Some(problem));
      }
    }
  }

  fn start_role(&mut self, role: &'static str) -> io::Result<()> {
    let api = role == "api";
    let trial = self.trial.is_some();
    let wanted = api && !trial && self.running.as_ref().is_some_and(|running| running.settings.web.lan);
    // Sans administrateur, ou si la base ne répond pas, l'interface reste réservée à cette machine.
    let owned = wanted && self.with_base(|postgres| postgres.has_admin()).unwrap_or(false);
    let lan = owned && self.firewall_allows();
    if api {
      self.shared.update(|status| status.lan_blocked = owned && !lan);
      if owned && !lan {
        self.shared.log.note(pick(
          "le pare-feu de Windows n'a pas de règle pour l'interface : elle reste réservée à cette machine",
          "Windows Firewall has no rule for the interface: it stays limited to this computer",
        ));
      }
    }
    let pause = if api { None } else { self.wanted_pause() };
    let layout = &self.layout;
    let Some(running) = self.running.as_ref() else { return Ok(()) };
    let door = match (api, trial) {
      (false, _) => running.door,
      (true, false) => Door { port: running.settings.web.port, lan },
      // Une version à l'essai ouvre à une adresse que personne ne connaît : aucune photo ne lui est confiée.
      (true, true) => Door { port: free_port()?, lan: false },
    };
    let job = Job::new()?;
    let folder = layout.part("server");
    let jobs: Vec<&Job> = if api { vec![&running.root, &job] } else { vec![&running.root, &running.heavy, &job] };
    let (process, streams) = Launch {
      program: layout.part("node").join("node.exe"),
      args: immich::args(role),
      folder: &folder,
      env: immich::env(layout, &running.settings, &running.secrets, role, door, running.ml.is_some()),
      jobs: &jobs,
      low_priority: !api,
    }
    .spawn()?;
    drop(jobs);
    let (launch, opened) = self.follow(role, streams.output);
    let mut service = Service { name: role, launch, opened, process, input: streams.input, job, cpu: 0 };
    let Some(running) = self.running.as_mut() else { return Ok(()) };
    if api {
      running.health = (Instant::now() + Duration::from_secs(60), 0);
      running.api = Some(service);
      running.door = door;
      self.shared.migrating.store(false, Ordering::SeqCst);
    } else {
      // Avant même qu'ils soient prêts : ils ne commencent rien pendant une pause.
      if let Some(reason) = pause {
        service.tell(json!({ "op": "pause", "reason": reason.id() }));
      }
      running.worker = Some(service);
      self.show_pause(pause);
    }
    Ok(())
  }

  fn wait(
    &self,
    process: &Process,
    name: &str,
    timeout: Duration,
    mut ready: impl FnMut() -> bool,
  ) -> io::Result<()> {
    let start = Instant::now();
    while !ready() {
      if let Some(code) = process.exited() {
        // Laisser au journal le temps de recevoir la dernière ligne.
        std::thread::sleep(Duration::from_millis(200));
        let last = self.last_line(name);
        return Err(io::Error::other(say!(
          "{name} s'est arrêté (code {code}) : {last}",
          "{name} stopped (code {code}): {last}",
        )));
      }
      if self.cancelled() {
        return Err(io::Error::other(pick("démarrage interrompu", "start interrupted")));
      }
      if start.elapsed() > timeout {
        return Err(io::Error::other(say!(
          "{name} n'est pas prêt après {} s",
          "{name} is not ready after {} s",
          timeout.as_secs(),
        )));
      }
      std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
  }

  fn last_line(&self, name: &str) -> String {
    logs::tail(&self.layout.dir("logs"), name, 1).unwrap_or_default().concat()
  }

  /// Range la sortie d'un processus dans son journal et relaie ses événements. Rend son numéro de lancement, et de quoi
  /// savoir s'il a déjà envoyé un événement.
  fn follow(&mut self, name: &'static str, output: File) -> (u64, Arc<AtomicBool>) {
    self.launches += 1;
    let (shared, launch) = (self.shared.clone(), self.launches);
    let log = Log::new(&shared.layout.dir("logs"), name);
    let heard = Arc::new(AtomicBool::new(false));
    let opened = heard.clone();
    let _ = std::thread::Builder::new().name(name.into()).stack_size(256 << 10).spawn(move || {
      logs::each_line(output, |line| {
        let event = immich::parse_event(line);
        if event.is_some() {
          heard.store(true, Ordering::SeqCst);
        }
        match event {
          // Lu aussi pendant un arrêt, quand le superviseur n'écoute plus les ordres.
          Some(Event::Migration { active }) => shared.migrating.store(active, Ordering::SeqCst),
          Some(event) => shared.send(Order::Event(name, launch, event)),
          None => log.write(line),
        }
      });
      shared.send(Order::Closed);
    });
    (launch, opened)
  }

  // ----- Arrêt -----

  fn stop(&mut self, patience: Duration) {
    let Some(mut running) = self.running.take() else {
      self.shared.update(|status| (status.phase, status.message) = (Phase::Stopped, String::new()));
      return;
    };
    self.step(Phase::Stopping, "");
    let mut roles: Vec<Service> = [running.worker.take(), running.api.take()].into_iter().flatten().collect();
    for service in &mut roles {
      service.tell(json!({ "op": "stop" }));
    }
    self.wait_roles(roles, patience);
    running.ml = None;
    running.heavy.terminate();
    if let Some(valkey) = running.valkey.take() {
      valkey::shutdown(running.settings.ports.valkey, &running.secrets.valkey);
      if valkey.process.wait(Duration::from_secs(10)).is_none() {
        self.shared.log.note(pick("valkey ne s'arrête pas, arrêt forcé", "valkey does not stop, forcing it"));
      }
    }
    let base = &running.postgres.process;
    if base.exited().is_none() {
      if let Err(error) = postgres::interrupt(base.id) {
        self.shared.log.note(&say!("arrêt de la base : {error}", "stopping the database: {error}"));
      } else if base.wait(CLOSING).is_none() {
        self.shared.log.note(pick(
          "la base ne s'arrête pas, arrêt forcé : elle rejouera son journal au prochain démarrage",
          "the database does not stop, forcing it: it will replay its log at the next start",
        ));
      }
    }
    running.root.terminate();
    drop(running);
    (self.paused, self.watching, self.up_since) = (None, false, None);
    *lock(&self.shared.maintenance_url) = None;
    self.shared.update(|status| {
      status.started_at = None;
      status.paused = None;
      status.components.clear();
      status.queues.clear();
      status.addresses.clear();
      status.restart_needed = false;
      status.setup_needed = false;
      status.lan_blocked = false;
      (status.ml_problem, status.ml_runtime_missing) = (None, false);
      status.backup.running = false;
    });
    self.step(Phase::Stopped, "");
  }

  /// Attend la fin des deux rôles, plus longtemps si une migration est en cours et que rien ne presse. Celui qui charge
  /// encore son code ne lit pas ses ordres et n'a rien ouvert : l'attendre, jusqu'à vingt secondes, ne servirait à rien.
  fn wait_roles(&self, mut roles: Vec<Service>, patience: Duration) {
    let asked = Instant::now();
    let mut end = asked + patience;
    while let Some(first) = roles.first() {
      first.process.wait(end.saturating_duration_since(Instant::now()).min(Duration::from_millis(100)));
      let now = Instant::now();
      if patience >= PATIENCE && self.shared.migrating.load(Ordering::SeqCst) {
        end = (now + patience).min(asked + MIGRATION);
      }
      roles.retain(|service| {
        let outcome = if service.process.exited().is_some() {
          pick("arrêté en", "stopped in")
        } else if !service.opened.load(Ordering::SeqCst) {
          pick("interrompu pendant son chargement, en", "interrupted while loading, in")
        } else if now >= end {
          pick("ne s'arrête pas, arrêt forcé après", "does not stop, forced after")
        } else {
          return true;
        };
        self.shared.log.note(&format!("{} {outcome} {:.1} s", service.name, asked.elapsed().as_secs_f32()));
        service.job.terminate();
        false
      });
    }
  }

  // ----- Surveillance -----

  fn event(&mut self, name: &'static str, launch: u64, event: Event) {
    let Some(running) = self.running.as_mut() else { return };
    let service = match name {
      "api" => running.api.as_ref(),
      "microservices" => running.worker.as_ref(),
      _ => None,
    };
    if service.is_none_or(|service| service.launch != launch) {
      return;
    }
    match (name, event) {
      ("api", Event::Ready { maintenance }) if self.trial.is_some() => {
        if maintenance {
          self.fail(pick(
            "Immich est en maintenance, terminez-la d'abord",
            "Immich is in maintenance, finish it first",
          ));
        } else if running.worker.is_none() {
          self.relaunch("microservices");
        }
      }
      ("api", Event::Ready { maintenance }) => {
        running.health = (Instant::now(), 0);
        let door = running.door;
        let idle = running.worker.is_none();
        self.step(if maintenance { Phase::Maintenance } else { Phase::Running }, "");
        self.up_since.get_or_insert_with(Instant::now);
        if idle && !maintenance {
          self.relaunch("microservices");
        }
        self.shared.update(|status| {
          status.started_at.get_or_insert_with(logs::timestamp);
          status.url = format!("http://127.0.0.1:{}", door.port);
          status.addresses = if door.lan { lan_addresses(door.port) } else { Vec::new() };
        });
        if !maintenance {
          self.check_owner();
        }
      }
      ("microservices", Event::Ready { .. }) if self.trial.is_some() => self.confirm_update(),
      ("microservices", Event::Ready { .. }) => {
        if valkey::forgotten(&self.layout).exists()
          && let Some(worker) = running.worker.as_mut()
        {
          worker.tell(json!({ "op": "requeue-missing" }));
        }
        self.regulate();
      }
      ("microservices", Event::Requeued { error: None }) => drop(fs::remove_file(valkey::forgotten(&self.layout))),
      ("microservices", Event::Playback { active }) => {
        self.watching = active;
        self.limit_cpu();
        self.regulate();
      }
      (_, Event::Maintenance { url }) => *lock(&self.shared.maintenance_url) = url,
      (_, Event::Queues { counts }) => self.shared.update(|status| status.queues = counts),
      (_, Event::Suspend { pid }) => self.suspend(pid, true),
      (_, Event::Resume { pid }) => self.suspend(pid, false),
      ("api", Event::Password { email, login, error }) => {
        if let Some(answer) = running.password.take() {
          let _ = answer.send(password_outcome(email, login, error.as_deref()));
        }
      }
      _ => {}
    }
  }

  fn change_password(&mut self, order: Value, answer: PasswordAnswer) {
    let ready = lock(&self.shared.status).phase == Phase::Running;
    let running = self.running.as_mut().filter(|_| ready);
    let Some((api, waiting)) = running.and_then(|running| Some((running.api.as_mut()?, &mut running.password))) else {
      let _ = answer.send(Err(pick("Immich doit être en marche.", "Immich must be running.").into()));
      return;
    };
    api.tell(order);
    *waiting = Some(answer);
  }

  fn suspend(&self, id: u32, suspend: bool) {
    let Some(running) = &self.running else { return };
    let jobs = [running.worker.as_ref(), running.api.as_ref()];
    if !jobs.into_iter().flatten().any(|service| service.job.suspend(id, suspend).is_ok()) {
      self.shared.log.note(&say!(
        "suspension refusée : le processus {id} n'appartient pas à Immich",
        "suspension refused: process {id} does not belong to Immich",
      ));
    }
  }

  fn check_services(&mut self) {
    let Some(running) = self.running.as_mut() else { return };
    let valkey = running.valkey.as_ref().and_then(|service| service.process.exited());
    if running.postgres.process.exited().is_some() || valkey.is_some() {
      let name = match valkey {
        Some(_) => pick("la file des tâches", "the job queue"),
        None => pick("la base de données", "the database"),
      };
      self.shared.log.note(&say!("{name} s'est arrêtée, redémarrage complet", "{name} stopped, full restart"));
      if running.api_retry.failed(Instant::now()) {
        let retry = std::mem::take(&mut running.api_retry);
        self.stop(IMPATIENCE);
        self.start();
        if let Some(running) = self.running.as_mut() {
          running.api_retry = Retry { at: None, ..retry };
        }
      } else {
        self.fail(&say!("{name} s'arrête sans cesse, voir les journaux", "{name} keeps stopping, see the logs"));
      }
      return;
    }
    for role in ["api", "microservices"] {
      let Some(running) = self.running.as_mut() else { return };
      let slot = if role == "api" { &mut running.api } else { &mut running.worker };
      let Some(code) = slot.as_ref().and_then(|service| service.process.exited()) else { continue };
      if let Some(service) = slot.take() {
        // Un ffmpeg orphelin continuerait à occuper le processeur.
        service.job.terminate();
      }
      if role == "microservices" {
        self.watching = false;
        self.limit_cpu();
      }
      self.shared.log.note(&say!("{role} s'est arrêté, code {code}", "{role} stopped, code {code}"));
      self.role_ended(role, code);
    }
  }

  fn role_ended(&mut self, role: &'static str, code: u32) {
    let Some(running) = self.running.as_mut() else { return };
    if code == immich::EXIT_MAINTENANCE {
      return;
    }
    let reopening = role == "api" && std::mem::take(&mut running.reopening);
    if self.trial.is_some() && code != immich::EXIT_RESTART && !reopening {
      let last = self.last_line(role);
      self.fail(&say!("{role} s'est arrêté (code {code}) : {last}", "{role} stopped (code {code}): {last}"));
      return;
    }
    if code == immich::EXIT_RESTART || reopening {
      if role == "api" {
        self.step(Phase::Starting, pick("Immich redémarre", "Immich is restarting"));
      } else if running.api.is_none() || lock(&self.shared.status).phase != Phase::Running {
        // Ils reviendront avec l'interface, sauf si celle-ci passe en maintenance.
        return;
      }
      self.relaunch(role);
      return;
    }
    let retry = if role == "api" { &mut running.api_retry } else { &mut running.worker_retry };
    let retrying = retry.failed(Instant::now());
    if role == "api" {
      if retrying {
        self.step(Phase::Starting, pick(
          "Immich s'est arrêté, reprise automatique",
          "Immich stopped, restarting automatically",
        ));
      } else {
        let last = self.last_line(role);
        self.fail(&say!("Immich s'arrête sans cesse : {last}", "Immich keeps stopping: {last}"));
      }
    } else if !retrying {
      self.shared.log.note(pick(
        "les traitements s'arrêtent sans cesse : l'interface reste ouverte, traitements suspendus",
        "background work keeps stopping: the interface stays open, background work is suspended",
      ));
    }
  }

  fn relaunch(&mut self, role: &'static str) {
    if let Err(error) = self.start_role(role) {
      self.shared.log.note(&say!("{role} : {error}", "{role}: {error}"));
      self.role_ended(role, 1);
    }
  }

  fn tick(&mut self) {
    self.check_services();
    self.check_copy();
    let now = Instant::now();
    if self.running.is_none() {
      self.measure();
      return;
    }
    for role in ["api", "microservices"] {
      let Some(running) = self.running.as_mut() else { return };
      let retry = if role == "api" { &mut running.api_retry } else { &mut running.worker_retry };
      if retry.due(now) {
        self.relaunch(role);
      }
    }
    if self.trial.is_some_and(|end| end < now) {
      self.fail(pick(
        "la nouvelle version n'est pas prête après une demi-heure",
        "the new version is not ready after half an hour",
      ));
      return;
    }
    if lock(&self.shared.status).phase == Phase::Running {
      self.check_owner();
    }
    self.plan_backup();
    self.plan_copy();
    self.plan_search();
    self.check_health(now);
    self.regulate();
    if let Some(relay) = self.running.as_ref().and_then(|running| running.ml.as_ref()) {
      relay.tick(self.shortages.memory);
      let (problem, missing) = (relay.problem(), !relay.equipped());
      self.shared.update(|status| (status.ml_problem, status.ml_runtime_missing) = (problem, missing));
    }
    self.measure();
  }

  /// Un processus vivant peut être bloqué : après quatre silences, l'interface est relancée.
  fn check_health(&mut self, now: Instant) {
    let ready = lock(&self.shared.status).phase == Phase::Running;
    let Some(running) = self.running.as_mut().filter(|_| ready) else { return };
    let Some(api) = running.api.as_ref().filter(|_| now >= running.health.0) else { return };
    let answer = http::get(running.door.port, "/api/server/ping", Duration::from_secs(3));
    let failures = if answer.is_ok_and(|(code, _)| code == 200) { 0 } else { running.health.1 + 1 };
    running.health = (now + HEALTH_EVERY, failures);
    if failures >= 4 {
      self.shared.log.note(pick(
        "l'interface ne répond plus, relance",
        "the interface no longer answers, restarting it",
      ));
      api.process.terminate();
    }
  }

  /// Tant qu'aucun compte n'existe, le premier visiteur deviendrait administrateur : le réseau local attend.
  fn check_owner(&mut self) {
    let Some(running) = self.running.as_ref().filter(|running| !running.owned) else { return };
    let answer = http::get(running.door.port, "/api/server/config", Duration::from_secs(3));
    let config = answer.ok().and_then(|(_, body)| serde_json::from_str::<serde_json::Value>(&body).ok());
    let Some(exists) = config.and_then(|config| config["isInitialized"].as_bool()) else { return };
    self.shared.update(|status| status.setup_needed = !exists);
    let closed = running.settings.web.lan && !running.door.lan && !lock(&self.shared.status).lan_blocked;
    if !exists || (closed && !self.with_base(|postgres| postgres.has_admin()).unwrap_or(false)) {
      return;
    }
    let Some(running) = self.running.as_mut() else { return };
    running.owned = true;
    if closed {
      self.shared.log.note(pick(
        "compte administrateur créé : ouverture au réseau local",
        "administrator account created: opening to the local network",
      ));
      self.reopen_api();
    }
  }

  fn firewall_allows(&self) -> bool {
    let web = self.shared.settings().web;
    !web.check_firewall || firewall::allows(&self.layout, web.port)
  }

  /// Relance l'interface seule, avec l'adresse qui convient maintenant.
  fn reopen_api(&mut self) {
    let Some(running) = self.running.as_mut() else { return };
    if let Some(api) = running.api.as_mut() {
      running.reopening = true;
      api.tell(json!({ "op": "stop" }));
    }
  }

  fn measure(&mut self) {
    let before = self.meter.clock();
    let machine = self.meter.read();
    let elapsed = self.meter.clock().saturating_sub(before).max(1) as f32;
    let components = self.running.as_mut().map_or_else(Vec::new, |running| running.measure(elapsed));
    let disks = disks(&self.layout.data);
    self.shared.update(|status| {
      status.machine = machine;
      status.disks = disks;
      status.components = components;
    });
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64;
    let sample = lock(&self.shared.status).sample(now);
    lock(&self.shared.history).push(sample);
  }

  // ----- Régulation -----

  /// Pause qui convient maintenant, par ordre d'importance.
  fn wanted_pause(&mut self) -> Option<Reason> {
    let settings = self.shared.settings().limits;
    let machine = Meter::default().read();
    let disk = tightest(&self.layout.data);
    let full = self.shortages.disk;
    // Sans réponse de Windows, rien ne dit que la place manque.
    let room = disk.as_ref().map_or(u64::MAX, |disk| disk.free_mb);
    self.shortages.update(&settings, machine.free_mb, machine.commit_free_mb, room);
    if let Some(disk) = disk.filter(|_| self.shortages.disk && !full) {
      let (name, left) = (disk.name, logs::gigabytes(disk.free_mb));
      self.shared.tell(false, &say!(
        "Le disque {name} est presque plein : il reste {left}. Les traitements d'Immich sont en pause.",
        "Drive {name} is almost full: {left} left. Immich background work is paused.",
      ));
    }
    if self.trial.is_some() {
      return Some(Reason::Trial);
    }
    match self.user_pause {
      Some(Some(until)) if until <= Instant::now() => self.user_pause = None,
      Some(_) => return Some(Reason::User),
      None => {}
    }
    let time = logs::now();
    if !in_window(&settings.window, u32::from(time.wHour) * 60 + u32::from(time.wMinute)) {
      return Some(Reason::Schedule);
    }
    if self.shortages.memory {
      return Some(Reason::Memory);
    }
    if self.shortages.disk {
      return Some(Reason::Disk);
    }
    self.watching.then_some(Reason::Playback)
  }

  /// Plafond de processeur des traitements, relevé le temps d'une lecture vidéo convertie au vol.
  fn limit_cpu(&self) {
    let Some(running) = &self.running else { return };
    let limits = &running.settings.limits;
    let percent = if self.watching { limits.cpu_percent.max(limits.playback_percent) } else { limits.cpu_percent };
    if let Err(error) = running.heavy.limit_cpu(percent) {
      self.shared.log.note(&say!(
        "plafond de processeur non appliqué : {error}",
        "processor limit not applied: {error}",
      ));
    }
  }

  fn regulate(&mut self) {
    let wanted = self.wanted_pause();
    if wanted == self.paused {
      return;
    }
    let Some(worker) = self.running.as_mut().and_then(|running| running.worker.as_mut()) else { return };
    match wanted {
      Some(reason) => worker.tell(json!({ "op": "pause", "reason": reason.id() })),
      None => worker.tell(json!({ "op": "resume" })),
    }
    let text = match wanted {
      Some(reason) => say!("traitements en pause, {}", "background work paused, {}", reason.label()),
      None => pick("traitements repris", "background work resumed").into(),
    };
    self.shared.log.note(&text);
    self.show_pause(wanted);
  }

  /// Retient et montre la pause demandée aux traitements.
  fn show_pause(&mut self, pause: Option<Reason>) {
    self.paused = pause;
    self.shared.update(|status| {
      status.paused = pause;
      if pause != Some(Reason::User) {
        status.paused_until = None;
      }
    });
  }

  fn apply(&mut self) {
    self.follow_folders();
    let settings = self.shared.settings();
    let mut restart_needed = false;
    if let Some(running) = self.running.as_mut() {
      if let Err(error) = running.heavy.limit_memory(Some(settings.limits.max_heavy_mb)) {
        self.shared.log.note(&say!("plafond de mémoire non appliqué : {error}", "memory limit not applied: {error}"));
      }
      let current = &mut running.settings;
      current.limits = settings.limits.clone();
      restart_needed = settings.web.public_url != current.web.public_url || settings.ports != current.ports || settings.ml != current.ml;
      // Pendant l'essai d'une version, l'interface reste cachée : elle suivra ces réglages en rouvrant.
      let moved = |web: &Web| (web.port, web.lan, web.check_firewall);
      let same = moved(&current.web) == moved(&settings.web);
      current.web = Web { public_url: std::mem::take(&mut current.web.public_url), ..settings.web.clone() };
      // Une règle a pu être créée depuis le dernier refus du pare-feu.
      let blocked = lock(&self.shared.status).lan_blocked;
      if self.trial.is_none() && (!same || (blocked && self.firewall_allows())) {
        self.reopen_api();
      }
    }
    self.limit_cpu();
    self.shared.update(|status| {
      status.public_url = settings.web.public_url.clone();
      status.restart_needed = restart_needed;
    });
    self.regulate();
  }
}

/// Réponse d'Immich à un changement de mot de passe, telle qu'il faut la montrer.
fn password_outcome(email: Option<String>, login: bool, error: Option<&str>) -> Result<String, String> {
  match (email, error) {
    (Some(email), None) if login => Ok(email),
    (Some(email), None) => Err(say!(
      "Le mot de passe de {email} est changé, mais le fichier immich.json interdit de s'en servir : mettez-y passwordLogin.enabled à true.",
      "The password of {email} is changed, but the file immich.json forbids using it: set passwordLogin.enabled to true in it.",
    )),
    (_, Some("no-admin")) => Err(pick(
      "Aucun compte administrateur n'existe encore : ouvrez Immich pour le créer.",
      "There is no administrator account yet: open Immich to create it.",
    ).into()),
    // Immich écrit en plusieurs fois : le mot de passe est peut-être déjà changé.
    (_, error) => Err(say!(
      "Immich n'est pas allé au bout ({}). Essayez le nouveau mot de passe ; s'il est refusé, recommencez.",
      "Immich did not finish ({}). Try the new password; if it is rejected, start again.",
      error.unwrap_or(pick("réponse illisible", "unreadable answer")),
    )),
  }
}

fn clock_in(minutes: u32) -> String {
  let time = logs::now();
  let total = (u32::from(time.wHour) * 60 + u32::from(time.wMinute) + minutes) % 1440;
  format!("{:02}:{:02}", total / 60, total % 60)
}

/// Port que personne n'utilise, réservé à cette machine.
fn free_port() -> io::Result<u16> {
  Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port())
}

/// Vrai si un programme de cette machine utilise déjà ce port.
///
/// Windows laisserait prendre 127.0.0.1 à un programme qui écoute partout, et ses visiteurs arriveraient chez nous : il
/// faut donc aussi regarder si quelqu'un répond.
pub fn is_taken(port: u16) -> bool {
  let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
  TcpListener::bind(address).is_err() || TcpStream::connect_timeout(&address, Duration::from_millis(100)).is_ok()
}

/// Adresses de cette machine que d'autres appareils du même réseau peuvent essayer.
fn lan_addresses(port: u16) -> Vec<String> {
  let name = std::env::var("COMPUTERNAME").unwrap_or_default();
  let Ok(addresses) = (name.as_str(), port).to_socket_addrs() else { return Vec::new() };
  addresses
    .filter(|address| matches!(address.ip(), IpAddr::V4(ip) if firewall::is_near(ip)))
    .map(|address| format!("http://{address}"))
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn retries_are_spaced_then_stop() {
    let start = Instant::now();
    let mut retry = Retry::default();
    for _ in 0..MAX_FAILURES {
      assert!(retry.failed(start));
    }
    assert!(!retry.due(start) && retry.due(start + Duration::from_secs(60)));
    assert!(!retry.failed(start) && !retry.due(start + Duration::from_secs(600)));
    // Une panne isolée longtemps après repart de zéro.
    assert!(retry.failed(start + FAILURE_WINDOW + Duration::from_secs(1)));
    assert_eq!(retry.failures, 1);
  }

  #[test]
  fn each_shortage_ends_with_its_own_margin() {
    let limits = Settings::default().limits;
    let (memory, commit, disk) = (limits.min_free_mb, limits.min_commit_mb, limits.min_disk_mb);
    let mut shortages = Shortages::default();
    let mut seen = |free, reserve, place| {
      shortages.update(&limits, free, reserve, place);
      (shortages.memory, shortages.disk)
    };
    assert_eq!(seen(memory, commit, disk), (false, false));
    assert_eq!(seen(memory - 1, commit, disk), (true, false));
    // Un disque plein pendant ce temps ne fait pas oublier la marge de la mémoire.
    assert_eq!(seen(memory, commit, disk - 1), (true, true));
    assert_eq!(seen(memory + MEMORY_MARGIN_MB, commit, disk), (true, true));
    assert_eq!(seen(memory + MEMORY_MARGIN_MB, commit + MEMORY_MARGIN_MB, disk), (false, true));
    assert_eq!(seen(memory, commit, disk + DISK_MARGIN_MB), (false, false));
  }

  #[test]
  fn a_changed_password_is_only_announced_if_it_opens_the_door() {
    let email = || Some("a@b.fr".to_owned());
    assert_eq!(password_outcome(email(), true, None), Ok("a@b.fr".into()));
    assert!(password_outcome(email(), false, None).unwrap_err().contains("immich.json"));
    assert!(password_outcome(None, false, Some("no-admin")).unwrap_err().contains("administrateur"));
    assert!(password_outcome(None, false, Some("failed")).unwrap_err().contains("failed"));
  }

  #[test]
  fn a_port_in_use_is_seen_until_it_is_released() {
    let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = other.local_addr().unwrap().port();
    assert!(is_taken(port));
    drop(other);
    assert!(!is_taken(port));
  }
}