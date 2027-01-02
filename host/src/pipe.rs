//! Local command pipe, reserved to the Windows account that started the host.
//!
//! One JSON request per line, one JSON answer per line: `{"cmd":"status"}` → `{"ok":true,"data":{…}}`.

use crate::access::Access;
use crate::backup::{self, Reason};
use crate::stack::{Order, PATIENCE, Shared, is_taken};
use crate::json::write_line;
use crate::language::pick;
use crate::{autostart, copies, logs, update};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::core::HSTRING;

const MAX_CLIENTS: usize = 8;
const MAX_REQUEST: u64 = 1 << 20;

#[derive(Deserialize)]
struct Request {
  cmd: String,
  #[serde(flatten)]
  options: serde_json::Map<String, Value>,
}

fn path(instance: &str) -> String {
  format!(r"\\.\pipe\{instance}")
}

/// Pipe reserved, not served yet. Getting it proves that no other instance uses this data folder.
pub struct Claim(HSTRING, OwnedHandle);

pub fn claim(instance: &str) -> io::Result<Claim> {
  let name = HSTRING::from(path(instance));
  let pipe = create(&name, true)?;
  Ok(Claim(name, pipe))
}

pub fn serve(Claim(name, mut pipe): Claim, shared: Arc<Shared>) -> io::Result<()> {
  let clients = Arc::new(AtomicUsize::new(0));
  std::thread::Builder::new().name("canal".into()).stack_size(256 << 10).spawn(move || {
    loop {
      let current = match accept(&name, &mut pipe) {
        Ok(Some(current)) => current,
        Ok(None) => continue,
        Err(error) => {
          shared.log.note(&say!("canal de commande : {error}", "command channel: {error}"));
          std::thread::sleep(Duration::from_secs(1));
          continue;
        }
      };
      if clients.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS {
        clients.fetch_sub(1, Ordering::SeqCst);
        continue;
      }
      let (shared, count) = (shared.clone(), clients.clone());
      let started = std::thread::Builder::new().name("client".into()).stack_size(256 << 10).spawn(move || {
        let _ = talk(&shared, current.into());
        count.fetch_sub(1, Ordering::SeqCst);
      });
      if started.is_err() {
        clients.fetch_sub(1, Ordering::SeqCst);
      }
    }
  })?;
  Ok(())
}

/// Waits for a client and returns its connection, or nothing if it has already left. The next instance is created first:
/// with none, the name of the pipe would disappear for a moment, the host would seem stopped and a second instance could
/// take its data.
fn accept(name: &HSTRING, pipe: &mut OwnedHandle) -> io::Result<Option<OwnedHandle>> {
  // SAFETY: the handle is owned by `pipe`.
  let connected = unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) };
  let gone = connected.is_err_and(|error| error != ERROR_PIPE_CONNECTED.into());
  let current = std::mem::replace(pipe, create(name, false)?);
  Ok((!gone).then_some(current))
}

fn create(name: &HSTRING, first: bool) -> io::Result<OwnedHandle> {
  let access = Access::pipe()?;
  let mode = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
  // SAFETY: the attributes refer to `access`, which outlives the call.
  unsafe {
    let pipe = CreateNamedPipeW(
      name,
      mode,
      PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
      PIPE_UNLIMITED_INSTANCES,
      16 << 10,
      16 << 10,
      0,
      Some(&access.attributes()),
    );
    if pipe.is_invalid() { Err(io::Error::last_os_error()) } else { Ok(OwnedHandle::from_raw_handle(pipe.0)) }
  }
}

fn talk(shared: &Arc<Shared>, stream: File) -> io::Result<()> {
  let writer = stream.try_clone()?;
  let mut reader = BufReader::new(stream);
  let mut line = String::new();
  loop {
    line.clear();
    if (&mut reader).take(MAX_REQUEST).read_line(&mut line)? == 0 {
      return Ok(());
    }
    let answer = match serde_json::from_str(&line).map_err(|error| say!(
      "requête illisible : {error}",
      "unreadable request: {error}",
    )).and_then(
      |request| execute(shared, request),
    ) {
      Ok(data) => json!({ "ok": true, "data": data }),
      Err(error) => json!({ "ok": false, "error": error }),
    };
    write_line(&writer, &answer)?;
  }
}

fn execute(shared: &Arc<Shared>, request: Request) -> Result<Value, String> {
  let number = |name: &str| request.options.get(name).and_then(Value::as_u64);
  let text = |name: &str| request.options.get(name).and_then(Value::as_str);
  let flag = |name: &str| request.options.get(name).and_then(Value::as_bool);
  let needed = |name: &str| text(name).ok_or_else(|| say!("« {name} » manque", "“{name}” is missing"));
  let backups = || backup::folder(&shared.layout, &shared.settings());
  // Only one operation at a time on the backups: none sees the unfinished work of another.
  let alone = || shared.backups.try_lock().map_err(|_| pick(
    "Une autre opération sur les sauvegardes est en cours.",
    "Another backup operation is in progress.",
  ).to_owned());
  let order = |order: Order| {
    shared.send(order);
    Ok(Value::Null)
  };
  match request.cmd.as_str() {
    "status" => serde_json::to_value(shared.status()).map_err(|error| error.to_string()),
    "history" => Ok(json!(shared.history(number("after").unwrap_or(0) as i64))),
    "start" => order(Order::Start),
    "stop" => order(Order::Stop),
    "restart" => order(Order::Restart),
    "pause" => order(Order::Pause(number("minutes").map(|minutes| minutes.clamp(1, 10_080) as u32))),
    "resume" => order(Order::Resume),
    "quit" => order(Order::Quit(PATIENCE)),
    "url" => Ok(json!(shared.open_url())),
    "settings" => serde_json::to_value(shared.settings()).map_err(|error| error.to_string()),
    "save" => {
      let change = request.options.get("settings").cloned().unwrap_or_default();
      shared.change_settings(|settings| {
        let (before, backups, store) = (settings.all_ports(), settings.backup.folder.clone(), settings.store.clone());
        // An absent field keeps its current value.
        let mut value = serde_json::to_value(&*settings).map_err(|error| error.to_string())?;
        merge(&mut value, change);
        *settings = serde_json::from_value(value).map_err(|error| say!(
          "réglages refusés : {error}",
          "settings rejected: {error}",
        ))?;
        settings.check()?;
        // Changing it is more than a setting: the files would no longer be found.
        if (&settings.store.folder, &settings.store.id, settings.store.returning) != (&store.folder, &store.id, store.returning) {
          return Err(pick(
            "Le dossier du stockage distant se choisit avec la commande « store ».",
            "The folder of the remote storage is chosen with the “store” command.",
          ).into());
        }
        copies::suitable(&shared.layout, settings)?;
        // The one of an earlier version is still accepted: refusing it would block every other setting.
        if settings.backup.folder != backups {
          backup::suitable(settings.backup.folder.as_deref())?;
        }
        // Found out later, a port already taken would prevent the whole server from starting.
        match settings.all_ports().into_iter().zip(before).find(|&(port, before)| port != before && is_taken(port)) {
          Some((port, _)) => Err(say!(
            "Le port {port} est déjà pris par un autre programme.",
            "Port {port} is already used by another program.",
          )),
          None => Ok(()),
        }
      })?;
      Ok(Value::Null)
    }
    "logs" => {
      let name = text("name").unwrap_or(crate::product::LOG);
      if ![crate::product::LOG, "api", "microservices", "postgres", "valkey", "ml"].contains(&name) {
        return Err(pick("journal inconnu", "unknown log").into());
      }
      let lines = number("lines").unwrap_or(200).clamp(1, 2000) as usize;
      match logs::tail(&shared.layout.dir("logs"), name, lines) {
        Ok(lines) => Ok(json!(lines)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(json!([])),
        Err(error) => Err(error.to_string()),
      }
    }
    "autostart" => {
      if let Some(enabled) = flag("enabled") {
        autostart::set(enabled).map_err(|error| error.to_string())?;
      }
      Ok(json!(autostart::enabled()))
    }
    "password" => shared.change_password(needed("password")?, flag("disconnect").unwrap_or(false)).map(Value::from),
    "backup" => order(Order::Backup(Reason::Manual)),
    "copy" => order(Order::Copy(flag("complete").unwrap_or(true))),
    "copy-stop" => order(Order::StopCopy),
    "store" => {
      let answer = shared.set_store(Path::new(needed("folder")?), flag("adopt").unwrap_or(false))?;
      Ok(match answer {
        Ok(folder) => json!({ "folder": folder }),
        Err(folder) => json!({ "occupied": folder }),
      })
    }
    "store-off" => shared.leave_store(flag("force").unwrap_or(false), flag("partial").unwrap_or(false)).map(|()| Value::Null),
    "store-keep" => shared.keep_store().map(|()| Value::Null),
    "reset" => order(Order::Reset { keep_photos: flag("keepPhotos").unwrap_or(true), settings: flag("settings").unwrap_or(false) }),
    "backups" => Ok(json!({ "folder": backups(), "items": backup::list(&backups()) })),
    "delete-backup" => {
      let _alone = alone()?;
      done(backup::delete(&backups(), needed("name")?))
    }
    "restore" => {
      let (database, settings) = (flag("database").unwrap_or(true), flag("settings").unwrap_or(false));
      order(Order::Restore { name: needed("name")?.into(), database, settings, replace: flag("replace").unwrap_or(false) })
    }
    "restore-cancel" => {
      shared.keep_base();
      Ok(Value::Null)
    }
    "export" => {
      let _alone = alone()?;
      done(backup::export(&backups(), needed("name")?, Path::new(needed("file")?), needed("passphrase")?))
    }
    "import" => {
      let _alone = alone()?;
      let name = backup::import(&backups(), Path::new(needed("file")?), needed("passphrase")?);
      name.map(Value::from).map_err(|error| error.to_string())
    }
    "versions" => update::load(&shared.layout.root).map(|install| json!(install)).map_err(|error| error.to_string()),
    "update" => order(Order::Update(needed("version")?.into())),
    other => Err(say!("commande inconnue : {other}", "unknown command: {other}")),
  }
}

fn done(result: io::Result<()>) -> Result<Value, String> {
  result.map(|()| Value::Null).map_err(|error| error.to_string())
}

fn merge(target: &mut Value, change: Value) {
  match (target, change) {
    (Value::Object(target), Value::Object(change)) => {
      for (name, value) in change {
        merge(target.entry(name).or_insert(Value::Null), value);
      }
    }
    (target, change) => *target = change,
  }
}

/// Opens the pipe of the running instance.
fn connect(instance: &str) -> io::Result<File> {
  let path = path(instance);
  loop {
    match File::options().read(true).write(true).open(&path) {
      Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
        // SAFETY: the name is a valid null-terminated string.
        unsafe { WaitNamedPipeW(&HSTRING::from(&path), 2000) }.ok()?;
      }
      other => return other,
    }
  }
}

/// Sends a request to the running instance and returns its answer.
pub fn ask(instance: &str, request: &Value) -> io::Result<Value> {
  exchange(connect(instance)?, request)
}

/// Closes the running instance and waits for the end of the process itself. Returns false if nothing was running.
pub fn quit(instance: &str, limit: Duration) -> io::Result<bool> {
  let stream = match connect(instance) {
    Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
    other => other?,
  };
  let mut id = 0;
  // The handle is taken before the command: afterwards, the process number could already mean another one.
  // SAFETY: `id` outlives the call, and the new handle is owned by `process`.
  let process = unsafe {
    GetNamedPipeServerProcessId(HANDLE(stream.as_raw_handle()), &mut id)?;
    OwnedHandle::from_raw_handle(OpenProcess(PROCESS_SYNCHRONIZE, false, id)?.0)
  };
  exchange(stream, &json!({ "cmd": "quit" }))?;
  // SAFETY: the handle is owned by `process`.
  match unsafe { WaitForSingleObject(HANDLE(process.as_raw_handle()), limit.as_millis() as u32) } {
    WAIT_OBJECT_0 => Ok(true),
    _ => Err(io::Error::other(say!(
      "toujours en marche après {} secondes",
      "still running after {} seconds",
      limit.as_secs(),
    ))),
  }
}

fn exchange(stream: File, request: &Value) -> io::Result<Value> {
  write_line(&stream, request)?;
  let mut line = String::new();
  BufReader::new(stream).read_line(&mut line)?;
  let answer: Value = serde_json::from_str(&line)?;
  if answer["ok"] == true {
    Ok(answer["data"].clone())
  } else {
    Err(io::Error::other(answer["error"].as_str().unwrap_or(pick("réponse illisible", "unreadable answer")).to_owned()))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_partial_change_keeps_the_other_values() {
    let mut value = json!({ "web": { "port": 2283, "lan": false }, "limits": { "window": ["22:00", "07:00"] } });
    merge(&mut value, json!({ "web": { "lan": true }, "limits": { "window": ["23:00", "06:00"] } }));
    assert_eq!(value, json!({ "web": { "port": 2283, "lan": true }, "limits": { "window": ["23:00", "06:00"] } }));
  }

  #[test]
  fn the_channel_is_restricted_to_its_user() {
    assert!(crate::access::user_sid().unwrap().starts_with("S-1-"));
    let name = HSTRING::from(path(&format!("iwe-test-{}", std::process::id())));
    let first = create(&name, true).unwrap();
    assert!(create(&name, true).is_err(), "a second instance must be refused");
    drop(first);
  }

  #[test]
  fn the_channel_never_disappears_between_two_clients() {
    let path = path(&format!("iwe-test-suite-{}", std::process::id()));
    let name = HSTRING::from(&path);
    let open = || File::options().read(true).write(true).open(&path);
    let mut pipe = create(&name, true).unwrap();
    for _ in 0..3 {
      let client = open().unwrap();
      drop(accept(&name, &mut pipe).unwrap().expect("the client is there"));
      assert!(create(&name, true).is_err(), "the name must stay taken when the connection closes");
      drop(client);
    }
    // A client that left before being served does not free the name either.
    drop(open().unwrap());
    assert!(accept(&name, &mut pipe).unwrap().is_none());
    assert!(create(&name, true).is_err());
  }
}