use super::*;
use crate::notes::{self, Block, Filter, Mode};
fn mono(value: impl Into<String>, size: f32, tint: u32) -> El {
    label(value, size, 400.0, tint).font(TextStyle::new(size, 400.0).mono())
}
fn age(at: u64) -> String {
    let seconds = notes::now().saturating_sub(at);
    if seconds < 60 {
        "just now".into()
    } else if seconds < 3600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86400 {
        format!("{}h ago", seconds / 3600)
    } else {
        format!("{}d ago", seconds / 86400)
    }
}
pub fn key(s: &mut State, event: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    match event.key {
        rune::Key::Command('n') => {
            s.notes.create("blank");
            tx.focus("notes-editor", true);
            true
        }
        rune::Key::Command('s') => {
            s.notes.save();
            true
        }
        rune::Key::Command('f') => {
            s.notes.library();
            tx.focus("notes-search", true);
            true
        }
        rune::Key::Escape => {
            if s.notes.confirm_trash {
                s.notes.confirm_trash = false;
            } else if s.notes.tools {
                s.notes.tools = false;
            } else if s.notes.focus {
                s.notes.focus = false;
            } else if s.notes.mode != Mode::Write {
                s.notes.mode = Mode::Write;
            } else {
                s.notes.library();
            }
            true
        }
        _ => false,
    }
}
pub(super) fn view(s: &State) -> El {
    let n = &s.notes;
    let mut page = sheet("notes-page")
        .w_full()
        .max_w(1100.0)
        .max_h(800.0)
        .padding(24.0)
        .gap(14.0);
    if let Some(notice) = &n.notice {
        page = page.child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    label(notice, 11.0, 400.0, ACCENT)
                        .grow(1.0)
                        .min_w(0.0)
                        .max_lines(3)
                        .wrap(),
                )
                .child(icon_button(
                    "notes-notice-dismiss",
                    "Dismiss",
                    &icons::CHECK,
                    |s| s.notes.notice = None,
                )),
        );
    }
    if n.current().is_some() {
        page.child(document(s))
    } else {
        page.child(library(s))
    }
}
fn library(s: &State) -> El {
    let n = &s.notes;
    let rows = n.visible();
    let mut panel = col()
        .key("notes-library")
        .w_full()
        .h_full()
        .gap(14.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(5.0)
                        .child(label("A place for your next thought.", 28.0, 400.0, INK))
                        .child(label(
                            format!(
                                "{} notes · local Markdown · yours to keep",
                                n.notes.iter().filter(|n| !n.trashed).count()
                            ),
                            11.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(
                    button("notes-new", "New note", true, |s| s.notes.create("blank"))
                        .disabled(!n.loaded),
                ),
        )
        .child(
            row()
                .w_full()
                .h(40.0)
                .gap(8.0)
                .center_y()
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .h_full()
                        .px(12.0)
                        .center_y()
                        .gap(8.0)
                        .radius(12.0)
                        .fill(Color::WHITE.alpha(0.06))
                        .child(icon(&icons::SEARCH, 16.0).color(c(MUTED)))
                        .child(
                            text_input(&n.query, TextStyle::new(12.0, 400.0))
                                .single_line()
                                .key("notes-search")
                                .label("Search notes and their contents")
                                .placeholder("Search every thought…   Ctrl+F", c(MUTED))
                                .color(c(INK))
                                .grow(1.0)
                                .min_w(0.0)
                                .on_edit(|s: &mut State| &mut s.notes.query),
                        ),
                )
                .child(
                    button("notes-daily", "Daily note", false, |s| {
                        s.notes.create("daily")
                    })
                    .disabled(!n.loaded),
                )
                .child(
                    button("notes-project", "Project", false, |s| {
                        s.notes.create("project")
                    })
                    .disabled(!n.loaded),
                ),
        );
    let mut filters = row().w_full().gap(6.0).center_y();
    for (filter, title, key) in [
        (Filter::All, "All", "all"),
        (Filter::Pinned, "Pinned", "pinned"),
        (Filter::Tasks, "To do", "tasks"),
        (Filter::Trash, "Trash", "trash"),
    ] {
        filters = filters.child(button(
            &format!("notes-filter-{key}"),
            title,
            n.filter == filter,
            move |s| s.notes.filter = filter,
        ));
    }
    if let Some(tag) = &n.active_tag {
        filters = filters.child(button(
            "notes-tag-clear",
            &format!("#{tag} ×"),
            true,
            |s| s.notes.active_tag = None,
        ));
    }
    panel = panel.child(filters);
    if n.active_tag.is_none() && !n.focus {
        let mut row = row().w_full().gap(6.0).center_y();
        for (index, tag) in n.all_tags().into_iter().take(5).enumerate() {
            let value = tag.clone();
            row = row.child(button(
                &format!("notes-tag-{index}"),
                &format!("#{tag}"),
                false,
                move |s| s.notes.active_tag = Some(value.clone()),
            ));
        }
        panel = panel.child(row);
    }
    let mut grid = col()
        .key("notes-grid")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    if rows.is_empty() {
        grid = grid.child(
            col()
                .key("notes-empty")
                .w_full()
                .h(250.0)
                .center()
                .gap(14.0)
                .child(mono(
                    "     .      .\n  +--[ ]--[ ]\n  |   |\n [ ]--+   .",
                    16.0,
                    0xCDBFF0,
                ))
                .child(label(
                    if n.loading {
                        "Opening your notes…"
                    } else if !n.notes.is_empty() {
                        "A little quiet here."
                    } else {
                        "Small thoughts. Bigger connections."
                    },
                    21.0,
                    400.0,
                    INK,
                ))
                .child(
                    label(
                        "Write freely. Link with [[note title]]. Organize with #tags.",
                        12.0,
                        400.0,
                        MUTED,
                    )
                    .wrap(),
                ),
        );
    } else {
        let keys = rows.clone();
        grid = grid.child(
            col()
                .key("notes-rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows::<State>(
                    rows.len().div_ceil(2),
                    166.0,
                    move |s, r| format!("notes-row-{}", s.notes.notes[keys[r * 2]].id).into(),
                    move |s, r| {
                        let mut strip = row().w_full().h(166.0).center_y().gap(12.0);
                        for column in 0..2 {
                            strip = strip.child(if let Some(index) = rows.get(r * 2 + column) {
                                note_card(s, *index)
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
    panel.child(grid).child(label(
        "Ctrl+N new · Ctrl+F search · portable Markdown · no account, no cloud",
        10.0,
        400.0,
        MUTED,
    ))
}
fn note_card(s: &State, index: usize) -> El {
    let n = &s.notes.notes[index];
    let id = n.id.clone();
    let (open, done) = s.notes.task_counts(n);
    col()
        .key(format!("note-card-{}", n.id))
        .role("button")
        .label(n.title())
        .focusable(true)
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h(154.0)
        .padding(16.0)
        .gap(10.0)
        .radius(18.0)
        .continuous_corners()
        .fill(Color::WHITE.alpha(0.05))
        .border(1.0, Color::WHITE.alpha(0.10))
        .hover(Color::WHITE.alpha(0.10))
        .press_scale(0.99)
        .on_press(move |s: &mut State| s.notes.open(&id))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    icon(if n.pinned { &icons::PIN } else { &icons::NOTES }, 17.0)
                        .color(c(0xCDBFF0)),
                )
                .child(
                    label(n.title(), 17.0, 500.0, INK)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        )
        .child(
            label(n.snippet(), 11.0, 400.0, MUTED)
                .w_full()
                .h(32.0)
                .wrap()
                .max_lines(2),
        )
        .child(spacer())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(mono(age(n.updated), 9.0, MUTED).grow(1.0))
                .child(mono(
                    if open + done > 0 {
                        format!("[{done}/{}] tasks", open + done)
                    } else {
                        format!("{} words", n.text.split_whitespace().count())
                    },
                    9.0,
                    0xB3DBC2,
                ))
                .child(mono(
                    if s.notes.failed.contains(&n.id) {
                        "save failed"
                    } else if s.notes.dirty.contains(&n.id) {
                        "saving…"
                    } else {
                        ""
                    },
                    9.0,
                    ACCENT,
                )),
        )
}
fn document(s: &State) -> El {
    let n = &s.notes;
    let note = n.current().unwrap();
    let mut doc = col()
        .key("notes-document")
        .w_full()
        .h_full()
        .gap(12.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(icon_button("notes-back", "Back", &icons::BACK, |s| {
                    s.notes.go_back()
                }))
                .child(
                    label(
                        if n.focus {
                            "Just you and the page."
                        } else {
                            "NOTES"
                        },
                        12.0,
                        500.0,
                        MUTED,
                    )
                    .grow(1.0),
                )
                .child(button(
                    "notes-focus",
                    if n.focus { "Exit focus" } else { "Focus" },
                    n.focus,
                    |s| s.notes.focus = !s.notes.focus,
                ))
                .child(icon_button(
                    "notes-tools",
                    "Note actions",
                    &icons::CONTROL,
                    |s| s.notes.tools = !s.notes.tools,
                )),
        );
    if !n.focus {
        let mut tabs = row().w_full().gap(6.0).center_y();
        for (mode, title, key) in [
            (Mode::Write, "Write", "write"),
            (Mode::Read, "Read", "read"),
            (Mode::Links, "Connections", "links"),
            (Mode::History, "History", "history"),
        ] {
            tabs = tabs.child(button(
                &format!("notes-mode-{key}"),
                title,
                n.mode == mode,
                move |s| {
                    if mode == Mode::History {
                        s.notes.history();
                    } else {
                        s.notes.mode = mode;
                    }
                },
            ));
        }
        doc = doc.child(tabs.child(spacer()).child(icon_button(
            "notes-pin",
            if note.pinned {
                "Unpin note"
            } else {
                "Pin note"
            },
            &icons::PIN,
            |s| s.notes.pin(),
        )));
    }
    if n.tools {
        doc = doc.child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    button("notes-copy", "Copy Markdown", false, |_| {})
                        .on_press_tx(|s: &mut State, tx| tx.copy(s.notes.editor.text.clone())),
                )
                .child(
                    button("notes-copy-link", "Copy note link", false, |_| {}).on_press_tx(
                        |s: &mut State, tx| {
                            if let Some(n) = s.notes.current() {
                                tx.copy(format!("[[{}|{}]]", n.id, n.title()));
                            }
                        },
                    ),
                )
                .child(button("notes-vault", "Show vault", false, |s| {
                    if let (Some(root), Some(waker)) = (s.notes.root.clone(), s.waker.clone()) {
                        s.switch_section(Section::Files);
                        s.files.navigate(root, waker);
                    }
                }))
                .child(button("notes-pocket", "Share to phone", false, |s| {
                    if s.pocket.running() {
                        if let Some(n) = s.notes.current() {
                            s.pocket.share_note(n, !s.notes.dirty.contains(&n.id));
                        }
                        s.switch_section(Section::Pocket);
                    } else {
                        s.switch_section(Section::Pocket);
                        s.pocket.notice = Some("Enable Pocket, then choose Share a note.".into());
                    }
                }))
                .child(button(
                    "notes-trash",
                    if note.trashed {
                        "Restore note"
                    } else {
                        "Move to Trash"
                    },
                    false,
                    |s| {
                        if s.notes.current().is_some_and(|n| n.trashed) {
                            s.notes.trash();
                        } else {
                            s.notes.confirm_trash = true;
                        }
                    },
                )),
        );
    }
    if n.confirm_trash {
        doc = doc.child(
            row()
                .key("notes-trash-confirmation")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(
                        "Move this note to Trash? You can restore it later.",
                        11.0,
                        400.0,
                        ACCENT,
                    )
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
                )
                .child(button("notes-trash-confirm", "Move to Trash", true, |s| {
                    s.notes.trash()
                }))
                .child(button("notes-trash-cancel", "Keep note", false, |s| {
                    s.notes.confirm_trash = false
                })),
        );
    }
    if note.trashed {
        doc = doc.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(
                        "This note is in Trash. Its text is read-only.",
                        11.0,
                        400.0,
                        ACCENT,
                    )
                    .grow(1.0),
                )
                .child(button("notes-restore", "Restore", true, |s| {
                    s.notes.trash()
                })),
        );
    }
    let body = match n.mode {
        Mode::Write => col()
            .key("notes-write-scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(
                text_input(
                    &n.editor,
                    TextStyle::new(if n.focus { 17.0 } else { 15.0 }, 400.0).mono(),
                )
                .key("notes-editor")
                .label("Markdown note editor")
                .placeholder(
                    "# A thought worth keeping\n\nStart anywhere. Link ideas with [[note title]].",
                    c(MUTED),
                )
                .color(c(INK))
                .w_full()
                .min_h(300.0)
                .padding(8.0)
                .read_only(note.trashed)
                .on_edit(|s: &mut State| &mut s.notes.editor)
                .on_input_change(|s: &mut State, _| s.notes.changed())
                .on_submit(|s: &mut State, _| s.notes.enter())
                .on_input_key(|s: &mut State, event, _| match event.key {
                    rune::Key::Command('b') => {
                        s.notes.surround("**");
                        true
                    }
                    rune::Key::Command('i') => {
                        s.notes.surround("*");
                        true
                    }
                    _ => false,
                })
                .reveal_caret_on_focus(true),
            ),
        Mode::Read => reader(s),
        Mode::Links => connections(s),
        Mode::History => history(s),
    };
    let status = if n.failed.contains(&note.id) {
        "Save failed · draft kept"
    } else if n.dirty.contains(&note.id) {
        "Unsaved changes"
    } else {
        "Saved locally"
    };
    doc.child(body).child(
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(
                mono(
                    format!(
                        "{} words · {} links",
                        note.text.split_whitespace().count(),
                        n.outbound(note).len()
                    ),
                    10.0,
                    MUTED,
                )
                .grow(1.0),
            )
            .child(label(
                status,
                10.0,
                400.0,
                if n.failed.contains(&note.id) {
                    ACCENT
                } else {
                    MUTED
                },
            ))
            .child(button("notes-save", "Save", false, |s| s.notes.save())),
    )
}
fn rich(value: &str, size: f32, tint: u32) -> El {
    let (text, spans) = crate::notes::inline(value);
    label(text, size, 400.0, tint).spans(spans).w_full().wrap()
}
fn reader(s: &State) -> El {
    let mut page = col()
        .key("notes-reader")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .padding(8.0)
        .scroll(ScrollSpec::default());
    for block in notes::blocks(&s.notes.editor.text) {
        let item = match block {
            Block::Heading(depth, text) => rich(
                &text,
                match depth {
                    1 => 29.0,
                    2 => 22.0,
                    _ => 17.0,
                },
                INK,
            ),
            Block::Text(text) => rich(&text, 14.0, INK),
            Block::Quote(text) => row()
                .w_full()
                .gap(12.0)
                .child(el().w(3.0).h(28.0).radius(2.0).fill(c(0xCDBFF0)))
                .child(rich(&text, 14.0, MUTED).grow(1.0).min_w(0.0)),
            Block::Bullet(text) => row()
                .w_full()
                .gap(10.0)
                .child(mono("·", 14.0, ACCENT))
                .child(rich(&text, 14.0, INK).grow(1.0).min_w(0.0)),
            Block::Code(text) => col()
                .w_full()
                .padding(14.0)
                .radius(12.0)
                .fill(Color::BLACK.alpha(0.20))
                .child(mono(text, 12.0, 0xB3DBC2).w_full().wrap()),
            Block::Task { line, done, text } => row()
                .key(format!("notes-task-{line}"))
                .role("button")
                .label(format!(
                    "{} {text}",
                    if done { "Completed" } else { "To do" }
                ))
                .focusable(true)
                .w_full()
                .gap(10.0)
                .padding(5.0)
                .radius(8.0)
                .hover(Color::WHITE.alpha(0.06))
                .on_press(move |s: &mut State| s.notes.toggle_task(line))
                .child(mono(
                    if done { "[x]" } else { "[ ]" },
                    14.0,
                    if done { GREEN } else { ACCENT },
                ))
                .child(
                    rich(&text, 14.0, if done { MUTED } else { INK })
                        .grow(1.0)
                        .min_w(0.0),
                ),
            Block::Rule => line(),
            Block::Partial => label(
                "Reading view shortened here; the full source remains in Write.",
                10.0,
                400.0,
                ACCENT,
            )
            .wrap(),
        };
        page = page.child(item);
    }
    page
}
fn connections(s: &State) -> El {
    let n = &s.notes;
    let mut page = col()
        .key("notes-connections")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .scroll(ScrollSpec::default());
    page=page.child(mono("  [ other thoughts ]\n          |\n     [ this note ]\n          |\n  [ where it leads ]",13.0,0xCDBFF0)).child(label("WHERE THIS LEADS",10.0,600.0,MUTED));
    let outbound = n.current().map(|note| n.outbound(note)).unwrap_or_default();
    if outbound.is_empty() {
        page=page.child(label("Write [[a note title]] to connect an idea. Use Copy note link for a link that survives title changes.",12.0,400.0,MUTED).wrap());
    }
    for (index, (target, title)) in outbound.into_iter().enumerate() {
        let exists = !n.resolve(&target).is_empty();
        page = page.child(button(
            &format!("notes-link-{index}"),
            &format!("{} {title}", if exists { "→" } else { "+ Create" }),
            false,
            move |s| s.notes.follow(&target),
        ));
    }
    page = page
        .child(line())
        .child(label("LINKED FROM", 10.0, 600.0, MUTED));
    let backlinks = n.backlinks();
    if backlinks.is_empty() {
        page = page.child(label("No other notes link here yet.", 12.0, 400.0, MUTED));
    }
    for (index, note) in backlinks.into_iter().map(|i| &n.notes[i]).enumerate() {
        let id = note.id.clone();
        page = page.child(button(
            &format!("notes-backlink-{index}"),
            &format!("← {}", note.title()),
            false,
            move |s| s.notes.open(&id),
        ));
    }
    page
}
fn history(s: &State) -> El {
    let n = &s.notes;
    let mut page=col().key("notes-history").w_full().grow(1.0).min_h(0.0).gap(12.0).scroll(ScrollSpec::default())
        .child(label("A little room to change your mind.",22.0,400.0,INK))
        .child(label("Five previous saves are kept. Restoring writes a new revision and preserves the current one.",11.0,400.0,MUTED).wrap());
    if n.revisions.is_empty() {
        page = page.child(label(
            if n.history_loading {
                "Reading saved revisions…"
            } else {
                "Previous versions appear after your next saved change."
            },
            13.0,
            400.0,
            MUTED,
        ));
    }
    for (index, r) in n.revisions.iter().enumerate() {
        page = page.child(
            col()
                .w_full()
                .padding(14.0)
                .gap(10.0)
                .radius(14.0)
                .fill(Color::WHITE.alpha(0.05))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(
                            mono(
                                format!("Revision {} · {}", r.revision, age(r.updated)),
                                11.0,
                                MUTED,
                            )
                            .grow(1.0),
                        )
                        .child(
                            button(
                                &format!("notes-revision-{index}"),
                                "Restore",
                                false,
                                move |s| s.notes.restore_revision(index),
                            )
                            .disabled(n.current().is_some_and(|n| n.trashed)),
                        ),
                )
                .child(
                    mono(r.text.chars().take(600).collect::<String>(), 11.0, INK)
                        .w_full()
                        .wrap()
                        .max_lines(4),
                ),
        );
    }
    page
}
