use super::*;
use inventory::{Driver, Inventory};
use rune::{Env, Runtime};

pub(crate) fn state() -> State {
    let drivers = [
        ("gpu", "Example graphics", "DISPLAY", 0),
        ("wifi", "Example network", "NET", 28),
    ]
    .into_iter()
    .map(|(id, name, class, problem)| Driver {
        id: id.into(),
        name: name.into(),
        class: class.into(),
        provider: "Example vendor".into(),
        version: "1.2.3".into(),
        date: "2026-01-01".into(),
        inf: "oem1.inf".into(),
        signed: true,
        problem: Some(problem),
    })
    .collect();
    State {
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
        inventory: Some(Inventory {
            computer: "TEST-PC".into(),
            captured_at: "2026-11-29".into(),
            drivers,
        }),
        baseline: None,
        receiver: None,
        waker: None,
        background: None,
        query: TextEdit::new(""),
        category: "All devices".into(),
        selected: Some("gpu".into()),
        hovered_category: None,
        page: Page::Overview,
        scanning: false,
        problems_only: false,
        notice: None,
    }
}

#[test]
fn excalidraw_sidebar_and_canvas_fit_without_exposing_canvas_content_to_agents() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut s = state();
        s.files.operations.active = Some(file_ops::Action::Copy);
        let mut rt = Runtime::new(s, ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        tap(&mut rt, "nav-excalidraw");
        settle(&mut rt);
        assert_eq!(rt.state.section, Section::Excalidraw);
        for key in [
            "nav-excalidraw",
            "nav-workspaces",
            "nav-pocket",
            "nav-transfers",
            "excalidraw-page",
            "excalidraw-canvas",
        ] {
            assert_inside(&rt, key, size);
        }
        let (rect, _) = rt.presented("excalidraw-canvas").unwrap();
        assert!(rect[2] > 600.0 && rect[3] > 300.0);
        assert_eq!(
            automation::inspect(&rt.state, &rt.elements())["private_content_redacted"],
            true
        );
        tap(&mut rt, "nav-drivers");
        assert!(rt.find("nav-excalidraw").is_some());
        assert!(!rt.state.drawing.ready);
    }
}

pub(crate) fn process_state() -> State {
    let mut s = state();
    s.processes.snapshot = Some(processes::Snapshot {
        cpu: Some(24.0),
        memory_used: 8 * 1024_u64.pow(3),
        memory_total: 16 * 1024_u64.pow(3),
        processes: (0..400)
            .map(|i| processes::Process {
                identity: processes::Identity {
                    pid: 1000 + i,
                    created: 42,
                },
                name: format!("Example-{i:03}.exe"),
                cpu: Some(i as f64 / 10.0),
                memory: Some((400 - i) as u64 * 1024 * 1024),
                path: Some(format!(r"C:\Apps\Example-{i:03}.exe")),
                end_blocked: if i == 0 {
                    Some("Protected Windows process".into())
                } else {
                    None
                },
                has_window: i < 10,
            })
            .collect(),
    });
    s
}

#[test]
fn sidebar_switch_preserves_driver_navigation_and_stops_monitoring() {
    let mut s = process_state();
    s.open_category("Graphics");
    let mut rt = Runtime::new(s, ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    tap(&mut rt, "nav-processes");
    assert_eq!(rt.state.section, Section::Processes);
    assert!(rt.find("processes-page").is_some());
    assert!(rt.find("category-grid").is_none());
    assert!(rt.find("nav-changes").is_none());
    tap(&mut rt, "nav-drivers");
    assert_eq!(rt.state.section, Section::Drivers);
    assert_eq!(rt.state.page, Page::Category);
    assert_eq!(rt.state.category, "Graphics");
    assert!(!rt.state.processes.active);
    assert!(rt.find("processes-page").is_none());
}

#[test]
fn process_search_sort_confirmation_and_protection() {
    let mut s = process_state();
    s.section = Section::Processes;
    let mut rt = Runtime::new(s, ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    tap(&mut rt, "show-all-processes");
    // Hundreds of entries do not mount hundreds of rows.
    assert!(rt.find("process-1399-42").is_none());
    tap(&mut rt, "process-1000-42");
    assert!(rt.find("process-details").is_some());
    assert!(rt.find("end-task").is_none());
    tap(&mut rt, "process-1001-42");
    tap(&mut rt, "end-task");
    assert_eq!(
        rt.state
            .processes
            .pending_end
            .as_ref()
            .unwrap()
            .identity
            .pid,
        1001
    );
    assert!(
        !rt.state.processes.ending,
        "Selection and request never terminate a process"
    );
    tap(&mut rt, "cancel-end");
    assert!(rt.state.processes.pending_end.is_none());
    tap(&mut rt, "sort-cpu");
    assert_eq!(rt.state.processes.ordered()[0], 399);
    tap(&mut rt, "sort-name");
    assert_eq!(rt.state.processes.ordered()[0], 0);
    rt.update(|s, _| s.processes.query = TextEdit::new("1399"));
    rt.frame(0.0);
    settle(&mut rt);
    assert_eq!(rt.state.processes.ordered(), vec![399]);
    assert!(rt.find("process-1399-42").is_some());
}

#[test]
fn process_screen_and_confirmation_fit_supported_sizes() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut s = process_state();
        s.section = Section::Processes;
        let mut rt = Runtime::new(s, ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        assert_inside(&rt, "app-cards", size);
        tap(&mut rt, "show-all-processes");
        for key in [
            "sidebar",
            "processes-page",
            "process-list",
            "process-search",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.presented("process-list").unwrap().0[3] >= 100.0);
        tap(&mut rt, "process-1001-42");
        tap(&mut rt, "end-task");
        for key in ["end-confirmation", "confirm-end", "cancel-end"] {
            assert_inside(&rt, key, size);
        }
    }
}

#[test]
fn overview_shows_four_app_cards_and_direct_actions_without_the_raw_list() {
    let mut s = process_state();
    s.section = Section::Processes;
    let mut rt = Runtime::new(s, ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    settle(&mut rt);
    assert!(rt.find("process-overview-title").is_some());
    assert!(rt.find("focus-cpu-history").is_some());
    assert!(rt.find("focus-memory-history").is_some());
    assert!(rt.find("process-list").is_none());
    assert!(rt.find("process-search").is_none());
    assert!(rt.find("app-card-c:\\apps\\example-000.exe").is_some());
    assert!(rt.find("app-card-c:\\apps\\example-003.exe").is_some());
    assert!(rt.find("app-card-c:\\apps\\example-004.exe").is_none());
    assert!(rt.find("quick-end-1000-42").is_none());
    tap(&mut rt, "quick-end-1001-42");
    assert_eq!(
        rt.state
            .processes
            .pending_end
            .as_ref()
            .unwrap()
            .identity
            .pid,
        1001
    );
    assert_inside(&rt, "confirm-end", (1180.0, 760.0));
    tap(&mut rt, "cancel-end");
    assert!(rt.state.processes.selected.is_none());
    tap(&mut rt, "focus-cpu");
    assert_eq!(rt.state.processes.sort, processes::Sort::Cpu);
    assert!(rt.find("app-card-c:\\apps\\example-009.exe").is_some());
    tap(&mut rt, "show-all-processes");
    assert!(rt.find("process-search").is_some());
    tap(&mut rt, "sort-name");
    tap(&mut rt, "process-overview");
    assert_eq!(rt.state.processes.sort, processes::Sort::Memory);
    assert!(rt.find("process-overview-title").is_some());
}

#[test]
fn app_grouping_uses_paths_keeps_unknown_readings_and_selects_the_window_owner() {
    let mut s = process_state();
    let snapshot = s.processes.snapshot.as_mut().unwrap();
    snapshot.processes.truncate(4);
    snapshot.processes[0].has_window = false;
    snapshot.processes[1].path = snapshot.processes[0].path.clone();
    snapshot.processes[0].cpu = Some(2.0);
    snapshot.processes[1].cpu = Some(3.0);
    snapshot.processes[2].name = snapshot.processes[0].name.clone();
    snapshot.processes[2].has_window = false;
    // A separate executable, even with the same filename, is not a helper of app 0.
    snapshot.processes[3].path = Some(r"D:\Other\Example-000.exe".into());
    let groups = processes::app_groups(snapshot, processes::Sort::Memory);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].count, 2);
    assert_eq!(groups[0].representative, 1);
    assert_eq!(groups[0].cpu, Some(5.0));
    snapshot.processes[1].cpu = None;
    assert!(
        processes::app_groups(snapshot, processes::Sort::Memory)[0]
            .cpu
            .is_none()
    );
    assert_eq!(processes::workload(None), "Measuring");
    snapshot.cpu = Some(20.0);
    assert_eq!(processes::workload(Some(snapshot)), "Light");
    snapshot.cpu = Some(40.0);
    assert_eq!(processes::workload(Some(snapshot)), "In use");
    snapshot.memory_used = (snapshot.memory_total * 9).div_ceil(10);
    assert_eq!(processes::workload(Some(snapshot)), "Busy");
}

#[test]
fn chart_samples_slide_into_history_and_the_view_returns_to_idle() {
    use std::time::{Duration, Instant};
    let mut s = process_state();
    s.section = Section::Processes;
    let base = Instant::now();
    s.processes
        .history
        .record(s.processes.snapshot.as_ref().unwrap(), base);
    let mut rt = Runtime::new(s, ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    settle(&mut rt);
    let original = rt.presented("focus-cpu-sample-1").unwrap().0;
    rt.update(move |s, tx| {
        let snapshot = s.processes.snapshot.as_mut().unwrap();
        snapshot.cpu = Some(40.0);
        s.processes
            .history
            .record(snapshot, base + Duration::from_secs(2));
        tx.animated();
    });
    rt.frame(0.0);
    rt.frame(0.07);
    let during = rt.presented("focus-cpu-sample-1").unwrap().0;
    for _ in 0..180 {
        rt.frame(1.0 / 60.0);
    }
    let landed = rt.presented("focus-cpu-sample-1").unwrap().0;
    assert!(landed[0] < original[0], "Older readings move left");
    assert!(
        during[0] > landed[0] && during[0] < original[0],
        "History must travel smoothly rather than snap: {original:?} -> {during:?} -> {landed:?}"
    );
    assert!(
        !rt.frame(0.1),
        "Charts should stop redrawing after their short transition"
    );
}

fn storage_state(report: bool) -> State {
    use std::{path::PathBuf, sync::Arc, time::Duration};
    use storage::{Directory, Drive, Kind, LargeFile, Progress, Report, TypeTotal};
    let mut s = state();
    s.section = Section::Storage;
    s.storage.loaded = true;
    let gib = 1024_u64.pow(3);
    s.storage.drives = vec![Drive {
        root: PathBuf::from(r"C:\"),
        name: "Example drive".into(),
        total: 100 * gib,
        free: 20 * gib,
        available: 20 * gib,
    }];
    if report {
        let mut types = [TypeTotal::default(); 8];
        types[Kind::Video as usize] = TypeTotal {
            bytes: 8 * gib,
            files: 1,
        };
        types[Kind::Documents as usize] = TypeTotal {
            bytes: gib,
            files: 1,
        };
        types[Kind::Archives as usize] = TypeTotal {
            bytes: gib,
            files: 1,
        };
        s.storage.report = Some(Arc::new(Report {
            directories: vec![
                Directory {
                    path: PathBuf::from(r"C:\Example"),
                    parent: None,
                    children: vec![1, 2],
                    direct_bytes: 0,
                    direct_files: 0,
                    bytes: 10 * gib,
                    files: 3,
                },
                Directory {
                    path: PathBuf::from(r"C:\Example\Movies"),
                    parent: Some(0),
                    children: vec![],
                    direct_bytes: 8 * gib,
                    direct_files: 1,
                    bytes: 8 * gib,
                    files: 1,
                },
                Directory {
                    path: PathBuf::from(r"C:\Example\Work"),
                    parent: Some(0),
                    children: vec![3],
                    direct_bytes: 0,
                    direct_files: 0,
                    bytes: 2 * gib,
                    files: 2,
                },
                Directory {
                    path: PathBuf::from(r"C:\Example\Work\Reports"),
                    parent: Some(2),
                    children: vec![],
                    direct_bytes: 2 * gib,
                    direct_files: 2,
                    bytes: 2 * gib,
                    files: 2,
                },
            ],
            largest: vec![LargeFile {
                bytes: 8 * gib,
                path: PathBuf::from(r"C:\Example\Movies\movie.mp4"),
                kind: Kind::Video,
            }],
            types,
            progress: Progress {
                files: 3,
                folders: 4,
                bytes: 10 * gib,
                ..Progress::default()
            },
            cancelled: false,
            elapsed: Duration::from_secs(2),
        }));
    }
    s
}

#[test]
fn storage_is_a_lazy_third_section_with_no_automatic_recursive_scan() {
    let mut s = storage_state(false);
    s.section = Section::Drivers;
    s.open_category("Graphics");
    let mut rt = Runtime::new(s, ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    tap(&mut rt, "nav-storage");
    assert_eq!(rt.state.section, Section::Storage);
    assert!(rt.find("storage-drives").is_some());
    assert!(rt.find(r"drive-C:\").is_some());
    assert!(!rt.state.storage.scanning);
    assert!(!rt.state.processes.active);
    tap(&mut rt, "nav-drivers");
    assert_eq!(rt.state.page, Page::Category);
    assert_eq!(rt.state.category, "Graphics");
}

#[test]
fn storage_drill_down_filter_tabs_and_reveal_use_the_cached_report() {
    use std::sync::Arc;
    let mut rt = Runtime::new(
        storage_state(true),
        ui::view,
        (1480.0, 960.0),
        Env::new(false, 1.0),
    );
    rt.frame(0.0);
    settle(&mut rt);
    let cached = rt.state.storage.report.clone().unwrap();
    tap(&mut rt, "storage-folder-1");
    assert_eq!(rt.state.storage.node, 1);
    assert!(Arc::ptr_eq(
        &cached,
        rt.state.storage.report.as_ref().unwrap()
    ));
    assert!(!rt.state.storage.scanning);
    tap(&mut rt, "storage-up");
    assert_eq!(rt.state.storage.node, 0);
    rt.update(|s, _| s.storage.query = TextEdit::new("Work"));
    rt.frame(0.0);
    settle(&mut rt);
    assert!(rt.find("storage-folder-1").is_none());
    tap(&mut rt, "storage-folder-2");
    assert_eq!(rt.state.storage.node, 2);
    tap(&mut rt, "storage-tab-types");
    assert_eq!(rt.state.storage.node, 0);
    assert_eq!(rt.state.storage.tab, storage::Tab::Types);
    tap(&mut rt, "storage-tab-files");
    tap(&mut rt, "storage-file-0");
    assert_eq!(rt.take_path_requests().len(), 1);
    tap(&mut rt, "storage-up");
    assert!(rt.state.storage.report.is_none());
    assert!(rt.find("storage-drives").is_some());
}

#[test]
fn storage_pool_and_breakdown_fit_both_supported_sizes() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(storage_state(true), ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "sidebar",
            "storage-page",
            "storage-pool",
            "storage-search",
            "storage-breakdown",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.presented("storage-breakdown").unwrap().0[3] >= 90.0);
        tap(&mut rt, "storage-tab-files");
        assert_inside(&rt, "storage-file-0", size);
    }
}

pub(crate) fn settle(rt: &mut Runtime<State>) {
    for _ in 0..65 {
        rt.frame(1.0 / 60.0);
    }
}

fn files_state(folder: bool) -> State {
    let mut s = state();
    s.section = Section::Files;
    s.files.initialized = true;
    s.files.places = [
        ("Downloads", false),
        ("Desktop", false),
        ("Documents", false),
        ("Pictures", false),
        ("Drive C:", true),
    ]
    .into_iter()
    .map(|(name, drive)| files::Place {
        name: name.into(),
        path: format!("C:\\{name}").into(),
        drive,
    })
    .collect();
    if folder {
        s.files.address = TextEdit::new("C:\\Example");
        s.files.listing = Some(std::sync::Arc::new(files::Listing {
            path: "C:\\Example".into(),
            unreadable: 0,
            limited: false,
            entries: (0..500)
                .map(|i| files::Entry {
                    name: format!("File-{i:03}.txt"),
                    search: format!("file-{i:03}.txt"),
                    directory: false,
                    hidden: false,
                    link: false,
                    bytes: i as u64 * 1024,
                    modified: None,
                    readonly: false,
                })
                .collect(),
        }));
    }
    s
}

#[test]
fn files_fourth_section_is_lazy_and_preserves_other_sections() {
    let mut rt = Runtime::new(state(), ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    tap(&mut rt, "nav-files");
    assert_eq!(rt.state.section, Section::Files);
    assert!(rt.find("files-page").is_some());
    assert!(rt.state.files.listing.is_none());
    assert!(!rt.state.files.loading);
    assert!(!rt.state.processes.active);
    tap(&mut rt, "nav-drivers");
    assert!(rt.find("category-grid").is_some());
}

#[test]
fn files_selection_open_filter_and_rename_follow_the_selected_item() {
    let mut rt = Runtime::new(
        files_state(true),
        ui::view,
        (1480.0, 960.0),
        Env::new(false, 1.0),
    );
    rt.frame(0.0);
    settle(&mut rt);
    assert!(rt.find("files-entry-499").is_none());
    assert!(rt.find("files-selection").is_none());
    tap(&mut rt, "files-entry-0");
    assert_eq!(rt.state.files.selected, Some(0));
    tap(&mut rt, "files-open");
    let paths = rt.take_path_requests();
    assert_eq!(paths.len(), 1);
    assert_eq!(
        paths[0].path,
        std::path::PathBuf::from("C:\\Example\\File-000.txt")
    );
    tap(&mut rt, "files-rename");
    assert!(rt.find("files-edit-name").is_some());
    assert_eq!(rt.state.files.name.text, "File-000.txt");
    tap(&mut rt, "files-cancel-edit");
    rt.update(|s, _| s.files.query = TextEdit::new("File-499"));
    rt.frame(0.0);
    settle(&mut rt);
    assert_eq!(rt.state.files.visible().len(), 1);
    assert!(rt.find("files-selection").is_none());
    assert!(rt.find("files-entry-499").is_some());
}

#[test]
fn files_home_list_and_selection_fit_supported_sizes() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        for folder in [false, true] {
            let mut rt = Runtime::new(files_state(folder), ui::view, size, Env::new(false, 1.0));
            rt.frame(0.0);
            settle(&mut rt);
            for key in ["sidebar", "nav-files", "files-page", "files-address"] {
                assert_inside(&rt, key, size);
            }
            let address = rt.presented("files-address").unwrap().0;
            let home = rt.presented("files-home").unwrap().0;
            assert!(
                ((address[1] + address[3] / 2.0) - (home[1] + home[3] / 2.0)).abs() < 1.0,
                "address text must stay vertically centered with Home"
            );
            if folder {
                assert_inside(&rt, "files-search", size);
                assert_inside(&rt, "files-list", size);
                assert!(rt.presented("files-list").unwrap().0[3] >= 100.0);
                tap(&mut rt, "files-entry-0");
                assert_inside(&rt, "files-selection", size);
                tap(&mut rt, "files-rename");
                assert_inside(&rt, "files-edit", size);
                assert!(rt.presented("files-list").unwrap().0[3] >= 90.0);
            } else {
                assert_inside(&rt, "files-place-0", size);
                assert_inside(&rt, "files-place-4", size);
            }
        }
    }
}

#[test]
fn files_delete_is_explicit_and_conflict_dialogs_fit_without_running_operations() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(files_state(true), ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        tap(&mut rt, "files-entry-0");
        for key in ["files-cut", "files-copy", "files-paste", "files-delete"] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "files-delete");
        assert!(matches!(
            rt.state.files.operations.pending,
            Some(file_ops::Pending::Recycle(_))
        ));
        assert!(!rt.state.files.operations.busy());
        for key in [
            "files-operation",
            "files-confirm-delete",
            "files-cancel-operation",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.presented("files-list").unwrap().0[3] >= 60.0);
        tap(&mut rt, "files-cancel-operation");
        assert!(rt.state.files.operations.pending.is_none());
        rt.update(|s, _| {
            s.files.operations.pending = Some(file_ops::Pending::Conflict(file_ops::Plan {
                clipboard: file_ops::Clipboard {
                    sources: vec!["C:\\Source\\File.txt".into()],
                    action: file_ops::Action::Copy,
                    sequence: 0,
                },
                destination: "C:\\Example".into(),
                collisions: vec![true],
                comparisons: vec![],
            }))
        });
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "files-keep-both",
            "files-skip-existing",
            "files-cancel-operation",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "files-cancel-operation");
        assert!(rt.state.files.operations.pending.is_none());
    }
}

#[test]
fn files_delete_key_does_not_recycle_while_editing_text() {
    let mut rt = Runtime::new(
        files_state(true),
        ui::view,
        (1480.0, 960.0),
        Env::new(false, 1.0),
    );
    rt.on_key = Some(ui::files_key);
    rt.frame(0.0);
    settle(&mut rt);
    tap(&mut rt, "files-entry-0");
    rt.update(|_, tx| tx.focus("files-search", true));
    rt.frame(0.0);
    rt.key(rune::KeyEvent {
        key: rune::Key::Delete,
        mods: Default::default(),
    });
    rt.frame(0.0);
    assert!(rt.state.files.operations.pending.is_none());
    rt.update(|_, tx| tx.focus("files-entry-0", true));
    rt.frame(0.0);
    rt.key(rune::KeyEvent {
        key: rune::Key::Delete,
        mods: Default::default(),
    });
    rt.frame(0.0);
    settle(&mut rt);
    assert!(matches!(
        rt.state.files.operations.pending,
        Some(file_ops::Pending::Recycle(_))
    ));
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: Default::default(),
    });
    rt.frame(0.0);
    assert!(rt.state.files.operations.pending.is_none());
}

#[test]
fn files_breadcrumbs_constrain_long_folder_names() {
    let mut s = files_state(true);
    let listing = std::sync::Arc::get_mut(s.files.listing.as_mut().unwrap()).unwrap();
    listing.path = format!(
        "C:\\{}\\{}\\{}\\{}",
        "a".repeat(80),
        "b".repeat(80),
        "c".repeat(80),
        "d".repeat(80)
    )
    .into();
    let mut rt = Runtime::new(s, ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    settle(&mut rt);
    for i in 1..=4 {
        let button = rt.presented(&format!("files-crumb-{i}")).unwrap().0;
        let label = rt.presented(&format!("files-crumb-label-{i}")).unwrap().0;
        assert!(label[0] >= button[0] && label[0] + label[2] <= button[0] + button[2] + 0.5);
    }
}

fn apps_state() -> State {
    let mut s = state();
    s.section = Section::Apps;
    s.apps.loaded = true;
    s.apps.apps = std::sync::Arc::new(
        (0..300)
            .map(|i| {
                let name = format!("Example {i:03}");
                let publisher = "Example publisher".to_owned();
                apps::InstalledApp {
                    id: format!("app-{i}"),
                    name: name.clone(),
                    publisher: publisher.clone(),
                    version: "1.2.3".into(),
                    kind: if i % 2 == 0 {
                        apps::Kind::Desktop
                    } else {
                        apps::Kind::Store
                    },
                    size: if i % 2 == 0 {
                        Some((i + 1) * 1024 * 1024)
                    } else {
                        None
                    },
                    installed: "2026-11-30".into(),
                    location: Some("C:\\Example".into()),
                    icon: String::new(),
                    target: Some(apps::Target::Package(format!("fixture-{i}"))),
                    blocked: if i == 1 {
                        Some("Protected Windows system package.".into())
                    } else {
                        None
                    },
                    search: format!("{name} {publisher}").to_lowercase(),
                }
            })
            .collect(),
    );
    s
}

#[test]
fn apps_is_a_lazy_fifth_section_and_preserves_driver_navigation() {
    let mut s = state();
    s.open_category("Graphics");
    let mut rt = Runtime::new(s, ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    settle(&mut rt);
    tap(&mut rt, "nav-apps");
    assert_eq!(rt.state.section, Section::Apps);
    assert!(rt.find("apps-page").is_some());
    assert!(!rt.state.apps.loading);
    assert!(!rt.state.processes.active);
    tap(&mut rt, "nav-drivers");
    assert_eq!(rt.state.page, Page::Category);
    assert_eq!(rt.state.category, "Graphics");
}
#[test]
fn apps_cards_filter_virtualize_and_require_explicit_uninstall_confirmation() {
    let mut rt = Runtime::new(
        apps_state(),
        ui::view,
        (1480.0, 960.0),
        Env::new(false, 1.0),
    );
    rt.frame(0.0);
    settle(&mut rt);
    assert!(rt.find("apps-card-app-299").is_none());
    tap(&mut rt, "apps-card-app-0");
    assert!(rt.find("apps-details").is_some());
    tap(&mut rt, "apps-uninstall");
    assert_eq!(rt.state.apps.pending.as_deref(), Some("app-0"));
    assert!(rt.find("apps-confirm-uninstall").is_some());
    assert!(rt.state.apps.uninstalling.is_none());
    tap(&mut rt, "apps-cancel-uninstall");
    assert!(rt.state.apps.pending.is_none());
    tap(&mut rt, "apps-card-app-1");
    assert!(rt.find("apps-uninstall").is_none());
    tap(&mut rt, "apps-filter-desktop");
    assert_eq!(rt.state.apps.visible().len(), 150);
    tap(&mut rt, "apps-sort");
    assert_eq!(rt.state.apps.visible()[0], 298);
    tap(&mut rt, "apps-filter-all");
    rt.update(|s, _| s.apps.query = TextEdit::new("Example 299"));
    rt.frame(0.0);
    settle(&mut rt);
    assert_eq!(rt.state.apps.visible().len(), 1);
    assert!(rt.find("apps-card-app-299").is_some());
}
#[test]
fn apps_grid_details_and_confirmation_fit_supported_windows() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(apps_state(), ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "nav-apps",
            "apps-page",
            "apps-search",
            "apps-grid",
            "apps-card-app-0",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "apps-card-app-0");
        tap(&mut rt, "apps-uninstall");
        for key in [
            "apps-grid",
            "apps-details",
            "apps-uninstall-confirmation",
            "apps-confirm-uninstall",
            "apps-cancel-uninstall",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.presented("apps-grid").unwrap().0[3] >= 100.0);
    }
}

fn control_state() -> State {
    let mut s = state();
    s.section = Section::Control;
    s.control.active = true;
    s.control.snapshot = Some(control::Snapshot {
        audio: Some(control::Audio {
            id: "speakers".into(),
            name: "Studio speakers".into(),
            volume: 42,
            muted: false,
            switch_available: true,
            outputs: vec![
                control::Output {
                    id: "speakers".into(),
                    name: "Studio speakers".into(),
                },
                control::Output {
                    id: "headphones".into(),
                    name: "Headphones".into(),
                },
            ],
        }),
        brightness: vec![control::Brightness {
            id: "display".into(),
            percent: 65,
        }],
        radios: vec![
            control::Radio {
                id: "wifi".into(),
                name: "Wi-Fi adapter".into(),
                kind: control::RadioKind::Wifi,
                on: true,
                writable: true,
            },
            control::Radio {
                id: "bluetooth".into(),
                name: "Bluetooth adapter".into(),
                kind: control::RadioKind::Bluetooth,
                on: false,
                writable: true,
            },
        ],
        ssid: Some("Home Wi-Fi".into()),
        battery: Some(control::Battery {
            present: true,
            percent: Some(81),
            plugged: true,
            charging: false,
            minutes: None,
            saver: false,
        }),
        media: Some(control::Media {
            id: "fixture-session".into(),
            title: "A long title from the active media player".into(),
            artist: "Example artist".into(),
            source: "Example player".into(),
            playing: true,
            can_play: true,
            can_previous: false,
            can_next: true,
        }),
        ..control::Snapshot::default()
    });
    s
}
#[test]
fn control_center_is_a_lazy_sixth_section_and_pauses_on_leave() {
    let mut rt = Runtime::new(state(), ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    settle(&mut rt);
    tap(&mut rt, "nav-control");
    assert_eq!(rt.state.section, Section::Control);
    assert!(rt.find("control-page").is_some());
    assert!(rt.state.control.snapshot.is_none());
    assert!(!rt.state.processes.active);
    rt.update(|s, _| s.control.active = true);
    rt.frame(0.0);
    tap(&mut rt, "nav-files");
    assert!(!rt.state.control.active);
}
fn mixer_state() -> State {
    let mut s = control_state();
    s.control.mixer_open = true;
    s.control.snapshot.as_mut().unwrap().mixer = (0..40)
        .map(|i| control::AppAudio {
            id: format!("app-{i}"),
            name: format!("Audio app {i}"),
            targets: vec![format!("device|session-{i}")],
            volume: 42,
            muted: i == 1,
            mixed: i == 2,
            peak: Some(0.35),
            icon: None,
        })
        .collect();
    s
}
#[test]
fn app_mixer_cards_fit_both_sizes_and_drag_only_previews_until_release() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(mixer_state(), ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "mixer-view",
            "mixer-master",
            "control-volume-slider",
            "mixer-close",
            "mixer-card-app-0",
            "mixer-card-app-1",
            "mixer-slider-app-0",
            "mixer-mute-app-0",
            "mixer-meter-app-0",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(
            rt.find("mixer-card-app-39").is_none(),
            "offscreen audio cards are virtualized"
        );
        let rect = rt.presented("mixer-slider-app-0").unwrap().0;
        rt.pointer_down(rect[0] + rect[2] * 0.7, rect[1] + rect[3] / 2.0);
        rt.frame(0.0);
        assert!(rt.state.control.preview_app.is_some());
        assert_eq!(
            rt.state.control.snapshot.as_ref().unwrap().mixer[0].volume,
            42
        );
        rt.pointer_up(rect[0] + rect[2] * 0.7, rect[1] + rect[3] / 2.0);
        rt.frame(0.0);
        tap(&mut rt, "mixer-close");
        assert!(!rt.state.control.mixer_open);
        assert!(rt.find("control-display").is_some());
        assert!(rt.find("control-mixer-open").is_some());
        tap(&mut rt, "control-mixer-open");
        assert!(rt.state.control.mixer_open);
        tap(&mut rt, "nav-drivers");
        assert!(!rt.state.control.mixer_open);
        assert!(rt.state.control.preview_app.is_none());
    }
}
#[test]
fn empty_or_unavailable_mixer_has_no_fake_sessions_or_level_readings() {
    let mut s = control_state();
    s.control.mixer_open = true;
    s.control.snapshot.as_mut().unwrap().mixer_error = Some("Fixture device disconnected".into());
    let mut rt = Runtime::new(s, ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    settle(&mut rt);
    assert!(rt.find("mixer-empty").is_some());
    assert!(rt.find("mixer-card-app-0").is_none());
    tap(&mut rt, "mixer-close");
    rt.update(|s, _| s.control.snapshot.as_mut().unwrap().audio = None);
    rt.frame(0.0);
    tap(&mut rt, "control-mixer-open");
    assert!(!rt.state.control.mixer_open);
}

fn text_preview_state() -> State {
    let mut s = files_state(true);
    s.files.selected = Some(12);
    s.files.preview.path = Some("C:\\Example\\File-012.txt".into());
    s.files.preview.kind = preview::Kind::Text;
    s.files.preview.encoding = "UTF-8";
    s.files.preview.lines = std::sync::Arc::new(
        (0..10_000)
            .map(|n| format!("Line {n} · 世界 with readable text"))
            .collect(),
    );
    s
}
#[test]
fn text_preview_search_virtualizes_and_escape_restores_selected_file_without_cancelling_transfers()
{
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(text_preview_state(), ui::view, size, Env::new(false, 1.0));
        rt.on_key = Some(ui::files_key);
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "file-preview",
            "preview-close",
            "preview-search",
            "preview-canvas",
            "preview-line-0",
            "preview-status",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.find("preview-line-9999").is_none());
        rt.update(|s, _| s.files.preview.query = TextEdit::new("Line 9999"));
        rt.frame(0.0);
        settle(&mut rt);
        assert!(rt.find("preview-line-9999").is_some());
        rt.update(|s, _| s.files.operations.active = Some(file_ops::Action::Copy));
        rt.key(rune::KeyEvent::from(rune::Key::Escape));
        rt.frame(0.0);
        settle(&mut rt);
        assert!(rt.state.files.preview.path.is_none());
        assert_eq!(rt.state.files.selected, Some(12));
        assert!(!rt.state.files.operations.cancelling());
        assert!(rt.state.files.preview.lines.is_empty());
        assert!(rt.find("files-list").is_some());
        assert!(
            rt.find("files-entry-12").is_some(),
            "the selected virtual row is restored into view"
        );
    }
}
#[test]
fn spacebar_opens_preview_from_file_rows_and_is_plain_text_inside_search_fields() {
    let mut s = files_state(true);
    let root = std::env::temp_dir().join(format!(
        "driver-doc-preview-ui-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("File-000.txt"), "Synthetic preview fixture").unwrap();
    std::sync::Arc::get_mut(s.files.listing.as_mut().unwrap())
        .unwrap()
        .path = root.clone();
    s.files.selected = Some(0);
    s.waker = Some(std::sync::Arc::new(|| {}));
    let mut rt = Runtime::new(s, ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.on_key = Some(ui::files_key);
    rt.frame(0.0);
    settle(&mut rt);
    rt.update(|_, tx| tx.focus("files-search", true));
    rt.frame(0.0);
    rt.key(rune::KeyEvent::from(rune::Key::Text(" ".into())));
    rt.frame(0.0);
    assert!(rt.state.files.preview.path.is_none());
    rt.update(|_, tx| tx.focus("files-entry-0", true));
    rt.frame(0.0);
    rt.key(rune::KeyEvent::from(rune::Key::Text(" ".into())));
    rt.frame(0.0);
    assert!(rt.state.files.preview.path.is_some());
    assert!(rt.find("file-preview").is_some());
    rt.key(rune::KeyEvent::from(rune::Key::Escape));
    rt.frame(0.0);
    assert!(rt.state.files.preview.path.is_none());
    assert_eq!(rt.state.files.selected, Some(0));
    drop(rt);
    let _ = std::fs::remove_file(root.join("File-000.txt"));
    let _ = std::fs::remove_dir(root);
}
#[test]
fn image_and_pdf_preview_controls_fit_and_paging_and_zoom_are_bounded() {
    for kind in [preview::Kind::Image, preview::Kind::Pdf] {
        for size in [(1180.0, 760.0), (1480.0, 960.0)] {
            let mut s = files_state(true);
            s.files.preview.path = Some("C:\\Example\\preview.pdf".into());
            s.files.preview.kind = kind;
            s.files.preview.width = 600;
            s.files.preview.height = 800;
            s.files.preview.source_width = 600;
            s.files.preview.source_height = 800;
            let pixels = rune::Pixels::new();
            rune::ImageCache::new(std::sync::Arc::new(|| {})).rgba_into(
                &pixels,
                2,
                2,
                vec![255; 16],
            );
            s.files.preview.pixels = Some(pixels);
            if kind == preview::Kind::Pdf {
                s.files.preview.pages = 2;
            }
            let mut rt = Runtime::new(s, ui::view, size, Env::new(false, 1.0));
            rt.on_key = Some(ui::files_key);
            rt.frame(0.0);
            settle(&mut rt);
            for key in [
                "file-preview",
                "preview-tools",
                "preview-image",
                "preview-zoom-in",
                "preview-close",
                "preview-status",
            ] {
                assert_inside(&rt, key, size);
            }
            tap(&mut rt, "preview-zoom-in");
            assert_eq!(rt.state.files.preview.zoom, Some(100));
            tap(&mut rt, "preview-fit");
            assert_eq!(rt.state.files.preview.zoom, None);
            if kind == preview::Kind::Pdf {
                assert_inside(&rt, "preview-page-next", size);
                tap(&mut rt, "preview-page-next");
                assert_eq!(rt.state.files.preview.page, 1);
                tap(&mut rt, "preview-page-next");
                assert_eq!(rt.state.files.preview.page, 1);
            }
            tap(&mut rt, "preview-close");
            assert!(rt.state.files.preview.pixels.is_none());
            assert!(rt.state.files.preview.path.is_none());
        }
    }
}
fn downloads_state() -> State {
    let mut s = state();
    s.section = Section::Downloads;
    s.downloads.loaded = true;
    s.downloads.folder = TextEdit::new("C:\\Downloads");
    s.downloads.jobs = (0..40)
        .map(|i| downloads::Job {
            id: format!("{i:x}-abc"),
            url: "http://127.0.0.1/fixture.zip".into(),
            host: "127.0.0.1".into(),
            name: format!("Download {i} · 世界.zip"),
            folder: "C:\\Downloads".into(),
            status: if i == 0 {
                downloads::Status::Downloading
            } else if i == 1 {
                downloads::Status::Queued
            } else if i == 2 {
                downloads::Status::Paused
            } else {
                downloads::Status::Complete
            },
            done: 256 * 1024,
            total: Some(1024 * 1024),
            validator: Some("\"fixture\"".into()),
            restart_only: false,
            saved: if i >= 3 {
                Some(format!("C:\\Downloads\\fixture-{i}.zip").into())
            } else {
                None
            },
            error: None,
            speed: Some(64.0 * 1024.0),
            eta: Some(12),
        })
        .collect();
    s
}
#[test]
fn downloads_navigation_is_permanent_and_cards_fit_with_contextual_transfers() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut s = downloads_state();
        s.files.operations.active = Some(file_ops::Action::Copy);
        let mut rt = Runtime::new(s, ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "nav-drivers",
            "nav-downloads",
            "nav-transfers",
            "nav-clipboard",
            "downloads-page",
            "downloads-url",
            "downloads-add",
            "download-0-abc",
            "download-pause-0-abc",
            "download-cancel-0-abc",
            "download-progress-0-abc",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.find("download-27-abc").is_none());
        tap(&mut rt, "downloads-folder-change");
        assert_inside(&rt, "downloads-folder", size);
        tap(&mut rt, "downloads-folder-done");
        assert!(!rt.state.downloads.changing_folder);
        tap(&mut rt, "nav-drivers");
        assert_eq!(rt.state.section, Section::Drivers);
        assert!(rt.find("nav-downloads").is_some());
    }
    let mut rt = Runtime::new(state(), ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    tap(&mut rt, "nav-downloads");
    assert_eq!(rt.state.section, Section::Downloads);
    assert!(rt.find("downloads-empty").is_some());
    assert!(rt.state.downloads.jobs.is_empty());
}

#[test]
fn discover_is_lazy_permanent_and_virtualized_and_fits_with_all_sidebar_entries() {
    let empty = state();
    assert!(!empty.discover.loading);
    assert!(empty.discover.snapshot.is_none());
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut s = state();
        s.section = Section::Discover;
        s.files.operations.active = Some(file_ops::Action::Copy);
        s.discover.snapshot=Some(discover::Snapshot{period:discover::Period::Weekly,fetched:0,projects:(0..30).map(|i|discover::Project{
            repo:format!("owner/project-{i}"),description:"A useful open-source project with a very long description that stays inside its minimal card. ".repeat(5),language:"TypeScript".into(),stars:Some(999999),gained:Some(12345),
        }).collect()});
        let mut rt = Runtime::new(s, ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "nav-drivers",
            "nav-downloads",
            "nav-discover",
            "nav-transfers",
            "nav-clipboard",
            "discover-page",
            "discover-weekly",
            "discover-source",
            "discover-card-0",
            "discover-open-0",
            "discover-releases-0",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.find("discover-card-29").is_none());
        tap(&mut rt, "nav-drivers");
        assert!(rt.find("nav-discover").is_some());
        tap(&mut rt, "nav-discover");
        assert_eq!(rt.state.section, Section::Discover);
        assert!(!rt.state.discover.loading);
    }
    let mut rt = Runtime::new(state(), ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    tap(&mut rt, "nav-discover");
    assert_inside(&rt, "discover-empty", (1180.0, 760.0));
    assert!(!rt.state.discover.loading);
}

fn notes_state() -> State {
    let mut s = state();
    s.section = Section::Notes;
    s.notes.loaded = true;
    s.notes.notes=(0..100).map(|i|notes::Note{id:format!("n-{i:x}"),created:1,updated:100-i,revision:1,pinned:i==0,trashed:false,text:format!("# Thought {i}\n\nA **clear idea** with [[Thought 1]] and #work.\n- [ ] Make something\n- [x] Keep it simple\n\n```rust\nlet x = 1;\n```\n")}).collect();
    s
}
#[test]
fn notes_library_editor_reader_links_history_and_trash_fit_and_are_reversible() {
    assert!(!state().notes.loading);
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut s = notes_state();
        s.files.operations.active = Some(file_ops::Action::Copy);
        let mut rt = Runtime::new(s, ui::view, size, Env::new(false, 1.0));
        rt.on_key = Some(ui::notes_key);
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "nav-drivers",
            "nav-notes",
            "nav-discover",
            "nav-transfers",
            "notes-search",
            "notes-new",
            "notes-daily",
            "note-card-n-0",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.find("note-card-n-63").is_none());
        tap(&mut rt, "note-card-n-0");
        assert_inside(&rt, "notes-editor", size);
        rt.update(|_, tx| tx.focus("notes-editor", true));
        rt.frame(0.0);
        rt.key(rune::Key::Text("Edited ".into()).into());
        rt.frame(0.0);
        assert!(rt.state.notes.current().unwrap().text.contains("Edited"));
        assert!(rt.state.notes.dirty.contains("n-0"));
        tap(&mut rt, "notes-mode-read");
        assert_inside(&rt, "notes-reader", size);
        tap(&mut rt, "notes-task-3");
        assert!(rt.state.notes.editor.text.contains("[x] Make something"));
        tap(&mut rt, "notes-mode-links");
        assert_inside(&rt, "notes-link-0", size);
        tap(&mut rt, "notes-link-0");
        assert_eq!(rt.state.notes.current().unwrap().title(), "Thought 1");
        tap(&mut rt, "notes-mode-links");
        assert_inside(&rt, "notes-backlink-0", size);
        tap(&mut rt, "notes-back");
        assert_eq!(rt.state.notes.selected.as_deref(), Some("n-0"));
        tap(&mut rt, "notes-mode-history");
        rt.update(|s, _| {
            s.notes.revisions = vec![notes::Revision {
                revision: 1,
                updated: 1,
                text: "# Earlier thought\n".into(),
            }]
        });
        rt.frame(0.0);
        settle(&mut rt);
        assert_inside(&rt, "notes-revision-0", size);
        tap(&mut rt, "notes-revision-0");
        assert_eq!(rt.state.notes.current().unwrap().title(), "Earlier thought");
        tap(&mut rt, "notes-focus");
        assert!(rt.find("notes-mode-links").is_none());
        assert_inside(&rt, "notes-editor", size);
        rt.key(rune::Key::Escape.into());
        rt.frame(0.0);
        assert!(!rt.state.notes.focus);
        tap(&mut rt, "notes-tools");
        for key in [
            "notes-copy",
            "notes-copy-link",
            "notes-vault",
            "notes-trash",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "notes-trash");
        assert!(!rt.state.notes.current().unwrap().trashed);
        assert_inside(&rt, "notes-trash-confirm", size);
        tap(&mut rt, "notes-trash-confirm");
        assert!(rt.state.notes.selected.is_none());
        tap(&mut rt, "notes-filter-trash");
        tap(&mut rt, "note-card-n-0");
        assert_inside(&rt, "notes-restore", size);
        tap(&mut rt, "notes-restore");
        assert!(!rt.state.notes.notes[0].trashed);
    }
}

#[test]
fn pocket_stays_off_until_enabled_and_pairing_and_connections_fit_with_every_sidebar_entry() {
    assert!(!state().pocket.running());
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut s = state();
        s.section = Section::Pocket;
        s.files.operations.active = Some(file_ops::Action::Copy);
        let mut rt = Runtime::new(s, ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "nav-drivers",
            "nav-notes",
            "nav-pocket",
            "nav-transfers",
            "pocket-page",
            "pocket-enable",
        ] {
            assert_inside(&rt, key, size);
        }
        assert!(!rt.state.pocket.running());
        tap(&mut rt, "pocket-options");
        assert_inside(&rt, "pocket-address", size);
        assert_inside(&rt, "pocket-destination", size);
        let view = pocket::View {
            ready: true,
            origin: "http://192.168.1.3:12345".into(),
            url: format!("http://192.168.1.3:12345/#key={}", "a".repeat(64)),
            folder: std::path::PathBuf::from(r"C:\Downloads\Pocket"),
            pending: Some(pocket::Pair {
                ip: "192.168.1.9".parse().unwrap(),
                name: "Phone".into(),
                id: "x".into(),
                code: "012345".into(),
                expires: std::time::Instant::now() + std::time::Duration::from_secs(120),
            }),
            ..Default::default()
        };
        rt.update(|s, _| s.pocket = pocket::Pocket::preview(view));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "pocket-qr",
            "pocket-copy-link",
            "pocket-approve",
            "pocket-decline",
            "pocket-share-file",
            "pocket-pick-note",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "pocket-enable");
        assert!(!rt.state.pocket.running());
        assert!(rt.state.pocket.qr.is_none());
    }
}
#[test]
fn control_cards_sliders_and_output_picker_fit_supported_sizes() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(control_state(), ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "nav-control",
            "control-page",
            "control-audio",
            "control-media",
            "control-display",
            "control-connectivity",
            "control-volume-slider",
            "control-brightness-slider",
            "control-wifi",
            "control-bluetooth",
            "control-battery",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "control-output-picker");
        assert!(rt.find("control-outputs").is_some());
        assert_inside(&rt, "control-output-1", size);
        tap(&mut rt, "control-output-close");
        assert!(rt.find("control-volume-slider").is_some());
        let slider = rt.presented("control-volume-slider").unwrap().0;
        rt.pointer_down(slider[0] + slider[2] * 0.75, slider[1] + slider[3] / 2.0);
        rt.frame(0.0);
        assert!(
            rt.state
                .control
                .preview_volume
                .is_some_and(|n| (72..=78).contains(&n))
        );
        assert_eq!(
            rt.state
                .control
                .snapshot
                .as_ref()
                .unwrap()
                .audio
                .as_ref()
                .unwrap()
                .volume,
            42,
            "dragging previews without writing the hardware"
        );
        rt.pointer_up(slider[0] + slider[2] * 0.75, slider[1] + slider[3] / 2.0);
        rt.frame(0.0);
    }
}
#[test]
fn unsupported_control_hardware_renders_without_fake_values_or_media_buttons() {
    let mut s = state();
    s.section = Section::Control;
    s.control.snapshot = Some(control::Snapshot::default());
    let mut rt = Runtime::new(s, ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    settle(&mut rt);
    assert!(rt.state.control.volume().is_none());
    assert!(rt.state.control.brightness().is_none());
    assert!(rt.find("control-media-toggle").is_none());
    tap(&mut rt, "control-output-picker");
    assert!(!rt.state.control.output_picker);
    let slider = rt.presented("control-brightness-slider").unwrap().0;
    rt.pointer_down(slider[0] + slider[2] / 2.0, slider[1] + slider[3] / 2.0);
    rt.pointer_up(slider[0] + slider[2] / 2.0, slider[1] + slider[3] / 2.0);
    rt.frame(0.0);
    assert!(rt.state.control.preview_brightness.is_none());
}

fn clipboard_state() -> State {
    use std::sync::Arc;
    let mut s = state();
    s.section = Section::Clipboard;
    s.clipboard.entries = (1..=40)
        .map(|id| {
            Arc::new(clipboard::Entry {
                id,
                captured: clipboard::now(),
                pinned: id == 2,
                content: clipboard::Content::Text(format!(
                    "Copied note {id}\nA readable preview with 世界 and some more text."
                )),
            })
        })
        .collect();
    s
}
#[test]
fn clipboard_grid_preview_search_and_seventh_navigation_fit_both_sizes() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(clipboard_state(), ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "nav-drivers",
            "nav-clipboard",
            "clipboard-page",
            "clipboard-search",
            "clipboard-capture",
            "clipboard-card-2",
            "clipboard-copy-2",
            "clipboard-clear",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "clipboard-preview-2");
        assert_eq!(rt.state.clipboard.selected, Some(2));
        assert_inside(&rt, "clipboard-detail", size);
        tap(&mut rt, "clipboard-detail-close");
        assert!(rt.state.clipboard.selected.is_none());
        tap(&mut rt, "clipboard-filter-pinned");
        assert_eq!(rt.state.clipboard.visible().len(), 1);
        rt.update(|s, _| s.clipboard.query = TextEdit::new("no match"));
        rt.frame(0.0);
        assert!(rt.find("clipboard-empty").is_some());
        tap(&mut rt, "clipboard-clear");
        assert!(rt.state.clipboard.confirm_clear);
        assert_inside(&rt, "clipboard-clear-confirm", size);
        tap(&mut rt, "clipboard-clear-cancel");
        assert!(!rt.state.clipboard.confirm_clear);
        tap(&mut rt, "nav-drivers");
        assert_eq!(rt.state.section, Section::Drivers);
        tap(&mut rt, "nav-clipboard");
        assert_eq!(rt.state.section, Section::Clipboard);
        assert!(
            !rt.state.clipboard.capturing,
            "Navigation never enables collection"
        );
    }
}

pub(crate) fn tap(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("Missing control: {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    settle(rt);
}

#[test]
fn home_shows_categories_and_reveals_details_only_after_a_driver_is_chosen() {
    let mut rt = Runtime::new(state(), ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    for category in [
        "Audio",
        "Graphics",
        "Network",
        "Storage",
        "Peripherals",
        "System",
    ] {
        assert!(rt.find(&format!("category-{category}")).is_some());
    }
    assert!(rt.find("driver-list").is_none());
    assert!(rt.find("details").is_none());
    assert!(rt.find("search").is_none());
    assert!(rt.find("nav-appearance").is_none());
    assert!(rt.find("appearance-page").is_none());
    tap(&mut rt, "category-Network");
    assert_eq!(rt.state.page, Page::Category);
    assert_eq!(rt.state.visible().len(), 1);
    assert!(rt.find("details").is_none());
    tap(&mut rt, "device-0");
    assert_eq!(rt.state.page, Page::Device);
    assert_eq!(rt.state.selected.as_deref(), Some("wifi"));
    assert!(rt.find("details").is_some());
    assert!(rt.find("search").is_none());
    tap(&mut rt, "back");
    assert_eq!(rt.state.page, Page::Category);
    rt.update(|s, _| s.query = TextEdit::new("no-such-provider"));
    rt.frame(0.0);
    assert!(rt.state.visible().is_empty());
    assert!(rt.find("device-0").is_none());
    tap(&mut rt, "back");
    assert_eq!(rt.state.page, Page::Overview);
    tap(&mut rt, "all-drivers");
    assert_eq!(rt.state.visible().len(), 2);
    tap(&mut rt, "filter-problems");
    assert_eq!(rt.state.visible().len(), 1);
    tap(&mut rt, "nav-changes");
    assert!(rt.find("changes-page").is_some());
    tap(&mut rt, "back");
    assert_eq!(rt.state.page, Page::Overview);
}

#[test]
fn category_reveal_animates_and_settles() {
    let mut rt = Runtime::new(state(), ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    let (x, y) = rt.find("category-Graphics").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    rt.frame(0.07);
    let (during, opacity) = rt.presented("category-sheet").unwrap();
    assert!(
        opacity > 0.99,
        "The frosted material stays composited during the reveal"
    );
    settle(&mut rt);
    let landed = rt.presented("category-sheet").unwrap().0;
    assert!(
        during[1] > landed[1] + 0.1,
        "The panel must travel into place: {during:?} -> {landed:?}"
    );
    assert!(rt.presented("category-sheet").unwrap().1 > 0.99);
    assert!(rt.find("device-0").is_some());
}

#[test]
fn launcher_list_and_details_fit_both_supported_window_sizes() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(state(), ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        for key in ["category-grid", "category-Audio", "category-System"] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "category-Graphics");
        for key in ["category-sheet", "driver-list"] {
            assert_inside(&rt, key, size);
        }
        assert!(rt.presented("driver-list").unwrap().0[3] > 100.0);
        tap(&mut rt, "device-0");
        assert_inside(&rt, "details", size);
    }
}

pub(crate) fn assert_inside(rt: &Runtime<State>, key: &str, size: (f32, f32)) {
    let (rect, _) = rt.presented(key).unwrap();
    assert!(rect[0] >= 0.0 && rect[1] >= 0.0, "{key}: {rect:?}");
    assert!(
        rect[0] + rect[2] <= size.0 + 0.1 && rect[1] + rect[3] <= size.1 + 0.1,
        "{key}: {rect:?}"
    );
}

fn transfers_state() -> State {
    use file_ops::{Action, Failure, Job, Outcome, Progress};
    use transfers::{Status, Transfer};
    let mut s = state();
    s.section = Section::Transfers;
    let job = |name: &str| Job {
        sources: vec![std::path::PathBuf::from(format!("C:\\Source\\{name}"))],
        destination: Some("D:\\Destination".into()),
        action: Action::Copy,
    };
    let mut active = Transfer::new(1, job("Large footage.mov"));
    active.status = Status::Running;
    active.progress = Progress {
        total: 100,
        done: 30,
        bytes_done: Some(30_000_000),
        bytes_total: Some(100_000_000),
        items_done: Some(4),
        items_total: Some(12),
        current: "C:\\Source\\Footage\\Current clip.mov".into(),
    };
    active.meter.update(
        0.0,
        &Progress {
            bytes_done: Some(0),
            bytes_total: Some(100_000_000),
            ..Progress::default()
        },
    );
    active.meter.update(1.0, &active.progress);
    let waiting = Transfer::new(2, job("Photos"));
    let mut failed = Transfer::new(3, job("Locked notes.txt"));
    failed.status = Status::Failed;
    failed.outcome = Some(Outcome {
        error: Some("File is in use.".into()),
        failures: vec![Failure {
            path: Some("C:\\Source\\Locked notes.txt".into()),
            message: "Close the app using this file and retry.".into(),
        }],
        ..Outcome::default()
    });
    s.files.operations.active = Some(Action::Copy);
    s.files.operations.transfers = vec![active, waiting, failed];
    s
}
#[test]
fn transfers_cards_and_conflicts_fit_and_sidebar_hides_when_receipts_are_cleared() {
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut rt = Runtime::new(transfers_state(), ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "nav-drivers",
            "nav-transfers",
            "nav-clipboard",
            "transfers-page",
            "transfer-1",
            "transfer-bar-1",
            "transfer-chart-1",
            "transfer-cancel-1",
            "transfers-dismiss",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "transfers-files");
        assert_eq!(rt.state.section, Section::Files);
        assert!(rt.find("files-open-transfers").is_some());
        tap(&mut rt, "nav-transfers");
        assert_eq!(rt.state.section, Section::Transfers);
        rt.update(|s, _| {
            s.files.operations.transfers.clear();
            s.files.operations.active = None;
            s.files.operations.pending = Some(file_ops::Pending::Conflict(file_ops::Plan {
                clipboard: file_ops::Clipboard {
                    sources: vec!["C:\\Source\\same.txt".into()],
                    action: file_ops::Action::Copy,
                    sequence: 0,
                },
                destination: "D:\\Destination".into(),
                collisions: vec![true],
                comparisons: vec![file_ops::Comparison {
                    name: "same.txt".into(),
                    source: "2 MiB · modified today".into(),
                    destination: "1 MiB · modified yesterday".into(),
                }],
            }));
        });
        rt.frame(0.0);
        settle(&mut rt);
        for key in [
            "transfers-conflict",
            "transfers-keep-both",
            "transfers-skip",
            "transfer-comparison-0",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "transfers-conflict-cancel");
        assert!(rt.state.files.operations.pending.is_none());
        tap(&mut rt, "transfers-dismiss");
        assert_eq!(rt.state.section, Section::Files);
        assert!(rt.find("nav-transfers").is_none());
    }
}

#[test]
fn glass_tile_hover_lifts_smoothly_and_returns_to_rest() {
    let mut rt = Runtime::new(state(), ui::view, (1480.0, 960.0), Env::new(false, 1.0));
    rt.frame(0.0);
    let rest = rt.presented("glass-Audio").unwrap().0;
    let (x, y) = rt.find("category-Audio").unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.0);
    rt.frame(0.05);
    assert_eq!(rt.state.hovered_category, Some("Audio"));
    let midway = rt.presented("glass-Audio").unwrap().0;
    assert!(midway[1] < rest[1] && midway[1] > rest[1] - 6.0);
    settle(&mut rt);
    let lifted = rt.presented("glass-Audio").unwrap().0;
    assert!((lifted[1] - (rest[1] - 6.0)).abs() < 0.1);
    rt.pointer_move(10.0, 10.0);
    rt.frame(0.0);
    settle(&mut rt);
    assert_eq!(rt.state.hovered_category, None);
    assert!((rt.presented("glass-Audio").unwrap().0[1] - rest[1]).abs() < 0.1);
}
