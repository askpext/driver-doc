use super::*;
use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
    time::Duration,
};
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "driverdoc-notes-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        Self(fs::canonicalize(dir).unwrap())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let tmp = fs::canonicalize(std::env::temp_dir()).unwrap();
        assert!(self.0.starts_with(tmp));
        assert!(
            self.0
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("driverdoc-notes-test-")
        );
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn note() -> Note {
    Note {
        id: "n-abcd-123".into(),
        created: 1,
        updated: 2,
        revision: 1,
        pinned: false,
        trashed: false,
        text: "# A thought\n\nHello 世界. [[Second]] #idea\n- [ ] Start\n".into(),
    }
}
#[test]
fn atomic_markdown_roundtrip_revision_bound_and_trash_are_recoverable() {
    let f = Fixture::new();
    let (mut store, notes) = store::Store::open(f.0.clone()).unwrap();
    assert!(notes.is_empty());
    let mut n = note();
    store.save(&n).unwrap();
    let path = f.0.join(format!("{}.md", n.id));
    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.ends_with(&n.text));
    for rev in 2..10 {
        n.revision = rev;
        n.text = format!("# Revision {rev}\n\n世界");
        store.save(&n).unwrap();
    }
    let history = store.history(&n.id).unwrap();
    assert_eq!(history.len(), 5);
    assert_eq!(history[0].revision, 8);
    assert_eq!(history[4].revision, 4);
    n.revision = 10;
    n.trashed = true;
    store.save(&n).unwrap();
    drop(store);
    let (mut store, loaded) = store::Store::open(f.0.clone()).unwrap();
    assert_eq!(loaded[0].text, n.text);
    assert!(loaded[0].trashed);
    n.trashed = false;
    n.revision = 11;
    n.text = history[0].text.clone();
    store.save(&n).unwrap();
    assert_eq!(store.history(&n.id).unwrap()[0].revision, 10);
}
#[test]
fn external_edits_and_bad_recovery_files_cannot_be_silently_replaced() {
    let f = Fixture::new();
    let (mut store, _) = store::Store::open(f.0.clone()).unwrap();
    let mut n = note();
    store.save(&n).unwrap();
    let path = f.0.join(format!("{}.md", n.id));
    let external = fs::read_to_string(&path).unwrap() + "\nExternal edit";
    fs::write(&path, &external).unwrap();
    n.text = "Changed draft".into();
    n.revision += 1;
    assert!(store.save(&n).unwrap_err().contains("outside"));
    assert_eq!(fs::read_to_string(&path).unwrap(), external);
    drop(store);
    let (mut store, mut loaded) = store::Store::open(f.0.clone()).unwrap();
    let mut n = loaded.remove(0);
    let history =
        f.0.join(".history")
            .join(&n.id)
            .join(format!("{}.md", n.revision));
    fs::create_dir_all(history.parent().unwrap()).unwrap();
    fs::write(&history, b"corrupt recovery").unwrap();
    n.text = "New draft".into();
    n.revision += 1;
    assert!(store.save(&n).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), external);
    n.id = "../escape".into();
    assert!(store.save(&n).is_err());
}
#[test]
fn corrupt_managed_notes_disable_loading_without_rewriting_files() {
    let f = Fixture::new();
    let path = f.0.join("n-dead.md");
    fs::write(&path, b"damaged metadata").unwrap();
    assert!(store::Store::open(f.0.clone()).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"damaged metadata");
}
#[test]
fn conflicts_keep_a_separate_recovery_copy_and_markdown_editing_continues_lists() {
    let f = Fixture::new();
    let (mut store, _) = store::Store::open(f.0.clone()).unwrap();
    let mut n = note();
    store.save(&n).unwrap();
    let path = f.0.join(format!("{}.md", n.id));
    let external = fs::read_to_string(&path).unwrap() + "\nExternal";
    fs::write(&path, &external).unwrap();
    n.revision += 1;
    n.text = "# My draft".into();
    assert!(
        store
            .save_guarded(&n)
            .unwrap_err()
            .contains("recovery copy")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), external);
    let recovery = fs::read_dir(f.0.join(".recovery"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(fs::read_to_string(recovery).unwrap().ends_with(&n.text));
    let mut d = Notes::default();
    d.loaded = true;
    d.notes.push(note());
    let id = d.notes[0].id.clone();
    d.open(&id);
    d.editor = TextEdit::new("- [x] Done");
    d.editor.set_selection(10, 10);
    d.enter();
    assert_eq!(d.editor.text, "- [x] Done\n- [ ] ");
    d.enter();
    assert_eq!(d.editor.text, "- [x] Done\n\n");
    d.editor = TextEdit::new("世界");
    d.editor.set_selection(0, 6);
    d.surround("**");
    assert_eq!(d.editor.text, "**世界**");
    assert_eq!(d.editor.selected(), "世界");
}
#[cfg(windows)]
#[test]
fn simultaneous_writers_are_refused_by_the_native_file_lock() {
    let f = Fixture::new();
    let (_store, _) = store::Store::open(f.0.clone()).unwrap();
    assert!(store::Store::open(f.0.clone()).is_err());
}
#[test]
fn worker_debounces_flushes_on_shutdown_and_returns_to_idle() {
    let f = Fixture::new();
    let inbox = Arc::new(Mutex::new(Inbox::default()));
    let shared = inbox.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    let (events, receiver) = mpsc::channel();
    let root = f.0.clone();
    let count = Arc::new(AtomicUsize::new(0));
    let wakes = count.clone();
    let thread = std::thread::spawn(move || {
        store::run_at(
            root,
            shared,
            rx,
            events,
            Arc::new(move || {
                wakes.fetch_add(1, Ordering::Relaxed);
            }),
        )
    });
    assert!(matches!(
        receiver.recv_timeout(Duration::from_secs(5)).unwrap(),
        Event::Loaded(Ok(_))
    ));
    let mut n = note();
    for rev in 1..10 {
        n.revision = rev;
        inbox
            .lock()
            .unwrap()
            .pending
            .insert(n.id.clone(), n.clone());
        let _ = tx.try_send(());
    }
    let event = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(
        event,
        Event::Saved {
            revision: 9,
            result: Ok(()),
            ..
        }
    ));
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while count.load(Ordering::Relaxed) < 2 {
        assert!(std::time::Instant::now() < deadline);
        std::thread::yield_now();
    }
    let baseline = count.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(count.load(Ordering::Relaxed), baseline);
    n.revision = 10;
    n.text = "# Flushed on exit".into();
    {
        let mut i = inbox.lock().unwrap();
        i.pending.insert(n.id.clone(), n.clone());
    }
    let worker = Worker {
        inbox,
        wake: tx,
        thread: Some(thread),
    };
    drop(worker);
    let (_store, loaded) = store::Store::open(f.0.clone()).unwrap();
    assert_eq!(loaded[0].text, n.text);
    assert_eq!(loaded[0].revision, 10);
}
#[test]
fn links_tags_and_tasks_ignore_code_and_unicode_is_safe() {
    let text = "# Title\n#idea #café\n[[Second|alias]] [[n-abc|stable]] `[[ignored]] #ignored`\n```md\n[[Not a link]] #nope\n- [ ] Not a task\n```\n- [ ] Real task\n  * [X] Done\n";
    assert_eq!(
        links(text),
        vec![
            ("Second".into(), "alias".into()),
            ("n-abc".into(), "stable".into())
        ]
    );
    assert_eq!(tags(text), vec!["café", "idea"]);
    assert_eq!(tasks(text), (1, 1));
    assert!(blocks(text).iter().any(|b| matches!(
        b,
        Block::Task {
            line: 7,
            done: false,
            ..
        }
    )));
    let (display, spans) = inline("**世界** and `x` and *hello*");
    assert_eq!(display, "世界 and x and hello");
    assert_eq!(spans.len(), 3);
}
#[test]
fn stable_links_backlinks_duplicate_titles_search_and_daily_notes_work() {
    let mut d = Notes::default();
    d.loaded = true;
    let a = note();
    let mut b = note();
    b.id = "n-beef".into();
    b.text = format!("# Second\n\n[[{}|A thought]] #two", a.id);
    d.notes = vec![a.clone(), b.clone()];
    d.open(&a.id);
    assert_eq!(d.backlinks(), vec![1]);
    d.follow("Second");
    assert_eq!(d.selected.as_ref(), Some(&b.id));
    d.go_back();
    assert_eq!(d.selected.as_ref(), Some(&a.id));
    d.editor = TextEdit::new("# Renamed\n\n#two");
    d.changed();
    assert_eq!(d.backlinks(), vec![1]);
    d.library();
    d.query = TextEdit::new("renamed #two");
    assert_eq!(d.visible(), vec![0]);
    d.query = TextEdit::new("");
    let mut duplicate = b.clone();
    duplicate.id = "n-fee".into();
    d.notes.push(duplicate);
    d.follow("Second");
    assert!(d.notice.as_deref().unwrap().contains("Several"));
    d.create("daily");
    let id = d.selected.clone();
    let len = d.notes.len();
    d.create("daily");
    assert_eq!(d.notes.len(), len);
    assert_eq!(d.selected, id);
}
#[test]
fn stale_save_receipts_never_mark_newer_edits_saved_and_limits_preserve_text() {
    let mut d = Notes::default();
    d.loaded = true;
    let n = note();
    let id = n.id.clone();
    d.notes.push(n);
    d.open(&id);
    d.editor.insert("text");
    d.changed();
    let revision = d.current().unwrap().revision;
    let (tx, rx) = mpsc::channel();
    d.receiver = Some(rx);
    tx.send(Event::Saved {
        id: id.clone(),
        revision: revision - 1,
        result: Ok(()),
    })
    .unwrap();
    d.poll();
    assert!(d.dirty.contains(&id));
    tx.send(Event::Saved {
        id: id.clone(),
        revision,
        result: Ok(()),
    })
    .unwrap();
    d.poll();
    assert!(!d.dirty.contains(&id));
    let saved = d.current().unwrap().text.clone();
    d.editor = TextEdit::new("x".repeat(MAX_TEXT + 1));
    d.changed();
    assert_eq!(d.current().unwrap().text, saved);
    assert_eq!(d.editor.text, saved);
    d.mode = Mode::Read;
    d.toggle_task(3);
    assert!(d.editor.text.contains("[x]"));
    d.trash();
    d.open(&id);
    let saved = d.current().unwrap().text.clone();
    d.toggle_task(3);
    assert_eq!(d.current().unwrap().text, saved);
}
