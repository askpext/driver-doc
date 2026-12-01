use super::*;
fn reg(command: &str) -> Registration {
    Registration {
        machine: false,
        view: 0x100,
        key: "{12345678-1234-1234-1234-123456789ABC}".into(),
        command: command.into(),
        msi: false,
    }
}
#[test]
fn native_command_parsing_keeps_quoted_paths_arguments_and_msi_uninstall_intent() {
    for command in [
        r#""C:\Program Files\Example\remove.exe" /uninstall "a b""#,
        r#"C:\Program Files\Example\remove.exe /uninstall "a b""#,
    ] {
        let plan = launch_plan(&reg(command)).unwrap();
        assert_eq!(
            plan.program,
            PathBuf::from(r"C:\Program Files\Example\remove.exe")
        );
        assert_eq!(plan.args, vec!["/uninstall", "a b"]);
    }
    let args = vec![
        String::new(),
        "a b".into(),
        r#"C:\Path with spaces\"#.into(),
        "literal \"quote\"".into(),
    ];
    let joined = format!(
        "stub {}",
        args.iter().map(|s| quote(s)).collect::<Vec<_>>().join(" ")
    );
    assert_eq!(&split(&joined).unwrap()[1..], &args);
    let mut msi = reg("MsiExec.exe /I wrong-id");
    msi.msi = true;
    let plan = launch_plan(&msi).unwrap();
    assert_eq!(plan.args, vec!["/x", &msi.key, "/norestart"]);
    msi.key = "not-a-product-code".into();
    assert!(launch_plan(&msi).is_err());
    assert!(launch_plan(&reg("..\\remove.exe /x")).is_err());
    assert!(launch_plan(&reg("not-an-executable-command")).is_err());
    assert!(launch_plan(&reg("C:\\remove.exe\0 /x")).is_err());
    assert_eq!(
        launch_plan(&reg(r"C:\folder.exe\remove.exe /x"))
            .unwrap()
            .program,
        PathBuf::from(r"C:\folder.exe\remove.exe")
    );
}
#[test]
fn registry_metadata_honors_hidden_and_no_remove_and_size_units() {
    let path = format!(
        "Software\\DriverDoc\\AppInventoryFixture-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    struct Fixture(String);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = CURRENT_USER.remove_tree(&self.0);
        }
    }
    let fixture = Fixture(path);
    let key = CURRENT_USER.create(&fixture.0).unwrap();
    key.set_string("DisplayName", "Driver Doc disposable registration fixture")
        .unwrap();
    key.set_string(
        "UninstallString",
        r#""C:\Nonexistent Fixture\remove.exe" /uninstall"#,
    )
    .unwrap();
    key.set_u32("EstimatedSize", 1024).unwrap();
    let app = registered(&key, false, 0x100, "fixture".into()).unwrap();
    assert_eq!(app.size, Some(1024 * 1024));
    assert!(app.removable());
    key.set_u32("NoRemove", 1).unwrap();
    assert!(
        !registered(&key, false, 0x100, "fixture".into())
            .unwrap()
            .removable()
    );
    key.set_u32("SystemComponent", 1).unwrap();
    assert!(registered(&key, false, 0x100, "fixture".into()).is_none());
}
#[test]
fn actual_inventory_is_read_only_and_contains_valid_names_and_bounded_icons() {
    let snapshot = inventory().unwrap();
    assert!(!snapshot.apps.is_empty());
    assert!(
        snapshot
            .apps
            .iter()
            .all(|a| !a.name.is_empty() && !a.id.is_empty())
    );
    assert!(snapshot.icons.len() <= 96);
    assert!(
        snapshot
            .icons
            .iter()
            .all(|(_, rgba)| rgba.len() == 48 * 48 * 4)
    );
    assert!(
        packages().is_ok(),
        "current-user package discovery should not require elevation"
    );
}
#[test]
#[ignore = "Harmless child fixture launched only by native_launcher_runs_only_its_own_test_child"]
fn uninstaller_fixture() {}
#[test]
fn native_launcher_runs_only_its_own_test_child() {
    let plan = Launch {
        program: std::env::current_exe().unwrap(),
        args: vec![
            "--ignored".into(),
            "--exact".into(),
            "apps::native::tests::uninstaller_fixture".into(),
        ],
    };
    assert_eq!(run(&plan, false).unwrap(), 0);
}
