//! A bounded, on-demand reader for GitHub's public Trending page. No webview or polling.
use rune::Waker;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::{Instant, SystemTime, UNIX_EPOCH},
};
mod html;
pub const MAX_PROJECTS: usize = 30;
const MAX_PAGE: usize = 2 * 1024 * 1024;
const MAX_CACHE: u64 = 128 * 1024;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Period {
    Daily,
    #[default]
    Weekly,
    Monthly,
}
impl Period {
    pub fn key(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Daily => "Today",
            Self::Weekly => "Week",
            Self::Monthly => "Month",
        }
    }
    pub fn source(self) -> String {
        format!("https://github.com/trending?since={}", self.key())
    }
    pub fn unit(self) -> &'static str {
        match self {
            Self::Daily => "today",
            Self::Weekly => "this week",
            Self::Monthly => "this month",
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Daily => 0,
            Self::Weekly => 1,
            Self::Monthly => 2,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub repo: String,
    pub description: String,
    pub language: String,
    pub stars: Option<u64>,
    pub gained: Option<u64>,
}
impl Project {
    pub fn url(&self) -> String {
        format!("https://github.com/{}", self.repo)
    }
    fn valid(&self) -> bool {
        valid_repo(&self.repo) && self.description.len() <= 2560 && self.language.len() <= 128
    }
}
fn valid_repo(repo: &str) -> bool {
    let parts: Vec<_> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|s| {
            !s.is_empty()
                && s.len() <= 100
                && *s != "."
                && *s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        })
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub period: Period,
    pub fetched: u64,
    pub projects: Vec<Project>,
}
impl Snapshot {
    fn valid(&self) -> bool {
        self.fetched <= now().saturating_add(60)
            && !self.projects.is_empty()
            && self.projects.len() <= MAX_PROJECTS
            && self.projects.iter().all(Project::valid)
    }
    fn fresh(&self) -> bool {
        self.valid() && now().saturating_sub(self.fetched) < 3600
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn cache_path(period: Period) -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
            .join("DriverDoc")
            .join(format!("discover-{}.json", period.key())),
    )
}
fn read_cache(path: &std::path::Path, period: Period) -> Option<Snapshot> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_CACHE + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_CACHE {
        return None;
    }
    let snapshot: Snapshot = serde_json::from_slice(&bytes).ok()?;
    (snapshot.period == period && snapshot.valid()).then_some(snapshot)
}
struct Update {
    snapshot: Option<Snapshot>,
    error: Option<String>,
    finished: bool,
}
pub struct Discover {
    pub period: Period,
    pub snapshot: Option<Snapshot>,
    pub loading: bool,
    pub notice: Option<String>,
    cache: [Option<Snapshot>; 3],
    receiver: Option<Receiver<Update>>,
    last_request: Option<Instant>,
}
impl Default for Discover {
    fn default() -> Self {
        Self {
            period: Period::default(),
            snapshot: None,
            loading: false,
            notice: None,
            cache: Default::default(),
            receiver: None,
            last_request: None,
        }
    }
}
impl Discover {
    pub fn open(&mut self, waker: Waker) {
        if !self.loading && self.snapshot.as_ref().is_none_or(|s| !s.fresh()) {
            self.load(self.period, false, waker);
        }
    }
    pub fn load(&mut self, period: Period, force: bool, waker: Waker) {
        if self.loading {
            return;
        }
        if force
            && self
                .last_request
                .is_some_and(|t| t.elapsed().as_secs() < 10)
        {
            self.notice =
                Some("Give GitHub a moment. Refresh is available after ten seconds.".into());
            return;
        }
        self.period = period;
        self.snapshot = self.cache[period.index()].clone();
        self.notice = None;
        if !force && self.snapshot.as_ref().is_some_and(Snapshot::fresh) {
            return;
        }
        self.loading = true;
        self.last_request = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(rx);
        std::thread::spawn(move || {
            let path = cache_path(period);
            if !force {
                if let Some(cached) = path.as_deref().and_then(|p| read_cache(p, period)) {
                    let fresh = cached.fresh();
                    let _ = tx.send(Update {
                        snapshot: Some(cached),
                        error: None,
                        finished: fresh,
                    });
                    waker();
                    if fresh {
                        return;
                    }
                }
            }
            let result = crate::downloads::fetch_text(&period.source(), MAX_PAGE)
                .and_then(|page| html::parse(&page, period))
                .map(|projects| Snapshot {
                    period,
                    fetched: now(),
                    projects,
                });
            let update = match result {
                Ok(snapshot) => {
                    let error = path.as_ref().and_then(|path| {
                        let save = (|| -> Result<(), String> {
                            std::fs::create_dir_all(path.parent().ok_or("Invalid cache path")?)
                                .map_err(|e| e.to_string())?;
                            let bytes = serde_json::to_vec(&snapshot).map_err(|e| e.to_string())?;
                            std::fs::write(path, bytes).map_err(|e| e.to_string())
                        })();
                        save.err()
                            .map(|_| "Results loaded; the disk cache could not be saved.".into())
                    });
                    Update {
                        snapshot: Some(snapshot),
                        error,
                        finished: true,
                    }
                }
                Err(error) => Update {
                    snapshot: None,
                    error: Some(error),
                    finished: true,
                },
            };
            let _ = tx.send(update);
            waker();
        });
    }
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        let mut finished = false;
        if let Some(rx) = &self.receiver {
            loop {
                match rx.try_recv() {
                    Ok(update) => {
                        if let Some(snapshot) = update.snapshot {
                            self.cache[snapshot.period.index()] = Some(snapshot.clone());
                            self.snapshot = Some(snapshot);
                        }
                        self.notice = update.error;
                        finished = update.finished;
                        changed = true;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        if self.loading && !finished {
                            self.notice = Some("The request stopped. Refresh to try again.".into());
                            changed = true;
                        }
                        finished = true;
                        break;
                    }
                }
            }
        }
        if finished {
            self.loading = false;
            self.receiver = None;
        }
        changed
    }
    pub fn freshness(&self) -> String {
        self.snapshot.as_ref().map_or_else(
            || "Public projects. A little signal, less noise.".into(),
            |s| {
                let minutes = now().saturating_sub(s.fetched) / 60;
                if minutes == 0 {
                    "Fetched just now · GitHub ranking".into()
                } else if minutes < 60 {
                    format!("Cached {minutes}m ago · GitHub ranking")
                } else {
                    format!("Cached {}h ago · GitHub ranking", minutes / 60)
                }
            },
        )
    }
}
#[cfg(test)]
mod tests;
