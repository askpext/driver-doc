use crate::{
    Page, Section, State, icons,
    inventory::Driver,
    processes::{self, AppGroup, Process, Sort},
};
use rune::{
    Color, Cx, El, GrowthSpec, Icon, ScrollSpec, Shape, Spring, SurfaceFit, TextStyle, Transition,
    col, el, row, text, text_input,
};
#[path = "apps_ui.rs"]
mod apps_ui;
#[path = "clipboard_ui.rs"]
mod clipboard_ui;
#[path = "control_ui.rs"]
mod control_ui;
#[path = "discover_ui.rs"]
mod discover_ui;
#[path = "notes_ui.rs"]
mod notes_ui;
#[path = "pocket_ui.rs"]
mod pocket_ui;
pub use notes_ui::key as notes_key;
#[path = "downloads_ui.rs"]
mod downloads_ui;
#[path = "files_ui.rs"]
mod files_ui;
#[path = "preview_ui.rs"]
mod preview_ui;
#[path = "storage_ui.rs"]
mod storage_ui;
#[path = "transfers_ui.rs"]
mod transfers_ui;
pub use files_ui::key as files_key;
#[path = "drawing_ui.rs"]
mod drawing_ui;
#[path = "workspaces_ui.rs"]
mod workspaces_ui;
pub use workspaces_ui::key as workspaces_key;

fn icon(glyph: &'static Icon, size: f32) -> El {
    rune::icon(icons::at_size(glyph, size), size)
}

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
const NAVY: u32 = 0x111719;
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
    action_button(
        key,
        title,
        if primary {
            ButtonTone::Primary
        } else {
            ButtonTone::Secondary
        },
        action,
    )
}

#[derive(Clone, Copy)]
enum ButtonTone {
    Primary,
    Secondary,
    Quiet,
}

fn action_button(
    key: &str,
    title: &str,
    tone: ButtonTone,
    action: impl Fn(&mut State) + 'static,
) -> El {
    let (fill, hover, border, foreground) = match tone {
        ButtonTone::Primary => (c(ACCENT), c(0xFFC0AB), c(ACCENT).alpha(0.85), NAVY),
        ButtonTone::Secondary => (
            Color::WHITE.alpha(0.045),
            Color::WHITE.alpha(0.085),
            Color::WHITE.alpha(0.12),
            INK,
        ),
        ButtonTone::Quiet => (
            Color::TRANSPARENT,
            Color::WHITE.alpha(0.055),
            Color::TRANSPARENT,
            MUTED,
        ),
    };
    row()
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .w_fit()
        .h(36.0)
        .px(14.0)
        .gap(8.0)
        .center()
        .radius(11.0)
        .fill(fill)
        .border(1.0, border)
        .hover(hover)
        .hover_border(if matches!(tone, ButtonTone::Primary) {
            c(0xFFD4C6)
        } else {
            Color::WHITE.alpha(0.20)
        })
        .hover_motion(Spring::new(0.16, 0.0), Spring::new(0.22, 0.0))
        .press_scale(0.98)
        .focus_ring(2.0, 3.0, c(ACCENT).alpha(0.75))
        .on_press(action)
        .child(label(title, 12.0, 550.0, foreground))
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
        .hover_motion(Spring::new(0.16, 0.0), Spring::new(0.22, 0.0))
        .press_scale(0.96)
        .focus_ring(2.0, 3.0, c(ACCENT).alpha(0.75))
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
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .padding(24.0)
        .gap(14.0)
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
    let page = if s.automation.panel {
        stage(agent_panel(s).max_w(850.0))
    } else if s.section == Section::Processes {
        stage(processes(s))
    } else if s.section == Section::Storage {
        stage(storage_ui::view(s))
    } else if s.section == Section::Files {
        stage(files_ui::view(s))
    } else if s.section == Section::Apps {
        stage(apps_ui::view(s))
    } else if s.section == Section::Control {
        stage(control_ui::view(s))
    } else if s.section == Section::Clipboard {
        stage(clipboard_ui::view(s))
    } else if s.section == Section::Transfers {
        stage(transfers_ui::view(s))
    } else if s.section == Section::Downloads {
        stage(downloads_ui::view(s))
    } else if s.section == Section::Discover {
        stage(discover_ui::view(s))
    } else if s.section == Section::Notes {
        stage(notes_ui::view(s))
    } else if s.section == Section::Pocket {
        stage(pocket_ui::view(s))
    } else if s.section == Section::Workspaces {
        stage(workspaces_ui::view(s))
    } else if s.section == Section::Excalidraw {
        stage(drawing_ui::view(s))
    } else {
        match s.page {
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
        }
    };
    content = content.child(page);
    backdrop.child(
        row()
            .w_full()
            .h_full()
            .padding(16.0)
            .gap(4.0)
            .linear_gradient(
                0.0,
                [
                    (0.0, Color::BLACK.alpha(0.14)),
                    (1.0, Color::BLACK.alpha(0.04)),
                ],
            )
            .child(sidebar(s))
            .child(content),
    )
}

fn sidebar(s: &State) -> El {
    let mut rail = col()
        .key("sidebar")
        .w(82.0)
        .h_full()
        .padding(8.0)
        .gap(4.0)
        .radius(25.0)
        .continuous_corners()
        .backdrop_blur(20.0)
        .fill(Color::BLACK.alpha(0.24))
        .border(1.0, Color::WHITE.alpha(0.09))
        .child(
            el().w_full()
                .h(50.0)
                .center()
                .child(icon(&icons::NOOK, 30.0).color(c(ACCENT))),
        )
        .child(spacer());
    for (section, key, title, glyph) in [
        (Section::Drivers, "nav-drivers", "Drivers", &icons::ALL),
        (
            Section::Processes,
            "nav-processes",
            "Processes",
            &icons::ACTIVITY,
        ),
        (Section::Storage, "nav-storage", "Storage", &icons::STORAGE),
        (Section::Files, "nav-files", "Files", &icons::FOLDER),
        (
            Section::Downloads,
            "nav-downloads",
            "Downloads",
            &icons::DOWNLOAD,
        ),
        (Section::Apps, "nav-apps", "Apps", &icons::APP),
        (Section::Control, "nav-control", "Control", &icons::CONTROL),
        (
            Section::Clipboard,
            "nav-clipboard",
            "Clipboard",
            &icons::CLIPBOARD,
        ),
        (Section::Discover, "nav-discover", "Discover", &icons::GLOBE),
        (Section::Notes, "nav-notes", "Notes", &icons::NOTES),
        (
            Section::Excalidraw,
            "nav-excalidraw",
            "Excalidraw",
            &icons::GRAPHICS,
        ),
        (
            Section::Workspaces,
            "nav-workspaces",
            "Workspaces",
            &icons::LAYERS,
        ),
        (Section::Pocket, "nav-pocket", "Pocket", &icons::PHONE),
        (
            Section::Transfers,
            "nav-transfers",
            "Transfers",
            &icons::TRANSFERS,
        ),
    ]
    .into_iter()
    .filter(|(section, _, _, _)| {
        *section != Section::Transfers || s.files.operations.show_transfers()
    }) {
        let active = s.section == section;
        rail = rail.child(
            col()
                .key(key)
                .role("button")
                .label(title)
                .help(title)
                .focusable(true)
                .w_full()
                .h(if s.files.operations.show_transfers() {
                    38.0
                } else {
                    40.0
                })
                .center()
                .gap(4.0)
                .radius(18.0)
                .fill(Color::WHITE.alpha(if active { 0.12 } else { 0.0 }))
                .border(1.0, Color::WHITE.alpha(if active { 0.15 } else { 0.0 }))
                .hover(Color::WHITE.alpha(0.16))
                .press_scale(0.96)
                .on_press(move |s: &mut State| {
                    if s.section != section {
                        s.switch_section(section);
                    }
                })
                .child(icon(glyph, 23.0).color(c(if active { ACCENT } else { MUTED })))
                .child(label(
                    title,
                    10.0,
                    if active { 600.0 } else { 400.0 },
                    if active { INK } else { MUTED },
                )),
        );
    }
    rail.child(spacer()).child(
        el().w_full()
            .h(50.0)
            .center()
            .child(label("WINDOWS", 8.0, 500.0, MUTED)),
    )
}

fn topbar(s: &State) -> El {
    let mut bar = row().w_full().h(38.0).gap(10.0).center_y();
    if !s.automation.panel && s.section == Section::Drivers && s.page != Page::Overview {
        bar = bar.child(icon_button("back", "Back", &icons::BACK, |s| s.back()));
    }
    bar = bar
        .child(label("nook", 14.0, 500.0, INK).key("brand"))
        .child(spacer());
    bar = bar.child(button(
        "agent-panel",
        if s.automation.enabled() {
            "Agent access · On"
        } else {
            "Agent access"
        },
        false,
        |s| {
            s.automation.panel = !s.automation.panel;
            if s.automation.panel {
                s.drawing.leave();
            }
        },
    ));
    if s.section == Section::Drivers {
        bar = bar.child(icon_button(
            "nav-changes",
            "Snapshots",
            &icons::HISTORY,
            |s| s.page = Page::Changes,
        ));
    }
    bar
}

fn agent_panel(s: &State) -> El {
    let mut panel = col().key("agent-access-panel").w_full().padding(16.0).gap(12.0)
        .radius(16.0).fill(Color::WHITE.alpha(0.045)).border(1.0, Color::WHITE.alpha(0.10))
        .child(row().w_full().center_y().gap(12.0)
            .child(col().grow(1.0).min_w(0.0).gap(5.0)
                .child(label("Local agent access", 16.0, 550.0, INK))
                .child(label("Let connected assistants inspect Nook and navigate its sections. Only software running as your Windows account can connect.", 11.0, 400.0, MUTED).w_full().wrap()))
            .child(button("agent-toggle", if s.automation.enabled() { "Disable access" } else { "Enable access" }, !s.automation.enabled(), crate::automation::toggle))
            .child(button("agent-close", "Done", false, |s| s.automation.panel=false)))
        .child(label("Scope: current UI metadata and process summaries. Clipboard and Pocket content stays redacted. No file writes, uninstall, End Task, or system-setting changes are exposed.", 10.0, 400.0, MUTED).w_full().wrap());
    if s.automation.enabled() {
        panel = panel.child(row().w_full().gap(12.0).center_y()
            .child(label("Notes titles, snippets, and visible note text require separate permission.", 11.0, 400.0, MUTED).grow(1.0).min_w(0.0).wrap())
            .child(button("agent-notes", if s.automation.allow_notes { "Notes access: Allowed" } else { "Allow Notes access" }, false, |s| s.automation.allow_notes = !s.automation.allow_notes)))
            .child(label("CLI: Nook.exe status --json    ·    MCP: Nook.exe mcp", 10.0, 400.0, ACCENT).font(TextStyle::new(10.0,400.0).mono()));
    }
    if let Some(notice) = &s.automation.notice {
        panel = panel.child(label(notice, 11.0, 400.0, ACCENT).w_full().wrap());
    }
    panel
}

fn percent(value: Option<f64>) -> String {
    value.map_or_else(|| "—".into(), |value| format!("{value:.1}%"))
}
fn memory(value: Option<u64>) -> String {
    value.map_or_else(
        || "—".into(),
        |bytes| {
            if bytes >= 1024 * 1024 * 1024 {
                format!("{:.2} GiB", bytes as f64 / 1024.0_f64.powi(3))
            } else {
                format!("{:.1} MiB", bytes as f64 / 1024.0_f64.powi(2))
            }
        },
    )
}

fn metric(title: &str, value: String, detail: String, color: u32) -> El {
    row()
        .grow(1.0)
        .min_w(0.0)
        .h(78.0)
        .px(18.0)
        .gap(15.0)
        .center_y()
        .radius(15.0)
        .fill(Color::WHITE.alpha(0.045))
        .border(1.0, Color::WHITE.alpha(0.07))
        .child(
            col()
                .gap(5.0)
                .child(eyebrow(title, color))
                .child(label(value, 25.0, 450.0, INK)),
        )
        .child(spacer())
        .child(label(detail, 11.0, 400.0, MUTED))
}

fn processes(s: &State) -> El {
    if s.processes.show_all {
        return process_table(s);
    }
    let p = &s.processes;
    let snapshot = p.snapshot.as_ref();
    let apps = snapshot
        .map(|snapshot| processes::app_groups(snapshot, p.sort))
        .unwrap_or_default();
    let status = processes::workload(snapshot);
    let status_color = match status {
        "Busy" => ACCENT,
        "In use" => 0xEED398,
        _ => GREEN,
    };
    let count = snapshot.map_or(0, |snapshot| snapshot.processes.len());
    let ram = snapshot
        .filter(|s| s.memory_total != 0)
        .map(|s| s.memory_used as f64 / s.memory_total as f64 * 100.0);
    let mut panel = sheet("processes-page").w_full().max_w(1080.0).max_h(760.0).gap(14.0)
        .child(row().w_full().center_y().gap(12.0)
            .child(col().grow(1.0).min_w(0.0).gap(5.0)
                .child(label("Your PC, at a glance.", 28.0, 400.0, INK).key("process-overview-title"))
                .child(label("Live CPU, memory, and open apps.", 11.0, 400.0, MUTED)))
            .child(row().key("workload-rating").px(13.0).h(31.0).gap(7.0).center_y().radius(16.0)
                .fill(c(status_color).alpha(0.10)).border(1.0, c(status_color).alpha(0.20))
                .help("Current workload, not a PC score. Busy: CPU ≥80% or RAM ≥90%. In use: CPU ≥40% or RAM ≥75%. Otherwise: Light.")
                .child(icon(&icons::ACTIVITY, 14.0).color(c(status_color)))
                .child(label(status, 11.0, 550.0, status_color))))
        .child(row().w_full().gap(14.0)
            .child(resource_tile("focus-cpu", "CPU", snapshot.and_then(|s| s.cpu),
                "Total processor usage".into(), 0xAFD1FA, p.sort == Sort::Cpu, Sort::Cpu, &p.history))
            .child(resource_tile("focus-memory", "MEMORY", ram,
                snapshot.filter(|s| s.memory_total != 0).map_or_else(|| "Reading memory…".into(),
                    |s| format!("{} of {}", memory(Some(s.memory_used)), memory(Some(s.memory_total)))),
                0xCDBFF0, p.sort == Sort::Memory, Sort::Memory, &p.history)))
        .child(row().w_full().center_y().gap(10.0)
            .child(eyebrow(if p.sort == Sort::Cpu { "APPS · MOST CPU" } else { "APPS · MOST MEMORY" }, MUTED))
            .child(spacer())
            .child(button("show-all-processes", &format!("All {count} processes →"), false, |s| s.processes.show_all = true)));
    let mut cards = col()
        .key("app-cards")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .scroll(ScrollSpec::default());
    if apps.is_empty() {
        cards = cards.child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(90.0)
                .center()
                .gap(8.0)
                .child(label(
                    if snapshot.is_none() {
                        "Getting to know your PC…"
                    } else {
                        "No windowed apps to show"
                    },
                    18.0,
                    400.0,
                    INK,
                ))
                .child(label(
                    "All processes are one click away.",
                    12.0,
                    400.0,
                    MUTED,
                )),
        );
    } else {
        for pair in apps.iter().take(4).collect::<Vec<_>>().chunks(2) {
            let mut pair_row = row().w_full().gap(12.0);
            for app in pair {
                pair_row = pair_row.child(app_card(s, app));
            }
            if pair.len() == 1 {
                pair_row = pair_row.child(el().grow(1.0).min_w(0.0));
            }
            cards = cards.child(pair_row);
        }
    }
    panel = panel.child(cards);
    process_footer(panel, s)
}

fn resource_tile(
    key: &str,
    title: &str,
    value: Option<f64>,
    detail: String,
    tint: u32,
    active: bool,
    sort: Sort,
    history: &processes::History,
) -> El {
    col()
        .key(key)
        .role("button")
        .label(format!("Focus on {title}"))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(198.0)
        .padding(17.0)
        .gap(8.0)
        .radius(20.0)
        .linear_gradient(
            135.0,
            [(0.0, c(tint).alpha(0.10)), (1.0, Color::WHITE.alpha(0.025))],
        )
        .border(1.0, c(tint).alpha(if active { 0.35 } else { 0.12 }))
        .hover(Color::WHITE.alpha(0.08))
        .hover_border(c(tint).alpha(0.50))
        .hover_motion(Spring::new(0.20, 0.0), Spring::new(0.30, 0.0))
        .press_scale(0.99)
        .on_press(move |s: &mut State| s.processes.sort = sort)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    icon(
                        if sort == Sort::Cpu {
                            &icons::SYSTEM
                        } else {
                            &icons::MEMORY
                        },
                        17.0,
                    )
                    .color(c(tint)),
                )
                .child(eyebrow(title, tint))
                .child(spacer())
                .child(label(
                    if active { "In focus" } else { "Tap to focus" },
                    10.0,
                    400.0,
                    MUTED,
                )),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(label(
                    value.map_or_else(|| "—".into(), |v| format!("{v:.0}%")),
                    38.0,
                    400.0,
                    INK,
                ))
                .child(spacer())
                .child(label(detail, 10.0, 400.0, MUTED)),
        )
        .child(history_chart(key, history, sort, tint))
}

fn history_chart(key: &str, history: &processes::History, sort: Sort, tint: u32) -> El {
    let bins = history.bins(sort);
    let scale = if sort == Sort::Cpu {
        (bins
            .iter()
            .flatten()
            .map(|(_, value)| *value)
            .fold(20.0_f64, f64::max)
            / 10.0)
            .ceil()
            * 10.0
    } else {
        100.0
    };
    let measured = bins.iter().flatten().count();
    let mut plot = row().key(format!("{key}-history")).w_full().h(62.0).animate_layout()
        .motion(Spring::new(0.32, 0.0))
        .role("image").label(format!("{sort:?} history: {measured} readings, a 60-second window, scale 0 to {scale:.0} percent"))
        .help("Only real samples are shown. Empty columns mean no measurement. History resets when monitoring resumes.");
    for (slot, sample) in bins.into_iter().enumerate() {
        let column_key = sample.map_or_else(
            || format!("{key}-empty-{slot}"),
            |(serial, _)| format!("{key}-sample-{serial}"),
        );
        let value = sample.map(|(_, value)| value);
        let alpha = if slot == 30 {
            1.0
        } else {
            0.40 + slot as f32 / 60.0
        };
        plot = plot.child(
            el().key(column_key)
                .w_frac(1.0 / processes::HISTORY_SAMPLES as f32)
                .h_full()
                .motion(Spring::new(0.32, 0.0))
                .transition(Transition::offset(0.0, 5.0))
                .transition_motion(Spring::new(0.25, 0.0), Spring::new(0.18, 0.0))
                .shape_with(move |[width, height], _| {
                    let mut shape = Shape::new();
                    let pitch = height / 12.0;
                    let active = value
                        .map(|value| (value / scale * 12.0).ceil() as usize)
                        .unwrap_or(0);
                    for level in 0..12 {
                        let color = if value.is_some() && level < active {
                            c(tint).alpha(alpha)
                        } else {
                            c(tint).alpha(0.065)
                        };
                        shape = shape.rounded_rect(
                            [
                                1.5,
                                height - (level + 1) as f32 * pitch + 1.0,
                                (width - 3.0).max(1.0),
                                (pitch - 2.0).max(1.0),
                            ],
                            0.6,
                            color,
                        );
                    }
                    if value == Some(0.0) {
                        shape = shape.rect(
                            [1.5, height - 1.0, (width - 3.0).max(1.0), 1.0],
                            c(tint).alpha(alpha),
                        );
                    }
                    shape
                }),
        );
    }
    col().w_full().gap(6.0).child(plot).child(
        row()
            .w_full()
            .center_y()
            .child(label("−60s", 9.0, 400.0, MUTED).font(TextStyle::new(9.0, 400.0).mono()))
            .child(spacer())
            .child(
                label(
                    if measured < 2 {
                        "COLLECTING HISTORY".into()
                    } else {
                        format!("0–{scale:.0}%")
                    },
                    9.0,
                    400.0,
                    MUTED,
                )
                .font(TextStyle::new(9.0, 400.0).mono()),
            )
            .child(spacer())
            .child(label("now", 9.0, 400.0, tint).font(TextStyle::new(9.0, 400.0).mono())),
    )
}

fn app_card(s: &State, app: &AppGroup) -> El {
    let process = &s.processes.snapshot.as_ref().unwrap().processes[app.representative];
    let identity = process.identity.clone();
    let palette = [0xAFD1FA, 0xFFD1B8, 0xA9DFCF, 0xCDBFF0, 0xEED398];
    let tint = palette[app.name.bytes().map(|b| b as usize).sum::<usize>() % palette.len()];
    let mut head = row()
        .w_full()
        .gap(10.0)
        .center_y()
        .child(
            el().size(37.0, 37.0)
                .radius(12.0)
                .center()
                .fill(c(tint).alpha(0.12))
                .child(icon(icons::application(&app.name), 22.0).color(c(tint))),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(label(&app.name, 14.0, 500.0, INK).truncate())
                .child(
                    row()
                        .gap(5.0)
                        .center_y()
                        .child(icon(&icons::LAYERS, 10.0).color(c(MUTED)))
                        .child(label(
                            format!(
                                "{} process{}",
                                app.count,
                                if app.count == 1 { "" } else { "es" }
                            ),
                            10.0,
                            400.0,
                            MUTED,
                        )),
                ),
        );
    if process.end_blocked.is_none() && !s.processes.ending {
        head = head.child(
            button(
                &format!("quick-end-{}-{}", identity.pid, identity.created),
                "End task…",
                false,
                move |s| {
                    if s.processes.pending_end.is_none() && !s.processes.ending {
                        s.processes.request_end_for(&identity);
                    }
                },
            )
            .label(format!("End task for {}", app.name))
            .help("Ends the window-owning process after confirmation, not every grouped process."),
        );
    } else if let Some(reason) = &process.end_blocked {
        head = head.child(label("Protected", 10.0, 400.0, MUTED).help(reason));
    }
    col()
        .key(format!("app-card-{}", app.key))
        .grow(1.0)
        .min_w(0.0)
        .h(97.0)
        .px(14.0)
        .py(12.0)
        .gap(10.0)
        .radius(18.0)
        .fill(Color::WHITE.alpha(0.045))
        .border(1.0, Color::WHITE.alpha(0.08))
        .hover_group()
        .hover_border(c(tint).alpha(0.35))
        .hover_motion(Spring::new(0.20, 0.0), Spring::new(0.30, 0.0))
        .matched(format!("app-tile-{}", app.key))
        .motion(Spring::new(0.35, 0.0))
        .transition(Transition::offset(0.0, 10.0))
        .transition_motion(Spring::new(0.30, 0.0), Spring::new(0.20, 0.0))
        .child(head)
        .child(
            row()
                .w_full()
                .gap(18.0)
                .child(label(
                    format!("{} CPU", percent(app.cpu)),
                    12.0,
                    450.0,
                    0xAFD1FA,
                ))
                .child(label(
                    format!("{} RAM", memory(app.memory)),
                    12.0,
                    450.0,
                    0xCDBFF0,
                )),
        )
}

fn process_table(s: &State) -> El {
    let p = &s.processes;
    let snapshot = p.snapshot.as_ref();
    let count = snapshot.map_or(0, |snapshot| snapshot.processes.len());
    let indices = std::rc::Rc::new(p.ordered());
    let panel = sheet("processes-page")
        .w_full()
        .max_w(1080.0)
        .max_h(760.0)
        .gap(16.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(
                    col()
                        .gap(5.0)
                        .child(label("All processes", 28.0, 450.0, INK))
                        .child(label(
                            if snapshot.is_none() {
                                "Reading running processes…".into()
                            } else {
                                format!(
                                    "{count} running · {}",
                                    if p.active {
                                        "Updates every 2 seconds"
                                    } else {
                                        "Paused"
                                    }
                                )
                            },
                            11.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(spacer())
                .child(button("process-overview", "← Overview", false, |s| {
                    s.processes.show_all = false;
                    if s.processes.sort == Sort::Name {
                        s.processes.sort = Sort::Memory;
                    }
                    s.processes.selected = None;
                    s.processes.pending_end = None;
                })),
        )
        .child(
            row()
                .w_full()
                .gap(12.0)
                .child(metric(
                    "CPU",
                    percent(snapshot.and_then(|s| s.cpu)),
                    if snapshot.and_then(|s| s.cpu).is_none() {
                        "Measuring…".into()
                    } else {
                        "Total usage".into()
                    },
                    0xAFD1FA,
                ))
                .child(metric(
                    "MEMORY",
                    snapshot.filter(|s| s.memory_total != 0).map_or_else(
                        || "—".into(),
                        |s| {
                            format!(
                                "{:.0}%",
                                s.memory_used as f64 / s.memory_total as f64 * 100.0
                            )
                        },
                    ),
                    snapshot
                        .filter(|s| s.memory_total != 0)
                        .map_or_else(String::new, |s| {
                            format!(
                                "{} / {}",
                                memory(Some(s.memory_used)),
                                memory(Some(s.memory_total))
                            )
                        }),
                    0xCDBFF0,
                )),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .h(38.0)
                        .px(12.0)
                        .gap(10.0)
                        .center_y()
                        .radius(11.0)
                        .fill(Color::WHITE.alpha(0.06))
                        .child(icon(&icons::SEARCH, 16.0).color(c(MUTED)))
                        .child(
                            text_input(&p.query, TextStyle::new(12.0, 400.0))
                                .key("process-search")
                                .label("Search processes")
                                .placeholder("Find a process or PID", c(MUTED))
                                .color(c(INK))
                                .grow(1.0)
                                .min_w(0.0)
                                .on_edit(|s: &mut State| &mut s.processes.query),
                        ),
                )
                .child(button("sort-memory", "RAM", p.sort == Sort::Memory, |s| {
                    s.processes.sort = Sort::Memory
                }))
                .child(button("sort-cpu", "CPU", p.sort == Sort::Cpu, |s| {
                    s.processes.sort = Sort::Cpu
                }))
                .child(button("sort-name", "Name", p.sort == Sort::Name, |s| {
                    s.processes.sort = Sort::Name
                })),
        )
        .child(
            row()
                .w_full()
                .px(12.0)
                .gap(16.0)
                .child(eyebrow("PROCESS", MUTED).grow(1.0))
                .child(eyebrow("PID", MUTED).w(64.0))
                .child(eyebrow("CPU", MUTED).w(76.0))
                .child(eyebrow("RAM", MUTED).w(95.0)),
        );
    let mut viewport = col()
        .key("process-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    if indices.is_empty() {
        viewport = viewport.child(
            col()
                .w_full()
                .py(38.0)
                .center()
                .gap(8.0)
                .child(label(
                    if snapshot.is_none() {
                        "Just a moment."
                    } else {
                        "No matching processes"
                    },
                    18.0,
                    400.0,
                    INK,
                ))
                .child(label(
                    if snapshot.is_none() {
                        "The first CPU reading takes two samples."
                    } else {
                        "Try another name or PID."
                    },
                    12.0,
                    400.0,
                    MUTED,
                )),
        );
    } else {
        let keys = indices.clone();
        viewport = viewport.child(
            col()
                .key("process-rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows::<State>(
                    indices.len(),
                    54.0,
                    move |s, i| {
                        let process = &s.processes.snapshot.as_ref().unwrap().processes[keys[i]];
                        format!(
                            "process-{}-{}",
                            process.identity.pid, process.identity.created
                        )
                        .into()
                    },
                    move |s, i| {
                        process_row(
                            s,
                            &s.processes.snapshot.as_ref().unwrap().processes[indices[i]],
                        )
                    },
                )
                .virtual_overscan(0.5, 0.25),
        );
    }
    process_footer(panel.child(viewport), s)
}

fn process_footer(mut panel: El, s: &State) -> El {
    let p = &s.processes;
    panel = panel.child(line());
    if let Some(process) = &p.pending_end {
        panel = panel.child(
            col()
                .key("end-confirmation")
                .gap(10.0)
                .w_full()
                .child(label(format!("End {}?", process.name), 16.0, 550.0, INK))
                .child(
                    label(
                        format!(
                            "PID {} · Unsaved work may be lost. This ends only this process.",
                            process.identity.pid
                        ),
                        12.0,
                        400.0,
                        ACCENT,
                    )
                    .wrap(),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(spacer())
                        .child(button("cancel-end", "Keep running", false, |s| {
                            s.processes.pending_end = None
                        }))
                        .child(button("confirm-end", "End task", true, |s| {
                            s.processes.confirm_end()
                        })),
                ),
        );
    } else if let Some(process) = p.selected() {
        let mut details = row()
            .key("process-details")
            .w_full()
            .gap(16.0)
            .center_y()
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(6.0)
                    .child(label(&process.name, 14.0, 550.0, INK).truncate())
                    .child(
                        label(
                            process.path.as_deref().unwrap_or("Location unavailable"),
                            11.0,
                            400.0,
                            MUTED,
                        )
                        .truncate(),
                    ),
            );
        if let Some(reason) = &process.end_blocked {
            details = details.child(label(reason, 11.0, 400.0, MUTED).w(220.0).wrap());
        } else if !p.ending {
            details = details.child(button("end-task", "End task…", false, |s| {
                s.processes.request_end()
            }));
        }
        panel = panel.child(details);
    } else {
        panel = panel.child(label(if p.ending { "Ending task…" } else if p.show_all { "Select a process to inspect it. RAM is its resident working set; shared pages may be counted in several processes." } else { "Live every 2 seconds. App cards group the same executable; RAM includes shared pages." }, 11.0, 400.0, MUTED).wrap());
    }
    if let Some(notice) = &p.notice {
        panel = panel.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(notice, 12.0, 400.0, ACCENT)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(button("dismiss-process-notice", "Dismiss", false, |s| {
                    s.processes.notice = None
                })),
        );
    }
    panel
}

fn process_row(s: &State, p: &Process) -> El {
    let identity = p.identity.clone();
    let selected = s.processes.selected.as_ref() == Some(&identity);
    row()
        .role("button")
        .label(format!("{} PID {}", p.name, identity.pid))
        .focusable(true)
        .w_full()
        .h(54.0)
        .px(12.0)
        .gap(16.0)
        .center_y()
        .radius(10.0)
        .fill(Color::WHITE.alpha(if selected { 0.105 } else { 0.0 }))
        .hover(Color::WHITE.alpha(0.08))
        .on_press(move |s: &mut State| {
            if s.processes.pending_end.is_none() && !s.processes.ending {
                s.processes.selected = Some(identity.clone());
            }
        })
        .child(
            label(&p.name, 13.0, if selected { 550.0 } else { 400.0 }, INK)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .child(label(p.identity.pid.to_string(), 11.0, 400.0, MUTED).w(64.0))
        .child(
            label(
                percent(p.cpu),
                12.0,
                450.0,
                if p.cpu.unwrap_or(0.0) >= 10.0 {
                    ACCENT
                } else {
                    MUTED
                },
            )
            .w(76.0),
        )
        .child(label(memory(p.memory), 12.0, 450.0, 0xCDBFF0).w(95.0))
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
