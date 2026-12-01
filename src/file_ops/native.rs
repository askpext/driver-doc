//! COM stays on this worker's STA. No Explorer process or native progress dialog is launched.
use super::{Action, Clipboard, Failure, Job, Outcome, Progress, folded};
use std::{
    collections::HashSet,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree, CoUninitialize,
        },
        UI::Shell::*,
    },
    core::{Error, HRESULT, PCWSTR, Ref, Result, implement},
};
mod clipboard;
mod progress_dialog;
pub use clipboard::{clear_clipboard_if_unchanged, read_clipboard, write_clipboard};

const ABORT: HRESULT = HRESULT(0x800704c7u32 as i32);
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
#[derive(Default)]
struct Status {
    progress: Progress,
    completed: HashSet<PathBuf>,
    error: Option<String>,
    blocked_recycle: bool,
    failures: Vec<Failure>,
}
#[implement(IFileOperationProgressSink)]
struct Sink {
    cancel: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    roots: HashSet<PathBuf>,
    emit: Arc<dyn Fn(Progress) + Send + Sync>,
}
impl Sink_Impl {
    fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            Err(Error::from_hresult(ABORT))
        } else {
            Ok(())
        }
    }
    fn before(&self, item: Ref<IShellItem>) -> Result<()> {
        self.check()?;
        let name = item
            .as_ref()
            .and_then(item_path)
            .map(|p| super::super::storage::display_path(&p))
            .unwrap_or_default();
        let progress = {
            let mut s = self.status.lock().unwrap_or_else(|e| e.into_inner());
            s.progress.current = name.chars().take(1024).collect();
            s.progress.clone()
        };
        (self.emit)(progress);
        Ok(())
    }
    fn after(&self, item: Ref<IShellItem>, result: HRESULT) -> Result<()> {
        let mut s = self.status.lock().unwrap_or_else(|e| e.into_inner());
        if result.is_err() {
            s.error
                .get_or_insert_with(|| Error::from_hresult(result).to_string());
            if s.failures.len() < 64 {
                s.failures.push(Failure {
                    path: item.as_ref().and_then(item_path),
                    message: Error::from_hresult(result).to_string(),
                });
            }
        } else if let Some(path) = item.as_ref().and_then(item_path) {
            let path = folded(&path);
            if self.roots.contains(&path) {
                s.completed.insert(path);
            }
        }
        Ok(())
    }
}
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn StartOperations(&self) -> Result<()> {
        self.check()
    }
    fn FinishOperations(&self, result: HRESULT) -> Result<()> {
        if result.is_err() {
            self.status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .error
                .get_or_insert_with(|| Error::from_hresult(result).to_string());
        }
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, item: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        self.before(item)
    }
    fn PostRenameItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        self.after(item, result)
    }
    fn PreMoveItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        self.before(item)
    }
    fn PostMoveItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        self.after(item, result)
    }
    fn PreCopyItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> Result<()> {
        self.before(item)
    }
    fn PostCopyItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        result: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        self.after(item, result)
    }
    fn PreDeleteItem(&self, flags: u32, item: Ref<IShellItem>) -> Result<()> {
        // Refuse the engine's permanent-delete path, even if recycling fails.
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.status
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .blocked_recycle = true;
            return Err(Error::from_hresult(ABORT));
        }
        self.before(item)
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        item: Ref<IShellItem>,
        result: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        self.after(item, result)
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
        self.check()
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, total: u32, done: u32) -> Result<()> {
        self.check()?;
        let progress = {
            let mut s = self.status.lock().unwrap_or_else(|e| e.into_inner());
            s.progress.total = total;
            s.progress.done = done.min(total);
            s.progress.clone()
        };
        (self.emit)(progress);
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}
fn item_path(item: &IShellItem) -> Option<PathBuf> {
    // SAFETY: Shell allocates the terminated string. Copy it before freeing with COM.
    unsafe {
        let value = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = value.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(value.0.cast()));
        path
    }
}
fn shell_item(path: &Path) -> Result<IShellItem> {
    // Strip the extended path prefix for shell parsing without passing through
    // a lossy UTF-8 display string (external file clipboards can carry raw UTF-16).
    let mut wide = path.as_os_str().encode_wide().collect::<Vec<_>>();
    if wide.starts_with(&[92, 92, 63, 92, 85, 78, 67, 92]) {
        wide.splice(0..8, [92, 92]);
    } else if wide.starts_with(&[92, 92, 63, 92]) {
        wide.drain(0..4);
    }
    wide.push(0);
    // SAFETY: live terminated path; interface owns its reference independently of the buffer.
    unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }
}
pub fn perform(
    job: &Job,
    cancel: Arc<AtomicBool>,
    emit: Arc<dyn Fn(Progress) + Send + Sync>,
) -> Outcome {
    if cancel.load(Ordering::Relaxed) {
        return Outcome {
            cancelled: true,
            ..Outcome::default()
        };
    }
    if job.sources.is_empty() || job.sources.len() > super::MAX_SOURCES {
        return Outcome {
            error: Some("Invalid source count.".into()),
            ..Outcome::default()
        };
    }
    if job.action != Action::Recycle {
        let Some(dest) = &job.destination else {
            return Outcome {
                error: Some("No destination folder.".into()),
                ..Outcome::default()
            };
        };
        if let Err(e) = super::prepare(
            Clipboard {
                sources: job.sources.clone(),
                action: job.action,
                sequence: 0,
            },
            dest,
            &cancel,
        ) {
            return Outcome {
                error: Some(e),
                ..Outcome::default()
            };
        }
    } else {
        for path in &job.sources {
            if !path.is_absolute()
                || !std::fs::canonicalize(path).is_ok_and(|p| p.parent().is_some())
            {
                return Outcome {
                    error: Some(
                        "The item is unavailable or is a drive root. Nothing recycled.".into(),
                    ),
                    ..Outcome::default()
                };
            }
        }
    }
    let status = Arc::new(Mutex::new(Status::default()));
    let result = (|| -> Result<bool> {
        // SAFETY: dedicated worker; all interfaces and callbacks drop before apartment teardown.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        let _apartment = Apartment;
        let operation: IFileOperation =
            unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)? };
        let sink: IFileOperationProgressSink = Sink {
            cancel: cancel.clone(),
            status: status.clone(),
            roots: job.sources.iter().map(|p| folded(p)).collect(),
            emit: emit.clone(),
        }
        .into();
        let dialog: IOperationsProgressDialog = progress_dialog::ProgressDialog {
            cancel: cancel.clone(),
            status: status.clone(),
            emit,
            started: std::time::Instant::now(),
        }
        .into();
        let mut flags = FOF_NOERRORUI
            | FOFX_EARLYFAILURE
            | FOF_NOCONFIRMATION
            | FOF_NOCONFIRMMKDIR
            | FOF_RENAMEONCOLLISION
            | FOFX_PRESERVEFILEEXTENSIONS
            | FOF_NORECURSEREPARSE
            | FOFX_NOCOPYHOOKS
            | FOF_NO_CONNECTED_ELEMENTS;
        if job.action == Action::Recycle {
            flags = flags | FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO;
        }
        unsafe {
            operation.SetProgressDialog(&dialog)?;
            operation.SetOperationFlags(flags)?;
            let cookie = operation.Advise(&sink)?;
            let destination = job
                .destination
                .as_ref()
                .map(|p| shell_item(p))
                .transpose()?;
            for source in &job.sources {
                if cancel.load(Ordering::Relaxed) {
                    operation.Unadvise(cookie)?;
                    return Err(Error::from_hresult(ABORT));
                }
                let item = shell_item(source)?;
                match job.action {
                    Action::Copy => operation.CopyItem(
                        &item,
                        destination.as_ref().unwrap(),
                        PCWSTR::null(),
                        None,
                    )?,
                    Action::Move => operation.MoveItem(
                        &item,
                        destination.as_ref().unwrap(),
                        PCWSTR::null(),
                        None,
                    )?,
                    Action::Recycle => operation.DeleteItem(&item, None)?,
                }
            }
            let result = operation.PerformOperations();
            let aborted = operation.GetAnyOperationsAborted().map(|v| v.as_bool());
            let _ = operation.Unadvise(cookie);
            result?;
            aborted
        }
    })();
    let status = status.lock().unwrap_or_else(|e| e.into_inner());
    let cancelled = cancel.load(Ordering::Relaxed);
    let error = if status.blocked_recycle {
        Some("Recycling is unavailable for this item. Permanent deletion was blocked.".into())
    } else if cancelled {
        None
    } else {
        status.error.clone().or_else(|| match &result {
            Err(e) => Some(e.to_string()),
            Ok(true) => Some("Windows stopped the operation before every item completed.".into()),
            _ => None,
        })
    };
    Outcome {
        completed: if error.is_none() && !cancelled {
            job.sources.len()
        } else {
            status.completed.len()
        },
        cancelled,
        error,
        completed_sources: job
            .sources
            .iter()
            .filter(|p| status.completed.contains(&folded(p)))
            .cloned()
            .collect(),
        failures: status.failures.clone(),
        ..Outcome::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn progress_sink_refuses_permanent_delete_before_any_filesystem_action() {
        let status = Arc::new(Mutex::new(Status::default()));
        let sink: IFileOperationProgressSink = Sink {
            cancel: Arc::new(AtomicBool::new(false)),
            status: status.clone(),
            roots: HashSet::new(),
            emit: Arc::new(|_| {}),
        }
        .into();
        // Directly invoke the callback with no item: a permanent-delete request
        // must fail before the callback can inspect or act on the item.
        assert!(unsafe { sink.PreDeleteItem(0, None) }.is_err());
        assert!(status.lock().unwrap().blocked_recycle);
    }
    #[test]
    fn failed_item_callbacks_keep_paths_and_bound_error_retention() {
        let status = Arc::new(Mutex::new(Status::default()));
        let sink: IFileOperationProgressSink = Sink {
            cancel: Arc::new(AtomicBool::new(false)),
            status: status.clone(),
            roots: HashSet::new(),
            emit: Arc::new(|_| {}),
        }
        .into();
        let item = shell_item(&std::env::temp_dir()).unwrap();
        for _ in 0..80 {
            unsafe {
                sink.PostCopyItem(
                    0,
                    &item,
                    None,
                    PCWSTR::null(),
                    HRESULT(0x80070020u32 as i32),
                    None,
                )
                .unwrap();
            }
        }
        let state = status.lock().unwrap();
        assert_eq!(state.failures.len(), 64);
        assert!(state.failures[0].path.is_some());
        assert!(state.error.is_some());
    }
}
