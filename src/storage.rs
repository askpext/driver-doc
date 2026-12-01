//! Background jobs and UI state for read-only storage analysis.
use rune::{TextEdit, Waker};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
};
#[path = "storage_scan.rs"]
mod analysis;
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
pub use analysis::*;

enum Event {
    Drives(Result<Vec<Drive>, String>),
    Progress(Progress),
    Finished(Result<Report, String>),
}
pub struct StorageState {
    pub drives: Vec<Drive>,
    pub loaded: bool,
    pub loading: bool,
    pub path: TextEdit,
    pub query: TextEdit,
    pub report: Option<Arc<Report>>,
    pub node: usize,
    pub tab: Tab,
    pub scanning: bool,
    pub scan_root: Option<PathBuf>,
    pub progress: Progress,
    pub notice: Option<String>,
    receiver: Option<Receiver<Event>>,
    cancel: Arc<AtomicBool>,
}
impl Default for StorageState {
    fn default() -> Self {
        Self {
            drives: Vec::new(),
            loaded: false,
            loading: false,
            path: TextEdit::new(""),
            query: TextEdit::new(""),
            report: None,
            node: 0,
            tab: Tab::Folders,
            scanning: false,
            scan_root: None,
            progress: Progress::default(),
            notice: None,
            receiver: None,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}
impl Drop for StorageState {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl StorageState {
    pub fn load_drives(&mut self, waker: Waker) {
        if self.loading || self.scanning {
            return;
        }
        let (tx, rx) = mpsc::sync_channel(2);
        self.receiver = Some(rx);
        self.loading = true;
        self.notice = None;
        std::thread::spawn(move || {
            #[cfg(windows)]
            let result = native::drives();
            #[cfg(not(windows))]
            let result = Err("Drive discovery is supported on Windows only.".into());
            let _ = tx.send(Event::Drives(result));
            waker();
        });
    }
    pub fn start(&mut self, root: PathBuf, waker: Waker) {
        if self.scanning || self.loading {
            return;
        }
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = mpsc::sync_channel(2);
        self.receiver = Some(rx);
        self.scan_root = Some(root.clone());
        self.report = None;
        self.node = 0;
        self.tab = Tab::Folders;
        self.scanning = true;
        self.progress = Progress::default();
        self.query = TextEdit::new("");
        self.notice = None;
        std::thread::spawn(move || {
            #[cfg(windows)]
            native::background_priority();
            let result = scan(&root, &cancel, |progress| {
                if tx.try_send(Event::Progress(progress.clone())).is_ok() {
                    waker();
                }
            });
            let _ = tx.send(Event::Finished(result));
            waker();
        });
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn cancelling(&self) -> bool {
        self.scanning && self.cancel.load(Ordering::Relaxed)
    }
    pub fn open_node(&mut self, node: usize) {
        if self
            .report
            .as_ref()
            .is_some_and(|r| node < r.directories.len())
        {
            self.node = node;
            self.tab = Tab::Folders;
            self.query = TextEdit::new("");
        }
    }
    pub fn back(&mut self) {
        if let Some(parent) = self
            .report
            .as_ref()
            .and_then(|r| r.directories[self.node].parent)
        {
            self.open_node(parent);
        } else if !self.scanning {
            self.report = None;
            self.query = TextEdit::new("");
        }
    }
    pub fn poll(&mut self) -> bool {
        let Some(receiver) = &self.receiver else {
            return false;
        };
        let mut changed = false;
        let mut done = false;
        loop {
            match receiver.try_recv() {
                Ok(Event::Drives(result)) => {
                    changed = true;
                    done = true;
                    self.loading = false;
                    self.loaded = true;
                    match result {
                        Ok(drives) => self.drives = drives,
                        Err(e) => self.notice = Some(e),
                    }
                }
                Ok(Event::Progress(progress)) => {
                    self.progress = progress;
                    changed = true;
                }
                Ok(Event::Finished(result)) => {
                    changed = true;
                    done = true;
                    self.scanning = false;
                    match result {
                        Ok(report) => {
                            self.progress = report.progress.clone();
                            self.report = Some(Arc::new(report));
                        }
                        Err(e) => self.notice = Some(e),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if !done {
                        self.scanning = false;
                        self.loading = false;
                        self.notice = Some("The storage worker stopped. Try again.".into());
                        changed = true;
                    }
                    done = true;
                    break;
                }
            }
        }
        if done {
            self.receiver = None;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    #[test]
    fn local_drive_capacity_is_available_without_elevation() {
        let drives = native::drives().unwrap();
        assert!(!drives.is_empty());
        assert!(
            drives
                .iter()
                .all(|d| d.total > 0 && d.free <= d.total && d.available <= d.total)
        );
    }
}
