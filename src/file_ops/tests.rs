use super::*;
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "driver-doc-ops-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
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
fn clipboard(path: PathBuf, action: Action) -> Clipboard {
    Clipboard {
        sources: vec![path],
        action,
        sequence: 0,
    }
}
#[test]
fn paste_preflight_refuses_self_descendants_overlaps_and_same_folder_moves() {
    let f = Fixture::new();
    let src = f.0.join("Source");
    let child = src.join("Child");
    let dest = f.0.join("Destination");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::create_dir(&dest).unwrap();
    let cancel = AtomicBool::new(false);
    assert!(prepare(clipboard(src.clone(), Action::Copy), &child, &cancel).is_err());
    assert!(prepare(clipboard(src.clone(), Action::Copy), &src, &cancel).is_err());
    assert!(prepare(clipboard(src.clone(), Action::Move), &f.0, &cancel).is_err());
    assert!(
        prepare(
            Clipboard {
                sources: vec![src.clone(), child],
                action: Action::Move,
                sequence: 0
            },
            &dest,
            &cancel
        )
        .is_err()
    );
    assert!(
        prepare(
            clipboard(src.clone(), Action::Copy),
            &dest,
            &AtomicBool::new(true)
        )
        .is_err()
    );
    assert!(
        prepare(
            Clipboard {
                sources: vec![src.clone(), src.clone()],
                action: Action::Copy,
                sequence: 0
            },
            &dest,
            &cancel
        )
        .is_err()
    );
    std::fs::create_dir(dest.join("Source")).unwrap();
    assert_eq!(
        prepare(clipboard(src, Action::Copy), &dest, &cancel)
            .unwrap()
            .collisions,
        vec![true]
    );
}
#[test]
fn conflict_skip_and_delete_confirmation_do_not_touch_disk() {
    let f = Fixture::new();
    let path = f.0.join("keep.txt");
    std::fs::write(&path, b"keep").unwrap();
    let mut ops = Operations::default();
    ops.ask_recycle(path.clone());
    assert!(matches!(ops.pending, Some(Pending::Recycle(_))));
    assert!(!ops.busy());
    assert!(path.exists());
    ops.pending = Some(Pending::Conflict(Plan {
        clipboard: clipboard(path.clone(), Action::Move),
        destination: f.0.clone(),
        collisions: vec![true],
        comparisons: vec![],
    }));
    ops.resolve(true, Arc::new(|| {}));
    assert!(!ops.busy());
    assert!(ops.pending.is_none());
    assert_eq!(std::fs::read(path).unwrap(), b"keep");
}
#[cfg(windows)]
#[test]
fn native_copy_directory_and_collision_preserve_sources_and_existing_files() {
    let f = Fixture::new();
    let src = f.0.join("Source");
    let dest = f.0.join("Destination");
    std::fs::create_dir_all(src.join("Nested")).unwrap();
    std::fs::create_dir(&dest).unwrap();
    std::fs::write(src.join("Nested/note.txt"), b"nested original").unwrap();
    std::fs::create_dir(dest.join("Source")).unwrap();
    std::fs::write(dest.join("Source/existing.txt"), b"keep").unwrap();
    let job = Job {
        sources: vec![src.clone()],
        destination: Some(dest.clone()),
        action: Action::Copy,
    };
    let outcome = native::perform(&job, Arc::new(AtomicBool::new(false)), Arc::new(|_| {}));
    assert!(outcome.error.is_none(), "{:?}", outcome);
    assert_eq!(outcome.completed, 1);
    assert_eq!(
        std::fs::read(dest.join("Source/existing.txt")).unwrap(),
        b"keep"
    );
    let copies = std::fs::read_dir(&dest)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect::<Vec<_>>();
    assert_eq!(copies.len(), 2);
    let copy = copies
        .iter()
        .find(|p| p.file_name().unwrap() != "Source")
        .unwrap();
    assert_eq!(
        std::fs::read(copy.join("Nested/note.txt")).unwrap(),
        b"nested original"
    );
    assert_eq!(
        std::fs::read(src.join("Nested/note.txt")).unwrap(),
        b"nested original"
    );
}
#[cfg(windows)]
#[test]
fn native_move_and_cancel_only_affect_requested_fixture() {
    let f = Fixture::new();
    let dest = f.0.join("Destination");
    std::fs::create_dir(&dest).unwrap();
    let src = f.0.join("Move me.txt");
    std::fs::write(&src, b"move intact").unwrap();
    let job = Job {
        sources: vec![src.clone()],
        destination: Some(dest.clone()),
        action: Action::Move,
    };
    let cancelled = native::perform(&job, Arc::new(AtomicBool::new(true)), Arc::new(|_| {}));
    assert!(cancelled.cancelled);
    assert!(src.exists());
    let outcome = native::perform(&job, Arc::new(AtomicBool::new(false)), Arc::new(|_| {}));
    assert!(outcome.error.is_none(), "{:?}", outcome);
    assert_eq!(outcome.completed, 1);
    assert!(!src.exists());
    assert_eq!(
        std::fs::read(dest.join("Move me.txt")).unwrap(),
        b"move intact"
    );
}
#[cfg(windows)]
#[test]
fn native_recycle_uses_recycle_mode_and_leaves_other_fixture_files() {
    let f = Fixture::new();
    let trash = f.0.join("driver-doc-disposable-recycle-test.txt");
    let keep = f.0.join("Keep.txt");
    std::fs::write(&trash, b"disposable Driver Doc test fixture").unwrap();
    std::fs::write(&keep, b"keep").unwrap();
    let job = Job {
        sources: vec![trash.clone()],
        destination: None,
        action: Action::Recycle,
    };
    let outcome = native::perform(&job, Arc::new(AtomicBool::new(false)), Arc::new(|_| {}));
    assert!(outcome.error.is_none(), "{:?}", outcome);
    assert_eq!(outcome.completed, 1);
    assert!(!trash.exists());
    assert_eq!(std::fs::read(keep).unwrap(), b"keep");
}

#[cfg(windows)]
fn drain(ops: &mut Operations) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while ops.busy() || !ops.queue.is_empty() {
        assert!(Instant::now() < deadline, "transfer timed out");
        ops.poll(Some(Arc::new(|| {})));
        std::thread::sleep(Duration::from_millis(10));
    }
}
#[cfg(windows)]
#[test]
fn queued_transfers_are_serial_and_cancelling_waiting_job_never_touches_disk() {
    let f = Fixture::new();
    let dest = f.0.join("Dest");
    std::fs::create_dir(&dest).unwrap();
    let a = f.0.join("a.txt");
    let b = f.0.join("b.txt");
    std::fs::write(&a, b"a").unwrap();
    std::fs::write(&b, b"b").unwrap();
    let mut ops = Operations::default();
    let (tx, rx) = mpsc::sync_channel(2);
    ops.receiver = Some(rx);
    ops.active = Some(Action::Copy);
    let job = |path: PathBuf| Job {
        sources: vec![path],
        destination: Some(dest.clone()),
        action: Action::Copy,
    };
    ops.start(job(a.clone()), None, 0, Arc::new(|| {}));
    ops.start(job(b.clone()), None, 0, Arc::new(|| {}));
    assert_eq!(ops.queue.len(), 2);
    assert!(!dest.join("a.txt").exists());
    let cancelled = ops.transfers[1].id;
    ops.cancel_transfer(cancelled);
    assert_eq!(ops.queue.len(), 1);
    assert!(
        !ops.cancelling(),
        "queued cancellation must not cancel the active job"
    );
    tx.send(Event::Finished(Outcome::default())).unwrap();
    ops.poll(Some(Arc::new(|| {})));
    drain(&mut ops);
    assert_eq!(std::fs::read(dest.join("a.txt")).unwrap(), b"a");
    assert!(!dest.join("b.txt").exists());
    assert!(b.exists());
    assert_eq!(ops.transfers[0].status, crate::transfers::Status::Complete);
    assert_eq!(ops.transfers[1].status, crate::transfers::Status::Cancelled);
    ops.dismiss_finished();
    assert!(!ops.show_transfers());
}
#[cfg(windows)]
#[test]
fn retry_rechecks_only_unfinished_roots_and_preserves_previous_successes() {
    let f = Fixture::new();
    let dest = f.0.join("Dest");
    std::fs::create_dir(&dest).unwrap();
    let done = f.0.join("done.txt");
    let failed = f.0.join("retry.txt");
    std::fs::write(&done, b"source").unwrap();
    std::fs::write(&failed, b"retry").unwrap();
    std::fs::write(dest.join("done.txt"), b"previous success").unwrap();
    let mut ops = Operations::default();
    let job = Job {
        sources: vec![done.clone(), failed],
        destination: Some(dest.clone()),
        action: Action::Copy,
    };
    let mut receipt = crate::transfers::Transfer::new(100, job);
    receipt.status = crate::transfers::Status::Failed;
    receipt.outcome = Some(Outcome {
        completed: 1,
        completed_sources: vec![done],
        error: Some("fixture error".into()),
        ..Outcome::default()
    });
    ops.transfers.push(receipt);
    ops.retry(100, Arc::new(|| {}));
    drain(&mut ops);
    assert!(ops.pending.is_none());
    assert_eq!(
        std::fs::read(dest.join("done.txt")).unwrap(),
        b"previous success"
    );
    assert_eq!(std::fs::read(dest.join("retry.txt")).unwrap(), b"retry");
    assert_eq!(std::fs::read_dir(dest).unwrap().count(), 2);
    assert_eq!(ops.transfers.last().unwrap().job.sources.len(), 1);
}
#[test]
fn conflict_comparisons_are_metadata_and_queue_is_bounded() {
    let f = Fixture::new();
    let src = f.0.join("note.txt");
    let dest = f.0.join("Dest");
    std::fs::create_dir(&dest).unwrap();
    std::fs::write(&src, b"123").unwrap();
    std::fs::write(dest.join("note.txt"), b"12345").unwrap();
    let plan = prepare(
        clipboard(src.clone(), Action::Copy),
        &dest,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(plan.comparisons.len(), 1);
    assert!(plan.comparisons[0].source.contains("3 bytes"));
    assert!(plan.comparisons[0].destination.contains("5 bytes"));
    let mut ops = Operations::default();
    let (_tx, rx) = mpsc::sync_channel(2);
    ops.receiver = Some(rx);
    for _ in 0..12 {
        ops.start(
            Job {
                sources: vec![src.clone()],
                destination: Some(dest.clone()),
                action: Action::Copy,
            },
            None,
            0,
            Arc::new(|| {}),
        );
    }
    assert_eq!(ops.queue.len(), 8);
    assert_eq!(ops.transfers.len(), 8);
    assert!(ops.message.as_ref().unwrap().contains("full"));
}
#[cfg(windows)]
#[test]
fn native_copy_reports_real_byte_counters_through_headless_progress_adapter() {
    let f = Fixture::new();
    let dest = f.0.join("Dest");
    std::fs::create_dir(&dest).unwrap();
    let source = f.0.join("bytes.bin");
    let data = vec![0x5au8; 4 * 1024 * 1024];
    std::fs::write(&source, &data).unwrap();
    let samples = Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed = samples.clone();
    let outcome = native::perform(
        &Job {
            sources: vec![source],
            destination: Some(dest.clone()),
            action: Action::Copy,
        },
        Arc::new(AtomicBool::new(false)),
        Arc::new(move |p| {
            observed.lock().unwrap().push(p);
        }),
    );
    assert!(outcome.error.is_none(), "{outcome:?}");
    assert_eq!(std::fs::read(dest.join("bytes.bin")).unwrap(), data);
    assert!(
        samples
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.bytes_total.is_some_and(|n| n >= 4 * 1024 * 1024)),
        "Windows must forward real byte counters through the custom progress interface"
    );
}
