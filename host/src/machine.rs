//! État de la machine : ce qui reste aux autres programmes compte autant que ce que nous utilisons.

use serde::Serialize;
use std::io;
use std::mem::size_of;
use std::path::Path;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetVolumePathNameW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetCurrentThread, GetSystemTimes, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
use windows::core::HSTRING;

#[derive(Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
  pub total_mb: u64,
  pub free_mb: u64,
  /// Mémoire que Windows peut encore promettre, fichier d'échange compris.
  pub commit_free_mb: u64,
  pub cpu_percent: f32,
}

#[derive(Default)]
pub struct Meter {
  idle: u64,
  total: u64,
}

impl Meter {
  pub fn read(&mut self) -> Machine {
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: every pointer refers to a local of the expected type.
    unsafe {
      let _ = GlobalMemoryStatusEx(&mut memory);
      let _ = GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user));
    }
    // Le temps noyau comprend déjà le temps d'inactivité.
    let (idle, total) = (ticks(idle), ticks(kernel) + ticks(user));
    let (idle_delta, delta) = (idle.saturating_sub(self.idle), total.saturating_sub(self.total));
    let first = self.total == 0;
    (self.idle, self.total) = (idle, total);
    Machine {
      total_mb: memory.ullTotalPhys >> 20,
      free_mb: memory.ullAvailPhys >> 20,
      commit_free_mb: memory.ullAvailPageFile >> 20,
      cpu_percent: if first || delta == 0 { 0.0 } else { 100.0 * (1.0 - idle_delta as f32 / delta as f32) },
    }
  }

  /// Temps écoulé sur tous les cœurs depuis le démarrage, en unités de 100 ns.
  pub fn clock(&self) -> u64 {
    self.total
  }
}

/// Le disque, la mémoire et le processeur vont d'abord à tous les autres, jusqu'à la fin de ce fil.
pub fn stay_behind() {
  // SAFETY: the pseudo-handle of the current thread is always valid.
  let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
}

fn ticks(time: FILETIME) -> u64 {
  (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// Disque qui compte pour nous, tel que le panneau le montre.
#[derive(Clone, Serialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Disk {
  /// Sa lettre, comme `C:`, ou le dossier où Windows le montre.
  pub name: String,
  pub free_mb: u64,
  pub total_mb: u64,
}

/// Disque des données, puis celui de Windows s'il est différent. Celui qui ne répond pas est omis.
pub fn disks(data: &Path) -> Vec<Disk> {
  let windows = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
  let mut disks: Vec<Disk> = Vec::new();
  for folder in [data, Path::new(&windows)] {
    let name = volume(folder);
    if disks.iter().all(|disk| disk.name != name)
      && let Ok((free, total)) = room(folder)
    {
      disks.push(Disk { name, free_mb: free >> 20, total_mb: total >> 20 });
    }
  }
  disks
}

/// Disque qui porte ce dossier. La lettre ne suffit pas : Windows sait montrer un disque dans un dossier d'un autre.
fn volume(folder: &Path) -> String {
  let mut root = vec![0; (folder.as_os_str().len() + 2).max(261)];
  // SAFETY: the buffer is passed with its length and the name is a valid null-terminated string.
  let found = unsafe { GetVolumePathNameW(&HSTRING::from(folder), &mut root) };
  let end = root.iter().position(|unit| *unit == 0).unwrap_or(root.len());
  let root = if found.is_ok() { String::from_utf16_lossy(&root[..end]) } else { folder.display().to_string() };
  let root = root.trim_end_matches('\\');
  if root.len() == 2 { root.to_uppercase() } else { root.into() }
}

/// Le plus rempli de ces disques : c'est lui qui limite tout le reste.
pub fn tightest(data: &Path) -> Option<Disk> {
  disks(data).into_iter().min_by_key(|disk| disk.free_mb)
}

/// Place libre, en octets, sur le disque qui porte ce dossier.
pub fn free_space(folder: &Path) -> io::Result<u64> {
  room(folder).map(|(free, _)| free)
}

/// Place libre et place totale.
fn room(folder: &Path) -> io::Result<(u64, u64)> {
  let (mut free, mut total) = (0, 0);
  // SAFETY: the pointers refer to live locals.
  unsafe { GetDiskFreeSpaceExW(&HSTRING::from(folder), Some(&mut free), Some(&mut total), None)? };
  Ok((free, total))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_machine_reports_plausible_values() {
    let mut meter = Meter::default();
    meter.read();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let machine = meter.read();
    assert!(machine.total_mb > 1024 && machine.free_mb < machine.total_mb && machine.commit_free_mb > 0);
    assert!((0.0..=100.0).contains(&machine.cpu_percent));
  }

  #[test]
  fn the_room_left_on_a_disk_is_known_and_a_missing_disk_is_an_error() {
    assert!(free_space(&std::env::temp_dir()).unwrap() > 0);
    assert!(free_space(Path::new(r"C:\vitrine-absent\ici")).is_err());
    let found = disks(&std::env::temp_dir());
    assert!(!found.is_empty() && found.iter().all(|disk| disk.name.ends_with(':') && disk.free_mb <= disk.total_mb), "{found:?}");
    assert_eq!(disks(Path::new(r"C:\ProgramData")).iter().filter(|disk| disk.name == "C:").count(), 1);
    // Les autres essais écrivent au même moment : les deux mesures ne tombent pas au mégaoctet près.
    let least = found.iter().map(|disk| disk.free_mb).min().unwrap();
    assert!(tightest(&std::env::temp_dir()).unwrap().free_mb.abs_diff(least) < 4096);
  }
}