//! Process sampling is lazy, bounded, and independent of the UI thread.
use rune::{TextEdit, Waker};
use std::{
    collections::VecDeque,
    sync::mpsc::{self, Receiver, Sender, SyncSender},
    time::{Duration, Instant},
};

#[cfg(windows)]
#[allow(unsafe_code)]
mod native;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub pid: u32,
    pub created: u64,
}

#[derive(Clone, Debug)]
pub struct Process {
    pub identity: Identity,
    pub name: String,
    pub cpu: Option<f64>,
    pub memory: Option<u64>,
    pub path: Option<String>,
    pub end_blocked: Option<String>,
    pub has_window: bool,
}

#[derive(Clone, Debug)]
pub struct AppGroup {
    pub key: String,
    pub name: String,
    pub representative: usize,
    pub count: usize,
    pub cpu: Option<f64>,
    pub memory: Option<u64>,
    has_window: bool,
}

pub fn app_groups(snapshot: &Snapshot, sort: Sort) -> Vec<AppGroup> {
    let mut groups: Vec<AppGroup> = Vec::new();
    let mut lookup = std::collections::HashMap::new();
    for (index, process) in snapshot.processes.iter().enumerate() {
        // Match an executable's full path; two unrelated apps with the same
        // executable name must never be collapsed into one card.
        let key = process
            .path
            .as_ref()
            .map(|p| p.to_lowercase())
            .unwrap_or_else(|| {
                format!("pid:{}:{}", process.identity.pid, process.identity.created)
            });
        if let Some(&group_index) = lookup.get(&key) {
            let group: &mut AppGroup = &mut groups[group_index];
            group.count += 1;
            group.cpu = group.cpu.zip(process.cpu).map(|(a, b)| (a + b).min(100.0));
            group.memory = group
                .memory
                .zip(process.memory)
                .map(|(a, b)| a.saturating_add(b));
            if process.has_window && !group.has_window {
                group.representative = index;
            }
            group.has_window |= process.has_window;
        } else {
            lookup.insert(key.clone(), groups.len());
            let stem = process
                .name
                .strip_suffix(".exe")
                .or_else(|| process.name.strip_suffix(".EXE"))
                .unwrap_or(&process.name);
            let name = match stem.to_lowercase().as_str() {
                "driver-doc" | "nook" => "Nook".into(),
                "msedge" => "Microsoft Edge".into(),
                "chrome" => "Google Chrome".into(),
                "firefox" => "Firefox".into(),
                "code" => "Visual Studio Code".into(),
                _ => {
                    let mut chars = stem.chars();
                    chars.next().map_or_else(String::new, |c| {
                        c.to_uppercase().collect::<String>() + chars.as_str()
                    })
                }
            };
            groups.push(AppGroup {
                key,
                name,
                representative: index,
                count: 1,
                cpu: process.cpu,
                memory: process.memory,
                has_window: process.has_window,
            });
        }
    }
    groups.retain(|group| group.has_window);
    groups.sort_by(|a, b| {
        let order = match sort {
            Sort::Memory => b.memory.cmp(&a.memory),
            Sort::Cpu => b.cpu.unwrap_or(-1.0).total_cmp(&a.cpu.unwrap_or(-1.0)),
            Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        };
        order.then_with(|| a.key.cmp(&b.key))
    });
    groups
}

/// A description of current utilization, never a hardware score or diagnosis.
pub fn workload(snapshot: Option<&Snapshot>) -> &'static str {
    let Some(snapshot) = snapshot else {
        return "Measuring";
    };
    let Some(cpu) = snapshot.cpu else {
        return "Measuring";
    };
    if snapshot.memory_total == 0 {
        return "Measuring";
    }
    let ram = snapshot.memory_used as f64 / snapshot.memory_total as f64 * 100.0;
    if cpu >= 80.0 || ram >= 90.0 {
        "Busy"
    } else if cpu >= 40.0 || ram >= 75.0 {
        "In use"
    } else {
        "Light"
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub cpu: Option<f64>,
    pub memory_used: u64,
    pub memory_total: u64,
    pub processes: Vec<Process>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Memory,
    Cpu,
    Name,
}

enum Command {
    Active(bool),
    End(Process),
    Quit,
}
enum Event {
    Snapshot(Result<Snapshot, String>, Instant),
    Ended(Result<String, String>),
}

pub const HISTORY_SAMPLES: usize = 31;
#[derive(Clone, Debug)]
struct HistorySample {
    serial: u64,
    at: Instant,
    cpu: Option<f64>,
    memory: Option<f64>,
}
#[derive(Default)]
pub struct History {
    samples: VecDeque<HistorySample>,
    serial: u64,
    since: Option<Instant>,
}
impl History {
    pub fn clear(&mut self) {
        self.samples.clear();
        self.since = Some(Instant::now());
    }
    pub fn record(&mut self, snapshot: &Snapshot, at: Instant) {
        if self.since.is_some_and(|start| at < start) {
            return;
        }
        if self.samples.len() == HISTORY_SAMPLES {
            self.samples.pop_front();
        }
        self.serial = self.serial.wrapping_add(1);
        self.samples.push_back(HistorySample {
            serial: self.serial,
            at,
            cpu: snapshot
                .cpu
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(0.0, 100.0)),
            memory: (snapshot.memory_total > 0).then(|| {
                (snapshot.memory_used as f64 / snapshot.memory_total as f64 * 100.0)
                    .clamp(0.0, 100.0)
            }),
        });
    }
    pub fn bins(&self, sort: Sort) -> [Option<(u64, f64)>; HISTORY_SAMPLES] {
        let mut bins = [None; HISTORY_SAMPLES];
        let Some(latest) = self.samples.back() else {
            return bins;
        };
        for sample in &self.samples {
            let Some(age) = latest.at.checked_duration_since(sample.at) else {
                continue;
            };
            if age.as_secs_f64() > 60.0 {
                continue;
            }
            let slot = 30_usize.saturating_sub((age.as_secs_f64() / 2.0).round() as usize);
            let value = if sort == Sort::Cpu {
                sample.cpu
            } else {
                sample.memory
            };
            bins[slot] = value.map(|value| (sample.serial, value));
        }
        bins
    }
}
struct Worker {
    commands: Sender<Command>,
    events: Receiver<Event>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Quit);
    }
}

pub struct ProcessState {
    pub history: History,
    pub show_all: bool,
    pub snapshot: Option<Snapshot>,
    pub query: TextEdit,
    pub sort: Sort,
    pub selected: Option<Identity>,
    pub pending_end: Option<Process>,
    pub ending: bool,
    pub notice: Option<String>,
    pub active: bool,
    worker: Option<Worker>,
}
impl Default for ProcessState {
    fn default() -> Self {
        Self {
            history: History::default(),
            show_all: false,
            snapshot: None,
            query: TextEdit::new(""),
            sort: Sort::Memory,
            selected: None,
            pending_end: None,
            ending: false,
            notice: None,
            active: false,
            worker: None,
        }
    }
}
impl ProcessState {
    pub fn activate(&mut self, waker: Waker) {
        if self.active && self.worker.is_some() {
            return;
        }
        self.history.clear();
        if self.worker.is_none() {
            let (commands, receiver) = mpsc::channel();
            // If UI delivery stalls, old samples cannot accumulate without bound.
            let (sender, events) = mpsc::sync_channel(2);
            std::thread::spawn(move || run(receiver, sender, waker));
            self.worker = Some(Worker { commands, events });
        }
        self.active = true;
        if let Some(worker) = &self.worker {
            let _ = worker.commands.send(Command::Active(true));
        }
    }
    pub fn pause(&mut self) {
        self.active = false;
        if let Some(worker) = &self.worker {
            let _ = worker.commands.send(Command::Active(false));
        }
    }
    pub fn selected(&self) -> Option<&Process> {
        self.snapshot
            .as_ref()?
            .processes
            .iter()
            .find(|p| self.selected.as_ref() == Some(&p.identity))
    }
    pub fn ordered(&self) -> Vec<usize> {
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };
        let query = self.query.text.trim().to_lowercase();
        let mut indices: Vec<_> = snapshot
            .processes
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                query.is_empty()
                    || p.name.to_lowercase().contains(&query)
                    || p.identity.pid.to_string().contains(&query)
            })
            .map(|(i, _)| i)
            .collect();
        indices.sort_by(|&a, &b| {
            let (a, b) = (&snapshot.processes[a], &snapshot.processes[b]);
            let order = match self.sort {
                Sort::Memory => b.memory.cmp(&a.memory),
                Sort::Cpu => b.cpu.unwrap_or(-1.0).total_cmp(&a.cpu.unwrap_or(-1.0)),
                Sort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };
            order.then_with(|| a.identity.pid.cmp(&b.identity.pid))
        });
        indices
    }
    pub fn request_end(&mut self) {
        if let Some(identity) = self.selected.clone() {
            self.request_end_for(&identity);
        }
    }
    pub fn request_end_for(&mut self, identity: &Identity) {
        if !self.ending && self.pending_end.is_none() {
            self.pending_end = self
                .snapshot
                .as_ref()
                .and_then(|s| {
                    s.processes
                        .iter()
                        .find(|p| &p.identity == identity && p.end_blocked.is_none())
                })
                .cloned();
        }
    }
    pub fn confirm_end(&mut self) {
        let Some(process) = self.pending_end.take() else {
            return;
        };
        if let Some(worker) = &self.worker {
            match worker.commands.send(Command::End(process)) {
                Ok(()) => {
                    self.ending = true;
                    self.notice = None;
                }
                Err(_) => {
                    self.notice =
                        Some("Process monitoring stopped. Reopen Processes to retry.".into())
                }
            }
        }
    }
    pub fn poll(&mut self) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        let mut changed = false;
        loop {
            match worker.events.try_recv() {
                Ok(Event::Snapshot(result, at)) => {
                    changed = true;
                    match result {
                        Ok(snapshot) => {
                            self.history.record(&snapshot, at);
                            if !snapshot
                                .processes
                                .iter()
                                .any(|p| Some(&p.identity) == self.selected.as_ref())
                            {
                                self.selected = None;
                                // Keep an open confirmation's original identity; the native
                                // operation will reject a vanished/replaced PID.
                            }
                            self.snapshot = Some(snapshot);
                        }
                        Err(error) => self.notice = Some(error),
                    }
                }
                Ok(Event::Ended(result)) => {
                    changed = true;
                    self.ending = false;
                    self.notice = Some(match result {
                        Ok(message) => message,
                        Err(error) => format!("Could not end task: {error}"),
                    });
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.active = false;
                    self.ending = false;
                    self.notice =
                        Some("Process monitoring stopped. Switch away and back to retry.".into());
                    return true;
                }
            }
        }
        changed
    }
}

fn run(commands: Receiver<Command>, events: SyncSender<Event>, waker: Waker) {
    #[cfg(windows)]
    let mut sampler = native::Sampler::default();
    let mut active = false;
    loop {
        let command = if active {
            commands.recv_timeout(Duration::from_secs(2))
        } else {
            commands
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        };
        match command {
            Ok(Command::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Command::Active(value)) => {
                active = value;
                #[cfg(windows)]
                sampler.reset();
                if !active {
                    continue;
                }
            }
            Ok(Command::End(process)) => {
                #[cfg(windows)]
                let result = native::end_task(&process)
                    .map(|()| format!("Ended {} (PID {}).", process.name, process.identity.pid));
                #[cfg(not(windows))]
                let result = Err(format!(
                    "Ending {} is supported on Windows only.",
                    process.name
                ));
                if events.send(Event::Ended(result)).is_err() {
                    break;
                }
                waker();
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if active {
            #[cfg(windows)]
            let result = sampler.sample();
            #[cfg(not(windows))]
            let result = Err("Process monitoring is supported on Windows only.".into());
            if events
                .try_send(Event::Snapshot(result, Instant::now()))
                .is_ok()
            {
                waker();
            }
        }
    }
}

pub fn cpu_percent(delta_ticks: u64, elapsed_seconds: f64, logical_processors: u32) -> Option<f64> {
    if elapsed_seconds <= 0.0 || logical_processors == 0 {
        return None;
    }
    Some(
        (delta_ticks as f64 / 10_000_000.0 / elapsed_seconds / logical_processors as f64 * 100.0)
            .clamp(0.0, 100.0),
    )
}

pub fn protected_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "system"
            | "registry"
            | "secure system"
            | "memory compression"
            | "system idle process"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "winlogon.exe"
            | "svchost.exe"
            | "fontdrvhost.exe"
            | "dwm.exe"
            | "explorer.exe"
            | "sihost.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "applicationframehost.exe"
            | "textinputhost.exe"
            | "searchhost.exe"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_preserves_unknowns_and_elapsed_time_gaps() {
        let base = Instant::now();
        let mut history = History::default();
        let mut snapshot = Snapshot {
            memory_used: 50,
            memory_total: 100,
            ..Snapshot::default()
        };
        history.record(&snapshot, base);
        assert!(history.bins(Sort::Cpu).iter().all(Option::is_none));
        assert_eq!(history.bins(Sort::Memory)[30].unwrap().1, 50.0);
        snapshot.cpu = Some(20.0);
        history.record(&snapshot, base + Duration::from_secs(2));
        snapshot.cpu = Some(30.0);
        history.record(&snapshot, base + Duration::from_secs(6));
        let bins = history.bins(Sort::Cpu);
        assert_eq!(bins[28].unwrap().1, 20.0);
        assert!(
            bins[29].is_none(),
            "A missing sample must not be filled with invented data"
        );
        assert_eq!(bins[30].unwrap().1, 30.0);
    }

    #[test]
    fn history_is_bounded_and_rejects_queued_samples_from_before_resume() {
        let base = Instant::now();
        let mut history = History::default();
        let snapshot = Snapshot {
            cpu: Some(12.0),
            memory_used: 80,
            memory_total: 100,
            ..Snapshot::default()
        };
        for i in 0..100 {
            history.record(&snapshot, base + Duration::from_secs(i * 2));
        }
        assert_eq!(history.samples.len(), HISTORY_SAMPLES);
        assert_eq!(
            history.bins(Sort::Cpu).iter().flatten().count(),
            HISTORY_SAMPLES
        );
        history.clear();
        history.record(&snapshot, base - Duration::from_secs(1));
        assert!(history.samples.is_empty());
        assert!(history.bins(Sort::Memory).iter().all(Option::is_none));
    }
    #[test]
    fn cpu_is_normalized_across_the_machine_and_clamped() {
        assert_eq!(cpu_percent(20_000_000, 2.0, 8), Some(12.5));
        assert_eq!(cpu_percent(u64::MAX, 1.0, 1), Some(100.0));
        assert_eq!(cpu_percent(1, 0.0, 8), None);
        assert!(protected_name("CSRSS.EXE"));
        assert!(protected_name("explorer.exe"));
        assert!(!protected_name("example.exe"));
    }

    #[cfg(windows)]
    #[test]
    fn monitor_does_no_sampling_while_paused_and_restarts_with_a_fresh_cpu_baseline() {
        let (tx, rx) = mpsc::channel();
        let (events_tx, events) = mpsc::sync_channel(2);
        let thread = std::thread::spawn(move || run(rx, events_tx, std::sync::Arc::new(|| {})));
        tx.send(Command::Active(true)).unwrap();
        assert!(matches!(
            events.recv_timeout(Duration::from_secs(10)).unwrap(),
            Event::Snapshot(Ok(_), _)
        ));
        tx.send(Command::Active(false)).unwrap();
        assert!(
            events.recv_timeout(Duration::from_millis(2300)).is_err(),
            "Inactive monitoring must not produce snapshots"
        );
        tx.send(Command::Active(true)).unwrap();
        match events.recv_timeout(Duration::from_secs(10)).unwrap() {
            Event::Snapshot(Ok(snapshot), _) => {
                assert!(snapshot.processes.iter().all(|p| p.cpu.is_none()))
            }
            _ => panic!("Expected a fresh process sample"),
        }
        tx.send(Command::Quit).unwrap();
        thread.join().unwrap();
    }
}
