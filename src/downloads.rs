//! Small persistent HTTP download queue. Only active jobs own streaming workers.
use rune::{TextEdit, Waker};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::Instant,
};
mod engine;
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
#[cfg(test)]
mod tests;
pub const MAX_JOBS: usize = 64;
pub const MAX_ACTIVE: usize = 2;
pub(crate) fn default_folder() -> PathBuf {
    #[cfg(windows)]
    {
        native::folder()
    }
    #[cfg(not(windows))]
    {
        PathBuf::new()
    }
}
/// Bounded text requests share the native transport, without entering the file queue.
pub(crate) fn fetch_text(url: &str, limit: usize) -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::io::Read;
        let mut response = native::Http.get(&native::parse(url)?, None)?;
        if response.headers.status != 200 {
            return Err(format!(
                "GitHub returned HTTP {}. Try again later.",
                response.headers.status
            ));
        }
        if response
            .headers
            .encoding
            .as_deref()
            .is_some_and(|e| !e.eq_ignore_ascii_case("identity"))
        {
            return Err("GitHub returned an unsupported response encoding.".into());
        }
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 16 * 1024];
        let started = Instant::now();
        loop {
            if started.elapsed().as_secs() >= 20 {
                return Err("GitHub request timed out.".into());
            }
            let count = response.body.read(&mut buffer).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            if bytes.len() + count > limit {
                return Err("GitHub response exceeded the size limit.".into());
            }
            bytes.extend_from_slice(&buffer[..count]);
        }
        String::from_utf8(bytes).map_err(|_| "GitHub returned invalid text.".into())
    }
    #[cfg(not(windows))]
    {
        let _ = (url, limit);
        Err("Native HTTP requires Windows.".into())
    }
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Status {
    Queued,
    Connecting,
    Downloading,
    Pausing,
    Paused,
    Cancelling,
    Cancelled,
    Complete,
    Failed,
}
impl Status {
    pub fn active(self) -> bool {
        matches!(
            self,
            Self::Connecting | Self::Downloading | Self::Pausing | Self::Cancelling
        )
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub url: String,
    pub host: String,
    pub name: String,
    pub folder: PathBuf,
    pub status: Status,
    pub done: u64,
    pub total: Option<u64>,
    pub validator: Option<String>,
    pub restart_only: bool,
    pub saved: Option<PathBuf>,
    pub error: Option<String>,
    #[serde(skip)]
    pub speed: Option<f64>,
    #[serde(skip)]
    pub eta: Option<u64>,
}
impl Job {
    pub fn part(&self) -> PathBuf {
        self.folder.join(format!(".driverdoc-{}.part", self.id))
    }
}
#[derive(Clone)]
pub(super) struct Url {
    pub source: String,
    pub host: String,
    pub target: String,
    pub port: u16,
    pub secure: bool,
}
pub(super) struct Headers {
    pub status: u32,
    pub length: Option<u64>,
    pub range: Option<String>,
    pub validator: Option<String>,
    pub name: Option<String>,
    pub encoding: Option<String>,
    pub no_ranges: bool,
}
pub(super) struct Response {
    pub headers: Headers,
    pub body: Box<dyn std::io::Read>,
}
pub(super) trait Transport {
    fn get(&mut self, url: &Url, range: Option<(u64, &str)>) -> Result<Response, String>;
}
pub(super) enum NetworkEvent {
    Headers(Job),
    Progress {
        id: String,
        done: u64,
        total: Option<u64>,
        speed: Option<f64>,
    },
    Stopped(Job),
}
enum Command {
    Refresh,
    Add { url: String, folder: PathBuf },
    Pause(String),
    Resume(String),
    Cancel(String),
    Clear,
    Quit,
}
struct Update {
    jobs: Vec<Job>,
    folder: PathBuf,
    notice: Option<String>,
}
struct Active {
    control: Arc<AtomicU8>,
    thread: std::thread::JoinHandle<()>,
}
pub struct Downloads {
    pub jobs: Vec<Job>,
    pub url: TextEdit,
    pub folder: TextEdit,
    pub changing_folder: bool,
    pub notice: Option<String>,
    pub loaded: bool,
    sender: Option<SyncSender<Command>>,
    receiver: Option<Receiver<Update>>,
    visible: Arc<AtomicBool>,
}
impl Default for Downloads {
    fn default() -> Self {
        Self {
            jobs: vec![],
            url: TextEdit::new(""),
            folder: TextEdit::new(""),
            changing_folder: false,
            notice: None,
            loaded: false,
            sender: None,
            receiver: None,
            visible: Arc::new(AtomicBool::new(false)),
        }
    }
}
impl Drop for Downloads {
    fn drop(&mut self) {
        if let Some(tx) = &self.sender {
            let _ = tx.try_send(Command::Quit);
        }
    }
}
impl Downloads {
    pub fn initialize(&mut self, waker: Waker) {
        self.visible.store(true, Ordering::Relaxed);
        if self.sender.is_some() {
            if let Some(tx) = &self.sender {
                let _ = tx.try_send(Command::Refresh);
            }
            return;
        }
        let (tx, rx) = mpsc::sync_channel(32);
        let (events, receiver) = mpsc::sync_channel(2);
        self.sender = Some(tx);
        self.receiver = Some(receiver);
        let visible = self.visible.clone();
        std::thread::spawn(move || run(rx, events, waker, visible));
    }
    pub fn hide(&self) {
        self.visible.store(false, Ordering::Relaxed);
    }
    pub fn add(&mut self) {
        let url = self.url.text.trim().to_owned();
        if url.is_empty() {
            return;
        }
        let folder = PathBuf::from(self.folder.text.trim().trim_matches('"'));
        if self.send(Command::Add { url, folder }) {
            self.url = TextEdit::new("");
        }
    }
    fn send(&mut self, command: Command) -> bool {
        if self
            .sender
            .as_ref()
            .is_some_and(|tx| tx.try_send(command).is_ok())
        {
            true
        } else {
            self.notice = Some("The download queue is busy. Try again.".into());
            false
        }
    }
    pub fn pause(&mut self, id: String) {
        self.send(Command::Pause(id));
    }
    pub fn resume(&mut self, id: String) {
        self.send(Command::Resume(id));
    }
    pub fn cancel(&mut self, id: String) {
        self.send(Command::Cancel(id));
    }
    pub fn clear(&mut self) {
        self.send(Command::Clear);
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(rx) = &self.receiver {
            while let Ok(update) = rx.try_recv() {
                self.jobs = update.jobs;
                if !self.loaded {
                    self.folder = TextEdit::new(update.folder.to_string_lossy());
                }
                self.notice = update.notice;
                self.loaded = true;
                changed = true;
            }
        }
        changed
    }
}
fn state_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("DriverDoc").join("downloads.dpapi"))
}
fn sanitize_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("download.bin");
    let mut result = String::new();
    let mut units = 0;
    for c in base.chars() {
        let c = if c.is_control() || "<>:\"/\\|?*".contains(c) {
            '_'
        } else {
            c
        };
        units += c.len_utf16();
        if units > 180 {
            break;
        }
        result.push(c);
    }
    let result = result.trim_matches([' ', '.']).to_owned();
    if result.is_empty() || crate::files::valid_name(&result).is_err() {
        "download.bin".into()
    } else {
        result
    }
}
fn decoded(value: &str) -> Option<String> {
    let b = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let pair = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(pair, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
fn filename(url: &Url) -> String {
    sanitize_name(
        &decoded(
            url.target
                .split('?')
                .next()
                .unwrap_or("")
                .rsplit('/')
                .next()
                .unwrap_or(""),
        )
        .unwrap_or_else(|| "download.bin".into()),
    )
}
fn disposition(value: &str) -> Option<String> {
    let parts = value.split(';').map(str::trim).collect::<Vec<_>>();
    for part in &parts {
        if let Some((key, v)) = part.split_once('=') {
            if key.eq_ignore_ascii_case("filename*") {
                if let Some(data) = v
                    .strip_prefix("UTF-8''")
                    .or_else(|| v.strip_prefix("utf-8''"))
                {
                    return decoded(data).map(|s| sanitize_name(&s));
                }
            }
        }
    }
    for part in parts {
        if let Some((key, v)) = part.split_once('=') {
            if key.eq_ignore_ascii_case("filename") {
                return Some(sanitize_name(v.trim_matches('"')));
            }
        }
    }
    None
}
fn valid_job(j: &Job) -> bool {
    !j.id.is_empty()
        && j.id.len() <= 80
        && j.id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
        && j.url.len() <= 16 * 1024
        && j.folder.is_absolute()
        && j.folder.as_os_str().len() <= 32768
        && crate::files::valid_name(&j.name).is_ok()
        && j.name.encode_utf16().count() <= 240
        && j.validator
            .as_ref()
            .is_none_or(|v| v.len() <= 2048 && !v.chars().any(char::is_control))
        && j.saved
            .as_ref()
            .is_none_or(|p| p.parent() == Some(j.folder.as_path()) && p.file_name().is_some())
}
fn restored(mut jobs: Vec<Job>) -> Vec<Job> {
    let mut ids = std::collections::HashSet::new();
    jobs.retain(|j| ids.insert(j.id.clone()));
    jobs.retain(valid_job);
    jobs.truncate(MAX_JOBS);
    for job in &mut jobs {
        if !matches!(job.status, Status::Complete | Status::Cancelled) {
            job.status = Status::Paused;
            job.done = std::fs::metadata(job.part()).map(|m| m.len()).unwrap_or(0);
            if job.done > 0 && job.validator.is_none() {
                job.restart_only = true;
            }
        }
        job.speed = None;
        job.eta = None;
    }
    jobs
}
fn load(path: &Path) -> Result<Vec<Job>, String> {
    use std::io::Read;
    if !path.exists() {
        return Ok(vec![]);
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(4 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 4 * 1024 * 1024 {
        return Err("Saved download queue is too large.".into());
    }
    #[cfg(windows)]
    let bytes = native::crypt(&bytes, false)?;
    serde_json::from_slice::<Vec<Job>>(&bytes)
        .map(restored)
        .map_err(|_| "Could not read the saved download queue.".into())
}
fn save(path: &Path, jobs: &[Job]) -> Result<(), String> {
    let bytes = serde_json::to_vec(jobs).map_err(|e| e.to_string())?;
    if bytes.len() > 3 * 1024 * 1024 {
        return Err("Download queue metadata is too large.".into());
    }
    #[cfg(windows)]
    let bytes = native::crypt(&bytes, true)?;
    std::fs::create_dir_all(path.parent().ok_or("Invalid queue location.")?)
        .map_err(|e| e.to_string())?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    return native::replace(&temp, path);
    #[cfg(not(windows))]
    std::fs::rename(temp, path).map_err(|e| e.to_string())
}
fn run(
    commands: Receiver<Command>,
    updates: SyncSender<Update>,
    waker: Waker,
    visible: Arc<AtomicBool>,
) {
    let path = state_path();
    #[cfg(windows)]
    let folder = native::folder();
    #[cfg(not(windows))]
    let folder = PathBuf::new();
    run_queue(commands, updates, waker, path, folder, visible);
}
fn run_queue(
    commands: Receiver<Command>,
    updates: SyncSender<Update>,
    waker: Waker,
    path: Option<PathBuf>,
    folder: PathBuf,
    visible: Arc<AtomicBool>,
) {
    let mut notice = None;
    let mut jobs = match path.as_ref().map(|p| load(p)) {
        Some(Ok(jobs)) => jobs,
        Some(Err(e)) => {
            notice = Some(e);
            vec![]
        }
        None => {
            notice = Some("Local app data is unavailable. Downloads are disabled.".into());
            vec![]
        }
    };
    let (network, events) = mpsc::sync_channel(16);
    let mut active: std::collections::HashMap<String, Active> = Default::default();
    let mut changed = true;
    let mut dirty = false;
    let mut quitting = false;
    let mut last = Instant::now();
    loop {
        let command = if quitting {
            std::thread::sleep(std::time::Duration::from_millis(80));
            None
        } else if active.is_empty() && !changed {
            Some(commands.recv().unwrap_or(Command::Quit))
        } else {
            match commands.recv_timeout(std::time::Duration::from_millis(80)) {
                Ok(c) => Some(c),
                Err(mpsc::RecvTimeoutError::Disconnected) => Some(Command::Quit),
                _ => None,
            }
        };
        if let Some(command) = command {
            changed = true;
            dirty = true;
            match command {
                Command::Refresh => dirty = false,
                Command::Quit => {
                    quitting = true;
                    for a in active.values() {
                        a.control.store(1, Ordering::Relaxed);
                    }
                    for j in &mut jobs {
                        if j.status == Status::Queued {
                            j.status = Status::Paused;
                        }
                    }
                }
                Command::Add { url, folder } => {
                    #[cfg(windows)]
                    let parsed = native::parse(&url);
                    #[cfg(not(windows))]
                    let parsed: Result<Url, String> = Err("Downloads require Windows.".into());
                    if path.is_none() {
                        notice = Some("Local app data is unavailable.".into());
                    } else if jobs.len() >= MAX_JOBS {
                        notice = Some("Clear finished downloads to make room in the queue.".into());
                    } else {
                        match parsed {
                            Err(e) => notice = Some(e),
                            Ok(url) => {
                                if !folder.is_absolute() || !folder.is_dir() {
                                    notice = Some(
                                        "Choose an existing absolute destination folder.".into(),
                                    );
                                } else if let Ok(folder) = std::fs::canonicalize(folder) {
                                    let id = format!(
                                        "{:x}-{:x}-{:x}",
                                        std::process::id(),
                                        crate::clipboard::now(),
                                        std::time::SystemTime::now()
                                            .duration_since(std::time::UNIX_EPOCH)
                                            .unwrap_or_default()
                                            .subsec_nanos()
                                    );
                                    jobs.push(Job {
                                        id,
                                        url: url.source.clone(),
                                        host: url.host.clone(),
                                        name: filename(&url),
                                        folder,
                                        status: Status::Queued,
                                        done: 0,
                                        total: None,
                                        validator: None,
                                        restart_only: false,
                                        saved: None,
                                        error: None,
                                        speed: None,
                                        eta: None,
                                    });
                                } else {
                                    notice =
                                        Some("Could not access the destination folder.".into());
                                }
                            }
                        }
                    }
                }
                Command::Clear => {
                    jobs.retain(|j| !matches!(j.status, Status::Complete | Status::Cancelled))
                }
                Command::Pause(id) => {
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == id) {
                        if let Some(a) = active.get(&id) {
                            a.control.store(1, Ordering::Relaxed);
                            j.status = Status::Pausing;
                        } else if j.status == Status::Queued {
                            j.status = Status::Paused;
                        }
                    }
                }
                Command::Resume(id) => {
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == id) {
                        if matches!(j.status, Status::Paused | Status::Failed) {
                            j.status = Status::Queued;
                            j.error = None;
                        }
                    }
                }
                Command::Cancel(id) => {
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == id) {
                        if let Some(a) = active.get(&id) {
                            a.control.store(2, Ordering::Relaxed);
                            j.status = Status::Cancelling;
                        } else if !matches!(j.status, Status::Complete | Status::Cancelled) {
                            j.error = None;
                            if let Err(e) = std::fs::remove_file(j.part()) {
                                if e.kind() != std::io::ErrorKind::NotFound {
                                    j.error =
                                        Some(format!("Could not remove the partial file: {e}"));
                                }
                            }
                            j.status = if j.error.is_some() {
                                Status::Failed
                            } else {
                                Status::Cancelled
                            };
                        }
                    }
                }
            }
        }
        while let Ok(event) = events.try_recv() {
            changed = true;
            match event {
                NetworkEvent::Headers(updated) => {
                    if let Some(j) = jobs.iter_mut().find(|j: &&mut Job| j.id == updated.id) {
                        let requested = j.status;
                        *j = updated;
                        if matches!(requested, Status::Pausing | Status::Cancelling) {
                            j.status = requested;
                        }
                        dirty = true;
                    }
                }
                NetworkEvent::Progress {
                    id,
                    done,
                    total,
                    speed,
                } => {
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == id) {
                        j.done = done;
                        j.total = total;
                        j.speed = speed;
                        j.eta = total.and_then(|t| {
                            speed
                                .filter(|s| *s > 0.0)
                                .map(|s| ((t.saturating_sub(done)) as f64 / s).ceil() as u64)
                        });
                    }
                }
                NetworkEvent::Stopped(updated) => {
                    if let Some(a) = active.remove(&updated.id) {
                        let _ = a.thread.join();
                    }
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == updated.id) {
                        *j = updated;
                    }
                    dirty = true;
                }
            }
        }
        if !quitting {
            while active.len() < MAX_ACTIVE {
                let Some(j) = jobs.iter_mut().find(|j| j.status == Status::Queued) else {
                    break;
                };
                j.status = Status::Connecting;
                j.speed = None;
                j.eta = None;
                let job = j.clone();
                let control = Arc::new(AtomicU8::new(0));
                let flag = control.clone();
                let tx = network.clone();
                let id = job.id.clone();
                let thread = std::thread::spawn(move || {
                    #[cfg(windows)]
                    let job = engine::download(job, flag, &mut native::Http, |e| {
                        let _ = tx.send(e);
                    });
                    #[cfg(not(windows))]
                    let job = {
                        let mut job = job;
                        let _ = flag;
                        job.status = Status::Failed;
                        job.error = Some("Downloads require Windows.".into());
                        job
                    };
                    let _ = tx.send(NetworkEvent::Stopped(job));
                });
                active.insert(id, Active { control, thread });
                dirty = true;
                changed = true;
            }
        }
        if dirty {
            if let Some(path) = &path {
                if let Err(e) = save(path, &jobs) {
                    notice = Some(format!("Queue could not be saved: {e}"));
                }
            }
            dirty = false;
        }
        if !visible.load(Ordering::Relaxed) {
            changed = false;
        }
        if changed && (last.elapsed() >= std::time::Duration::from_millis(200) || active.is_empty())
        {
            if updates
                .try_send(Update {
                    jobs: jobs.clone(),
                    folder: folder.clone(),
                    notice: notice.clone(),
                })
                .is_ok()
            {
                waker();
                changed = false;
                last = Instant::now();
            }
        }
        if quitting && active.is_empty() {
            return;
        }
    }
}
