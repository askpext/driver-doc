use super::*;
use crate::clipboard::{self, Command, Content, Entry, Filter};
pub fn view(s: &State) -> El {
    let a = &s.clipboard;
    let mut panel = sheet("clipboard-page")
        .w_full()
        .max_w(1100.0)
        .max_h(780.0)
        .padding(24.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(
                    col()
                        .grow(1.0)
                        .gap(5.0)
                        .child(label("Copied. Kept close.", 30.0, 400.0, INK))
                        .child(label(
                            "Your clipboard, with a little memory.",
                            12.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(button(
                    "clipboard-capture",
                    if a.capturing {
                        "Pause"
                    } else {
                        "Start history"
                    },
                    !a.capturing,
                    |s| {
                        let on = !s.clipboard.capturing;
                        s.clipboard.send(Command::Capture(on));
                    },
                )),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(el().size(6.0, 6.0).radius(3.0).fill(c(if a.capturing {
                    GREEN
                } else {
                    MUTED
                })))
                .child(label(
                    if a.capturing {
                        "Listening while this app is open"
                    } else {
                        "Capture paused · new copies aren’t saved here"
                    },
                    11.0,
                    400.0,
                    MUTED,
                ))
                .child(spacer())
                .child(label(
                    format!(
                        "{} items · {:.1} MiB",
                        a.entries.len(),
                        a.entries.iter().map(|e| e.content.bytes()).sum::<usize>() as f64
                            / 1048576.0
                    ),
                    10.0,
                    400.0,
                    MUTED,
                )),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    row()
                        .key("clipboard-search-shell")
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
                                .key("clipboard-search")
                                .label("Search clipboard history")
                                .placeholder("Find something you copied…", c(MUTED))
                                .color(c(INK))
                                .grow(1.0)
                                .min_w(0.0)
                                .on_edit(|s: &mut State| &mut s.clipboard.query),
                        ),
                )
                .child(filter(s, Filter::All, "all", "All"))
                .child(filter(s, Filter::Pinned, "pinned", "Pinned"))
                .child(filter(s, Filter::Text, "text", "Text"))
                .child(filter(s, Filter::Images, "images", "Images")),
        );
    if let Some(notice) = &a.notice {
        panel = panel.child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    label(notice, 11.0, 400.0, ACCENT)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(icon_button(
                    "clipboard-dismiss",
                    "Dismiss",
                    &icons::CHECK,
                    |s| s.clipboard.notice = None,
                )),
        );
    }
    let visible = a.visible();
    let keys = visible.clone();
    let mut grid = col()
        .key("clipboard-grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    if visible.is_empty() {
        grid = grid.child(
            col()
                .key("clipboard-empty")
                .w_full()
                .h(240.0)
                .center()
                .gap(14.0)
                .child(icon(&icons::COPY, 48.0).color(c(MUTED).alpha(0.55)))
                .child(label(
                    if !a.query.text.is_empty() {
                        "Nothing matches that search."
                    } else if a.filter == Filter::Pinned {
                        "Keep the things you copy often."
                    } else if a.capturing {
                        "Copy something. It’ll appear here."
                    } else {
                        "A home for your next copy."
                    },
                    18.0,
                    400.0,
                    INK,
                ))
                .child(label(
                    "Text, links and images · recent items expire after 24 hours",
                    11.0,
                    400.0,
                    MUTED,
                )),
        );
    } else {
        grid = grid.child(
            col()
                .key(format!("clipboard-cards-{:?}-{}", a.filter, a.query.text))
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows::<State>(
                    visible.len().div_ceil(3),
                    168.0,
                    move |s, index| {
                        format!("clipboard-row-{}", s.clipboard.entries[keys[index * 3]].id).into()
                    },
                    move |s, index| {
                        let mut strip = row().w_full().h(168.0).gap(12.0).center_y();
                        for column in 0..3 {
                            strip =
                                strip.child(if let Some(&i) = visible.get(index * 3 + column) {
                                    card(s, &s.clipboard.entries[i])
                                } else {
                                    el().w(0.0).grow(1.0)
                                });
                        }
                        strip
                    },
                )
                .virtual_overscan(0.5, 0.25),
        );
    }
    panel = panel.child(grid);
    if let Some(entry) = a.entries.iter().find(|e| Some(e.id) == a.selected) {
        let id = entry.id;
        let mut detail = col()
            .key("clipboard-detail")
            .w_full()
            .h(150.0)
            .gap(8.0)
            .padding(12.0)
            .radius(14.0)
            .fill(Color::WHITE.alpha(0.055));
        detail = detail.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(
                        match &entry.content {
                            Content::Text(t) => format!(
                                "{} · {} characters",
                                entry.content.kind(),
                                t.chars().count()
                            ),
                            Content::Image { .. } => {
                                format!("Image · {}", entry.content.preview(0))
                            }
                        },
                        11.0,
                        500.0,
                        MUTED,
                    )
                    .grow(1.0),
                )
                .child(button(
                    "clipboard-detail-copy",
                    if matches!(entry.content, Content::Text(_)) {
                        "Copy plain text"
                    } else {
                        "Copy image"
                    },
                    true,
                    move |s| s.clipboard.send(Command::Copy(id)),
                ))
                .child(button("clipboard-remove", "Remove", false, move |s| {
                    s.clipboard.send(Command::Remove(id))
                }))
                .child(icon_button(
                    "clipboard-detail-close",
                    "Close preview",
                    &icons::BACK,
                    |s| s.clipboard.selected = None,
                )),
        );
        detail = detail.child(
            col()
                .key("clipboard-full-preview")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(match &entry.content {
                    Content::Text(t) => label(t, 12.0, 400.0, INK).w_full().wrap(),
                    Content::Image { .. } => a
                        .thumbnails
                        .get(&id)
                        .map_or_else(el, |p| el().w_full().h(80.0).pixels_fit(p, SurfaceFit::Fit)),
                }),
        );
        panel = panel.child(detail);
    }
    if a.confirm_clear {
        panel = panel.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    label("Clear recent history? Pinned items stay.", 12.0, 400.0, INK).grow(1.0),
                )
                .child(button(
                    "clipboard-clear-confirm",
                    "Clear recent",
                    true,
                    |s| {
                        s.clipboard.send(Command::Clear);
                        s.clipboard.confirm_clear = false;
                    },
                ))
                .child(button("clipboard-clear-cancel", "Cancel", false, |s| {
                    s.clipboard.confirm_clear = false
                })),
        );
    } else {
        panel = panel.child(
            row()
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    label(
                        "Local only · pins encrypted for your Windows account · 100 items / 32 MiB",
                        10.0,
                        400.0,
                        MUTED,
                    )
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
                )
                .child(button("clipboard-clear", "Clear recent", false, |s| {
                    s.clipboard.confirm_clear = true
                })),
        );
    }
    panel
}
fn filter(s: &State, value: Filter, key: &str, title: &str) -> El {
    button(
        &format!("clipboard-filter-{key}"),
        title,
        s.clipboard.filter == value,
        move |s| {
            s.clipboard.filter = value;
            s.clipboard.selected = None;
        },
    )
}
fn card(s: &State, e: &Entry) -> El {
    let id = e.id;
    let active = s.clipboard.selected == Some(id);
    let age = clipboard::now().saturating_sub(e.captured);
    let age = if e.pinned {
        "Pinned".into()
    } else if age < 60 {
        "Just copied".into()
    } else if age < 3600 {
        format!("{}m ago", age / 60)
    } else {
        format!("{}h ago", age / 3600)
    };
    col()
        .key(format!("clipboard-card-{id}"))
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h(156.0)
        .padding(12.0)
        .gap(7.0)
        .radius(17.0)
        .continuous_corners()
        .fill(Color::WHITE.alpha(if active { 0.12 } else { 0.055 }))
        .border(1.0, Color::WHITE.alpha(if active { 0.24 } else { 0.10 }))
        .hover(Color::WHITE.alpha(0.10))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(eyebrow(
                    e.content.kind(),
                    if e.pinned { ACCENT } else { MUTED },
                ))
                .child(spacer())
                .child(
                    icon_button(
                        &format!("clipboard-pin-{id}"),
                        if e.pinned { "Unpin item" } else { "Pin item" },
                        &icons::PIN,
                        move |s| s.clipboard.send(Command::Pin(id)),
                    )
                    .size(26.0, 26.0),
                ),
        )
        .child(
            el().key(format!("clipboard-preview-{id}"))
                .role("button")
                .label("Preview clipboard item")
                .focusable(true)
                .w_full()
                .h(54.0)
                .min_w(0.0)
                .clip_rounded(4.0)
                .on_press(move |s: &mut State| s.clipboard.selected = Some(id))
                .child(match &e.content {
                    Content::Text(_) => label(e.content.preview(240), 12.0, 400.0, INK)
                        .w_full()
                        .wrap(),
                    Content::Image { .. } => s.clipboard.thumbnails.get(&id).map_or_else(
                        || label(e.content.preview(100), 12.0, 400.0, INK),
                        |p| el().w_full().h(54.0).pixels_fit(p, SurfaceFit::Fit),
                    ),
                }),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .child(label(age, 10.0, 400.0, MUTED))
                .child(spacer())
                .child(
                    icon_button(
                        &format!("clipboard-copy-{id}"),
                        "Copy item",
                        &icons::COPY,
                        move |s| s.clipboard.send(Command::Copy(id)),
                    )
                    .size(28.0, 28.0),
                ),
        )
}
