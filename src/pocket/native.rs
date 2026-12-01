use std::{
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
};
pub(super) fn offline_or_link(meta: &std::fs::Metadata) -> bool {
    meta.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
}
pub(super) fn mark(path: &Path) -> Result<(), String> {
    let mut p = path.as_os_str().to_os_string();
    p.push(":Zone.Identifier");
    std::fs::write(
        std::path::PathBuf::from(p),
        b"[ZoneTransfer]\r\nZoneId=3\r\n",
    )
    .map_err(|_| "Choose an NTFS destination that supports Windows download marking.".into())
}
pub(super) fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let from: Vec<_> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<_> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileExW(from.as_ptr(), to.as_ptr(), 8)
    } == 0
    {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
