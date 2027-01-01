//! Windows Firewall: the web interface opens to the local network only if a rule already allows it.
//!
//! Without a rule, Windows itself would ask to allow "node.exe", and would ask again at each update, since this program
//! then changes folder. Ours is about the port, and only accepts private addresses. The server
//! applies the same list on its side: even with the firewall off, on a computer connected directly to the Internet, only
//! devices of the same network get in.

use crate::language::pick;
use crate::layout::Layout;
use crate::product;
use std::io;
use std::net::Ipv4Addr;
use std::time::Duration;
use windows::Win32::Foundation::{ERROR_CANCELLED, WAIT_OBJECT_0};
use windows::Win32::NetworkManagement::WindowsFirewall::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{BSTR, HSTRING, Owned, PCWSTR, Result, w};

/// Private networks, and the addresses Tailscale gives to its devices: address and number of common bits.
const NEAR: [(Ipv4Addr, u32); 4] = [
  (Ipv4Addr::new(10, 0, 0, 0), 8),
  (Ipv4Addr::new(172, 16, 0, 0), 12),
  (Ipv4Addr::new(192, 168, 0, 0), 16),
  (Ipv4Addr::new(100, 64, 0, 0), 10),
];
const PATIENCE: Duration = Duration::from_secs(60);

/// True for an address that the rule lets in.
pub fn is_near(address: Ipv4Addr) -> bool {
  NEAR.iter().any(|(network, bits)| (address.to_bits() ^ network.to_bits()) >> (32 - bits) == 0)
}

/// The same addresses, as the firewall and the server read them: `10.0.0.0/8,…`
pub fn near() -> String {
  NEAR.map(|(network, bits)| format!("{network}/{bits}")).join(",")
}

/// One rule per installation: removing one does not close another's door. The second spelling is that of the
/// versions before 4.0.1.4: their rule is still good, and making it again would ask for the user's consent once more.
fn names(layout: &Layout) -> [String; 2] {
  [product::NAME, "Vitrine"].map(|name| layout.instance().replacen(product::ID, name, 1))
}

/// Asks the firewall, which needs no right.
fn ask<T: Send + 'static>(question: impl FnOnce(&INetFwPolicy2) -> Result<T> + Send + 'static) -> Result<T> {
  // On a separate thread: the libraries loaded for this leave with it.
  let thread = std::thread::spawn(move || {
    // SAFETY: the interface is created, used and released on this thread, between both calls.
    unsafe {
      CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
      let policy = CoCreateInstance::<_, INetFwPolicy2>(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER);
      let answer = policy.and_then(|policy| question(&policy));
      CoUninitialize();
      answer
    }
  });
  thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn exists(name: String) -> bool {
  // SAFETY: plain calls on a live interface.
  ask(move |policy| unsafe { Ok(policy.Rules()?.Item(&BSTR::from(name)).is_ok()) }).unwrap_or(false)
}

/// True if the local network can reach this port without a question from Windows. False if the firewall does not answer.
pub fn allows(layout: &Layout, port: u16) -> bool {
  let names = names(layout);
  let question = move |policy: &INetFwPolicy2| -> Result<bool> {
    // SAFETY: plain calls on live interfaces.
    unsafe {
      let mut active = false;
      for profile in [NET_FW_PROFILE2_DOMAIN, NET_FW_PROFILE2_PRIVATE, NET_FW_PROFILE2_PUBLIC] {
        active |= policy.get_FirewallEnabled(profile)?.as_bool();
      }
      if !active {
        return Ok(true);
      }
      let rules = policy.Rules()?;
      for rule in names.iter().filter_map(|name| rules.Item(&BSTR::from(name)).ok()) {
        let (direction, action, protocol) = (rule.Direction()?, rule.Action()?, rule.Protocol()?);
        let expected = (NET_FW_RULE_DIR_IN, NET_FW_ACTION_ALLOW, NET_FW_IP_PROTOCOL_TCP.0);
        let same = (direction, action, protocol) == expected && rule.LocalPorts()?.to_string() == port.to_string();
        if same && rule.Enabled()?.as_bool() {
          return Ok(true);
        }
      }
      Ok(false)
    }
  };
  ask(question).unwrap_or(false)
}

/// Asks the user, through the Windows consent screen, to let in the devices of the same network.
pub fn open(layout: &Layout, port: u16) -> io::Result<()> {
  if allows(layout, port) {
    return Ok(());
  }
  let [name, _] = names(layout);
  let target = match names(layout).into_iter().find(|name| exists(name.clone())) {
    Some(known) => format!("set rule name=\"{known}\" new"),
    None => format!("add rule name=\"{name}\""),
  };
  elevated(&format!(
    "advfirewall firewall {target} enable=yes dir=in action=allow protocol=tcp localport={port} remoteip={} profile=any",
    near()
  ))?;
  if allows(layout, port) {
    return Ok(());
  }
  Err(io::Error::other(pick("la règle du pare-feu n'a pas été créée", "the firewall rule was not created")))
}

/// Removes the rule of this installation, with the user's consent; asks nothing if there is none.
pub fn close(layout: &Layout) -> io::Result<()> {
  for name in names(layout).into_iter().filter(|name| exists(name.clone())) {
    elevated(&format!("advfirewall firewall delete rule name=\"{name}\""))?;
  }
  Ok(())
}

/// Starts the Windows network tool with administrator rights, which only the user can grant.
fn elevated(parameters: &str) -> io::Result<()> {
  let mut system = [0u16; 260];
  // SAFETY: the buffer is valid for its whole length.
  let length = unsafe { GetSystemDirectoryW(Some(&mut system)) } as usize;
  // Full path, asked from Windows: another "netsh" must not be able to benefit from this consent.
  let program = HSTRING::from(format!(r"{}\netsh.exe", String::from_utf16_lossy(&system[..length])));
  let parameters = HSTRING::from(parameters);
  let mut request = SHELLEXECUTEINFOW {
    cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
    fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
    lpVerb: w!("runas"),
    lpFile: PCWSTR(program.as_ptr()),
    lpParameters: PCWSTR(parameters.as_ptr()),
    nShow: SW_HIDE.0,
    ..Default::default()
  };
  // SAFETY: the strings outlive the call, and the new process handle is owned by `process`.
  let code = unsafe {
    ShellExecuteExW(&mut request).map_err(|error| match error == ERROR_CANCELLED.into() {
      true => io::Error::new(io::ErrorKind::PermissionDenied, pick(
        "l'autorisation demandée par Windows a été refusée",
        "the permission requested by Windows was denied",
      )),
      false => error.into(),
    })?;
    let (process, mut code) = (Owned::new(request.hProcess), 1);
    if WaitForSingleObject(*process, PATIENCE.as_millis() as u32) == WAIT_OBJECT_0 {
      GetExitCodeProcess(*process, &mut code)?;
    }
    code
  };
  if code == 0 { Ok(()) } else { Err(io::Error::other(say!(
    "le pare-feu de Windows a refusé la demande (code {code})",
    "Windows Firewall rejected the request (code {code})",
  ))) }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_private_addresses_are_near() {
    let near = |text: &str| is_near(text.parse().unwrap());
    for address in ["10.0.0.1", "10.255.255.255", "172.16.0.1", "172.31.255.1", "192.168.1.20", "100.64.0.1", "100.127.3.4"] {
      assert!(near(address), "{address}");
    }
    for address in ["8.8.8.8", "11.0.0.1", "172.15.0.1", "172.32.0.1", "192.169.0.1", "100.63.0.1", "100.128.0.1", "127.0.0.1"] {
      assert!(!near(address), "{address}");
    }
    assert_eq!(super::near(), "10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,100.64.0.0/10");
  }

  #[test]
  fn the_rule_of_an_older_version_is_still_known() {
    let folder = std::env::temp_dir().join("regle");
    let layout = Layout::find(Some(folder.join("programme")), Some(folder.join("donnees"))).unwrap();
    let suffix = layout.instance().trim_start_matches(product::ID).to_owned();
    assert!(suffix.len() > 1);
    assert_eq!(names(&layout), [format!("{}{suffix}", product::NAME), format!("Vitrine{suffix}")]);
  }

  #[test]
  fn the_real_firewall_answers_without_any_right() {
    // SAFETY: plain calls on live interfaces.
    let count = ask(|policy| unsafe { policy.Rules()?.Count() }).unwrap();
    assert!(count > 0);
    assert!(!exists(format!("{}-essai-{}", product::NAME, std::process::id())));
  }
}
