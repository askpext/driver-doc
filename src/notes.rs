//! Local, linked Markdown notes. File IO and debounced saves live on one lazy worker.
use rune::{TextEdit, Waker};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread::JoinHandle,
    time::{SystemTime, UNIX_EPOCH},
};
mod markdown;
#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
mod store;
#[cfg(test)]
mod tests;
pub const MAX_NOTES: usize = 512;
pub const MAX_TEXT: usize = 128 * 1024;
pub const MAX_TOTAL: usize = 16 * 1024 * 1024;
pub use markdown::{Block, blocks, inline, links, tags, tasks};
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn today() -> String {
    #[cfg(windows)]
    {
        native::today()
    }
    #[cfg(not(windows))]
    {
        "Daily note".into()
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub created: u64,
    pub updated: u64,
    pub revision: u64,
    pub pinned: bool,
    pub trashed: bool,
    #[serde(skip)]
    pub text: String,
}
impl Note {
    pub fn title(&self) -> String {
        self.text
            .lines()
            .find(|l| !l.trim().is_empty())
            .map(|l| {
                l.trim()
                    .trim_start_matches('#')
                    .trim()
                    .chars()
                    .take(100)
                    .collect()
            })
            .filter(|s: &String| !s.is_empty())
            .unwrap_or_else(|| "Untitled".into())
    }
    pub fn snippet(&self) -> String {
        self.text
            .lines()
            .skip(1)
            .filter(|l| !l.trim().is_empty())
            .take(2)
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(160)
            .collect()
    }
}
#[derive(Clone, Debug)]
pub struct Revision {
    pub revision: u64,
    pub updated: u64,
    pub text: String,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Pinned,
    Tasks,
    Trash,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Write,
    Read,
    Links,
    History,
}
#[derive(Default)]
struct Inbox {
    pending: BTreeMap<String, Note>,
    flush: bool,
    quit: bool,
    history: Option<String>,
}
enum Event {
    Loaded(Result<(Vec<Note>, PathBuf), String>),
    Saved {
        id: String,
        revision: u64,
        result: Result<(), String>,
    },
    History {
        id: String,
        result: Result<Vec<Revision>, String>,
    },
}
struct Worker {
    inbox: Arc<Mutex<Inbox>>,
    wake: SyncSender<()>,
    thread: Option<JoinHandle<()>>,
}
struct Analysis {
    tags: Vec<String>,
    tasks: (usize, usize),
    links: Vec<(String, String)>,
}
impl Analysis {
    fn new(text: &str) -> Self {
        Self {
            tags: tags(text),
            tasks: tasks(text),
            links: links(text),
        }
    }
}
impl Worker {
    fn signal(&self) {
        let _ = self.wake.try_send(());
    }
    fn flush(&self) {
        if let Ok(mut i) = self.inbox.lock() {
            i.flush = true;
        }
        self.signal();
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        if let Ok(mut i) = self.inbox.lock() {
            i.quit = true;
            i.flush = true;
        }
        self.signal();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
pub struct Notes {
    pub notes: Vec<Note>,
    pub selected: Option<String>,
    pub editor: TextEdit,
    pub query: TextEdit,
    pub filter: Filter,
    pub mode: Mode,
    pub focus: bool,
    pub loaded: bool,
    pub loading: bool,
    pub notice: Option<String>,
    pub root: Option<PathBuf>,
    pub dirty: BTreeSet<String>,
    pub failed: BTreeSet<String>,
    pub revisions: Vec<Revision>,
    pub history_loading: bool,
    pub confirm_trash: bool,
    pub active_tag: Option<String>,
    worker: Option<Worker>,
    receiver: Option<Receiver<Event>>,
    back: Vec<String>,
    pub tools: bool,
    analysis: BTreeMap<String, Analysis>,
}
impl Default for Notes {
    fn default() -> Self {
        Self {
            notes: vec![],
            selected: None,
            editor: TextEdit::new(""),
            query: TextEdit::new(""),
            filter: Filter::All,
            mode: Mode::Write,
            focus: false,
            loaded: false,
            loading: false,
            notice: None,
            root: None,
            dirty: Default::default(),
            failed: Default::default(),
            revisions: vec![],
            history_loading: false,
            confirm_trash: false,
            active_tag: None,
            worker: None,
            receiver: None,
            back: vec![],
            tools: false,
            analysis: Default::default(),
        }
    }
}
impl Notes {
    pub fn initialize(&mut self, waker: Waker) {
        if self.worker.is_some() {
            return;
        }
        self.loading = true;
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let (wake, rx) = mpsc::sync_channel(1);
        let (events, receiver) = mpsc::channel();
        let shared = inbox.clone();
        let thread = std::thread::spawn(move || store::run(shared, rx, events, waker));
        self.worker = Some(Worker {
            inbox,
            wake,
            thread: Some(thread),
        });
        self.receiver = Some(receiver);
    }
    #[cfg(test)]
    pub(crate) fn initialize_at(&mut self, root: PathBuf, waker: Waker) {
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let (wake, rx) = mpsc::sync_channel(1);
        let (events, receiver) = mpsc::channel();
        let shared = inbox.clone();
        let thread = std::thread::spawn(move || store::run_at(root, shared, rx, events, waker));
        self.loading = true;
        self.worker = Some(Worker {
            inbox,
            wake,
            thread: Some(thread),
        });
        self.receiver = Some(receiver);
    }
    pub fn import_text(&mut self, text: String) -> Result<(), String> {
        if !self.loaded {
            return Err("Notes is not ready yet.".into());
        }
        if text.len() > MAX_TEXT - 64 {
            return Err("This text is too large for a note.".into());
        }
        let before = self.notes.len();
        self.create_text(format!("# From Pocket\n\n{text}"));
        if self.notes.len() == before {
            return Err("The note vault is full.".into());
        }
        self.flush();
        Ok(())
    }
    pub fn current(&self) -> Option<&Note> {
        self.selected
            .as_ref()
            .and_then(|id| self.notes.iter().find(|n| &n.id == id))
    }
    pub fn apply_remote(&mut self, id: &str, base: u64, text: String) -> Result<u64, String> {
        if !self.loaded {
            return Err("Notes is not ready on the PC.".into());
        }
        let note = self
            .notes
            .iter()
            .find(|n| n.id == id && !n.trashed)
            .ok_or("This note is no longer available.")?;
        if self.dirty.contains(id) || note.revision != base {
            return Err(
                "This note changed on the PC. Keep your draft and reload before editing again."
                    .into(),
            );
        }
        if text.len() > MAX_TEXT
            || self
                .notes
                .iter()
                .filter(|n| n.id != id)
                .map(|n| n.text.len())
                .sum::<usize>()
                + text.len()
                > MAX_TOTAL
        {
            return Err("The note or vault text limit would be exceeded.".into());
        }
        let revision = note
            .revision
            .checked_add(1)
            .ok_or("The note revision limit was reached.")?;
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            n.text = text.clone();
            n.revision = revision;
            n.updated = now();
        }
        if self.selected.as_deref() == Some(id) {
            self.editor = TextEdit::new(text);
        }
        self.enqueue(id);
        self.flush();
        Ok(revision)
    }
    pub fn task_counts(&self, n: &Note) -> (usize, usize) {
        self.analysis
            .get(&n.id)
            .map(|i| i.tasks)
            .unwrap_or_else(|| tasks(&n.text))
    }
    pub fn outbound(&self, n: &Note) -> Vec<(String, String)> {
        self.analysis
            .get(&n.id)
            .map(|i| i.links.clone())
            .unwrap_or_else(|| links(&n.text))
    }
    pub fn visible(&self) -> Vec<usize> {
        let query = self.query.text.to_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        let mut rows: Vec<_> = self
            .notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                let filter = match self.filter {
                    Filter::All => !n.trashed,
                    Filter::Pinned => !n.trashed && n.pinned,
                    Filter::Tasks => !n.trashed && self.task_counts(n).0 > 0,
                    Filter::Trash => n.trashed,
                };
                filter
                    && self.active_tag.as_ref().is_none_or(|tag| {
                        self.analysis
                            .get(&n.id)
                            .map(|i| i.tags.contains(tag))
                            .unwrap_or_else(|| tags(&n.text).contains(tag))
                    })
                    && (terms.is_empty() || {
                        let lower = n.text.to_lowercase();
                        terms.iter().all(|t| lower.contains(t))
                    })
            })
            .map(|(i, _)| i)
            .collect();
        rows.sort_by_key(|&i| {
            (
                !self.notes[i].pinned,
                std::cmp::Reverse(self.notes[i].updated),
                self.notes[i].id.clone(),
            )
        });
        rows
    }
    pub fn all_tags(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for n in self.notes.iter().filter(|n| !n.trashed) {
            set.extend(
                self.analysis
                    .get(&n.id)
                    .map(|i| i.tags.clone())
                    .unwrap_or_else(|| tags(&n.text)),
            );
        }
        set.into_iter().take(32).collect()
    }
    pub fn create(&mut self, kind: &str) {
        if !self.loaded {
            return;
        }
        let daily = today();
        if kind == "daily" {
            if let Some(id) = self
                .notes
                .iter()
                .find(|n| !n.trashed && n.title() == daily)
                .map(|n| n.id.clone())
            {
                self.open(&id);
                return;
            }
        }
        let text = match kind {
            "daily" => format!("# {daily}\n\n## Today\n- [ ] \n\n## Notes\n\n#journal\n"),
            "project" => {
                "# New project\n\n## Outcome\n\n## Next steps\n- [ ] \n\n## Thinking\n\n#project\n"
                    .into()
            }
            _ => "# Untitled\n\n".into(),
        };
        self.create_text(text);
    }
    fn create_text(&mut self, text: String) {
        if self.notes.len() >= MAX_NOTES
            || self.notes.iter().map(|n| n.text.len()).sum::<usize>() + text.len() > MAX_TOTAL
        {
            self.notice = Some("This vault has reached its local note or text limit.".into());
            return;
        }
        let nano = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let id = format!("n-{nano:x}-{:x}", std::process::id());
        let at = now();
        self.notes.push(Note {
            id: id.clone(),
            text,
            created: at,
            updated: at,
            revision: 1,
            pinned: false,
            trashed: false,
        });
        self.filter = Filter::All;
        self.active_tag = None;
        self.query = TextEdit::new("");
        self.open(&id);
        self.enqueue(&id);
    }
    pub fn open(&mut self, id: &str) {
        if !self.notes.iter().any(|n| n.id == id) {
            return;
        }
        self.flush();
        if let Some(previous) = self.selected.take() {
            if previous != id {
                self.back.push(previous);
                if self.back.len() > 64 {
                    self.back.remove(0);
                }
            }
        }
        self.selected = Some(id.into());
        self.editor = TextEdit::new(self.current().map(|n| n.text.as_str()).unwrap_or(""));
        self.mode = Mode::Write;
        self.revisions.clear();
        self.history_loading = false;
        self.confirm_trash = false;
        self.tools = false;
    }
    pub fn library(&mut self) {
        self.flush();
        self.back.clear();
        self.selected = None;
        self.focus = false;
        self.confirm_trash = false;
        self.revisions.clear();
    }
    pub fn go_back(&mut self) {
        if let Some(id) = self.back.pop() {
            self.selected = None;
            self.open(&id);
        } else {
            self.library();
        }
    }
    pub fn changed(&mut self) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        let total = self
            .notes
            .iter()
            .filter(|n| n.id != id)
            .map(|n| n.text.len())
            .sum::<usize>();
        if self.editor.text.len() > MAX_TEXT || total + self.editor.text.len() > MAX_TOTAL {
            self.notice = Some(
                "Note limit: 128 KiB per note, 16 MiB per vault. The last edit was not accepted."
                    .into(),
            );
            self.editor = TextEdit::new(self.current().map(|n| n.text.as_str()).unwrap_or(""));
            return;
        }
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            if n.trashed {
                return;
            }
            n.text = self.editor.text.clone();
            n.revision = n.revision.saturating_add(1);
            n.updated = now();
        }
        self.enqueue(&id);
    }
    pub fn enter(&mut self) {
        if self.current().is_none_or(|n| n.trashed) {
            return;
        }
        let (a, b) = self.editor.range();
        let start = self.editor.text[..a].rfind('\n').map_or(0, |i| i + 1);
        let before = &self.editor.text[start..a];
        let indent: String = before
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let marker = markdown::task_marker(before)
            .map(|at| (at + 3, "- [ ] "))
            .or_else(|| {
                before
                    .trim_start()
                    .starts_with("- ")
                    .then_some((indent.len() + 2, "- "))
            })
            .or_else(|| {
                before
                    .trim_start()
                    .starts_with("* ")
                    .then_some((indent.len() + 2, "* "))
            });
        let in_code = self.editor.text[..start]
            .lines()
            .filter(|l| l.trim_start().starts_with("```") || l.trim_start().starts_with("~~~"))
            .count()
            % 2
            == 1;
        if a == b && !in_code {
            if let Some((content, prefix)) = marker {
                if before[content..].trim().is_empty() {
                    self.editor.set_selection(start, a);
                    self.editor.insert("\n");
                } else {
                    self.editor.insert(&format!("\n{indent}{prefix}"));
                }
                self.changed();
                return;
            }
        }
        self.editor.insert(&format!("\n{indent}"));
        self.changed();
    }
    pub fn surround(&mut self, marker: &str) {
        if self.mode != Mode::Write || self.current().is_none_or(|n| n.trashed) {
            return;
        }
        let (a, b) = self.editor.range();
        let content = self.editor.selected().to_owned();
        self.editor.insert(&format!("{marker}{content}{marker}"));
        self.editor
            .set_selection(a + marker.len(), b + marker.len());
        self.changed();
    }
    fn enqueue(&mut self, id: &str) {
        if let Some(note) = self.notes.iter().find(|n| n.id == id) {
            self.analysis.insert(id.into(), Analysis::new(&note.text));
        }
        self.dirty.insert(id.into());
        self.failed.remove(id);
        if let Some(w) = &self.worker {
            if let Some(note) = self.notes.iter().find(|n| n.id == id) {
                if let Ok(mut i) = w.inbox.lock() {
                    i.pending.insert(id.into(), note.clone());
                }
                w.signal();
            }
        }
    }
    pub fn flush(&self) {
        if let Some(w) = &self.worker {
            w.flush();
        }
    }
    pub fn save(&mut self) {
        let ids: Vec<_> = self.dirty.iter().cloned().collect();
        for id in ids {
            self.enqueue(&id);
        }
        self.flush();
    }
    pub fn pin(&mut self) {
        if let Some(id) = self.selected.clone() {
            if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
                n.pinned = !n.pinned;
                n.revision = n.revision.saturating_add(1);
            }
            self.enqueue(&id);
            self.flush();
        }
    }
    pub fn trash(&mut self) {
        if let Some(id) = self.selected.clone() {
            if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
                n.trashed = !n.trashed;
                n.revision = n.revision.saturating_add(1);
                n.updated = now();
            }
            self.enqueue(&id);
            self.flush();
            self.library();
        }
    }
    pub fn resolve(&self, target: &str) -> Vec<&Note> {
        let key = target.trim().to_lowercase();
        self.notes
            .iter()
            .filter(|n| !n.trashed && (n.id == target || n.title().to_lowercase() == key))
            .collect()
    }
    pub fn follow(&mut self, target: &str) {
        let matches = self.resolve(target);
        if matches.len() == 1 {
            let id = matches[0].id.clone();
            self.open(&id);
        } else if matches.is_empty() {
            if self.loaded {
                self.create_text(format!(
                    "# {}\n\n",
                    target
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(100)
                        .collect::<String>()
                ));
            }
        } else {
            self.notice = Some(
                "Several notes have this title. Use [[note-id|label]] to link unambiguously."
                    .into(),
            );
        }
    }
    pub fn backlinks(&self) -> Vec<usize> {
        let Some(current) = self.current() else {
            return vec![];
        };
        let title = current.title().to_lowercase();
        let ambiguous = self.resolve(&title).len() != 1;
        self.notes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                !n.trashed
                    && n.id != current.id
                    && self.outbound(n).iter().any(|(target, _)| {
                        target == &current.id || (!ambiguous && target.to_lowercase() == title)
                    })
            })
            .map(|(i, _)| i)
            .take(64)
            .collect()
    }
    pub fn toggle_task(&mut self, line: usize) {
        if self.current().is_none_or(|n| n.trashed) {
            return;
        }
        let mut lines: Vec<_> = self.editor.text.split('\n').map(str::to_owned).collect();
        if let Some(text) = lines.get_mut(line) {
            if let Some(at) = markdown::task_marker(text) {
                let replacement = if &text[at..at + 3] == "[ ]" {
                    "[x]"
                } else {
                    "[ ]"
                };
                text.replace_range(at..at + 3, replacement);
                self.editor = TextEdit::new(lines.join("\n"));
                self.changed();
            }
        }
    }
    pub fn history(&mut self) {
        self.flush();
        self.mode = Mode::History;
        self.revisions.clear();
        if let (Some(id), Some(w)) = (&self.selected, &self.worker) {
            if let Ok(mut i) = w.inbox.lock() {
                i.history = Some(id.clone());
            }
            self.history_loading = true;
            w.signal();
        }
    }
    pub fn restore_revision(&mut self, index: usize) {
        if self.current().is_none_or(|n| n.trashed) {
            return;
        }
        if let Some(r) = self.revisions.get(index) {
            self.editor = TextEdit::new(r.text.clone());
            self.mode = Mode::Write;
            self.changed();
            self.flush();
        }
    }
    pub fn poll(&mut self) -> bool {
        let events: Vec<_> = self
            .receiver
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        let changed = !events.is_empty();
        for event in events {
            match event {
                Event::Loaded(result) => {
                    self.loading = false;
                    match result {
                        Ok((notes, root)) => {
                            self.analysis = notes
                                .iter()
                                .map(|n| (n.id.clone(), Analysis::new(&n.text)))
                                .collect();
                            self.notes = notes;
                            self.root = Some(root);
                            self.loaded = true;
                        }
                        Err(e) => self.notice = Some(e),
                    }
                }
                Event::Saved {
                    id,
                    revision,
                    result,
                } => match result {
                    Ok(()) => {
                        if self
                            .notes
                            .iter()
                            .find(|n| n.id == id)
                            .is_some_and(|n| n.revision == revision)
                        {
                            self.dirty.remove(&id);
                            self.failed.remove(&id);
                        }
                    }
                    Err(e) => {
                        self.failed.insert(id);
                        self.notice = Some(e);
                    }
                },
                Event::History { id, result } => {
                    if self.selected.as_ref() == Some(&id) {
                        self.history_loading = false;
                        match result {
                            Ok(revisions) => self.revisions = revisions,
                            Err(e) => self.notice = Some(e),
                        }
                    }
                }
            }
        }
        changed
    }
}
