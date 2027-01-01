//! File des tâches : Valkey, avec un journal sur disque pour ne perdre aucune tâche.

use crate::job::Job;
use crate::language::pick;
use crate::layout::Layout;
use crate::process::{Launch, environment};
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

const FILE: &str = "valkey.conf";

pub fn launch<'a>(layout: &Layout, folder: &'a std::path::Path, port: u16, password: &str, jobs: &'a [&'a Job]) -> io::Result<Launch<'a>> {
  let lines = [
    "bind 127.0.0.1",
    &format!("port {port}"),
    &format!("requirepass {password}"),
    "databases 1",
    "save \"\"",
    "appendonly yes",
    "appendfsync everysec",
    "auto-aof-rewrite-percentage 100",
    "auto-aof-rewrite-min-size 16mb",
    "maxmemory 256mb",
    // Une tâche ne doit jamais disparaître en silence.
    "maxmemory-policy noeviction",
    "io-threads 1",
    "daemonize no",
    "",
  ];
  fs::write(folder.join(FILE), lines.join("\n"))?;
  let binaries = layout.part("valkey");
  Ok(Launch {
    program: binaries.join("valkey-server.exe"),
    // Valkey ne reconnaît pas `C:/…` comme un chemin absolu : nom relatif au dossier de données.
    args: vec![FILE.into()],
    folder,
    env: environment(&layout.dir("tmp"), &[binaries]),
    jobs,
    low_priority: false,
  })
}

/// Efface les tâches en attente : elles parleraient d'une base qui n'est plus la même.
/// Une marque reste jusqu'à ce qu'Immich ait retrouvé ce qui manque.
pub fn forget(layout: &Layout) -> io::Result<()> {
  fs::write(forgotten(layout), "")?;
  match fs::remove_dir_all(layout.dir("queue")) {
    Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
    _ => Ok(()),
  }
}

/// Présent tant qu'Immich n'a pas été chargé de retrouver les tâches perdues.
pub fn forgotten(layout: &Layout) -> PathBuf {
  layout.dir("config").join("taches.perdues")
}

pub fn ping(port: u16, password: &str) -> bool {
  command(port, password, "PING").is_ok_and(|reply| reply == "+PONG")
}

/// Écrit le journal puis s'arrête ; la connexion se ferme sans réponse.
pub fn shutdown(port: u16, password: &str) {
  let _ = command(port, password, "SHUTDOWN");
}

fn command(port: u16, password: &str, name: &str) -> io::Result<String> {
  let address = SocketAddr::from(([127, 0, 0, 1], port));
  let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(1))?;
  stream.set_read_timeout(Some(Duration::from_secs(3)))?;
  stream.write_all(format!("AUTH {password}\r\n{name}\r\n").as_bytes())?;
  let mut lines = BufReader::new(stream).lines();
  let mut next = || lines.next().unwrap_or_else(|| Err(io::ErrorKind::UnexpectedEof.into()));
  // Pendant le chargement du journal, Valkey accepte le mot de passe mais refuse les commandes.
  if next()? != "+OK" {
    return Err(io::Error::other(pick("mot de passe refusé", "password rejected")));
  }
  next()
}