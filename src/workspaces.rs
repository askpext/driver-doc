//! Saved setups. No timers or resident workers; disk work runs only on request.
use rune::{TextEdit, Waker};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
};
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
#[cfg(test)]
mod tests;

pub const MAX_WORKSPACES: usize = 24;
pub const MAX_ITEMS: usize = 16;
const MAX_BYTES: usize = 1024 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    App,
    Folder,
    File,
    Link,
    Note,
}
impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Self::App => "App",
            Self::Folder => "Folder",
            Self::File => "File",
            Self::Link => "Link",
            Self::Note => "Note",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub kind: Kind,
    pub target: String,
    pub label: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub art: u8,
    pub items: Vec<Item>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    pub version: u8,
    pub revision: u64,
    pub workspaces: Vec<Workspace>,
}
impl Default for Library {
    fn default() -> Self {
        Self {
            version: 1,
            revision: 0,
            workspaces: vec![],
        }
    }
}
fn id() -> Result<String, String> {
    let mut bytes = [0; 12];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn bounded(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control)
}
pub fn validate_item(item: &Item) -> Result<(), String> {
    if !bounded(&item.target, 2048) || !bounded(&item.label, 400) {
        return Err("Choose a shorter, valid item name and target.".into());
    }
    match item.kind {
        Kind::Link => {
            let rest = item
                .target
                .strip_prefix("https://")
                .or_else(|| item.target.strip_prefix("http://"))
                .ok_or("Use an http:// or https:// link.")?;
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            if host.is_empty() || host.contains('@') || item.target.chars().any(char::is_whitespace)
            {
                return Err(
                    "Enter a web link with a host and no spaces or embedded credentials.".into(),
                );
            }
        }
        Kind::Note => {
            if !item.target.strip_prefix("n-").is_some_and(|s| {
                !s.is_empty() && s.len() <= 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
            }) {
                return Err("Choose a note from the library.".into());
            }
        }
        kind => {
            let path = Path::new(&item.target);
            if !path.is_absolute() {
                return Err("Choose an absolute local path.".into());
            }
            if kind == Kind::App
                && !path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("exe") || s.eq_ignore_ascii_case("lnk"))
            {
                return Err("Choose an .exe application or .lnk shortcut.".into());
            }
        }
    }
    Ok(())
}
fn validate(library: &Library) -> Result<(), String> {
    if library.version != 1 || library.workspaces.len() > MAX_WORKSPACES {
        return Err("Unsupported or oversized workspace library.".into());
    }
    let mut ids = std::collections::BTreeSet::new();
    for w in &library.workspaces {
        if !bounded(&w.name, 320) || w.name.chars().count() > 80 {
            return Err("Use a workspace name of 1–80 characters.".into());
        }
        if w.id.len() != 24
            || !w.id.bytes().all(|c| c.is_ascii_hexdigit())
            || !ids.insert(&w.id)
            || w.art > 2
            || w.items.len() > MAX_ITEMS
        {
            return Err("Invalid workspace data; the saved file was preserved.".into());
        }
        for kind in [Kind::Folder, Kind::Note] {
            if w.items.iter().filter(|i| i.kind == kind).count() > 1 {
                return Err("A workspace has one project folder and one focus note.".into());
            }
        }
        for item in &w.items {
            validate_item(item)?;
        }
    }
    Ok(())
}
fn load(path: &Path) -> Result<Library, String> {
    let mut bytes = vec![];
    match File::open(path) {
        Ok(f) => {
            f.take((MAX_BYTES + 1) as u64)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Library::default()),
        Err(e) => return Err(e.to_string()),
    }
    if bytes.len() > MAX_BYTES {
        return Err("Workspace file exceeds its size limit.".into());
    }
    let library: Library = serde_json::from_slice(&bytes).map_err(|_| {
        "Could not read workspaces.json. The original file has been preserved.".to_string()
    })?;
    validate(&library)?;
    Ok(library)
}
fn save(path: &Path, mut library: Library) -> Result<Library, String> {
    validate(&library)?;
    let parent = path.parent().ok_or("Invalid workspace location.")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let _lock = options
        .open(path.with_extension("lock"))
        .map_err(|_| "Workspaces are being saved in another Nook window. Try again.".to_string())?;
    if load(path)?.revision != library.revision {
        return Err("Workspaces changed in another window. Reload before editing again.".into());
    }
    library.revision = library
        .revision
        .checked_add(1)
        .ok_or("Workspace revision limit reached.")?;
    let bytes = serde_json::to_vec_pretty(&library).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err("Workspace library exceeds its size limit.".into());
    }
    let temporary = parent.join(format!(".workspaces-{}.tmp", id()?));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| e.to_string())?;
        file.write_all(&bytes)
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())?;
        drop(file);
        std::fs::rename(&temporary, path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result?;
    Ok(library)
}
pub struct Plan {
    pub items: Vec<Item>,
    pub skipped: Vec<String>,
}
fn prepare(items: Vec<Item>) -> Plan {
    let mut plan = Plan {
        items: vec![],
        skipped: vec![],
    };
    for item in items {
        let valid = validate_item(&item).and_then(|_| match item.kind {
            Kind::App | Kind::File | Kind::Folder => {
                let meta = std::fs::metadata(&item.target)
                    .map_err(|_| "Missing or inaccessible".to_string())?;
                if (item.kind == Kind::Folder && meta.is_dir())
                    || (item.kind != Kind::Folder && meta.is_file())
                {
                    Ok(())
                } else {
                    Err("Wrong item type".into())
                }
            }
            _ => Ok(()),
        });
        match valid {
            Ok(()) => plan.items.push(item),
            Err(e) => plan.skipped.push(format!("{}: {e}", item.label)),
        }
    }
    plan
}
pub struct Draft {
    pub id: String,
    pub name: TextEdit,
    pub art: u8,
    pub items: Vec<Item>,
    pub link: TextEdit,
    pub note_query: TextEdit,
    pub picking_note: bool,
}
enum Event {
    Loaded(Result<Library, String>),
    Saved(Result<Library, String>),
    Prepared(String, Plan),
    Picked(String, Kind, Result<Option<PathBuf>, String>),
}
#[derive(Default)]
pub struct Workspaces {
    pub library: Library,
    pub loaded: bool,
    pub selected: Option<String>,
    pub draft: Option<Draft>,
    pub confirm_remove: bool,
    pub notice: Option<String>,
    pub busy: bool,
    receiver: Option<Receiver<Event>>,
    pending_launch: Option<String>,
    pub pending_note: Option<String>,
}
impl Workspaces {
    fn path() -> Result<PathBuf, String> {
        std::env::var_os("LOCALAPPDATA")
            .map(|p| PathBuf::from(p).join("DriverDoc").join("workspaces.json"))
            .ok_or("Local app data is unavailable.".into())
    }
    fn work(&mut self, waker: Waker, f: impl FnOnce() -> Event + Send + 'static) {
        if self.busy {
            return;
        }
        let (send, receive) = mpsc::channel();
        self.receiver = Some(receive);
        self.busy = true;
        if let Err(e) = std::thread::Builder::new()
            .name("nook-workspaces".into())
            .spawn(move || {
                let _ = send.send(f());
                waker();
            })
        {
            self.busy = false;
            self.receiver = None;
            self.notice = Some(e.to_string());
        }
    }
    pub fn initialize(&mut self, waker: Waker) {
        if self.loaded || self.busy {
            return;
        }
        self.notice = None;
        self.work(waker, || Event::Loaded(Self::path().and_then(|p| load(&p))));
    }
    pub fn current(&self) -> Option<&Workspace> {
        self.selected
            .as_ref()
            .and_then(|id| self.library.workspaces.iter().find(|w| &w.id == id))
    }
    pub fn edit(&mut self, new: bool, art: u8) {
        if self.busy || !self.loaded {
            return;
        }
        let workspace = if new {
            if self.library.workspaces.len() >= MAX_WORKSPACES {
                self.notice = Some("You can save up to 24 workspaces.".into());
                return;
            }
            match id() {
                Ok(id) => Workspace {
                    id,
                    name: String::new(),
                    art,
                    items: vec![],
                },
                Err(e) => {
                    self.notice = Some(e);
                    return;
                }
            }
        } else {
            let Some(w) = self.current().cloned() else {
                return;
            };
            w
        };
        self.draft = Some(Draft {
            id: workspace.id,
            name: TextEdit::new(&workspace.name),
            art: workspace.art,
            items: workspace.items,
            link: TextEdit::new(""),
            note_query: TextEdit::new(""),
            picking_note: false,
        });
        self.confirm_remove = false;
        self.notice = None;
    }
    pub fn add(&mut self, item: Item) {
        let Some(d) = self.draft.as_mut() else {
            return;
        };
        if let Err(e) = validate_item(&item) {
            self.notice = Some(e);
            return;
        }
        if d.items.iter().any(|i| i == &item) {
            self.notice = None;
            return;
        }
        let replace = d
            .items
            .iter()
            .position(|i| i.kind == item.kind && matches!(i.kind, Kind::Folder | Kind::Note));
        if let Some(index) = replace {
            d.items[index] = item;
        } else if d.items.len() < MAX_ITEMS {
            d.items.push(item);
        } else {
            self.notice = Some("A workspace can contain up to 16 items.".into());
            return;
        }
        d.picking_note = false;
        self.notice = None;
    }
    pub fn add_path(&mut self, kind: Kind, path: PathBuf) {
        let label = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .chars()
            .take(100)
            .collect();
        match path.into_os_string().into_string() {
            Ok(target) => self.add(Item {
                kind,
                target,
                label,
            }),
            Err(_) => self.notice = Some("This path cannot be stored as text.".into()),
        }
    }
    pub fn pick(&mut self, kind: Kind, waker: Waker) {
        let Some(d) = &self.draft else {
            return;
        };
        let id = d.id.clone();
        self.work(waker, move || {
            #[cfg(windows)]
            let result = native::pick(kind);
            #[cfg(not(windows))]
            let result = Err("The native picker currently requires Windows.".into());
            Event::Picked(id, kind, result)
        });
    }
    pub fn save_draft(&mut self, waker: Waker) {
        let Some(d) = &self.draft else {
            return;
        };
        let workspace = Workspace {
            id: d.id.clone(),
            name: d.name.text.trim().into(),
            art: d.art,
            items: d.items.clone(),
        };
        let mut library = self.library.clone();
        if let Some(w) = library.workspaces.iter_mut().find(|w| w.id == workspace.id) {
            *w = workspace;
        } else {
            library.workspaces.push(workspace);
        }
        if let Err(e) = validate(&library) {
            self.notice = Some(e);
            return;
        }
        self.work(waker, move || {
            Event::Saved(Self::path().and_then(|p| save(&p, library)))
        });
    }
    pub fn remove(&mut self, waker: Waker) {
        if !self.confirm_remove {
            return;
        }
        let Some(id) = self.selected.clone() else {
            return;
        };
        let mut library = self.library.clone();
        library.workspaces.retain(|w| w.id != id);
        self.work(waker, move || {
            Event::Saved(Self::path().and_then(|p| save(&p, library)))
        });
    }
    pub fn launch(&mut self, id: &str, waker: Waker) {
        if self.busy {
            return;
        }
        let Some(w) = self.library.workspaces.iter().find(|w| w.id == id).cloned() else {
            return;
        };
        if w.items.is_empty() {
            self.notice = Some("Add an app, folder, file, link, or note first.".into());
            return;
        }
        self.pending_launch = Some(w.id.clone());
        self.notice = None;
        self.work(waker, move || Event::Prepared(w.id, prepare(w.items)));
    }
    pub fn leave(&mut self) {
        self.pending_launch = None;
        self.pending_note = None;
    }
    pub fn poll(&mut self) -> (bool, Option<Plan>) {
        let event = match self.receiver.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(e)) => e,
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.busy = false;
                self.receiver = None;
                self.pending_launch = None;
                self.notice = Some("The workspace worker stopped. Try again.".into());
                return (true, None);
            }
            _ => return (false, None),
        };
        self.receiver = None;
        self.busy = false;
        match event {
            Event::Loaded(result) => match result {
                Ok(l) => {
                    self.library = l;
                    self.loaded = true;
                    self.notice = None;
                }
                Err(e) => self.notice = Some(e),
            },
            Event::Saved(result) => match result {
                Ok(l) => {
                    self.selected = self
                        .draft
                        .as_ref()
                        .map(|d| d.id.clone())
                        .filter(|id| l.workspaces.iter().any(|w| &w.id == id));
                    self.library = l;
                    self.draft = None;
                    self.confirm_remove = false;
                    self.notice = Some("Saved locally.".into());
                }
                Err(e) => self.notice = Some(e),
            },
            Event::Prepared(id, plan) => {
                if self.pending_launch.take().as_ref() == Some(&id) {
                    return (true, Some(plan));
                }
            }
            Event::Picked(id, kind, result) => {
                if self.draft.as_ref().is_some_and(|d| d.id == id) {
                    match result {
                        Ok(Some(path)) => self.add_path(kind, path),
                        Ok(None) => {}
                        Err(e) => self.notice = Some(e),
                    }
                }
            }
        }
        (true, None)
    }
}
