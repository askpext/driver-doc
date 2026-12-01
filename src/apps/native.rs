//! Windows registrations, current-user packages, and registered uninstallers.
use super::{InstalledApp, Kind, Registration, Snapshot, Target};
use std::{
    collections::HashSet,
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};
use windows::{
    ApplicationModel::PackageSignatureKind,
    Management::Deployment::{PackageManager, PackageTypes},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};
use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};
use windows_sys::Win32::{
    Foundation::{CloseHandle, LocalFree, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Environment::ExpandEnvironmentStringsW,
        SystemInformation::GetSystemDirectoryW,
        Threading::{GetExitCodeProcess, WaitForSingleObject},
    },
    UI::{
        Shell::{
            CommandLineToArgvW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
            SHELLEXECUTEINFOW, ShellExecuteExW,
        },
        WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL},
    },
};
mod icons;
pub(super) fn extract_audio_icon(path: &str) -> Option<Vec<u8>> {
    icons::extract(path)
}
#[cfg(test)]
mod tests;
const ROOT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const LIMIT: usize = 10_000;
struct Runtime;
impl Runtime {
    fn new() -> Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
        Ok(Self)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}
fn text(key: &Key, name: &str) -> String {
    let value = key.get_string(name).unwrap_or_default();
    if value.len() > 32760 {
        String::new()
    } else {
        value.trim().to_owned()
    }
}
fn open(reg: &Registration) -> Result<Key, String> {
    let hive = if reg.machine {
        LOCAL_MACHINE
    } else {
        CURRENT_USER
    };
    hive.options()
        .read()
        .access(reg.view)
        .open(format!(r"{ROOT}\{}", reg.key))
        .map_err(|e| e.to_string())
}
fn registered(key: &Key, machine: bool, view: u32, name: String) -> Option<InstalledApp> {
    if key.get_u32("SystemComponent").ok() == Some(1) {
        return None;
    }
    if matches!(
        text(key, "ReleaseType").as_str(),
        "Update" | "Hotfix" | "Security Update"
    ) {
        return None;
    }
    let title = text(key, "DisplayName");
    if title.is_empty() || title.len() > 2048 {
        return None;
    }
    let publisher = text(key, "Publisher");
    let version = text(key, "DisplayVersion");
    let command = text(key, "UninstallString");
    let msi = key.get_u32("WindowsInstaller").ok() == Some(1);
    let blocked = if key.get_u32("NoRemove").ok() == Some(1) {
        Some("This registration disables uninstall.".into())
    } else if command.len() > 32760 {
        Some("The registered command exceeds Windows' command-line limit.".into())
    } else if msi && !product_code(&name) {
        Some("No valid Windows Installer product code was registered.".into())
    } else if !msi && command.is_empty() {
        Some("No uninstaller was registered.".into())
    } else {
        None
    };
    let registration = Registration {
        machine,
        view,
        key: name.clone(),
        command,
        msi,
    };
    let location = expand(&text(key, "InstallLocation"))
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let search = format!("{title} {publisher} {version}").to_lowercase();
    Some(InstalledApp {
        id: format!("desktop-{machine}-{view}-{name}"),
        name: title,
        publisher,
        version,
        kind: Kind::Desktop,
        size: key
            .get_u64("EstimatedSize")
            .ok()
            .filter(|&n| n > 0)
            .and_then(|n| n.checked_mul(1024)),
        installed: text(key, "InstallDate"),
        location,
        icon: text(key, "DisplayIcon"),
        target: Some(Target::Desktop(registration)),
        blocked,
        search,
    })
}
pub fn inventory() -> Result<Snapshot, String> {
    let mut snapshot = Snapshot::default();
    let mut unreadable = 0;
    let mut limited = false;
    let mut metadata_bytes = 0;
    let mut seen = HashSet::new();
    for (machine, hive) in [(false, CURRENT_USER), (true, LOCAL_MACHINE)] {
        for view in [0x100, 0x200] {
            let Ok(root) = hive.options().read().access(view).open(ROOT) else {
                continue;
            };
            let Ok(keys) = root.keys() else {
                unreadable += 1;
                continue;
            };
            for name in keys.take(LIMIT + 1) {
                if snapshot.apps.len() >= LIMIT || metadata_bytes > 24 * 1024 * 1024 {
                    limited = true;
                    break;
                }
                let reg = Registration {
                    machine,
                    view,
                    key: name.clone(),
                    command: String::new(),
                    msi: false,
                };
                let Ok(key) = open(&reg) else {
                    unreadable += 1;
                    continue;
                };
                let Some(app) = registered(&key, machine, view, name) else {
                    continue;
                };
                // HKCU's uninstall key can be shared by registry views. Preserve
                // separate installs/versions while dropping duplicate registrations.
                let command = match &app.target {
                    Some(Target::Desktop(r)) => &r.command,
                    _ => unreachable!(),
                };
                let fingerprint = format!(
                    "{}\0{}\0{}\0{}",
                    app.name, app.publisher, app.version, command
                )
                .to_lowercase();
                if seen.insert(fingerprint) {
                    metadata_bytes += app.name.len()
                        + app.publisher.len()
                        + app.version.len()
                        + command.len()
                        + app.icon.len();
                    snapshot.apps.push(app);
                }
            }
        }
    }
    match packages() {
        Ok(apps) => {
            for app in apps {
                if snapshot.apps.len() >= LIMIT {
                    limited = true;
                    break;
                }
                snapshot.apps.push(app);
            }
        }
        Err(e) => snapshot
            .warnings
            .push(format!("Windows app packages unavailable: {e}")),
    }
    snapshot.apps.sort_unstable_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    for app in snapshot.apps.iter().filter(|a| !a.icon.is_empty()).take(96) {
        if let Some(rgba) = icons::extract(&app.icon) {
            snapshot.icons.push((app.id.clone(), rgba));
        }
    }
    if unreadable > 0 {
        snapshot.warnings.push(format!(
            "{unreadable} registration entries could not be read."
        ));
    }
    if limited {
        snapshot
            .warnings
            .push("Inventory is partial (10,000 apps / 24 MiB registration-text limit).".into());
    }
    Ok(snapshot)
}
fn packages() -> Result<Vec<InstalledApp>, String> {
    let _runtime = Runtime::new()?;
    let manager = PackageManager::new().map_err(|e| e.to_string())?;
    let packages = manager
        .FindPackagesByUserSecurityIdWithPackageTypes(&HSTRING::new(), PackageTypes::Main)
        .map_err(|e| e.to_string())?;
    let mut apps = Vec::new();
    for package in packages.into_iter().take(LIMIT) {
        if package.IsFramework().unwrap_or(true)
            || package.IsResourcePackage().unwrap_or(true)
            || package.IsBundle().unwrap_or(true)
        {
            continue;
        }
        let Ok(id) = package.Id() else {
            continue;
        };
        let Ok(full) = id.FullName() else {
            continue;
        };
        let name = package
            .DisplayName()
            .ok()
            .map(|s| s.to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| id.Name().map(|s| s.to_string()).unwrap_or_default());
        if name.is_empty() {
            continue;
        }
        let publisher = package
            .PublisherDisplayName()
            .map(|s| s.to_string())
            .unwrap_or_default();
        let version = id
            .Version()
            .map(|v| format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision))
            .unwrap_or_default();
        let location = package
            .InstalledPath()
            .ok()
            .map(|s| PathBuf::from(s.to_string()));
        let blocked = if package.SignatureKind().ok() == Some(PackageSignatureKind::System) {
            Some("Protected Windows system package.".into())
        } else {
            None
        };
        let full = full.to_string();
        let search = format!("{name} {publisher} {version}").to_lowercase();
        apps.push(InstalledApp {
            id: format!("package-{full}"),
            name,
            publisher,
            version,
            kind: Kind::Store,
            size: None,
            installed: String::new(),
            location,
            icon: String::new(),
            target: Some(Target::Package(full)),
            blocked,
            search,
        });
    }
    Ok(apps)
}
#[derive(Debug, PartialEq, Eq)]
struct Launch {
    program: PathBuf,
    args: Vec<String>,
}
fn product_code(value: &str) -> bool {
    value.len() == 38
        && value.starts_with('{')
        && value.ends_with('}')
        && value[1..37].bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn expand(value: &str) -> Result<String, String> {
    if value.contains('\0') || value.encode_utf16().count() > 32760 {
        return Err("Invalid registered path or command.".into());
    }
    if value.is_empty() {
        return Ok(String::new());
    }
    let wide = value.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let size = unsafe { ExpandEnvironmentStringsW(wide.as_ptr(), std::ptr::null_mut(), 0) };
    if size == 0 || size > 32768 {
        return Err("Could not expand the registered command.".into());
    }
    let mut out = vec![0u16; size as usize];
    let written = unsafe { ExpandEnvironmentStringsW(wide.as_ptr(), out.as_mut_ptr(), size) };
    if written == 0 || written > size {
        return Err("The registered path changed while expanding it.".into());
    }
    String::from_utf16(&out[..written as usize - 1])
        .map_err(|_| "Invalid Unicode in the registered command.".into())
}
fn split(value: &str) -> Result<Vec<String>, String> {
    let wide = value.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let mut count = 0;
    let argv = unsafe { CommandLineToArgvW(wide.as_ptr(), &mut count) };
    if argv.is_null() {
        return Err("Could not parse the registered command.".into());
    }
    // SAFETY: Windows allocates count terminated strings in this LocalFree allocation.
    let result = unsafe {
        std::slice::from_raw_parts(argv, count as usize)
            .iter()
            .map(|&p| {
                let mut len = 0;
                while *p.add(len) != 0 {
                    len += 1;
                }
                String::from_utf16(std::slice::from_raw_parts(p, len))
                    .map_err(|_| "Invalid Unicode in command.".to_owned())
            })
            .collect()
    };
    unsafe {
        LocalFree(argv.cast());
    }
    result
}
fn system_directory() -> Result<PathBuf, String> {
    let mut wide = vec![0u16; 32768];
    let size = unsafe { GetSystemDirectoryW(wide.as_mut_ptr(), wide.len() as u32) };
    if size == 0 || size >= wide.len() as u32 {
        return Err("Windows system directory unavailable.".into());
    }
    Ok(OsString::from_wide(&wide[..size as usize]).into())
}
fn launch_plan(reg: &Registration) -> Result<Launch, String> {
    if reg.msi {
        if !product_code(&reg.key) {
            return Err("Invalid MSI product code.".into());
        }
        return Ok(Launch {
            program: system_directory()?.join("msiexec.exe"),
            args: vec!["/x".into(), reg.key.clone(), "/norestart".into()],
        });
    }
    let command = expand(reg.command.trim())?;
    let mut parts = if command.starts_with('"') {
        split(&command)?
    } else {
        // Vendors sometimes omit quotes around a spaced executable path. Resolve
        // the complete .exe prefix explicitly, never Windows' C:\Program.exe search.
        let lower = command.to_ascii_lowercase();
        let end = lower
            .match_indices(".exe")
            .map(|(i, _)| i + 4)
            .find(|&end| end == command.len() || command.as_bytes()[end].is_ascii_whitespace())
            .ok_or("The registered uninstaller is not an executable command.")?;
        let mut args = split(&format!("stub {}", &command[end..]))?;
        args[0] = command[..end].to_owned();
        args
    };
    if parts.is_empty() {
        return Err("No registered uninstaller.".into());
    }
    let program = PathBuf::from(parts.remove(0));
    let program = if program.is_absolute() {
        program
    } else if program.components().count() == 1 {
        system_directory()?.join(program)
    } else {
        return Err("The registered uninstaller uses an ambiguous relative path.".into());
    };
    if !program
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("exe"))
    {
        return Err("Only registered executable uninstallers can run here.".into());
    }
    Ok(Launch {
        program,
        args: parts,
    })
}
fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in value.chars() {
        if c == '\\' {
            slashes += 1;
            continue;
        }
        if c == '"' {
            out.extend(std::iter::repeat_n('\\', slashes * 2 + 1));
            out.push(c);
        } else {
            out.extend(std::iter::repeat_n('\\', slashes));
            out.push(c);
        }
        slashes = 0;
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('"');
    out
}
fn run(plan: &Launch, show: bool) -> Result<u32, String> {
    unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    }
    .ok()
    .map_err(|e| e.to_string())?;
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
    let _apartment = Apartment;
    if !plan.program.is_file() {
        return Err(format!(
            "Registered uninstaller not found: {}",
            plan.program.display()
        ));
    }
    let file = plan
        .program
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let parameters = plan
        .args
        .iter()
        .map(|s| quote(s))
        .collect::<Vec<_>>()
        .join(" ")
        .encode_utf16()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let verb = "open\0".encode_utf16().collect::<Vec<_>>();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: parameters.as_ptr(),
        nShow: if show { SW_SHOWNORMAL } else { SW_HIDE },
        ..Default::default()
    };
    // SAFETY: buffers stay live through ShellExecuteEx. Windows handles any UAC;
    // the worker waits only for this returned process handle, never on the UI thread.
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    if info.hProcess.is_null() {
        return Ok(0);
    }
    struct Process(windows_sys::Win32::Foundation::HANDLE);
    impl Drop for Process {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    let process = Process(info.hProcess);
    loop {
        match unsafe { WaitForSingleObject(process.0, 500) } {
            WAIT_OBJECT_0 => break,
            WAIT_TIMEOUT => {}
            _ => return Err(std::io::Error::last_os_error().to_string()),
        }
    }
    let mut code = 0;
    if unsafe { GetExitCodeProcess(process.0, &mut code) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(code)
}
pub fn uninstall(app: &InstalledApp) -> Result<String, String> {
    if !app.removable() {
        return Err("This app does not expose a supported uninstall action.".into());
    }
    match app.target.as_ref().ok_or("No uninstall action.")? {
        Target::Desktop(reg) => {
            let key = open(reg)?;
            let fresh = registered(&key, reg.machine, reg.view, reg.key.clone())
                .ok_or("The registration disappeared. Refresh the list.")?;
            if fresh.name != app.name || fresh.target != app.target || !fresh.removable() {
                return Err(
                    "The app registration changed. Refresh and confirm the current entry.".into(),
                );
            }
            let plan = launch_plan(reg)?;
            match run(&plan, true)? {
                0 => Ok("Uninstaller returned successfully.".into()),
                3010 | 1641 => Ok("Uninstaller reported that Windows needs a restart.".into()),
                1602 => Err("Uninstall was cancelled.".into()),
                code => Err(format!(
                    "The uninstaller returned exit code {code}. Refresh to check its status."
                )),
            }
        }
        Target::Package(full) => {
            let _runtime = Runtime::new()?;
            let manager = PackageManager::new().map_err(|e| e.to_string())?;
            let package = manager
                .FindPackageByUserSecurityIdPackageFullName(&HSTRING::new(), &HSTRING::from(full))
                .map_err(|e| e.to_string())?;
            if package.SignatureKind().ok() == Some(PackageSignatureKind::System)
                || package.IsFramework().unwrap_or(true)
            {
                return Err("Protected Windows package cannot be removed here.".into());
            }
            let result = manager
                .RemovePackageAsync(&HSTRING::from(full))
                .map_err(|e| e.to_string())?
                .join()
                .map_err(|e| e.to_string())?;
            let code = result.ExtendedErrorCode().map_err(|e| e.to_string())?;
            if code.is_err() {
                return Err(result
                    .ErrorText()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|_| format!("{code:?}")));
            }
            Ok("Windows package removal completed for your account.".into())
        }
    }
}
