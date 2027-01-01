//! Icône près de l'horloge et son menu.

use crate::language::pick;
use crate::stack::{Order, PATIENCE, Shared};
use crate::status::{Notice, Phase, Status, service};
use crate::{autostart, panel, product};
use std::cell::RefCell;
use std::mem::size_of;
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{
  GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows::Win32::UI::Controls::{LIM_LARGE, LIM_SMALL, LoadIconMetric};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCSTR, PCWSTR, w};

const WM_TRAY: u32 = WM_APP + 1;
const WM_CHANGED: u32 = WM_APP + 2;
const WM_FINISHED: u32 = WM_APP + 3;

/// Sélection au clavier ; absente du paquet `windows`.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

const ICON_RUNNING: u16 = 2;
const ICON_STOPPED: u16 = 3;
const ICON_PAUSED: u16 = 4;
const ICON_FAILED: u16 = 5;

#[derive(Clone, Copy)]
#[repr(usize)]
enum Action {
  Open = 1,
  Panel,
  Start,
  Stop,
  Restart,
  PauseHour,
  Pause,
  Resume,
  Autostart,
  Logs,
  Quit,
}

const ACTIONS: [Action; 11] = [
  Action::Open,
  Action::Panel,
  Action::Start,
  Action::Stop,
  Action::Restart,
  Action::PauseHour,
  Action::Pause,
  Action::Resume,
  Action::Autostart,
  Action::Logs,
  Action::Quit,
];

struct Tray {
  shared: Arc<Shared>,
  window: HWND,
  /// Message diffusé quand l'Explorateur redémarre : l'icône est alors à recréer.
  taskbar_created: u32,
  phase: Phase,
  notice: Option<Notice>,
}

thread_local! {
  static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// Affiche l'icône et ne rend la main qu'une fois le serveur arrêté.
pub fn run(shared: Arc<Shared>) -> windows::core::Result<()> {
  follow_system_theme();
  // SAFETY: the window belongs to this thread, which also runs its message loop.
  unsafe {
    let instance = GetModuleHandleW(None)?;
    let class = WNDCLASSW {
      lpfnWndProc: Some(procedure),
      hInstance: instance.into(),
      lpszClassName: w!("VitrineTray"),
      ..Default::default()
    };
    RegisterClassW(&class);
    // Fenêtre ordinaire jamais montrée : une fenêtre « message seulement » ne reçoit pas les annonces du système.
    let window = CreateWindowExW(
      WINDOW_EX_STYLE::default(),
      class.lpszClassName,
      &HSTRING::from(product::NAME),
      WS_OVERLAPPED,
      0,
      0,
      0,
      0,
      None,
      None,
      Some(class.hInstance),
      None,
    )?;
    let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
    let tray = Tray { shared: shared.clone(), window, taskbar_created, phase: Phase::Stopped, notice: None };
    tray.show(NIM_ADD, None);
    TRAY.with(|slot| *slot.borrow_mut() = Some(tray));

    let target = window.0 as usize;
    shared.on_change(move || {
      let _ = PostMessageW(Some(HWND(target as _)), WM_CHANGED, WPARAM(0), LPARAM(0));
    });
    let waiting = shared.clone();
    std::thread::spawn(move || {
      while !waiting.wait_finished(Duration::from_secs(3600)) {}
      let _ = PostMessageW(Some(HWND(target as _)), WM_FINISHED, WPARAM(0), LPARAM(0));
    });

    let mut message = MSG::default();
    while GetMessageW(&mut message, None, 0, 0).as_bool() {
      let _ = TranslateMessage(&message);
      DispatchMessageW(&message);
    }
    with(|tray| tray.show(NIM_DELETE, None));
  }
  Ok(())
}

/// Un menu ouvert traite des messages imbriqués : l'état n'est jamais gardé emprunté pendant son affichage.
fn with(action: impl FnOnce(&mut Tray)) {
  TRAY.with(|slot| {
    if let Ok(mut slot) = slot.try_borrow_mut()
      && let Some(tray) = slot.as_mut()
    {
      action(tray);
    }
  });
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
  match message {
    WM_TRAY => {
      match lparam.0 as u32 & 0xffff {
        WM_CONTEXTMENU => {
          let point = POINT { x: i32::from(wparam.0 as i16), y: i32::from((wparam.0 >> 16) as i16) };
          menu(window, point);
        }
        NIN_SELECT | NIN_KEYSELECT | NIN_BALLOONUSERCLICK => run_action(Action::Panel),
        _ => {}
      }
      LRESULT(0)
    }
    WM_CHANGED => {
      with(Tray::changed);
      LRESULT(0)
    }
    WM_FINISHED => {
      // SAFETY: called on the thread that owns the message loop.
      unsafe { PostQuitMessage(0) };
      LRESULT(0)
    }
    WM_QUERYENDSESSION => LRESULT(1),
    WM_ENDSESSION if wparam.0 != 0 => {
      with(|tray| {
        // SAFETY: the window is owned by this thread.
        unsafe {
          let _ = ShutdownBlockReasonCreate(window, &HSTRING::from(pick("Enregistrement de la photothèque", "Saving the photo library")));
          // Windows n'attend pas longtemps : la base doit avoir le temps de se fermer.
          tray.shared.send(Order::Quit(Duration::from_secs(4)));
          tray.shared.wait_finished(Duration::from_secs(25));
          let _ = ShutdownBlockReasonDestroy(window);
        }
      });
      LRESULT(0)
    }
    WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
      with(|tray| tray.show(NIM_MODIFY, None));
      LRESULT(0)
    }
    _ => {
      with(|tray| {
        if message == tray.taskbar_created {
          tray.show(NIM_ADD, None);
        }
      });
      // SAFETY: default handling of a message received by this window.
      unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }
  }
}

impl Tray {
  fn show(&self, operation: NOTIFY_ICON_MESSAGE, balloon: Option<(&str, &str)>) {
    let status = self.shared.status();
    let mut data = NOTIFYICONDATAW {
      cbSize: size_of::<NOTIFYICONDATAW>() as u32,
      hWnd: self.window,
      uID: 1,
      uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
      uCallbackMessage: WM_TRAY,
      ..Default::default()
    };
    copy(&mut data.szTip, &tooltip(&status));
    if let Some((title, text)) = balloon {
      data.uFlags |= NIF_INFO;
      data.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | NIIF_RESPECT_QUIET_TIME;
      copy(&mut data.szInfoTitle, title);
      copy(&mut data.szInfo, text);
    }
    // SAFETY: the icons are released once the shell has copied them.
    unsafe {
      if let Ok(module) = GetModuleHandleW(None) {
        let name = PCWSTR(icon(&status) as usize as *const u16);
        data.hIcon = LoadIconMetric(Some(module.into()), name, LIM_SMALL).unwrap_or_default();
        if balloon.is_some() {
          data.hBalloonIcon = LoadIconMetric(Some(module.into()), name, LIM_LARGE).unwrap_or_default();
        }
      }
      let _ = Shell_NotifyIconW(operation, &data);
      if operation == NIM_ADD {
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
      }
      let _ = DestroyIcon(data.hIcon);
      if !data.hBalloonIcon.is_invalid() {
        let _ = DestroyIcon(data.hBalloonIcon);
      }
    }
  }

  /// Un événement ou une panne s'annonce. Un démarrage réussi, lui, se voit à l'icône et ne dérange personne.
  fn changed(&mut self) {
    let status = self.shared.status();
    let failed = std::mem::replace(&mut self.phase, status.phase) != Phase::Failed && status.phase == Phase::Failed;
    let news = std::mem::replace(&mut self.notice, status.notice.clone()) != status.notice;
    let balloon = match &status.notice {
      Some(notice) if news => Some((product::NAME, notice.text.as_str())),
      _ if failed => Some((pick("Immich ne démarre pas", "Immich does not start"), status.message.as_str())),
      _ => None,
    };
    self.show(NIM_MODIFY, balloon);
  }
}

fn icon(status: &Status) -> u16 {
  match status.phase {
    Phase::Failed => ICON_FAILED,
    Phase::Running | Phase::Maintenance if status.paused.is_some() => ICON_PAUSED,
    Phase::Running | Phase::Maintenance => ICON_RUNNING,
    Phase::Stopped | Phase::Starting | Phase::Stopping => ICON_STOPPED,
  }
}

fn tooltip(status: &Status) -> String {
  let mut text = format!("{}\n{}", product::NAME, status.summary());
  if status.phase == Phase::Running {
    text += &say!(
      "\n{} Mo, processeur {:.0} %",
      "\n{} MB, processor {:.0}%",
      status.private_mb(), status.cpu_percent(),
    );
  }
  text
}

fn copy(target: &mut [u16], text: &str) {
  let limit = target.len() - 1;
  let mut length = 0;
  for character in text.chars() {
    let mut units = [0; 2];
    let units = character.encode_utf16(&mut units);
    if length + units.len() > limit {
      break;
    }
    target[length..length + units.len()].copy_from_slice(units);
    length += units.len();
  }
  target[length] = 0;
}

fn menu(window: HWND, point: POINT) {
  let Some(shared) = TRAY.with(|slot| slot.try_borrow().ok()?.as_ref().map(|tray| tray.shared.clone())) else { return };
  let status = shared.status();
  let up = matches!(status.phase, Phase::Running | Phase::Maintenance);
  let down = matches!(status.phase, Phase::Stopped | Phase::Failed);
  // SAFETY: the menus are created, shown and destroyed on the thread that owns the window.
  let choice = unsafe {
    let (Ok(menu), Ok(work)) = (CreatePopupMenu(), CreatePopupMenu()) else { return };
    let add = |menu: HMENU, action: Action, label: &str, enabled: bool| {
      let flags = if enabled { MF_STRING } else { MF_STRING | MF_GRAYED };
      let _ = AppendMenuW(menu, flags, action as usize, &HSTRING::from(label));
    };
    let separator = |menu: HMENU| {
      let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    };
    let _ = AppendMenuW(menu, MF_STRING | MF_DISABLED, 0, &HSTRING::from(short(&status.summary())));
    separator(menu);
    add(menu, Action::Open, pick("Ouvrir Immich", "Open Immich"), up);
    add(menu, Action::Panel, pick("Panneau de contrôle", "Control panel"), true);
    // En gras, comme le veut Windows : ce que fait un clic sur l'icône.
    let _ = SetMenuDefaultItem(menu, Action::Panel as u32, 0);
    separator(menu);
    add(menu, Action::Start, pick("Démarrer le serveur", "Start the server"), down);
    add(menu, Action::Stop, pick("Arrêter le serveur", "Stop the server"), !down && status.phase != Phase::Stopping);
    add(menu, Action::Restart, pick("Redémarrer le serveur", "Restart the server"), up);
    add(work, Action::PauseHour, pick("Mettre en pause une heure", "Pause for one hour"), up);
    add(work, Action::Pause, pick("Mettre en pause jusqu'à nouvel ordre", "Pause until further notice"), up);
    add(work, Action::Resume, pick("Reprendre", "Resume"), up && status.paused == Some(crate::status::Reason::User));
    let _ = AppendMenuW(menu, MF_POPUP, work.0 as usize, &HSTRING::from(service("microservices")));
    separator(menu);
    add(menu, Action::Autostart, pick("Démarrer avec Windows", "Start with Windows"), true);
    if autostart::enabled() {
      CheckMenuItem(menu, Action::Autostart as u32, MF_CHECKED.0);
    }
    add(menu, Action::Logs, pick("Journaux", "Logs"), true);
    separator(menu);
    add(menu, Action::Quit, pick("Quitter", "Quit"), status.phase != Phase::Stopping);
    // Sans cela, le menu resterait ouvert quand on clique ailleurs.
    let _ = SetForegroundWindow(window);
    let choice = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY).0, point.x, point.y, window, None);
    let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
    choice.0 as usize
  };
  if let Some(action) = ACTIONS.into_iter().find(|action| *action as usize == choice) {
    run_action(action);
  }
}

fn run_action(action: Action) {
  let Some(shared) = TRAY.with(|slot| slot.try_borrow().ok()?.as_ref().map(|tray| tray.shared.clone())) else { return };
  match action {
    Action::Open => open(&shared.open_url()),
    Action::Panel => panel::open(&shared.layout),
    Action::Start => shared.send(Order::Start),
    Action::Stop => shared.send(Order::Stop),
    Action::Restart => shared.send(Order::Restart),
    Action::PauseHour => shared.send(Order::Pause(Some(60))),
    Action::Pause => shared.send(Order::Pause(None)),
    Action::Resume => shared.send(Order::Resume),
    Action::Autostart => {
      if let Err(error) = autostart::set(!autostart::enabled()) {
        shared.log.note(&say!("démarrage avec Windows : {error}", "starting with Windows: {error}"));
      }
    }
    Action::Logs => open(&shared.layout.dir("logs").to_string_lossy()),
    Action::Quit => shared.send(Order::Quit(PATIENCE)),
  }
}

fn short(text: &str) -> String {
  if text.chars().count() <= 70 { text.into() } else { text.chars().take(69).chain(['…']).collect() }
}

/// Ouvre une adresse ou un dossier avec le programme habituel de l'utilisateur.
pub fn open(target: &str) {
  // SAFETY: the strings outlive the call.
  unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, None, SW_SHOWNORMAL) };
}

pub fn alert(text: &str) {
  // SAFETY: the strings outlive the call.
  unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(product::NAME), MB_OK | MB_ICONERROR) };
}

/// Menu sombre quand Windows l'est. La fonction n'est pas documentée : sans elle, le menu reste clair.
fn follow_system_theme() {
  const SET_PREFERRED_APP_MODE: usize = 135;
  const ALLOW_DARK: i32 = 1;
  // SAFETY: the export has had this signature since Windows 10 1903, older than any supported system.
  unsafe {
    let Ok(module) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
    if let Some(function) = GetProcAddress(module, PCSTR(SET_PREFERRED_APP_MODE as *const u8)) {
      let set_mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(function);
      set_mode(ALLOW_DARK);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_long_text_is_cut_without_breaking_a_character() {
    let mut target = [1u16; 6];
    copy(&mut target, "ab😀😀");
    assert_eq!(String::from_utf16_lossy(&target[..4]), "ab😀");
    assert_eq!(target[4], 0);
  }
}