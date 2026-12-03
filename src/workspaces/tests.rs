use super::*;
use crate::tests::{assert_inside, settle, state, tap};
use crate::{Section, ui};
use rune::{Env, Runtime};
fn workspace() -> Workspace {
    Workspace {
        id: "a".repeat(24),
        name: "Editing".into(),
        art: 0,
        items: vec![Item {
            kind: Kind::Link,
            target: "https://example.com/project".into(),
            label: "Project".into(),
        }],
    }
}
#[test]
fn persistence_roundtrip_conflicts_invalid_data_and_remove_preserve_source_files() {
    let root = std::env::temp_dir().join(format!(
        "nook-workspaces-{}-{}",
        std::process::id(),
        id().unwrap()
    ));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("workspaces.json");
    let source = root.join("important.txt");
    std::fs::write(&source, b"keep this").unwrap();
    let mut library = load(&path).unwrap();
    assert!(library.workspaces.is_empty());
    library.workspaces.push(workspace());
    let saved = save(&path, library.clone()).unwrap();
    assert_eq!(saved.revision, 1);
    assert_eq!(load(&path).unwrap().workspaces, saved.workspaces);
    assert!(save(&path, library).unwrap_err().contains("another window"));
    let before = std::fs::read(&path).unwrap();
    let mut invalid = saved.clone();
    invalid.workspaces[0].items[0].target = "javascript:alert(1)".into();
    assert!(save(&path, invalid).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let mut removed = saved;
    removed.workspaces.clear();
    save(&path, removed).unwrap();
    assert!(load(&path).unwrap().workspaces.is_empty());
    assert_eq!(std::fs::read(&source).unwrap(), b"keep this");
    std::fs::write(&path, b"bad json").unwrap();
    assert!(load(&path).is_err());
    assert!(save(&path, Library::default()).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"bad json");
    for p in [path.clone(), source, path.with_extension("lock")] {
        std::fs::remove_file(p).unwrap();
    }
    std::fs::remove_dir(root).unwrap();
}
#[test]
fn draft_bounds_replacements_and_cancel_do_not_change_saved_setups() {
    let mut w = Workspaces {
        loaded: true,
        ..Default::default()
    };
    w.library.workspaces.push(workspace());
    w.selected = Some("a".repeat(24));
    w.edit(false, 0);
    w.add(Item {
        kind: Kind::Note,
        target: "n-a1".into(),
        label: "First".into(),
    });
    w.add(Item {
        kind: Kind::Note,
        target: "n-a2".into(),
        label: "Second".into(),
    });
    assert_eq!(w.draft.as_ref().unwrap().items.len(), 2);
    assert_eq!(w.draft.as_ref().unwrap().items[1].target, "n-a2");
    for i in 0..MAX_ITEMS {
        w.add(Item {
            kind: Kind::Link,
            target: format!("https://example.com/{i}"),
            label: format!("Link {i}"),
        });
    }
    assert_eq!(w.draft.as_ref().unwrap().items.len(), MAX_ITEMS);
    assert!(w.notice.is_some());
    w.draft = None;
    assert_eq!(w.library.workspaces[0], workspace());
    for (kind, target) in [
        (Kind::App, "cmd.exe /c something"),
        (Kind::App, r"C:\script.bat"),
        (Kind::Link, "file:///C:/something"),
        (Kind::Link, "https://user:secret@example.com"),
        (Kind::Note, "../other"),
    ] {
        assert!(
            validate_item(&Item {
                kind,
                target: target.into(),
                label: "Bad".into()
            })
            .is_err()
        );
    }
}
#[test]
fn preflight_skips_missing_targets_without_launching_and_ignores_cancelled_requests() {
    let root = std::env::temp_dir().join(format!("nook-plan-{}", id().unwrap()));
    std::fs::create_dir_all(&root).unwrap();
    let app = root.join("example.exe");
    std::fs::write(&app, b"not executable").unwrap();
    let items = vec![
        Item {
            kind: Kind::App,
            target: app.to_str().unwrap().into(),
            label: "App".into(),
        },
        Item {
            kind: Kind::Folder,
            target: root.to_str().unwrap().into(),
            label: "Folder".into(),
        },
        Item {
            kind: Kind::File,
            target: root.join("missing").to_str().unwrap().into(),
            label: "Missing".into(),
        },
    ];
    let plan = prepare(items);
    assert_eq!(plan.items.len(), 2);
    assert_eq!(plan.skipped.len(), 1);
    let (send, receive) = mpsc::channel();
    let mut w = Workspaces {
        receiver: Some(receive),
        busy: true,
        pending_launch: Some("test".into()),
        ..Default::default()
    };
    w.leave();
    send.send(Event::Prepared("test".into(), plan)).ok();
    let (changed, plan) = w.poll();
    assert!(changed && plan.is_none());
    assert!(!w.busy && w.receiver.is_none());
    std::fs::remove_file(app).unwrap();
    std::fs::remove_dir(root).unwrap();
}
#[test]
fn permanent_sidebar_empty_cards_editor_and_details_fit_both_window_sizes() {
    assert!(!state().workspaces.busy);
    for size in [(1180.0, 760.0), (1480.0, 960.0)] {
        let mut s = state();
        s.workspaces.loaded = true;
        s.files.operations.active = Some(crate::file_ops::Action::Copy);
        let mut rt = Runtime::new(s, ui::view, size, Env::new(false, 1.0));
        rt.frame(0.0);
        tap(&mut rt, "nav-workspaces");
        settle(&mut rt);
        assert_eq!(rt.state.section, Section::Workspaces);
        for key in [
            "nav-workspaces",
            "nav-pocket",
            "nav-transfers",
            "workspace-new",
            "workspace-starter-0",
            "workspace-starter-2",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "workspace-starter-0");
        assert_eq!(
            rt.state.workspaces.draft.as_ref().unwrap().name.text,
            "Editing"
        );
        for key in [
            "workspace-name",
            "workspace-save",
            "workspace-cancel",
            "workspace-add-app",
            "workspace-add-folder",
            "workspace-add-note",
            "workspace-link",
        ] {
            assert_inside(&rt, key, size);
        }
        rt.update(|s, _| {
            s.workspaces.add(Item {
                kind: Kind::Link,
                target: format!("https://example.com/{}", "a".repeat(500)),
                label: "A project link".into(),
            })
        });
        rt.frame(0.0);
        assert_inside(&rt, "workspace-item-0", size);
        tap(&mut rt, "workspace-remove-item-0");
        assert!(rt.state.workspaces.draft.as_ref().unwrap().items.is_empty());
        rt.update(|s, _| {
            s.notes.loaded = true;
            s.notes.notes.push(crate::notes::Note {
                id: "n-a1".into(),
                created: 1,
                updated: 1,
                revision: 1,
                pinned: false,
                trashed: false,
                text: "# Important".into(),
            });
        });
        tap(&mut rt, "workspace-add-note");
        assert_inside(&rt, "workspace-note-search", size);
        assert_inside(&rt, "workspace-note-n-a1", size);
        tap(&mut rt, "workspace-note-n-a1");
        assert_eq!(
            rt.state.workspaces.draft.as_ref().unwrap().items[0].kind,
            Kind::Note
        );
        tap(&mut rt, "workspace-cancel");
        rt.update(|s, _| {
            s.workspaces.library.workspaces = (0..24)
                .map(|i| Workspace {
                    id: format!("{i:024x}"),
                    name: format!("Workspace {i}"),
                    ..workspace()
                })
                .collect()
        });
        rt.frame(0.0);
        settle(&mut rt);
        assert!(rt.find("workspace-card-000000000000000000000017").is_none());
        tap(&mut rt, "workspace-details-000000000000000000000000");
        for key in [
            "workspace-edit",
            "workspace-run",
            "workspace-open-item-0",
            "workspace-remove",
        ] {
            assert_inside(&rt, key, size);
        }
        tap(&mut rt, "workspace-remove");
        assert_inside(&rt, "workspace-remove-confirm", size);
        tap(&mut rt, "workspace-remove-cancel");
        assert_eq!(rt.state.workspaces.library.workspaces.len(), 24);
        tap(&mut rt, "nav-drivers");
        assert!(rt.find("nav-workspaces").is_some());
    }
}
#[test]
fn launch_uses_native_open_requests_and_existing_notes_without_executing_in_tests() {
    let mut s = state();
    s.section = Section::Workspaces;
    s.notes.loaded = true;
    s.notes.notes.push(crate::notes::Note {
        id: "n-a1".into(),
        created: 1,
        updated: 1,
        revision: 1,
        pinned: false,
        trashed: false,
        text: "# Focus".into(),
    });
    let mut rt = Runtime::new(s, ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.update(|s, tx| {
        s.open_workspace(
            Plan {
                items: vec![
                    Item {
                        kind: Kind::App,
                        target: r"C:\Apps\editor.exe".into(),
                        label: "Editor".into(),
                    },
                    Item {
                        kind: Kind::File,
                        target: r"C:\Projects\brief.txt".into(),
                        label: "Brief".into(),
                    },
                    Item {
                        kind: Kind::Note,
                        target: "n-a1".into(),
                        label: "Focus".into(),
                    },
                ],
                skipped: vec![],
            },
            tx,
        )
    });
    assert_eq!(rt.take_path_requests().len(), 2);
    assert_eq!(rt.state.section, Section::Notes);
    assert_eq!(rt.state.notes.selected.as_deref(), Some("n-a1"));
    rt.update(|s, tx| {
        s.open_workspace_item(
            Item {
                kind: Kind::Note,
                target: "n-dead".into(),
                label: "Gone".into(),
            },
            tx,
        )
    });
    assert!(rt.state.notice.as_ref().unwrap().contains("missing"));
    assert!(
        crate::automation::execute(
            &mut rt.state,
            &crate::automation::Command::Activate {
                id: "workspace-run".into()
            }
        )
        .is_err()
    );
}
