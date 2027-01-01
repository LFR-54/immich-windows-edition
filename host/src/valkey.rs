//! Job queue: Valkey, with a log on the drive so as not to lose any job.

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
    // A job must never disappear in silence.
    "maxmemory-policy noeviction",
    "io-threads 1",
    "daemonize no",
    "",
  ];
  fs::write(folder.join(FILE), lines.join("\n"))?;
  let binaries = layout.part("valkey");
  Ok(Launch {
    program: binaries.join("valkey-server.exe"),
    // Valkey does not see `C:/…` as an absolute path: name relative to the data folder.
    args: vec![FILE.into()],
    folder,
    env: environment(&layout.dir("tmp"), &[binaries]),
    jobs,
    low_priority: false,
  })
}

/// Erases the waiting jobs: they would speak of a database that is no longer the same.
/// A mark stays until Immich has found what is missing.
pub fn forget(layout: &Layout) -> io::Result<()> {
  fs::write(forgotten(layout), "")?;
  match fs::remove_dir_all(layout.dir("queue")) {
    Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
    _ => Ok(()),
  }
}

/// Present until Immich has been asked to find the lost jobs.
pub fn forgotten(layout: &Layout) -> PathBuf {
  layout.dir("config").join("taches.perdues")
}

pub fn ping(port: u16, password: &str) -> bool {
  command(port, password, "PING").is_ok_and(|reply| reply == "+PONG")
}

/// Writes the log then stops; the connection closes without an answer.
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
  // While loading the log, Valkey accepts the password but refuses commands.
  if next()? != "+OK" {
    return Err(io::Error::other(pick("mot de passe refusé", "password rejected")));
  }
  next()
}