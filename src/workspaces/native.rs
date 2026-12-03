//! One-shot Windows file/folder chooser; COM objects stay on its STA worker.
use super::Kind;
use std::path::PathBuf;
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::{
            FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
            FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
        },
    },
    core::HSTRING,
};
pub fn pick(kind: Kind) -> Result<Option<PathBuf>, String> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    // SAFETY: invoked only on a new worker thread; all interfaces are dropped before COM.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .map_err(|e| e.to_string())?;
        let _apartment = Apartment;
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| e.to_string())?;
        let flags = FOS_FORCEFILESYSTEM
            | FOS_PATHMUSTEXIST
            | if kind == Kind::Folder {
                FOS_PICKFOLDERS
            } else {
                FOS_FILEMUSTEXIST
            };
        dialog.SetOptions(flags).map_err(|e| e.to_string())?;
        dialog
            .SetTitle(&HSTRING::from(format!(
                "Choose {} for your workspace",
                kind.title().to_lowercase()
            )))
            .map_err(|e| e.to_string())?;
        if let Err(e) = dialog.Show(None) {
            if e.code().0 == 0x800704c7u32 as i32 {
                return Ok(None);
            }
            return Err(e.to_string());
        }
        let value = dialog
            .GetResult()
            .and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH))
            .map_err(|e| e.to_string())?;
        let result = value
            .to_string()
            .map(PathBuf::from)
            .map(Some)
            .map_err(|e| e.to_string());
        CoTaskMemFree(Some(value.0.cast()));
        result
    }
}
