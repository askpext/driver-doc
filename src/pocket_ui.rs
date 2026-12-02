use super::*;
pub(super) fn view(s: &State) -> El {
    let p = &s.pocket;
    let mut page = sheet("pocket-page")
        .w_full()
        .max_w(1100.0)
        .max_h(800.0)
        .padding(24.0)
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
                        .child(label("Your PC. Within reach.", 29.0, 400.0, INK))
                        .child(label(
                            "Same Wi-Fi. Only what you share.",
                            11.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(
                    button(
                        "pocket-enable",
                        if p.running() {
                            "Stop Pocket"
                        } else if p.starting {
                            "Starting…"
                        } else {
                            "Enable Pocket"
                        },
                        !p.running(),
                        |s| {
                            if s.pocket.running() {
                                s.pocket.stop();
                            } else if let Some(w) = s.waker.clone() {
                                s.pocket.start(w);
                            }
                        },
                    )
                    .disabled(p.starting),
                ),
        );
    for notice in [p.notice.as_ref(), p.view.error.as_ref()]
        .into_iter()
        .flatten()
    {
        page = page.child(
            label(notice, 11.0, 400.0, ACCENT)
                .w_full()
                .wrap()
                .max_lines(3),
        );
    }
    let mut body = col()
        .key("pocket-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .scroll(ScrollSpec::default());
    if !p.running() {
        body = body.child(
            col()
                .w_full()
                .h(205.0)
                .center()
                .gap(14.0)
                .child(
                    row()
                        .center_y()
                        .gap(25.0)
                        .child(icon(&icons::GRAPHICS, 52.0).color(c(0xAFD1FA)))
                        .child(
                            label("─ ─ ─", 20.0, 400.0, MUTED)
                                .font(TextStyle::new(20.0, 400.0).mono()),
                        )
                        .child(icon(&icons::PHONE, 45.0).color(c(ACCENT))),
                )
                .child(label("A doorway to the other screen.", 24.0, 400.0, INK))
                .child(label(
                    "Scan. Approve. Move a little closer.",
                    12.0,
                    400.0,
                    MUTED,
                )),
        );
        let mut features = row().w_full().gap(12.0);
        for (title, detail, glyph) in [
            (
                "Files, both ways",
                "Photos and footage, straight into your folder.",
                &icons::FOLDER,
            ),
            (
                "Thoughts, together",
                "Send text and edit only the notes you share.",
                &icons::NOTES,
            ),
            (
                "Paper → PDF",
                "Crop and straighten a document on your phone.",
                &icons::PREVIEW,
            ),
        ] {
            features = features.child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(132.0)
                    .padding(16.0)
                    .gap(10.0)
                    .radius(18.0)
                    .fill(Color::WHITE.alpha(0.045))
                    .border(1.0, Color::WHITE.alpha(0.10))
                    .child(icon(glyph, 24.0).color(c(0xCDBFF0)))
                    .child(label(title, 15.0, 500.0, INK))
                    .child(
                        label(detail, 11.0, 400.0, MUTED)
                            .w_full()
                            .wrap()
                            .max_lines(2),
                    ),
            );
        }
        body = body.child(features);
    } else if !p.view.ready {
        body = body.child(label(
            "Opening your local Pocket session…",
            18.0,
            400.0,
            INK,
        ));
    } else if p.view.peer.is_none() {
        let mut pairing = row().key("pocket-pairing").w_full().center_y().gap(28.0);
        let mut code = col().w(240.0).gap(10.0).center();
        if let Some(qr) = &p.qr {
            code = code.child(
                el().key("pocket-qr")
                    .size(228.0, 228.0)
                    .pixels_fit(qr, SurfaceFit::Fit),
            );
        }
        code = code.child(
            button("pocket-copy-link", "Copy pairing link", false, |_| {})
                .on_press_tx(|s: &mut State, tx| tx.copy(s.pocket.view.url.clone())),
        );
        let mut info=col().grow(1.0).min_w(0.0).gap(14.0).child(label("Scan this with your phone.",23.0,400.0,INK)).child(label("Your phone opens a small browser companion. Nothing is shared until you approve its matching code here.",12.0,400.0,MUTED).w_full().wrap()).child(label(&p.view.origin,12.0,400.0,0xAFD1FA).font(TextStyle::new(12.0,400.0).mono()));
        if let Some(pending) = &p.view.pending {
            info = info
                .child(
                    label(
                        format!("{} wants to connect", pending.name),
                        13.0,
                        500.0,
                        INK,
                    )
                    .wrap(),
                )
                .child(
                    label(&pending.code, 36.0, 400.0, GREEN)
                        .font(TextStyle::new(36.0, 400.0).mono()),
                )
                .child(
                    row()
                        .gap(8.0)
                        .child(button("pocket-approve", "Allow phone", true, |s| {
                            s.pocket.approve(true)
                        }))
                        .child(button("pocket-decline", "Decline", false, |s| {
                            s.pocket.approve(false)
                        })),
                );
        }
        pairing = pairing.child(code).child(info);
        body = body.child(pairing);
    } else {
        body = body.child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(el().size(7.0, 7.0).radius(4.0).fill(c(GREEN)))
                .child(label(
                    format!("{} connected", p.view.peer.as_deref().unwrap_or("Phone")),
                    16.0,
                    500.0,
                    INK,
                ))
                .child(spacer())
                .child(label("One-hour session", 10.0, 400.0, MUTED)),
        );
    }
    if p.view.ready {
        body = body.child(
            label(
                format!(
                    "Receive into {}",
                    crate::storage::display_path(&p.view.folder)
                ),
                10.0,
                400.0,
                MUTED,
            )
            .w_full()
            .truncate(),
        );
        body = body.child(line()).child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text_input(&p.file_path, TextStyle::new(12.0, 400.0))
                        .single_line()
                        .key("pocket-file-path")
                        .label("File to share with phone")
                        .placeholder("Paste an absolute file path to share…", c(MUTED))
                        .color(c(INK))
                        .grow(1.0)
                        .min_w(0.0)
                        .h(38.0)
                        .on_edit(|s: &mut State| &mut s.pocket.file_path),
                )
                .child(button("pocket-share-file", "Share file", true, |s| {
                    let path =
                        std::path::PathBuf::from(s.pocket.file_path.text.trim().trim_matches('"'));
                    s.pocket.share_file(path);
                }))
                .child(button("pocket-pick-note", "Share a note", false, |s| {
                    s.pocket.note_picker = !s.pocket.note_picker;
                    if let Some(w) = s.waker.clone() {
                        s.notes.initialize(w);
                    }
                })),
        );
        if p.note_picker {
            if !s.notes.loaded {
                body = body.child(
                    label(
                        s.notes
                            .notice
                            .as_deref()
                            .unwrap_or("Opening your Notes library…"),
                        12.0,
                        400.0,
                        MUTED,
                    )
                    .wrap(),
                );
            } else {
                let mut choices = col()
                    .w_full()
                    .max_h(150.0)
                    .gap(6.0)
                    .scroll(ScrollSpec::default());
                for (index, note) in s
                    .notes
                    .notes
                    .iter()
                    .filter(|n| !n.trashed)
                    .take(32)
                    .enumerate()
                {
                    let id = note.id.clone();
                    choices = choices.child(button(
                        &format!("pocket-note-pick-{index}"),
                        &note.title(),
                        false,
                        move |s| {
                            if let Some(note) = s.notes.notes.iter().find(|n| n.id == id) {
                                s.pocket.share_note(note, !s.notes.dirty.contains(&id));
                            }
                            s.pocket.note_picker = false;
                        },
                    ));
                }
                body = body.child(choices);
            }
        }
        for (id, name, bytes) in &p.view.files {
            let id = id.clone();
            body = body.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(icon(&icons::FOLDER, 16.0).color(c(0xAFD1FA)))
                    .child(
                        label(format!("{name} · {}", size(*bytes)), 12.0, 400.0, INK)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                    )
                    .child(button(
                        &format!("pocket-unshare-{id}"),
                        "Unshare",
                        false,
                        move |s| s.pocket.unshare_file(&id),
                    )),
            );
        }
        for (id, title, saved) in &p.view.notes {
            let id = id.clone();
            body = body.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(icon(&icons::NOTES, 16.0).color(c(0xCDBFF0)))
                    .child(
                        label(
                            format!("{title}{}", if *saved { "" } else { " · saving…" }),
                            12.0,
                            400.0,
                            INK,
                        )
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                    )
                    .child(button(
                        &format!("pocket-unshare-note-{id}"),
                        "Unshare",
                        false,
                        move |s| s.pocket.unshare_note(&id),
                    )),
            );
        }
        body = body.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(
                    text_input(&p.compose, TextStyle::new(12.0, 400.0))
                        .key("pocket-compose")
                        .label("Text to send to phone")
                        .placeholder("A link, a thought, a little something…", c(MUTED))
                        .color(c(INK))
                        .grow(1.0)
                        .min_w(0.0)
                        .h(64.0)
                        .on_edit(|s: &mut State| &mut s.pocket.compose)
                        .on_submit(|s: &mut State, _| s.pocket.compose.insert("\n")),
                )
                .child(button("pocket-send-text", "Send text", true, |s| {
                    s.pocket.send_text()
                })),
        );
        for (index, message) in p.view.messages.iter().rev().take(8).enumerate() {
            let text = message.text.clone();
            let note_text = text.clone();
            body = body.child(
                col()
                    .w_full()
                    .padding(12.0)
                    .gap(8.0)
                    .radius(13.0)
                    .fill(Color::WHITE.alpha(0.045))
                    .child(label(&message.from, 10.0, 500.0, MUTED))
                    .child(
                        label(&message.text, 12.0, 400.0, INK)
                            .w_full()
                            .wrap()
                            .max_lines(4),
                    )
                    .child(
                        button(
                            &format!("pocket-copy-text-{index}"),
                            "Copy text",
                            false,
                            |_| {},
                        )
                        .on_press_tx(move |_: &mut State, tx| tx.copy(text.clone())),
                    )
                    .child(button(
                        &format!("pocket-note-text-{index}"),
                        "Save to Notes",
                        false,
                        move |s| {
                            if let Some(w) = s.waker.clone() {
                                s.notes.initialize(w);
                            }
                            s.pocket.import_text = Some(note_text.clone());
                        },
                    )),
            );
        }
        for (name, done, total) in &p.view.progress {
            body = body.child(
                label(
                    format!("Receiving {name} · {} / {}", size(*done), size(*total)),
                    12.0,
                    400.0,
                    GREEN,
                )
                .wrap(),
            );
        }
        for (index, receipt) in p.view.receipts.iter().rev().take(8).enumerate() {
            let folder = receipt.path.parent().map(std::path::Path::to_path_buf);
            body = body.child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        label(
                            format!("Received {} · {}", receipt.name, size(receipt.bytes)),
                            12.0,
                            400.0,
                            GREEN,
                        )
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                    )
                    .child(button(
                        &format!("pocket-reveal-{index}"),
                        "Show in Files",
                        false,
                        move |s| {
                            if let (Some(folder), Some(waker)) = (folder.clone(), s.waker.clone()) {
                                s.switch_section(Section::Files);
                                s.files.navigate(folder, waker);
                            }
                        },
                    )),
            );
        }
    }
    if !p.running() {
        body = body.child(
            action_button(
                "pocket-options",
                if p.options {
                    "Hide connection options"
                } else {
                    "Connection options"
                },
                ButtonTone::Quiet,
                |s| s.pocket.options = !s.pocket.options,
            )
            .child(icon(&icons::CONTROL, 15.0).color(c(MUTED))),
        );
    }
    if p.options && !p.running() {
        body = body
            .child(
                text_input(&p.address, TextStyle::new(12.0, 400.0))
                    .single_line()
                    .key("pocket-address")
                    .label("Local IPv4 address")
                    .placeholder("Local IPv4 address · automatic by default", c(MUTED))
                    .color(c(INK))
                    .w_full()
                    .h(36.0)
                    .on_edit(|s: &mut State| &mut s.pocket.address),
            )
            .child(
                text_input(&p.destination, TextStyle::new(12.0, 400.0))
                    .single_line()
                    .key("pocket-destination")
                    .label("Pocket destination folder")
                    .placeholder(
                        "Existing destination folder · defaults to Downloads / Pocket",
                        c(MUTED),
                    )
                    .color(c(INK))
                    .w_full()
                    .h(36.0)
                    .on_edit(|s: &mut State| &mut s.pocket.destination),
            );
    }
    page.child(body).child(label(if p.running(){"Trusted Wi-Fi only · local HTTP is not encrypted · Stop revokes access and removes unfinished uploads"}else{"Off means no listening socket · no phone app, account, relay, or firewall changes"},10.0,400.0,MUTED).wrap())
}
fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GiB", bytes as f64 / 1073741824.0)
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / 1048576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KiB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
