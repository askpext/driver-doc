//! Native file actions and dialogs, independent of the directory-list worker.
#[cfg(test)]
mod tests;
use rune::Waker;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;

pub const MAX_SOURCES: usize = 256;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Copy,
    Move,
    Recycle,
}
impl Action {
    pub fn title(self) -> &'static str {
        match self {
            Self::Copy => "Copying",
            Self::Move => "Moving",
            Self::Recycle => "Recycling",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Clipboard {
    pub sources: Vec<PathBuf>,
    pub action: Action,
    pub sequence: u32,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub clipboard: Clipboard,
    pub destination: PathBuf,
    pub collisions: Vec<bool>,
    pub comparisons: Vec<Comparison>,
}
#[derive(Clone, Debug)]
pub struct Comparison {
    pub name: String,
    pub source: String,
    pub destination: String,
}
fn fact(path: &Path) -> String {
    match std::fs::metadata(path) {
        Ok(m) => {
            let size = if m.is_dir() {
                "Folder".into()
            } else {
                format!("{} bytes", m.len())
            };
            let date = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| {
                    format!(
                        "modified {} days ago",
                        crate::clipboard::now().saturating_sub(d.as_secs()) / 86400
                    )
                })
                .unwrap_or_else(|| "date unavailable".into());
            format!("{size} · {date}")
        }
        Err(_) => "Metadata unavailable".into(),
    }
}
#[derive(Clone, Debug)]
pub enum Pending {
    Conflict(Plan),
    Recycle(PathBuf),
}
#[derive(Clone, Debug)]
pub struct Job {
    pub sources: Vec<PathBuf>,
    pub destination: Option<PathBuf>,
    pub action: Action,
}
#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub total: u32,
    pub done: u32,
    pub current: String,
    pub bytes_done: Option<u64>,
    pub bytes_total: Option<u64>,
    pub items_done: Option<u64>,
    pub items_total: Option<u64>,
}
#[derive(Clone, Debug)]
pub struct Failure {
    pub path: Option<PathBuf>,
    pub message: String,
}
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub completed: usize,
    pub skipped: usize,
    pub cancelled: bool,
    pub error: Option<String>,
    pub completed_sources: Vec<PathBuf>,
    pub failures: Vec<Failure>,
}
struct Queued {
    id: u64,
    job: Job,
    sequence: Option<u32>,
    skipped: usize,
}
enum Preparation {
    Clipboard(Result<Action, String>),
    Prepared(Result<Plan, String>),
}
enum Event {
    Progress(Progress),
    Finished(Outcome),
}
pub struct Operations {
    pub active: Option<Action>,
    pub preparing: bool,
    pub pending: Option<Pending>,
    pub progress: Progress,
    pub message: Option<String>,
    pub refresh: bool,
    pub transfers: Vec<crate::transfers::Transfer>,
    queue: std::collections::VecDeque<Queued>,
    current_id: Option<u64>,
    serial: u64,
    setup_receiver: Option<Receiver<Preparation>>,
    receiver: Option<Receiver<Event>>,
    cancel: Arc<AtomicBool>,
}
impl Default for Operations {
    fn default() -> Self {
        Self {
            active: None,
            preparing: false,
            pending: None,
            progress: Progress::default(),
            message: None,
            refresh: false,
            transfers: vec![],
            queue: Default::default(),
            current_id: None,
            serial: 0,
            setup_receiver: None,
            receiver: None,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}
impl Drop for Operations {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl Operations {
    pub fn busy(&self) -> bool {
        self.receiver.is_some() || self.setup_receiver.is_some()
    }
    pub fn show_transfers(&self) -> bool {
        self.active.is_some()
            || !self.queue.is_empty()
            || self.pending.is_some()
            || !self.transfers.is_empty()
    }
    pub fn queued_count(&self) -> usize {
        self.queue.len()
    }
    pub fn dismiss_finished(&mut self) {
        self.transfers.retain(|t| {
            matches!(
                t.status,
                crate::transfers::Status::Queued | crate::transfers::Status::Running
            )
        });
    }
    pub fn cancel_transfer(&mut self, id: u64) {
        if self.current_id == Some(id) {
            self.cancel();
            return;
        }
        if let Some(i) = self.queue.iter().position(|q| q.id == id) {
            self.queue.remove(i);
            if let Some(t) = self.transfers.iter_mut().find(|t| t.id == id) {
                t.status = crate::transfers::Status::Cancelled;
            }
        }
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn cancelling(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn clipboard(&mut self, path: PathBuf, cut: bool, waker: Waker) {
        if self.setup_receiver.is_some() || self.pending.is_some() {
            return;
        }
        let action = if cut { Action::Move } else { Action::Copy };
        self.preparing = true;
        self.message = None;
        let (tx, rx) = mpsc::sync_channel(2);
        self.setup_receiver = Some(rx);
        std::thread::spawn(move || {
            #[cfg(windows)]
            let result = native::write_clipboard(&[path], action).map(|_| action);
            #[cfg(not(windows))]
            let result = {
                let _ = path;
                Err("File clipboard requires Windows.".into())
            };
            let _ = tx.send(Preparation::Clipboard(result));
            waker();
        });
    }
    pub fn paste(&mut self, destination: PathBuf, waker: Waker) {
        if self.setup_receiver.is_some() || self.pending.is_some() || self.queue.len() >= 8 {
            self.message =
                Some("Finish the pending choice, or wait for room in the transfer queue.".into());
            return;
        }
        self.preparing = true;
        self.message = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::sync_channel(2);
        self.setup_receiver = Some(rx);
        std::thread::spawn(move || {
            #[cfg(windows)]
            let result = native::read_clipboard()
                .and_then(|clipboard| prepare(clipboard, &destination, &cancel));
            #[cfg(not(windows))]
            let result = {
                let _ = (destination, cancel);
                Err("File paste requires Windows.".into())
            };
            let _ = tx.send(Preparation::Prepared(result));
            waker();
        });
    }
    pub fn ask_recycle(&mut self, path: PathBuf) {
        if !self.busy() && self.pending.is_none() {
            self.pending = Some(Pending::Recycle(path));
            self.message = None;
        }
    }
    pub fn confirm_recycle(&mut self, waker: Waker) {
        if self.busy() {
            return;
        }
        let Some(Pending::Recycle(path)) = self.pending.take() else {
            return;
        };
        self.start(
            Job {
                sources: vec![path],
                destination: None,
                action: Action::Recycle,
            },
            None,
            0,
            waker,
        );
    }
    pub fn resolve(&mut self, skip_existing: bool, waker: Waker) {
        if self.setup_receiver.is_some() {
            return;
        }
        let Some(Pending::Conflict(plan)) = self.pending.take() else {
            return;
        };
        self.transfer(plan, skip_existing, waker);
    }
    fn transfer(&mut self, plan: Plan, skip_existing: bool, waker: Waker) {
        let mut skipped = 0;
        let sources = plan
            .clipboard
            .sources
            .iter()
            .zip(&plan.collisions)
            .filter_map(|(p, &collision)| {
                if skip_existing && collision {
                    skipped += 1;
                    None
                } else {
                    Some(p.clone())
                }
            })
            .collect::<Vec<_>>();
        if sources.is_empty() {
            self.message = Some(format!(
                "Skipped {skipped} existing items. Nothing changed."
            ));
            return;
        }
        self.start(
            Job {
                sources,
                destination: Some(plan.destination),
                action: plan.clipboard.action,
            },
            Some(plan.clipboard.sequence),
            skipped,
            waker,
        );
    }
    fn start(&mut self, job: Job, clipboard_sequence: Option<u32>, skipped: usize, waker: Waker) {
        if self.queue.len() >= 8 {
            self.message =
                Some("The transfer queue is full. Try again after a transfer finishes.".into());
            return;
        }
        self.serial += 1;
        let id = self.serial;
        while self.transfers.len() >= 20 {
            if let Some(i) = self.transfers.iter().position(|t| {
                !matches!(
                    t.status,
                    crate::transfers::Status::Queued | crate::transfers::Status::Running
                )
            }) {
                self.transfers.remove(i);
            } else {
                break;
            }
        }
        self.transfers
            .push(crate::transfers::Transfer::new(id, job.clone()));
        self.queue.push_back(Queued {
            id,
            job,
            sequence: clipboard_sequence,
            skipped,
        });
        self.start_next(waker);
    }
    fn start_next(&mut self, waker: Waker) {
        if self.receiver.is_some() {
            return;
        }
        let Some(Queued {
            id,
            job,
            sequence: clipboard_sequence,
            skipped,
        }) = self.queue.pop_front()
        else {
            return;
        };
        self.current_id = Some(id);
        if let Some(t) = self.transfers.iter_mut().find(|t| t.id == id) {
            t.status = crate::transfers::Status::Running;
            t.started = Some(Instant::now());
        }
        self.active = Some(job.action);
        self.preparing = self.setup_receiver.is_some();
        self.message = None;
        self.progress = Progress::default();
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = mpsc::sync_channel(2);
        self.receiver = Some(rx);
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let progress_waker = waker.clone();
            let last = std::sync::Mutex::new(Instant::now() - Duration::from_secs(1));
            let emit = Arc::new(move |progress: Progress| {
                let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
                if last.elapsed() >= Duration::from_millis(200) {
                    *last = Instant::now();
                    if progress_tx.try_send(Event::Progress(progress)).is_ok() {
                        progress_waker();
                    }
                }
            });
            #[cfg(windows)]
            let mut outcome = native::perform(&job, cancel, emit);
            #[cfg(not(windows))]
            let mut outcome = {
                let _ = (job, cancel, emit);
                Outcome {
                    error: Some("File operations require Windows.".into()),
                    ..Outcome::default()
                }
            };
            outcome.skipped = skipped;
            #[cfg(windows)]
            if job.action == Action::Move
                && skipped == 0
                && outcome.error.is_none()
                && !outcome.cancelled
                && outcome.completed == job.sources.len()
            {
                if let Some(sequence) = clipboard_sequence {
                    let _ = native::clear_clipboard_if_unchanged(sequence);
                }
            }
            let _ = tx.send(Event::Finished(outcome));
            waker();
        });
    }
    pub fn poll(&mut self, waker: Option<Waker>) -> bool {
        let mut changed = false;
        if let Some(result) = self.setup_receiver.as_ref().map(|rx| rx.try_recv()) {
            match result {
                Ok(event) => {
                    self.setup_receiver = None;
                    self.preparing = false;
                    changed = true;
                    match event {
                        Preparation::Clipboard(result) => {
                            self.message = Some(match result {
                                Ok(Action::Move) => {
                                    "Cut ready. Paste in the destination folder to move it.".into()
                                }
                                Ok(_) => {
                                    "Copied to the file clipboard. Paste in a destination folder."
                                        .into()
                                }
                                Err(e) => e,
                            })
                        }
                        Preparation::Prepared(result) => match result {
                            Ok(plan) if plan.collisions.iter().any(|&x| x) => {
                                self.pending = Some(Pending::Conflict(plan))
                            }
                            Ok(plan) => {
                                if let Some(w) = waker.clone() {
                                    self.transfer(plan, false, w);
                                }
                            }
                            Err(e) => self.message = Some(e),
                        },
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.setup_receiver = None;
                    self.preparing = false;
                    self.message = Some("File preparation stopped. Try again.".into());
                    changed = true;
                }
                _ => {}
            }
        }
        loop {
            let event = match self.receiver.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(event)) => event,
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.finish(Outcome {
                        error: Some(
                            "The transfer worker stopped. Inspect the destination before retrying."
                                .into(),
                        ),
                        ..Outcome::default()
                    });
                    if let Some(w) = waker.clone() {
                        self.start_next(w);
                    }
                    return true;
                }
                _ => return changed,
            };
            changed = true;
            match event {
                Event::Progress(progress) => {
                    if let Some(t) = self
                        .transfers
                        .iter_mut()
                        .find(|t| Some(t.id) == self.current_id)
                    {
                        t.update(progress.clone());
                    }
                    self.progress = progress;
                }
                Event::Finished(outcome) => {
                    self.finish(outcome);
                    if let Some(w) = waker.clone() {
                        self.start_next(w);
                    }
                    return true;
                }
            }
        }
    }
    fn finish(&mut self, outcome: Outcome) {
        self.active = None;
        self.receiver = None;
        self.refresh = true;
        self.message = Some(if let Some(e) = &outcome.error {
            format!("Transfer stopped: {e}. Completed changes remain.")
        } else if outcome.cancelled {
            "Transfer cancelled. Completed changes remain.".into()
        } else {
            format!(
                "Transfer complete · {} items · {} skipped",
                outcome.completed, outcome.skipped
            )
        });
        if let Some(t) = self
            .transfers
            .iter_mut()
            .find(|t| Some(t.id) == self.current_id)
        {
            t.status = if outcome.cancelled {
                crate::transfers::Status::Cancelled
            } else if outcome.error.is_some() {
                crate::transfers::Status::Failed
            } else {
                crate::transfers::Status::Complete
            };
            t.outcome = Some(outcome);
        }
        self.current_id = None;
    }
    pub fn retry(&mut self, id: u64, waker: Waker) {
        if self.setup_receiver.is_some() || self.pending.is_some() || self.queue.len() >= 8 {
            return;
        }
        let Some(t) = self.transfers.iter().find(|t| {
            t.id == id
                && matches!(
                    t.status,
                    crate::transfers::Status::Failed | crate::transfers::Status::Cancelled
                )
                && t.job.action != Action::Recycle
        }) else {
            return;
        };
        let Some(destination) = t.job.destination.clone() else {
            return;
        };
        let completed = t
            .outcome
            .as_ref()
            .map(|o| o.completed_sources.as_slice())
            .unwrap_or_default();
        let sources = t
            .job
            .sources
            .iter()
            .filter(|p| !completed.iter().any(|done| folded(done) == folded(p)))
            .cloned()
            .collect::<Vec<_>>();
        if sources.is_empty() {
            self.message = Some("No unfinished source items remain to retry.".into());
            return;
        }
        let action = t.job.action;
        let (tx, rx) = mpsc::sync_channel(2);
        self.setup_receiver = Some(rx);
        self.preparing = true;
        std::thread::spawn(move || {
            let result = prepare(
                Clipboard {
                    sources,
                    action,
                    sequence: 0,
                },
                &destination,
                &AtomicBool::new(false),
            );
            let _ = tx.send(Preparation::Prepared(result));
            waker();
        });
    }
}
fn folded(path: &Path) -> PathBuf {
    crate::storage::display_path(path).to_lowercase().into()
}
fn prepare(clipboard: Clipboard, destination: &Path, cancel: &AtomicBool) -> Result<Plan, String> {
    if clipboard.sources.is_empty() {
        return Err("The clipboard has no files to paste.".into());
    }
    if clipboard.sources.len() > MAX_SOURCES {
        return Err(format!(
            "Paste supports up to {MAX_SOURCES} top-level items at once."
        ));
    }
    let destination =
        std::fs::canonicalize(destination).map_err(|e| format!("Destination unavailable: {e}"))?;
    if !destination.is_dir() {
        return Err("Choose a destination folder.".into());
    }
    let mut collisions = Vec::new();
    let mut comparisons = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for source in &clipboard.sources {
        if cancel.load(Ordering::Relaxed) {
            return Err("Paste cancelled. Nothing changed.".into());
        }
        if !source.is_absolute() || source.as_os_str().to_string_lossy().contains('\0') {
            return Err("Clipboard contains an invalid file path.".into());
        }
        let resolved = std::fs::canonicalize(source).map_err(|e| {
            format!(
                "Source unavailable: {}: {e}",
                crate::storage::display_path(source)
            )
        })?;
        if resolved.parent().is_none() {
            return Err("Drive roots cannot be copied or moved.".into());
        }
        if !seen.insert(folded(&resolved)) {
            return Err("The clipboard contains duplicate sources.".into());
        }
        if resolved.is_dir() && folded(&destination).starts_with(folded(&resolved)) {
            return Err("A folder cannot be pasted into itself or one of its subfolders.".into());
        }
        if clipboard.action == Action::Move
            && resolved
                .parent()
                .is_some_and(|parent| folded(parent) == folded(&destination))
        {
            return Err("This item is already in the destination folder. Nothing moved.".into());
        }
        let name = source
            .file_name()
            .ok_or("Clipboard source has no filename.")?;
        let target = destination.join(name);
        if target.exists() && comparisons.len() < 32 {
            comparisons.push(Comparison {
                name: name.to_string_lossy().into_owned(),
                source: fact(source),
                destination: fact(&target),
            });
        }
        collisions.push(match std::fs::symlink_metadata(&target) {
            Ok(_) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
            Err(e) => return Err(format!("Could not check destination: {e}")),
        });
    }
    // Overlapping roots make a move's later source disappear, so reject the batch up front.
    let roots = seen.into_iter().collect::<Vec<_>>();
    for (i, a) in roots.iter().enumerate() {
        for (j, b) in roots.iter().enumerate() {
            if i != j && a.starts_with(b) {
                return Err(
                    "Choose either a folder or its contents, not overlapping sources.".into(),
                );
            }
        }
    }
    Ok(Plan {
        clipboard,
        destination,
        collisions,
        comparisons,
    })
}
