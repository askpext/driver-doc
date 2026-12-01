use super::*;
use std::sync::atomic::AtomicUsize;
struct Fake(Arc<AtomicUsize>);
impl WorkerBackend for Fake {
    fn read(&mut self) -> Snapshot {
        self.0.fetch_add(1, Ordering::Relaxed);
        Snapshot::default()
    }
    fn apply(&mut self, _: Action) -> Result<(), String> {
        Ok(())
    }
    fn refresh(&mut self) {}
}
#[test]
fn worker_sleeps_without_sampling_when_hidden_and_resumes_on_demand() {
    let reads = Arc::new(AtomicUsize::new(0));
    let count = reads.clone();
    let visible = Arc::new(AtomicBool::new(false));
    let active = visible.clone();
    let (tx, rx) = mpsc::sync_channel(8);
    let (events, results) = mpsc::sync_channel(4);
    let worker =
        std::thread::spawn(move || run_backend(rx, events, active, Arc::new(|| {}), Fake(count)));
    assert!(results.recv_timeout(Duration::from_millis(60)).is_err());
    assert_eq!(reads.load(Ordering::Relaxed), 0);
    visible.store(true, Ordering::Relaxed);
    tx.send(Command::Wake).unwrap();
    assert!(matches!(
        results.recv_timeout(Duration::from_secs(2)),
        Ok(Event::Update(_, None))
    ));
    visible.store(false, Ordering::Relaxed);
    tx.send(Command::Wake).unwrap();
    let last = reads.load(Ordering::Relaxed);
    assert!(results.recv_timeout(Duration::from_millis(80)).is_err());
    assert_eq!(reads.load(Ordering::Relaxed), last);
    tx.send(Command::Quit).unwrap();
    worker.join().unwrap();
}
#[test]
fn write_requests_are_bounded_targeted_and_failures_clear_preview() {
    let mut s = ControlState::default();
    s.active = true;
    s.snapshot = Some(Snapshot {
        audio: Some(Audio {
            id: "device-a".into(),
            name: "Fixture output".into(),
            volume: 30,
            muted: false,
            outputs: vec![],
            switch_available: false,
        }),
        ..Snapshot::default()
    });
    let (tx, rx) = mpsc::sync_channel(2);
    s.command = Some(tx);
    s.commit_volume(255);
    let serial = match rx.recv().unwrap() {
        Command::Apply(serial, Action::Volume { device, percent }) => {
            assert_eq!(device, "device-a");
            assert_eq!(percent, 100);
            serial
        }
        _ => panic!("missing volume request"),
    };
    s.commit_volume(10);
    assert!(rx.try_recv().is_err());
    s.preview_volume = Some(100);
    let (events, results) = mpsc::sync_channel(2);
    s.receiver = Some(results);
    events
        .send(Event::Update(
            s.snapshot.clone().unwrap(),
            Some((serial, Err("Fixture device was removed".into()))),
        ))
        .unwrap();
    assert!(s.poll());
    assert!(s.pending.is_none());
    assert!(s.preview_volume.is_none());
    assert_eq!(s.volume(), Some(30));
    assert!(s.notice.as_ref().unwrap().contains("removed"));
    s.pause();
    let _ = rx.recv().unwrap();
    s.commit_volume(20);
    assert!(rx.try_recv().is_err());
}
#[cfg(windows)]
#[test]
fn native_snapshot_reads_controls_without_changing_any_setting() {
    let mut backend = native::Backend::new().unwrap();
    let snapshot = backend.read();
    if let Some(audio) = &snapshot.audio {
        assert!(audio.volume <= 100);
        assert!(!audio.id.is_empty());
        assert!(audio.outputs.len() <= 64);
    }
    assert!(snapshot.brightness.len() <= 8);
    assert!(
        snapshot
            .brightness
            .iter()
            .all(|b| b.percent <= 100 && !b.id.is_empty())
    );
    assert!(snapshot.radios.len() <= 16);
    if let Some(battery) = snapshot.battery {
        assert!(battery.percent.is_none_or(|v| v <= 100));
    }
}
#[test]
fn app_volume_requests_keep_session_targets_and_preview_clears_after_readback() {
    let mut state = ControlState::default();
    state.active = true;
    state.mixer_open = true;
    state.snapshot = Some(Snapshot {
        mixer: vec![AppAudio {
            id: "app".into(),
            name: "Fixture player".into(),
            targets: vec!["output-a|instance-1".into(), "output-a|instance-2".into()],
            volume: 42,
            muted: false,
            mixed: false,
            peak: Some(0.1),
            icon: None,
        }],
        ..Snapshot::default()
    });
    let (tx, rx) = mpsc::sync_channel(4);
    state.command = Some(tx);
    state.preview_app = Some(("app".into(), 255));
    state.commit_app("app", 255);
    let serial = match rx.recv().unwrap() {
        Command::Apply(serial, Action::AppVolume { targets, percent }) => {
            assert_eq!(targets, vec!["output-a|instance-1", "output-a|instance-2"]);
            assert_eq!(percent, 100);
            serial
        }
        _ => panic!("missing app volume command"),
    };
    state.commit_app("app", 20);
    assert!(rx.try_recv().is_err());
    let (events, results) = mpsc::sync_channel(2);
    state.receiver = Some(results);
    events
        .send(Event::Update(
            state.snapshot.clone().unwrap(),
            Some((serial, Err("session ended".into()))),
        ))
        .unwrap();
    state.poll();
    assert!(state.preview_app.is_none());
    assert_eq!(state.app_volume("app"), Some(42));
    assert!(state.notice.as_ref().unwrap().contains("ended"));
    state.commit_app("missing", 30);
    assert!(rx.try_recv().is_err());
    state.pause();
    let _ = rx.recv().unwrap();
    state.commit_app("app", 20);
    assert!(rx.try_recv().is_err());
}
#[test]
fn mixer_fast_sampling_is_opt_in_does_not_rescan_controls_and_stops_when_hidden() {
    struct MixerFake {
        reads: Arc<AtomicUsize>,
        levels: Arc<AtomicUsize>,
        open: bool,
    }
    impl WorkerBackend for MixerFake {
        fn read(&mut self) -> Snapshot {
            self.reads.fetch_add(1, Ordering::Relaxed);
            Snapshot::default()
        }
        fn apply(&mut self, _: Action) -> Result<(), String> {
            Ok(())
        }
        fn refresh(&mut self) {}
        fn mixer(&mut self, on: bool) {
            self.open = on;
        }
        fn levels(&mut self) -> Vec<(String, Option<f32>)> {
            assert!(self.open);
            let count = self.levels.fetch_add(1, Ordering::Relaxed);
            vec![("app".into(), Some(count as f32 / 64.0))]
        }
    }
    let reads = Arc::new(AtomicUsize::new(0));
    let peaks = Arc::new(AtomicUsize::new(0));
    let visible = Arc::new(AtomicBool::new(true));
    let backend = MixerFake {
        reads: reads.clone(),
        levels: peaks.clone(),
        open: false,
    };
    let active = visible.clone();
    let (tx, rx) = mpsc::sync_channel(8);
    let (events, results) = mpsc::sync_channel(16);
    let worker =
        std::thread::spawn(move || run_backend(rx, events, active, Arc::new(|| {}), backend));
    results.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(results.recv_timeout(Duration::from_millis(150)).is_err());
    assert_eq!(peaks.load(Ordering::Relaxed), 0);
    tx.send(Command::Mixer(true)).unwrap();
    assert!(matches!(
        results.recv_timeout(Duration::from_secs(2)),
        Ok(Event::Update(_, None))
    ));
    assert!(matches!(
        results.recv_timeout(Duration::from_secs(2)),
        Ok(Event::Levels(_))
    ));
    assert_eq!(
        reads.load(Ordering::Relaxed),
        2,
        "meter sampling must not run WMI or rescan full controls"
    );
    tx.send(Command::Mixer(false)).unwrap();
    while !matches!(
        results.recv_timeout(Duration::from_secs(2)),
        Ok(Event::Update(_, None))
    ) {}
    let before = peaks.load(Ordering::Relaxed);
    assert!(results.recv_timeout(Duration::from_millis(160)).is_err());
    assert_eq!(peaks.load(Ordering::Relaxed), before);
    visible.store(false, Ordering::Relaxed);
    tx.send(Command::Wake).unwrap();
    let reads_before = reads.load(Ordering::Relaxed);
    assert!(results.recv_timeout(Duration::from_millis(160)).is_err());
    assert_eq!(reads.load(Ordering::Relaxed), reads_before);
    tx.send(Command::Quit).unwrap();
    worker.join().unwrap();
}
#[cfg(windows)]
#[test]
fn native_mixer_reads_bounded_sessions_without_any_setting_writes() {
    let mut backend = native::Backend::new().unwrap();
    backend.mixer(true);
    let snapshot = backend.read();
    assert!(snapshot.mixer.len() <= 32);
    for app in &snapshot.mixer {
        assert!(!app.targets.is_empty());
        assert!(app.targets.len() <= 128);
        assert!(app.volume <= 100);
        assert!(app.peak.is_none_or(|p| (0.0..=1.0).contains(&p)));
        assert!(app.icon.as_ref().is_none_or(|p| p.len() == 48 * 48 * 4));
    }
    let _ = backend.levels();
    backend.mixer(false);
    assert!(backend.levels().is_empty());
    assert!(backend.read().mixer.is_empty());
}
