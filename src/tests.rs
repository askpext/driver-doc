use super::*;
use inventory::{Driver, Inventory};
use rune::{Env, Runtime};

fn state() -> State {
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

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..65 {
        rt.frame(1.0 / 60.0);
    }
}

fn tap(rt: &mut Runtime<State>, key: &str) {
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

fn assert_inside(rt: &Runtime<State>, key: &str, size: (f32, f32)) {
    let (rect, _) = rt.presented(key).unwrap();
    assert!(rect[0] >= 0.0 && rect[1] >= 0.0, "{key}: {rect:?}");
    assert!(
        rect[0] + rect[2] <= size.0 + 0.1 && rect[1] + rect[3] <= size.1 + 0.1,
        "{key}: {rect:?}"
    );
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
