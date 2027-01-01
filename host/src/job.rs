//! Groupes de processus (Job Objects) : rien ne survit à l'hôte, et chaque groupe a ses limites.

use std::io;
use std::mem::{size_of, zeroed};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SUSPEND_RESUME};
use windows::core::BOOL;

windows::core::link!("ntdll.dll" "system" fn NtSuspendProcess(process: HANDLE) -> i32);
windows::core::link!("ntdll.dll" "system" fn NtResumeProcess(process: HANDLE) -> i32);

const MB: u64 = 1 << 20;

pub struct Job(OwnedHandle);

#[derive(Clone, Copy, Default)]
pub struct Usage {
  pub processes: usize,
  pub private: u64,
  /// Temps processeur cumulé, enfants terminés compris, en unités de 100 ns.
  pub cpu: u64,
}

impl Job {
  /// Tout le groupe disparaît quand sa dernière poignée se ferme, même si l'hôte est tué.
  pub fn new() -> io::Result<Self> {
    // SAFETY: the handle returned by CreateJobObjectW is owned by the new value.
    let job = unsafe { Self(OwnedHandle::from_raw_handle(CreateJobObjectW(None, None)?.0)) };
    job.limit_memory(None)?;
    Ok(job)
  }

  pub fn handle(&self) -> HANDLE {
    HANDLE(self.0.as_raw_handle())
  }

  pub fn limit_memory(&self, max_mb: Option<u64>) -> io::Result<()> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    if let Some(max) = max_mb {
      limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
      limits.JobMemoryLimit = (max * MB) as usize;
    }
    self.set(JobObjectExtendedLimitInformation, &limits)
  }

  /// Plafond strict, en pourcentage de toute la machine. Prend effet immédiatement.
  pub fn limit_cpu(&self, percent: u32) -> io::Result<()> {
    let mut control = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION::default();
    if percent < 100 {
      control.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
      control.Anonymous.CpuRate = percent.max(1) * 100;
    }
    self.set(JobObjectCpuRateControlInformation, &control)
  }

  fn set<T>(&self, class: JOBOBJECTINFOCLASS, value: &T) -> io::Result<()> {
    // SAFETY: `value` is the structure that `class` expects.
    unsafe { SetInformationJobObject(self.handle(), class, std::ptr::from_ref(value).cast(), size_of::<T>() as u32)? };
    Ok(())
  }

  pub fn processes(&self) -> Vec<u32> {
    #[repr(C)]
    struct List {
      assigned: u32,
      listed: u32,
      ids: [usize; 512],
    }
    // SAFETY: a zeroed List is valid and has the layout of JOBOBJECT_BASIC_PROCESS_ID_LIST.
    unsafe {
      let mut list: List = zeroed();
      let size = size_of::<List>() as u32;
      let result = QueryInformationJobObject(
        Some(self.handle()),
        JobObjectBasicProcessIdList,
        (&raw mut list).cast(),
        size,
        None,
      );
      let count = if result.is_ok() { list.listed as usize } else { 0 };
      list.ids.iter().take(count).map(|id| *id as u32).collect()
    }
  }

  pub fn usage(&self) -> Usage {
    let mut accounting = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
    // SAFETY: the structure matches the requested class.
    let _ = unsafe {
      QueryInformationJobObject(
        Some(self.handle()),
        JobObjectBasicAccountingInformation,
        (&raw mut accounting).cast(),
        size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
        None,
      )
    };
    let processes = self.processes();
    Usage {
      processes: processes.len(),
      private: processes.iter().map(|id| private_bytes(*id)).sum(),
      cpu: (accounting.TotalUserTime + accounting.TotalKernelTime) as u64,
    }
  }

  pub fn terminate(&self) {
    // SAFETY: the handle is valid for the lifetime of `self`.
    let _ = unsafe { TerminateJobObject(self.handle(), 1) };
  }

  /// Suspend ou reprend un processus, à condition qu'il appartienne au groupe.
  pub fn suspend(&self, id: u32, suspend: bool) -> io::Result<()> {
    // SAFETY: the process handle is closed on every path.
    unsafe {
      let process = OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_QUERY_LIMITED_INFORMATION, false, id)?;
      let mut inside = BOOL(0);
      let known = IsProcessInJob(process, Some(self.handle()), &mut inside);
      let status = match (known, inside.as_bool()) {
        (Ok(()), true) if suspend => NtSuspendProcess(process),
        (Ok(()), true) => NtResumeProcess(process),
        _ => -1,
      };
      let _ = CloseHandle(process);
      if status < 0 { Err(io::Error::other(say!(
        "processus {id} hors du groupe ou terminé",
        "process {id} is outside the group or has ended",
      ))) } else { Ok(()) }
    }
  }
}

fn private_bytes(id: u32) -> u64 {
  // SAFETY: the process handle is closed before returning and the size matches the structure.
  unsafe {
    let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return 0 };
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let read = GetProcessMemoryInfo(process, (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(), size);
    let _ = CloseHandle(process);
    if read.is_ok() { counters.PrivateUsage as u64 } else { 0 }
  }
}