//! Installed software inventory and explicitly confirmed uninstall jobs.
use rune::{Pixels, TextEdit, Waker};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
};
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
#[cfg(windows)]
pub(crate) fn extract_audio_icon(path: &str) -> Option<Vec<u8>> {
    native::extract_audio_icon(path)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Desktop,
    Store,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Desktop => "Desktop",
            Self::Store => "Windows app",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registration {
    pub machine: bool,
    pub view: u32,
    pub key: String,
    pub command: String,
    pub msi: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Desktop(Registration),
    Package(String),
}
#[derive(Clone, Debug)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub kind: Kind,
    pub size: Option<u64>,
    pub installed: String,
    pub location: Option<PathBuf>,
    pub icon: String,
    pub target: Option<Target>,
    pub blocked: Option<String>,
    pub search: String,
}
impl InstalledApp {
    pub fn removable(&self) -> bool {
        self.target.is_some() && self.blocked.is_none()
    }
}
#[derive(Default)]
pub struct Snapshot {
    pub apps: Vec<InstalledApp>,
    pub icons: Vec<(String, Vec<u8>)>,
    pub warnings: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Desktop,
    Store,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Size,
}
struct Cache {
    query: String,
    filter: Filter,
    sort: Sort,
    indices: Rc<Vec<usize>>,
}
enum Event {
    Loaded(Result<Snapshot, String>),
    Uninstalled(InstalledApp, Result<String, String>),
}
pub struct AppState {
    pub apps: Arc<Vec<InstalledApp>>,
    pub icons: HashMap<String, Pixels>,
    pub loaded: bool,
    pub loading: bool,
    pub query: TextEdit,
    pub filter: Filter,
    pub sort: Sort,
    pub selected: Option<String>,
    pub pending: Option<String>,
    pub uninstalling: Option<String>,
    pub notice: Option<String>,
    pub warnings: Vec<String>,
    receiver: Option<Receiver<Event>>,
    cache: RefCell<Option<Cache>>,
    after_uninstall: Option<(String, String)>,
}
impl Default for AppState {
    fn default() -> Self {
        Self {
            apps: Arc::new(Vec::new()),
            icons: HashMap::new(),
            loaded: false,
            loading: false,
            query: TextEdit::new(""),
            filter: Filter::All,
            sort: Sort::Name,
            selected: None,
            pending: None,
            uninstalling: None,
            notice: None,
            warnings: Vec::new(),
            receiver: None,
            cache: RefCell::new(None),
            after_uninstall: None,
        }
    }
}
impl AppState {
    pub fn busy(&self) -> bool {
        self.loading || self.uninstalling.is_some()
    }
    pub fn load(&mut self, waker: Waker) {
        if self.busy() {
            return;
        }
        self.loading = true;
        self.pending = None;
        self.notice = None;
        let (tx, rx) = mpsc::sync_channel(1);
        self.receiver = Some(rx);
        std::thread::spawn(move || {
            #[cfg(windows)]
            let result = native::inventory();
            #[cfg(not(windows))]
            let result = Err("Installed apps are supported on Windows only.".into());
            let _ = tx.send(Event::Loaded(result));
            waker();
        });
    }
    pub fn visible(&self) -> Rc<Vec<usize>> {
        let query = self.query.text.trim().to_lowercase();
        if let Some(cache) = self.cache.borrow().as_ref() {
            if cache.query == query && cache.filter == self.filter && cache.sort == self.sort {
                return cache.indices.clone();
            }
        }
        let mut indices = self
            .apps
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                a.search.contains(&query)
                    && match self.filter {
                        Filter::All => true,
                        Filter::Desktop => a.kind == Kind::Desktop,
                        Filter::Store => a.kind == Kind::Store,
                    }
            })
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        indices.sort_unstable_by(|&a, &b| {
            let (a, b) = (&self.apps[a], &self.apps[b]);
            (if self.sort == Sort::Size {
                b.size.cmp(&a.size)
            } else {
                std::cmp::Ordering::Equal
            })
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
        });
        let indices = Rc::new(indices);
        *self.cache.borrow_mut() = Some(Cache {
            query,
            filter: self.filter,
            sort: self.sort,
            indices: indices.clone(),
        });
        indices
    }
    pub fn find(&self, id: &str) -> Option<&InstalledApp> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn select(&mut self, id: String) {
        if !self.busy() {
            self.pending = None;
            self.selected = Some(id);
        }
    }
    pub fn selected_app(&self) -> Option<&InstalledApp> {
        self.find(self.selected.as_deref()?)
    }
    pub fn ask_uninstall(&mut self, id: String) {
        if self.busy() {
            return;
        }
        if self.find(&id).is_some_and(InstalledApp::removable) {
            self.selected = Some(id.clone());
            self.pending = Some(id);
            self.notice = None;
        }
    }
    pub fn confirm(&mut self, waker: Waker) {
        if self.busy() {
            return;
        }
        let Some(id) = self.pending.take() else {
            return;
        };
        let Some(app) = self.find(&id).filter(|a| a.removable()).cloned() else {
            return;
        };
        self.uninstalling = Some(id);
        self.notice = None;
        let (tx, rx) = mpsc::sync_channel(1);
        self.receiver = Some(rx);
        std::thread::spawn(move || {
            #[cfg(windows)]
            let result = native::uninstall(&app);
            #[cfg(not(windows))]
            let result = Err("Uninstalling is supported on Windows only.".into());
            let _ = tx.send(Event::Uninstalled(app, result));
            waker();
        });
    }
    pub fn poll(&mut self, waker: Option<Waker>) -> bool {
        let event = match self.receiver.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(event)) => event,
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.receiver = None;
                self.loading = false;
                self.uninstalling = None;
                self.notice = Some(
                    "The apps worker stopped. Refresh to check the current registrations.".into(),
                );
                return true;
            }
            _ => return false,
        };
        self.receiver = None;
        match event {
            Event::Loaded(result) => {
                self.loading = false;
                self.loaded = true;
                match result {
                    Ok(snapshot) => {
                        self.icons.clear();
                        for (id, rgba) in snapshot.icons {
                            if rgba.len() == 48 * 48 * 4 {
                                let p = Pixels::new();
                                p.set(48, 48, rgba);
                                self.icons.insert(id, p);
                            }
                        }
                        self.apps = Arc::new(snapshot.apps);
                        self.warnings = snapshot.warnings;
                        *self.cache.borrow_mut() = None;
                        if let Some((id, message)) = self.after_uninstall.take() {
                            self.notice = Some(if self.find(&id).is_none() {
                                format!("{message} The app is no longer listed.")
                            } else {
                                format!(
                                    "{message} Still registered; finish any open uninstaller, then refresh."
                                )
                            });
                        }
                        if self
                            .selected
                            .as_ref()
                            .is_some_and(|id| self.find(id).is_none())
                        {
                            self.selected = None;
                        }
                    }
                    Err(e) => self.notice = Some(e),
                }
            }
            Event::Uninstalled(app, result) => {
                self.uninstalling = None;
                match result {
                    Ok(message) => {
                        self.after_uninstall = Some((app.id, message));
                        if let Some(waker) = waker {
                            self.load(waker);
                        }
                    }
                    Err(e) => self.notice = Some(format!("Could not uninstall {}: {e}", app.name)),
                }
            }
        }
        true
    }
}
