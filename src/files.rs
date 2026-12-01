//! A lazy, single-directory browser. Filesystem work never runs in a UI handler.
use rune::{TextEdit, Waker};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::SystemTime,
};
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;

const MAX_ENTRIES: usize = 50_000;
const MAX_NAME_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
    pub drive: bool,
}
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub directory: bool,
    pub link: bool,
    pub hidden: bool,
    pub bytes: u64,
    pub modified: Option<SystemTime>,
    pub readonly: bool,
    pub(crate) search: String,
}
impl Entry {
    pub fn kind(&self) -> String {
        if self.link {
            "Link / junction".into()
        } else if self.directory {
            "Folder".into()
        } else {
            Path::new(&self.name)
                .extension()
                .map(|x| format!("{} file", x.to_string_lossy().to_uppercase()))
                .unwrap_or_else(|| "File".into())
        }
    }
}
#[derive(Debug)]
pub struct Listing {
    pub path: PathBuf,
    pub entries: Vec<Entry>,
    pub unreadable: usize,
    pub limited: bool,
}

fn list(path: &Path, cancel: &AtomicBool) -> Result<Listing, String> {
    list_with_limits(path, cancel, MAX_ENTRIES, MAX_NAME_BYTES)
}
fn list_with_limits(
    path: &Path,
    cancel: &AtomicBool,
    max_entries: usize,
    max_names: usize,
) -> Result<Listing, String> {
    if !path.is_absolute() {
        return Err("Enter an absolute folder path, such as C:\\Users.".into());
    }
    let path = std::fs::canonicalize(path).map_err(|e| format!("Could not open folder: {e}"))?;
    let directory = std::fs::read_dir(&path).map_err(|e| format!("Could not read folder: {e}"))?;
    let mut listing = Listing {
        path,
        entries: Vec::new(),
        unreadable: 0,
        limited: false,
    };
    let mut name_bytes = 0;
    for item in directory {
        if cancel.load(Ordering::Relaxed) {
            return Err("Navigation cancelled.".into());
        }
        let item = match item {
            Ok(item) => item,
            Err(_) => {
                listing.unreadable += 1;
                continue;
            }
        };
        // Never use a lossy display name as a filesystem operation's target.
        let name = match item.file_name().into_string() {
            Ok(name) => name,
            Err(_) => {
                listing.unreadable += 1;
                continue;
            }
        };
        if listing.entries.len() >= max_entries || name_bytes + name.len() > max_names {
            listing.limited = true;
            break;
        }
        // DirEntry metadata does not follow links; on Windows it uses enumeration metadata.
        let meta = match item.metadata() {
            Ok(meta) => meta,
            Err(_) => {
                listing.unreadable += 1;
                continue;
            }
        };
        #[cfg(windows)]
        let (hidden, link, directory) = {
            use std::os::windows::fs::MetadataExt;
            let flags = meta.file_attributes();
            (
                flags & (0x2 | 0x4) != 0,
                flags & 0x400 != 0,
                flags & 0x10 != 0,
            )
        };
        #[cfg(not(windows))]
        let (hidden, link, directory) = (name.starts_with('.'), meta.is_symlink(), meta.is_dir());
        name_bytes += name.len();
        listing.entries.push(Entry {
            search: name.to_lowercase(),
            name,
            directory,
            link,
            hidden,
            bytes: meta.len(),
            modified: meta.modified().ok(),
            readonly: meta.permissions().readonly(),
        });
    }
    Ok(listing)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Modified,
    Size,
    Kind,
}
impl Sort {
    pub fn title(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Modified => "Recent",
            Self::Size => "Size",
            Self::Kind => "Type",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Name => Self::Modified,
            Self::Modified => Self::Size,
            Self::Size => Self::Kind,
            Self::Kind => Self::Name,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Navigation {
    Push,
    History(usize),
    Refresh,
}
struct Request {
    path: PathBuf,
    mode: Navigation,
}
enum Event {
    Places(Vec<Place>),
    Listed(Request, Result<Listing, String>),
    Edited(PathBuf, Result<(), String>),
}
#[derive(Clone, Debug)]
pub enum Edit {
    NewFolder,
    Rename(usize),
}
struct Cache {
    query: String,
    hidden: bool,
    sort: Sort,
    reverse: bool,
    indices: Rc<Vec<usize>>,
}

pub struct FileState {
    pub preview: crate::preview::Preview,
    pub operations: crate::file_ops::Operations,
    pub places: Vec<Place>,
    pub initialized: bool,
    pub listing: Option<Arc<Listing>>,
    pub query: TextEdit,
    pub address: TextEdit,
    pub name: TextEdit,
    pub edit: Option<Edit>,
    pub selected: Option<usize>,
    pub show_hidden: bool,
    pub sort: Sort,
    pub reverse: bool,
    pub loading: bool,
    pub editing: bool,
    pub notice: Option<String>,
    pub history: Vec<Option<PathBuf>>,
    pub cursor: usize,
    receiver: Option<Receiver<Event>>,
    cancel: Arc<AtomicBool>,
    pending: Option<Request>,
    cache: RefCell<Option<Cache>>,
}
impl Default for FileState {
    fn default() -> Self {
        Self {
            preview: Default::default(),
            operations: crate::file_ops::Operations::default(),
            places: Vec::new(),
            initialized: false,
            listing: None,
            query: TextEdit::new(""),
            address: TextEdit::new(""),
            name: TextEdit::new(""),
            edit: None,
            selected: None,
            show_hidden: false,
            sort: Sort::Name,
            reverse: false,
            loading: false,
            editing: false,
            notice: None,
            history: vec![None],
            cursor: 0,
            receiver: None,
            cancel: Arc::new(AtomicBool::new(false)),
            pending: None,
            cache: RefCell::new(None),
        }
    }
}
impl Drop for FileState {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
impl FileState {
    pub fn initialize(&mut self, waker: Waker) {
        if self.initialized || self.loading {
            return;
        }
        self.initialized = true;
        self.loading = true;
        let (tx, rx) = mpsc::sync_channel(1);
        self.receiver = Some(rx);
        std::thread::spawn(move || {
            #[cfg(windows)]
            let places = native::places();
            #[cfg(not(windows))]
            let places = Vec::new();
            let _ = tx.send(Event::Places(places));
            waker();
        });
    }
    pub fn navigate(&mut self, path: PathBuf, waker: Waker) {
        self.request(
            Request {
                path,
                mode: Navigation::Push,
            },
            waker,
        );
    }
    fn request(&mut self, request: Request, waker: Waker) {
        if self.editing {
            return;
        }
        self.preview.close();
        self.edit = None;
        self.notice = None;
        if self.loading {
            self.cancel.store(true, Ordering::Relaxed);
            self.pending = Some(request);
            return;
        }
        self.loading = true;
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.receiver = Some(rx);
        std::thread::spawn(move || {
            let result = list(&request.path, &cancel);
            let _ = tx.send(Event::Listed(request, result));
            waker();
        });
    }
    pub fn refresh(&mut self, waker: Waker) {
        if let Some(listing) = &self.listing {
            self.request(
                Request {
                    path: listing.path.clone(),
                    mode: Navigation::Refresh,
                },
                waker,
            );
        }
    }
    fn clear_view(&mut self) {
        self.preview.close();
        self.query = TextEdit::new("");
        self.selected = None;
        self.edit = None;
        *self.cache.borrow_mut() = None;
    }
    fn record(&mut self, location: Option<PathBuf>, mode: Navigation) {
        match mode {
            Navigation::Push => {
                if self.history[self.cursor] == location {
                    return;
                }
                self.history.truncate(self.cursor + 1);
                self.history.push(location);
                if self.history.len() > 64 {
                    self.history.remove(0);
                }
                self.cursor = self.history.len() - 1;
            }
            Navigation::History(cursor) => self.cursor = cursor,
            Navigation::Refresh => {}
        }
    }
    pub fn home(&mut self) {
        if self.editing {
            return;
        }
        self.preview.close();
        self.cancel.store(true, Ordering::Relaxed);
        self.pending = None;
        self.listing = None;
        self.address = TextEdit::new("");
        self.clear_view();
        self.record(None, Navigation::Push);
        self.notice = None;
    }
    pub fn travel(&mut self, forward: bool, waker: Waker) {
        if self.editing {
            return;
        }
        let cursor = if forward {
            self.cursor
                .checked_add(1)
                .filter(|&i| i < self.history.len())
        } else {
            self.cursor.checked_sub(1)
        };
        if let Some(cursor) = cursor {
            if let Some(path) = self.history[cursor].clone() {
                self.request(
                    Request {
                        path,
                        mode: Navigation::History(cursor),
                    },
                    waker,
                );
            } else {
                self.cancel.store(true, Ordering::Relaxed);
                self.pending = None;
                self.listing = None;
                self.address = TextEdit::new("");
                self.clear_view();
                self.cursor = cursor;
                self.notice = None;
            }
        }
    }
    pub fn up(&mut self, waker: Waker) {
        if let Some(path) = self
            .listing
            .as_ref()
            .and_then(|l| l.path.parent())
            .map(Path::to_path_buf)
        {
            self.navigate(path, waker);
        } else {
            self.home();
        }
    }
    pub fn selected_entry(&self) -> Option<&Entry> {
        let entry = self.listing.as_ref()?.entries.get(self.selected?)?;
        ((self.show_hidden || !entry.hidden)
            && entry
                .search
                .contains(&self.query.text.trim().to_lowercase()))
        .then_some(entry)
    }
    pub fn selected_path(&self) -> Option<PathBuf> {
        Some(
            self.listing
                .as_ref()?
                .path
                .join(&self.selected_entry()?.name),
        )
    }
    pub fn visible(&self) -> Rc<Vec<usize>> {
        let query = self.query.text.trim().to_lowercase();
        if let Some(cache) = self.cache.borrow().as_ref() {
            if cache.query == query
                && cache.hidden == self.show_hidden
                && cache.sort == self.sort
                && cache.reverse == self.reverse
            {
                return cache.indices.clone();
            }
        }
        let mut indices = Vec::new();
        if let Some(listing) = &self.listing {
            indices.extend(
                listing
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| (self.show_hidden || !e.hidden) && e.search.contains(&query))
                    .map(|(i, _)| i),
            );
            indices.sort_unstable_by(|&a, &b| {
                let (a, b) = (&listing.entries[a], &listing.entries[b]);
                b.directory.cmp(&a.directory).then_with(|| {
                    let order = match self.sort {
                        Sort::Name => a.search.cmp(&b.search),
                        Sort::Modified => b.modified.cmp(&a.modified),
                        Sort::Size => b.bytes.cmp(&a.bytes),
                        Sort::Kind => Path::new(&a.search)
                            .extension()
                            .cmp(&Path::new(&b.search).extension()),
                    };
                    let order = order.then_with(|| a.name.cmp(&b.name));
                    if self.reverse { order.reverse() } else { order }
                })
            });
        }
        let indices = Rc::new(indices);
        *self.cache.borrow_mut() = Some(Cache {
            query,
            hidden: self.show_hidden,
            sort: self.sort,
            reverse: self.reverse,
            indices: indices.clone(),
        });
        indices
    }
    pub fn begin_edit(&mut self, edit: Edit) {
        if self.loading
            || self.editing
            || self.listing.is_none()
            || self.operations.busy()
            || self.operations.pending.is_some()
        {
            return;
        }
        let value = match edit {
            Edit::NewFolder => "New folder".into(),
            Edit::Rename(i) => match self.listing.as_ref().unwrap().entries.get(i) {
                Some(e) => e.name.clone(),
                None => return,
            },
        };
        self.name = TextEdit::new(value);
        self.edit = Some(edit);
        self.notice = None;
    }
    pub fn commit_edit(&mut self, waker: Waker) {
        if self.loading
            || self.editing
            || self.operations.busy()
            || self.operations.pending.is_some()
        {
            return;
        }
        let Some(edit) = self.edit.clone() else {
            return;
        };
        if let Err(e) = valid_name(&self.name.text) {
            self.notice = Some(e);
            return;
        }
        let Some(listing) = &self.listing else {
            return;
        };
        let root = listing.path.clone();
        let target = root.join(&self.name.text);
        let source = match edit {
            Edit::NewFolder => None,
            Edit::Rename(i) => listing.entries.get(i).map(|e| root.join(&e.name)),
        };
        if matches!(edit, Edit::Rename(_)) && source.is_none() {
            return;
        }
        self.editing = true;
        self.notice = None;
        let (tx, rx) = mpsc::sync_channel(1);
        self.receiver = Some(rx);
        std::thread::spawn(move || {
            let result = if let Some(source) = source {
                rename(&source, &target)
            } else {
                std::fs::create_dir(&target).map_err(|e| format!("Could not create folder: {e}"))
            };
            let _ = tx.send(Event::Edited(root, result));
            waker();
        });
    }
    pub fn poll(&mut self, waker: Option<Waker>) -> bool {
        let operations_changed =
            self.operations.poll(waker.clone()) | self.preview.poll(waker.clone());
        self.refresh_after_operation(waker.clone());
        let event = match self.receiver.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(event)) => event,
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.receiver = None;
                self.loading = false;
                self.editing = false;
                self.notice = Some("The file worker stopped. Try again.".into());
                return true;
            }
            _ => return operations_changed,
        };
        self.receiver = None;
        self.loading = false;
        match event {
            Event::Places(places) => self.places = places,
            Event::Listed(request, result) => {
                if !self.cancel.load(Ordering::Relaxed) {
                    match result {
                        Ok(listing) => {
                            self.address =
                                TextEdit::new(crate::storage::display_path(&listing.path));
                            self.record(Some(listing.path.clone()), request.mode);
                            self.listing = Some(Arc::new(listing));
                            self.clear_view();
                        }
                        Err(e) => self.notice = Some(e),
                    }
                }
            }
            Event::Edited(root, result) => {
                self.editing = false;
                match result {
                    Ok(()) => {
                        self.edit = None;
                        if let Some(waker) = waker.clone() {
                            self.request(
                                Request {
                                    path: root,
                                    mode: Navigation::Refresh,
                                },
                                waker,
                            );
                        }
                    }
                    Err(e) => self.notice = Some(e),
                }
            }
        }
        if let (Some(request), Some(waker)) = (self.pending.take(), waker.clone()) {
            self.request(request, waker);
        }
        self.refresh_after_operation(waker);
        true
    }
    fn refresh_after_operation(&mut self, waker: Option<Waker>) {
        if self.operations.refresh && !self.loading && !self.editing && self.preview.path.is_none()
        {
            if let Some(waker) = waker {
                self.operations.refresh = false;
                self.refresh(waker);
            }
        }
    }
}
pub(crate) fn valid_name(name: &str) -> Result<(), String> {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_uppercase();
    if name.is_empty()
        || name.encode_utf16().count() > 255
        || name == "."
        || name == ".."
        || name.ends_with([' ', '.'])
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix).is_some_and(|n| {
                matches!(
                    n,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        })
    {
        Err("Choose a valid Windows name without reserved characters, device names, or a trailing dot/space.".into())
    } else {
        Ok(())
    }
}
fn rename(source: &Path, target: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        native::rename(source, target)
    }
    #[cfg(not(windows))]
    {
        let _ = (source, target);
        Err("Renaming is supported on Windows only.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "driver-doc-files-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn deliver(state: &mut FileState, event: Event) {
        let (tx, rx) = mpsc::sync_channel(1);
        tx.send(event).unwrap();
        state.receiver = Some(rx);
        state.poll(None);
    }
    #[test]
    fn listing_is_shallow_bounded_and_cancellable_without_reading_contents() {
        let root = Fixture::new();
        std::fs::create_dir(root.0.join("Folder")).unwrap();
        std::fs::write(root.0.join("Folder/nested.txt"), b"nested").unwrap();
        std::fs::write(root.0.join("note.txt"), b"original").unwrap();
        let listing = list(&root.0, &AtomicBool::new(false)).unwrap();
        assert_eq!(listing.entries.len(), 2);
        assert!(
            listing
                .entries
                .iter()
                .any(|e| e.name == "Folder" && e.directory)
        );
        assert_eq!(
            listing
                .entries
                .iter()
                .find(|e| e.name == "note.txt")
                .unwrap()
                .bytes,
            8
        );
        assert!(
            list_with_limits(&root.0, &AtomicBool::new(false), 1, 1024)
                .unwrap()
                .limited
        );
        assert!(
            list_with_limits(&root.0, &AtomicBool::new(false), 10, 1)
                .unwrap()
                .limited
        );
        assert!(list(&root.0, &AtomicBool::new(true)).is_err());
        assert!(list(&root.0.join("missing"), &AtomicBool::new(false)).is_err());
        assert_eq!(std::fs::read(root.0.join("note.txt")).unwrap(), b"original");
    }
    #[test]
    fn history_commits_only_success_and_home_keeps_forward_navigation() {
        let root = Fixture::new();
        let path = std::fs::canonicalize(&root.0).unwrap();
        let mut state = FileState::default();
        deliver(
            &mut state,
            Event::Listed(
                Request {
                    path: path.clone(),
                    mode: Navigation::Push,
                },
                list(&path, &AtomicBool::new(false)),
            ),
        );
        assert_eq!(state.cursor, 1);
        deliver(
            &mut state,
            Event::Listed(
                Request {
                    path: path.join("missing"),
                    mode: Navigation::Push,
                },
                Err("Missing".into()),
            ),
        );
        assert_eq!(state.cursor, 1);
        assert_eq!(state.history.len(), 2);
        state.travel(false, Arc::new(|| {}));
        assert_eq!(state.cursor, 0);
        assert!(state.listing.is_none());
        assert_eq!(state.history.len(), 2);
        state.travel(true, Arc::new(|| {}));
        for _ in 0..200 {
            if state.poll(None) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(state.cursor, 1);
        assert!(state.listing.is_some());
        for i in 0..100 {
            state.record(Some(path.join(i.to_string())), Navigation::Push);
        }
        assert_eq!(state.history.len(), 64);
        assert_eq!(state.cursor, 63);
    }
    #[test]
    fn filter_and_sort_cache_preserves_folders_first_and_hides_stale_selection() {
        let mut state = FileState::default();
        let entries = [
            ("Z folder", true, false, 0),
            ("small.txt", false, false, 2),
            ("LARGE.txt", false, false, 99),
            ("secret", false, true, 100),
        ]
        .into_iter()
        .map(|(name, directory, hidden, bytes)| Entry {
            name: name.into(),
            search: name.to_lowercase(),
            directory,
            hidden,
            bytes,
            link: false,
            modified: None,
            readonly: false,
        })
        .collect();
        state.listing = Some(Arc::new(Listing {
            path: "C:\\".into(),
            entries,
            unreadable: 0,
            limited: false,
        }));
        assert_eq!(&*state.visible(), &[0, 2, 1]);
        assert!(Rc::ptr_eq(&state.visible(), &state.visible()));
        state.sort = Sort::Size;
        assert_eq!(&*state.visible(), &[0, 2, 1]);
        state.reverse = true;
        assert_eq!(&*state.visible(), &[0, 1, 2]);
        state.selected = Some(2);
        state.query = TextEdit::new("small");
        assert_eq!(&*state.visible(), &[1]);
        assert!(state.selected_entry().is_none());
        state.query = TextEdit::new("SeCrEt");
        state.show_hidden = true;
        assert_eq!(&*state.visible(), &[3]);
    }
    #[test]
    fn cancelled_navigation_cannot_replace_home_or_a_newer_request() {
        let root = Fixture::new();
        let mut state = FileState::default();
        state.cancel.store(true, Ordering::Relaxed);
        deliver(
            &mut state,
            Event::Listed(
                Request {
                    path: root.0.clone(),
                    mode: Navigation::Push,
                },
                list(&root.0, &AtomicBool::new(false)),
            ),
        );
        assert!(state.listing.is_none());
        assert_eq!(state.cursor, 0);
    }
    #[test]
    fn windows_names_reject_traversal_streams_and_reserved_devices() {
        for name in [
            "",
            ".",
            "..",
            "../escape",
            "a\\b",
            "x:y",
            "NUL.txt",
            "CON .txt",
            "COM1",
            "LPT².txt",
            "file.",
            "file ",
            "a\0b",
        ] {
            assert!(valid_name(name).is_err(), "{name:?}");
        }
        for name in ["Project notes", "你好.txt", "report.v2.pdf", "COM10.txt"] {
            assert!(valid_name(name).is_ok(), "{name:?}");
        }
    }
    fn finish(state: &mut FileState) {
        for _ in 0..400 {
            state.poll(Some(Arc::new(|| {})));
            if !state.loading && !state.editing {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("file worker did not finish");
    }
    #[test]
    fn rapid_navigation_coalesces_and_create_refreshes_the_same_folder() {
        let root = Fixture::new();
        std::fs::create_dir(root.0.join("A")).unwrap();
        std::fs::create_dir(root.0.join("B")).unwrap();
        let mut state = FileState::default();
        state.navigate(root.0.join("A"), Arc::new(|| {}));
        state.navigate(root.0.join("B"), Arc::new(|| {}));
        finish(&mut state);
        assert_eq!(
            state.listing.as_ref().unwrap().path,
            std::fs::canonicalize(root.0.join("B")).unwrap()
        );
        assert_eq!(state.history.len(), 2);
        state.begin_edit(Edit::NewFolder);
        state.name = TextEdit::new("Created");
        state.commit_edit(Arc::new(|| {}));
        finish(&mut state);
        assert!(root.0.join("B/Created").is_dir());
        assert!(
            state
                .listing
                .as_ref()
                .unwrap()
                .entries
                .iter()
                .any(|e| e.name == "Created")
        );
        assert_eq!(state.history.len(), 2);
        #[cfg(windows)]
        {
            let index = state
                .listing
                .as_ref()
                .unwrap()
                .entries
                .iter()
                .position(|e| e.name == "Created")
                .unwrap();
            state.begin_edit(Edit::Rename(index));
            state.name = TextEdit::new("Renamed");
            state.commit_edit(Arc::new(|| {}));
            finish(&mut state);
            assert!(root.0.join("B/Renamed").is_dir());
            assert!(!root.0.join("B/Created").exists());
        }
    }
    #[cfg(windows)]
    #[test]
    fn rename_never_overwrites_a_collision_and_folder_create_is_exclusive() {
        let root = Fixture::new();
        let source = root.0.join("original.txt");
        let target = root.0.join("taken.txt");
        std::fs::write(&source, b"original").unwrap();
        std::fs::write(&target, b"keep").unwrap();
        assert!(rename(&source, &target).is_err());
        assert_eq!(std::fs::read(&source).unwrap(), b"original");
        assert_eq!(std::fs::read(&target).unwrap(), b"keep");
        let destination = root.0.join("renamed.txt");
        rename(&source, &destination).unwrap();
        assert_eq!(std::fs::read(destination).unwrap(), b"original");
        let folder = root.0.join("Created");
        std::fs::create_dir(&folder).unwrap();
        assert!(std::fs::create_dir(folder).is_err());
        assert!(
            native::places()
                .iter()
                .any(|p| p.name == "Downloads" && p.path.is_absolute())
        );
    }
}
