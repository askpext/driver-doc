use super::*;
use crate::file_ops::Pending;
use crate::files::{Edit, Entry};
use rune::{Key, KeyEvent, TextEdit, Tx};
use std::{path::PathBuf, time::SystemTime};

fn go(s: &mut State, path: PathBuf) {
    if let Some(waker) = s.waker.clone() {
        s.files.navigate(path, waker);
    }
}
fn submit_path(s: &mut State) {
    let path = s.files.address.text.trim().trim_matches('"').to_owned();
    if !path.is_empty() {
        go(s, path.into());
    }
}
fn open(s: &mut State, index: usize, tx: &mut Tx) {
    if s.files.loading || s.files.editing {
        return;
    }
    let Some(listing) = &s.files.listing else {
        return;
    };
    let Some(entry) = listing.entries.get(index) else {
        return;
    };
    let path = listing.path.join(&entry.name);
    if entry.directory {
        go(s, path);
    } else if let Err(e) = tx.open_path(path) {
        s.files.notice = Some(e.to_string());
    }
}
fn clipboard(s: &mut State, cut: bool) {
    if s.files.loading || s.files.editing || s.files.edit.is_some() {
        return;
    }
    if let (Some(path), Some(waker)) = (s.files.selected_path(), s.waker.clone()) {
        s.files.operations.clipboard(path, cut, waker);
    }
}
fn paste(s: &mut State) {
    if s.files.loading || s.files.editing || s.files.edit.is_some() {
        return;
    }
    if let (Some(listing), Some(waker)) = (&s.files.listing, s.waker.clone()) {
        s.files.operations.paste(listing.path.clone(), waker);
    }
}
fn recycle(s: &mut State) {
    if s.files.loading || s.files.editing || s.files.edit.is_some() {
        return;
    }
    if let Some(path) = s.files.selected_path() {
        s.files.operations.ask_recycle(path);
    }
}
fn preview(s: &mut State, tx: &mut Tx) {
    if s.files.loading
        || s.files.editing
        || s.files.edit.is_some()
        || s.files.operations.pending.is_some()
    {
        return;
    }
    if s.files.selected_entry().is_none_or(|e| e.directory) {
        return;
    }
    if let (Some(path), Some(waker)) = (s.files.selected_path(), s.waker.clone()) {
        s.files.preview.open(path, waker);
        tx.focus_when_shown("preview-canvas", false);
    }
}
pub(super) fn close_preview(s: &mut State, tx: &mut Tx) {
    s.files.preview.close();
    if let Some(i) = s.files.selected {
        let key = format!("files-entry-{i}");
        tx.focus_when_shown(key.clone(), false);
        tx.scroll_into_view(key);
    }
}
pub fn key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    let plain_space = event.key == Key::Text(" ".into())
        && !event.mods.cmd
        && !event.mods.ctrl
        && !event.mods.alt
        && !event.mods.logo;
    if s.files.preview.path.is_some() {
        if event.key == Key::Escape || plain_space && tx.focused() != Some("preview-search") {
            close_preview(s, tx);
            return true;
        }
        if event.key == Key::Command('f') && s.files.preview.kind == crate::preview::Kind::Text {
            tx.focus("preview-search", true);
            return true;
        }
        if s.files.preview.kind == crate::preview::Kind::Pdf
            && tx.focused() != Some("preview-search")
        {
            if event.key == Key::Left {
                s.files.preview.turn(false);
                return true;
            }
            if event.key == Key::Right {
                s.files.preview.turn(true);
                return true;
            }
        }
        return false;
    }
    let file_shortcut = !tx
        .focused()
        .is_some_and(|key| matches!(key, "files-address" | "files-search" | "files-edit-name"))
        && s.files.edit.is_none();
    if plain_space
        && file_shortcut
        && tx
            .focused()
            .is_none_or(|key| key.starts_with("files-entry-") || key == "files-list")
    {
        if let Some(index) = tx
            .focused()
            .and_then(|key| key.strip_prefix("files-entry-"))
            .and_then(|n| n.parse().ok())
        {
            s.files.selected = Some(index);
        }
        preview(s, tx);
        return true;
    }
    match &event.key {
        Key::Command('c') if file_shortcut => {
            clipboard(s, false);
            true
        }
        Key::Command('x') if file_shortcut => {
            clipboard(s, true);
            true
        }
        Key::Command('v') if file_shortcut => {
            paste(s);
            true
        }
        Key::Delete if file_shortcut => {
            recycle(s);
            true
        }
        Key::Command('l') => {
            tx.focus("files-address", true);
            true
        }
        Key::Command('f') if s.files.listing.is_some() => {
            tx.focus("files-search", true);
            true
        }
        Key::Function(5) => {
            if let Some(waker) = s.waker.clone() {
                s.files.refresh(waker);
            }
            true
        }
        Key::Command('n') if event.mods.shift => {
            s.files.begin_edit(Edit::NewFolder);
            tx.focus_when_shown("files-edit-name", true);
            true
        }
        Key::Left if event.mods.alt => {
            if let Some(waker) = s.waker.clone() {
                s.files.travel(false, waker);
            }
            true
        }
        Key::Right if event.mods.alt => {
            if let Some(waker) = s.waker.clone() {
                s.files.travel(true, waker);
            }
            true
        }
        Key::Up if event.mods.alt => {
            if let Some(waker) = s.waker.clone() {
                s.files.up(waker);
            }
            true
        }
        Key::Escape => {
            if s.files.operations.pending.take().is_some() {
                return true;
            }
            if s.files.operations.active.is_some() {
                s.files.operations.cancel();
                return true;
            }
            s.files.edit = None;
            s.files.selected = None;
            s.files.query = TextEdit::new("");
            true
        }
        Key::Function(2) if s.files.selected_entry().is_some() => {
            s.files.begin_edit(Edit::Rename(s.files.selected.unwrap()));
            tx.focus_when_shown("files-edit-name", true);
            true
        }
        Key::Up | Key::Down | Key::Home | Key::End
            if tx
                .focused()
                .is_some_and(|key| key.starts_with("files-entry-")) =>
        {
            let visible = s.files.visible();
            if visible.is_empty() {
                return false;
            }
            let current = s
                .files
                .selected
                .and_then(|i| visible.iter().position(|&v| v == i))
                .unwrap_or(0);
            let next = match event.key {
                Key::Up => current.saturating_sub(1),
                Key::Down => (current + 1).min(visible.len() - 1),
                Key::Home => 0,
                _ => visible.len() - 1,
            };
            s.files.selected = Some(visible[next]);
            let key = format!("files-entry-{}", visible[next]);
            tx.scroll_into_view(key.clone());
            tx.focus_when_shown(key, true);
            true
        }
        _ => false,
    }
}
fn bytes(bytes: u64) -> String {
    let mut n = bytes as f64;
    let mut i = 0;
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    while n >= 1024.0 && i < 4 {
        n /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{n:.1} {}", units[i])
    }
}
fn modified(time: Option<SystemTime>) -> String {
    let Some(time) = time else {
        return "—".into();
    };
    let Ok(age) = SystemTime::now().duration_since(time) else {
        return "Recently".into();
    };
    match age.as_secs() {
        0..60 => "Just now".into(),
        60..3600 => format!("{} min ago", age.as_secs() / 60),
        3600..86400 => format!("{} h ago", age.as_secs() / 3600),
        _ => format!("{} d ago", age.as_secs() / 86400),
    }
}
fn glyph(entry: &Entry) -> (&'static Icon, u32) {
    if entry.directory {
        return (&icons::FOLDER, 0xE6C79E);
    }
    let ext = std::path::Path::new(&entry.name)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "heic" => (&icons::GRAPHICS, 0xCDBFF0),
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => (&icons::SOUND, 0xA9DFCF),
        "rs" | "js" | "ts" | "tsx" | "json" | "py" | "html" | "css" | "toml" => {
            (&icons::CODE, 0xAFD1FA)
        }
        "exe" | "msi" => (&icons::APP, 0xFFD1B8),
        _ => (&icons::LAYERS, 0xB9C3CC),
    }
}
pub fn view(s: &State) -> El {
    if s.files.preview.path.is_some() {
        return super::preview_ui::view(s);
    }
    let f = &s.files;
    let mut panel = sheet("files-page")
        .w_full()
        .max_w(1100.0)
        .max_h(780.0)
        .padding(24.0)
        .gap(14.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(5.0)
                .child(
                    icon_button("files-back", "Back · Alt+Left", &icons::BACK, |s| {
                        if let Some(w) = s.waker.clone() {
                            s.files.travel(false, w);
                        }
                    })
                    .opacity(if f.cursor > 0 { 1.0 } else { 0.28 }),
                )
                .child(
                    icon_button("files-forward", "Forward · Alt+Right", &icons::NEXT, |s| {
                        if let Some(w) = s.waker.clone() {
                            s.files.travel(true, w);
                        }
                    })
                    .opacity(if f.cursor + 1 < f.history.len() {
                        1.0
                    } else {
                        0.28
                    }),
                )
                .child(button("files-home", "Home", f.listing.is_none(), |s| {
                    s.files.home()
                }))
                .child(
                    row()
                        .key("files-address-shell")
                        .grow(1.0)
                        .min_w(0.0)
                        .h(38.0)
                        .px(12.0)
                        .center_y()
                        .radius(10.0)
                        .fill(Color::WHITE.alpha(0.05))
                        .child(
                            text_input(&f.address, TextStyle::new(12.0, 400.0))
                                .single_line()
                                .key("files-address")
                                .label("Folder address")
                                .placeholder("Go to a folder…   Ctrl+L", c(MUTED))
                                .color(c(INK))
                                .grow(1.0)
                                .min_w(0.0)
                                .on_edit(|s: &mut State| &mut s.files.address)
                                .on_submit(|s: &mut State, _| submit_path(s)),
                        ),
                )
                .child(icon_button(
                    "files-go",
                    "Go to folder",
                    &icons::NEXT,
                    submit_path,
                ))
                .child(icon_button(
                    "files-refresh",
                    "Refresh · F5",
                    &icons::REFRESH,
                    |s| {
                        if let Some(w) = s.waker.clone() {
                            s.files.refresh(w);
                        }
                    },
                ))
                .child(icon_button(
                    "files-open-transfers",
                    "Transfers",
                    &icons::TRANSFERS,
                    |s| s.switch_section(Section::Transfers),
                )),
        );
    if let Some(notice) = &f.notice {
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
                .child(button("files-dismiss", "Dismiss", false, |s| {
                    s.files.notice = None
                })),
        );
    }
    if let Some(status) = operations(s) {
        panel = panel.child(status);
    }
    if f.listing.is_some() {
        panel = folder(panel, s);
    } else {
        panel = home(panel, s);
    }
    panel
}
fn operations(s: &State) -> Option<El> {
    let ops = &s.files.operations;
    let base = col()
        .key("files-operation")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(10.0)
        .radius(12.0)
        .fill(Color::WHITE.alpha(0.065))
        .border(1.0, Color::WHITE.alpha(0.10));
    if let Some(pending) = &ops.pending {
        let (title, detail) = match pending {
            Pending::Recycle(path) => (
                format!(
                    "Recycle {}?",
                    path.file_name().unwrap_or_default().to_string_lossy()
                ),
                crate::storage::display_path(path),
            ),
            Pending::Conflict(plan) => (
                format!(
                    "{} names already exist",
                    plan.collisions.iter().filter(|&&x| x).count()
                ),
                format!(
                    "To {} · Keep both creates separate copies; Skip leaves existing items untouched.",
                    crate::storage::display_path(&plan.destination)
                ),
            ),
        };
        let mut buttons = row().w_full().gap(8.0).center_y();
        match pending {
            Pending::Recycle(_) => {
                buttons = buttons.child(button(
                    "files-confirm-delete",
                    "Move to Recycle Bin",
                    true,
                    |s| {
                        if let Some(w) = s.waker.clone() {
                            s.files.operations.confirm_recycle(w);
                        }
                    },
                ));
            }
            Pending::Conflict(_) => {
                buttons = buttons
                    .child(button("files-keep-both", "Keep both", true, |s| {
                        if let Some(w) = s.waker.clone() {
                            s.files.operations.resolve(false, w);
                        }
                    }))
                    .child(button("files-skip-existing", "Skip existing", false, |s| {
                        if let Some(w) = s.waker.clone() {
                            s.files.operations.resolve(true, w);
                        }
                    }));
            }
        }
        buttons = buttons.child(button("files-cancel-operation", "Cancel", false, |s| {
            s.files.operations.pending = None
        }));
        let mut base = base;
        if let Pending::Conflict(plan) = pending {
            if !plan.comparisons.is_empty() {
                base = base.child(super::transfers_ui::comparisons(plan));
            }
        }
        return Some(
            base.child(label(&title, 13.0, 500.0, INK).truncate().help(title))
                .child(label(&detail, 10.0, 400.0, MUTED).truncate().help(detail))
                .child(buttons),
        );
    }
    if ops.busy() {
        let title = ops.active.map(|a| a.title()).unwrap_or("Preparing…");
        let fraction = if ops.progress.total > 0 {
            Some((ops.progress.done as f32 / ops.progress.total as f32).clamp(0.0, 1.0))
        } else {
            None
        };
        let mut line = row()
            .w_full()
            .gap(10.0)
            .center_y()
            .child(label(title, 12.0, 500.0, INK))
            .child(
                label(&ops.progress.current, 10.0, 400.0, MUTED)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            );
        if let Some(value) = fraction {
            line = line.child(label(format!("{:.0}%", value * 100.0), 11.0, 400.0, MUTED));
        }
        if ops.active.is_some() {
            line = line
                .child(button("files-transfers", "Transfers", false, |s| {
                    s.switch_section(Section::Transfers)
                }))
                .child(button(
                    "files-stop-operation",
                    if ops.cancelling() {
                        "Stopping…"
                    } else {
                        "Cancel"
                    },
                    false,
                    |s| s.files.operations.cancel(),
                ));
        }
        let mut bar = el()
            .w_full()
            .h(3.0)
            .radius(2.0)
            .fill(Color::WHITE.alpha(0.08));
        if let Some(value) = fraction {
            bar = bar.child(el().w_frac(value).h_full().radius(2.0).fill(c(ACCENT)));
        }
        return Some(base.child(line).child(bar));
    }
    ops.message.as_ref().map(|message| {
        base.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    label(message, 11.0, 400.0, MUTED)
                        .grow(1.0)
                        .min_w(0.0)
                        .wrap(),
                )
                .child(button("files-dismiss-operation", "Dismiss", false, |s| {
                    s.files.operations.message = None
                })),
        )
    })
}
fn home(mut panel: El, s: &State) -> El {
    panel = panel.child(
        col()
            .w_full()
            .gap(10.0)
            .py(14.0)
            .child(eyebrow("FILES", ACCENT))
            .child(label("A little room for everything.", 34.0, 400.0, INK))
            .child(label("Your folders. One quiet place.", 13.0, 400.0, MUTED)),
    );
    let mut places = col()
        .key("files-places")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(14.0)
        .scroll(ScrollSpec::default());
    for drive in [false, true] {
        let entries: Vec<_> = s
            .files
            .places
            .iter()
            .enumerate()
            .filter(|(_, p)| p.drive == drive)
            .collect();
        if entries.is_empty() {
            continue;
        }
        places = places.child(eyebrow(
            if drive { "DRIVES" } else { "WITHIN REACH" },
            MUTED,
        ));
        for chunk in entries.chunks(4) {
            let mut cards = row().w_full().gap(12.0);
            for &(i, place) in chunk {
                let path = place.path.clone();
                cards = cards.child(
                    col()
                        .key(format!("files-place-{i}"))
                        .role("button")
                        .label(format!("Open {}", place.name))
                        .help(crate::storage::display_path(&path))
                        .focusable(true)
                        .grow(1.0)
                        .w(0.0)
                        .min_w(0.0)
                        .h(if drive { 100.0 } else { 132.0 })
                        .padding(18.0)
                        .gap(10.0)
                        .radius(18.0)
                        .continuous_corners()
                        .fill(Color::WHITE.alpha(0.055))
                        .border(1.0, Color::WHITE.alpha(0.10))
                        .hover(Color::WHITE.alpha(0.12))
                        .hover_motion(Spring::new(0.20, 0.0), Spring::new(0.30, 0.0))
                        .press_scale(0.98)
                        .on_press(move |s: &mut State| go(s, path.clone()))
                        .child(
                            icon(
                                if drive {
                                    &icons::STORAGE
                                } else {
                                    &icons::FOLDER
                                },
                                if drive { 24.0 } else { 32.0 },
                            )
                            .color(c(if drive {
                                0xAFD1FA
                            } else {
                                0xE6C79E
                            })),
                        )
                        .child(label(&place.name, 14.0, 500.0, INK).truncate()),
                );
            }
            for _ in chunk.len()..4 {
                cards = cards.child(el().grow(1.0).w(0.0));
            }
            places = places.child(cards);
        }
    }
    if s.files.loading {
        places = places.child(label("Opening…", 12.0, 400.0, MUTED));
    }
    panel.child(places).child(label(
        "Open a place or paste a folder path above. Nothing is indexed in the background.",
        11.0,
        400.0,
        MUTED,
    ))
}
fn folder(mut panel: El, s: &State) -> El {
    let f = &s.files;
    let listing = f.listing.as_ref().unwrap();
    let name = listing
        .path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| crate::storage::display_path(&listing.path));
    let mut crumbs = row()
        .key("files-breadcrumbs")
        .w_full()
        .h(26.0)
        .gap(4.0)
        .center_y();
    let mut ancestors: Vec<_> = listing.path.ancestors().collect();
    ancestors.reverse();
    let skip = ancestors.len().saturating_sub(4);
    for (i, path) in ancestors.into_iter().enumerate().skip(skip) {
        let path = path.to_path_buf();
        let title = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| crate::storage::display_path(&path));
        let tooltip = crate::storage::display_path(&path);
        crumbs = crumbs.child(label("/", 11.0, 400.0, MUTED)).child(
            row()
                .key(format!("files-crumb-{i}"))
                .role("button")
                .label(&title)
                .help(tooltip)
                .focusable(true)
                .min_w(0.0)
                .max_w(180.0)
                .h(26.0)
                .px(10.0)
                .center_y()
                .radius(8.0)
                .fill(Color::WHITE.alpha(0.06))
                .hover(Color::WHITE.alpha(0.14))
                .on_press(move |s: &mut State| go(s, path.clone()))
                .child(
                    label(title, 11.0, 500.0, INK)
                        .key(format!("files-crumb-label-{i}"))
                        .min_w(0.0)
                        .truncate(),
                ),
        );
    }
    panel = panel
        .child(
            row()
                .w_full()
                .center_y()
                .gap(12.0)
                .child(
                    label(name, 28.0, 400.0, INK)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                )
                .child(button("files-up", "Up", false, |s| {
                    if let Some(w) = s.waker.clone() {
                        s.files.up(w);
                    }
                }))
                .child(button("files-paste", "Paste", false, paste))
                .child(
                    button("files-new-folder", "New folder", false, |_| {}).on_press_tx(
                        |s: &mut State, tx| {
                            s.files.begin_edit(Edit::NewFolder);
                            tx.focus_when_shown("files-edit-name", true);
                        },
                    ),
                ),
        )
        .child(crumbs);
    if let Some(edit) = &f.edit {
        panel = panel.child(
            row()
                .key("files-edit")
                .w_full()
                .h(48.0)
                .gap(10.0)
                .center_y()
                .child(label(
                    match edit {
                        Edit::NewFolder => "New folder",
                        Edit::Rename(_) => "Rename to",
                    },
                    12.0,
                    500.0,
                    INK,
                ))
                .child(
                    text_input(&f.name, TextStyle::new(12.0, 400.0))
                        .key("files-edit-name")
                        .label("Item name")
                        .grow(1.0)
                        .min_w(0.0)
                        .color(c(INK))
                        .on_edit(|s: &mut State| &mut s.files.name)
                        .on_submit(|s: &mut State, _| {
                            if let Some(w) = s.waker.clone() {
                                s.files.commit_edit(w);
                            }
                        }),
                )
                .child(button(
                    "files-save",
                    if f.editing { "Saving…" } else { "Save" },
                    true,
                    |s| {
                        if let Some(w) = s.waker.clone() {
                            s.files.commit_edit(w);
                        }
                    },
                ))
                .child(button("files-cancel-edit", "Cancel", false, |s| {
                    if !s.files.editing {
                        s.files.edit = None;
                    }
                })),
        );
    } else {
        panel = panel.child(
            row()
                .w_full()
                .h(36.0)
                .center_y()
                .gap(8.0)
                .child(icon(&icons::SEARCH, 16.0).color(c(MUTED)))
                .child(
                    text_input(&f.query, TextStyle::new(12.0, 400.0))
                        .key("files-search")
                        .label("Search this folder")
                        .placeholder("Find in this folder…   Ctrl+F", c(MUTED))
                        .color(c(INK))
                        .grow(1.0)
                        .min_w(0.0)
                        .on_edit(|s: &mut State| &mut s.files.query),
                )
                .child(button(
                    "files-sort",
                    &format!("Sort: {}", f.sort.title()),
                    false,
                    |s| {
                        s.files.sort = s.files.sort.next();
                    },
                ))
                .child(button(
                    "files-order",
                    if f.reverse { "Reverse" } else { "Default" },
                    false,
                    |s| s.files.reverse = !s.files.reverse,
                ))
                .child(button(
                    "files-hidden",
                    if f.show_hidden {
                        "Hidden: on"
                    } else {
                        "Hidden: off"
                    },
                    f.show_hidden,
                    |s| s.files.show_hidden = !s.files.show_hidden,
                )),
        );
    }
    let indices = f.visible();
    let keys = indices.clone();
    let mut viewport = col()
        .key("files-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    if f.loading {
        viewport = viewport.child(label("Opening folder…", 12.0, 400.0, MUTED).py(12.0));
    } else if indices.is_empty() {
        viewport = viewport.child(
            col()
                .w_full()
                .h(150.0)
                .center()
                .gap(12.0)
                .child(icon(&icons::FOLDER, 36.0).color(c(MUTED).alpha(0.5)))
                .child(label(
                    if f.query.text.trim().is_empty() {
                        "A little breathing room. This folder is empty."
                    } else {
                        "No names match in this folder."
                    },
                    13.0,
                    400.0,
                    MUTED,
                )),
        );
    } else {
        viewport = viewport.child(
            col()
                .key(format!(
                    "files-rows-{}-{:?}-{}-{}-{}",
                    crate::storage::display_path(&listing.path),
                    f.sort,
                    f.reverse,
                    f.show_hidden,
                    f.query.text
                ))
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows::<State>(
                    indices.len(),
                    54.0,
                    move |_, i| format!("files-entry-{}", keys[i]).into(),
                    move |s, i| entry_row(s, indices[i]),
                )
                .virtual_overscan(0.5, 0.25),
        );
    }
    let visible_count = f.visible().len();
    panel = panel.child(viewport).child(line());
    if let (Some(index), Some(entry)) = (f.selected, f.selected_entry()) {
        let (glyph, tint) = glyph(entry);
        panel = panel.child(
            row()
                .key("files-selection")
                .w_full()
                .h(64.0)
                .gap(12.0)
                .center_y()
                .child(icon(glyph, 26.0).color(c(tint)))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(5.0)
                        .child(label(&entry.name, 13.0, 500.0, INK).truncate())
                        .child(
                            label(
                                format!(
                                    "{} · {}{}",
                                    entry.kind(),
                                    if entry.directory {
                                        "Size on demand in Storage".into()
                                    } else {
                                        bytes(entry.bytes)
                                    },
                                    if entry.readonly { " · Read-only" } else { "" }
                                ),
                                10.0,
                                400.0,
                                MUTED,
                            )
                            .truncate(),
                        ),
                )
                .child(
                    button("files-open", "Open", true, move |_| {})
                        .on_press_tx(move |s: &mut State, tx| open(s, index, tx)),
                )
                .child(
                    icon_button("files-preview", "Preview · Space", &icons::PREVIEW, |_| {})
                        .on_press_tx(preview)
                        .disabled(entry.directory),
                )
                .child(button("files-cut", "Cut", false, |s| clipboard(s, true)))
                .child(button("files-copy", "Copy", false, |s| clipboard(s, false)))
                .child(
                    icon_button(
                        "files-pocket",
                        "Share with phone · enable Pocket first",
                        &icons::PHONE,
                        |s| {
                            if let Some(path) = s.files.selected_path() {
                                s.pocket.share_file(path);
                            }
                        },
                    )
                    .disabled(!s.pocket.running() || entry.directory || entry.link),
                )
                .child(
                    icon_button("files-copy-path", "Copy path", &icons::COPY, |_| {}).on_press_tx(
                        |s: &mut State, tx| {
                            if let Some(path) = s.files.selected_path() {
                                tx.copy(crate::storage::display_path(&path));
                            }
                        },
                    ),
                )
                .child(button("files-delete", "Delete", false, recycle))
                .child(button("files-rename", "Rename", false, |_| {}).on_press_tx(
                    move |s: &mut State, tx| {
                        s.files.begin_edit(Edit::Rename(index));
                        tx.focus_when_shown("files-edit-name", true);
                    },
                )),
        );
    } else {
        panel = panel.child(
            row()
                .w_full()
                .h(30.0)
                .center_y()
                .child(label(
                    format!("{visible_count} shown · {} loaded", listing.entries.len()),
                    11.0,
                    400.0,
                    MUTED,
                ))
                .child(spacer())
                .child(label(
                    "Select to inspect · Double-click to open",
                    10.0,
                    400.0,
                    MUTED,
                )),
        );
    }
    if listing.limited || listing.unreadable > 0 {
        panel = panel.child(
            label(
                format!(
                    "{} unreadable items.{}",
                    listing.unreadable,
                    if listing.limited {
                        " Showing a partial folder (50,000 entries / 16 MiB name limit)."
                    } else {
                        ""
                    }
                ),
                10.0,
                400.0,
                ACCENT,
            )
            .wrap(),
        );
    }
    panel
}
fn entry_row(s: &State, index: usize) -> El {
    let Some(entry) = s.files.listing.as_ref().and_then(|l| l.entries.get(index)) else {
        return el();
    };
    let (glyph, tint) = glyph(entry);
    row()
        .w_full()
        .h(54.0)
        .px(12.0)
        .gap(14.0)
        .center_y()
        .radius(11.0)
        .role("button")
        .label(format!("Select {}", entry.name))
        .help("Space to preview · Enter or double-click to open")
        .focusable(true)
        .fill(Color::WHITE.alpha(if s.files.selected == Some(index) {
            0.11
        } else {
            0.0
        }))
        .hover(Color::WHITE.alpha(0.07))
        .on_press(move |s: &mut State| s.files.selected = Some(index))
        .on_double_press_tx(move |s: &mut State, tx| open(s, index, tx))
        .on_key(move |s: &mut State, event, tx| {
            if event.key == Key::Enter {
                open(s, index, tx);
                true
            } else if event.key == Key::Text(" ".into())
                && !event.mods.cmd
                && !event.mods.ctrl
                && !event.mods.alt
                && !event.mods.logo
            {
                s.files.selected = Some(index);
                preview(s, tx);
                true
            } else {
                false
            }
        })
        .child(
            el().size(34.0, 34.0)
                .radius(10.0)
                .center()
                .fill(c(tint).alpha(0.08))
                .child(icon(glyph, 21.0).color(c(tint))),
        )
        .child(
            label(&entry.name, 13.0, 400.0, INK)
                .grow(1.0)
                .min_w(0.0)
                .truncate()
                .opacity(if entry.hidden { 0.6 } else { 1.0 }),
        )
        .child(label(entry.kind(), 10.0, 400.0, MUTED).w(105.0).truncate())
        .child(
            label(
                if entry.directory {
                    "—".into()
                } else {
                    bytes(entry.bytes)
                },
                11.0,
                400.0,
                MUTED,
            )
            .w(85.0),
        )
        .child(label(modified(entry.modified), 10.0, 400.0, MUTED).w(85.0))
}
