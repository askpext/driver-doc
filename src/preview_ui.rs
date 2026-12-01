use super::*;
use crate::preview::Kind;
pub(super) fn view(s: &State) -> El {
    let p = &s.files.preview;
    let name = p
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .unwrap_or_default()
        .to_string_lossy();
    let mut sheet = super::sheet("file-preview")
        .w_full()
        .max_w(1100.0)
        .max_h(780.0)
        .padding(24.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(icon(&icons::PREVIEW, 21.0).color(c(ACCENT)))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(4.0)
                        .child(label(name, 20.0, 400.0, INK).truncate())
                        .child(label(
                            "Quick preview · Escape to return",
                            10.0,
                            400.0,
                            MUTED,
                        )),
                )
                .child(button("preview-open", "Open", false, |_| {}).on_press_tx(
                    |s: &mut State, tx| {
                        if let Some(path) = s.files.preview.path.clone() {
                            if let Err(e) = tx.open_path(path) {
                                s.files.preview.error = Some(e.to_string());
                            }
                        }
                    },
                ))
                .child(
                    icon_button(
                        "preview-close",
                        "Close preview · Escape",
                        &icons::BACK,
                        |_| {},
                    )
                    .on_press_tx(super::files_ui::close_preview),
                ),
        );
    if p.kind == Kind::Text && !p.loading && p.error.is_none() {
        sheet = sheet.child(
            row()
                .key("preview-search-shell")
                .w_full()
                .h(36.0)
                .px(12.0)
                .gap(8.0)
                .center_y()
                .radius(10.0)
                .fill(Color::WHITE.alpha(0.055))
                .child(icon(&icons::SEARCH, 15.0).color(c(MUTED)))
                .child(
                    text_input(&p.query, TextStyle::new(12.0, 400.0))
                        .single_line()
                        .key("preview-search")
                        .label("Find text in preview")
                        .placeholder("Find a line…   Ctrl+F", c(MUTED))
                        .color(c(INK))
                        .grow(1.0)
                        .min_w(0.0)
                        .on_edit(|s: &mut State| &mut s.files.preview.query),
                ),
        );
    } else if matches!(p.kind, Kind::Image | Kind::Pdf) {
        let mut tools = row().key("preview-tools").w_full().gap(8.0).center_y();
        if p.kind == Kind::Pdf {
            tools = tools
                .child(
                    button("preview-page-prev", "Previous", false, |s| {
                        s.files.preview.turn(false)
                    })
                    .disabled(p.page == 0 || p.pages == 0),
                )
                .child(
                    label(
                        if p.pages == 0 {
                            "PDF".into()
                        } else {
                            format!("{} / {}", p.page + 1, p.pages)
                        },
                        12.0,
                        400.0,
                        INK,
                    )
                    .key("preview-page-number"),
                )
                .child(
                    button("preview-page-next", "Next", false, |s| {
                        s.files.preview.turn(true)
                    })
                    .disabled(p.pages == 0 || p.page + 1 >= p.pages),
                );
        }
        tools = tools
            .child(spacer())
            .child(button("preview-fit", "Fit", p.zoom.is_none(), |s| {
                s.files.preview.zoom = None
            }))
            .child(button("preview-zoom-out", "−", false, |s| {
                s.files.preview.zoom(false)
            }))
            .child(
                label(
                    p.zoom.map_or_else(|| "Fit".into(), |n| format!("{n}%")),
                    11.0,
                    400.0,
                    MUTED,
                )
                .w(40.0),
            )
            .child(button("preview-zoom-in", "+", false, |s| {
                s.files.preview.zoom(true)
            }));
        sheet = sheet.child(tools);
    }
    let mut canvas = col()
        .key("preview-canvas")
        .role("region")
        .label("File preview")
        .focusable(true)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(16.0)
        .clip_rounded(16.0)
        .fill(Color::BLACK.alpha(0.16));
    if p.loading {
        canvas = canvas.child(message("Opening preview…", &icons::PREVIEW));
    } else if let Some(error) = &p.error {
        canvas = canvas.child(
            col()
                .w_full()
                .h_full()
                .center()
                .padding(22.0)
                .gap(12.0)
                .child(icon(&icons::PREVIEW, 32.0).color(c(MUTED)))
                .child(label(error, 13.0, 400.0, INK).max_w(600.0).wrap())
                .child(button("preview-retry", "Try again", false, |s| {
                    if let (Some(path), Some(waker)) =
                        (s.files.preview.path.clone(), s.waker.clone())
                    {
                        s.files.preview.open(path, waker);
                    }
                })),
        );
    } else if p.kind == Kind::Text {
        let indices = p.visible_lines();
        let keys = indices.clone();
        if indices.is_empty() {
            canvas = canvas.child(message("No lines match that search.", &icons::SEARCH));
        } else {
            canvas = canvas.child(
                col()
                    .key("preview-text-scroll")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec::default())
                    .child(
                        col()
                            .key(format!("preview-text-rows-{}", p.query.text))
                            .w_full()
                            .growth(GrowthSpec::default())
                            .virtual_rows::<State>(
                                indices.len(),
                                21.0,
                                move |_, row| format!("preview-line-{}", keys[row]).into(),
                                move |s, index| {
                                    let number = indices[index];
                                    row()
                                        .w_full()
                                        .h(21.0)
                                        .px(12.0)
                                        .gap(10.0)
                                        .child(
                                            label((number + 1).to_string(), 10.0, 400.0, MUTED)
                                                .w(45.0),
                                        )
                                        .child(
                                            row().grow(1.0).min_w(0.0).h(21.0).scroll_x().child(
                                                text(&s.files.preview.lines[number])
                                                    .font(TextStyle::new(12.0, 400.0).mono())
                                                    .color(c(INK)),
                                            ),
                                        )
                                },
                            )
                            .virtual_overscan(0.5, 0.25),
                    ),
            );
        }
    } else if let Some(pixels) = &p.pixels {
        if let Some(zoom) = p.zoom {
            let factor = zoom as f32 / 100.0;
            canvas = canvas.child(
                col()
                    .key(format!("preview-image-scroll-{}-{}", p.page, zoom))
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll_xy()
                    .child(
                        el().key("preview-image")
                            .size(p.width as f32 * factor, p.height as f32 * factor)
                            .pixels_fit(pixels, SurfaceFit::Fit),
                    ),
            );
        } else {
            canvas = canvas.child(
                el().key("preview-image")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .pixels_fit(pixels, SurfaceFit::Fit),
            );
        }
    } else {
        canvas = canvas.child(message("No preview available.", &icons::PREVIEW));
    }
    let caption = if p.loading {
        "Loading only the selected file".into()
    } else if p.kind == Kind::Text {
        format!(
            "{} · {} lines{}",
            p.encoding,
            p.lines.len(),
            if p.truncated {
                " · Partial preview (size, line, or line-length limit)"
            } else {
                ""
            }
        )
    } else if p.pixels.is_some() {
        if p.kind == Kind::Pdf {
            "One page at a time · arrows change page · zoom enlarges the rendered preview".into()
        } else {
            format!(
                "{} × {}{} · first frame only",
                p.source_width,
                p.source_height,
                if p.source_width > p.width || p.source_height > p.height {
                    " · Downsampled preview"
                } else {
                    ""
                }
            )
        }
    } else {
        "File stays unchanged · preview data is released on close".into()
    };
    sheet.child(canvas).child(
        label(caption, 10.0, 400.0, MUTED)
            .key("preview-status")
            .wrap(),
    )
}
fn message(title: &str, glyph: &'static Icon) -> El {
    col()
        .w_full()
        .h_full()
        .center()
        .gap(12.0)
        .child(icon(glyph, 38.0).color(c(MUTED).alpha(0.55)))
        .child(label(title, 15.0, 400.0, INK))
}
