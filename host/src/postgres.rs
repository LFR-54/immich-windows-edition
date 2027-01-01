//! Database: creation, configuration, start, stop and SQL commands.

use crate::job::Job;
use crate::language::pick;
use crate::layout::{Layout, slashed};
use crate::process::{Environment, FIRST_RUN, Launch, environment};
use crate::secrets::Secrets;
use crate::{access, alias, files};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::System::Pipes::CallNamedPipeW;
use windows::core::HSTRING;

/// Immich's account and database; `postgres` stays reserved to the host.
pub const ROLE: &str = "vitrine";
pub const DATABASE: &str = "immich";
const ADMIN: &str = "postgres";
const FILE: &str = "vitrine.conf";
/// Database set aside during a restore.
const ASIDE: &str = "immich_avant";
/// A large library can take long; this limit only avoids waiting forever.
const LONG: Duration = Duration::from_secs(4 * 3600);

pub struct Postgres<'a> {
  pub layout: &'a Layout,
  pub port: u16,
  pub secrets: &'a Secrets,
  pub jobs: &'a [&'a Job],
  /// Folders of the program and of the data, under a name PostgreSQL can read.
  binaries: PathBuf,
  data: PathBuf,
}

impl<'a> Postgres<'a> {
  pub fn new(layout: &'a Layout, port: u16, secrets: &'a Secrets, jobs: &'a [&'a Job]) -> io::Result<Self> {
    let binaries = alias::plain(layout, &layout.part("postgres"), "postgres")?.join("bin");
    let data = alias::plain(layout, &layout.data, "donnees")?;
    Ok(Self { layout, port, secrets, jobs, binaries, data })
  }

  fn folder(&self) -> PathBuf {
    self.layout.dir("db")
  }

  pub fn exists(&self) -> bool {
    self.folder().join("PG_VERSION").exists()
  }

  fn launch(&self, program: &str, args: Vec<OsString>, env: Environment) -> Launch<'_> {
    Launch {
      program: self.binaries.join(format!("{program}.exe")),
      args,
      folder: &self.layout.data,
      env,
      jobs: self.jobs,
      low_priority: false,
    }
  }

  fn env(&self) -> Environment {
    let mut env = environment(&self.data.join("tmp"), &[self.binaries.clone()]);
    // Messages in English: translated, they come out in a regional encoding that a log cannot show.
    env.insert("LC_MESSAGES".into(), "C".into());
    env
  }

  fn client_env(&self, database: &str) -> Environment {
    self.account_env(ADMIN, &self.secrets.postgres, database)
  }

  fn owner_env(&self) -> Environment {
    self.account_env(ROLE, &self.secrets.database, DATABASE)
  }

  fn account_env(&self, user: &str, password: &str, database: &str) -> Environment {
    let mut env = self.env();
    for (name, value) in [
      ("PGHOST", "127.0.0.1"),
      ("PGPORT", &self.port.to_string()),
      ("PGUSER", user),
      ("PGPASSWORD", password),
      ("PGDATABASE", database),
      ("PGCLIENTENCODING", "UTF8"),
      ("PGAPPNAME", "vitrine"),
    ] {
      env.insert(name.into(), value.into());
    }
    env
  }

  /// Creates the database in a temporary folder: an interrupted creation leaves nothing unusable.
  pub fn create(&self) -> io::Result<()> {
    let temporary = self.data.join("db.creation");
    if temporary.exists() {
      fs::remove_dir_all(&temporary)?;
    }
    access::create_private_dir(&temporary)?;
    let password = self.data.join("tmp").join("creation.txt");
    fs::write(&password, format!("{}\n", self.secrets.postgres))?;
    let args = [
      "-D".into(),
      slashed(&temporary),
      "-U".into(),
      ADMIN.into(),
      "--encoding=UTF8".into(),
      // Correct sorting and letter case for every language, without depending on the regional settings of Windows.
      "--locale=C".into(),
      "--locale-provider=icu".into(),
      "--icu-locale=und".into(),
      "--auth=scram-sha-256".into(),
      format!("--pwfile={}", slashed(&password)),
      "--data-checksums".into(),
      "--no-instructions".into(),
    ];
    let result = self.launch("initdb", args.into_iter().map(OsString::from).collect(), self.env()).run(FIRST_RUN);
    let _ = fs::remove_file(&password);
    result?;
    files::rename(&temporary, &self.folder())
  }

  /// Gives the administrator of a stopped database its current password, without knowing the old one: whoever owns the
  /// files has nothing else to prove.
  pub fn renew_password(&self) -> io::Result<()> {
    let folder = slashed(&self.data.join("db"));
    // The second setting hides the command if it fails: it contains the password.
    let args = ["--single", "-D", &folder, "-c", "exit_on_error=on", "-c", "log_min_error_statement=panic", "postgres"];
    let script = format!("ALTER ROLE {ADMIN} PASSWORD '{}';\n", self.secrets.postgres);
    let launch = self.launch("postgres", args.map(OsString::from).to_vec(), self.env());
    launch.run_with(script.as_bytes(), FIRST_RUN).map(drop)
  }

  /// Modest settings, written again at each start to follow the updates of the host.
  pub fn configure(&self) -> io::Result<()> {
    let settings = [
      pick(
        "# Écrit par Immich Windows Edition à chaque démarrage. Vos réglages personnels vont à la fin de postgresql.conf.",
        "# Written by Immich Windows Edition at every start. Put your own settings at the end of postgresql.conf.",
      ).into(),
      "listen_addresses = '127.0.0.1'".into(),
      format!("port = {}", self.port),
      "max_connections = 40".into(),
      "shared_buffers = 128MB".into(),
      "effective_cache_size = 1GB".into(),
      "work_mem = 8MB".into(),
      "maintenance_work_mem = 128MB".into(),
      "max_worker_processes = 4".into(),
      "max_parallel_workers = 2".into(),
      "max_parallel_workers_per_gather = 1".into(),
      "autovacuum_max_workers = 1".into(),
      "io_method = sync".into(),
      "jit = off".into(),
      // No replication: transaction log reduced to what is needed.
      "wal_level = minimal".into(),
      "max_wal_senders = 0".into(),
      "min_wal_size = 80MB".into(),
      "max_wal_size = 1GB".into(),
      "wal_compression = on".into(),
      "checkpoint_timeout = 15min".into(),
      "logging_collector = off".into(),
      "log_line_prefix = '%m [%p] '".into(),
      "update_process_title = off".into(),
      String::new(),
    ];
    let folder = self.folder();
    fs::write(folder.join(FILE), settings.join("\n"))?;
    let main = folder.join("postgresql.conf");
    let include = format!("include_if_exists = '{FILE}'");
    let text = fs::read_to_string(&main)?;
    if !text.lines().any(|line| line.trim() == include) {
      fs::write(&main, format!("{include}\n{text}"))?;
    }
    Ok(())
  }

  pub fn server(&self) -> Launch<'_> {
    self.launch("postgres", vec!["-D".into(), slashed(&self.data.join("db")).into()], self.env())
  }

  /// PostgreSQL writes its number on the first line of this file and its state on the eighth.
  /// Comparing the number avoids trusting a file left behind by a power cut.
  pub fn ready(&self, id: u32) -> bool {
    // The data path appears there in the regional encoding of Windows, not in UTF-8.
    let Ok(bytes) = fs::read(self.folder().join("postmaster.pid")) else { return false };
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines().map(str::trim);
    lines.next() == Some(&id.to_string()) && lines.nth(6) == Some("ready")
  }

  /// Account, database and extensions: script shipped with the server, with no effect if they already exist.
  pub fn prepare(&self) -> io::Result<()> {
    let mut env = self.client_env("postgres");
    env.insert("VITRINE_DATABASE_PASSWORD".into(), (&self.secrets.database).into());
    let script = self.layout.part("server").join("bootstrap.sql");
    let launch = self.launch("psql", ["-X", "-q", "-v", "ON_ERROR_STOP=1", "-f"].map(OsString::from).to_vec(), env);
    with_file(launch, &script).run(FIRST_RUN).map(drop)
  }

  /// Runs SQL passed through the standard input: nothing sensitive on the command line.
  pub fn sql(&self, database: &str, script: &str) -> io::Result<String> {
    let args = ["-X", "-q", "-A", "-t", "-v", "ON_ERROR_STOP=1", "-f", "-"];
    self
      .launch("psql", args.map(OsString::from).to_vec(), self.client_env(database))
      .run_with(script.as_bytes(), Duration::from_secs(300))
  }

  /// Asks a yes-or-no question. An answer that is neither is an error, never a "no".
  fn ask(&self, database: &str, question: &str) -> io::Result<bool> {
    let answer = self.sql(database, &format!("SELECT {question};"))?;
    match answer.trim_end().lines().last() {
      Some("t") => Ok(true),
      Some("f") => Ok(false),
      _ => Err(io::Error::other(say!("réponse inattendue de la base : {answer}", "unexpected answer from the database: {answer}"))),
    }
  }

  /// True as long as Immich has not created its tables yet.
  pub fn is_new(&self) -> io::Result<bool> {
    self.ask(DATABASE, "to_regclass('public.asset') IS NULL")
  }

  /// Same question as Immich: without an administrator, the first visitor would become one.
  pub fn has_admin(&self) -> io::Result<bool> {
    self.ask(DATABASE, r#"EXISTS (SELECT FROM "user" WHERE "isAdmin" AND "deletedAt" IS NULL)"#)
  }

  /// Exports Immich's database, with its own account, to a file that is read back at once.
  pub fn dump(&self, target: &Path) -> io::Result<()> {
    let args = ["-Fc", "--compress=zstd:3", "--no-owner", "--no-privileges", "--exclude-extension=*", "-f"];
    let mut dump = with_file(self.launch("pg_dump", args.map(OsString::from).to_vec(), self.owner_env()), target);
    dump.low_priority = true;
    dump.run(LONG)?;
    let list = with_file(self.launch("pg_restore", vec!["--list".into()], self.env()), target).run(LONG)?;
    if list.contains("TABLE DATA public asset ") { Ok(()) } else { Err(io::Error::other(pick(
      "la base exportée est incomplète",
      "the exported database is incomplete",
    ))) }
  }

  /// Replaces the database with that of a backup. The current one is set aside until success, then erased.
  pub fn restore(&self, dump: &Path) -> io::Result<()> {
    self.undo_restore()?;
    fs::write(self.marker(), "")?;
    self.sql("postgres", &format!("ALTER DATABASE {DATABASE} RENAME TO {ASIDE};"))?;
    let load = || {
      self.prepare()?;
      let args = ["--exit-on-error", "--no-owner", "--no-privileges", "--dbname", DATABASE];
      with_file(self.launch("pg_restore", args.map(OsString::from).to_vec(), self.owner_env()), dump).run(LONG)?;
      self.launch("vacuumdb", ["--analyze-only", "--quiet"].map(OsString::from).to_vec(), self.owner_env()).run(LONG)
    };
    if let Err(error) = load() {
      self.undo_restore()?;
      return Err(error);
    }
    // This change of name validates the new database. The old one is no longer needed: failing that, it will be erased at the next start.
    files::rename(&self.marker(), &self.leftover())?;
    let _ = self.undo_restore();
    Ok(())
  }

  /// At startup: finishes what a cut left undone. True if a restore was cancelled.
  pub fn settle(&self) -> io::Result<bool> {
    let interrupted = self.marker().exists();
    if interrupted || self.leftover().exists() {
      self.undo_restore()?;
    }
    Ok(interrupted)
  }

  /// Puts the original database back if a restore failed or was interrupted; erases it if it succeeded.
  fn undo_restore(&self) -> io::Result<()> {
    if self.ask("postgres", &format!("EXISTS (SELECT FROM pg_database WHERE datname = '{ASIDE}')"))? {
      let script = if self.marker().exists() {
        format!("DROP DATABASE IF EXISTS {DATABASE};\nALTER DATABASE {ASIDE} RENAME TO {DATABASE};")
      } else {
        format!("DROP DATABASE {ASIDE};")
      };
      self.sql("postgres", &script)?;
    }
    for mark in [self.marker(), self.leftover()] {
      match fs::remove_file(mark) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
      }
    }
    Ok(())
  }

  /// Present as long as a restore has not reached the end.
  fn marker(&self) -> PathBuf {
    self.folder().join("vitrine.restauration")
  }

  /// Present as long as the old database of a successful restore still takes up space.
  fn leftover(&self) -> PathBuf {
    self.folder().join("vitrine.menage")
  }
}

/// Asks the server to close cleanly, through the same pipe as `pg_ctl stop -m fast`, but without starting a
/// program: while Windows is shutting down, none can start any more.
pub fn interrupt(id: u32) -> io::Result<()> {
  let name = HSTRING::from(format!(r"\\.\pipe\pgsignal_{id}"));
  // Signal 2, SIGINT, which the server sends back to confirm.
  let (signal, mut answer, mut count) = (2u8, 0u8, 0);
  // SAFETY: both bytes and the counter outlive the call.
  let sent = unsafe {
    CallNamedPipeW(&name, Some((&raw const signal).cast()), 1, Some((&raw mut answer).cast()), 1, &mut count, 1000)
  };
  sent.ok().map_err(Into::into)
}

/// Gives `file` by its name alone, from its folder: PostgreSQL's tools cannot read every path.
fn with_file<'a>(mut launch: Launch<'a>, file: &'a Path) -> Launch<'a> {
  launch.folder = file.parent().unwrap_or(file);
  launch.args.push(file.file_name().unwrap_or_default().into());
  launch
}
