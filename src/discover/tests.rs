use super::*;
fn article(repo: &str) -> String {
    format!(
        r#"<article class="Box-row extra"><h2 class='h3'><a data-meta="a > b" href="/{repo}"><svg><path/></svg><span>owner /</span> project</a></h2><p>A &amp; B &#x1f680; <b>tool</b><script>do not display</script></p><span><span itemprop="programmingLanguage">Rust</span></span><a href="/{repo}/stargazers"><svg><path/></svg>12,345</a><span class="float-sm-right"><svg><path/></svg>456 stars this week</span></article>"#
    )
}
#[test]
fn parses_real_trending_structure_without_executing_markup_or_fabricating_metrics() {
    let projects = html::parse(&article("owner/project"), Period::Weekly).unwrap();
    let p = &projects[0];
    assert_eq!(p.repo, "owner/project");
    assert_eq!(p.description, "A & B 🚀 tool");
    assert_eq!(p.language, "Rust");
    assert_eq!(p.stars, Some(12345));
    assert_eq!(p.gained, Some(456));
    assert_eq!(p.url(), "https://github.com/owner/project");
    assert_eq!(
        html::parse(&article("owner/project"), Period::Daily).unwrap()[0].gained,
        None
    );
    let missing = "<article class='Box-row'><h2><a href='/o/r'>r</a></h2></article>";
    let p = html::parse(missing, Period::Weekly).unwrap().remove(0);
    assert!(p.stars.is_none() && p.gained.is_none() && p.language.is_empty());
}
#[test]
fn parser_caps_deduplicates_and_rejects_external_or_malformed_destinations() {
    let mut input = article("OWNER/project")
        + &article("owner/project")
        + &article("../bad")
        + &article("https://evil.test")
        + &article("owner/repo?redirect=bad");
    for i in 0..50 {
        input.push_str(&article(&format!("owner/p{i}")));
    }
    let projects = html::parse(&input, Period::Weekly).unwrap();
    assert_eq!(projects.len(), MAX_PROJECTS);
    assert_eq!(projects[1].repo, "owner/p0");
    assert!(projects.iter().all(Project::valid));
    for page in [
        "<html>Rate limited</html>",
        "<article><h2><a href='javascript:bad'>bad</a></h2></article>",
        "<article class='Box-row'><h2><a href='//evil.test/x'>x</a></h2></article>",
    ] {
        assert!(html::parse(page, Period::Weekly).is_err());
    }
    assert!(html::parse(&"x".repeat(MAX_PAGE + 1), Period::Weekly).is_err());
}
#[test]
fn cache_validation_and_worker_failure_keep_stale_results_without_automatic_retry() {
    let snapshot = Snapshot {
        period: Period::Weekly,
        fetched: now() - 7200,
        projects: html::parse(&article("o/r"), Period::Weekly).unwrap(),
    };
    assert!(snapshot.valid());
    assert!(!snapshot.fresh());
    let path = std::env::temp_dir().join(format!(
        "driverdoc-discover-test-{}.json",
        std::process::id()
    ));
    std::fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
    assert!(read_cache(&path, Period::Weekly).is_some());
    assert!(read_cache(&path, Period::Daily).is_none());
    std::fs::write(&path, b"broken cache").unwrap();
    assert!(read_cache(&path, Period::Weekly).is_none());
    std::fs::remove_file(path).unwrap();
    let mut d = Discover::default();
    let (tx, rx) = mpsc::channel();
    d.receiver = Some(rx);
    d.loading = true;
    d.snapshot = Some(snapshot);
    tx.send(Update {
        snapshot: None,
        error: Some("offline".into()),
        finished: true,
    })
    .unwrap();
    drop(tx);
    assert!(d.poll());
    assert!(!d.loading);
    assert!(d.snapshot.is_some());
    assert_eq!(d.notice.as_deref(), Some("offline"));
    assert!(!d.poll());
    d.last_request = Some(Instant::now());
    d.load(Period::Weekly, true, std::sync::Arc::new(|| {}));
    assert!(!d.loading);
    assert!(d.receiver.is_none());
}
#[test]
#[ignore = "Explicit live GitHub smoke check; normal tests stay offline"]
fn live_github_trending_uses_native_http_and_current_markup() {
    let page = crate::downloads::fetch_text(&Period::Weekly.source(), MAX_PAGE).unwrap();
    let projects = html::parse(&page, Period::Weekly).unwrap();
    assert!(!projects.is_empty() && projects.len() <= MAX_PROJECTS);
    assert!(projects.iter().all(Project::valid));
    assert!(
        projects
            .iter()
            .any(|p| p.stars.is_some() && p.gained.is_some())
    );
    println!(
        "Read {} ranked projects; first: {}",
        projects.len(),
        projects[0].repo
    );
}
