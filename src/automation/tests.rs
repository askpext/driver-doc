use super::*;
use rune::{Env, Runtime};

#[test]
fn command_parser_rejects_unsupported_and_unbounded_operations() {
    let parse = |s: &[&str]| cli::parse(&s.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    assert!(matches!(
        parse(&["ui", "activate", "nav-files"]).unwrap(),
        Command::Activate { .. }
    ));
    for args in [
        vec!["processes", "end", "123"],
        vec!["ui", "activate", "delete", "now"],
        vec!["processes", "list", "--limit", "101"],
        vec!["processes", "list", "--sort", "other"],
        vec!["notes", "search", "hello", "--limit", "0"],
    ] {
        assert!(parse(&args).is_err(), "{args:?}");
    }
}

#[test]
fn shared_routes_preserve_state_and_never_execute_destructive_controls() {
    let mut s = crate::tests::state();
    execute(
        &mut s,
        &Command::Activate {
            id: "category-Graphics".into(),
        },
    )
    .unwrap();
    assert_eq!(s.page, Page::Category);
    execute(
        &mut s,
        &Command::Navigate {
            section: "files".into(),
        },
    )
    .unwrap();
    assert_eq!(s.section, Section::Files);
    execute(
        &mut s,
        &Command::Navigate {
            section: "drivers".into(),
        },
    )
    .unwrap();
    assert_eq!(s.category, "Graphics");
    for id in [
        "end-task",
        "confirm-end",
        "files-delete-confirm",
        "apps-uninstall-confirm",
        "clipboard-capture",
        "pocket-enable",
        "agent-toggle",
        "unknown",
    ] {
        assert!(execute(&mut s, &Command::Activate { id: id.into() }).is_err());
    }
    assert!(!s.clipboard.capturing);
    assert!(!s.pocket.running());
    assert!(
        execute(
            &mut s,
            &Command::Navigate {
                section: "transfers".into()
            }
        )
        .is_err()
    );
}

#[test]
fn notes_scope_is_separate_revocable_and_excludes_trash() {
    let mut s = crate::tests::state();
    s.notes.loaded = true;
    s.notes.notes.push(crate::notes::Note {
        id: "n-a1".into(),
        created: 1,
        updated: 1,
        revision: 2,
        pinned: false,
        trashed: false,
        text: "# Project orchard\n\nA private plan.".into(),
    });
    s.notes.notes.push(crate::notes::Note {
        id: "n-b2".into(),
        created: 1,
        updated: 1,
        revision: 2,
        pinned: false,
        trashed: true,
        text: "# Project discarded".into(),
    });
    let command = Command::NotesSearch {
        query: "project".into(),
        limit: 10,
    };
    assert!(execute(&mut s, &command).is_err());
    s.automation.allow_notes = true;
    let result = execute(&mut s, &command).unwrap();
    assert_eq!(result["total"], 1);
    assert_eq!(result["notes"][0]["id"], "n-a1");
    assert!(result["notes"][0].get("text").is_none());
    s.automation.stop();
    assert!(execute(&mut s, &command).is_err());
}

#[test]
fn inspection_uses_actual_rendered_controls_redacts_private_sections_and_bounds_output() {
    let mut rt = Runtime::new(
        crate::tests::state(),
        crate::ui::view,
        (1480.0, 960.0),
        Env::new(false, 1.0),
    );
    rt.frame(0.0);
    let result = inspect(&rt.state, &rt.elements());
    assert_eq!(result["ready"], true);
    let rows = result["elements"].as_array().unwrap();
    let files = rows.iter().find(|r| r["id"] == "nav-files").unwrap();
    assert_eq!(files["agent_activatable"], true);
    assert!(files["visible_rect"][2].as_f64().unwrap() > 0.0);
    rt.state.section = Section::Notes;
    let secret = ElementInfo {
        key: Some("notes-editor".into()),
        text: Some("secret draft".into()),
        label: Some("secret title".into()),
        ..ElementInfo::default()
    };
    let redacted = inspect(&rt.state, std::slice::from_ref(&secret));
    assert!(!redacted.to_string().contains("secret"));
    rt.state.automation.allow_notes = true;
    assert!(
        inspect(&rt.state, std::slice::from_ref(&secret))
            .to_string()
            .contains("secret")
    );
    rt.state.section = Section::Clipboard;
    assert!(
        !inspect(&rt.state, std::slice::from_ref(&secret))
            .to_string()
            .contains("secret")
    );
    rt.state.section = Section::Files;
    let large: Vec<_> = (0..2000)
        .map(|i| ElementInfo {
            key: Some(format!("entry-{i}")),
            label: Some("a".repeat(1000)),
            text: Some("b".repeat(1000)),
            ..ElementInfo::default()
        })
        .collect();
    let value = inspect(&rt.state, &large);
    assert_eq!(value["truncated"], true);
    assert!(value.to_string().len() < MAX_MESSAGE);
}

#[test]
fn process_reads_use_cached_samples_and_apply_sort_and_limits() {
    let mut s = crate::tests::process_state();
    let value = execute(
        &mut s,
        &Command::Processes {
            sort: "memory".into(),
            limit: 2,
        },
    )
    .unwrap();
    assert_eq!(value["total"], 400);
    assert_eq!(value["processes"].as_array().unwrap().len(), 2);
    assert_eq!(value["processes"][0]["pid"], 1000);
    assert!(value["processes"][0].get("path").is_none());
    assert_eq!(s.section, Section::Drivers);
}

#[test]
fn cancelled_requests_do_not_navigate() {
    let mut s = crate::tests::state();
    let (send, receive) = mpsc::channel();
    s.automation.incoming = Some(receive);
    let (reply, replies) = mpsc::sync_channel(1);
    send.send(Request {
        command: Command::Navigate {
            section: "files".into(),
        },
        reply,
        cancelled: Arc::new(AtomicBool::new(true)),
        deadline: Instant::now() + Duration::from_secs(1),
    })
    .unwrap();
    assert!(!poll(&mut s, &mut Tx::default()));
    assert_eq!(s.section, Section::Drivers);
    assert!(replies.try_recv().is_err());
}

#[test]
fn agent_panel_fits_minimum_window_and_navigation_closes_it() {
    let mut s = crate::tests::state();
    s.automation.panel = true;
    let mut rt = Runtime::new(s, crate::ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    let elements = rt.elements();
    let panel = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("agent-access-panel"))
        .unwrap();
    assert!(panel.rect[2] > 600.0 && panel.rect[3] > 100.0);
    assert!(panel.rect[1] >= 0.0 && panel.rect[1] + panel.rect[3] <= 760.0);
    assert_eq!(inspect(&rt.state, &elements)["ready"], true);
    assert!(!activatable(&rt.state, "category-Graphics"));
    execute(
        &mut rt.state,
        &Command::Navigate {
            section: "drivers".into(),
        },
    )
    .unwrap();
    assert!(!rt.state.automation.panel);
}

/// Real executable/stdio/TCP roundtrips against an isolated rendered Rune fixture.
/// This test cannot enable access in the user's running app.
#[cfg(windows)]
#[test]
#[ignore = "Set NOOK_AUTOMATION_EXE to a freshly built Nook executable; requires Python"]
fn executable_cli_and_mcp_roundtrip() {
    use std::process::{Command as Process, Stdio};
    let exe = std::env::var("NOOK_AUTOMATION_EXE").expect("Set NOOK_AUTOMATION_EXE");
    let root = std::env::temp_dir().join(format!("nook-cli-test-{}", std::process::id()));
    let endpoint = root.join("DriverDoc").join("agent-endpoint.dpapi");
    let (server, incoming) = bridge::Server::start_at(endpoint.clone(), Arc::new(|| {})).unwrap();
    let mut s = crate::tests::process_state();
    s.automation.server = Some(server);
    s.automation.incoming = Some(incoming);
    s.notes.loaded = true;
    s.notes.notes.push(crate::notes::Note {
        id: "n-a1".into(),
        created: 1,
        updated: 1,
        revision: 1,
        pinned: false,
        trashed: false,
        text: "# Project orchard\n\nFixture only.".into(),
    });
    let mut rt = Runtime::new(s, crate::ui::view, (1180.0, 760.0), Env::new(false, 1.0));
    rt.frame(0.0);
    for phase in ["basic", "notes", "revoked", "off"] {
        rt.update(|s, _| match phase {
            "notes" => s.automation.allow_notes = true,
            "revoked" => s.automation.allow_notes = false,
            "off" => s.automation.stop(),
            _ => {}
        });
        if phase == "off" {
            let deadline = Instant::now() + Duration::from_secs(3);
            while endpoint.exists() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!endpoint.exists());
        }
        let mut child = Process::new("python")
            .args(["scripts/test-automation.py", &exe, phase])
            .env("LOCALAPPDATA", &root)
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            rt.update_if(poll);
            rt.frame(0.016);
            if let Some(status) = child.try_wait().unwrap() {
                assert!(status.success(), "Failed phase {phase}");
                break;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                panic!("Timed out in {phase}");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert!(!rt.state.clipboard.capturing);
    assert!(!rt.state.pocket.running());
    let _ = std::fs::remove_file(endpoint.with_extension("lock"));
    let _ = std::fs::remove_dir(root.join("DriverDoc"));
    let _ = std::fs::remove_dir(root);
}
