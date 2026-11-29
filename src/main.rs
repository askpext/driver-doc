#![forbid(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod icons;
mod inventory;
#[cfg(test)]
mod tests;
mod ui;

use inventory::Inventory;
use rune::{AppSpec, Image, ImageCache, TextEdit, Tx, Waker};
use std::sync::mpsc::{self, Receiver};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Overview,
    Category,
    Device,
    Changes,
}

struct State {
    inventory: Option<Inventory>,
    baseline: Option<Inventory>,
    receiver: Option<Receiver<Result<Inventory, String>>>,
    waker: Option<Waker>,
    background: Option<Image>,
    query: TextEdit,
    category: String,
    selected: Option<String>,
    hovered_category: Option<&'static str>,
    page: Page,
    scanning: bool,
    problems_only: bool,
    notice: Option<String>,
}

impl State {
    fn open_category(&mut self, category: &str) {
        self.hovered_category = None;
        self.category = category.into();
        self.query = TextEdit::new("");
        self.selected = None;
        self.problems_only = false;
        self.page = Page::Category;
    }
    fn back(&mut self) {
        self.page = if self.page == Page::Device {
            Page::Category
        } else {
            Page::Overview
        };
    }
    fn init() -> Self {
        let (baseline, mut notice) = match inventory::load_baseline() {
            Ok(baseline) => (baseline, None),
            Err(e) => (None, Some(e)),
        };
        let args: Vec<_> = std::env::args().collect();
        let inventory = args
            .iter()
            .position(|a| a == "--inventory")
            .and_then(|i| args.get(i + 1))
            .and_then(|path| {
                match std::fs::read(path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| {
                        serde_json::from_slice::<Inventory>(&bytes).map_err(|e| e.to_string())
                    }) {
                    Ok(mut value) => {
                        value.normalize();
                        Some(value)
                    }
                    Err(e) => {
                        notice = Some(format!("Could not load inventory: {e}"));
                        None
                    }
                }
            });
        let selected = inventory
            .as_ref()
            .and_then(|i| i.drivers.first())
            .map(|d| d.id.clone());
        Self {
            inventory,
            baseline,
            receiver: None,
            waker: None,
            background: None,
            query: TextEdit::new(""),
            category: "All devices".into(),
            selected,
            hovered_category: None,
            page: Page::Overview,
            scanning: false,
            problems_only: false,
            notice,
        }
    }
    fn scan(&mut self) {
        if self.scanning {
            return;
        }
        let Some(waker) = self.waker.clone() else {
            return;
        };
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        self.scanning = true;
        self.notice = None;
        std::thread::spawn(move || {
            let result = inventory::scan();
            let _ = sender.send(result);
            waker();
        });
    }
    fn visible(&self) -> Vec<&inventory::Driver> {
        let query = self.query.text.trim().to_lowercase();
        self.inventory
            .as_ref()
            .map(|i| {
                i.drivers
                    .iter()
                    .filter(|d| {
                        (self.category == "All devices" || d.category() == self.category)
                            && (!self.problems_only || d.has_problem())
                            && d.matches(&query)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    fn save_snapshot(&mut self) {
        let Some(current) = self.inventory.as_ref() else {
            return;
        };
        match inventory::save_baseline(current) {
            Ok(()) => {
                self.baseline = Some(current.clone());
                self.notice = Some(
                    "Snapshot saved. Future scans will compare against this inventory.".into(),
                );
            }
            Err(e) => self.notice = Some(format!("Could not save snapshot: {e}")),
        }
    }
}

fn setup(state: &mut State, waker: Waker) {
    let cache = ImageCache::new(waker.clone());
    let background = cache.load(include_bytes!("../assets/background.png").as_slice());
    if let Err(error) = background.wait() {
        state.notice = Some(format!("The background could not be loaded: {error}"));
    }
    state.background = Some(background);
    state.waker = Some(waker);
    if state.inventory.is_none() {
        state.scan();
    }
}

fn poll(state: &mut State, _: f64, _: &mut Tx) -> bool {
    let Some(receiver) = &state.receiver else {
        return false;
    };
    match receiver.try_recv() {
        Ok(result) => {
            state.scanning = false;
            state.receiver = None;
            match result {
                Ok(inventory) => {
                    if !inventory
                        .drivers
                        .iter()
                        .any(|d| state.selected.as_deref() == Some(&d.id))
                    {
                        state.selected = inventory.drivers.first().map(|d| d.id.clone());
                    }
                    state.inventory = Some(inventory);
                }
                Err(e) => state.notice = Some(e),
            }
            true
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            state.scanning = false;
            state.receiver = None;
            state.notice = Some("The inventory worker stopped. Try scanning again.".into());
            true
        }
        Err(mpsc::TryRecvError::Empty) => false,
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if let Some(index) = args.iter().position(|a| a == "--scan-json") {
        let Some(path) = args.get(index + 1) else {
            eprintln!("--scan-json requires an output path");
            std::process::exit(2);
        };
        match inventory::scan().and_then(|inventory| {
            let bytes = serde_json::to_vec_pretty(&inventory).map_err(|e| e.to_string())?;
            std::fs::write(path, bytes).map_err(|e| e.to_string())?;
            println!("Saved {} drivers to {path}", inventory.drivers.len());
            Ok(())
        }) {
            Ok(()) => return,
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    rune::run(AppSpec {
        min_size: Some((1180.0, 760.0)),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(|s, event, _| {
            if event.key == rune::Key::Escape && s.page != Page::Overview {
                s.back();
                true
            } else {
                false
            }
        }),
        scenes: &[
            ("sound", |s| s.open_category("Audio")),
            ("graphics", |s| s.open_category("Graphics")),
            ("device", |s| {
                s.open_category("Graphics");
                s.selected = s.visible().first().map(|d| d.id.clone());
                s.page = Page::Device;
            }),
            ("changes", |s| s.page = Page::Changes),
        ],
        ..AppSpec::new("Driver Doc", (1480.0, 960.0), State::init, ui::view)
    });
}
