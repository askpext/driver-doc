use crate::{Page, State, icons, inventory::Driver};
use rune::{
    Color, Cx, El, Icon, ScrollSpec, Spring, SurfaceFit, TextStyle, Transition, col, el, icon, row,
    text, text_input,
};

fn c(hex: u32) -> Color {
    let decode = |v: u32| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    Color {
        r: decode((hex >> 16) & 255),
        g: decode((hex >> 8) & 255),
        b: decode(hex & 255),
        a: 1.0,
    }
}
const NAVY: u32 = 0x101A25;
const INK: u32 = 0xF1E8DC;
const MUTED: u32 = 0xB9C3CC;
const ACCENT: u32 = 0xF6AA93;
const GREEN: u32 = 0xB3DBC2;

fn label(value: impl Into<String>, size: f32, weight: f32, color: u32) -> El {
    text(value)
        .font(TextStyle::new(size, weight))
        .color(c(color))
}
fn eyebrow(value: impl Into<String>, color: u32) -> El {
    text(value)
        .font(TextStyle::new(10.0, 600.0).tracking(1.6))
        .color(c(color))
}
fn line() -> El {
    el().w_full().h(1.0).fill(Color::WHITE.alpha(0.10))
}
fn spacer() -> El {
    el().grow(1.0).min_w(0.0).min_h(0.0)
}
fn button(key: &str, title: &str, primary: bool, action: impl Fn(&mut State) + 'static) -> El {
    row()
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .h(36.0)
        .px(14.0)
        .center()
        .radius(9.0)
        .fill(Color::WHITE.alpha(if primary { 0.16 } else { 0.06 }))
        .border(1.0, Color::WHITE.alpha(0.12))
        .hover(Color::WHITE.alpha(0.20))
        .on_press(action)
        .child(label(title, 12.0, 500.0, INK))
}

fn icon_button(
    key: &str,
    title: &str,
    glyph: &'static Icon,
    action: impl Fn(&mut State) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(title)
        .help(title)
        .focusable(true)
        .size(38.0, 38.0)
        .center()
        .radius(12.0)
        .hover(Color::WHITE.alpha(0.12))
        .press_scale(0.91)
        .on_press(action)
        .child(icon(glyph, 19.0).color(c(INK)))
}

fn motion() -> Transition {
    // Keep the material fully composited while it enters; fading the material's
    // own layer makes its backdrop unavailable until the fade settles.
    let mut transition = Transition::offset(0.0, 18.0);
    transition.removal = Transition::opacity().removal;
    transition
}

pub fn view(s: &State, _: &mut Cx<State>) -> El {
    let mut backdrop = el()
        .key("artwork-background")
        .w_full()
        .h_full()
        .fill(c(NAVY));
    if let Some(image) = &s.background {
        backdrop = backdrop.pixels_fit(image.pixels(), SurfaceFit::Fill);
    }
    let mut content = col()
        .key("app")
        .w_full()
        .h_full()
        .padding(32.0)
        .gap(14.0)
        .linear_gradient(
            0.0,
            [
                (0.0, Color::BLACK.alpha(0.70)),
                (1.0, Color::BLACK.alpha(0.40)),
            ],
        )
        .child(topbar(s));
    if let Some(notice) = &s.notice {
        content = content.child(
            row()
                .w_full()
                .px(14.0)
                .py(9.0)
                .gap(10.0)
                .radius(10.0)
                .backdrop_blur(16.0)
                .fill(Color::BLACK.alpha(0.35))
                .child(label(notice, 12.0, 400.0, INK).grow(1.0).wrap())
                .child(button("dismiss-notice", "Dismiss", false, |s| {
                    s.notice = None
                })),
        );
    }
    let page = match s.page {
        Page::Overview => home(s),
        Page::Category => stage(category(s)),
        Page::Device => stage(device(s)),
        Page::Changes => stage(
            changes(s)
                .w_full()
                .max_w(900.0)
                .padding(28.0)
                .radius(22.0)
                .backdrop_blur(24.0)
                .fill(Color::BLACK.alpha(0.40)),
        ),
    };
    content = content.child(page);
    backdrop.child(content)
}

fn topbar(s: &State) -> El {
    let mut bar = row().w_full().h(38.0).gap(10.0).center_y();
    if s.page != Page::Overview {
        bar = bar.child(icon_button("back", "Back", &icons::BACK, |s| s.back()));
    }
    bar.child(label("driver doc", 14.0, 500.0, INK).key("brand"))
        .child(spacer())
        .child(icon_button(
            "nav-changes",
            "Snapshots",
            &icons::HISTORY,
            |s| s.page = Page::Changes,
        ))
}

fn name(category: &str) -> &str {
    match category {
        "Audio" => "Sound",
        "Peripherals" => "Accessories",
        _ => category,
    }
}

fn tint(category: &str) -> u32 {
    match category {
        "Audio" => 0xFFD1B8,
        "Graphics" => 0xAFD1FA,
        "Network" => 0xA9DFCF,
        "Storage" => 0xCDBFF0,
        "Peripherals" => 0xEED398,
        "System" => 0xEABCCB,
        _ => INK,
    }
}

fn mark(category: &str, size: f32, glyph_size: f32) -> El {
    el().key(format!("mark-{category}"))
        .size(size, size)
        .center()
        .matched(format!("category-{category}"))
        .motion(Spring::new(0.40, 0.03))
        .child(
            icon(icons::category(category), glyph_size)
                .key(format!("glyph-{category}"))
                .color(c(tint(category))),
        )
}

fn home(s: &State) -> El {
    let mut grid = col().key("category-grid").w(720.0).gap(24.0);
    for categories in [
        ["Audio", "Graphics", "Network"],
        ["Storage", "Peripherals", "System"],
    ] {
        let mut tiles = row().w_full().gap(36.0);
        for category in categories {
            let hovered = s.hovered_category == Some(category);
            let glyph = mark(category, 112.0, 80.0);
            let glass = col()
                .key(format!("glass-{category}"))
                .size(184.0, 184.0)
                .center()
                .gap(6.0)
                .radius(36.0)
                .continuous_corners()
                .backdrop_blur(18.0)
                .fill(
                    c(if hovered { 0x20303C } else { 0x101B26 }).alpha(if hovered {
                        0.58
                    } else {
                        0.46
                    }),
                )
                .border(
                    1.0,
                    c(tint(category)).alpha(if hovered { 0.48 } else { 0.19 }),
                )
                .shadow(
                    if hovered { 14.0 } else { 7.0 },
                    if hovered { 30.0 } else { 22.0 },
                    Color::BLACK.alpha(0.24),
                )
                .offset(0.0, if hovered { -6.0 } else { 0.0 })
                .motion(Spring::new(0.28, 0.0))
                .child(
                    glyph
                        .scale(if hovered { 1.045 } else { 1.0 })
                        .scale_motion(Spring::new(0.30, 0.0)),
                )
                .child(label(name(category), 14.0, 450.0, INK));
            tiles = tiles.child(
                col()
                    .key(format!("category-{category}"))
                    .role("button")
                    .label(name(category))
                    .focusable(true)
                    .w(216.0)
                    .h(196.0)
                    .center()
                    .press_offset(0.0, 1.5)
                    .press_motion(Spring::new(0.12, 0.0), Spring::new(0.28, 0.0))
                    .on_hover_change(move |s: &mut State, inside, tx| {
                        if inside {
                            s.hovered_category = Some(category);
                        } else if s.hovered_category == Some(category) {
                            s.hovered_category = None;
                        }
                        tx.animated();
                    })
                    .on_press(move |s: &mut State| s.open_category(category))
                    .child(glass),
            );
        }
        grid = grid.child(tiles);
    }
    col()
        .key("home")
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(28.0)
        .transition(Transition::scale(1.025))
        .transition_motion(Spring::new(0.40, 0.0), Spring::new(0.20, 0.0))
        .child(
            label("Your devices.", 30.0, 400.0, INK)
                .font(TextStyle::new(30.0, 400.0).tracking(-0.8)),
        )
        .child(grid)
        .child(
            row()
                .gap(8.0)
                .center()
                .h(34.0)
                .child(button("all-drivers", "All drivers", false, |s| {
                    s.open_category("All devices")
                }))
                .child(icon_button(
                    "scan-home",
                    if s.scanning {
                        "Scanning…"
                    } else {
                        "Scan again"
                    },
                    &icons::REFRESH,
                    |s| s.scan(),
                )),
        )
        .child(
            label(
                if s.scanning {
                    "Reading your devices…"
                } else {
                    ""
                },
                11.0,
                400.0,
                MUTED,
            )
            .h(14.0),
        )
}

fn stage(panel: El) -> El {
    row()
        .key("stage")
        .transition(Transition::none())
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .child(panel)
}

fn sheet(key: &str) -> El {
    col()
        .key(key)
        .w(840.0)
        .h_full()
        .max_h(680.0)
        .padding(28.0)
        .gap(20.0)
        .radius(24.0)
        .backdrop_blur(28.0)
        .fill(Color::BLACK.alpha(0.40))
        .border(1.0, Color::WHITE.alpha(0.10))
        .transition(motion())
        .transition_motion(Spring::new(0.40, 0.02), Spring::new(0.22, 0.0))
}

fn category(s: &State) -> El {
    let visible = s.visible();
    let total = s.inventory.as_ref().map_or(0, |i| {
        i.drivers
            .iter()
            .filter(|d| s.category == "All devices" || d.category() == s.category)
            .count()
    });
    let problems = s.inventory.as_ref().map_or(0, |i| {
        i.drivers
            .iter()
            .filter(|d| {
                (s.category == "All devices" || d.category() == s.category) && d.has_problem()
            })
            .count()
    });
    let mut header = row()
        .w_full()
        .gap(16.0)
        .center_y()
        .child(mark(&s.category, 54.0, 38.0))
        .child(
            col()
                .gap(5.0)
                .child(label(name(&s.category), 26.0, 450.0, INK))
                .child(label(format!("{total} drivers"), 11.0, 400.0, MUTED)),
        )
        .child(spacer());
    if problems > 0 {
        header = header.child(button(
            "filter-problems",
            if s.problems_only {
                "Show all"
            } else {
                "Needs attention"
            },
            s.problems_only,
            |s| s.problems_only = !s.problems_only,
        ));
    }
    header = header.child(icon_button(
        "scan",
        if s.scanning {
            "Scanning…"
        } else {
            "Scan again"
        },
        &icons::REFRESH,
        |s| s.scan(),
    ));
    let search = row()
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .radius(11.0)
        .fill(Color::WHITE.alpha(0.06))
        .child(icon(&icons::SEARCH, 16.0).color(c(MUTED)))
        .child(
            text_input(&s.query, TextStyle::new(12.0, 400.0))
                .key("search")
                .label("Search drivers")
                .placeholder("Find a driver", c(MUTED))
                .color(c(INK))
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut State| &mut s.query),
        );
    let mut list = col()
        .key("driver-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    if visible.is_empty() {
        list = list.child(
            col()
                .w_full()
                .py(55.0)
                .center()
                .gap(8.0)
                .child(label(
                    if s.scanning {
                        "Looking for your devices…"
                    } else {
                        "No drivers to show"
                    },
                    17.0,
                    400.0,
                    INK,
                ))
                .child(label(
                    if s.inventory.is_none() {
                        "Try scanning again."
                    } else {
                        "Try a different search."
                    },
                    12.0,
                    400.0,
                    MUTED,
                )),
        );
    }
    for (index, d) in visible.iter().enumerate() {
        let id = d.id.clone();
        let mut item = row()
            .key(format!("device-{index}"))
            .role("button")
            .label(format!("Open {}", d.name))
            .focusable(true)
            .w_full()
            .h(70.0)
            .px(12.0)
            .gap(15.0)
            .center_y()
            .radius(10.0)
            .hover(Color::WHITE.alpha(0.08))
            .press_scale(0.992)
            .on_press(move |s: &mut State| {
                s.selected = Some(id.clone());
                s.page = Page::Device;
            })
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(6.0)
                    .child(label(&d.name, 14.0, 450.0, INK).truncate())
                    .child(
                        label(
                            if d.provider.is_empty() {
                                "Unknown provider"
                            } else {
                                &d.provider
                            },
                            11.0,
                            400.0,
                            MUTED,
                        )
                        .truncate(),
                    ),
            );
        if d.has_problem() {
            item = item.child(
                el().size(6.0, 6.0)
                    .radius(3.0)
                    .fill(c(ACCENT))
                    .help("Windows reports a device problem"),
            );
        }
        item = item.child(icon(&icons::NEXT, 15.0).color(c(MUTED)));
        list = list.child(item);
    }
    sheet("category-sheet")
        .child(header)
        .child(search)
        .child(list)
}

fn device(s: &State) -> El {
    let selected = s.inventory.as_ref().and_then(|i| {
        i.drivers
            .iter()
            .find(|d| s.selected.as_deref() == Some(d.id.as_str()))
    });
    let Some(d) = selected else {
        return sheet("details")
            .child(label(
                "This device is no longer in the inventory.",
                20.0,
                400.0,
                INK,
            ))
            .child(button("missing-back", "Back to devices", false, |s| {
                s.back()
            }));
    };
    let mut content = col()
        .w_full()
        .gap(20.0)
        .child(mark(d.category(), 62.0, 43.0))
        .child(label(&d.name, 26.0, 450.0, INK).w_full().wrap())
        .child(label(
            if d.has_problem() {
                format!("Windows problem code {}", d.problem.unwrap_or_default())
            } else if d.problem.is_some() {
                "Working normally".into()
            } else {
                "Status not reported".into()
            },
            12.0,
            400.0,
            if d.has_problem() {
                ACCENT
            } else if d.problem.is_some() {
                GREEN
            } else {
                MUTED
            },
        ))
        .child(line());
    for (title, value) in [
        ("Provider", d.provider.as_str()),
        ("Version", &d.version),
        ("Driver date", &d.date),
        ("Package", &d.inf),
        (
            "Signature",
            if d.signed {
                "Reported signed by Windows"
            } else {
                "Not reported as signed"
            },
        ),
    ] {
        content = content.child(
            row()
                .w_full()
                .gap(24.0)
                .center_y()
                .child(label(title, 12.0, 400.0, MUTED).w(110.0))
                .child(
                    label(
                        if value.is_empty() {
                            "Not reported"
                        } else {
                            value
                        },
                        14.0,
                        400.0,
                        INK,
                    )
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap_anywhere(),
                ),
        );
    }
    let id = d.id.clone();
    content = content
        .child(line())
        .child(label("Device ID", 11.0, 400.0, MUTED))
        .child(
            label(&d.id, 11.0, 400.0, INK)
                .font(TextStyle::new(11.0, 400.0).mono())
                .w_full()
                .wrap_anywhere(),
        )
        .child(
            row()
                .key("copy-device")
                .role("button")
                .label("Copy device ID")
                .focusable(true)
                .h(32.0)
                .px(12.0)
                .center()
                .radius(9.0)
                .hover(Color::WHITE.alpha(0.10))
                .on_press_tx(move |_: &mut State, tx| tx.copy(&id))
                .child(label("Copy device ID", 11.0, 400.0, INK)),
        );
    sheet("details")
        .scroll(ScrollSpec::default())
        .child(content)
}

fn footer(s: &State) -> El {
    row()
        .w_full()
        .center_y()
        .gap(12.0)
        .child(label(
            s.inventory
                .as_ref()
                .map_or("Waiting for a scan".into(), |i| {
                    format!("Last scanned {}", i.captured_at)
                }),
            10.0,
            400.0,
            MUTED,
        ))
        .child(spacer())
        .child(label(
            format!("v{}", env!("CARGO_PKG_VERSION")),
            10.0,
            400.0,
            MUTED,
        ))
        .child(
            row()
                .key("third-party-notices")
                .role("button")
                .label("Third-party notices")
                .focusable(true)
                .h(30.0)
                .px(10.0)
                .center()
                .radius(8.0)
                .hover(Color::WHITE.alpha(0.08))
                .on_press_tx(|s: &mut State, tx| {
                    let directory = crate::inventory::data_dir();
                    let path = directory.join("THIRD_PARTY_NOTICES.txt");
                    if let Err(error) = std::fs::create_dir_all(&directory).and_then(|_| {
                        std::fs::write(&path, include_str!("../THIRD_PARTY_NOTICES.txt"))
                    }) {
                        s.notice = Some(format!("Could not open notices: {error}"));
                        return;
                    }
                    if let Err(error) = tx.open_path(&path) {
                        s.notice = Some(format!("Could not open notices: {error}"));
                    }
                })
                .child(label("Third-party notices", 10.0, 400.0, MUTED)),
        )
}

fn changes(s: &State) -> El {
    let body = col()
        .key("changes-page")
        .grow(1.0)
        .min_h(0.0)
        .gap(20.0)
        .child(eyebrow("YOUR SNAPSHOTS", ACCENT))
        .child(label("What changed.", 38.0, 500.0, INK))
        .child(label(
            "Save a snapshot, then compare it with your next scan. Everything stays on this PC.",
            13.0,
            400.0,
            MUTED,
        ))
        .child(
            row()
                .gap(10.0)
                .child(button(
                    "save-snapshot",
                    if s.baseline.is_some() {
                        "Replace saved snapshot"
                    } else {
                        "Save first snapshot"
                    },
                    true,
                    |s| s.save_snapshot(),
                ))
                .child(button(
                    "scan-changes",
                    if s.scanning {
                        "Scanning…"
                    } else {
                        "Scan again"
                    },
                    false,
                    |s| s.scan(),
                )),
        );
    let mut journal = col()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .scroll(ScrollSpec::default());
    if let Some((current, baseline)) = s.inventory.as_ref().zip(s.baseline.as_ref()) {
        journal = journal.child(line()).child(eyebrow(
            format!("COMPARING WITH  {}", baseline.captured_at),
            MUTED,
        ));
        let changed = current.changed(baseline);
        let added: Vec<_> = current
            .drivers
            .iter()
            .filter(|d| !baseline.drivers.iter().any(|old| old.id == d.id))
            .collect();
        let removed: Vec<_> = baseline
            .drivers
            .iter()
            .filter(|d| !current.drivers.iter().any(|new| new.id == d.id))
            .collect();
        if changed.is_empty() && added.is_empty() && removed.is_empty() {
            journal = journal.child(
                col()
                    .w_full()
                    .padding(30.0)
                    .gap(12.0)
                    .radius(8.0)
                    .fill(Color::WHITE.alpha(0.06))
                    .child(label(
                        "Everything is where you left it.",
                        23.0,
                        500.0,
                        GREEN,
                    ))
                    .child(label(
                        "No version, package, or inventory changes since your saved snapshot.",
                        12.0,
                        400.0,
                        MUTED,
                    )),
            );
        }
        for (index, (new, old)) in changed.iter().enumerate() {
            journal = journal.child(change_row(
                &format!("change-{index}"),
                new,
                &format!(
                    "{}  →  {}  ·  {} → {}",
                    old.version, new.version, old.inf, new.inf
                ),
                "CHANGED",
            ));
        }
        for (index, driver) in added.iter().enumerate() {
            journal = journal.child(change_row(
                &format!("added-{index}"),
                driver,
                &driver.version,
                "ADDED",
            ));
        }
        for (index, driver) in removed.iter().enumerate() {
            journal = journal.child(change_row(
                &format!("removed-{index}"),
                driver,
                "Absent from latest inventory",
                "REMOVED",
            ));
        }
    } else {
        journal = journal.child(col().w_full().padding(32.0).gap(14.0).radius(8.0).border(1.0, Color::WHITE.alpha(0.10))
            .child(label("Start with a snapshot.", 25.0, 500.0, INK))
            .child(label(if s.inventory.is_some() { "Save today’s driver inventory as a baseline. Future scans will reveal changed versions, newly detected devices, and devices no longer listed." } else { "Complete a Windows scan before saving your first snapshot." }, 13.0, 400.0, MUTED).w_full().wrap()));
    }
    body.child(journal).child(footer(s))
}

fn change_row(key: &str, driver: &Driver, description: &str, status: &str) -> El {
    row()
        .key(key)
        .w_full()
        .padding(18.0)
        .gap(20.0)
        .center_y()
        .radius(6.0)
        .fill(Color::WHITE.alpha(0.04))
        .border(1.0, Color::WHITE.alpha(0.10))
        .child(eyebrow(status, ACCENT))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(7.0)
                .child(label(&driver.name, 14.0, 550.0, INK).wrap())
                .child(label(description, 12.0, 400.0, MUTED).wrap())
                .child(label(
                    format!("Package: {}", driver.inf),
                    10.0,
                    400.0,
                    MUTED,
                )),
        )
}
