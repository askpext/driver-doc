use super::{Drive, PathBuf};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    },
    System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN},
};

pub fn background_priority() {
    // SAFETY: affects only this worker thread; the pseudo-handle is not owned.
    unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
}
pub fn drives() -> Result<Vec<Drive>, String> {
    // SAFETY: returns a value, no pointers.
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let mut drives = Vec::new();
    for index in 0..26 {
        if mask & (1 << index) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + index as u8) as char);
        let wide: Vec<_> = root.encode_utf16().chain(Some(0)).collect();
        // SAFETY: root is a valid, NUL-terminated UTF-16 drive path.
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        // Win32 DRIVE_REMOVABLE=2, DRIVE_FIXED=3. Network and optical drives are
        // deliberately not probed automatically.
        if !matches!(kind, 2 | 3) {
            continue;
        }
        let (mut available, mut total, mut free) = (0, 0, 0);
        // SAFETY: valid UTF-16 input and three writable u64 output values.
        if unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut available, &mut total, &mut free) } == 0
        {
            continue;
        }
        let mut name = [0u16; 261];
        // SAFETY: output buffer length matches capacity; optional outputs are null.
        let ok = unsafe {
            GetVolumeInformationW(
                wide.as_ptr(),
                name.as_mut_ptr(),
                name.len() as u32,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                0,
            )
        };
        let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        let name = if ok != 0 && end > 0 {
            String::from_utf16_lossy(&name[..end])
        } else {
            "Local drive".into()
        };
        drives.push(Drive {
            root: PathBuf::from(root),
            name,
            total,
            free,
            available,
        });
    }
    Ok(drives)
}
