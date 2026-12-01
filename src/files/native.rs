//! Narrow Windows boundary for redirected known folders and non-replacing rename.
use super::{Path, PathBuf, Place};
use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
};
use windows_sys::{
    Win32::{
        Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, MoveFileExW},
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures,
            KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath,
        },
    },
    core::GUID,
};

fn known(id: &GUID) -> Option<PathBuf> {
    let mut pointer = std::ptr::null_mut();
    // SAFETY: output is a shell-allocated, NUL-terminated UTF-16 buffer on success.
    let result = unsafe {
        SHGetKnownFolderPath(
            id,
            KF_FLAG_DONT_VERIFY as u32,
            std::ptr::null_mut(),
            &mut pointer,
        )
    };
    if result < 0 || pointer.is_null() {
        return None;
    }
    let path = unsafe {
        let mut length = 0;
        while *pointer.add(length) != 0 {
            length += 1;
        }
        let path = PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(
            pointer, length,
        )));
        CoTaskMemFree(pointer.cast());
        path
    };
    Some(path)
}
pub fn places() -> Vec<Place> {
    let mut places = Vec::new();
    for (name, id) in [
        ("Downloads", FOLDERID_Downloads),
        ("Desktop", FOLDERID_Desktop),
        ("Documents", FOLDERID_Documents),
        ("Pictures", FOLDERID_Pictures),
    ] {
        if let Some(path) = known(&id) {
            places.push(Place {
                name: name.into(),
                path,
                drive: false,
            });
        }
    }
    // SAFETY: no pointers passed to GetLogicalDrives; drive roots below are terminated.
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i) as char);
        let wide: Vec<u16> = root.encode_utf16().chain(Some(0)).collect();
        let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
        if !matches!(kind, 2 | 3) {
            continue;
        }
        places.push(Place {
            name: format!("Drive {}:", (b'A' + i) as char),
            path: root.into(),
            drive: true,
        });
    }
    places
}
pub fn rename(source: &Path, target: &Path) -> Result<(), String> {
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let target: Vec<u16> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: paths are live NUL-terminated buffers. Flags=0 refuses replacement,
    // including a destination created concurrently after the dialog was opened.
    if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) } == 0 {
        Err(format!(
            "Could not rename item: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}
