//! Starts a program without a window, directly in its groups, inheriting its streams and nothing else.

use crate::job::Job;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{
  ERROR_BROKEN_PIPE, HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation, WAIT_OBJECT_0,
};
use windows::Win32::System::Pipes::{CreatePipe, PeekNamedPipe};
use windows::Win32::System::Threading::*;
use windows::core::{PCWSTR, PWSTR};

/// First start of a program: the antivirus can examine it for several minutes before letting it go.
pub const FIRST_RUN: Duration = Duration::from_secs(900);
/// Pauses between two reads of what a program writes: short while it talks, then longer and longer.
const GLANCES: (Duration, Duration) = (Duration::from_millis(5), Duration::from_millis(100));
/// What a pipe holds before making the writer wait.
const PIPE: u32 = 64 << 10;

pub type Environment = BTreeMap<OsString, OsString>;

pub struct Launch<'a> {
  pub program: PathBuf,
  pub args: Vec<OsString>,
  pub folder: &'a Path,
  pub env: Environment,
  /// Groups, from the widest to the most precise.
  pub jobs: &'a [&'a Job],
  /// Priority below normal, inherited by the children.
  pub low_priority: bool,
}

pub struct Process {
  handle: OwnedHandle,
  pub id: u32,
}

pub struct Streams {
  pub input: File,
  /// Standard output and error output together.
  pub output: File,
}

impl Launch<'_> {
  pub fn spawn(self) -> io::Result<(Process, Streams)> {
    let (child_input, input) = pipe()?;
    let (output, child_output) = pipe()?;
    let inherited = [HANDLE(child_input.as_raw_handle()), HANDLE(child_output.as_raw_handle())];
    for handle in inherited {
      // SAFETY: both handles are owned by this function.
      unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)? };
    }
    let jobs: Vec<HANDLE> = self.jobs.iter().map(|job| job.handle()).collect();

    let mut command = wide(OsStr::new(&command_line(self.program.as_os_str(), &self.args)));
    let folder = wide(self.folder.as_os_str());
    let block = environment_block(&self.env);
    let mut flags = CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT;
    if self.low_priority {
      flags |= BELOW_NORMAL_PRIORITY_CLASS;
    }

    // SAFETY: every buffer referenced by the startup information outlives CreateProcessW.
    unsafe {
      let mut size = 0;
      let _ = InitializeProcThreadAttributeList(None, 2, None, &mut size);
      let mut storage = vec![0u64; size.div_ceil(8)];
      let attributes = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
      InitializeProcThreadAttributeList(Some(attributes), 2, None, &mut size)?;
      let attribute = |name: u32, handles: &[HANDLE]| {
        UpdateProcThreadAttribute(
          attributes,
          0,
          name as usize,
          Some(handles.as_ptr().cast()),
          size_of_val(handles),
          None,
          None,
        )
      };
      attribute(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &inherited)?;
      if !jobs.is_empty() {
        attribute(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
      }

      let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
          cb: size_of::<STARTUPINFOEXW>() as u32,
          dwFlags: STARTF_USESTDHANDLES,
          hStdInput: inherited[0],
          hStdOutput: inherited[1],
          hStdError: inherited[1],
          ..Default::default()
        },
        lpAttributeList: attributes,
      };
      let mut created = PROCESS_INFORMATION::default();
      let result = CreateProcessW(
        PCWSTR::null(),
        Some(PWSTR(command.as_mut_ptr())),
        None,
        None,
        true,
        flags,
        Some(block.as_ptr().cast()),
        PCWSTR(folder.as_ptr()),
        &startup.StartupInfo,
        &mut created,
      );
      DeleteProcThreadAttributeList(attributes);
      result.map_err(|error| io::Error::other(say!("{} : {}", "{}: {}", self.program.display(), error.message())))?;
      drop(OwnedHandle::from_raw_handle(created.hThread.0));
      let handle = OwnedHandle::from_raw_handle(created.hProcess.0);
      Ok((Process { handle, id: created.dwProcessId }, Streams { input: input.into(), output: output.into() }))
    }
  }

  /// Runs a short command and returns everything it wrote.
  pub fn run(self, timeout: Duration) -> io::Result<String> {
    self.run_with(b"", timeout)
  }

  /// The same thing, giving it `text` to read. It must fit in the pipe: nothing is read until it has been passed on.
  pub fn run_with(self, text: &[u8], timeout: Duration) -> io::Result<String> {
    debug_assert!(text.len() < PIPE as usize);
    let name = self.program.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let (process, streams) = self.spawn()?;
    let Streams { mut input, output } = streams;
    // A program that stops without reading everything is judged on its exit code.
    let _ = io::Write::write_all(&mut input, text);
    drop(input);
    let (start, mut pause, mut bytes) = (Instant::now(), GLANCES.0, Vec::new());
    // Waiting for the pipe to close would mean waiting for all those who have a copy of it, and a program started at the
    // same moment by another thread may have received one. But what a program wrote before leaving is already in the
    // pipe: a last read, once its end is known, returns everything.
    let code = loop {
      let code = process.wait(pause);
      let count = read_available(&output, &mut bytes)?;
      if let Some(code) = code {
        break code;
      }
      if start.elapsed() >= timeout {
        process.terminate();
        return Err(io::Error::other(say!(
          "{name} n'a pas répondu en {} s",
          "{name} did not answer within {} s",
          timeout.as_secs(),
        )));
      }
      pause = if count > 0 { GLANCES.0 } else { GLANCES.1.min(pause * 2) };
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if code == 0 { Ok(text) } else { Err(io::Error::other(say!(
      "{name} a échoué (code {code}) : {}",
      "{name} failed (code {code}): {}",
      text.trim(),
    ))) }
  }
}

/// Opens an independent program, without passing on anything the host keeps open. `std::process::Command` would also give
/// it the pipes another thread is preparing at that moment for a service, and they would stay open with it.
pub fn detach(program: &Path, args: &[OsString]) -> io::Result<()> {
  let mut command = wide(OsStr::new(&command_line(program.as_os_str(), args)));
  let startup = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
  let mut created = PROCESS_INFORMATION::default();
  // SAFETY: every buffer outlives the call, and both new handles are owned at once.
  unsafe {
    let line = Some(PWSTR(command.as_mut_ptr()));
    CreateProcessW(PCWSTR::null(), line, None, None, false, CREATE_NO_WINDOW, None, PCWSTR::null(), &startup, &mut created)?;
    drop(OwnedHandle::from_raw_handle(created.hThread.0));
    drop(OwnedHandle::from_raw_handle(created.hProcess.0));
  }
  Ok(())
}

impl Process {
  /// Exit code, or nothing if the process is still running after `timeout`.
  pub fn wait(&self, timeout: Duration) -> Option<u32> {
    let handle = HANDLE(self.handle.as_raw_handle());
    // SAFETY: the handle is valid for the lifetime of `self`.
    unsafe {
      let milliseconds = timeout.as_millis().min(u128::from(INFINITE - 1)) as u32;
      if WaitForSingleObject(handle, milliseconds) != WAIT_OBJECT_0 {
        return None;
      }
      let mut code = 0;
      GetExitCodeProcess(handle, &mut code).ok()?;
      Some(code)
    }
  }

  pub fn exited(&self) -> Option<u32> {
    self.wait(Duration::ZERO)
  }

  pub fn terminate(&self) {
    // SAFETY: the handle is valid for the lifetime of `self`.
    let _ = unsafe { TerminateProcess(HANDLE(self.handle.as_raw_handle()), 1) };
  }
}

/// Minimal environment: no variable of the user (`NODE_OPTIONS`, `PGHOST`…) changes the behavior.
/// Folder of the Windows libraries.
pub fn system() -> PathBuf {
  PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32")
}

pub fn environment(temporary: &Path, folders: &[PathBuf]) -> Environment {
  let mut env = Environment::new();
  for name in [
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "OS",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "USERNAME",
    "USERPROFILE",
  ] {
    if let Some(value) = std::env::var_os(name) {
      env.insert(name.into(), value);
    }
  }
  let path = std::env::join_paths(folders.iter().chain([&system()])).unwrap_or_default();
  env.insert("PATH".into(), path);
  env.insert("TEMP".into(), temporary.into());
  env.insert("TMP".into(), temporary.into());
  env
}

/// Reads what the pipe holds at this moment, without waiting for more. Returns the number of bytes read.
fn read_available(output: &File, bytes: &mut Vec<u8>) -> io::Result<usize> {
  let mut count = 0;
  // SAFETY: the handle is valid for the call, and the counter outlives it.
  let seen = unsafe { PeekNamedPipe(HANDLE(output.as_raw_handle()), None, 0, None, Some(&mut count), None) };
  match seen {
    // Empty, and nobody can write to it any more.
    Err(error) if error == ERROR_BROKEN_PIPE.into() => Ok(0),
    Err(error) => Err(error.into()),
    Ok(()) => io::Read::read_to_end(&mut io::Read::take(output, count.into()), bytes),
  }
}

fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
  let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
  // SAFETY: on success both handles are new and owned by the caller.
  unsafe {
    CreatePipe(&mut read, &mut write, None, PIPE)?;
    SetHandleInformation(read, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?;
    Ok((OwnedHandle::from_raw_handle(read.0), OwnedHandle::from_raw_handle(write.0)))
  }
}

fn wide(text: &OsStr) -> Vec<u16> {
  text.encode_wide().chain([0]).collect()
}

fn environment_block(env: &Environment) -> Vec<u16> {
  // Windows expects names sorted regardless of case.
  let mut entries: Vec<_> = env.iter().collect();
  entries.sort_by_key(|(name, _)| name.to_ascii_uppercase());
  let mut block: Vec<u16> = Vec::new();
  for (name, value) in entries {
    block.extend(name.encode_wide().chain([u16::from(b'=')]).chain(value.encode_wide()).chain([0]));
  }
  block.push(0);
  block
}

/// Builds a command line that the program will split back into the same arguments.
fn command_line(program: &OsStr, args: &[OsString]) -> String {
  let mut line = format!("\"{}\"", program.to_string_lossy());
  for arg in args {
    line.push(' ');
    quote(&arg.to_string_lossy(), &mut line);
  }
  line
}

fn quote(arg: &str, line: &mut String) {
  if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
    line.push_str(arg);
    return;
  }
  line.push('"');
  let mut backslashes = 0;
  for character in arg.chars() {
    match character {
      '\\' => backslashes += 1,
      '"' => {
        line.extend(std::iter::repeat_n('\\', backslashes + 1));
        backslashes = 0;
      }
      _ => backslashes = 0,
    }
    line.push(character);
  }
  line.extend(std::iter::repeat_n('\\', backslashes));
  line.push('"');
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::job::Job;

  fn quoted(arg: &str) -> String {
    let mut line = String::new();
    quote(arg, &mut line);
    line
  }

  #[test]
  fn arguments_are_quoted_like_the_c_runtime_expects() {
    assert_eq!(quoted("simple"), "simple");
    assert_eq!(quoted(""), r#""""#);
    assert_eq!(quoted("deux mots"), r#""deux mots""#);
    assert_eq!(quoted(r"C:\mes photos\"), r#""C:\mes photos\\""#);
    assert_eq!(quoted(r#"dit "oui""#), r#""dit \"oui\"""#);
    assert_eq!(quoted(r#"a\"b"#), r#""a\\\"b""#);
  }

  fn cmd(script: &str, jobs: &[&Job]) -> io::Result<String> {
    let temporary = std::env::temp_dir();
    let mut env = environment(&temporary, &[]);
    env.insert("TEST".into(), "été 1".into());
    Launch {
      program: PathBuf::from(std::env::var_os("ComSpec").unwrap()),
      args: vec!["/d".into(), "/c".into(), script.into()],
      folder: &temporary,
      env,
      jobs,
      low_priority: true,
    }
    .run(Duration::from_secs(20))
  }

  #[test]
  fn a_command_runs_in_its_job_with_a_clean_environment() {
    let job = Job::new().unwrap();
    assert_eq!(cmd("if defined CARGO_HOME (echo oui) else (echo non)", &[&job]).unwrap().trim(), "non");
    assert!(cmd("exit 3", &[&job]).unwrap_err().to_string().contains("code 3"));
    cmd("for /l %i in (1,1,100000) do @rem", &[&job]).unwrap();
    // The hidden console disappears a moment after the command.
    let start = std::time::Instant::now();
    while job.usage().processes > 0 && start.elapsed() < Duration::from_secs(5) {
      std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(job.usage().processes, 0);
    assert!(job.usage().cpu > 0);
  }

  #[test]
  fn an_answer_never_waits_for_someone_else_to_leave() {
    let job = Job::new().unwrap();
    // "ping" keeps the pipe open nine seconds longer than the program being asked, in silence and then writing to it.
    for silent in [" >nul", ""] {
      let start = Instant::now();
      let answer = cmd(&format!("echo ready& start /b ping -n 10 127.0.0.1{silent}"), &[&job]).unwrap();
      assert!(answer.starts_with("ready"), "{answer}");
      assert!(start.elapsed() < Duration::from_secs(6), "{:?}", start.elapsed());
    }
  }

  #[test]
  fn a_long_answer_is_read_whole() {
    let job = Job::new().unwrap();
    let answer = cmd("for /l %i in (1,1,20000) do @echo ligne %i", &[&job]).unwrap();
    assert_eq!((answer.lines().count(), answer.lines().last()), (20000, Some("ligne 20000")));
  }

  #[test]
  fn a_detached_program_receives_nothing_we_hold_open() {
    let (read, write) = pipe().unwrap();
    // SAFETY: the handle is owned by this test.
    unsafe { SetHandleInformation(HANDLE(write.as_raw_handle()), HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT).unwrap() };
    let shell = PathBuf::from(std::env::var_os("ComSpec").unwrap());
    detach(&shell, &["/d".into(), "/c".into(), "ping -n 8 127.0.0.1 >nul".into()]).unwrap();
    drop(write);
    let start = Instant::now();
    io::Read::read_to_end(&mut File::from(read), &mut Vec::new()).unwrap();
    assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
  }

  #[test]
  fn closing_a_job_ends_its_processes() {
    let (root, group) = (Job::new().unwrap(), Job::new().unwrap());
    let temporary = std::env::temp_dir();
    let (process, _streams) = Launch {
      program: PathBuf::from(std::env::var_os("ComSpec").unwrap()),
      args: vec!["/d".into(), "/k".into()],
      folder: &temporary,
      env: environment(&temporary, &[]),
      jobs: &[&root, &group],
      low_priority: false,
    }
    .spawn()
    .unwrap();
    assert!(group.processes().contains(&process.id) && root.processes().contains(&process.id));
    assert!(process.exited().is_none());
    group.suspend(process.id, true).unwrap();
    group.suspend(process.id, false).unwrap();
    assert!(group.suspend(std::process::id(), true).is_err());
    drop(root);
    assert!(process.wait(Duration::from_secs(5)).is_some());
  }
}