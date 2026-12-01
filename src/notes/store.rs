use super::*;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::{Duration, Instant},
};
const PREFIX: &str = "<!-- driver-doc-note ";
fn valid_id(id: &str) -> bool {
    id.starts_with("n-")
        && id.len() <= 90
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b'-' || b == b'n')
}
fn encode(n: &Note) -> Result<String, String> {
    Ok(format!(
        "{PREFIX}{} -->\n{}",
        serde_json::to_string(n).map_err(|e| e.to_string())?,
        n.text
    ))
}
fn decode(raw: &str, id: &str) -> Result<Note, String> {
    let (header, text) = raw.split_once('\n').ok_or("Invalid note header")?;
    let json = header
        .strip_prefix(PREFIX)
        .and_then(|s| s.strip_suffix(" -->"))
        .ok_or("Missing Driver Doc note metadata")?;
    let mut note: Note = serde_json::from_str(json).map_err(|_| "Invalid note metadata")?;
    if note.id != id || !valid_id(id) || text.len() > MAX_TEXT {
        return Err("Invalid note identity or size".into());
    }
    note.text = text.into();
    Ok(note)
}
fn read(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if reparse(&meta) || !meta.is_file() {
        return Err("Linked or non-file note paths are not followed.".into());
    }
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take((MAX_TEXT + 4096) as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > MAX_TEXT + 4096 {
        return Err("Note file exceeds its size limit.".into());
    }
    String::from_utf8(bytes).map_err(|_| "Note is not valid UTF-8.".into())
}
fn reparse(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}
fn directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| e.to_string())?;
    let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if reparse(&m) || !m.is_dir() {
        return Err("The note vault must use ordinary local directories.".into());
    }
    Ok(())
}
pub(super) struct Store {
    pub root: PathBuf,
    known: BTreeMap<String, String>,
    _lock: File,
}
impl Store {
    pub fn save_guarded(&mut self, n: &Note) -> Result<(), String> {
        if !valid_id(&n.id) || n.text.len() > MAX_TEXT {
            return Err("Invalid note identity or size.".into());
        }
        match self.save(n) {
            Ok(()) => Ok(()),
            Err(reason) => {
                let recover = (|| -> Result<PathBuf, String> {
                    let dir = self.root.join(".recovery");
                    directory(&dir)?;
                    if fs::read_dir(&dir)
                        .map_err(|e| e.to_string())?
                        .take(65)
                        .count()
                        >= 64
                    {
                        return Err("The recovery folder is full".into());
                    }
                    let raw = encode(n)?;
                    let path = dir.join(format!(
                        "{}-{}-{}.md",
                        n.id,
                        n.revision,
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos()
                    ));
                    let mut file = OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&path)
                        .map_err(|e| e.to_string())?;
                    file.write_all(raw.as_bytes())
                        .and_then(|_| file.sync_all())
                        .map_err(|e| e.to_string())?;
                    Ok(path)
                })();
                Err(match recover {
                    Ok(path) => {
                        format!("{reason} A recovery copy was saved to {}.", path.display())
                    }
                    Err(_) => {
                        format!("{reason} Your draft is still in memory; copy it before closing.")
                    }
                })
            }
        }
    }
    pub fn open(root: PathBuf) -> Result<(Self, Vec<Note>), String> {
        directory(&root)?;
        directory(&root.join(".history"))?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        let lock = options.open(root.join(".lock")).map_err(|_| {
            "Notes is already open in another Driver Doc window, or the vault is not writable."
                .to_string()
        })?;
        let mut notes = vec![];
        let mut known = BTreeMap::new();
        let mut total = 0;
        for entry in fs::read_dir(&root).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "md") {
                continue;
            }
            let id = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or("Invalid note filename")?;
            if !valid_id(id) {
                continue;
            }
            let raw = read(&path).map_err(|e| {
                format!("Could not open {id}: {e}. Existing files have been left untouched.")
            })?;
            let note = decode(&raw, id).map_err(|e| {
                format!("Could not open {id}: {e}. Existing files have been left untouched.")
            })?;
            total += note.text.len();
            if notes.len() >= MAX_NOTES || total > MAX_TOTAL {
                return Err(
                    "The vault exceeds its note or text limit. No files were changed.".into(),
                );
            }
            known.insert(id.into(), raw);
            notes.push(note);
        }
        notes.sort_by_key(|n| std::cmp::Reverse(n.updated));
        Ok((
            Self {
                root,
                known,
                _lock: lock,
            },
            notes,
        ))
    }
    pub fn save(&mut self, n: &Note) -> Result<(), String> {
        if !valid_id(&n.id) || n.text.len() > MAX_TEXT {
            return Err("Invalid note identity or size.".into());
        }
        let path = self.root.join(format!("{}.md", n.id));
        let expected = self.known.get(&n.id);
        match (expected,path.exists()){
            (Some(expected),true)=>{if &read(&path)?!=expected{return Err("This note changed outside Driver Doc. The external file was not overwritten.".into());}},
            (None,false)=>{},_=>return Err("The note file was moved, replaced, or created elsewhere. Your draft has not overwritten it.".into())
        }
        let raw = encode(n)?;
        if expected == Some(&raw) {
            return Ok(());
        }
        let history = self.root.join(".history").join(&n.id);
        directory(&history)?;
        if let Some(previous) = expected {
            let old = decode(previous, &n.id)?;
            let backup = history.join(format!("{}.md", old.revision));
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&backup)
            {
                Ok(mut file) => {
                    file.write_all(previous.as_bytes())
                        .and_then(|_| file.sync_all())
                        .map_err(|e| e.to_string())?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if read(&backup)? != *previous {
                        return Err("A recovery revision has changed. Save stopped to preserve both versions.".into());
                    }
                }
                Err(e) => return Err(format!("Could not save recovery history: {e}")),
            }
        }
        let temp = self
            .root
            .join(format!(".{}-{}.tmp", n.id, std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|e| format!("Could not create a save file: {e}"))?;
        let write = file.write_all(raw.as_bytes()).and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = write {
            let _ = fs::remove_file(&temp);
            return Err(e.to_string());
        }
        #[cfg(windows)]
        let commit = native::commit(&temp, &path, expected.is_some());
        #[cfg(not(windows))]
        let commit = fs::rename(&temp, &path);
        if let Err(e) = commit {
            let _ = fs::remove_file(&temp);
            return Err(format!("Could not commit this note: {e}"));
        }
        self.known.insert(n.id.clone(), raw);
        let mut files: Vec<_> = fs::read_dir(&history)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter_map(|e| {
                let p = e.path();
                let r = p.file_stem()?.to_str()?.parse::<u64>().ok()?;
                (p.extension().is_some_and(|s| s == "md")).then_some((r, p))
            })
            .collect();
        files.sort_by_key(|(r, _)| std::cmp::Reverse(*r));
        for (_, path) in files.into_iter().skip(5) {
            let _ = fs::remove_file(path);
        }
        Ok(())
    }
    pub fn history(&self, id: &str) -> Result<Vec<Revision>, String> {
        if !valid_id(id) {
            return Err("Invalid note identity".into());
        }
        let dir = self.root.join(".history").join(id);
        if !dir.exists() {
            return Ok(vec![]);
        }
        directory(&dir)?;
        let mut files: Vec<_> = fs::read_dir(dir)
            .map_err(|e| e.to_string())?
            .take(64)
            .filter_map(Result::ok)
            .filter_map(|e| {
                let p = e.path();
                let rev = p.file_stem()?.to_str()?.parse::<u64>().ok()?;
                Some((rev, p))
            })
            .collect();
        files.sort_by_key(|(r, _)| std::cmp::Reverse(*r));
        files
            .into_iter()
            .take(5)
            .map(|(_, p)| {
                let n = decode(&read(&p)?, id)?;
                Ok(Revision {
                    revision: n.revision,
                    updated: n.updated,
                    text: n.text,
                })
            })
            .collect()
    }
}
pub(super) fn run(
    inbox: Arc<Mutex<Inbox>>,
    wake: Receiver<()>,
    events: mpsc::Sender<Event>,
    waker: Waker,
) {
    let root =
        std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("DriverDoc").join("Notes"));
    let Some(root) = root else {
        let _ = events.send(Event::Loaded(Err(
            "Local app data is unavailable. Notes are disabled.".into(),
        )));
        waker();
        return;
    };
    run_at(root, inbox, wake, events, waker);
}
pub(super) fn run_at(
    root: PathBuf,
    inbox: Arc<Mutex<Inbox>>,
    wake: Receiver<()>,
    events: mpsc::Sender<Event>,
    waker: Waker,
) {
    let (mut store, notes) = match Store::open(root) {
        Ok(v) => v,
        Err(e) => {
            let _ = events.send(Event::Loaded(Err(e)));
            waker();
            return;
        }
    };
    let _ = events.send(Event::Loaded(Ok((notes, store.root.clone()))));
    waker();
    let mut pending = BTreeMap::new();
    let mut first = None;
    let mut last = Instant::now();
    loop {
        let signalled = if pending.is_empty() {
            wake.recv().map_err(|_| ())
        } else {
            match wake.recv_timeout(Duration::from_millis(750)) {
                Ok(()) => Ok(()),
                Err(mpsc::RecvTimeoutError::Timeout) => Ok(()),
                Err(_) => Err(()),
            }
        };
        let (mut flush, quit, history) = if let Ok(mut i) = inbox.lock() {
            let incoming = std::mem::take(&mut i.pending);
            if !incoming.is_empty() {
                if first.is_none() {
                    first = Some(Instant::now());
                }
                last = Instant::now();
                pending.extend(incoming);
            }
            let flags = (i.flush, i.quit || signalled.is_err(), i.history.take());
            i.flush = false;
            flags
        } else {
            break;
        };
        flush |= quit
            || history.is_some()
            || last.elapsed() >= Duration::from_millis(700)
            || first.is_some_and(|t: Instant| t.elapsed() >= Duration::from_secs(3));
        if flush {
            for (id, note) in std::mem::take(&mut pending) {
                let result = store.save_guarded(&note);
                let _ = events.send(Event::Saved {
                    id,
                    revision: note.revision,
                    result,
                });
            }
            first = None;
            waker();
        }
        if let Some(id) = history {
            let result = store.history(&id);
            let _ = events.send(Event::History { id, result });
            waker();
        }
        if quit {
            return;
        }
    }
}
