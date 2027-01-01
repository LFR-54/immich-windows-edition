//! Relais vers l'IA : Python ne tourne que lorsqu'Immich lui confie du travail.
//!
//! Le relais répond lui-même au contrôle de présence. À la première vraie demande il démarre le service, lui
//! transmet les demandes une connexion à la fois, puis l'arrête après un temps d'inactivité.

use crate::http;
use crate::job::{Job, Usage};
use crate::language::pick;
use crate::layout::Layout;
use crate::logs::{Log, each_line};
use crate::process::{FIRST_RUN, Launch, Process, environment, system};
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SetThreadErrorMode, THREAD_ERROR_MODE};
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::HSTRING;

const MAX_HEAD: usize = 64 << 10;
/// Immich n'envoie que quelques demandes à la fois, et Python les traite une par une.
const MAX_CLIENTS: usize = 16;
/// Silence toléré pendant l'envoi d'une demande.
const NETWORK_TIMEOUT: Duration = Duration::from_secs(60);
/// La première demande peut attendre le téléchargement de plus d'un gigaoctet de modèles.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3600);
/// Repos imposés, en secondes, après chaque arrêt inattendu : presque toujours, la mémoire manque encore.
const RESTS: [u64; 4] = [5, 60, 300, 1800];
/// Sans nouvel incident pendant ce temps, on oublie les précédents.
const STEADY: Duration = Duration::from_secs(600);
/// Une demande patiente pendant un repos. La refuser tout de suite ferait échouer en quelques secondes l'analyse de
/// milliers de photos ; au-delà de cinq minutes, Immich n'écouterait plus la réponse.
const HOLD: Duration = Duration::from_secs(240);
/// Bibliothèques de Visual C++ qu'il faut au moteur d'IA et qu'un Windows neuf n'a pas.
const RUNTIME: [&str; 2] = ["msvcp140.dll", "msvcp140_1.dll"];

pub struct Relay(Arc<State>);

struct State {
  address: SocketAddr,
  layout: Layout,
  log: Log,
  root: Arc<Job>,
  heavy: Arc<Job>,
  idle: Duration,
  backend: Mutex<Option<Backend>>,
  falls: Mutex<Falls>,
  clients: AtomicUsize,
  /// Demandes confiées à Python.
  active: AtomicUsize,
  last: Mutex<Instant>,
  stopping: AtomicBool,
  /// Visual C++ a été chargé : plus besoin de l'essayer, jusqu'au prochain arrêt inattendu du service.
  equipped: AtomicBool,
}

struct Backend {
  process: Process,
  job: Job,
  port: u16,
  /// Gardée ouverte : sa fermeture demanderait au service de s'arrêter.
  _input: std::fs::File,
}

/// Arrêts inattendus rapprochés.
#[derive(Default)]
struct Falls {
  count: usize,
  /// Fin du repos qui suit le dernier.
  rested: Option<Instant>,
}

impl Falls {
  fn add(&mut self, now: Instant) {
    let old = self.rested.is_none_or(|rested| now.duration_since(rested) > STEADY);
    self.count = if old { 1 } else { self.count + 1 };
    self.rested = Some(now + Duration::from_secs(RESTS[self.count.min(RESTS.len()) - 1]));
  }

  fn resting(&self, now: Instant) -> bool {
    self.rested.is_some_and(|rested| rested > now)
  }

  /// Un arrêt isolé passe inaperçu ; à partir du deuxième, l'utilisateur peut y faire quelque chose.
  fn problem(&self, now: Instant) -> Option<String> {
    let recent = self.rested.is_some_and(|rested| now.duration_since(rested) < STEADY);
    (recent && self.count > 1).then(|| {
      say!(
        "L'IA s'est arrêtée {} fois de suite, sans doute faute de mémoire. Elle réessaie de plus en plus rarement.",
        "The AI stopped {} times in a row, probably for lack of memory. It retries less and less often.",
        self.count,
      )
    })
  }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
  mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn installed(layout: &Layout) -> bool {
  program(layout).exists()
}

/// Mêmes endroits que `ml/start.py`, qui ne cherche ces bibliothèques nulle part ailleurs.
fn equipped(folders: [&Path; 2]) -> bool {
  RUNTIME.iter().all(|name| folders.iter().any(|folder| loads(&folder.join(name))))
}

/// Chargée puis rendue aussitôt : un fichier abîmé, ou d'une autre architecture, est là et ne sert à rien.
fn loads(library: &Path) -> bool {
  let (name, mut before) = (HSTRING::from(library), THREAD_ERROR_MODE::default());
  // SAFETY: the name is a valid null-terminated string, and a loaded library is released once. The error mode only
  // belongs to this thread: without it, Windows would show a message box for a damaged file.
  unsafe {
    let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut before));
    let loaded = LoadLibraryExW(&name, None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    let _ = SetThreadErrorMode(before, None);
    loaded.and_then(|library| FreeLibrary(library)).is_ok()
  }
}

fn missing_runtime() -> &'static str {
  pick(
    "Les visages et la recherche par contenu demandent Microsoft Visual C++ (x64), qui manque ou ne se charge pas.",
    "Faces and smart search need Microsoft Visual C++ (x64), which is missing or does not load.",
  )
}

fn program(layout: &Layout) -> PathBuf {
  layout.part("ml").join("python").join("python.exe")
}

impl Relay {
  pub fn start(layout: &Layout, port: u16, idle: Duration, root: Arc<Job>, heavy: Arc<Job>) -> io::Result<Self> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let state = Arc::new(State {
      address: listener.local_addr()?,
      layout: layout.clone(),
      log: Log::new(&layout.dir("logs"), "ml"),
      root,
      heavy,
      idle,
      backend: Mutex::new(None),
      falls: Mutex::default(),
      clients: AtomicUsize::new(0),
      active: AtomicUsize::new(0),
      last: Mutex::new(Instant::now()),
      stopping: AtomicBool::new(false),
      equipped: AtomicBool::new(false),
    });
    if !state.equipped() {
      state.log.note(missing_runtime());
    }
    let accepting = state.clone();
    std::thread::Builder::new().name("relais-ia".into()).stack_size(256 << 10).spawn(move || {
      for client in listener.incoming() {
        if accepting.stopping.load(Ordering::SeqCst) {
          return;
        }
        let (Ok(mut client), state) = (client, accepting.clone()) else { continue };
        if state.clients.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS {
          state.clients.fetch_sub(1, Ordering::SeqCst);
          let _ = reply(&mut client, "503 Service Unavailable", pick(
            "trop de demandes à la fois",
            "too many requests at once",
          ));
          continue;
        }
        let serving = state.clone();
        let started = std::thread::Builder::new().name("ia".into()).stack_size(256 << 10).spawn(move || {
          if let Err(error) = serving.serve(client) {
            serving.log.note(&say!("demande interrompue : {error}", "request interrupted: {error}"));
          }
          serving.clients.fetch_sub(1, Ordering::SeqCst);
        });
        if started.is_err() {
          state.clients.fetch_sub(1, Ordering::SeqCst);
        }
      }
    })?;
    Ok(Self(state))
  }

  /// Arrête Python s'il ne sert plus, sans attendre le délai si la mémoire manque. Appelé régulièrement par le superviseur.
  pub fn tick(&self, short: bool) {
    let state = &self.0;
    // Un démarrage en cours garde le verrou : ne pas bloquer le superviseur.
    let Ok(mut backend) = state.backend.try_lock() else { return };
    let ended = backend.as_ref().is_some_and(|backend| backend.process.exited().is_some());
    let unused = state.active.load(Ordering::SeqCst) == 0 && (short || lock(&state.last).elapsed() >= state.idle);
    if ended {
      state.fell(&mut backend);
    } else if unused && let Some(backend) = backend.take() {
      state.log.note(pick("service arrêté faute de demandes", "service stopped, no more requests"));
      backend.job.terminate();
    }
  }

  /// Ce qui empêche l'IA de servir en ce moment.
  pub fn problem(&self) -> Option<String> {
    if self.equipped() { lock(&self.0.falls).problem(Instant::now()) } else { Some(missing_runtime().into()) }
  }

  /// Visual C++ est installé.
  pub fn equipped(&self) -> bool {
    self.0.equipped()
  }

  pub fn usage(&self) -> Usage {
    let backend = self.0.backend.try_lock();
    backend.ok().and_then(|backend| backend.as_ref().map(|backend| backend.job.usage())).unwrap_or_default()
  }
}

impl Drop for Relay {
  fn drop(&mut self) {
    self.0.stopping.store(true, Ordering::SeqCst);
    // Une connexion à soi-même débloque l'attente du prochain client et libère le port.
    let _ = TcpStream::connect_timeout(&self.0.address, Duration::from_secs(1));
    if let Some(backend) = lock(&self.0.backend).take() {
      backend.job.terminate();
    }
  }
}

/// Compte une demande en cours, même si elle se termine par une erreur.
struct Busy<'a>(&'a State);

impl<'a> Busy<'a> {
  fn new(state: &'a State) -> Self {
    state.active.fetch_add(1, Ordering::SeqCst);
    Self(state)
  }
}

impl Drop for Busy<'_> {
  fn drop(&mut self) {
    *lock(&self.0.last) = Instant::now();
    self.0.active.fetch_sub(1, Ordering::SeqCst);
  }
}

impl State {
  /// L'utilisateur l'installe pendant qu'Immich tourne : on cherche jusqu'à le trouver.
  fn equipped(&self) -> bool {
    self.equipped.load(Ordering::SeqCst) || {
      let found = equipped([&self.layout.part("ml").join("python"), &system()]);
      self.equipped.store(found, Ordering::SeqCst);
      found
    }
  }

  fn serve(&self, mut client: TcpStream) -> io::Result<()> {
    client.set_read_timeout(Some(NETWORK_TIMEOUT))?;
    client.set_write_timeout(Some(NETWORK_TIMEOUT))?;
    let received = read_head(&mut client)?;
    if received.is_empty() {
      return Ok(());
    }
    if received.starts_with(b"GET /ping ") {
      return reply(&mut client, "200 OK", "pong");
    }
    let Some(request) = Request::parse(&received) else {
      return reply(&mut client, "411 Length Required", pick("longueur attendue", "length required"));
    };
    let _busy = Busy::new(self);
    let port = match self.ensure_backend() {
      Ok(port) => port,
      Err(error) => {
        let _ = reply(&mut client, "503 Service Unavailable", pick("IA indisponible", "AI unavailable"));
        return Err(error);
      }
    };
    let mut server = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
    server.set_write_timeout(Some(NETWORK_TIMEOUT))?;
    server.set_read_timeout(Some(ANSWER_TIMEOUT))?;
    server.write_all(&request.head)?;
    server.write_all(request.start)?;
    if io::copy(&mut (&client).take(request.rest), &mut server)? != request.rest {
      return Err(io::ErrorKind::UnexpectedEof.into());
    }
    io::copy(&mut server, &mut client).map(drop)
  }

  /// Le service s'est arrêté de lui-même.
  fn fell(&self, slot: &mut Option<Backend>) {
    if let Some(backend) = slot.take() {
      backend.job.terminate();
    }
    self.equipped.store(false, Ordering::SeqCst);
    let mut falls = lock(&self.falls);
    falls.add(Instant::now());
    self.log.note(&say!(
      "le service s'est arrêté de lui-même, {} fois de suite",
      "the service stopped on its own, {} times in a row",
      falls.count,
    ));
  }

  /// Rend le port du service, démarré et prêt. Les demandes simultanées attendent le même démarrage.
  fn ensure_backend(&self) -> io::Result<u16> {
    let asked = Instant::now();
    loop {
      let mut slot = lock(&self.backend);
      if slot.as_ref().is_some_and(|backend| backend.process.exited().is_some()) {
        self.fell(&mut slot);
      }
      if let Some(backend) = slot.as_ref() {
        return Ok(backend.port);
      }
      let equipped = self.equipped();
      if equipped && !lock(&self.falls).resting(Instant::now()) {
        return self.launch(&mut slot);
      }
      // Le verrou est rendu : le superviseur ne doit pas attendre avec nous.
      drop(slot);
      if self.stopping.load(Ordering::SeqCst) || asked.elapsed() > HOLD {
        let resting = pick("le service se repose après des arrêts répétés", "the service is resting after repeated stops");
        return Err(io::Error::other(if equipped { resting } else { missing_runtime() }));
      }
      std::thread::sleep(Duration::from_millis(250));
    }
  }

  fn launch(&self, slot: &mut Option<Backend>) -> io::Result<u16> {
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port();
    let folder = self.layout.part("ml");
    let mut env = environment(&self.layout.dir("tmp"), &[]);
    for (name, value) in [
      ("IMMICH_HOST", "127.0.0.1".to_owned()),
      ("IMMICH_PORT", port.to_string()),
      ("MACHINE_LEARNING_CACHE_FOLDER", self.layout.dir("models").to_string_lossy().into_owned()),
      ("MACHINE_LEARNING_WORKERS", "1".into()),
      ("PYTHONUTF8", "1".into()),
      ("NO_COLOR", "1".into()),
    ] {
      env.insert(name.into(), value.into());
    }
    let job = Job::new()?;
    let start = Instant::now();
    let (process, streams) = Launch {
      program: program(&self.layout),
      args: ["-I", "start.py"].map(OsString::from).to_vec(),
      folder: &folder,
      env,
      jobs: &[&self.root, &self.heavy, &job],
      low_priority: true,
    }
    .spawn()?;
    let log = Log::new(&self.layout.dir("logs"), "ml");
    std::thread::Builder::new().name("ia-journal".into()).stack_size(256 << 10).spawn(move || {
      each_line(streams.output, |line| log.write(line));
    })?;
    while !http::get(port, "/ping", Duration::from_secs(2)).is_ok_and(|(code, _)| code == 200) {
      if let Some(code) = process.exited() {
        self.fell(slot);
        return Err(io::Error::other(say!(
          "le service s'est arrêté au démarrage (code {code})",
          "the service stopped while starting (code {code})",
        )));
      }
      if self.stopping.load(Ordering::SeqCst) || start.elapsed() > FIRST_RUN {
        job.terminate();
        return Err(io::Error::other(pick("le service n'a pas démarré à temps", "the service did not start in time")));
      }
      std::thread::sleep(Duration::from_millis(100));
    }
    self.log.note(&say!("service prêt en {:.1} s", "service ready in {:.1} s", start.elapsed().as_secs_f32()));
    *slot = Some(Backend { process, job, port, _input: streams.input });
    Ok(port)
  }
}

/// Demande à transmettre. Le service ferme la connexion après sa réponse : une demande, une connexion.
struct Request<'a> {
  head: Vec<u8>,
  /// Début du contenu, arrivé avec l'en-tête.
  start: &'a [u8],
  /// Octets du contenu encore attendus.
  rest: u64,
}

impl<'a> Request<'a> {
  /// Rien si la longueur du contenu n'est pas annoncée.
  fn parse(received: &'a [u8]) -> Option<Self> {
    let end = received.windows(4).position(|window| window == b"\r\n\r\n")?;
    let mut lines = std::str::from_utf8(&received[..end]).ok()?.split("\r\n");
    let mut head = format!("{}\r\nConnection: close\r\n", lines.next()?);
    let mut length = 0;
    for line in lines {
      let (name, value) = line.split_once(':')?;
      match name.to_ascii_lowercase().as_str() {
        "connection" | "keep-alive" => continue,
        "transfer-encoding" => return None,
        "content-length" => length = value.trim().parse().ok()?,
        _ => {}
      }
      head += line;
      head += "\r\n";
    }
    head += "\r\n";
    let start = &received[end + 4..];
    Some(Self { head: head.into_bytes(), start, rest: u64::checked_sub(length, start.len() as u64)? })
  }
}

fn read_head(client: &mut TcpStream) -> io::Result<Vec<u8>> {
  let mut head = Vec::new();
  let mut buffer = [0; 4096];
  while !head.windows(4).any(|window| window == b"\r\n\r\n") {
    let count = client.read(&mut buffer)?;
    if count == 0 {
      return if head.is_empty() { Ok(head) } else { Err(io::ErrorKind::UnexpectedEof.into()) };
    }
    head.extend_from_slice(&buffer[..count]);
    if head.len() > MAX_HEAD {
      return Err(io::Error::other(pick("en-tête trop long", "header too long")));
    }
  }
  Ok(head)
}

fn reply(client: &mut TcpStream, status: &str, body: &str) -> io::Result<()> {
  write!(
    client,
    "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
    body.len()
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_service_that_keeps_falling_rests_longer_and_longer() {
    let start = Instant::now();
    let (mut falls, mut now) = (Falls::default(), start);
    assert!(!falls.resting(now) && falls.problem(now).is_none());
    for rest in [5, 60, 300, 1800, 1800] {
      falls.add(now);
      assert!(falls.resting(now + Duration::from_secs(rest - 1)) && !falls.resting(now + Duration::from_secs(rest)));
      assert_eq!(falls.problem(now).is_some(), falls.count > 1);
      now += Duration::from_secs(rest + 20);
    }
    // Un long moment sans incident efface l'ardoise.
    now += STEADY;
    assert!(falls.problem(now).is_none());
    falls.add(now);
    assert_eq!(falls.count, 1);
  }

  #[test]
  fn the_runtime_may_be_split_between_the_program_and_windows_but_not_missing() {
    let root = std::env::temp_dir().join(format!("iwe-visual-{}", std::process::id()));
    let (program, windows) = (root.join("python"), root.join("System32"));
    for folder in [&program, &windows] {
      std::fs::create_dir_all(folder).unwrap();
    }
    // N'importe quelle bibliothèque de Windows : seul compte qu'elle se charge.
    let sound = |folder: &Path, name| std::fs::copy(system().join("version.dll"), folder.join(name)).unwrap();
    assert!(!equipped([&program, &windows]));
    sound(&windows, RUNTIME[0]);
    assert!(!equipped([&program, &windows]));
    sound(&program, RUNTIME[1]);
    assert!(equipped([&program, &windows]));
    // Présente, mais abîmée.
    let whole = std::fs::read(program.join(RUNTIME[1])).unwrap();
    std::fs::write(program.join(RUNTIME[1]), &whole[..whole.len() / 2]).unwrap();
    assert!(!equipped([&program, &windows]));
    std::fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn a_request_is_forwarded_whole_and_on_its_own_connection() {
    let received = b"POST /predict HTTP/1.1\r\nHost: x\r\nConnection: keep-alive\r\nContent-Length: 10\r\n\r\nabcd";
    let request = Request::parse(received).unwrap();
    assert_eq!(request.head, b"POST /predict HTTP/1.1\r\nConnection: close\r\nHost: x\r\nContent-Length: 10\r\n\r\n");
    assert_eq!((request.start, request.rest), (&b"abcd"[..], 6));
    assert_eq!(Request::parse(b"GET / HTTP/1.1\r\n\r\n").unwrap().rest, 0);
    for refused in [
      "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
      "POST / HTTP/1.1\r\nContent-Length: 2\r\n\r\nabc",
      "POST / HTTP/1.1\r\nContent-Length: beaucoup\r\n\r\n",
    ] {
      assert!(Request::parse(refused.as_bytes()).is_none(), "{refused}");
    }
  }
}
