//! Audited Win32 boundary. Handles remain owned through identity validation and termination.
use super::{Identity, Process, Snapshot, cpu_percent, protected_name};
use std::{
    collections::{HashMap, HashSet},
    mem::{size_of, zeroed},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, STILL_ACTIVE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        RemoteDesktop::ProcessIdToSessionId,
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{
            GetActiveProcessorCount, GetCurrentProcessId, GetExitCodeProcess, GetProcessTimes,
            GetSystemTimes, IsProcessCritical, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_TERMINATE, PROCESS_VM_READ, QueryFullProcessImageNameW, TerminateProcess,
        },
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsWindowVisible,
    },
};

fn visible_app_pids() -> HashSet<u32> {
    unsafe extern "system" fn visit(window: HWND, context: LPARAM) -> i32 {
        // SAFETY: EnumWindows supplies a live top-level HWND. The context points
        // to our HashSet, borrowed exclusively for this synchronous enumeration.
        unsafe {
            if IsWindowVisible(window) != 0
                && GetWindow(window, GW_OWNER).is_null()
                && GetWindowTextLengthW(window) > 0
            {
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                if pid != 0 {
                    (&mut *(context as *mut HashSet<u32>)).insert(pid);
                }
            }
        }
        1
    }
    let mut pids = HashSet::new();
    // SAFETY: callback never retains context; this stack allocation stays valid
    // until EnumWindows returns. No window content or user text is collected.
    unsafe {
        EnumWindows(Some(visit), &mut pids as *mut HashSet<u32> as LPARAM);
    }
    pids
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: each non-null, valid owned handle is closed exactly once.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn open(pid: u32, rights: u32) -> Option<Handle> {
    // SAFETY: no pointers; Windows validates the PID and requested access.
    let handle = unsafe { OpenProcess(rights, 0, pid) };
    (!handle.is_null()).then_some(Handle(handle))
}
fn ticks(time: FILETIME) -> u64 {
    ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
}
fn times(handle: &Handle) -> Option<(u64, u64)> {
    // SAFETY: zeroed FILETIMEs are valid output buffers, alive for the call.
    unsafe {
        let (mut created, mut exit, mut kernel, mut user): (
            FILETIME,
            FILETIME,
            FILETIME,
            FILETIME,
        ) = zeroed();
        (GetProcessTimes(handle.0, &mut created, &mut exit, &mut kernel, &mut user) != 0)
            .then(|| (ticks(created), ticks(kernel).saturating_add(ticks(user))))
    }
}
fn session(pid: u32) -> Option<u32> {
    let mut value = 0;
    // SAFETY: value is a valid writable u32.
    (unsafe { ProcessIdToSessionId(pid, &mut value) } != 0).then_some(value)
}
fn blocked(pid: u32, name: &str, handle: Option<&Handle>) -> Option<String> {
    // SAFETY: GetCurrentProcessId takes no arguments.
    let own_pid = unsafe { GetCurrentProcessId() };
    if pid <= 4 || protected_name(name) {
        return Some("Protected Windows process".into());
    }
    if pid == own_pid {
        return Some("This is Driver Doc".into());
    }
    let own_session = session(own_pid);
    if own_session.is_none() || session(pid) != own_session || own_session == Some(0) {
        return Some("System process or another sign-in session".into());
    }
    let Some(handle) = handle else {
        return Some("Windows restricts access to this process".into());
    };
    let mut critical = 0;
    // SAFETY: handle is live; critical is a valid BOOL output. Failure is treated as protected.
    if unsafe { IsProcessCritical(handle.0, &mut critical) } == 0 || critical != 0 {
        return Some("Protected process; cannot safely end it".into());
    }
    None
}

#[derive(Default)]
pub struct Sampler {
    previous: HashMap<(u32, u64), u64>,
    timestamp: Option<Instant>,
    system: Option<(u64, u64)>,
    paths: HashMap<(u32, u64), Option<String>>,
}
impl Sampler {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn sample(&mut self) -> Result<Snapshot, String> {
        let now = Instant::now();
        let elapsed = self.timestamp.map(|t| now.duration_since(t).as_secs_f64());
        // SAFETY: documented all-processor-groups constant; no pointers.
        let cores = unsafe { GetActiveProcessorCount(0xffff) }.max(1);
        let mut result = Snapshot::default();
        let visible_apps = visible_app_pids();
        // SAFETY: fixed-size Win32 output structs are zero-initialized and sized as required.
        unsafe {
            let mut memory: MEMORYSTATUSEX = zeroed();
            memory.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut memory) != 0 {
                result.memory_total = memory.ullTotalPhys;
                result.memory_used = memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys);
            }
            let (mut idle, mut kernel, mut user): (FILETIME, FILETIME, FILETIME) = zeroed();
            if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
                let current = (ticks(idle), ticks(kernel).saturating_add(ticks(user)));
                if let Some(previous) = self.system {
                    let total = current.1.saturating_sub(previous.1);
                    if total != 0 {
                        result.cpu = Some(
                            (100.0
                                * (total.saturating_sub(current.0.saturating_sub(previous.0)))
                                    as f64
                                / total as f64)
                                .clamp(0.0, 100.0),
                        );
                    }
                }
                self.system = Some(current);
            }
        }
        // SAFETY: documented flags and no borrowed pointers.
        let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if raw == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let snapshot = Handle(raw);
        // SAFETY: PROCESSENTRY32W is a plain Win32 struct; its size field is initialized below.
        let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut next_previous = HashMap::new();
        let mut next_paths = HashMap::new();
        // SAFETY: snapshot handle and correctly-sized writable entry remain valid throughout enumeration.
        let mut found = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
        if !found {
            return Err(std::io::Error::last_os_error().to_string());
        }
        while found {
            let pid = entry.th32ProcessID;
            if pid != 0 {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                let handle = open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ)
                    .or_else(|| open(pid, PROCESS_QUERY_LIMITED_INFORMATION));
                let time = handle.as_ref().and_then(times);
                let created = time.map_or(0, |t| t.0);
                let identity = Identity { pid, created };
                let key = (pid, created);
                let cpu = time.and_then(|(_, total)| {
                    next_previous.insert(key, total);
                    self.previous
                        .get(&key)
                        .zip(elapsed)
                        .and_then(|(&previous, elapsed)| {
                            cpu_percent(total.saturating_sub(previous), elapsed, cores)
                        })
                });
                let memory = handle.as_ref().and_then(|h| {
                    // SAFETY: a correctly-sized, initialized output buffer and live process handle.
                    unsafe {
                        let mut counters: PROCESS_MEMORY_COUNTERS = zeroed();
                        counters.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                        (GetProcessMemoryInfo(h.0, &mut counters, counters.cb) != 0)
                            .then_some(counters.WorkingSetSize as u64)
                    }
                });
                let path = self.paths.get(&key).cloned().unwrap_or_else(|| {
                    handle.as_ref().and_then(|h| {
                        let mut buffer = vec![0u16; 32768];
                        let mut size = buffer.len() as u32;
                        // SAFETY: buffer has capacity for size UTF-16 units; Windows updates size on success.
                        (unsafe {
                            QueryFullProcessImageNameW(h.0, 0, buffer.as_mut_ptr(), &mut size)
                        } != 0)
                            .then(|| String::from_utf16_lossy(&buffer[..size as usize]))
                    })
                });
                next_paths.insert(key, path.clone());
                let end_blocked = if created == 0 {
                    Some("Windows restricts access to this process".into())
                } else {
                    blocked(pid, &name, handle.as_ref())
                };
                result.processes.push(Process {
                    identity,
                    name,
                    cpu,
                    memory,
                    path,
                    end_blocked,
                    has_window: visible_apps.contains(&pid),
                });
            }
            // SAFETY: same valid snapshot and entry as Process32FirstW.
            found = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
        }
        self.previous = next_previous;
        self.paths = next_paths;
        self.timestamp = Some(now);
        Ok(result)
    }
}

pub fn end_task(process: &Process) -> Result<(), String> {
    let pid = process.identity.pid;
    let handle =
        open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE).ok_or_else(|| {
            format!(
                "Windows denied access, or the process has already exited. {}",
                std::io::Error::last_os_error()
            )
        })?;
    // Use this same handle for identity, critical-status checks, and termination.
    let (created, _) = times(&handle).ok_or("The process identity could not be verified.")?;
    if created == 0 || created != process.identity.created {
        return Err("The original process exited. Refresh and select the new process.".into());
    }
    if let Some(reason) = blocked(pid, &process.name, Some(&handle)) {
        return Err(reason);
    }
    let mut exit = 0;
    // SAFETY: live queried process handle and valid DWORD output.
    if unsafe { GetExitCodeProcess(handle.0, &mut exit) } == 0 || exit != STILL_ACTIVE as u32 {
        return Err("The process has already exited.".into());
    }
    // SAFETY: handle has explicit termination rights. Identity and critical status
    // were checked on this handle, and the UI requires a separate confirmation.
    if unsafe { TerminateProcess(handle.0, 1) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::{
        process::{Command, Stdio},
        thread::sleep,
        time::Duration,
    };
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    #[ignore = "Child fixture launched only by end_task_checks_identity_and_only_ends_its_own_test_child"]
    fn process_fixture() {
        sleep(Duration::from_secs(60));
    }

    #[test]
    fn end_task_checks_identity_and_only_ends_its_own_test_child() {
        let mut child = Child(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--exact",
                    "processes::native::tests::process_fixture",
                ])
                .creation_flags(0x08000000)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let mut sampler = Sampler::default();
        let snapshot = sampler.sample().unwrap();
        assert!(snapshot.memory_total > 0);
        let original = snapshot
            .processes
            .iter()
            .find(|p| p.identity.pid == child.0.id())
            .unwrap()
            .clone();
        assert!(original.end_blocked.is_none(), "{:?}", original.end_blocked);
        let mut stale = original.clone();
        stale.identity.created += 1;
        assert!(
            end_task(&stale)
                .unwrap_err()
                .contains("original process exited")
        );
        assert!(child.0.try_wait().unwrap().is_none());
        let own = snapshot
            .processes
            .iter()
            .find(|p| p.identity.pid == std::process::id())
            .unwrap();
        assert!(own.end_blocked.is_some());
        assert!(end_task(own).unwrap_err().contains("Driver Doc"));
        end_task(&original).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(exit) = child.0.try_wait().unwrap() {
                assert!(!exit.success());
                break;
            }
            assert!(Instant::now() < deadline);
            sleep(Duration::from_millis(20));
        }
    }
}
