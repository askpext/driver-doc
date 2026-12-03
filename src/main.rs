#![deny(unsafe_code)]
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod apps;
mod automation;
mod clipboard;
mod control;
mod discover;
mod downloads;
mod drawing;
mod file_ops;
mod files;
mod icons;
mod inventory;
mod notes;
mod pocket;
mod preview;
mod processes;
mod storage;
#[cfg(test)]
mod tests;
mod transfers;
mod ui;
mod workspaces;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Drivers,
    Processes,
    Storage,
    Files,
    Apps,
    Control,
    Clipboard,
    Transfers,
    Downloads,
    Discover,
    Notes,
    Pocket,
    Workspaces,
    Excalidraw,
}

struct State {
    automation: automation::Automation,
    workspaces: workspaces::Workspaces,
    drawing: drawing::Drawing,
    section: Section,
    processes: processes::ProcessState,
    storage: storage::StorageState,
    files: files::FileState,
    apps: apps::AppState,
    control: control::ControlState,
    clipboard: clipboard::ClipboardState,
    downloads: downloads::Downloads,
    discover: discover::Discover,
    notes: notes::Notes,
    pocket: pocket::Pocket,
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
    fn switch_section(&mut self, section: Section) {
        self.automation.panel = false;
        if self.section == Section::Excalidraw && section != Section::Excalidraw {
            self.drawing.leave();
        }
        self.workspaces.leave();
        if section == Section::Pocket {
            self.pocket.show();
        } else {
            self.pocket.hide();
        }
        if self.section == Section::Notes {
            self.notes.flush();
        }
        if section != Section::Files {
            self.files.preview.close();
        }
        self.section = section;
        if section == Section::Workspaces {
            if let Some(waker) = self.waker.clone() {
                self.workspaces.initialize(waker);
            }
        }
        if section != Section::Downloads {
            self.downloads.hide();
        }
        self.hovered_category = None;
        self.processes.pending_end = None;
        if section == Section::Notes {
            if let Some(waker) = self.waker.clone() {
                self.notes.initialize(waker);
            }
        }
        if section == Section::Discover {
            if let Some(waker) = self.waker.clone() {
                self.discover.open(waker);
            }
        }
        if section == Section::Downloads {
            if let Some(waker) = self.waker.clone() {
                self.downloads.initialize(waker);
            }
        }
        if section == Section::Clipboard {
            if let Some(waker) = self.waker.clone() {
                self.clipboard.initialize(waker);
            }
        }
        if section == Section::Processes {
            if let Some(waker) = self.waker.clone() {
                self.processes.activate(waker);
            }
        } else {
            self.processes.pause();
        }
        if section == Section::Control {
            if let Some(waker) = self.waker.clone() {
                self.control.activate(waker);
            }
        } else {
            self.control.pause();
        }
        if section == Section::Storage && !self.storage.loaded && !self.storage.loading {
            if let Some(waker) = self.waker.clone() {
                self.storage.load_drives(waker);
            }
        }
        if section == Section::Files {
            if let Some(waker) = self.waker.clone() {
                self.files.initialize(waker);
            }
        }
        if section == Section::Apps && !self.apps.loaded && !self.apps.loading {
            if let Some(waker) = self.waker.clone() {
                self.apps.load(waker);
            }
        }
    }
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
            automation: Default::default(),
            workspaces: Default::default(),
            drawing: Default::default(),
            section: Section::Drivers,
            processes: processes::ProcessState::default(),
            storage: storage::StorageState::default(),
            files: files::FileState::default(),
            apps: apps::AppState::default(),
            control: control::ControlState::default(),
            clipboard: clipboard::ClipboardState::default(),
            downloads: Default::default(),
            discover: Default::default(),
            notes: Default::default(),
            pocket: Default::default(),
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
    fn open_workspace_item(&mut self, item: workspaces::Item, tx: &mut Tx) {
        use workspaces::Kind;
        match item.kind {
            Kind::Folder => {
                self.switch_section(Section::Files);
                if let Some(waker) = self.waker.clone() {
                    self.files.navigate(item.target.into(), waker);
                }
            }
            Kind::Note => {
                self.switch_section(Section::Notes);
                if self.notes.loaded {
                    if self
                        .notes
                        .notes
                        .iter()
                        .any(|n| n.id == item.target && !n.trashed)
                    {
                        self.notes.open(&item.target);
                    } else {
                        self.notice = Some("That workspace note is missing or in Trash.".into());
                    }
                } else {
                    self.workspaces.pending_note = Some(item.target);
                }
            }
            Kind::Link => {
                if let Err(e) = tx.open_url_then(&item.target, |s: &mut State, result, _| {
                    if let Err(e) = result {
                        s.notice = Some(format!("Could not open workspace link: {e}"));
                    }
                }) {
                    self.notice = Some(e.to_string());
                }
            }
            Kind::App | Kind::File => {
                if let Err(e) = tx.open_path(item.target) {
                    self.notice = Some(e.to_string());
                }
            }
        }
    }
    fn open_workspace(&mut self, plan: workspaces::Plan, tx: &mut Tx) {
        let external_count = plan
            .items
            .iter()
            .filter(|i| {
                matches!(
                    i.kind,
                    workspaces::Kind::App | workspaces::Kind::File | workspaces::Kind::Link
                )
            })
            .count();
        self.notice = Some(if plan.skipped.is_empty() {
            format!("Workspace ready · {external_count} external open request(s) sent.")
        } else {
            format!(
                "Workspace opened with skipped items: {}",
                plan.skipped.join(" · ")
            )
        });
        let mut folder = None;
        let mut note = None;
        for item in plan.items {
            match item.kind {
                workspaces::Kind::Folder => folder = Some(item),
                workspaces::Kind::Note => note = Some(item),
                _ => {
                    self.open_workspace_item(item, tx);
                }
            }
        }
        if let Some(item) = folder {
            self.open_workspace_item(item, tx);
        }
        if let Some(item) = note {
            self.open_workspace_item(item, tx);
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
    let background = cache.load(include_bytes!("../assets/brand/nook-background.png").as_slice());
    if let Err(error) = background.wait() {
        state.notice = Some(format!("The background could not be loaded: {error}"));
    }
    state.background = Some(background);
    state.waker = Some(waker);
    if state.inventory.is_none() {
        state.scan();
    }
}

fn poll(state: &mut State, _: f64, tx: &mut Tx) -> bool {
    let drawing_changed = state.drawing.poll(tx);
    let processes_changed = state.processes.poll();
    let storage_changed = state.storage.poll();
    let files_changed = state.files.poll(state.waker.clone());
    let apps_changed = state.apps.poll(state.waker.clone());
    let control_changed = state.control.poll();
    let clipboard_changed = state.clipboard.poll();
    let downloads_changed = state.downloads.poll();
    let discover_changed = state.discover.poll();
    let notes_changed = state.notes.poll();
    let (workspaces_changed, workspace_plan) = state.workspaces.poll();
    if let Some(plan) = workspace_plan {
        if state.section == Section::Workspaces {
            state.open_workspace(plan, tx);
        }
    }
    let mut workspace_note_changed = false;
    if state.workspaces.pending_note.is_some()
        && (state.notes.loaded || (!state.notes.loading && state.notes.notice.is_some()))
    {
        if let Some(id) = state.workspaces.pending_note.take() {
            if state.section == Section::Notes
                && state.notes.loaded
                && state.notes.notes.iter().any(|n| n.id == id && !n.trashed)
            {
                state.notes.open(&id);
            } else {
                state.notice = Some(
                    "Could not open the saved workspace note. Check Notes for details.".into(),
                );
            }
            workspace_note_changed = true;
        }
    }
    let pocket_changed = state.pocket.poll(&mut state.notes);
    let automation_changed = automation::poll(state, tx);
    let background_changed = processes_changed
        || storage_changed
        || files_changed
        || apps_changed
        || control_changed
        || clipboard_changed
        || downloads_changed
        || discover_changed
        || notes_changed
        || pocket_changed
        || automation_changed;
    let background_changed =
        background_changed || workspaces_changed || workspace_note_changed || drawing_changed;
    if apps_changed && state.section == Section::Apps {
        tx.animated();
    }
    if files_changed && matches!(state.section, Section::Files | Section::Transfers) {
        tx.animated();
    }
    if processes_changed && state.section == Section::Processes {
        tx.animated();
    }
    if storage_changed && state.section == Section::Storage && !state.storage.scanning {
        tx.animated();
    }
    let Some(receiver) = &state.receiver else {
        return background_changed;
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
        Err(mpsc::TryRecvError::Empty) => background_changed,
    }
}

fn main() {
    let cli_args: Vec<_> = std::env::args().skip(1).collect();
    if let Some(code) = automation::run_cli(&cli_args) {
        std::process::exit(code);
    }
    #[cfg(target_os = "windows")]
    rune::set_app_icon_resource(101);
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
    rune::App::new(AppSpec {
        min_size: Some((1180.0, 760.0)),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(|s, event, tx| {
            if s.automation.panel {
                if event.key == rune::Key::Escape {
                    s.automation.panel = false;
                    return true;
                }
                return false;
            }
            if s.section == Section::Workspaces {
                return ui::workspaces_key(s, event, tx);
            }
            if s.section == Section::Notes {
                return ui::notes_key(s, event, tx);
            }
            if s.section == Section::Downloads {
                if event.key == rune::Key::Command('l') {
                    tx.focus("downloads-url", true);
                    return true;
                }
                if event.key == rune::Key::Escape {
                    s.downloads.changing_folder = false;
                    return true;
                }
                return false;
            }
            if s.section == Section::Transfers {
                if event.key == rune::Key::Escape {
                    s.files.operations.pending = None;
                    return true;
                }
                return false;
            }
            if s.section == Section::Clipboard {
                if event.key == rune::Key::Command('f') {
                    tx.focus("clipboard-search", true);
                    return true;
                }
                if event.key == rune::Key::Escape {
                    s.clipboard.selected = None;
                    s.clipboard.confirm_clear = false;
                    return true;
                }
                return false;
            }
            if s.section == Section::Control && event.key == rune::Key::Escape {
                s.control.output_picker = false;
                if s.control.mixer_open {
                    s.control.set_mixer(false);
                }
                return true;
            }
            if s.section == Section::Apps {
                if event.key == rune::Key::Escape {
                    s.apps.pending = None;
                    s.apps.selected = None;
                    return true;
                }
                if event.key == rune::Key::Command('f') {
                    tx.focus("apps-search", true);
                    return true;
                }
                return false;
            }
            if s.section == Section::Files {
                return ui::files_key(s, event, tx);
            }
            if event.key == rune::Key::Escape && s.section == Section::Storage {
                if s.storage.scanning {
                    s.storage.cancel();
                } else {
                    s.storage.back();
                }
                true
            } else if event.key == rune::Key::Escape && s.section == Section::Processes {
                s.processes.pending_end = None;
                s.processes.selected = None;
                true
            } else if event.key == rune::Key::Escape && s.page != Page::Overview {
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
        ..AppSpec::new("Nook", (1480.0, 960.0), State::init, ui::view)
    })
    .on_window(drawing::bind_window)
    .on_close_request(|s, _| {
        if s.drawing.request_close() {
            rune::CloseResponse::Defer
        } else {
            rune::CloseResponse::Close
        }
    })
    .on_close(|s, _| s.drawing.close())
    .on_visibility(|s, visible, _| {
        s.drawing.visibility(visible);
        if visible && s.section == Section::Pocket {
            s.pocket.show();
        } else {
            s.pocket.hide();
        }
        if visible && s.section == Section::Downloads {
            if let Some(waker) = s.waker.clone() {
                s.downloads.initialize(waker);
            }
        } else {
            s.downloads.hide();
        }
        if visible && s.section == Section::Control {
            if let Some(waker) = s.waker.clone() {
                s.control.activate(waker);
            }
        } else {
            s.control.pause();
        }
        if visible && s.section == Section::Processes {
            if let Some(waker) = s.waker.clone() {
                s.processes.activate(waker);
            }
        } else {
            s.processes.pause();
        }
    })
    .run();
}
