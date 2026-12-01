use super::*;
use crate::apps::{Filter, InstalledApp, Sort};
fn size(value: Option<u64>) -> String {
    value
        .map(|n| {
            if n >= 1024u64.pow(3) {
                format!("{:.1} GiB", n as f64 / 1024f64.powi(3))
            } else {
                format!("{:.1} MiB", n as f64 / 1024f64.powi(2))
            }
        })
        .unwrap_or_else(|| "Size not reported".into())
}
fn app_icon(s: &State, app: &InstalledApp, width: f32) -> El {
    let hue = app
        .id
        .bytes()
        .fold(0usize, |n, b| n.wrapping_mul(31).wrapping_add(b as usize))
        % 5;
    let palette = [0xAFD1FA, 0xCDBFF0, 0xA9DFCF, 0xFFD1B8, 0xEED398];
    let mut tile = el()
        .size(width + 16.0, width + 16.0)
        .center()
        .radius(14.0)
        .fill(c(palette[hue]).alpha(0.09));
    tile = tile.child(if let Some(pixels) = s.apps.icons.get(&app.id) {
        el().size(width, width).pixels_fit(pixels, SurfaceFit::Fit)
    } else {
        icon(
            if app.kind == crate::apps::Kind::Store {
                &icons::LAYERS
            } else {
                &icons::APP
            },
            width * 0.76,
        )
        .color(c(palette[hue]))
    });
    tile
}
pub fn view(s: &State) -> El {
    let a = &s.apps;
    let known = a
        .apps
        .iter()
        .filter_map(|a| a.size)
        .fold(0u64, u64::saturating_add);
    let missing = a.apps.iter().filter(|a| a.size.is_none()).count();
    let mut panel = sheet("apps-page")
        .w_full()
        .max_w(1100.0)
        .max_h(780.0)
        .padding(24.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .child(label("Make room for what matters.", 28.0, 400.0, INK))
                        .child(label("Your apps, without the noise.", 12.0, 400.0, MUTED)),
                )
                .child(icon_button(
                    "apps-refresh",
                    "Refresh installed apps",
                    &icons::REFRESH,
                    |s| {
                        if let Some(w) = s.waker.clone() {
                            s.apps.load(w);
                        }
                    },
                )),
        )
        .child(
            row()
                .w_full()
                .h(38.0)
                .gap(12.0)
                .center_y()
                .child(label(a.apps.len().to_string(), 28.0, 400.0, INK))
                .child(label("registered apps", 11.0, 400.0, MUTED))
                .child(spacer())
                .child(label(size(Some(known)), 21.0, 400.0, INK))
                .child(label(
                    format!("reported size\n{missing} sizes unavailable"),
                    10.0,
                    400.0,
                    MUTED,
                )),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    row()
                        .key("apps-search-shell")
                        .grow(1.0)
                        .min_w(0.0)
                        .h(38.0)
                        .px(12.0)
                        .gap(8.0)
                        .center_y()
                        .radius(10.0)
                        .fill(Color::WHITE.alpha(0.055))
                        .child(icon(&icons::SEARCH, 16.0).color(c(MUTED)))
                        .child(
                            text_input(&a.query, TextStyle::new(12.0, 400.0))
                                .single_line()
                                .key("apps-search")
                                .label("Search installed apps")
                                .placeholder("Find an app or publisher…", c(MUTED))
                                .color(c(INK))
                                .grow(1.0)
                                .min_w(0.0)
                                .on_edit(|s: &mut State| &mut s.apps.query),
                        ),
                )
                .child(button(
                    "apps-filter-all",
                    "All",
                    a.filter == Filter::All,
                    |s| {
                        s.apps.filter = Filter::All;
                        s.apps.selected = None;
                        s.apps.pending = None;
                    },
                ))
                .child(button(
                    "apps-filter-desktop",
                    "Desktop",
                    a.filter == Filter::Desktop,
                    |s| {
                        s.apps.filter = Filter::Desktop;
                        s.apps.selected = None;
                        s.apps.pending = None;
                    },
                ))
                .child(button(
                    "apps-filter-store",
                    "Windows",
                    a.filter == Filter::Store,
                    |s| {
                        s.apps.filter = Filter::Store;
                        s.apps.selected = None;
                        s.apps.pending = None;
                    },
                ))
                .child(button(
                    "apps-sort",
                    if a.sort == Sort::Name {
                        "Sort: Name"
                    } else {
                        "Sort: Size"
                    },
                    false,
                    |s| {
                        s.apps.sort = if s.apps.sort == Sort::Name {
                            Sort::Size
                        } else {
                            Sort::Name
                        }
                    },
                )),
        );
    if let Some(notice) = &a.notice {
        panel = panel.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(notice, 11.0, 400.0, ACCENT)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(button("apps-dismiss", "Dismiss", false, |s| {
                    s.apps.notice = None
                })),
        );
    }
    if a.loading || a.uninstalling.is_some() {
        let message = if let Some(id) = &a.uninstalling {
            format!(
                "Uninstalling {}… Finish any confirmation in the app's own uninstaller.",
                a.find(id).map(|a| a.name.as_str()).unwrap_or("app")
            )
        } else {
            "Reading Windows app registrations…".into()
        };
        panel = panel.child(label(message, 12.0, 400.0, MUTED).key("apps-busy").wrap());
    }
    let visible = a.visible();
    let keys = visible.clone();
    let mut viewport = col()
        .key("apps-grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    if visible.is_empty() {
        viewport = viewport.child(
            col()
                .w_full()
                .h(160.0)
                .center()
                .gap(10.0)
                .child(icon(&icons::APP, 38.0).color(c(MUTED).alpha(0.45)))
                .child(label(
                    if a.loading {
                        "Opening your app library…"
                    } else {
                        "No apps match this view."
                    },
                    13.0,
                    400.0,
                    MUTED,
                )),
        );
    } else {
        let count = visible.len();
        viewport = viewport.child(
            col()
                .key(format!(
                    "apps-cards-{:?}-{:?}-{}",
                    a.filter, a.sort, a.query.text
                ))
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows::<State>(
                    count.div_ceil(3),
                    130.0,
                    move |s, row| format!("apps-row-{}", s.apps.apps[keys[row * 3]].id).into(),
                    move |s, row_index| {
                        let mut strip = row().w_full().h(130.0).gap(12.0).center_y();
                        for col in 0..3 {
                            if let Some(&index) = visible.get(row_index * 3 + col) {
                                strip = strip.child(card(s, &s.apps.apps[index]));
                            } else {
                                strip = strip.child(el().w(0.0).grow(1.0));
                            }
                        }
                        strip
                    },
                )
                .virtual_overscan(0.5, 0.25),
        );
    }
    panel = panel.child(viewport);
    if let Some(app) = a.selected_app() {
        panel = panel.child(line()).child(details(s, app));
    }
    let detail = if a.warnings.is_empty() {
        "Windows registrations · portable apps may not be listed · sizes are publisher estimates"
            .to_owned()
    } else {
        a.warnings.join(" ")
    };
    panel.child(
        label(detail, 10.0, 400.0, MUTED)
            .key("apps-footnote")
            .truncate()
            .help(a.warnings.join(" ")),
    )
}
fn card(s: &State, app: &InstalledApp) -> El {
    let id = app.id.clone();
    let selected = s.apps.selected.as_deref() == Some(&app.id);
    col()
        .key(format!("apps-card-{id}"))
        .role("button")
        .label(format!("Inspect {}", app.name))
        .help(&app.name)
        .focusable(true)
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h(118.0)
        .padding(14.0)
        .gap(10.0)
        .radius(18.0)
        .continuous_corners()
        .fill(Color::WHITE.alpha(if selected { 0.11 } else { 0.045 }))
        .border(
            1.0,
            if selected {
                c(ACCENT).alpha(0.48)
            } else {
                Color::WHITE.alpha(0.10)
            },
        )
        .hover(Color::WHITE.alpha(0.10))
        .hover_motion(Spring::new(0.20, 0.0), Spring::new(0.30, 0.0))
        .press_scale(0.98)
        .on_press(move |s: &mut State| s.apps.select(id.clone()))
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(app_icon(s, app, 32.0))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(5.0)
                        .child(label(&app.name, 13.0, 500.0, INK).truncate())
                        .child(
                            label(
                                if app.publisher.is_empty() {
                                    "Publisher not reported"
                                } else {
                                    &app.publisher
                                },
                                10.0,
                                400.0,
                                MUTED,
                            )
                            .truncate(),
                        ),
                ),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .child(label(app.kind.label(), 10.0, 400.0, MUTED))
                .child(spacer())
                .child(label(size(app.size), 10.0, 400.0, MUTED)),
        )
}
fn details(s: &State, app: &InstalledApp) -> El {
    let a = &s.apps;
    let pending = a.pending.as_deref() == Some(&app.id);
    let mut panel = col().key("apps-details").w_full().gap(8.0).child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(app_icon(s, app, 30.0))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(5.0)
                    .child(label(&app.name, 17.0, 500.0, INK).truncate())
                    .child(
                        label(
                            format!(
                                "{} · {} · {}",
                                app.publisher,
                                if app.version.is_empty() {
                                    "Version not reported"
                                } else {
                                    &app.version
                                },
                                app.kind.label()
                            ),
                            11.0,
                            400.0,
                            MUTED,
                        )
                        .truncate(),
                    ),
            )
            .child(button("apps-close-details", "Close", false, |s| {
                s.apps.selected = None;
                s.apps.pending = None;
            })),
    );
    if pending {
        panel=panel.child(row().key("apps-uninstall-confirmation").w_full().center_y().gap(10.0)
            .child(label("Uninstall this app? Its uninstaller may remove local app data and ask for administrator access.",11.0,400.0,INK).grow(1.0).min_w(0.0).wrap())
            .child(button("apps-confirm-uninstall","Uninstall",true,|s|{if let Some(w)=s.waker.clone(){s.apps.confirm(w);}}))
            .child(button("apps-cancel-uninstall","Cancel",false,|s|s.apps.pending=None)));
    } else {
        let mut controls = row().w_full().center_y().gap(10.0);
        if let Some(reason) = &app.blocked {
            controls = controls.child(
                label(reason, 11.0, 400.0, MUTED)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            );
        } else {
            controls = controls.child(
                label(
                    format!(
                        "{} · {}",
                        size(app.size),
                        if app.installed.is_empty() {
                            "Install date not reported"
                        } else {
                            &app.installed
                        }
                    ),
                    11.0,
                    400.0,
                    MUTED,
                )
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
            );
        }
        if app.removable() {
            let id = app.id.clone();
            controls = controls.child(button("apps-uninstall", "Uninstall", false, move |s| {
                s.apps.ask_uninstall(id.clone())
            }));
        }
        if let Some(path) = &app.location {
            let path = path.clone();
            controls = controls.child(
                button("apps-location", "Folder", false, |_| {}).on_press_tx(
                    move |s: &mut State, tx| {
                        if let Err(e) = tx.open_path(&path) {
                            s.apps.notice = Some(e.to_string());
                        }
                    },
                ),
            );
        }
        panel = panel.child(controls);
    }
    panel
}
