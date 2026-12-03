use super::*;
use crate::workspaces::{Item, Kind};
const ART: [&str; 3] = [
    "    .----.\n .-'  /   '-.\n(    +--->   )\n '-._____.-'",
    "  /|  /|  /\n / | / | /\n --------->\n    .  .  .",
    "  +--------+\n /        /|\n+--------+ |\n|  _  _  |/\n+--------+",
];
fn mono(value: impl Into<String>, size: f32, tint: u32) -> El {
    label(value, size, 400.0, tint).font(TextStyle::new(size, 400.0).mono())
}
fn glyph(kind: Kind) -> &'static Icon {
    match kind {
        Kind::App => &icons::APP,
        Kind::Folder => &icons::FOLDER,
        Kind::File => &icons::CODE,
        Kind::Link => &icons::GLOBE,
        Kind::Note => &icons::NOTES,
    }
}
pub fn key(s: &mut State, event: &rune::KeyEvent, _: &mut rune::Tx) -> bool {
    match event.key {
        rune::Key::Escape if !s.workspaces.busy => {
            if s.workspaces.confirm_remove {
                s.workspaces.confirm_remove = false;
            } else if let Some(d) = s.workspaces.draft.as_mut() {
                if d.picking_note {
                    d.picking_note = false;
                } else {
                    s.workspaces.draft = None;
                }
            } else {
                s.workspaces.selected = None;
            }
            true
        }
        rune::Key::Command('s') if s.workspaces.draft.is_some() => {
            if let Some(w) = s.waker.clone() {
                s.workspaces.save_draft(w);
            }
            true
        }
        _ => false,
    }
}
fn run(s: &mut State, id: &str) {
    if let Some(w) = s.waker.clone() {
        s.workspaces.launch(id, w);
    }
}
fn pick(s: &mut State, kind: Kind) {
    if let Some(w) = s.waker.clone() {
        s.workspaces.pick(kind, w);
    }
}
fn resource(item: &Item, index: usize, editing: bool, busy: bool) -> El {
    let item = item.clone();
    let open = item.clone();
    let mut r = row()
        .key(format!("workspace-item-{index}"))
        .w_full()
        .h(64.0)
        .gap(12.0)
        .px(12.0)
        .center_y()
        .radius(12.0)
        .fill(Color::WHITE.alpha(0.035))
        .child(icon(glyph(item.kind), 23.0).color(c(ACCENT)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(label(&item.label, 13.0, 500.0, INK).max_lines(1))
                .child(
                    label(
                        if item.kind == Kind::Note {
                            "Nook note".into()
                        } else {
                            item.target.clone()
                        },
                        10.0,
                        400.0,
                        MUTED,
                    )
                    .max_lines(1),
                ),
        );
    if editing {
        r = r.child(
            action_button(
                &format!("workspace-remove-item-{index}"),
                "Remove",
                ButtonTone::Quiet,
                move |s| {
                    if let Some(d) = s.workspaces.draft.as_mut() {
                        if index < d.items.len() {
                            d.items.remove(index);
                        }
                    }
                },
            )
            .disabled(busy),
        );
    } else {
        r = r.child(
            button(
                &format!("workspace-open-item-{index}"),
                "Open",
                false,
                |_| {},
            )
            .on_press_tx(move |s: &mut State, tx| s.open_workspace_item(open.clone(), tx))
            .disabled(busy),
        );
    }
    r
}
pub(super) fn view(s: &State) -> El {
    let w = &s.workspaces;
    let mut page = sheet("workspaces-page")
        .w_full()
        .max_w(1100.0)
        .max_h(800.0)
        .padding(24.0)
        .gap(14.0);
    if let Some(notice) = &w.notice {
        page = page.child(
            label(notice, 11.0, 400.0, ACCENT)
                .w_full()
                .max_lines(3)
                .wrap(),
        );
    }
    if w.draft.is_some() {
        return editor(s, page);
    }
    if w.current().is_some() {
        return details(s, page);
    }
    page = page.child(
        row()
            .w_full()
            .center_y()
            .gap(12.0)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(6.0)
                    .child(label("Back in your element.", 30.0, 400.0, INK))
                    .child(label(
                        "Your apps. Your projects. One move.",
                        12.0,
                        400.0,
                        MUTED,
                    )),
            )
            .child(
                icon_button(
                    "workspaces-reload",
                    "Reload saved workspaces",
                    &icons::REFRESH,
                    |s| {
                        if let Some(w) = s.waker.clone() {
                            s.workspaces.loaded = false;
                            s.workspaces.initialize(w);
                        }
                    },
                )
                .disabled(w.busy),
            )
            .child(
                button("workspace-new", "＋", false, |s| {
                    s.workspaces.edit(true, 0)
                })
                .label("New workspace")
                .help("New workspace")
                .disabled(w.busy || !w.loaded),
            ),
    );
    if !w.loaded {
        return page.child(
            col()
                .key("workspaces-loading")
                .w_full()
                .h(250.0)
                .center()
                .gap(18.0)
                .child(mono("[ . . . ]", 22.0, ACCENT))
                .child(
                    label(
                        if w.busy {
                            "Opening your corner…"
                        } else {
                            "Your workspaces couldn't be loaded. Reload to try again."
                        },
                        14.0,
                        400.0,
                        MUTED,
                    )
                    .wrap(),
                ),
        );
    }
    let mut grid = col()
        .key("workspaces-grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .scroll(ScrollSpec::default());
    if w.library.workspaces.is_empty() {
        grid = grid.child(
            col()
                .key("workspaces-empty")
                .w_full()
                .h(130.0)
                .center()
                .gap(10.0)
                .child(mono("[ apps ] -- [ files ] -- [ thoughts ]", 14.0, ACCENT))
                .child(label("A place for every kind of day.", 22.0, 400.0, INK))
                .child(label(
                    "Start with a name. Add only what you need.",
                    12.0,
                    400.0,
                    MUTED,
                )),
        );
        let mut cards = row().w_full().gap(14.0);
        for (i, (title, subtitle)) in [
            ("Editing", "Footage, tools, and the next cut."),
            ("Coding", "Your project, ready to think."),
            ("Study", "Less setting up. More getting into it."),
        ]
        .into_iter()
        .enumerate()
        {
            cards = cards.child(
                col()
                    .key(format!("workspace-starter-{i}"))
                    .role("button")
                    .label(format!("Create {title} workspace"))
                    .focusable(true)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(226.0)
                    .padding(20.0)
                    .gap(10.0)
                    .radius(22.0)
                    .fill(Color::WHITE.alpha(0.035))
                    .border(1.0, Color::WHITE.alpha(0.08))
                    .hover(Color::WHITE.alpha(0.075))
                    .hover_motion(Spring::new(0.18, 0.0), Spring::new(0.24, 0.0))
                    .press_scale(0.985)
                    .on_press(move |s: &mut State| {
                        s.workspaces.edit(true, i as u8);
                        if let Some(d) = s.workspaces.draft.as_mut() {
                            d.name = rune::TextEdit::new(title);
                        }
                    })
                    .child(mono(ART[i], 16.0, ACCENT).h(100.0))
                    .child(label(title, 20.0, 450.0, INK))
                    .child(label(subtitle, 11.0, 400.0, MUTED).wrap()),
            );
        }
        grid = grid.child(cards);
    } else {
        grid = grid.child(
            col()
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_overscan(0.5, 0.25)
                .virtual_rows::<State>(
                    w.library.workspaces.len().div_ceil(3),
                    224.0,
                    |_, index| format!("workspace-row-{index}").into(),
                    |s, index| {
                        let mut r = row().w_full().h(224.0).gap(14.0).pb(14.0);
                        for w in s
                            .workspaces
                            .library
                            .workspaces
                            .iter()
                            .skip(index * 3)
                            .take(3)
                        {
                            let id = w.id.clone();
                            let select = id.clone();
                            r = r.child(
                                col()
                                    .key(format!("workspace-card-{}", w.id))
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .h_full()
                                    .padding(18.0)
                                    .gap(10.0)
                                    .radius(22.0)
                                    .fill(Color::WHITE.alpha(0.035))
                                    .border(1.0, Color::WHITE.alpha(0.08))
                                    .hover(Color::WHITE.alpha(0.065))
                                    .child(mono(ART[w.art as usize], 14.0, ACCENT).h(82.0))
                                    .child(label(&w.name, 19.0, 450.0, INK).max_lines(1))
                                    .child(
                                        row()
                                            .w_full()
                                            .gap(8.0)
                                            .center_y()
                                            .child(
                                                label(
                                                    format!("{} items", w.items.len()),
                                                    10.0,
                                                    400.0,
                                                    MUTED,
                                                )
                                                .grow(1.0),
                                            )
                                            .child(
                                                icon_button(
                                                    &format!("workspace-details-{}", w.id),
                                                    "Workspace details",
                                                    &icons::NEXT,
                                                    move |s| {
                                                        s.workspaces.selected =
                                                            Some(select.clone());
                                                        s.workspaces.confirm_remove = false;
                                                        s.workspaces.notice = None;
                                                    },
                                                )
                                                .disabled(s.workspaces.busy),
                                            )
                                            .child(
                                                button(
                                                    &format!("workspace-run-{}", w.id),
                                                    "Open",
                                                    true,
                                                    move |s| run(s, &id),
                                                )
                                                .disabled(s.workspaces.busy),
                                            ),
                                    ),
                            );
                        }
                        for _ in 0..(3 - s
                            .workspaces
                            .library
                            .workspaces
                            .len()
                            .saturating_sub(index * 3)
                            .min(3))
                        {
                            r = r.child(el().grow(1.0).min_w(0.0));
                        }
                        r
                    },
                ),
        );
    }
    page.child(grid).child(label(
        "Saved locally · Opens only when you ask · No background watcher",
        10.0,
        400.0,
        MUTED,
    ))
}
fn details(s: &State, mut page: El) -> El {
    let w = s.workspaces.current().unwrap();
    let id = w.id.clone();
    let busy = s.workspaces.busy;
    page = page.child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                icon_button("workspace-back", "All workspaces", &icons::BACK, |s| {
                    s.workspaces.selected = None;
                    s.workspaces.confirm_remove = false;
                })
                .disabled(busy),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(5.0)
                    .child(label(&w.name, 28.0, 400.0, INK).max_lines(1))
                    .child(label(
                        "Everything you chose, within reach.",
                        11.0,
                        400.0,
                        MUTED,
                    )),
            )
            .child(
                button("workspace-edit", "Edit", false, |s| {
                    s.workspaces.edit(false, 0)
                })
                .disabled(busy),
            )
            .child(
                button(
                    "workspace-run",
                    if busy { "Opening…" } else { "Open workspace" },
                    true,
                    move |s| run(s, &id),
                )
                .disabled(busy),
            ),
    );
    // The normal title describes an explicit launch, never an automatic restore.
    let mut items = col()
        .key("workspace-resources")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(8.0)
        .scroll(ScrollSpec::default());
    items = items.child(mono(ART[w.art as usize], 20.0, ACCENT).h(132.0));
    for (i, item) in w.items.iter().enumerate() {
        items = items.child(resource(item, i, false, busy));
    }
    if w.items.is_empty() {
        items = items.child(
            label(
                "Add your apps, a project folder, or a note to get started.",
                13.0,
                400.0,
                MUTED,
            )
            .wrap(),
        );
    }
    page = page.child(items);
    if s.workspaces.confirm_remove {
        page.child(
            row()
                .key("workspace-remove-confirmation")
                .w_full()
                .gap(10.0)
                .center_y()
                .child(
                    label(
                        "Remove this setup? Your apps, files, and notes are kept.",
                        11.0,
                        400.0,
                        MUTED,
                    )
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
                )
                .child(
                    button("workspace-remove-cancel", "Keep", false, |s| {
                        s.workspaces.confirm_remove = false
                    })
                    .disabled(busy),
                )
                .child(
                    button("workspace-remove-confirm", "Remove setup", false, |s| {
                        if let Some(w) = s.waker.clone() {
                            s.workspaces.remove(w);
                        }
                    })
                    .disabled(busy),
                ),
        )
    } else {
        page.child(
            action_button(
                "workspace-remove",
                "Remove workspace",
                ButtonTone::Quiet,
                |s| s.workspaces.confirm_remove = true,
            )
            .disabled(busy),
        )
    }
}
fn editor(s: &State, mut page: El) -> El {
    let d = s.workspaces.draft.as_ref().unwrap();
    let busy = s.workspaces.busy;
    page = page.child(
        row()
            .w_full()
            .gap(12.0)
            .center_y()
            .child(
                label("Make room for your work.", 26.0, 400.0, INK)
                    .grow(1.0)
                    .min_w(0.0),
            )
            .child(
                button("workspace-cancel", "Cancel", false, |s| {
                    s.workspaces.draft = None;
                    s.workspaces.notice = None;
                })
                .disabled(busy),
            )
            .child(
                button(
                    "workspace-save",
                    if busy { "Working…" } else { "Save workspace" },
                    true,
                    |s| {
                        if let Some(w) = s.waker.clone() {
                            s.workspaces.save_draft(w);
                        }
                    },
                )
                .disabled(busy || d.name.text.trim().is_empty()),
            ),
    );
    let mut body = col()
        .key("workspace-editor")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .scroll(ScrollSpec::default());
    body = body.child(
        row()
            .w_full()
            .h(48.0)
            .px(14.0)
            .center_y()
            .radius(12.0)
            .fill(Color::WHITE.alpha(0.05))
            .child(
                text_input(&d.name, TextStyle::new(18.0, 400.0))
                    .single_line()
                    .key("workspace-name")
                    .label("Workspace name")
                    .placeholder("Name your workspace", c(MUTED))
                    .color(c(INK))
                    .w_full()
                    .on_edit(|s: &mut State| &mut s.workspaces.draft.as_mut().unwrap().name)
                    .disabled(busy),
            ),
    );
    let mut styles = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(eyebrow("SIGNATURE", MUTED));
    for (art, title) in ["Orbit", "Signal", "Stack"].into_iter().enumerate() {
        styles = styles.child(
            button(
                &format!("workspace-art-{art}"),
                title,
                d.art == art as u8,
                move |s| {
                    if let Some(d) = s.workspaces.draft.as_mut() {
                        d.art = art as u8;
                    }
                },
            )
            .disabled(busy),
        );
    }
    body = body.child(styles);
    let mut add = row().w_full().gap(8.0).center_y();
    for kind in [Kind::App, Kind::Folder, Kind::File] {
        add = add.child(
            button(
                &format!("workspace-add-{}", kind.title().to_lowercase()),
                &format!("+ {}", kind.title()),
                false,
                move |s| pick(s, kind),
            )
            .disabled(busy),
        );
    }
    add = add.child(
        button("workspace-add-note", "+ Note", false, |s| {
            if let Some(d) = s.workspaces.draft.as_mut() {
                d.picking_note = !d.picking_note;
            }
            if let Some(w) = s.waker.clone() {
                s.notes.initialize(w);
            }
        })
        .disabled(busy),
    );
    if let Some(listing) = &s.files.listing {
        let path = listing.path.clone();
        add = add.child(
            button(
                "workspace-use-folder",
                "Use Files folder",
                false,
                move |s| s.workspaces.add_path(Kind::Folder, path.clone()),
            )
            .disabled(busy),
        );
    }
    body = body.child(add);
    body = body.child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .h(38.0)
                    .px(12.0)
                    .center_y()
                    .radius(11.0)
                    .fill(Color::WHITE.alpha(0.04))
                    .child(
                        text_input(&d.link, TextStyle::new(12.0, 400.0))
                            .key("workspace-link")
                            .label("Web link")
                            .single_line()
                            .placeholder("https://…", c(MUTED))
                            .color(c(INK))
                            .w_full()
                            .on_edit(|s: &mut State| &mut s.workspaces.draft.as_mut().unwrap().link)
                            .disabled(busy),
                    ),
            )
            .child(
                button("workspace-add-link", "+ Link", false, |s| {
                    let target = s
                        .workspaces
                        .draft
                        .as_ref()
                        .map(|d| d.link.text.trim().to_string())
                        .unwrap_or_default();
                    s.workspaces.add(Item {
                        kind: Kind::Link,
                        label: target.chars().take(100).collect(),
                        target,
                    });
                    if s.workspaces.notice.is_none() {
                        if let Some(d) = s.workspaces.draft.as_mut() {
                            d.link = rune::TextEdit::new("");
                        }
                    }
                })
                .disabled(busy || d.link.text.trim().is_empty()),
            ),
    );
    if d.picking_note {
        body = body.child(eyebrow("CHOOSE YOUR FOCUS NOTE", ACCENT));
        if !s.notes.loaded {
            body = body.child(label(
                if s.notes.loading {
                    "Loading Notes…"
                } else {
                    "Open Notes to check its availability."
                },
                12.0,
                400.0,
                MUTED,
            ));
        } else {
            body = body.child(
                row()
                    .w_full()
                    .h(38.0)
                    .px(12.0)
                    .center_y()
                    .radius(11.0)
                    .fill(Color::WHITE.alpha(0.04))
                    .child(
                        text_input(
                            &s.workspaces.draft.as_ref().unwrap().note_query,
                            TextStyle::new(12.0, 400.0),
                        )
                        .single_line()
                        .key("workspace-note-search")
                        .label("Search notes to attach")
                        .placeholder("Find a note…", c(MUTED))
                        .color(c(INK))
                        .w_full()
                        .on_edit(|s: &mut State| {
                            &mut s.workspaces.draft.as_mut().unwrap().note_query
                        }),
                    ),
            );
            let query = d.note_query.text.to_lowercase();
            for n in s
                .notes
                .notes
                .iter()
                .filter(|n| !n.trashed && n.title().to_lowercase().contains(&query))
                .take(30)
            {
                let id = n.id.clone();
                let title = n.title();
                let name = title.clone();
                body = body.child(button(
                    &format!("workspace-note-{}", n.id),
                    &title,
                    false,
                    move |s| {
                        s.workspaces.add(Item {
                            kind: Kind::Note,
                            target: id.clone(),
                            label: name.clone(),
                        })
                    },
                ));
            }
            if !s.notes.notes.iter().any(|n| !n.trashed) {
                body = body.child(label(
                    "Create a note in Notes, then attach it here.",
                    12.0,
                    400.0,
                    MUTED,
                ));
            }
        }
    } else {
        body=body.child(label(format!("{} / 16 items · One project folder and one focus note; choosing another replaces it.",d.items.len()),10.0,400.0,MUTED).w_full().wrap());
        for (i, item) in d.items.iter().enumerate() {
            body = body.child(resource(item, i, true, busy));
        }
        if d.items.is_empty() {
            body = body.child(
                col()
                    .w_full()
                    .h(145.0)
                    .center()
                    .gap(12.0)
                    .child(mono(ART[d.art as usize], 17.0, ACCENT))
                    .child(label(
                        "Just the things that get you going.",
                        12.0,
                        400.0,
                        MUTED,
                    )),
            );
        }
    }
    page.child(body)
}
