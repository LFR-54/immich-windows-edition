//! Panneau de contrôle : un programme à part, qui ne consomme rien une fois fermé.

use crate::language::pick;
use crate::layout::Layout;
use crate::{process, product, tray};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, PostMessageW, WM_CLOSE};
use windows::core::{BOOL, Owned, PWSTR};

/// Temps laissé au panneau pour se fermer de lui-même.
const PATIENCE: Duration = Duration::from_secs(3);

struct Panel {
  id: u32,
  process: Owned<HANDLE>,
}

pub fn program(layout: &Layout) -> PathBuf {
  layout.root.join("panel").join(format!("{}Panel.exe", product::PROGRAM))
}

pub fn open(layout: &Layout) {
  let program = program(layout);
  let instance = layout.instance();
  let args = ["--language", pick("fr", "en"), "--instance", &instance, "--data"].map(Into::into);
  if let Err(error) = process::detach(&program, &[&args[..], &[layout.data.clone().into()]].concat()) {
    tray::alert(&say!(
      "Le panneau de contrôle ne s'ouvre pas.\n\n{} : {error}",
      "The control panel does not open.\n\n{}: {error}",
      program.display(),
    ));
  }
}

/// Ferme les panneaux de cette installation, dont ils occupent les fichiers, et attend leur fin.
pub fn close(layout: &Layout) {
  let panels = panels(layout);
  if panels.is_empty() {
    return;
  }
  let start = Instant::now();
  // SAFETY: the list outlives the enumeration, and each handle is owned by its panel.
  unsafe {
    let _ = EnumWindows(Some(ask_to_close), LPARAM(&raw const panels as isize));
    for panel in &panels {
      let left = PATIENCE.saturating_sub(start.elapsed());
      if WaitForSingleObject(*panel.process, left.as_millis() as u32) != WAIT_OBJECT_0 {
        let _ = TerminateProcess(*panel.process, 1);
        WaitForSingleObject(*panel.process, PATIENCE.as_millis() as u32);
      }
    }
  }
}

unsafe extern "system" fn ask_to_close(window: HWND, panels: LPARAM) -> BOOL {
  // SAFETY: `close` passes its list, alive during the whole enumeration.
  unsafe {
    let panels = &*(panels.0 as *const Vec<Panel>);
    let mut id = 0;
    GetWindowThreadProcessId(window, Some(&mut id));
    if panels.iter().any(|panel| panel.id == id) {
      let _ = PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
  }
  true.into()
}

/// Panneaux ouverts depuis cette installation par cet utilisateur.
fn panels(layout: &Layout) -> Vec<Panel> {
  let Ok(program) = fs::canonicalize(program(layout)) else { return Vec::new() };
  let (mut ids, mut size) = (vec![0u32; 4096], 0);
  // SAFETY: the buffer is valid for the size given in bytes.
  if unsafe { EnumProcesses(ids.as_mut_ptr(), size_of_val(&ids[..]) as u32, &mut size) }.is_err() {
    return Vec::new();
  }
  ids.truncate(size as usize / size_of::<u32>());
  ids.into_iter().filter_map(|id| Some(Panel { id, process: opened(id, &program)? })).collect()
}

/// Processus `id`, s'il exécute bien ce programme.
fn opened(id: u32, program: &Path) -> Option<Owned<HANDLE>> {
  let (mut path, mut length) = ([0u16; 1024], 1024);
  // SAFETY: the handle is owned by the result, and the buffer is valid for `length` units.
  let process = unsafe {
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
    let process = Owned::new(OpenProcess(rights, false, id).ok()?);
    QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).ok()?;
    process
  };
  let path = PathBuf::from(String::from_utf16(&path[..length as usize]).ok()?);
  let same = path.file_name() == program.file_name() && fs::canonicalize(path).ok()? == *program;
  same.then_some(process)
}
